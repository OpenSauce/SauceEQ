//! Dynamic bands on the audio thread (#47): after `EqProcessor::new` nothing allocates (its own
//! test binary: one global allocator per binary, the counting one from `auto_gain_alloc.rs`).

use sauceeq_dsp::band::{BandParams, Dynamics, MAX_BANDS, Shape, Slope};
use sauceeq_dsp::process::EqProcessor;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::f64::consts::PI;

struct CountingAlloc;

thread_local! {
    static ARMED: Cell<bool> = const { Cell::new(false) };
    static CALLS: Cell<usize> = const { Cell::new(0) };
}

fn count() {
    if ARMED.try_with(Cell::get).unwrap_or(false) {
        let _ = CALLS.try_with(|c| c.set(c.get() + 1));
    }
}

// SAFETY (whole impl): every call forwards the caller's pointer and layout
// unchanged to `System`, which upholds the `GlobalAlloc` contract.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count();
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count();
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

const GAIN_SHAPES: [Shape; 5] = [
    Shape::Bell,
    Shape::LowShelf,
    Shape::HighShelf,
    Shape::TiltShelf,
    Shape::FlatTilt,
];

// 24 dynamic bands of the five gain shapes (Free on half) moving on a loud input, with and
// without a key: `set_dynamics`, `set_dynamic_depth`, `set_dynamic_source`, `process`,
// `process_with_key`, `dynamic_state`, `reset`, `set_sample_rate`.
#[test]
fn dynamics_no_allocation_after_new() {
    let mut p = EqProcessor::new(48_000.0, 2);
    let n = 256;
    let signal: Vec<f32> = (0..n)
        .map(|i| (0.5 * (2.0 * PI * 997.0 * i as f64 / 48_000.0).sin()) as f32)
        .collect();
    let (mut l, mut r, key) = (signal.clone(), signal.clone(), signal.clone());
    ARMED.with(|a| a.set(true));
    let mut sum = 0.0;
    for round in 0..40usize {
        for i in 0..MAX_BANDS {
            let band = BandParams {
                shape: GAIN_SHAPES[(i + round) % 5],
                slope: Slope::DbPerOct(12.0),
                freq_hz: 60.0 * 1.3f64.powi(i as i32),
                gain_db: if i % 2 == 0 { 3.0 } else { -3.0 },
                q: 0.7 + 0.1 * (i % 5) as f64,
                enabled: true,
            };
            p.set_band(i, Some(band));
            let free = (i % 2 == 0).then_some((100.0, 8_000.0));
            let d = Dynamics {
                range_db: if i % 3 == 0 { 9.0 } else { -12.0 },
                threshold_db: -50.0 + round as f64,
                free,
                auto: false,
                ..Dynamics::DEFAULT
            };
            p.set_dynamics(i, (round % 10 != 9).then_some(d));
            p.set_dynamic_source(i, i % 4 == 0);
        }
        // A regrouping Bell (15 dB/oct, Q 0.05, 3 dB above its regroup point, R −6) and a 30 Hz
        // Bell (R −30): the boundary-first bisection and the bounded catch-up run.
        for (i, band, range_db) in [
            (
                MAX_BANDS - 1,
                BandParams {
                    shape: Shape::Bell,
                    slope: Slope::DbPerOct(15.0),
                    freq_hz: 1_000.0,
                    gain_db: 19.38,
                    q: 0.05,
                    enabled: true,
                },
                -6.0,
            ),
            (
                MAX_BANDS - 2,
                BandParams {
                    shape: Shape::Bell,
                    slope: Slope::DbPerOct(12.0),
                    freq_hz: 30.0,
                    gain_db: 0.0,
                    q: 1.0,
                    enabled: true,
                },
                -30.0,
            ),
        ] {
            p.set_band(i, Some(band));
            let d = Dynamics {
                range_db,
                threshold_db: -40.0,
                free: Some((100.0, 8_000.0)),
                auto: false,
                attack_pct: 0.0,
                ..Dynamics::DEFAULT
            };
            p.set_dynamics(i, (round % 10 != 9).then_some(d));
        }
        p.set_dynamic_depth(0.5 + 0.05 * round as f64);
        l.copy_from_slice(&signal);
        r.copy_from_slice(&signal);
        if round % 2 == 0 {
            p.process(&mut [&mut l, &mut r]);
        } else {
            p.process_with_key(&mut [&mut l, &mut r], Some(&[&key, &key]));
        }
        for i in 0..MAX_BANDS {
            sum += p.dynamic_state(i).map_or(0.0, |s| s.move_db);
        }
        if round % 20 == 19 {
            p.reset();
            p.set_sample_rate(if round % 40 == 19 { 96_000.0 } else { 48_000.0 });
        }
    }
    ARMED.with(|a| a.set(false));
    assert_eq!(CALLS.with(Cell::get), 0, "allocator calls after new");
    assert!(sum.is_finite() && sum != 0.0, "the bands moved: {sum}");
    assert!(l.iter().chain(&r).all(|v| v.is_finite()));
}
