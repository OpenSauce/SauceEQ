//! A dynamic band's timing (#46): the attack table through the detector, the Q factor, the
//! two-pole release, the snap, the timing frequency per shape, and the Auto threshold.
//!
//! The harness is the setup the targets come from: one channel, a sine at the band's
//! frequency with continuous phase, −50 → −28 dBFS (peak) on a chunk boundary after 0.5 s,
//! R −12, manual threshold −42 dBFS, Depth 1. tX is the time from the step to the first
//! crossing, interpolated between chunk ends. Every expected number is a literal from the
//! issue's / spec's tables.

use sauceeq_dsp::band::{Dynamics, Shape};
use sauceeq_dsp::dynamics::time::{
    StepTrace, attack_t90_ms, first_crossing_ms, release_t50_t90_ms, smoother_times, step_run,
    t90_ms,
};
use sauceeq_dsp::dynamics::{GainSmoother, SmootherTimes};
use sauceeq_dsp::process::CHUNK;

const FREQS: [f64; 6] = [30.0, 100.0, 300.0, 1_000.0, 3_000.0, 20_000.0];
const SETTINGS: [f64; 5] = [0.0, 25.0, 50.0, 75.0, 100.0];
/// Target attack t90 in ms (Bell Q 1); NaN: not pinned.
const ATTACK_T90_MS: [[f64; 6]; 5] = [
    [21.5, 7.1, 2.8, 2.8, 2.6, 0.7],
    [21.8, f64::NAN, 3.0, 2.8, 2.7, 0.8],
    [26.6, 18.2, 12.5, 7.9, 6.3, 3.2],
    [96.6, f64::NAN, 46.7, 30.0, 21.9, 13.5],
    [267.9, 228.8, 142.8, 89.8, 63.3, 41.2],
];
const LOW: f64 = -50.0;
const HIGH: f64 = -28.0;

/// A dynamic band and the rate it runs at.
#[derive(Clone, Copy)]
struct Band {
    fs: f64,
    shape: Shape,
    freq: f64,
    q: f64,
    d: Dynamics,
}

impl Band {
    fn bell(freq: f64, q: f64, attack: f64, release: f64) -> Band {
        Band {
            fs: 48_000.0,
            shape: Shape::Bell,
            freq,
            q,
            d: Dynamics {
                range_db: -12.0,
                threshold_db: -42.0,
                auto: false,
                attack_pct: attack,
                release_pct: release,
                free: None,
            },
        }
    }

    fn times(&self) -> SmootherTimes {
        smoother_times(&self.d, self.shape, self.freq, self.q)
    }

    fn chunks(&self, secs: f64) -> usize {
        (secs * self.fs / CHUNK as f64).ceil() as usize
    }
}

/// What a run records at every chunk end (the library's step harness).
type Trace = StepTrace;

/// Runs `segments` of `(sine peak dBFS, chunks)` through the band's detector, Auto estimator,
/// law and smoother, chunk by chunk (`times` overrides the band's times when given): the
/// library's [`step_run`], which the editor's t90 reads too.
fn run(band: &Band, segments: &[(f64, usize)], times: Option<SmootherTimes>) -> Trace {
    let at = (band.shape, band.freq, band.q);
    step_run(&band.d, at, band.fs, segments, times).expect("a dynamic shape")
}

/// Time in ms from the step at chunk `step` to the first chunk end where `g` crosses `level`
/// (`down`: g <= level, else g >= level), interpolated between chunk ends; `None` if it never
/// does: the library's [`first_crossing_ms`].
fn cross(g: &[f64], step: usize, fs: f64, level: f64, down: bool) -> Option<f64> {
    first_crossing_ms(g, step, fs, level, down)
}

/// Attack t90 (ms) of `band`: −50 → −28 after 0.5 s, held `hold_s`.
fn attack_t90(band: &Band, times: Option<SmootherTimes>, hold_s: f64) -> f64 {
    let settle = band.chunks(0.5);
    let trace = run(band, &[(LOW, settle), (HIGH, band.chunks(hold_s))], times);
    cross(&trace.g, settle, band.fs, -10.8, true).unwrap_or(f64::INFINITY)
}

/// Release t50 / t90 (ms) of `band`: the attack settled at −28 for 0.5 s, then −50.
fn release_t50_t90(band: &Band) -> (f64, f64) {
    let settle = band.chunks(0.5);
    let segments = [(LOW, settle), (HIGH, settle), (LOW, band.chunks(2.5))];
    let trace = run(band, &segments, None);
    assert_eq!(trace.g[2 * settle - 1], -12.0, "attack settled");
    let at = |v| cross(&trace.g, 2 * settle, band.fs, v, false).expect("released");
    (at(-6.0), at(-1.2))
}

fn within(actual: f64, expected: f64, tol: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= tol,
        "{what}: {actual:.3} vs {expected:.3} (± {tol:.3})"
    );
}

// ---- 1, 2: the attack table and the Q factor ------------------------------------------------

#[test]
fn attack_t90_matches_the_table_through_the_detector() {
    let mut failures = Vec::new();
    for (i, &a) in SETTINGS.iter().enumerate() {
        let mut row = format!("attack {a:>3} %:");
        for (j, &f) in FREQS.iter().enumerate() {
            let target = ATTACK_T90_MS[i][j];
            let band = Band::bell(f, 1.0, a, 50.0);
            let t90 = attack_t90(&band, None, 1.0);
            let shared = attack_t90_ms(&band.d, band.shape, f, 1.0).expect("a Bell");
            assert_eq!(
                shared.to_bits(),
                t90.to_bits(),
                "the editor's t90 is this one"
            );
            row += &format!(" {f:>5} Hz {t90:7.2} ({target:5.1})");
            let tol = (0.1 * target).max(0.4);
            if !target.is_nan() && (t90 - target).abs() > tol {
                failures.push(format!("{a} % {f} Hz: {t90:.2} vs {target} ± {tol:.2}"));
            }
        }
        println!("{row}");
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn higher_q_is_faster_at_full_attack() {
    let t90 = attack_t90(&Band::bell(1_000.0, 4.0, 100.0, 50.0), None, 1.0);
    within(t90, 68.7, 6.87, "Q 4, 1 kHz, 100 %");
    // Printed beside the reference's Q table (approach §1.5), not asserted.
    for (f, reference) in [
        (1_000.0, "Q 0.5 5.7 / 12.0 / 113.9, Q 4 1.8 / 5.6 / 68.7"),
        (100.0, "Q 0.5 7.1 / 18.6 / 267.1, Q 4 17.3 / 26.6 / 176.8"),
    ] {
        let mut row = format!("{f:>5} Hz:");
        for q in [0.5, 4.0] {
            row += &format!(" Q {q}");
            for a in [0.0, 50.0, 100.0] {
                row += &format!(" {:.1}", attack_t90(&Band::bell(f, q, a, 50.0), None, 1.0));
            }
        }
        println!("{row}   reference: {reference}");
    }
}

// ---- 3, 4: the release ----------------------------------------------------------------------

#[test]
fn release_is_two_stage_with_the_pinned_times() {
    for (r, t50, t90) in [
        (0.0, 86.0, 266.0),
        (50.0, 228.0, 619.0),
        (100.0, 625.0, 1633.0),
    ] {
        let band = Band::bell(20_000.0, 1.0, 50.0, r);
        let (m50, m90) = release_t50_t90(&band);
        let shared = release_t50_t90_ms(&band.d, band.shape, band.freq, band.q).expect("a Bell");
        assert_eq!(shared, (m50, m90), "the editor's release is this one");
        println!("release {r:>3} %: t50 {m50:.2} ({t50}), t90 {m90:.2} ({t90})");
        within(m50, t50, 2.0, &format!("release {r} % t50"));
        within(m90, t90, 2.0, &format!("release {r} % t90"));
    }
}

/// The editor's tooltip reads t90 of a 1 kHz Bell, Q 1: attack 0 / 50 / 100 % 2.8 / 7.9 / 89.8
/// ms, 50 % at 100 Hz 18.2 ms (the attack table's targets), release 0 / 50 / 100 % 266 / 619 /
/// 1633 ms; none for a shape that cannot be dynamic.
#[test]
fn the_editor_t90_is_the_pinned_step() {
    for (a, f, attack) in [
        (0.0, 1_000.0, 2.8),
        (50.0, 1_000.0, 7.9),
        (100.0, 1_000.0, 89.8),
        (50.0, 100.0, 18.2),
    ] {
        let d = Band::bell(f, 1.0, a, 50.0).d;
        let t = attack_of(&d, f);
        println!("attack {a} % {f} Hz: t90 {t:.3}");
        within(
            t,
            attack,
            (0.1 * attack).max(0.4),
            &format!("attack {a} % {f} Hz"),
        );
    }
    for (r, release) in [(0.0, 266.0), (50.0, 619.0), (100.0, 1633.0)] {
        let d = Band::bell(20_000.0, 1.0, 50.0, r).d;
        let t = release_of(&d, 20_000.0);
        let at_1k = release_of(&d, 1_000.0);
        println!("release {r} %: t90 {t:.3} at 20 kHz, {at_1k:.3} at 1 kHz");
        within(t, release, 2.0, &format!("release {r} %"));
        if r == 50.0 {
            // The editor's figure at 1 kHz, 50 %.
            within(at_1k, 622.0, 2.0, "release 50 % at 1 kHz");
        }
    }
    let d = Band::bell(1_000.0, 1.0, 50.0, 50.0).d;
    assert_eq!(t90_ms(&d, Shape::LowCut, 1_000.0, 1.0), None);
}

/// The editor's attack t90 of a Bell at `f`, Q 1, with `d`.
fn attack_of(d: &Dynamics, f: f64) -> f64 {
    let (attack, _) = t90_ms(d, Shape::Bell, f, 1.0).expect("a Bell");
    attack.expect("the attack reaches 90 %")
}

/// The editor's release t90 of a Bell at `f`, Q 1, with `d`.
fn release_of(d: &Dynamics, f: f64) -> f64 {
    let (_, release) = t90_ms(d, Shape::Bell, f, 1.0).expect("a Bell");
    release.expect("the release reaches 90 %")
}

#[test]
fn a_free_detector_hears_the_step_between_its_corners() {
    // The step plays at the corners' geometric middle, where the detector listens.
    let free = |low: f64, high: f64| Dynamics {
        free: Some((low, high)),
        ..Band::bell(1_000.0, 1.0, 50.0, 50.0).d
    };
    // 100 – 10 k: the middle is the band's own 1 kHz (7.76 / 638 ms measured at review).
    let d = free(100.0, 10_000.0);
    let (a, r) = (attack_of(&d, 1_000.0), release_of(&d, 1_000.0));
    println!("free 100 - 10k: attack {a:.3}, release {r:.3}");
    within(a, 7.76, 0.1, "free 100 - 10k attack");
    within(r, 638.0, 2.0, "free 100 - 10k release");
    // 2 k – 20 k: the band's 1 kHz lies below the corners; the step plays at 6.32 kHz.
    let d = free(2_000.0, 20_000.0);
    let (a, r) = (attack_of(&d, 1_000.0), release_of(&d, 1_000.0));
    println!("free 2k - 20k: attack {a:.3}, release {r:.3}");
    // Measured at this change (it read `inf` before: the 1 kHz step never got through).
    within(a, 4.84, 0.1, "free 2k - 20k attack");
    within(r, 619.0, 2.0, "free 2k - 20k release");
    // Crossed corners pass too little for 90 % of the move: no time at all.
    for (low, high) in [(5_000.0, 2_000.0), (2_400.0, 900.0)] {
        let t = t90_ms(&free(low, high), Shape::Bell, 1_000.0, 1.0);
        println!("crossed {low} / {high}: {t:?}");
        assert_eq!(t, Some((None, None)), "crossed {low} / {high}");
    }
}

#[test]
fn release_times_ignore_frequency_q_shape_and_free() {
    for r in [0.0, 30.0, 50.0, 90.0, 100.0] {
        let d = Dynamics {
            release_pct: r,
            ..Band::bell(1_000.0, 1.0, 50.0, r).d
        };
        let base = smoother_times(&d, Shape::Bell, 1_000.0, 1.0);
        for shape in [
            Shape::Bell,
            Shape::LowShelf,
            Shape::HighShelf,
            Shape::TiltShelf,
            Shape::FlatTilt,
        ] {
            for f in [30.0, 100.0, 1_000.0, 20_000.0] {
                for q in [0.5, 1.0, 8.0] {
                    for free in [None, Some((100.0, 10_000.0))] {
                        let t = smoother_times(&Dynamics { free, ..d }, shape, f, q);
                        assert_eq!(t.release_slow_s.to_bits(), base.release_slow_s.to_bits());
                        assert_eq!(t.release_fast_s.to_bits(), base.release_fast_s.to_bits());
                    }
                }
            }
        }
    }
}

// ---- 5, 6, 7: snap, re-attack, rate -----------------------------------------------------------

#[test]
fn a_released_band_lands_on_exactly_zero_and_a_near_target_lands_on_it() {
    let band = Band::bell(1_000.0, 1.0, 50.0, 50.0);
    let settle = band.chunks(0.5);
    let segments = [(LOW, settle), (HIGH, settle), (LOW, band.chunks(3.0))];
    let trace = run(&band, &segments, None);
    assert_eq!(trace.g.last().copied(), Some(0.0));

    let times = band.times();
    let mut s = GainSmoother::new();
    s.step(-6.9995, SmootherTimes::INSTANT, 1e-3);
    assert_eq!(s.step(-7.0, times, CHUNK as f64 / band.fs), -7.0);
}

#[test]
fn a_re_attack_resets_the_release_inner_stage() {
    // Settled re-attack (the spec's case) through the detector.
    let band = Band::bell(1_000.0, 1.0, 50.0, 50.0);
    let settle = band.chunks(0.5);
    let half = band.chunks(0.228);
    let segments = [
        (LOW, settle),
        (HIGH, settle),
        (LOW, half),
        (HIGH, settle),
        (LOW, band.chunks(1.5)),
    ];
    let trace = run(&band, &segments, None);
    let once = run(&band, &[segments[0], segments[1], segments[4]], None);
    let second = 3 * settle + half;
    for v in [-6.0, -1.2] {
        let a = cross(&once.g, 2 * settle, band.fs, v, false).expect("first release");
        let b = cross(&trace.g, second, band.fs, v, false).expect("second release");
        within(b, a, 0.5, &format!("second release to {v}"));
    }

    // A re-attack that has not settled: the release from there is the same two-pole response,
    // scaled to where it starts (the system is linear with target 0).
    let times = band.times();
    let dt = CHUNK as f64 / band.fs;
    let release = |s: &mut GainSmoother| {
        let g0 = s.gain_db();
        let mut g = vec![g0];
        for _ in 0..band.chunks(2.0) {
            g.push(s.step(0.0, times, dt));
        }
        (
            cross(&g, 1, band.fs, 0.5 * g0, false),
            cross(&g, 1, band.fs, 0.1 * g0, false),
        )
    };
    let mut fresh = GainSmoother::new();
    fresh.step(-12.0, SmootherTimes::INSTANT, dt);
    let reference = release(&mut fresh);
    let mut s = GainSmoother::new();
    s.step(-12.0, SmootherTimes::INSTANT, dt);
    for _ in 0..band.chunks(0.2) {
        s.step(0.0, times, dt);
    }
    for _ in 0..band.chunks(0.003) {
        s.step(-12.0, times, dt);
    }
    assert!(s.gain_db() > -11.0, "not settled: {}", s.gain_db());
    let (a50, a90) = reference;
    let (b50, b90) = release(&mut s);
    within(
        b50.expect("t50"),
        a50.expect("t50"),
        0.5,
        "unsettled re-attack t50",
    );
    within(
        b90.expect("t90"),
        a90.expect("t90"),
        0.5,
        "unsettled re-attack t90",
    );
}

#[test]
fn times_do_not_depend_on_the_sample_rate() {
    let times = Band::bell(1_000.0, 1.0, 50.0, 50.0).times();
    let mut results = Vec::new();
    for fs in [44_100.0, 48_000.0, 96_000.0] {
        let dt = CHUNK as f64 / fs;
        let mut s = GainSmoother::new();
        s.step(-12.0, SmootherTimes::INSTANT, dt);
        let mut g = vec![-12.0];
        for _ in 0..(2.0 / dt) as usize {
            g.push(s.step(0.0, times, dt));
        }
        let t50 = cross(&g, 1, fs, -6.0, false).expect("t50");
        let t90 = cross(&g, 1, fs, -1.2, false).expect("t90");
        results.push((t50, t90));
    }
    for &(t50, t90) in &results[1..] {
        within(t50, results[0].0, 0.5, "pure release t50");
        within(t90, results[0].1, 0.5, "pure release t90");
    }
    for fs in [44_100.0, 96_000.0] {
        let band = Band {
            fs,
            ..Band::bell(1_000.0, 1.0, 50.0, 50.0)
        };
        let t90 = attack_t90(&band, None, 0.5);
        println!("attack 50 %, 1 kHz at {fs} Hz: t90 {t90:.2}");
        within(t90, 7.9, 0.79, &format!("attack t90 at {fs} Hz"));
    }
}

// ---- 8: the timing frequency per shape ---------------------------------------------------------

#[test]
fn each_shape_reads_its_timing_frequency() {
    for a in [0.0, 40.0, 50.0, 80.0, 100.0] {
        let d = Band::bell(1_000.0, 1.0, a, 50.0).d;
        let attack =
            |shape, f, q, free| smoother_times(&Dynamics { free, ..d }, shape, f, q).attack_s;
        let bell_1k = attack(Shape::Bell, 1_000.0, 1.0, None);
        assert_eq!(attack(Shape::LowShelf, 100.0, 1.0, None), bell_1k);
        assert_eq!(attack(Shape::LowShelf, 5_000.0, 4.0, None), bell_1k);
        assert_eq!(
            attack(Shape::HighShelf, 300.0, 4.0, None),
            attack(Shape::Bell, 300.0, 1.0, None)
        );
        for (f, q) in [(200.0, 0.5), (2_500.0, 4.0)] {
            let bell = attack(Shape::Bell, f, q, None);
            assert_eq!(attack(Shape::TiltShelf, f, q, None), bell);
            assert_eq!(attack(Shape::FlatTilt, f, q, None), bell);
        }
        assert_eq!(
            attack(Shape::Bell, 1_000.0, 4.0, Some((100.0, 10_000.0))),
            bell_1k
        );
        assert_eq!(
            attack(Shape::Bell, 1_000.0, 4.0, Some((10_000.0, 100.0))),
            bell_1k
        );
    }
}

// ---- 9 – 12: the Auto threshold ----------------------------------------------------------------

fn auto_band(range_db: f64) -> Band {
    let mut band = Band::bell(1_000.0, 1.0, 50.0, 50.0);
    band.d.auto = true;
    band.d.range_db = range_db;
    band
}

#[test]
fn auto_rises_within_the_chunk() {
    let band = auto_band(24.0);
    let s = band.chunks(1.0);
    let trace = run(&band, &[(-40.0, s), (-20.0, s)], None);
    let mut checked = 0;
    for k in s..trace.g.len() {
        if trace.level[k] > trace.level[k - 1] + 0.01 {
            within(
                trace.threshold[k],
                trace.level[k] - 24.15,
                1e-9,
                "rising chunk",
            );
            checked += 1;
        }
    }
    assert!(checked >= 2, "{checked} rising chunks");

    let burst = band.chunks(0.001);
    let trace = run(&band, &[(-40.0, s), (-20.0, burst), (-40.0, s)], None);
    let peak = trace.threshold[s..]
        .iter()
        .copied()
        .fold(f64::MIN, f64::max);
    println!("1 ms burst: T peaks at {peak:.3} (steady -44.15)");
    assert!(peak >= -44.15 - 0.8, "burst lifts T to {peak}");
}

#[test]
fn auto_falls_on_power_with_its_time_constant() {
    let band = auto_band(24.0);
    let drop = band.chunks(5.0);
    let trace = run(&band, &[(-20.0, drop), (-40.0, band.chunks(12.0))], None);
    for (secs, t) in [
        (2.0, -47.77),
        (4.0, -51.3),
        (6.0, -54.71),
        (8.0, -57.78),
        (10.0, -60.29),
        (12.0, -62.07),
    ] {
        let k = drop + band.chunks(secs) - 1;
        println!("Auto descent at {secs} s: {:.3} ({t})", trace.threshold[k]);
        within(trace.threshold[k], t, 0.1, &format!("T at {secs} s"));
    }
}

#[test]
fn auto_stops_at_its_floor() {
    let band = auto_band(12.0);
    let trace = run(&band, &[(-60.0, band.chunks(1.0))], None);
    let last = trace.threshold.last().copied().unwrap_or(f64::NAN);
    within(last, -52.0, 1e-9, "quiet tone at R 12");

    let loud = band.chunks(1.0);
    let trace = run(&band, &[(-20.0, loud), (-300.0, band.chunks(12.0))], None);
    assert!(trace.threshold.iter().all(|&t| t >= -52.0));
    assert_eq!(trace.threshold.last().copied(), Some(-52.0));
}

#[test]
fn auto_ignores_attack_release_and_threshold() {
    let segments = |b: &Band| {
        [
            (-40.0, b.chunks(0.5)),
            (-20.0, b.chunks(0.3)),
            (-40.0, b.chunks(1.5)),
        ]
    };
    for auto in [true, false] {
        let mut base = auto_band(-12.0);
        base.d.auto = auto;
        let reference = run(&base, &segments(&base), None).g;
        let mut differs = false;
        let mut variants = Vec::new();
        for a in SETTINGS {
            for r in SETTINGS {
                variants.push((a, r, base.d.threshold_db));
            }
        }
        variants.push((50.0, 50.0, -80.0));
        variants.push((50.0, 50.0, 0.0));
        for (a, r, threshold_db) in variants {
            let mut band = base;
            band.d.attack_pct = a;
            band.d.release_pct = r;
            band.d.threshold_db = threshold_db;
            let g = run(&band, &segments(&band), None).g;
            if auto {
                assert!(
                    g == reference,
                    "Auto: attack {a}, release {r}, threshold {threshold_db}"
                );
            } else {
                differs |= g != reference;
            }
        }
        assert!(
            auto || differs,
            "with Auto off the settings change the move"
        );
    }
}

// ---- 13: robustness ----------------------------------------------------------------------------

#[test]
fn non_finite_inputs_give_finite_output() {
    let bad = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -1.0];
    let good = SmootherTimes {
        attack_s: 0.01,
        release_slow_s: 0.2,
        release_fast_s: 0.05,
    };
    for &x in &bad {
        let times = [
            good,
            SmootherTimes {
                attack_s: x,
                ..good
            },
            SmootherTimes {
                release_slow_s: x,
                ..good
            },
            SmootherTimes {
                release_fast_s: x,
                ..good
            },
        ];
        for t in times {
            for dt in [1e-3, x] {
                let mut s = GainSmoother::new();
                for target in [-6.0, x, 6.0, x, 0.0] {
                    assert!(s.step(target, t, dt).is_finite(), "{target} {t:?} {dt}");
                }
            }
        }
        let d = Dynamics {
            attack_pct: x,
            release_pct: x,
            free: Some((x, x)),
            auto: false,
            ..Dynamics::DEFAULT
        };
        for shape in [Shape::Bell, Shape::LowShelf, Shape::HighShelf] {
            for free in [None, d.free] {
                let t = smoother_times(&Dynamics { free, ..d }, shape, x, x);
                assert!(t.attack_s.is_finite() && t.attack_s > 0.0, "{t:?}");
                assert!(t.release_slow_s.is_finite() && t.release_fast_s.is_finite());
            }
        }
    }
}
