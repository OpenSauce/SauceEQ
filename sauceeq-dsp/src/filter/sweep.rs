//! Design robustness: high-pass stopband, DC nulls, and
//! stability/finiteness over the whole parameter space.

use super::*;
use crate::band::Slope;

fn band(shape: Shape, slope: f32, hz: f64, db: f64, q: f64) -> BandParams {
    BandParams {
        shape,
        slope: Slope::DbPerOct(slope),
        freq_hz: hz,
        gain_db: db,
        q,
        enabled: true,
    }
}

fn analog_db(b: &BandParams, f: f64) -> f64 {
    prototype::sections(b)
        .unwrap()
        .as_slice()
        .iter()
        .map(|a| 10.0 * a.magnitude_sq(f / b.freq_hz).log10())
        .sum()
}

fn matched(b: &BandParams, fs: f64) -> Sections {
    design(b, Design::Matched, fs).unwrap()
}

// Review B1: LC 24 @ 4 kHz read −91.0 dB at 125 Hz against −120.4 dB analog
// (a single DC zero per section halved the ultimate slope).
#[test]
fn lc24_4k_stopband_tracks_analog() {
    let (fs, b) = (48_000.0, band(Shape::LowCut, 24.0, 4000.0, 0.0, 1.0));
    let analog = analog_db(&b, 125.0);
    assert!((analog + 120.4).abs() < 0.05, "{analog}");
    let got = matched(&b, fs).magnitude_db(fs, 125.0);
    assert!((got - analog).abs() < 0.25, "{got} vs {analog}");
}

// Review B1: LC 12 @ 8 kHz was non-monotonic (−62.2 dB at 500 Hz, −53.1 dB
// at 250 Hz).
#[test]
fn lc12_8k_monotonic_below_f0() {
    let (fs, b) = (48_000.0, band(Shape::LowCut, 12.0, 8000.0, 0.0, 1.0));
    let s = matched(&b, fs);
    let mut last = f64::NEG_INFINITY;
    for i in 0..=400 {
        let f = 10.0 * 800f64.powf(i as f64 / 400.0);
        let m = s.magnitude_db(fs, f);
        assert!(m > last, "{f} Hz: {m} after {last}");
        last = m;
    }
}

// Review B1: every Low Cut section has an exact DC null (N(1) = 0), at any
// order, frequency and rate, including the blended high-f0 sections.
#[test]
fn cut_sections_have_exact_dc_null() {
    for fs in [44_100.0, 48_000.0, 88_200.0, 96_000.0] {
        for f0 in [10.0, 80.0, 4000.0, 15_000.0, 20_000.0, 22_000.0, 30_000.0] {
            for slope in [6.0, 12.0, 18.0, 24.0, 30.0, 36.0, 48.0, 72.0, 96.0] {
                for q in [0.025, 1.0, 40.0] {
                    let b = band(Shape::LowCut, slope, f0, 0.0, q);
                    for s in matched(&b, fs).as_slice() {
                        assert_eq!(s.b0 + s.b1 + s.b2, 0.0, "{b:?} @ {fs}: {s:?}");
                    }
                }
            }
        }
    }
}

/// Jury test for `1 + a1·z⁻¹ + a2·z⁻²`: both poles strictly inside.
fn stable(s: &Biquad) -> bool {
    s.a2.abs() < 1.0 && s.a1.abs() < 1.0 + s.a2
}

// Review M2: stable and finite for every in-scope shape, fixed slope, Q range
// end and gain ±30, f0 10 Hz…30 kHz in 1/6-octave steps, at 44.1/48/88.2/96 kHz.
#[test]
fn stable_and_finite_over_f0_fs_shape_slope_q_gain() {
    let slopes = [6.0, 12.0, 18.0, 24.0, 30.0, 36.0, 48.0, 72.0, 96.0];
    let mut bands = Vec::new();
    for q in [0.025, 1.0, 40.0] {
        for gain in [-30.0, 30.0] {
            bands.push(band(Shape::Bell, 12.0, 1.0, gain, q));
            for &s in &slopes {
                bands.push(band(Shape::LowShelf, s, 1.0, gain, q));
                bands.push(band(Shape::HighShelf, s, 1.0, gain, q));
            }
        }
        for &s in &slopes {
            bands.push(band(Shape::LowCut, s, 1.0, 0.0, q));
            bands.push(band(Shape::HighCut, s, 1.0, 0.0, q));
        }
        // The Band Pass 12's own rule.
        bands.push(band(Shape::BandPass, 12.0, 1.0, 0.0, q));
    }
    let mut checked = 0;
    for fs in [44_100.0, 48_000.0, 88_200.0, 96_000.0] {
        for k in 0..=70 {
            let f0 = (10.0 * 2f64.powf(k as f64 / 6.0)).min(30_000.0);
            for proto in &bands {
                let b = BandParams {
                    freq_hz: f0,
                    ..*proto
                };
                for d in Design::ALL {
                    let s = design(&b, d, fs).unwrap();
                    for sec in s.as_slice() {
                        assert!(stable(sec), "{d:?} {b:?} @ {fs}: {sec:?}");
                    }
                    for i in 0..=48 {
                        // Up to 0.499·fs: (A) has a true zero at Nyquist (−inf dB there).
                        let f = 10.0 * (0.499 * fs / 10.0).powf(i as f64 / 48.0);
                        let m = s.magnitude_db(fs, f);
                        assert!(m.is_finite(), "{d:?} {b:?} @ {fs}, {f} Hz: {m}");
                    }
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 4 * 71 * 171 * 2);
}

// Cases against the analog prototype (INFERRED strategy; not measured
// at these settings): HS +6 @ 18 kHz / 44.1 kHz read −3.5 dB at
// 10 kHz (analog +0.55); HS +6 @ 21 kHz / 48 kHz was 28.6 dB off; a Bell cut
// at 26 kHz / 44.1 kHz was unstable. Guard: within 1 dB of the analog below
// 0.45·fs, and the Bell cut stays the exact mirror of its boost.
#[test]
fn high_f0_review_cases_stay_near_analog() {
    for (fs, f0) in [(44_100.0, 18_000.0), (48_000.0, 21_000.0)] {
        let b = band(Shape::HighShelf, 12.0, f0, 6.0, 1.0);
        let s = matched(&b, fs);
        for i in 0..=60 {
            let f = 10.0 * (0.45 * fs / 10.0).powf(i as f64 / 60.0);
            let (got, want) = (s.magnitude_db(fs, f), analog_db(&b, f));
            assert!(
                (got - want).abs() < 1.0,
                "{f0} @ {fs}, {f} Hz: {got} vs {want}"
            );
        }
    }
    let fs = 44_100.0;
    let up = matched(&band(Shape::Bell, 12.0, 26_000.0, 12.0, 1.0), fs);
    let down = matched(&band(Shape::Bell, 12.0, 26_000.0, -12.0, 1.0), fs);
    assert!(down.as_slice().iter().all(stable));
    for f in [100.0, 10_000.0, 20_000.0, 22_000.0] {
        let sum = up.magnitude_db(fs, f) + down.magnitude_db(fs, f);
        assert!(sum.abs() < 1e-9, "{f}: {sum}");
    }
}

// High-f0 strategy guard: the fallback blend must not flatten a resonance.
// The first rev2 draft blended |H|² and gave a +30 dB Q 40 bell at 18 kHz /
// 48 kHz a +9.3 dB peak. Up to 0.45·fs the bell keeps its exact gain at f0
// (pure (B) and the f0-anchored fallback both hit it; their blend stays
// within 0.1 dB, measured ≤ 0.076).
#[test]
fn high_f0_bell_keeps_its_gain_at_f0() {
    for fs in [44_100.0, 48_000.0] {
        for q in [1.0, 4.0, 10.0, 40.0] {
            for gain in [12.0, 30.0] {
                for k in 0..=40 {
                    let f0 = 5000.0 + (0.45 * fs - 5000.0) * f64::from(k) / 40.0;
                    let up = matched(&band(Shape::Bell, 12.0, f0, gain, q), fs);
                    let got = up.magnitude_db(fs, f0);
                    assert!(
                        (got - gain).abs() < 0.1,
                        "q{q} {gain} dB {f0} @ {fs}: {got}"
                    );
                    let down = matched(&band(Shape::Bell, 12.0, f0, -gain, q), fs);
                    assert!((down.magnitude_db(fs, f0) + got).abs() < 1e-9);
                }
            }
        }
    }
}

// The blend is continuous in f0 (no switch between designs): stepping f0 by
// 1/480 octave from 10 to 30 kHz moves the response at 64 frequencies by
// less than 0.15 dB (Q 1, ±12 dB, 24 dB/oct cuts; measured ≤ 0.084 dB, the
// analog prototype itself ≤ 0.050 dB). A jump between designs would show as
// a step of a large fraction of a dB.
#[test]
fn high_f0_strategy_is_continuous_in_f0() {
    let shapes = [
        band(Shape::Bell, 12.0, 1.0, 12.0, 1.0),
        band(Shape::HighShelf, 12.0, 1.0, 12.0, 1.0),
        band(Shape::LowShelf, 12.0, 1.0, -12.0, 1.0),
        band(Shape::LowCut, 24.0, 1.0, 0.0, 1.0),
        band(Shape::HighCut, 24.0, 1.0, 0.0, 1.0),
    ];
    for fs in [44_100.0_f64, 48_000.0, 96_000.0] {
        let freqs: [f64; 64] =
            std::array::from_fn(|i| 20.0 * (0.499 * fs / 20.0).powf(i as f64 / 63.0));
        for proto in shapes {
            let mut last = [f64::NAN; 64];
            let steps = (480.0 * 3f64.log2()) as i32;
            for k in 0..=steps {
                let b = BandParams {
                    freq_hz: 10_000.0 * 2f64.powf(f64::from(k) / 480.0),
                    ..proto
                };
                let s = matched(&b, fs);
                for (i, &f) in freqs.iter().enumerate() {
                    let m = s.magnitude_db(fs, f).max(-120.0);
                    if k > 0 {
                        let step = (m - last[i]).abs();
                        assert!(step < 0.15, "{b:?} @ {fs}, {f} Hz: step {step}");
                    }
                    last[i] = m;
                }
            }
        }
    }
}

// The same 1/480-octave guard for the 12 dB/oct Bell
// at Q 0.3 / 1 / 10 / 40, ±12 dB, f0 10 – 30 kHz (across fw's kink at
// 0.375·fs, its fs/2 cap at 0.4167·fs, fd's cap at 0.49·fs, the bridge over
// the rule's unrealisable band at 0.499 – 0.509·fs, fe's cap at fs/2 and past
// Nyquist), at 512 frequencies. A narrow Bell's own skirt moves by more than
// 0.15 dB per step (Q 40: ≈ 0.15 – 0.4 dB), so each step's largest change is
// bounded by max(0.15 dB, 2 × the analog's largest change in that step).
// Measured: ≤ 0.773 of the bound with the s′ ramp and fb cap
// (without them: 0.647; with a warped blend: 0.84);
// with 128 frequencies Q 40 read up to 2.2 near Nyquist, where its compressed
// upper skirt crosses a probe the analog's does not.
#[test]
fn high_f0_bell_12_is_continuous_in_f0() {
    let mut worst = 0.0f64;
    for fs in [44_100.0_f64, 48_000.0, 96_000.0] {
        let freqs: [f64; 512] =
            std::array::from_fn(|i| 20.0 * (0.499 * fs / 20.0).powf(i as f64 / 511.0));
        for q in [0.3, 1.0, 10.0, 40.0] {
            for gain in [12.0, -12.0] {
                let (mut last, mut last_an) = ([f64::NAN; 512], [f64::NAN; 512]);
                let steps = (480.0 * 3f64.log2()) as i32;
                for k in 0..=steps {
                    let f0 = 10_000.0 * 2f64.powf(f64::from(k) / 480.0);
                    let b = band(Shape::Bell, 12.0, f0, gain, q);
                    let s = matched(&b, fs);
                    let (mut step, mut step_an) = (0.0f64, 0.0f64);
                    for (i, &f) in freqs.iter().enumerate() {
                        let m = s.magnitude_db(fs, f).max(-120.0);
                        let an = analog_db(&b, f);
                        if k > 0 {
                            step = step.max((m - last[i]).abs());
                            step_an = step_an.max((an - last_an[i]).abs());
                        }
                        last[i] = m;
                        last_an[i] = an;
                    }
                    let bound = (2.0 * step_an).max(0.15);
                    worst = worst.max(step / bound);
                    assert!(
                        step <= bound,
                        "{b:?} @ {fs}: step {step} dB, analog {step_an} dB"
                    );
                }
            }
        }
    }
    eprintln!("Bell 12 f0 10 – 30 kHz in 1/480 octave: {worst:.3} of the bound");
    assert!(worst > 0.1, "{worst}");
}

// The same 1/480-octave guard for the 12 dB/oct Band Pass at Q 0.025 / 0.3 / 1 /
// 10 / 40, f0 10 – 30 kHz (across fwb's kink at 0.34·fs and its fs/2 cap at 0.4·fs, point 3's
// cap at 0.488·fs for Q ≥ 1, fd's cap at 0.49·fs, the bridge at 0.499·fs – its upper end and
// past Nyquist), at 512 frequencies, the response floored at −120 dB: each step's largest
// change ≤ max(0.15 dB, 2 × the analog's largest change in that step).
#[test]
fn high_f0_band_pass_12_is_continuous_in_f0() {
    let mut worst = 0.0f64;
    for fs in [44_100.0_f64, 48_000.0, 96_000.0] {
        let freqs: [f64; 512] =
            std::array::from_fn(|i| 20.0 * (0.499 * fs / 20.0).powf(i as f64 / 511.0));
        for q in [0.025, 0.3, 1.0, 10.0, 40.0] {
            let (mut last, mut last_an) = ([f64::NAN; 512], [f64::NAN; 512]);
            let steps = (480.0 * 3f64.log2()) as i32;
            for k in 0..=steps {
                let f0 = 10_000.0 * 2f64.powf(f64::from(k) / 480.0);
                let b = band(Shape::BandPass, 12.0, f0, 0.0, q);
                let s = matched(&b, fs);
                let (mut step, mut step_an) = (0.0f64, 0.0f64);
                for (i, &f) in freqs.iter().enumerate() {
                    let m = s.magnitude_db(fs, f).max(-120.0);
                    let an = analog_db(&b, f).max(-120.0);
                    if k > 0 {
                        step = step.max((m - last[i]).abs());
                        step_an = step_an.max((an - last_an[i]).abs());
                    }
                    last[i] = m;
                    last_an[i] = an;
                }
                let bound = (2.0 * step_an).max(0.15);
                worst = worst.max(step / bound);
                assert!(
                    step <= bound,
                    "{b:?} @ {fs}: step {step} dB, analog {step_an} dB"
                );
            }
        }
    }
    eprintln!("Band Pass 12 f0 10 – 30 kHz in 1/480 octave: {worst:.3} of the bound");
    assert!(worst > 0.01, "{worst}");
}

// High-pass sections anchor the fallback warp at the DC slope, so a Low Cut
// keeps the analog stopband asymptote however close f0 is to Nyquist
// (rev2 B1). Grid: f0 10–30 kHz, every rate, slopes 6…96, Q range ends;
// below f0/8 within 2 dB of the analog wherever it is above −120 dB
// (measured ≤ 1.572 dB, at Q 0.025 near −118 dB). Anchoring high-pass at
// f0 like the other shapes misses by tens of dB.
#[test]
fn high_f0_low_cut_keeps_the_analog_stopband() {
    for fs in [44_100.0_f64, 48_000.0, 88_200.0, 96_000.0] {
        for slope in [6.0, 12.0, 18.0, 24.0, 48.0, 96.0] {
            for q in [0.025, 1.0, 40.0] {
                for k in 0..=30 {
                    let f0 = 10_000.0 * 3f64.powf(f64::from(k) / 30.0);
                    let b = band(Shape::LowCut, slope, f0, 0.0, q);
                    let s = matched(&b, fs);
                    for i in 0..=40 {
                        let f = 20.0 * (f0 / 8.0 / 20.0).powf(f64::from(i) / 40.0);
                        let want = analog_db(&b, f);
                        if want < -120.0 {
                            continue;
                        }
                        let got = s.magnitude_db(fs, f);
                        assert!(
                            (got - want).abs() < 2.0,
                            "{b:?} @ {fs}, {f} Hz: {got} vs {want}"
                        );
                    }
                }
            }
        }
    }
}

/// Roots of `b0 + b1·z⁻¹ + b2·z⁻²` (`b0 ≠ 0`) as `(re, im)`.
fn numerator_roots(s: &Biquad) -> [(f64, f64); 2] {
    let (p, q) = (s.b1 / s.b0, s.b2 / s.b0);
    let disc = p * p - 4.0 * q;
    if disc >= 0.0 {
        let r = disc.sqrt();
        [(0.5 * (-p + r), 0.0), (0.5 * (-p - r), 0.0)]
    } else {
        let i = 0.5 * (-disc).sqrt();
        [(-0.5 * p, i), (-0.5 * p, -i)]
    }
}

// Notch 6 / 18 /
// 30 and Band Pass 6 / 18 / 30 at 44.1 – 192 kHz, Q 0.025 – 40, f0 10 Hz – 30 kHz in 1/6
// octaves, both designs: every section's poles inside the stability triangle; under (B) (the
// design the processor runs) every numerator root inside the unit circle, on it only where the
// analog has a zero on the jω axis — the Band Pass 18 / 30's DC zero (z = 1) and the Notch's
// zeros at the section's zero frequency (`Kind::Notch`); the Band Pass 6 ladder has none, every
// root strictly inside (its slowest zero, the analog's at f0·Qₐ/zₖ, reaches 1 − 4e-10); and
// (condition 1's check) no coefficient anywhere with 0 < |c| < 1e-200. Every response finite
// up to 0.499·fs. The ladder's steps 4 – 5 overflowed `digital::poles` here without its closed
// form (NaN coefficients).
#[test]
fn odd_slopes_stable_and_min_phase() {
    use crate::filter::prototype::Kind;
    let pairs = [
        (Shape::Notch, 6.0),
        (Shape::Notch, 18.0),
        (Shape::Notch, 30.0),
        (Shape::BandPass, 6.0),
        (Shape::BandPass, 18.0),
        (Shape::BandPass, 30.0),
    ];
    let qs = [0.025, 0.1, 0.3, 0.707, 1.0, 4.0, 10.0, 40.0];
    let (mut checked, mut on_circle, mut ladder_zero) = (0usize, 0usize, 0.0f64);
    for fs in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0] {
        for k in 0..=70 {
            let f0 = (10.0 * 2f64.powf(k as f64 / 6.0)).min(30_000.0);
            for (shape, slope) in pairs {
                for q in qs {
                    let b = band(shape, slope, f0, 0.0, q);
                    let ladder = shape == Shape::BandPass && slope == 6.0;
                    let analog = prototype::sections(&b).unwrap();
                    for d in Design::ALL {
                        let s = design(&b, d, fs).unwrap();
                        assert_eq!(s.as_slice().len(), analog.as_slice().len());
                        for (sec, a) in s.as_slice().iter().zip(analog.as_slice()) {
                            assert!(stable(sec), "{d:?} {b:?} @ {fs}: {sec:?}");
                            for c in [sec.b0, sec.b1, sec.b2, sec.a1, sec.a2] {
                                assert!(
                                    c.is_finite() && (c == 0.0 || c.abs() >= 1e-200),
                                    "{d:?} {b:?} @ {fs}: {sec:?}"
                                );
                            }
                            if d != Design::Matched {
                                continue;
                            }
                            assert!(sec.b0 > 0.0, "{b:?} @ {fs}: {sec:?}");
                            for (re, im) in numerator_roots(sec) {
                                let r = re.hypot(im);
                                if ladder {
                                    assert!(r < 1.0, "{b:?} @ {fs}: {sec:?} root {re} {im}");
                                    ladder_zero = ladder_zero.max(r);
                                    continue;
                                }
                                assert!(r < 1.0 + 1e-9, "{b:?} @ {fs}: {sec:?} root {r}");
                                if r > 1.0 - 1e-9 {
                                    let dc_zero = shape == Shape::BandPass
                                        && (re - 1.0).abs() < 1e-6
                                        && im.abs() < 1e-6;
                                    assert!(
                                        a.kind == Kind::Notch || dc_zero,
                                        "{b:?} @ {fs}: {a:?} → {sec:?}: root {re} {im} on the circle"
                                    );
                                    on_circle += 1;
                                }
                            }
                        }
                        for i in 0..=48 {
                            let f = 10.0 * (0.499 * fs / 10.0).powf(i as f64 / 48.0);
                            let m = s.magnitude_db(fs, f);
                            assert!(
                                m.is_finite() || m == f64::NEG_INFINITY,
                                "{d:?} {b:?} @ {fs}, {f} Hz: {m}"
                            );
                        }
                        checked += 1;
                    }
                }
            }
        }
    }
    eprintln!(
        "odd slopes: {checked} designs; the ladder's zero nearest the circle at {ladder_zero}"
    );
    assert_eq!(checked, 5 * 71 * 6 * 8 * 2);
    assert!(on_circle > 0);
}
