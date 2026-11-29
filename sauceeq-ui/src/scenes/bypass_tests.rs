//! Render tests of the bypass dimming through the scene
//! harness: `bypassed-set5` (SET5 at the default 12 dB range, nothing selected, mouse outside,
//! the plug-in bypassed) against the same scene with Bypass off, pixels read from the frames.
//!
//! At the reference window B2's (Bell 120 Hz +3 dB) node centre is (366, 221) (`node_pos`, as
//! in `band_scene_tests`); column 664 is the 1 kHz grid line and row 460 lies between the −9 and
//! −12 dB lines, clear of every curve (`solo_tests`' background row). The reference plot starts
//! at the window's (0, 0), so these are plot points: the tests find each through the scene's
//! layout ([`plot_px`], `node_pos`, `x_of_freq`). The plot ends at the bottom
//! bar band (row 687), whose body covers columns 180–1005 of rows 688–711; beside its shaped ends
//! (columns ≤ 172 and 1014–1173) the display shows below the plot. The logo tab's fill is opaque
//! at its axis below its top fade (rows ≥ 36, the tab's bottom at 37.5 there: `chrome::top_bar`).

use iced::{Color, Point, Rectangle};

use super::render::{Rendered, render};
use super::{Scene, SceneState, set5_snapshot};
use crate::backend::{DisplayRange, EqSnapshot};
use crate::bar::layout::{Content, Icon, captures};
use crate::graph::draw::grid::line_pixel;
use crate::graph::draw::nodes;
use crate::graph::geometry::{composite_db_at, node_pos, product_layout};
use crate::graph::layout::{FreqView, Layout, PIXEL_CENTRE};
use crate::graph::solo_region::solo_region;
use crate::theme;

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

/// `bypassed-set5` with Bypass `on`.
fn scene(on: bool) -> Scene {
    let mut s = bypassed_set5();
    s.state.snapshot.output.bypass = on;
    s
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

/// [`super::bypassed_set5`] at the 1187 × 712 window ([`at_reference`]).
fn bypassed_set5() -> Scene {
    at_reference(super::bypassed_set5())
}

/// [`super::range_empty`] at the 1187 × 712 window ([`at_reference`]).
fn range_empty(range: DisplayRange) -> Scene {
    at_reference(super::range_empty(range))
}

/// [`super::solo_bell_1k`] at the 1187 × 712 window ([`at_reference`]).
fn solo_bell_1k() -> Scene {
    at_reference(super::solo_bell_1k())
}

fn shot(s: &Scene) -> Rendered {
    render(s).expect("render")
}

/// The plot row between the −9 and −12 dB lines, clear of every curve (rows below the plot's
/// top; row 460 at the reference window).
const CLEAR_ROW: u32 = 460;

/// Pixel (`x`, `y`) counted from the top-left corner of `layout`'s plot: the sample points here
/// were read at the reference window, whose plot starts at the window's (0, 0).
fn plot_px(layout: &Layout, (x, y): (u32, u32)) -> (u32, u32) {
    let plot = layout.plot();
    (plot.x as u32 + x, plot.y as u32 + y)
}

/// The pixel row holding the centre of a curve at `db` (its canvas y is `y_of_db + 0.5`).
fn row_of(db: f64) -> u32 {
    let layout = product_layout(DisplayRange::Db12);
    (layout.y_of_db(db) + 0.5).floor() as u32
}

/// Asserts `p` is darker with Bypass on than off: by more than rounding, and — for the bright
/// parts (a curve, a dot) — to at most `keep` of its luma.
fn darker(on: &Rendered, off: &Rendered, p: (u32, u32), keep: f64, what: &str) {
    let (a, b) = (luma(on, p), luma(off, p));
    assert!(
        a < b - 2.0 && a <= keep * b,
        "{what} {p:?}: luma {a:.1} bypassed, {b:.1} not (at most {keep} of it)"
    );
}

/// The layout `scene` renders on: its regions in its window at its range, full view.
fn layout_of(scene: &Scene) -> Layout {
    let range = scene.state.snapshot.display_range;
    Layout::new(scene.size, scene.regions, range, FreqView::full())
}

/// The dot's body pixel nearest `centre` (F-b3): in the ±8 px box around the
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

/// B2's sampled pixel (F-b3): its dot's body pixel nearest its centre ([`nodes::centre`] on the
/// layout `bypassed-set5` renders on) in `off`, the frame with Bypass off.
fn b2_body(off: &Rendered) -> (u32, u32) {
    let s = scene(false);
    let centre = nodes::centre(&s.state.snapshot.bands[1].params, &layout_of(&s));
    let colour = theme::palette().band_colour(1);
    body_pixel(off, centre, colour).expect("B2's dot in the frame without the dimming")
}

/// Form C: a curve at `p` in `img` — its pixel's luma stands above the lumas 4
/// rows above and 4 rows below it by more than 2 levels. A background, a fill or a fill's edge
/// does not stand above both neighbours.
fn a_curve_at(img: &Rendered, p: (u32, u32), what: &str) {
    let here = luma(img, p);
    let (above, below) = (luma(img, (p.0, p.1 - 4)), luma(img, (p.0, p.1 + 4)));
    assert!(
        here > above.max(below) + 2.0,
        "{what} {p:?}: luma {here:.1}, {above:.1} 4 rows above, {below:.1} 4 rows below"
    );
}

/// The pixel rows and columns of `layout`'s grid lines (`Layout::db_lines`,
/// `Layout::below_range_lines`, `Layout::vertical_lines`), each as the pixel its 1 px line
/// lights ([`line_pixel`]).
fn grid_pixels(layout: &Layout) -> (Vec<i64>, Vec<i64>) {
    let rows = layout.db_lines().chain(layout.below_range_lines());
    let rows = rows.map(|l| line_pixel(l.y) as i64).collect();
    let columns = layout.vertical_lines();
    let columns = columns.map(|l| line_pixel(l.x) as i64).collect();
    (rows, columns)
}

/// Whether pixel row or column `v` lies off every grid line of `lines` by 2 or more (the 0 dB
/// line's second row, one above its own, included).
fn off_the_lines(lines: &[i64], v: u32) -> bool {
    lines.iter().all(|&l| (l - i64::from(v)).abs() >= 2)
}

/// Form V's ground pixel g for `p`: on `p`'s row, inside `layout`'s plot, the
/// column nearest `p`'s (2 or more away, the left one first at equal distance) that lies off
/// every vertical grid line and where `off` equals `empty`, the frame without bands — no curve,
/// fill or line there. `p`'s row is first shown to be off every horizontal grid line.
fn bare_ground(off: &Rendered, empty: &Rendered, layout: &Layout, p: (u32, u32)) -> (u32, u32) {
    let (rows, columns) = grid_pixels(layout);
    assert!(off_the_lines(&rows, p.1), "{p:?}: row on a grid line");
    let plot = layout.plot();
    let inside = |x: i64| x >= plot.x as i64 && x < (plot.x + plot.width) as i64;
    (2..i64::from(off.width))
        .flat_map(|d| [i64::from(p.0) - d, i64::from(p.0) + d])
        .filter(|&x| inside(x))
        .map(|x| (x as u32, p.1))
        .find(|&g| off_the_lines(&columns, g.0) && distance(off, empty, g) == 0)
        .unwrap_or_else(|| panic!("{p:?}: no bare ground on its row"))
}

/// Form V: dimmed toward the ground, not removed. Δ(img) = luma(img, `p`) −
/// luma(img, `g`), `g` a bare ground pixel of `p`'s row ([`bare_ground`]); asserts |Δ(on)| <
/// |Δ(off)| − 1 (the margin covers two rounded lumas) and returns Δ(on).
fn toward_the_ground(
    on: &Rendered,
    off: &Rendered,
    (p, g): ((u32, u32), (u32, u32)),
    what: &str,
) -> f64 {
    let delta = |img: &Rendered| luma(img, p) - luma(img, g);
    let (d_on, d_off) = (delta(on), delta(off));
    assert!(
        d_on.abs() < d_off.abs() - 1.0,
        "{what} {p:?} against the ground {g:?}: Δ {d_on:.1} bypassed, {d_off:.1} not"
    );
    d_on
}

/// Form L: the column of k − 1 … k + 1 on `row` that is lightest in `img` against
/// `reference` (the same frame without the solo picture), with its luma difference: "a line near
/// k" when that difference exceeds 2.
fn line_near(img: &Rendered, reference: &Rendered, k: u32, row: u32) -> (u32, f64) {
    let lighter = |x: u32| luma(img, (x, row)) - luma(reference, (x, row));
    (k - 1..=k + 1)
        .map(|x| (x, lighter(x)))
        .fold((k, f64::MIN), |a, b| if b.1 > a.1 { b } else { a })
}

/// The window rows of `scene`'s frame on which its bars take every press: the bar's band
/// — `bar::layout::captures` true at every column's pixel centre of the row, through
/// the scene's regions.
fn bar_band(scene: &Scene) -> Vec<u32> {
    let (w, h) = (scene.size.width as u32, scene.size.height as u32);
    let centre = |v: u32| (f64::from(v) + PIXEL_CENTRE) as f32;
    (0..h)
        .filter(|&y| {
            (0..w).all(|x| captures(scene.regions, scene.size, Point::new(centre(x), centre(y))))
        })
        .collect()
}

/// The pixels of `rect` (whole pixels it touches) inside a `width` × `height` frame.
fn pixels(rect: Rectangle, (width, height): (u32, u32)) -> impl Iterator<Item = (u32, u32)> {
    let span = |a: f32, len: f32, end: u32| {
        (a.floor().max(0.0) as u32)..((a + len).ceil() as u32).min(end)
    };
    let columns = span(rect.x, rect.width, width);
    span(rect.y, rect.height, height).flat_map(move |y| columns.clone().map(move |x| (x, y)))
}

/// Item 2: a curve pixel (the composite at column 900), a fill pixel (the warm fill half way
/// between 0 dB and the composite under B2) and B2's dot are each dimmed with Bypass on; each
/// is first shown to be what it is in the frame with Bypass off (the curve standing out from
/// the rows beside it, form C, [`a_curve_at`]; the fill off the empty display; the dot far from
/// it). The composite and the fill fade toward the ground (form V,
/// [`toward_the_ground`]) — bypassed, the composite has left its shape's row: it lies flat on the
/// 0 dB row, on the 0 dB line, where no luma check tells the two
/// apart; that row is `graph::draw::curves::bypass_flat_tests`' and its per-item α
/// `graph::bypass_ds_tests::bypassed_top_per_item`'s. The dot is read at its body pixel nearest
/// its centre ([`b2_body`]), direction only — its amount is
/// [`bypass_dims_a_dot_to_0_6_of_its_luma`]. Today's amounts are `graph::bypass_ds_tests`'
/// `bypass_group_opacity`.
#[test]
fn bypassed_set5_dims_curve_fill_dot_and_grid() {
    let (on, off) = (shot(&scene(true)), shot(&scene(false)));
    let empty = shot(&range_empty(DisplayRange::Db12));
    let layout = product_layout(DisplayRange::Db12);
    let set5 = set5_snapshot(DisplayRange::Db12);
    let composite = |x: u32| row_of(composite_db_at(&set5, &layout, f64::from(x)));
    let b2 = node_pos(&set5.bands[1].params, &layout);
    let dot = (b2.x.round() as u32, b2.y.round() as u32);

    let column = plot_px(&layout, (900, 0)).0;
    let curve = (column, composite(column));
    a_curve_at(&off, curve, "the composite");
    let ground = bare_ground(&off, &empty, &layout, curve);
    toward_the_ground(&on, &off, (curve, ground), "curve");

    let fill = (dot.0, (row_of(0.0) + composite(dot.0)) / 2);
    assert!(
        row_of(0.0) - composite(dot.0) >= 40,
        "B2 lifts the composite"
    );
    assert!(
        distance(&off, &empty, fill) > 0,
        "the warm fill at {fill:?}"
    );
    let ground = bare_ground(&off, &empty, &layout, fill);
    let fill_on = toward_the_ground(&on, &off, (fill, ground), "fill");
    assert!(
        fill_on.abs() >= 1.0,
        "the fill {fill:?} still shows: Δ {fill_on:.1}"
    );

    assert_eq!(dot, plot_px(&layout, (366, 221)), "B2's node centre");
    let body = b2_body(&off);
    assert!(distance(&off, &empty, body) > 60, "B2's dot");
    darker(&on, &off, body, 1.0, "dot");
}

/// No row (today's look): the dimmed dot's values ("the dots take the dimmed
/// form", no veil
/// over the dot): with Bypass on B2's dot takes the dimmed form **over** the
/// display's dimming — at its body pixels 5 … 6 rows above its centre, columns − 5 … 5 (clear of
/// its number, above its curve and the summed curve), 0.38 · B2's line tone (255, 138, 61) +
/// 0.62 · what lies under it — its dot knock-out (`--c-plot` 11 at
/// 0.52) over the frame with Bypass on and without B2 (the dimmed display) —, ± 3 (two
/// translucent layers, each rounded once by the renderer); its number at full strength — the
/// brightest pixel of the 9 × 9 box on its centre is `--c-dot-ink-dim` = `--c-ink` (242, 242,
/// 242), ± 1 — and that pixel against the body at (0, − 6) is ≥ 3.22: 1
/// (WCAG; the dimmed form's dark floor). Under the dimming (an earlier build) the body
/// was 0.5 · that and the number ≈ 88: both fail. Today's amount ("at most 0.6 of its luma") no
/// longer holds: the dimmed body is translucent.
#[test]
fn bypass_dims_a_dot_to_0_6_of_its_luma() {
    let on = shot(&scene(true));
    let mut bare = scene(true);
    bare.state.snapshot.bands[1].used = false;
    let ground = shot(&bare);
    let s = scene(false);
    let c = nodes::centre(&s.state.snapshot.bands[1].params, &layout_of(&s));
    let (cx, cy) = (c.x.floor() as u32, c.y.floor() as u32);
    let line = [255.0, 138.0, 61.0];
    for p in (cy - 6..=cy - 5).flat_map(|y| (cx - 5..=cx + 5).map(move |x| (x, y))) {
        let g = px(&ground, p).map(f64::from);
        let got = px(&on, p).map(f64::from);
        let under = |k: usize| 0.52 * 11.0 + 0.48 * g[k];
        let ok = (0..3).all(|k| (got[k] - (0.38 * line[k] + 0.62 * under(k))).abs() <= 3.0);
        assert!(ok, "dot {p:?}: {got:?} over the dimmed ground {g:?}");
    }
    let number = (cy - 4..=cy + 4)
        .flat_map(|y| (cx - 4..=cx + 4).map(move |x| (x, y)))
        .max_by_key(|&p| px(&on, p).iter().sum::<i32>())
        .expect("a 9 × 9 box");
    let ink = px(&on, number);
    assert!(
        ink.iter().all(|&v| (v - 242).abs() <= 1),
        "B2's number {number:?}: {ink:?}, want --c-dot-ink-dim (242, 242, 242) at full strength"
    );
    let body = px(&on, (cx, cy - 6));
    let ratio = wcag_contrast(ink, body);
    assert!(ratio >= 3.22, "number {ink:?} / body {body:?}: {ratio:.2}");
}

/// The WCAG 2 contrast ratio of two 8-bit sRGB colours.
fn wcag_contrast(a: [i32; 3], b: [i32; 3]) -> f64 {
    let lum = |c: [i32; 3]| {
        let ch = |v: i32| {
            let v = f64::from(v) / 255.0;
            match v <= 0.040_45 {
                true => v / 12.92,
                false => ((v + 0.055) / 1.055).powf(2.4),
            }
        };
        0.2126 * ch(c[0]) + 0.7152 * ch(c[1]) + 0.0722 * ch(c[2])
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Item 2: the bars lie over the display and are not dimmed. In the bar's band — the window
/// rows on which the bars take every press ([`bar_band`],
/// through the frame's regions) — every bar item whose `Item::rect` lies in the band keeps its
/// `Item::hit_rect` (the logo its `Item::rect`, as in form N) equal with Bypass on and off, but
/// the Bypass item, which lights while bypassed (`bar::layout`). The display beside the bars is
/// `graph::bypass_ds_tests`' `bypass_group_opacity` (iii): the ground and the grid unchanged while
/// bypassed.
#[test]
fn bypassed_bars_stay_undimmed() {
    let (on, off) = (shot(&scene(true)), shot(&scene(false)));
    let s = scene(true);
    let band = bar_band(&s);
    let in_band = |r: Rectangle| pixels(r, (on.width, on.height)).all(|p| band.contains(&p.1));
    let cells: Vec<(Content, Rectangle)> = (s.regions.bar.items.iter())
        .filter(|i| i.content != Content::Icon(Icon::Bypass) && in_band(i.rect(s.size)))
        .map(|i| match i.content {
            Content::Logo => (i.content, i.rect(s.size)),
            _ => (i.content, i.hit_rect(s.size)),
        })
        .collect();
    assert!(!cells.is_empty(), "the band {band:?} holds bar items");
    for (content, cell) in cells {
        for p in pixels(cell, (on.width, on.height)) {
            assert_eq!(px(&on, p), px(&off, p), "{content:?}'s cell at {p:?}");
        }
    }
}

/// Item 2 / the 46 unchanged hashes' rule: with Bypass off the frame is the one drawn from the
/// same bands without the flag ever set, bit for bit; with it on it differs.
#[test]
fn bypass_off_draws_as_without_the_flag() {
    let plain = Scene {
        state: SceneState {
            snapshot: set5_snapshot(EqSnapshot::default().display_range),
            ..SceneState::default()
        },
        ..bypassed_set5()
    };
    let off = shot(&scene(false));
    assert!(shot(&plain).rgba == off.rgba, "Bypass off draws nothing");
    assert!(shot(&scene(true)).rgba != off.rgba, "Bypass on does show");
}

/// Item 3: the solo picture lies under the dimming (it is part of the picture, and nothing of it
/// is heard while bypassed): in `solo-bell-1k` with Bypass on the solo picture is still shown —
/// form L ([`line_near`]): on the clear row a column of k − 1 … k + 1, k the
/// column of B1's high edge ([`solo_region`], ⌊`x_of_freq`⌋), is lighter by more than 2 than in
/// the frame with Bypass on and Solo off; the band panel (over the display) is unchanged — read
/// 56 columns right of and 46 rows below its origin P (`panel::widget::origin`; (500, 600) at the
/// 1187 × 712 window). The solo picture keeps its look while bypassed
/// (`graph::bypass_ds_tests`).
#[test]
fn the_solo_picture_dims_under_the_bypass() {
    let solo = |bypass: bool| {
        let mut s = solo_bell_1k();
        s.state.snapshot.output.bypass = bypass;
        shot(&s)
    };
    let (on, off) = (solo(true), solo(false));
    let s = solo_bell_1k();
    let layout = layout_of(&s);
    let no_solo = {
        let mut s = solo_bell_1k();
        s.state.snapshot.output.bypass = true;
        s.state.snapshot.bands[0].solo = false;
        shot(&s)
    };
    let region = solo_region(&s.state.snapshot.bands[0].params).expect("B1's region");
    let edge = region.high_hz.expect("B1's high edge");
    let k = layout.x_of_freq(edge).floor() as u32;
    let row = plot_px(&layout, (0, CLEAR_ROW)).1;
    let (x, lighter) = line_near(&on, &no_solo, k, row);
    assert!(
        lighter > 2.0,
        "a line near column {k} on row {row}: column {x} lighter by {lighter:.1}"
    );
    let app = s.app();
    let model = crate::panel::Model::of(app.state()).expect("B1's panel");
    let origin = crate::panel::widget::origin(&model, s.size, s.regions).expect("fits");
    let panel = (origin.x as u32 + 56, origin.y as u32 + 46);
    assert_eq!(px(&on, panel), px(&off, panel), "the panel");
}
