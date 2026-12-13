//! A Slope change on a dynamic Even Tilt does not cut its gain move (#73).
//!
//! An Even Tilt's design reads frequency and gain only, so a slope change re-designs the very
//! sections the band already runs. Before #73 a slope rise ended a moving band's coefficient
//! ramp (the set stepped to the ramp's end) and a slope drop crossfaded to a stepped incoming
//! set; Slope automation toggling every block turned each stride's ramp into a step.
//!
//! **The measure and the signal** (the task's spec, its review C2):
//! - 48 kHz, mono, slot 0: Even Tilt (`Shape::FlatTilt`), 1 kHz, Q 1, slope 6 dB/oct (toggled
//!   6 ↔ 12), enabled.
//! - Dynamic runs: static gain 0 dB; `Dynamics { range_db: R, threshold_db: −60, auto: false,
//!   attack_pct: 0, release_pct: 50, free: None }`, R ∈ {+12, +30, −12}. The detector follows the
//!   band (a band-pass at 1 kHz, Q 1): it hears the 300 Hz tone ≈ 10 dB down, so −6 dBFS is
//!   ≈ 44 dB over −60, past every R. Precondition: the untoggled run's readout reaches R ± 0.05 dB.
//! - Static runs: the same, gain +6 dB (a 0 dB Even Tilt designs no sections), no dynamics.
//! - Signal: a 300 Hz sine at −60 dBFS for 50 ms, rising linearly in dB to −6 dBFS over 20 ms,
//!   held at −6 dBFS to 250 ms (12 000 samples). The HF window, samples 2 400 … 10 591, lies
//!   inside it; "the last 20 ms" is 230 … 250 ms.
//! - Toggled: before every block, `set_band(0, …)` with the other slope (6 → 12 → 6 …), the
//!   rest unchanged. Blocks of 8, 64 and 512 samples.
//! - HF: Hann-windowed spectrum of the output over 8192 samples from the rise's start;
//!   HF dB = 10·log10(Σ|X|² over bins ≥ 4 kHz / Σ|X|² over bins 250 … 350 Hz).
//!
//! **Bars** (the spec's behaviour table): HF within [`HF_BAR_DB`] of the untoggled run; the
//! move ends at R ± [`MOVE_TOL_DB`] in both runs, the toggled run no later than the untoggled
//! one + max(one block, 10 % of the untoggled run's time from the rise's start), the output
//! RMS over the last 20 ms within [`RMS_BAR_DB`]; without dynamics the toggled run is
//! bit-identical to the untoggled one, with constant settings and while a gain glides.
//!
//! **The measure sees the defect** (the spec's ruling during the build: per block size, by a
//! witness): on the base (release/0.8 @ 6a0ea4e, before #73) at least one range's HF delta
//! exceeds 1.0 dB at each block size; the witnesses are [`WITNESSES`]. R +30 at 512 samples
//! was −0.78 dB on the base and is no witness. Base deltas, R +12 / +30 / −12: 8 samples
//! +26.09 / +33.40 / +32.48 dB, 64 samples +1.66 / +3.98 / +6.95 dB, 512 samples
//! +1.19 / −0.78 / +5.33 dB. The C3 gliding run first differed at sample 2 880 (8 samples).
// Tests may index and unwrap: a panic is a failed test.
#![allow(clippy::indexing_slicing, clippy::unwrap_used)]

use realfft::RealFftPlanner;
use sauceeq_dsp::band::{BandParams, Dynamics, Shape, Slope};
use sauceeq_dsp::process::EqProcessor;
use std::f64::consts::PI;

const FS: f64 = 48_000.0;
const SLOT: usize = 0;
/// The HF bar: the R2 check's own bar for a mid-move switch.
const HF_BAR_DB: f64 = 1.0;
/// The a3 tolerance on the readout move (`tests/dynamics_processor.rs`).
const MOVE_TOL_DB: f64 = 0.05;
/// The output RMS bar over the last 20 ms.
const RMS_BAR_DB: f64 = 0.01;
const RANGES: [f64; 3] = [12.0, 30.0, -12.0];
const BLOCKS: [usize; 3] = [8, 64, 512];
/// The rise's start (50 ms), its end (70 ms) and the signal's end (250 ms), in samples.
const RISE: usize = 2_400;
const RISE_END: usize = 3_360;
const LEN: usize = 12_000;
/// The HF window's length in samples.
const WINDOW: usize = 8_192;
/// The tone in Hz.
const TONE_HZ: f64 = 300.0;

const _: () = assert!(RISE + WINDOW <= LEN && RISE_END > RISE);

/// The cases (R, block, base HF delta in dB) through which this measure saw the defect on the
/// base: at least one per block size (header).
const WITNESSES: [(f64, usize, f64); 8] = [
    (12.0, 8, 26.09),
    (30.0, 8, 33.40),
    (-12.0, 8, 32.48),
    (12.0, 64, 1.66),
    (30.0, 64, 3.98),
    (-12.0, 64, 6.95),
    (12.0, 512, 1.19),
    (-12.0, 512, 5.33),
];

#[test]
fn every_block_size_has_a_witness_over_the_bar() {
    for block in BLOCKS {
        assert!(
            WITNESSES
                .iter()
                .any(|w| w.1 == block && w.2 > HF_BAR_DB && RANGES.contains(&w.0)),
            "block {block}"
        );
    }
}

fn tilt(slope: f32, gain_db: f64) -> BandParams {
    BandParams {
        shape: Shape::FlatTilt,
        slope: Slope::DbPerOct(slope),
        freq_hz: 1_000.0,
        gain_db,
        q: 1.0,
        enabled: true,
    }
}

fn dynamics(range_db: f64) -> Dynamics {
    Dynamics {
        range_db,
        threshold_db: -60.0,
        auto: false,
        attack_pct: 0.0,
        release_pct: 50.0,
        free: None,
    }
}

/// The 300 Hz tone: −60 dBFS, rising linearly in dB to −6 over 50 … 70 ms, held to 250 ms.
fn signal() -> Vec<f32> {
    (0..LEN)
        .map(|i| {
            let db = if i < RISE {
                -60.0
            } else if i < RISE_END {
                -60.0 + 54.0 * (i - RISE) as f64 / (RISE_END - RISE) as f64
            } else {
                -6.0
            };
            (10f64.powf(db / 20.0) * (2.0 * PI * TONE_HZ * i as f64 / FS).sin()) as f32
        })
        .collect()
}

struct Run {
    out: Vec<f32>,
    /// The readout move after each block, with the block's end sample.
    moves: Vec<(usize, f64)>,
    redesigns: u64,
}

/// One run: `gain(start)` is the band's gain from the block starting at `start` on; the slope
/// toggles 6 ↔ 12 before every block when `toggled`, and is 6 otherwise. A band is sent
/// before a block whenever the run toggles or the gain changes.
fn run(
    d: Option<Dynamics>,
    block: usize,
    toggled: bool,
    gain: impl Fn(usize) -> f64,
    input: &[f32],
) -> Run {
    let mut p = EqProcessor::new(FS, 1);
    p.set_band(SLOT, Some(tilt(6.0, gain(0))));
    p.set_dynamics(SLOT, d);
    let mut out = input.to_vec();
    let mut moves = Vec::new();
    let (mut slope, mut sent_gain) = (6.0f32, gain(0));
    for (k, buf) in out.chunks_mut(block).enumerate() {
        let start = k * block;
        let g = gain(start);
        if toggled {
            slope = if slope == 6.0 { 12.0 } else { 6.0 };
        }
        if toggled || g.to_bits() != sent_gain.to_bits() {
            p.set_band(SLOT, Some(tilt(slope, g)));
            sent_gain = g;
        }
        p.process(&mut [buf]);
        moves.push((
            start + buf.len(),
            p.dynamic_state(SLOT).map_or(f64::NAN, |r| r.move_db),
        ));
    }
    Run {
        out,
        moves,
        redesigns: p.redesigns(),
    }
}

/// HF dB of `out` over the window (the header's measure).
fn hf_db(out: &[f32]) -> f64 {
    let fft = RealFftPlanner::<f64>::new().plan_fft_forward(WINDOW);
    let mut x: Vec<f64> = (0..WINDOW)
        .map(|n| {
            let w = 0.5 - 0.5 * (2.0 * PI * n as f64 / (WINDOW - 1) as f64).cos();
            w * f64::from(out[RISE + n])
        })
        .collect();
    let mut spectrum = fft.make_output_vec();
    fft.process(&mut x, &mut spectrum).unwrap();
    let hz = |k: usize| k as f64 * FS / WINDOW as f64;
    let (mut hf, mut tone) = (0.0, 0.0);
    for (k, c) in spectrum.iter().enumerate() {
        let f = hz(k);
        if f >= 4_000.0 {
            hf += c.norm_sqr();
        } else if (250.0..=350.0).contains(&f) {
            tone += c.norm_sqr();
        }
    }
    10.0 * (hf / tone).log10()
}

/// The first block end (samples from the rise's start) after which the readout is R ± 0.05.
fn reached(moves: &[(usize, f64)], r: f64) -> Option<usize> {
    moves
        .iter()
        .find(|m| m.0 > RISE && (m.1 - r).abs() <= MOVE_TOL_DB)
        .map(|m| m.0 - RISE)
}

fn rms_db(x: &[f32]) -> f64 {
    let s: f64 = x.iter().map(|v| f64::from(*v).powi(2)).sum();
    10.0 * (s / x.len() as f64).log10()
}

fn ms(samples: usize) -> f64 {
    samples as f64 * 1e3 / FS
}

#[test]
fn hf_with_slope_toggling_every_block_is_within_1_db_of_the_untoggled_run() {
    let input = signal();
    let mut failures = Vec::new();
    for r in RANGES {
        for block in BLOCKS {
            let plain = run(Some(dynamics(r)), block, false, |_| 0.0, &input);
            let toggled = run(Some(dynamics(r)), block, true, |_| 0.0, &input);
            let (a, b) = (hf_db(&plain.out), hf_db(&toggled.out));
            let same = plain
                .out
                .iter()
                .zip(&toggled.out)
                .all(|(x, y)| x.to_bits() == y.to_bits());
            println!(
                "R {r:+} block {block:3}: HF untoggled {a:.2} dB, toggled {b:.2} dB, delta {:+.2} dB; \
                 redesigns {} / {}; bit-identical {same}; base witness {:?}",
                b - a,
                plain.redesigns,
                toggled.redesigns,
                WITNESSES
                    .iter()
                    .find(|w| w.0 == r && w.1 == block)
                    .map(|w| w.2)
            );
            if (b - a).abs() > HF_BAR_DB {
                failures.push((r, block, a, b));
            }
        }
    }
    assert!(failures.is_empty(), "over {HF_BAR_DB} dB: {failures:?}");
}

#[test]
fn the_move_completes_with_slope_toggling_every_block() {
    let input = signal();
    let mut failures = Vec::new();
    for r in RANGES {
        for block in BLOCKS {
            let plain = run(Some(dynamics(r)), block, false, |_| 0.0, &input);
            let toggled = run(Some(dynamics(r)), block, true, |_| 0.0, &input);
            let t_plain = reached(&plain.moves, r);
            let t_toggled = reached(&toggled.moves, r);
            let end_plain = plain.moves.last().unwrap().1;
            let end_toggled = toggled.moves.last().unwrap().1;
            let last = LEN - (LEN as f64 * 20.0 / 250.0) as usize;
            let rms = rms_db(&toggled.out[last..]) - rms_db(&plain.out[last..]);
            println!(
                "R {r:+} block {block:3}: reached untoggled {:?} ms, toggled {:?} ms; end move \
                 {end_plain:.4} / {end_toggled:.4} dB; last-20 ms RMS delta {rms:+.5} dB",
                t_plain.map(ms),
                t_toggled.map(ms)
            );
            // Precondition: the untoggled run's move reaches R.
            let t_plain = t_plain.expect("the untoggled move reaches R ± 0.05 dB");
            assert!(
                (end_plain - r).abs() <= MOVE_TOL_DB,
                "untoggled end {end_plain}"
            );
            let late = block.max(t_plain / 10);
            let ok = (end_toggled - r).abs() <= MOVE_TOL_DB
                && t_toggled.is_some_and(|t| t <= t_plain + late)
                && rms.abs() <= RMS_BAR_DB;
            if !ok {
                failures.push((r, block));
            }
        }
    }
    assert!(failures.is_empty(), "failed: {failures:?}");
}

fn first_difference(a: &[f32], b: &[f32]) -> Option<usize> {
    a.iter()
        .zip(b)
        .position(|(x, y)| x.to_bits() != y.to_bits())
}

#[test]
fn without_dynamics_a_slope_toggle_is_bit_identical() {
    let input = signal();
    for block in BLOCKS {
        let plain = run(None, block, false, |_| 6.0, &input);
        let toggled = run(None, block, true, |_| 6.0, &input);
        let first = first_difference(&plain.out, &toggled.out);
        println!("block {block:3}: first differing sample {first:?}");
        assert_eq!(first, None, "block {block}");
    }
}

#[test]
fn without_dynamics_gliding_a_slope_toggle_is_bit_identical() {
    // The gain is set to +12 dB at 60 ms (the first block starting there or later), both runs.
    let at = (0.060 * FS) as usize;
    let gain = |start: usize| if start >= at { 12.0 } else { 6.0 };
    let input = signal();
    for block in BLOCKS {
        let plain = run(None, block, false, gain, &input);
        let toggled = run(None, block, true, gain, &input);
        let first = first_difference(&plain.out, &toggled.out);
        println!("block {block:3}: first differing sample {first:?}");
        assert_eq!(first, None, "block {block}");
    }
}
