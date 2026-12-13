//! The ghost, the hover preview and the creation-drag preview: renders of
//! the product layout, every place found through `Layout` and the hover model, never a literal.
//! What a preview layer adds is read as the difference between the frame and the same frame with
//! the hover's preview taken away (the hover, its readout and the grid's near-pointer tint stay
//! in both). A blended pixel is `under + α (colour − under)` on every channel, ± 2 levels.

use std::sync::Arc;

use iced::advanced::clipboard;
use iced::advanced::renderer::{Headless, Style};
use iced::theme::Base;
use iced::widget::canvas;
use iced::{Event, Pixels, Renderer, Size, Theme, mouse, window};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;
use sauceeq_dsp::band::{BandId, Shape, Slope};

use super::*;
use crate::app::SauceApp;
use crate::backend::{BandSlot, DisplayRange, EqSnapshot, MockBackend};
use crate::graph::interaction::hover;
use crate::graph::layout::FreqView;
use crate::regions::Regions;
use crate::scenes::render::{Backend, Rendered, render_element, render_in};
use crate::scenes::{REFERENCE_SIZE, Scene, SceneState};
use crate::theme::Mode;

type Rgb = [u8; 3];

/// The product layout of the reference window at the 12 dB range, full view.
fn layout() -> Layout {
    Layout::new(
        REFERENCE_SIZE,
        &Regions::PRODUCT,
        DisplayRange::Db12,
        FreqView::full(),
    )
}

/// A used Bell, Q 1, 12 dB/oct.
fn bell(freq_hz: f64, gain_db: f64) -> BandSlot {
    BandSlot {
        used: true,
        params: BandParams {
            shape: Shape::Bell,
            slope: Slope::DbPerOct(12.0),
            freq_hz,
            gain_db,
            q: 1.0,
            enabled: true,
        },
        solo: false,
    }
}

/// Two bands far left of the preview's pointer: B1 60 Hz +4 dB, B2 150 Hz −4 dB.
fn two_bands() -> [BandSlot; 2] {
    [bell(60.0, 4.0), bell(150.0, -4.0)]
}

/// The snapshot holding `bands` in slots 0, 1, ….
fn snapshot(bands: &[BandSlot]) -> EqSnapshot {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[..bands.len()].copy_from_slice(bands);
    snapshot
}

/// The product scene of `bands` (B1 first) with `selected` (0-based), the pointer at `cursor`.
fn scene(bands: &[BandSlot], selected: &[u8], cursor: iced::Point) -> Scene {
    Scene {
        id: "preview-probe",
        size: REFERENCE_SIZE,
        scale: 1.0,
        state: SceneState {
            cursor: Some(cursor),
            snapshot: snapshot(bands),
            selection: selected.iter().filter_map(|&i| BandId::new(i)).collect(),
            ..SceneState::default()
        },
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// The background point the preview tests use: 5 kHz (to the whole pixel, so the pointer's
/// column is `dx` 0) on the −6.1 dB row, off every curve.
fn background() -> iced::Point {
    let l = layout();
    let x = l.pointer_x_of_freq(5000.0).round();
    iced::Point::new(x as f32, l.y_of_db(-6.1) as f32)
}

/// What the hover model draws for `scene` (its app's hover).
fn look_of(scene: &Scene) -> Option<Look> {
    let app = scene.app();
    let state = app.state();
    let bands = Bands::new(&state.snapshot, &state.selection);
    hover::look(&bands, &layout(), state.hover)
}

/// `scene` drawn in `mode` as it is and with its hover's preview taken away.
fn shots(scene: &Scene, mode: Mode) -> (Rendered, Rendered) {
    let hover = scene.app().state().hover.expect("a hover");
    let mut off = scene.clone();
    off.state.hover = Some(crate::model::Hover {
        preview: None,
        ..hover
    });
    let shot = |s: &Scene| render_in(s, Backend::TinySkia, mode).expect("render");
    (shot(scene), shot(&off))
}

fn px(r: &Rendered, (x, y): (i64, i64)) -> Rgb {
    let i = ((y as u32 * r.width + x as u32) * 4) as usize;
    [r.rgba[i], r.rgba[i + 1], r.rgba[i + 2]]
}

fn rgb(v: u32) -> Rgb {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

/// The α at which `new` is `colour` blended over `under` (from the channel where they differ
/// most), if every channel agrees with it to ± 2 levels.
fn blend(new: Rgb, under: Rgb, colour: Rgb) -> Option<f64> {
    let d = |i: usize| f64::from(colour[i]) - f64::from(under[i]);
    let k = (0..3).max_by(|&a, &b| d(a).abs().total_cmp(&d(b).abs()))?;
    let a = (f64::from(new[k]) - f64::from(under[k])) / d(k);
    let agrees = (0..3).all(|i| (f64::from(under[i]) + a * d(i) - f64::from(new[i])).abs() <= 2.0);
    agrees.then_some(a)
}

/// Canvas row of `db` on the product layout, and its pixel row.
fn pixel_row(db: f64) -> i64 {
    row(&layout(), db).floor() as i64
}

/// The preview curve's dB at pixel column `c` for `look`'s band.
fn curve_db(look: Option<Look>, c: i64) -> f64 {
    let Some(Look::Curve { band, .. }) = look else {
        panic!("a preview curve: {look:?}");
    };
    BandResponse::new(&band).db(layout().freq_of_x(c as f64))
}

/// The pointer's pixel column for `look`.
fn pointer_column(look: Option<Look>) -> i64 {
    match look {
        Some(Look::Curve { pointer, .. }) => pointer.x.floor() as i64,
        _ => panic!("a preview curve: {look:?}"),
    }
}

/// The row halfway between the 0 dB row and the preview curve at column `c` (inside a Dip's
/// fill).
fn inside_fill(look: Option<Look>, c: i64) -> i64 {
    let (y0, yc) = (row(&layout(), 0.0), row(&layout(), curve_db(look, c)));
    ((y0 + yc) / 2.0).floor() as i64
}

/// The ghost is an opaque rounded square 12 × 12, radius 4, `--c-ink-2` (dark
/// `#B1B1B1`, light `#5D5469`), no edge, no number, centred on the summed curve at the pointer's
/// column — the same with no bands and with a band selected. With the pointer on the summed
/// curve the hover model gives the ghost; what it adds to the frame outside its creation-shape
/// mark's block (28 × 18 at the ghost's centre as drawn + (9, −25), [`ghost_mark`]) covers exactly
/// 12 × 12 pixels around the curve's point there, and the block is drawn 3 px clear of the
/// square with the shape's mark in it; its straight edges are `--c-ink-2` from 4 px in (rows
/// 0 and 11 from column 4 to 7, and the columns alike), its corner pixels are not, and its ink
/// sums to the rounded square's area (radius 4).
#[test]
fn preview_ghost() {
    let l = layout();
    let x = l.pointer_x_of_freq(5000.0);
    for (mode, ink_2) in [(Mode::Dark, 0xB1B1B1), (Mode::Light, 0x5D5469)] {
        let mut blocks = Vec::new();
        for (bands, selected) in [(&[][..], &[][..]), (&[bell(100.0, 6.0)][..], &[0u8][..])] {
            let db: f64 = bands
                .iter()
                .map(|b| BandResponse::new(&b.params).db(l.freq_of_x(x)))
                .sum();
            let at = iced::Point::new(x as f32, l.y_of_db(db) as f32);
            let s = scene(bands, selected, at);
            let look = look_of(&s);
            let Some(Look::Ghost { centre, .. }) = look else {
                panic!("{mode:?} {selected:?}: the ghost on the summed curve: {look:?}");
            };
            let (on, off) = shots(&s, mode);
            // The ghost's mark beside it (no hover box here): its block is left out of the
            // square's extent and checked below.
            let mark = ghost_mark(&l, look, None).expect("the ghost's mark");
            let b = mark.block;
            let in_block = |(x, y): (i64, i64)| {
                (b.x as i64..(b.x + b.width) as i64).contains(&x)
                    && (b.y as i64..(b.y + b.height) as i64).contains(&y)
            };
            let all_changed: Vec<(i64, i64)> = (0..i64::from(on.height))
                .flat_map(|y| (0..i64::from(on.width)).map(move |x| (x, y)))
                .filter(|&p| px(&on, p) != px(&off, p))
                .collect();
            let changed: Vec<(i64, i64)> = all_changed
                .iter()
                .copied()
                .filter(|&p| !in_block(p))
                .collect();
            let xs = changed.iter().map(|p| p.0);
            let ys = changed.iter().map(|p| p.1);
            let (x0, x1) = (xs.clone().min().unwrap(), xs.max().unwrap());
            let (y0, y1) = (ys.clone().min().unwrap(), ys.max().unwrap());
            assert_eq!((x1 - x0 + 1, y1 - y0 + 1), (12, 12), "{mode:?}: 12 × 12");
            // The block starts 3 px clear of the square (columns x1 + 1 … x1 + 3 free) and its top
            // is 25 px above the square's centre, 19 above its top row; it is drawn: the mark's
            // ink is there.
            assert_eq!(
                (b.x as i64, b.y as i64),
                (x1 + 4, y0 - 19),
                "{mode:?}: the block"
            );
            assert!(
                all_changed.iter().any(|&p| in_block(p)),
                "{mode:?}: the block is drawn"
            );
            let m = mark.mark;
            let mark_ink = (m.y as i64..(m.y + m.height) as i64)
                .flat_map(|y| (m.x as i64..(m.x + m.width) as i64).map(move |x| (x, y)))
                .filter(|&p| px(&on, p) == rgb(ink_2))
                .count();
            assert!(mark_ink > 0, "{mode:?}: the shape's mark in --c-ink-2");
            let mid = |a: i64, b: i64| (a + b + 1) as f64 / 2.0;
            let (cx, cy) = (centre.x + PIXEL_CENTRE, row(&l, db));
            assert!(
                (mid(x0, x1) - cx).abs() <= 0.5 && (mid(y0, y1) - cy).abs() <= 0.5,
                "{mode:?}: centred on ({cx}, {cy}): {x0}…{x1} × {y0}…{y1}"
            );
            let ink = |dx: i64, dy: i64| px(&on, (x0 + dx, y0 + dy)) == rgb(ink_2);
            for i in 4..8 {
                for j in 0..12 {
                    assert!(
                        ink(i, j) && ink(j, i),
                        "{mode:?}: ink at ({i}, {j}) / ({j}, {i})"
                    );
                }
            }
            for (dx, dy) in [(0, 0), (11, 0), (0, 11), (11, 11)] {
                assert!(!ink(dx, dy), "{mode:?}: the corner ({dx}, {dy}) is rounded");
            }
            // Its ink in all: the area of a 12 × 12 square with corners of radius 4,
            // 144 − (4 − π) 16 = 130.27 px (radius 3: 136.3, radius 5: 122.5).
            let area: f64 = (0..12)
                .flat_map(|j| (0..12).map(move |i| (x0 + i, y0 + j)))
                .map(|p| blend(px(&on, p), px(&off, p), rgb(ink_2)).expect("ink_2 blended"))
                .sum();
            assert!((area - 130.27).abs() <= 1.5, "{mode:?}: area {area}");
            let block: Vec<Rgb> = (0..12)
                .flat_map(|j| (0..12).map(move |i| (x0 + i, y0 + j)))
                .map(|p| px(&on, p))
                .collect();
            blocks.push(block);
        }
        // The middle 4 × 12 cross is opaque: the same pixels with no band and with B1 selected.
        let cross = |b: &[Rgb]| -> Vec<Rgb> {
            (0..144)
                .filter(|k| (4..8).contains(&(k % 12)) || (4..8).contains(&(k / 12)))
                .map(|k| b[k])
                .collect()
        };
        assert_eq!(
            cross(&blocks[0]),
            cross(&blocks[1]),
            "{mode:?}: every state"
        );
    }
}

/// The pixels of `r` (window px, whole edges).
fn pixels(r: Rectangle) -> Vec<(i64, i64)> {
    (r.y as i64..(r.y + r.height) as i64)
        .flat_map(|y| (r.x as i64..(r.x + r.width) as i64).map(move |x| (x, y)))
        .collect()
}

/// With the ghost inside a band's hover disc its hover box shows above the node, and the ghost's
/// row (on the node's, 14 columns right of a Bell 1 kHz +6 dB) is below the box's middle row: the
/// mark goes below the ghost — its block drawn at the ghost's centre as drawn + (9, +7), its
/// shape's mark (a Bell's) at + (13, +10) — and nothing of it at + (9, −25), where it stands with
/// no box. The block's place follows the box through the display (`plot_layers`), not a literal.
#[test]
fn ghost_mark_below_the_ghost_while_a_box_shows_above() {
    let l = layout();
    let b1 = bell(1000.0, 6.0);
    let x = l.x_of_freq(1000.0).round() + 14.0;
    let db = BandResponse::new(&b1.params).db(l.freq_of_x(x));
    let at = iced::Point::new(x as f32, l.y_of_db(db) as f32);
    let s = scene(&[b1], &[], at);
    let hover = s.app().state().hover.expect("a hover");
    assert_eq!(hover.band, BandId::new(0), "B1's hover with the ghost");
    let look = look_of(&s);
    let Some(Look::Ghost { centre, shape }) = look else {
        panic!("the ghost inside B1's hover disc: {look:?}");
    };
    assert_eq!(shape, Shape::Bell);
    let g = ghost_centre(centre);
    let rect = |dx: f32, dy: f32, w: f32, h: f32| {
        Rectangle::new(iced::Point::new(g.x + dx, g.y + dy), Size::new(w, h))
    };
    let (below, mark, above) = (
        rect(9.0, 7.0, 28.0, 18.0),
        rect(13.0, 10.0, 20.0, 12.0),
        rect(9.0, -25.0, 28.0, 18.0),
    );
    for (mode, ink_2) in [(Mode::Dark, 0xB1B1B1), (Mode::Light, 0x5D5469)] {
        let (on, off) = shots(&s, mode);
        let changed = |r: Rectangle| pixels(r).into_iter().filter(|&p| px(&on, p) != px(&off, p));
        assert!(changed(below).count() > 0, "{mode:?}: the block below");
        let ink = pixels(mark)
            .into_iter()
            .filter(|&p| px(&on, p) == rgb(ink_2));
        assert!(ink.count() > 0, "{mode:?}: the mark below");
        assert_eq!(changed(above).count(), 0, "{mode:?}: nothing above");
    }
}

/// The ghost and its creation-shape mark lie outside the bypass's dimmed group: with the empty
/// display (the summed curve on the 0 dB row either way) and the pointer on the curve at 5 kHz,
/// every pixel of the mark's block is the same bypassed and not, and the block is drawn (it
/// differs from the frame without the preview).
#[test]
fn ghost_mark_full_strength_while_bypassed() {
    let l = layout();
    let x = l.pointer_x_of_freq(5000.0).round();
    let at = iced::Point::new(x as f32, l.y_of_db(0.0) as f32);
    let plain = scene(&[], &[], at);
    let mut bypassed = plain.clone();
    bypassed.state.snapshot.output.bypass = true;
    let look = look_of(&plain);
    assert!(
        matches!(look, Some(Look::Ghost { .. })),
        "a ghost: {look:?}"
    );
    let b = ghost_mark(&l, look, None).expect("the ghost's mark").block;
    let block: Vec<(i64, i64)> = (b.y as i64..(b.y + b.height) as i64)
        .flat_map(|y| (b.x as i64..(b.x + b.width) as i64).map(move |x| (x, y)))
        .collect();
    for mode in [Mode::Dark, Mode::Light] {
        let (on, off) = shots(&plain, mode);
        let (on_bypassed, _) = shots(&bypassed, mode);
        let drawn = block.iter().filter(|&&p| px(&on, p) != px(&off, p)).count();
        assert!(drawn > 0, "{mode:?}: the block is drawn");
        for &p in &block {
            assert_eq!(px(&on_bypassed, p), px(&on, p), "{mode:?}: {p:?} bypassed");
        }
    }
}

/// The point on the summed curve 14 columns right of a Bell 1 kHz +6 dB's node — inside its hover
/// disc, the ghost's row below the box's middle row (as
/// `ghost_mark_below_the_ghost_while_a_box_shows_above`) — and that band.
fn near_b1() -> (iced::Point, BandSlot) {
    let l = layout();
    let b1 = bell(1000.0, 6.0);
    let x = l.x_of_freq(1000.0).round() + 14.0;
    let db = BandResponse::new(&b1.params).db(l.freq_of_x(x));
    (iced::Point::new(x as f32, l.y_of_db(db) as f32), b1)
}

/// The ghost's three block places in `scene` (its app's hover): above (+9, −25), below (+9, +7)
/// and flipped above (−37, −25) from its centre as drawn, and the ghost's shape.
fn places(scene: &Scene) -> ([Rectangle; 3], Shape) {
    let look = look_of(scene);
    let Some(Look::Ghost { centre, shape }) = look else {
        panic!("a ghost: {look:?}");
    };
    let g = ghost_centre(centre);
    let at = |dx: f32, dy: f32| Rectangle::new(iced::Point::new(g.x + dx, g.y + dy), CMARK);
    ([at(9.0, -25.0), at(9.0, 7.0), at(-37.0, -25.0)], shape)
}

/// The block's size (28 × 18).
const CMARK: Size = Size::new(28.0, 18.0);

/// The mark's 20 × 12 box in `block` (4 px in, 3 px down).
fn mark_in(block: Rectangle) -> Rectangle {
    Rectangle::new(
        iced::Point::new(block.x + 4.0, block.y + 3.0),
        Size::new(20.0, 12.0),
    )
}

/// With the Help menu's previews switched off (the menu's switch, as `help-menu-open` turns it)
/// the pointer on the summed curve draws no ghost and no mark (`display_of` drops the hover's
/// preview; the state's hover keeps it): no pixel of the ghost's square or of either block place
/// differs from the frame with no preview; with the previews on the same point draws the mark
/// above.
#[test]
fn ghost_mark_none_with_the_previews_off() {
    use crate::backend::DisplaySwitch;
    use crate::model::state::Preview;
    use crate::scenes::Step;
    let l = layout();
    let x = l.pointer_x_of_freq(5000.0).round();
    let at = iced::Point::new(x as f32, l.y_of_db(0.0) as f32);
    let plain = scene(&[], &[], at);
    let mut off = plain.clone();
    off.state.steps = vec![Step::HelpSwitch(DisplaySwitch::Previews)];
    let app = off.app();
    assert!(!app.state().switches.previews, "the previews off");
    let hover = app.state().hover.expect("a hover");
    assert!(
        matches!(hover.preview, Some(Preview::Curve { .. })),
        "{hover:?}"
    );
    let display = crate::graph::display_of(app.state());
    assert_eq!(display.hover.and_then(|h| h.preview), None);
    let ([above, below, _], _) = places(&plain);
    let square = Rectangle::new(
        iced::Point::new(above.x - 15.0, above.y + 19.0),
        Size::new(12.0, 12.0),
    );
    for mode in [Mode::Dark, Mode::Light] {
        let (on, bare) = shots(&plain, mode);
        let shot = render_in(&off, Backend::TinySkia, mode).expect("render");
        let differs = |r: Rectangle| {
            pixels(r)
                .into_iter()
                .filter(|&p| px(&shot, p) != px(&bare, p))
        };
        for r in [square, above, below] {
            assert_eq!(differs(r).count(), 0, "{mode:?}: nothing at {r:?}");
        }
        let marked = pixels(above)
            .into_iter()
            .filter(|&p| px(&on, p) != px(&bare, p));
        assert!(
            marked.count() > 0,
            "{mode:?}: the previews on draw the mark"
        );
    }
}

/// With the Help menu's parameter box switched off no box shows, so with the ghost inside B1's
/// hover disc (where the box would put the mark below) the mark stands above the ghost: its block
/// drawn at + (9, −25) with the Bell's mark at + (13, −22), nothing of it at + (9, +7).
#[test]
fn ghost_mark_above_with_the_box_off() {
    use crate::backend::DisplaySwitch;
    use crate::scenes::Step;
    let (at, b1) = near_b1();
    let mut s = scene(&[b1], &[], at);
    s.state.steps = vec![Step::HelpSwitch(DisplaySwitch::ParamBox)];
    let app = s.app();
    assert!(!app.state().switches.param_box, "the box off");
    assert!(app.param_display().is_none(), "no box");
    assert_eq!(app.state().hover.and_then(|h| h.band), BandId::new(0));
    let ([above, below, _], shape) = places(&s);
    assert_eq!(shape, Shape::Bell);
    for (mode, ink_2) in [(Mode::Dark, 0xB1B1B1), (Mode::Light, 0x5D5469)] {
        let (on, bare) = shots(&s, mode);
        let changed = |r: Rectangle| {
            pixels(r)
                .into_iter()
                .filter(|&p| px(&on, p) != px(&bare, p))
        };
        assert!(changed(above).count() > 0, "{mode:?}: the block above");
        let ink = pixels(mark_in(above))
            .into_iter()
            .filter(|&p| px(&on, p) == rgb(ink_2));
        assert!(ink.count() > 0, "{mode:?}: the mark above");
        assert_eq!(changed(below).count(), 0, "{mode:?}: nothing below");
    }
}

/// The flipped place rendered: the pointer on the summed curve 2 columns left of the plot's right
/// edge — the ghost's centre as drawn past x 1058, where the block's right edge at + 9 would pass
/// W − 92 — puts the block at the ghost's x − 37 with the shape's mark at x − 33, and nothing of
/// it at + 9.
#[test]
fn ghost_mark_flipped_at_the_right_edge() {
    let l = layout();
    let x = l.plot_right().floor() - 2.0;
    let at = iced::Point::new(x as f32, l.y_of_db(0.0) as f32);
    let s = scene(&[], &[], at);
    let ([above, _, flipped], _) = places(&s);
    assert!(
        above.x - 9.0 > 1058.0,
        "the ghost at x {} flips",
        above.x - 9.0
    );
    assert_eq!(
        ghost_mark(&l, look_of(&s), None).map(|m| m.block),
        Some(flipped)
    );
    for (mode, ink_2) in [(Mode::Dark, 0xB1B1B1), (Mode::Light, 0x5D5469)] {
        let (on, bare) = shots(&s, mode);
        let changed = |r: Rectangle| {
            pixels(r)
                .into_iter()
                .filter(|&p| px(&on, p) != px(&bare, p))
        };
        assert!(changed(flipped).count() > 0, "{mode:?}: the block flipped");
        let ink = pixels(mark_in(flipped))
            .into_iter()
            .filter(|&p| px(&on, p) == rgb(ink_2));
        assert!(ink.count() > 0, "{mode:?}: the mark flipped");
        let right = Rectangle {
            width: above.width.min(l.window().width - above.x),
            ..above
        };
        assert_eq!(changed(right).count(), 0, "{mode:?}: nothing at + 9");
    }
}

/// With bands 1 and 2 used, the preview is band 3's — its line tone
/// `#2FD27A` dark / `#127A40` light at the idle curve's α, its fill band 3's pop `#2FD27A`.
/// With nothing selected it is solid over a fill: inside the Dip's area (between 0 dB and the
/// curve) at the pointer's column the pop is blended in; above 0 dB and below the curve nothing
/// is. With B1 selected it is dashed (within ± 20 of the pointer two columns or more undrawn;
/// the dash's lengths are [`preview_dash`]'s), each drawn column's
/// strongest pixel band 3's line tone blended, and there is no fill.
#[test]
fn preview_curve_drawn() {
    for (mode, line) in [(Mode::Dark, 0x2FD27A), (Mode::Light, 0x127A40)] {
        let pop = 0x2FD27A;
        // No selection: solid, filled.
        let s = scene(&two_bands(), &[], background());
        let look = look_of(&s);
        assert!(
            matches!(look, Some(Look::Curve { dashed: false, .. })),
            "{look:?}"
        );
        let (on, off) = shots(&s, mode);
        let c = pointer_column(look);
        let p = (c, inside_fill(look, c));
        let a = blend(px(&on, p), px(&off, p), rgb(pop));
        assert!(
            a.is_some_and(|a| a > 0.1),
            "{mode:?}: band 3's pop at {p:?}: {a:?}"
        );
        let curve = pixel_row(curve_db(look, c));
        let zero = pixel_row(0.0);
        for q in [(c, zero - 3), (c, curve + 4)] {
            assert_eq!(px(&on, q), px(&off, q), "{mode:?}: no fill at {q:?}");
        }
        // B1 selected: dashed, no fill.
        let s = scene(&two_bands(), &[0], background());
        let look = look_of(&s);
        assert!(
            matches!(look, Some(Look::Curve { dashed: true, .. })),
            "{look:?}"
        );
        let (on, off) = shots(&s, mode);
        let c = pointer_column(look);
        let p = (c, inside_fill(look, c));
        assert_eq!(
            px(&on, p),
            px(&off, p),
            "{mode:?}: dashed: no fill at {p:?}"
        );
        // Its dash is `preview_dash`'s; here: undrawn columns near the pointer, the
        // drawn ones in band 3's line tone (each one's middle changed pixel, as e1 read it).
        let mut checked = [0, 0];
        for x in c - 20..=c + 20 {
            let r = pixel_row(curve_db(look, x));
            let drawn: Vec<(i64, i64)> = (r - 2..=r + 2)
                .map(|y| (x, y))
                .filter(|&q| px(&on, q) != px(&off, q))
                .collect();
            if let Some(&q) = drawn.get(drawn.len() / 2) {
                let a = blend(px(&on, q), px(&off, q), rgb(line));
                assert!(a.is_some(), "{mode:?}: band 3's line at {q:?}");
            }
            checked[usize::from(!drawn.is_empty())] += 1;
        }
        assert!(checked[0] >= 2 && checked[1] >= 20, "{mode:?}: {checked:?}");
    }
}

/// One preview layer alone, over black, on the product layout ([`layout`]): the curve
/// ([`draw_curve`]) or, `fill`, the no-selection fill ([`draw_fill`]) of `look` with `bands`.
struct Alone {
    look: Look,
    bands: Bands,
    fill: bool,
}

impl canvas::Program<()> for Alone {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: iced::Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(iced::Point::ORIGIN, bounds.size(), Color::BLACK);
        let draw = if self.fill { draw_fill } else { draw_curve };
        draw(&mut frame, &layout(), Some(self.look), &self.bands, 1.0);
        vec![frame.into_geometry()]
    }
}

/// `layer` drawn alone ([`Alone`]) in the dark mode at UI scale `scale`, the window
/// [`REFERENCE_SIZE`] (so each logical px is `scale` pixels).
fn alone(layer: Alone, scale: f32) -> Rendered {
    let element: iced::Element<'_, ()> = canvas::Canvas::new(layer)
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .into();
    render_element(element, REFERENCE_SIZE, scale, Backend::TinySkia).expect("render")
}

/// The share of `colour` (its strongest channel) in pixel `p` of a layer drawn over black.
fn share(r: &Rendered, p: (i64, i64), colour: Color) -> f64 {
    let peak = f64::from(colour.r.max(colour.g).max(colour.b)) * 255.0;
    f64::from(px(r, p).into_iter().max().unwrap_or(0)) / peak
}

/// The preview's extent ("x 0 … W"; the fade along the
/// skirts is look; retires L-b2-7, L-b3-11 and e1's interim fill test): the preview of the empty
/// display at the background point (band 1's Bell at 5 kHz / −6.1 dB) has one strength along
/// the whole curve. Its curve drawn alone over black: in each probe column (dx 0, ± 59, ± 118,
/// − 300 from the pointer's column — 59 and 118 the old fade's half and end) its ink summed down
/// the column, per px of the 1.5 px stroke's cross-section there (1.5 √(1 + s²), s the curve's
/// slope), is the α at dx 0 ± 0.04 (the old fade gave 0.5 × at 59 and 0 at 118). Its fill
/// drawn alone: the α at the pixel row halfway between 0 dB and the curve (3 px apart or more)
/// is `--op-fill-hover` (0.15, dark) ± 0.006 in every probe column (the interim fill was 0.075
/// at 59, none at 118).
#[test]
fn preview_extent() {
    let look = look_of(&scene(&[], &[], background()));
    let Some(
        look @ Look::Curve {
            band,
            dashed: false,
            ..
        },
    ) = look
    else {
        panic!("a solid preview curve: {look:?}");
    };
    let (l, bands, c) = (layout(), Bands::default(), pointer_column(Some(look)));
    let probes = [0, 59, -59, 118, -118, -300].map(|dx| c + dx);
    assert!(
        (probes.iter()).all(|&x| (0..l.plot().width as i64).contains(&x)),
        "every probe on the plot: {probes:?}"
    );
    // The curve's canvas row at column x (its pixel centre at x + 0.5, as `curve` strokes it).
    let response = BandResponse::new(&band);
    let y = |x: f64| row(&l, response.db(l.freq_of_x(x)));
    let curve = alone(
        Alone {
            look,
            bands,
            fill: false,
        },
        1.0,
    );
    let tone = theme::in_mode(Mode::Dark, || line(0));
    let strength = |x: i64| -> f64 {
        let r = y(x as f64).floor() as i64;
        let ink: f64 = (r - 6..=r + 6).map(|r| share(&curve, (x, r), tone)).sum();
        let slope = y(x as f64 + 0.5) - y(x as f64 - 0.5);
        ink / (f64::from(CURVE_PX) * slope.hypot(1.0))
    };
    let at_0 = strength(c);
    let got: Vec<(i64, f64)> = probes.iter().map(|&x| (x - c, strength(x))).collect();
    println!("preview_extent: the curve's α by dx {got:?}");
    assert!(at_0 > 0.5, "the curve at the pointer: {at_0}");
    for &(dx, a) in &got {
        assert!(
            (a - at_0).abs() <= 0.04,
            "dx {dx}: the curve's α {a}, at the pointer {at_0}"
        );
    }
    let fill = alone(
        Alone {
            look,
            bands,
            fill: true,
        },
        1.0,
    );
    let pop = theme::in_mode(Mode::Dark, || fill_colour(0));
    for &x in &probes {
        let (y0, yc) = (row(&l, 0.0), y(x as f64));
        assert!(
            (yc - y0).abs() >= 3.0,
            "column {x}: a fill 3 px deep or more ({y0} … {yc})"
        );
        let a = share(&fill, (x, ((y0 + yc) / 2.0).floor() as i64), pop);
        assert!(
            (a - 0.15).abs() <= 0.006,
            "column {x} (dx {}): the fill's α {a}, want 0.15",
            x - c
        );
    }
}

/// The preview's dash beside the level meter (`--dash-preview` 6 5 along the path from the
/// curve's start, drawn 7.5 / 3.5 with round caps; a cut end square; the period and direction
/// are look; retires L-b2-6 and L-b3-8): a flat preview (a Bell at 0 dB) drawn alone, dashed, at
/// UI scale 4 (one logical px = 4 pixels), read along the stroke's middle pixel row (lit: more
/// than half the tone's α). The meter's tracks lie under the 0 dB row at x 6 … 14 and 15 … 23
/// (8 columns each) and the curves hide every stroke on their columns: the first run goes from
/// the plot's left edge x 0 (cut there, square) to the left track's first column x 6 (the dash
/// itself runs to 6.75); no pixel of the middle row on the tracks' columns holds any ink but in
/// the half pixel inside each track's edge (x 6 … 6.5, 13.5 … 14, 15 … 15.5, 22.5 … 23), where
/// the mask fades over 1 px centred on the edge; the
/// k-th dash's run from 11k − 0.75 to 11k + 6.75 — 7.5 on, 3.5 off — each end ± 0.5 px, for 20
/// dashes from k 3, the first wholly right of x 23. Their round caps: over x 11k − 0.75 … − 0.5
/// (the cap's outer third) the pixel row 0.5 … 0.75 px off the middle holds less than a quarter
/// of the tone (a square cap fills it), where the dash's body (x 11k + 3) fills it.
#[test]
fn preview_dash_cut_by_the_meter_tracks() {
    const SCALE: f64 = 4.0;
    let l = layout();
    assert_eq!(l.plot().x, 0.0, "the plot from the window's left edge");
    let tracks = l.meter_tracks().map(|r| (r.x, r.width));
    assert_eq!(tracks, [(6.0, 8.0), (15.0, 8.0)], "the tracks' columns");
    let flat = bell(1000.0, 0.0).params;
    let look = Look::Curve {
        band: flat,
        pointer: crate::graph::geometry::Point::new(600.0, 100.0),
        dashed: true,
    };
    let bands = Bands::default();
    let r = alone(
        Alone {
            look,
            bands,
            fill: false,
        },
        SCALE as f32,
    );
    let tone = theme::in_mode(Mode::Dark, || line(0));
    let ink = |x: i64, y: i64| share(&r, (x, y), tone) / f64::from(tone.a);
    // The stroke's middle (canvas row of 0 dB) in pixels: a whole pixel edge at scale 4.
    let mid = row(&l, 0.0) * SCALE;
    assert_eq!(mid.fract(), 0.0, "the middle on a pixel edge: {mid}");
    let (middle, outer) = (mid as i64, mid as i64 + 2);
    let px_of = |x: f64| (x * SCALE).round() as i64;
    // No ink on the tracks' columns, on the middle row, but the half pixel inside each edge
    // where the mask's 1 px ramp is centred.
    for (x0, x1) in [(6.5, 13.5), (15.5, 22.5)] {
        for x in px_of(x0)..px_of(x1) {
            let on = ink(x, middle);
            assert!(on == 0.0, "ink {on} at pixel {x} on the tracks' columns");
        }
    }
    // The lit runs along the middle row, as (first, last + 1) pixel x.
    let end = px_of(11.0 * 23.0);
    let mut runs: Vec<(i64, i64)> = Vec::new();
    for x in px_of(0.0)..end {
        if ink(x, middle) > 0.5 {
            match runs.last_mut() {
                Some((_, b)) if *b == x => *b = x + 1,
                _ => runs.push((x, x + 1)),
            }
        }
    }
    let near = |got: i64, want: f64| (got - px_of(want)).abs() <= (0.5 * SCALE) as i64;
    assert!(
        !runs.is_empty() && runs[0].0 == px_of(0.0) && near(runs[0].1, 6.0),
        "the first run, cut at x 0 and at x 6: {:?}",
        &runs[..runs.len().min(3)]
    );
    let dashes: Vec<(i64, i64)> = runs
        .iter()
        .copied()
        .filter(|&(a, _)| a > px_of(23.0))
        .collect();
    assert!(dashes.len() >= 20, "20 dashes right of x 23: {dashes:?}");
    for (k, &(a, b)) in (3..).zip(dashes.iter().take(20)) {
        let start = 11.0 * f64::from(k) - 0.75;
        assert!(
            near(a, start) && near(b, start + 7.5),
            "dash {k}: lit {a} … {b}, want {} … {}",
            px_of(start),
            px_of(start + 7.5)
        );
        // Round caps: the outer row near the cap's tip is nearly empty; the body fills it.
        let cap = ink(px_of(start), outer);
        let body = ink(px_of(start + 3.75), outer);
        assert!(cap < 0.25 && body > 0.9, "dash {k}: cap {cap}, body {body}");
    }
    let cut = ink(px_of(0.0), outer);
    assert!(cut > 0.9, "the cut end at x 0 is square: {cut}");
}

/// The app on a recording backend holding `bands`, with the shell's loop state (a live
/// interface cache kept across frames, as the plug-in's window keeps it).
struct Shell {
    app: SauceApp,
    mock: MockBackend,
    renderer: Renderer,
    cache: Cache,
    cursor: mouse::Cursor,
}

impl Shell {
    fn new(bands: &[BandSlot]) -> Self {
        let mock = MockBackend::new(snapshot(bands));
        let mut app = SauceApp::with_regions(Arc::new(mock.clone()), &Regions::PRODUCT);
        app.update(crate::app::Message::Resized(REFERENCE_SIZE));
        let renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
            theme::FONT,
            Pixels(16.0),
            Some("tiny-skia"),
        ))
        .expect("headless tiny-skia renderer");
        Shell {
            app,
            mock,
            renderer,
            cache: Cache::default(),
            cursor: mouse::Cursor::Unavailable,
        }
    }

    /// One shell pass over `events`: build, update, keep the cache, give every message to the
    /// app; returns how many it published.
    fn pass(&mut self, events: &[Event]) -> usize {
        let cache = std::mem::take(&mut self.cache);
        let mut ui =
            UserInterface::build(self.app.view(), REFERENCE_SIZE, cache, &mut self.renderer);
        let mut messages = Vec::new();
        let r = &mut self.renderer;
        let _ = ui.update(events, self.cursor, r, &mut clipboard::Null, &mut messages);
        self.cache = ui.into_cache();
        let n = messages.len();
        for message in messages {
            self.app.update(message);
        }
        n
    }

    fn move_to(&mut self, p: iced::Point) {
        self.cursor = mouse::Cursor::Available(p);
        let _ = self.pass(&[Event::Mouse(mouse::Event::CursorMoved { position: p })]);
    }

    /// The next frame: the shell's redraw passes until one publishes nothing (a host change
    /// replays the resting pointer's move first), then `draw` and a screenshot.
    fn frame(&mut self) -> Rendered {
        let redraw = [Event::Window(window::Event::RedrawRequested(
            std::time::Instant::now(),
        ))];
        for _ in 0..3 {
            if self.pass(&redraw) == 0 {
                break;
            }
        }
        let cache = std::mem::take(&mut self.cache);
        let mut ui =
            UserInterface::build(self.app.view(), REFERENCE_SIZE, cache, &mut self.renderer);
        let mut messages = Vec::new();
        let r = &mut self.renderer;
        let _ = ui.update(&redraw, self.cursor, r, &mut clipboard::Null, &mut messages);
        assert!(messages.is_empty(), "a settled redraw publishes nothing");
        let theme = Theme::Dark;
        let base = theme.base();
        let style = Style {
            text_color: base.text_color,
        };
        ui.draw(&mut self.renderer, &theme, &style, self.cursor);
        let size = REFERENCE_SIZE;
        let rgba = self.renderer.screenshot(
            Size::new(size.width as u32, size.height as u32),
            1.0,
            base.background_color,
        );
        self.cache = ui.into_cache();
        Rendered {
            width: size.width as u32,
            height: size.height as u32,
            rgba,
        }
    }
}

/// The preview's colour ("its colour changes at once when the lowest free band changes"; "with
/// the preview, at once"): the preview shown at the background point with bands 1 and 2 used is
/// band 3's (its fill band 3's pop `#2FD27A`); after a creation (band 3 used) the next frame's
/// is band 4's (`#B07CFF`), after a delete (band 2 freed) the next frame's band 2's
/// (`#FF8A3D`) — the preview's caches clear under its condition, which a band change sets. The
/// fill goes with the preview and comes back with it in the same frame as its curve (the Help
/// menu's previews switched off and on).
#[test]
fn preview_colour_follows_the_next_free_band_at_once() {
    theme::in_mode(Mode::Dark, || {
        let mut shell = Shell::new(&two_bands());
        shell.move_to(background());
        // The frame with the hover and no preview: what the preview is blended over.
        shell.app.state_mut().switches.previews = false;
        let bare = shell.frame();
        shell.app.state_mut().switches.previews = true;
        let look = |shell: &Shell| {
            let state = shell.app.state();
            let bands = Bands::new(&state.snapshot, &state.selection);
            hover::look(&bands, &layout(), state.hover)
        };
        let l = look(&shell);
        let c = pointer_column(l);
        let p = (c, inside_fill(l, c));
        let q = (c, pixel_row(curve_db(l, c)));
        let pop_at = |f: &Rendered, pop: u32| blend(px(f, p), px(&bare, p), rgb(pop));
        let shown = shell.frame();
        assert!(pop_at(&shown, 0x2FD27A).is_some(), "band 3's pop");
        let [b1, b2] = two_bands();
        // A creation: band 3 used (far left, so the pointer keeps its preview).
        shell
            .mock
            .host_replace(snapshot(&[b1, b2, bell(40.0, 3.0)]));
        shell.app.update(crate::app::Message::HostChanged);
        let f = shell.frame();
        assert_eq!(look(&shell), l, "the same preview");
        assert!(pop_at(&f, 0xB07CFF).is_some(), "band 4's pop at once");
        // A delete: band 2 freed.
        let mut freed = snapshot(&[b1, b2, bell(40.0, 3.0)]);
        freed.bands[1] = BandSlot::default();
        shell.mock.host_replace(freed);
        shell.app.update(crate::app::Message::HostChanged);
        let f = shell.frame();
        assert!(pop_at(&f, 0xFF8A3D).is_some(), "band 2's pop at once");
        // A-05: the fill goes and comes back with its curve, in the same frame.
        shell.app.state_mut().switches.previews = false;
        let gone = shell.frame();
        assert_ne!(px(&f, q), px(&bare, q), "the curve shown");
        assert_eq!(px(&gone, p), px(&bare, p), "the fill goes with the preview");
        assert_eq!(
            px(&gone, q),
            px(&bare, q),
            "the curve goes in the same frame"
        );
        shell.app.state_mut().switches.previews = true;
        let back = shell.frame();
        assert_eq!(
            [px(&back, p), px(&back, q)],
            [px(&f, p), px(&f, q)],
            "both back"
        );
    });
}
