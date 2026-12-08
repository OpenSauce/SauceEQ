//! Depth, Phase Invert, Auto Gain, Output Level and Bypass through `Plugin::process`.
//!
//! Parameters are written as nice-plug's wrapper writes a host change
//! (`ParamPtr::_internal_set_normalized_value`, then
//! `_internal_update_smoother`; nice-plug 0.4.2 `src/wrapper/clap/wrapper.rs:919`),
//! as in `audio_path.rs`.

use std::collections::BTreeMap;
use std::f64::consts::TAU;

use nice_plug::context::process::SendEventError;
use nice_plug::plugin::ParamValue;
use nice_plug::prelude::*;
use sauceeq_dsp::band::{BandParams, Shape, Slope};
use sauceeq_dsp::filter::Design;
use sauceeq_dsp::response::magnitude_db;
use sauceeq_dsp::units::q::q_to_normalized;
use sauceeq_plugin::SauceEq;

const FS: f32 = 48_000.0;
const BLOCK: usize = 64;
/// 200 ms: longer than the 10 ms fades, the 50 ms Bypass fade, the Output
/// Level ramp (at most 7199 samples) and the band glide's snap after a 6 dB
/// step (≈ 174 ms).
const SETTLE: usize = 9600;
/// Auto Gain's ramp at 48 kHz: 10 ms.
const N: usize = 480;
/// The Bypass crossfade at 48 kHz: 50 ms = 2400 samples.
const BYPASS_N: usize = 2400;
/// The Output Level ramp at 48 kHz for a step of x ≤ 1.99 in linear gain:
/// M = N1 = round(0.150 · fs) − 1 = 7199 samples (larger steps take N1 − d).
const OUTPUT_M: usize = 7199;
/// 1 kHz at 48 kHz: 48 samples per cycle.
const CYCLE: usize = 48;
/// Sine amplitude of the steady-sine tests.
const AMP: f32 = 0.1;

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

/// An activated, reset plugin driven in stereo blocks.
struct Host {
    plugin: SauceEq,
    context: Context,
    fs: f32,
}

impl Host {
    fn at(fs: f32) -> Self {
        let mut plugin = SauceEq::starting_from(None);
        let layout = AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            aux_input_ports: &[],
            aux_output_ports: &[],
            names: PortNames::const_default(),
        };
        let config = BufferConfig {
            sample_rate: fs,
            min_buffer_size: None,
            max_buffer_size: BLOCK as u32,
            process_mode: ProcessMode::Realtime,
        };
        assert!(plugin.activate(&layout, &config, &mut Activate));
        plugin.reset();
        Self {
            plugin,
            context: Context(Transport::new(fs)),
            fs,
        }
    }

    fn new() -> Self {
        Self::at(FS)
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
            ptr._internal_update_smoother(self.fs, false);
        }
    }

    /// Band slot `n` (1-based) = a used band, by the host parameters' indices.
    fn band(&self, n: usize, shape: i32, slope: i32, hz: f32, db: f32, q: f64) {
        self.set(&format!("band_used_{n}"), 1.0);
        self.set(&format!("band_shape_{n}"), shape as f32);
        self.set(&format!("band_slope_{n}"), slope as f32);
        self.set(&format!("band_freq_{n}"), hz.log2());
        self.set(&format!("band_gain_{n}"), db);
        self.set(&format!("band_q_{n}"), q_to_normalized(q) as f32);
    }

    /// Band 1 = a used 12 dB/oct Bell.
    fn bell(&self, hz: f32, db: f32, q: f64) {
        self.band(1, 0, 2, hz, db, q);
    }

    /// SET5: Low Cut 40 Hz 24 dB/oct, Bells
    /// 120 Hz +3 Q 1, 800 Hz −4 Q 2.5, 3 kHz +2 Q 1, High Shelf 10 kHz +2.
    fn set5(&self) {
        self.band(1, 2, 4, 40.0, 0.0, 1.0);
        self.band(2, 0, 2, 120.0, 3.0, 1.0);
        self.band(3, 0, 2, 800.0, -4.0, 2.5);
        self.band(4, 0, 2, 3000.0, 2.0, 1.0);
        self.band(5, 3, 2, 10_000.0, 2.0, 1.0);
    }

    /// Runs `input` (the same on both channels) through `process` in blocks
    /// of `block` samples (the last one may be shorter); returns the left
    /// channel after checking the right one is identical.
    fn run_in(&mut self, input: &[f32], block: usize) -> Vec<f32> {
        let (mut left, mut right) = (input.to_vec(), input.to_vec());
        let mut aux = AuxiliaryBuffers {
            inputs: &mut [],
            outputs: &mut [],
        };
        for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
            let len = l.len();
            let mut buffer = Buffer::default();
            // SAFETY: `l` and `r` are `len` samples long, outlive `buffer` and are
            // reached only through it until it drops — the contract nice-plug's
            // wrappers uphold when they call `set_slices`.
            unsafe { buffer.set_slices(len, |slices| *slices = vec![l, r]) };
            self.plugin
                .process(&mut buffer, &mut aux, &mut self.context);
        }
        assert_eq!(bits(&left), bits(&right), "both channels identical");
        left
    }

    fn run(&mut self, input: &[f32]) -> Vec<f32> {
        self.run_in(input, BLOCK)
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

/// `AMP` · sin(2π · 1 kHz · n / fs) for n in `range` (peaks land on samples).
fn sine(range: std::ops::Range<usize>, fs: f32) -> Vec<f32> {
    range
        .map(|n| (f64::from(AMP) * (TAU * 1000.0 * n as f64 / f64::from(fs)).sin()) as f32)
        .collect()
}

/// |X(f)| of `x` in dB (Goertzel).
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

fn negated_bits(x: &[f32]) -> Vec<u32> {
    x.iter().map(|v| (-v).to_bits()).collect()
}

/// Largest |x[n] − x[n−1]|.
fn max_step(x: &[f32]) -> f32 {
    x.windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max)
}

fn impulse(len: usize) -> Vec<f32> {
    let mut x = vec![0.0f32; len];
    x[0] = 1.0;
    x
}

// Depth 50 % on a +6 dB Bell at 1 kHz:
// the settled 1 kHz sine gain is a +3 dB Bell's, +3.00 ± 0.01 dB (a Bell's
// peak gain is its gain, literal), and the output is the plug-in with a +3 dB
// Bell at 100 %, sample for sample (6 × 0.5 = 3 exactly, so the EQ gets the
// same band from the first block).
#[test]
fn half_scale_of_a_6_db_bell_is_a_3_db_bell() {
    let (mut scaled, mut plain) = (Host::new(), Host::new());
    scaled.bell(1000.0, 6.0, 1.0);
    scaled.set("gain_scale", 0.5);
    plain.bell(1000.0, 3.0, 1.0);
    let x = sine(0..2 * SETTLE, FS);
    let (a, b) = (scaled.run(&x), plain.run(&x));
    assert_eq!(bits(&a), bits(&b), "equals the +3 dB Bell at 100 %");
    let gain = level_db(&a[SETTLE..], 1000.0) - level_db(&x[SETTLE..], 1000.0);
    assert!((gain - 3.0).abs() <= 0.01, "1 kHz gain {gain} dB");
}

// Depth 0 %: the Bell (+12 dB, 1 kHz) and
// the High Shelf (+6 dB, 5 kHz) are flat, the Low Cut (100 Hz, 24 dB/oct)
// still cuts: the impulse response is the Low Cut's drawn response within
// 0.05 dB (the floor rule of audio_path.rs), 1 kHz and 10 kHz read
// 0.00 ± 0.01 dB, 10 Hz is below −40 dB.
#[test]
fn zero_scale_flattens_gain_bands_and_keeps_the_cut() {
    const LEN: usize = 8192;
    let mut host = Host::new();
    host.band(1, 0, 2, 1000.0, 12.0, 1.0);
    host.band(2, 3, 2, 5000.0, 6.0, 1.0);
    host.band(3, 2, 4, 100.0, 0.0, 1.0);
    host.set("gain_scale", 0.0);
    host.run(&[0.0; SETTLE]);
    let h = host.run(&impulse(LEN));
    for (f, db) in [(1000.0, 0.0), (10_000.0, 0.0)] {
        let heard = level_db(&h, f);
        assert!((heard - db).abs() <= 0.01, "{f} Hz: {heard} dB");
    }
    assert!(level_db(&h, 10.0) < -40.0, "10 Hz: {}", level_db(&h, 10.0));
    let low_cut = BandParams {
        shape: Shape::LowCut,
        slope: Slope::DbPerOct(24.0),
        freq_hz: 100.0,
        gain_db: 0.0,
        q: 1.0,
        enabled: true,
    };
    let fs = f64::from(FS);
    let (mut worst, mut checked) = (0.0f64, 0);
    for k in 1..LEN / 2 {
        let f = k as f64 * fs / LEN as f64;
        if !(10.0..=0.45 * fs).contains(&f) {
            continue;
        }
        let heard = level_db(&h, f);
        let drawn = magnitude_db(&low_cut, Design::Matched, fs, f);
        if drawn >= -80.0 {
            worst = worst.max((heard - drawn).abs());
            checked += 1;
        } else {
            assert!(heard <= -74.0, "{f} Hz: {heard} dB");
        }
    }
    println!("scale 0: Low Cut alone, max |Δ| {worst:.2e} dB over {checked} bins");
    assert!(checked > 3000, "{checked} bins");
    assert!(worst <= 0.05, "max |Δ| {worst} dB");
}

/// Per-cycle peak gain in dB of `y` against the `AMP` sine, over the cycle
/// centred on sample `centre`.
fn peak_gain_db(y: &[f32], centre: usize) -> f64 {
    let window = &y[centre - CYCLE / 2..centre + CYCLE / 2];
    let peak = window.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    20.0 * (f64::from(peak) / f64::from(AMP)).log10()
}

// A Depth step 1 → 0.5
// on a +12 dB Bell (1 kHz, Q 1) under a steady 1 kHz sine. No click: the
// largest sample step during the change stays below 1.5 × the largest steady
// step. The glide happens: the per-cycle peak gain is within 0.3 dB of
// 6 + 6·e^(−t / 20 ms) at t = 10, 20, 40 ms (9.64, 8.21, 6.81 dB; the EQ's
// glide, SMOOTH_TAU_S = 20 ms), never rises, and is 6.00 ± 0.01 dB by 200 ms.
#[test]
fn scale_step_glides_without_a_click() {
    let mut host = Host::new();
    host.bell(1000.0, 12.0, 1.0);
    let before = host.run(&sine(0..SETTLE, FS));
    let steady = max_step(&before[SETTLE - 4800..]);
    host.set("gain_scale", 0.5);
    let after = host.run(&sine(SETTLE..SETTLE + 14_400, FS));
    let mut joined = vec![before[SETTLE - 1]];
    joined.extend_from_slice(&after);
    let change = max_step(&joined);
    println!("scale step: max step {change:.6} vs steady {steady:.6}");
    assert!(change < 1.5 * steady, "click: {change} vs {steady}");

    let ms = |t: f64| (t * f64::from(FS) / 1000.0).round() as usize;
    for (t, want) in [(10.0, 9.64), (20.0, 8.21), (40.0, 6.81)] {
        let model = 6.0 + 6.0 * (-t / 20.0f64).exp();
        assert!((model - want).abs() < 0.005, "model {model} at {t} ms");
        let got = peak_gain_db(&after, ms(t));
        println!("glide at {t} ms: {got:.3} dB (model {model:.3})");
        assert!((got - model).abs() <= 0.3, "{t} ms: {got} dB vs {model}");
    }
    let peaks: Vec<f64> = (0..after.len() / CYCLE)
        .map(|c| peak_gain_db(&after, c * CYCLE + CYCLE / 2))
        .collect();
    assert!(
        (peaks[0] - 12.0).abs() < 0.5,
        "starts near +12: {}",
        peaks[0]
    );
    for (c, w) in peaks.windows(2).enumerate() {
        assert!(
            w[1] <= w[0],
            "cycle {}: {} dB after {} dB",
            c + 1,
            w[1],
            w[0]
        );
    }
    for (c, &p) in peaks.iter().enumerate().skip(ms(200.0) / CYCLE) {
        assert!((p - 6.0).abs() <= 0.01, "cycle {c}: {p} dB");
    }
}

// The soloed band's listen filter
// is not scaled: it drops the gain (`solo_listen_band`), so a Depth
// change re-sends the band, `set_band` re-derives the same listen band and
// the soloed output stays bit-identical to an instance whose scale never
// moved.
#[test]
fn solo_listen_band_ignores_gain_scale() {
    let (mut scaled, mut plain) = (Host::new(), Host::new());
    for host in [&scaled, &plain] {
        host.bell(1000.0, 12.0, 1.0);
        host.plugin
            .solo()
            .store(1, std::sync::atomic::Ordering::Relaxed);
    }
    let x = noise(SETTLE, 11);
    assert_eq!(bits(&scaled.run(&x)), bits(&plain.run(&x)));
    scaled.set("gain_scale", 0.25);
    let x = noise(SETTLE, 12);
    assert_eq!(bits(&scaled.run(&x)), bits(&plain.run(&x)));
}

// Settled, the inverted output is the
// bit-exact negation of the plain output: noise through SET5.
#[test]
fn settled_invert_is_the_bit_exact_negation() {
    let (mut inverted, mut plain) = (Host::new(), Host::new());
    inverted.set5();
    inverted.set("phase_invert", 1.0);
    plain.set5();
    let x = noise(SETTLE, 1);
    let (a, b) = (inverted.run(&x), plain.run(&x));
    assert_eq!(negated_bits(&a[N..]), bits(&b[N..]));
    // No ramp: the negation holds from sample 0.
    assert_eq!(negated_bits(&a[..N]), bits(&b[..N]), "no ramp first");
}

// At 44.1, 48 and 96 kHz, in host
// blocks of 37 samples, a toggle acts from sample 0 of the block that carries
// it: before it the output is a plain instance's bit for bit, from it the
// bit-exact negation; toggled back, the plain output again from that block's
// first sample. A ramp of any length fails the first sample.
#[test]
fn invert_toggle_acts_from_sample_0_of_its_block_at_every_rate() {
    for fs in [44_100.0, 48_000.0, 96_000.0] {
        let (mut a, mut b) = (Host::at(fs), Host::at(fs));
        for host in [&a, &b] {
            host.bell(1000.0, 6.0, 1.0);
        }
        let mut at = 0;
        let mut next = |len: usize| {
            let x = sine(at..at + len, fs);
            at += len;
            x
        };
        let x = next(SETTLE + 11);
        assert_eq!(bits(&a.run_in(&x, 37)), bits(&b.run_in(&x, 37)), "{fs}");
        a.set("phase_invert", 1.0);
        let x = next(SETTLE);
        let (on, plain) = (a.run_in(&x, 37), b.run_in(&x, 37));
        assert_ne!(on[0], 0.0, "{fs}: the first sample tells");
        assert_eq!(negated_bits(&on), bits(&plain), "{fs}: inverted from j = 0");
        a.set("phase_invert", 0.0);
        let x = next(SETTLE);
        let (off, plain) = (a.run_in(&x, 37), b.run_in(&x, 37));
        assert_ne!(off[0], 0.0, "{fs}: the first sample tells");
        assert_eq!(bits(&off), bits(&plain), "{fs}: plain from j = 0");
    }
}

// Phase Invert on and Bypass settled: the
// dry input passes bit for bit (the invert belongs to the processed path).
#[test]
fn invert_with_settled_bypass_is_bit_exact_dry() {
    let mut host = Host::new();
    host.bell(1000.0, 12.0, 1.0);
    host.set("output_gain", -6.0);
    host.set("phase_invert", 1.0);
    host.run(&noise(SETTLE, 2));
    host.set("bypass", 1.0);
    // The 50 ms fade (2400 samples) first.
    host.run(&noise(BYPASS_N, 3));
    let x = noise(SETTLE, 4);
    assert_eq!(bits(&host.run(&x)), bits(&x));
}

// The three
// parameters are host parameters with stable ids after `bypass` (the backend
// watches all 413, its `const _`); Auto Gain being heard adds no parameter, and the nine
// dynamics parameters per band sit after each band's Slope (Sidechain after them).
#[test]
fn the_413_parameter_ids_unchanged() {
    let host = Host::new();
    let ids: Vec<String> = host
        .plugin
        .params()
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    assert_eq!(ids.len(), 413);
    assert_eq!(
        ids[408..],
        [
            "output_gain",
            "bypass",
            "gain_scale",
            "phase_invert",
            "auto_gain"
        ]
    );
}

/// Loads `state` into `host` as nice-plug 0.4.2 does
/// (`src/wrapper/state.rs:134-205`): `filter_state`, then every id present
/// set to its plain value, then the persisted fields. Absent ids keep their
/// current value.
fn load_state(host: &Host, mut state: PluginState) {
    <SauceEq as Plugin>::filter_state(&mut state);
    for (id, value) in &state.params {
        let plain = match value {
            ParamValue::F32(v) => *v,
            ParamValue::I32(v) => *v as f32,
            ParamValue::Bool(v) => f32::from(u8::from(*v)),
            ParamValue::String(_) => panic!("{id}: no enum params"),
        };
        host.set(id, plain);
    }
    host.plugin.params().deserialize_fields(&state.fields);
}

/// A state as saved before this task: SET5's band 2 (Bell 120 Hz +3 dB), no
/// `gain_scale` / `phase_invert` / `auto_gain`, and the old UI map holding
/// the three under their former keys.
fn old_state() -> PluginState {
    let mut params = BTreeMap::new();
    params.insert("band_used_2".to_owned(), ParamValue::Bool(true));
    params.insert("band_gain_2".to_owned(), ParamValue::F32(3.0));
    params.insert("band_freq_2".to_owned(), ParamValue::F32(120f32.log2()));
    params.insert("bypass".to_owned(), ParamValue::Bool(false));
    let ui = r#"{"gain_scale":0.5,"phase_invert":1.0,"auto_gain":1.0,"metering":0.0}"#;
    PluginState {
        version: "0.1.0".to_owned(),
        params,
        fields: BTreeMap::from([("ui".to_owned(), ui.to_owned())]),
    }
}

// Approval item 1 / spec item 4 — an old project or preset loaded into a
// *live* instance whose Depth is 50 % and Phase Invert on: the three
// parameters return to their defaults (`SauceEq::filter_state`) and the stale
// UI-map keys are ignored, so the audio equals a fresh instance's loaded with
// the same state.
#[test]
fn old_state_into_a_live_instance_restores_the_defaults() {
    let (mut live, mut fresh) = (Host::new(), Host::new());
    live.set("gain_scale", 0.5);
    live.set("phase_invert", 1.0);
    live.set("auto_gain", 1.0);
    live.run(&noise(SETTLE, 9));
    load_state(&live, old_state());
    load_state(&fresh, old_state());
    live.plugin.reset();
    fresh.plugin.reset();
    let x = noise(SETTLE, 10);
    assert_eq!(bits(&live.run(&x)), bits(&fresh.run(&x)));
    let params = live.plugin.params();
    let map = params.param_map();
    let value = |id: &str| {
        let (_, ptr, _) = map.iter().find(|(i, _, _)| i == id).expect(id);
        // SAFETY: `ptr` points into `params`, alive for this call.
        unsafe { ptr.unmodulated_plain_value() }
    };
    assert_eq!(value("gain_scale"), 1.0);
    assert_eq!(value("phase_invert"), 0.0);
    assert_eq!(value("auto_gain"), 0.0);
}

/// The plain value of every host parameter of `host`, by id.
fn host_values(host: &Host) -> BTreeMap<String, f32> {
    let params = host.plugin.params();
    params
        .param_map()
        .into_iter()
        .map(|(id, ptr, _)| {
            // SAFETY: `ptr` points into `params`, alive for this call.
            (id, unsafe { ptr.unmodulated_plain_value() })
        })
        .collect()
}

/// `V040_PATCH`: the session in `fixtures/state-v0.4.0.json`, as SauceEQ 0.4.0 saved it —
/// band 1 Low Cut (shape 2) 40 Hz slope index 4; band 3 Bell (shape 0) 1 kHz +4 dB Q 1.5
/// slope index 2; band 5 High Shelf (shape 3) 8 kHz −3 dB Q 1; output gain −2 dB, Depth 0.8,
/// Auto Gain off, Phase invert off, Bypass off. A session from before the dynamics
/// parameters (0.1 … 0.5 add none of them), so it names none of the nine.
const V040_STATE: &[u8] = include_bytes!("fixtures/state-v0.4.0.json");

// A session saved by 0.4.0 opens with every band static, even in a live instance whose band 3
// is used and dynamic: the nine ids arrive at their defaults (`filter_state`), so the live
// instance ends up exactly where a fresh one loaded with the same session does — every id
// equal, band 3's nine at their literal defaults, the session's own values loaded (band 3
// gain +4 dB), and the same output for the same noise. The audio half bites: before the load
// band 3 plays dynamic (the engine reports its move, +9 dB on the loud noise, and the output
// differs from a static twin's); after it, band 3 reports nothing and plays static.
#[test]
fn v040_session_into_a_live_dynamic_instance_opens_static() {
    let (mut live, mut fresh) = (Host::new(), Host::new());
    live.band(3, 0, 2, 1000.0, 4.0, 1.5);
    for (id, plain) in [
        ("band_dyn_3", 1.0),
        ("band_range_3", 9.0),
        ("band_threshold_3", -50.0),
        ("band_auto_3", 0.0),
        ("band_det_free_3", 1.0),
        ("band_attack_3", 10.0),
        ("band_release_3", 90.0),
        ("band_det_low_3", 300f32.log2()),
        ("band_det_high_3", 3000f32.log2()),
    ] {
        live.set(id, plain);
    }
    let mut static_twin = Host::new();
    static_twin.band(3, 0, 2, 1000.0, 4.0, 1.5);
    let warm = noise(SETTLE, 41);
    assert_ne!(
        bits(&live.run(&warm)),
        bits(&static_twin.run(&warm)),
        "band 3 plays dynamic before the load"
    );
    let moved = live.plugin.dynamics_live().read(2).expect("band 3 reports");
    assert!(moved.move_db > 1.0, "band 3 boosts: {}", moved.move_db);
    let state = || serde_json::from_slice::<PluginState>(V040_STATE).expect("fixture parses");
    assert_eq!(state().version, "0.4.0");
    assert!(
        !state().params.contains_key("band_dyn_3"),
        "a pre-dynamics session"
    );
    load_state(&live, state());
    load_state(&fresh, state());
    live.plugin.reset();
    fresh.plugin.reset();
    let (live_values, fresh_values) = (host_values(&live), host_values(&fresh));
    assert_eq!(live_values.len(), 413);
    assert_eq!(
        live_values, fresh_values,
        "every id as a fresh instance loads it"
    );
    let band3 = [
        ("band_dyn_3", 0.0),
        ("band_auto_3", 1.0),
        ("band_range_3", -6.0),
        ("band_threshold_3", -30.0),
        ("band_attack_3", 50.0),
        ("band_release_3", 50.0),
        ("band_det_free_3", 0.0),
        ("band_det_low_3", 100f32.log2()),
        ("band_det_high_3", 10_000f32.log2()),
    ];
    for (id, want) in band3 {
        assert!(
            (live_values[id] - want).abs() <= 1e-6,
            "{id}: {}",
            live_values[id]
        );
    }
    assert_eq!(live_values["band_gain_3"], 4.0, "the fixture loaded");
    let x = noise(SETTLE, 42);
    assert_eq!(bits(&live.run(&x)), bits(&fresh.run(&x)));
    assert_eq!(live.plugin.dynamics_live().read(2), None, "band 3 static");
}

// --- Auto Gain heard -------------------------------------------------------------

/// FNV-1a (64-bit) over the bit patterns of `x`: a committed fingerprint of
/// an output, so a test can pin a path's samples without committing them.
fn fingerprint(x: &[f32]) -> u64 {
    x.iter()
        .flat_map(|v| v.to_bits().to_le_bytes())
        .fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
}

/// The C2 reference scenario: SET5 at Depth 75 % under noise, with an
/// output-gain step, an invert toggle (blocks of 60), a Bypass round trip, a
/// Depth step — all with Auto Gain off — then Auto Gain on with a band
/// change, then off again and an output-gain step. Returns the output while
/// Auto Gain was never on, and the output from 480 samples (its 10 ms ramp)
/// after it went off.
fn c2_reference_scenario() -> (Vec<f32>, Vec<f32>) {
    let mut host = Host::new();
    host.set5();
    host.set("gain_scale", 0.75);
    host.set("output_gain", -3.0);
    let mut never = host.run(&noise(SETTLE / 2, 31));
    host.set("phase_invert", 1.0);
    never.extend(host.run_in(&noise(SETTLE / 2, 32), 60));
    host.set("bypass", 1.0);
    never.extend(host.run(&noise(SETTLE / 4, 33)));
    host.set("bypass", 0.0);
    never.extend(host.run(&noise(SETTLE / 4, 34)));
    host.set("gain_scale", 1.25);
    never.extend(host.run(&noise(SETTLE / 2, 35)));
    host.set("auto_gain", 1.0);
    host.run(&noise(SETTLE / 4, 36));
    host.set("band_gain_3", 5.0);
    host.run(&noise(SETTLE / 4, 37));
    host.set("auto_gain", 0.0);
    let mut after = host.run(&noise(SETTLE / 4, 38)).split_off(N);
    host.set("output_gain", 2.0);
    after.extend(host.run_in(&noise(SETTLE / 2, 39), 100));
    (never, after)
}

// Auto Gain off, and off again once its ramp has settled, is the output of a
// plug-in without Auto Gain, bit for bit. The two fingerprints were first
// recorded by this test on a tree whose `process` never read `auto_gain`, before
// `lib.rs` changed (the commit that added this test left `lib.rs` untouched). Any intended change to the EQ's
// output (a dsp design, a smoother, a fade), to the plug-in's output path, to
// these helpers, to a dependency or to the toolchain / libm moves them. That
// commit's `lib.rs` will not build against a later tree, so re-record them from
// the current head: from then on this is a plain regression fingerprint, and the
// rule rests on the off factor being (gain × polarity) × 1.0f32, which is exact, and
// on `auto_gain_on_with_a_flat_eq_is_bit_identical_to_off`.
// Re-recorded once since (no `sauceeq-dsp` change): the scenario's output-gain steps (150 ms linear in amplitude, was 50 ms
// linear in dB), invert toggle (instant, was a 10 ms ramp) and Bypass round
// trip (50 ms, read before it steps, was 10 ms) move both outputs by design;
// Auto Gain is off in both (its factor exactly 1.0).
#[test]
fn auto_gain_off_and_settled_is_mains_output() {
    let (never, after) = c2_reference_scenario();
    let (a, b) = (fingerprint(&never), fingerprint(&after));
    println!("C2 fingerprints: never on {a:#018x}, after off {b:#018x}");
    assert_eq!(never.len(), 2 * SETTLE);
    assert_eq!(after.len(), SETTLE / 4 - N + SETTLE / 2);
    assert_eq!(a, 0xec6b_bb63_9b7c_32e7, "Auto Gain never on");
    assert_eq!(b, 0x0580_b5c6_1e8d_9325, "Auto Gain off and settled");
}

/// The Auto Gain offset for a 12 dB/oct Bell at 1 kHz, +12 dB, Q 1:
/// −4.19794509 dB (measured spread 3.7e-7 dB; the switch's render reads
/// −4.1979).
const BELL_12_OFFSET_DB: f64 = -4.197_945_09;
/// The same Bell at Depth 50 %: −1.84236532 dB
/// (measured spread 2.7e-7 dB; the datum −1.842365).
const BELL_12_GS50_OFFSET_DB: f64 = -1.842_365_32;
/// The tolerance against those offsets.
const OFFSET_TOL_DB: f64 = 5e-5;

/// Least-squares gain of `a` against `b`: Σ a·b / Σ b².
fn gain_of(a: &[f32], b: &[f32]) -> f64 {
    let (ab, bb) = a
        .iter()
        .zip(b)
        .fold((0.0f64, 0.0f64), |(ab, bb), (&x, &y)| {
            let (x, y) = (f64::from(x), f64::from(y));
            (ab + x * y, bb + y * y)
        });
    ab / bb
}

fn db(gain: f64) -> f64 {
    20.0 * gain.log10()
}

/// Asserts `a[j] = gain(j) · b[j]` within `tol` for every `j`.
fn assert_gain_within(a: &[f32], b: &[f32], gain: impl Fn(usize) -> f64, tol: f64, what: &str) {
    assert_eq!(a.len(), b.len(), "{what}: lengths");
    for (j, (&y, &x)) in a.iter().zip(b).enumerate() {
        let want = gain(j) * f64::from(x);
        assert!(
            (f64::from(y) - want).abs() <= tol,
            "{what} j {j}: {y} vs {want} (plain {x})"
        );
    }
}

/// Asserts the settled Auto Gain of `on` against `plain` is the offset
/// `offset_db` within [`OFFSET_TOL_DB`]; returns the linear gain.
fn assert_offset(on: &[f32], plain: &[f32], offset_db: f64, what: &str) -> f64 {
    let t = gain_of(on, plain);
    println!("{what}: Auto Gain {:.7} dB (want {offset_db})", db(t));
    assert!(
        (db(t) - offset_db).abs() <= OFFSET_TOL_DB,
        "{what}: {} dB vs {offset_db} dB",
        db(t)
    );
    t
}

/// The switch's ramp and its onset: two instances with the Bell of [`BELL_12_OFFSET_DB`]
/// under a steady 1 kHz sine at `fs`, Auto Gain switched in one of them. The
/// gain is the offset once settled; the ramp is linear in amplitude over
/// `n` samples (480 at 48 kHz; linear in amplitude fits to −148.7 dB, linear
/// in dB to −49.1 dB only). Its anchor, as measured (the change taking effect at sample i0 = 40960: 40960
/// unchanged, 40961 at 1/480 of the step, 41440 at all of it): sample i0 + k,
/// k = 0 … n, gets from + (to − from)·k/n — i0 keeps the old gain, i0 + 1
/// carries 1/n, i0 + n is the target, exactly from then on. Here i0 is the
/// first sample after the switch. Switching off mirrors it and is then the
/// plain output bit for bit (T = 1 exactly). No click: the largest sample step
/// stays within 1 % of the steady one (measured: ×0.994 on, ×1.000 off).
fn assert_switch_ramp(fs: f32, n: usize) {
    let (mut a, mut b) = (Host::at(fs), Host::at(fs));
    for host in [&a, &b] {
        host.bell(1000.0, 12.0, 1.0);
    }
    // 200 ms and a quarter cycle: the switch's first sample i0 lands on a
    // peak of the 1 kHz sine, so the anchor's gain at i0 is resolved.
    let settle = (0.2 * fs) as usize + (fs / 4000.0) as usize;
    let x = sine(0..settle, fs);
    let (before, _) = (a.run(&x), b.run(&x));
    let steady = max_step(&before[settle / 2..]);
    let nf = n as f64;

    a.set("auto_gain", 1.0);
    let x = sine(settle..settle + 3 * n, fs);
    let (on, plain) = (a.run(&x), b.run(&x));
    let t = assert_offset(&on[n..], &plain[n..], BELL_12_OFFSET_DB, "switch on");
    // The anchor: i0 unchanged (gain exactly 1, so bit for bit), i0 + 1 at
    // 1/n of the step, i0 + n at T.
    assert_eq!(on[0].to_bits(), plain[0].to_bits(), "on: i0 unchanged");
    let first = 1.0 + (t - 1.0) / nf;
    assert_gain_within(&on[1..2], &plain[1..2], |_| first, 1e-7, "on: i0 + 1");
    assert_gain_within(&on[n..=n], &plain[n..=n], |_| t, 1e-7, "on: i0 + n");
    let ramp = |k: usize| 1.0 + (t - 1.0) * k as f64 / nf;
    assert_gain_within(&on[..=n], &plain[..=n], ramp, 1e-6, "on");
    assert_gain_within(&on[n..], &plain[n..], |_| t, 1e-7, "on, at T");
    let mut joined = vec![before[settle - 1]];
    joined.extend_from_slice(&on);
    let step = max_step(&joined);
    println!("{fs} Hz switch on: max step {step:.6} vs steady {steady:.6}");
    assert!(step <= 1.01 * steady, "click on: {step} vs {steady}");

    a.set("auto_gain", 0.0);
    let x = sine(settle + 3 * n..settle + 6 * n, fs);
    let (off, plain) = (a.run(&x), b.run(&x));
    assert_gain_within(&off[..1], &plain[..1], |_| t, 1e-7, "off: i0 unchanged");
    let first = t + (1.0 - t) / nf;
    assert_gain_within(&off[1..2], &plain[1..2], |_| first, 1e-7, "off: i0 + 1");
    let ramp = |k: usize| t + (1.0 - t) * k as f64 / nf;
    assert_gain_within(&off[..=n], &plain[..=n], ramp, 1e-6, "off");
    assert_eq!(bits(&off[n..]), bits(&plain[n..]), "i0 + n on: exactly 1");
    let mut joined = vec![on[3 * n - 1]];
    joined.extend_from_slice(&off);
    let step = max_step(&joined);
    println!("{fs} Hz switch off: max step {step:.6} vs steady {steady:.6}");
    assert!(step <= 1.01 * steady, "click off: {step} vs {steady}");
}

#[test]
fn auto_gain_switch_ramp_48k_is_480_samples_linear_in_amplitude() {
    assert_switch_ramp(FS, 480);
}

// The law is analog (no sample rate, review condition C6), so the offset is
// the same at every rate; the ramp is 10 ms (C7).
#[test]
fn auto_gain_switch_ramp_44k1_is_441_samples() {
    assert_switch_ramp(44_100.0, 441);
}

#[test]
fn auto_gain_switch_ramp_96k_is_960_samples() {
    assert_switch_ramp(96_000.0, 960);
}

// The Depth datum: at Depth 50 % the +12 dB Bell is heard as +6 dB
// and the settled Auto Gain is −1.84236532 dB within 5e-5 (it would be the +12 dB Bell's −4.198 if the law
// read the gains before Depth).
#[test]
fn auto_gain_at_gain_scale_50_is_minus_1_842365_db() {
    let (mut a, mut b) = (Host::new(), Host::new());
    for host in [&a, &b] {
        host.bell(1000.0, 12.0, 1.0);
        host.set("gain_scale", 0.5);
    }
    a.set("auto_gain", 1.0);
    let x = sine(0..SETTLE, FS);
    let (on, plain) = (a.run(&x), b.run(&x));
    let tail = SETTLE - 4800..;
    assert_offset(
        &on[tail.clone()],
        &plain[tail],
        BELL_12_GS50_OFFSET_DB,
        "Depth 50 %",
    );
}

// The Bell disabled while Auto Gain is on: the gain returns to exactly 1 over
// 480 samples from the change, linear in amplitude, sample i0 + k at k/480
// (measured: linear in amplitude over 480 samples from the onset fits to
// −145.7 dB; the 960 or after-the-fade alternatives at −26.3 / −18.5 dB).
// Asserted on the gain, not the mix: both instances fade the band the same
// way (the band fade is 10 ms).
#[test]
fn auto_gain_band_disabled_while_on_ramps_to_exactly_1_in_480_samples() {
    let (mut a, mut b) = (Host::new(), Host::new());
    for host in [&a, &b] {
        host.bell(1000.0, 12.0, 1.0);
    }
    a.set("auto_gain", 1.0);
    // The change's first sample i0 on a peak of the sine (a quarter cycle
    // after 200 ms), so the anchor's gain at i0 is resolved.
    let i0 = SETTLE + CYCLE / 4;
    let x = sine(0..i0, FS);
    let (on, plain) = (a.run(&x), b.run(&x));
    let tail = SETTLE - 4800..SETTLE;
    let t = assert_offset(
        &on[tail.clone()],
        &plain[tail],
        BELL_12_OFFSET_DB,
        "B1 before",
    );

    for host in [&a, &b] {
        host.set("band_enabled_1", 0.0);
    }
    let x = sine(i0..i0 + 3 * N, FS);
    let (on, plain) = (a.run(&x), b.run(&x));
    // The anchor (as the switch): the change's first sample
    // i0 keeps T, i0 + 1 carries 1/N of the step back to 1, i0 + N is 1.
    assert_gain_within(&on[..1], &plain[..1], |_| t, 1e-7, "B1: i0 unchanged");
    let first = t + (1.0 - t) / N as f64;
    assert_gain_within(&on[1..2], &plain[1..2], |_| first, 1e-7, "B1: i0 + 1");
    let ramp = |k: usize| t + (1.0 - t) * k as f64 / N as f64;
    assert_gain_within(&on[..=N], &plain[..=N], ramp, 1e-6, "B1");
    assert_eq!(
        bits(&on[N..]),
        bits(&plain[N..]),
        "T = 1 exactly from i0 + N"
    );
}

// --- Event order on the return from Bypass ----------------------------------------
//
// None of these orders is measured: every expectation is inferred from the rule
// measured for a step in Bypass (the processed path returns at its settings when Bypass ends
// from fully dry) and the running ramp's law. Flat EQ, a constant input, 48 kHz.

/// The constant input of the event-order tests.
const DC: f32 = 0.5;

/// The crossfade weight w = wet / N of each sample (read before it steps), from `wet` at the first sample, over `segments` of (samples, Bypass
/// on).
fn fade_weights(mut wet: usize, segments: &[(usize, bool)]) -> Vec<f64> {
    let mut w = Vec::new();
    for &(len, bypass) in segments {
        let target = if bypass { 0 } else { BYPASS_N };
        for _ in 0..len {
            w.push(wet as f64 / BYPASS_N as f64);
            if wet < target {
                wet += 1;
            } else if wet > target {
                wet -= 1;
            }
        }
    }
    w
}

/// Asserts that the processed path's gain p = (y − (1 − w)·x) / (w·x) of each
/// sample of `y` (input [`DC`], weights `w`) is `want(i)`, within 1e-6 where
/// w ≥ 0.5 and 5e-7 / w below (f32's rounding of the mix, divided by w); at
/// w = 0 the output is the input bit for bit.
fn assert_processed(y: &[f32], w: &[f64], want: impl Fn(usize) -> f64, what: &str) {
    assert_eq!(y.len(), w.len(), "{what}: lengths");
    for (i, (&y, &w)) in y.iter().zip(w).enumerate() {
        if w == 0.0 {
            assert_eq!(y.to_bits(), DC.to_bits(), "{what}: dry at {i}");
            continue;
        }
        let x = f64::from(DC);
        let p = (f64::from(y) / x - (1.0 - w)) / w;
        let tol = if w >= 0.5 { 1e-6 } else { 5e-7 / w };
        let want = want(i);
        assert!(
            (p - want).abs() <= tol,
            "{what}: sample {i} (w {w}): processed gain {p} vs {want}"
        );
    }
}

/// A flat 48 kHz host resting at 0 dB in settled Bypass (the crossfade into
/// it run out).
fn settled_in_bypass() -> Host {
    let mut host = Host::new();
    host.run(&[DC; SETTLE]);
    host.set("bypass", 1.0);
    host.run(&[DC; BYPASS_N + BLOCK]);
    host
}

/// The factor `k` samples into a ramp from `from` to `to` over `m` samples.
fn ramp_at(from: f64, to: f64, m: usize, k: usize) -> f64 {
    from + (to - from) * (k.min(m) as f64 / m as f64)
}

/// dB → linear gain, in f64.
fn gain(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

// Event order (a), inferred:
// from settled Bypass, Output 0 → −12 dB and Bypass off in the same call: the
// change is retargeted, then settled, so the processed path returns at −12 dB:
// its gain is G1 from the return's second sample on (the first has weight 0).
#[test]
fn output_change_and_bypass_off_in_one_call_return_at_the_target() {
    let mut host = settled_in_bypass();
    host.set("output_gain", -12.0);
    host.set("bypass", 0.0);
    let len = BYPASS_N + 1000;
    let y = host.run(&vec![DC; len]);
    let w = fade_weights(0, &[(len, false)]);
    assert_processed(&y, &w, |_| gain(-12.0), "same call");
}

// Event order (b), inferred:
// Bypass off in the middle of the fade into it (w > 0) while the Output ramp
// runs: nothing settles, and the processed path goes on along the running
// ramp, 0 → −12 dB over M = 7199 (x 0.75, d = 0; l.688), from + Δ·k/M within
// 1e-6. Output step at 0, Bypass on at 1000, off at 2200 (w = 0.5 there).
#[test]
fn bypass_off_mid_fade_keeps_the_running_ramp() {
    let mut host = Host::new();
    host.run(&[DC; SETTLE]);
    host.set("output_gain", -12.0);
    let mut y = host.run(&[DC; 1000]);
    host.set("bypass", 1.0);
    y.extend(host.run(&[DC; 1200]));
    host.set("bypass", 0.0);
    y.extend(host.run(&vec![DC; OUTPUT_M + 1000]));
    let w = fade_weights(
        BYPASS_N,
        &[(1000, false), (1200, true), (OUTPUT_M + 1000, false)],
    );
    assert_eq!(w[2200], 0.5);
    assert_processed(
        &y,
        &w,
        |k| ramp_at(1.0, gain(-12.0), OUTPUT_M, k),
        "mid-fade",
    );
}

// Event order (c), inferred:
// Bypass off at sample b, then Output 0 → +12 dB at b + 1 (two calls): the
// return is settled at the old level (b is dry, weight 0), and from b + 1 the
// processed path ramps over the new step's M = 7198 (x 2.98, d = 1; l.813):
// the old level at b + 1 (k = 0), from + Δ·k/M after, exactly +12 dB from
// b + 1 + M and not before.
#[test]
fn bypass_off_then_output_change_ramps_over_the_new_m() {
    let mut host = settled_in_bypass();
    host.set("bypass", 0.0);
    let mut y = host.run(&[DC; 1]);
    host.set("output_gain", 12.0);
    let m = 7198;
    y.extend(host.run(&vec![DC; m + 1000]));
    let w = fade_weights(0, &[(1 + m + 1000, false)]);
    let target = gain(12.0);
    assert_processed(
        &y,
        &w,
        |i| ramp_at(1.0, target, m, i.saturating_sub(1)),
        "b then b + 1",
    );
    // One sample before the target it still moves (a ramp of M − 1 would be
    // there); at b + 1 + M it is the target's f32, the processed path alone.
    let target_f32 = util::db_to_gain(12.0);
    assert!(f64::from(y[m] / DC) < f64::from(target_f32) - 1e-4);
    assert_eq!(y[1 + m].to_bits(), (DC * target_f32).to_bits());
}

// Event order (d), inferred:
// Bypass on again inside the fade-in and off again before w reaches 0: no
// second settle. From settled Bypass, Output 0 → −12 dB there, Bypass off
// (the first settle: −12 dB from the return), Output → 0 dB 600 samples into
// the fade-in (a ramp over M = 7199, x 0.75; l.689), Bypass on 400 samples
// later (w = 1000/N) and off 500 samples after that (w = 500/N): the
// processed path stays on that ramp.
#[test]
fn bypass_toggled_inside_the_fade_in_settles_once() {
    let mut host = settled_in_bypass();
    host.set("output_gain", -12.0);
    host.run(&[DC; 1000]);
    host.set("bypass", 0.0);
    let mut y = host.run(&[DC; 600]);
    host.set("output_gain", 0.0);
    y.extend(host.run(&[DC; 400]));
    host.set("bypass", 1.0);
    y.extend(host.run(&[DC; 500]));
    host.set("bypass", 0.0);
    y.extend(host.run(&vec![DC; OUTPUT_M + BYPASS_N]));
    let w = fade_weights(
        0,
        &[(1000, false), (500, true), (OUTPUT_M + BYPASS_N, false)],
    );
    assert_eq!(w[1500], 500.0 / BYPASS_N as f64);
    let g1 = gain(-12.0);
    assert_processed(
        &y,
        &w,
        |i| {
            if i < 600 {
                g1
            } else {
                ramp_at(g1, 1.0, OUTPUT_M, i - 600)
            }
        },
        "toggled inside the fade-in",
    );
}

// `reset` settles the Output Level
// ramp at its target: an instance reset 1000 samples into a 0 → −12 dB ramp
// plays exactly as one that sat at −12 dB, from the first sample after the
// reset (both EQs restart from rest).
#[test]
fn output_reset_mid_ramp_settles_at_the_target() {
    let (mut a, mut c) = (Host::new(), Host::new());
    c.set("output_gain", -12.0);
    for host in [&mut a, &mut c] {
        host.bell(1000.0, 6.0, 1.0);
        host.run(&noise(SETTLE, 63));
    }
    a.set("output_gain", -12.0);
    let x = noise(1000, 64);
    assert_ne!(bits(&a.run(&x)), bits(&c.run(&x)), "a is mid-ramp");
    a.plugin.reset();
    c.plugin.reset();
    let x = noise(SETTLE, 65);
    assert_eq!(bits(&a.run(&x)), bits(&c.run(&x)), "settled at −12 dB");
}

// The Bypass fade and the Output Level ramp count samples, not calls: the same
// changes (Bypass on with a −6 → −12 dB step on one sample, Bypass off later)
// through `process` in blocks of 1, 37, 64 and 1000 give the same output bit
// for bit, so a host that stops calling `process` freezes both counters and
// resumes them where they were. Bypass off at 3000 is from fully dry (the fade
// ran out at 2400): the Output ramp settles there, so from the end of the fade
// back (5400) the output is the input at −12 dB bit for bit, where the ramp
// (7199 samples from 0) would still run. Bypass off at 1500 is mid-fade: the
// ramp keeps counting samples. Latency stays 0: a unit impulse on the first
// sample of the block that engages Bypass leaves on that sample (processed
// weight 1, no lookahead) and nothing follows it.
#[test]
fn bypass_fade_and_output_ramp_count_samples_not_calls() {
    let mut x = noise(3000 + 8000, 66);
    x[..64].fill(0.0);
    x[0] = 1.0;
    for off_at in [3000, 1500] {
        let mut outputs = Vec::new();
        for block in [1, 37, 64, 1000] {
            let mut host = Host::new();
            host.set("output_gain", -6.0);
            host.run_in(&noise(SETTLE, 67), block);
            host.set("bypass", 1.0);
            host.set("output_gain", -12.0);
            let mut y = host.run_in(&x[..off_at], block);
            host.set("bypass", 0.0);
            y.extend(host.run_in(&x[off_at..], block));
            outputs.push(y);
        }
        let minus_6 = outputs[0][0];
        assert!(
            (minus_6 - 0.501_187_2).abs() <= 1e-6,
            "impulse at j = 0: {minus_6}"
        );
        assert!(
            outputs[0][1..64].iter().all(|&s| s == 0.0),
            "nothing follows"
        );
        for (y, block) in outputs[1..].iter().zip([37, 64, 1000]) {
            assert_eq!(
                bits(y),
                bits(&outputs[0]),
                "Bypass off at {off_at}: blocks of {block}"
            );
        }
        let back = off_at + BYPASS_N;
        let at_minus_12: Vec<f32> = x[back..]
            .iter()
            .map(|&s| s * util::db_to_gain(-12.0))
            .collect();
        let settled = bits(&outputs[0][back..]) == bits(&at_minus_12);
        assert_eq!(settled, off_at == 3000, "Bypass off at {off_at}: settled");
    }
}

// `reset` ends the Bypass fade:
// reset 1000 samples into the fade into Bypass, the output is the dry input
// from the first sample after it; reset 1000 samples into the fade back, it is
// the processed output of an instance that was never bypassed (both reset at
// the same point, so both EQs restart from rest).
#[test]
fn reset_ends_the_bypass_fade() {
    let (mut a, mut never) = (Host::new(), Host::new());
    for host in [&mut a, &mut never] {
        host.bell(1000.0, 12.0, 1.0);
        host.set("output_gain", -6.0);
        host.run(&noise(SETTLE, 68));
    }
    a.set("bypass", 1.0);
    a.run(&noise(1000, 69));
    a.plugin.reset();
    let x = noise(BYPASS_N, 70);
    assert_eq!(bits(&a.run(&x)), bits(&x), "dry from the reset");

    a.set("bypass", 0.0);
    a.run(&noise(1000, 71));
    never.run(&noise(1000, 71));
    a.plugin.reset();
    never.plugin.reset();
    let x = noise(SETTLE, 72);
    assert_eq!(
        bits(&a.run(&x)),
        bits(&never.run(&x)),
        "processed from the reset"
    );
}

// Block-rate automation: the Bell's
// gain automated 0 → +12 dB, a new value every 64-sample block for 200 ms,
// with Auto Gain on: the gain chases the law in 10 ms segments, evaluated at
// most every R samples. The output stays finite, the gain never steps
// (sample to sample it moves less than 1e-3, where one evaluation's change is
// about 1e-2), no sample step exceeds the settled output's largest, and the
// gain lands on the measured offset for the final Bell.
#[test]
fn block_rate_band_automation_is_continuous_and_lands_on_the_law() {
    let (mut a, mut b) = (Host::new(), Host::new());
    for host in [&a, &b] {
        host.bell(1000.0, 0.0, 1.0);
    }
    a.set("auto_gain", 1.0);
    let (mut on, mut plain) = (Vec::new(), Vec::new());
    let blocks = SETTLE / BLOCK;
    for k in 0..blocks {
        for host in [&a, &b] {
            host.set("band_gain_1", 12.0 * k as f32 / (blocks - 1) as f32);
        }
        let x = sine(k * BLOCK..(k + 1) * BLOCK, FS);
        on.extend(a.run(&x));
        plain.extend(b.run(&x));
    }
    let x = sine(SETTLE..2 * SETTLE, FS);
    let (settled, settled_plain) = (a.run(&x), b.run(&x));
    assert!(on.iter().chain(&settled).all(|s| s.is_finite()));
    let tail = SETTLE - 4800..;
    assert_offset(
        &settled[tail.clone()],
        &settled_plain[tail],
        BELL_12_OFFSET_DB,
        "after automation",
    );
    let gains: Vec<(usize, f64)> = on
        .iter()
        .zip(&plain)
        .enumerate()
        .filter(|(_, (_, p))| p.abs() > 0.05)
        .map(|(j, (&y, &p))| (j, f64::from(y) / f64::from(p)))
        .collect();
    for w in gains.windows(2) {
        let ((j0, g0), (j1, g1)) = (w[0], w[1]);
        if j1 == j0 + 1 {
            assert!((g1 - g0).abs() < 1e-3, "gain step at {j1}: {g0} → {g1}");
        }
    }
    let steady = max_step(&settled[SETTLE - 4800..]);
    let step = max_step(&on);
    println!("automation: max step {step:.6} vs settled {steady:.6}");
    assert!(step <= steady, "click: {step} vs {steady}");
}

// A flat EQ gives exactly T = 1, so
// with Auto Gain on (and toggled) the output is the Auto-Gain-off output bit
// for bit, through the output-gain and invert ramps and a Bypass round trip:
// a Bell at 0 dB, an All Pass (shape 9), a +12 dB Bell disabled, a Low Shelf
// at 0 dB under Depth 150 %; then with no band at all.
#[test]
fn auto_gain_on_with_a_flat_eq_is_bit_identical_to_off() {
    let (mut a, mut b) = (Host::new(), Host::new());
    for host in [&a, &b] {
        host.band(1, 0, 2, 1000.0, 0.0, 1.0);
        host.band(2, 9, 2, 2000.0, 0.0, 1.0);
        host.band(3, 0, 2, 500.0, 12.0, 1.0);
        host.set("band_enabled_3", 0.0);
        host.band(4, 1, 2, 200.0, 0.0, 0.7);
        host.set("gain_scale", 1.5);
        host.set("output_gain", -4.0);
    }
    a.set("auto_gain", 1.0);
    let x = noise(SETTLE, 41);
    assert_eq!(bits(&a.run(&x)), bits(&b.run(&x)), "on, flat");
    for host in [&a, &b] {
        host.set("phase_invert", 1.0);
    }
    a.set("auto_gain", 0.0);
    let x = noise(SETTLE / 4, 42);
    assert_eq!(bits(&a.run_in(&x, 60)), bits(&b.run_in(&x, 60)), "off");
    a.set("auto_gain", 1.0);
    for host in [&a, &b] {
        host.set("bypass", 1.0);
    }
    let x = noise(SETTLE / 4, 43);
    assert_eq!(bits(&a.run(&x)), bits(&b.run(&x)), "bypass");
    for host in [&a, &b] {
        host.set("bypass", 0.0);
        for n in 1..=4 {
            host.set(&format!("band_used_{n}"), 0.0);
        }
    }
    let x = noise(SETTLE, 44);
    assert_eq!(bits(&a.run(&x)), bits(&b.run(&x)), "no band");
}

// Inferred (Bypass with Auto Gain is unmeasured): in settled Bypass the law follows the bands and
// the ramp keeps time: with the Bell changed +12 → +6 dB and Auto Gain's ramp
// run out during Bypass, the output after Bypass ends is bit for bit an
// instance's that was at +6 dB before Bypass (both restart the EQ from rest
// on re-enable). And Auto Gain switched off during settled Bypass has finished
// its ramp when Bypass ends. Bypass is entered for its 50 ms fade
// (`BYPASS_N`). A 0 → −12 dB Output Level step made in settled Bypass is at its
// target when Bypass ends, as measured (the ramp settles on the return from
// fully dry); held there for M + 1 samples, as here, it is too.
#[test]
fn auto_gain_law_and_ramp_keep_time_in_settled_bypass() {
    let (mut a, mut c, mut off) = (Host::new(), Host::new(), Host::new());
    a.bell(1000.0, 12.0, 1.0);
    c.bell(1000.0, 6.0, 1.0);
    off.bell(1000.0, 12.0, 1.0);
    for host in [&a, &c] {
        host.set("auto_gain", 1.0);
    }
    let x = noise(SETTLE, 51);
    for host in [&mut a, &mut c, &mut off] {
        host.run(&x);
        host.set("bypass", 1.0);
        host.run(&noise(BYPASS_N, 52));
    }
    a.set("band_gain_1", 6.0);
    let x = noise(2 * N, 53);
    assert_eq!(bits(&a.run(&x)), bits(&x), "settled bypass is dry");
    c.run(&x);
    for host in [&a, &c] {
        host.set("bypass", 0.0);
    }
    let x = noise(SETTLE, 54);
    assert_eq!(bits(&a.run(&x)), bits(&c.run(&x)), "law kept up in bypass");

    // Switched off in settled bypass: after 2N samples there, unity.
    let mut was_on = Host::new();
    was_on.bell(1000.0, 12.0, 1.0);
    was_on.set("auto_gain", 1.0);
    was_on.run(&noise(SETTLE, 51));
    was_on.set("bypass", 1.0);
    was_on.run(&noise(BYPASS_N, 52));
    was_on.set("auto_gain", 0.0);
    let x = noise(2 * N, 55);
    assert_eq!(bits(&was_on.run(&x)), bits(&off.run(&x)));
    for host in [&was_on, &off] {
        host.set("bypass", 0.0);
    }
    let x = noise(SETTLE, 56);
    assert_eq!(
        bits(&was_on.run(&x)),
        bits(&off.run(&x)),
        "ramp ran in bypass"
    );

    // The Output Level in settled bypass: `stepped` goes 0 → −12 dB there;
    // `held` was at −12 dB before Bypass.
    let (mut stepped, mut held) = (Host::new(), Host::new());
    held.set("output_gain", -12.0);
    for host in [&mut stepped, &mut held] {
        host.bell(1000.0, 12.0, 1.0);
        host.run(&noise(SETTLE, 57));
        host.set("bypass", 1.0);
        host.run(&noise(BYPASS_N, 58));
    }
    stepped.set("output_gain", -12.0);
    let x = noise(OUTPUT_M + 1, 59);
    assert_eq!(bits(&stepped.run(&x)), bits(&x), "dry while it ramps");
    held.run(&x);
    for host in [&stepped, &held] {
        host.set("bypass", 0.0);
    }
    let x = noise(SETTLE, 60);
    assert_eq!(
        bits(&stepped.run(&x)),
        bits(&held.run(&x)),
        "output level at its target on the return"
    );
}

// `reset` evaluates the law for the
// current bands (switch on) and settles the ramp: a Bell changed +12 → +6 dB
// just before `reset` plays exactly as an instance reset at +6 dB, with no
// ramp after the reset.
#[test]
fn auto_gain_reset_evaluates_and_settles() {
    let (mut a, mut c) = (Host::new(), Host::new());
    a.bell(1000.0, 12.0, 1.0);
    c.bell(1000.0, 6.0, 1.0);
    for host in [&mut a, &mut c] {
        host.set("auto_gain", 1.0);
        host.run(&noise(SETTLE, 61));
    }
    a.set("band_gain_1", 6.0);
    a.plugin.reset();
    c.plugin.reset();
    let x = noise(SETTLE, 62);
    assert_eq!(bits(&a.run(&x)), bits(&c.run(&x)));
}
