//! FROZEN COPY, test only: the filter design path as it was at commit 24c0fbd,
//! the old code path the design pins compare the live code with (`tests`;
//! `process::bit_exact`'s frozen processor designs through the live `filter::design`, not
//! through this copy). Three blocks, each verbatim from 24c0fbd:
//! - below the `// ---- frozen` line: `sauceeq-dsp/src/filter/mod.rs` lines 156-186
//!   (`design`, `digitise`), no edits;
//! - `digital.rs`, `prototype.rs`: see their headers (one `use` line each).
//!
//! The live items it uses (`Biquad`, `Design`, `Sections` with its private `push`,
//! `Unsupported`, `MAX_SECTIONS`, `crate::band`) are code left byte-identical.
//! Pinned by `tests`: never deleted or re-frozen — a task that changes
//! designs on purpose names its (shape, slope) pairs in `tests::EXCLUDED` instead.
#![deny(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

mod digital;
pub mod prototype;
mod tests;
mod timing;

use crate::band::{BandParams, Shape};
use crate::filter::{Biquad, Design, Sections, Unsupported};
use prototype::Analog;

// ---- frozen: sauceeq-dsp/src/filter/mod.rs:156-186 @ 24c0fbd ----
/// The band's digital cascade under `design` at sample rate `fs`. Ignores
/// `enabled` (the response layer applies it).
pub fn design(band: &BandParams, design: Design, fs: f64) -> Result<Sections, Unsupported> {
    // A Bell cut is the exact inverse of the boost:
    // curve-bell-1k-minus12-q1 = −(curve-bell-1k-plus12-q1) at all 161 points
    // (0.000 dB). Build the boost and invert it, so the digital design keeps
    // that symmetry. The same holds for
    // curve-tilt-1k-minus6-q1 = −(curve-tilt-1k-plus6-q1) (0.000 dB at all
    // 161 points); Even Tilt follows the Tilt Shelf (UNVERIFIED, no negative
    // render). Shelves: UNVERIFIED (curve-*-minus6-* not yet in scope).
    let invert = matches!(band.shape, Shape::Bell | Shape::TiltShelf | Shape::FlatTilt)
        && band.gain_db < 0.0;
    let mut built = *band;
    if invert {
        built.gain_db = -band.gain_db;
    }
    let proto = prototype::sections(&built)?;
    let mut out = Sections::EMPTY;
    for a in proto.as_slice() {
        let s = digitise(a, design, band.freq_hz, fs);
        out.push(if invert { s.inverse() } else { s });
    }
    Ok(out)
}

fn digitise(a: &Analog, design: Design, f0: f64, fs: f64) -> Biquad {
    match design {
        Design::Bilinear => digital::bilinear(a, f0, fs),
        Design::Matched => digital::matched(a, f0, fs),
    }
}
