//! `EqProcessor` against the analytic response and the real-time rules
//! (the processor's response, glides and real-time cost).
//!
//! The CPU bench is `#[ignore]`d:
//! `cargo test -p sauceeq-dsp --release --test processor_response -- --ignored --nocapture`.

use Shape::{
    AllPass, BandPass, Bell, FlatTilt, HighCut, HighShelf, LowCut, LowShelf, Notch, TiltShelf,
};
use realfft::RealFftPlanner;
use sauceeq_dsp::band::{BandParams, MAX_BANDS, Shape, Slope};
use sauceeq_dsp::filter::{self, Design, MAX_SECTIONS, Sections};
use sauceeq_dsp::process::EqProcessor;
use sauceeq_dsp::response::composite_db;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::f64::consts::TAU;

const fn b(shape: Shape, hz: f64, db: f64, q: f64, slope: f32) -> BandParams {
    BandParams {
        shape,
        slope: Slope::DbPerOct(slope),
        freq_hz: hz,
        gain_db: db,
        q,
        enabled: true,
    }
}

/// SET5 as in `tests/reference_curves.rs`.
const SET5: &[BandParams] = &[
    b(LowCut, 40.0, 0.0, 1.0, 24.0),
    b(Bell, 120.0, 3.0, 1.0, 12.0),
    b(Bell, 800.0, -4.0, 2.5, 12.0),
    b(Bell, 3000.0, 2.0, 1.0, 12.0),
    b(HighShelf, 10_000.0, 2.0, 1.0, 12.0),
];

fn processor(fs: f64, bands: &[BandParams]) -> EqProcessor {
    let mut p = EqProcessor::new(fs, 1);
    for (i, band) in bands.iter().enumerate() {
        p.set_band(i, Some(*band));
    }
    p.reset();
    p
}

// Drawn =
// heard: the impulse response's FFT equals response::composite_db within
// 0.05 dB at every bin 10 Hz…0.45·fs where the reference is ≥ −80 dB; below
// that the f32 output floor (≤ −74 dB) is all that is asserted. Bell slopes
// 18 / 24 / 30 / 96 (boost and cut) and an odd-order resonant Low Cut
// (Bell 24 and 96 at 44.1 / 96 kHz included). The gain shapes between the steps: Bell 15 and
// 39, a Low Shelf at 40.5, a Tilt Shelf at 9, an All Pass at 21 dB/oct.
#[test]
fn drawn_equals_heard() {
    const N: usize = 1 << 16;
    let cases: [(&str, &[BandParams]); 25] = [
        ("bell +12 s24 5k", &[b(Bell, 5000.0, 12.0, 1.0, 24.0)]),
        ("bell -12 s24 300", &[b(Bell, 300.0, -12.0, 2.0, 24.0)]),
        ("bell +12 s96 3k", &[b(Bell, 3000.0, 12.0, 1.0, 96.0)]),
        ("bell -12 s96 1k q4", &[b(Bell, 1000.0, -12.0, 4.0, 96.0)]),
        ("bell +12 s30", &[b(Bell, 1000.0, 12.0, 1.0, 30.0)]),
        ("bell -6 s18 2k", &[b(Bell, 2000.0, -6.0, 1.0, 18.0)]),
        ("lc 8k q2 s18", &[b(LowCut, 8000.0, 0.0, 2.0, 18.0)]),
        ("SET5", SET5),
        ("notch 3k q1 s24", &[b(Notch, 3000.0, 0.0, 1.0, 24.0)]),
        ("bp 1k q4", &[b(BandPass, 1000.0, 0.0, 4.0, 12.0)]),
        ("tilt +6", &[b(TiltShelf, 1000.0, 6.0, 1.0, 12.0)]),
        ("tilt -6 s24", &[b(TiltShelf, 300.0, -6.0, 1.0, 24.0)]),
        ("even tilt +6", &[b(FlatTilt, 1000.0, 6.0, 1.0, 12.0)]),
        ("even tilt -12", &[b(FlatTilt, 200.0, -12.0, 1.0, 12.0)]),
        ("all pass q4", &[b(AllPass, 1000.0, 0.0, 4.0, 12.0)]),
        ("bell +12 q4", &[b(Bell, 1000.0, 12.0, 4.0, 12.0)]),
        ("bell -12 q4", &[b(Bell, 1000.0, -12.0, 4.0, 12.0)]),
        ("ls 200 +6 s24", &[b(LowShelf, 200.0, 6.0, 1.0, 24.0)]),
        ("hc 8k s24", &[b(HighCut, 8000.0, 0.0, 1.0, 24.0)]),
        ("lc 80 s96", &[b(LowCut, 80.0, 0.0, 1.0, 96.0)]),
        ("bell +12 s15 1k", &[b(Bell, 1000.0, 12.0, 1.0, 15.0)]),
        ("bell -30 s39 2k q0.3", &[b(Bell, 2000.0, -30.0, 0.3, 39.0)]),
        ("ls 200 -6 s40.5", &[b(LowShelf, 200.0, -6.0, 2.0, 40.5)]),
        ("tilt +6 s9", &[b(TiltShelf, 1000.0, 6.0, 1.0, 9.0)]),
        ("all pass q1 s21", &[b(AllPass, 1000.0, 0.0, 1.0, 21.0)]),
    ];
    let fft = RealFftPlanner::<f64>::new().plan_fft_forward(N);
    for fs in [44_100.0, 96_000.0] {
        for (name, bands) in cases {
            let mut p = processor(fs, bands);
            let mut x = vec![0.0f32; N];
            x[0] = 1.0;
            // Odd blocks exercise the 16-sample chunking across calls.
            for block in x.chunks_mut(509) {
                p.process(&mut [block]);
            }
            let mut input: Vec<f64> = x.iter().map(|&v| f64::from(v)).collect();
            let mut spectrum = fft.make_output_vec();
            fft.process(&mut input, &mut spectrum).unwrap();
            let (mut worst, mut checked) = (0.0f64, 0);
            for (k, bin) in spectrum.iter().enumerate() {
                let f = k as f64 * fs / N as f64;
                if !(10.0..=0.45 * fs).contains(&f) {
                    continue;
                }
                let heard = 20.0 * bin.norm().log10();
                let drawn = composite_db(bands, Design::Matched, fs, f);
                if drawn >= -80.0 {
                    worst = worst.max((heard - drawn).abs());
                    checked += 1;
                } else {
                    assert!(heard <= -74.0, "{name} @ {fs}: {f} Hz {heard} dB");
                }
            }
            println!("{name} @ {fs}: max |Δ| {worst:.2e} dB over {checked} bins");
            assert!(checked > 10_000, "{name} @ {fs}: {checked}");
            assert!(worst <= 0.05, "{name} @ {fs}: {worst} dB");
        }
    }
}

/// Counts allocator calls on the arming thread only (libtest runs the other
/// tests in parallel). Const-initialised TLS: no allocation, no `Drop`.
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

// ARCHITECTURE §4: no allocation in set_band + process, with 24 bands moving
// every block, a shape switch every 10th block through all ten shapes
// Bell boosts at 30 and 96 dB/oct (the half-order and 8-section
// designs), Notch and Band Pass at 18 and 30 dB/oct (the half orders),
// Band Pass 6 (the ladder's six sections, whose later steps
// take `digital::poles`' closed form), cuts and Notch / Band Pass between the steps
// (31.5 and 42 dB/oct), the gain shapes between the steps (Bell 15, shelves, Tilt Shelf and
// All Pass at 40.5 dB/oct) and a Bell below its 12 dB/oct (9: `set_band` clamps it to 12).
#[test]
fn set_band_and_process_do_not_allocate() {
    const SHAPES: [Shape; 10] = Shape::ALL;
    let mut p = EqProcessor::new(48_000.0, 2);
    let (mut l, mut r) = (vec![0.0f32; 64], vec![0.0f32; 64]);
    ARMED.with(|a| a.set(true));
    for block in 0..100usize {
        for i in 0..MAX_BANDS {
            let shape = if i == MAX_BANDS - 1 {
                Bell
            } else {
                SHAPES[(i + block / 10) % SHAPES.len()]
            };
            let slope = match shape {
                _ if i == MAX_BANDS - 1 => 9.0,
                Bell if i % 4 == 1 => 15.0,
                LowShelf | HighShelf | TiltShelf | AllPass if i % 2 == 1 => 40.5,
                Bell if i % 2 == 0 => 30.0,
                Bell => 96.0,
                LowCut | HighCut if i % 2 == 0 => 31.5,
                Notch | BandPass if i % 4 == 3 => 42.0,
                Notch | BandPass if i % 4 == 0 => 30.0,
                Notch | BandPass if i % 4 == 1 => 18.0,
                BandPass if i % 4 == 2 => 6.0,
                _ => 48.0,
            };
            let hz = 40.0 * (i + 1) as f64 * (1.0 + 0.01 * block as f64);
            p.set_band(i, Some(b(shape, hz, 6.0, 2.0, slope)));
        }
        for (n, (a, c)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
            *a = (0.1 * (block * 64 + n) as f32).sin();
            *c = -*a;
        }
        p.process(&mut [&mut l, &mut r]);
    }
    ARMED.with(|a| a.set(false));
    assert_eq!(
        CALLS.with(Cell::get),
        0,
        "allocator calls on the audio path"
    );
    // 24 designed bands (the 9 dB/oct Bell clamped to 12): real cascades were exercised.
    for i in 0..MAX_BANDS {
        assert_eq!(p.band_status(i), None, "band {i}");
    }
    assert!(l.iter().chain(&r).all(|v| v.is_finite()));
}

fn run(s: &Sections, z: &mut [[f64; 2]; MAX_SECTIONS], x: f64) -> f64 {
    s.as_slice().iter().zip(z.iter_mut()).fold(x, |x, (c, z)| {
        let y = c.b0 * x + z[0];
        z[0] = c.b1 * x - c.a1 * y + z[1];
        z[1] = c.b2 * x - c.a2 * y;
        y
    })
}

const CLICK_FS: f64 = 48_000.0;
/// 100.25 periods of 1 kHz: a sine peak, 12 samples into a 64-sample block
/// and into a 16-sample chunk.
const CHANGE: usize = 4812;
/// 20 ms after the change.
const WINDOW: usize = 960;

fn sine() -> Vec<f32> {
    (0..CHANGE + WINDOW)
        .map(|n| (0.5 * (TAU * 1000.0 * n as f64 / CLICK_FS).sin()) as f32)
        .collect()
}

fn design(band: &BandParams) -> Sections {
    filter::design(band, Design::Matched, CLICK_FS).unwrap()
}

/// Peak in dBFS after LowCut 5 kHz 48 dB/oct over the 20 ms after the change.
fn click_dbfs(y: &[f32]) -> f64 {
    let hp = design(&b(LowCut, 5000.0, 0.0, 1.0, 48.0));
    let mut z = [[0.0; 2]; MAX_SECTIONS];
    let peak = y.iter().enumerate().fold(0.0f64, |peak, (n, &v)| {
        let o = run(&hp, &mut z, f64::from(v));
        if n >= CHANGE { peak.max(o.abs()) } else { peak }
    });
    20.0 * peak.log10()
}

fn through_processor(from: BandParams, to: BandParams) -> Vec<f32> {
    let mut p = processor(CLICK_FS, &[from]);
    let mut x = sine();
    let (before, after) = x.split_at_mut(CHANGE);
    for block in before.chunks_mut(64) {
        p.process(&mut [block]);
    }
    p.set_band(0, Some(to));
    for block in after.chunks_mut(64) {
        p.process(&mut [block]);
    }
    x
}

/// The unsmoothed reference: coefficients switched at the change sample,
/// state kept (both cases are one section).
fn hard_switched(from: BandParams, to: BandParams) -> Vec<f32> {
    let (s0, s1) = (design(&from), design(&to));
    let mut z = [[0.0; 2]; MAX_SECTIONS];
    sine()
        .iter()
        .enumerate()
        .map(|(n, &v)| run(if n < CHANGE { &s0 } else { &s1 }, &mut z, f64::from(v)) as f32)
        .collect()
}

// Click-free changes: smoothed gain step and topology crossfade
// are ≤ −55 dBFS and ≥ 24 dB below a hard switch, which is itself ≥ −45 dBFS.
// Reviewer's probe: smoothed −65.3 / crossfade −61.7, references −28.9 / −29.6.
#[test]
fn smoothing_and_crossfade_do_not_click() {
    let bell0 = b(Bell, 1000.0, 0.0, 1.0, 12.0);
    let bell12 = b(Bell, 1000.0, 12.0, 1.0, 12.0);
    let ls12 = b(LowShelf, 1000.0, 12.0, 1.0, 12.0);
    for (name, from, to) in [("gain 0→+12", bell0, bell12), ("bell→ls", bell12, ls12)] {
        let reference = click_dbfs(&hard_switched(from, to));
        let ours = click_dbfs(&through_processor(from, to));
        println!("{name}: processor {ours:.1} dBFS, hard switch {reference:.1} dBFS");
        assert!(reference >= -45.0, "{name}: reference {reference}");
        assert!(ours <= -55.0, "{name}: {ours}");
        assert!(reference - ours >= 24.0, "{name}: {ours} vs {reference}");
    }
}

// No band the processor takes is unsupported any more (every shape designs between the 6 dB/oct
// steps): `set_band` clamps the slope into the shape's range, so a Bell below 12 dB/oct runs the
// 12 and a High Shelf Brickwall the 96, both designed and heard. A disabled one passes audio
// through bit-exactly. (The unsupported pass-through is defensive now; `filter::design` still
// refuses a Bell below 12 dB/oct, `response::tests::unsupported_band_adds_zero_db_to_the_composite`.)
#[test]
fn clamped_bands_are_heard_and_a_disabled_one_passes_through() {
    let input: Vec<f32> = (0..1000).map(|n| (n as f32 * 0.37).sin() * 0.8).collect();
    let run = |enabled: bool| {
        let mut p = EqProcessor::new(48_000.0, 2);
        let shelf = BandParams {
            slope: Slope::Brickwall,
            ..b(HighShelf, 1000.0, 6.0, 1.0, 12.0)
        };
        let bell = b(Bell, 1000.0, 6.0, 1.0, 10.5);
        p.set_band(3, Some(BandParams { enabled, ..shelf }));
        p.set_band(4, Some(BandParams { enabled, ..bell }));
        assert_eq!((p.band_status(3), p.band_status(4)), (None, None));
        let (mut l, mut r) = (input.clone(), input.clone());
        for (a, c) in l.chunks_mut(37).zip(r.chunks_mut(37)) {
            p.process(&mut [a, c]);
        }
        (l, r)
    };
    let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    let (l, r) = run(true);
    assert_ne!(bits(&l), bits(&input), "clamped bands are heard");
    assert_ne!(bits(&r), bits(&input));
    let (l, r) = run(false);
    assert_eq!(bits(&l), bits(&input));
    assert_eq!(bits(&r), bits(&input));
}

// Real-time basis: ns per stereo frame and per channel sample, 24 bands ×
// 8 sections × 2 channels at 96 kHz: static, all smoothing, all crossfading.
#[test]
#[ignore = "bench: run with --release -- --ignored --nocapture"]
fn bench_24_bands_8_sections_stereo_96k() {
    const FS: f64 = 96_000.0;
    const FRAMES: usize = 96_000 * 4;
    let band = |i: usize, toggle: bool, shape_flip: bool| {
        let lc = i.is_multiple_of(2) != shape_flip;
        let hz = if lc {
            20.0 + i as f64
        } else {
            18_000.0 - 100.0 * i as f64
        };
        let hz = if toggle { hz * 1.5 } else { hz };
        b(if lc { LowCut } else { HighCut }, hz, 0.0, 1.0, 96.0)
    };
    for state in ["static", "smoothing", "crossfading"] {
        let mut p = EqProcessor::new(FS, 2);
        for i in 0..MAX_BANDS {
            p.set_band(i, Some(band(i, false, false)));
        }
        p.reset();
        let (mut l, mut r) = (vec![0.0f32; 64], vec![0.0f32; 64]);
        let start = std::time::Instant::now();
        for block in 0..FRAMES / 64 {
            let flip = block % 2 == 1;
            for i in 0..MAX_BANDS {
                match state {
                    "smoothing" => p.set_band(i, Some(band(i, flip, false))),
                    "crossfading" => p.set_band(i, Some(band(i, false, flip))),
                    _ => {}
                }
            }
            for (n, (a, c)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
                *a = ((block * 64 + n) as f32 * 0.01).sin() * 0.5;
                *c = *a;
            }
            p.process(&mut [&mut l, &mut r]);
            std::hint::black_box(&l);
        }
        let ns = start.elapsed().as_nanos() as f64 / FRAMES as f64;
        let budget = 100.0 * ns / (1e9 / FS);
        println!(
            "{state}: {ns:.0} ns per stereo frame, {:.0} ns per channel sample, {budget:.1} % of real time",
            ns / 2.0
        );
    }
}
