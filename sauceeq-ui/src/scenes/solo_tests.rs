//! Render tests of the solo picture through the scene
//! harness: `solo-bell-1k` (B1 Bell 1 kHz +6 dB Q1 soloed and selected, B2 Bell 200 Hz −4 dB, B3
//! High Shelf 8 kHz +3 dB) against the same scene with Solo off, pixels read from the frames.
//!
//! At the reference window B1's region is 517.638–1931.852 Hz (`solo_region`'s hand-worked
//! edges): the boundary lines on columns 572 and 757 (`draw::solo`'s column tests), the
//! darkening on columns 0–571 and 758–1186. The panel (rows 531–655) and the bars are avoided.
//! The reference plot starts at the window's (0, 0), so the columns and rows here are plot
//! points: the tests find each through the scene's layout ([`plot_px`], `node_pos`, `x_of_freq`).

use iced::{Color, Point};
use sauceeq_dsp::band::{BandParams, Shape, Slope};

use super::render::{Rendered, render};
use super::{Scene, solo_bell_1k_snapshot};
use crate::backend::DisplayRange;
use crate::graph::draw::nodes;
use crate::graph::geometry::{band_db, composite_db_at, node_pos, product_layout};
use crate::graph::layout::{FreqView, Layout};
use crate::graph::solo_region::{SoloRegion, solo_region};
use crate::theme;

/// B1's region in `solo-bell-1k`, from the model (`solo_region` of its parameters).
fn b1_region() -> SoloRegion {
    solo_region(&solo_bell_1k_snapshot(true).bands[0].params).expect("B1's region")
}

/// The column of a region's edge at `hz` on `layout` (form L's k):
/// ⌊`x_of_freq(hz)`⌋.
fn edge_column(layout: &Layout, hz: f64) -> u32 {
    layout.x_of_freq(hz).floor() as u32
}

/// The column the decade grid line at `hz` lights on `layout` (`Layout::vertical_lines`; a
/// line lights `x.round()`).
fn decade_column(layout: &Layout, hz: f64) -> u32 {
    let line = layout
        .vertical_lines()
        .find(|l| (l.freq_hz - hz).abs() < 1e-6 && l.weight > 1.0)
        .expect("a decade line in the plot");
    line.x.round() as u32
}

/// Form L: a solo boundary line near column `k` on row `y` — some column of
/// k − 1 … k + 1 is lighter in `img` than in `reference` (the same frame without the solo
/// picture) by more than 2.
fn line_near(img: &Rendered, reference: &Rendered, k: u32, y: u32) -> bool {
    (k - 1..=k + 1).any(|c| luma(img, (c, y)) > luma(reference, (c, y)) + 2.0)
}

/// Form V's Δ: luma of the content pixel `p` less luma of the bare ground pixel
/// `g` of the same frame.
fn delta(img: &Rendered, p: (u32, u32), g: (u32, u32)) -> f64 {
    luma(img, p) - luma(img, g)
}

/// Form C: a curve at `p` — its luma stands more than 2 above both pixels 4 rows
/// above and below it.
fn curve_at(img: &Rendered, (x, y): (u32, u32)) -> bool {
    luma(img, (x, y)) > luma(img, (x, y - 4)).max(luma(img, (x, y + 4))) + 2.0
}

/// Pixel (`x`, `y`) counted from the top-left corner of `layout`'s plot: the sample points here
/// were read at the reference window, whose plot starts at the window's (0, 0).
fn plot_px(layout: &Layout, (x, y): (u32, u32)) -> (u32, u32) {
    let plot = layout.plot();
    (plot.x as u32 + x, plot.y as u32 + y)
}

fn px(img: &Rendered, (x, y): (u32, u32)) -> [i32; 3] {
    let i = ((y * img.width + x) * 4) as usize;
    [0, 1, 2].map(|c| i32::from(img.rgba[i + c]))
}

/// Rec. 601 luma of a pixel (8-bit levels).
fn luma(img: &Rendered, p: (u32, u32)) -> f64 {
    let [r, g, b] = px(img, p).map(f64::from);
    0.299 * r + 0.587 * g + 0.114 * b
}

/// Summed channel distance of pixel `p` between two frames.
fn distance(a: &Rendered, b: &Rendered, p: (u32, u32)) -> i32 {
    let (pa, pb) = (px(a, p), px(b, p));
    (0..3).map(|c| (pa[c] - pb[c]).abs()).sum()
}

/// `scene` in the 1187 × 712 window, where this file's points were read and where
/// `product_layout` lays out: the scenes render at the product's default window
/// ([`super::PRODUCT_SIZE`]); the picture tested here does not depend on the window.
fn at_reference(scene: Scene) -> Scene {
    Scene {
        size: super::REFERENCE_SIZE,
        ..scene
    }
}

/// [`super::range_empty`] at the 1187 × 712 window ([`at_reference`]).
fn range_empty(range: DisplayRange) -> Scene {
    at_reference(super::range_empty(range))
}

/// [`super::solo_bell_1k`] at the 1187 × 712 window ([`at_reference`]).
fn solo_bell_1k() -> Scene {
    at_reference(super::solo_bell_1k())
}

/// `solo-bell-1k` with B1's Solo `on`.
fn scene(on: bool) -> Scene {
    let mut s = solo_bell_1k();
    s.state.snapshot = solo_bell_1k_snapshot(on);
    s
}

fn shot(s: &Scene) -> Rendered {
    render(s).expect("render")
}

/// The pixel row holding the centre of a curve at `db` (its canvas y is `y_of_db + 0.5`).
fn row_of(db: f64) -> u32 {
    let layout = product_layout(DisplayRange::Db12);
    (layout.y_of_db(db) + 0.5).floor() as u32
}

/// The layout `scene` renders on: its regions in its window at its range, full view.
fn layout_of(scene: &Scene) -> Layout {
    let range = scene.state.snapshot.display_range;
    Layout::new(scene.size, scene.regions, range, FreqView::full())
}

/// The dot's body pixel nearest `centre` (F-b4): in the ±8 px box around the
/// pixel under `centre`, the nearest one (ties: smaller row, then smaller column) whose every
/// channel lies in the dot finder's window for the band colour `colour`: [`colour` − 10,
/// `colour` halfway to white + 10] (the window of `smoke_tests::node_pixels`). `None` when no
/// pixel of the box does: a test never falls back to the centre.
fn body_pixel(img: &Rendered, centre: Point, colour: Color) -> Option<(u32, u32)> {
    let ch = |k: Color| {
        let [r, g, b, _] = k.into_rgba8();
        [r, g, b].map(i32::from)
    };
    let half = |v: f32| v + (1.0 - v) * 0.5;
    let lo = ch(colour);
    let hi = ch(Color::from_rgb(
        half(colour.r),
        half(colour.g),
        half(colour.b),
    ));
    let (cx, cy) = (centre.x.floor() as i32, centre.y.floor() as i32);
    (-8..=8i32)
        .flat_map(|dy| (-8..=8i32).map(move |dx| (dx, dy)))
        .map(|(dx, dy)| ((cx + dx) as u32, (cy + dy) as u32))
        .filter(|&p| {
            let q = px(img, p);
            (0..3).all(|i| q[i] >= lo[i] - 10 && q[i] <= hi[i] + 10)
        })
        .min_by_key(|&(x, y)| {
            let (dx, dy) = (x as i32 - cx, y as i32 - cy);
            (dx * dx + dy * dy, y, x)
        })
}

/// B2's sampled pixel (F-b4): its dot's body pixel nearest its centre ([`nodes::centre`] on the
/// layout `solo-bell-1k` renders on) in `off`, the frame with Solo off.
fn b2_body(off: &Rendered) -> (u32, u32) {
    let s = scene(false);
    let centre = nodes::centre(&s.state.snapshot.bands[1].params, &layout_of(&s));
    let colour = theme::palette().band_colour(1);
    body_pixel(off, centre, colour).expect("B2's dot in the frame without solo")
}

/// Item 3: outside the region the content is darkened — the
/// decade grid lines at 100 Hz and 10 kHz (`Layout::vertical_lines`) stand out less from the
/// bare ground 4 columns toward the plot's edge with Solo on than off, and still stand out
/// (form V, F-b1-4) —, inside it the frame is unchanged at least 3 columns from both edges, and
/// a boundary line is drawn near each edge's column on rows 100, 460 and 500 (form L; the
/// edges from the model, `solo_region`). The look is pinned by a reference test.
#[test]
fn solo_outside_darkened_inside_unchanged_lines_lighter() {
    let (on, off) = (shot(&scene(true)), shot(&scene(false)));
    let layout = layout_of(&scene(true));
    let at = |p| plot_px(&layout, p);
    let region = b1_region();
    let edges = [region.low_hz, region.high_hz].map(|hz| hz.expect("both edges"));
    let (_, y) = at((0, 460));
    for (hz, toward_edge) in [(100.0, -4), (10_000.0, 4)] {
        let k = decade_column(&layout, hz);
        let (p, g) = ((k, y), (k.saturating_add_signed(toward_edge), y));
        let (d_on, d_off) = (delta(&on, p, g), delta(&off, p, g));
        assert!(
            d_on.abs() < d_off.abs() - 1.0 && d_on.abs() >= 1.0,
            "{hz} Hz line {p:?} against {g:?}: Δ {d_on:.1} with Solo, {d_off:.1} without"
        );
    }
    let inside = [(700, 460), (620, 100), (680, 400)].map(at);
    for p in inside {
        assert_eq!(px(&on, p), px(&off, p), "{p:?} inside: unchanged");
    }
    for edge in edges {
        let k = edge_column(&layout, edge);
        for row in [100, 460, 500] {
            let (_, y) = at((0, row));
            assert!(
                line_near(&on, &off, k, y),
                "{edge:.3} Hz: no line near column {k} on row {y}"
            );
        }
    }
}

/// Item 3: the boundary is drawn where the grid alone is —
/// with Solo on a line is drawn near the high edge's column (the model's edge) on rows 100 and
/// 460, against the frame with Solo off (form L). How light it is against the grid is pinned by
/// a reference test.
#[test]
fn solo_boundary_lines_are_lighter_than_the_grid() {
    let (on, off) = (shot(&scene(true)), shot(&scene(false)));
    let layout = layout_of(&scene(true));
    let k = edge_column(&layout, b1_region().high_hz.expect("high edge"));
    for row in [100, 460] {
        let (_, y) = plot_px(&layout, (0, row));
        assert!(
            line_near(&on, &off, k, y),
            "row {y}: no line near column {k}"
        );
    }
}

/// Item 3: B2's (200 Hz Bell) curve is dimmed. In column 600
/// (632.7 Hz, inside the region, so not darkened) its curve lies on row 291, clear of B3, the
/// 0 dB line and the composite (row 215): its excess over the empty display drops with Solo on
/// and stays above zero (still drawn). Outside the region (column 420, 176 Hz) it is darker
/// with Solo on. The amounts are pinned by a reference test.
#[test]
fn solo_other_band_curves_are_dimmed() {
    let (on, off) = (shot(&scene(true)), shot(&scene(false)));
    let empty = shot(&range_empty(DisplayRange::Db12));
    let layout = product_layout(DisplayRange::Db12);
    let b2 = solo_bell_1k_snapshot(false).bands[1].params;
    let row = |x: u32| row_of(band_db(&b2, layout.freq_of_x(f64::from(x))));
    let column = plot_px(&layout, (600, 0)).0;
    let p = (column, row(column));
    assert_eq!(
        p.1,
        plot_px(&layout, (600, 291)).1,
        "B2's row in column 600"
    );
    let snapshot = solo_bell_1k_snapshot(false);
    let composite = row_of(composite_db_at(&snapshot, &layout, f64::from(column)));
    assert!(
        composite.abs_diff(p.1) >= 4,
        "the composite is clear ({composite})"
    );
    let (dim, full) = (distance(&on, &empty, p), distance(&off, &empty, p));
    assert!(
        0 < dim && dim < full,
        "dimmed and still drawn ({dim} / {full})"
    );
    let column = plot_px(&layout, (420, 0)).0;
    let q = (column, row(column));
    assert!(
        luma(&on, q) < luma(&off, q) - 2.0,
        "{q:?} dimmed and darkened"
    );
}

/// Item 3: the soloed band (selected, Continuation ruling 2) is drawn as normal: B1's curve in
/// column 600 (632.7 Hz, row 200; the composite 15 rows lower) and its node centre
/// (664, 165) are unchanged; B2's dot is dimmed — read at its body pixel nearest its centre
/// ([`b2_body`]; today the centre (438, 350)), direction only. The
/// amount is [`solo_dims_another_band_s_dot_by_more_than_20_levels`].
#[test]
fn the_soloed_band_is_drawn_as_normal() {
    let (on, off) = (shot(&scene(true)), shot(&scene(false)));
    let layout = product_layout(DisplayRange::Db12);
    let snapshot = solo_bell_1k_snapshot(false);
    let b1 = snapshot.bands[0].params;
    let column = plot_px(&layout, (600, 0)).0;
    let curve = row_of(band_db(&b1, layout.freq_of_x(f64::from(column))));
    let composite = row_of(composite_db_at(&snapshot, &layout, f64::from(column)));
    assert_eq!(
        curve,
        plot_px(&layout, (600, 200)).1,
        "B1's row in column 600"
    );
    assert!(
        composite.abs_diff(curve) >= 4,
        "the composite is clear ({composite})"
    );
    let node = node_pos(&b1, &layout);
    let node = (node.x.round() as u32, node.y.round() as u32);
    for p in [(column, curve), node] {
        assert_eq!(px(&on, p), px(&off, p), "{p:?}: B1 as normal");
    }
    let b2_node = b2_body(&off);
    assert!(
        luma(&on, b2_node) < luma(&off, b2_node) - 2.0,
        "B2's node dimmed"
    );
}

/// No row (today's look): with Solo on B2's dot is darker by more than
/// 20 levels of luma at its sampled body pixel ([`b2_body`]); the amount moved word for word
/// from [`the_soloed_band_is_drawn_as_normal`].
#[test]
fn solo_dims_another_band_s_dot_by_more_than_20_levels() {
    let (on, off) = (shot(&scene(true)), shot(&scene(false)));
    let b2_node = b2_body(&off);
    assert!(
        luma(&on, b2_node) < luma(&off, b2_node) - 20.0,
        "B2's node dimmed"
    );
}

/// Item 3: the overall curve is dimmed inside the region
/// too: at column 600, row 215, it is darker with Solo on and still a curve there (form D: it
/// stands above the pixels 4 rows above and below it, B1's undimmed fill, form C). The amount
/// is [`the_overall_curve_loses_60_red_under_solo`].
#[test]
fn solo_the_overall_curve_is_dimmed() {
    let (on, off) = (shot(&scene(true)), shot(&scene(false)));
    let layout = product_layout(DisplayRange::Db12);
    let snapshot = solo_bell_1k_snapshot(false);
    let column = plot_px(&layout, (600, 0)).0;
    let p = (
        column,
        row_of(composite_db_at(&snapshot, &layout, f64::from(column))),
    );
    assert_eq!(p.1, plot_px(&layout, (600, 215)).1);
    let (a, b) = (luma(&on, p), luma(&off, p));
    assert!(a < b - 2.0, "{p:?}: luma {a:.1} with Solo, {b:.1} without");
    assert!(curve_at(&on, p), "{p:?}: the curve still drawn with Solo");
}

/// No row (L-b7: today's look): the overall curve's pixel at column 600,
/// row 215 loses more than 60 of its red channel with Solo on. Moved word for word from
/// [`solo_the_overall_curve_is_dimmed`].
#[test]
fn the_overall_curve_loses_60_red_under_solo() {
    let (on, off) = (shot(&scene(true)), shot(&scene(false)));
    let layout = product_layout(DisplayRange::Db12);
    let snapshot = solo_bell_1k_snapshot(false);
    let column = plot_px(&layout, (600, 0)).0;
    let p = (
        column,
        row_of(composite_db_at(&snapshot, &layout, f64::from(column))),
    );
    // The accent's red channel dominates the composite's pixel.
    let (a, b) = (px(&on, p)[0], px(&off, p)[0]);
    assert!(a < b - 60, "{p:?}: red {a} with Solo, {b} without");
}

/// Item 1 / the 45 unchanged hashes' rule: with Solo off the frame is the one drawn without a
/// solo flag anywhere, bit for bit — also when an unused slot carries the flag (no band).
#[test]
fn solo_off_draws_as_without_the_flag() {
    let off = shot(&scene(false));
    let mut flagged = scene(false);
    flagged.state.snapshot.bands[7].solo = true;
    assert!(
        shot(&flagged).rgba == off.rgba,
        "an unused soloed slot shows nothing"
    );
    assert!(shot(&scene(true)).rgba != off.rgba, "Solo on does show");
}

/// Continuation ruling 1: a band the processor does not solo (B1 a Low Cut 100 Hz at 0 dB/oct
/// or at a fractional slope) shows no solo picture: the frame equals the one with Solo off.
#[test]
fn a_band_the_processor_does_not_solo_draws_nothing() {
    for slope in [0.0, 30.5] {
        let cut = |solo| {
            let mut s = scene(solo);
            s.state.snapshot.bands[0].params = BandParams {
                shape: Shape::LowCut,
                slope: Slope::DbPerOct(slope),
                freq_hz: 100.0,
                gain_db: 0.0,
                q: 1.0,
                enabled: true,
            };
            shot(&s)
        };
        assert!(cut(true).rgba == cut(false).rgba, "{slope} dB/oct");
    }
}
