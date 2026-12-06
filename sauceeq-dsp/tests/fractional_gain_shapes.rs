//! Bell, Low / High Shelf, Tilt Shelf and All Pass between the 6 dB/oct steps, at design level
//! (`filter::design` / `prototype::sections` on `BandParams` with a fractional slope; the host
//! parameter is still an integer index, so nothing here goes through the processor but
//! `tests/processor_response.rs`'s cases).
//!
//! - the analog design: literals between the steps, the centre gain and plateau exact at every
//!   slope, the in-between response inside its two neighbours' envelope, continuity at every
//!   step (cascade and per section);
//! - the digital design: the step left at every entry is pinned (static steps crossed by a
//!   crossfade; a later change may not widen one), the Bell's ζ = 1 crossing measured, the glide
//!   between the entries bounded, the digital design close to its analog design at f0 ≤ 0.1·fs.
// Tests may index and unwrap: a panic is a failed test.
#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::panic)]

use Shape::{AllPass, Bell, HighShelf, LowShelf, TiltShelf};
use sauceeq_dsp::band::{BandParams, Shape, Slope};
use sauceeq_dsp::filter::prototype::{Analog, sections};
use sauceeq_dsp::filter::{Biquad, Design, MAX_SECTIONS, Sections, design};
use std::f64::consts::TAU;

const RATES: [f64; 3] = [44_100.0, 48_000.0, 96_000.0];
/// N = m ± 1e-4 in dB/oct.
const NEAR_DB_PER_OCT: f32 = 6e-4;
const QS: [f64; 3] = [0.3, 1.0, 4.0];
const SHAPES: [Shape; 5] = [Bell, LowShelf, HighShelf, TiltShelf, AllPass];
/// The gains a shape is measured at. A Bell or Tilt Shelf cut is its boost inverted section by
/// section in the digital design (`filter::design`), so its digital changes equal the boost's:
/// the boosts only. The shelves design a cut directly: both signs.
fn gains(shape: Shape) -> &'static [f64] {
    match shape {
        Bell | TiltShelf => &[3.0, 12.0, 30.0],
        AllPass => &[0.0],
        _ => &[-30.0, -12.0, -3.0, 3.0, 12.0, 30.0],
    }
}

fn band(shape: Shape, slope: f32, f0: f64, gain_db: f64, q: f64) -> BandParams {
    BandParams {
        shape,
        slope: Slope::DbPerOct(slope),
        freq_hz: f0,
        gain_db,
        q,
        enabled: true,
    }
}

/// The lowest step of `shape` in 6 dB/oct (the Bell's is 12 dB/oct).
fn first_step(shape: Shape) -> u8 {
    if shape == Bell { 2 } else { 0 }
}

/// The entries of `shape`: every multiple of 6 dB/oct from its first step.
fn entries(shape: Shape) -> impl Iterator<Item = f32> {
    (first_step(shape)..=16u8).map(|m| 6.0 * f32::from(m))
}

/// The sides of `slope` inside the range of `shape` (−1 below, +1 above).
fn sides(shape: Shape, slope: f32) -> impl Iterator<Item = f32> {
    let lowest = 6.0 * f32::from(first_step(shape));
    [-1.0f32, 1.0]
        .into_iter()
        .filter(move |&s| !(s < 0.0 && slope <= lowest) && !(s > 0.0 && slope >= 96.0))
}

/// The slope at the eased position `alpha` inside the step above `6·m` dB/oct: `t` with
/// `3t² − 2t³ = alpha` (bisection).
fn slope_at(m: u8, alpha: f64) -> f32 {
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    for _ in 0..60 {
        let t = 0.5 * (lo + hi);
        if t * t * (3.0 - 2.0 * t) < alpha {
            lo = t;
        } else {
            hi = t;
        }
    }
    (6.0 * (f64::from(m) + 0.5 * (lo + hi))) as f32
}

// ---- the analog design ----

fn analog_db_of(p: &[Analog], x: f64) -> f64 {
    p.iter().map(|a| 10.0 * a.magnitude_sq(x).log10()).sum()
}

/// Section `a`'s phase at `x = f/f0` in degrees, continuous for an all-pass section (its
/// denominator's angle lies in (0°, 180°)).
fn all_pass_phase_deg(a: &Analog, x: f64) -> f64 {
    -2.0 * (a.den[1] * x)
        .atan2(a.den[2] - a.den[0] * x * x)
        .to_degrees()
}

fn analog_phase_of(p: &[Analog], x: f64) -> f64 {
    p.iter().map(|a| all_pass_phase_deg(a, x)).sum()
}

fn proto(shape: Shape, slope: f32, gain_db: f64, q: f64) -> Vec<Analog> {
    sections(&band(shape, slope, 1000.0, gain_db, q))
        .unwrap()
        .as_slice()
        .to_vec()
}

/// x = f/f0 from 1/1000 to 1000 in 1/24 octave.
fn x_grid() -> Vec<f64> {
    (-240..=240)
        .map(|k| 2f64.powf(f64::from(k) / 24.0))
        .collect()
}

/// `(shape, slope dB/oct, gain dB, Q, (x, dB) or (x, degrees) for the All Pass)`.
type Literal = (Shape, f32, f64, f64, &'static [(f64, f64)]);

/// The analog literals between the steps, from the approach note's `literals.py` (eased, x =
/// f/f0; the Tilt Shelf as its 2·G high shelf less G, the All Pass's phase in degrees). Bell 13
/// +30 Q 0.3 and 39 +30 Q 0.3 sit where the merged slot's ζ > 1 at bw·ρ > 2 (the two real
/// low-pass roots' sections); Bell 40 +12 Q 0.5 past its ζ = 1 crossing.
const LITERALS: &[Literal] = &[
    (
        Bell,
        15.0,
        12.0,
        1.0,
        &[(0.5, 5.6370), (0.7, 9.5566), (0.85, 11.4304), (1.0, 12.0)],
    ),
    (
        Bell,
        13.5,
        -12.0,
        1.0,
        &[
            (0.5, -5.6777),
            (0.7, -9.2693),
            (0.85, -11.2874),
            (1.0, -12.0),
        ],
    ),
    (
        Bell,
        60.0,
        30.0,
        4.0,
        &[(0.7, 0.0982), (0.85, 18.2281), (1.0, 30.0)],
    ),
    (
        Bell,
        13.0,
        30.0,
        0.3,
        &[(0.5, 23.9355), (0.7, 27.6617), (0.85, 29.4196), (1.0, 30.0)],
    ),
    (
        Bell,
        39.0,
        30.0,
        0.3,
        &[(0.5, 29.7385), (0.7, 29.9451), (1.0, 30.0)],
    ),
    (
        Bell,
        40.0,
        12.0,
        0.5,
        &[(0.5, 11.5604), (0.7, 11.9242), (0.85, 11.9838), (1.0, 12.0)],
    ),
    (
        Bell,
        63.0,
        -6.0,
        4.0,
        &[(0.5, -0.0128), (0.7, -0.0487), (0.85, -4.1130), (1.0, -6.0)],
    ),
    (
        LowShelf,
        9.0,
        12.0,
        1.0,
        &[(0.25, 11.5260), (0.5, 10.0564), (1.0, 6.0), (2.0, 1.9436)],
    ),
    (
        LowShelf,
        7.5,
        -12.0,
        2.0,
        &[
            (0.25, -11.3087),
            (0.5, -9.6223),
            (1.0, -6.0),
            (2.0, -2.3777),
        ],
    ),
    (
        LowShelf,
        45.0,
        6.0,
        0.5,
        &[(0.25, 5.9910), (0.5, 5.9251), (1.0, 3.0), (2.0, 0.0749)],
    ),
    (
        LowShelf,
        16.5,
        12.0,
        4.0,
        &[(0.25, 12.2888), (0.5, 13.4015), (1.0, 6.0), (2.0, -1.4015)],
    ),
    (
        LowShelf,
        3.0,
        -30.0,
        1.0,
        &[
            (0.25, -13.7400),
            (0.5, -11.3762),
            (1.0, -7.5),
            (2.0, -3.6238),
        ],
    ),
    (
        HighShelf,
        9.0,
        12.0,
        1.0,
        &[(0.25, 0.4740), (0.5, 1.9436), (1.0, 6.0), (2.0, 10.0564)],
    ),
    (
        TiltShelf,
        9.0,
        6.0,
        1.0,
        &[(0.25, -5.5260), (0.5, -4.0564), (1.0, 0.0), (2.0, 4.0564)],
    ),
    (
        TiltShelf,
        27.0,
        -12.0,
        2.0,
        &[(0.25, 12.1324), (0.5, 12.7693), (1.0, 0.0), (2.0, -12.7693)],
    ),
    (
        AllPass,
        9.0,
        0.0,
        1.0,
        &[(0.5, -69.194), (1.0, -135.0), (2.0, -225.0)],
    ),
    (
        AllPass,
        15.0,
        0.0,
        4.0,
        &[(0.5, -50.823), (1.0, -233.130), (2.0, -427.250)],
    ),
    (
        AllPass,
        3.0,
        0.0,
        1.0,
        &[(0.5, -28.072), (1.0, -53.130), (2.0, -90.0)],
    ),
    (
        AllPass,
        51.0,
        0.0,
        0.5,
        &[(0.5, -348.327), (1.0, -773.130), (2.0, -1209.746)],
    ),
];

// The analog literals within 1e-4 dB (the All Pass within 1e-3°).
#[test]
fn analog_literals_between_the_steps() {
    let mut bad = Vec::new();
    for &(shape, slope, gain, q, points) in LITERALS {
        let p = proto(shape, slope, gain, q);
        for &(x, want) in points {
            let (got, tol) = if shape == AllPass {
                (analog_phase_of(&p, x), 1e-3)
            } else {
                (analog_db_of(&p, x), 1e-4)
            };
            if (got - want).abs() > tol {
                bad.push(format!(
                    "{shape:?} {slope} {gain:+} Q {q} at x {x}: {got:.5} want {want}"
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

// The Bell's centre gain and the shelves' plateau are exactly the gain at every slope (the
// exponents sum to ½ per root pair-equivalent): within 1e-9 dB over 0.1 … 95.9 dB/oct in 0.1
// dB/oct steps, Q 0.3 / 1 / 4, ±3 / ±12 / ±30 dB; the Tilt Shelf at ∓G below and ±G above, the
// All Pass at 0 dB everywhere. Below 6 dB/oct (the flat 0 dB/oct step below) the shelves' and
// the Tilt's gain grows with the eased position: s(t)·G at t = slope/6.
#[test]
fn centre_gain_and_plateau_are_exact_at_every_slope() {
    let mut worst = 0.0f64;
    for k in 1..960u16 {
        let slope = f32::from(k) * 0.1;
        for q in QS {
            for gain in [-30.0, -12.0, -3.0, 3.0, 12.0, 30.0] {
                let mut check = |got: f64, want: f64, at: &str| {
                    worst = worst.max((got - want).abs());
                    assert!(
                        (got - want).abs() < 1e-9,
                        "{at} {slope} {gain} Q {q}: {got}"
                    );
                };
                if slope > 12.0 {
                    check(
                        analog_db_of(&proto(Bell, slope, gain, q), 1.0),
                        gain,
                        "Bell",
                    );
                }
                let t = f64::from(slope) / 6.0;
                let g = if t < 1.0 {
                    gain * t * t * (3.0 - 2.0 * t)
                } else {
                    gain
                };
                let ls = proto(LowShelf, slope, gain, q);
                check(analog_db_of(&ls, 0.0), g, "Low Shelf DC");
                check(analog_db_of(&ls, 1e9), 0.0, "Low Shelf top");
                let hs = proto(HighShelf, slope, gain, q);
                check(analog_db_of(&hs, 0.0), 0.0, "High Shelf DC");
                check(analog_db_of(&hs, 1e9), g, "High Shelf top");
                let tilt = proto(TiltShelf, slope, gain, q);
                check(analog_db_of(&tilt, 0.0), -g, "Tilt DC");
                check(analog_db_of(&tilt, 1e9), g, "Tilt top");
                let ap = proto(AllPass, slope, 0.0, q);
                for x in [0.1, 1.0, 10.0] {
                    check(analog_db_of(&ap, x), 0.0, "All Pass");
                }
            }
        }
    }
    println!("centre gain / plateau: worst {worst:.2e} dB");
}

/// The approach note's §2.3 table for slot interpolation, (iii): the largest dB by which the
/// in-between response leaves its two neighbours' envelope, per |gain| 3 / 12 / 30 (rows) and Q
/// 0.5 / 1 / 4 (columns).
const ENVELOPE_BELL: [[f64; 3]; 3] = [
    [0.006, 0.006, 0.006],
    [0.030, 0.030, 0.030],
    [0.088, 0.088, 0.085],
];
const ENVELOPE_SHELF: [[f64; 3]; 3] = [
    [0.000, 0.005, 0.042],
    [0.001, 0.023, 0.222],
    [0.004, 0.079, 0.879],
];
/// The Tilt Shelf's worst (its 60 dB shelf inside at ±30 dB, Q 4, 12 → 18 dB/oct).
const ENVELOPE_TILT: f64 = 2.127;

// The in-between response stays inside its two neighbours' envelope within the §2.3 table + 0.01
// dB: α = ¼, ½, ¾ of every step, x 0.01 … 100 (2001 points), ±3 / ±12 / ±30 dB, Q 0.5 / 1 / 4;
// the All Pass's phase within 1e-3°.
#[test]
fn in_between_stays_inside_its_neighbours() {
    let xs: Vec<f64> = (0..=2000)
        .map(|k| 10f64.powf(-2.0 + 4.0 * f64::from(k) / 2000.0))
        .collect();
    let mut bad = Vec::new();
    for shape in SHAPES {
        let mut worst = (0.0f64, String::new());
        for m in first_step(shape)..16u8 {
            let (lo, hi) = (6.0 * f32::from(m), 6.0 * f32::from(m + 1));
            for (qi, q) in [0.5, 1.0, 4.0].into_iter().enumerate() {
                let gains: &[f64] = if shape == AllPass {
                    &[0.0]
                } else {
                    &[-30.0, -12.0, -3.0, 3.0, 12.0, 30.0]
                };
                for &gain in gains {
                    let eval = |p: &[Analog], x: f64| {
                        if shape == AllPass {
                            analog_phase_of(p, x)
                        } else {
                            analog_db_of(p, x)
                        }
                    };
                    let (a, b) = (proto(shape, lo, gain, q), proto(shape, hi, gain, q));
                    let (ca, cb): (Vec<f64>, Vec<f64>) =
                        xs.iter().map(|&x| (eval(&a, x), eval(&b, x))).unzip();
                    for alpha in [0.25, 0.5, 0.75] {
                        let slope = slope_at(m, alpha);
                        let mid = proto(shape, slope, gain, q);
                        let dev = xs
                            .iter()
                            .zip(ca.iter().zip(&cb))
                            .map(|(&x, (&ya, &yb))| {
                                let y = eval(&mid, x);
                                (ya.min(yb) - y).max(y - ya.max(yb))
                            })
                            .fold(0.0f64, f64::max);
                        let gi = match gain.abs() {
                            g if g < 5.0 => 0,
                            g if g < 20.0 => 1,
                            _ => 2,
                        };
                        let bound = match shape {
                            AllPass => 1e-3,
                            Bell => ENVELOPE_BELL[gi][qi] + 0.01,
                            TiltShelf => ENVELOPE_TILT + 0.01,
                            _ => ENVELOPE_SHELF[gi][qi] + 0.01,
                        };
                        let at = format!("{lo}–{hi} α {alpha} {gain:+} Q {q}");
                        if dev > bound {
                            bad.push(format!("{shape:?} {at}: {dev:.4} over {bound}"));
                        }
                        if dev > worst.0 {
                            worst = (dev, at);
                        }
                    }
                }
            }
        }
        println!(
            "{shape:?}: outside the neighbours' envelope {:.4} ({})",
            worst.0, worst.1
        );
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Greedy pairing of two section lists by their curves: each of `n`'s sections with one of
/// `e`'s or with the identity (the shorter list padded; a section born or dying), smallest
/// difference first; the largest paired difference. `curve(side, i)` is section `i`'s curve over
/// the grid (`None` past the end: the identity, 0).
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

// The analog design is continuous at every entry: N = m ± 1e-4, Q 0.3 / 1 / 4, ±3 / ±12 / ±30
// dB: the cascade and each section (greedily paired, a born or dying section against the
// identity) within 2e-4 dB over x 1/1000 … 1000; the All Pass's phase within 4e-3° (a newborn
// first-order section turns the phase by 2·atan(α·x): 3.5e-3° at x 1000, α = s(1e-4) = 3e-8). Node a's
// real root merged into a pair is the pair's first section (Bell) or the pair (shelf, with the
// pad's cancelling factor); a step's own design (with the 18 dB/oct Bell's fitted damping) is
// what the design approaches from below.
#[test]
fn analog_is_continuous_at_every_entry() {
    let xs = x_grid();
    let (mut worst_cascade, mut worst_section) = (0.0f64, 0.0f64);
    let mut bad = Vec::new();
    for shape in SHAPES {
        let gains: &[f64] = if shape == AllPass {
            &[0.0]
        } else {
            &[-30.0, -12.0, -3.0, 3.0, 12.0, 30.0]
        };
        for entry in entries(shape) {
            for side in sides(shape, entry) {
                for q in QS {
                    for &gain in gains {
                        let e = proto(shape, entry, gain, q);
                        let n = proto(shape, entry + side * NEAR_DB_PER_OCT, gain, q);
                        let curve = |a: &Analog, x: f64| {
                            if shape == AllPass {
                                all_pass_phase_deg(a, x)
                            } else {
                                10.0 * a.magnitude_sq(x).log10()
                            }
                        };
                        let total =
                            |p: &[Analog], x: f64| p.iter().map(|a| curve(a, x)).sum::<f64>();
                        let c = xs
                            .iter()
                            .map(|&x| (total(&n, x) - total(&e, x)).abs())
                            .fold(0.0, f64::max);
                        let s = paired_step(e.len(), n.len(), |near, i| {
                            let list = if near { &n } else { &e };
                            list.get(i)
                                .map(|a| xs.iter().map(|&x| curve(a, x)).collect())
                        });
                        let at = format!("{shape:?} {entry} side {side} {gain:+} Q {q}");
                        let bound = if shape == AllPass { 4e-3 } else { 2e-4 };
                        if c > bound || s > bound {
                            bad.push(format!("{at}: cascade {c:e}, section {s:e}"));
                        }
                        worst_cascade = worst_cascade.max(c);
                        worst_section = worst_section.max(s);
                    }
                }
            }
        }
    }
    println!("analog steps: cascade {worst_cascade:.2e}, per section {worst_section:.2e}");
    assert!(bad.is_empty(), "{bad:#?}");
}

// ---- the digital design ----

/// `(f, w, cos w, sin w, cos 2w, sin 2w)`: a response point with its trigonometry, once.
#[derive(Clone, Copy)]
struct Point {
    f: f64,
    c1: f64,
    s1: f64,
    c2: f64,
    s2: f64,
}

/// 10 Hz to just below fs/2, `per_oct` points per octave.
fn w_grid(fs: f64, per_oct: f64) -> Vec<Point> {
    let top = 0.4999 * fs;
    (0..600)
        .map(|k| 10.0 * 2f64.powf(f64::from(k) / per_oct))
        .take_while(|&f| f < top)
        .map(|f| {
            let w = TAU * f / fs;
            let ((s1, c1), (s2, c2)) = (w.sin_cos(), (2.0 * w).sin_cos());
            Point { f, c1, s1, c2, s2 }
        })
        .collect()
}

/// f0 from 20 Hz in steps of `step_oct` octaves, and 0.45·fs.
fn f0_grid(fs: f64, step_oct: f64) -> Vec<f64> {
    let top = 0.45 * fs;
    let mut out: Vec<f64> = (0..60)
        .map(|k| 20.0 * 2f64.powf(step_oct * f64::from(k)))
        .take_while(|&f| f < top)
        .collect();
    out.push(top);
    out
}

/// `(numerator, denominator)` of a section at `p`, as complex `(re, im)`.
fn parts(b: &Biquad, p: &Point) -> ((f64, f64), (f64, f64)) {
    (
        (
            b.b0 + b.b1 * p.c1 + b.b2 * p.c2,
            -(b.b1 * p.s1 + b.b2 * p.s2),
        ),
        (
            1.0 + b.a1 * p.c1 + b.a2 * p.c2,
            -(b.a1 * p.s1 + b.a2 * p.s2),
        ),
    )
}

fn section_db(b: &Biquad, p: &Point) -> f64 {
    let ((nr, ni), (dr, di)) = parts(b, p);
    10.0 * ((nr * nr + ni * ni) / (dr * dr + di * di)).log10()
}

/// The section's phase at `p` in degrees, in (−180°, 180°].
fn section_phase(b: &Biquad, p: &Point) -> f64 {
    let ((nr, ni), (dr, di)) = parts(b, p);
    (ni * dr - nr * di).atan2(nr * dr + ni * di).to_degrees()
}

fn cascade_db(s: &[Biquad], p: &Point) -> f64 {
    s.iter().map(|b| section_db(b, p)).sum()
}

/// `a − b` in degrees, wrapped into (−180°, 180°].
fn wrap_deg(d: f64) -> f64 {
    d - 360.0 * (d / 360.0).round()
}

/// The difference of two cascades at `p`: dB, or the phase in degrees for the All Pass (its
/// magnitude is 1 by construction).
fn cascade_diff(shape: Shape, n: &[Biquad], e: &[Biquad], p: &Point) -> f64 {
    if shape == AllPass {
        let phase = |s: &[Biquad]| s.iter().map(|b| section_phase(b, p)).sum::<f64>();
        wrap_deg(phase(n) - phase(e)).abs()
    } else {
        (cascade_db(n, p) - cascade_db(e, p)).abs()
    }
}

fn digital(b: &BandParams, fs: f64) -> Sections {
    design(b, Design::Matched, fs).unwrap()
}

// The slope sweep 0.06 … 96 dB/oct in steps of 0.06 (the Bell from 12.06): every digital design
// is finite, stable and at most `MAX_SECTIONS` sections, as many as the step above has, at Q
// 0.3 / 1 / 4, ±30 dB, f0 30 Hz / 1 kHz / 0.45·fs at 44.1 kHz, under both designs.
#[test]
fn slope_sweep_is_finite_stable_and_bounded() {
    let fs = 44_100.0;
    let mut checked = 0usize;
    for shape in SHAPES {
        for k in 1..=1600u16 {
            let slope = (f64::from(k) * 0.06) as f32;
            if shape == Bell && slope <= 12.0 {
                continue;
            }
            let above = 6.0 * (slope / 6.0).ceil();
            for q in QS {
                for gain in [-30.0, 30.0] {
                    for f0 in [30.0, 1000.0, 0.45 * fs] {
                        let count = sections(&band(shape, above, f0, gain, q)).unwrap();
                        for d in [Design::Matched, Design::Bilinear] {
                            let s = design(&band(shape, slope, f0, gain, q), d, fs).unwrap();
                            let at = format!("{shape:?} {slope} {gain:+} Q {q} f0 {f0} {d:?}");
                            let s = s.as_slice();
                            assert!(s.len() <= MAX_SECTIONS, "{at}");
                            assert_eq!(s.len(), count.as_slice().len(), "{at}");
                            for b in s {
                                let c = [b.b0, b.b1, b.b2, b.a1, b.a2];
                                assert!(c.iter().all(|c| c.is_finite()), "{at}: {b:?}");
                                assert!(b.a2.abs() < 1.0 && b.a1.abs() < 1.0 + b.a2, "{at}: {b:?}");
                            }
                            checked += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(checked > 200_000, "{checked}");
}

#[derive(Clone, Copy, Default)]
struct Worst {
    db: f64,
    fs: f64,
    f0: f64,
    q: f64,
    gain: f64,
}

impl Worst {
    fn take(&mut self, db: f64, fs: f64, f0: f64, q: f64, gain: f64) {
        if db > self.db || self.fs == 0.0 {
            *self = Worst {
                db,
                fs,
                f0,
                q,
                gain,
            };
        }
    }
}

/// The pinned digital step at each entry: `(shape, entry dB/oct, side, cascade, cascade
/// at f0 ≤ 0.1·fs)` in dB (the All Pass in degrees of phase), the largest over 44.1 / 48 / 96 kHz,
/// f0 20 Hz … 0.45·fs (half octaves and 0.45·fs), Q 0.3 / 1 / 4, [`gains`], at N = m ± 1e-4: each
/// the measured step + 10 % or + 1e-4, the larger. The steps are static digital steps, crossed by
/// a crossfade; these keep a later change from widening one.
const ENTRY_STEP_PINS: &[(Shape, f32, f32, f64, f64)] = &[
    (Bell, 12.0, 1.0, 5.990e0, 9.983e-1),
    (Bell, 18.0, -1.0, 1.040e-4, 1.002e-4),
    (Bell, 18.0, 1.0, 1.029e-4, 1.002e-4),
    (Bell, 24.0, -1.0, 1.003e-4, 1.001e-4),
    (Bell, 24.0, 1.0, 1.002e-4, 1.001e-4),
    (Bell, 30.0, -1.0, 1.001e-4, 1.001e-4),
    (Bell, 30.0, 1.0, 1.001e-4, 1.001e-4),
    (Bell, 36.0, -1.0, 1.001e-4, 1.001e-4),
    (Bell, 36.0, 1.0, 1.002e-4, 1.001e-4),
    (Bell, 42.0, -1.0, 1.001e-4, 1.001e-4),
    (Bell, 42.0, 1.0, 1.001e-4, 1.001e-4),
    (Bell, 48.0, -1.0, 1.002e-4, 1.002e-4),
    (Bell, 48.0, 1.0, 1.001e-4, 1.001e-4),
    (Bell, 54.0, -1.0, 1.002e-4, 1.002e-4),
    (Bell, 54.0, 1.0, 1.002e-4, 1.002e-4),
    (Bell, 60.0, -1.0, 1.004e-4, 1.004e-4),
    (Bell, 60.0, 1.0, 1.002e-4, 1.002e-4),
    (Bell, 66.0, -1.0, 1.023e-4, 1.003e-4),
    (Bell, 66.0, 1.0, 1.022e-4, 1.004e-4),
    (Bell, 72.0, -1.0, 1.005e-4, 1.005e-4),
    (Bell, 72.0, 1.0, 1.003e-4, 1.003e-4),
    (Bell, 78.0, -1.0, 1.004e-4, 1.004e-4),
    (Bell, 78.0, 1.0, 1.003e-4, 1.003e-4),
    (Bell, 84.0, -1.0, 1.007e-4, 1.007e-4),
    (Bell, 84.0, 1.0, 1.004e-4, 1.004e-4),
    (Bell, 90.0, -1.0, 1.004e-4, 1.004e-4),
    (Bell, 90.0, 1.0, 1.004e-4, 1.004e-4),
    (Bell, 96.0, -1.0, 1.003e-4, 1.003e-4),
    (LowShelf, 0.0, 1.0, 1.009e-4, 1.009e-4),
    (LowShelf, 6.0, -1.0, 1.009e-4, 1.009e-4),
    (LowShelf, 6.0, 1.0, 3.934e-1, 3.934e-1),
    (LowShelf, 12.0, -1.0, 1.008e-4, 1.008e-4),
    (LowShelf, 12.0, 1.0, 1.002e-4, 1.002e-4),
    (LowShelf, 18.0, -1.0, 1.002e-4, 1.002e-4),
    (LowShelf, 18.0, 1.0, 3.566e-1, 1.733e-1),
    (LowShelf, 24.0, -1.0, 1.001e-4, 1.001e-4),
    (LowShelf, 24.0, 1.0, 1.001e-4, 1.001e-4),
    (LowShelf, 30.0, -1.0, 1.001e-4, 1.001e-4),
    (LowShelf, 30.0, 1.0, 2.441e-1, 9.250e-2),
    (LowShelf, 36.0, -1.0, 1.002e-4, 1.001e-4),
    (LowShelf, 36.0, 1.0, 1.001e-4, 1.001e-4),
    (LowShelf, 42.0, -1.0, 1.001e-4, 1.001e-4),
    (LowShelf, 42.0, 1.0, 1.933e-1, 6.373e-2),
    (LowShelf, 48.0, -1.0, 1.001e-4, 1.001e-4),
    (LowShelf, 48.0, 1.0, 1.001e-4, 1.001e-4),
    (LowShelf, 54.0, -1.0, 1.001e-4, 1.001e-4),
    (LowShelf, 54.0, 1.0, 1.590e-1, 4.878e-2),
    (LowShelf, 60.0, -1.0, 1.001e-4, 1.001e-4),
    (LowShelf, 60.0, 1.0, 1.001e-4, 1.001e-4),
    (LowShelf, 66.0, -1.0, 1.002e-4, 1.002e-4),
    (LowShelf, 66.0, 1.0, 1.342e-1, 3.956e-2),
    (LowShelf, 72.0, -1.0, 1.002e-4, 1.002e-4),
    (LowShelf, 72.0, 1.0, 1.001e-4, 1.001e-4),
    (LowShelf, 78.0, -1.0, 1.001e-4, 1.001e-4),
    (LowShelf, 78.0, 1.0, 1.131e-1, 3.329e-2),
    (LowShelf, 84.0, -1.0, 1.001e-4, 1.001e-4),
    (LowShelf, 84.0, 1.0, 1.002e-4, 1.002e-4),
    (LowShelf, 90.0, -1.0, 1.003e-4, 1.003e-4),
    (LowShelf, 90.0, 1.0, 9.783e-2, 2.875e-2),
    (LowShelf, 96.0, -1.0, 1.003e-4, 1.003e-4),
    (HighShelf, 0.0, 1.0, 1.009e-4, 1.009e-4),
    (HighShelf, 6.0, -1.0, 1.009e-4, 1.009e-4),
    (HighShelf, 6.0, 1.0, 3.934e-1, 3.934e-1),
    (HighShelf, 12.0, -1.0, 1.008e-4, 1.008e-4),
    (HighShelf, 12.0, 1.0, 1.002e-4, 1.002e-4),
    (HighShelf, 18.0, -1.0, 1.002e-4, 1.002e-4),
    (HighShelf, 18.0, 1.0, 3.566e-1, 1.733e-1),
    (HighShelf, 24.0, -1.0, 1.001e-4, 1.001e-4),
    (HighShelf, 24.0, 1.0, 1.001e-4, 1.001e-4),
    (HighShelf, 30.0, -1.0, 1.001e-4, 1.001e-4),
    (HighShelf, 30.0, 1.0, 2.441e-1, 9.250e-2),
    (HighShelf, 36.0, -1.0, 1.002e-4, 1.001e-4),
    (HighShelf, 36.0, 1.0, 1.001e-4, 1.001e-4),
    (HighShelf, 42.0, -1.0, 1.001e-4, 1.001e-4),
    (HighShelf, 42.0, 1.0, 1.933e-1, 6.373e-2),
    (HighShelf, 48.0, -1.0, 1.001e-4, 1.001e-4),
    (HighShelf, 48.0, 1.0, 1.002e-4, 1.002e-4),
    (HighShelf, 54.0, -1.0, 1.001e-4, 1.001e-4),
    (HighShelf, 54.0, 1.0, 1.590e-1, 4.878e-2),
    (HighShelf, 60.0, -1.0, 1.002e-4, 1.002e-4),
    (HighShelf, 60.0, 1.0, 1.002e-4, 1.002e-4),
    (HighShelf, 66.0, -1.0, 1.002e-4, 1.002e-4),
    (HighShelf, 66.0, 1.0, 1.342e-1, 3.956e-2),
    (HighShelf, 72.0, -1.0, 1.002e-4, 1.002e-4),
    (HighShelf, 72.0, 1.0, 1.002e-4, 1.002e-4),
    (HighShelf, 78.0, -1.0, 1.002e-4, 1.002e-4),
    (HighShelf, 78.0, 1.0, 1.131e-1, 3.329e-2),
    (HighShelf, 84.0, -1.0, 1.002e-4, 1.002e-4),
    (HighShelf, 84.0, 1.0, 1.003e-4, 1.003e-4),
    (HighShelf, 90.0, -1.0, 1.002e-4, 1.002e-4),
    (HighShelf, 90.0, 1.0, 9.783e-2, 2.875e-2),
    (HighShelf, 96.0, -1.0, 1.004e-4, 1.004e-4),
    (TiltShelf, 0.0, 1.0, 1.009e-4, 1.009e-4),
    (TiltShelf, 6.0, -1.0, 1.009e-4, 1.009e-4),
    (TiltShelf, 6.0, 1.0, 1.105e-1, 9.852e-2),
    (TiltShelf, 12.0, -1.0, 1.018e-4, 1.018e-4),
    (TiltShelf, 12.0, 1.0, 1.004e-4, 1.004e-4),
    (TiltShelf, 18.0, -1.0, 1.004e-4, 1.003e-4),
    (TiltShelf, 18.0, 1.0, 9.976e-2, 9.775e-2),
    (TiltShelf, 24.0, -1.0, 1.003e-4, 1.003e-4),
    (TiltShelf, 24.0, 1.0, 1.002e-4, 1.002e-4),
    (TiltShelf, 30.0, -1.0, 1.002e-4, 1.002e-4),
    (TiltShelf, 30.0, 1.0, 1.138e-1, 6.364e-2),
    (TiltShelf, 36.0, -1.0, 1.002e-4, 1.002e-4),
    (TiltShelf, 36.0, 1.0, 1.001e-4, 1.001e-4),
    (TiltShelf, 42.0, -1.0, 1.002e-4, 1.002e-4),
    (TiltShelf, 42.0, 1.0, 9.225e-2, 2.763e-2),
    (TiltShelf, 48.0, -1.0, 1.002e-4, 1.002e-4),
    (TiltShelf, 48.0, 1.0, 1.002e-4, 1.002e-4),
    (TiltShelf, 54.0, -1.0, 1.001e-4, 1.001e-4),
    (TiltShelf, 54.0, 1.0, 1.114e-1, 1.494e-2),
    (TiltShelf, 60.0, -1.0, 1.002e-4, 1.002e-4),
    (TiltShelf, 60.0, 1.0, 1.005e-4, 1.005e-4),
    (TiltShelf, 66.0, -1.0, 1.001e-4, 1.001e-4),
    (TiltShelf, 66.0, 1.0, 1.245e-1, 9.352e-3),
    (TiltShelf, 72.0, -1.0, 1.003e-4, 1.003e-4),
    (TiltShelf, 72.0, 1.0, 1.003e-4, 1.003e-4),
    (TiltShelf, 78.0, -1.0, 1.003e-4, 1.003e-4),
    (TiltShelf, 78.0, 1.0, 1.104e-1, 6.419e-3),
    (TiltShelf, 84.0, -1.0, 1.002e-4, 1.002e-4),
    (TiltShelf, 84.0, 1.0, 1.004e-4, 1.004e-4),
    (TiltShelf, 90.0, -1.0, 1.007e-4, 1.007e-4),
    (TiltShelf, 90.0, 1.0, 9.566e-2, 4.688e-3),
    (TiltShelf, 96.0, -1.0, 1.003e-4, 1.003e-4),
    (AllPass, 0.0, 1.0, 2.608e-1, 2.608e-1),
    (AllPass, 6.0, -1.0, 1.017e-4, 1.017e-4),
    (AllPass, 6.0, 1.0, 2.607e-1, 2.607e-1),
    (AllPass, 12.0, -1.0, 1.112e-4, 1.112e-4),
    (AllPass, 12.0, 1.0, 2.607e-1, 2.607e-1),
    (AllPass, 18.0, -1.0, 1.024e-4, 1.024e-4),
    (AllPass, 18.0, 1.0, 2.615e-1, 2.615e-1),
    (AllPass, 24.0, -1.0, 1.024e-4, 1.024e-4),
    (AllPass, 24.0, 1.0, 2.615e-1, 2.615e-1),
    (AllPass, 30.0, -1.0, 1.022e-4, 1.022e-4),
    (AllPass, 30.0, 1.0, 2.615e-1, 2.615e-1),
    (AllPass, 36.0, -1.0, 1.022e-4, 1.022e-4),
    (AllPass, 36.0, 1.0, 2.599e-1, 2.599e-1),
    (AllPass, 42.0, -1.0, 1.022e-4, 1.022e-4),
    (AllPass, 42.0, 1.0, 2.599e-1, 2.599e-1),
    (AllPass, 48.0, -1.0, 1.022e-4, 1.022e-4),
    (AllPass, 48.0, 1.0, 2.599e-1, 2.599e-1),
    (AllPass, 54.0, -1.0, 1.022e-4, 1.022e-4),
    (AllPass, 54.0, 1.0, 2.599e-1, 2.599e-1),
    (AllPass, 60.0, -1.0, 1.022e-4, 1.022e-4),
    (AllPass, 60.0, 1.0, 2.599e-1, 2.599e-1),
    (AllPass, 66.0, -1.0, 1.022e-4, 1.022e-4),
    (AllPass, 66.0, 1.0, 2.632e-1, 2.632e-1),
    (AllPass, 72.0, -1.0, 1.022e-4, 1.022e-4),
    (AllPass, 72.0, 1.0, 2.632e-1, 2.632e-1),
    (AllPass, 78.0, -1.0, 1.022e-4, 1.022e-4),
    (AllPass, 78.0, 1.0, 2.632e-1, 2.632e-1),
    (AllPass, 84.0, -1.0, 1.022e-4, 1.022e-4),
    (AllPass, 84.0, 1.0, 2.632e-1, 2.632e-1),
    (AllPass, 90.0, -1.0, 1.022e-4, 1.022e-4),
    (AllPass, 90.0, 1.0, 2.632e-1, 2.632e-1),
    (AllPass, 96.0, -1.0, 1.022e-4, 1.022e-4),
];

// The digital step at every entry, pinned (`ENTRY_STEP_PINS`), and none over 3 dB at f0 ≤
// 0.1·fs (the steps are accepted at high cutoffs only). Prints the table with `--nocapture`.
#[test]
fn entry_steps_are_pinned() {
    println!(
        "| shape | entry | side | cascade | at fs / f0 / Q / gain | per section | cascade, f0 ≤ 0.1·fs (at) |"
    );
    println!("|---|---|---|---|---|---|---|");
    let mut bad = Vec::new();
    let mut rows = 0;
    let mut table = String::new();
    for shape in SHAPES {
        for entry in entries(shape) {
            for side in sides(shape, entry) {
                let (mut wc, mut ws, mut wl) =
                    (Worst::default(), Worst::default(), Worst::default());
                for fs in RATES {
                    let grid = w_grid(fs, 24.0);
                    for f0 in f0_grid(fs, 0.5) {
                        for q in QS {
                            for &gain in gains(shape) {
                                let e = digital(&band(shape, entry, f0, gain, q), fs);
                                let n = digital(
                                    &band(shape, entry + side * NEAR_DB_PER_OCT, f0, gain, q),
                                    fs,
                                );
                                let (e, n) = (e.as_slice(), n.as_slice());
                                let c = grid
                                    .iter()
                                    .map(|p| cascade_diff(shape, n, e, p))
                                    .fold(0.0, f64::max);
                                // Per section in dB (the All Pass's sections are all-pass:
                                // no magnitude, and their phases wrap; not paired).
                                let s = paired_step(e.len(), n.len(), |near, i| {
                                    let list = if near { n } else { e };
                                    list.get(i)
                                        .map(|b| grid.iter().map(|p| section_db(b, p)).collect())
                                });
                                wc.take(c, fs, f0, q, gain);
                                ws.take(s, fs, f0, q, gain);
                                if f0 <= 0.1 * fs {
                                    wl.take(c, fs, f0, q, gain);
                                }
                            }
                        }
                    }
                }
                let sign = if side < 0.0 { "−" } else { "+" };
                println!(
                    "| {shape:?} | {entry} | {sign} | {:.2e} | {} / {:.0} / {} / {} | {:.2e} | {:.2e} ({} / {:.0} / {} / {}) |",
                    wc.db, wc.fs, wc.f0, wc.q, wc.gain, ws.db, wl.db, wl.fs, wl.f0, wl.q, wl.gain
                );
                let pin = |x: f64| (x * 1.1).max(x + 1e-4);
                table.push_str(&format!(
                    "    ({shape:?}, {entry:.1}, {side:.1}, {:.3e}, {:.3e}),\n",
                    pin(wc.db),
                    pin(wl.db)
                ));
                rows += 1;
                if wl.db > 3.0 {
                    bad.push(format!(
                        "{shape:?} {entry}{sign}: {:.3} at f0 {} / {} — over 3 dB at f0 ≤ 0.1·fs (stop rule)",
                        wl.db, wl.f0, wl.fs
                    ));
                }
                let found = ENTRY_STEP_PINS
                    .iter()
                    .find(|&&(s, e, d, ..)| s == shape && e == entry && d == side);
                match found {
                    Some(&(.., pin, low)) => {
                        if wc.db > pin {
                            bad.push(format!(
                                "{shape:?} {entry}{sign}: {:.3e} over its pin {pin:e}",
                                wc.db
                            ));
                        }
                        if wl.db > low {
                            bad.push(format!(
                                "{shape:?} {entry}{sign}: {:.3e} at f0 ≤ 0.1·fs over its pin {low:e}",
                                wl.db
                            ));
                        }
                    }
                    None => bad.push(format!("{shape:?} {entry}{sign}: no pin ({:.3e})", wc.db)),
                }
            }
        }
    }
    println!("{table}");
    assert_eq!(rows, ENTRY_STEP_PINS.len(), "one pin per row");
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The Bell's merged slot crosses ζ = 1 inside the steps 12 → 18, 36 → 42, 60 → 66 and 84 → 90
/// dB/oct (node a's real root, merged with the pad root at −1, starts at ζ = cosh(e·ln G/2) > 1;
/// node b's pair has ζ < 1): its slope for a boost of `gain` dB, from node a's step `m` (in
/// 6 dB/oct). Recomputed here from the design's rule: node a's root exponent 1/m, node b's
/// damping sin(π·(2k + 1)/(m + 1)) for its last pair (18 dB/oct: the fitted damping).
fn zeta_crossing(m: u8, gain: f64) -> f32 {
    let ln_g = gain * std::f64::consts::LN_10 / 20.0;
    let zeta_a = (0.5 * ln_g / f64::from(m)).cosh();
    let zeta_b = if m == 2 {
        sauceeq_dsp::filter::prototype::half_order_18_damping(gain)
    } else {
        let k = f64::from(m / 4);
        (std::f64::consts::PI * (2.0 * k + 1.0) / f64::from(m + 1)).sin()
    };
    slope_at(m, (zeta_a - 1.0) / (zeta_a - zeta_b))
}

/// The digital step where the Bell's merged slot crosses ζ = 1: `(entry below dB/oct, cascade
/// dB, cascade dB at f0 ≤ 0.1·fs)`, the largest over 44.1 / 48 / 96 kHz, f0 20 Hz … 0.45·fs
/// (half octaves), Q 0.3 / 1 / 4, +3 / +12 / +30 dB, across ± 2e-4 dB/oct of the crossing; each
/// the measured step + 10 % or + 1e-4 dB, the larger. Where bw·ρ < 2 both sides give the same
/// sections; above, the band transform groups the four real roots of the pair differently (the
/// same cascade, other sections), and each section's digital form differs.
const ZETA_CROSSING_PINS: &[(f32, f64, f64)] = &[
    (12.0, 2.322e0, 2.908e-1),
    (36.0, 1.304e0, 2.968e-1),
    (60.0, 8.289e-1, 2.506e-1),
    (84.0, 6.063e-1, 2.078e-1),
];

// The digital step at the Bell's ζ = 1 crossing, pinned (`ZETA_CROSSING_PINS`), and within the
// glide's bound (0.5 dB) at f0 ≤ 0.1·fs. Prints the table with `--nocapture`.
#[test]
fn bell_zeta_crossing_steps_are_pinned() {
    let mut bad = Vec::new();
    let mut table = String::new();
    for m in [2u8, 6, 10, 14] {
        let (mut wc, mut wl, mut ws) = (Worst::default(), Worst::default(), Worst::default());
        for fs in RATES {
            let grid = w_grid(fs, 24.0);
            for f0 in f0_grid(fs, 0.5) {
                for q in QS {
                    for gain in [3.0, 12.0, 30.0] {
                        let at = zeta_crossing(m, gain);
                        let lo = digital(&band(Bell, at - 2e-4, f0, gain, q), fs);
                        let hi = digital(&band(Bell, at + 2e-4, f0, gain, q), fs);
                        let (lo, hi) = (lo.as_slice(), hi.as_slice());
                        let c = grid
                            .iter()
                            .map(|p| cascade_diff(Bell, hi, lo, p))
                            .fold(0.0, f64::max);
                        let s = paired_step(lo.len(), hi.len(), |high, i| {
                            let list = if high { hi } else { lo };
                            list.get(i)
                                .map(|b| grid.iter().map(|p| section_db(b, p)).collect())
                        });
                        wc.take(c, fs, f0, q, gain);
                        ws.take(s, fs, f0, q, gain);
                        if f0 <= 0.1 * fs {
                            wl.take(c, fs, f0, q, gain);
                        }
                    }
                }
            }
        }
        let entry = 6.0 * f32::from(m);
        println!(
            "Bell {entry} → {}: ζ = 1 step {:.3e} dB (fs {} f0 {:.0} Q {} {:+}), per section {:.3e}; \
             f0 ≤ 0.1·fs {:.3e} dB (fs {} f0 {:.0} Q {} {:+})",
            entry + 6.0,
            wc.db,
            wc.fs,
            wc.f0,
            wc.q,
            wc.gain,
            ws.db,
            wl.db,
            wl.fs,
            wl.f0,
            wl.q,
            wl.gain
        );
        let pin = |x: f64| (x * 1.1).max(x + 1e-4);
        table.push_str(&format!(
            "    ({entry:.1}, {:.3e}, {:.3e}),\n",
            pin(wc.db),
            pin(wl.db)
        ));
        if wl.db > 0.5 {
            bad.push(format!("Bell {entry}: {:.3} dB at f0 ≤ 0.1·fs", wl.db));
        }
        match ZETA_CROSSING_PINS.iter().find(|r| r.0 == entry) {
            Some(&(_, pin, low)) if wc.db > pin || wl.db > low => bad.push(format!(
                "Bell {entry}: {:.3e} / {:.3e} dB over its pins {pin:e} / {low:e}",
                wc.db, wl.db
            )),
            Some(_) => {}
            None => bad.push(format!("Bell {entry}: no pin ({:.3e} dB)", wc.db)),
        }
    }
    println!("{table}");
    assert!(bad.is_empty(), "{bad:#?}");
}

/// `(shape, the step below dB/oct, gain dB, Q, fs, f0 Hz, dB, today's)`: see [`GLIDE_MISSES`].
type GlideMiss = (Shape, f32, f64, f64, f64, f64, f64, bool);

/// **The mid-step glide misses**: `(shape, the step below dB/oct, gain dB, Q, fs, f0 Hz, dB,
/// today's)`, each a 6 dB/oct step where a 0.02 dB/oct move changes the digital response by
/// more than the bound of [`mid_step_glide`], with the largest such change (measured, rounded
/// up; no remedy is part of this design). A recorded miss may not grow, a new one fails, and a
/// miss that meets the bound must leave the list. Only above f0 = 0.1·fs, unless `today's`: the
/// matched rule's own jump, which the step's design shows too in a Q glide
/// ([`the_tilt_glide_miss_is_the_matched_rules`]).
const GLIDE_MISSES: &[GlideMiss] = &[
    // The Bell's ζ = 1 crossing at Q 0.5 (bw·ρ > 2: other sections, the same cascade), f0 at
    // 0.21 – 0.23·fs.
    (Bell, 12.0, 12.0, 0.5, 44100.0, 10240.0, 1.000, false),
    (Bell, 36.0, 30.0, 0.5, 44100.0, 10240.0, 1.058, false),
    (Bell, 60.0, 30.0, 0.5, 44100.0, 10240.0, 0.782, false),
    (Bell, 84.0, 30.0, 0.5, 44100.0, 10240.0, 0.597, false),
    (Bell, 12.0, 12.0, 0.5, 48000.0, 10240.0, 0.896, false),
    (Bell, 36.0, 30.0, 0.5, 48000.0, 10240.0, 0.950, false),
    (Bell, 60.0, 30.0, 0.5, 48000.0, 10240.0, 0.665, false),
    (Bell, 84.0, 30.0, 0.5, 48000.0, 10240.0, 0.502, false),
    (Bell, 12.0, 12.0, 0.5, 96000.0, 20480.0, 0.896, false),
    (Bell, 36.0, 30.0, 0.5, 96000.0, 20480.0, 0.950, false),
    (Bell, 60.0, 30.0, 0.5, 96000.0, 20480.0, 0.665, false),
    (Bell, 84.0, 30.0, 0.5, 96000.0, 20480.0, 0.502, false),
    // Bell 18 → 24 and 54 → 60 near Nyquist (f0 0.43 – 0.45·fs), Q 0.5.
    (Bell, 18.0, 12.0, 0.5, 44100.0, 19845.0, 1.393, false),
    (Bell, 18.0, 30.0, 0.5, 44100.0, 19845.0, 4.766, false),
    (Bell, 54.0, 30.0, 0.5, 44100.0, 19845.0, 0.625, false),
    (Bell, 18.0, 12.0, 0.5, 48000.0, 20480.0, 0.589, false),
    (Bell, 18.0, 30.0, 0.5, 48000.0, 20480.0, 3.681, false),
    (Bell, 18.0, 12.0, 0.5, 48000.0, 21600.0, 1.393, false),
    (Bell, 18.0, 30.0, 0.5, 48000.0, 21600.0, 4.762, false),
    (Bell, 54.0, 30.0, 0.5, 48000.0, 21600.0, 0.627, false),
    (Bell, 18.0, 12.0, 0.5, 96000.0, 40960.0, 0.589, false),
    (Bell, 18.0, 30.0, 0.5, 96000.0, 40960.0, 3.681, false),
    (Bell, 18.0, 12.0, 0.5, 96000.0, 43200.0, 1.393, false),
    (Bell, 18.0, 30.0, 0.5, 96000.0, 43200.0, 4.762, false),
    (Bell, 54.0, 30.0, 0.5, 96000.0, 43200.0, 0.627, false),
    // The matched rule's own jump (`the_tilt_glide_miss_is_the_matched_rules`).
    (TiltShelf, 6.0, 30.0, 4.0, 44100.0, 2560.0, 0.667, true),
];

/// The glide between the entries: 0.02 dB/oct steps over each whole 6 dB/oct step, ± 0.5 dB/oct
/// of an entry excluded; Q 0.5 / 1 / 4; [`gains`]; 44.1 / 48 / 96 kHz; f0 20 Hz … 0.45·fs (every
/// `f0_step` octaves and 0.45·fs); 10 Hz … 0.4999·fs at 12 points per octave. The digital change
/// per 0.02 dB/oct is at most max(0.5 dB, the analog design's own change there + 0.3 dB), or a
/// recorded miss ([`GLIDE_MISSES`]). Prints the misses as rows with `--nocapture`.
fn mid_step_glide(shape: Shape, f0_step: f64) {
    const STEP: f64 = 0.02;
    let (mut worst, mut at, mut worst_analog) = (0.0f64, String::new(), 0.0f64);
    let (mut over, mut rows) = (Vec::new(), String::new());
    let mut recorded = 0;
    for fs in RATES {
        let grid = w_grid(fs, 12.0);
        for f0 in f0_grid(fs, f0_step) {
            let xs: Vec<f64> = grid.iter().map(|p| p.f / f0).collect();
            for q in [0.5, 1.0, 4.0] {
                for &gain in gains(shape) {
                    for m in first_step(shape)..16u8 {
                        let lo = 6.0 * f64::from(m);
                        let mut prev: Option<(Vec<f64>, Vec<f64>)> = None;
                        // The largest change over the bound in this step, and where.
                        let mut miss: Option<(f64, String)> = None;
                        for j in 0..=250u16 {
                            let s = lo + 0.5 + STEP * f64::from(j);
                            if s > lo + 5.5 + 1e-9 {
                                break;
                            }
                            let slope = s as f32;
                            let b = band(shape, slope, f0, gain, q);
                            let d = digital(&b, fs);
                            let p = sections(&b).unwrap();
                            let dig: Vec<f64> =
                                grid.iter().map(|w| cascade_db(d.as_slice(), w)).collect();
                            let ana: Vec<f64> =
                                xs.iter().map(|&x| analog_db_of(p.as_slice(), x)).collect();
                            if let Some((pd, pa)) = &prev {
                                let (mut dd, mut da, mut k_at) = (0.0f64, 0.0f64, 0);
                                for k in 0..grid.len() {
                                    da = da.max((ana[k] - pa[k]).abs());
                                    let c = (dig[k] - pd[k]).abs();
                                    if c > dd {
                                        (dd, k_at) = (c, k);
                                    }
                                }
                                let here = format!(
                                    "{shape:?} → {slope} {gain:+} Q {q} f0 {f0:.0} @ {fs} at {:.0} Hz \
                                     ({dd:.4} dB, analog {da:.3})",
                                    grid[k_at].f
                                );
                                let bigger = miss.as_ref().is_none_or(|m| dd > m.0);
                                if dd > 0.5f64.max(da + 0.3) && bigger {
                                    miss = Some((dd, here.clone()));
                                }
                                if dd > worst {
                                    (worst, at, worst_analog) = (dd, here, da);
                                }
                            }
                            prev = Some((dig, ana));
                        }
                        let entry = 6.0 * f32::from(m);
                        let rec = GLIDE_MISSES.iter().find(|r| {
                            r.0 == shape
                                && r.1 == entry
                                && r.2 == gain
                                && r.3 == q
                                && r.4 == fs
                                && (r.5 - f0).abs() < 0.5
                        });
                        let Some((dd, here)) = miss else {
                            if rec.is_some() {
                                over.push(format!(
                                    "{shape:?} {entry} {gain:+} Q {q} f0 {f0:.0} @ {fs}: meets the \
                                     bound, leave GLIDE_MISSES"
                                ));
                            }
                            continue;
                        };
                        rows.push_str(&format!(
                            "    ({shape:?}, {entry:.1}, {gain:.1}, {q:.1}, {fs:.1}, {f0:.1}, {:.3}, false),\n",
                            (dd * 1000.0).ceil() / 1000.0
                        ));
                        match rec {
                            Some(r) if dd <= r.6 && (f0 > 0.1 * fs || r.7) => recorded += 1,
                            Some(r) => over.push(format!("{here}: recorded {}", r.6)),
                            None => over.push(here),
                        }
                    }
                }
            }
        }
    }
    println!(
        "{shape:?}: largest digital change per 0.02 dB/oct {worst:.3} dB ({at}), analog there \
         {worst_analog:.3} dB; {} over the bound\n{rows}",
        over.len()
    );
    assert!(over.is_empty(), "{} over the bound: {over:#?}", over.len());
    let records = GLIDE_MISSES.iter().filter(|r| r.0 == shape).count();
    assert_eq!(recorded, records, "every recorded miss seen");
}

// The Tilt Shelf's one glide miss at f0 ≤ 0.1·fs ([`GLIDE_MISSES`]) is the matched rule's own:
// the 12 dB/oct Tilt Shelf (a step, today's design) at +30 dB, 2560 Hz / 44.1 kHz jumps by more
// than 0.5 dB at 11494 Hz when its Q moves from 1.4425 to 1.45 (measured 0.519 dB).
#[test]
fn the_tilt_glide_miss_is_the_matched_rules() {
    let at = |q: f64| {
        digital(&band(TiltShelf, 12.0, 2560.0, 30.0, q), 44_100.0).magnitude_db(44_100.0, 11_494.0)
    };
    let jump = (at(1.45) - at(1.4425)).abs();
    assert!(
        jump > 0.5,
        "{jump} dB: the matched rule no longer jumps here"
    );
}

#[test]
fn mid_step_glide_bell() {
    mid_step_glide(Bell, 1.0);
}

#[test]
fn mid_step_glide_low_shelf() {
    mid_step_glide(LowShelf, 1.0);
}

#[test]
fn mid_step_glide_high_shelf() {
    mid_step_glide(HighShelf, 1.0);
}

#[test]
fn mid_step_glide_tilt_shelf() {
    mid_step_glide(TiltShelf, 1.0);
}

/// The largest |digital − analog| (dB; the All Pass: phase in degrees at the bilinear's warped
/// frequency) of `shape` at `slope` over 44.1 / 48 / 96 kHz, f0 20 Hz … 0.1·fs (half octaves),
/// Q 0.3 / 1 / 4, [`gains`], 10 Hz … 0.4999·fs at 24 points per octave where the analog is above
/// −40 dB.
fn digital_error(shape: Shape, slope: f32) -> f64 {
    let mut worst = 0.0f64;
    for fs in RATES {
        let grid = w_grid(fs, 24.0);
        for f0 in f0_grid(fs, 0.5).into_iter().filter(|&f| f <= 0.1 * fs) {
            for q in QS {
                for &gain in gains(shape) {
                    let b = band(shape, slope, f0, gain, q);
                    let d = digital(&b, fs);
                    let p = sections(&b).unwrap();
                    let (d, p) = (d.as_slice(), p.as_slice());
                    let k = (std::f64::consts::PI * f0 / fs).tan();
                    for w in &grid {
                        let e = if shape == AllPass {
                            let x = (std::f64::consts::PI * w.f / fs).tan() / k;
                            let dig = d.iter().map(|b| section_phase(b, w)).sum::<f64>();
                            wrap_deg(dig - analog_phase_of(p, x)).abs()
                        } else {
                            let ana = analog_db_of(p, w.f / f0);
                            if ana <= -40.0 {
                                continue;
                            }
                            (cascade_db(d, w) - ana).abs()
                        };
                        worst = worst.max(e);
                    }
                }
            }
        }
    }
    worst
}

// The digital design between the steps stays as close to its analog design as the steps do: at
// f0 ≤ 0.1·fs ([`digital_error`]), each in-between slope 0.25, 0.75 … 5.75 dB/oct above a step
// (every 0.5 dB/oct) within the larger error of its two neighbouring steps + 10 % (+ 1e-3).
#[test]
fn digital_matches_analog_between_the_steps() {
    let mut bad = Vec::new();
    for shape in SHAPES {
        let at_steps: Vec<f64> = entries(shape).map(|e| digital_error(shape, e)).collect();
        let (mut worst, mut at, mut worst_ratio) = (0.0f64, 0.0f32, 0.0f64);
        for (k, m) in (first_step(shape)..16u8).enumerate() {
            let bound = at_steps[k].max(at_steps[k + 1]) * 1.1 + 1e-3;
            for j in 0..12u8 {
                let slope = 6.0 * f32::from(m) + 0.25 + 0.5 * f32::from(j);
                let e = digital_error(shape, slope);
                if e > bound {
                    bad.push(format!("{shape:?} {slope}: {e:.4} over {bound:.4}"));
                }
                worst_ratio = worst_ratio.max(e / bound);
                if e > worst {
                    (worst, at) = (e, slope);
                }
            }
        }
        println!(
            "{shape:?}: digital − analog at f0 ≤ 0.1·fs: steps up to {:.4}, between up to {worst:.4} \
             (at {at} dB/oct); largest share of its bound {worst_ratio:.3}",
            at_steps.iter().fold(0.0f64, |a, &b| a.max(b))
        );
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
