//! The creation preview, clipped to
//! the plot: what `interaction::hover::look` says a click would create.
//!
//! - Off the summed curve (A-04, A-05): the response of the band a click would create,
//!   in **its** line tone — the lowest free band number's ([`free_band`]) — at the palette's
//!   `band_curve_alpha` (`--op-curve-idle`), [`CURVE_PX`] wide ([`line`]), along the whole
//!   curve, x 0 … W (the fade along the skirts was
//!   look), and while bands are selected dashed [`theme::PREVIEW_DASH`] along the path with round
//!   caps (the dash's period and direction are look) — stroked as a
//!   band curve is ([`stroke`]). With nothing selected a fill of that band's pop at
//!   `--op-fill-hover` lies under it ([`fill_colour`]), bounded as the band's own fill,
//!   flat along x 0 … W (the provisional mark stays on the fill until the
//!   user has seen it): drawn in the band canvas's L5c, under the band curves.
//! - On the summed curve: the ghost, an opaque rounded square
//!   ([`theme::GHOST_SIZE`], [`theme::GHOST_RADIUS`]) in the palette's `ink_2`, centred on the
//!   summed curve at the pointer's column, no edge, no number ([`Ghost`]).
//!
//! - During a creation drag (the drag mark): beside the band being drawn out
//!   the creation-shape mark — a block ([`theme::CMARK_SIZE`], [`theme::CMARK_RADIUS`]) in
//!   `--c-plot` and in it the glyph module's mark of the band's shape at 20 × 12 in `--c-ink-2`
//!   ([`DragMark`], [`drag_mark`]).
//! - Beside the ghost (the ghost's mark, L11d): the same block and mark for the shape a press at
//!   the ghost creates (`Look::Ghost`'s `shape`, the curve zone's at the pointer's column), at
//!   (+9, −25) from the ghost's centre as drawn, flipped to x − 37, below (+7) while a hover box
//!   shows and the ghost's row is below the box's middle row ([`ghost_mark`]).

use iced::widget::canvas::{Fill, Frame, Path, Style, fill::Rule};
use iced::{Color, Point, Rectangle, Size, Vector};
use sauceeq_dsp::band::{BandId, BandParams, Shape};

use super::Bands;
use super::curves::{CurveLook, EdgeFade, canvas, columns, faded, row, stroke_masked};
use super::fills::{SelectedFill, selected_fill};
use crate::chrome::geometry::snap_edge;
use crate::graph::geometry::{self, BandResponse};
use crate::graph::layout::{Layout, PIXEL_CENTRE};
use crate::theme;

/// What the preview layers draw (`interaction::hover::look` decides it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    /// The curve of `band`, the band a click at `pointer` creates; `dashed` when bands are
    /// selected, where a single click only deselects.
    Curve {
        band: BandParams,
        pointer: geometry::Point,
        dashed: bool,
    },
    /// The ghost node, centred on the overall curve at the pointer's column, and `shape`, the
    /// shape a press there creates (`interaction::create::on_curve`'s zone at that column).
    Ghost {
        centre: geometry::Point,
        shape: Shape,
    },
}

/// Preview curve stroke width, px (`--sw-band` 1.5).
// Box fit of the stroke's luma profile (`hover-preview-1k-plus6`, 32 flat
// columns at x 645–683): width 1.75 px (p10–p90 1.50–1.99). Rendered here (same fit, same
// columns): a 1 px stroke fits 1.10 px, 1.75 px fits 1.88; 1.5 px gives the reference's
// width × excess at a fitted ≈ 1.62 px.
pub const CURVE_PX: f32 = 1.5;
const _: () = assert!(CURVE_PX >= 1.5 && CURVE_PX <= 2.0);

/// Areas thinner than this (px) are not filled (as the band fills: a flat curve has none).
const MIN_EXTENT_PX: f32 = 0.01;

/// The ghost's rounded square about the origin, built once per canvas state
/// ([`crate::graph::plot_layers::MarkLayers`]) and translated to the ghost's place.
pub struct Ghost {
    square: Path,
}

impl Ghost {
    /// Builds the square: [`theme::GHOST_SIZE`] across, corners [`theme::GHOST_RADIUS`].
    #[must_use]
    pub fn new() -> Self {
        let half = theme::GHOST_SIZE / 2.0;
        let size = Size::new(theme::GHOST_SIZE, theme::GHOST_SIZE);
        let radius = theme::GHOST_RADIUS.into();
        Ghost {
            square: Path::rounded_rectangle(Point::new(-half, -half), size, radius),
        }
    }
}

impl Default for Ghost {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for Ghost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("preview::Ghost")
    }
}

/// The band a click would create (A-04): the lowest free band number's index; `None` with
/// every slot used (no preview shows then: `interaction::hover::at` holds none).
#[must_use]
pub fn free_band(bands: &Bands) -> Option<usize> {
    bands.slots.iter().position(|s| !s.used)
}

/// The preview curve's tone for band `index` at the pointer's column: the band's line tone at
/// the palette's `band_curve_alpha` (`--op-curve-idle`).
#[must_use]
pub fn line(index: usize) -> Color {
    let p = theme::palette();
    Color {
        a: p.band_curve_alpha,
        ..p.band_colour(index)
    }
}

/// The no-selection preview's fill for band `index` at the pointer's column: the band's pop at
/// the palette's `fill_hover` (`--op-fill-hover`, A-05).
#[must_use]
pub fn fill_colour(index: usize) -> Color {
    let p = theme::palette();
    Color {
        a: p.fill_hover,
        ..p.band_pop(index)
    }
}

/// The preview curve of `band` as it is stroked: its line over the whole plot ([`points`],
/// x 0 … W) and its look — band `index`'s tone ([`line`]), [`CURVE_PX`] wide, and, `dashed`
/// (bands selected), [`theme::PREVIEW_DASH`] along the path from the line's start (
/// `curves::CurveLook` gives a dashed look round caps; the plot's edges cut it square), sampled
/// at UI `scale`.
#[must_use]
pub fn stroke(
    layout: &Layout,
    band: &BandParams,
    (dashed, index): (bool, usize),
    scale: f64,
) -> (Vec<(f64, f64)>, CurveLook) {
    let look = CurveLook {
        colour: line(index),
        width: CURVE_PX,
        dash: dashed.then_some(theme::PREVIEW_DASH),
    };
    (points(layout, band, scale), look)
}

/// The preview's curve (`Look::Curve`, L6b) in the free band's tone, if `look` is one: its
/// [`stroke`] through the band curves' stroker (`curves::stroke_masked`: the meter tracks hide
/// it over their rows as they hide every curve), sampled at UI `scale`.
pub fn draw_curve(
    frame: &mut Frame,
    layout: &Layout,
    look: Option<Look>,
    bands: &Bands,
    scale: f64,
) {
    draw_curve_faded(frame, layout, (look, 1.0), bands, scale);
}

/// [`draw_curve`] with the curve's α × `k`, the global bypass's factor (1, or [`theme::DIM`] while
/// the plug-in is bypassed — per item: the band a click would make shown
/// as the bypassed plug-in would draw it).
pub fn draw_curve_faded(
    frame: &mut Frame,
    layout: &Layout,
    (look, k): (Option<Look>, f32),
    bands: &Bands,
    scale: f64,
) {
    let Some(Look::Curve { band, dashed, .. }) = look else {
        return;
    };
    let Some(index) = free_band(bands) else {
        return;
    };
    // Drawn as heard: the band a click would make under Depth (`Bands::drawn`).
    let (path, look) = stroke(layout, &bands.drawn(&band), (dashed, index), scale);
    let look = CurveLook {
        colour: faded(look.colour, f64::from(k)),
        ..look
    };
    frame.with_clip(layout.plot(), |f| {
        stroke_masked(f, &EdgeFade::new(layout), &path, look);
    });
}

/// The no-selection preview's fill (`Look::Curve` not dashed, L5c) in the free band's pop, if
/// `look` is one, sampled at UI `scale`.
pub fn draw_fill(
    frame: &mut Frame,
    layout: &Layout,
    look: Option<Look>,
    bands: &Bands,
    scale: f64,
) {
    draw_fill_faded(frame, layout, (look, 1.0), bands, scale);
}

/// [`draw_fill`] with the fill's α × `k` (the global bypass's factor, as
/// [`draw_curve_faded`]'s).
pub fn draw_fill_faded(
    frame: &mut Frame,
    layout: &Layout,
    (look, k): (Option<Look>, f32),
    bands: &Bands,
    scale: f64,
) {
    let Some(Look::Curve {
        band,
        dashed: false,
        ..
    }) = look
    else {
        return;
    };
    let Some(index) = free_band(bands) else {
        return;
    };
    frame.with_clip(layout.plot(), |f| {
        let band = bands.drawn(&band);
        fill(
            f,
            layout,
            &band,
            faded(fill_colour(index), f64::from(k)),
            scale,
        );
    });
}

/// The ghost (`Look::Ghost`, L11c), if `look` is one: `ghost`'s square in the palette's
/// `ink_2`, its centre on the pixel corner nearest the summed curve's point at the pointer's
/// column, so the square's edges lie on pixel edges.
pub fn draw_ghost(frame: &mut Frame, layout: &Layout, look: Option<Look>, ghost: &Ghost) {
    let Some(Look::Ghost { centre, .. }) = look else {
        return;
    };
    let c = ghost_centre(centre);
    frame.with_clip(layout.plot(), |f| {
        f.with_save(|f| {
            f.translate(Vector::new(c.x, c.y));
            f.fill(&ghost.square, theme::palette().ink_2);
        });
    });
}

/// The ghost's centre as drawn (window px) for its curve point `centre`: the pixel corner nearest
/// it, so the square's edges lie on pixel edges. Whole numbers: the ghost's own pixel, from which
/// its mark is placed.
#[must_use]
pub fn ghost_centre(centre: geometry::Point) -> Point {
    let snap = |v: f64| snap_edge((v + PIXEL_CENTRE) as f32);
    Point::new(snap(centre.x), snap(centre.y))
}

// ---- The creation-shape mark during a creation drag ----

/// The block's top-left from the node during a creation drag, px: (node x + 18, node y − 25).
pub const DRAG_MARK_AT: (f32, f32) = (18.0, -25.0);
/// The block's left edge from the node when flipped: node x − 46.
pub const DRAG_MARK_FLIPPED_DX: f32 = -46.0;
/// The block's top-left from the ghost's centre as drawn, px: (ghost x + 9, ghost y − 25) — 3 px
/// clear of the 12 × 12 ghost.
pub const GHOST_MARK_AT: (f32, f32) = (9.0, -25.0);
/// The block's left edge from the ghost when flipped: ghost x − 37.
pub const GHOST_MARK_FLIPPED_DX: f32 = -37.0;
/// The block's top from the node (or the ghost) when below it: y + 7.
pub const MARK_BELOW_DY: f32 = 7.0;
/// The block flips to the node's left when its right edge would pass W − this.
pub const MARK_FLIP_FROM_RIGHT: f32 = 92.0;
/// Above goes below when the block's top would pass this row (y 29).
pub const MARK_ABOVE_LIMIT_Y: f32 = 29.0;
/// Below goes above when the block's bottom would pass H − this (H − 4).
pub const MARK_BELOW_LIMIT_FROM_BOTTOM: f32 = 4.0;
const _: () = assert!(
    DRAG_MARK_AT.0 == 18.0
        && DRAG_MARK_AT.1 == -25.0
        && DRAG_MARK_FLIPPED_DX == -46.0
        && GHOST_MARK_AT.0 == 9.0
        && GHOST_MARK_AT.1 == -25.0
        && GHOST_MARK_FLIPPED_DX == -37.0
        && MARK_BELOW_DY == 7.0
        && MARK_FLIP_FROM_RIGHT == 92.0
        && MARK_ABOVE_LIMIT_Y == 29.0
        && MARK_BELOW_LIMIT_FROM_BOTTOM == 4.0
);

/// The creation-shape mark of a band being drawn out (or beside the ghost, [`ghost_mark`]), as
/// placed: its block and, centred in it,
/// the shape's mark (window px, top-left and size), and the shape's index in the shape order
/// (`glyphs::shape_mark`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragMark {
    /// The block, [`theme::CMARK_SIZE`].
    pub block: Rectangle,
    /// The shape's mark, the glyph module's box (20 × 12) centred in the block.
    pub mark: Rectangle,
    /// The shape's index (`Shape::index`).
    pub shape: u8,
}

/// The block's rectangle beside the node whose pixel is (`nx`, `ny`) in a `window`: at
/// (+18, −25); flipped to x − 46 when its right edge would pass
/// W − 92; below the node (top + 7) while a hover box shows above the node (`box_above`), or when
/// above would pass y 29; above again when below would pass H − 4; then kept inside the window
/// ([`crate::bar::hint::keep_inside`]).
#[must_use]
pub fn drag_mark_block(nx: f32, ny: f32, window: Size, box_above: bool) -> Rectangle {
    let offsets = (DRAG_MARK_AT, DRAG_MARK_FLIPPED_DX);
    mark_block((nx, ny), offsets, window, box_above)
}

/// The block's rectangle beside the ghost whose centre as drawn is (`gx`, `gy`) ([`ghost_centre`])
/// in a `window`: at (+9, −25); flipped to x − 37 when its right edge would pass W − 92; below
/// (top + 7) while a hover box shows and the ghost's row is below the box's middle row
/// (`below_box`), or when above would pass y 29; above again when below would pass H − 4; then
/// kept inside the window ([`crate::bar::hint::keep_inside`]).
#[must_use]
pub fn ghost_mark_block(gx: f32, gy: f32, window: Size, below_box: bool) -> Rectangle {
    let offsets = (GHOST_MARK_AT, GHOST_MARK_FLIPPED_DX);
    mark_block((gx, gy), offsets, window, below_box)
}

/// A creation-shape mark's block from its anchor `(x, y)` (the node's pixel or the ghost's
/// centre): at `at`, or at x + `flipped_dx` when the block's right edge at `at` would pass
/// W − 92; below (y + 7) when `below` asks for it or above would pass y 29, unless below would
/// pass H − 4; then kept inside the window.
fn mark_block(
    (x, y): (f32, f32),
    (at, flipped_dx): ((f32, f32), f32),
    window: Size,
    below: bool,
) -> Rectangle {
    let (w, h) = theme::CMARK_SIZE;
    let left = match x + at.0 + w > window.width - MARK_FLIP_FROM_RIGHT {
        true => x + flipped_dx,
        false => x + at.0,
    };
    let (above_y, below_y) = (y + at.1, y + MARK_BELOW_DY);
    let below_fits = below_y + h <= window.height - MARK_BELOW_LIMIT_FROM_BOTTOM;
    let top = match (below || above_y < MARK_ABOVE_LIMIT_Y) && below_fits {
        true => below_y,
        false => above_y,
    };
    let block = Rectangle::new(Point::new(left, top), Size::new(w, h));
    crate::bar::hint::keep_inside(block, window)
}

/// The mark of the shape of index `shape` placed in `block`: the glyph module's box centred in it.
fn placed(block: Rectangle, shape: u8) -> DragMark {
    let glyph = crate::glyphs::shape_mark(shape);
    let size = Size::new(glyph.box_w, glyph.box_h);
    let inset = Vector::new(
        (block.width - size.width) / 2.0,
        (block.height - size.height) / 2.0,
    );
    DragMark {
        block,
        mark: Rectangle::new(block.position() + inset, size),
        shape,
    }
}

/// The creation-shape mark beside the ghost, if `look` is one (`None` otherwise), on `layout`:
/// [`ghost_mark_block`] from the ghost's centre as drawn, the mark of `look`'s shape in it.
/// `box_middle`: the middle row of the hover box while one shows; the mark goes below the ghost
/// while the ghost's row is below it.
#[must_use]
pub fn ghost_mark(
    layout: &Layout,
    look: Option<Look>,
    box_middle: Option<f32>,
) -> Option<DragMark> {
    let Some(Look::Ghost { centre, shape }) = look else {
        return None;
    };
    let g = ghost_centre(centre);
    let below_box = box_middle.is_some_and(|middle| g.y > middle);
    let block = ghost_mark_block(g.x, g.y, layout.window(), below_box);
    Some(placed(block, shape.index()))
}

/// The creation-shape mark beside `drawn_out`, the band a creation drag is drawing out of
/// `bands` (`Display::drawn_out`), on `layout` — `None` while no band is drawn out. Its node's
/// pixel is
/// [`super::nodes::centre`]'s; `box_above`: a hover box shows above the node.
#[must_use]
pub fn drag_mark(
    layout: &Layout,
    bands: &Bands,
    drawn_out: Option<BandId>,
    box_above: bool,
) -> Option<DragMark> {
    let band = drawn_out?;
    let slot = bands.slots.get(band.index()).filter(|s| s.used)?;
    let c = super::nodes::centre(&slot.params, layout);
    let (nx, ny) = (c.x.floor(), c.y.floor());
    let block = drag_mark_block(nx, ny, layout.window(), box_above);
    Some(placed(block, slot.params.shape.index()))
}

/// The mark's block about the origin, built once per canvas state
/// ([`crate::graph::plot_layers::MarkLayers`]) and translated to its place.
pub struct MarkBlock {
    block: Path,
}

impl MarkBlock {
    /// Builds the block: [`theme::CMARK_SIZE`], corners [`theme::CMARK_RADIUS`].
    #[must_use]
    pub fn new() -> Self {
        let (w, h) = theme::CMARK_SIZE;
        let radius = theme::CMARK_RADIUS.into();
        MarkBlock {
            block: Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), radius),
        }
    }
}

impl Default for MarkBlock {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for MarkBlock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("preview::MarkBlock")
    }
}

/// Draws `mark` (L11d), if any: `block`'s rounded rectangle at its place in `--c-plot`, then the
/// shape's mark by the glyph module at 20 × 12 in `--c-ink-2`.
pub fn draw_drag_mark(frame: &mut Frame, mark: Option<DragMark>, block: &MarkBlock) {
    let Some(m) = mark else {
        return;
    };
    let p = theme::palette();
    frame.with_save(|f| {
        f.translate(Vector::new(m.block.x, m.block.y));
        f.fill(&block.block, p.display_bg_mid);
    });
    let glyph = crate::glyphs::shape_mark(m.shape);
    // Every shape mark is filled, no stroke: the rule is never read; the glyph module's.
    let stroke = crate::glyphs::StrokeRule::PerUnits(
        crate::glyphs::GLYPH_STROKE,
        crate::glyphs::GLYPH_UNITS,
    );
    crate::glyphs::draw(
        frame,
        glyph,
        m.mark.position(),
        m.mark.size(),
        stroke,
        p.ink_2,
        p.display_bg_mid,
    );
}

/// The preview curve of `band` in canvas points over the whole plot, x 0 … W:
/// the first column's left edge, each column's centre, the last
/// column's right edge: the band curves' columns at UI `scale` ([`columns`]).
fn points(layout: &Layout, band: &BandParams, scale: f64) -> Vec<(f64, f64)> {
    let response = BandResponse::new(band);
    let xs = columns(layout, scale).into_iter();
    canvas(layout, xs.map(|x| (x, response.db(layout.freq_of_x(x)))))
}

/// The fill under the preview curve of `band`: the area the band's own fill takes (
/// [`selected_fill`]'s kind: between the curve and 0 dB on its side or sides, a cut's down to
/// the plot bottom) under the curve's own [`points`] at UI `scale`, flat in `colour` (A-05).
fn fill(frame: &mut Frame, layout: &Layout, band: &BandParams, colour: Color, scale: f64) {
    let Some(kind) = selected_fill(band, layout) else {
        return;
    };
    let line: Vec<Point> = (points(layout, band, scale).into_iter())
        .map(|(x, y)| Point::new(x as f32, y as f32))
        .collect();
    let (Some(&a), Some(&b)) = (line.first(), line.last()) else {
        return;
    };
    let (y0, bottom) = (row(layout, 0.0) as f32, layout.plot_bottom() as f32);
    // (the side's bound on a curve row, the row the area closes on)
    let above = |y: f32| y.min(y0);
    let below = |y: f32| y.max(y0);
    let cut = |y: f32| y.min(bottom);
    let areas: &[(&dyn Fn(f32) -> f32, f32)] = match kind {
        SelectedFill::Cut => &[(&cut, bottom)],
        SelectedFill::Boost { .. } => &[(&above, y0)],
        SelectedFill::Dip { .. } | SelectedFill::Notch => &[(&below, y0)],
        SelectedFill::Tilt | SelectedFill::AllPass => &[(&below, y0), (&above, y0)],
    };
    for &(bound, base) in areas {
        if line
            .iter()
            .all(|p| (bound(p.y) - base).abs() < MIN_EXTENT_PX)
        {
            continue;
        }
        let area = Path::new(|p| {
            p.move_to(Point::new(a.x, base));
            for q in &line {
                p.line_to(Point::new(q.x, bound(q.y)));
            }
            p.line_to(Point::new(b.x, base));
            p.close();
        });
        let style = Fill {
            style: Style::Solid(colour),
            rule: Rule::NonZero,
        };
        frame.fill(&area, style);
    }
}

#[cfg(all(test, feature = "render"))]
mod ds_tests;

#[cfg(test)]
mod mark_product_tests;

#[cfg(test)]
mod tests {
    #[cfg(feature = "render")]
    use super::*;
    #[cfg(feature = "render")]
    use crate::graph::{draw::Bands, interaction::hover};

    /// The preview shows on
    /// both sides of the pointer. `hover-preview-1k-plus6` (empty display, pointer at 1 kHz /
    /// +6 dB) is drawn through its app twice, with the scene's pointer: as it is, and with the
    /// Help menu's previews off on the state (the previews switch: the hover, its readout and the
    /// grid's near-pointer tint stay, so they are in both frames). In each of the columns x − 43,
    /// x − 19, x + 19, x + 43 (x the pointer's; the captures' strongest knots, 0.646 / 0.840 of
    /// the peak) some pixel within ± 2 rows of the preview curve's row there (the preview band's
    /// response on the scene's layout) differs between the two by more than the fill under the
    /// preview can (46 levels: the stroke itself); and the hover model gives a preview curve and
    /// no ghost. The fade's knots are [`preview_fade_matches_the_capture`]'s.
    /// It reads renders: ignored without the render feature, so its name stands in both builds
    /// (one-line attributes: the slice's sweep reads a test as `#[test]`, one-line attributes,
    /// `fn`).
    #[test]
    #[cfg_attr(not(feature = "render"), ignore = "needs the render feature")]
    fn preview_fade_matches_its_frames() {
        #[cfg(feature = "render")]
        the_preview_shows_near_the_pointer_on_both_sides();
    }

    /// [`preview_fade_matches_its_frames`]'s body (the render feature).
    #[cfg(feature = "render")]
    fn the_preview_shows_near_the_pointer_on_both_sides() {
        use crate::graph::layout::FreqView;

        let scene = crate::scenes::hover_preview_1k_plus6();
        let [shown, off] = [true, false].map(|previews| frame_of(&scene, previews));
        let app = scene.app();
        let state = app.state();
        let range = scene.state.snapshot.display_range;
        let layout = Layout::new(scene.size, scene.regions, range, FreqView::full());
        let bands = Bands::new(&state.snapshot, &state.selection);
        let look = hover::look(&bands, &layout, state.hover);
        let Some(Look::Curve { band, pointer, .. }) = look else {
            panic!("the hover model gives a preview curve, no ghost: {look:?}");
        };
        let width = scene.size.width as usize;
        let px = |img: &[u8], (x, y): (i64, i64)| {
            let i = (y as usize * width + x as usize) * 4;
            [img[i], img[i + 1], img[i + 2]]
        };
        let response = BandResponse::new(&band);
        /// The most A-05's interim fill (α ≤ 0.18, either mode) can change a channel.
        const FILL_MOST: u8 = 46;
        let x0 = pointer.x.floor() as i64;
        for dx in [-43, -19, 19, 43] {
            let x = x0 + dx;
            let db = response.db(layout.freq_of_x(x as f64));
            let row = (layout.y_of_db(db) + PIXEL_CENTRE).floor() as i64;
            let rows = row - 2..=row + 2;
            // The stroke, not A-05's fill under it: a fill of α ≤ 0.18 moves a
            // channel by at most 0.18 × 255 = 46 levels, so only a larger change counts.
            let strongest = rows
                .clone()
                .map(|y| {
                    let (a, b) = (px(&shown, (x, y)), px(&off, (x, y)));
                    (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap_or(0)
                })
                .max()
                .unwrap_or(0);
            assert!(
                strongest > FILL_MOST,
                "column {x} (pointer {dx:+}): the preview's stroke drawn within rows {rows:?} \
                 (strongest change {strongest} levels)"
            );
        }
    }

    /// One frame of `scene`'s app with the Help menu's previews `previews`, set on the state
    /// (the previews switch), drawn as the scene harness draws (`scenes::render`: tiny-skia, the
    /// dark mode, one redraw pass, the scene's pointer): RGBA rows of the scene's width.
    #[cfg(feature = "render")]
    fn frame_of(scene: &crate::scenes::Scene, previews: bool) -> Vec<u8> {
        use iced::advanced::clipboard;
        use iced::advanced::renderer::{Headless, Style};
        use iced::theme::Base;
        use iced::{Event, Pixels, Renderer, Size, Theme, mouse, window};
        use iced_test::runtime::UserInterface;
        use iced_test::runtime::user_interface::Cache;

        assert_eq!(
            scene.scale, 1.0,
            "{}: drawn at 1 px per logical px",
            scene.id
        );
        let cursor = scene
            .state
            .cursor
            .map_or(mouse::Cursor::Unavailable, mouse::Cursor::Available);
        theme::in_mode(theme::Mode::Dark, || {
            let mut app = scene.app().with_mode(theme::Mode::Dark);
            app.state_mut().switches.previews = previews;
            theme::load_fonts();
            let tiny_skia =
                <Renderer as Headless>::new(theme::FONT, Pixels(16.0), Some("tiny-skia"));
            let mut renderer = iced::futures::executor::block_on(tiny_skia)
                .filter(|r| r.name() == "tiny-skia")
                .expect("a tiny-skia renderer");
            let theme = Theme::Dark;
            let base = theme.base();
            let mut ui =
                UserInterface::build(app.view(), scene.size, Cache::default(), &mut renderer);
            let redraw = [Event::Window(window::Event::RedrawRequested(
                std::time::Instant::now(),
            ))];
            let mut messages = Vec::new();
            let _ = ui.update(
                &redraw,
                cursor,
                &mut renderer,
                &mut clipboard::Null,
                &mut messages,
            );
            let style = Style {
                text_color: base.text_color,
            };
            ui.draw(&mut renderer, &theme, &style, cursor);
            let (w, h) = (scene.size.width as u32, scene.size.height as u32);
            renderer.screenshot(Size::new(w, h), 1.0, base.background_color)
        })
    }
}
