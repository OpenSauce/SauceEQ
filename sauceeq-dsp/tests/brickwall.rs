//! The brickwall cut at design level: `filter::design` and `prototype::sections` on unclamped
//! `BandParams { slope: Brickwall, .. }` (the product's clamp still turns Brickwall into
//! 96 dB/oct, so nothing here goes through `EqProcessor`). The literal values are the approach
//! note's (§6, printed by its `table.py`); tolerances 1e-3 dB in the passband and at f0, 0.05 dB
//! in the transition, 0.5 dB in the stop band.
//!
//! Mutations these catch (with `filter::brickwall`'s unit tests): a changed table literal or
//! ripple (the unit test `table_is_the_elliptic_design`); the prewarp clamped at 0.45·fs, the
//! shared `digital::bilinear` clamp (`response_at_chosen_points`: HC 21 kHz @ 44.1 kHz);
//! the ripple placed downward (every passband point 0.025 dB low: `response_at_chosen_points`,
//! `envelope`). Not caught, on purpose: the cascade order reversed, which changes nothing
//! measurable in f64 — the order (ascending Q) is documented in `filter::brickwall`.

use sauceeq_dsp::band::{BandParams, Shape, Slope};
use sauceeq_dsp::filter::{Biquad, Design, MAX_SECTIONS, brickwall, design, prototype};
use sauceeq_dsp::process::{CHUNK, SMOOTH_TAU_S};
use std::f64::consts::{PI, TAU};

const _: () = assert!(brickwall::SECTIONS == 6 && brickwall::SECTIONS <= MAX_SECTIONS);
const _: () = assert!(MAX_SECTIONS == 8);

fn band(shape: Shape, slope: Slope, f0: f64, q: f64) -> BandParams {
    BandParams {
        shape,
        slope,
        freq_hz: f0,
        gain_db: 0.0,
        q,
        enabled: true,
    }
}

fn wall(shape: Shape, f0: f64) -> BandParams {
    band(shape, Slope::Brickwall, f0, 1.0)
}

/// The processor's design (`Design::Matched`) in dB at `f`.
fn digital_db(b: &BandParams, fs: f64, f: f64) -> f64 {
    design(b, Design::Matched, fs).unwrap().magnitude_db(fs, f)
}

/// The analog prototype in dB at `f`.
fn analog_db(b: &BandParams, f: f64) -> f64 {
    let p = prototype::sections(b).unwrap();
    let sq: f64 = p
        .as_slice()
        .iter()
        .map(|a| a.magnitude_sq(f / b.freq_hz))
        .product();
    10.0 * sq.log10()
}

const PASS: f64 = 1e-3;
const TRANSITION: f64 = 0.05;
const STOP: f64 = 0.5;

// §6 test 1: six sections for either cut; `MAX_SECTIONS` stays 8 (the asserts above).
#[test]
fn section_count() {
    for shape in [Shape::LowCut, Shape::HighCut] {
        let p = prototype::sections(&wall(shape, 1000.0)).unwrap();
        assert_eq!(p.as_slice().len(), 6, "{shape:?}");
        for fs in [44_100.0, 192_000.0] {
            for d in Design::ALL {
                let s = design(&wall(shape, 1000.0), d, fs).unwrap();
                assert_eq!(s.as_slice().len(), 6, "{shape:?} {d:?} @ {fs}");
            }
        }
    }
}

/// `(Hz, dB, tolerance dB)`.
type Point = (f64, f64, f64);

// §6 test 3: the processor's design at the note's points (dB).
#[test]
fn response_at_chosen_points() {
    use Shape::{HighCut, LowCut};
    #[rustfmt::skip]
    let cases: [(Shape, f64, f64, &[Point]); 5] = [
        (LowCut, 1000.0, 48_000.0, &[
            (1000.0, 0.0, PASS), (2000.0, 0.0248, PASS), (1049.0, 0.0179, PASS),
            (984.31, -3.0187, TRANSITION), (958.69, -20.0747, TRANSITION),
            (928.56, -40.1183, TRANSITION), (901.67, -60.2081, TRANSITION),
            (879.66, -90.9251, STOP), (800.0, -93.3891, STOP), (500.0, -93.6493, STOP),
            (100.0, -95.0021, STOP),
        ]),
        (HighCut, 8000.0, 44_100.0, &[
            (8000.0, 0.0, PASS), (4000.0, 0.0187, PASS), (8100.0, -2.9122, TRANSITION),
            (8500.0, -41.9395, TRANSITION), (9000.0, -92.3099, STOP),
            (10_000.0, -90.9365, STOP), (22_050.0, -89.9749, STOP),
        ]),
        (LowCut, 10.0, 96_000.0, &[
            (10.0, 0.0, PASS), (20.0, 0.0249, PASS), (9.5, -25.8196, TRANSITION),
            (8.8, -88.9341, TRANSITION), (5.0, -93.5765, STOP),
        ]),
        (HighCut, 21_000.0, 44_100.0, &[
            (21_000.0, 0.0, PASS), (21_609.0, -100.0974, STOP), (22_000.0, -90.9414, STOP),
        ]),
        // Designed at F_DESIGN_MAX·fs = 23 520 Hz.
        (HighCut, 30_000.0, 48_000.0, &[
            (20_000.0, 0.0179, PASS), (23_520.0, 0.0, PASS), (23_900.0, -96.5048, STOP),
        ]),
    ];
    for (shape, f0, fs, points) in cases {
        let b = wall(shape, f0);
        for &(f, want, tol) in points {
            let got = digital_db(&b, fs, f);
            assert!(
                (got - want).abs() <= tol,
                "{shape:?} {f0} Hz @ {fs}: {f} Hz reads {got:.4} dB, want {want} ± {tol}"
            );
        }
    }
}

/// `n` log-spaced frequencies from `lo` to `hi`.
fn log_grid(lo: f64, hi: f64, n: usize) -> impl Iterator<Item = f64> {
    (0..n).map(move |i| lo * (hi / lo).powf(i as f64 / (n - 1) as f64))
}

/// The stop band starts 0.1850 oct from f0 (`1.1368·f0` for a High Cut).
const STOP_OCT: f64 = 0.1850;
/// The ripple's peak, dB.
const RIPPLE_DB: f64 = 0.0250;
/// The floor reached everywhere in the stop band, dB.
const FLOOR_DB: f64 = -89.97;

/// One response checked against the envelope: passband (the side of f0 away from the cut) in
/// [−1e-3, +0.0250] dB, stop band (beyond 0.1850 oct) ≤ −89.97 dB.
fn check_envelope(what: &str, high_cut: bool, f0: f64, at: &[(f64, f64)]) {
    for &(f, db) in at {
        let oct = (f / f0).log2() * if high_cut { 1.0 } else { -1.0 };
        if oct <= 0.0 {
            assert!(
                (-PASS..=RIPPLE_DB + 1e-4).contains(&db),
                "{what}: passband {f} Hz reads {db} dB"
            );
        } else if oct >= STOP_OCT {
            assert!(db <= FLOOR_DB, "{what}: stop band {f} Hz reads {db} dB");
        }
    }
}

// §6 test 4: the envelope on a 20 001-point log grid, analog and at 44.1 / 48 / 96 kHz, for
// f0 ∈ {10, 100, 1k, 8k, 16k, 20k}; 0.0000 dB at f0; Q 0.025 / 1 / 40 give the same sections.
#[test]
fn envelope() {
    for shape in [Shape::LowCut, Shape::HighCut] {
        let high_cut = shape == Shape::HighCut;
        for f0 in [10.0, 100.0, 1000.0, 8000.0, 16_000.0, 20_000.0] {
            let b = wall(shape, f0);
            let at: Vec<(f64, f64)> = log_grid(f0 / 1000.0, f0 * 1000.0, 20_001)
                .map(|f| (f, analog_db(&b, f)))
                .collect();
            check_envelope(&format!("analog {shape:?} {f0}"), high_cut, f0, &at);
            assert!(analog_db(&b, f0).abs() <= PASS);
            for fs in [44_100.0, 48_000.0, 96_000.0] {
                let s = design(&b, Design::Matched, fs).unwrap();
                let at: Vec<(f64, f64)> = log_grid(1.0, 0.5 * fs, 20_001)
                    .map(|f| (f, s.magnitude_db(fs, f)))
                    .collect();
                check_envelope(&format!("{shape:?} {f0} @ {fs}"), high_cut, f0, &at);
                assert!(
                    s.magnitude_db(fs, f0).abs() <= PASS,
                    "{shape:?} {f0} @ {fs}"
                );
                for q in [0.025, 40.0] {
                    let other = design(&band(shape, Slope::Brickwall, f0, q), Design::Matched, fs);
                    assert_eq!(other.unwrap(), s, "{shape:?} {f0} @ {fs}: Q {q}");
                }
            }
        }
    }
}

/// The offset (octaves from f0, negative into a Low Cut's stop band) where the analog Low Cut
/// at 1 kHz crosses `level` dB in its transition (monotone there), by bisection.
fn crossing(shape: Shape, level: f64) -> f64 {
    let b = wall(shape, 1000.0);
    let sign = if shape == Shape::HighCut { 1.0 } else { -1.0 };
    let (mut pass, mut stop) = (0.0, STOP_OCT);
    for _ in 0..60 {
        let mid = 0.5 * (pass + stop);
        if analog_db(&b, 1000.0 * (sign * mid).exp2()) > level {
            pass = mid;
        } else {
            stop = mid;
        }
    }
    sign * 0.5 * (pass + stop)
}

// §6 test 5: the analog crossings at −0.0228 oct (−3 dB), −0.1493 oct (−60 dB) and −0.1849 oct
// (−89.9 dB), ± 0.0005 oct (mirrored for the High Cut); at 0.185 oct from f0 the 96 dB/oct cut
// is above −18 dB while the brickwall is below −89.9 dB.
#[test]
fn transition_steepness() {
    for shape in [Shape::LowCut, Shape::HighCut] {
        let sign = if shape == Shape::HighCut { 1.0 } else { -1.0 };
        for (level, oct) in [(-3.0, 0.0228), (-60.0, 0.1493), (-89.9, 0.1849)] {
            let got = crossing(shape, level);
            assert!(
                (got - sign * oct).abs() <= 0.0005,
                "{shape:?} {level} dB at {got} oct"
            );
        }
        let f = 1000.0 * (sign * 0.185f64).exp2();
        let cut96 = band(shape, Slope::DbPerOct(96.0), 1000.0, 1.0);
        assert!(analog_db(&cut96, f) > -18.0, "{shape:?} 96 dB/oct");
        assert!(
            analog_db(&wall(shape, 1000.0), f) < -89.9,
            "{shape:?} brickwall"
        );
    }
}

// The Low Cut above its design clamp (f0 ≥ F_DESIGN_MAX·fs) leaves the top strip fd … fs/2 in
// its passband (accepted; the drawn analog curve shows it cut), and below fd the full stop band.
#[test]
fn low_cut_above_the_clamp_passes_the_top_strip() {
    let (fs, fd) = (44_100.0, 21_609.0);
    let b = wall(Shape::LowCut, 30_000.0);
    for f in [21_700.0, 21_900.0, 22_050.0] {
        let db = digital_db(&b, fs, f);
        assert!((-PASS..=RIPPLE_DB + 1e-4).contains(&db), "{f} Hz: {db}");
    }
    assert!(digital_db(&b, fs, fd / 1.1368) <= FLOOR_DB);
}

// ---- C3: stability, minimum phase and finiteness ----

/// The two roots' radii of `c0·z² + c1·z + c2`.
fn radii(c0: f64, c1: f64, c2: f64) -> [f64; 2] {
    let disc = c1 * c1 - 4.0 * c0 * c2;
    if disc < 0.0 {
        let r = (c2 / c0).sqrt();
        [r, r]
    } else {
        let s = disc.sqrt();
        [
            ((-c1 + s) / (2.0 * c0)).abs(),
            ((-c1 - s) / (2.0 * c0)).abs(),
        ]
    }
}

// Every brickwall design, f0 10 Hz – 30 kHz in 1/6 oct, fs 44.1 / 48 / 96 / 192 kHz, Q 0.025 /
// 1 / 40, both cuts, both `Design`s (the same sections: routed in `filter::digitise`): poles
// inside the unit circle, the zeros on it (exactly elliptic; allowed for a brickwall only, never
// outside), every coefficient and the response to 0.499·fs finite.
#[test]
fn stable_minimum_phase_and_finite() {
    let mut f0s: Vec<f64> = (0..)
        .map(|k: i32| 10.0 * (f64::from(k) / 6.0).exp2())
        .take_while(|&f| f < 30_000.0)
        .collect();
    f0s.push(30_000.0);
    let mut count = 0;
    for fs in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        for shape in [Shape::LowCut, Shape::HighCut] {
            for &f0 in &f0s {
                for q in [0.025, 1.0, 40.0] {
                    let b = band(shape, Slope::Brickwall, f0, q);
                    let s = design(&b, Design::Matched, fs).unwrap();
                    assert_eq!(design(&b, Design::Bilinear, fs).unwrap(), s);
                    for (i, c) in s.as_slice().iter().enumerate() {
                        let at = format!("{shape:?} {f0:.1} Hz Q {q} @ {fs}: section {i}");
                        let Biquad { b0, b1, b2, a1, a2 } = *c;
                        assert!([b0, b1, b2, a1, a2].iter().all(|v| v.is_finite()), "{at}");
                        assert!(radii(1.0, a1, a2).iter().all(|&r| r < 1.0), "{at}: poles");
                        for r in radii(b0, b1, b2) {
                            assert!((r - 1.0).abs() < 1e-9, "{at}: zero radius {r}");
                        }
                    }
                    for f in log_grid(1.0, 0.499 * fs, 64) {
                        assert!(s.magnitude_db(fs, f).is_finite(), "{shape:?} {f0} @ {fs}");
                    }
                    count += 1;
                }
            }
        }
    }
    assert_eq!(count, 4 * 2 * 71 * 3);
}

// ---- C2: the jump measure (C9 of `tests/odd_slope_glide.rs`) on the processor's glide ----

/// The processor's snap distance on log2 f0 (`process/mod.rs` `SNAP`, private there).
const SNAP_OCT: f64 = 1e-4;
/// ε of the jump measure: 10^(0.02/20) − 1 (as `tests/odd_slope_glide.rs`).
const EPS_LIN: f64 = 0.002_305_238_077_899_618;
/// Sub-steps per chunk of the jump measure.
const SUB: usize = 16;
/// Below this the response is not compared.
const GLIDE_FLOOR_DB: f64 = -60.0;

/// f0 at every chunk of a glide, as `process/mod.rs`'s smoother steps log2 f0.
fn glide(from: f64, to: f64, fs: f64) -> Vec<f64> {
    let k = (-(CHUNK as f64) / (SMOOTH_TAU_S * fs)).exp();
    let (mut cur, target) = (from.log2(), to.log2());
    let mut out = vec![from];
    while cur != target {
        cur = target + (cur - target) * k;
        if (cur - target).abs() <= SNAP_OCT {
            cur = target;
        }
        out.push(if cur == target { to } else { cur.exp2() });
    }
    out
}

/// A rate's 512 comparison frequencies (10 Hz … 0.499·fs, log) with each one's
/// `(cos w, sin w, cos 2w, sin 2w)`.
struct Grid {
    fs: f64,
    f: Vec<f64>,
    trig: Vec<[f64; 4]>,
}

impl Grid {
    fn new(fs: f64) -> Grid {
        let f: Vec<f64> = log_grid(10.0, 0.499 * fs, 512).collect();
        let trig = f
            .iter()
            .map(|&f| {
                let w = TAU * f / fs;
                [w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin()]
            })
            .collect();
        Grid { fs, f, trig }
    }

    /// The brickwall's digital dB at every frequency.
    fn digital(&self, shape: Shape, f0: f64) -> Vec<f64> {
        let s = design(&wall(shape, f0), Design::Matched, self.fs).unwrap();
        self.trig
            .iter()
            .map(|&[c1, s1, c2, s2]| {
                let sq: f64 = s
                    .as_slice()
                    .iter()
                    .map(|q| {
                        let (nr, ni) = (q.b0 + q.b1 * c1 + q.b2 * c2, q.b1 * s1 + q.b2 * s2);
                        let (dr, di) = (1.0 + q.a1 * c1 + q.a2 * c2, q.a1 * s1 + q.a2 * s2);
                        (nr * nr + ni * ni) / (dr * dr + di * di)
                    })
                    .product();
                10.0 * sq.log10()
            })
            .collect()
    }

    fn analog(&self, shape: Shape, f0: f64) -> Vec<f64> {
        let b = wall(shape, f0);
        self.f.iter().map(|&f| analog_db(&b, f)).collect()
    }
}

/// The largest change in linear magnitude of a response pair, at the frequencies where either
/// side is above the floor.
fn linear_step(r0: &[f64], r1: &[f64]) -> f64 {
    let lin = |db: f64| 10f64.powf(db / 20.0);
    r0.iter()
        .zip(r1)
        .filter(|(x, y)| x.max(**y) > GLIDE_FLOOR_DB)
        .map(|(x, y)| (lin(*y) - lin(*x)).abs())
        .fold(0.0, f64::max)
}

/// The bilinear warp's speed-up at f0, `d log tan(π·fd/fs) / d log f0 = 2x/sin 2x`,
/// `x = π·fd/fs`, fd = min(f0, F_DESIGN_MAX·fs) (above fd the design stops moving and the
/// factor stays at fd's, ≈ 49).
fn warp(f0: f64, fs: f64) -> f64 {
    let x = PI * f0.min(brickwall::F_DESIGN_MAX * fs) / fs;
    2.0 * x / (2.0 * x).sin()
}

/// One glide's figures: chunks, jumps under the warp-scaled bound, jumps under the unscaled
/// bound (C9 as the other designs run it), and the largest sub-step over its scaled bound, at
/// which f0.
#[derive(Debug, Default)]
struct Jumps {
    chunks: usize,
    jumps: usize,
    unscaled_jumps: usize,
    worst: f64,
    worst_at: f64,
}

/// The jump measure on `from → to` (C2): a chunk whose linear step exceeds
/// `B = max(2 × the analog's step × warp, ε)` is cut into [`SUB`] log2-f0 sub-steps and is a
/// jump if one sub-step alone still exceeds `B`. The bilinear warp makes the digital response
/// move `warp(f0)` times faster than the analog's per log-f0 step (≈ 49× at 0.49·fs), which is
/// correct motion, not a click; so `B` carries that factor for a brickwall. The warp also
/// narrows the digital transition by the same factor near Nyquist (0.185 oct → ≈ 0.009 oct at
/// 0.48·fs), so the digital's above-floor frequencies can miss the analog's transition
/// entirely; the analog's step is therefore taken where the analog is above the floor, the
/// digital's where the digital is (the other designs' C9 uses the digital's frequencies for
/// both).
fn jumps(shape: Shape, from: f64, to: f64, g: &Grid) -> Jumps {
    let fs = g.fs;
    let path = glide(from, to, fs);
    let mut out = Jumps::default();
    let (mut d0, mut a0) = (g.digital(shape, path[0]), g.analog(shape, path[0]));
    for pair in path.windows(2) {
        let (d1, a1) = (g.digital(shape, pair[1]), g.analog(shape, pair[1]));
        let (l, la) = (linear_step(&d0, &d1), linear_step(&a0, &a1));
        let w = warp(pair[0].max(pair[1]), fs);
        let bound = (2.0 * la * w).max(EPS_LIN);
        let unscaled = (2.0 * la).max(EPS_LIN);
        if l > unscaled {
            let mut last = d0.clone();
            let mut most = 0.0f64;
            for j in 1..=SUB {
                let t = j as f64 / SUB as f64;
                let f = (pair[0].log2() + (pair[1].log2() - pair[0].log2()) * t).exp2();
                let cur = g.digital(shape, if j == SUB { pair[1] } else { f });
                most = most.max(linear_step(&last, &cur));
                last = cur;
            }
            out.jumps += usize::from(l > bound && most > bound);
            out.unscaled_jumps += usize::from(most > unscaled);
            if most / bound > out.worst {
                (out.worst, out.worst_at) = (most / bound, pair[1]);
            }
        }
        out.chunks += 1;
        (d0, a0) = (d1, a1);
    }
    out
}

/// The 10 Hz → 30 kHz → 10 Hz glide at `fs`, both cuts: zero jumps under the scaled bound.
/// `unscaled` is how many chunks the unscaled bound counts on the way up and down (all within
/// f0 > 0.48·fs, the warp's steep end).
fn glide_group(fs: f64) -> Vec<(Shape, Jumps, Jumps)> {
    let g = Grid::new(fs);
    [Shape::LowCut, Shape::HighCut]
        .into_iter()
        .map(|shape| {
            let (up, down) = (
                jumps(shape, 10.0, 30_000.0, &g),
                jumps(shape, 30_000.0, 10.0, &g),
            );
            for j in [&up, &down] {
                assert!(j.chunks > 500, "{shape:?} @ {fs}: {j:?}");
                assert_eq!(j.jumps, 0, "{shape:?} @ {fs}: {j:?}");
            }
            (shape, up, down)
        })
        .collect()
}

#[test]
fn c9_glide_44k1() {
    let r = glide_group(44_100.0);
    println!("{r:?}");
}

#[test]
fn c9_glide_48k() {
    let r = glide_group(48_000.0);
    println!("{r:?}");
}

#[test]
fn c9_glide_96k() {
    let r = glide_group(96_000.0);
    println!("{r:?}");
}
