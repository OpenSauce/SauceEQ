//! The dynamic parameters through `Plugin::process`: every block they reach the engine, and
//! each band's movement is published for the editor (`SauceEq::dynamics_live`).
//!
//! Each test drives the plug-in as a host does (parameters written as nice-plug's wrapper
//! writes a host change, `ParamPtr::_internal_set_normalized_value`, then
//! `_internal_update_smoother`; nice-plug 0.4.2 `src/wrapper/clap/wrapper.rs:919`) and, beside
//! it, a twin `EqProcessor` driven directly with `set_band` / `set_dynamics` /
//! `set_dynamic_depth` and the same input in the same block sizes. The twin's dynamics are
//! literal `Dynamics` values the test chose, never the plug-in's own derivation; its bands come
//! from a mirror `SauceEqParams` that receives the same host writes. Output Level 0 dB, Phase
//! Invert and Auto Gain off and Bypass settled off make the plug-in's output the EQ's, bit for
//! bit.

use std::f64::consts::TAU;

use nice_plug::context::process::SendEventError;
use nice_plug::prelude::*;
use sauceeq_dsp::band::{BandParams, Dynamics, MAX_BANDS};
use sauceeq_dsp::process::EqProcessor;
use sauceeq_dsp::units::q::q_to_normalized;
use sauceeq_plugin::{SauceEq, SauceEqParams};
use sauceeq_ui::backend::DynamicsLive;

const FS: f32 = 48_000.0;
/// The block sizes the runs cycle through: whole 64-sample blocks and the split blocks a host
/// sends around a parameter change (`SAMPLE_ACCURATE_AUTOMATION`). Sum 320.
const BLOCKS: [usize; 7] = [64, 64, 37, 27, 64, 50, 14];
/// The Bypass crossfade at 48 kHz: 50 ms.
const BYPASS_N: usize = 2400;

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

/// A host parameter write, as nice-plug's wrapper makes it.
fn write(params: &dyn Params, id: &str, plain: f32) {
    let map = params.param_map();
    let (_, ptr, _) = map.iter().find(|(i, _, _)| i == id).expect(id);
    // SAFETY: `ptr` points into `params`, alive for this call; nothing else touches the
    // parameters concurrently. These are the calls nice-plug's wrapper makes for a host change.
    unsafe {
        ptr._internal_set_normalized_value(ptr.preview_normalized(plain));
        ptr._internal_update_smoother(FS, false);
    }
}

/// An activated, reset stereo plug-in, and the mirror parameters the twins read bands from.
struct Host {
    plugin: SauceEq,
    mirror: SauceEqParams,
    context: Context,
}

impl Host {
    fn new() -> Self {
        let mut host = Self {
            plugin: SauceEq::starting_from(None),
            mirror: SauceEqParams::default(),
            context: Context(Transport::new(FS)),
        };
        host.activate(FS);
        host
    }

    /// `activate` at `fs` in stereo, then `reset`, as a host does.
    fn activate(&mut self, fs: f32) {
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
            max_buffer_size: 64,
            process_mode: ProcessMode::Realtime,
        };
        assert!(self.plugin.activate(&layout, &config, &mut Activate));
        self.plugin.reset();
    }

    /// Sets parameter `id` to the plain value `plain` on the plug-in and the mirror.
    fn set(&self, id: &str, plain: f32) {
        write(&*self.plugin.params(), id, plain);
        write(&self.mirror, id, plain);
    }

    /// Band slot `n` (1-based): shape, slope, frequency, gain and Q, used or not.
    fn band(&self, n: usize, used: bool, (shape, hz, db, q): (i32, f32, f32, f64)) {
        self.set(&format!("band_used_{n}"), f32::from(u8::from(used)));
        self.set(&format!("band_shape_{n}"), shape as f32);
        self.set(&format!("band_slope_{n}"), 2.0);
        self.set(&format!("band_freq_{n}"), hz.log2());
        self.set(&format!("band_gain_{n}"), db);
        self.set(&format!("band_q_{n}"), q_to_normalized(q) as f32);
    }

    /// Band slot `n`'s nine dynamics parameters to `d` (Dynamic on; `d.free` is `None`).
    fn dynamic(&self, n: usize, d: &Dynamics) {
        self.set(&format!("band_dyn_{n}"), 1.0);
        self.set(&format!("band_range_{n}"), d.range_db as f32);
        self.set(&format!("band_threshold_{n}"), d.threshold_db as f32);
        self.set(&format!("band_auto_{n}"), f32::from(u8::from(d.auto)));
        self.set(&format!("band_attack_{n}"), d.attack_pct as f32);
        self.set(&format!("band_release_{n}"), d.release_pct as f32);
        self.set(&format!("band_det_free_{n}"), 0.0);
    }

    /// One host block: `input` on both channels through `process`; the left channel after
    /// checking the right one is identical.
    fn block(&mut self, input: &[f32]) -> Vec<f32> {
        let (mut l, mut r) = (input.to_vec(), input.to_vec());
        let mut aux = AuxiliaryBuffers {
            inputs: &mut [],
            outputs: &mut [],
        };
        let mut buffer = Buffer::default();
        // SAFETY: `l` and `r` are `input.len()` samples long, outlive `buffer` and are reached
        // only through it until it drops — the contract nice-plug's wrappers uphold.
        unsafe { buffer.set_slices(input.len(), |slices| *slices = vec![&mut l, &mut r]) };
        self.plugin
            .process(&mut buffer, &mut aux, &mut self.context);
        drop(buffer);
        assert_eq!(bits(&l), bits(&r), "both channels identical");
        l
    }

    /// Band slot `i`'s (0-based) published values, as bits.
    fn published(&self, i: usize) -> Option<[u64; 3]> {
        live_bits(self.plugin.dynamics_live().read(i))
    }
}

/// A twin engine: driven directly with the calls the plug-in is expected to make.
struct Twin {
    eq: EqProcessor,
    sent: [Option<BandParams>; MAX_BANDS],
    /// The dynamics the test gives the twin, per slot; sent when they change.
    dynamics: [Option<Dynamics>; MAX_BANDS],
    sent_dyn: [Option<Dynamics>; MAX_BANDS],
    /// Depth for the static gains and the moves.
    depth: f64,
}

impl Twin {
    fn new(depth: f64) -> Self {
        let mut eq = EqProcessor::new(f64::from(FS), 2);
        eq.reset();
        Self {
            eq,
            sent: [None; MAX_BANDS],
            dynamics: [None; MAX_BANDS],
            sent_dyn: [None; MAX_BANDS],
            depth,
        }
    }

    /// One block: the mirror's bands (Depth-scaled, changes only), the twin's dynamics
    /// (changes only), Depth, then `input` on both channels; the left channel.
    fn block(&mut self, mirror: &SauceEqParams, input: &[f32]) -> Vec<f32> {
        self.sync(mirror);
        let (mut l, mut r) = (input.to_vec(), input.to_vec());
        self.eq.process(&mut [&mut l, &mut r]);
        l
    }

    /// The host's `reset`: the bands and dynamics handed over, then the engine reset.
    fn reset(&mut self, mirror: &SauceEqParams) {
        self.sync(mirror);
        self.eq.reset();
    }

    /// The mirror's bands, the twin's dynamics (changes only) and Depth to the engine.
    fn sync(&mut self, mirror: &SauceEqParams) {
        for i in 0..MAX_BANDS {
            let band = mirror
                .band_used(i)
                .then(|| mirror.band(i).with_gain_scale(self.depth));
            if band != self.sent[i] {
                self.eq.set_band(i, band);
                self.sent[i] = band;
            }
            if self.dynamics[i] != self.sent_dyn[i] {
                self.eq.set_dynamics(i, self.dynamics[i]);
                self.sent_dyn[i] = self.dynamics[i];
            }
        }
        self.eq.set_dynamic_depth(self.depth);
    }

    /// Band slot `i`'s state as the engine reports it, as bits.
    fn state(&self, i: usize) -> Option<[u64; 3]> {
        self.eq
            .dynamic_state(i)
            .map(|r| [r.move_db, r.level_db, r.threshold_db].map(f64::to_bits))
    }
}

fn bits(x: &[f32]) -> Vec<u32> {
    x.iter().map(|v| v.to_bits()).collect()
}

fn live_bits(live: Option<DynamicsLive>) -> Option<[u64; 3]> {
    live.map(|l| [l.move_db, l.level_dbfs, l.threshold_dbfs].map(f64::to_bits))
}

/// The move of published `bits`.
fn move_of(bits: Option<[u64; 3]>) -> Option<f64> {
    bits.map(|b| f64::from_bits(b[0]))
}

/// Settings with attack 25 % and release 50 % (both exact through the host's normalised
/// value: 0.25 and 0.5 of 0 … 100), the detector following the band. Range ±15 dB and
/// threshold −40 dBFS are exact the same way (0.25 / 0.75 of −30 … +30, 0.5 of −80 … 0).
fn dyn_settings(range_db: f64, threshold_db: f64, auto: bool) -> Dynamics {
    Dynamics {
        range_db,
        threshold_db,
        auto,
        attack_pct: 25.0,
        release_pct: 50.0,
        free: None,
    }
}

/// Band 1: Bell 200 Hz +3 dB Q 1, manual threshold −40, range −15.
const BAND1: (i32, f32, f32, f64) = (0, 200.0, 3.0, 1.0);
/// Band 2: Bell 1 kHz 0 dB Q 2, Auto, range +15.
const BAND2: (i32, f32, f32, f64) = (0, 1000.0, 0.0, 2.0);
/// Band 3: High Shelf 5 kHz −2 dB Q 1, Auto, range −15.
const BAND3: (i32, f32, f32, f64) = (3, 5000.0, -2.0, 1.0);
/// Band 4: Bell 3 kHz +2 dB Q 1, static.
const BAND4: (i32, f32, f32, f64) = (0, 3000.0, 2.0, 1.0);

fn band1_dyn() -> Dynamics {
    dyn_settings(-15.0, -40.0, false)
}
fn band2_dyn() -> Dynamics {
    dyn_settings(15.0, -40.0, true)
}
fn band3_dyn() -> Dynamics {
    dyn_settings(-15.0, -40.0, true)
}

/// The moving set on `host`: bands 1–3 dynamic (2 and 3 Auto), band 4 static; `twins` get the
/// same dynamics. Checks the mirror derives exactly the twins' settings (the host values are
/// exact), so a twin mismatch later is the plug-in's.
fn moving_set(host: &Host, twins: &mut [&mut Twin]) {
    for (n, band, d) in [
        (1, BAND1, Some(band1_dyn())),
        (2, BAND2, Some(band2_dyn())),
        (3, BAND3, Some(band3_dyn())),
        (4, BAND4, None),
    ] {
        host.band(n, true, band);
        if let Some(d) = d {
            host.dynamic(n, &d);
        }
        assert_eq!(host.mirror.dynamics(n - 1), d, "band {n}'s host values");
        for twin in twins.iter_mut() {
            twin.dynamics[n - 1] = d;
        }
    }
}

/// Input samples `from .. from + len`: tones at 200 Hz, 1 kHz and 5 kHz (amplitude 0.2 each),
/// each gated on for half of its own period (4800, 7200 and 3000 samples), so the detectors keep
/// moving.
fn signal(from: usize, len: usize) -> Vec<f32> {
    (from..from + len)
        .map(|n| {
            let tone = |hz: f64, period: usize| {
                if n % period < period / 2 {
                    0.2 * (TAU * hz * n as f64 / f64::from(FS)).sin()
                } else {
                    0.0
                }
            };
            (tone(200.0, 4800) + tone(1000.0, 7200) + tone(5000.0, 3000)) as f32
        })
        .collect()
}

/// Runs `cycles` cycles of [`BLOCKS`] from sample `*at` on `host` and `twin`, checking each
/// block's output and every band's published values bit-equal to the twin's; calls `each` with
/// the published values of bands 1–3 after every block.
fn run_checked(
    host: &mut Host,
    twin: &mut Twin,
    at: &mut usize,
    cycles: usize,
    mut each: impl FnMut([Option<[u64; 3]>; 3]),
) {
    for _ in 0..cycles {
        for len in BLOCKS {
            let x = signal(*at, len);
            let got = host.block(&x);
            let want = twin.block(&host.mirror, &x);
            assert_eq!(bits(&got), bits(&want), "output at sample {at}");
            for i in 0..MAX_BANDS {
                assert_eq!(
                    host.published(i),
                    twin.state(i),
                    "band {} at sample {at}",
                    i + 1
                );
            }
            each([0, 1, 2].map(|i| host.published(i)));
            *at += len;
        }
    }
}

// Reported = engine: for 2 s of the gated tones, bands 1–3 dynamic (2 and 3 Auto), every
// block's output and every band's published (move, level, threshold) are bit-equal to a twin
// engine given the same bands, dynamics and Depth. The run is not vacuous: bands 1–3 move more
// than 1 dB, take more than 50 distinct values each (measured 69 / 526 / 368 with #49's skip
// and stride 2: the skip holds band 1 for ticks at a time), and Auto's threshold leaves the
// manual −40.
#[test]
fn reported_values_equal_the_engines_every_block() {
    let mut host = Host::new();
    let mut twin = Twin::new(1.0);
    moving_set(&host, &mut [&mut twin]);
    let mut at = 0;
    let mut moves: [Vec<f64>; 3] = Default::default();
    let mut auto_thresholds = Vec::new();
    run_checked(&mut host, &mut twin, &mut at, 300, |p| {
        for (m, b) in moves.iter_mut().zip(p) {
            m.extend(move_of(b));
        }
        if let Some(b) = p[1] {
            auto_thresholds.push(f64::from_bits(b[2]));
        }
    });
    for (n, m) in moves.iter().enumerate() {
        let mut distinct: Vec<u64> = m.iter().map(|v| v.to_bits()).collect();
        distinct.sort_unstable();
        distinct.dedup();
        assert!(
            distinct.len() > 50,
            "band {}: {} values",
            n + 1,
            distinct.len()
        );
        assert!(m.iter().any(|v| v.abs() > 1.0), "band {} moves", n + 1);
    }
    assert!(auto_thresholds.iter().any(|t| (t + 40.0).abs() > 1.0));
    assert!((4..MAX_BANDS).all(|i| host.published(i).is_none()));
}

// An automated Range change reaches the engine's band within one block: band 1's Range goes
// −15 → +15 dB as a host change before a split 40-sample block in the middle of the tone. That
// block's output and published values equal a twin given the new `Dynamics` at that block, and
// its output and band 1's move differ from a twin that kept the old one.
#[test]
fn an_automated_range_change_reaches_the_engine_within_one_block() {
    let mut host = Host::new();
    let (mut new, mut old) = (Twin::new(1.0), Twin::new(1.0));
    moving_set(&host, &mut [&mut new, &mut old]);
    let mut at = 0;
    // 1.25 s, then up to the middle of the 200 Hz tone's on-time (25 · 4800 + 1200 = 121 200).
    for len in std::iter::repeat_n(64, 121_200 / 64) {
        let x = signal(at, len);
        let got = host.block(&x);
        assert_eq!(bits(&got), bits(&new.block(&host.mirror, &x)));
        old.block(&host.mirror, &x);
        at += len;
    }
    assert_eq!(at, 121_152);
    let before = move_of(host.published(0)).expect("band 1 runs");
    assert!(before < -1.0, "band 1 cuts: {before}");
    host.set("band_range_1", 15.0);
    new.dynamics[0] = Some(dyn_settings(15.0, -40.0, false));
    assert_eq!(host.mirror.dynamics(0), new.dynamics[0]);
    let x = signal(at, 40);
    let got = host.block(&x);
    let (want, kept) = (new.block(&host.mirror, &x), old.block(&host.mirror, &x));
    assert_eq!(bits(&got), bits(&want), "the new Range in the block");
    assert_ne!(bits(&got), bits(&kept), "not the old Range");
    assert_eq!(host.published(0), new.state(0));
    assert_ne!(host.published(0), old.state(0));
    assert!(move_of(host.published(0)).expect("runs") > before);
}

// Depth: `gain_scale` 0.5 against 1.0 on the same input. Each plug-in equals its twin (Depth
// sent: the twin's moves are scaled by the engine's own law) — the binding claim. The halving
// (re-stated under the onset bound): the bound limits an attack by the design's speed,
// not in proportion to the move, so while band 1's first attack is limited the move at 50 % is
// not half the one at 100 % (up to 6.7 dB at block 12). Test-side criterion for "limited": the
// first attack runs from the first non-zero 100 % move until that move first holds still over
// two re-design strides of samples (blocks shorter than a stride hold it mid-attack); every
// block after it is outside the bound's reach. There (#49's skip and stride 2 on; measured:
// first attack blocks 9–14, settled from 15): (a)/(c) wherever the 100 % move exceeds 0.5 dB,
// the 50 % move is within [`HALVING_DB`] of half of it (each run's published move may trail its
// own move by up to the skip; worst 0.03847 dB), and exactly half in more than [`EXACT_PCT`] %
// of those blocks (943 of 1035); (b) in every block after the first attack |move at 50 %| ≤
// |move at 100 %|. Inside the limited attack (b) does not hold: block 9 reads −3.233 / −2.967 dB
// (50 % / 100 %). Without the fallbacks: within `SNAP_DB`, 1030 of 1037 exact.
#[test]
fn depth_scales_the_published_move() {
    let (mut half, mut full) = (Host::new(), Host::new());
    let (mut twin_half, mut twin_full) = (Twin::new(0.5), Twin::new(1.0));
    moving_set(&half, &mut [&mut twin_half]);
    moving_set(&full, &mut [&mut twin_full]);
    half.set("gain_scale", 0.5);
    let (mut at_h, mut at_f) = (0, 0);
    let (mut moves_h, mut moves_f) = (Vec::new(), Vec::new());
    run_checked(&mut half, &mut twin_half, &mut at_h, 150, |p| {
        moves_h.push(move_of(p[0]).expect("band 1 runs"));
    });
    run_checked(&mut full, &mut twin_full, &mut at_f, 150, |p| {
        moves_f.push(move_of(p[0]).expect("band 1 runs"));
    });
    let onset = moves_f
        .iter()
        .position(|&f| f != 0.0)
        .expect("band 1 attacks");
    // Blocks without a re-design tick (shorter than a stride) hold the move mid-attack: the
    // attack has settled once the move held still over two strides of samples.
    let mut still = 0;
    let settled = (onset + 1..moves_f.len())
        .find(|&i| {
            still = if moves_f[i] == moves_f[i - 1] {
                still + BLOCKS[i % BLOCKS.len()]
            } else {
                0
            };
            still >= 2 * STRIDE_SAMPLES
        })
        .expect("the first attack settles");
    let (mut compared, mut exact, mut worst) = (0, 0, 0.0f64);
    for (h, f) in moves_h.iter().zip(&moves_f).skip(settled) {
        assert!(h.abs() <= f.abs(), "|{h}| > |{f}|");
        if f.abs() > 0.5 {
            worst = worst.max((h - f / 2.0).abs());
            assert!((h - f / 2.0).abs() <= HALVING_DB, "{h} vs {f}");
            exact += usize::from(*h == f / 2.0);
            compared += 1;
        }
    }
    eprintln!(
        "depth: first attack blocks {onset}..{settled}; {exact} of {compared} blocks exactly \
         half, worst {worst:.5} dB"
    );
    assert_eq!((onset, settled), (9, 15), "the first attack's blocks");
    assert!(compared > 1000, "{compared} blocks compared");
    assert!(
        exact * 100 > compared * EXACT_PCT,
        "{exact} of {compared} exact"
    );
}

/// The engine's re-design stride in samples (16-sample chunks, `REDESIGN_STRIDE` 2).
const STRIDE_SAMPLES: usize = 32;
/// The halving's tolerance after the first attack: each run's published move may trail its
/// own move by up to the skip (`SKIP_SMALL_MOVES_DB`, 0.05 dB), so half the 100 % move and the
/// 50 % move differ by at most 0.05 + 0.05 / 2 dB.
const HALVING_DB: f64 = 0.075;
/// More than this share (%) of the compared blocks is exactly half (measured 943 of 1035,
/// 91.1 %, worst 0.03847 dB).
const EXACT_PCT: usize = 90;

// Release reporting: band 1's Dynamic turned off mid-move. Band 1 stays published
// (`Some`) while it releases, its move falls (never grows) to 0, then it is `None` for good;
// every block equals a twin given `None` at that block.
#[test]
fn a_band_turned_static_reports_its_release_then_none() {
    let mut host = Host::new();
    let mut twin = Twin::new(1.0);
    moving_set(&host, &mut [&mut twin]);
    let mut at = 0;
    for len in std::iter::repeat_n(64, 121_200 / 64) {
        let x = signal(at, len);
        host.block(&x);
        twin.block(&host.mirror, &x);
        at += len;
    }
    let start = move_of(host.published(0)).expect("band 1 runs");
    assert!(start < -1.0, "mid-move: {start}");
    host.set("band_dyn_1", 0.0);
    twin.dynamics[0] = None;
    let mut released: Vec<Option<f64>> = Vec::new();
    run_checked(&mut host, &mut twin, &mut at, 500, |p| {
        released.push(move_of(p[0]))
    });
    let first = released[0].expect("still published on the block that turns it off");
    assert!(first < -1.0, "the move is still there: {first}");
    let ends = released
        .iter()
        .position(Option::is_none)
        .expect("ends within 500 cycles (3.3 s; measured: block 2504, 2.4 s)");
    assert!(ends > 1, "a release of several blocks: {ends}");
    let moves: Vec<f64> = released[..ends].iter().flatten().copied().collect();
    assert!(
        moves.windows(2).all(|w| w[1].abs() <= w[0].abs()),
        "{moves:?}"
    );
    assert!(
        released[ends..].iter().all(Option::is_none),
        "None for good"
    );
}

// Unused slot: band 5 with Dynamic on (range −15, threshold −40) but unused publishes `None` and
// the output equals a host whose band 5 has Dynamic off, bit for bit; once band 5 is used it
// reports.
#[test]
fn an_unused_slot_with_dynamic_on_stays_static() {
    let (mut on, mut off) = (Host::new(), Host::new());
    let (mut twin_on, mut twin_off) = (Twin::new(1.0), Twin::new(1.0));
    moving_set(&on, &mut [&mut twin_on]);
    moving_set(&off, &mut [&mut twin_off]);
    on.band(5, false, (0, 400.0, 0.0, 1.0));
    off.band(5, false, (0, 400.0, 0.0, 1.0));
    on.dynamic(5, &band1_dyn());
    let mut at = 0;
    for _ in 0..100 {
        for len in BLOCKS {
            let x = signal(at, len);
            assert_eq!(bits(&on.block(&x)), bits(&off.block(&x)), "sample {at}");
            assert_eq!(on.published(4), None);
            at += len;
        }
    }
    on.set("band_used_5", 1.0);
    on.block(&signal(at, 64));
    assert!(on.published(4).is_some(), "band 5 used reports");
}

// Bypass: settled Bypass publishes `None` for every band; with Bypass off the
// dynamic bands report again, moving.
#[test]
fn settled_bypass_publishes_none_and_reports_again_after() {
    let mut host = Host::new();
    let mut twin = Twin::new(1.0);
    moving_set(&host, &mut [&mut twin]);
    let mut at = 0;
    run_checked(&mut host, &mut twin, &mut at, 100, |_| {});
    assert!((0..3).all(|i| host.published(i).is_some()));
    host.set("bypass", 1.0);
    let mut settled = 0;
    for _ in 0..(2 * BYPASS_N / 64) {
        host.block(&signal(at, 64));
        at += 64;
        if settled > 0 || (0..MAX_BANDS).all(|i| host.published(i).is_none()) {
            assert!((0..MAX_BANDS).all(|i| host.published(i).is_none()), "{at}");
            settled += 1;
        }
    }
    assert!(settled >= BYPASS_N / 64 - 2, "{settled} settled blocks");
    host.set("bypass", 0.0);
    host.block(&signal(at, 64));
    at += 64;
    assert!((0..3).all(|i| host.published(i).is_some()), "reports again");
    for _ in 0..200 {
        host.block(&signal(at, 64));
        at += 64;
    }
    assert!((0..3).all(|i| move_of(host.published(i)).is_some_and(|m| m != 0.0)));
}

// A re-activated instance (a new processor, here at 44.1 kHz) is handed its dynamics again:
// after 0.2 s bands 1–3 report and move, as before the re-activation.
#[test]
fn a_reactivated_instance_re_sends_its_dynamics() {
    let mut host = Host::new();
    let mut twin = Twin::new(1.0);
    moving_set(&host, &mut [&mut twin]);
    let mut at = 0;
    run_checked(&mut host, &mut twin, &mut at, 100, |_| {});
    assert!((0..3).all(|i| move_of(host.published(i)).is_some_and(|m| m != 0.0)));
    host.activate(44_100.0);
    for _ in 0..150 {
        host.block(&signal(at, 64));
        at += 64;
    }
    assert!(
        (0..3).all(|i| move_of(host.published(i)).is_some_and(|m| m != 0.0)),
        "{:?}",
        [0, 1, 2].map(|i| move_of(host.published(i)))
    );
}

// The host stops the audio (`deactivate`): every band reads `None` at once, though bands 1–3
// were moving; re-activated, the next blocks report again. Every `process` call advances the
// publication's sequence number by one — the split blocks too, and blocks whose values did not
// change — so the editor's stale rule never fires while audio runs.
#[test]
fn deactivate_publishes_none_and_every_block_advances_the_sequence() {
    let mut host = Host::new();
    let mut twin = Twin::new(1.0);
    moving_set(&host, &mut [&mut twin]);
    let slots = host.plugin.dynamics_live();
    let mut at = 0;
    let mut calls = 0u64;
    let before = slots.sequence();
    run_checked(&mut host, &mut twin, &mut at, 50, |_| calls += 1);
    assert_eq!(calls, 50 * BLOCKS.len() as u64);
    assert_eq!(slots.sequence() - before, calls, "one per process call");
    assert!((0..3).all(|i| move_of(host.published(i)).is_some_and(|m| m != 0.0)));
    host.plugin.deactivate();
    assert!((0..MAX_BANDS).all(|i| host.published(i).is_none()));
    // A static instance (no dynamic band) still advances the sequence: the values are
    // confirmed, not stale.
    let mut quiet = Host::new();
    let seq = quiet.plugin.dynamics_live().sequence();
    for _ in 0..10 {
        quiet.block(&[0.0; 64]);
    }
    assert_eq!(quiet.plugin.dynamics_live().sequence() - seq, 10);
    host.activate(FS);
    for _ in 0..150 {
        host.block(&signal(at, 64));
        at += 64;
    }
    assert!((0..3).all(|i| move_of(host.published(i)).is_some_and(|m| m != 0.0)));
}

// The host's `reset` (after a state load) hands the engine the dynamics: band 1's Dynamic turned
// on, then `reset`, plays bit-equal to a twin given the dynamics before its reset, from the
// first block. (Whether the plug-in syncs before or after resetting the engine is not visible
// here: both orders leave the engine in the same state.)
#[test]
fn reset_hands_the_engine_its_dynamics_first() {
    let mut host = Host::new();
    let mut twin = Twin::new(1.0);
    for (n, band) in [(1, BAND1), (2, BAND2)] {
        host.band(n, true, band);
    }
    let mut at = 0;
    run_checked(&mut host, &mut twin, &mut at, 20, |_| {});
    host.dynamic(1, &band1_dyn());
    twin.dynamics[0] = Some(band1_dyn());
    host.plugin.reset();
    twin.reset(&host.mirror);
    run_checked(&mut host, &mut twin, &mut at, 20, |_| {});
    assert!(move_of(host.published(0)).is_some_and(|m| m < -1.0));
}
