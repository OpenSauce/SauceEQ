//! Every shape's heard response written down as tested numbers (issue #25): the digital design
//! the processor runs (`filter::design`, `Design::Matched`), so a later change cannot alter what
//! a band sounds like without a test failing.
//!
//! 1. **The matrix** ([`matrix_matches_the_table`]): every shape × every list slope (Brickwall
//!    on the cuts) × the slopes 3 (the cut ladder), 9, 15, 21.7, 42 and 87 dB/oct (those at or above the
//!    shape's minimum), each at a sample of f0 × Q × gain × rate ([`cases`]): the base case
//!    (1 kHz, Q 1, +6 dB where the shape has a gain, 48 kHz), one axis moved at a time to each of
//!    its values, and five corners that move all of them to the range ends. The level at
//!    x = f/f0 = 1/8, 1/2, 1, 2, 8 and, for Bell, Notch and Band Pass, the band edges of the
//!    12 dB/oct rule (`x − 1/x = ±√2/Q`) is pinned in `responses/table.txt` to 1e-3 dB (1e-2 dB
//!    below −60 dB; below −120 dB only "deep"; above 0.49·fs not evaluated, `-`).
//!    The table is generated from the code by [`regenerate_table`] (ignored; it writes only with
//!    `SAUCEEQ_RESPONSES_REGEN=1`): regenerate only on purpose, when a response is meant to
//!    change, and say which rows moved.
//! 2. **Properties** (expected values from first principles, not from the code): the tests below
//!    [`matrix_matches_the_table`]. A failure is a finding to fix, not a value to re-pin.
//! 3. **The audit** ([`audit`], ignored): a denser walk that prints responses that sound wrong.
// Tests may index and unwrap: a panic is a failed test.
#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::panic)]

use sauceeq_dsp::band::{BandParams, Shape, Slope};
use sauceeq_dsp::filter::prototype::sections;
use sauceeq_dsp::filter::{Design, Sections, design};
use std::f64::consts::{LN_2, SQRT_2};
use std::fmt::Write as _;

const RATES: [f64; 3] = [44_100.0, 48_000.0, 96_000.0];
const BETWEEN: [f32; 6] = [3.0, 9.0, 15.0, 21.7, 42.0, 87.0];
/// The Q range's ends and three inside (`units::q`: 0.025 … 40).
const QS: [f64; 5] = [0.025, 0.3, 1.0, 4.0, 40.0];
const GAINS: [f64; 4] = [-30.0, -6.0, 6.0, 30.0];
const XS: [f64; 5] = [0.125, 0.5, 1.0, 2.0, 8.0];
/// "Near the top": f0 = 0.4·fs.
const TOP: f64 = 0.4;
/// Points above this fraction of fs are not evaluated.
const GUARD: f64 = 0.49;
/// Below this a level is pinned only as "deep" (rounding noise, not a sound).
const DEEP_DB: f64 = -120.0;
/// The ordinary cutoffs of the level rules: f0 ≤ 0.1·fs at every rate.
const ORDINARY: [f64; 4] = [20.0, 100.0, 1000.0, 4000.0];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Case {
    shape: Shape,
    slope: Slope,
    f0: f64,
    q: f64,
    gain: f64,
    fs: f64,
}

impl Case {
    fn new(shape: Shape, slope: Slope, f0: f64, q: f64, gain: f64, fs: f64) -> Case {
        Case {
            shape,
            slope,
            f0,
            q,
            gain,
            fs,
        }
    }

    fn band(&self) -> BandParams {
        BandParams {
            shape: self.shape,
            slope: self.slope,
            freq_hz: self.f0,
            gain_db: self.gain,
            q: self.q,
            enabled: true,
        }
    }

    fn sections(&self) -> Sections {
        design(&self.band(), Design::Matched, self.fs).unwrap()
    }

    fn db(&self, f: f64) -> f64 {
        self.sections().magnitude_db(self.fs, f)
    }

    fn key(&self) -> String {
        let slope = match self.slope {
            Slope::Brickwall => "bw".to_string(),
            Slope::DbPerOct(s) => format!("{s}"),
        };
        let (f0, q, g, fs) = (self.f0, self.q, self.gain, self.fs);
        format!("{} {slope} {f0} {q} {g} {fs}", code(self.shape))
    }
}

fn code(shape: Shape) -> &'static str {
    match shape {
        Shape::Bell => "BL",
        Shape::LowShelf => "LS",
        Shape::LowCut => "LC",
        Shape::HighShelf => "HS",
        Shape::HighCut => "HC",
        Shape::Notch => "NO",
        Shape::BandPass => "BP",
        Shape::TiltShelf => "TS",
        Shape::FlatTilt => "ET",
        Shape::AllPass => "AP",
    }
}

fn db_per_oct(s: f32) -> Slope {
    Slope::DbPerOct(s)
}

/// The slopes of `shape`: its list (Brickwall on the cuts) and the in-between samples at or above
/// its minimum. Even Tilt has no slope: one entry.
fn slopes(shape: Shape) -> Vec<Slope> {
    if shape == Shape::FlatTilt {
        return vec![db_per_oct(shape.min_slope())];
    }
    let mut v = shape.fixed_slopes().to_vec();
    v.extend(
        BETWEEN
            .iter()
            .filter(|&&s| s >= shape.min_slope())
            .map(|&s| db_per_oct(s)),
    );
    v
}

fn q_free(shape: Shape, slope: Slope) -> bool {
    slope != Slope::Brickwall && shape != Shape::FlatTilt
}

/// The sampled cross product, in table order: per shape and slope the base case, each axis
/// moved alone to its other values, then five corners; Q and gain held at 1 / 0 where the band
/// ignores them, duplicates dropped.
fn cases() -> Vec<Case> {
    let mut out = Vec::new();
    for shape in Shape::ALL {
        for slope in slopes(shape) {
            let g = |g: f64| if shape.has_gain() { g } else { 0.0 };
            let qq = |q: f64| if q_free(shape, slope) { q } else { 1.0 };
            let c = |f0: f64, q: f64, gain: f64, fs: f64| {
                Case::new(shape, slope, f0, qq(q), g(gain), fs)
            };
            let base_fs = 48_000.0;
            let mut entry = vec![c(1000.0, 1.0, 6.0, base_fs)];
            for f0 in [20.0, 10_000.0, TOP * base_fs] {
                entry.push(c(f0, 1.0, 6.0, base_fs));
            }
            entry.extend(QS.iter().map(|&q| c(1000.0, q, 6.0, base_fs)));
            entry.extend(GAINS.iter().map(|&gn| c(1000.0, 1.0, gn, base_fs)));
            for fs in [44_100.0, 96_000.0] {
                entry.push(c(1000.0, 1.0, 6.0, fs));
            }
            entry.extend([
                c(TOP * 44_100.0, 40.0, 30.0, 44_100.0),
                c(20.0, 0.025, -30.0, 96_000.0),
                c(10_000.0, 40.0, -30.0, 44_100.0),
                c(TOP * 96_000.0, 0.025, 30.0, 96_000.0),
                c(20.0, 40.0, 6.0, 44_100.0),
            ]);
            for e in entry {
                if !out.contains(&e) {
                    out.push(e);
                }
            }
        }
    }
    out
}

/// The 12 dB/oct rule's band edges `x − 1/x = ±√2/Q` (Bell half-gain points, Notch / Band Pass
/// −3 dB points), as `[lower, upper]`.
fn edges(q: f64) -> [f64; 2] {
    let b = SQRT_2 / q;
    let upper = 0.5 * ((b * b + 4.0).sqrt() + b);
    [1.0 / upper, upper]
}

/// The frequencies a case pins (`None` above `GUARD`·fs).
fn points(c: &Case) -> Vec<Option<f64>> {
    let mut xs = XS.to_vec();
    if matches!(c.shape, Shape::Bell | Shape::Notch | Shape::BandPass) {
        xs.extend(edges(c.q));
    }
    xs.iter()
        .map(|x| Some(x * c.f0).filter(|&f| f <= GUARD * c.fs))
        .collect()
}

fn token(db: Option<f64>) -> String {
    match db {
        None => "-".into(),
        Some(d) if d.is_nan() => "nan".into(),
        Some(d) if d == f64::INFINITY => "inf".into(),
        Some(d) if d < DEEP_DB => "deep".into(),
        Some(d) => format!("{d:.4}"),
    }
}

fn row(c: &Case) -> Vec<Option<f64>> {
    let s = c.sections();
    points(c)
        .into_iter()
        .map(|f| f.map(|f| s.magnitude_db(c.fs, f)))
        .collect()
}

fn matches(want: &str, got: Option<f64>) -> bool {
    match (want, got) {
        ("-", None) => true,
        ("deep", Some(g)) => g <= DEEP_DB + 0.1,
        ("nan", Some(g)) => g.is_nan(),
        ("inf", Some(g)) => g == f64::INFINITY,
        (w, Some(g)) => {
            let w: f64 = w.parse().unwrap();
            (g - w).abs() <= if w < -60.0 { 1e-2 } else { 1e-3 }
        }
        _ => false,
    }
}

const TABLE: &str = include_str!("responses/table.txt");
const TABLE_HEAD: &str = "\
# The heard response (filter::design, Design::Matched) of every case of tests/responses.rs.
# Columns: shape slope(dB/oct, bw = Brickwall) f0(Hz) Q gain(dB) fs(Hz) | dB at x = f/f0 =
# 1/8 1/2 1 2 8 [Bell, Notch, Band Pass: the lower and upper 12 dB/oct band edge].
# `-` above 0.49·fs, `deep` below -120 dB. Generated from the code; regenerate only on purpose:
# SAUCEEQ_RESPONSES_REGEN=1 cargo test -p sauceeq-dsp --test responses -- --ignored regenerate_table
";

#[test]
fn matrix_matches_the_table() {
    let lines: Vec<&str> = TABLE.lines().filter(|l| !l.starts_with('#')).collect();
    let cases = cases();
    assert_eq!(
        lines.len(),
        cases.len(),
        "the case list changed: regenerate"
    );
    let mut off = Vec::new();
    for (c, line) in cases.iter().zip(&lines) {
        let (key, vals) = line.split_once(" | ").unwrap();
        assert_eq!(key, c.key(), "the case list changed: regenerate");
        let want: Vec<&str> = vals.split(' ').collect();
        let got = row(c);
        assert_eq!(want.len(), got.len(), "{key}");
        for (i, (w, g)) in want.iter().zip(&got).enumerate() {
            if !matches(w, *g) {
                off.push(format!("{key} point {i}: table {w}, now {}", token(*g)));
            }
        }
    }
    let n = off.len();
    off.truncate(40);
    assert!(n == 0, "{n} levels off the table:\n{}", off.join("\n"));
}

#[test]
#[ignore = "rewrites tests/responses/table.txt when SAUCEEQ_RESPONSES_REGEN=1"]
fn regenerate_table() {
    if std::env::var_os("SAUCEEQ_RESPONSES_REGEN").is_none() {
        println!("SAUCEEQ_RESPONSES_REGEN is not set: nothing written");
        return;
    }
    let mut s = String::from(TABLE_HEAD);
    for c in cases() {
        let vals: Vec<String> = row(&c).into_iter().map(token).collect();
        writeln!(s, "{} | {}", c.key(), vals.join(" ")).unwrap();
    }
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/responses/table.txt");
    std::fs::write(path, s).unwrap();
}

// ---- 2. properties: expected values from first principles ----

/// Tolerance of a level rule at an ordinary cutoff, dB.
const LEVEL_TOL: f64 = 0.01;

/// The failures of one property, compared with the known findings (by key) at the end.
struct Check {
    what: &'static str,
    fails: Vec<String>,
    count: usize,
}

impl Check {
    fn new(what: &'static str) -> Check {
        Check {
            what,
            fails: Vec::new(),
            count: 0,
        }
    }

    fn expect(&mut self, ok: bool, c: &Case, detail: impl FnOnce() -> String) {
        self.count += 1;
        if !ok {
            self.fails.push(format!("{} — {}", c.key(), detail()));
        }
    }

    /// Passes when the failing cases are exactly those `known` matches: each entry is a case key
    /// whose fields may be `*` (any value); every entry must still match a failure.
    fn finish(self, known: &[&str]) {
        let hit = |pattern: &str, key: &str| {
            let (p, k): (Vec<&str>, Vec<&str>) =
                (pattern.split(' ').collect(), key.split(' ').collect());
            p.len() == k.len() && p.iter().zip(&k).all(|(p, k)| *p == "*" || p == k)
        };
        let keys: Vec<&str> = self
            .fails
            .iter()
            .map(|f| f.split(" — ").next().unwrap())
            .collect();
        let new: Vec<&String> = self
            .fails
            .iter()
            .zip(&keys)
            .filter(|(_, k)| !known.iter().any(|p| hit(p, k)))
            .map(|(f, _)| f)
            .collect();
        let gone: Vec<&&str> = known
            .iter()
            .filter(|p| !keys.iter().any(|k| hit(p, k)))
            .collect();
        assert!(self.count > 0, "{}: no case ran", self.what);
        assert!(
            new.is_empty() && gone.is_empty(),
            "{}: {} of {} cases fail; new {new:#?}; known but passing now {gone:?}",
            self.what,
            self.fails.len(),
            self.count
        );
    }
}

fn level_cases(shape: Shape, gains: &[f64]) -> Vec<Case> {
    let mut v = Vec::new();
    for slope in slopes(shape) {
        for fs in RATES {
            for f0 in ORDINARY {
                for q in QS {
                    for &g in gains {
                        v.push(Case::new(shape, slope, f0, q, g, fs));
                    }
                }
            }
        }
    }
    v
}

// A Bell's level at f0 is its gain (|H|² = G² at u = 0 for every order, `prototype::bell`).
#[test]
fn bell_level_at_f0_is_the_gain() {
    let mut check = Check::new("Bell level at f0");
    for c in level_cases(Shape::Bell, &GAINS) {
        let d = c.db(c.f0);
        check.expect((d - c.gain).abs() <= LEVEL_TOL, &c, || format!("{d:.4} dB"));
    }
    check.finish(KNOWN_BELL_LEVEL);
}
const KNOWN_BELL_LEVEL: &[&str] = &[];

/// Where `c`'s level crosses `level` between `lo` and `hi` Hz (log bisection; the level at
/// `lo` is on the other side of `level` from the level at `hi`).
fn crossing(c: &Case, level: f64, lo: f64, hi: f64) -> f64 {
    let s = c.sections();
    let side = |f: f64| s.magnitude_db(c.fs, f) > level;
    let (mut a, mut b) = (lo, hi);
    let sa = side(a);
    for _ in 0..80 {
        let m = (a * b).sqrt();
        if side(m) == sa { a = m } else { b = m }
    }
    (a * b).sqrt()
}

// The half-gain (dB) bandwidth of a Bell from Q: `bell_section_q` gives qa = Q/√2, and the
// half-gain points satisfy qa·(x − 1/x) = ±1 at every order (`prototype::bell`), so the
// bandwidth is `2·asinh(1/(2·qa))/ln 2` octaves (1.90 at Q 1), independent of the gain.
#[test]
fn bell_half_gain_bandwidth_follows_q() {
    let mut check = Check::new("Bell half-gain bandwidth");
    for slope in slopes(Shape::Bell) {
        for fs in RATES {
            for q in [0.3, 1.0, 4.0, 40.0] {
                for g in GAINS {
                    let c = Case::new(Shape::Bell, slope, 500.0, q, g, fs);
                    let [lo, hi] = edges(q);
                    let lower = crossing(&c, g / 2.0, c.f0 * lo / 4.0, c.f0);
                    let upper = crossing(&c, g / 2.0, c.f0, c.f0 * hi * 4.0);
                    let got = (upper / lower).log2();
                    let want = 2.0 * (1.0 / (2.0 * q / SQRT_2)).asinh() / LN_2;
                    check.expect((got - want).abs() <= BW_TOL_OCT, &c, || {
                        format!("{got:.4} oct, rule {want:.4}")
                    });
                }
            }
        }
    }
    check.finish(KNOWN_BELL_BW);
}
const BW_TOL_OCT: f64 = 0.01;
const KNOWN_BELL_BW: &[&str] = &[];

// A Butterworth cut step (order n = slope/6) at f0: −3.01 dB at Q 1; Q scales the highest-Q stage
// alone (`prototype::sections`), adding 20·log10 Q from order 2.
#[test]
fn cut_level_at_f0() {
    let mut check = Check::new("cut level at f0");
    for shape in [Shape::LowCut, Shape::HighCut] {
        for n in 1..=16u8 {
            for fs in RATES {
                for f0 in ORDINARY {
                    for q in QS {
                        let c = Case::new(shape, db_per_oct(6.0 * f32::from(n)), f0, q, 0.0, fs);
                        let want =
                            10.0 * 0.5f64.log10() + if n >= 2 { 20.0 * q.log10() } else { 0.0 };
                        let d = c.db(f0);
                        check.expect((d - want).abs() <= LEVEL_TOL, &c, || {
                            format!("{d:.4} dB, rule {want:.4}")
                        });
                    }
                }
            }
        }
    }
    check.finish(KNOWN_CUT_LEVEL);
}
const KNOWN_CUT_LEVEL: &[&str] = &[];

// The far skirt of a cut: between 3 and 5 octaves from f0 (Q 1), the mean dB/oct within 0.5 dB/oct
// of the slope at a step and below 6 dB/oct (the ladder), and of the lower step's slope between two
// steps above 6. The latter is the design (rule (e): the upper step's poles and one real zero,
// accepted as designed): the slope label sets the knee, the far skirt is the lower step's (9 -> 6.05, 15 -> 12.11,
// 21.7 -> 18.17, 87 -> 84.35 dB/oct measured).
#[test]
fn cut_far_skirt_falls_at_the_slope() {
    let mut check = Check::new("cut far skirt");
    for shape in [Shape::LowCut, Shape::HighCut] {
        for slope in slopes(shape) {
            let Slope::DbPerOct(s) = slope else { continue };
            for fs in RATES {
                let (f0, near, far) = if shape == Shape::LowCut {
                    (2000.0, 250.0, 62.5)
                } else {
                    (100.0, 800.0, 3200.0)
                };
                let c = Case::new(shape, slope, f0, 1.0, 0.0, fs);
                let got = (c.db(near) - c.db(far)) / 2.0;
                let s = f64::from(s);
                let want = if s > 6.0 && s % 6.0 != 0.0 {
                    6.0 * (s / 6.0).floor()
                } else {
                    s
                };
                check.expect((got - want).abs() <= 0.5, &c, || format!("{got:.3} dB/oct"));
            }
        }
    }
    check.finish(&[]);
}

// A shelf is at half its gain (dB) at f0 (`prototype::shelf`).
#[test]
fn shelf_half_gain_at_f0() {
    let mut check = Check::new("shelf half gain at f0");
    for shape in [Shape::LowShelf, Shape::HighShelf] {
        for c in level_cases(shape, &GAINS) {
            let d = c.db(c.f0);
            check.expect((d - c.gain / 2.0).abs() <= LEVEL_TOL, &c, || {
                format!("{d:.4} dB")
            });
        }
    }
    check.finish(KNOWN_SHELF);
}
const KNOWN_SHELF: &[&str] = &[];

fn every_f0(fs: f64) -> [f64; 4] {
    [20.0, 1000.0, 10_000.0, TOP * fs]
}

// A Notch is at least 60 dB deep at f0, at every slope, Q, f0 and rate.
#[test]
fn notch_depth_at_f0() {
    let mut check = Check::new("Notch depth");
    for slope in slopes(Shape::Notch) {
        for fs in RATES {
            for f0 in every_f0(fs) {
                for q in QS {
                    let c = Case::new(Shape::Notch, slope, f0, q, 0.0, fs);
                    let d = c.db(f0);
                    check.expect(d <= -60.0, &c, || format!("{d:.2} dB"));
                }
            }
        }
    }
    check.finish(KNOWN_NOTCH);
}
const KNOWN_NOTCH: &[&str] = &[];

// A Band Pass is at 0 dB at f0.
#[test]
fn band_pass_unity_at_f0() {
    let mut check = Check::new("Band Pass at f0");
    for c in level_cases(Shape::BandPass, &[0.0]) {
        let d = c.db(c.f0);
        check.expect(d.abs() <= LEVEL_TOL, &c, || format!("{d:.4} dB"));
    }
    check.finish(KNOWN_BAND_PASS);
}
const KNOWN_BAND_PASS: &[&str] = &[];

fn log_grid(lo: f64, hi: f64, n: usize) -> impl Iterator<Item = f64> {
    (0..n).map(move |i| lo * (hi / lo).powf(i as f64 / (n - 1) as f64))
}

// An All Pass is flat to 1e-6 dB everywhere, at every slope (the in-between ones included).
#[test]
fn all_pass_is_flat() {
    let mut check = Check::new("All Pass flat");
    for slope in slopes(Shape::AllPass) {
        for fs in RATES {
            for f0 in every_f0(fs) {
                for q in QS {
                    let c = Case::new(Shape::AllPass, slope, f0, q, 0.0, fs);
                    let s = c.sections();
                    let worst = log_grid(10.0, GUARD * fs, 64)
                        .map(|f| s.magnitude_db(fs, f).abs())
                        .fold(0.0, f64::max);
                    check.expect(worst <= 1e-6, &c, || format!("{worst:.2e} dB"));
                }
            }
        }
    }
    check.finish(KNOWN_ALL_PASS);
}
const KNOWN_ALL_PASS: &[&str] = &[];

// A Tilt Shelf crosses 0 dB at f0 and is antisymmetric about it (the level an octave ratio x
// above f0 is minus the level x below); its ends are −G and +G (the high shelf of gain 2·G
// lowered by G, `prototype::sections`).
#[test]
fn tilt_shelf_is_antisymmetric_about_f0() {
    let mut check = Check::new("Tilt Shelf");
    for c in level_cases(Shape::TiltShelf, &GAINS) {
        let s = c.sections();
        let db = |f: f64| s.magnitude_db(c.fs, f);
        let d = db(c.f0);
        check.expect(d.abs() <= LEVEL_TOL, &c, || format!("{d:.4} dB at f0"));
        for x in [2.0, 4.0] {
            if x * c.f0 <= 0.1 * c.fs {
                let sum = db(c.f0 * x) + db(c.f0 / x);
                check.expect(sum.abs() <= HEARD_DB, &c, || {
                    format!("x {x}: sum {sum:.4} dB")
                });
            }
        }
        let steep = c.slope.db_per_oct().is_some_and(|s| s >= 24.0);
        if steep && c.q == 1.0 && c.f0 == 1000.0 && c.fs == 96_000.0 {
            let (low, high) = (db(c.f0 / 32.0), db(c.f0 * 32.0));
            check.expect(
                (low + c.gain).abs() <= 0.1 && (high - c.gain).abs() <= 0.1,
                &c,
                || format!("ends {low:.3} / {high:.3} dB"),
            );
        }
    }
    check.finish(KNOWN_TILT);
}
// Finding: the digital Tilt Shelf leaves its antisymmetry by more than 0.1 dB at ordinary
// cutoffs while the analog holds it exactly: worst 0.372 dB (15 dB/oct, Q 40, ±30 dB, 1 kHz,
// 44.1 kHz, x = 4). Both signs of the gain fail in each.
const KNOWN_TILT: &[&str] = &[
    "TS 12 1000 0.025 * 44100",
    "TS 12 1000 0.025 * 48000",
    "TS 12 1000 4 * 44100",
    "TS 12 1000 4 * 48000",
    "TS 12 1000 40 * 44100",
    "TS 12 1000 40 * 48000",
    "TS 15 1000 1 * 44100",
    "TS 15 1000 4 * 44100",
    "TS 15 1000 4 * 48000",
    "TS 15 1000 40 * 44100",
    "TS 15 1000 40 * 48000",
    "TS 15 4000 1 * 96000",
    "TS 15 4000 4 * 96000",
    "TS 15 4000 40 * 96000",
    "TS 18 1000 0.025 * 96000",
    "TS 18 1000 40 * 44100",
    "TS 18 1000 40 * 48000",
    "TS 18 4000 1 * 96000",
    "TS 18 4000 4 * 96000",
    "TS 18 4000 40 * 96000",
    "TS 21.7 1000 0.025 * 44100",
    "TS 21.7 1000 0.025 * 48000",
    "TS 21.7 1000 40 * 44100",
    "TS 21.7 4000 4 * 96000",
    "TS 21.7 4000 40 * 96000",
    "TS 24 1000 0.025 * 44100",
    "TS 24 1000 0.025 * 48000",
    "TS 24 4000 4 * 96000",
    "TS 24 4000 40 * 96000",
    "TS 30 1000 0.025 * 44100",
    "TS 30 1000 0.025 * 48000",
    "TS 36 4000 4 * 96000",
    "TS 36 4000 40 * 96000",
    "TS 42 4000 40 * 96000",
];

// Even Tilt: a mean slope of G/5 dB/oct (over one 2.5-octave period the ripple cancels) and the
// line through the step centres crosses 0 dB at f0 (`prototype::flat_tilt`).
#[test]
fn even_tilt_slope_and_centre() {
    let mut check = Check::new("Even Tilt");
    for fs in RATES {
        for f0 in [100.0, 1000.0, 4000.0] {
            for g in GAINS {
                let c = Case::new(Shape::FlatTilt, db_per_oct(6.0), f0, 1.0, g, fs);
                let s = c.sections();
                let db = |f: f64| s.magnitude_db(fs, f);
                let slope = (db(f0 * 1.25f64.exp2()) - db(f0 / 1.25f64.exp2())) / 2.5;
                check.expect((slope - g / 5.0).abs() <= 0.05, &c, || {
                    format!("{slope:.4} dB/oct")
                });
                let d = db(f0);
                // The ripple about the line: ±0.035 dB at +6 dB, growing with G; allowed 3× (2 % of G).
                check.expect(d.abs() <= 0.02 * g.abs(), &c, || format!("{d:.4} dB at f0"));
            }
        }
    }
    check.finish(KNOWN_EVEN_TILT);
}
// Finding: at ±30 dB the Even Tilt's slope over the period falls short of G/5 = 6 dB/oct: 5.94 at
// 1 kHz (44.1 / 48 kHz), 5.51 / 5.48 / 5.88 at 4 kHz (44.1 / 48 / 96 kHz). ±6 dB passes.
const KNOWN_EVEN_TILT: &[&str] = &[
    "ET 6 1000 1 * 44100",
    "ET 6 1000 1 * 48000",
    "ET 6 4000 1 * 44100",
    "ET 6 4000 1 * 48000",
    "ET 6 4000 1 * 96000",
];

// Brickwall: passband within [−1e-3, +0.025] dB (the ripple), the stop band from 0.185 octave
// beyond f0 at or below −89.97 dB, 0 dB at f0 (`filter::brickwall`: 0.025 dB, 90 dB).
#[test]
fn brickwall_ripple_and_floor() {
    let mut check = Check::new("Brickwall");
    for shape in [Shape::LowCut, Shape::HighCut] {
        let sign = if shape == Shape::HighCut { 1.0 } else { -1.0 };
        for fs in RATES {
            for f0 in [100.0, 1000.0, 10_000.0] {
                let c = Case::new(shape, Slope::Brickwall, f0, 1.0, 0.0, fs);
                let s = c.sections();
                for f in log_grid(10.0, GUARD * fs, 400).chain([f0]) {
                    let d = s.magnitude_db(fs, f);
                    let oct = sign * (f / f0).log2();
                    let ok = if oct <= 0.0 {
                        (-1e-3..=0.0251).contains(&d)
                    } else {
                        oct < 0.185 || d <= -89.97
                    };
                    check.expect(ok, &c, || format!("{f:.1} Hz {d:.4} dB"));
                }
            }
        }
    }
    check.finish(KNOWN_BRICKWALL);
}
const KNOWN_BRICKWALL: &[&str] = &[];

// ---- 3. the audit ----

/// The analog prototype in dB at `f` (the design intent the digital design approximates).
/// A Bell or tilt cut is built as the boost and inverted, as `filter::design` does.
fn analog_db(c: &Case, f: f64) -> f64 {
    let invert =
        matches!(c.shape, Shape::Bell | Shape::TiltShelf | Shape::FlatTilt) && c.gain < 0.0;
    let mut b = c.band();
    b.gain_db = b.gain_db.abs().copysign(if invert { 1.0 } else { c.gain });
    let p = sections(&b).unwrap();
    let db: f64 = p
        .as_slice()
        .iter()
        .map(|a| 10.0 * a.magnitude_sq(f / c.f0).log10())
        .sum();
    if invert { -db } else { db }
}

fn stable(s: &Sections) -> bool {
    s.as_slice().iter().all(|b| {
        [b.b0, b.b1, b.b2, b.a1, b.a2].iter().all(|v| v.is_finite())
            && b.a2.abs() < 1.0
            && b.a1.abs() < 1.0 + b.a2
    })
}

/// Prints the responses that sound wrong: non-finite or unstable designs, a peak outside the
/// shape's range, a skirt that rises again (both above 0.1 dB), the digital level off the analog
/// by more than 0.5 dB up to 0.1·fs at f0 ≤ 0.1·fs, and jumps between neighbouring f0 (1/24 oct)
/// or Q (1/32 decade) samples: an isolated step or kink above 0.2 dB in the level at fixed
/// x = f/f0 (levels above −40 dB, up to 0.3·fs). Each finding is grouped by kind, shape, slope and
/// the f0 band: `ord` f0 ≤ 0.1·fs, `high` ≤ 0.25·fs, `top` above.
#[test]
#[ignore = "prints the audit; run with -- --ignored --nocapture audit"]
fn audit() {
    let mut found: Vec<(String, String, f64)> = Vec::new();
    let mut note = |kind: &str, c: &Case, v: f64| {
        let band = match c.f0 / c.fs {
            r if r <= 0.1 => "ord",
            r if r <= 0.25 => "high",
            _ => "top",
        };
        let head = format!("{} {}", code(c.shape), c.key().split(' ').nth(1).unwrap());
        found.push((format!("{kind} | {head} | {band}"), c.key(), v));
    };
    let level = |s: &Sections, fs: f64, f: f64| {
        let d = s.magnitude_db(fs, f);
        if f <= 0.3 * fs && d > -40.0 {
            d
        } else {
            f64::NAN
        }
    };
    for shape in Shape::ALL {
        for slope in slopes(shape) {
            let qs: &[f64] = if q_free(shape, slope) { &QS } else { &[1.0] };
            let gains: &[f64] = if shape.has_gain() { &GAINS } else { &[0.0] };
            for fs in RATES {
                for (&q, &g) in qs.iter().flat_map(|q| gains.iter().map(move |g| (q, g))) {
                    let f0s: Vec<f64> = (0..)
                        .map(|k| 20.0 * (f64::from(k) / 24.0).exp2())
                        .take_while(|&f| f <= 0.45 * fs)
                        .collect();
                    let mut seq = [vec![], vec![], vec![]];
                    for (k, &f0) in f0s.iter().enumerate() {
                        let c = Case::new(shape, slope, f0, q, g, fs);
                        if k % 4 == 0 {
                            audit_case(&c, &mut note);
                        }
                        let s = c.sections();
                        for (v, x) in seq.iter_mut().zip([0.5, 1.0, 2.0]) {
                            v.push(level(&s, fs, x * f0));
                        }
                    }
                    for (v, (x, name)) in seq.iter().zip([(0.5, "x1/2"), (1.0, "x1"), (2.0, "x2")])
                    {
                        let at = |p: f64| {
                            let c = Case::new(shape, slope, p.exp2(), q, g, fs);
                            level(&c.sections(), fs, x * p.exp2())
                        };
                        for k in spikes(v) {
                            if let Some((kind, size)) = corner(&at, f0s[k].log2(), 1.0 / 24.0) {
                                let c = Case::new(shape, slope, f0s[k], q, g, fs);
                                note(&format!("{kind} over f0 at {name}"), &c, size);
                            }
                        }
                    }
                }
                if !q_free(shape, slope) {
                    continue;
                }
                let qs: Vec<f64> = (0..=103)
                    .map(|k| 0.025 * 10f64.powf(f64::from(k) / 32.0))
                    .collect();
                for f0 in [100.0, 1000.0, 10_000.0] {
                    for &g in gains {
                        let rows: Vec<Sections> = qs
                            .iter()
                            .map(|&q| Case::new(shape, slope, f0, q, g, fs).sections())
                            .collect();
                        for (x, name) in XS.iter().zip(["x1/8", "x1/2", "x1", "x2", "x8"]) {
                            let v: Vec<f64> = rows.iter().map(|s| level(s, fs, x * f0)).collect();
                            let at = |p: f64| {
                                let s =
                                    Case::new(shape, slope, f0, 10f64.powf(p), g, fs).sections();
                                level(&s, fs, x * f0)
                            };
                            for k in spikes(&v) {
                                if let Some((kind, size)) = corner(&at, qs[k].log10(), 1.0 / 32.0) {
                                    let c = Case::new(shape, slope, f0, qs[k], g, fs);
                                    note(&format!("{kind} over Q at {name}"), &c, size);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    // Summary: per group the count and the worst case.
    found.sort_by(|a, b| a.0.cmp(&b.0));
    let mut groups: Vec<(String, usize, String, f64)> = Vec::new();
    for (gk, key, v) in found {
        match groups.last_mut() {
            Some(g) if g.0 == gk => {
                g.1 += 1;
                if v.is_nan() || v.abs() > g.3.abs() {
                    (g.2, g.3) = (key, v);
                }
            }
            _ => groups.push((gk, 1, key, v)),
        }
    }
    for (gk, n, key, v) in &groups {
        println!("AUDIT {gk} | n {n} | worst {key} : {v:.4}");
    }
    println!("AUDIT {} groups", groups.len());
}

/// Confirms a candidate corner of `level` (of a log parameter) at `p`, sampled at step `h`: the
/// largest first and second differences over p ± 2h at step h and at h/10. A step in the level
/// keeps its first difference (over half of it at h/10), a corner in its slope a tenth of its
/// second difference (smooth curvature keeps a hundredth): over 3 %. Both above 0.2 dB at h.
fn corner(level: &dyn Fn(f64) -> f64, p: f64, h: f64) -> Option<(&'static str, f64)> {
    let diffs = |h: f64, n: i32| {
        let v: Vec<f64> = (-n..=n).map(|i| level(p + f64::from(i) * h)).collect();
        let d1: Vec<f64> = v.windows(2).map(|w| w[1] - w[0]).collect();
        let d2 = d1
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f64::max);
        (d1.iter().map(|d| d.abs()).fold(0.0, f64::max), d2)
    };
    let ((a1, a2), (b1, b2)) = (diffs(h, 2), diffs(h / 10.0, 20));
    if a1 > 0.2 && b1 > 0.5 * a1 {
        Some(("step", a1))
    } else if a2 > 0.2 && b2 > 0.03 * a2 {
        Some(("corner", a2))
    } else {
        None
    }
}

/// Candidate corners in `v`: an isolated first difference (over 0.2 dB and 4× both neighbours')
/// or second difference (over 0.2 dB and 4× those two samples away), as indices into `v`.
fn spikes(v: &[f64]) -> Vec<usize> {
    let d1: Vec<f64> = v.windows(2).map(|w| w[1] - w[0]).collect();
    let d2: Vec<f64> = d1.windows(2).map(|w| w[1] - w[0]).collect();
    let isolated = |d: &[f64], k: usize, gap: usize| {
        let (a, b) = (d.get(k.wrapping_sub(gap)), d.get(k + gap));
        match (a, b) {
            (Some(a), Some(b)) if a.is_finite() && b.is_finite() => {
                d[k].abs() > 0.2 && d[k].abs() > 4.0 * a.abs().max(b.abs())
            }
            _ => false,
        }
    };
    let mut out: Vec<usize> = (0..d1.len()).filter(|&k| isolated(&d1, k, 1)).collect();
    out.extend(
        (0..d2.len())
            .filter(|&k| isolated(&d2, k, 2))
            .map(|k| k + 1),
    );
    out.sort_unstable();
    out.dedup();
    out
}

fn audit_case(c: &Case, note: &mut impl FnMut(&str, &Case, f64)) {
    let s = c.sections();
    if !stable(&s) {
        note("unstable or non-finite design", c, f64::NAN);
        return;
    }
    let grid: Vec<(f64, f64)> = log_grid(10.0, GUARD * c.fs, 160)
        .map(|f| (f, s.magnitude_db(c.fs, f)))
        .collect();
    if grid
        .iter()
        .any(|p| !p.1.is_finite() && p.1 != f64::NEG_INFINITY)
    {
        note("non-finite level", c, f64::NAN);
        return;
    }
    let (g, tol) = (c.gain, HEARD_DB);
    let max = grid.iter().map(|p| p.1).fold(f64::MIN, f64::max);
    let min = grid.iter().map(|p| p.1).fold(f64::MAX, f64::min);
    let gentle = c.q <= 1.0;
    let (lo, hi) = match c.shape {
        Shape::Bell => (Some(g.min(0.0)), Some(g.max(0.0))),
        Shape::LowShelf | Shape::HighShelf if gentle => (Some(g.min(0.0)), Some(g.max(0.0))),
        Shape::TiltShelf if gentle => (Some(-g.abs()), Some(g.abs())),
        Shape::LowCut | Shape::HighCut if c.slope == Slope::Brickwall => (None, Some(0.0251)),
        Shape::LowCut | Shape::HighCut if gentle => (None, Some(0.0)),
        Shape::Notch | Shape::BandPass => (None, Some(0.0)),
        _ => (None, None),
    };
    if let Some(hi) = hi
        && max > hi + tol
    {
        note("peak above the range", c, max - hi);
    }
    if let Some(lo) = lo
        && min < lo - tol
    {
        note("dip below the range", c, lo - min);
    }
    // Monotonic skirts: +1 = rising with f, −1 = falling, on each side of f0.
    let sg = if g < 0.0 { -1.0 } else { 1.0 };
    let dir = |f: f64| -> Option<f64> {
        let x = f / c.f0;
        match c.shape {
            Shape::LowCut if c.slope != Slope::Brickwall && x < 0.5 => Some(1.0),
            Shape::HighCut if c.slope != Slope::Brickwall && x > 2.0 => Some(-1.0),
            Shape::Bell if x < 0.99 => Some(sg),
            Shape::Bell if x > 1.01 => Some(-sg),
            Shape::Notch if x < 0.99 => Some(-1.0),
            Shape::Notch if x > 1.01 => Some(1.0),
            Shape::BandPass if x < 0.99 => Some(1.0),
            Shape::BandPass if x > 1.01 => Some(-1.0),
            Shape::LowShelf if gentle => Some(-sg),
            Shape::HighShelf | Shape::TiltShelf if gentle => Some(sg),
            _ => None,
        }
    };
    let mut worst = 0.0f64;
    for w in grid.windows(2) {
        if let (Some(a), Some(b)) = (dir(w[0].0), dir(w[1].0))
            && a == b
            && w[0].1 > DEEP_DB
        {
            worst = worst.max(-a * (w[1].1 - w[0].1));
        }
    }
    if worst > HEARD_DB {
        note("skirt turns back", c, worst);
    }
    // The digital level against the analog at ordinary cutoffs.
    if c.f0 <= 0.1 * c.fs {
        let off = grid
            .iter()
            .filter(|p| p.0 <= 0.1 * c.fs && p.1 > -60.0)
            .map(|p| (p.1 - analog_db(c, p.0)).abs())
            .fold(0.0, f64::max);
        if off > 0.5 {
            note("digital off the analog", c, off);
        }
    }
}

/// The smallest level difference heard, dB (`filter::brickwall::RIPPLE_DB` is set ≈ 4× below it).
const HEARD_DB: f64 = 0.1;
