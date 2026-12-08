//! A dynamic band's detector and gain law (#44): the knee, the move, Depth, the detector's
//! filters, the channel link and the peak hold, the units, the settings' clamp.
//!
//! Every expected number is a literal from the issue's acceptance list (the law and the
//! detector designs) or a number this file measured and pinned (the low-shelf ripple).

use sauceeq_dsp::band::{Dynamics, Shape};
use sauceeq_dsp::dynamics::detector::{Detector, DetectorFilter, LEVEL_FLOOR_DB};
use sauceeq_dsp::dynamics::law::{gain_db, knee_db, move_db};
use sauceeq_dsp::dynamics::{
    CORNER_MAX_HZ, CORNER_MIN_HZ, GainSmoother, SmootherTimes, knee_widening_q, supports,
};
use sauceeq_dsp::process::CHUNK;
use sauceeq_dsp::units::{format, parse};
use std::f64::consts::PI;

fn close(actual: f64, expected: f64, tol: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= tol,
        "{what}: {actual:.6} vs {expected:.6} (tol {tol})"
    );
}

/// The knee of a Bell (widened by Q) at range `r`.
fn bell_knee(r: f64, q: f64) -> f64 {
    knee_db(r, knee_widening_q(Shape::Bell, q, false))
}

// ---- the knee -------------------------------------------------------------------------------

#[test]
fn knee_at_q1_follows_the_range_with_a_floor() {
    for (r, k) in [
        (1.0, 4.1000),
        (3.0, 4.1000),
        (6.0, 5.2740),
        (12.0, 10.2960),
        (24.0, 30.3840),
        (30.0, 45.4500),
    ] {
        close(bell_knee(r, 1.0), k, 5e-5, &format!("K at R {r}"));
        close(bell_knee(-r, 1.0), k, 5e-5, &format!("K at R -{r}"));
    }
}

#[test]
fn knee_widens_at_low_q_for_bells_and_tilts() {
    close(bell_knee(12.0, 0.5), 15.3904, 5e-5, "K at R 12, Q 0.5");
    close(bell_knee(12.0, 4.0), 9.4396, 5e-5, "K at R 12, Q 4");
    // Below Q 0.5 the widening holds its Q 0.5 value.
    close(bell_knee(12.0, 0.3), 15.3904, 5e-5, "K at R 12, Q 0.3");
    for shape in [Shape::TiltShelf, Shape::FlatTilt] {
        close(
            knee_db(12.0, knee_widening_q(shape, 0.5, false)),
            15.3904,
            5e-5,
            "tilt K at R 12, Q 0.5",
        );
    }
}

#[test]
fn shelf_and_free_knees_ignore_q() {
    for q in [0.3, 0.5, 1.0, 4.0, 10.0] {
        for shape in [Shape::LowShelf, Shape::HighShelf] {
            close(
                knee_db(12.0, knee_widening_q(shape, q, false)),
                10.2960,
                5e-5,
                &format!("{shape:?} K at R 12, Q {q}"),
            );
        }
        close(
            knee_db(12.0, knee_widening_q(Shape::Bell, q, true)),
            10.2960,
            5e-5,
            &format!("Free Bell K at R 12, Q {q}"),
        );
    }
}

// ---- the move -------------------------------------------------------------------------------

#[test]
fn move_at_r12_q1_follows_the_level_one_to_one_then_stops() {
    let k = bell_knee(12.0, 1.0);
    for (over, m) in [
        (-6.0, 0.0),
        (-3.0, 0.2241),
        (0.0, 1.2870),
        (3.0, 3.2241),
        (6.0, 6.0),
        (12.0, 12.0),
        (15.0, 12.0),
    ] {
        close(
            move_db(over, 12.0, k),
            m,
            5e-5,
            &format!("m at over {over}"),
        );
        // Through the full law at threshold −40: boost positive, cut negative.
        close(
            gain_db(-40.0 + over, -40.0, 12.0, 1.0, Some(1.0)),
            m,
            5e-5,
            "boost",
        );
        close(
            gain_db(-40.0 + over, -40.0, -12.0, 1.0, Some(1.0)),
            -m,
            5e-5,
            "cut",
        );
    }
}

#[test]
fn small_range_knee_runs_into_the_stop() {
    let k = bell_knee(1.0, 1.0);
    close(move_db(0.0, 1.0, k), 0.5125, 5e-5, "R 1, over 0");
    close(move_db(1.0, 1.0, k), 1.0, 5e-5, "R 1, over 1");
    close(move_db(3.0, 1.0, k), 1.0, 5e-5, "R 1, over 3");
}

#[test]
fn the_top_is_hard() {
    assert_eq!(gain_db(-30.0 + 24.0, -30.0, 24.0, 1.0, Some(1.0)), 24.0);
    assert_eq!(gain_db(-30.0 + 24.0, -30.0, -24.0, 1.0, Some(1.0)), -24.0);
    assert_eq!(gain_db(0.0, -80.0, 24.0, 1.0, Some(1.0)), 24.0);
}

#[test]
fn depth_scales_the_finished_move_and_the_knee_follows_the_range() {
    close(
        gain_db(6.0, 0.0, 12.0, 0.5, Some(1.0)),
        3.0,
        5e-5,
        "Depth 50 %, R 12, +6",
    );
    close(
        gain_db(0.0, 0.0, 6.0, 2.0, Some(1.0)),
        1.3185,
        5e-5,
        "Depth 200 %, R 6, 0",
    );
}

#[test]
fn zero_range_or_zero_depth_is_exactly_no_move() {
    for over in [-50.0, -3.0, 0.0, 3.0, 50.0] {
        let g = gain_db(-30.0 + over, -30.0, 0.0, 1.0, Some(1.0));
        assert_eq!(g.to_bits(), 0.0f64.to_bits(), "R 0 at over {over}");
        let g = gain_db(-30.0 + over, -30.0, -12.0, 0.0, Some(1.0));
        assert_eq!(g.to_bits(), 0.0f64.to_bits(), "Depth 0 at over {over}");
    }
}

// ---- the detector's filters -----------------------------------------------------------------

#[test]
fn detector_designs_at_1k_48k() {
    let fs = 48_000.0;
    let bp = |q| DetectorFilter::for_band(Shape::Bell, 1000.0, q, None).unwrap();
    for (f, db) in [(2000.0, -5.1620), (4000.0, -11.9790), (8000.0, -18.8426)] {
        close(
            bp(1.0).magnitude_db(fs, f),
            db,
            1e-3,
            &format!("BP Q1 at {f}"),
        );
    }
    close(
        bp(4.0).magnitude_db(fs, 2000.0),
        -15.7425,
        1e-3,
        "BP Q4 at 2k",
    );
    close(bp(1.0).magnitude_db(fs, 1000.0), 0.0, 1e-9, "BP at f0");
    let lp = DetectorFilter::for_band(Shape::LowShelf, 1000.0, 1.0, None).unwrap();
    for (f, db) in [(1000.0, -3.0103), (2000.0, -12.3749), (4000.0, -24.4764)] {
        close(lp.magnitude_db(fs, f), db, 1e-3, &format!("LP at {f}"));
    }
    // The tilts hear the Bell's band-pass at their pivot.
    for shape in [Shape::TiltShelf, Shape::FlatTilt] {
        let t = DetectorFilter::for_band(shape, 1000.0, 1.0, None).unwrap();
        close(t.magnitude_db(fs, 2000.0), -5.1620, 1e-3, "tilt BP at 2k");
    }
    // The High Shelf hears a high-pass, mirror of the low-pass.
    let hp = DetectorFilter::for_band(Shape::HighShelf, 1000.0, 1.0, None).unwrap();
    close(hp.magnitude_db(fs, 1000.0), -3.0103, 1e-3, "HP at f0");
    assert!(hp.magnitude_db(fs, 250.0) < -20.0);
}

#[test]
fn band_pass_q_is_held_to_its_range() {
    let held = |q| match DetectorFilter::for_band(Shape::Bell, 1000.0, q, None) {
        Some(DetectorFilter::BandPass { q, .. }) => q,
        other => panic!("{other:?}"),
    };
    assert_eq!(held(0.025), 0.3);
    assert_eq!(held(40.0), 10.0);
    assert_eq!(held(2.0), 2.0);
}

#[test]
fn free_corners_are_2_5_db_down_and_12_db_per_octave_beyond() {
    let fs = 48_000.0;
    let free = DetectorFilter::for_band(Shape::Bell, 1000.0, 1.0, Some((100.0, 10_000.0))).unwrap();
    close(free.magnitude_db(fs, 100.0), -2.50, 0.05, "low corner");
    close(free.magnitude_db(fs, 10_000.0), -2.50, 0.05, "high corner");
    let low_oct = free.magnitude_db(fs, 6.25) - free.magnitude_db(fs, 3.125);
    close(low_oct, 12.0, 0.1, "low side dB/oct");
    let fs = 192_000.0;
    let free = DetectorFilter::for_band(Shape::Bell, 1000.0, 1.0, Some((10.0, 250.0))).unwrap();
    let high_oct = free.magnitude_db(fs, 2000.0) - free.magnitude_db(fs, 4000.0);
    close(high_oct, 12.0, 0.1, "high side dB/oct");
    // Every dynamic shape takes the Free detector; the corners are clamped to 10 Hz … 20 kHz.
    for shape in [Shape::LowShelf, Shape::HighShelf, Shape::TiltShelf] {
        assert!(matches!(
            DetectorFilter::for_band(shape, 1000.0, 1.0, Some((1.0, 50_000.0))),
            Some(DetectorFilter::Free { low_hz, high_hz })
                if low_hz == CORNER_MIN_HZ && high_hz == CORNER_MAX_HZ
        ));
    }
}

#[test]
fn shapes_without_gain_have_no_detector() {
    for shape in Shape::ALL {
        assert_eq!(
            DetectorFilter::for_band(shape, 1000.0, 1.0, None).is_some(),
            supports(shape),
            "{shape:?}"
        );
    }
}

// ---- the level: link and hold ---------------------------------------------------------------

/// Runs `secs` of `signal(n) -> (left, right)` through `det` in host blocks of 61 samples (so
/// blocks end inside chunks), reading the level at every chunk boundary after `skip_secs`.
fn run_levels(
    det: &mut Detector,
    fs: f64,
    secs: f64,
    skip_secs: f64,
    mut signal: impl FnMut(usize) -> (f32, f32),
) -> Vec<f64> {
    let total = (secs * fs) as usize;
    let skip = (skip_secs * fs) as usize;
    let mut levels = Vec::new();
    let mut left = vec![0.0f32; total];
    let mut right = vec![0.0f32; total];
    for (n, (l, r)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
        (*l, *r) = signal(n);
    }
    let channels = [left.as_slice(), right.as_slice()];
    let mut start = 0;
    while start < total {
        let end = (start + 61).min(total);
        let mut pos = start;
        while pos < end {
            let next_chunk = (pos / CHUNK + 1) * CHUNK;
            let stop = next_chunk.min(end);
            det.process(&channels, pos..stop);
            pos = stop;
            if pos % CHUNK == 0 && pos >= skip {
                levels.push(det.level_db());
            }
        }
        start = end;
    }
    levels
}

fn sine(f: f64, fs: f64, amp: f64) -> impl Fn(usize) -> f32 {
    move |n| (amp * (2.0 * PI * f * n as f64 / fs).sin()) as f32
}

fn spread(levels: &[f64]) -> (f64, f64) {
    let max = levels.iter().copied().fold(f64::MIN, f64::max);
    let min = levels.iter().copied().fold(f64::MAX, f64::min);
    (min, max)
}

#[test]
fn steady_sines_read_their_peak_with_little_ripple() {
    let amp = 0.5;
    let configs = [
        (Shape::Bell, 1000.0, 1.0, None),
        (Shape::Bell, 100.0, 4.0, None),
        (Shape::Bell, 30.0, 1.0, None),
        (Shape::Bell, 5000.0, 0.3, None),
        (Shape::TiltShelf, 300.0, 2.0, None),
        (Shape::LowShelf, 1000.0, 1.0, None),
        (Shape::HighShelf, 2000.0, 1.0, None),
        (Shape::HighShelf, 15_000.0, 1.0, None),
        (Shape::Bell, 1000.0, 1.0, Some((200.0, 5000.0))),
        (Shape::Bell, 1000.0, 1.0, Some((10.0, 20_000.0))),
    ];
    let mut worst_bias = 0.0f64;
    let mut worst_ripple = 0.0f64;
    let mut fails: Vec<String> = Vec::new();
    for fs in [44_100.0, 48_000.0, 96_000.0] {
        for &(shape, f0, q, free) in &configs {
            let filter = DetectorFilter::for_band(shape, f0, q, free).unwrap();
            let f_low = filter.low_side_hz();
            let steps = 60;
            for i in 0..=steps {
                // f_low … 20 kHz, log-spaced, both ends included.
                let f = f_low * (20_000.0 / f_low).powf(i as f64 / steps as f64);
                let mut det = Detector::new();
                det.configure(filter, fs);
                let tone = sine(f, fs, amp);
                let levels = run_levels(&mut det, fs, 0.9, 0.5, |n| {
                    let x = tone(n);
                    (x, 0.5 * x)
                });
                let peak = 20.0 * (amp as f32 as f64).log10() + filter.magnitude_db(fs, f);
                let (min, max) = spread(&levels);
                let bias = (min - peak).abs().max((max - peak).abs());
                let what = format!("{shape:?} {f0} Q{q} {free:?} at {fs}, tone {f:.1} Hz");
                if bias > 0.25 || max - min > 0.06 {
                    fails.push(format!("{what}: bias {bias:.4} ripple {:.4}", max - min));
                }
                worst_bias = worst_bias.max(bias);
                worst_ripple = worst_ripple.max(max - min);
            }
        }
    }
    eprintln!(
        "steady sines: worst bias {worst_bias:.4} dB, worst ripple {worst_ripple:.4} dB, {} fails",
        fails.len()
    );
    for f in &fails {
        eprintln!("FAIL {f}");
    }
    assert!(fails.is_empty());
}

#[test]
fn stereo_is_linked_by_the_louder_channel() {
    let fs = 48_000.0;
    let filter = DetectorFilter::for_band(Shape::Bell, 1000.0, 1.0, None).unwrap();
    let tone = sine(1000.0, fs, 0.25);
    let read = |signal: &dyn Fn(usize) -> (f32, f32)| {
        let mut det = Detector::new();
        det.configure(filter, fs);
        *run_levels(&mut det, fs, 0.3, 0.2, signal).last().unwrap()
    };
    let mono = read(&|n| (tone(n), 0.0));
    let opposite = read(&|n| (tone(n), -tone(n)));
    let right_only = read(&|n| (0.0, tone(n)));
    let louder_right = read(&|n| (0.5 * tone(n), tone(n)));
    close(mono, 20.0 * 0.25f64.log10(), 0.05, "left alone");
    assert_eq!(opposite, mono, "left = -right reads the full level");
    assert_eq!(right_only, mono, "right alone");
    assert_eq!(louder_right, mono, "the louder channel decides");
}

/// Ripple of the law's move (dB p-p) for a 1 kHz Low Shelf hearing a 62.5 Hz tone in its knee,
/// with the instant smoother (the fastest settings), at 48 kHz. Measured 5.6e-12 dB: rounding
/// only, since the 20 Hz hold spans 3.2 periods of the tone. "Measured + 20 %" cannot apply to a
/// rounding-level number (another libm could move it), so the pin is a floor 4 orders above it;
/// a hold sized from f0 instead reads 1.287 dB and fails it.
const LOW_SHELF_KNEE_RIPPLE_DB: f64 = 1e-4;

#[test]
fn low_shelf_tone_in_the_knee_barely_moves_the_gain_and_releases_within_62_5_ms() {
    let fs = 48_000.0;
    let amp = 0.1;
    let filter = DetectorFilter::for_band(Shape::LowShelf, 1000.0, 1.0, None).unwrap();
    let mut det = Detector::new();
    det.configure(filter, fs);
    let tone = sine(62.5, fs, amp);
    let tone_secs = 1.5;
    let tone_end = (tone_secs * fs) as usize;
    let levels = run_levels(&mut det, fs, tone_secs + 0.2, 0.0, |n| {
        let x = if n < tone_end { tone(n) } else { 0.0 };
        (x, x)
    });
    let chunks_per_sec = fs / CHUNK as f64;
    let steady = &levels[(1.0 * chunks_per_sec) as usize..(tone_secs * chunks_per_sec) as usize];
    let (lmin, lmax) = spread(steady);
    // The threshold sits at the level: the move is in the middle of the knee.
    let range = -12.0;
    let threshold = lmax;
    let mut smoother = GainSmoother::new();
    let moves: Vec<f64> = steady
        .iter()
        .map(|&l| {
            let target = gain_db(
                l,
                threshold,
                range,
                1.0,
                knee_widening_q(Shape::LowShelf, 1.0, false),
            );
            smoother.step(target, SmootherTimes::INSTANT, CHUNK as f64 / fs)
        })
        .collect();
    let (gmin, gmax) = spread(&moves);
    eprintln!(
        "low shelf knee: level ripple {:.3e} dB, move {gmin:.6} … {gmax:.6} (ripple {:.3e} dB)",
        lmax - lmin,
        gmax - gmin
    );
    close(gmin, -1.2870, 0.01, "move in the knee");
    assert!(
        gmax - gmin <= LOW_SHELF_KNEE_RIPPLE_DB,
        "move ripple {:.6} dB",
        gmax - gmin
    );

    // Release onset: the first chunk after the tone whose level is 0.5 dB under the held one.
    let held = levels[tone_end / CHUNK - 1];
    let onset_chunk = levels[tone_end / CHUNK..]
        .iter()
        .position(|&l| l < held - 0.5)
        .expect("the level falls after the tone");
    let onset_ms = (onset_chunk + 1) as f64 * CHUNK as f64 / fs * 1000.0;
    eprintln!("low shelf release onset {onset_ms:.2} ms");
    assert!(onset_ms <= 62.5, "release starts after {onset_ms:.2} ms");
}

#[test]
fn low_shelf_release_starts_within_62_5_ms_at_every_rate() {
    for fs in [44_100.0, 48_000.0, 96_000.0] {
        let filter = DetectorFilter::for_band(Shape::LowShelf, 1000.0, 1.0, None).unwrap();
        let mut det = Detector::new();
        det.configure(filter, fs);
        // End the tone on a peak (62.5 Hz × 0.5 s is a whole number of periods; start at 90°).
        let tone_end = (0.5 * fs) as usize / CHUNK * CHUNK;
        let levels = run_levels(&mut det, fs, 0.7, 0.0, |n| {
            let phase = 2.0 * PI * 62.5 * (n as f64 - tone_end as f64) / fs;
            let x = if n < tone_end { 0.1 * phase.cos() } else { 0.0 };
            (x as f32, x as f32)
        });
        let held = levels[tone_end / CHUNK - 1];
        let onset = levels[tone_end / CHUNK..]
            .iter()
            .position(|&l| l < held - 0.5)
            .expect("the level falls after the tone");
        let onset_ms = (onset + 1) as f64 * CHUNK as f64 / fs * 1000.0;
        eprintln!("low shelf release onset at {fs}: {onset_ms:.2} ms");
        assert!(
            onset_ms <= 62.5,
            "{fs}: release starts after {onset_ms:.2} ms"
        );
        // The hold is at least one period of 20 Hz.
        assert!(
            onset_ms >= 50.0,
            "{fs}: release starts after {onset_ms:.2} ms"
        );
    }
}

/// Noise is no tone: the peak estimate stays between the filtered signal's largest sample and
/// that + 3.01 dB (the sine fit's cap), for every detector kind.
#[test]
fn noise_reads_between_its_sample_peak_and_3_db_above() {
    let fs = 48_000.0;
    for (shape, free) in [
        (Shape::Bell, None),
        (Shape::LowShelf, None),
        (Shape::HighShelf, None),
        (Shape::Bell, Some((200.0, 5000.0))),
    ] {
        let filter = DetectorFilter::for_band(shape, 1000.0, 1.0, free).unwrap();
        let mut det = Detector::new();
        det.configure(filter, fs);
        // A fixed LCG, so the test is the same every run.
        let mut seed = 0x2545_f491_u64;
        let noise: Vec<f32> = (0..CHUNK * 600)
            .map(|_| {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                ((seed >> 33) as f64 / (1u64 << 31) as f64 - 1.0) as f32 * 0.5
            })
            .collect();
        let (sections, n) = filter.sections(fs);
        let mut z = [[0.0f64; 2]; 2];
        let mut biggest = 0.0f64;
        let window = filter.window_samples(fs);
        let mut filtered = Vec::with_capacity(noise.len());
        for &x in &noise {
            let mut y = f64::from(x);
            for (s, z) in sections.iter().zip(z.iter_mut()).take(n) {
                let out = s.b0 * y + z[0];
                z[0] = s.b1 * y - s.a1 * out + z[1];
                z[1] = s.b2 * y - s.a2 * out;
                y = out;
            }
            filtered.push(y);
        }
        det.process(&[noise.as_slice()], 0..noise.len());
        // The detector reads one sample late, and holds 1 … 1.125 windows.
        let end = noise.len() - 1;
        for &v in &filtered[end - window..end] {
            biggest = biggest.max(v.abs());
        }
        let span_max = filtered[end - window - window / 8 - 2..end]
            .iter()
            .fold(0.0f64, |m, v| m.max(v.abs()));
        let level = det.level_db();
        let low = 20.0 * biggest.log10();
        let high = 20.0 * span_max.log10() + 3.0103;
        assert!(
            level >= low - 1e-9 && level <= high + 1e-9,
            "{shape:?} {free:?}: level {level:.4}, sample peaks {low:.4} … {high:.4}"
        );
    }
}

/// A broken sample rate (NaN, or below the 2 Hz where 0.49 × fs drops under the 1 Hz floor)
/// designs, runs and reads without a panic; the non-finite filter is reported by `flush`.
#[test]
fn broken_sample_rates_do_not_panic() {
    for fs in [f64::NAN, 1.0, 0.5] {
        for (shape, free) in [
            (Shape::Bell, None),
            (Shape::LowShelf, None),
            (Shape::HighShelf, None),
            (Shape::Bell, Some((100.0, 10_000.0))),
        ] {
            let filter = DetectorFilter::for_band(shape, 1000.0, 1.0, free).unwrap();
            let _ = filter.sections(fs);
            let _ = filter.magnitude_db(fs, 100.0);
            let _ = filter.window_samples(fs);
            let mut det = Detector::new();
            det.configure(filter, fs);
            det.process(&[[0.5f32; 64], [0.25f32; 64]], 0..64);
            let _ = det.flush();
            let _ = det.level_db();
            det.reset();
        }
    }
}

#[test]
fn silence_and_unconfigured_read_the_floor() {
    let mut det = Detector::new();
    assert_eq!(det.level_db(), LEVEL_FLOOR_DB);
    det.process(&[[1.0f32; 64]], 0..64);
    assert_eq!(
        det.level_db(),
        LEVEL_FLOOR_DB,
        "nothing heard before configure"
    );
    let filter = DetectorFilter::for_band(Shape::Bell, 1000.0, 1.0, None).unwrap();
    det.configure(filter, 48_000.0);
    det.process(&[[0.0f32; 64], [0.0f32; 64]], 0..64);
    assert_eq!(det.level_db(), LEVEL_FLOOR_DB);
    // Out-of-range samples are skipped, not a panic.
    det.process(&[[0.0f32; 4]], 0..64);
}

#[test]
fn non_finite_input_is_reported_and_reset_clears_it() {
    let mut det = Detector::new();
    det.configure(
        DetectorFilter::for_band(Shape::Bell, 1000.0, 1.0, None).unwrap(),
        48_000.0,
    );
    let mut block = [0.1f32; 32];
    block[3] = f32::NAN;
    det.process(&[block], 0..32);
    assert!(!det.flush(), "a NaN in the filter state is reported");
    det.reset();
    assert!(det.flush());
    assert_eq!(det.level_db(), LEVEL_FLOOR_DB);
    det.process(&[[0.25f32; 32]], 0..32);
    assert!(det.level_db().is_finite() && det.level_db() > LEVEL_FLOOR_DB);
}

// ---- settings and units ---------------------------------------------------------------------

#[test]
fn dynamics_defaults_and_clamp() {
    let d = Dynamics::default();
    assert_eq!(d.range_db, -6.0);
    assert_eq!(d.threshold_db, -30.0);
    assert!(d.auto);
    assert_eq!((d.attack_pct, d.release_pct), (50.0, 50.0));
    assert_eq!(d.free, None);
    let wild = Dynamics {
        range_db: 31.0,
        threshold_db: -81.0,
        auto: false,
        attack_pct: -1.0,
        release_pct: 101.0,
        free: Some((5.0, 25_000.0)),
    }
    .clamp();
    assert_eq!(
        wild,
        Dynamics {
            range_db: 30.0,
            threshold_db: -80.0,
            auto: false,
            attack_pct: 0.0,
            release_pct: 100.0,
            free: Some((10.0, 20_000.0)),
        }
    );
    let nan = Dynamics {
        range_db: f64::NAN,
        threshold_db: f64::NAN,
        auto: true,
        attack_pct: f64::NAN,
        release_pct: f64::NAN,
        free: Some((f64::NAN, f64::NAN)),
    }
    .clamp();
    assert_eq!(
        nan,
        Dynamics {
            free: Some((100.0, 10_000.0)),
            ..Dynamics::DEFAULT
        }
    );
    // Low ≥ high stays as given.
    let crossed = Dynamics {
        free: Some((5000.0, 200.0)),
        ..Dynamics::DEFAULT
    }
    .clamp();
    assert_eq!(crossed.free, Some((5000.0, 200.0)));
}

#[test]
fn dynamics_units_format() {
    assert_eq!(format::format_range(-6.0), "-6.00 dB");
    assert_eq!(format::format_range(12.0), "+12.00 dB");
    assert_eq!(format::format_range(0.0), "0.00 dB");
    assert_eq!(format::format_threshold(-30.0), "-30.0 dBFS");
    assert_eq!(format::format_threshold(-80.0), "-80.0 dBFS");
    assert_eq!(format::format_threshold(-0.04), "0.0 dBFS");
    assert_eq!(format::format_threshold(-12.345), "-12.3 dBFS");
    assert_eq!(format::format_corner(100.0), "100.00 Hz");
    assert_eq!(format::format_corner(10_000.0), "10000 Hz");
    assert_eq!(format::format_time_percent(50.0), "50%");
    assert_eq!(format::format_time_percent(12.5), "12.5%");
    assert_eq!(format::format_time_percent(0.0), "0%");
    assert_eq!(format::format_depth(1.0), "100%");
    assert_eq!(format::format_depth(0.5), "50%");
    assert_eq!(format::format_depth(2.0), "200%");
    for f in [
        format::format_range,
        format::format_threshold,
        format::format_corner,
        format::format_time_percent,
        format::format_depth,
    ] {
        assert_eq!(f(f64::NAN), format::INVALID_VALUE);
    }
}

#[test]
fn dynamics_units_parse() {
    assert_eq!(parse::parse_range("-12"), Some(-12.0));
    assert_eq!(parse::parse_range("+6 dB"), Some(6.0));
    assert_eq!(parse::parse_range("50%"), Some(0.0));
    assert_eq!(parse::parse_threshold("-30"), Some(-30.0));
    assert_eq!(parse::parse_threshold("-30 dBFS"), Some(-30.0));
    assert_eq!(parse::parse_threshold("-30dbfs"), Some(-30.0));
    assert_eq!(parse::parse_threshold("-12,5 dB"), Some(-12.5));
    assert_eq!(parse::parse_threshold("50%"), Some(-40.0));
    assert_eq!(parse::parse_threshold("0%"), Some(-80.0));
    assert_eq!(parse::parse_threshold("loud"), None);
    assert_eq!(parse::parse_corner("2k"), Some(2000.0));
    assert_eq!(parse::parse_corner("100 Hz"), Some(100.0));
    close(
        parse::parse_corner("50%").unwrap(),
        447.2136,
        1e-3,
        "corner 50 %",
    );
    assert_eq!(parse::parse_corner("100000%"), Some(20_000.0));
    assert_eq!(parse::parse_corner("-100000%"), Some(10.0));
    assert_eq!(parse::parse_time_percent("50"), Some(50.0));
    assert_eq!(parse::parse_time_percent("12.5%"), Some(12.5));
    assert_eq!(parse::parse_time_percent("75 %"), Some(75.0));
    assert_eq!(parse::parse_time_percent("fast"), None);
    assert_eq!(parse::parse_depth("50"), Some(0.5));
    assert_eq!(parse::parse_depth("200%"), Some(2.0));
    assert_eq!(parse::parse_depth("100 %"), Some(1.0));
    assert_eq!(parse::parse_depth("%"), None);
}

#[test]
fn dynamics_units_round_trip() {
    for v in [-80.0, -40.5, -12.3, 0.0] {
        assert_eq!(
            parse::parse_threshold(&format::format_threshold(v)),
            Some(v)
        );
    }
    for v in [-30.0, -6.0, 0.0, 12.25, 30.0] {
        assert_eq!(parse::parse_range(&format::format_range(v)), Some(v));
    }
    for v in [0.0, 12.5, 50.0, 100.0] {
        assert_eq!(
            parse::parse_time_percent(&format::format_time_percent(v)),
            Some(v)
        );
    }
    for v in [0.0, 0.5, 1.0, 2.0] {
        assert_eq!(parse::parse_depth(&format::format_depth(v)), Some(v));
    }
    for v in [10.0, 100.0, 1234.5, 20_000.0] {
        assert_eq!(parse::parse_corner(&format::format_corner(v)), Some(v));
    }
}
