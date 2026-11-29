//! The output meter through `SauceApp::update`: the peaks taken on
//! the host wake and on the meter's own ticks, the frame loop while a bar or hold mark moves, the
//! press on the readout (no undo state, no host call, no generation bump)
//! and the stored `metering` flag (condition 8). On a mock backend without an analyzer: the meter
//! runs with the analyzer off.

#[cfg(feature = "render")]
use std::time::Instant;

/// The upper bound of the same wake if the shell also redraws the frame:
/// one full frame rendered headless with cold caches (`scenes::render`, tiny-skia), 20 times.
#[cfg(feature = "render")]
#[test]
#[ignore = "a measurement, printed: run it with --release --features render --ignored --nocapture"]
fn sub_floor_wake_frame_cost() {
    let scene = crate::scenes::output_meter_falling();
    let n = 20u32;
    let started = Instant::now();
    for _ in 0..n {
        std::hint::black_box(crate::scenes::render::render(&scene).expect("render"));
    }
    let frame_ms = started.elapsed().as_secs_f64() * 1e3 / f64::from(n);
    eprintln!(
        "full frame (cold caches): {frame_ms:.2} ms; at 64 Hz {:.0} ms/s",
        frame_ms * 64.0
    );
}
