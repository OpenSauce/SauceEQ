//! Dynamic bands in the processor (#47): settings in, detection on the input (or the key), the
//! move, the effective gain, release, reset / rate / guard, the readout, block-split identity.
//!
//! 48 kHz, Bell 1 kHz Q 1 12 dB/oct, static 0 dB, Depth 1 unless a test says otherwise; "a tone
//! at L" is a sine at the band's frequency with peak L dBFS. Expected numbers are the issue's
//! acceptance values (−12.00 / −28.00 ± 0.05 dB and the law's −4.06 inside the knee).

use sauceeq_dsp::band::{BandParams, Dynamics, Shape, Slope};
use sauceeq_dsp::dynamics::detector::LEVEL_FLOOR_DB;
use sauceeq_dsp::process::{CHUNK, DynamicReadout, EqProcessor};
use std::f64::consts::PI;

const FS: f64 = 48_000.0;

fn bell(hz: f64, db: f64) -> BandParams {
    BandParams {
        shape: Shape::Bell,
        slope: Slope::DbPerOct(12.0),
        freq_hz: hz,
        gain_db: db,
        q: 1.0,
        enabled: true,
    }
}

fn dynamics(threshold_db: f64, range_db: f64) -> Dynamics {
    Dynamics {
        range_db,
        threshold_db,
        auto: false,
        attack_pct: 50.0,
        release_pct: 50.0,
        free: None,
    }
}

fn secs(fs: f64, s: f64) -> usize {
    (fs * s).round() as usize
}

/// A 1 kHz sine of `n` samples whose peak is `steps[k].1` dBFS from sample `steps[k].0` on.
fn tone(fs: f64, n: usize, steps: &[(usize, f64)]) -> Vec<f32> {
    (0..n)
        .map(|i| {
            let db = steps
                .iter()
                .rev()
                .find(|s| s.0 <= i)
                .map_or(-200.0, |s| s.1);
            (10f64.powf(db / 20.0) * (2.0 * PI * 1000.0 * i as f64 / fs).sin()) as f32
        })
        .collect()
}

fn noise(n: usize, seed: u64, amp: f32) -> Vec<f32> {
    let mut s = seed;
    (0..n)
        .map(|_| {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            amp * ((s >> 40) as f32 / (1u64 << 23) as f32 - 1.0)
        })
        .collect()
}

/// The a3 signal: a tone at −50, then −28 from 0.2 s (a chunk boundary), `s` seconds long.
fn a3_signal(fs: f64, s: f64) -> Vec<f32> {
    tone(fs, secs(fs, s), &[(0, -50.0), (secs(fs, 0.2), -28.0)])
}

/// Processes `input` (mono) in `block`-sample blocks; the readout of `slot` after each block.
fn run(
    p: &mut EqProcessor,
    input: &[f32],
    key: Option<&[f32]>,
    block: usize,
    slot: usize,
) -> (Vec<f32>, Vec<Option<DynamicReadout>>) {
    let mut out = input.to_vec();
    let mut reads = Vec::new();
    for (k, buf) in out.chunks_mut(block).enumerate() {
        let key = key.map(|key| &key[k * block..(k * block + buf.len()).min(key.len())]);
        match key {
            Some(key) => p.process_with_key(&mut [buf], Some(&[key])),
            None => p.process(&mut [buf]),
        }
        reads.push(p.dynamic_state(slot));
    }
    (out, reads)
}

/// A mono processor with `params` in `slot` and dynamics `d` on it.
fn processor(fs: f64, slot: usize, params: BandParams, d: Option<Dynamics>) -> EqProcessor {
    let mut p = EqProcessor::new(fs, 1);
    p.set_band(slot, Some(params));
    p.set_dynamics(slot, d);
    p
}

/// Output RMS over input RMS over the last 50 ms, in dB.
fn heard_db(fs: f64, input: &[f32], out: &[f32]) -> f64 {
    let n = secs(fs, 0.05);
    let rms = |x: &[f32]| {
        let t = &x[x.len() - n..];
        (t.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / n as f64).sqrt()
    };
    20.0 * (rms(out) / rms(input)).log10()
}

fn close(actual: f64, expected: f64, tol: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= tol,
        "{what}: {actual:.4} vs {expected:.4} (tol {tol})"
    );
}

fn last(reads: &[Option<DynamicReadout>]) -> DynamicReadout {
    reads
        .last()
        .copied()
        .flatten()
        .expect("a running dynamic band reads out")
}

fn bits(x: &[f32]) -> Vec<u32> {
    x.iter().map(|v| v.to_bits()).collect()
}

#[test]
fn a1_static_settings_leave_the_output_bit_identical() {
    let input = noise(secs(FS, 0.5), 7, 0.5);
    let bands = [
        bell(200.0, 6.0),
        BandParams {
            shape: Shape::LowShelf,
            ..bell(80.0, -4.0)
        },
        BandParams {
            shape: Shape::HighCut,
            slope: Slope::DbPerOct(48.0),
            ..bell(9e3, 0.0)
        },
        BandParams {
            shape: Shape::FlatTilt,
            ..bell(1e3, 3.0)
        },
    ];
    let (mut a, mut b) = (EqProcessor::new(FS, 1), EqProcessor::new(FS, 1));
    for (i, band) in bands.iter().enumerate() {
        a.set_band(i, Some(*band));
        b.set_band(i, Some(*band));
    }
    for i in 0..24 {
        a.set_dynamics(i, None);
    }
    let (ya, _) = run(&mut a, &input, None, 256, 0);
    let (yb, _) = run(&mut b, &input, None, 256, 0);
    assert_eq!(bits(&ya), bits(&yb));
    assert!((0..24).all(|i| a.dynamic_state(i).is_none()));
}

#[test]
fn a2_a_band_at_rest_is_the_static_band_while_it_glides() {
    let input = tone(FS, secs(FS, 0.6), &[(0, -50.0)]);
    let half = secs(FS, 0.3) / CHUNK * CHUNK;
    let mut dynamic = processor(FS, 0, bell(1e3, 0.0), Some(dynamics(-20.0, -12.0)));
    let mut fixed = processor(FS, 0, bell(1e3, 0.0), None);
    let (mut yd, mut rd) = run(&mut dynamic, &input[..half], None, 16, 0);
    let (mut ys, _) = run(&mut fixed, &input[..half], None, 16, 0);
    dynamic.set_band(0, Some(bell(2e3, 0.0)));
    fixed.set_band(0, Some(bell(2e3, 0.0)));
    let (y, r) = run(&mut dynamic, &input[half..], None, 16, 0);
    yd.extend(y);
    rd.extend(r);
    ys.extend(run(&mut fixed, &input[half..], None, 16, 0).0);
    assert_eq!(bits(&yd), bits(&ys));
    assert!(rd.iter().all(|r| r.is_some_and(|r| r.move_db == 0.0)));
}

#[test]
fn a3_the_move_settles_to_the_range_and_survives_a_resent_band() {
    let input = a3_signal(FS, 0.7);
    let mut p = processor(FS, 1, bell(1e3, 0.0), Some(dynamics(-40.0, -12.0)));
    let at = secs(FS, 0.45) / CHUNK * CHUNK;
    let (mut out, _) = run(&mut p, &input[..at], None, 16, 1);
    // The plug-in re-sends a band's params: the band keeps its move.
    p.set_band(1, Some(bell(1e3, 0.0)));
    let (y, reads) = run(&mut p, &input[at..], None, 16, 1);
    out.extend(y);
    let r = last(&reads);
    close(heard_db(FS, &input, &out), -12.0, 0.05, "heard gain");
    close(r.move_db, -12.0, 0.05, "readout move");
    close(r.level_db, -28.0, 0.05, "readout level");
    assert_eq!(r.threshold_db, -40.0);
}

#[test]
fn a4_detection_hears_the_input_not_the_cascade() {
    let input = tone(FS, secs(FS, 0.5), &[(0, -42.0)]);
    let d = Some(dynamics(-40.0, -12.0));
    let (_, alone) = run(
        &mut processor(FS, 1, bell(1e3, 0.0), d),
        &input,
        None,
        16,
        1,
    );
    for before in [12.0, -12.0] {
        let mut p = processor(FS, 1, bell(1e3, 0.0), d);
        p.set_band(0, Some(bell(1e3, before)));
        let (_, reads) = run(&mut p, &input, None, 16, 1);
        assert!(alone.iter().any(|r| r.is_some_and(|r| r.move_db < -0.1)));
        for (a, b) in alone.iter().zip(&reads) {
            let (a, b) = (a.expect("dynamic"), b.expect("dynamic"));
            assert!(
                (a.move_db - b.move_db).abs() <= 1e-9,
                "{a:?} vs {b:?} ({before} dB first)"
            );
        }
    }
    // Two equal bands: each reads what one band alone reads; their cuts add.
    let input = tone(FS, secs(FS, 0.5), &[(0, -36.0)]);
    let mut one = processor(FS, 0, bell(1e3, 0.0), d);
    let (y1, r1) = run(&mut one, &input, None, 16, 0);
    let mut two = processor(FS, 0, bell(1e3, 0.0), d);
    two.set_band(1, Some(bell(1e3, 0.0)));
    two.set_dynamics(1, d);
    let mut y2 = input.clone();
    let (mut r20, mut r21) = (Vec::new(), Vec::new());
    for buf in y2.chunks_mut(16) {
        two.process(&mut [buf]);
        r20.push(two.dynamic_state(0));
        r21.push(two.dynamic_state(1));
    }
    assert_eq!(r1, r20);
    assert_eq!(r1, r21);
    close(last(&r1).move_db, -4.06, 0.01, "move inside the knee");
    let (g1, g2) = (heard_db(FS, &input, &y1), heard_db(FS, &input, &y2));
    close(g2, 2.0 * g1, 0.01, "two bands");
}

/// a3 with release 0 %, then `set_dynamics(None)`: the band releases to exactly 0.0, drops its
/// dynamics, and is the static band again.
#[test]
fn a5_release_returns_to_the_static_band() {
    let d = Dynamics {
        release_pct: 0.0,
        ..dynamics(-40.0, -12.0)
    };
    let mut p = processor(FS, 1, bell(1e3, 0.0), Some(d));
    run(&mut p, &a3_signal(FS, 0.7), None, 16, 1);
    close(
        p.dynamic_state(1).expect("moving").move_db,
        -12.0,
        0.05,
        "before release",
    );
    p.set_dynamics(1, None);
    let (_, reads) = run(&mut p, &tone(FS, secs(FS, 2.0), &[(0, -28.0)]), None, 16, 1);
    let zero = reads
        .iter()
        .position(|r| r.is_some_and(|r| r.move_db == 0.0));
    let gone = reads.iter().position(Option::is_none);
    let (zero, gone) = (
        zero.expect("reaches 0.0"),
        gone.expect("drops the dynamics"),
    );
    assert!(zero < gone && reads[gone..].iter().all(Option::is_none));
    // Silence flushes both to zero state; a new burst is the static band's, bit for bit.
    let mut fixed = processor(FS, 1, bell(1e3, 0.0), None);
    let silence = vec![0.0f32; secs(FS, 0.2)];
    run(&mut p, &silence, None, 64, 1);
    run(&mut fixed, &silence, None, 64, 1);
    let burst = noise(secs(FS, 0.1), 3, 0.5);
    assert_eq!(
        bits(&run(&mut p, &burst, None, 64, 1).0),
        bits(&run(&mut fixed, &burst, None, 64, 1).0)
    );
}

#[test]
fn a6_a_band_off_or_without_gain_drops_its_move() {
    let off = [
        BandParams {
            enabled: false,
            ..bell(1e3, 0.0)
        },
        BandParams {
            shape: Shape::Notch,
            ..bell(1e3, 0.0)
        },
    ];
    for off in off {
        let mut p = processor(FS, 1, bell(1e3, 0.0), Some(dynamics(-40.0, -12.0)));
        run(&mut p, &a3_signal(FS, 0.5), None, 16, 1);
        close(
            p.dynamic_state(1).expect("moving").move_db,
            -12.0,
            0.05,
            "moving",
        );
        p.set_band(1, Some(off));
        assert_eq!(p.dynamic_state(1), None);
        let (_, reads) = run(&mut p, &tone(FS, 4800, &[(0, -28.0)]), None, 16, 1);
        assert!(reads.iter().all(Option::is_none), "{off:?}");
        p.set_band(1, Some(bell(1e3, 0.0)));
        let (_, reads) = run(&mut p, &tone(FS, 16, &[(0, -28.0)]), None, 16, 1);
        assert_eq!(reads[0].expect("dynamic again").move_db, 0.0, "{off:?}");
    }
}

#[test]
fn a7_depth_scales_the_move() {
    let input = a3_signal(FS, 0.7);
    let d = Some(dynamics(-40.0, -12.0));
    // Depth 0 (static gain sent as 0): the static band, bit for bit, never a move.
    let mut p = processor(FS, 1, bell(1e3, 0.0), d);
    p.set_dynamic_depth(0.0);
    let (y, reads) = run(&mut p, &input, None, 16, 1);
    let (ys, _) = run(
        &mut processor(FS, 1, bell(1e3, 0.0), None),
        &input,
        None,
        16,
        1,
    );
    assert_eq!(bits(&y), bits(&ys));
    assert!(reads.iter().all(|r| r.is_some_and(|r| r.move_db == 0.0)));
    // Depth 1 → 0 while moving: the move releases (0 %) to exactly 0.0.
    let fast = Dynamics {
        release_pct: 0.0,
        ..dynamics(-40.0, -12.0)
    };
    let mut p = processor(FS, 1, bell(1e3, 0.0), Some(fast));
    run(&mut p, &input, None, 16, 1);
    p.set_dynamic_depth(0.0);
    let (_, reads) = run(&mut p, &tone(FS, secs(FS, 1.5), &[(0, -28.0)]), None, 16, 1);
    assert_eq!(last(&reads).move_db, 0.0);
    // Depth 2 doubles a −6 dB range; the knee follows R.
    let mut p = processor(FS, 1, bell(1e3, 0.0), Some(dynamics(-40.0, -6.0)));
    p.set_dynamic_depth(2.0);
    close(
        last(&run(&mut p, &input, None, 16, 1).1).move_db,
        -12.0,
        0.05,
        "Depth 2",
    );
    // A static gain past +30 (Depth-scaled, clamped by set_band) still hears its move:
    // 30 − 12 = 18 dB, as a static 18 dB band (not clamp(40 − 12) = 28).
    let mut p = processor(FS, 1, bell(1e3, 40.0), d);
    let (y, _) = run(&mut p, &input, None, 16, 1);
    let (ys, _) = run(
        &mut processor(FS, 1, bell(1e3, 18.0), None),
        &input,
        None,
        16,
        1,
    );
    close(
        heard_db(FS, &input, &y),
        heard_db(FS, &input, &ys),
        0.01,
        "clamped static + move",
    );
}

#[test]
fn a8_auto_gain_counts_the_static_gain() {
    let input = a3_signal(FS, 0.7);
    let mut dynamic = processor(FS, 1, bell(1e3, 6.0), Some(dynamics(-40.0, -12.0)));
    let mut fixed = processor(FS, 1, bell(1e3, 6.0), None);
    let reads = run(&mut dynamic, &input, None, 16, 1).1;
    run(&mut fixed, &input, None, 16, 1);
    close(last(&reads).move_db, -12.0, 0.05, "moving");
    assert_eq!(dynamic.auto_gain_target(), fixed.auto_gain_target());
}

#[test]
fn a9_reset_and_rate_clear_the_move_and_redesign_the_detector() {
    let mut p = processor(FS, 1, bell(1e3, 0.0), Some(dynamics(-40.0, -12.0)));
    run(&mut p, &a3_signal(FS, 0.5), None, 16, 1);
    let cleared = DynamicReadout {
        move_db: 0.0,
        level_db: LEVEL_FLOOR_DB,
        threshold_db: -40.0,
    };
    p.reset();
    assert_eq!(p.dynamic_state(1), Some(cleared));
    run(&mut p, &a3_signal(FS, 0.5), None, 16, 1);
    p.set_sample_rate(96_000.0);
    assert_eq!(p.dynamic_state(1), Some(cleared));
    let input = a3_signal(96_000.0, 0.7);
    let (out, reads) = run(&mut p, &input, None, 16, 1);
    let r = last(&reads);
    close(r.move_db, -12.0, 0.05, "96 kHz move");
    close(r.level_db, -28.0, 0.05, "96 kHz level");
    close(
        heard_db(96_000.0, &input, &out),
        -12.0,
        0.05,
        "96 kHz heard gain",
    );
}

#[test]
fn a10_non_finite_input_clears_the_move_within_a_chunk() {
    for bad in [f32::NAN, f32::INFINITY] {
        let mut p = processor(FS, 1, bell(1e3, 0.0), Some(dynamics(-40.0, -12.0)));
        let input = a3_signal(FS, 0.5);
        // One chunk short, so with the bad chunk the run keeps a reset twin's stride phase (an
        // even chunk count): the guard clears the move, not the phase of `REDESIGN_STRIDE`.
        run(&mut p, &input[..input.len() - 16], None, 16, 1);
        let mut block = tone(FS, 16, &[(0, -28.0)]);
        block[8] = bad;
        run(&mut p, &block, None, 16, 1);
        let r = p.dynamic_state(1).expect("still dynamic");
        assert_eq!((r.move_db, r.level_db), (0.0, LEVEL_FLOOR_DB), "{bad}");
        let mut twin = p.clone();
        twin.reset();
        let after = tone(FS, secs(FS, 0.1), &[(0, -28.0)]);
        let (y, _) = run(&mut p, &after, None, 16, 1);
        let (yt, _) = run(&mut twin, &after, None, 16, 1);
        assert!(y[..16].iter().all(|v| v.is_finite()), "{bad}");
        assert_eq!(bits(&y[16..]), bits(&yt[16..]), "{bad}");
    }
}

/// A +∞ in the key, inside a block that spans two chunks: the detector reads it as silence (a
/// non-finite key sample is 0.0), so the key's quiet tone keeps the band at rest.
#[test]
fn a10_an_infinite_key_sample_reads_as_cleared_at_the_next_tick() {
    let input = tone(FS, secs(FS, 0.3), &[(0, -28.0)]);
    let key = tone(FS, secs(FS, 0.3), &[(0, -50.0)]);
    let mut p = processor(FS, 1, bell(1e3, 0.0), Some(dynamics(-40.0, -12.0)));
    p.set_dynamic_source(1, true);
    let n = secs(FS, 0.2) / CHUNK * CHUNK;
    run(&mut p, &input[..n], Some(&key[..n]), 32, 1);
    let mut twin = p.clone();
    let mut bad_key = key[n..n + 32].to_vec();
    bad_key[8] = f32::INFINITY;
    let (y, _) = run(&mut p, &input[n..n + 32], Some(&bad_key), 32, 1);
    let (yt, _) = run(&mut twin, &input[n..n + 32], Some(&key[n..n + 32]), 32, 1);
    assert_eq!(bits(&y), bits(&yt));
}

#[test]
fn a11_the_key_and_block_splits() {
    let input = a3_signal(FS, 0.5);
    let d = Some(dynamics(-40.0, -12.0));
    // A band on the sidechain reading a copy of the input = a band on the input.
    let mut keyed = processor(FS, 1, bell(1e3, 0.0), d);
    keyed.set_dynamic_source(1, true);
    let (yk, _) = run(&mut keyed, &input, Some(&input), 64, 1);
    let (y, reads) = run(
        &mut processor(FS, 1, bell(1e3, 0.0), d),
        &input,
        None,
        64,
        1,
    );
    assert_eq!(bits(&yk), bits(&y));
    close(last(&reads).move_db, -12.0, 0.05, "moving");
    // A silent key: no move on the sidechain; the input decides while the source is off.
    let silent = vec![0.0f32; input.len()];
    for (sidechain, expected) in [(true, 0.0), (false, -12.0)] {
        let mut p = processor(FS, 1, bell(1e3, 0.0), d);
        p.set_dynamic_source(1, sidechain);
        let (_, reads) = run(&mut p, &input, Some(&silent), 64, 1);
        close(last(&reads).move_db, expected, 0.05, "silent key");
        if sidechain {
            assert!(reads.iter().all(|r| r.is_some_and(|r| r.move_db == 0.0)));
        }
    }
    // Any block split gives the same output, with and without a key.
    let key = tone(
        FS,
        input.len(),
        &[(0, -60.0), (secs(FS, 0.1), -20.0), (secs(FS, 0.3), -45.0)],
    );
    for key in [None, Some(key.as_slice())] {
        let outs: Vec<Vec<u32>> = [1, 7, 16, 61, 1000]
            .into_iter()
            .map(|block| {
                let mut p = processor(FS, 1, bell(1e3, 0.0), d);
                p.set_dynamic_source(1, key.is_some());
                bits(&run(&mut p, &input, key, block, 1).0)
            })
            .collect();
        assert!(
            outs.windows(2).all(|w| w[0] == w[1]),
            "key {}",
            key.is_some()
        );
    }
}

/// A band on the sidechain with no key hears silence and stays at rest (no fallback to the
/// input); with the source off the input moves it.
#[test]
fn a11_the_sidechain_without_a_key_is_silence() {
    let input = a3_signal(FS, 0.7);
    let d = Some(dynamics(-40.0, -12.0));
    for (sidechain, expected) in [(true, 0.0), (false, -12.0)] {
        let mut p = processor(FS, 1, bell(1e3, 0.0), d);
        p.set_dynamic_source(1, sidechain);
        let (out, reads) = run(&mut p, &input, None, 64, 1);
        close(last(&reads).move_db, expected, 0.05, "no key");
        if sidechain {
            assert!(reads.iter().all(|r| r.is_some_and(|r| r.move_db == 0.0)));
            let (fixed, _) = run(
                &mut processor(FS, 1, bell(1e3, 0.0), None),
                &input,
                None,
                64,
                1,
            );
            assert_eq!(bits(&out), bits(&fixed));
        }
    }
}

/// #46's timing reaches the processor: a3 with attack and release 50 %; the step to a readout
/// move ≤ −10.8 dB (90 % of −12) takes #46's 1 kHz cell, 7.9 ms ± 10 %.
#[test]
fn a12_the_attack_time_reaches_the_processor() {
    let input = a3_signal(FS, 0.5);
    let mut p = processor(FS, 1, bell(1e3, 0.0), Some(dynamics(-40.0, -12.0)));
    let (_, reads) = run(&mut p, &input, None, CHUNK, 1);
    let step = secs(FS, 0.2) / CHUNK;
    let k = reads[step..]
        .iter()
        .position(|r| r.is_some_and(|r| r.move_db <= -10.8))
        .expect("reaches 90 %");
    // Readout k (after block step + k) is the tick at that block's start.
    let t90_ms = (k * CHUNK) as f64 / FS * 1e3;
    println!("a12: t90 {t90_ms:.3} ms");
    close(t90_ms, 7.9, 0.79, "attack t90 (ms)");
    assert!(
        reads[step + 1].is_some_and(|r| r.move_db > -10.8),
        "not instant"
    );
}

/// Auto on, R −12, a steady tone at −20 for 1 s: the threshold is −20 − 12 − 0.15 dBFS, and the
/// manual threshold has no effect.
#[test]
fn a13_auto_threshold_reaches_the_processor() {
    let input = tone(FS, secs(FS, 1.0), &[(0, -20.0)]);
    let reads: Vec<Vec<Option<DynamicReadout>>> = [-80.0, 0.0]
        .into_iter()
        .map(|manual| {
            let d = Dynamics {
                auto: true,
                ..dynamics(manual, -12.0)
            };
            run(
                &mut processor(FS, 1, bell(1e3, 0.0), Some(d)),
                &input,
                None,
                16,
                1,
            )
            .1
        })
        .collect();
    close(last(&reads[0]).threshold_db, -32.15, 0.05, "Auto threshold");
    assert_eq!(reads[0], reads[1]);
}

#[test]
fn key_channels_short_or_many_are_safe() {
    let mut p = EqProcessor::new(FS, 2);
    p.set_band(0, Some(bell(1e3, 0.0)));
    p.set_dynamics(0, Some(dynamics(-40.0, -12.0)));
    p.set_dynamic_source(0, true);
    let (mut l, mut r) = (vec![0.1f32; 64], vec![0.1f32; 64]);
    let (k0, k1, k2) = (vec![0.5f32; 10], vec![0.5f32; 64], vec![0.5f32; 200]);
    p.process_with_key(&mut [&mut l, &mut r], Some(&[&k0, &k1, &k2]));
    p.process_with_key(&mut [&mut l, &mut r], Some(&[]));
    assert!(l.iter().chain(&r).all(|v| v.is_finite()));
    assert!(p.dynamic_state(0).is_some());
}

/// Review C1: a new attack setting reaches the smoother. Settled at rest (attack 50 %, tone
/// below T), the attack goes to 100 %, then the tone steps: t90 is #46's 100 % 1 kHz cell,
/// 89.8 ms ± 10 % (50 % would give 7.9 ms).
#[test]
fn c1_an_attack_change_recomputes_the_smoother_times() {
    let input = a3_signal(FS, 0.8);
    let mut p = processor(FS, 1, bell(1e3, 0.0), Some(dynamics(-40.0, -12.0)));
    let step = secs(FS, 0.2);
    let (_, rest) = run(&mut p, &input[..step], None, CHUNK, 1);
    assert_eq!(last(&rest).move_db, 0.0, "at rest before the change");
    p.set_dynamics(
        1,
        Some(Dynamics {
            attack_pct: 100.0,
            ..dynamics(-40.0, -12.0)
        }),
    );
    let (_, reads) = run(&mut p, &input[step..], None, CHUNK, 1);
    let k = reads
        .iter()
        .position(|r| r.is_some_and(|r| r.move_db <= -10.8))
        .expect("reaches 90 %");
    let t90_ms = (k * CHUNK) as f64 / FS * 1e3;
    println!("c1: t90 at attack 100 % {t90_ms:.3} ms");
    close(t90_ms, 89.8, 8.98, "attack 100 % t90 (ms)");
}

/// Review C2: Depth NaN reads as 1, ±∞ and out-of-range values clamp to 0 … 2; band indices
/// past the last slot are ignored by every setter and read `None`.
#[test]
fn c2_depth_and_indices_out_of_range() {
    let input = a3_signal(FS, 0.7);
    let reads_at = |depth: f64| {
        let mut p = processor(FS, 1, bell(1e3, 0.0), Some(dynamics(-40.0, -6.0)));
        p.set_dynamic_depth(depth);
        run(&mut p, &input, None, 16, 1)
    };
    let (y1, r1) = reads_at(1.0);
    let (y2, r2) = reads_at(2.0);
    let (y0, r0) = reads_at(0.0);
    close(last(&r2).move_db, -12.0, 0.05, "Depth 2");
    close(last(&r1).move_db, -6.0, 0.05, "Depth 1");
    assert!(r0.iter().all(|r| r.is_some_and(|r| r.move_db == 0.0)));
    for (depth, (y, r)) in [
        (f64::NAN, (&y1, &r1)),
        (5.0, (&y2, &r2)),
        (f64::INFINITY, (&y2, &r2)),
        (-1.0, (&y0, &r0)),
        (f64::NEG_INFINITY, (&y0, &r0)),
    ] {
        let (yd, rd) = reads_at(depth);
        assert_eq!(&rd, r, "Depth {depth}");
        assert_eq!(bits(&yd), bits(y), "Depth {depth}");
    }
    // Out-of-range indices: no-ops, the output is the untouched twin's.
    let mut p = processor(FS, 1, bell(1e3, 0.0), Some(dynamics(-40.0, -12.0)));
    let mut twin = processor(FS, 1, bell(1e3, 0.0), Some(dynamics(-40.0, -12.0)));
    p.set_dynamics(24, Some(dynamics(-80.0, 30.0)));
    p.set_dynamics(usize::MAX, None);
    p.set_dynamic_source(24, true);
    p.set_dynamic_source(usize::MAX, true);
    let (y, r) = run(&mut p, &input, None, 16, 1);
    let (yt, rt) = run(&mut twin, &input, None, 16, 1);
    assert_eq!(bits(&y), bits(&yt));
    assert_eq!(r, rt);
    assert_eq!(p.dynamic_state(24), None);
    assert_eq!(p.dynamic_state(usize::MAX), None);
    assert!((2..24).chain([0]).all(|i| p.dynamic_state(i).is_none()));
}

/// Processes `input` on both channels of a stereo processor in 512-sample blocks; the left
/// output (the right one is checked equal).
fn run_stereo(p: &mut EqProcessor, input: &[f32]) -> Vec<f32> {
    let (mut l, mut r) = (input.to_vec(), input.to_vec());
    for (bl, br) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
        p.process(&mut [bl, br]);
    }
    assert_eq!(bits(&l), bits(&r), "both channels alike");
    l
}

/// The readout is the move heard, after the ±30 dB clamp. A Bell at ∓25 dB with a
/// ∓12 dB range driven full (a tone at −10 dBFS, 20 dB over T −30) hears ∓5 of its move: the
/// band sits at ∓30 dB at 1 kHz and reports ∓5.00. The same band at 0 dB reports the whole ∓12.
#[test]
fn s3_the_readout_is_the_move_heard_after_the_clamp() {
    let input = tone(FS, secs(FS, 2.0), &[(0, -10.0)]);
    for (sign, what) in [(-1.0, "cut"), (1.0, "boost")] {
        let mut p = EqProcessor::new(FS, 2);
        p.set_band(0, Some(bell(1e3, 25.0 * sign)));
        p.set_dynamics(0, Some(dynamics(-30.0, 12.0 * sign)));
        let y = run_stereo(&mut p, &input);
        let r = p.dynamic_state(0).expect("running");
        let heard = heard_db(FS, &input, &y);
        println!("s3 {what}: move {:.4} heard {heard:.4}", r.move_db);
        close(r.move_db, 5.0 * sign, 0.01, what);
        close(heard, 30.0 * sign, 0.01, what);
        // Away from the clamp the move heard is the move asked.
        let mut p = EqProcessor::new(FS, 2);
        p.set_band(0, Some(bell(1e3, 0.0)));
        p.set_dynamics(0, Some(dynamics(-30.0, 12.0 * sign)));
        run_stereo(&mut p, &input);
        close(
            p.dynamic_state(0).expect("running").move_db,
            12.0 * sign,
            0.01,
            what,
        );
    }
}

/// The heard move with the Depth-scaled static gain: static +20 dB at Depth 200 % arrives
/// clamped to +30, the move (−12 × 2 = −24) is heard as +6 dB, inside the clamp, so the readout is the whole −24.
#[test]
fn s3_depth_200_reports_the_whole_move_inside_the_clamp() {
    let input = a3_signal(FS, 0.7);
    let mut p = processor(FS, 1, bell(1e3, 40.0), Some(dynamics(-40.0, -12.0)));
    p.set_dynamic_depth(2.0);
    let (y, reads) = run(&mut p, &input, None, 16, 1);
    let (ys, _) = run(
        &mut processor(FS, 1, bell(1e3, 6.0), None),
        &input,
        None,
        16,
        1,
    );
    close(last(&reads).move_db, -24.0, 0.01, "Depth 2 move");
    close(
        heard_db(FS, &input, &y),
        heard_db(FS, &input, &ys),
        0.01,
        "heard as +6",
    );
}

/// The times of one step run (ms): attack t90, release t50, release t90, from the readout's
/// move. A tone at the band (Bell 1 kHz Q 1, R −12, T −42) at −50 dBFS steps to −28 (14 dB
/// over T, the review's step) at ≈ 0.5 s and back to −50 at ≈ 2 s, both steps on a 512-sample
/// boundary. (A step 20 dB over reads attack 0 % t90 2.667 ms at 48 and 96 kHz.) The run
/// is 512-sample blocks; a twin in `CHUNK` blocks gives the same output bits and, at each 512
/// block end, the same readout, and its readout after every `CHUNK` is the time resolution
/// (a 512-block readout alone resolves 10.7 ms at 48 kHz).
fn step_times(fs: f64, attack_pct: f64, release_pct: f64) -> (f64, f64, f64) {
    let at = |s: f64| ((fs * s / 512.0).round() as usize) * 512;
    let (on, off) = (at(0.5), at(2.0));
    let input = tone(fs, at(5.0), &[(0, -50.0), (on, -28.0), (off, -50.0)]);
    let d = Some(Dynamics {
        attack_pct,
        release_pct,
        ..dynamics(-42.0, -12.0)
    });
    let (y512, reads512) = run(
        &mut processor(fs, 1, bell(1e3, 0.0), d),
        &input,
        None,
        512,
        1,
    );
    let (y, reads) = run(
        &mut processor(fs, 1, bell(1e3, 0.0), d),
        &input,
        None,
        CHUNK,
        1,
    );
    assert_eq!(bits(&y512), bits(&y), "{fs}: block split");
    for (j, r) in reads512.iter().enumerate() {
        assert_eq!(*r, reads[(j + 1) * (512 / CHUNK) - 1], "{fs}: readout {j}");
    }
    let moves: Vec<f64> = reads.iter().map(|r| r.expect("running").move_db).collect();
    let first = |from: usize, hit: &dyn Fn(f64) -> bool| {
        let k = moves[from / CHUNK..].iter().position(|&m| hit(m));
        (k.expect("reached") * CHUNK) as f64 / fs * 1e3
    };
    let t = (
        first(on, &|m| m <= -10.8),
        first(off, &|m| m >= -6.0),
        first(off, &|m| m >= -1.2),
    );
    println!(
        "fs {fs:>6}: attack {attack_pct} % t90 {:.3} ms | release {release_pct} % t50 {:.3} t90 {:.3} ms",
        t.0, t.1, t.2
    );
    t
}

/// The 32-sample update keeps the attack / release times at every rate. Measured
/// (review §3, 48 kHz): 50 %: attack t90 8.0 ms, release t50 / t90 231 / 622 ms; 0 %: attack
/// t90 2.9 – 3.3 ms, release t50 / t90 90 / 269 ms. 48 kHz runs too, as the times' anchor.
#[test]
fn s1_the_times_hold_at_44_1_96_and_192_khz() {
    for fs in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        let (a, r50, r90) = step_times(fs, 50.0, 50.0);
        close(a, 8.0, 0.2, &format!("{fs}: attack 50 % t90"));
        close(r50, 231.0, 2.0, &format!("{fs}: release 50 % t50"));
        close(r90, 622.0, 2.0, &format!("{fs}: release 50 % t90"));
        let (a, r50, r90) = step_times(fs, 0.0, 0.0);
        assert!((2.9..=3.4).contains(&a), "{fs}: attack 0 % t90 {a:.3}");
        close(r50, 90.0, 2.0, &format!("{fs}: release 0 % t50"));
        close(r90, 269.0, 3.0, &format!("{fs}: release 0 % t90"));
    }
}
