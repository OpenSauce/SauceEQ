//! Timing probe (ignored; run by hand): per-block cost of the live processor and of
//! 24c0fbd's processor logic (`reference`; it designs through the live
//! `filter::design`, so the "old" column is the old processor with live designs), same binary, same run, for the stress test's 24 bands
//! (`sauceeq-plugin/tests/rt_safety.rs`) in three scenarios: steady, the Depth ramp, and
//! one band (the 96 dB/oct Bell) with frequency, gain and Q moving every block; and a fourth,
//! 24 Bells at 12 dB/oct with f0 gliding through 0.4 – 0.52·fs. 7500
//! blocks of 64 samples at 48 kHz, stereo, changed-only `set_band` as the plugin sends it, timed with the
//! block's `process` as the plugin's `process` contains both; the old and new processors
//! alternate per round so machine load hits both alike.
//!
//! `cargo test -p sauceeq-dsp --lib [--release] -- --ignored --nocapture timing_probe`
//!
//! `auto_gain_probe` times `EqProcessor::auto_gain_target` alone with 1, 8
//! and 24 bands changed, and the Depth ramp with the evaluation after every block's
//! `set_band` (Auto Gain on, no rate limit) against the same ramp without it.
//!
//! `cargo test -p sauceeq-dsp --lib [--release] -- --ignored --nocapture auto_gain_probe`
//!
//! `odd_slope_probe` times 24 bands of one
//! odd-slope Notch / Band Pass design (Band Pass 6, the ladder) gliding f0 and Q
//! every block against 24 Bell 96 bands gliding the same way, same commit, alternating rounds,
//! at 48 and 96 kHz (pass: ≤ 1.05 of Bell 96 on the average).
//!
//! `cargo test -p sauceeq-dsp --lib --release -- --ignored --nocapture odd_slope_probe`
//!
//! `odd_slope_probe` also times Notch 12, 24 and 96 (scenario
//! 2), and `notch_law_probe` 24 bands gliding on one side of `digital::notch`'s law against 24
//! Bell 96 bands on the same path (scenario 3); both gates are ≤ 1.05 of Bell 96 on the average.
//!
//! `cargo test -p sauceeq-dsp --lib --release -- --ignored --nocapture notch_law_probe`
// Tests may index and unwrap: a panic is a failed test, not an audio-path bug.
#![allow(clippy::indexing_slicing, clippy::unwrap_used)]

use super::EqProcessor;
use super::reference::EqProcessor as RefEq;
use crate::band::{BandParams, MAX_BANDS, Shape, Slope};
use std::hint::black_box;
use std::time::{Duration, Instant};

const BLOCK: usize = 64;
const BLOCKS: usize = 7500;
const ROUNDS: usize = 3;

type Set = [Option<BandParams>; MAX_BANDS];

/// The two processors behind one interface.
trait Eq {
    fn set_band(&mut self, i: usize, p: Option<BandParams>);
    fn process(&mut self, ch: &mut [&mut [f32]]);
}

impl Eq for EqProcessor {
    fn set_band(&mut self, i: usize, p: Option<BandParams>) {
        EqProcessor::set_band(self, i, p);
    }
    fn process(&mut self, ch: &mut [&mut [f32]]) {
        EqProcessor::process(self, ch);
    }
}

impl Eq for RefEq {
    fn set_band(&mut self, i: usize, p: Option<BandParams>) {
        RefEq::set_band(self, i, p);
    }
    fn process(&mut self, ch: &mut [&mut [f32]]) {
        RefEq::process(self, ch);
    }
}

fn stress_set() -> Set {
    let mut set = [None; MAX_BANDS];
    for (i, slot) in set.iter_mut().enumerate() {
        let n = i + 1;
        let boost = n % 2 == 0 || n == 1 || n == 21;
        *slot = Some(BandParams {
            shape: Shape::ALL[i % 10],
            slope: Slope::DbPerOct(if n == 13 || n == 21 { 30.0 } else { 96.0 }),
            freq_hz: f64::from(30.0f32 * 1.3f32.powi(i as i32)),
            gain_db: if boost { 3.0 } else { -3.0 },
            q: 1.0,
            enabled: true,
        });
    }
    set
}

#[derive(Clone, Copy)]
enum Scenario {
    Steady,
    Ramp,
    OneBand,
    /// [`bell_set`] with every band's f0 gliding through 0.4 – 0.52·fs.
    BellsNearNyquist,
}

/// Per-block times of one 10 s run.
fn run(eq: &mut dyn Eq, scenario: Scenario) -> Vec<Duration> {
    let mut set = match scenario {
        Scenario::BellsNearNyquist => bell_set(),
        _ => stress_set(),
    };
    let mut sent: Set = [None; MAX_BANDS];
    let (mut l, mut r) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let mut noise = 7u32;
    let mut times = Vec::with_capacity(BLOCKS);
    for block in 0..BLOCKS {
        let t = block as f64 / BLOCKS as f64;
        let scale = match scenario {
            Scenario::Ramp => {
                f64::from(1.0 + (std::f32::consts::TAU * block as f32 / 1500.0).sin())
            }
            _ => 1.0,
        };
        if let Scenario::OneBand = scenario {
            let b = set[0].as_mut().unwrap();
            b.freq_hz = 40.0 + 15_000.0 * t;
            b.gain_db = 12.0 * (60.0 * t).sin();
            b.q = 0.3 + 6.0 * t;
        }
        // Each Bell sweeps 0.4 – 0.52·fs up and down 8 times in the run, offset per band, at
        // Q 1 – 5.6 (the Bell 12's s′ ramp, fd's and fb's caps, the bridge with its eased
        // weight from Q 1.25, and fe's cap), every block a new f0 the processor glides to.
        if let Scenario::BellsNearNyquist = scenario {
            for (i, b) in set.iter_mut().flatten().enumerate() {
                let phase = (8.0 * t + i as f64 / MAX_BANDS as f64).fract();
                let tri = 1.0 - (2.0 * phase - 1.0).abs();
                b.freq_hz = (0.4 + 0.12 * tri) * 48_000.0;
                b.q = 1.0 + 0.2 * i as f64;
            }
        }
        for x in l.iter_mut().chain(r.iter_mut()) {
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *x = ((noise >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * 0.25;
        }
        // Timed as the plugin's `process` is: the block's `set_band` calls, then `process`.
        let started = Instant::now();
        for (i, (s, b)) in sent.iter_mut().zip(&set).enumerate() {
            let b = b.map(|b| b.with_gain_scale(scale));
            if b != *s {
                eq.set_band(i, b);
                *s = b;
            }
        }
        eq.process(&mut [&mut l, &mut r]);
        times.push(started.elapsed());
    }
    times
}

fn stats(times: &[Duration]) -> (f64, f64, f64) {
    let mut sorted = times.to_vec();
    sorted.sort_unstable();
    let at = |p: f64| sorted[((sorted.len() - 1) as f64 * p) as usize].as_secs_f64() * 1e6;
    let avg = times.iter().sum::<Duration>().as_secs_f64() * 1e6 / times.len() as f64;
    (avg, at(0.5), at(0.99))
}

#[test]
#[ignore = "timing probe, run by hand"]
fn timing_probe() {
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    eprintln!(
        "size_of::<Band>(): 24c0fbd {} bytes, now {} bytes",
        super::reference::BAND_SIZE,
        size_of::<super::Band>()
    );
    for (name, scenario) in [
        ("steady", Scenario::Steady),
        ("depth ramp", Scenario::Ramp),
        ("one band f/g/Q", Scenario::OneBand),
        ("24 Bells 12 near fs/2", Scenario::BellsNearNyquist),
    ] {
        let (mut old, mut new) = (Vec::new(), Vec::new());
        for _ in 0..ROUNDS {
            old.extend(run(&mut RefEq::new(48_000.0, 2), scenario));
            new.extend(run(&mut EqProcessor::new(48_000.0, 2), scenario));
        }
        let (o, n) = (stats(&old), stats(&new));
        eprintln!(
            "{profile} {name:>16}: old processor (live designs) avg {:.1} p50 {:.1} p99 {:.1} us | \
             new avg {:.1} p50 {:.1} p99 {:.1} us",
            o.0, o.1, o.2, n.0, n.1, n.2
        );
    }
}

/// The live processor with Auto Gain on and no rate limit: the evaluation at the start of every
/// block, after its `set_band` calls, inside the timed span.
struct WithAutoGain(EqProcessor);

impl Eq for WithAutoGain {
    fn set_band(&mut self, i: usize, p: Option<BandParams>) {
        self.0.set_band(i, p);
    }
    fn process(&mut self, ch: &mut [&mut [f32]]) {
        black_box(self.0.auto_gain_target());
        self.0.process(ch);
    }
}

/// 24 Bells, 12 dB/oct (one section each), spread as the stress set.
fn bell_set() -> Set {
    let mut set = stress_set();
    for b in set.iter_mut().flatten() {
        b.shape = Shape::Bell;
        b.slope = Slope::DbPerOct(12.0);
    }
    set
}

#[test]
#[ignore = "timing probe, run by hand"]
fn auto_gain_probe() {
    const REPS: usize = 4000;
    let profile = if cfg!(debug_assertions) {
        "debug (opt-level 1)"
    } else {
        "release"
    };
    for (name, set) in [
        ("stress set (mostly 96 dB/oct)", stress_set()),
        ("24 Bells 12 dB/oct", bell_set()),
    ] {
        for n in [1, 8, 24] {
            let mut eq = EqProcessor::new(48_000.0, 2);
            for (i, b) in set.iter().enumerate() {
                eq.set_band(i, *b);
            }
            black_box(eq.auto_gain_target());
            let mut times = Vec::with_capacity(REPS);
            for rep in 0..REPS {
                // `n` bands changed, as Depth or a drag changes them: gain and frequency.
                let k = 1.0 + 1e-4 * (rep % 7) as f64;
                for (i, b) in set.iter().enumerate().take(n) {
                    let b = b.map(|mut b| {
                        b.gain_db *= k;
                        b.freq_hz *= k;
                        b
                    });
                    eq.set_band(i, b);
                }
                let started = Instant::now();
                black_box(eq.auto_gain_target());
                times.push(started.elapsed());
            }
            let (avg, p50, p99) = stats(&times);
            eprintln!(
                "{profile} auto_gain_target, {name}, {n:>2} changed: \
                 avg {avg:.2} p50 {p50:.2} p99 {p99:.2} us"
            );
        }
    }
    // The stress test's Depth ramp (13 gain bands re-sent every block) with the evaluation
    // in every block, against the same ramp without it; alternating rounds.
    let (mut off, mut on) = (Vec::new(), Vec::new());
    for _ in 0..ROUNDS {
        off.extend(run(&mut EqProcessor::new(48_000.0, 2), Scenario::Ramp));
        on.extend(run(
            &mut WithAutoGain(EqProcessor::new(48_000.0, 2)),
            Scenario::Ramp,
        ));
    }
    let (o, a) = (stats(&off), stats(&on));
    eprintln!(
        "{profile} depth ramp per 64-sample block: Auto Gain off avg {:.1} p50 {:.1} \
         p99 {:.1} us | evaluated every block avg {:.1} p50 {:.1} p99 {:.1} us",
        o.0, o.1, o.2, a.0, a.1, a.2
    );
}

/// Per-block times of one run of 24 bands shaped as `proto`, every band's f0 and Q gliding: each
/// band sweeps half an octave either side of the stress set's spread (≤ 0.45·fs) and Q 0.3 – 6.3,
/// up and down 8 times in the run, offset per band; every block a new target the processor glides
/// to (re-designing every moving band once per `CHUNK`), timed as [`run`] times a block.
fn glide_run(eq: &mut dyn Eq, fs: f64, proto: BandParams) -> Vec<Duration> {
    let mut sent: Set = [None; MAX_BANDS];
    let (mut l, mut r) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let mut noise = 7u32;
    let mut times = Vec::with_capacity(BLOCKS);
    for block in 0..BLOCKS {
        let t = block as f64 / BLOCKS as f64;
        let mut set: Set = [None; MAX_BANDS];
        for (i, slot) in set.iter_mut().enumerate() {
            let phase = (8.0 * t + i as f64 / MAX_BANDS as f64).fract();
            let tri = 1.0 - (2.0 * phase - 1.0).abs();
            let centre = 30.0 * 1.3f64.powi(i as i32);
            *slot = Some(BandParams {
                freq_hz: (centre * (tri - 0.5).exp2()).min(0.45 * fs),
                q: 0.3 + 6.0 * tri,
                ..proto
            });
        }
        for x in l.iter_mut().chain(r.iter_mut()) {
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *x = ((noise >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * 0.25;
        }
        let started = Instant::now();
        for (i, (s, b)) in sent.iter_mut().zip(&set).enumerate() {
            if *b != *s {
                eq.set_band(i, *b);
                *s = *b;
            }
        }
        eq.process(&mut [&mut l, &mut r]);
        times.push(started.elapsed());
    }
    times
}

#[test]
#[ignore = "timing probe, run by hand"]
fn odd_slope_probe() {
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    let band = |shape: Shape, slope: f32, gain_db: f64| BandParams {
        shape,
        slope: Slope::DbPerOct(slope),
        freq_hz: 1000.0,
        gain_db,
        q: 1.0,
        enabled: true,
    };
    let bell_96 = band(Shape::Bell, 96.0, 6.0);
    for fs in [48_000.0, 96_000.0] {
        for (name, proto) in [
            ("Notch 6", band(Shape::Notch, 6.0, 0.0)),
            ("Notch 18", band(Shape::Notch, 18.0, 0.0)),
            ("Notch 30", band(Shape::Notch, 30.0, 0.0)),
            // Scenario 2 (a gate): the even Notches whose
            // glides cross `digital::notch`'s a2 = 0 point and ρ window.
            ("Notch 12", band(Shape::Notch, 12.0, 0.0)),
            ("Notch 24", band(Shape::Notch, 24.0, 0.0)),
            ("Notch 96", band(Shape::Notch, 96.0, 0.0)),
            ("Band Pass 6", band(Shape::BandPass, 6.0, 0.0)),
            ("Band Pass 18", band(Shape::BandPass, 18.0, 0.0)),
            ("Band Pass 30", band(Shape::BandPass, 30.0, 0.0)),
        ] {
            let (mut odd, mut bell) = (Vec::new(), Vec::new());
            for _ in 0..ROUNDS {
                odd.extend(glide_run(&mut EqProcessor::new(fs, 2), fs, proto));
                bell.extend(glide_run(&mut EqProcessor::new(fs, 2), fs, bell_96));
            }
            let (o, b) = (stats(&odd), stats(&bell));
            eprintln!(
                "{profile} {fs} Hz 24 gliding {name:>12}: avg {:.1} p50 {:.1} p99 {:.1} us \
                 | Bell 96 avg {:.1} p50 {:.1} p99 {:.1} us | ratio avg {:.3} p99 {:.3}",
                o.0,
                o.1,
                o.2,
                b.0,
                b.1,
                b.2,
                o.0 / b.0,
                o.2 / b.2
            );
        }
    }
}

/// Per-block times of 24 bands shaped as `proto` (its Q), every band's f0 gliding between
/// `lo·fs` and `hi·fs` as a triangle, up and down 8 times in the run, offset per band; every
/// block a new target, timed as [`run`] times a block (scenario 3: every
/// re-design on one side of `digital::notch`'s law).
fn span_run(eq: &mut dyn Eq, fs: f64, proto: BandParams, lo: f64, hi: f64) -> Vec<Duration> {
    let mut sent: Set = [None; MAX_BANDS];
    let (mut l, mut r) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let mut noise = 7u32;
    let mut times = Vec::with_capacity(BLOCKS);
    for block in 0..BLOCKS {
        let t = block as f64 / BLOCKS as f64;
        let mut set: Set = [None; MAX_BANDS];
        for (i, slot) in set.iter_mut().enumerate() {
            let phase = (8.0 * t + i as f64 / MAX_BANDS as f64).fract();
            let tri = 1.0 - (2.0 * phase - 1.0).abs();
            *slot = Some(BandParams {
                freq_hz: fs * (lo + (hi - lo) * tri),
                ..proto
            });
        }
        for x in l.iter_mut().chain(r.iter_mut()) {
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *x = ((noise >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * 0.25;
        }
        let started = Instant::now();
        for (i, (s, b)) in sent.iter_mut().zip(&set).enumerate() {
            if *b != *s {
                eq.set_band(i, *b);
                *s = *b;
            }
        }
        eq.process(&mut [&mut l, &mut r]);
        times.push(started.elapsed());
    }
    times
}

// Scenario 3 (a gate: ≤ 1.05 of Bell 96 on the average, p99
// reported): 24 bands re-designed every block on one side of `digital::notch`'s law, against
// 24 Bell 96 bands on the same path, same commit, alternating rounds, at 48 kHz. Notch 12 Q
// 0.707 over 0.221 – 0.359·fs (the solve with a2 ≤ 0, `warped` before the law); Notch 96 Q 4 over
// 0.332 – 0.363·fs (the window-bound path); Notch 24 Q 4 over 0.398 – 0.413·fs (inside
// section 0's ρ window at `NOTCH_DECAY_WIDTH` 0.10: every re-design blends).
#[test]
#[ignore = "timing probe, run by hand"]
fn notch_law_probe() {
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    let fs = 48_000.0;
    let band = |shape: Shape, slope: f32, q: f64, gain_db: f64| BandParams {
        shape,
        slope: Slope::DbPerOct(slope),
        freq_hz: 1000.0,
        gain_db,
        q,
        enabled: true,
    };
    for (name, proto, lo, hi) in [
        (
            "Notch 12 Q 0.707",
            band(Shape::Notch, 12.0, 0.707, 0.0),
            0.221,
            0.359,
        ),
        (
            "Notch 96 Q 4",
            band(Shape::Notch, 96.0, 4.0, 0.0),
            0.332,
            0.363,
        ),
        (
            "Notch 24 Q 4",
            band(Shape::Notch, 24.0, 4.0, 0.0),
            0.398,
            0.413,
        ),
    ] {
        let bell = band(Shape::Bell, 96.0, proto.q, 6.0);
        let (mut notch, mut bells) = (Vec::new(), Vec::new());
        for _ in 0..ROUNDS {
            notch.extend(span_run(&mut EqProcessor::new(fs, 2), fs, proto, lo, hi));
            bells.extend(span_run(&mut EqProcessor::new(fs, 2), fs, bell, lo, hi));
        }
        let (n, b) = (stats(&notch), stats(&bells));
        eprintln!(
            "{profile} {fs} Hz 24 {name} over {lo} – {hi}·fs: avg {:.1} p50 \
             {:.1} p99 {:.1} us | Bell 96 avg {:.1} p50 {:.1} p99 {:.1} us | ratio avg {:.3} p99 \
             {:.3}",
            n.0,
            n.1,
            n.2,
            b.0,
            b.1,
            b.2,
            n.0 / b.0,
            n.2 / b.2
        );
    }
}

// Issue #39's processor gate (ruling 5, ≤ 1.05 of Bell 96 on the average, p99 reported): 24
// bands of Low Cut 96, 72 and 60 (the shared map at full weight and inside the 48 → 72 fade)
// gliding f0 and Q every block ([`glide_run`]), and Low Cut 96 Q 1 with f0 over 0.25 – 0.45·fs
// ([`span_run`]), each against 24 Bell 96 bands moving the same way, same commit, alternating
// rounds, at 48 and 96 kHz.
//
// `cargo test -p sauceeq-dsp --lib --release -- --ignored --nocapture low_cut_map_probe`
#[test]
#[ignore = "timing probe, run by hand"]
fn low_cut_map_probe() {
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    let band = |shape: Shape, slope: f32, gain_db: f64| BandParams {
        shape,
        slope: Slope::DbPerOct(slope),
        freq_hz: 1000.0,
        gain_db,
        q: 1.0,
        enabled: true,
    };
    let bell_96 = band(Shape::Bell, 96.0, 6.0);
    for fs in [48_000.0, 96_000.0] {
        for (name, proto, span) in [
            ("Low Cut 96", band(Shape::LowCut, 96.0, 0.0), None),
            ("Low Cut 72", band(Shape::LowCut, 72.0, 0.0), None),
            ("Low Cut 60", band(Shape::LowCut, 60.0, 0.0), None),
            (
                "Low Cut 96 0.25-0.45fs",
                band(Shape::LowCut, 96.0, 0.0),
                Some((0.25, 0.45)),
            ),
        ] {
            let run = |eq: &mut EqProcessor, b: BandParams| match span {
                None => glide_run(eq, fs, b),
                Some((lo, hi)) => span_run(eq, fs, b, lo, hi),
            };
            let (mut cut, mut bell) = (Vec::new(), Vec::new());
            for _ in 0..ROUNDS {
                cut.extend(run(&mut EqProcessor::new(fs, 2), proto));
                bell.extend(run(&mut EqProcessor::new(fs, 2), bell_96));
            }
            let (c, b) = (stats(&cut), stats(&bell));
            eprintln!(
                "LCMAP {profile} {fs} Hz 24 moving {name:>22}: avg {:.1} p50 {:.1} p99 {:.1} us \
                 | Bell 96 avg {:.1} p50 {:.1} p99 {:.1} us | ratio avg {:.3} p99 {:.3}",
                c.0,
                c.1,
                c.2,
                b.0,
                b.1,
                b.2,
                c.0 / b.0,
                c.2 / b.2
            );
        }
    }
}
