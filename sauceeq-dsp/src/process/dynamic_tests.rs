//! 47b: the per-sample coefficient ramp of a moving dynamic band and the fallback consts
//! (`dynamic.rs` `SKIP_SMALL_MOVES_DB`, `REDESIGN_STRIDE`, `INTERPOLATE`), switched through
//! [`EqProcessor::set_tuning`].
//!
//! 48 kHz, Bell 1 kHz Q 1 12 dB/oct, static 0 dB, Depth 1 unless a test says otherwise.
// Tests may index, unwrap and panic: a panic is a failed test, not an audio-path bug.
#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use super::dynamic::Tuning;
use super::{CHUNK, Change, DESIGN, EqProcessor, Path, Ramp, Structure, change, structure};
use crate::band::{BandParams, Dynamics, Shape, Slope};
use crate::filter::{self, Biquad, Sections};
use std::f64::consts::PI;

const FS: f64 = 48_000.0;
const SLOT: usize = 1;

fn bell(db: f64) -> BandParams {
    BandParams {
        shape: Shape::Bell,
        slope: Slope::DbPerOct(12.0),
        freq_hz: 1_000.0,
        gain_db: db,
        q: 1.0,
        enabled: true,
    }
}

fn dynamics(threshold_db: f64, range_db: f64, attack_pct: f64, release_pct: f64) -> Dynamics {
    Dynamics {
        range_db,
        threshold_db,
        auto: false,
        attack_pct,
        release_pct,
        free: None,
    }
}

fn tuning(skip_db: f64, stride: usize, interpolate: bool) -> Tuning {
    Tuning {
        skip_db,
        stride,
        interpolate,
    }
}

fn secs(s: f64) -> usize {
    (FS * s).round() as usize
}

/// A 1 kHz sine whose peak in dBFS is `db(n)` at sample `n`.
fn sine(n: usize, db: impl Fn(usize) -> f64) -> Vec<f32> {
    (0..n)
        .map(|i| (10f64.powf(db(i) / 20.0) * (2.0 * PI * 1e3 * i as f64 / FS).sin()) as f32)
        .collect()
}

/// b1's signal: −50 dBFS for 20 ms, a 1 ms ramp linear in dB to −28, held 60 ms.
fn zipper_signal() -> Vec<f32> {
    let (a, b) = (secs(0.020), secs(0.021));
    sine(secs(0.081), |i| match i {
        _ if i < a => -50.0,
        _ if i < b => -50.0 + 22.0 * (i - a) as f64 / (b - a) as f64,
        _ => -28.0,
    })
}

/// The a3 signal: −50, then −28 from 0.2 s, `s` seconds.
fn a3_signal(s: f64) -> Vec<f32> {
    let step = secs(0.2);
    sine(secs(s), |i| if i < step { -50.0 } else { -28.0 })
}

fn processor(t: Tuning, params: BandParams, d: Dynamics, channels: usize) -> EqProcessor {
    let mut p = EqProcessor::new(FS, channels);
    p.set_tuning(t);
    p.set_band(SLOT, Some(params));
    p.set_dynamics(SLOT, Some(d));
    p
}

/// Mono `input` in `block`-sample blocks; the readout move after each block (`NaN`: none).
fn run(p: &mut EqProcessor, input: &[f32], block: usize) -> (Vec<f32>, Vec<f64>) {
    let mut out = input.to_vec();
    let mut moves = Vec::new();
    for buf in out.chunks_mut(block) {
        p.process(&mut [buf]);
        moves.push(p.dynamic_state(SLOT).map_or(f64::NAN, |r| r.move_db));
    }
    (out, moves)
}

fn bits(x: &[f32]) -> Vec<u32> {
    x.iter().map(|v| v.to_bits()).collect()
}

/// b1's error in dB: the band (T −40, R −12, attack 0 %) on [`zipper_signal`] in 16-sample
/// blocks against the same cascade re-designed every sample at a gain linear in dB from the
/// previous stride tick's move to this one's, over the ramp (`stride · 16` samples).
fn zipper_db(t: Tuning) -> f64 {
    let input = zipper_signal();
    let mut p = processor(t, bell(0.0), dynamics(-40.0, -12.0, 0.0, 50.0), 1);
    let (out, moves) = run(&mut p, &input, CHUNK);
    let len = t.ramp_len();
    let mut state = [[0.0f64; 2]; 8];
    let (mut prev, mut cur) = (0.0, 0.0);
    let mut peak = 0.0f64;
    for (n, (&x, &y)) in input.iter().zip(&out).enumerate() {
        let j = n % len;
        if j == 0 {
            prev = cur;
            cur = moves[n / CHUNK];
        }
        let gain = prev + (cur - prev) * (j + 1) as f64 / len as f64;
        let sections = filter::design(&bell(gain), DESIGN, FS).unwrap();
        let mut v = f64::from(x);
        for (s, z) in sections.as_slice().iter().zip(state.iter_mut()) {
            let w = s.b0 * v + z[0];
            z[0] = s.b1 * v - s.a1 * w + z[1];
            z[1] = s.b2 * v - s.a2 * w;
            v = w;
        }
        peak = peak.max((f64::from(y) - v).abs());
    }
    assert!(moves.iter().any(|&m| m < -11.0), "the band moved");
    20.0 * (peak / 10f64.powf(-28.0 / 20.0)).log10()
}

/// a3 (attack / release 50 %, T −40, R −12): heard gain over the last 50 ms and the readout
/// move both −12.00 ± 0.05 dB.
fn a3_settles(t: Tuning) {
    let input = a3_signal(0.7);
    let mut p = processor(t, bell(0.0), dynamics(-40.0, -12.0, 50.0, 50.0), 1);
    let (out, moves) = run(&mut p, &input, CHUNK);
    let n = secs(0.05);
    let rms = |x: &[f32]| {
        let t = &x[x.len() - n..];
        (t.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / n as f64).sqrt()
    };
    let heard = 20.0 * (rms(&out) / rms(&input)).log10();
    let last = *moves.last().unwrap();
    assert!((heard + 12.0).abs() <= 0.05, "{t:?}: heard {heard:.4}");
    assert!((last + 12.0).abs() <= 0.05, "{t:?}: move {last:.4}");
}

/// a5 (release 0 %): after `set_dynamics(None)` the readout reaches 0.0 exactly, then the band
/// drops its dynamics for good.
fn a5_releases(t: Tuning) {
    let mut p = processor(t, bell(0.0), dynamics(-40.0, -12.0, 50.0, 0.0), 1);
    run(&mut p, &a3_signal(0.7), CHUNK);
    p.set_dynamics(SLOT, None);
    let (_, moves) = run(&mut p, &sine(secs(2.0), |_| -28.0), CHUNK);
    let zero = moves.iter().position(|&m| m == 0.0);
    let gone = moves.iter().position(|m| m.is_nan());
    let (zero, gone) = (zero.expect("reaches 0.0"), gone.expect("drops"));
    assert!(
        zero < gone && moves[gone..].iter().all(|m| m.is_nan()),
        "{t:?}"
    );
}

#[test]
fn b1_zipper_interpolated_is_15_db_below_stepped() {
    let stepped = zipper_db(tuning(0.0, 1, false));
    let interpolated = zipper_db(tuning(0.0, 1, true));
    println!("b1: stepped {stepped:.2} dB, interpolated {interpolated:.2} dB");
    assert!((stepped - STEPPED_DB).abs() <= 1.0, "stepped {stepped:.2}");
    assert!(interpolated <= INTERPOLATED_DB + 3.0, "{interpolated:.2}");
    assert!(
        interpolated <= stepped - 15.0,
        "{interpolated:.2} vs {stepped:.2}"
    );
}

/// b1's measured errors (this processor, 2026-12-07), pinned ± 1 dB / + 3 dB.
const STEPPED_DB: f64 = -20.84;
const INTERPOLATED_DB: f64 = -72.95;

#[test]
fn b2_skipping_small_moves_stays_accurate() {
    let skip = tuning(0.05, 1, true);
    let stepped = zipper_db(tuning(0.0, 1, false));
    let skipped = zipper_db(skip);
    println!("b2: skip 0.05 dB {skipped:.2} dB (stepped {stepped:.2})");
    assert!(
        skipped <= -40.0 && skipped <= stepped - 15.0,
        "{skipped:.2}"
    );
    a3_settles(skip);
    a5_releases(skip);
}

/// The release to 0 (47b review): the band (T −40, R −12, attack 0 %, release `release_pct`)
/// at its full move under −28 dBFS for 0.3 s, then the tone drops to −50 dBFS for 11.7 s and the
/// move releases to exactly 0.0, in 16-sample blocks. Returns the output, the designed move
/// after each block and the input.
fn release_run(t: Tuning, release_pct: f64) -> (Vec<f32>, Vec<f64>, Vec<f32>) {
    let drop = secs(0.3);
    let input = sine(secs(12.0), |i| if i < drop { -28.0 } else { -50.0 });
    let mut p = processor(t, bell(0.0), dynamics(-40.0, -12.0, 0.0, release_pct), 1);
    let (out, moves) = run(&mut p, &input, CHUNK);
    assert!(moves[drop / CHUNK - 1] < -11.9, "{t:?}: full move first");
    assert_eq!(
        *moves.last().unwrap(),
        0.0,
        "{t:?}: released to exactly 0.0"
    );
    (out, moves, input)
}

/// What the skip does to a release to 0, in dB re the released tone's peak (−50 dBFS), over
/// the release (from the drop to the end): `zipper` — the run against the same cascade
/// re-designed every sample along its own designed moves (as [`zipper_db`]), and the largest
/// sample-to-sample step of that error; `off` — the run against the skip-off run, and the
/// largest sample-to-sample step of that difference (a click when a skipped move lands);
/// `landing` — the largest designed-move change of one tick in the release's last 0.5 dB, in dB.
struct ReleaseZipper {
    zipper: f64,
    zipper_step: f64,
    off: f64,
    off_step: f64,
    landing: f64,
}

fn release_zipper(t: Tuning, release_pct: f64) -> ReleaseZipper {
    let (out, moves, input) = release_run(t, release_pct);
    let (off_out, _, _) = release_run(tuning(0.0, 1, true), release_pct);
    let from = secs(0.3);
    let len = t.ramp_len();
    let mut state = [[0.0f64; 2]; 8];
    let (mut prev, mut cur) = (0.0, 0.0);
    let (mut zipper, mut zipper_step, mut off, mut off_step) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let (mut last_e, mut last_d) = (0.0, 0.0);
    for (n, (&x, &y)) in input.iter().zip(&out).enumerate() {
        let j = n % len;
        if j == 0 {
            prev = cur;
            cur = moves[n / CHUNK];
        }
        let gain = prev + (cur - prev) * (j + 1) as f64 / len as f64;
        let sections = filter::design(&bell(gain), DESIGN, FS).unwrap();
        let mut v = f64::from(x);
        for (s, z) in sections.as_slice().iter().zip(state.iter_mut()) {
            let w = s.b0 * v + z[0];
            z[0] = s.b1 * v - s.a1 * w + z[1];
            z[1] = s.b2 * v - s.a2 * w;
            v = w;
        }
        let e = f64::from(y) - v;
        let d = f64::from(y) - f64::from(off_out[n]);
        if n >= from {
            zipper = zipper.max(e.abs());
            zipper_step = zipper_step.max((e - last_e).abs());
            off = off.max(d.abs());
            off_step = off_step.max((d - last_d).abs());
        }
        (last_e, last_d) = (e, d);
    }
    let landing = moves[from / CHUNK..]
        .windows(2)
        .filter(|w| w[0] > -0.5)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0f64, f64::max);
    let db = |x: f64| 20.0 * (x / 10f64.powf(-50.0 / 20.0)).log10();
    ReleaseZipper {
        zipper: db(zipper),
        zipper_step: db(zipper_step),
        off: db(off),
        off_step: db(off_step),
        landing,
    }
}

/// The skip's release to 0 at release 0, 50 and 100 % (measured 2026-12-07, dB re the −50 dBFS
/// tone). The skip is off while the move's target is 0.0, so a release designs every tick: the
/// shipped tuning (skip and stride 2) has zipper −79.81 / −78.52 / −82.14 dB against the
/// per-sample design (largest sample step −84.75 / −83.30 / −91.87), −69.54 / −76.66 / −80.23 dB
/// against the skip-off run (largest step −87.22 / −91.16 / −89.02), landing 0.0030 / 0.0014 /
/// 0.0010 dB; the skip alone is the skip-off run's zipper (−82.71 / −81.49 / −78.30 dB, landing
/// 0.0015 / 0.0010 / 0.0010). Before that rule each skipped move landed as one ramped step of
/// just over 0.05 dB: shipped zipper −46.29 / −57.61 / −69.42 dB, against skip off −44.91 /
/// −44.84 / −44.83 (the 0.05 dB lag itself), landing 0.0518 / 0.0507 / 0.0502 dB; the skip alone
/// −55.55 / −49.07 / −49.31 dB. Stepping every tick without the skip is −62.68 / −70.16 / −74.53
/// dB. Pinned for both: zipper and largest steps ≤ −75 dB, against skip off ≤ −65 dB, landing
/// ≤ 0.005 dB.
#[test]
fn b2_the_skip_on_a_release_to_0() {
    for release_pct in [0.0, 50.0, 100.0] {
        let on = release_zipper(tuning(0.05, 1, true), release_pct);
        let both = release_zipper(tuning(0.05, 2, true), release_pct);
        let base = release_zipper(tuning(0.0, 1, true), release_pct);
        let stepped = release_zipper(tuning(0.0, 1, false), release_pct);
        println!(
            "release {release_pct} %: skip and stride 2: zipper {:.2} dB (largest step {:.2} \
             dB), against skip off {:.2} dB (largest step {:.2} dB), landing {:.4} dB",
            both.zipper, both.zipper_step, both.off, both.off_step, both.landing
        );
        println!(
            "release {release_pct} %: skip on: zipper {:.2} dB (largest step {:.2} dB), against \
             skip off {:.2} dB (largest step {:.2} dB), landing {:.4} dB; skip off: zipper {:.2} \
             dB (largest step {:.2} dB), landing {:.4} dB; stepped: zipper {:.2} dB",
            on.zipper,
            on.zipper_step,
            on.off,
            on.off_step,
            on.landing,
            base.zipper,
            base.zipper_step,
            base.landing,
            stepped.zipper
        );
        for (name, r) in [("skip", &on), ("skip and stride 2", &both)] {
            let t = format!("{release_pct} % {name}");
            assert!(r.zipper <= -75.0, "{t}: {:.2}", r.zipper);
            assert!(r.zipper_step <= -75.0, "{t}: {:.2}", r.zipper_step);
            assert!(r.off <= -65.0, "{t}: {:.2}", r.off);
            assert!(r.off_step <= -75.0, "{t}: {:.2}", r.off_step);
            assert!(r.landing <= 0.005, "{t}: {:.4}", r.landing);
        }
        let t = release_pct;
        assert!(base.landing <= 0.002, "{t}: {:.4}", base.landing);
    }
}

/// A slow bounded band with the skip on: a 12 Hz Bell, Q 10, 96 dB/oct, static 0 dB, boosting (T −60,
/// R +6, attack 0 %) under a steady tone far over its threshold. Its slow poles hold the
/// onset bound's step below the skip's 0.05 dB for many ticks; the designed move still trails
/// the move by 0.05 dB or more there, so it re-designs on every tick and lands on the move
/// exactly once the move holds still. With the skip alone and with stride 2 as well (the
/// shipped tuning; a stride tick's step is twice as large there).
#[test]
fn b2_a_slow_bounded_band_reaches_its_move_with_the_skip_on() {
    let band = BandParams {
        freq_hz: 12.0,
        q: 10.0,
        slope: Slope::DbPerOct(96.0),
        ..bell(0.0)
    };
    let input: Vec<f32> = (0..secs(4.0))
        .map(|i| (0.1 * (2.0 * PI * 12.0 * i as f64 / FS).sin()) as f32)
        .collect();
    for t in [tuning(0.05, 1, true), tuning(0.05, 2, true)] {
        let mut p = processor(t, band, dynamics(-60.0, 6.0, 0.0, 0.0), 1);
        let mut out = input.clone();
        let (mut small, mut last) = (0, 0.0);
        let mut landed = None;
        for (k, buf) in out.chunks_mut(CHUNK).enumerate() {
            p.process(&mut [buf]);
            let d = &p.bands[SLOT].dynamics;
            let step = d.designed - last;
            if step > 0.0 && step < 0.05 && d.g() - d.designed >= 0.05 {
                small += 1;
            }
            if landed.is_none() && d.designed == d.g() && d.g() > 5.0 {
                landed = Some(k);
            }
            last = d.designed;
        }
        let d = &p.bands[SLOT].dynamics;
        println!(
            "slow band {t:?}: {small} ticks stepped < 0.05 dB while trailing; landed at chunk \
             {landed:?}, move {} designed {}",
            d.g(),
            d.designed
        );
        assert!(small >= 100, "{t:?}: {small}");
        assert!(landed.is_some(), "{t:?}: landed");
        assert_eq!(d.designed.to_bits(), d.g().to_bits(), "{t:?}: on the move");
    }
}

#[test]
fn b3_stride_2() {
    let stride = tuning(0.0, 2, true);
    let stepped = zipper_db(tuning(0.0, 1, false));
    let strided = zipper_db(stride);
    println!("b3: stride 2 {strided:.2} dB (stepped, stride 1: {stepped:.2})");
    assert!(strided <= stepped - 15.0, "{strided:.2}");
    a3_settles(stride);
    a5_releases(stride);
    // Block splits, with the input or a key as the source: bit-identical.
    let input = a3_signal(0.4);
    for sidechain in [false, true] {
        let outputs: Vec<Vec<u32>> = [1, 7, 16, 61, 1000]
            .into_iter()
            .map(|block| {
                let mut p = processor(stride, bell(0.0), dynamics(-40.0, -12.0, 50.0, 50.0), 1);
                p.set_dynamic_source(SLOT, sidechain);
                let mut out = input.clone();
                for (k, buf) in out.chunks_mut(block).enumerate() {
                    let key = &input[k * block..k * block + buf.len()];
                    p.process_with_key(&mut [buf], Some(&[key]));
                }
                assert!(p.dynamic_state(SLOT).unwrap().move_db < -11.0);
                bits(&out)
            })
            .collect();
        assert!(outputs.iter().all(|o| *o == outputs[0]), "{sidechain}");
    }
    // A frequency glide while the band moves re-designs every chunk, so a tick off the stride
    // starts a ramp while the stride tick's is half run: it starts from the coefficients the
    // set ran at its last sample (B1), computed here from the running ramp's own fields.
    let mut p = processor(stride, bell(0.0), dynamics(-40.0, -12.0, 50.0, 50.0), 1);
    let mut out = input.clone();
    let glide_at = (secs(0.205) / CHUNK) * CHUNK;
    let mut interrupted = 0;
    let mut n = 0;
    while n < out.len() {
        if n == glide_at {
            assert!(p.dynamic_state(SLOT).unwrap().move_db < -1.0, "mid-move");
            p.set_band(
                SLOT,
                Some(BandParams {
                    freq_hz: 1_200.0,
                    ..bell(0.0)
                }),
            );
        }
        let prev = p.bands[SLOT].active;
        p.process(&mut [&mut out[n..n + 1]]);
        let now = p.bands[SLOT].active;
        if prev.ramp.len > 0 && now.ramp.len > 0 && now.ramp.pos == 1 {
            interrupted += 1;
            let u = 1.0 - prev.ramp.pos as f64 / prev.ramp.len as f64;
            assert!(u > 0.0 && u < 1.0, "{u}");
            for (k, s) in prev.sections.as_slice().iter().enumerate() {
                let f = prev.ramp.from[k];
                let want = [
                    s.b0 + (f.b0 - s.b0) * u,
                    s.b1 + (f.b1 - s.b1) * u,
                    s.b2 + (f.b2 - s.b2) * u,
                    s.a1 + (f.a1 - s.a1) * u,
                    s.a2 + (f.a2 - s.a2) * u,
                ];
                let got = now.ramp.from[k];
                let got = [got.b0, got.b1, got.b2, got.a1, got.a2];
                for (g, w) in got.iter().zip(want) {
                    assert!(
                        (g - w).abs() <= 1e-12,
                        "tick at {n}, section {k}: {g} vs {w}"
                    );
                }
            }
        }
        p.process(&mut [&mut out[n + 1..n + CHUNK]]);
        n += CHUNK;
    }
    println!("b3: {interrupted} ticks started a ramp while one ran");
    assert!(interrupted >= 1);
    assert!(out.iter().all(|v| v.is_finite()));
}

/// C1 (B1): a ramp that starts while one runs starts from the running ramp's value at its last
/// run sample (`pos` samples run: sample `pos − 1`, `1 − w = 1 − pos / len`), and from `from`
/// itself before the first sample.
#[test]
fn c1_an_interrupted_ramp_starts_from_its_current_value() {
    let new1 = filter::design(&bell(-6.0), DESIGN, FS).unwrap();
    let new2 = filter::design(&bell(-9.0), DESIGN, FS).unwrap();
    let from = filter::design(&bell(-3.0), DESIGN, FS).unwrap();
    let mut f = [Biquad::IDENTITY; 8];
    for (k, s) in from.as_slice().iter().enumerate() {
        f[k] = *s;
    }
    for (pos, u) in [(7, 1.0 - 7.0 / 32.0), (0, 1.0)] {
        let mut path = Path::OFF;
        path.sections = new1;
        path.ramp = Ramp {
            from: f,
            pos,
            len: 32,
        };
        path.ramp_to(new2, 32);
        assert_eq!((path.ramp.pos, path.ramp.len), (0, 32));
        assert_eq!(path.sections, new2);
        for (k, (s, f)) in new1.as_slice().iter().zip(from.as_slice()).enumerate() {
            let want = [
                s.b0 + (f.b0 - s.b0) * u,
                s.b1 + (f.b1 - s.b1) * u,
                s.b2 + (f.b2 - s.b2) * u,
                s.a1 + (f.a1 - s.a1) * u,
                s.a2 + (f.a2 - s.a2) * u,
            ];
            let got = path.ramp.from[k];
            let got = [got.b0, got.b1, got.b2, got.a1, got.a2];
            for (g, w) in got.iter().zip(want) {
                assert!((g - w).abs() <= 1e-12, "pos {pos}, section {k}: {g} vs {w}");
            }
            // The two designs differ far beyond the tolerance, so `new1` itself fails.
            assert!((s.b1 - f.b1).abs() > 1e-6, "{pos}");
        }
    }
}

/// What a glide of a moving band hears at 1 kHz ([`b8_the_glide_lag_of_stride_2`]): the band
/// (Bell 1 kHz, static 0 dB, T −40, R −12, attack 0 %) holds its full move under a −28 dBFS
/// tone for 0.3 s, then its static gain steps to +12 dB, which glides (`SMOOTH_TAU_S`) while
/// the move stays. After each 16-sample block: the coefficients the band ran at its last
/// sample against the design of the glide's params at the designed move, in dB at 1 kHz.
/// Returns the largest difference in dB and the lag in samples: the area between the two
/// over the glide, over the 12 dB it moves.
fn glide_lag(t: Tuning) -> (f64, f64) {
    let mut p = processor(t, bell(0.0), dynamics(-40.0, -12.0, 0.0, 50.0), 1);
    run(&mut p, &sine(secs(0.3), |_| -28.0), CHUNK);
    let band = &p.bands[SLOT];
    assert!(
        (band.dynamics.designed + 12.0).abs() < 1e-9,
        "the full move first"
    );
    p.set_band(SLOT, Some(bell(12.0)));
    let w = 2.0 * PI * 1e3 / FS;
    let db = |sections: &[Biquad]| -> f64 {
        sections
            .iter()
            .map(|s| 10.0 * s.magnitude_sq(w).log10())
            .sum()
    };
    let (mut worst, mut area) = (0.0f64, 0.0);
    let input = sine(secs(0.2), |_| -28.0);
    for block in input.chunks(CHUNK) {
        let mut buf = block.to_vec();
        p.process(&mut [&mut buf]);
        let band = &p.bands[SLOT];
        let held = band.active.held();
        let heard = db(&held[..band.active.count()]);
        let now = band.smoother.params(&band.glide.unwrap());
        let target = filter::design(
            &band.dynamics.effective_at(&now, band.dynamics.designed),
            DESIGN,
            FS,
        )
        .unwrap();
        let e = db(target.as_slice()) - heard;
        worst = worst.max(e.abs());
        area += e * CHUNK as f64;
    }
    (worst, area / 12.0)
}

/// Stride 2's glide lag (47b review): during a glide a moving band re-designs every 16
/// samples, each a 32-sample ramp restarted halfway, so it trails the glide by about two chunks
/// where stride 1's 16-sample ramps trail by one. Measured (2026-12-07), a +12 dB static gain
/// glide of a band holding a −12 dB move, read at each chunk's end: stride 1's ramps end there,
/// so it is on the glide's design (0.00 samples, 0.000 dB); stride 2 lags 15.97 samples
/// (0.33 ms, one chunk), at most 0.182 dB. The glide itself takes `SMOOTH_TAU_S` (20 ms) per
/// e-fold; once it stops the ramp lands within 32 samples. Pinned as upper limits (+ 1 sample,
/// + 0.01 dB).
#[test]
fn b8_the_glide_lag_of_stride_2() {
    let (err2, lag2) = glide_lag(Tuning::DEFAULT);
    let (err1, lag1) = glide_lag(tuning(0.05, 1, true));
    println!(
        "glide lag: stride 2 {lag2:.2} samples (worst {err2:.3} dB), stride 1 {lag1:.2} samples \
         (worst {err1:.3} dB)"
    );
    assert!(
        lag2 <= 16.97 && err2 <= 0.192,
        "stride 2: {lag2:.2}, {err2:.3}"
    );
    assert!(
        lag1 <= 1.0 && err1 <= 0.01,
        "stride 1: {lag1:.2}, {err1:.3}"
    );
}

/// A band switched on while its key is above threshold starts its move only after
/// the fade-in from Off. During the fade the readout's move is 0.0 (the level is current) and
/// the active set is the static design; the tick after the fade moves.
#[test]
fn b7_a_band_faded_in_from_off_moves_after_the_fade() {
    let static_band = bell(3.0);
    let input = sine(secs(0.2), |_| -28.0);
    let mut p = EqProcessor::new(FS, 1);
    p.set_tuning(Tuning::DEFAULT);
    p.set_band(
        SLOT,
        Some(BandParams {
            enabled: false,
            ..static_band
        }),
    );
    p.set_dynamics(SLOT, Some(dynamics(-40.0, -12.0, 0.0, 50.0)));
    p.set_dynamic_source(SLOT, true);
    let mut out = input.clone();
    let switch_at = secs(0.02) / CHUNK * CHUNK;
    let design = filter::design(&static_band, DESIGN, FS).unwrap();
    let (mut faded, mut moved_after, mut level) = (0, None, f64::NEG_INFINITY);
    for (k, buf) in out.chunks_mut(CHUNK).enumerate() {
        let n = k * CHUNK;
        if n == switch_at {
            p.set_band(SLOT, Some(static_band));
            assert!(p.bands[SLOT].fade_left > 0, "a fade from Off");
        }
        let fading = n >= switch_at && p.bands[SLOT].fade_left > 0;
        let key = input[n..n + buf.len()].to_vec();
        p.process_with_key(&mut [buf], Some(&[&key]));
        let band = &p.bands[SLOT];
        if fading {
            faded += 1;
            let r = p.dynamic_state(SLOT).unwrap();
            assert_eq!(r.move_db, 0.0, "chunk {k}");
            level = r.level_db;
            assert_eq!(band.active.structure, structure(&static_band), "chunk {k}");
            assert_eq!(band.active.sections, design, "chunk {k}");
            assert_eq!(band.dynamics.designed, 0.0, "chunk {k}");
        } else if n > switch_at && moved_after.is_none() {
            moved_after = Some(p.dynamic_state(SLOT).unwrap().move_db);
        }
    }
    println!("b7: {faded} chunks held, then the move {moved_after:?}");
    assert_eq!(faded, secs(0.010) / CHUNK, "the 10 ms fade, chunk by chunk");
    assert!(
        level > -40.0,
        "the level is current at the fade's end: {level}"
    );
    assert!(moved_after.unwrap() < -1.0, "{moved_after:?}");
}

/// C3: the guard's "step the next re-design" lives one tick. A band at rest at the guard (a
/// NaN block while the tone is below threshold) ramps its next move.
#[test]
fn c3_the_guards_step_flag_lives_one_tick() {
    let mut p = processor(
        Tuning::DEFAULT,
        bell(0.0),
        dynamics(-40.0, -12.0, 0.0, 50.0),
        1,
    );
    run(&mut p, &sine(secs(0.05), |_| -50.0), CHUNK);
    let mut bad = sine(CHUNK, |_| -50.0);
    bad[8] = f32::NAN;
    p.process(&mut [&mut bad]);
    assert_eq!(p.bands[SLOT].dynamics.designed, 0.0, "at rest at the guard");
    let quiet = sine(secs(0.02), |_| -50.0);
    run(&mut p, &quiet, CHUNK);
    let loud = sine(secs(0.05), |_| -28.0);
    let mut first = None;
    for (k, chunk) in loud.chunks(CHUNK).enumerate() {
        let mut buf = chunk.to_vec();
        p.process(&mut [&mut buf[..1]]);
        let band = &p.bands[SLOT];
        if band.dynamics.designed != 0.0 {
            first = Some((k, band.active.ramp.len));
            break;
        }
        p.process(&mut [&mut buf[1..]]);
    }
    let (k, len) = first.expect("the band moves");
    // A ramp over one stride (a step would be 0).
    assert_eq!(
        len,
        Tuning::DEFAULT.ramp_len(),
        "the first re-design (chunk {k}) ramps"
    );
}

/// b4's signal: 50 ms at −80 dBFS (the band settles at rest, its fade-in over), then −28.
fn regroup_signal() -> Vec<f32> {
    let rest = secs(0.05);
    sine(secs(0.25), |i| if i < rest { -80.0 } else { -28.0 })
}

/// A Bell at `slope` whose move from `gain` by `range` crosses a `pre` boundary that regroups
/// (scanned over Q and gain; the boundary is 3 dB below the gain).
fn regrouping_bell(slope: f32) -> Option<(BandParams, f64)> {
    let qs = [0.05, 0.1, 0.2, 0.3, 0.5];
    for q in qs {
        for i in 0..290 {
            let g = 0.5 + 0.1 * f64::from(i);
            let at = |db: f64| BandParams {
                slope: Slope::DbPerOct(slope),
                q,
                ..bell(db)
            };
            let (a, b) = (at(g), at(g + 0.1));
            if change(structure(&a), structure(&b), &b).0 == Change::Regroup {
                return Some((at((g + 3.0).min(30.0)), -6.0));
            }
        }
    }
    None
}

/// What [`run_split`] saw at the ticks.
#[derive(Default, Debug)]
struct Seen {
    keep_ramps: usize,
    regroup_fades: usize,
    fade_ramps: usize,
}

/// `input` on `channels` identical channels in blocks of 1 + 15 (the tick, then the rest), the
/// band's ticks checked: a non-`Keep` change never ramps. Returns every channel and the counts.
fn run_split(p: &mut EqProcessor, input: &[f32], channels: usize) -> (Vec<Vec<f32>>, Seen) {
    let mut out = vec![input.to_vec(); channels];
    let mut seen = Seen::default();
    let mut n = 0;
    while n < input.len() {
        for len in [1, CHUNK - 1] {
            let end = (n + len).min(input.len());
            if len == 1 {
                // The tick's first step, run here so `before` is what the tick's own
                // re-design starts from (a held change it starts steps on its own).
                let (fs, fade_len) = (p.fs, p.fade_len);
                p.bands[SLOT].start_held(fs, fade_len);
            }
            let before = p.bands[SLOT].active.structure;
            let mut bufs: Vec<&mut [f32]> = out.iter_mut().map(|c| &mut c[n..end]).collect();
            p.process(&mut bufs);
            let band = &p.bands[SLOT];
            if len == 1 {
                let now = band
                    .dynamics
                    .effective_at(&band.glide.unwrap(), band.dynamics.g());
                let (c, _) = change(before, band.active.structure, &now);
                let ramps = band.active.ramp.len > 0;
                assert!(c == Change::Keep || !ramps, "{c:?} ramps");
                seen.keep_ramps += usize::from(c == Change::Keep && ramps);
                seen.regroup_fades += usize::from(c == Change::Regroup && band.fade_left > 0);
                seen.fade_ramps += usize::from(band.fade_left > 0 && ramps);
            }
            n = end;
        }
    }
    (out, seen)
}

#[test]
fn b4_only_keep_ramps_and_a_regroup_crossfades() {
    for slope in [15.0, 39.0] {
        let (band, range) = regrouping_bell(slope).expect("a regrouping Bell");
        let Structure::Graded { pre, .. } = structure(&band) else {
            panic!("graded");
        };
        let d = dynamics(-60.0, range, 50.0, 50.0);
        let mut p = processor(Tuning::DEFAULT, band, d, 1);
        let (_, seen) = run_split(&mut p, &regroup_signal(), 1);
        let Structure::Graded { pre: after, .. } = p.bands[SLOT].active.structure else {
            panic!("graded");
        };
        println!("b4: {slope} dB/oct, {band:?}: {seen:?}");
        assert_ne!(pre, after, "the move crossed pre");
        assert!(seen.regroup_fades >= 1 && seen.keep_ramps >= 1, "{seen:?}");
    }
}

#[test]
fn b5_the_ramp_ends_on_the_new_set_and_advances_once_per_sample() {
    // A ramp's last sample runs the new set, bit for bit.
    let new = filter::design(&bell(-6.0), DESIGN, FS).unwrap();
    let from = filter::design(&bell(-3.0), DESIGN, FS).unwrap();
    let mut plain = Path::OFF;
    plain.sections = new;
    plain.state[0][0] = [0.01, -0.02];
    let mut ramped = plain;
    let mut f = [Biquad::IDENTITY; 8];
    f[0] = from.as_slice()[0];
    ramped.ramp = Ramp {
        from: f,
        pos: CHUNK - 1,
        len: CHUNK,
    };
    let (mut a, mut b) = ([0.3f64], [0.3f64]);
    plain.run(0, &mut a);
    ramped.run(0, &mut b);
    ramped.advance(1);
    assert_eq!(a[0].to_bits(), b[0].to_bits());
    assert_eq!(ramped.state[0][0], plain.state[0][0]);
    assert_eq!(ramped.ramp.len, 0);
    assert_eq!(ramped.sections, new);
    // After a ramped chunk the set is `design(effective)` verbatim, at the designed move (the
    // skip may leave it short of `g`).
    let mut p = processor(
        Tuning::DEFAULT,
        bell(0.0),
        dynamics(-60.0, -12.0, 50.0, 50.0),
        1,
    );
    let input = sine(secs(0.05), |_| -28.0);
    let mut moved = 0;
    // Blocks of one stride: the ramp a stride tick starts ends with the block.
    for buf in input.chunks(Tuning::DEFAULT.ramp_len()) {
        let mut buf = buf.to_vec();
        p.process(&mut [&mut buf]);
        let band = &p.bands[SLOT];
        let effective = band
            .dynamics
            .effective_at(&band.glide.unwrap(), band.dynamics.designed);
        let design: Sections = filter::design(&effective, DESIGN, FS).unwrap();
        assert_eq!(band.active.sections, design);
        assert_eq!(band.active.ramp.len, 0);
        moved += usize::from(band.dynamics.designed != 0.0);
    }
    assert!(moved > 0);
    // Mono equals each channel of a stereo run through a crossfade during a ramp.
    let (band, range) = regrouping_bell(15.0).expect("a regrouping Bell");
    let d = dynamics(-60.0, range, 50.0, 50.0);
    let input = regroup_signal();
    let (mono, seen) = run_split(&mut processor(Tuning::DEFAULT, band, d, 1), &input, 1);
    let (stereo, _) = run_split(&mut processor(Tuning::DEFAULT, band, d, 2), &input, 2);
    assert!(seen.fade_ramps >= 1, "{seen:?}");
    assert!(stereo.iter().all(|ch| bits(ch) == bits(&mono[0])));
}

/// a2 at a static gain (a 0 dB Bell designs the identity at every frequency, so a2 itself
/// cannot see a ramp): a dynamic band at rest whose frequency and gain glide is the static
/// band, bit for bit, on every tuning.
#[test]
fn b6_a_band_at_rest_never_ramps_while_it_glides() {
    let input = sine(secs(0.4), |_| -50.0);
    let half = secs(0.2) / CHUNK * CHUNK;
    let shelf = BandParams {
        shape: Shape::HighShelf,
        ..bell(-4.0)
    };
    for t in [Tuning::DEFAULT, tuning(0.05, 2, true)] {
        for start in [bell(6.0), shelf] {
            let to = BandParams {
                freq_hz: 2_000.0,
                gain_db: start.gain_db + 3.0,
                ..start
            };
            let mut dynamic = processor(t, start, dynamics(-20.0, -12.0, 50.0, 50.0), 1);
            let mut fixed = EqProcessor::new(FS, 1);
            fixed.set_band(SLOT, Some(start));
            let (mut yd, mut md) = run(&mut dynamic, &input[..half], CHUNK);
            let (mut ys, _) = run(&mut fixed, &input[..half], CHUNK);
            dynamic.set_band(SLOT, Some(to));
            fixed.set_band(SLOT, Some(to));
            let (y, m) = run(&mut dynamic, &input[half..], CHUNK);
            yd.extend(y);
            md.extend(m);
            ys.extend(run(&mut fixed, &input[half..], CHUNK).0);
            assert!(md.iter().all(|&m| m == 0.0), "{t:?} {start:?}");
            assert_eq!(bits(&yd), bits(&ys), "{t:?} {start:?}");
        }
    }
}

// The random sweep (#47, issue acceptance 5; moved here from `tests/dynamics_sweep.rs` for the
// stepped run's `set_tuning`): every output finite, and each case's ramped peak excess over
// the loudest of five static twins at gains along the move at most
// min(1.5, max(1.0, stepped + 0.2)) dB, `stepped` the same case with
// `interpolate: false`.
//
// Each case: 0.25 s at 48 kHz, a random gain shape, f0 log-uniform 20 Hz … 20 kHz, Q
// log-uniform over the legal range, a random legal slope, static gain U(−30, 30) sent through
// `with_gain_scale` (as the plug-in does), range U(−30, 30), Depth U(0, 2), threshold
// U(−80, 0), attack and release 0 %. The input is a sine at f0 · 2^U(−2, 2), amplitude 0.25;
// the key (the band's source) a ±1 square wave at 10 Hz or 1 kHz.
mod sweep {
    use super::{Change, EqProcessor, Tuning, change, structure, tuning};
    use crate::band::{BandParams, Dynamics, Shape, Slope};
    use crate::units::gain::{GAIN_MAX, GAIN_MIN};
    use crate::units::q::{Q_MAX_PROVISIONAL, Q_MIN_PROVISIONAL};
    use std::f64::consts::PI;

    const FS: f64 = 48_000.0;
    const N: usize = 12_000;
    const BLOCK: usize = 64;
    const CASES: usize = 200;
    const SHAPES: [Shape; 5] = [
        Shape::Bell,
        Shape::LowShelf,
        Shape::HighShelf,
        Shape::TiltShelf,
        Shape::FlatTilt,
    ];

    /// The key a case's band reads.
    #[derive(Clone, Copy, Debug)]
    pub(super) enum Key {
        /// A ±1 square wave at this frequency.
        Square(f64),
        /// [`PUMP_REST`] samples of silence (the band settles at rest, its fade-in over), then
        /// a 1 kHz sine of peak 1 gated on for [`PUMP_ON`] samples every [`PUMP_PERIOD`].
        Pump,
        /// The late onset: [`PUMP_REST`] samples of silence (the band at rest, its fade-in long
        /// over), then [`Key::Square`] at this frequency.
        Late(f64),
        /// The reversed regroup order: [`PUMP_REST`] samples of silence, then the 1 kHz sine of
        /// [`Key::Pump`] on for [`REVERSED_ON`] samples, off until the release starts a fade
        /// (it crossed the regroup point), on again at the next block (the attack crosses back
        /// inside that fade), and so on; [`REVERSED_N`] samples.
        Reversed,
    }

    impl Case {
        /// The same case keyed late ([`Key::Late`]); a pumped case stays as it is.
        pub(super) fn late(self) -> Case {
            let key = match self.key {
                Key::Square(hz) => Key::Late(hz),
                k => k,
            };
            Case { key, ..self }
        }
    }

    /// One case: the band (static gain unscaled), its dynamics, Depth, the input's frequency
    /// and the key.
    #[derive(Clone, Copy, Debug)]
    pub(super) struct Case {
        pub(super) band: BandParams,
        pub(super) d: Dynamics,
        pub(super) depth: f64,
        pub(super) tone_hz: f64,
        pub(super) key: Key,
    }

    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
        fn range(&mut self, lo: f64, hi: f64) -> f64 {
            lo + (hi - lo) * self.next()
        }
        fn log(&mut self, lo: f64, hi: f64) -> f64 {
            (lo.ln() + (hi.ln() - lo.ln()) * self.next()).exp()
        }
    }

    fn dynamics(threshold_db: f64, range_db: f64) -> Dynamics {
        Dynamics {
            range_db,
            threshold_db,
            auto: false,
            attack_pct: 0.0,
            release_pct: 0.0,
            free: None,
        }
    }

    fn random_case(r: &mut Lcg) -> Case {
        let shape = SHAPES[(r.next() * SHAPES.len() as f64) as usize % SHAPES.len()];
        let f0 = r.log(20.0, 20_000.0);
        let band = BandParams {
            shape,
            slope: Slope::DbPerOct(r.range(f64::from(shape.min_slope()), 96.0) as f32),
            freq_hz: f0,
            gain_db: r.range(-30.0, 30.0),
            q: r.log(Q_MIN_PROVISIONAL, Q_MAX_PROVISIONAL),
            enabled: true,
        };
        let d = dynamics(r.range(-80.0, 0.0), r.range(-30.0, 30.0));
        let depth = r.range(0.0, 2.0);
        let tone_hz = f0 * 2f64.powf(r.range(-2.0, 2.0));
        let key = Key::Square(if r.next() < 0.5 { 10.0 } else { 1_000.0 });
        Case {
            band,
            d,
            depth,
            tone_hz,
            key,
        }
    }

    fn regroup_bell(slope: f32, q: f64, db: f64) -> BandParams {
        BandParams {
            shape: Shape::Bell,
            slope: Slope::DbPerOct(slope),
            freq_hz: 1_000.0,
            gain_db: db,
            q,
            enabled: true,
        }
    }

    fn forced_case(band: BandParams, range_db: f64, key: Key) -> Case {
        Case {
            band,
            d: dynamics(-80.0, range_db),
            depth: 1.0,
            tone_hz: 1_000.0,
            key,
        }
    }

    /// The regrouping Bells at 15 and 39 dB/oct whose move crosses a `pre` boundary that
    /// regroups (found by the unit test b4's scan, [`REGROUPS`]), both ways.
    fn regrouping(key: Key) -> Vec<Case> {
        let mut out = Vec::new();
        for (slope, boundary_db) in REGROUPS {
            let bell = |db| regroup_bell(slope, REGROUP_Q, db);
            out.push(forced_case(bell(boundary_db + 3.0), -6.0, key));
            out.push(forced_case(bell(boundary_db - 3.0), 6.0, key));
        }
        out
    }

    /// The forced cases: [`regrouping`], and gains that cross or start at 0 dB.
    fn forced() -> Vec<Case> {
        let mut out = Vec::new();
        for key_hz in [10.0, 1_000.0] {
            let key = Key::Square(key_hz);
            out.extend(regrouping(key));
            out.push(forced_case(regroup_bell(12.0, 1.0, 6.0), -12.0, key));
            out.push(forced_case(regroup_bell(12.0, 1.0, 0.0), 12.0, key));
            out.push(forced_case(regroup_bell(12.0, 1.0, 0.0), -12.0, key));
        }
        out
    }

    /// See [`regrouping`]: Q, and each slope's regrouping boundary in dB (b4's scan, 0.1 dB
    /// steps).
    const REGROUP_Q: f64 = 0.05;
    const REGROUPS: [(f32, f64); 2] = [(15.0, 16.3), (39.0, 23.2)];
    /// [`Key::Pump`]: 50 ms at rest, then 5 ms on / 20 ms off.
    const PUMP_REST: usize = 2_400;
    const PUMP_ON: usize = 240;
    const PUMP_PERIOD: usize = 1_200;
    const PUMP_FREE: (f64, f64) = (800.0, 1_250.0);
    /// The gated key reads −2 dBFS on (the full 6 dB move) and falls past −14 within ≈ 3 ms
    /// off (no move): the move follows the gate.
    const PUMP_THRESHOLD_DB: f64 = -8.0;
    const PUMP_CROSS_DB: f64 = 5.91;

    /// [`Key::Reversed`]: 0.75 s, the key on for 100 ms at a time.
    const REVERSED_N: usize = 36_000;
    const REVERSED_ON: usize = 4_800;

    /// A case's length in samples.
    fn len(k: Key) -> usize {
        match k {
            Key::Reversed => REVERSED_N,
            _ => N,
        }
    }

    fn tone(hz: f64, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (0.25 * (2.0 * PI * hz * i as f64 / FS).sin()) as f32)
            .collect()
    }

    /// The 1 kHz sine of peak 1 the pumped and reversed keys gate.
    fn gated(i: usize) -> f32 {
        (2.0 * PI * 1e3 * i as f64 / FS).sin() as f32
    }

    /// The key's samples (for [`Key::Reversed`], which follows the band: silence).
    fn key(k: Key, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| match k {
                Key::Late(_) if i < PUMP_REST => 0.0,
                Key::Square(hz) | Key::Late(hz) if (hz * i as f64 / FS).fract() < 0.5 => 1.0,
                Key::Square(_) | Key::Late(_) => -1.0,
                Key::Pump if i < PUMP_REST || (i - PUMP_REST) % PUMP_PERIOD >= PUMP_ON => 0.0,
                Key::Pump => gated(i),
                Key::Reversed => 0.0,
            })
            .collect()
    }

    fn peak(x: &[f32]) -> f64 {
        x.iter().fold(0.0f64, |m, &v| m.max(f64::from(v).abs()))
    }

    /// One run of a case at a tuning: the output, and the blocks after [`PUMP_REST`] that ended
    /// with a structure change held behind a running fade (the move crossed back within one
    /// fade).
    pub(super) fn run(
        c: &Case,
        t: Tuning,
        each: &mut dyn FnMut(&EqProcessor),
    ) -> (Vec<f32>, usize) {
        let n = len(c.key);
        let input = tone(c.tone_hz, n);
        let mut key = key(c.key, n);
        let sent = c.band.with_gain_scale(c.depth);
        let mut p = EqProcessor::new(FS, 1);
        p.set_tuning(t);
        p.set_dynamic_depth(c.depth);
        p.set_band(0, Some(sent));
        p.set_dynamics(0, Some(c.d));
        p.set_dynamic_source(0, true);
        let mut out = input.clone();
        let mut held = 0;
        // Key::Reversed: on from PUMP_REST for REVERSED_ON samples, then off until the release
        // starts a fade (crosses the regroup point), then on again at the next block.
        let mut on_until = PUMP_REST + REVERSED_ON;
        let mut waiting = false;
        for (k, buf) in out.chunks_mut(BLOCK).enumerate() {
            let at = k * BLOCK;
            let key = &mut key[at..at + buf.len()];
            if matches!(c.key, Key::Reversed) && at >= PUMP_REST && at < on_until {
                for (j, v) in key.iter_mut().enumerate() {
                    *v = gated(at + j);
                }
            }
            p.process_with_key(&mut [buf], Some(&[key]));
            let b = &p.bands[0];
            held += usize::from(b.held && at >= PUMP_REST);
            each(&p);
            if matches!(c.key, Key::Reversed) && at + BLOCK >= on_until {
                if waiting && b.fade_left > 0 {
                    on_until = at + BLOCK + REVERSED_ON;
                }
                waiting = at + BLOCK >= on_until;
            }
        }
        (out, held)
    }

    /// The largest peak of the case's five static twins.
    fn twins(c: &Case) -> f64 {
        let input = tone(c.tone_hz, len(c.key));
        let sent = c.band.with_gain_scale(c.depth);
        // set_band's clamp, then the move's reach.
        let s = sent.gain_db.clamp(GAIN_MIN, GAIN_MAX);
        (0..5)
            .map(|t| {
                let reach = f64::from(t) / 4.0 * c.depth * c.d.range_db;
                let gain = (s + reach).clamp(GAIN_MIN, GAIN_MAX);
                let mut q = EqProcessor::new(FS, 1);
                q.set_band(
                    0,
                    Some(BandParams {
                        gain_db: gain,
                        ..sent
                    }),
                );
                let mut y = input.clone();
                for buf in y.chunks_mut(BLOCK) {
                    q.process(&mut [buf]);
                }
                peak(&y)
            })
            .fold(0.0, f64::max)
    }

    /// What a case measured: its peak excess over the twins in dB, ramped and stepped; every
    /// output finite; the ramped run's held blocks ([`run`]).
    pub(super) struct Excess {
        pub(super) ramped: f64,
        pub(super) stepped: f64,
        pub(super) finite: bool,
        pub(super) held: usize,
    }

    pub(super) fn excess(c: &Case) -> Excess {
        let twins = twins(c);
        let (ramped, held) = run(c, Tuning::DEFAULT, &mut |_| {});
        let (stepped, _) = run(c, tuning(0.0, 1, false), &mut |_| {});
        let finite = ramped.iter().chain(&stepped).all(|v| v.is_finite());
        let db = |y: &[f32]| 20.0 * (peak(y) / twins).log10();
        Excess {
            ramped: db(&ramped),
            stepped: db(&stepped),
            finite,
            held,
        }
    }

    /// The bound on a case's ramped excess.
    pub(super) fn bound(stepped_db: f64) -> f64 {
        (stepped_db + 0.2).clamp(1.0, 1.5)
    }

    /// The forced cases, then [`CASES`] random ones (seed 0x5EED0047), each with its index.
    pub(super) fn cases() -> (Vec<Case>, Vec<Case>) {
        let mut r = Lcg(0x5EED_0047);
        (forced(), (0..CASES).map(|_| random_case(&mut r)).collect())
    }

    /// Runs `cases` (numbered from `first`): prints every case over 1.0 dB and the worst, and
    /// returns the failures (not finite, or ramped over [`bound`]).
    pub(super) fn check(cases: &[Case], first: usize) -> Vec<String> {
        let mut failures = Vec::new();
        let mut worst = (f64::NEG_INFINITY, 0.0, first);
        for (i, c) in (first..).zip(cases) {
            let e = excess(c);
            let bound = bound(e.stepped);
            if e.ramped > 1.0 || e.stepped > 1.0 {
                println!(
                    "case {i}: stepped {:.3} dB, ramped {:.3} dB (bound {bound:.3})",
                    e.stepped, e.ramped
                );
            }
            if e.ramped > worst.0 {
                worst = (e.ramped, e.stepped, i);
            }
            if !e.finite || e.ramped > bound {
                failures.push(format!(
                    "case {i}: finite {}, ramped {:.3} dB over (stepped {:.3}, bound \
                     {bound:.3}): {c:?}",
                    e.finite, e.ramped, e.stepped
                ));
            }
        }
        let (ramped, stepped, i) = worst;
        println!(
            "{} cases from {first}: worst ramped {ramped:.3} dB (stepped {stepped:.3}; case {i})",
            cases.len()
        );
        failures
    }

    /// A regrouping Bell's `pre` boundary to 1e-9 dB: bisected inside its 0.1 dB scan step.
    pub(super) fn boundary(slope: f32, scan_db: f64) -> f64 {
        let at = |db| structure(&regroup_bell(slope, REGROUP_Q, db));
        let (mut lo, mut hi) = (scan_db, scan_db + 0.1);
        assert_ne!(at(lo), at(hi), "{slope}: a boundary in the step");
        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            if at(mid) == at(lo) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let b = regroup_bell(slope, REGROUP_Q, hi);
        assert_eq!(change(at(lo), at(hi), &b).0, Change::Regroup, "{slope}");
        hi
    }

    /// The forced regroup-twice cases: the regrouping Bells keyed by [`Key::Pump`],
    /// both ways, each starting [`PUMP_CROSS_DB`] from its boundary. The Free detector
    /// (800 … 1250 Hz) holds a peak 2.3 ms (a Q-0.05 Bell's own detector holds 50 ms). Measured
    /// (2026-12-07): the 5 ms gate takes the move to 5.928 dB; it crosses 5.91 up ≈ 6 ms after
    /// the gate opens (a regroup fade starts), and 0 % release brings it back across ≈ 3.5 ms
    /// later, inside the 10 ms fade: the change is held, and starts when the fade ends.
    pub(super) fn pumped() -> Vec<Case> {
        let mut out = Vec::new();
        for (slope, scan_db) in REGROUPS {
            let b = boundary(slope, scan_db);
            let bell = |db| regroup_bell(slope, REGROUP_Q, db);
            for (from, range) in [(b + PUMP_CROSS_DB, -6.0), (b - PUMP_CROSS_DB, 6.0)] {
                let mut c = forced_case(bell(from), range, Key::Pump);
                c.d.free = Some(PUMP_FREE);
                c.d.threshold_db = PUMP_THRESHOLD_DB;
                out.push(c);
            }
        }
        out
    }

    /// The reversed regroup order ([`Key::Reversed`]): the regrouping Bells from 3 and 1 dB on
    /// either side of their boundary, moving across it (R ∓6), the Free detector and threshold
    /// of [`pumped`]. The release crosses back first and starts a regroup fade; the attack
    /// crosses again inside it, so that change is held until the fade ends.
    pub(super) fn reversed() -> Vec<Case> {
        let mut out = Vec::new();
        for (slope, scan_db) in REGROUPS {
            let b = boundary(slope, scan_db);
            let bell = |db| regroup_bell(slope, REGROUP_Q, db);
            for (from, range) in [
                (b + 3.0, -6.0),
                (b - 3.0, 6.0),
                (b + 1.0, -6.0),
                (b - 1.0, 6.0),
            ] {
                let mut c = forced_case(bell(from), range, Key::Reversed);
                c.d.free = Some(PUMP_FREE);
                c.d.threshold_db = PUMP_THRESHOLD_DB;
                out.push(c);
            }
        }
        out
    }
}

/// The sweep's forced cases (the regrouping Bells keyed from the start, 0 dB crossings) pass
/// the bound: a band switched on moves only after its fade-in, so its regroup
/// is no longer held behind the fade-in and then stepped.
#[test]
fn sweep_forced_cases_stay_finite_and_within_their_static_twins() {
    let (forced, _) = sweep::cases();
    let failures = sweep::check(&forced, 0);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The sweep's random cases (numbered after the forced ones). A fast onset through a low or
/// steep design (Flat / Tilt shelves at 30 – 160 Hz, a High Shelf at Q 27, a 92 dB/oct Bell)
/// overshot its twins by up to 18.4 dB (case 67) before the onset bound.
#[test]
fn random_dynamic_bands_stay_finite_and_within_their_static_twins() {
    let (forced, random) = sweep::cases();
    let failures = sweep::check(&random, forced.len());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Every forced and random case keyed late: the band at rest for 50 ms, its fade-in long over,
/// then the key (the onset with no fade involved).
#[test]
fn late_onset_dynamic_bands_stay_finite_and_within_their_static_twins() {
    let (forced, random) = sweep::cases();
    let late = |cases: &[sweep::Case]| cases.iter().map(|c| c.late()).collect::<Vec<_>>();
    let mut failures = sweep::check(&late(&forced), 0);
    failures.extend(sweep::check(&late(&random), forced.len()));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// One random case by its sweep number, from the start and late, within the bound.
fn onset_case(i: usize) {
    let (forced, random) = sweep::cases();
    let c = random[i - forced.len()];
    for (when, c) in [("from the start", c), ("late", c.late())] {
        let e = sweep::excess(&c);
        println!(
            "case {i} {when}: stepped {:.3} dB, ramped {:.3} dB: {c:?}",
            e.stepped, e.ramped
        );
        assert!(e.finite, "case {i} {when}");
        assert!(
            e.ramped <= sweep::bound(e.stepped),
            "case {i} {when}: {:.3} dB",
            e.ramped
        );
    }
}

/// Case 67 (a `Shape::FlatTilt` at 33 Hz): TDF-II state carried across a large step at poles near
/// z = 1; 18.4 dB over its twins (16.7 late) before the bound.
#[test]
fn onset_case_67_the_kept_state_of_a_low_shelf() {
    onset_case(67);
}

/// Case 43 (a Tilt at 162 Hz, 52 dB/oct): the speed itself, 19 dB in 1 ms through a design
/// whose slowest pole rings ≈ 5 ms; 7.6 dB over (18.0 late) before the bound.
#[test]
fn onset_case_43_the_speed_of_a_steep_tilt() {
    onset_case(43);
}

/// Case 174 (a `Shape::FlatTilt` at 4.3 kHz, Q 24): the coefficient ramp across one −11 dB chunk;
/// 3.7 dB over (3.2 late) before the bound.
#[test]
fn onset_case_174_the_ramp_of_a_high_q_shelf() {
    onset_case(174);
}

/// The reversed regroup order ([`sweep::reversed`]): in every setup the attack's crossing is
/// held behind the release's regroup fade (the crossing still happens inside the fade with the
/// bound), and the band stays within the bound. Before the boundary-first regroup 6 of 8 were
/// over (1.6 – 6.1 dB).
#[test]
fn reversed_regroup_crosses_back_inside_the_fade_within_the_bound() {
    for (i, c) in sweep::reversed().iter().enumerate() {
        let e = sweep::excess(c);
        println!(
            "reversed {i}: {:?} from {:.2} dB, R {:+}: stepped {:.3} dB, ramped {:.3} dB (bound \
             {:.3}), {} blocks held in a fade",
            c.band.slope,
            c.band.gain_db,
            c.d.range_db,
            e.stepped,
            e.ramped,
            sweep::bound(e.stepped),
            e.held
        );
        assert!(e.finite, "reversed {i}");
        assert!(
            e.held >= 1,
            "reversed {i}: the move crossed back within one fade"
        );
        assert!(e.ramped <= sweep::bound(e.stepped), "reversed {i}");
        // Measured 2026-12-07: ≤ 0.04 dB with the boundary-first regroup, 0.69 dB without it
        // (setup 1): the pin holds what boundary-first adds within the sweep's bound.
        assert!(e.ramped <= REVERSED_PIN_DB, "reversed {i}: {:.3}", e.ramped);
    }
}

/// [`reversed_regroup_crosses_back_inside_the_fade_within_the_bound`]'s pin, in dB.
const REVERSED_PIN_DB: f64 = 0.2;

/// While a change is held behind a running fade the designed move (and the readout) stays the
/// move the held set is designed at, not the move the band asked for: in the reversed regroup
/// order, after every block that ends held, the active sections are the design at the designed
/// move.
#[test]
fn a_held_change_keeps_the_designed_move_of_the_held_set() {
    let c = sweep::reversed()[1];
    let mut held = 0;
    sweep::run(&c, Tuning::DEFAULT, &mut |p| {
        let b = &p.bands[0];
        if b.held {
            held += 1;
            let at = b
                .dynamics
                .effective_at(&b.glide.unwrap(), b.dynamics.designed);
            let design = filter::design(&at, DESIGN, FS).unwrap();
            assert_eq!(b.active.sections, design, "held at {}", b.dynamics.designed);
            assert_eq!(p.dynamic_state(0).unwrap().move_db, b.dynamics.designed);
        }
    });
    assert!(held >= 1, "a change was held");
}

/// A measurement: the regrouping Bells keyed across their regroup point twice within one fade,
/// the attack first (it crosses, and the slow release crosses back inside the fade, so the
/// held design is stale by hundredths of a dB). The reverse order is
/// [`reversed_regroup_crosses_back_inside_the_fade_within_the_bound`].
#[test]
fn pumped_regroup_twice_within_one_fade() {
    for (i, c) in sweep::pumped().iter().enumerate() {
        let e = sweep::excess(c);
        println!(
            "pump {i}: {:?} from {:.1} dB, R {:+}: stepped {:.3} dB, ramped {:.3} dB (bound \
             {:.3}), {} blocks held in a fade",
            c.band.slope,
            c.band.gain_db,
            c.d.range_db,
            e.stepped,
            e.ramped,
            sweep::bound(e.stepped),
            e.held
        );
        assert!(e.finite, "pump {i}");
        assert!(
            e.held >= 1,
            "pump {i}: the move crossed back within one fade"
        );
        assert!(e.ramped <= sweep::bound(e.stepped), "pump {i}");
    }
}

/// A pure dynamic band (static 0 dB: its rest design is identity sections, whose poles say
/// nothing) keyed from rest: the bound reads the new design's poles as well, so the first
/// step out of rest is bounded too.
#[test]
fn onset_a_0_db_band_from_rest() {
    let (forced, random) = sweep::cases();
    for i in ONSET_FROM_REST {
        let mut c = random[i - forced.len()].late();
        c.band.gain_db = 0.0;
        let e = sweep::excess(&c);
        println!(
            "case {i} at 0 dB, late: stepped {:.3} dB, ramped {:.3} dB",
            e.stepped, e.ramped
        );
        assert!(e.finite, "case {i}");
        assert!(
            e.ramped <= sweep::bound(e.stepped),
            "case {i}: {:.3}",
            e.ramped
        );
    }
}

/// [`onset_a_0_db_band_from_rest`]'s cases: the sweep's random cases that, with their static
/// gain at 0 dB and keyed late, exceed the bound when only the rest design's poles count
/// (measured 2026-12-07: 3.0, 4.3, 2.3, 5.4 and 28.9 dB).
const ONSET_FROM_REST: [usize; 5] = [19, 23, 49, 67, 208];

/// Two sections from their poles: a complex pair `r·e^{±iθ}` and the real pair `p, q`.
fn pair(r: f64, theta: f64) -> Biquad {
    Biquad {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a1: -2.0 * r * theta.cos(),
        a2: r * r,
    }
}

fn real(p: f64, q: f64) -> Biquad {
    Biquad {
        a1: -(p + q),
        a2: p * q,
        ..Biquad::IDENTITY
    }
}

/// τp per section kind: a complex pair (√a2), a real pair with a pole near 1 and a small a2
/// (a largest-a2 scan would read 0.316), a first-order section (a2 = 0), a negative real
/// pole, identities and no sections (1.0), and the guard for a pole on or past the unit circle
/// and a non-finite section (1e9). The largest over the sections counts.
#[test]
fn pole_tau_reads_the_slowest_pole_of_every_section_kind() {
    use super::pole_tau;
    let close = |a: f64, b: f64| (a - b).abs() <= 1e-6 * b;
    assert!(close(pole_tau(&[pair(0.99, 0.3)]), 100.0));
    assert!(close(pole_tau(&[real(0.9999, 0.1)]), 10_000.0));
    assert!(close(pole_tau(&[real(0.999, 0.0)]), 1_000.0));
    assert!(close(pole_tau(&[real(-0.98, 0.5)]), 50.0));
    assert_eq!(pole_tau(&[Biquad::IDENTITY, Biquad::IDENTITY]), 1.0);
    assert_eq!(pole_tau(&[]), 1.0);
    assert!(close(pole_tau(&[real(1.01, 0.2)]), 1e9));
    assert!(close(pole_tau(&[pair(1.0, 0.1)]), 1e9));
    let nan = Biquad {
        a1: f64::NAN,
        ..Biquad::IDENTITY
    };
    assert!(close(pole_tau(&[nan]), 1e9));
    assert!(close(
        pole_tau(&[pair(0.9, 1.0), real(0.995, 0.3), real(0.5, 0.0)]),
        200.0
    ));
}

/// The regrouping Bell (15 dB/oct, Q 0.05) from 3 dB above its boundary, R −6, the key on from
/// 50 ms at attack 0 %: the tick whose move crosses the boundary designs on its new side to
/// 1e-5 dB, short of the move it was allowed (boundary-first), and crossfades; the next ticks
/// keep the structure (`Keep`) and catch up with the move.
#[test]
fn a_regroup_lands_on_the_boundary_then_catches_up_by_keep() {
    let b = sweep::boundary(15.0, 16.3);
    let band = BandParams {
        slope: Slope::DbPerOct(15.0),
        q: 0.05,
        ..bell(b + 3.0)
    };
    let mut d = dynamics(-8.0, -6.0, 0.0, 0.0);
    d.free = Some((800.0, 1_250.0));
    let mut p = processor(Tuning::DEFAULT, band, d, 1);
    p.set_dynamic_source(SLOT, true);
    let rest = secs(0.05);
    let n = secs(0.4);
    let key: Vec<f32> = (0..n)
        .map(|i| match i {
            _ if i < rest => 0.0,
            _ => (2.0 * PI * 1e3 * i as f64 / FS).sin() as f32,
        })
        .collect();
    let mut out = vec![0.0f32; n];
    let start = p.bands[SLOT].active.structure;
    let mut regroup = None;
    let mut caught_up = false;
    for (k, buf) in out.chunks_mut(CHUNK).enumerate() {
        let before = p.bands[SLOT].active.structure;
        let base = p.bands[SLOT].dynamics.designed;
        p.process_with_key(&mut [buf], Some(&[&key[k * CHUNK..(k + 1) * CHUNK]]));
        let band_now = &p.bands[SLOT];
        let designed = band_now.dynamics.designed;
        let structure_now = band_now.active.structure;
        match regroup {
            None if structure_now != before => {
                assert_eq!(before, start);
                let gain = band.gain_db + designed;
                assert!(
                    gain < b && b - gain <= 1e-5,
                    "lands at {gain} (boundary {b})"
                );
                let at = |db: f64| {
                    structure(&BandParams {
                        gain_db: db,
                        ..band
                    })
                };
                assert_eq!(at(gain), structure_now);
                assert_eq!(at(gain + 1e-5), start);
                assert!(band_now.fade_left > 0, "the regroup crossfades");
                assert!(
                    band_now.dynamics.g() < designed,
                    "the move is past the boundary"
                );
                println!("regroup at chunk {k}: from {base:.4} to {designed:.6} dB");
                regroup = Some(k);
            }
            Some(_) => {
                assert_eq!(structure_now, before, "chunk {k}: Keep after the regroup");
                caught_up |= designed == band_now.dynamics.g();
            }
            None => {}
        }
    }
    assert!(regroup.is_some(), "the move regrouped");
    assert!(caught_up, "the designed move caught up");
}

/// A slow band (Bell 30 Hz Q 1, static 0 dB, T −60, R −30, attack 0 %) on its own tone stepping
/// from −80 to −10 dBFS, in 16-sample blocks.
fn slow_band() -> (EqProcessor, Vec<f32>) {
    let band = BandParams {
        freq_hz: 30.0,
        ..bell(0.0)
    };
    let p = processor(Tuning::DEFAULT, band, dynamics(-60.0, -30.0, 0.0, 0.0), 1);
    let step = secs(0.05);
    let input = (0..secs(0.6))
        .map(|i| {
            let db = if i < step { -80.0 } else { -10.0 };
            (10f64.powf(db / 20.0) * (2.0 * PI * 30.0 * i as f64 / FS).sin()) as f32
        })
        .collect();
    (p, input)
}

/// The readout is the designed move: equal to it after every block, while the move `g` runs
/// ahead of it during a bounded attack.
#[test]
fn the_readout_shows_the_designed_move() {
    let (mut p, input) = slow_band();
    let mut out = input.clone();
    let mut trailing = 0;
    for buf in out.chunks_mut(CHUNK) {
        p.process(&mut [buf]);
        let r = p.dynamic_state(SLOT).unwrap();
        let d = &p.bands[SLOT].dynamics;
        assert_eq!(r.move_db.to_bits(), d.designed.to_bits());
        trailing += usize::from(d.g() < d.designed - 1.0);
    }
    println!("{trailing} blocks with the move more than 1 dB ahead of the designed move");
    assert!(trailing >= 10, "{trailing}");
    let d = &p.bands[SLOT].dynamics;
    assert_eq!(d.designed, d.g(), "caught up");
}

/// The guard mid-move zeroes the state, and the next tick designs the band back to its static
/// gain at once (no bounded creep back: no kept state to protect); after that the band moves
/// from rest under the bound again. A release from a bounded band ends on exactly 0.0, the
/// static design, and the band drops its dynamics.
#[test]
fn the_guard_steps_to_static_and_a_bounded_release_ends_exactly_static() {
    let (mut p, input) = slow_band();
    let static_design = filter::design(&p.bands[SLOT].target.unwrap(), DESIGN, FS).unwrap();
    let mut out = input.clone();
    let mid = secs(0.07) / CHUNK;
    let mut after_guard = None;
    for (k, buf) in out.chunks_mut(CHUNK).enumerate() {
        if k == mid {
            assert!(p.bands[SLOT].dynamics.designed < -1.0, "mid-move");
            buf[3] = f32::NAN;
        }
        p.process(&mut [buf]);
        if k == mid + 1 {
            let band = &p.bands[SLOT];
            assert_eq!(band.dynamics.designed, 0.0, "static at the next tick");
            assert_eq!(band.active.sections, static_design);
            after_guard = Some(k);
        }
    }
    assert!(after_guard.is_some());
    let d = &p.bands[SLOT].dynamics;
    assert!(d.designed < -29.0, "moved again: {}", d.designed);
    p.set_dynamics(SLOT, None);
    let quiet = vec![0.0f32; secs(3.0)];
    let mut out = quiet.clone();
    let mut zero_at = None;
    for (k, buf) in out.chunks_mut(CHUNK).enumerate() {
        p.process(&mut [buf]);
        let band = &p.bands[SLOT];
        if zero_at.is_none() && band.dynamics.designed == 0.0 {
            assert_eq!(band.active.sections, static_design, "bit for bit");
            zero_at = Some(k);
        }
    }
    let zero_at = zero_at.expect("reaches exactly 0.0");
    println!("release: static after {zero_at} chunks");
    assert!(p.dynamic_state(SLOT).is_none(), "dropped");
}

/// t90 of the designed move (the readout: what is heard) after a step of the band's own tone
/// from −80 to −10 dBFS (T −60, Depth 1, 16-sample blocks, 48 kHz): the first block from the
/// step whose move reaches 90 % of `move_db`, in ms.
fn t90_ms(band: BandParams, attack_pct: f64, move_db: f64) -> f64 {
    let mut p = processor(
        Tuning::DEFAULT,
        band,
        dynamics(-60.0, move_db, attack_pct, 50.0),
        1,
    );
    let step = secs(0.1);
    let input: Vec<f32> = (0..secs(0.6))
        .map(|i| {
            let db = if i < step { -80.0 } else { -10.0 };
            (10f64.powf(db / 20.0) * (2.0 * PI * band.freq_hz * i as f64 / FS).sin()) as f32
        })
        .collect();
    let (_, moves) = run(&mut p, &input, CHUNK);
    let last = *moves.last().unwrap();
    assert!(
        (last - move_db).abs() <= 0.1,
        "{band:?} {attack_pct} {move_db}: settles at {last}"
    );
    let k = moves[step / CHUNK..]
        .iter()
        .position(|m| m.abs() >= 0.9 * move_db.abs())
        .unwrap();
    (k * CHUNK) as f64 / FS * 1e3
}

/// The attack's cost of the onset bound, as upper limits: each row's t90 (ms, [`t90_ms`]) at
/// attack 0 % and 50 % for −12, −30 and +12 dB moves, measured with the bound and the #49
/// fallbacks (2026-12-07) plus one chunk (0.333 ms). A change that slows an attack further
/// fails here.
#[test]
fn attack_t90_with_the_onset_bound_stays_within_its_measured_limits() {
    let at = |freq_hz: f64, q: f64, slope: f32, shape: Shape| BandParams {
        shape,
        slope: Slope::DbPerOct(slope),
        freq_hz,
        q,
        ..bell(0.0)
    };
    let rows = [
        (
            "Bell 1 kHz Q1",
            at(1e3, 1.0, 12.0, Shape::Bell),
            T90_BELL_1K,
        ),
        (
            "Bell 300 Hz Q1",
            at(300.0, 1.0, 12.0, Shape::Bell),
            T90_BELL_300,
        ),
        (
            "Bell 100 Hz Q1",
            at(100.0, 1.0, 12.0, Shape::Bell),
            T90_BELL_100,
        ),
        (
            "LS 100 Hz",
            at(100.0, 0.71, 12.0, Shape::LowShelf),
            T90_LS_100,
        ),
        (
            "Bell 30 Hz Q1",
            at(30.0, 1.0, 12.0, Shape::Bell),
            T90_BELL_30,
        ),
        (
            "Bell 1 kHz Q8 96",
            at(1e3, 8.0, 96.0, Shape::Bell),
            T90_BELL_1K_96,
        ),
    ];
    let chunk_ms = CHUNK as f64 / FS * 1e3;
    let mut over = Vec::new();
    for (name, band, limits) in rows {
        for (a, attack) in [0.0, 50.0].into_iter().enumerate() {
            for (m, move_db) in [-12.0, -30.0, 12.0].into_iter().enumerate() {
                let t = t90_ms(band, attack, move_db);
                let limit = limits[a][m] + chunk_ms;
                println!("t90 {name}, attack {attack} %, {move_db:+} dB: {t:.2} ms");
                if t > limit + 1e-9 {
                    over.push(format!(
                        "{name} {attack} % {move_db:+}: {t:.2} > {limit:.2}"
                    ));
                }
            }
        }
    }
    assert!(over.is_empty(), "{}", over.join("\n"));
}

/// [`attack_t90_with_the_onset_bound_stays_within_its_measured_limits`]: measured t90 in ms,
/// `[attack 0 %, 50 %][−12, −30, +12 dB]`, with the skip (0.05 dB) and stride 2 on (#49; the
/// move steps every 32 samples). Without them (47c): Bell 1 kHz 0 % −30 2.67, Bell 300 Hz
/// [[1.67, 7.67, 2.33], [11.67, ×3]], Bell 100 Hz [[4.33, 22.33, 6.00], [15.33, 22.33, 15.33]],
/// LS 100 Hz [[3.67, 6.67, 4.67], [8.33, 8.67, 8.33]], Bell 30 Hz [[14.00, 72.33, 19.33],
/// [14.33, 72.67, 19.33]], Bell 1 kHz Q8 96 [[17.67, 41.67, 19.00], ×2].
const T90_BELL_1K: [[f64; 3]; 2] = [[2.67, 3.33, 2.67], [8.00, 8.00, 8.00]];
const T90_BELL_300: [[f64; 3]; 2] = [[2.00, 8.67, 2.67], [12.00, 12.00, 12.00]];
const T90_BELL_100: [[f64; 3]; 2] = [[4.67, 22.67, 6.67], [15.33, 22.67, 15.33]];
const T90_LS_100: [[f64; 3]; 2] = [[3.33, 6.67, 4.67], [8.00, 8.67, 8.00]];
const T90_BELL_30: [[f64; 3]; 2] = [[14.00, 73.33, 19.33], [14.00, 73.33, 19.33]];
const T90_BELL_1K_96: [[f64; 3]; 2] = [[18.00, 42.00, 19.33], [18.00, 42.00, 19.33]];

/// The trend's step, by hand: a step 0 → 1 dB at 32 samples from τp 100 to 100·e^0.5 samples
/// teaches d ln τp / d move = 0.5 per dB. From there (τp 164.87, `L` = 6 · 32 / 164.87 =
/// 1.1645 dB) a step up, towards slower poles, is `L / (1 + 0.5 · L)` = 0.7360 dB, a step down
/// `L`. The trend knows only that band at that move: other params, another designed move or
/// an identity design (τp 1) read `None`. A step past the bound (0 → 2 dB, allowed 1.1645) is
/// owed: 0.8355 dB off the next step, and a tick that does not move pays one step of it.
#[test]
fn the_pole_trend_steps_inside_the_bound() {
    use super::dynamic::PoleTrend;
    let tau = 100.0 * 0.5f64.exp();
    let l = 6.0 * 32.0 / tau;
    let p = bell(3.0);
    let mut t = PoleTrend::NONE;
    assert_eq!(t.step(&p, 0.0, 5.0, 100.0, 32), None);
    t.landed(&p, (0.0, 100.0), (1.0, tau), 32);
    let up = t.step(&p, 1.0, 5.0, tau, 32).unwrap();
    assert!(
        (up - 0.736_0).abs() < 1e-4 && (up - l / (1.0 + 0.5 * l)).abs() < 1e-12,
        "{up}"
    );
    assert_eq!(t.step(&p, 1.0, -5.0, tau, 32), Some(l));
    assert_eq!(t.step(&bell(4.0), 1.0, 5.0, tau, 32), None);
    assert_eq!(t.step(&p, 0.5, 5.0, tau, 32), None);
    assert_eq!(t.step(&p, 1.0, 5.0, 1.0, 32), None);
    let mut owing = PoleTrend::NONE;
    owing.landed(&p, (0.0, 100.0), (2.0, tau), 32);
    let next = owing.step(&p, 2.0, -5.0, tau, 32).unwrap();
    assert!(
        (next - (l - (2.0 - l))).abs() < 1e-12 && (next - 0.329).abs() < 1e-3,
        "{next}"
    );
    owing.idle(tau, 32);
    assert_eq!(owing.step(&p, 2.0, -5.0, tau, 32), Some(l));
}

/// What a bounded band's ticks did against the onset bound ([`bound_run`]): the bounded
/// ticks, those that ended owing, those that designed twice, those during the glide and after
/// it stopped, and the largest debt.
#[derive(Debug, Default)]
struct BoundRun {
    ticks: usize,
    owing: usize,
    twice: usize,
    gliding: usize,
    after_glide: usize,
    debt_max: f64,
}

/// A Bell (1 kHz, Q 1, 24 dB/oct, static +3 dB, T −40, R −24, attack and release 0 %) under a
/// 1 kHz tone: rest, an attack, a reversal (the tone drops: the move releases to rest), and a
/// second attack from rest. With `glide`, its Q steps to 0.5 on the first tick that ends owing,
/// which glides (`SMOOTH_TAU_S`) and stops before the second attack. At every bounded tick
/// (on the stride, the move, the debt or the design count changed), from the band's sections
/// before and after it: `A` = the active design's step, `B` = the step of the slower of the
/// two designs, `|Δm|` the move. Asserts the debt after the tick ≤ `A − B` (< one step), and
/// the largest sum of `|Δm| − B` over any run of ticks ending there, the glide, the rest and
/// the departures inside it included, ≤ the debt after it: the moves of any run stay inside
/// its summed bound plus one step's error. A tick that does not reach the trend (within the
/// skip) neither moves nor pays, so leaving it out changes neither side.
fn bound_run(glide: bool) -> BoundRun {
    use super::dynamic::tau_step;
    use super::pole_tau;
    let t = Tuning::DEFAULT;
    let dt = t.ramp_len();
    let band = |q: f64| BandParams {
        slope: Slope::DbPerOct(24.0),
        q,
        ..bell(3.0)
    };
    let mut p = processor(t, band(1.0), dynamics(-40.0, -24.0, 0.0, 0.0), 1);
    let input = sine(secs(1.2), |i| match i {
        _ if i < secs(0.05) => -70.0,
        _ if i < secs(0.09) => -10.0,
        _ if i < secs(0.9) => -70.0,
        _ => -10.0,
    });
    let mut run = BoundRun::default();
    let (mut worst_run, mut glided) = (0.0f64, false);
    for (n, block) in input.chunks(CHUNK).enumerate() {
        let read = |p: &EqProcessor| {
            let b = &p.bands[SLOT];
            let tau = pole_tau(b.active.sections.as_slice());
            (b.dynamics.designed, tau, b.trend.owed(), b.redesigns)
        };
        let (m0, tau0, d0, r0) = read(&p);
        let on_stride = p.chunks.is_multiple_of(t.stride());
        let mut buf = block.to_vec();
        p.process(&mut [&mut buf]);
        let (m1, tau1, d1, r1) = read(&p);
        if !on_stride || (m1 == m0 && d1 == d0 && r1 == r0) {
            continue;
        }
        let (a, bound) = (tau_step(tau0, dt), tau_step(tau0.max(tau1), dt));
        let x = (m1 - m0).abs() - bound;
        worst_run = x + worst_run.max(0.0);
        run.ticks += 1;
        run.owing += usize::from(d1 > 0.0);
        run.twice += usize::from(r1 - r0 >= 2);
        run.debt_max = run.debt_max.max(d1);
        match (glided, p.bands[SLOT].smoother.moving()) {
            (true, true) => run.gliding += 1,
            (true, false) => run.after_glide += 1,
            _ => {}
        }
        let eps = 1e-9 * (1.0 + a);
        assert!(
            d1 <= (a - bound).max(0.0) + eps,
            "chunk {n}: debt {d1} past this tick's error {}",
            a - bound
        );
        assert!(
            worst_run <= d1 + eps,
            "chunk {n}: a run of ticks past its bound by {worst_run}, owing {d1} ({run:?})"
        );
        if glide && !glided && d1 > 1e-3 {
            p.set_band(SLOT, Some(band(0.5)));
            glided = true;
        }
    }
    assert!(!glide || glided, "no tick ended owing: {run:?}");
    run
}

/// The onset bound's debt is repaid across every forget ([`bound_run`]): a glide starting on
/// the tick after one that ended owing takes the debt off its step instead of writing it off,
/// and a band back at rest departs without a trend. Measured (2026-12-07): without the glide
/// 1232 bounded ticks, 4 ending owing, the largest debt 0.247 dB (the attack's third tick),
/// none designing twice; with it 1287, the glide starting on 0.078 dB owed (the attack's
/// second tick) and repaying it on its first tick (designing twice: no trend), 265 ticks
/// while it glides and 1020 after it stopped. Pinned: the largest debts (± 0.001 dB), so the
/// run keeps ending owing and the glide keeps starting on a debt; at most one tick designing
/// twice (a trend that never applies designs twice on every tick that slows the poles).
#[test]
fn the_debt_repays_across_forgets() {
    let still = bound_run(false);
    let glide = bound_run(true);
    println!("bound run, no glide: {still:?}\nbound run, glide: {glide:?}");
    assert!(
        still.owing >= 2 && (still.debt_max - 0.247).abs() < 1e-3,
        "{still:?}"
    );
    assert!(
        (glide.debt_max - 0.078).abs() < 1e-3 && glide.gliding > 0 && glide.after_glide > 0,
        "{glide:?}"
    );
    assert!(still.twice == 0 && glide.twice <= 1, "{still:?} {glide:?}");
}

/// The slowest pole in the legal range (every gain shape at 10 and 20 Hz, Q 0.025 … 40, its
/// slopes up to 96 dB/oct, ±30 dB, 48 kHz) and so the slowest bounded move: the full 60 dB
/// takes `60 / (6 · 16 / τp)` chunks, `τp / 4800` s.
#[test]
fn the_slowest_pole_in_the_legal_range() {
    use super::pole_tau;
    use crate::units::q::{Q_MAX_PROVISIONAL, Q_MIN_PROVISIONAL};
    let mut worst = (0.0f64, None);
    for shape in [
        Shape::Bell,
        Shape::LowShelf,
        Shape::HighShelf,
        Shape::TiltShelf,
        Shape::FlatTilt,
    ] {
        for freq_hz in [10.0, 20.0] {
            for q in [Q_MIN_PROVISIONAL, 0.1, 0.71, 1.0, 10.0, Q_MAX_PROVISIONAL] {
                for slope in [f64::from(shape.min_slope()), 12.0, 48.0, 96.0] {
                    for gain_db in [-30.0, -12.0, -1.0, 1.0, 12.0, 30.0] {
                        let b = BandParams {
                            shape,
                            slope: Slope::DbPerOct(slope as f32),
                            freq_hz,
                            gain_db,
                            q,
                            enabled: true,
                        };
                        if let Ok(s) = filter::design(&b, DESIGN, FS) {
                            let tau = pole_tau(s.as_slice());
                            if tau > worst.0 {
                                worst = (tau, Some(b));
                            }
                        }
                    }
                }
            }
        }
    }
    let (tau, b) = worst;
    println!(
        "slowest pole: τp {tau:.0} samples ({:.3} s), the full 60 dB move in {:.2} s: {b:?}",
        tau / FS,
        tau / 4_800.0
    );
    // Measured 2026-12-07: 278 780 samples (5.8 s), a Bell at 10 Hz, Q 40, 96 dB/oct, +30 dB.
    assert!((278_000.0..279_500.0).contains(&tau), "{tau}");
}

/// The heard move: Bell 1 kHz at −25 dB, R −12, T −30, a 1 kHz tone at −10 dBFS for 2 s in
/// 512-sample blocks. The designed move (what the sections, the onset bound and the skip work on) is the
/// whole −12; the readout is the −5 heard (−25 − 12 held to −30). At 0 dB static the readout
/// is the designed move bit for bit after every block. A shape change between two gain shapes
/// mid-move (the crossfade's design, `start_fade`) reports the heard move too.
#[test]
fn s3_the_readout_is_heard_the_designed_move_stays_asked() {
    let input = sine(secs(2.0), |_| -10.0);
    let d = dynamics(-30.0, -12.0, 50.0, 50.0);
    let mut p = processor(Tuning::DEFAULT, bell(-25.0), d, 1);
    let (_, moves) = run(&mut p, &input, 512);
    let dy = &p.bands[SLOT].dynamics;
    assert_eq!(dy.designed, dy.g(), "settled");
    assert!(
        (dy.designed + 12.0).abs() < 1e-9,
        "designed {}",
        dy.designed
    );
    assert!((moves.last().unwrap() + 5.0).abs() < 1e-9, "{moves:?}");
    let shelf = BandParams {
        shape: Shape::LowShelf,
        ..bell(-25.0)
    };
    p.set_band(SLOT, Some(shelf));
    let mut one = input[..16].to_vec();
    p.process(&mut [&mut one]);
    assert!(p.bands[SLOT].fade_left > 0, "a crossfade runs");
    let r = p.dynamic_state(SLOT).unwrap().move_db;
    assert!((r + 5.0).abs() < 1e-9, "after the shape change {r}");
    // Away from the clamp: bit for bit.
    let mut p = processor(Tuning::DEFAULT, bell(0.0), d, 1);
    let mut out = input.clone();
    for buf in out.chunks_mut(512) {
        p.process(&mut [buf]);
        let r = p.dynamic_state(SLOT).unwrap();
        assert_eq!(
            r.move_db.to_bits(),
            p.bands[SLOT].dynamics.designed.to_bits()
        );
    }
    assert!((p.dynamic_state(SLOT).unwrap().move_db + 12.0).abs() < 1e-9);
}

/// #73's Even Tilt (1 kHz, Q 1) at `slope` dB/oct and static `db`: its design reads frequency
/// and gain only.
fn even_tilt(slope: f32, db: f64) -> BandParams {
    BandParams {
        shape: Shape::FlatTilt,
        slope: Slope::DbPerOct(slope),
        ..bell(db)
    }
}

/// #73: runs `input` from `at` in 8-sample blocks until the band's coefficient ramp is running
/// with `0 < pos < len`; returns the next unread sample.
fn until_mid_ramp(p: &mut EqProcessor, input: &[f32], mut at: usize) -> usize {
    while at + 8 <= input.len() {
        let r = p.bands[SLOT].active.ramp;
        if r.len > 0 && r.pos > 0 && r.pos < r.len {
            return at;
        }
        let mut buf = input[at..at + 8].to_vec();
        p.process(&mut [&mut buf]);
        at += 8;
    }
    panic!("no running ramp by sample {at}");
}

#[test]
fn a_slope_toggle_on_a_moving_even_tilt_keeps_its_ramp() {
    let mut p = processor(
        Tuning::DEFAULT,
        even_tilt(6.0, 0.0),
        dynamics(-60.0, 12.0, 0.0, 50.0),
        1,
    );
    let input = zipper_signal();
    let mut at = until_mid_ramp(&mut p, &input, 0);
    for slope in [12.0, 6.0] {
        let band = &p.bands[SLOT];
        let (sections, ramp) = (band.active.sections, band.active.ramp);
        assert!(
            ramp.len > 0 && ramp.pos > 0 && ramp.pos < ramp.len,
            "{ramp:?}"
        );
        assert_eq!(band.fade_left, 0);
        p.set_band(SLOT, Some(even_tilt(slope, 0.0)));
        let band = &p.bands[SLOT];
        assert_eq!(band.fade_left, 0, "slope {slope}: no fade starts");
        assert_eq!(band.active.sections, sections, "slope {slope}");
        assert_eq!(
            (band.active.ramp.pos, band.active.ramp.len),
            (ramp.pos, ramp.len),
            "slope {slope}: the ramp runs on"
        );
        assert_eq!(band.active.ramp.from, ramp.from, "slope {slope}");
        // Ramps start only on stride ticks and last one stride, and the off-stride tick
        // between designs nothing: in one more block no new ramp can start.
        let mut buf = input[at..at + 8].to_vec();
        p.process(&mut [&mut buf]);
        at += 8;
        let band = &p.bands[SLOT];
        if ramp.pos + 8 >= ramp.len {
            assert_eq!(band.active.ramp.len, 0, "slope {slope}: the ramp ended");
        } else {
            assert_eq!(
                (band.active.ramp.pos, band.active.ramp.len),
                (ramp.pos + 8, ramp.len),
                "slope {slope}"
            );
        }
        assert_eq!(band.active.sections, sections, "slope {slope}");
        assert_eq!(band.fade_left, 0, "slope {slope}");
        at = until_mid_ramp(&mut p, &input, at);
    }
}

#[test]
fn a_real_re_design_during_a_ramp_still_steps() {
    let mut p = processor(
        Tuning::DEFAULT,
        even_tilt(6.0, 0.0),
        dynamics(-60.0, 12.0, 0.0, 50.0),
        1,
    );
    let input = zipper_signal();
    until_mid_ramp(&mut p, &input, 0);
    let fade_len = p.fade_len;
    let band = &mut p.bands[SLOT];
    // `follow` designs `now` as given (the move is not added).
    let now = BandParams {
        gain_db: 3.0,
        ..band.glide.unwrap()
    };
    let design = filter::design(&now, DESIGN, FS).unwrap();
    assert_ne!(design, band.active.sections, "another design");
    assert!(band.follow(&now, None, FS, fade_len, 0));
    assert_eq!(band.active.ramp.len, 0, "the ramp ended");
    assert_eq!(band.active.sections, design);
}
