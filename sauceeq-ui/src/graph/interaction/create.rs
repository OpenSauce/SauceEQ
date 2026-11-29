//! Which band a creating press makes: the creation zone tables (values in
//! [`constants`](super::constants)). Inside the range the zones are frequency edges of the
//! frequency the pointer stands for (`Layout::freq_of_pointer`), so they hold
//! in a zoomed view (measured); below the range the rows keep their px offset from
//! the −range line and the Low Cut / High Cut column its reference pointer column (other window
//! sizes INFERRED, as `graph/layout`'s window-size rule). INFERRED for a zoomed view as well: the
//! column is kept as a frequency (`ref_x`), like the zones inside the range — the
//! below-range split in a zoomed view is not measured.

use sauceeq_dsp::band::{BandParams, Shape, Slope};

use super::constants as k;
use crate::graph::geometry::Point;
use crate::graph::layout::{Layout, constants as lk};

/// Reference-window pointer column of frequency `f` (the inverse of `Layout::freq_of_pointer`
/// in the full view at 1187 px), where the bottom Low Cut / High Cut column was measured.
fn ref_x(f: f64) -> f64 {
    lk::POINTER_X_1KHZ_REF + (f.log10() - 3.0) * lk::POINTER_PX_PER_DECADE_REF
}

/// Whether reference coordinate `v` is at or before the whole-px edge `max`.
fn upto(v: f64, max: f64) -> bool {
    v < max + 0.5
}

/// The shape of `zones` at frequency `f`: a frequency below an edge is the lower zone.
fn zone(f: f64, zones: &k::Zones) -> Shape {
    let found = zones.below.iter().find(|&&(edge, _)| f < edge);
    found.map_or(zones.last, |&(_, shape)| shape)
}

/// A new band: `shape` at `freq_hz`, `gain_db`, Q `q`, 12 dB/oct, brought into the
/// parameters' ranges (a gain below −30 dB is stored as −30, as measured).
fn band_q(shape: Shape, freq_hz: f64, gain_db: f64, q: f64) -> BandParams {
    BandParams {
        shape,
        slope: Slope::DbPerOct(k::NEW_BAND_SLOPE),
        freq_hz,
        gain_db,
        q,
        enabled: true,
    }
    .clamp()
}

/// [`band_q`] at Q 1.
fn band(shape: Shape, freq_hz: f64, gain_db: f64) -> BandParams {
    band_q(shape, freq_hz, gain_db, k::NEW_BAND_Q)
}

/// A cut created below the range at the pointer (`f`, `d`), `d` below −range (so below 0 dB):
/// its response passes through the pointer and its gain field holds `d`.
// The 12 dB/oct Q 1 cut is a Butterworth, |H|² = g = u/(1+u) with u = (f/fc)^±4,
// so fc = f·r (Low Cut) or f/r (High Cut), r = ((1 − g)/g)^¼, g = 10^(d/10).
// VERIFIED for the Low Cut (the Notch scan: 53 Low Cut readbacks
// at ranges 3, 12 and 30 pass through the click within 1.2e-5 dB, at range 30 with the
// **unclamped** level; the gain field holds the pointer level, clamped to −30 dB). INFERRED for
// the High Cut (only the Low Cut side was measured) → harness.
fn cut(shape: Shape, f: f64, d: f64) -> BandParams {
    let g = 10f64.powf(d / 10.0);
    let r = ((1.0 - g) / g).powf(0.25);
    let fc = if shape == Shape::LowCut { f * r } else { f / r };
    band(shape, fc, d)
}

/// The band a click on the background at `p` creates (at its release point).
#[must_use]
pub fn on_background(layout: &Layout, p: Point) -> BandParams {
    let (f, d) = (layout.freq_of_pointer(p.x), layout.db_of_y(p.y));
    let floor = layout.db_lines().last().map_or(k::RANGE_FLOOR_Y, |l| l.y);
    let y = k::RANGE_FLOOR_Y + (p.y - floor);
    if !upto(y, k::RANGE_FLOOR_Y) {
        if !upto(y, k::NOTCH_MIN_Y - 1.0) {
            return band_q(Shape::Notch, f, 0.0, k::NEW_NOTCH_Q);
        }
        let low = upto(ref_x(f), k::BOTTOM_LOW_CUT_MAX_X);
        return cut(if low { Shape::LowCut } else { Shape::HighCut }, f, d);
    }
    match zone(f, &k::BACKGROUND_ZONES) {
        Shape::LowShelf => band(Shape::LowShelf, f * k::LOW_SHELF_FREQ_RATIO, d),
        Shape::HighShelf => band(Shape::HighShelf, f * k::HIGH_SHELF_FREQ_RATIO, d),
        shape => band(shape, f, d),
    }
}

/// The curve zone's band at column `x`: its shape at the pointer's frequency, 0 dB, Q 1 (measured,
/// 110 readbacks on the flat curve). A curve drag creates it ([`on_curve_drag`]); a
/// double-click creates it at its level ([`on_curve_double`]).
#[must_use]
pub fn on_curve(layout: &Layout, x: f64) -> BandParams {
    let f = layout.freq_of_pointer(x);
    band(zone(f, &k::CURVE_ZONES), f, 0.0)
}

/// The band a double-click on the overall curve at `p` creates: [`on_curve`]'s zone band at
/// `p.x` (shape, frequency, Q 1 as before) at the pointer's level, except within
/// [`k::CURVE_DBL_ZERO_SNAP_PX`] of the 0 dB line, where at 0 dB.
// VERIFIED values (range 12, 0 dB at
// y 276, 18.5 px/dB): with B1 Bell 1 kHz +6 dB Q 1 a double-click at
// (700, y) for y 173 … 185 creates at (276 − y) / 18.5 (+5.567566 … +4.918919 dB; the curve is at
// y 178.6 there); with no bands at (600, y) for y 272 … 280, 0.000000 dB
// each (a click at (1001, 277) → 0 dB agrees).
// INFERRED: why 0 dB on the flat curve — "the pointer is within 4 px of the 0 dB line" (built) or
// "the overall curve is flat" (both fit every measured value); untraced. Also INFERRED: the 4 px
// at other ranges and sizes (px, not dB), and the
// level written into a gainless zone band (a cut's gain field), as below the range.
#[must_use]
pub fn on_curve_double(layout: &Layout, p: Point) -> BandParams {
    let made = on_curve(layout, p.x);
    if (p.y - layout.y_of_db(0.0)).abs() <= k::CURVE_DBL_ZERO_SNAP_PX {
        return made;
    }
    band(made.shape, made.freq_hz, layout.db_of_y(p.y))
}

/// The band a press on the overall curve creates when it passes the drag threshold with the
/// pointer at column `x` (the creation event's), `bands` the frequencies of every band
/// in use: [`on_curve`]'s zone band at `x`'s frequency and 0 dB (the drag then moves it by the
/// travel from the press, `drag::start_created`). A Bell made with at least one band in use has
/// Q = 146.354 / |x − X| clamped to 1 … 5, X = round(x_band + 0.2), x_band the pointer-map column
/// of the nearest band's frequency ([`k::CURVE_DRAG_Q_PX`]); with none, Q 1.
// VERIFIED (curve drags): the
// nine columns 500 … 830 around a Bell at 1 kHz (+6 / −6 / +12 dB, Q 0.5 / 1 / 4), the two
// fractional band columns, and two bands (the nearer counts); measured on vertical drags, so
// the press and the creation columns were equal. Shelf zones Q 1, cut zones their drag law.
// INFERRED: x is the creation event's column, not the press's (equal
// in every h7a trace); the zone too is the creation column's (measured only where the press and
// creation columns share a zone); every band in use counts as the nearest, also one at 0 dB,
// bypassed or of another shape (measured: Bells at ±6 / +12 dB and a Low Shelf's Bell zone);
// ranges other than 12 and fractional pointer columns unmeasured.
#[must_use]
pub fn on_curve_drag(layout: &Layout, x: f64, bands: impl IntoIterator<Item = f64>) -> BandParams {
    let made = on_curve(layout, x);
    match drag_q(layout, x, bands) {
        Some(q) if made.shape == Shape::Bell => band_q(Shape::Bell, made.freq_hz, 0.0, q),
        _ => made,
    }
}

/// [`on_curve_drag`]'s Q law at column `x`, `None` with no band.
fn drag_q(layout: &Layout, x: f64, bands: impl IntoIterator<Item = f64>) -> Option<f64> {
    let (f, px_per_decade) = (layout.freq_of_pointer(x), layout.pointer_px_per_decade());
    let column = |hz: f64| x + (hz / f).log10() * px_per_decade;
    let nearest = bands
        .into_iter()
        .map(column)
        .min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))?;
    let band_x = (nearest + k::CURVE_DRAG_BAND_COLUMN_OFFSET_PX).round();
    let q = k::CURVE_DRAG_Q_PX / (x - band_x).abs();
    Some(q.clamp(k::CURVE_DRAG_Q_MIN, k::CURVE_DRAG_Q_MAX))
}
