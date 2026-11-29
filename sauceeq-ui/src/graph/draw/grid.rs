//! Display background and grid lines.
//! Positions from [`Layout`], colours from `theme`.
//!
//! Every line is 1 px on a whole pixel column or row, without antialiasing: [`line_pixel`] picks
//! the pixel through `chrome::geometry::snap_line`, and the line is a 1 px strip filled between
//! whole pixel boundaries. Its colour is one of the three flat grid colours of the current
//! palette (item 2; no luma offsets, no edge fades):
//! - vertical: the decade colour for a decade line ([`VLine::weight`] over a minor line's),
//!   the minor colour otherwise;
//! - horizontal: the 0 dB colour at 0 dB, the decade colour every 6 dB, the minor colour
//!   otherwise; the lines below −range in the minor colour.
//!
//! iced's `Linear` keeps at most 8 stops ([`MAX_STOPS`]), so a strip or fill with more knots is
//! drawn as consecutive gradients sharing their end knots.
//!
//! The grid (every layout): the vertical lines run from
//! the plot's top to the window's bottom ([`Layout::v_line_rows`]), the horizontal ones and the
//! 0 dB line across the plot ([`Layout::h_line_columns`]), and where two lines cross the
//! horizontal one's colour shows (the horizontal lines are drawn over the vertical ones,
//! and the near tint leaves their rows alone). At a UI scale every strip lies on whole
//! device pixels, its width [`device_px`] of its logical width ([`device_strip`]): the
//! `_at` functions take the scale, the plain ones draw at 1.

use iced::widget::canvas::Frame;
use iced::widget::canvas::gradient::Linear;
use iced::{Color, Point, Rectangle, Size};

use crate::chrome::geometry::snap_line;
use crate::graph::layout::constants as k;
use crate::graph::layout::{HLine, Layout, PIXEL_CENTRE, VLine};
use crate::theme;

/// Stops iced's `canvas::gradient::Linear` keeps; it silently drops the rest.
pub const MAX_STOPS: usize = 8;

/// Window size of `layout` in px ([`Layout::window`]).
#[must_use]
pub fn window(layout: &Layout) -> (f64, f64) {
    let window = layout.window();
    (f64::from(window.width), f64::from(window.height))
}

/// Display background of pixel row `row` in a window `height` px tall (`theme::display_bg_at`
/// takes the row over the window height).
#[must_use]
pub fn bg_at_row(row: f64, height: f64) -> Color {
    theme::palette().display_bg_at((row / height) as f32)
}

/// Pixel column or row lit by a 1 px line at pixel index `v` (layout's convention: the line at
/// `v` lights pixel `v.round()`), through the shared `snap_line`.
#[must_use]
pub fn line_pixel(v: f64) -> f32 {
    snap_line((v + PIXEL_CENTRE) as f32) - PIXEL_CENTRE as f32
}

/// Colour of vertical line `line` at pixel row `row`: `GRID_DECADE` for a decade line (weight
/// over a minor line's), `GRID_MINOR` otherwise, the same at every
/// row.
#[must_use]
pub fn v_line_colour(_layout: &Layout, line: &VLine, _row: f64) -> Color {
    if line.weight > 1.0 {
        theme::palette().grid_decade
    } else {
        theme::palette().grid_minor
    }
}

/// Colour of horizontal line `line` at pixel column `x`: `GRID_ZERO_DB` at 0 dB, `GRID_DECADE`
/// every 6 dB, `GRID_MINOR` otherwise, the same at every column.
#[must_use]
pub fn h_line_colour(_layout: &Layout, line: &HLine, _x: f64) -> Color {
    if line.db == 0.0 {
        theme::palette().grid_zero_db
    } else if line.db % 6.0 == 0.0 {
        theme::palette().grid_decade
    } else {
        theme::palette().grid_minor
    }
}

/// Fills the window with the display gradient: every `theme::DISPLAY_BG_STOPS`
/// colour at its row, as two fills sharing the middle stop (9 stops > [`MAX_STOPS`]).
pub fn background(frame: &mut Frame, layout: &Layout) {
    let (width, height) = window(layout);
    let size = Size::new(width as f32, height as f32);
    background_in(frame, layout, Rectangle::new(Point::ORIGIN, size));
}

/// [`background`] over `area` only (whole-pixel edges): the same gradients, each filled over the
/// part of `area` its rows cover, so every pixel there is the one [`background`] gives it. The
/// hover readout's backing (`super::readout`) draws it over the label strip.
pub fn background_in(frame: &mut Frame, layout: &Layout, area: Rectangle) {
    let (_, height) = window(layout);
    let rows: Vec<f64> = theme::palette()
        .display_bg_stops
        .iter()
        .map(|&(f, _)| f64::from(f) * height)
        .collect();
    let colour = |row: f64| bg_at_row(row, height);
    let (area_top, area_bottom) = (f64::from(area.y), f64::from(area.y + area.height));
    let mut top = 0.0_f64;
    for chunk in chunks(&rows) {
        let last = chunk[chunk.len() - 1] >= rows[rows.len() - 1];
        let bottom = if last {
            height
        } else {
            chunk[chunk.len() - 1].ceil()
        };
        let (y0, y1) = (top.max(area_top), bottom.min(area_bottom));
        if y1 > y0 {
            let gradient = gradient(chunk, |t| Point::new(0.0, t), colour);
            let size = Size::new(area.width, (y1 - y0) as f32);
            frame.fill_rectangle(Point::new(area.x, y0 as f32), size, gradient);
        }
        top = bottom;
    }
}

/// The 0 dB line's width in whole rows, its own row and the ones above it (`--sw-grid-zero`, 2 px);
/// every other grid line is one row.
pub const ZERO_DB_ROWS: u8 = 2;

/// [`lines_at`] at UI scale 1.
pub fn lines(frame: &mut Frame, layout: &Layout) {
    lines_at(frame, layout, 1.0);
}

/// Draws the horizontal lines of the current range but the 0 dB line, the lines below it,
/// and the vertical lines: the backdrop's L3,
/// each strip on whole device pixels at UI scale `scale`. The horizontal
/// lines are drawn last, so a crossing shows the horizontal line's colour.
/// The 0 dB line is
/// [`zero_line_at`], drawn by the band canvas over the fills (L7).
pub fn lines_at(frame: &mut Frame, layout: &Layout, scale: f32) {
    let scale = usable(scale);
    let across = h_knots_of(layout);
    let horizontal = |frame: &mut Frame| {
        for line in layout.db_lines().filter(|l| l.db != 0.0) {
            let colour = h_line_colour(layout, &line, 0.0);
            let axis = Axis::Row(line_pixel(line.y), GRID_LINE_PX);
            strip(frame, axis, &across, scale, |_| colour);
        }
        // The analyzer's lines below the range, in the minor colour.
        let minor = theme::palette().grid_minor;
        for line in layout.below_range_lines() {
            let axis = Axis::Row(line_pixel(line.y), GRID_LINE_PX);
            strip(frame, axis, &across, scale, |_| minor);
        }
    };
    let along = v_knots_of(layout);
    let vertical = |frame: &mut Frame| {
        for line in layout.vertical_lines() {
            let axis = Axis::Column(line_pixel(line.x), GRID_LINE_PX);
            strip(frame, axis, &along, scale, |y| {
                v_line_colour(layout, &line, y)
            });
        }
    };
    vertical(frame);
    horizontal(frame);
}

/// [`zero_line_at`] at UI scale 1.
pub fn zero_line(frame: &mut Frame, layout: &Layout) {
    zero_line_at(frame, layout, 1.0);
}

/// Draws the 0 dB line, [`ZERO_DB_ROWS`] rows wide (its own row and the ones above it),
/// on whole device pixels at UI scale `scale`: L7 of the plot's layer order, over the band fills and
/// curves and under the summed curve.
pub fn zero_line_at(frame: &mut Frame, layout: &Layout, scale: f32) {
    zero_line_faded(frame, layout, scale, 1.0);
}

/// [`zero_line_at`] with the line's α × `k`: the global bypass's factor (1, or [`theme::DIM`]
/// while the plug-in is bypassed — per item; the 0 dB line is in L5 – L9).
pub fn zero_line_faded(frame: &mut Frame, layout: &Layout, scale: f32, k: f32) {
    let scale = usable(scale);
    let across = h_knots_of(layout);
    let rows = f32::from(ZERO_DB_ROWS);
    for line in layout.db_lines().filter(|l| l.db == 0.0) {
        let colour = h_line_colour(layout, &line, 0.0);
        let colour = Color {
            a: colour.a * k,
            ..colour
        };
        let top = line_pixel(line.y) - (rows - 1.0);
        strip(frame, Axis::Row(top, rows), &across, scale, |_| colour);
    }
}

/// How far the near tint reaches either side of the pointer's column, px (the reach,
/// fixed): a minor line `d` px away is tinted while `d` < this.
pub const NEAR_REACH_PX: f32 = 100.0;
// The reach is fixed by function: 100 px.
const _: () = assert!(NEAR_REACH_PX == 100.0);

/// The near tint's opacity on a minor vertical line `d` px from the pointer's column (a
/// linear law): 1 − |d| / [`NEAR_REACH_PX`] inside the reach, `None` at or past it.
#[must_use]
pub fn near_alpha(d: f32) -> Option<f32> {
    let d = d.abs();
    (d < NEAR_REACH_PX).then(|| 1.0 - d / NEAR_REACH_PX)
}

/// The pixel column the pointer at window x `x` is over (the near tint's cache key).
#[must_use]
pub fn pointer_column(x: f32) -> f32 {
    x.floor()
}

/// [`near_tint_at`] at UI scale 1.
pub fn near_tint(frame: &mut Frame, layout: &Layout, pointer: f32) {
    near_tint_at(frame, layout, pointer, 1.0);
}

/// The grid near the pointer: every **minor** vertical line whose column lies within
/// [`NEAR_REACH_PX`] of the pointer's column `pointer` (a [`pointer_column`]) is redrawn over
/// itself — the same pixels [`lines_at`] gives it at UI scale `scale` — in the palette's
/// `grid_near` at [`near_alpha`] of its distance `d` (its column minus `pointer`, whole px);
/// decade, gain and 0 dB lines are left as drawn. Part of L3a: a horizontal line
/// crossing it keeps its own colour (the tint leaves out the rows of the lines [`lines_at`] draws
/// across).
pub fn near_tint_at(frame: &mut Frame, layout: &Layout, pointer: f32, scale: f32) {
    let scale = usable(scale);
    let (first, last) = layout.v_line_rows();
    let (top, bottom) = device_span(first as f32, last as f32 + 1.0, scale);
    // The horizontal lines' device rows, top to bottom (the crossings).
    let rows = layout
        .db_lines()
        .filter(|l| l.db != 0.0)
        .chain(layout.below_range_lines());
    let mut across: Vec<(f32, f32)> = rows
        .map(|l| {
            let (y, n) = device_strip(line_pixel(l.y), GRID_LINE_PX, scale);
            (y, y + n)
        })
        .collect();
    across.sort_by(|a, b| a.0.total_cmp(&b.0));
    let near = theme::palette().grid_near;
    for line in layout.vertical_lines().filter(|l| l.weight <= 1.0) {
        let column = line_pixel(line.x);
        let Some(alpha) = near_alpha(column - pointer) else {
            continue;
        };
        let (x, width) = device_strip(column, GRID_LINE_PX, scale);
        let colour = Color {
            a: near.a * alpha,
            ..near
        };
        // The column's runs between the crossings, from the top down.
        let mut from = top;
        for &(y0, y1) in across.iter().chain(std::iter::once(&(bottom, bottom))) {
            let to = y0.min(bottom);
            if to > from {
                frame.fill_rectangle(Point::new(x, from), Size::new(width, to - from), colour);
            }
            from = from.max(y1);
        }
    }
}

/// Every grid line but the 0 dB line is this wide in logical px (`--sw-grid`).
const GRID_LINE_PX: f32 = theme::GRID_PX;

/// The rule a line's width follows at UI scale `scale`: `width` logical px is
/// round-half-up(`width` × `scale`) whole device px (x.5 → x + 1).
#[must_use]
pub fn device_px(width: f32, scale: f32) -> f32 {
    (width * scale + 0.5).floor()
}

/// `scale` if it is a UI scale (finite, positive), else 1: a caller's default `0.0` (a
/// `Default`-built display) draws as scale 1, never as lines 0 device px wide.
fn usable(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

/// The logical edge whose device position is the whole device pixel boundary nearest to
/// `v` · `scale` (round half up, as [`device_px`]).
fn device_edge(v: f32, scale: f32) -> f32 {
    (v * scale + 0.5).floor() / scale
}

/// Where a line `width` logical px wide on logical pixel `p` (its first row or column)
/// lies at UI scale `scale`: from the device pixel boundary nearest to `p` · `scale`,
/// [`device_px`]`(width, scale)` whole device pixels wide — as logical (start, width). At scales
/// 1 and 2 it is `p` and `width` themselves.
#[must_use]
pub fn device_strip(p: f32, width: f32, scale: f32) -> (f32, f32) {
    (device_edge(p, scale), device_px(width, scale) / scale)
}

/// The logical span `from` … `to` with both ends moved to their nearest whole device pixel
/// boundary at UI scale `scale` (a line's length "on whole device pixels").
fn device_span(from: f32, to: f32, scale: f32) -> (f32, f32) {
    (device_edge(from, scale), device_edge(to, scale))
}

/// Which strip: a run of pixel rows (horizontal line) or columns (vertical line) — its first
/// logical pixel and its width in logical px.
#[derive(Debug, Clone, Copy)]
enum Axis {
    Row(f32, f32),
    Column(f32, f32),
}

/// Consecutive runs of at most [`MAX_STOPS`] knots, each starting at the previous run's last.
pub fn chunks(knots: &[f64]) -> impl Iterator<Item = &[f64]> {
    (0..knots.len().saturating_sub(1))
        .step_by(MAX_STOPS - 1)
        .map(move |i| &knots[i..knots.len().min(i + MAX_STOPS)])
}

/// A linear gradient through `colour(t)` at every knot `t` (pixel index along the gradient),
/// from `at(first)` to `at(last)` in canvas coordinates (pixel centres).
fn gradient(knots: &[f64], at: impl Fn(f32) -> Point, colour: impl Fn(f64) -> Color) -> Linear {
    let (a, b) = (knots[0], knots[knots.len() - 1]);
    let canvas = |t: f64| at((t + PIXEL_CENTRE) as f32);
    knots
        .iter()
        .fold(Linear::new(canvas(a), canvas(b)), |g, &t| {
            g.add_stop(((t - a) / (b - a)) as f32, colour(t))
        })
}

/// Fills the strip `axis` from the first knot's pixel to the last knot's, with gradients through
/// `colour` at the knots (ascending pixel indices along the strip), every edge on a whole device
/// pixel at UI scale `scale` ([`device_strip`], [`device_span`]).
fn strip(frame: &mut Frame, axis: Axis, knots: &[f64], scale: f32, colour: impl Fn(f64) -> Color) {
    let (Some(&first), Some(&last)) = (knots.first(), knots.last()) else {
        return;
    };
    let (cross, thick) = match axis {
        Axis::Row(p, width) | Axis::Column(p, width) => device_strip(p, width, scale),
    };
    let at = move |t: f32| match axis {
        Axis::Row(..) => Point::new(t, cross + thick / 2.0),
        Axis::Column(..) => Point::new(cross + thick / 2.0, t),
    };
    let mut start = first.floor();
    for chunk in chunks(knots) {
        let b = chunk[chunk.len() - 1];
        let end = if b >= last {
            last.floor() + 1.0
        } else {
            b.ceil()
        };
        if end > start {
            let (s, e) = device_span(start as f32, end as f32, scale);
            let n = e - s;
            let (origin, size) = match axis {
                Axis::Row(..) => (Point::new(s, cross), Size::new(n, thick)),
                Axis::Column(..) => (Point::new(cross, s), Size::new(thick, n)),
            };
            frame.fill_rectangle(origin, size, gradient(chunk, at, &colour));
            start = end;
        }
    }
}

/// Sorted, de-duplicated `points` inside `lo..=hi`, plus both ends.
fn knots(points: impl Iterator<Item = f64>, lo: f64, hi: f64) -> Vec<f64> {
    let mut v: Vec<f64> = points
        .chain([lo, hi])
        .filter(|t| (lo..=hi).contains(t))
        .collect();
    v.sort_by(f64::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    v
}

/// Rows where a vertical line's colour may change slope (the fade's and the background's knots)
/// in a window `height` px tall, inside `lo ..= hi`.
fn v_knots_in(height: f64, lo: f64, hi: f64) -> Vec<f64> {
    let top = k::FADE_TOP.iter().map(|p| p.0);
    let bottom = k::FADE_BOTTOM.iter().map(|p| height - p.0);
    let bg = theme::palette()
        .display_bg_stops
        .iter()
        .map(|&(f, _)| f64::from(f) * height);
    knots(top.chain(bottom).chain(bg), lo, hi)
}

/// Columns where a horizontal line's colour may change slope (the fade's knots) in a window
/// `width` px wide, inside `lo ..= hi`.
fn h_knots_in(width: f64, lo: f64, hi: f64) -> Vec<f64> {
    let left = k::FADE_LEFT.iter().map(|p| p.0);
    let right = k::FADE_RIGHT.iter().map(|p| width - p.0);
    knots(left.chain(right), lo, hi)
}

/// A vertical line's knots on `layout`, over its rows ([`Layout::v_line_rows`]).
fn v_knots_of(layout: &Layout) -> Vec<f64> {
    let (_, height) = window(layout);
    let (lo, hi) = layout.v_line_rows();
    v_knots_in(height, lo, hi)
}

/// A horizontal line's knots on `layout`, over its columns ([`Layout::h_line_columns`]).
fn h_knots_of(layout: &Layout) -> Vec<f64> {
    let (width, _) = window(layout);
    let (lo, hi) = layout.h_line_columns();
    h_knots_in(width, lo, hi)
}

/// The reference layout's vertical-line knots, over the rows `fy` leaves visible (what
/// [`v_knots_of`] gives on it).
#[cfg(test)]
fn v_knots(height: f64) -> Vec<f64> {
    v_knots_in(height, k::FADE_TOP[0].0, height - k::FADE_BOTTOM[0].0)
}

/// The reference layout's horizontal-line knots, over the columns `fx` leaves visible (what
/// [`h_knots_of`] gives on it).
#[cfg(test)]
fn h_knots(width: f64) -> Vec<f64> {
    h_knots_in(width, k::FADE_LEFT[0].0, width - k::FADE_RIGHT[0].0)
}

#[cfg(test)]
mod tests;

// The clause tests render scenes (`scenes::render`, the `render` feature).
#[cfg(all(test, feature = "render"))]
mod ds_tests;
