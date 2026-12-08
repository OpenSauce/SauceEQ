//! #60: Auto switched back on starts fresh (D1), a band off or static across a rate change
//! detects at the new rate (D2), a non-finite key sample reads as silence (R1).
//!
//! Stereo, Bell 1 kHz Q 1 12 dB/oct at 0 dB in slot 0, range −12, attack and release 50 %;
//! "a tone at L" is a 1 kHz sine with peak L dBFS, its phase running across calls. Expected
//! numbers are the issue's acceptance values.

use sauceeq_dsp::band::{BandParams, Dynamics, Shape, Slope};
use sauceeq_dsp::process::{DynamicReadout, EqProcessor};
use std::f64::consts::PI;

const FS: f64 = 48_000.0;
const SLOT: usize = 0;

fn bell() -> BandParams {
    BandParams {
        shape: Shape::Bell,
        slope: Slope::DbPerOct(12.0),
        freq_hz: 1_000.0,
        gain_db: 0.0,
        q: 1.0,
        enabled: true,
    }
}

fn dynamics(threshold_db: f64, auto: bool) -> Dynamics {
    Dynamics {
        range_db: -12.0,
        threshold_db,
        auto,
        attack_pct: 50.0,
        release_pct: 50.0,
        free: None,
    }
}

fn processor(fs: f64, d: Dynamics) -> EqProcessor {
    let mut p = EqProcessor::new(fs, 2);
    p.set_band(SLOT, Some(bell()));
    p.set_dynamics(SLOT, Some(d));
    p
}

/// A 1 kHz sine whose phase runs across calls.
#[derive(Clone, Copy)]
struct Tone {
    n: usize,
    fs: f64,
}

impl Tone {
    fn new(fs: f64) -> Tone {
        Tone { n: 0, fs }
    }

    fn take(&mut self, db: f64, len: usize) -> Vec<f32> {
        let a = 10f64.powf(db / 20.0);
        let v = (self.n..self.n + len)
            .map(|i| (a * (2.0 * PI * 1_000.0 * i as f64 / self.fs).sin()) as f32)
            .collect();
        self.n += len;
        v
    }
}

/// `s` seconds of `tone` at `db` through `p` in `block`-sample stereo blocks; channel 0 out.
fn feed(p: &mut EqProcessor, tone: &mut Tone, db: f64, s: f64, block: usize) -> Vec<f32> {
    let total = (s * tone.fs).round() as usize;
    let mut out = Vec::with_capacity(total);
    while out.len() < total {
        let mut l = tone.take(db, block.min(total - out.len()));
        let mut r = l.clone();
        p.process(&mut [&mut l, &mut r]);
        out.extend_from_slice(&l);
    }
    out
}

fn state(p: &EqProcessor) -> DynamicReadout {
    p.dynamic_state(SLOT)
        .expect("a running dynamic band reads out")
}

fn close(actual: f64, expected: f64, tol: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= tol,
        "{what}: {actual:.4} vs {expected:.4} (tol {tol})"
    );
}

/// The largest |2nd difference| of `x`.
fn max_d2(x: &[f32]) -> f64 {
    x.windows(3)
        .map(|w| (f64::from(w[0]) - 2.0 * f64::from(w[1]) + f64::from(w[2])).abs())
        .fold(0.0, f64::max)
}

/// The threshold at the first stride tick from here on (16-sample blocks until the readout
/// leaves `before`), and the tone's generator after it.
fn first_tick_threshold(p: &mut EqProcessor, tone: &mut Tone, db: f64, before: f64) -> f64 {
    for _ in 0..4 {
        feed(p, tone, db, 16.0 / FS, 16);
        let t = state(p).threshold_db;
        if t != before {
            return t;
        }
    }
    panic!("no stride tick in 4 chunks");
}

#[test]
fn d1_auto_switched_back_on_starts_fresh() {
    let auto = dynamics(-30.0, true);
    // The fresh Auto band on the −40 tone.
    let mut fresh = processor(FS, auto);
    let mut tf = Tone::new(FS);
    let fresh_threshold = first_tick_threshold(&mut fresh, &mut tf, -40.0, f64::NAN);
    feed(&mut fresh, &mut tf, -40.0, 2.0, 512);
    let fresh_move = state(&fresh).move_db;

    let mut p = processor(FS, auto);
    let mut t = Tone::new(FS);
    feed(&mut p, &mut t, -6.0, 3.0, 512);
    p.set_dynamics(SLOT, Some(dynamics(-30.0, false)));
    feed(&mut p, &mut t, -40.0, 10.0, 512);
    close(state(&p).threshold_db, -30.0, 0.0, "manual threshold");
    p.set_dynamics(SLOT, Some(auto));
    let threshold = first_tick_threshold(&mut p, &mut t, -40.0, -30.0);
    // The issue's value for the fresh band (today the band read −18.15 here).
    close(fresh_threshold, -52.0, 0.01, "fresh Auto threshold");
    close(threshold, fresh_threshold, 0.01, "Auto back on");
    feed(&mut p, &mut t, -40.0, 2.0, 512);
    close(state(&p).move_db, fresh_move, 0.1, "move by 2 s");
}

/// 1 s of the −20 tone at `from`, the band let go (`how`), the rate changed to `to`, the band
/// back, 2 s of the tone at `to`: the band reads the level and move of a fresh `to` processor.
fn d2_case(from: f64, to: f64, release: bool) {
    let d = dynamics(-30.0, false);
    let what = format!(
        "{from} -> {to}, {}",
        if release { "released" } else { "disabled" }
    );
    let mut p = processor(from, d);
    let mut t = Tone::new(from);
    feed(&mut p, &mut t, -20.0, 1.0, 512);
    if release {
        p.set_dynamics(SLOT, None);
        feed(&mut p, &mut t, -20.0, 4.0, 512);
        assert_eq!(p.dynamic_state(SLOT), None, "{what}: released");
    } else {
        p.set_band(
            SLOT,
            Some(BandParams {
                enabled: false,
                ..bell()
            }),
        );
        feed(&mut p, &mut t, -20.0, 0.1, 512);
    }
    p.set_sample_rate(to);
    if release {
        p.set_dynamics(SLOT, Some(d));
    } else {
        p.set_band(SLOT, Some(bell()));
    }
    let mut t = Tone::new(to);
    feed(&mut p, &mut t, -20.0, 2.0, 512);
    let r = state(&p);
    close(r.level_db, -20.0, 0.01, &format!("{what}: level"));
    close(r.move_db, -10.0, 0.01, &format!("{what}: move"));
}

#[test]
fn d2_a_band_off_across_a_rate_change_detects_at_the_new_rate() {
    for (from, to) in [(44_100.0, 192_000.0), (48_000.0, 44_100.0)] {
        for release in [false, true] {
            d2_case(from, to, release);
        }
    }
    // The control: a fresh processor at each rate reads the same.
    for fs in [192_000.0, 44_100.0] {
        let mut p = processor(fs, dynamics(-30.0, false));
        feed(&mut p, &mut Tone::new(fs), -20.0, 2.0, 512);
        close(state(&p).level_db, -20.0, 0.01, "fresh level");
        close(state(&p).move_db, -10.0, 0.01, "fresh move");
    }
}

const BLOCK: usize = 512;

/// A sidechain band on the −20 tone keyed by the −10 tone, held at −12, with its tones.
fn keyed() -> (EqProcessor, Tone, Tone) {
    let mut p = processor(FS, dynamics(-30.0, false));
    p.set_dynamic_source(SLOT, true);
    let (mut main, mut key) = (Tone::new(FS), Tone::new(FS));
    for _ in 0..(FS as usize / BLOCK) {
        keyed_block(&mut p, &mut main, &mut key, |_| {});
    }
    close(state(&p).move_db, -12.0, 0.001, "held move");
    (p, main, key)
}

/// One block of the keyed run, `poison` applied to key channel 0; channel 0 out.
fn keyed_block(
    p: &mut EqProcessor,
    main: &mut Tone,
    key: &mut Tone,
    poison: impl Fn(&mut [f32]),
) -> Vec<f32> {
    let mut l = main.take(-20.0, BLOCK);
    let mut r = l.clone();
    let mut k0 = key.take(-10.0, BLOCK);
    let k1 = k0.clone();
    poison(&mut k0);
    p.process_with_key(&mut [&mut l, &mut r], Some(&[&k0, &k1]));
    l
}

/// `blocks` blocks of the keyed run, `poison(k)` on block `k`'s key; the output and the move
/// after each block.
fn keyed_run(
    p: &mut EqProcessor,
    main: &mut Tone,
    key: &mut Tone,
    blocks: usize,
    poison: impl Fn(usize, &mut [f32]),
) -> (Vec<f32>, Vec<f64>) {
    let mut out = Vec::new();
    let mut moves = Vec::new();
    for k in 0..blocks {
        out.extend(keyed_block(p, main, key, |x| poison(k, x)));
        moves.push(state(p).move_db);
    }
    (out, moves)
}

#[test]
fn r1_a_non_finite_key_sample_reads_as_silence() {
    let ms = |s: f64| (s * FS).round() as usize;
    // 200 ms in blocks, rounded up.
    let blocks = ms(0.2).div_ceil(BLOCK);
    let (p0, main0, key0) = keyed();
    let (mut twin, mut tm, mut tk) = (p0.clone(), main0, key0);
    let (finite, finite_moves) = keyed_run(&mut twin, &mut tm, &mut tk, blocks, |_, _| {});
    let finite_d2 = max_d2(&finite[..ms(0.1)]);
    // (a), (c): one bad sample mid-block, in the first block.
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let (mut p, mut main, mut key) = (p0.clone(), main0, key0);
        let (out, moves) = keyed_run(&mut p, &mut main, &mut key, blocks, |k, x| {
            if k == 0 {
                x[BLOCK / 2 + 3] = bad;
            }
        });
        let d2 = max_d2(&out[..ms(0.1)]);
        assert!(
            d2 <= 2.0 * finite_d2,
            "{bad}: |2nd diff| {d2} vs {finite_d2}"
        );
        // The move after every block stays with the finite run's: it never jumps.
        for (m, f) in moves.iter().zip(&finite_moves) {
            close(*m, *f, 0.05, &format!("{bad}: move"));
        }
        close(
            moves[blocks - 1],
            -12.0,
            0.05,
            &format!("{bad}: move at 200 ms"),
        );
    }
    // (b): a NaN in every block for 2 s.
    let blocks = ms(2.0).div_ceil(BLOCK);
    let (mut p, mut main, mut key) = (p0.clone(), main0, key0);
    let (out, moves) = keyed_run(&mut p, &mut main, &mut key, blocks, |_, x| {
        x[BLOCK / 2 + 3] = f32::NAN;
    });
    assert!(out.iter().all(|v| v.is_finite()), "output finite");
    let d2 = max_d2(&out);
    assert!(
        d2 <= 2.0 * finite_d2,
        "every block: |2nd diff| {d2} vs {finite_d2}"
    );
    close(moves[blocks - 1], -12.0, 0.05, "every block: move");
}

/// The guard on the input is unchanged: a NaN in the main input of a keyed band zeroes the
/// sections; the output is finite again from the next chunk.
#[test]
fn r1_a_non_finite_input_still_trips_the_guard() {
    let (mut p, mut main, mut key) = keyed();
    let mut l = main.take(-20.0, BLOCK);
    l[BLOCK / 2 + 3] = f32::NAN;
    let mut r = l.clone();
    let k = key.take(-10.0, BLOCK);
    p.process_with_key(&mut [&mut l, &mut r], Some(&[&k, &k]));
    let (out, _) = keyed_run(&mut p, &mut main, &mut key, 4, |_, _| {});
    assert!(out.iter().all(|v| v.is_finite()), "finite after the block");
}
