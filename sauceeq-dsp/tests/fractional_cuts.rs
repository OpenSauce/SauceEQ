//! Low / High Cut, Notch and Band Pass between the 6 dB/oct steps, at design level
//! (`filter::design` / `prototype::sections` on `BandParams` with a fractional slope; the host
//! parameter is still an integer index, so nothing here goes through `EqProcessor`).
//!
//! - the analog design: literals between the steps, continuity at every entry (cascade and per
//!   section), the zero from the Q 1 poles, a fine slope sweep;
//! - the digital design: the step left at every entry is pinned (the steps are static digital
//!   steps, crossed by a crossfade; a later change may not widen one), and the glide between
//!   the entries is bounded.
// Tests may index and unwrap: a panic is a failed test.
#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::panic)]

use sauceeq_dsp::band::{BandParams, Shape, Slope};
use sauceeq_dsp::filter::prototype::{Analog, sections};
use sauceeq_dsp::filter::{Biquad, Design, MAX_SECTIONS, Sections, design};
use std::f64::consts::TAU;

const RATES: [f64; 3] = [44_100.0, 48_000.0, 96_000.0];
/// Steps are measured where the entry's cascade is above this.
const FLOOR_DB: f64 = -40.0;
/// N = m ± 1e-4 for the cuts, in dB/oct (Notch / Band Pass: the same distance in dB/oct).
const NEAR_DB_PER_OCT: f32 = 6e-4;
const CUT_QS: [f64; 3] = [0.3, 1.0, 4.0];
const BAND_QS: [f64; 4] = [0.025, 0.3, 1.0, 4.0];
const SHAPES: [Shape; 4] = [Shape::LowCut, Shape::HighCut, Shape::Notch, Shape::BandPass];

fn band(shape: Shape, slope: f32, f0: f64, q: f64) -> BandParams {
    BandParams {
        shape,
        slope: Slope::DbPerOct(slope),
        freq_hz: f0,
        gain_db: 0.0,
        q,
        enabled: true,
    }
}

fn is_cut(shape: Shape) -> bool {
    matches!(shape, Shape::LowCut | Shape::HighCut)
}

/// The entries of `shape`: every multiple of 6 dB/oct from 0 (Notch from 12).
fn entries(shape: Shape) -> impl Iterator<Item = f32> {
    let first = if shape == Shape::Notch { 2 } else { 0 };
    (first..=16u8).map(|m| 6.0 * f32::from(m))
}

/// The sides of `slope` that lie inside the range of `shape` (−1 below, +1 above).
fn sides(shape: Shape, slope: f32) -> impl Iterator<Item = f32> {
    let lowest = if shape == Shape::Notch { 12.0 } else { 0.0 };
    [-1.0f32, 1.0]
        .into_iter()
        .filter(move |&s| !(s < 0.0 && slope <= lowest) && !(s > 0.0 && slope >= 96.0))
}

// ---- the analog design ----

fn analog_db_of(p: &[Analog], x: f64) -> f64 {
    p.iter().map(|a| 10.0 * a.magnitude_sq(x).log10()).sum()
}

fn analog_db(shape: Shape, slope: f32, q: f64, x: f64) -> f64 {
    analog_db_of(
        sections(&band(shape, slope, 1000.0, q)).unwrap().as_slice(),
        x,
    )
}

/// x = f/f0 from 1/1000 to 1000 in 1/24 octave.
fn x_grid() -> Vec<f64> {
    (-240..=240)
        .map(|k| 2f64.powf(f64::from(k) / 24.0))
        .collect()
}

/// `(shape, slope dB/oct, Q, four x = f/f0, the dB at each)`.
type LiteralRow = (Shape, f32, f64, [f64; 4], [f64; 4]);

// The analog literals between the steps (the approach note's `literals.py`, eased, x = f/f0),
// within 1e-4 dB. Off the midpoints LC 7.7 Q 2 and LC 10.5 Q 0.5 pin the cut Q law
// c = 1 + (Q − 1)(N − 1) where the ease moves N (a law c = Q^0.585, or no ease, fails them).
#[test]
fn analog_literals_between_the_steps() {
    let x4 = [0.25, 0.5, 1.0, 2.0];
    let inv = [4.0, 2.0, 1.0, 0.5];
    let notch_x = [0.5, 0.8, 0.9, 1.25];
    let rows: [LiteralRow; 16] = [
        (
            Shape::LowCut,
            7.5,
            1.0,
            x4,
            [-12.6405, -7.1845, -3.0103, -0.9217],
        ),
        (
            Shape::LowCut,
            9.0,
            1.0,
            x4,
            [-14.8192, -8.4510, -3.0103, -0.6695],
        ),
        (
            Shape::LowCut,
            9.0,
            2.0,
            x4,
            [-17.3298, -8.8014, -0.3779, 0.7125],
        ),
        (
            Shape::LowCut,
            9.0,
            0.3,
            x4,
            [-12.3008, -8.1446, -5.1215, -2.5622],
        ),
        (
            Shape::LowCut,
            3.0,
            1.0,
            x4,
            [-7.9035, -5.0869, -2.4127, -0.8089],
        ),
        (
            Shape::LowCut,
            15.0,
            4.0,
            x4,
            [-27.3333, -12.6682, 9.0309, 1.7622],
        ),
        (
            Shape::LowCut,
            7.7,
            2.0,
            x4,
            [-13.9478, -7.5312, -2.1141, -0.2377],
        ),
        (
            Shape::LowCut,
            10.5,
            0.5,
            x4,
            [-16.5652, -11.4462, -6.8588, -3.1243],
        ),
        // LC 45 Q 1 deep in the skirt, and its −3.0103 dB at f0.
        (
            Shape::LowCut,
            45.0,
            1.0,
            [0.25, 0.5, 1.0, 1.0],
            [-87.6052, -44.3883, -3.0103, -3.0103],
        ),
        // High Cut is Low Cut at 1/x.
        (
            Shape::HighCut,
            9.0,
            2.0,
            inv,
            [-17.3298, -8.8014, -0.3779, 0.7125],
        ),
        (
            Shape::HighCut,
            3.0,
            1.0,
            inv,
            [-7.9035, -5.0869, -2.4127, -0.8089],
        ),
        (
            Shape::BandPass,
            9.0,
            1.0,
            x4,
            [-8.0357, -3.0666, 0.0, -3.0666],
        ),
        (
            Shape::BandPass,
            15.0,
            1.0,
            x4,
            [-9.6577, -3.3022, 0.0, -3.3022],
        ),
        (
            Shape::BandPass,
            21.0,
            4.0,
            x4,
            [-26.8852, -18.2302, 0.0, -18.2302],
        ),
        (
            Shape::Notch,
            15.0,
            1.0,
            notch_x,
            [-2.7368, -11.0513, -17.4784, -11.0513],
        ),
        (
            Shape::Notch,
            21.0,
            4.0,
            notch_x,
            [-0.0658, -1.6310, -7.9433, -1.6310],
        ),
    ];
    for (shape, slope, q, xs, want) in rows {
        for (x, want) in xs.into_iter().zip(want) {
            let got = analog_db(shape, slope, q, x);
            assert!(
                (got - want).abs() <= 1e-4,
                "{shape:?} {slope} Q {q} at x {x}: {got:.5} vs {want}"
            );
        }
    }
}

// The zero is fixed by the Q 1 poles (1/z0² = |D(j)|²/2 − 1 with the pairs on their Q 1
// angles): from 12 dB/oct on, the zero section is the same at every Q; between 6 and 12 the
// zero moves with the first pair's Q factor c = 1 + (Q − 1)(N − 1) (at −c·z0; LC 9, N 1.5,
// Q 2: c 1.5).
#[test]
fn the_zero_comes_from_the_q1_poles() {
    let zero_of = |slope: f32, q: f64| -> [f64; 3] {
        let p = sections(&band(Shape::LowCut, slope, 1000.0, q)).unwrap();
        // The zero section: the one numerator that is not a plain high-pass.
        let z: Vec<[f64; 3]> = p
            .as_slice()
            .iter()
            .map(|a| a.num)
            .filter(|n| *n != [1.0, 0.0, 0.0] && *n != [0.0, 1.0, 0.0])
            .collect();
        assert_eq!(z.len(), 1, "LC {slope} Q {q}: {z:?}");
        z[0]
    };
    for slope in [13.0, 15.0, 21.5, 33.0, 57.7, 93.0] {
        let one = zero_of(slope, 1.0);
        for q in [0.3, 2.0, 4.0] {
            assert_eq!(zero_of(slope, q), one, "LC {slope} Q {q}");
        }
    }
    let (q1, q2) = (zero_of(9.0, 1.0), zero_of(9.0, 2.0));
    let c = (q1[1] / q1[0]) / (q2[1] / q2[0]);
    assert!((c - 1.5).abs() < 1e-12, "LC 9 Q 2: c {c}");
}

/// Greedy pairing of two section lists by their curves: each of `n`'s sections with one of
/// `e`'s or with the identity (the shorter list padded; a section born or dying), smallest
/// difference first; the largest paired difference. `curve(side, i)` is section `i`'s dB over
/// the grid (`None` past the end: the identity, 0 dB).
fn paired_step(len_e: usize, len_n: usize, curve: impl Fn(bool, usize) -> Option<Vec<f64>>) -> f64 {
    let len = len_e.max(len_n);
    let curves =
        |side: bool| -> Vec<Option<Vec<f64>>> { (0..len).map(|i| curve(side, i)).collect() };
    let (ce, cn) = (curves(false), curves(true));
    let diff = |a: &Option<Vec<f64>>, b: &Option<Vec<f64>>| -> f64 {
        match (a, b) {
            (Some(a), Some(b)) => a
                .iter()
                .zip(b)
                .map(|(x, y)| (x - y).abs())
                .fold(0.0, f64::max),
            (Some(a), None) | (None, Some(a)) => a.iter().map(|x| x.abs()).fold(0.0, f64::max),
            (None, None) => 0.0,
        }
    };
    let mut cost: Vec<(f64, usize, usize)> = Vec::new();
    for (i, a) in cn.iter().enumerate() {
        for (j, b) in ce.iter().enumerate() {
            cost.push((diff(a, b), i, j));
        }
    }
    cost.sort_by(|x, y| x.0.total_cmp(&y.0));
    let (mut used_n, mut used_e) = (vec![false; len], vec![false; len]);
    let mut worst: f64 = 0.0;
    for (c, i, j) in cost {
        if !used_n[i] && !used_e[j] {
            used_n[i] = true;
            used_e[j] = true;
            worst = worst.max(c);
        }
    }
    worst
}

/// The analog step at `entry ± NEAR_DB_PER_OCT` where the entry is above [`FLOOR_DB`]:
/// (cascade, per section [`paired_step`]).
fn analog_step(shape: Shape, entry: f32, side: f32, q: f64, xs: &[f64]) -> (f64, f64) {
    let e = sections(&band(shape, entry, 1000.0, q)).unwrap();
    let n = sections(&band(shape, entry + side * NEAR_DB_PER_OCT, 1000.0, q)).unwrap();
    let (e, n) = (e.as_slice(), n.as_slice());
    let xs: Vec<f64> = xs
        .iter()
        .copied()
        .filter(|&x| analog_db_of(e, x) > FLOOR_DB)
        .collect();
    let cascade = xs
        .iter()
        .map(|&x| (analog_db_of(n, x) - analog_db_of(e, x)).abs())
        .fold(0.0, f64::max);
    let section = paired_step(e.len(), n.len(), |near, i| {
        let list = if near { n } else { e };
        list.get(i).map(|a| {
            xs.iter()
                .map(|&x| 10.0 * a.magnitude_sq(x).log10())
                .collect()
        })
    });
    (cascade, section)
}

/// The structure points where a section count changes and no pairing holds per section: the
/// ladders' ends (Low / High Cut 6⁻: four first-order sections whose product is the 6 dB/oct
/// cut; Band Pass 12⁻: six sections whose product is the 12 dB/oct Band Pass). The cascade is
/// continuous there; per section the step is pinned ([`LADDER_END_SECTION_PIN_DB`]).
fn ladder_end(shape: Shape, entry: f32, side: f32) -> bool {
    side < 0.0 && ((is_cut(shape) && entry == 6.0) || (shape == Shape::BandPass && entry == 12.0))
}

/// The per-section analog step at a ladder end ([`ladder_end`]): measured 24.9274 dB, + 10 %.
const LADDER_END_SECTION_PIN_DB: f64 = 27.43;

// The analog design is continuous at every entry: N = m ± 1e-4, Q 0.3 / 1 / 4 (Notch / Band
// Pass also 0.025), the cascade within 2e-4 dB where the entry is above −40 dB. Per section
// (greedily paired, a born or dying section against the identity) within 2e-4 dB too, except
// at the ladders' ends ([`ladder_end`]) and where Notch / Band Pass are born at Q < 1/√2 (the
// newborn pair's zero section is no identity once its bandwidth passes 2): pinned there.
#[test]
fn analog_is_continuous_at_every_entry() {
    let xs = x_grid();
    let births = |shape: Shape, entry: f32, side: f32, q: f64| {
        !is_cut(shape)
            && side > 0.0
            && [12.0, 36.0, 60.0, 84.0].contains(&entry)
            && q < std::f64::consts::FRAC_1_SQRT_2
    };
    let (mut worst_cascade, mut worst_section) = (0.0f64, 0.0f64);
    let (mut worst_birth, mut worst_end) = (0.0f64, 0.0f64);
    let mut bad = Vec::new();
    for shape in SHAPES {
        let qs: &[f64] = if is_cut(shape) { &CUT_QS } else { &BAND_QS };
        for entry in entries(shape) {
            for side in sides(shape, entry) {
                for &q in qs {
                    let (c, s) = analog_step(shape, entry, side, q, &xs);
                    let at = format!("{shape:?} {entry} side {side} Q {q}");
                    if c > 2e-4 {
                        bad.push(format!("{at}: cascade {c:e} dB"));
                    }
                    worst_cascade = worst_cascade.max(c);
                    if births(shape, entry, side, q) {
                        worst_birth = worst_birth.max(s);
                    } else if ladder_end(shape, entry, side) {
                        worst_end = worst_end.max(s);
                    } else {
                        if s > 2e-4 {
                            bad.push(format!("{at}: section {s:e} dB"));
                        }
                        worst_section = worst_section.max(s);
                    }
                }
            }
        }
    }
    println!(
        "analog steps: cascade {worst_cascade:.2e} dB, per section {worst_section:.2e} dB; \
         Notch / Band Pass births at Q < 1/√2 per section {worst_birth:.4} dB; ladder ends per \
         section {worst_end:.4} dB"
    );
    assert!(bad.is_empty(), "{bad:#?}");
    assert!(worst_birth <= BIRTH_SECTION_PIN_DB, "{worst_birth} dB");
    assert!(worst_end <= LADDER_END_SECTION_PIN_DB, "{worst_end} dB");
}

/// The per-section analog step of a Notch / Band Pass birth at Q < 1/√2 (12⁺, 36⁺, 60⁺, 84⁺).
/// Measured 70.0843 dB (Q 0.025), + 10 %.
const BIRTH_SECTION_PIN_DB: f64 = 77.1;

/// `true` when every section's poles are strictly inside the unit circle.
fn stable(s: &Sections) -> bool {
    s.as_slice()
        .iter()
        .all(|b| b.a2.abs() < 1.0 && b.a1.abs() < 1.0 + b.a2)
}

// The slope sweep N 0.01 … 16 in steps of 0.01 (0.06 dB/oct; Notch from 12): every design is
// finite, stable and at most 8 sections at Q 0.3 / 1 / 4, f0 30 Hz / 1 kHz / 0.45·fs at
// 44.1 kHz; the analog stop band (Low Cut, Q 1, x 1/1000 … 1/2) never rises as the slope grows.
#[test]
fn slope_sweep_is_finite_stable_and_never_rises() {
    let fs = 44_100.0;
    let mut checked = 0usize;
    for shape in SHAPES {
        for k in 1..=1600u16 {
            let slope = (f64::from(k) * 0.06) as f32;
            if shape == Shape::Notch && slope < 12.0 {
                continue;
            }
            for q in CUT_QS {
                for f0 in [30.0, 1000.0, 0.45 * fs] {
                    let b = band(shape, slope, f0, q);
                    let s = design(&b, Design::Matched, fs).unwrap();
                    let at = format!("{shape:?} {slope} Q {q} f0 {f0}");
                    assert!(s.as_slice().len() <= MAX_SECTIONS, "{at}");
                    assert!(stable(&s), "{at}: {s:?}");
                    let finite = s
                        .as_slice()
                        .iter()
                        .all(|b| [b.b0, b.b1, b.b2, b.a1, b.a2].iter().all(|c| c.is_finite()));
                    assert!(finite, "{at}: {s:?}");
                    checked += 1;
                }
            }
        }
    }
    assert!(checked > 50_000, "{checked}");
    let xs: Vec<f64> = x_grid().into_iter().filter(|&x| x <= 0.5).collect();
    let mut last: Vec<f64> = xs.iter().map(|_| 0.0).collect();
    for k in 1..=1600u16 {
        let slope = (f64::from(k) * 0.06) as f32;
        for (x, prev) in xs.iter().zip(last.iter_mut()) {
            let now = analog_db(Shape::LowCut, slope, 1.0, *x);
            assert!(
                now <= *prev + 1e-9,
                "LC {slope} at x {x}: {now} after {prev}"
            );
            *prev = now;
        }
    }
}

// ---- the digital design ----

/// f0 from 20 Hz in half-octave steps, and 0.45·fs.
fn f0_grid(fs: f64, step_oct: f64) -> Vec<f64> {
    let top = 0.45 * fs;
    let mut out: Vec<f64> = (0..60)
        .map(|k| 20.0 * 2f64.powf(step_oct * f64::from(k)))
        .take_while(|&f| f < top)
        .collect();
    out.push(top);
    out
}

/// The response grid: 10 Hz to just below fs/2, `per_oct` points per octave, as `w`.
fn w_grid(fs: f64, per_oct: f64) -> Vec<(f64, f64)> {
    let top = 0.4999 * fs;
    (0..600)
        .map(|k| 10.0 * 2f64.powf(f64::from(k) / per_oct))
        .take_while(|&f| f < top)
        .map(|f| (f, TAU * f / fs))
        .collect()
}

fn cascade_db(s: &[Biquad], w: f64) -> f64 {
    s.iter().map(|b| 10.0 * b.magnitude_sq(w).log10()).sum()
}

/// The digital step of `near` against `entry` at `fs`: (cascade, per section [`paired_step`])
/// in dB, where the entry's cascade is above [`FLOOR_DB`].
fn digital_step(entry: &BandParams, near: &BandParams, fs: f64, ws: &[(f64, f64)]) -> (f64, f64) {
    let e = design(entry, Design::Matched, fs).unwrap();
    let n = design(near, Design::Matched, fs).unwrap();
    let (e, n) = (e.as_slice(), n.as_slice());
    let ws: Vec<f64> = ws
        .iter()
        .map(|&(_, w)| w)
        .filter(|&w| cascade_db(e, w) > FLOOR_DB)
        .collect();
    let cascade = ws
        .iter()
        .map(|&w| (cascade_db(n, w) - cascade_db(e, w)).abs())
        .fold(0.0, f64::max);
    let section = paired_step(e.len(), n.len(), |near, i| {
        let list = if near { n } else { e };
        list.get(i).map(|b| {
            ws.iter()
                .map(|&w| 10.0 * b.magnitude_sq(w).log10())
                .collect()
        })
    });
    (cascade, section)
}

#[derive(Clone, Copy, Default)]
struct Worst {
    db: f64,
    fs: f64,
    f0: f64,
    q: f64,
}

impl Worst {
    fn take(&mut self, db: f64, fs: f64, f0: f64, q: f64) {
        if db > self.db || self.fs == 0.0 {
            *self = Worst { db, fs, f0, q };
        }
    }
}

/// The pinned digital step at each entry: `(shape, entry dB/oct, side, cascade dB, cascade dB at
/// f0 ≤ 0.1·fs)`, the largest over 44.1 / 48 / 96 kHz, f0 20 Hz … 0.45·fs (half octaves and
/// 0.45·fs), Q 0.3 / 1 / 4 (Notch / Band Pass also 0.025), at N = m ± 1e-4, where the entry is
/// above −40 dB: each the measured step + 10 % or + 1e-4 dB, the larger. The second pin holds
/// the ordinary cutoffs on their own (a worst case near Nyquist would hide a step of several dB
/// at 1 kHz). The steps are static digital steps, crossed by a crossfade; these keep a later
/// change from widening one.
const ENTRY_STEP_PINS: &[(Shape, f32, f32, f64, f64)] = &[
    (Shape::LowCut, 0.0, 1.0, 1.021e-4, 1.020e-4),
    (Shape::LowCut, 6.0, -1.0, 3.916e0, 1.010e-4),
    (Shape::LowCut, 6.0, 1.0, 6.369e0, 1.056e-1),
    (Shape::LowCut, 12.0, -1.0, 2.020e-4, 1.972e-4),
    (Shape::LowCut, 12.0, 1.0, 1.002e-4, 1.002e-4),
    (Shape::LowCut, 18.0, -1.0, 6.061e0, 1.017e-4),
    (Shape::LowCut, 18.0, 1.0, 6.061e0, 8.795e-2),
    (Shape::LowCut, 24.0, -1.0, 1.009e-4, 1.009e-4),
    (Shape::LowCut, 24.0, 1.0, 1.002e-4, 1.002e-4),
    (Shape::LowCut, 30.0, -1.0, 5.390e0, 1.005e-4),
    (Shape::LowCut, 30.0, 1.0, 5.390e0, 6.046e-2),
    (Shape::LowCut, 36.0, -1.0, 1.004e-4, 1.004e-4),
    (Shape::LowCut, 36.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::LowCut, 42.0, -1.0, 4.796e0, 1.003e-4),
    (Shape::LowCut, 42.0, 1.0, 4.796e0, 6.046e-2),
    (Shape::LowCut, 48.0, -1.0, 1.003e-4, 1.003e-4),
    (Shape::LowCut, 48.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::LowCut, 54.0, -1.0, 3.509e0, 1.002e-4),
    (Shape::LowCut, 54.0, 1.0, 3.531e0, 5.126e-2),
    (Shape::LowCut, 60.0, -1.0, 1.002e-4, 1.002e-4),
    (Shape::LowCut, 60.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::LowCut, 66.0, -1.0, 4.697e-1, 1.002e-4),
    (Shape::LowCut, 66.0, 1.0, 4.598e-1, 9.856e-3),
    (Shape::LowCut, 72.0, -1.0, 1.002e-4, 1.001e-4),
    (Shape::LowCut, 72.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::LowCut, 78.0, -1.0, 1.001e-4, 1.001e-4),
    (Shape::LowCut, 78.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::LowCut, 84.0, -1.0, 1.001e-4, 1.001e-4),
    (Shape::LowCut, 84.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::LowCut, 90.0, -1.0, 1.001e-4, 1.001e-4),
    (Shape::LowCut, 90.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::LowCut, 96.0, -1.0, 1.001e-4, 1.001e-4),
    (Shape::HighCut, 0.0, 1.0, 1.021e-4, 1.021e-4),
    (Shape::HighCut, 6.0, -1.0, 1.276e0, 1.280e0),
    (Shape::HighCut, 6.0, 1.0, 1.331e0, 1.336e0),
    (Shape::HighCut, 12.0, -1.0, 1.997e-4, 1.997e-4),
    (Shape::HighCut, 12.0, 1.0, 1.002e-4, 1.002e-4),
    (Shape::HighCut, 18.0, -1.0, 1.243e0, 1.248e0),
    (Shape::HighCut, 18.0, 1.0, 1.243e0, 1.248e0),
    (Shape::HighCut, 24.0, -1.0, 1.009e-4, 1.009e-4),
    (Shape::HighCut, 24.0, 1.0, 1.002e-4, 1.002e-4),
    (Shape::HighCut, 30.0, -1.0, 1.069e0, 4.004e-1),
    (Shape::HighCut, 30.0, 1.0, 1.077e0, 4.019e-1),
    (Shape::HighCut, 36.0, -1.0, 1.004e-4, 1.004e-4),
    (Shape::HighCut, 36.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::HighCut, 42.0, -1.0, 9.053e-1, 1.738e-1),
    (Shape::HighCut, 42.0, 1.0, 9.218e-1, 1.750e-1),
    (Shape::HighCut, 48.0, -1.0, 1.003e-4, 1.003e-4),
    (Shape::HighCut, 48.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::HighCut, 54.0, -1.0, 7.755e-1, 1.055e-1),
    (Shape::HighCut, 54.0, 1.0, 7.997e-1, 1.064e-1),
    (Shape::HighCut, 60.0, -1.0, 1.002e-4, 1.002e-4),
    (Shape::HighCut, 60.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::HighCut, 66.0, -1.0, 6.138e-1, 7.479e-2),
    (Shape::HighCut, 66.0, 1.0, 6.402e-1, 7.554e-2),
    (Shape::HighCut, 72.0, -1.0, 1.001e-4, 1.001e-4),
    (Shape::HighCut, 72.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::HighCut, 78.0, -1.0, 4.961e-1, 5.793e-2),
    (Shape::HighCut, 78.0, 1.0, 5.225e-1, 5.857e-2),
    (Shape::HighCut, 84.0, -1.0, 1.001e-4, 1.001e-4),
    (Shape::HighCut, 84.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::HighCut, 90.0, -1.0, 4.389e-1, 4.357e-2),
    (Shape::HighCut, 90.0, 1.0, 4.642e-1, 4.409e-2),
    (Shape::HighCut, 96.0, -1.0, 1.001e-4, 1.001e-4),
    (Shape::Notch, 12.0, 1.0, 1.133e0, 3.648e-1),
    (Shape::Notch, 18.0, -1.0, 1.002e-4, 1.002e-4),
    (Shape::Notch, 18.0, 1.0, 1.002e-4, 1.002e-4),
    (Shape::Notch, 24.0, -1.0, 4.169e-1, 2.262e-2),
    (Shape::Notch, 24.0, 1.0, 1.002e-4, 1.002e-4),
    (Shape::Notch, 30.0, -1.0, 1.002e-4, 1.002e-4),
    (Shape::Notch, 30.0, 1.0, 1.002e-4, 1.002e-4),
    (Shape::Notch, 36.0, -1.0, 1.276e0, 1.277e-1),
    (Shape::Notch, 36.0, 1.0, 1.100e0, 3.648e-1),
    (Shape::Notch, 42.0, -1.0, 1.002e-4, 1.002e-4),
    (Shape::Notch, 42.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::Notch, 48.0, -1.0, 7.942e-1, 7.954e-2),
    (Shape::Notch, 48.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::Notch, 54.0, -1.0, 1.001e-4, 1.001e-4),
    (Shape::Notch, 54.0, 1.0, 1.002e-4, 1.002e-4),
    (Shape::Notch, 60.0, -1.0, 1.254e0, 1.139e-1),
    (Shape::Notch, 60.0, 1.0, 1.010e0, 3.648e-1),
    (Shape::Notch, 66.0, -1.0, 1.003e-4, 1.003e-4),
    (Shape::Notch, 66.0, 1.0, 1.003e-4, 1.001e-4),
    (Shape::Notch, 72.0, -1.0, 9.460e-1, 9.512e-2),
    (Shape::Notch, 72.0, 1.0, 1.002e-4, 1.002e-4),
    (Shape::Notch, 78.0, -1.0, 1.002e-4, 1.002e-4),
    (Shape::Notch, 78.0, 1.0, 1.002e-4, 1.002e-4),
    (Shape::Notch, 84.0, -1.0, 1.133e0, 9.885e-2),
    (Shape::Notch, 84.0, 1.0, 9.317e-1, 3.648e-1),
    (Shape::Notch, 90.0, -1.0, 1.003e-4, 1.003e-4),
    (Shape::Notch, 90.0, 1.0, 1.002e-4, 1.002e-4),
    (Shape::Notch, 96.0, -1.0, 1.011e0, 9.074e-2),
    (Shape::BandPass, 0.0, 1.0, 1.013e-4, 1.012e-4),
    (Shape::BandPass, 6.0, -1.0, 1.012e-4, 1.011e-4),
    (Shape::BandPass, 6.0, 1.0, 1.012e-4, 1.012e-4),
    (Shape::BandPass, 12.0, -1.0, 6.369e0, 1.647e0),
    (Shape::BandPass, 12.0, 1.0, 6.369e0, 1.646e0),
    (Shape::BandPass, 18.0, -1.0, 1.002e-4, 1.002e-4),
    (Shape::BandPass, 18.0, 1.0, 1.768e-4, 1.398e-4),
    (Shape::BandPass, 24.0, -1.0, 1.276e1, 1.051e-4),
    (Shape::BandPass, 24.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::BandPass, 30.0, -1.0, 1.002e-4, 1.002e-4),
    (Shape::BandPass, 30.0, 1.0, 1.002e-4, 1.002e-4),
    (Shape::BandPass, 36.0, -1.0, 2.409e0, 1.008e-4),
    (Shape::BandPass, 36.0, 1.0, 1.254e0, 3.069e-1),
    (Shape::BandPass, 42.0, -1.0, 1.002e-4, 1.001e-4),
    (Shape::BandPass, 42.0, 1.0, 1.002e-4, 1.001e-4),
    (Shape::BandPass, 48.0, -1.0, 1.221e1, 1.005e-4),
    (Shape::BandPass, 48.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::BandPass, 54.0, -1.0, 1.001e-4, 1.001e-4),
    (Shape::BandPass, 54.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::BandPass, 60.0, -1.0, 2.123e0, 1.003e-4),
    (Shape::BandPass, 60.0, 1.0, 1.166e0, 3.069e-1),
    (Shape::BandPass, 66.0, -1.0, 1.001e-4, 1.001e-4),
    (Shape::BandPass, 66.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::BandPass, 72.0, -1.0, 1.144e1, 1.002e-4),
    (Shape::BandPass, 72.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::BandPass, 78.0, -1.0, 1.001e-4, 1.001e-4),
    (Shape::BandPass, 78.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::BandPass, 84.0, -1.0, 1.947e0, 1.002e-4),
    (Shape::BandPass, 84.0, 1.0, 1.092e0, 3.069e-1),
    (Shape::BandPass, 90.0, -1.0, 1.001e-4, 1.001e-4),
    (Shape::BandPass, 90.0, 1.0, 1.001e-4, 1.001e-4),
    (Shape::BandPass, 96.0, -1.0, 1.089e1, 1.001e-4),
];

/// The rows that take the high-pass solve on both sides (Low Cut, even steps from below: the
/// in-between pair `[1, a, 0]` against the step's `[1, 0, 0]`): within 1e-3 dB.
fn high_pass_path(shape: Shape, entry: f32, side: f32) -> bool {
    shape == Shape::LowCut && side < 0.0 && entry >= 12.0 && (entry / 6.0) % 2.0 == 0.0
}

// The digital step at every entry, pinned (`ENTRY_STEP_PINS`); the high-pass-path rows within
// 1e-3 dB. Prints the table (cascade, per section, cascade at f0 ≤ 0.1·fs) with `--nocapture`.
#[test]
fn entry_steps_are_pinned() {
    println!(
        "| shape | entry | side | cascade dB | at fs / f0 / Q | per section dB | cascade dB, f0 ≤ 0.1·fs |"
    );
    println!("|---|---|---|---|---|---|---|");
    let mut bad = Vec::new();
    let mut rows = 0;
    let mut table = String::new();
    for shape in SHAPES {
        let qs: &[f64] = if is_cut(shape) { &CUT_QS } else { &BAND_QS };
        for entry in entries(shape) {
            for side in sides(shape, entry) {
                let (mut wc, mut ws, mut wl) =
                    (Worst::default(), Worst::default(), Worst::default());
                for fs in RATES {
                    let grid = w_grid(fs, 24.0);
                    for f0 in f0_grid(fs, 0.5) {
                        for &q in qs {
                            let e = band(shape, entry, f0, q);
                            let n = band(shape, entry + side * NEAR_DB_PER_OCT, f0, q);
                            let (c, s) = digital_step(&e, &n, fs, &grid);
                            wc.take(c, fs, f0, q);
                            ws.take(s, fs, f0, q);
                            if f0 <= 0.1 * fs {
                                wl.take(c, fs, f0, q);
                            }
                        }
                    }
                }
                let sign = if side < 0.0 { "−" } else { "+" };
                println!(
                    "| {shape:?} | {entry} | {sign} | {:.2e} | {} / {:.0} / {} | {:.2e} | {:.2e} |",
                    wc.db, wc.fs, wc.f0, wc.q, ws.db, wl.db
                );
                rows += 1;
                let pin = ENTRY_STEP_PINS
                    .iter()
                    .find(|&&(s, e, d, ..)| s == shape && e == entry && d == side);
                table.push_str(&format!(
                    "    (Shape::{shape:?}, {entry:.1}, {side:.1}, {:.3e}, {:.3e}),\n",
                    pin.map_or(wc.db, |p| p.3),
                    (wl.db * 1.1).max(wl.db + 1e-4)
                ));
                match pin {
                    Some(&(.., pin, low)) => {
                        if wc.db > pin {
                            bad.push(format!(
                                "{shape:?} {entry}{sign}: {:.3e} dB over its pin {pin:e}",
                                wc.db
                            ));
                        }
                        if wl.db > low {
                            bad.push(format!(
                                "{shape:?} {entry}{sign}: {:.3e} dB at f0 ≤ 0.1·fs over its pin {low:e}",
                                wl.db
                            ));
                        }
                    }
                    None => bad.push(format!(
                        "{shape:?} {entry}{sign}: no pin ({:.3e} dB)",
                        wc.db
                    )),
                }
                if high_pass_path(shape, entry, side) && wc.db > 1e-3 {
                    bad.push(format!(
                        "{shape:?} {entry}{sign} (high-pass path): {:.3e} dB over 1e-3",
                        wc.db
                    ));
                }
            }
        }
    }
    println!("{table}");
    assert_eq!(rows, ENTRY_STEP_PINS.len(), "one pin per row");
    assert!(bad.is_empty(), "{bad:#?}");
}

/// **The mid-step glide misses**: `(shape, lower slope dB/oct, Q, fs, f0 Hz, dB)`, each a
/// 0.02 dB/oct step whose digital change exceeds the bound of [`mid_step_glide`] (measured; the
/// cause is not traced, and no remedy is part of this design). A recorded miss may not grow
/// (its dB is the measured value rounded up), a new one fails, and a miss that meets the bound
/// must leave the list.
const GLIDE_MISSES: &[(Shape, f32, f64, f64, f64, f64)] = &[
    // Notch, Q 0.3, f0 at 0.427·fs: 0.649 dB against the analog's 0.116 (at 11.5 kHz / 23.0 kHz).
    (Shape::Notch, 22.64, 0.3, 48_000.0, 20_480.0, 0.650),
    (Shape::Notch, 22.64, 0.3, 96_000.0, 40_960.0, 0.650),
    // 0.613 dB against the analog's 0.027 (at 10.8 kHz / 21.7 kHz).
    (Shape::Notch, 71.46, 0.3, 48_000.0, 20_480.0, 0.614),
    (Shape::Notch, 71.46, 0.3, 96_000.0, 40_960.0, 0.614),
    // Band Pass, Q 4, f0 at 0.21 – 0.23·fs: 0.544 / 0.512 dB against the analog's 0.135 / 0.138.
    (Shape::BandPass, 22.84, 4.0, 44_100.0, 10_240.0, 0.545),
    (Shape::BandPass, 22.86, 4.0, 48_000.0, 10_240.0, 0.513),
    (Shape::BandPass, 22.86, 4.0, 96_000.0, 20_480.0, 0.513),
];

/// The glide between the entries: 0.02 dB/oct steps over each whole 6 dB/oct step, ± 0.5 dB/oct
/// of an entry excluded; Q 0.3 / 1 / 4; 44.1 / 48 / 96 kHz; f0 20 Hz … 0.45·fs (octaves and
/// 0.45·fs); 10 Hz … 0.4999·fs at 12 points per octave where the lower slope is above −40 dB.
/// The digital change per 0.02 dB/oct is at most max(0.5 dB, the analog design's own change
/// there + 0.3 dB). Returns the largest digital change, where, and the analog change beside it.
fn mid_step_glide(shape: Shape) {
    const STEP: f64 = 0.02;
    let first = if shape == Shape::Notch { 2 } else { 0 };
    let (mut worst, mut at, mut worst_analog) = (0.0f64, String::new(), 0.0f64);
    let mut over = Vec::new();
    let mut recorded = 0;
    for fs in RATES {
        let grid = w_grid(fs, 12.0);
        for f0 in f0_grid(fs, 1.0) {
            let xs: Vec<f64> = grid.iter().map(|&(f, _)| f / f0).collect();
            for q in CUT_QS {
                for m in first..16u8 {
                    let lo = 6.0 * f64::from(m);
                    let mut prev: Option<(f32, Vec<f64>, Vec<f64>)> = None;
                    for j in 0..=250u16 {
                        let s = lo + 0.5 + STEP * f64::from(j);
                        if s > lo + 5.5 + 1e-9 {
                            break;
                        }
                        let slope = s as f32;
                        let d = design(&band(shape, slope, f0, q), Design::Matched, fs).unwrap();
                        let p = sections(&band(shape, slope, f0, q)).unwrap();
                        let dig: Vec<f64> = grid
                            .iter()
                            .map(|&(_, w)| cascade_db(d.as_slice(), w))
                            .collect();
                        let ana: Vec<f64> =
                            xs.iter().map(|&x| analog_db_of(p.as_slice(), x)).collect();
                        if let Some((ps, pd, pa)) = &prev {
                            let (mut dd, mut da, mut k_at) = (0.0f64, 0.0f64, 0);
                            for k in 0..grid.len() {
                                if pd[k] <= FLOOR_DB {
                                    continue;
                                }
                                da = da.max((ana[k] - pa[k]).abs());
                                let c = (dig[k] - pd[k]).abs();
                                if c > dd {
                                    (dd, k_at) = (c, k);
                                }
                            }
                            let bound = 0.5f64.max(da + 0.3);
                            let here = format!(
                                "{shape:?} {ps} → {slope} Q {q} f0 {f0:.0} @ {fs} at {:.0} Hz",
                                grid[k_at].0
                            );
                            if dd > bound {
                                let rec =
                                    GLIDE_MISSES.iter().find(|&&(sh, sl, rq, rfs, rf0, _)| {
                                        sh == shape
                                            && (sl - *ps).abs() < 1e-3
                                            && rq == q
                                            && rfs == fs
                                            && (rf0 - f0).abs() < 0.5
                                    });
                                match rec {
                                    Some(&(.., db)) if dd <= db => recorded += 1,
                                    Some(&(.., db)) => over.push(format!(
                                        "{here}: {dd:.4} dB, analog {da:.3}, recorded {db}"
                                    )),
                                    None => {
                                        over.push(format!("{here}: {dd:.4} dB, analog {da:.3}"))
                                    }
                                }
                            }
                            if dd > worst {
                                (worst, at, worst_analog) = (dd, here, da);
                            }
                        }
                        prev = Some((slope, dig, ana));
                    }
                }
            }
        }
    }
    println!(
        "{shape:?}: largest digital change per 0.02 dB/oct {worst:.3} dB ({at}), analog there \
         {worst_analog:.3} dB; {} over the bound",
        over.len()
    );
    assert!(over.is_empty(), "{} over the bound: {over:#?}", over.len());
    let records = GLIDE_MISSES.iter().filter(|r| r.0 == shape).count();
    assert_eq!(
        recorded, records,
        "a recorded miss meets the bound: leave GLIDE_MISSES"
    );
}

#[test]
fn mid_step_glide_low_cut() {
    mid_step_glide(Shape::LowCut);
}

#[test]
fn mid_step_glide_high_cut() {
    mid_step_glide(Shape::HighCut);
}

#[test]
fn mid_step_glide_notch() {
    mid_step_glide(Shape::Notch);
}

#[test]
fn mid_step_glide_band_pass() {
    mid_step_glide(Shape::BandPass);
}

/// The largest |digital − analog| in dB of `shape` at `slope` over 44.1 / 48 / 96 kHz, f0 20 Hz
/// … 0.1·fs (half octaves), Q 0.3 / 1 / 4, 10 Hz … 0.4999·fs at 24 points per octave, where the
/// analog is above −40 dB.
fn digital_error(shape: Shape, slope: f32) -> f64 {
    let mut worst = 0.0f64;
    for fs in RATES {
        let grid = w_grid(fs, 24.0);
        for f0 in f0_grid(fs, 0.5).into_iter().filter(|&f| f <= 0.1 * fs) {
            for q in CUT_QS {
                let b = band(shape, slope, f0, q);
                let d = design(&b, Design::Matched, fs).unwrap();
                let p = sections(&b).unwrap();
                for &(f, w) in &grid {
                    let ana = analog_db_of(p.as_slice(), f / f0);
                    if ana > FLOOR_DB {
                        worst = worst.max((cascade_db(d.as_slice(), w) - ana).abs());
                    }
                }
            }
        }
    }
    worst
}

/// **The in-between designs further from their analog design than their steps**, at f0 ≤
/// 0.1·fs: `(shape, the step below dB/oct, dB)`, the largest [`digital_error`] of the segment's
/// in-between slopes, measured + 10 % (+ 1e-3 dB). They may not grow; a segment that meets its
/// steps' bound must leave the list.
const BETWEEN_ERRORS: &[(Shape, f32, f64)] = &[
    (Shape::LowCut, 18.0, 0.3768),
    (Shape::LowCut, 30.0, 0.2050),
    // The steep Low Cuts' shared-map fade (48 → 72 dB/oct): its reading at 54.25 dB/oct, 0.1904
    // dB, sits at f0 3620 Hz, Q 4, 44.1 kHz, f ≈ 21.7 kHz (0.49·fs), the top of the range, where
    // the fade lands between its two designs (today's design reads 0.2242 there). The steps it is
    // compared with fall faster with the fade (54: 0.1648, 60: 0.1231); no fade start removes it
    // without touching the slopes at and below 48 dB/oct.
    (Shape::LowCut, 54.0, 0.2104),
    (Shape::HighCut, 0.0, 1.0009),
    (Shape::HighCut, 12.0, 1.9273),
    (Shape::HighCut, 18.0, 1.9987),
    (Shape::HighCut, 30.0, 0.5736),
    (Shape::HighCut, 36.0, 0.2751),
    (Shape::HighCut, 42.0, 0.2514),
    (Shape::HighCut, 48.0, 0.1655),
    (Shape::HighCut, 54.0, 0.1582),
    (Shape::HighCut, 60.0, 0.1158),
    (Shape::HighCut, 66.0, 0.1172),
    (Shape::HighCut, 72.0, 0.0938),
    (Shape::HighCut, 78.0, 0.0949),
    (Shape::HighCut, 84.0, 0.0732),
    (Shape::HighCut, 90.0, 0.0740),
];

// The digital design between the steps stays as close to its analog design as the steps do: at
// f0 ≤ 0.1·fs ([`digital_error`]), each in-between slope 0.25, 0.75 … 5.75 dB/oct above a step
// (every 0.5 dB/oct) within the larger error of its two neighbouring steps + 10 % (+ 1e-3 dB),
// or within its segment's recorded error ([`BETWEEN_ERRORS`]). A wrong but smooth realisation
// between the steps fails it (a 10 % error in where the high-pass family's second zero lands:
// Low Cut).
#[test]
fn digital_matches_analog_between_the_steps() {
    let mut bad = Vec::new();
    let mut table = String::new();
    for shape in SHAPES {
        let first = if shape == Shape::Notch { 2 } else { 0 };
        let at_steps: Vec<f64> = entries(shape).map(|e| digital_error(shape, e)).collect();
        for (k, m) in (first..16u8).enumerate() {
            let entry = 6.0 * f32::from(m);
            let steps = at_steps[k].max(at_steps[k + 1]) * 1.1 + 1e-3;
            let (mut worst, mut at) = (0.0f64, 0.0f32);
            for j in 0..12u8 {
                let slope = entry + 0.25 + 0.5 * f32::from(j);
                let e = digital_error(shape, slope);
                if e > worst {
                    (worst, at) = (e, slope);
                }
            }
            let rec = BETWEEN_ERRORS
                .iter()
                .find(|r| r.0 == shape && r.1 == entry)
                .map(|r| r.2);
            if worst > steps {
                table.push_str(&format!(
                    "    (Shape::{shape:?}, {entry:.1}, {:.4}),\n",
                    worst * 1.1 + 1e-3
                ));
            }
            println!(
                "{shape:?} {entry} → {}: digital − analog {worst:.4} dB (at {at}), steps {:.4} / \
                 {:.4}, recorded {rec:?}",
                entry + 6.0,
                at_steps[k],
                at_steps[k + 1]
            );
            match rec {
                Some(r) if worst > r => bad.push(format!("{shape:?} {entry}: {worst:.4} over {r}")),
                Some(_) if worst <= steps => bad.push(format!(
                    "{shape:?} {entry}: meets its steps, leave BETWEEN_ERRORS"
                )),
                Some(_) => {}
                None if worst > steps => bad.push(format!(
                    "{shape:?} {entry}: {worst:.4} at {at} over {steps:.4}"
                )),
                None => {}
            }
        }
    }
    println!("{table}");
    assert!(bad.is_empty(), "{bad:#?}");
}
