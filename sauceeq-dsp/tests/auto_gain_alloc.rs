//! Auto Gain on the audio thread: after `EqProcessor::new` nothing allocates (moved from the
//! law's tests, which went to the private tree; a test binary has one global allocator, and the
//! crate's own unit tests already count with theirs).

use sauceeq_dsp::band::{BandParams, MAX_BANDS, Shape, Slope};
use sauceeq_dsp::process::EqProcessor;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

fn b(shape: Shape, hz: f64, db: f64, q: f64, slope: f32) -> BandParams {
    BandParams {
        shape,
        slope: Slope::DbPerOct(slope),
        freq_hz: hz,
        gain_db: db,
        q,
        enabled: true,
    }
}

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

// After `new`, nothing allocates: `set_band`, the evaluation of 1 … 24 marked bands of every
// shape (8-section cascades included), `process`, `reset`, `set_sample_rate`.
#[test]
fn auto_gain_no_allocation_after_new() {
    let mut p = EqProcessor::new(48_000.0, 2);
    let (mut l, mut r) = (vec![0.0f32; 64], vec![0.0f32; 64]);
    ARMED.with(|a| a.set(true));
    let mut sum = 0.0;
    for round in 0..60usize {
        let n = 1 + round % MAX_BANDS;
        for i in 0..n {
            let shape = Shape::ALL[(i + round) % 10];
            let slope = if i % 3 == 0 {
                96.0
            } else {
                6.0 * (2 + i % 14) as f32
            };
            let hz = 30.0 * 1.3f64.powi(i as i32) * (1.0 + 0.01 * round as f64);
            let db = if i % 2 == 0 { 6.0 } else { -9.0 };
            p.set_band(i, Some(b(shape, hz, db, 0.5 + 0.1 * i as f64, slope)));
        }
        sum += p.auto_gain_target();
        sum += p.auto_gain_target();
        p.process(&mut [&mut l, &mut r]);
        if round % 20 == 19 {
            p.reset();
            p.set_sample_rate(if round % 40 == 19 { 96_000.0 } else { 48_000.0 });
        }
    }
    ARMED.with(|a| a.set(false));
    assert_eq!(CALLS.with(Cell::get), 0, "allocator calls after new");
    assert!(sum.is_finite());
}
