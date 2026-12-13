//! The shared frequency map of the steep Low Cuts (issue #39, [`super::map_rule`]): exact
//! through the map, never above the design near the top, the design's level at f0, the bits
//! kept below a tenth of the sample rate, everything else untouched, today → after per slope.
//! "Today" is [`super::design_cached_without_map`], the per-section design in the same binary.
//! Expected values come from the analog prototype (`prototype::sections`) and the task's own
//! numbers (the approach note's §8.3 table), never from a digital design.
//!
//! `cargo test -p sauceeq-dsp --lib -- --nocapture low_cut_today_to_after_table low_cut_bits_dense`
// Tests may index and unwrap: a panic is a failed test, not an audio-path bug.
#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::panic)]

use super::digital::{self, Rate};
use super::prototype::{self, Analog};
use super::{
    Biquad, Cache, Design, LOW_CUT_MAP, MapRule, Sections, SharedMap, design_cached,
    design_cached_without_map, map_rule, map_weight,
};
use crate::band::{BandParams, Shape, Slope};
use std::f64::consts::{PI, TAU};

const RATES: [f64; 4] = [44_100.0, 48_000.0, 96_000.0, 192_000.0];
/// The rates of the bar and the today → after table (tests 4 and 5), whose recorded lists
/// (`KNOWN_LOW_CUT_OFF`, `ACCEPTED_WORSE`) were ruled at these three: 192 kHz reads as 96 kHz
/// there (its f0 grid is 96 kHz's doubled).
const TABLE_RATES: [f64; 3] = [44_100.0, 48_000.0, 96_000.0];
const QS: [f64; 5] = [0.025, 0.3, 1.0, 4.0, 40.0];
/// The bar's halves (issue #39): never above the design by more than this over 0.1·fs, and
/// within [`WITHIN_DB`] of it up to 0.1·fs, both where the analog is ≥ [`MASK_DB`].
const NEVER_ABOVE_DB: f64 = 0.01;
const WITHIN_DB: f64 = 0.1;
const MASK_DB: f64 = -60.0;
/// Ruling 4: the growth of |digital − analog| at f ≤ 0.1·fs, f0 ≤ 0.1·fs.
const GROWTH_DB: f64 = 0.000_65;

fn lc(slope: f32, f0: f64, q: f64) -> BandParams {
    BandParams {
        shape: Shape::LowCut,
        slope: Slope::DbPerOct(slope),
        freq_hz: f0,
        gain_db: 0.0,
        q,
        enabled: true,
    }
}

fn after(b: &BandParams, fs: f64) -> Sections {
    design_cached(b, Design::Matched, fs, &mut Cache::new()).unwrap()
}

fn today(b: &BandParams, fs: f64) -> Sections {
    design_cached_without_map(b, Design::Matched, fs, &mut Cache::new()).unwrap()
}

fn analog(b: &BandParams) -> Vec<Analog> {
    prototype::sections(b).unwrap().as_slice().to_vec()
}

/// `Σ 10·log10 |H_k(jx)|²` at `x` (normalised to f0), as one product.
fn analog_db_at(secs: &[Analog], x: f64) -> f64 {
    10.0 * secs
        .iter()
        .map(|a| a.magnitude_sq(x))
        .product::<f64>()
        .log10()
}

/// A frequency grid at one rate with its sines and cosines computed once (the same formula as
/// `Biquad::magnitude_sq`).
struct Grid {
    fs: f64,
    f: Vec<f64>,
    trig: Vec<[f64; 4]>,
}

impl Grid {
    fn new(fs: f64, f: Vec<f64>) -> Grid {
        let trig = f
            .iter()
            .map(|&f| {
                let w = TAU * f / fs;
                let (s1, c1) = w.sin_cos();
                let (s2, c2) = (2.0 * w).sin_cos();
                [s1, c1, s2, c2]
            })
            .collect();
        Grid { fs, f, trig }
    }

    /// The digital cascade's dB at every point.
    fn digital_db(&self, s: &Sections) -> Vec<f64> {
        self.trig
            .iter()
            .map(|&[s1, c1, s2, c2]| {
                let m: f64 = s
                    .as_slice()
                    .iter()
                    .map(|q: &Biquad| {
                        let nr = q.b0 + q.b1 * c1 + q.b2 * c2;
                        let ni = q.b1 * s1 + q.b2 * s2;
                        let dr = 1.0 + q.a1 * c1 + q.a2 * c2;
                        let di = q.a1 * s1 + q.a2 * s2;
                        (nr * nr + ni * ni) / (dr * dr + di * di)
                    })
                    .product();
                10.0 * m.log10()
            })
            .collect()
    }

    /// The analog cascade's dB at every point.
    fn analog_db(&self, secs: &[Analog], f0: f64) -> Vec<f64> {
        self.f.iter().map(|&f| analog_db_at(secs, f / f0)).collect()
    }
}

/// `lo · 2^(k/per_oct)` while ≤ `hi`.
fn log_steps(lo: f64, hi: f64, per_oct: f64) -> Vec<f64> {
    (0..)
        .map(|k| lo * (f64::from(k) / per_oct).exp2())
        .take_while(|&f| f <= hi)
        .collect()
}

/// The bar's f grid at `fs`: 1/48 oct from 10 Hz to 0.49·fs, and 0.1·fs.
fn bar_grid(fs: f64) -> Grid {
    let mut f = log_steps(10.0, 0.49 * fs, 48.0);
    f.push(0.1 * fs);
    Grid::new(fs, f)
}

/// The bar's f0 grid: 1/6 oct from 20 Hz to 0.45·fs.
fn bar_f0s(fs: f64) -> Vec<f64> {
    log_steps(20.0, 0.45 * fs, 6.0)
}

/// `(exc, off, Δf0)`: the worst digital − analog over 0.1·fs (0 at least), the worst
/// |digital − analog| at f ≤ 0.1·fs, both where the analog is ≥ −60 dB, and digital − analog
/// at f0.
fn bar(g: &Grid, ana: &[f64], dig: &[f64], at_f0: f64) -> (f64, f64, f64) {
    let (mut exc, mut off) = (0.0f64, 0.0f64);
    for ((&f, &a), &d) in g.f.iter().zip(ana).zip(dig) {
        if a < MASK_DB {
            continue;
        }
        if f <= 0.1 * g.fs {
            off = off.max((d - a).abs());
        } else {
            exc = exc.max(d - a);
        }
    }
    (exc, off, at_f0)
}

fn at_f0(s: &Sections, secs: &[Analog], b: &BandParams, fs: f64) -> f64 {
    s.magnitude_db(fs, b.freq_hz) - analog_db_at(secs, 1.0)
}

/// Jury: both poles of `1 + a1·z⁻¹ + a2·z⁻²` strictly inside the unit circle.
fn stable(s: &Biquad) -> bool {
    s.a2.abs() < 1.0 && s.a1.abs() < 1.0 + s.a2
}

/// The map's `Ω(f)` (normalised to f0) from `(c, d)`.
fn omega(c: f64, d: f64, fs: f64, f: f64) -> f64 {
    let phi1 = (PI * f / fs).sin().powi(2);
    (phi1 / (c * phi1 + d)).sqrt()
}

/// The f0s of tests 1 and 2: 1/6 oct from 10 Hz to `FREQ_MAX` (30 kHz, above Nyquist at
/// 44.1 kHz), and 0.1 / 0.45 / 0.5·fs.
fn exact_f0s(fs: f64) -> Vec<f64> {
    let mut f0s = log_steps(10.0, crate::units::freq::FREQ_MAX, 6.0);
    f0s.extend([crate::units::freq::FREQ_MAX, 0.1 * fs, 0.45 * fs, 0.5 * fs]);
    f0s
}

// Test 1 (review C7): from 72 dB/oct every section of a Low Cut goes through the one map, so the
// cascade is the analog cascade at Ω(f) exactly (≤ 1e-6 dB where that analog is ≥ −100 dB), at
// every f0 up to 30 kHz; the map's denominator is positive on 0..=1 and every pole is inside.
#[test]
fn low_cut_from_72_is_the_analog_at_the_map() {
    let mut worst = (0.0f64, String::new());
    let mut points = 0usize;
    for fs in RATES {
        let mut f = log_steps(10.0, 0.4995 * fs, 24.0);
        f.push(0.4995 * fs);
        let g = Grid::new(fs, f);
        for f0 in exact_f0s(fs) {
            let (c, d) = digital::tangent_map(&Rate::new(f0, fs));
            assert!(d > 0.0 && c + d > 0.0, "f0 {f0} @ {fs}: c {c} d {d}");
            let omegas: Vec<f64> = g.f.iter().map(|&f| omega(c, d, fs, f)).collect();
            for slope in [72.0f32, 78.0, 87.0, 90.0, 96.0] {
                for q in QS {
                    let b = lc(slope, f0, q);
                    let s = after(&b, fs);
                    assert!(s.as_slice().iter().all(stable), "{b:?} @ {fs}: {s:?}");
                    let secs = analog(&b);
                    let dig = g.digital_db(&s);
                    for ((&f, &om), &dd) in g.f.iter().zip(&omegas).zip(&dig) {
                        let a = analog_db_at(&secs, om);
                        if a < -100.0 {
                            continue;
                        }
                        points += 1;
                        let e = (dd - a).abs();
                        if e > worst.0 {
                            worst = (e, format!("LC {slope} Q {q} f0 {f0:.1} @ {fs}, f {f:.1}"));
                        }
                    }
                }
            }
        }
    }
    println!(
        "exact through the map: worst {:.2e} dB ({}), {points} points",
        worst.0, worst.1
    );
    assert!(worst.0 <= 1e-6, "{worst:?}");
    assert!(points > 800_000, "{points}");
}

/// `|N(e^{jw})|²` and `|D(e^{jw})|²` of `q` apart (the same formula as `Biquad::magnitude_sq`).
fn num_den_sq(q: &Biquad, [s1, c1, s2, c2]: [f64; 4]) -> (f64, f64) {
    let (nr, ni) = (q.b0 + q.b1 * c1 + q.b2 * c2, q.b1 * s1 + q.b2 * s2);
    let (dr, di) = (1.0 + q.a1 * c1 + q.a2 * c2, q.a1 * s1 + q.a2 * s2);
    (nr * nr + ni * ni, dr * dr + di * di)
}

// Test 1b (rulings after the first build, 1): in the 48 → 72 fade every section is its two
// designs (`w` through the map, `v` today's) blended in |H|²: the cascade equals
// Σ 10·log10((t·|Nw|² + (1 − t)·|Nv|²)/(t·|Dw|² + (1 − t)·|Dv|²)) to ≤ 1e-6 dB where that is ≥
// −100 dB, at every f0 to 30 kHz (10 / 20 Hz and Q 40 included: the factorisation near z = 1),
// and every pole is inside.
#[test]
fn fade_is_the_power_blend_of_its_two_designs() {
    let mut worst = (0.0f64, String::new());
    let mut points = 0usize;
    for fs in RATES {
        let mut f = log_steps(10.0, 0.4995 * fs, 24.0);
        f.push(0.4995 * fs);
        let g = Grid::new(fs, f);
        for f0 in exact_f0s(fs) {
            let (c, d) = digital::tangent_map(&Rate::new(f0, fs));
            for slope in [48.5f32, 51.5, 54.0, 57.25, 60.0, 63.5, 66.0, 69.75, 71.5] {
                for q in QS {
                    let b = lc(slope, f0, q);
                    let t = map_weight(&LOW_CUT_MAP, &b, fs);
                    assert!(t > 0.0 && t < 1.0, "{b:?}: t {t}");
                    let s = after(&b, fs);
                    assert!(s.as_slice().iter().all(stable), "{b:?} @ {fs}: {s:?}");
                    let secs = analog(&b);
                    let v = today(&b, fs);
                    let w: Vec<Biquad> = secs.iter().map(|a| digital::warp_map(a, c, d)).collect();
                    let dig = g.digital_db(&s);
                    for ((&f, &tr), &dd) in g.f.iter().zip(&g.trig).zip(&dig) {
                        let want: f64 = w
                            .iter()
                            .zip(v.as_slice())
                            .map(|(w, v)| {
                                let ((nw, dw), (nv, dv)) = (num_den_sq(w, tr), num_den_sq(v, tr));
                                10.0 * ((t * nw + (1.0 - t) * nv) / (t * dw + (1.0 - t) * dv))
                                    .log10()
                            })
                            .sum();
                        if want < -100.0 {
                            continue;
                        }
                        points += 1;
                        let e = (dd - want).abs();
                        if e > worst.0 {
                            worst = (e, format!("LC {slope} Q {q} f0 {f0:.1} @ {fs}, f {f:.1}"));
                        }
                    }
                }
            }
        }
    }
    println!(
        "fade as the |H|² blend: worst {:.2e} dB ({}), {points} points",
        worst.0, worst.1
    );
    assert!(worst.0 <= 1e-6, "{worst:?}");
    assert!(points > 1_000_000, "{points}");
}

// Test 2: the Tangent map never maps above: Ω(f) ≤ f/f0 on 0 … 0.5·fs, every f0 and rate of
// test 1 (so a high-pass through it never rises above its analog).
#[test]
fn tangent_never_maps_above() {
    for fs in RATES {
        for f0 in exact_f0s(fs) {
            let (c, d) = digital::tangent_map(&Rate::new(f0, fs));
            for k in 0..=4000 {
                let f = 0.5 * fs * f64::from(k) / 4000.0;
                let om = omega(c, d, fs, f);
                assert!(
                    om <= f / f0 * (1.0 + 1e-12),
                    "f0 {f0} @ {fs}, f {f}: {om} > {}",
                    f / f0
                );
            }
            // And close to the anchor, where the two touch.
            for k in -200..=200 {
                let f = (f0.min(0.45 * fs) * (f64::from(k) / 2000.0).exp2()).min(0.5 * fs);
                let om = omega(c, d, fs, f);
                assert!(
                    om <= f / f0 * (1.0 + 1e-12),
                    "f0 {f0} @ {fs}, f {f}: {om} > {}",
                    f / f0
                );
            }
        }
    }
}

// Test 3: the level at f0 is the design's (the analog's at f0, ≤ 1e-6 dB) at every f0 to
// 0.45·fs: −3.0103 + 20·log10 Q at the steps 72 and 96, every Q, 3 rates.
#[test]
fn low_cut_level_at_f0_is_the_designs() {
    let mut worst = 0.0f64;
    for fs in RATES {
        for f0 in bar_f0s(fs).into_iter().chain([0.45 * fs]) {
            for slope in [72.0f32, 78.0, 87.0, 96.0] {
                for q in QS {
                    let b = lc(slope, f0, q);
                    let want = analog_db_at(&analog(&b), 1.0);
                    if slope == 72.0 || slope == 96.0 {
                        // The steps' analog at f0 (order ≥ 2): −3.0103 + 20·log10 Q.
                        let step = -10.0 * 2f64.log10() + 20.0 * q.log10();
                        assert!((want - step).abs() < 1e-9, "{b:?}: {want} vs {step}");
                    }
                    let e = (after(&b, fs).magnitude_db(fs, f0) - want).abs();
                    worst = worst.max(e);
                    assert!(e <= 1e-6, "{b:?} @ {fs}: {e:e} dB off at f0");
                }
            }
        }
    }
    println!("level at f0: worst {worst:.2e} dB");
}

/// The bar's known misses of the 0.1 dB half: `(slope, Q, fs, f0, recorded dB)`, written from
/// [`low_cut_bar_from_72`]'s own output (rounded up at 1e-4 dB). A recorded case may not grow, a
/// new one fails, one that passes must leave the list.
const KNOWN_LOW_CUT_OFF: &[(f32, f64, f64, f64, f64)] = &[
    // The map lies deeper than the design at f ≤ 0.1·fs for f0 ≈ 0.16 – 0.17·fs, where the
    // design is near −60 dB (today 0.19 – 0.21 dB off there).
    (72.0, 0.3, 44_100.0, 7240.8, 0.1148),
    (72.0, 1.0, 44_100.0, 7240.8, 0.1246),
    (78.0, 0.3, 44_100.0, 7240.8, 0.1135),
    (78.0, 1.0, 44_100.0, 7240.8, 0.1237),
    (72.0, 0.3, 48_000.0, 8127.5, 0.1308),
    (72.0, 1.0, 48_000.0, 8127.5, 0.1419),
    (78.0, 1.0, 48_000.0, 8127.5, 0.1429),
    (72.0, 0.3, 96_000.0, 16255.0, 0.1308),
    (72.0, 1.0, 96_000.0, 16255.0, 0.1419),
    (78.0, 1.0, 96_000.0, 16255.0, 0.1429),
];

// Test 4 (the bar, issue #39): LC 72 / 78 / 87 / 96, Q ≤ 1, every f0 of the bar grid, 3 rates:
// never above the design by more than 0.01 dB over 0.1·fs (every case), and within 0.1 dB of it
// up to 0.1·fs except `KNOWN_LOW_CUT_OFF`.
#[test]
fn low_cut_bar_from_72() {
    let mut bad = Vec::new();
    let mut misses = Vec::new();
    let mut n = 0usize;
    for fs in TABLE_RATES {
        let g = bar_grid(fs);
        for slope in [72.0f32, 78.0, 87.0, 96.0] {
            for q in [0.025, 0.3, 1.0] {
                for f0 in bar_f0s(fs) {
                    let b = lc(slope, f0, q);
                    let secs = analog(&b);
                    let s = after(&b, fs);
                    let (exc, off, _) = bar(&g, &g.analog_db(&secs, f0), &g.digital_db(&s), 0.0);
                    n += 1;
                    if exc > NEVER_ABOVE_DB {
                        bad.push(format!(
                            "LC {slope} Q {q} f0 {f0:.1} @ {fs}: exc {exc:.4} dB"
                        ));
                    }
                    let known = KNOWN_LOW_CUT_OFF
                        .iter()
                        .find(|k| k.0 == slope && k.1 == q && k.2 == fs && (k.3 - f0).abs() < 0.05);
                    match known {
                        Some(k) if off > k.4 => bad.push(format!(
                            "LC {slope} Q {q} f0 {f0:.1} @ {fs}: off {off:.4} dB grew over {}",
                            k.4
                        )),
                        Some(_) if off <= WITHIN_DB => bad.push(format!(
                            "LC {slope} Q {q} f0 {f0:.1} @ {fs}: off {off:.4} dB passes; drop it"
                        )),
                        None if off > WITHIN_DB => bad.push(format!(
                            "LC {slope} Q {q} f0 {f0:.1} @ {fs}: off {off:.4} dB (new)"
                        )),
                        _ => {}
                    }
                    if off > WITHIN_DB {
                        let up = (off * 1e4).ceil() / 1e4;
                        misses.push(format!("    ({slope:.1}, {q}, {fs:.1}, {f0:.1}, {up:.4}),"));
                    }
                }
            }
        }
    }
    println!(
        "{n} cases; misses of the 0.1 dB half:\n{}",
        misses.join("\n")
    );
    assert!(n > 2000, "{n}");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The worst entries of one design rule over one Q group: `(exc, off, Δf0)`, Δf0 the signed
/// value of largest size.
#[derive(Clone, Copy, Default, Debug)]
struct Worst {
    exc: f64,
    off: f64,
    at: f64,
}

impl Worst {
    fn take(&mut self, (exc, off, at): (f64, f64, f64)) {
        self.exc = self.exc.max(exc);
        self.off = self.off.max(off);
        if at.abs() > self.at.abs() {
            self.at = at;
        }
    }
}

/// The largest |after − today| and where.
#[derive(Clone, Default, Debug)]
struct Change {
    db: f64,
    at: String,
}

impl Change {
    fn take(&mut self, db: f64, at: impl FnOnce() -> String) {
        if db > self.db {
            (self.db, self.at) = (db, at());
        }
    }
}

/// Continuity of a rule over f0 (1/24 oct from 20 Hz to 0.45·fs): the largest first and second
/// difference of the level at x·f0, x = ½, 1, 2, where x·f0 ≤ 0.3·fs and the level is > −40 dB.
fn cont(fs: f64, mk: impl Fn(f64) -> Sections) -> (f64, f64) {
    let f0s = log_steps(20.0, 0.45 * fs, 24.0);
    let designs: Vec<Sections> = f0s.iter().map(|&f0| mk(f0)).collect();
    let (mut d1, mut d2) = (0.0f64, 0.0f64);
    for x in [0.5, 1.0, 2.0] {
        let v: Vec<f64> = f0s
            .iter()
            .zip(&designs)
            .map(|(&f0, s)| {
                let d = s.magnitude_db(fs, x * f0);
                if x * f0 <= 0.3 * fs && d > -40.0 {
                    d
                } else {
                    f64::NAN
                }
            })
            .collect();
        for w in v.windows(3) {
            if w.iter().all(|v| v.is_finite()) {
                d1 = d1.max((w[1] - w[0]).abs());
                d2 = d2.max((w[2] - 2.0 * w[1] + w[0]).abs());
            }
        }
    }
    (d1, d2)
}

/// One row of test 5 for one rule: Q ≤ 1 and Q > 1 worst entries, continuity at Q 0.3 / 1 / 4.
#[derive(Clone, Copy, Default, Debug)]
struct Row {
    low: Worst,
    high: Worst,
    cont: [(f64, f64); 3],
}

/// The approach note's §8.3 cells (44.1 kHz / 48 kHz; 96 kHz = 48 kHz to 3 decimals) for one
/// row: `[Q ≤ 1 exc, off, Δf0, Q > 1 exc, off]` per rate, and the continuity d1 / d2 at Q 0.3 / 1
/// / 4 at 48 kHz.
type Cells = ([[f64; 5]; 2], [(f64, f64); 3]);

const NOTE_TABLE: [(f32, &str, Cells); 5] = [
    (
        48.0,
        "today",
        (
            [
                [5.334, 0.334, 2.801, 24.25, 0.219],
                [5.968, 0.357, 2.800, 29.15, 0.188],
            ],
            [(0.128, 0.050), (0.110, 0.046), (0.065, 0.045)],
        ),
    ),
    (
        72.0,
        "today",
        (
            [
                [8.518, 0.192, 4.011, 27.23, 0.163],
                [9.451, 0.205, 4.026, 34.10, 0.174],
            ],
            [(0.183, 0.073), (0.157, 0.068), (0.105, 0.084)],
        ),
    ),
    (
        72.0,
        "after",
        (
            [
                [0.0, 0.125, 0.0, 1.493, 0.125],
                [0.0, 0.142, 0.0, 1.765, 0.143],
            ],
            [(0.006, 0.001), (0.000, 0.000), (0.001, 0.000)],
        ),
    ),
    (
        96.0,
        "today",
        (
            [
                [11.684, 0.185, 5.126, 29.58, 0.159],
                [12.923, 0.172, 5.158, 38.04, 0.169],
            ],
            [(0.237, 0.095), (0.198, 0.089), (0.224, 0.119)],
        ),
    ),
    (
        96.0,
        "after",
        (
            [
                [0.0, 0.072, 0.0, 1.133, 0.073],
                [0.0, 0.082, 0.0, 1.405, 0.083],
            ],
            [(0.004, 0.001), (0.000, 0.000), (0.000, 0.000)],
        ),
    ),
];

/// Within 10 % or 2e-3 dB (the larger) of a note cell given at 3 decimals.
fn near_cell(got: f64, cell: f64) -> bool {
    (got - cell).abs() <= (0.1 * cell.abs()).max(2e-3)
}

/// The test-5 entries accepted worse than today (the rulings after the first build, 2 and 6):
/// `(slope, fs, entry, after dB)`, each the measured value + 2e-4 dB (it may not grow; one that
/// is no longer worse than today must leave). At every fade slope 48 < slope < 72 the "off" entries at f ≤ 0.1·fs
/// for f0 ≈ 0.18 – 0.21·fs, where the design is −55 … −60 dB: the map itself is 0.14 – 0.39 dB
/// off there on the in-between prototypes and the fade lands between the two (accepted up to
/// [`ACCEPTED_OFF_MAX_DB`]). Low Cut 78 (the map alone), Q > 1 off: +0.0004 dB over today.
const ACCEPTED_WORSE: &[(f32, f64, &str, f64)] = &[
    (51.5, 44_100.0, "Q > 1 off", 0.1595),
    (51.5, 48_000.0, "Q > 1 off", 0.1713),
    (51.5, 96_000.0, "Q > 1 off", 0.1713),
    (54.0, 44_100.0, "Q > 1 off", 0.1608),
    (54.0, 48_000.0, "Q > 1 off", 0.1762),
    (54.0, 96_000.0, "Q > 1 off", 0.1762),
    (57.25, 44_100.0, "Q > 1 off", 0.1973),
    (57.25, 48_000.0, "Q > 1 off", 0.1474),
    (57.25, 96_000.0, "Q > 1 off", 0.1474),
    (60.0, 44_100.0, "Q > 1 off", 0.1915),
    (60.0, 48_000.0, "Q > 1 off", 0.2126),
    (60.0, 96_000.0, "Q > 1 off", 0.2126),
    (63.5, 44_100.0, "Q > 1 off", 0.1894),
    (63.5, 48_000.0, "Q ≤ 1 off", 0.2124),
    (63.5, 48_000.0, "Q > 1 off", 0.2134),
    (63.5, 96_000.0, "Q ≤ 1 off", 0.2124),
    (63.5, 96_000.0, "Q > 1 off", 0.2134),
    (66.0, 44_100.0, "Q > 1 off", 0.1943),
    (66.0, 48_000.0, "Q > 1 off", 0.1384),
    (66.0, 96_000.0, "Q > 1 off", 0.1384),
    (69.75, 48_000.0, "Q > 1 off", 0.1441),
    (69.75, 96_000.0, "Q > 1 off", 0.1441),
    (78.0, 48_000.0, "Q > 1 off", 0.1441),
    (78.0, 96_000.0, "Q > 1 off", 0.1441),
];

/// The accepted fade regression's ceiling (ruling 2 after the first build).
const ACCEPTED_OFF_MAX_DB: f64 = 0.215;
const _: () = {
    let mut k = 0;
    while k < ACCEPTED_WORSE.len() {
        assert!(ACCEPTED_WORSE[k].3 <= ACCEPTED_OFF_MAX_DB);
        k += 1;
    }
};

// Test 5 (review C3): per Low Cut slope from 54 (and the fade's in-between slopes) and rate,
// today → after for the bar's entries and continuity; no after entry worse than today's (1e-4
// dB); LC 48 / 72 / 96 today and LC 72 / 96 after as the note measured them (10 % or 2e-3 dB).
// Also the largest plain change from today (ruling 2), at f ≤ 0.1·fs and above, where the
// analog is ≥ −60 dB. Prints the table (`--nocapture`).
#[test]
fn low_cut_today_to_after_table() {
    let mut bad = Vec::new();
    println!(
        "| LC | fs | rule | Q ≤ 1 exc | Q ≤ 1 off | Q ≤ 1 Δf0 | Q > 1 exc | Q > 1 off | Q > 1 Δf0 | cont Q 0.3 | cont Q 1 | cont Q 4 |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|");
    let mut changes = Vec::new();
    for slope in [
        48.0f32, 51.5, 54.0, 57.25, 60.0, 63.5, 66.0, 69.75, 72.0, 78.0, 87.0, 96.0,
    ] {
        let (mut low_change, mut high_change) = (Change::default(), Change::default());
        for fs in TABLE_RATES {
            let g = bar_grid(fs);
            let (mut t, mut a) = (Row::default(), Row::default());
            for q in QS {
                for f0 in bar_f0s(fs) {
                    let b = lc(slope, f0, q);
                    let secs = analog(&b);
                    let ana = g.analog_db(&secs, f0);
                    let (st, sa) = (today(&b, fs), after(&b, fs));
                    let (dt, da) = (g.digital_db(&st), g.digital_db(&sa));
                    let (bt, ba) = (
                        bar(&g, &ana, &dt, at_f0(&st, &secs, &b, fs)),
                        bar(&g, &ana, &da, at_f0(&sa, &secs, &b, fs)),
                    );
                    let (wt, wa) = if q <= 1.0 {
                        (&mut t.low, &mut a.low)
                    } else {
                        (&mut t.high, &mut a.high)
                    };
                    wt.take(bt);
                    wa.take(ba);
                    for (((&f, &an), &x), &y) in g.f.iter().zip(&ana).zip(&dt).zip(&da) {
                        if an < MASK_DB {
                            continue;
                        }
                        let ch = if f <= 0.1 * fs {
                            &mut low_change
                        } else {
                            &mut high_change
                        };
                        ch.take((y - x).abs(), || {
                            format!("Q {q} f0 {f0:.1} @ {fs}, f {f:.1} ({x:.4} → {y:.4} dB, design {an:.4})")
                        });
                    }
                }
            }
            for (k, q) in [0.3, 1.0, 4.0].into_iter().enumerate() {
                t.cont[k] = cont(fs, |f0| today(&lc(slope, f0, q), fs));
                a.cont[k] = cont(fs, |f0| after(&lc(slope, f0, q), fs));
            }
            for (name, r) in [("today", t), ("after", a)] {
                let c = |(d1, d2): (f64, f64)| format!("{d1:.3}/{d2:.3}");
                println!(
                    "| {slope} | {:.1} k | {name} | {:.3} | {:.3} | {:+.3} | {:.3} | {:.3} | {:+.3} | {} | {} | {} |",
                    fs / 1e3,
                    r.low.exc,
                    r.low.off,
                    r.low.at,
                    r.high.exc,
                    r.high.off,
                    r.high.at,
                    c(r.cont[0]),
                    c(r.cont[1]),
                    c(r.cont[2])
                );
            }
            // No entry worse than today's.
            let pairs = [
                ("Q ≤ 1 exc", t.low.exc, a.low.exc),
                ("Q ≤ 1 off", t.low.off, a.low.off),
                ("Q ≤ 1 |Δf0|", t.low.at.abs(), a.low.at.abs()),
                ("Q > 1 exc", t.high.exc, a.high.exc),
                ("Q > 1 off", t.high.off, a.high.off),
                ("Q > 1 |Δf0|", t.high.at.abs(), a.high.at.abs()),
            ];
            let conts = (0..3).flat_map(|k| {
                [
                    ("cont d1", t.cont[k].0, a.cont[k].0),
                    ("cont d2", t.cont[k].1, a.cont[k].1),
                ]
            });
            for (what, x, y) in pairs.into_iter().chain(conts) {
                let accepted = ACCEPTED_WORSE
                    .iter()
                    .find(|r| r.0 == slope && r.1 == fs && r.2 == what);
                match accepted {
                    Some(r) if y > r.3 => bad.push(format!(
                        "LC {slope} @ {fs}: {what} {y:.4} over its accepted {}",
                        r.3
                    )),
                    Some(_) if y <= x + 1e-4 => bad.push(format!(
                        "LC {slope} @ {fs}: {what} {x:.4} → {y:.4} no longer worse; leave ACCEPTED_WORSE"
                    )),
                    None if y > x + 1e-4 => {
                        bad.push(format!("LC {slope} @ {fs}: {what} {x:.4} → {y:.4} (worse)"))
                    }
                    _ => {}
                }
            }
            // The note's cells.
            for &(s, rule, (cells, conts)) in &NOTE_TABLE {
                if s != slope {
                    continue;
                }
                let r = if rule == "today" { t } else { a };
                let cell = cells[usize::from(fs != 44_100.0)];
                let got = [r.low.exc, r.low.off, r.low.at, r.high.exc, r.high.off];
                for (k, (g, c)) in got.iter().zip(cell).enumerate() {
                    if !near_cell(*g, c) {
                        bad.push(format!(
                            "LC {s} {rule} @ {fs}: entry {k} {g:.4} vs the note's {c}"
                        ));
                    }
                }
                if fs == 48_000.0 {
                    for (k, (g, c)) in r.cont.iter().zip(conts).enumerate() {
                        if !near_cell(g.0, c.0) || !near_cell(g.1, c.1) {
                            bad.push(format!("LC {s} {rule}: cont {k} {g:?} vs the note's {c:?}"));
                        }
                    }
                }
            }
        }
        changes.push(format!(
            "LC {slope}: largest |after − today| at f ≤ 0.1·fs {:.4} dB ({}); above 0.1·fs {:.4} dB ({})",
            low_change.db, low_change.at, high_change.db, high_change.at
        ));
        if slope == 48.0 && (low_change.db != 0.0 || high_change.db != 0.0) {
            bad.push(format!("LC 48 changed: {low_change:?} {high_change:?}"));
        }
    }
    println!("{}", changes.join("\n"));
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

// Test 6 (ruling 4, review C7's growth test): f0 every 1/12 oct from 20 Hz to 0.1·fs,
// every Q, 3 rates: the growth of |digital − analog| from today to after at f ≤ 0.1·fs (analog ≥
// −60 dB) is ≤ 0.00065 dB at every band, per slope from 54 and in the fade. Prints the worst
// growth, the count over 1e-3 dB and the largest |after − today| per slope.
#[test]
fn low_cut_bits_dense() {
    let mut bad = Vec::new();
    for slope in [54.0f32, 57.25, 60.0, 66.0, 69.75, 72.0, 87.0, 96.0] {
        let (mut worst, mut over, mut n) = (Change::default(), 0usize, 0usize);
        let mut plain = Change::default();
        for fs in RATES {
            let mut f = log_steps(10.0, 0.1 * fs, 48.0);
            f.push(0.1 * fs);
            let g = Grid::new(fs, f);
            for q in QS {
                for f0 in log_steps(20.0, 0.1 * fs, 12.0) {
                    let b = lc(slope, f0, q);
                    let ana = g.analog_db(&analog(&b), f0);
                    let (dt, da) = (g.digital_db(&today(&b, fs)), g.digital_db(&after(&b, fs)));
                    let mut growth = 0.0f64;
                    for (((&f, &an), &x), &y) in g.f.iter().zip(&ana).zip(&dt).zip(&da) {
                        if an < MASK_DB {
                            continue;
                        }
                        growth = growth.max((y - an).abs() - (x - an).abs());
                        plain.take((y - x).abs(), || {
                            format!("Q {q} f0 {f0:.1} @ {fs}, f {f:.1}: {x:.5} → {y:.5} dB, design {an:.5}")
                        });
                    }
                    n += 1;
                    over += usize::from(growth > 1e-3);
                    worst.take(growth, || format!("Q {q} f0 {f0:.1} @ {fs}"));
                    if growth > GROWTH_DB {
                        bad.push(format!(
                            "LC {slope} Q {q} f0 {f0:.1} @ {fs}: growth {growth:+.5} dB"
                        ));
                    }
                }
            }
        }
        println!(
            "LC {slope}: {n} bands, worst growth {:+.5} dB ({}), over 1e-3: {over}, largest |after − today| {:.5} dB ({})",
            worst.db, worst.at, plain.db, plain.at
        );
        assert!(n > 1300, "{n}");
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// `true` when both results are the same bits (the frozen pins' `same`).
fn same(
    a: &Result<Sections, super::Unsupported>,
    b: &Result<Sections, super::Unsupported>,
) -> bool {
    match (a, b) {
        (Ok(a), Ok(b)) => {
            a.as_slice().len() == b.as_slice().len()
                && a.as_slice().iter().zip(b.as_slice()).all(|(x, y)| {
                    [x.b0, x.b1, x.b2, x.a1, x.a2]
                        .iter()
                        .zip([y.b0, y.b1, y.b2, y.a1, y.a2])
                        .all(|(p, q)| p.to_bits() == q.to_bits())
                })
        }
        (Err(a), Err(b)) => a == b,
        _ => false,
    }
}

/// Every band of `slopes` × f0 20 Hz / 1 kHz / 0.3·fs / 30 kHz × Q 0.3 / 4 × gain ±6 × 44.1 /
/// 96 kHz × `designs`: the live design (fresh cache, and one cache kept over the f0s) equals the
/// per-section design bit for bit. Returns the count.
fn assert_untouched(shape: Shape, slopes: &[Slope], designs: &[Design]) -> usize {
    let mut n = 0;
    for &slope in slopes {
        for q in [0.3, 4.0] {
            for gain_db in [-6.0, 6.0] {
                for fs in [44_100.0, 96_000.0] {
                    for &d in designs {
                        let mut kept = Cache::new();
                        for f0 in [20.0, 1000.0, 0.3 * fs, 30_000.0] {
                            let b = BandParams {
                                shape,
                                slope,
                                freq_hz: f0,
                                gain_db,
                                q,
                                enabled: true,
                            };
                            let want = design_cached_without_map(&b, d, fs, &mut Cache::new());
                            let fresh = design_cached(&b, d, fs, &mut Cache::new());
                            let cached = design_cached(&b, d, fs, &mut kept);
                            assert!(
                                same(&fresh, &want),
                                "{b:?} {d:?} @ {fs}: {fresh:?} vs {want:?}"
                            );
                            assert!(same(&cached, &want), "{b:?} {d:?} @ {fs} (kept cache)");
                            n += 1;
                        }
                    }
                }
            }
        }
    }
    n
}

// Test 7: every other shape at every slope 0 … 96 dB/oct in 0.25 steps and Brickwall,
// Low Cut at every slope to 48 (and 48 ± 1 ulp, 47.99) and Brickwall, under both designs, and Low
// Cut 72 / 96 under `Design::Bilinear`, are the per-section design bit for bit.
#[test]
fn untouched_designs_keep_their_bits() {
    let mut all: Vec<Slope> = (0..=384).map(|k| Slope::DbPerOct(k as f32 / 4.0)).collect();
    all.push(Slope::Brickwall);
    let mut n = 0;
    for shape in Shape::ALL.into_iter().filter(|&s| s != Shape::LowCut) {
        n += assert_untouched(shape, &all, &Design::ALL);
    }
    let mut low: Vec<Slope> = (0..=192).map(|k| Slope::DbPerOct(k as f32 / 4.0)).collect();
    low.extend(
        [47.99f32, f32::from_bits(48f32.to_bits() - 1)]
            .map(Slope::DbPerOct)
            .into_iter()
            .chain([Slope::Brickwall]),
    );
    n += assert_untouched(Shape::LowCut, &low, &Design::ALL);
    // One ulp above 48 is the step (the snap): the same bits as 48.
    n += assert_untouched(
        Shape::LowCut,
        &[Slope::DbPerOct(f32::from_bits(48f32.to_bits() + 1))],
        &Design::ALL,
    );
    n += assert_untouched(
        Shape::LowCut,
        &[72.0f32, 78.0, 96.0].map(Slope::DbPerOct),
        &[Design::Bilinear],
    );
    assert!(n > 200_000, "{n}");
}

// Test 8: every Low Cut section with an analog DC null keeps `b0 + b1 + b2 = 0` exactly from 48.5
// to 96 dB/oct (the fade, the steps and between), and a `[1, 0, 0]` section keeps `c·[1, −2, 1]`;
// f0, Q and rates of `sweep::cut_sections_have_exact_dc_null`.
#[test]
fn low_cut_keeps_its_dc_null() {
    let mut nulls = 0usize;
    for fs in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0] {
        for f0 in [10.0, 80.0, 4000.0, 15_000.0, 20_000.0, 22_000.0, 30_000.0] {
            for k in 97..=192 {
                let slope = k as f32 / 2.0;
                for q in [0.025, 1.0, 40.0] {
                    let b = lc(slope, f0, q);
                    let s = after(&b, fs);
                    let secs = analog(&b);
                    assert_eq!(s.as_slice().len(), secs.len(), "{b:?}");
                    for (d, a) in s.as_slice().iter().zip(&secs) {
                        if a.num[2] != 0.0 {
                            continue;
                        }
                        nulls += 1;
                        assert_eq!(d.b0 + d.b1 + d.b2, 0.0, "{b:?} @ {fs}: {a:?} → {d:?}");
                        if a.num == [1.0, 0.0, 0.0] {
                            assert_eq!(d.b1, -2.0 * d.b0, "{b:?} @ {fs}: {d:?}");
                            assert_eq!(d.b2, d.b0, "{b:?} @ {fs}: {d:?}");
                        }
                    }
                }
            }
        }
    }
    assert!(nulls > 40_000, "{nulls}");
}

// Test 9 (review C8): the weight is the slope's smoothstep over 48 → 72 dB/oct (0 at and below
// 48, ½ at 60, 1 from 72) for Low Cut only, 0 for Brickwall and every other shape (no rule), and
// a rule's f0 window multiplies in (a synthetic rule: no shape uses one yet).
#[test]
fn map_weight_rule() {
    let fs = 48_000.0;
    let rule = map_rule(Shape::LowCut).unwrap();
    assert_eq!(rule, LOW_CUT_MAP);
    assert_eq!(rule.map, SharedMap::Tangent);
    for shape in Shape::ALL.into_iter().filter(|&s| s != Shape::LowCut) {
        assert_eq!(map_rule(shape), None, "{shape:?}");
    }
    let w = |slope: Slope, f0: f64, r: &MapRule| {
        map_weight(
            r,
            &BandParams {
                slope,
                freq_hz: f0,
                ..lc(0.0, f0, 1.0)
            },
            fs,
        )
    };
    for k in 0..=192 {
        assert_eq!(
            w(Slope::DbPerOct(k as f32 / 4.0), 1000.0, &rule),
            0.0,
            "{k}"
        );
    }
    assert_eq!(w(Slope::Brickwall, 1000.0, &rule), 0.0);
    let ulps = |s: f32| {
        [
            f32::from_bits(s.to_bits() - 1),
            s,
            f32::from_bits(s.to_bits() + 1),
        ]
    };
    for s in ulps(48.0) {
        assert_eq!(w(Slope::DbPerOct(s), 1000.0, &rule), 0.0, "{s}");
    }
    for s in ulps(72.0).into_iter().chain([78.0, 90.5, 96.0]) {
        assert_eq!(w(Slope::DbPerOct(s), 1000.0, &rule), 1.0, "{s}");
    }
    assert_eq!(w(Slope::DbPerOct(60.0), 1000.0, &rule), 0.5);
    // s(x) = 3x² − 2x³ at 54 (x = ¼) and 66 (x = ¾).
    assert_eq!(w(Slope::DbPerOct(54.0), 1000.0, &rule), 0.156_25);
    assert_eq!(w(Slope::DbPerOct(66.0), 1000.0, &rule), 0.843_75);
    // Above 96 dB/oct no design: no weight.
    assert_eq!(w(Slope::DbPerOct(100.0), 1000.0, &rule), 0.0);
    let windowed = MapRule {
        window: Some((0.1, 0.15)),
        ..LOW_CUT_MAP
    };
    for (f0, want) in [
        (0.05, 0.0),
        (0.1, 0.0),
        (0.125, 0.5),
        (0.15, 1.0),
        (0.3, 1.0),
    ] {
        // f0/fs is not exact in binary: within 1e-12 of the smoothstep's value.
        let got = w(Slope::DbPerOct(96.0), f0 * fs, &windowed);
        assert!((got - want).abs() < 1e-12, "{f0}: {got}");
        let got = w(Slope::DbPerOct(60.0), f0 * fs, &windowed);
        assert!((got - 0.5 * want).abs() < 1e-12, "{f0}: {got}");
        assert_eq!(w(Slope::DbPerOct(48.0), f0 * fs, &windowed), 0.0, "{f0}");
    }
}
