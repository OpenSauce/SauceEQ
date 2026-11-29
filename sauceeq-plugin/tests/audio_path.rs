//! End to end through `Plugin::process`: host
//! parameters → `EqProcessor` → output gain, Bypass crossfade, analyzer taps.
//!
//! Parameters are written exactly as nice-plug's wrapper writes a host change:
//! `ParamPtr::_internal_set_normalized_value`, then
//! `_internal_update_smoother(sample_rate, false)` (nice-plug 0.4.2
//! `src/wrapper/clap/wrapper.rs:919`).

use std::f64::consts::TAU;
use std::sync::atomic::Ordering;

use nice_plug::context::process::SendEventError;
use nice_plug::prelude::*;
use sauceeq_dsp::band::{BandParams, Shape};
use sauceeq_dsp::filter::Design;
use sauceeq_dsp::process::solo_listen_band;
use sauceeq_dsp::response::magnitude_db;
use sauceeq_dsp::units::q::q_to_normalized;
use sauceeq_plugin::SauceEq;
use sauceeq_plugin::audio::take_consumers;

const FS: f32 = 48_000.0;
const BLOCK: usize = 64;
/// 200 ms: longer than the processor's 10 ms fades, the 150 ms Output Level
/// ramp (7200 samples) and the 50 ms Bypass fade.
const SETTLE: usize = 9600;
/// The Bypass crossfade at 48 kHz: N = round(0.050 · fs) = 2400 samples.
const BYPASS_N: usize = 2400;
/// [`BYPASS_N`] in whole `BLOCK`s (this file's `Host::run` takes whole
/// blocks): 2432 samples.
const BYPASS_BLOCKS: usize = BYPASS_N.div_ceil(BLOCK) * BLOCK;
/// 10^(−6/20) and 10^(36/20) (the output range end).
const MINUS_6_DB: f32 = 0.501_187_2;
const PLUS_36_DB: f32 = 63.095_734;

struct Activate;

impl ActivateContext<SauceEq> for Activate {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Standalone
    }
    fn execute(&self, _task: ()) {}
    fn set_latency_samples(&self, _samples: u32) {}
    fn set_current_voice_capacity(&self, _capacity: u32) {}
}

struct Context(Transport);

impl ProcessContext<SauceEq> for Context {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Standalone
    }
    fn execute_background(&self, _task: ()) {}
    fn execute_gui(&self, _task: ()) {}
    fn transport(&self) -> &Transport {
        &self.0
    }
    fn next_event(&mut self) -> Option<PluginNoteEvent<SauceEq>> {
        None
    }
    fn try_send_event(
        &mut self,
        _event: PluginNoteEvent<SauceEq>,
    ) -> Result<(), (PluginNoteEvent<SauceEq>, SendEventError)> {
        Ok(())
    }
    fn set_latency_samples(&self, _samples: u32) {}
    fn request_restart(&self) {}
    fn set_current_voice_capacity(&self, _capacity: u32) {}
}

/// An activated, reset plugin driven in `BLOCK`-sample stereo blocks.
struct Host {
    plugin: SauceEq,
    context: Context,
}

impl Host {
    fn new() -> Self {
        let mut plugin = SauceEq::starting_from(None);
        let layout = AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            aux_input_ports: &[],
            aux_output_ports: &[],
            names: PortNames::const_default(),
        };
        let config = BufferConfig {
            sample_rate: FS,
            min_buffer_size: None,
            max_buffer_size: BLOCK as u32,
            process_mode: ProcessMode::Realtime,
        };
        assert!(plugin.activate(&layout, &config, &mut Activate));
        plugin.reset();
        Self {
            plugin,
            context: Context(Transport::new(FS)),
        }
    }

    /// Sets parameter `id` to the plain value `plain`, as a host would.
    fn set(&self, id: &str, plain: f32) {
        let map = self.plugin.params().param_map();
        let (_, ptr, _) = map.iter().find(|(i, _, _)| i == id).expect(id);
        // SAFETY: `ptr` points into the plugin's `Arc<SauceEqParams>`, alive for
        // this call; nothing else touches the params concurrently. These are the
        // calls nice-plug's wrapper makes for a host parameter change.
        unsafe {
            ptr._internal_set_normalized_value(ptr.preview_normalized(plain));
            ptr._internal_update_smoother(FS, false);
        }
    }

    /// Band 1 = a used Bell at `hz`, `db`, `q`.
    fn bell(&self, hz: f32, db: f32, q: f64) {
        self.set("band_used_1", 1.0);
        self.set("band_shape_1", 0.0); // "Band n Shape" index 0 = Bell
        self.set("band_freq_1", hz.log2());
        self.set("band_gain_1", db);
        self.set("band_q_1", q_to_normalized(q) as f32);
    }

    /// Runs `input` (the same on both channels; a multiple of `BLOCK` long)
    /// through `process`; returns (left, right).
    fn run(&mut self, input: &[f32]) -> (Vec<f32>, Vec<f32>) {
        assert_eq!(input.len() % BLOCK, 0);
        let (mut left, mut right) = (input.to_vec(), input.to_vec());
        let mut aux = AuxiliaryBuffers {
            inputs: &mut [],
            outputs: &mut [],
        };
        for (l, r) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)) {
            let mut buffer = Buffer::default();
            // SAFETY: `l` and `r` are BLOCK samples long, outlive `buffer` and are
            // reached only through it until it drops — the contract nice-plug's
            // wrappers uphold when they call `set_slices`.
            unsafe { buffer.set_slices(BLOCK, |slices| *slices = vec![l, r]) };
            self.plugin
                .process(&mut buffer, &mut aux, &mut self.context);
        }
        (left, right)
    }
}

/// Deterministic noise in ±0.25.
fn noise(len: usize, seed: u32) -> Vec<f32> {
    let mut state = seed;
    (0..len)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((state >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * 0.25
        })
        .collect()
}

/// |X(f)| of `x` in dB (Goertzel; exact for any `f` once `x` has decayed).
fn level_db(x: &[f32], f: f64) -> f64 {
    let w = TAU * f / f64::from(FS);
    let coeff = 2.0 * w.cos();
    let (mut s1, mut s2) = (0.0f64, 0.0f64);
    for &v in x {
        let s0 = f64::from(v) + coeff * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    10.0 * (s1 * s1 + s2 * s2 - coeff * s1 * s2).log10()
}

fn bits(x: &[f32]) -> Vec<u32> {
    x.iter().map(|v| v.to_bits()).collect()
}

// Band 1 set through the host parameters is
// heard as `response::magnitude_db` draws it: within 0.05 dB at every bin
// 10 Hz…0.45·fs where the reference is ≥ −80 dB, ≤ −74 dB below (the floor
// rule of tests/processor_response.rs). +12.00 dB at 1 kHz is a literal.
#[test]
fn host_band_heard_equals_drawn() {
    const N: usize = 8192;
    let mut host = Host::new();
    host.bell(1000.0, 12.0, 1.0);
    host.run(&[0.0; SETTLE]);
    let mut impulse = vec![0.0f32; N];
    impulse[0] = 1.0;
    let (left, right) = host.run(&impulse);
    assert_eq!(bits(&left), bits(&right), "both channels identical");

    let at_1k = level_db(&left, 1000.0);
    assert!((at_1k - 12.0).abs() <= 0.05, "1 kHz: {at_1k} dB");
    let band = BandParams {
        shape: Shape::Bell,
        freq_hz: 1000.0,
        gain_db: 12.0,
        q: 1.0,
        ..BandParams::default()
    };
    let fs = f64::from(FS);
    let (mut worst, mut checked) = (0.0f64, 0);
    for k in 1..N / 2 {
        let f = k as f64 * fs / N as f64;
        if !(10.0..=0.45 * fs).contains(&f) {
            continue;
        }
        let heard = level_db(&left, f);
        let drawn = magnitude_db(&band, Design::Matched, fs, f);
        if drawn >= -80.0 {
            worst = worst.max((heard - drawn).abs());
            checked += 1;
        } else {
            assert!(heard <= -74.0, "{f} Hz: {heard} dB");
        }
    }
    println!("Bell 1k +12 Q1 via host params: max |Δ| {worst:.2e} dB over {checked} bins");
    assert!(checked > 3000, "{checked} bins");
    assert!(worst <= 0.05, "max |Δ| {worst} dB");
}

/// Settled output gain over a block of noise: `y / x` for every sample.
fn settled_ratios(normalized_or_db: Option<f32>) -> Vec<(f32, f32)> {
    let mut host = Host::new();
    match normalized_or_db {
        Some(db) => host.set("output_gain", db),
        None => {
            // Normalized 0 = the range minimum, which displays as "-inf".
            let map = host.plugin.params().param_map();
            let (_, ptr, _) = map.iter().find(|(i, _, _)| i == "output_gain").unwrap();
            // SAFETY: as in `Host::set`.
            unsafe {
                ptr._internal_set_normalized_value(0.0);
                ptr._internal_update_smoother(FS, false);
            }
        }
    }
    host.run(&noise(SETTLE, 1));
    let x = noise(BLOCK * 4, 2);
    let (y, _) = host.run(&x);
    x.into_iter().zip(y).collect()
}

// Output Level −∞ … +36 dB: −6 dB scales by 10^(−6/20)
// ± 1e-6, +36 dB by 10^(36/20) (relative 1e-6), −∞ gives exactly 0.0.
#[test]
fn output_gain_scales_by_the_literal_ratio() {
    for (db, ratio) in [(-6.0, MINUS_6_DB), (36.0, PLUS_36_DB)] {
        for (x, y) in settled_ratios(Some(db)) {
            if x.abs() > 1e-3 {
                let r = y / x;
                assert!((r / ratio - 1.0).abs() <= 1e-6, "{db} dB: {x} → {y}");
                if db < 0.0 {
                    assert!((r - ratio).abs() <= 1e-6, "{db} dB: {x} → {y}");
                }
            }
        }
    }
    for (x, y) in settled_ratios(None) {
        assert_eq!(y, 0.0, "-inf: {x} → {y}");
    }
}

// Bypass settled is the dry input, bit for bit, with a band and the output
// gain both active.
#[test]
fn bypass_settled_is_bit_exact_dry() {
    let mut host = Host::new();
    host.bell(1000.0, 12.0, 1.0);
    host.set("output_gain", -6.0);
    host.run(&noise(SETTLE, 3));
    host.set("bypass", 1.0);
    // The 50 ms fade first.
    host.run(&noise(BYPASS_BLOCKS, 4));
    let x = noise(SETTLE, 5);
    let (left, right) = host.run(&x);
    assert_eq!(bits(&left), bits(&x));
    assert_eq!(bits(&right), bits(&x));
}

// A
// linear crossfade in amplitude over N = 2400 samples (50 ms at 48 kHz) from
// the first sample of the block in which Bypass changes. DC 1.0 with Output
// −6 dB: processed = 0.501_187_2, dry = 1.0. Sample j = 0 … N of that block
// mixes processed with weight (N − j)/N going into bypass and j/N coming out
// (j = 0 keeps the old weight); the midpoint is j = 1200; from j = N the end
// value, the dry one exactly. A reversal mid-fade turns where it is
// (INFERRED: no measurement exists): back out at
// j = 640 of the fade into bypass, the weight climbs from 1760/N, one step per
// sample, and is the processed path's from j = 640.
#[test]
fn bypass_crossfades_linearly_over_2400_samples() {
    let n = BYPASS_N;
    let mut host = Host::new();
    host.set("output_gain", -6.0);
    let dc = vec![1.0f32; 4096];
    host.run(&vec![1.0; SETTLE]);
    let mix = |w: f32| 1.0 + w * (MINUS_6_DB - 1.0);
    let assert_weights = |out: &[f32], weight: &dyn Fn(usize) -> f32, what: &str| {
        for (j, &y) in out.iter().enumerate() {
            let want = mix(weight(j));
            assert!((y - want).abs() <= 1e-6, "{what} j {j}: {y} vs {want}");
        }
    };
    for (bypass, from_wet) in [(1.0, true), (0.0, false)] {
        host.set("bypass", bypass);
        let (out, _) = host.run(&dc);
        let u = |j: usize| j.min(n) as f32 / n as f32;
        let weight = |j| if from_wet { 1.0 - u(j) } else { u(j) };
        assert_weights(&out, &weight, &format!("bypass {bypass}"));
        let start = if from_wet { MINUS_6_DB } else { 1.0 };
        assert!((out[0] - start).abs() <= 1e-7, "j = 0 keeps the old weight");
        let mid = (1.0 + MINUS_6_DB) / 2.0;
        assert!((out[n / 2] - mid).abs() <= 1e-6, "midpoint {}", out[n / 2]);
        let end = if from_wet { 1.0 } else { MINUS_6_DB };
        assert!((out[n - 1] - end).abs() > 1e-4, "j = N − 1 still mixes");
        assert!(out[n..].iter().all(|&y| (y - end).abs() <= 1e-7));
        if from_wet {
            assert!(out[n..].iter().all(|&y| y == 1.0), "dry is exact");
        }
    }

    host.set("bypass", 1.0);
    let (into, _) = host.run(&dc[..640]);
    host.set("bypass", 0.0);
    let (back, _) = host.run(&dc[..1024]);
    assert_weights(&into, &|j| (n - j) as f32 / n as f32, "into");
    let up = |j: usize| (n - 640 + j).min(n) as f32 / n as f32;
    assert_weights(&back, &up, "back");
}

// Re-enable rule: the EQ does not run while bypassed and restarts from rest
// when Bypass ends — after the 50 ms fade-in (2400 samples) the
// output equals a fresh instance fed the same audio from silence, bit for bit.
// Bell 50 Hz Q 10 rings far longer than the fade (pole radius ≈ 0.9997 per
// sample, about 0.49 left after 2400), so any state left from before the
// bypass would still show.
#[test]
fn bypass_end_restarts_the_eq_from_rest() {
    let mut a = Host::new();
    a.bell(50.0, 12.0, 10.0);
    a.run(&noise(SETTLE, 6));
    a.set("bypass", 1.0);
    a.run(&noise(SETTLE, 7));
    a.set("bypass", 0.0);
    let x = noise(2 * BYPASS_N, 8);
    let (from_bypass, _) = a.run(&x);

    let mut b = Host::new();
    b.bell(50.0, 12.0, 10.0);
    b.run(&[0.0; SETTLE]);
    let (fresh, _) = b.run(&x);
    let n = BYPASS_N;
    assert_ne!(bits(&fresh[..n]), bits(&from_bypass[..n]), "fade-in");
    assert_ne!(fresh[n - 1], from_bypass[n - 1], "j = N − 1 still mixes");
    assert_eq!(bits(&fresh[n..]), bits(&from_bypass[n..]));
}

// The host Bypass parameter disables the analyzer taps
// from the block it turns on; they flow again when it turns off.
#[test]
fn bypass_parameter_gates_the_taps() {
    let mut host = Host::new();
    let consumers = take_consumers(host.plugin.analyzer_consumers()).expect("activate");
    let queued = |c: &sauceeq_plugin::audio::AnalyzerConsumers| (c.pre.queued(), c.post.queued());
    host.run(&noise(BLOCK, 9));
    assert_eq!(queued(&consumers), (BLOCK, BLOCK));
    host.set("bypass", 1.0);
    host.run(&noise(BLOCK * 10, 10));
    assert_eq!(queued(&consumers), (BLOCK, BLOCK), "nothing tapped");
    host.set("bypass", 0.0);
    host.run(&noise(BLOCK, 11));
    assert_eq!(queued(&consumers), (2 * BLOCK, 2 * BLOCK));
}

/// Band 1 as `Host::bell` sets it (the default Slope, 12 dB/oct).
fn bell_band(hz: f64, db: f64, q: f64) -> BandParams {
    BandParams {
        shape: Shape::Bell,
        freq_hz: hz,
        gain_db: db,
        q,
        ..BandParams::default()
    }
}

/// Asserts the impulse response `h` (both channels identical) is
/// `magnitude_db(band)`: within 0.05 dB at every bin 10 Hz…0.45·fs where
/// that is ≥ −80 dB, ≤ −74 dB below (the floor rule of `processor_response`'s drawn = heard test).
fn assert_impulse_response(h: &(Vec<f32>, Vec<f32>), band: &BandParams, what: &str) {
    assert_eq!(bits(&h.0), bits(&h.1), "{what}: both channels identical");
    let fs = f64::from(FS);
    let n = h.0.len();
    let (mut worst, mut checked) = (0.0f64, 0);
    for k in 1..n / 2 {
        let f = k as f64 * fs / n as f64;
        if !(10.0..=0.45 * fs).contains(&f) {
            continue;
        }
        let heard = level_db(&h.0, f);
        let drawn = magnitude_db(band, Design::Matched, fs, f);
        if drawn >= -80.0 {
            worst = worst.max((heard - drawn).abs());
            checked += 1;
        } else {
            assert!(heard <= -74.0, "{what}: {f} Hz: {heard} dB");
        }
    }
    println!("{what}: max |Δ| {worst:.2e} dB over {checked} bins");
    assert!(checked > 3000, "{what}: {checked} bins");
    assert!(worst <= 0.05, "{what}: max |Δ| {worst} dB");
}

fn impulse() -> Vec<f32> {
    let mut x = vec![0.0f32; 8192];
    x[0] = 1.0;
    x
}

// `SauceEq::solo` = 1 solos band 1: the
// output is the input through `solo_listen_band` of the Bell (a Band Pass at
// 1 kHz, Q 1), not the Bell's +12 dB; clearing it returns to the EQ, bit for
// bit after the 10 ms fade, against an instance that was never soloed.
#[test]
fn solo_plays_the_listen_band_and_clearing_restores_the_eq() {
    let bell = bell_band(1000.0, 12.0, 1.0);
    let (mut a, mut b) = (Host::new(), Host::new());
    for host in [&mut a, &mut b] {
        host.bell(1000.0, 12.0, 1.0);
        host.run(&noise(SETTLE, 12));
    }
    a.plugin.solo().store(1, Ordering::Relaxed);
    for host in [&mut a, &mut b] {
        host.run(&[0.0; SETTLE]);
    }
    let heard = a.run(&impulse());
    let eq = b.run(&impulse());
    assert_impulse_response(&heard, &solo_listen_band(&bell), "soloed");
    assert_impulse_response(&eq, &bell, "not soloed");

    a.plugin.solo().store(0, Ordering::Relaxed);
    let x = noise(2048, 13);
    let ((back, _), (never, _)) = (a.run(&x), b.run(&x));
    assert_ne!(bits(&back[..479]), bits(&never[..479]), "fading out");
    assert_eq!(
        bits(&back[479..]),
        bits(&never[479..]),
        "EQ again, bit-exact"
    );
}

// INFERRED: Bypass still wins over Solo — settled, the dry input
// passes bit for bit.
#[test]
fn bypass_with_solo_on_is_bit_exact_dry() {
    let mut host = Host::new();
    host.bell(1000.0, 12.0, 1.0);
    host.plugin.solo().store(1, Ordering::Relaxed);
    host.run(&noise(SETTLE, 14));
    host.set("bypass", 1.0);
    host.run(&noise(BYPASS_BLOCKS, 15));
    let x = noise(SETTLE, 16);
    let (left, right) = host.run(&x);
    assert_eq!(bits(&left), bits(&x));
    assert_eq!(bits(&right), bits(&x));
}

// A solo written one block before the host applies the band's `band_used`
// (a GUI write lands late, backend.rs module docs) still takes effect when
// the band appears: the processor keeps the request.
#[test]
fn solo_set_before_band_used_takes_effect() {
    let mut host = Host::new();
    host.plugin.solo().store(1, Ordering::Relaxed);
    let x = noise(BLOCK, 17);
    let (before, _) = host.run(&x);
    assert_eq!(bits(&before), bits(&x), "no band yet: unchanged");
    host.bell(2000.0, -6.0, 2.0);
    host.run(&[0.0; SETTLE]);
    let heard = host.run(&impulse());
    let listen = solo_listen_band(&bell_band(2000.0, -6.0, 2.0));
    assert_impulse_response(&heard, &listen, "soloed late");
}
