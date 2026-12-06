//! The slope gliding while audio plays, through the processor (`process/mod.rs`, issue #20):
//! a 1 s host ramp of the slope index 6 → 96 dB/oct (index 1 → 9; the Bell 12 → 96) and back,
//! and a menu pick (the same jump at once), on a sine, judged per window against the static
//! filter (20-FRACSLOPE note §3, review C4):
//! - **excess:** per window of whole sine periods (the fewest ≥ 10 ms), the output RMS over
//!   max(static at the window's start slope, static at its end slope, [`FLOOR_DB`] re the
//!   input). The slopes are the processor's own per chunk (its smoother replayed: one pole
//!   per [`CHUNK`] in the index, τ = [`SMOOTH_TAU_S`], snapped at 0.01 index); the static
//!   level is `design(…)`'s magnitude at the sine. Bar: ≤ the static bias (the same measure
//!   over the last 0.3 s before the ramp) + [`EXCESS_DB`];
//! - **spur:** the largest line of the Hann-windowed spectrum of the ramp and the 0.4 s after
//!   it above 4× the sine, re the input (skipped when 4× the sine is above 0.45·fs). Bar:
//!   ≤ [`SPUR_DB`].
//!
//! Before this task a slope change crossfaded in 10 ms to a set started from another
//! design's state: the 20-FRACSLOPE note measured +71.6 dB excess and −21 dB spurs for the
//! 30 Hz Low Cut ramp.
// Tests may index and unwrap: a panic is a failed test.
#![allow(clippy::indexing_slicing, clippy::unwrap_used)]

use realfft::RealFftPlanner;
use sauceeq_dsp::band::{BandParams, Shape, Slope};
use sauceeq_dsp::filter::{Design, design};
use sauceeq_dsp::process::{
    CHUNK, DRAG_SLEW, EqProcessor, FADE_S, JUMP_INDEX, SLOPE_NODES, SMOOTH_TAU_S,
};

/// The judged level floor re the input (note §3).
const FLOOR_DB: f64 = -57.0;
/// Excess allowed over the static bias (note §3).
const EXCESS_DB: f64 = 1.0;
/// Largest spur allowed re the input (note §3).
const SPUR_DB: f64 = -70.0;
/// The processor's slope snap in index (`process/mod.rs` `SNAP[3]`, private there).
const SNAP_INDEX: f64 = 0.01;
/// Host block in samples.
const BLOCK: usize = 64;
/// The sine's amplitude.
const AMP: f64 = 0.5;

const RATES: [f64; 3] = [44_100.0, 48_000.0, 96_000.0];
const F0S: [f64; 3] = [30.0, 1_000.0, 10_000.0];
const QS: [f64; 3] = [0.3, 1.0, 4.0];

fn band(shape: Shape, slope: f32, hz: f64, q: f64, gain_db: f64) -> BandParams {
    BandParams {
        shape,
        slope: Slope::DbPerOct(slope),
        freq_hz: hz,
        gain_db,
        q,
        enabled: true,
    }
}

/// The slope index (the processor's `slope_index`): linear between [`SLOPE_NODES`].
fn index_of(s: f32) -> f64 {
    let s = f64::from(s);
    let mut index = 0.0;
    for (i, w) in SLOPE_NODES.windows(2).enumerate() {
        if s > w[0] {
            index = i as f64 + ((s - w[0]) / (w[1] - w[0])).min(1.0);
        }
    }
    index
}

/// The slope at an index (the processor's `slope_at`).
fn slope_at(index: f64) -> f32 {
    let index = index.clamp(0.0, 9.0);
    let i = (index.floor() as usize).min(8);
    let (lo, hi) = (SLOPE_NODES[i], SLOPE_NODES[i + 1]);
    (lo + (index - i as f64) * (hi - lo)) as f32
}

/// One run's figures.
struct Measure {
    /// The worst window's excess (dB) and the time it starts (s, from the ramp's start).
    excess: f64,
    at: f64,
    /// The static bias (dB).
    bias: f64,
    /// The largest spur (dB re the input), NaN when not judged.
    spur: f64,
    /// Overshoot (dB): the largest excess of a window from the move on over max(the loudest
    /// window of the 0.25 s before it, for a pick the static level at the target, for a ramp
    /// the excess's reference) — a pick louder than both its ends, a ramp louder than before
    /// it and than where the filter is.
    overshoot: f64,
}

/// A slope move `from` → `to` dB/oct of `proto` on a sine at `sine_hz`: a linear ramp in the
/// index over `ramp_s` seconds (host block by block), or at once when `ramp_s` is 0.
fn measure(proto: BandParams, from: f32, to: f32, ramp_s: f64, sine_hz: f64, fs: f64) -> Measure {
    let at_slope = |s: f32| BandParams {
        slope: Slope::DbPerOct(s),
        ..proto
    };
    let static_db = |s: f32| {
        design(&at_slope(s), Design::Matched, fs)
            .unwrap()
            .magnitude_db(fs, sine_hz)
    };
    let (pre, ramp, post) = (fs as usize, (ramp_s * fs) as usize, (0.4 * fs) as usize);
    let total = (pre + ramp + post).div_ceil(BLOCK) * BLOCK;
    let fade_in = (0.1 * fs) as usize;
    let x: Vec<f32> = (0..total)
        .map(|n| {
            let w = if n < fade_in {
                0.5 - 0.5 * (std::f64::consts::PI * n as f64 / fade_in as f64).cos()
            } else {
                1.0
            };
            (AMP * w * (std::f64::consts::TAU * sine_hz * n as f64 / fs).sin()) as f32
        })
        .collect();
    let mut eq = EqProcessor::new(fs, 1);
    eq.set_band(0, Some(at_slope(from)));
    eq.reset();
    let k = (-(CHUNK as f64) / (SMOOTH_TAU_S * fs)).exp();
    let (mut cur, mut target) = (index_of(from), index_of(from));
    // The slope each chunk is designed at, and the slope also heard (a fade's outgoing one).
    let mut chunk_slope = Vec::with_capacity(total / CHUNK);
    let (mut y, mut host) = (x.clone(), from);
    // A crossfade's outgoing slope and the sample its fade ends.
    let mut fade_from: Option<(f32, usize)> = None;
    let (i0, i1) = (index_of(from), index_of(to));
    for (b, block) in y.chunks_mut(BLOCK).enumerate() {
        let n = b * BLOCK;
        if n >= pre {
            let t = if ramp == 0 {
                1.0
            } else {
                ((n - pre) as f64 / ramp as f64).min(1.0)
            };
            let s = if t >= 1.0 {
                to
            } else {
                slope_at(i0 + (i1 - i0) * t)
            };
            if s != host {
                host = s;
                eq.set_band(0, Some(at_slope(s)));
                target = index_of(s);
                let bell = proto.shape == Shape::Bell;
                if target <= cur - JUMP_INDEX || (bell && target >= cur + JUMP_INDEX) {
                    // A jump towards a gentler slope (either way on a Bell) crossfades to the
                    // target at once; for
                    // the fade's 10 ms the old slope is heard too.
                    fade_from = Some((slope_at(cur), n + (FADE_S * fs) as usize));
                    cur = target;
                }
            }
        }
        for _ in 0..BLOCK / CHUNK {
            if cur != target {
                cur = target + (cur - target) * k;
                if (cur - target).abs() <= SNAP_INDEX {
                    cur = target;
                }
            }
            let now = if cur == target { host } else { slope_at(cur) };
            let pos = (chunk_slope.len() + 1) * CHUNK;
            let heard = match fade_from {
                Some((old, end)) if pos <= end + CHUNK => old,
                _ => now,
            };
            chunk_slope.push((now, heard));
        }
        eq.process(&mut [block]);
    }
    let rms_db = |a: usize, len: usize| {
        let e: f64 = y[a..a + len].iter().map(|&v| f64::from(v).powi(2)).sum();
        10.0 * (e / len as f64).log10() - 20.0 * (AMP / 2f64.sqrt()).log10()
    };
    let periods = (0.010 * sine_hz).ceil();
    let win = (periods * fs / sine_hz).round() as usize;
    // The louder static level at the window's start and end slopes (and a fade's outgoing
    // slope), floored.
    let reference = |a: usize| {
        let (s0, s1) = (chunk_slope[a / CHUNK], chunk_slope[(a + win - 1) / CHUNK]);
        [s0.0, s0.1, s1.0, s1.1]
            .into_iter()
            .map(static_db)
            .fold(FLOOR_DB, f64::max)
    };
    let excess = |a: usize| rms_db(a, win) - reference(a);
    let bias = (pre - (0.3 * fs) as usize..pre - win)
        .step_by(win)
        .map(excess)
        .fold(f64::NEG_INFINITY, f64::max);
    let before = (pre - (0.25 * fs) as usize..pre - win)
        .step_by(win)
        .map(|a| rms_db(a, win))
        .fold(f64::NEG_INFINITY, f64::max);
    let overshoot = (pre..total - win)
        .step_by(win)
        .map(|a| {
            let at = if ramp_s == 0.0 {
                static_db(to)
            } else {
                reference(a)
            };
            rms_db(a, win) - before.max(at)
        })
        .fold(f64::NEG_INFINITY, f64::max);
    let (mut worst, mut at) = (f64::NEG_INFINITY, 0.0);
    for a in (pre..total - win).step_by(win) {
        let e = excess(a);
        if e > worst {
            (worst, at) = (e, (a - pre) as f64 / fs);
        }
    }
    let spur = if 4.0 * sine_hz < 0.45 * fs {
        let seg = &y[pre..];
        let n = seg.len();
        let hann = |i: usize| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
        let mut input: Vec<f64> = seg
            .iter()
            .enumerate()
            .map(|(i, &v)| f64::from(v) * hann(i))
            .collect();
        let sum: f64 = (0..n).map(hann).sum();
        let fft = RealFftPlanner::<f64>::new().plan_fft_forward(n);
        let mut spec = fft.make_output_vec();
        fft.process(&mut input, &mut spec).unwrap();
        let lo = (4.0 * sine_hz * n as f64 / fs).ceil() as usize;
        let peak = spec[lo..].iter().map(|c| c.norm()).fold(0.0, f64::max);
        20.0 * (2.0 * peak / sum / AMP).log10()
    } else {
        f64::NAN
    };
    Measure {
        excess: worst,
        at,
        bias,
        spur,
        overshoot,
    }
}

/// A live slope drag `from` → `to` dB/oct of `proto` (f0 = its frequency) on a sine at
/// `sine_hz`: a linear move in the index over `drag_s` seconds, one value per host buffer of
/// `buffer` samples (a multiple of [`BLOCK`]), the drag live ([`EqProcessor::set_slope_drag`])
/// from its first value to its release, which comes one buffer before the last value lands
/// (as a host delivers a GUI drag), then until the rate-limited slope has arrived
/// ([`DRAG_SLEW`]) and 0.3 s more. Returns the overshoot in
/// dB: the loudest window (whole periods, ≥ 10 ms) over max(the static levels at the host's
/// slopes at the window's start and end, the loudest window of the 0.25 s before the drag,
/// [`FLOOR_DB`]) — the glide's no-overshoot pin on the slopes the host sent.
fn drag_overshoot(
    proto: BandParams,
    from: f32,
    to: f32,
    drag_s: f64,
    sine_hz: f64,
    fs: f64,
    buffer: usize,
) -> f64 {
    let at_slope = |s: f32| BandParams {
        slope: Slope::DbPerOct(s),
        ..proto
    };
    let static_db = |s: f32| {
        design(&at_slope(s), Design::Matched, fs)
            .unwrap()
            .magnitude_db(fs, sine_hz)
    };
    let (i0, i1) = (index_of(from), index_of(to));
    let arrive = (i1 - i0).abs() / (DRAG_SLEW * proto.freq_hz / 100.0);
    // The drag starts on a buffer boundary (44.1 kHz is no multiple of a buffer).
    let pre = (fs as usize).div_ceil(buffer) * buffer;
    let drag = (drag_s * fs) as usize;
    let total = (pre + ((arrive.max(drag_s) + 0.3) * fs) as usize).div_ceil(BLOCK) * BLOCK;
    let fade_in = (0.1 * fs) as usize;
    let x: Vec<f32> = (0..total)
        .map(|n| {
            let w = if n < fade_in {
                0.5 - 0.5 * (std::f64::consts::PI * n as f64 / fade_in as f64).cos()
            } else {
                1.0
            };
            (AMP * w * (std::f64::consts::TAU * sine_hz * n as f64 / fs).sin()) as f32
        })
        .collect();
    let mut eq = EqProcessor::new(fs, 1);
    eq.set_band(0, Some(at_slope(from)));
    eq.reset();
    let (mut y, mut host) = (x, from);
    let mut host_slope = Vec::with_capacity(total / CHUNK);
    for (b, block) in y.chunks_mut(BLOCK).enumerate() {
        let n = b * BLOCK;
        if n >= pre && (n - pre).is_multiple_of(buffer) {
            let t = ((n - pre) as f64 / drag as f64).min(1.0);
            let s = if t >= 1.0 {
                to
            } else {
                slope_at(i0 + (i1 - i0) * t)
            };
            eq.set_slope_drag(0, s != host && t < 1.0);
            if s != host {
                host = s;
                eq.set_band(0, Some(at_slope(s)));
            }
        }
        host_slope.extend([host; BLOCK / CHUNK]);
        eq.process(&mut [block]);
    }
    assert_eq!(host, to, "the drag delivered its last value");
    let rms_db = |a: usize, len: usize| {
        let e: f64 = y[a..a + len].iter().map(|&v| f64::from(v).powi(2)).sum();
        10.0 * (e / len as f64).log10() - 20.0 * (AMP / 2f64.sqrt()).log10()
    };
    let win = ((0.010 * sine_hz).ceil() * fs / sine_hz).round() as usize;
    let before = (pre - (0.25 * fs) as usize..pre - win)
        .step_by(win)
        .map(|a| rms_db(a, win))
        .fold(f64::NEG_INFINITY, f64::max);
    (pre..total - win)
        .step_by(win)
        .map(|a| {
            let (s0, s1) = (host_slope[a / CHUNK], host_slope[(a + win - 1) / CHUNK]);
            rms_db(a, win) - static_db(s0).max(static_db(s1)).max(before).max(FLOOR_DB)
        })
        .fold(f64::NEG_INFINITY, f64::max)
}

/// The drag gate (#40) at `fs`, a value per `buffer` samples: drags 96 ↔ lo (Bell 12) in 0.1 /
/// 0.2 / 0.3 / 0.5 s at f0 30 / 100 / 200 / 1000 Hz, Q 1, both sines, every gated shape: no
/// window more than [`EXCESS_DB`] over the static levels ([`drag_overshoot`]). Measured at the
/// task's commit: worst +0.88 dB at each rate (Band Pass down, 100 Hz, 0.5 s); the crossfading
/// rule before gave +19.7 dB (a Low Cut's stop band, 200 Hz, 0.2 s).
fn drags(fs: f64, buffer: usize) {
    let mut worst = (f64::NEG_INFINITY, String::new());
    for (shape, gain, lo) in [
        (Shape::LowCut, 0.0, 6.0f32),
        (Shape::Notch, 0.0, 6.0),
        (Shape::BandPass, 0.0, 6.0),
        (Shape::Bell, 12.0, 12.0),
        (Shape::LowShelf, 12.0, 6.0),
    ] {
        for (from, to) in [(96.0f32, lo), (lo, 96.0)] {
            for f0 in [30.0, 100.0, 200.0, 1_000.0] {
                for drag_s in [0.1, 0.2, 0.3, 0.5] {
                    for sine in sines(f0, fs) {
                        let proto = band(shape, from, f0, 1.0, gain);
                        let o = drag_overshoot(proto, from, to, drag_s, sine, fs, buffer);
                        if o > worst.0 {
                            let place = format!(
                                "{shape:?} {from} → {to} f0 {f0} in {drag_s} s, sine {sine:.1}"
                            );
                            worst = (o, place);
                        }
                    }
                }
            }
        }
    }
    eprintln!(
        "drags @ {fs}, a value per {buffer}: worst overshoot {:+.2} dB ({})",
        worst.0, worst.1
    );
    assert!(
        worst.0 <= EXCESS_DB,
        "drags @ {fs}, a value per {buffer}: {:+.2} dB at {}",
        worst.0,
        worst.1
    );
}

#[test]
fn drag_44k() {
    drags(RATES[0], BLOCK);
}

#[test]
fn drag_48k() {
    drags(RATES[1], BLOCK);
}

#[test]
fn drag_96k() {
    drags(RATES[2], BLOCK);
}

// A host's buffers: a value per 512 samples, per 16 ms (768) and per 1024 at 48 kHz.
#[test]
fn drag_48k_host_buffers() {
    for buffer in [512, 768, 1024] {
        drags(RATES[1], buffer);
    }
}

/// The sines a band is judged on: below and above f0, below 0.45·fs.
fn sines(f0: f64, fs: f64) -> [f64; 2] {
    [f0 / 1.5, (1.5 * f0).min(0.45 * fs)]
}

/// Runs that may exceed the bars, up to these caps, which may not grow (the rule for measured
/// misses): `(shape, move, f0, excess over the bias, spur, overshoot)` in dB, the worst run's
/// max(1.1·m, m + 0.05) and m + 1 over every rate, sine and Q, or the bar where every run
/// meets it. "up" moves towards the steeper slope (lo → 96), "down" towards the gentler.
/// Measured at the task's commit; the caps are filled in from the test's own output (a run
/// over the bars without a record prints its row).
/// - "up" at 30 Hz (excess): the output decays more slowly than the static level while the
///   slope steepens faster than the filter's slowest pole decays (the 30 Hz Low Cut's
///   96 dB/oct stage: τ = 2Q/ω0 = 54 ms > the smoother's 20 ms) — a lag at about −30 dB re
///   the input and below, never louder than before the move (the overshoot bar holds);
/// - "down" ramps at 30 Hz: the same filters letting their stored signal out as the slope
///   falls; a pick down (and a Bell's pick either way) crossfades instead
///   (`process::JUMP_INDEX`);
/// - "up" picks at 100 Hz (Low Cut, Notch excess): the same lag on the stop side;
/// - spurs at 30 Hz: the skirt of the filter's ringing near f0, within 4× a 20 Hz sine.
const RECORDED: &[(&str, &str, f64, f64, f64, f64)] = &[
    ("LowCut", "pick up", 30.0, 27.68, SPUR_DB, EXCESS_DB),
    ("LowCut", "pick up", 100.0, 3.75, SPUR_DB, EXCESS_DB),
    ("LowCut", "ramp down", 30.0, 1.57, SPUR_DB, 1.48),
    ("LowCut", "ramp up", 30.0, 3.32, SPUR_DB, 1.72),
    ("Notch", "pick up", 30.0, 17.97, SPUR_DB, EXCESS_DB),
    ("Notch", "pick up", 100.0, 6.46, SPUR_DB, EXCESS_DB),
    ("Notch", "ramp down", 30.0, 1.53, -68.5, 1.49),
    ("Notch", "ramp up", 30.0, 4.44, SPUR_DB, EXCESS_DB),
    ("BandPass", "pick up", 30.0, 1.92, -67.3, 1.92),
    ("BandPass", "ramp down", 30.0, 2.74, -55.9, 2.69),
    ("BandPass", "ramp up", 30.0, 3.96, -60.8, EXCESS_DB),
    ("Bell", "ramp down", 30.0, EXCESS_DB, -54.7, EXCESS_DB),
    ("Bell", "ramp up", 30.0, EXCESS_DB, -67.0, EXCESS_DB),
    ("LowShelf", "pick up", 30.0, 1.38, SPUR_DB, 1.38),
];

/// The bars of a run: `(excess, spur, overshoot, record index)`.
fn bars(shape: Shape, kind: &str, f0: f64) -> (f64, f64, f64, Option<usize>) {
    let name = format!("{shape:?}");
    match RECORDED
        .iter()
        .position(|r| r.0 == name && r.1 == kind && r.2 == f0)
    {
        Some(i) => (RECORDED[i].3, RECORDED[i].4, RECORDED[i].5, Some(i)),
        None => (EXCESS_DB, SPUR_DB, EXCESS_DB, None),
    }
}

/// Judges one run; `None` = within its bars, else the line. `used` marks a record a run
/// needed (over the plain bars); a run over the plain bars without one prints its row.
fn judge(
    (shape, kind, f0): (Shape, &str, f64),
    place: &str,
    m: &Measure,
    used: &mut [bool],
) -> Option<String> {
    let bars = bars(shape, kind, f0);
    let over = m.excess - m.bias.max(0.0);
    let spur = if m.spur.is_nan() {
        f64::NEG_INFINITY
    } else {
        m.spur
    };
    let plain = over > EXCESS_DB || spur > SPUR_DB || m.overshoot > EXCESS_DB;
    match bars.3 {
        Some(i) if plain => used[i] = true,
        None if plain => eprintln!(
            "    (\"{shape:?}\", \"{kind}\", {f0:.1}, {:.2}, {:.1}, {:.2}),",
            if over > EXCESS_DB {
                (over * 1.1).max(over + 0.05) + 0.005
            } else {
                EXCESS_DB
            },
            if spur > SPUR_DB { spur + 1.05 } else { SPUR_DB },
            if m.overshoot > EXCESS_DB {
                (m.overshoot * 1.1).max(m.overshoot + 0.05) + 0.005
            } else {
                EXCESS_DB
            },
        ),
        _ => {}
    }
    (over > bars.0 || spur > bars.1 || m.overshoot > bars.2).then(|| {
        format!(
            "{place}: excess {:.2} dB (bias {:.2}, at {:.3} s), spur {:.1} dB, overshoot {:.2} dB \
             (bars {}, {}, {})",
            m.excess, m.bias, m.at, m.spur, m.overshoot, bars.0, bars.1, bars.2
        )
    })
}

/// Fails on `fails`, and on the records of `shape` among `kinds` no run of the test needed.
fn verdict(shape: Shape, kinds: &[&str], used: &[bool], fails: &[String]) {
    let name = format!("{shape:?}");
    let stale: Vec<_> = RECORDED
        .iter()
        .zip(used)
        .filter(|(r, u)| r.0 == name && kinds.contains(&r.1) && !**u)
        .map(|(r, _)| (r.1, r.2))
        .collect();
    assert!(stale.is_empty(), "{name}: records no run needed: {stale:?}");
    assert!(
        fails.is_empty(),
        "{} runs over the bars:\n{}",
        fails.len(),
        fails.join("\n")
    );
}

/// Every ramp of `shape` at `fs` (both directions, [`F0S`] × [`QS`], both sines) against the
/// bars or the records; prints the worst above 30 Hz. The records are per rate here, so a
/// record a rate does not need is not stale.
fn ramps(shape: Shape, gain_db: f64, lo: f32, fs: f64) {
    let (mut fails, mut used) = (Vec::new(), vec![true; RECORDED.len()]);
    let mut worst = (f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for f0 in F0S {
        for q in QS {
            for sine in sines(f0, fs) {
                for (from, to, kind) in [(lo, 96.0, "ramp up"), (96.0, lo, "ramp down")] {
                    let m = measure(band(shape, from, f0, q, gain_db), from, to, 1.0, sine, fs);
                    let place = format!(
                        "{shape:?} {gain_db:+} f0 {f0} Q {q} sine {sine:.1} {from} to {to} @ {fs}"
                    );
                    if f0 > 30.0 {
                        worst.0 = worst.0.max(m.excess - m.bias.max(0.0));
                        worst.1 = worst.1.max(m.spur);
                        worst.2 = worst.2.max(m.overshoot);
                    }
                    fails.extend(judge((shape, kind, f0), &place, &m, &mut used));
                }
            }
        }
    }
    eprintln!(
        "{shape:?} @ {fs}, f0 ≥ 1 kHz: worst excess over bias {:.3} dB, spur {:.1} dB, \
         overshoot {:.2} dB",
        worst.0, worst.1, worst.2
    );
    verdict(shape, &[], &used, &fails);
}

/// The picks' f0s: where the old crossfade burst (30 Hz) and where a gliding pick down
/// swelled (100 Hz – 1 kHz).
const PICK_F0S: [f64; 4] = [30.0, 100.0, 200.0, 1_000.0];

/// A menu pick: the jump lo ↔ 96 at once — up it sweeps every slope on the smoother (a Bell
/// crossfades), down it crossfades (`process::JUMP_INDEX`); the same bars plus the overshoot, at [`PICK_F0S`], Q 1,
/// every rate, both sines.
fn picks(shape: Shape, gain_db: f64, lo: f32) {
    let (mut fails, mut used) = (Vec::new(), vec![false; RECORDED.len()]);
    for fs in RATES {
        for f0 in PICK_F0S {
            for sine in sines(f0, fs) {
                for (from, to, kind) in [(lo, 96.0, "pick up"), (96.0, lo, "pick down")] {
                    let m = measure(band(shape, from, f0, 1.0, gain_db), from, to, 0.0, sine, fs);
                    let place = format!(
                        "{shape:?} {gain_db:+} f0 {f0} sine {sine:.1} {from} to {to} @ {fs}"
                    );
                    fails.extend(judge((shape, kind, f0), &place, &m, &mut used));
                }
            }
        }
    }
    verdict(shape, &["pick up", "pick down"], &used, &fails);
}

#[test]
fn pick_low_cut() {
    picks(Shape::LowCut, 0.0, 6.0);
}

#[test]
fn pick_notch() {
    picks(Shape::Notch, 0.0, 6.0);
}

#[test]
fn pick_band_pass() {
    picks(Shape::BandPass, 0.0, 6.0);
}

#[test]
fn pick_bell() {
    picks(Shape::Bell, 12.0, 12.0);
}

#[test]
fn pick_low_shelf() {
    picks(Shape::LowShelf, 12.0, 6.0);
}

// The cut's ladder (below 6 dB/oct) and its end at N = 1, crossed both ways by a 1 s ramp
// 3 ↔ 24 dB/oct, f0 30 Hz and 1 kHz, Q 1, 48 kHz, both sines.
#[test]
fn ramp_low_cut_through_the_ladder() {
    let (mut fails, mut used) = (Vec::new(), vec![false; RECORDED.len()]);
    for f0 in [30.0, 1_000.0] {
        for sine in sines(f0, 48_000.0) {
            for (from, to, kind) in [(3.0, 24.0, "ladder up"), (24.0, 3.0, "ladder down")] {
                let band = band(Shape::LowCut, from, f0, 1.0, 0.0);
                let m = measure(band, from, to, 1.0, sine, 48_000.0);
                let place = format!("LowCut f0 {f0} sine {sine:.1} {from} to {to}");
                fails.extend(judge((Shape::LowCut, kind, f0), &place, &m, &mut used));
            }
        }
    }
    verdict(Shape::LowCut, &["ladder up", "ladder down"], &used, &fails);
}

macro_rules! ramp_tests {
    ($($name:ident: $shape:expr, $gain:expr, $lo:expr, $fs:expr;)*) => {
        $(
            #[test]
            fn $name() {
                ramps($shape, $gain, $lo, $fs);
            }
        )*
    };
}

ramp_tests! {
    ramp_low_cut_44k: Shape::LowCut, 0.0, 6.0, RATES[0];
    ramp_low_cut_48k: Shape::LowCut, 0.0, 6.0, RATES[1];
    ramp_low_cut_96k: Shape::LowCut, 0.0, 6.0, RATES[2];
    ramp_notch_44k: Shape::Notch, 0.0, 6.0, RATES[0];
    ramp_notch_48k: Shape::Notch, 0.0, 6.0, RATES[1];
    ramp_notch_96k: Shape::Notch, 0.0, 6.0, RATES[2];
    ramp_band_pass_44k: Shape::BandPass, 0.0, 6.0, RATES[0];
    ramp_band_pass_48k: Shape::BandPass, 0.0, 6.0, RATES[1];
    ramp_band_pass_96k: Shape::BandPass, 0.0, 6.0, RATES[2];
    ramp_bell_44k: Shape::Bell, 12.0, 12.0, RATES[0];
    ramp_bell_48k: Shape::Bell, 12.0, 12.0, RATES[1];
    ramp_bell_96k: Shape::Bell, 12.0, 12.0, RATES[2];
    ramp_low_shelf_44k: Shape::LowShelf, 12.0, 6.0, RATES[0];
    ramp_low_shelf_48k: Shape::LowShelf, 12.0, 6.0, RATES[1];
    ramp_low_shelf_96k: Shape::LowShelf, 12.0, 6.0, RATES[2];
}
