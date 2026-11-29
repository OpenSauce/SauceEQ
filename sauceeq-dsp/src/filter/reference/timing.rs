//! Per-design timing probe (ignored; run by hand): the cost of one live design, in
//! ns, for a fixed set of cases, so each
//! filter-rule task can report its per-design ratio against its parent commit (review C5: "no
//! slower" is judged at processor level by `process/timing.rs`; this is the per-design ratio
//! reported next to it). Two columns per case, both `Design::Matched` at 48 kHz, f0 moving on
//! every call through 64 log-spaced values of the case's range:
//! - `uncached`: `filter::design`, a fresh cache per call (the UI's curves);
//! - `glide`: `filter::design_cached` with one kept cache, as a band re-designs per chunk
//!   during an f0 glide (the rate slot misses; stage Qs and angles hit).
//!
//! Live code only: nothing here reads the frozen copy. Median of 5 rounds of 50 000 calls.
//!
//! `cargo test -p sauceeq-dsp --lib --release -- --ignored --nocapture design_timing_probe`
// Tests may index and unwrap: a panic is a failed test, not an audio-path bug.
#![allow(clippy::indexing_slicing, clippy::unwrap_used)]

use crate::band::{BandParams, Shape, Slope};
use crate::filter::{self, Cache, Design, prototype};
use std::hint::black_box;
use std::time::Instant;

const FS: f64 = 48_000.0;
const CALLS: usize = 50_000;
const ROUNDS: usize = 5;
const F0S: usize = 64;

/// What one case times.
#[derive(Clone, Copy)]
enum Call {
    /// `filter::design` / `design_cached`.
    Design,
    /// `prototype::sections` alone (the analog part).
    Prototype,
}

/// One row: name, shape, slope (dB/oct), gain (dB), Q, f0 range (Hz), what is timed.
type Case = (&'static str, Shape, f32, f64, f64, (f64, f64), Call);

const CASES: [Case; 15] = [
    (
        "Bell 12",
        Shape::Bell,
        12.0,
        6.0,
        1.0,
        (100.0, 10_000.0),
        Call::Design,
    ),
    // F0 through s′'s ramp (from 0.4·fs),
    // fd's and fb's caps, the bridge (0.499 – 0.509·fs, two rule solves and the blend) and fe's
    // cap, at Q 1 (the parent's linear weight), Q 2 (the eased weight) and Q 10.
    (
        "Bell 12 0.4 – 0.52·fs Q 1",
        Shape::Bell,
        12.0,
        6.0,
        1.0,
        (0.4 * FS, 0.52 * FS),
        Call::Design,
    ),
    (
        "Bell 12 0.4 – 0.52·fs Q 2",
        Shape::Bell,
        12.0,
        6.0,
        2.0,
        (0.4 * FS, 0.52 * FS),
        Call::Design,
    ),
    (
        "Bell 12 0.4 – 0.52·fs Q 10",
        Shape::Bell,
        12.0,
        6.0,
        10.0,
        (0.4 * FS, 0.52 * FS),
        Call::Design,
    ),
    (
        "Bell 12 prototype",
        Shape::Bell,
        12.0,
        6.0,
        1.0,
        (100.0, 10_000.0),
        Call::Prototype,
    ),
    (
        "High Cut 12",
        Shape::HighCut,
        12.0,
        0.0,
        1.0,
        (100.0, 12_000.0),
        Call::Design,
    ),
    (
        "High Cut 12 prototype",
        Shape::HighCut,
        12.0,
        0.0,
        1.0,
        (100.0, 12_000.0),
        Call::Prototype,
    ),
    (
        "High Cut 12 f0 > 12k",
        Shape::HighCut,
        12.0,
        0.0,
        1.0,
        (12_000.0, 20_000.0),
        Call::Design,
    ),
    (
        "High Cut 96",
        Shape::HighCut,
        96.0,
        0.0,
        1.0,
        (100.0, 12_000.0),
        Call::Design,
    ),
    (
        "High Cut 96 prototype",
        Shape::HighCut,
        96.0,
        0.0,
        1.0,
        (100.0, 12_000.0),
        Call::Prototype,
    ),
    (
        "Band Pass 12",
        Shape::BandPass,
        12.0,
        0.0,
        1.0,
        (100.0, 10_000.0),
        Call::Design,
    ),
    (
        "High Shelf 12",
        Shape::HighShelf,
        12.0,
        6.0,
        1.0,
        (100.0, 10_000.0),
        Call::Design,
    ),
    (
        "Tilt Shelf 12",
        Shape::TiltShelf,
        12.0,
        6.0,
        1.0,
        (100.0, 10_000.0),
        Call::Design,
    ),
    (
        "Low Cut 12",
        Shape::LowCut,
        12.0,
        0.0,
        1.0,
        (100.0, 10_000.0),
        Call::Design,
    ),
    (
        "Bell 96",
        Shape::Bell,
        96.0,
        6.0,
        1.0,
        (100.0, 10_000.0),
        Call::Design,
    ),
];

/// Median over [`ROUNDS`] of the mean ns per call of `each` over [`CALLS`] calls.
fn ns_per_call(mut each: impl FnMut(usize)) -> f64 {
    let mut rounds: Vec<f64> = (0..ROUNDS)
        .map(|_| {
            let started = Instant::now();
            for i in 0..CALLS {
                each(i);
            }
            started.elapsed().as_secs_f64() * 1e9 / CALLS as f64
        })
        .collect();
    rounds.sort_by(f64::total_cmp);
    rounds[ROUNDS / 2]
}

#[test]
#[ignore = "timing probe, run by hand"]
fn design_timing_probe() {
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    for (name, shape, slope, gain_db, q, (lo, hi), call) in CASES {
        let bands: Vec<BandParams> = (0..F0S)
            .map(|k| BandParams {
                shape,
                slope: Slope::DbPerOct(slope),
                freq_hz: lo * (hi / lo).powf(k as f64 / (F0S - 1) as f64),
                gain_db,
                q,
                enabled: true,
            })
            .collect();
        // Every case designs (a failed design would time an early return).
        assert!(
            bands
                .iter()
                .all(|b| filter::design(b, Design::Matched, FS).is_ok()),
            "{name}"
        );
        let (uncached, glide) = match call {
            Call::Design => {
                let uncached = ns_per_call(|i| {
                    black_box(filter::design(
                        black_box(&bands[i % F0S]),
                        Design::Matched,
                        FS,
                    ))
                    .ok();
                });
                let mut cache = Cache::new();
                let glide = ns_per_call(|i| {
                    let b = black_box(&bands[i % F0S]);
                    black_box(filter::design_cached(b, Design::Matched, FS, &mut cache)).ok();
                });
                (uncached, Some(glide))
            }
            Call::Prototype => {
                let uncached = ns_per_call(|i| {
                    black_box(prototype::sections(black_box(&bands[i % F0S]))).ok();
                });
                (uncached, None)
            }
        };
        let glide = glide.map_or_else(|| "-".to_owned(), |g| format!("{g:.0}"));
        eprintln!("R0 design {profile} {name:>26}: uncached {uncached:.0} ns | glide {glide} ns");
    }
}
