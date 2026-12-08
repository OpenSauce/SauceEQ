//! The plot's one layer order,
//! the input routing of the two upper canvases (B3) and the caches (rule C).
//! Pixel tests render the product's `Stack` ([`element`]) on the product layout at the reference
//! window and take every point from its `Layout`.

use iced::advanced::clipboard;
use iced::advanced::renderer::{Headless, Style};
use iced::widget::canvas::Program;
use iced::{Color, Point, Size, mouse, window};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;
use sauceeq_dsp::band::{BandParams, Shape};

use super::{MarkLayers, ReadoutLayers};
use crate::backend::{BandSlot, DisplayRange, EqSnapshot};
use crate::graph::draw::grid::line_pixel;
#[cfg(feature = "render")]
use crate::graph::layout::FreqView;
use crate::graph::layout::Layout;
use crate::graph::{
    BackdropLayers, Cleared, Display, Graph, Layers, conditions, draw, element, geometry,
    scales_moved,
};
use crate::model::Selection;
use crate::model::state::LassoRect;
use crate::regions::Regions;

/// The layer order as the product draws it, ground up: (layer, canvas, cache). L5b's band fills —
/// selected and hovered alike — are one layer over L5a, in band order inside it
/// (`hovered_fill_in_band_order`). L5c is part e1's (the no-selection preview's fill). L11d is part e2a's during a creation drag and part e2b's beside the ghost. L12's texts are drawn by iced after every
/// geometry of the band canvas, the dots' numbers after canvas 3's, the readouts' texts after
/// canvas 4's.
const ORDER: [(&str, u8, &str); 23] = [
    ("L1", 1, "background"),
    ("L2", 1, "analyzer"),
    ("L3", 1, "grid"),
    ("L4a", 1, "traces"),
    ("L4b", 1, "traces"),
    ("L5a", 2, "fills"),
    ("L5b", 2, "fills"),
    ("L5c", 2, "preview_fill"),
    ("L6a", 2, "curves"),
    ("L6b", 2, "preview_curve"),
    ("L7", 2, "top"),
    ("L8", 2, "top"),
    ("L9", 2, "stems"),
    ("L10a", 2, "stems"),
    ("L10b", 2, "stems"),
    ("L10c", 2, "lasso"),
    ("L12", 2, "scales"),
    ("L11a", 3, "dots"),
    ("L11b", 3, "dots"),
    ("L11c", 3, "ghost"),
    ("L11d", 3, "ghost"),
    ("L13a", 4, "range"),
    ("L14", 4, "readout"),
];

/// Position of `layer` in [`ORDER`].
fn at(layer: &str) -> usize {
    ORDER
        .iter()
        .position(|e| e.0 == layer)
        .unwrap_or_else(|| panic!("{layer} is not in the order"))
}

/// Asserts `layers` lie in [`ORDER`] in the order given (ground up).
fn ascending(clause: &str, layers: &[&str]) {
    for w in layers.windows(2) {
        assert!(at(w[0]) < at(w[1]), "{clause}: {} under {}", w[0], w[1]);
    }
}

/// Every cache [`ORDER`] names is a cache of its canvas (the lasso is drawn uncached), so the list
/// names what the code holds.
#[test]
fn order_names_the_canvases_caches() {
    let none = Cleared::default();
    let band = Layers::default();
    let marks = MarkLayers::default();
    let readouts = ReadoutLayers::default();
    let names = |canvas: u8| -> Vec<&'static str> {
        match canvas {
            1 => vec!["background", "analyzer", "grid", "traces"],
            2 => band.caches(&none, false).iter().map(|c| c.0).collect(),
            3 => marks.caches(&none, false).iter().map(|c| c.0).collect(),
            _ => readouts.caches(&none).iter().map(|c| c.0).collect(),
        }
    };
    for (layer, canvas, cache) in ORDER {
        let held = names(canvas);
        assert!(
            cache == "lasso" || held.contains(&cache),
            "{layer}: canvas {canvas} holds no cache {cache} ({held:?})"
        );
    }
    // The canvases in the `Stack`'s order.
    assert!(ORDER.windows(2).all(|w| w[0].1 <= w[1].1));
}

/// The curves' order — fills, then band curves, then the summed curve, all under the
/// scales, the dots over the scales.
#[test]
fn curve_layers_draw_in_order() {
    ascending(
        "curve layers",
        &["L5a", "L5b", "L6a", "L8", "L12", "L11a", "L11b"],
    );
}

/// The curves sheet's layers in the plot's layer order: the fills (L5a, L5b), the band curves
/// (L6a), the preview's curve (L6b), the 0 dB line between them and the summed curve (L7, L8),
/// the scales over all of it (L12), the dots and the ghost over the scales (L11).
#[test]
fn curve_sheet_layers() {
    ascending(
        "curve sheet layers",
        &[
            "L5a", "L5b", "L6a", "L6b", "L7", "L8", "L9", "L10a", "L12", "L11a", "L11b", "L11c",
        ],
    );
    assert_eq!(ORDER[at("L6b")].2, "preview_curve");
    assert_eq!(ORDER[at("L11c")].1, 3, "the ghost in the marks canvas");
}

/// S1 the post area L2, S2 / S3 the traces L4a / L4b, S4 / S5 the solo veil and edges
/// L10a / L10b, S6 the lasso L10c — in that order, under the scales.
#[test]
fn analyzer_sheet_layers() {
    ascending(
        "analyzer sheet layers",
        &["L2", "L4a", "L4b", "L10a", "L10b", "L10c", "L12"],
    );
}

/// The lasso is L10c, over the stems and the solo picture, under the scales and every
/// dot.
#[test]
fn lasso_layer_order() {
    ascending(
        "lasso layer",
        &["L9", "L10b", "L10c", "L12", "L11a", "L11b"],
    );
}

/// A band slot.
pub(crate) fn slot(shape: Shape, freq_hz: f64, gain_db: f64) -> BandSlot {
    BandSlot {
        used: true,
        params: BandParams {
            freq_hz,
            gain_db,
            ..BandParams::default_for(shape)
        },
        solo: false,
    }
}

/// The display of `slots` (band index = position) at `range`, bands `selected` (bit `i`).
pub(crate) fn display_of(slots: &[BandSlot], range: DisplayRange, selected: u32) -> Display {
    let mut snapshot = EqSnapshot {
        display_range: range,
        ..EqSnapshot::default()
    };
    snapshot.bands[..slots.len()].copy_from_slice(slots);
    let mut bands = draw::Bands::new(&snapshot, &Selection::default());
    bands.selected = selected;
    Display {
        range,
        bands,
        ..Display::default()
    }
}

/// The product layout at the reference window and `range`.
fn layout(range: DisplayRange) -> Layout {
    geometry::product_layout(range)
}

/// A headless tiny-skia renderer (as `smoke_tests`).
fn renderer() -> iced::Renderer {
    crate::theme::load_fonts();
    let new = <iced::Renderer as Headless>::new(
        crate::theme::FONT,
        iced::Pixels(16.0),
        Some("tiny-skia"),
    );
    iced::futures::executor::block_on(new).expect("headless tiny-skia renderer")
}

/// One fresh frame of `display` through the product's four canvases ([`element`]).
fn frame(r: &mut iced::Renderer, display: Display) -> Vec<u8> {
    frames(r, &[display]).remove(0)
}

/// The frames of `displays` in turn through one live interface: the canvases' caches are kept
/// from frame to frame, as the plug-in's window keeps them.
fn frames(r: &mut iced::Renderer, displays: &[Display]) -> Vec<Vec<u8>> {
    let size = crate::scenes::REFERENCE_SIZE;
    let mut cache = Cache::default();
    let mut shots = Vec::new();
    for &display in displays {
        let root = element(Graph {
            display,
            spectra: None,
            regions: &Regions::PRODUCT,
        });
        let mut ui = UserInterface::build(root, size, std::mem::take(&mut cache), r);
        let redraw = [iced::Event::Window(window::Event::RedrawRequested(
            std::time::Instant::now(),
        ))];
        let none = mouse::Cursor::Unavailable;
        let _ = ui.update(&redraw, none, r, &mut clipboard::Null, &mut Vec::new());
        let style = Style {
            text_color: Color::WHITE,
        };
        ui.draw(r, &iced::Theme::Dark, &style, none);
        let pixels = Size::new(size.width as u32, size.height as u32);
        shots.push(r.screenshot(pixels, 1.0, Color::BLACK));
        cache = ui.into_cache();
    }
    shots
}

/// RGB at pixel (`x`, `y`) of a frame at the reference window.
fn px(rgba: &[u8], (x, y): (i32, i32)) -> [i32; 3] {
    let w = crate::scenes::REFERENCE_SIZE.width as i32;
    let i = ((y * w + x) * 4) as usize;
    [rgba[i], rgba[i + 1], rgba[i + 2]].map(i32::from)
}

/// `c` in 8-bit channels.
fn rgb(c: Color) -> [i32; 3] {
    let [r, g, b, _] = c.into_rgba8();
    [r, g, b].map(i32::from)
}

/// Whether `a` and `b` differ by at most `tol` on every channel.
fn near(a: [i32; 3], b: [i32; 3], tol: i32) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= tol)
}

/// The pixel under canvas point `p`.
fn pixel(p: Point) -> (i32, i32) {
    (p.x.floor() as i32, p.y.floor() as i32)
}

/// The layer order on a product render, pair by pair (the knock-out's tests are part b's):
/// L12 over L5, L11 over L12, L7 over L5, L8 over L7, L10 over L9, L11 over L10.
#[test]
fn plot_draw_order() {
    let mut r = renderer();
    let palette = crate::theme::palette();
    let range = DisplayRange::Db12;
    let l = layout(range);
    let empty = frame(&mut r, display_of(&[], range, 0));

    // L12 over L5: the "1k" label's ink in the empty plot (within 2 levels of `label_dim`) reads
    // the same under B1's selected fill, a Bell at 1 kHz −30 dB whose fill reaches the label row.
    let k = l
        .freq_labels()
        .find(|f| f.text == "1k")
        .expect("a 1k label");
    let label_box: Vec<(i32, i32)> = (-6..=6)
        .flat_map(|dy| (-12..=12).map(move |dx| (dx, dy)))
        .map(|(dx, dy)| (k.x as i32 + dx, k.centre_y as i32 + dy))
        .collect();
    let ink: Vec<_> = label_box
        .iter()
        .copied()
        .filter(|&p| near(px(&empty, p), rgb(palette.label_dim), 2))
        .collect();
    assert!(ink.len() >= 3, "{} ink pixels of 1k", ink.len());
    let cut = frame(
        &mut r,
        display_of(&[slot(Shape::Bell, 1000.0, -30.0)], range, 1),
    );
    let filled = label_box
        .iter()
        .filter(|&&p| !ink.contains(&p) && px(&cut, p) != px(&empty, p));
    assert!(filled.count() >= 20, "B1's fill reaches the 1k label's box");
    for &p in &ink {
        assert!(
            near(px(&cut, p), px(&empty, p), 1),
            "1k ink at {p:?} under the fill: {:?}, empty {:?}",
            px(&cut, p),
            px(&empty, p)
        );
    }

    // L11 over L12: a dot at rest on the second gain label's ink reads the dot alone — each label
    // ink pixel inside its body (±5 px of its centre) equals the same dot's pixel drawn where no
    // label is (1 kHz, +3 dB), and none keeps the label's colour.
    let g = l.db_labels().nth(1).expect("a second gain label");
    let at_label = BandParams {
        freq_hz: l.freq_of_x(g.x - 5.0),
        gain_db: l.db_of_y(g.centre_y),
        ..BandParams::default_for(Shape::Bell)
    };
    let plain = BandParams {
        freq_hz: 1000.0,
        gain_db: 3.0,
        ..at_label
    };
    let shot_of = |r: &mut iced::Renderer, p: BandParams| {
        let s = BandSlot {
            used: true,
            params: p,
            solo: false,
        };
        frame(r, display_of(&[s], range, 0))
    };
    let (on_label, alone) = (shot_of(&mut r, at_label), shot_of(&mut r, plain));
    let (c, c0) = (
        pixel(draw::nodes::centre(&at_label, &l)),
        pixel(draw::nodes::centre(&plain, &l)),
    );
    let body = (-5..=5).flat_map(|dy| (-5..=5).map(move |dx| (dx, dy)));
    let mut covered = 0;
    for (dx, dy) in body {
        let p = (c.0 + dx, c.1 + dy);
        if !near(px(&empty, p), rgb(palette.db_label), 12) {
            continue;
        }
        covered += 1;
        let q = (c0.0 + dx, c0.1 + dy);
        assert_eq!(px(&on_label, p), px(&alone, q), "gain-label ink at {p:?}");
    }
    assert!(
        covered >= 3,
        "{covered} gain-label ink pixels under the dot"
    );

    // L7 over L5: inside B1's selected fill (a Bell at 1 kHz +6 dB) both rows of the 0 dB line read
    // `grid_zero_db`, 15 columns right of 1 kHz; the fill tints the rows above them.
    let boost = frame(
        &mut r,
        display_of(&[slot(Shape::Bell, 1000.0, 6.0)], range, 1),
    );
    let x = l.x_of_freq(1000.0).floor() as i32 + 15;
    let zero = line_pixel(l.y_of_db(0.0)) as i32;
    for row in [zero, zero - 1] {
        assert!(
            near(px(&boost, (x, row)), rgb(palette.grid_zero_db), 1),
            "0 dB row {row} inside the fill: {:?}",
            px(&boost, (x, row))
        );
    }
    assert_ne!(px(&boost, (x, zero - 4)), px(&empty, (x, zero - 4)), "fill");

    // L8 over L7: at 40 Hz the summed curve lies on the 0 dB line and is drawn over it: no row of
    // the line reads `grid_zero_db`, the curve's centre row reads `sum_curve`.
    let x40 = l.x_of_freq(40.0).floor() as i32 + 2;
    for row in [zero, zero - 1] {
        assert!(
            !near(px(&boost, (x40, row)), rgb(palette.grid_zero_db), 3),
            "0 dB row {row} under the summed curve"
        );
    }
    let centre = (l.y_of_db(0.0) - 0.5).round() as i32;
    let sum =
        (centre - 1..=centre + 1).any(|y| near(px(&boost, (x40, y)), rgb(palette.sum_curve), 3));
    assert!(sum, "the summed curve's colour on the 0 dB line at 40 Hz");

    // L10 over L9: B1 soloed (Bell 1 kHz −6 dB, Q 8), B2 a selected Low Cut (its stem runs from
    // its dot on the 0 dB row down to its curve). B2 at 1.05 kHz lies inside the solo range; at
    // 150 Hz outside it, under the veil: its stem pixel 20 rows under its dot there is its stem
    // pixel inside the range composited under the veil (`--c-plot` at `solo_veil`).
    let solo_at = |r: &mut iced::Renderer, hz: f64| {
        let mut a = slot(Shape::Bell, 1000.0, -6.0);
        a.params.q = 8.0;
        a.solo = true;
        let b = slot(Shape::LowCut, hz, 0.0);
        (frame(r, display_of(&[a, b], range, 0b10)), b.params)
    };
    let (inside, b_in) = solo_at(&mut r, 1050.0);
    let (outside, b_out) = solo_at(&mut r, 150.0);
    let veil = Color {
        a: palette.solo_veil,
        ..palette.display_bg_mid
    };
    let under = |c: [i32; 3]| {
        let ch = |v: i32, k: f32| (v as f32 * (1.0 - veil.a) + k * 255.0 * veil.a).round() as i32;
        let k = [veil.r, veil.g, veil.b];
        [ch(c[0], k[0]), ch(c[1], k[1]), ch(c[2], k[2])]
    };
    let stem_px = |p: BandParams| {
        let c = pixel(draw::nodes::centre(&p, &l));
        (c.0, c.1 + 20)
    };
    let (si, so) = (stem_px(b_in), stem_px(b_out));
    let stem_in = px(&inside, si);
    let stem_out = px(&outside, so);
    let beside = px(&inside, (si.0 + 4, si.1));
    assert_ne!(
        stem_in, beside,
        "B2's stem drawn inside the range at {si:?}"
    );
    assert!(
        near(stem_out, under(stem_in), 2),
        "stem outside {stem_out:?}, inside {stem_in:?} under the veil {:?}",
        under(stem_in)
    );

    // L11 over L10: a lasso over B1's dot (at rest, 1 kHz +3 dB) leaves its body pixels as they
    // are; the lasso lightens the ground beside it.
    let dot = display_of(&[slot(Shape::Bell, 1000.0, 3.0)], range, 0);
    let c = draw::nodes::centre(&dot.bands.slots[0].params, &l);
    let lasso = LassoRect {
        x0: f64::from(c.x) - 60.0,
        y0: f64::from(c.y) - 40.0,
        x1: f64::from(c.x) + 60.0,
        y1: f64::from(c.y) + 40.0,
    };
    let held = frame(
        &mut r,
        Display {
            lasso: Some(lasso),
            ..dot
        },
    );
    let bare = frame(&mut r, dot);
    let c = pixel(c);
    for (dx, dy) in (-5..=5).flat_map(|dy| (-5..=5).map(move |dx| (dx, dy))) {
        let p = (c.0 + dx, c.1 + dy);
        assert_eq!(
            px(&held, p),
            px(&bare, p),
            "dot body at {p:?} under the lasso"
        );
    }
    let beside = (c.0 + 30, c.1 + 20);
    assert_ne!(px(&held, beside), px(&bare, beside), "the lasso drawn");
}

/// `ground` (8-bit) under `colour` at α `a`, rounded to 8 bits (one source-over step).
fn over(ground: [i32; 3], colour: Color, a: f32) -> [i32; 3] {
    let c = rgb(colour);
    let mix = |g: i32, p: i32| (g as f32 + (p - g) as f32 * a).round() as i32;
    [
        mix(ground[0], c[0]),
        mix(ground[1], c[1]),
        mix(ground[2], c[2]),
    ]
}

/// L5b: the band fills — selected and hovered alike — in band order. Two +9 dB Bells
/// (B1 at 400 Hz, B2 at 800 Hz) whose fills overlap between them; at the pixel half-way (log) between
/// their frequencies, 1.5 dB over 0 dB — inside both fills, clear of every curve — with B1 selected
/// and B2 hovered on its curve the colour is B2's hover fill over B1's selected fill over the
/// ground, and with B2 selected and B1 hovered it is B2's selected fill over B1's hover fill. Each
/// band's fill alone is checked at the pixel first (it lies inside both), and the wrong order is
/// shown to differ from the right one by more than the tolerance (the test can fail).
#[test]
fn hovered_fill_in_band_order() {
    use crate::model::{Hover, state::BandPart};
    use sauceeq_dsp::band::BandId;
    const TOL: i32 = 2;
    let mut r = renderer();
    let palette = crate::theme::palette();
    let range = DisplayRange::Db12;
    let l = layout(range);
    let (f1, f2) = (400.0, 800.0);
    let slots = [slot(Shape::Bell, f1, 9.0), slot(Shape::Bell, f2, 9.0)];
    let at = pixel(Point::new(
        l.x_of_freq((f1 * f2).sqrt()) as f32,
        l.y_of_db(1.5) as f32,
    ));
    let ground = px(&frame(&mut r, display_of(&[], range, 0)), at);
    let (sel, hov) = (palette.fill_selected, palette.fill_hover);
    let (pop1, pop2) = (palette.band_pop(0), palette.band_pop(1));
    let hovered = |band: u8, selected: u32| Display {
        hover: Some(Hover {
            band: Some(BandId::new(band).expect("id")),
            part: BandPart::Curve,
            ..Hover::default()
        }),
        ..display_of(&slots, range, selected)
    };
    // Each fill alone reaches the pixel: B1 selected, B2 selected.
    for (selected, pop) in [(1, pop1), (2, pop2)] {
        let got = px(&frame(&mut r, display_of(&slots, range, selected)), at);
        let want = over(ground, pop, sel);
        assert!(
            near(got, want, TOL),
            "selection {selected:#b} alone at {at:?}: {got:?}, want {want:?}"
        );
    }
    for (what, display, want, wrong) in [
        (
            "B1 selected, B2 hovered",
            hovered(1, 1),
            over(over(ground, pop1, sel), pop2, hov),
            over(over(ground, pop2, hov), pop1, sel),
        ),
        (
            "B2 selected, B1 hovered",
            hovered(0, 2),
            over(over(ground, pop1, hov), pop2, sel),
            over(over(ground, pop2, sel), pop1, hov),
        ),
    ] {
        assert!(
            !near(want, wrong, TOL),
            "{what}: the two orders are told apart ({want:?} vs {wrong:?})"
        );
        let got = px(&frame(&mut r, display), at);
        assert!(
            near(got, want, TOL),
            "{what} at {at:?}: {got:?}, want {want:?} (the other order {wrong:?})"
        );
    }
}

/// Which named caches of every canvas `last` → `now` clears: (band canvas, marks, readouts).
pub(crate) fn cleared_names(last: &Display, now: &Display) -> [Vec<&'static str>; 3] {
    let c = conditions(last, now);
    let (band, marks, readouts) = (
        Layers::default(),
        MarkLayers::default(),
        ReadoutLayers::default(),
    );
    let on = |v: &[(&'static str, &iced::widget::canvas::Cache, bool)]| -> Vec<&'static str> {
        v.iter().filter(|e| e.2).map(|e| e.0).collect()
    };
    [
        on(&band.caches(&c, scales_moved(last, now))),
        on(&marks.caches(&c, scales_moved(last, now))),
        on(&readouts.caches(&c)),
    ]
}

// ---- Part b: the knock-out under a dot ----

/// The dark palette with every scale label's text in the plot's colour (`--c-plot`): on its
/// opaque plate such a text leaves no ink, so a render in it is "the same render with the label's
/// text not drawn" (the slice's tests) — every other colour is the dark one's.
static INKLESS: crate::theme::Palette = crate::theme::Palette {
    label_dim: crate::theme::DARK.display_bg_mid,
    db_label: crate::theme::DARK.display_bg_mid,
    scale_gray: crate::theme::DARK.display_bg_mid,
    ..crate::theme::DARK
};

/// [`frame`] with no scale label's text drawn ([`INKLESS`], put in place of the light palette).
fn frame_inkless(r: &mut iced::Renderer, display: Display) -> Vec<u8> {
    use crate::theme::{Mode, in_mode, with_light_palette};
    with_light_palette(&INKLESS, || in_mode(Mode::Light, || frame(r, display)))
}

/// The corners of pixel `(x, y)`'s square, canvas px.
fn corners((x, y): (i32, i32)) -> [Point; 4] {
    let (x, y) = (x as f32, y as f32);
    [(x, y), (x + 1.0, y), (x, y + 1.0), (x + 1.0, y + 1.0)].map(|(x, y)| Point::new(x, y))
}

/// Whether pixel `p`'s square lies wholly inside the disc of radius `r` about `c`.
fn wholly_in_disc(p: (i32, i32), c: Point, r: f32) -> bool {
    corners(p).iter().all(|q| q.distance(c) <= r)
}

/// Whether pixel `p`'s square lies wholly outside the disc of radius `r` about `c`.
fn wholly_outside_disc((x, y): (i32, i32), c: Point, r: f32) -> bool {
    let nearest = Point::new(
        c.x.clamp(x as f32, x as f32 + 1.0),
        c.y.clamp(y as f32, y as f32 + 1.0),
    );
    nearest.distance(c) > r
}

/// Whether point `q` lies inside the rounded rectangle `rect` of corner radius `radius`.
fn in_rounded(q: Point, rect: iced::Rectangle, radius: f32) -> bool {
    let (l, t, r, b) = (rect.x, rect.y, rect.x + rect.width, rect.y + rect.height);
    if q.x < l || q.x > r || q.y < t || q.y > b {
        return false;
    }
    let cx = q.x.clamp(l + radius, r - radius);
    let cy = q.y.clamp(t + radius, b - radius);
    q.distance(Point::new(cx, cy)) <= radius
}

/// Whether pixel `p`'s square lies wholly inside `plate`.
fn wholly_on_plate(p: (i32, i32), plate: draw::scales::Plate) -> bool {
    corners(p)
        .iter()
        .all(|&q| in_rounded(q, plate.rect, plate.radius))
}

/// The pixels whose squares meet `rect` (grown by one pixel).
fn pixels_about(rect: iced::Rectangle) -> impl Iterator<Item = (i32, i32)> {
    let (x0, y0) = (rect.x.floor() as i32 - 1, rect.y.floor() as i32 - 1);
    let (x1, y1) = (
        (rect.x + rect.width).ceil() as i32 + 1,
        (rect.y + rect.height).ceil() as i32 + 1,
    );
    (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| (x, y)))
}

/// The widest gain label on the product layout `l`, with its plate.
fn widest_gain_label(l: &Layout) -> (&'static str, draw::scales::Plate) {
    draw::scales::gain_labels(l)
        .map(|g| (g.text, g.plate))
        .max_by(|a, b| a.1.rect.width.total_cmp(&b.1.rect.width))
        .expect("a gain label on its plate")
}

/// A Bell whose node lies on canvas point `p` (its frequency and gain read back from `Layout`).
fn bell_at(l: &Layout, p: Point) -> BandSlot {
    slot(
        Shape::Bell,
        l.freq_of_x(f64::from(p.x)),
        l.db_of_y(f64::from(p.y)),
    )
}

/// The disc's bounding box: radius `r` about `c`.
fn disc_box(c: Point, r: f32) -> iced::Rectangle {
    iced::Rectangle::new(Point::new(c.x - r, c.y - r), Size::new(2.0 * r, 2.0 * r))
}

/// A dot over a gain label — every pixel wholly inside both the
/// disc (`--r-plate` 10 on the node) and the label's plate equals the same render with the
/// label's text not drawn (± 1 per channel), in the dot's states rest, selected, held, bypassed
/// (band off), dimmed (another band soloed) and dimmed under the global bypass. In each state at
/// least one of those pixels holds the label's ink with no dot and is left as it is by the dot's
/// own paint: the knock-out alone clears it.
#[test]
fn knockout_under_dot() {
    let mut r = renderer();
    let range = DisplayRange::Db12;
    let l = layout(range);
    let (text, plate) = widest_gain_label(&l);
    let on = bell_at(&l, plate.rect.center());
    let c = draw::nodes::centre(&on.params, &l);
    let radius = crate::theme::PLATE_RADIUS;
    let probe: Vec<(i32, i32)> = pixels_about(disc_box(c, radius))
        .filter(|&p| wholly_in_disc(p, c, radius) && wholly_on_plate(p, plate))
        .collect();
    assert!(probe.len() >= 100, "{} pixels of disc ∩ plate", probe.len());

    let empty = display_of(&[], range, 0);
    let (bare, bare_inkless) = (frame(&mut r, empty), frame_inkless(&mut r, empty));
    // The ink-less palette changes the labels' texts and nothing else.
    let w = crate::scenes::REFERENCE_SIZE.width as i32;
    let plates: Vec<draw::scales::Plate> = draw::scales::plates(&l, None).collect();
    for (i, (a, b)) in bare.chunks(4).zip(bare_inkless.chunks(4)).enumerate() {
        let i = i as i32;
        let p = Point::new((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
        assert!(
            a == b || plates.iter().any(|q| q.rect.contains(p)),
            "the ink-less render differs off the plates at {p:?}"
        );
    }
    let ink: Vec<(i32, i32)> = probe
        .iter()
        .copied()
        .filter(|&p| !near(px(&bare, p), px(&bare_inkless, p), 2))
        .collect();
    assert!(!ink.is_empty(), "{text}'s ink under the disc");

    let mut other = slot(Shape::Bell, 1000.0, 3.0);
    other.solo = true;
    let mut off = on;
    off.params.enabled = false;
    let rest = display_of(&[on], range, 0);
    let states = [
        ("rest", rest),
        ("selected", display_of(&[on], range, 1)),
        (
            "held",
            Display {
                held: 1,
                ..display_of(&[on], range, 1)
            },
        ),
        ("bypassed", display_of(&[off], range, 0)),
        ("dimmed (solo)", display_of(&[on, other], range, 0)),
        (
            "dimmed (global bypass)",
            Display {
                bypassed: true,
                ..rest
            },
        ),
    ];
    let bypassed_ground = frame_inkless(
        &mut r,
        Display {
            bypassed: true,
            ..empty
        },
    );
    for (state, d) in states {
        let (shot, inkless) = (frame(&mut r, d), frame_inkless(&mut r, d));
        for &p in &probe {
            assert!(
                near(px(&shot, p), px(&inkless, p), 1),
                "{state}: {text}'s ink under the dot at {p:?}: {:?}, without the text {:?}",
                px(&shot, p),
                px(&inkless, p)
            );
        }
        let ground = match d.bypassed {
            false => &bare_inkless,
            true => &bypassed_ground,
        };
        let cleared = ink
            .iter()
            .filter(|&&p| near(px(&inkless, p), px(ground, p), 1))
            .count();
        println!("{state}: {cleared} ink pixels cleared by the knock-out alone");
        assert!(cleared >= 1, "{state}: no ink pixel left to the knock-out");
    }
}

/// A rest dot covering part of a gain label — every pixel of the label's
/// plate wholly outside the disc equals the same render without the dot (± 1 per channel), and at
/// least one of them is the label's ink (differs from the plate's colour): the rest of the label
/// keeps its ink. The disc does cover some of that ink.
#[test]
fn knockout_partial() {
    let mut r = renderer();
    let range = DisplayRange::Db12;
    let l = layout(range);
    let (text, plate) = widest_gain_label(&l);
    // The node 3 px left of the plate, on its row: the disc reaches 7 px into it.
    let band = bell_at(&l, Point::new(plate.rect.x - 3.0, plate.rect.center_y()));
    let c = draw::nodes::centre(&band.params, &l);
    let radius = crate::theme::PLATE_RADIUS;
    let (with_dot, without) = (
        frame(&mut r, display_of(&[band], range, 0)),
        frame(&mut r, display_of(&[], range, 0)),
    );
    let plot = rgb(crate::theme::palette().display_bg_mid);
    let on_plate: Vec<(i32, i32)> = pixels_about(plate.rect)
        .filter(|&p| wholly_on_plate(p, plate))
        .collect();
    let outside: Vec<(i32, i32)> = on_plate
        .iter()
        .copied()
        .filter(|&p| wholly_outside_disc(p, c, radius))
        .collect();
    for &p in &outside {
        assert!(
            near(px(&with_dot, p), px(&without, p), 1),
            "{text} at {p:?} outside the disc: {:?}, without the dot {:?}",
            px(&with_dot, p),
            px(&without, p)
        );
    }
    let kept = outside
        .iter()
        .filter(|&&p| !near(px(&without, p), plot, 2))
        .count();
    println!("{text}: {kept} ink pixels kept outside the disc");
    assert!(kept >= 1, "{text} keeps ink outside the disc");
    let covered = on_plate
        .iter()
        .filter(|&&p| wholly_in_disc(p, c, radius) && !near(px(&without, p), plot, 2))
        .count();
    assert!(covered >= 1, "the disc covers part of {text}'s ink");
}

/// Every knock-out is drawn before every dot. Two
/// unselected dots on one gain label's plate, B1 (band 1, drawn first) and B2 (band 2, drawn after
/// it), their nodes from `Layout` (`x_of_freq`, `y_of_db` through [`draw::nodes::centre`]) set B1's
/// inked radius (half `--sz-dot`) + 5 px apart: B2's disc crosses B1's body. On the probe set P —
/// pixels on the plate inside B2's disc where B1 inks and B2 does not — the render with both dots
/// equals the render with B1 alone (± 1): B1 is not cut by B2's knock-out (a knock-out drawn after
/// B1 would paint `--c-plot` there).
///
/// P as the slice writes it (pixel centres within 9.5 of c₂) lies wholly under B2's own dot
/// knock-out (`--c-plot` at `--op-dot-ko` under the body grown by
/// `--sz-dot-ko`, 19 × 19, r 7.5, which holds that disc), which B2 paints over B1 by design and
/// which reads as nothing on the plate; so "B2 does not ink" is also read from the geometry: P is
/// the pixels whose squares meet B2's disc (`--r-plate` 10) and miss that grown body (the report's
/// spec problems).
///
/// That P is a sliver (the 9.5 < r ≤ 10 crescent, covered only in part), so the ring R carries
/// the guard too (revision 1, the review's C2): the pixels wholly on the plate, wholly inside B2's
/// grown body and wholly outside its body (the 1.5 px ring between the two; inside B2's disc),
/// where B1 inks. There B2's dot knock-out lies over B1 by design, so with no label ink the render
/// with both dots equals neither + (1 − `dot_ko_alpha`) · (B1 alone − neither) (± 2); a knock-out
/// drawn after B1 leaves neither there.
#[test]
fn knockouts_first() {
    let mut r = renderer();
    let range = DisplayRange::Db12;
    let l = layout(range);
    let (text, plate) = widest_gain_label(&l);
    let apart = crate::theme::DOT_SIZE / 2.0 + 5.0;
    let mid = plate.rect.center();
    let b1 = bell_at(&l, Point::new(mid.x - apart / 2.0, mid.y));
    let b2 = bell_at(&l, Point::new(mid.x + apart / 2.0, mid.y));
    let (c1, c2) = (
        draw::nodes::centre(&b1.params, &l),
        draw::nodes::centre(&b2.params, &l),
    );
    assert!((c1.distance(c2) - apart).abs() <= 1.0, "{c1:?} … {c2:?}");
    let radius = crate::theme::PLATE_RADIUS;
    // B2's paint: its body grown by the dot knock-out's reach (`nodes::Shapes::ko_body`).
    let half = crate::theme::DOT_SIZE / 2.0 + crate::theme::DOT_KO_REACH;
    let grown = disc_box(c2, half);
    let grown_r = crate::theme::DOT_RADIUS + crate::theme::DOT_KO_REACH;
    let misses = |(x, y): (i32, i32), rect: iced::Rectangle, radius: f32| {
        // The pixel's square misses the rounded rectangle (its edges sampled at 1 / 20 px).
        (0..=20).all(|k| {
            let t = k as f32 / 20.0;
            [(t, 0.0), (t, 1.0), (0.0, t), (1.0, t)]
                .iter()
                .all(|&(dx, dy)| {
                    !in_rounded(Point::new(x as f32 + dx, y as f32 + dy), rect, radius)
                })
        })
    };
    let clear_of_b2 = |p: (i32, i32)| misses(p, grown, grown_r);
    let d = |slots: &[BandSlot]| display_of(slots, range, 0);
    let (neither, one, two) = (
        frame_inkless(&mut r, d(&[])),
        frame_inkless(&mut r, d(&[b1])),
        frame_inkless(&mut r, d(&[b2])),
    );
    let probe: Vec<(i32, i32)> = pixels_about(disc_box(c2, radius))
        .filter(|&p| {
            let centre = Point::new(p.0 as f32 + 0.5, p.1 as f32 + 0.5);
            !wholly_outside_disc(p, c2, radius)
                && in_rounded(centre, plate.rect, plate.radius)
                && !near(px(&one, p), px(&neither, p), 2)
                && near(px(&two, p), px(&neither, p), 1)
                && clear_of_b2(p)
        })
        .collect();
    println!("P: {} pixels on {text}'s plate: {probe:?}", probe.len());
    assert!(!probe.is_empty(), "P holds a pixel");
    let (both, alone) = (frame(&mut r, d(&[b1, b2])), frame(&mut r, d(&[b1])));
    for &p in &probe {
        assert!(
            near(px(&both, p), px(&alone, p), 1),
            "B1 at {p:?} cut by B2's knock-out: {:?}, B1 alone {:?}",
            px(&both, p),
            px(&alone, p)
        );
    }
    let body = disc_box(c2, crate::theme::DOT_SIZE / 2.0);
    let ring: Vec<(i32, i32)> = pixels_about(grown)
        .filter(|&p| {
            wholly_on_plate(p, plate)
                && corners(p).iter().all(|&q| in_rounded(q, grown, grown_r))
                && misses(p, body, crate::theme::DOT_RADIUS)
                && !near(px(&one, p), px(&neither, p), 2)
        })
        .collect();
    println!("R: {} pixels on {text}'s plate: {ring:?}", ring.len());
    assert!(ring.len() >= 4, "R holds {} pixels", ring.len());
    let both = frame_inkless(&mut r, d(&[b1, b2]));
    let keep = 1.0 - INKLESS.dot_ko_alpha;
    for &p in &ring {
        let (n, o) = (px(&neither, p), px(&one, p));
        let want = [0, 1, 2].map(|i| n[i] + ((o[i] - n[i]) as f32 * keep).round() as i32);
        assert!(
            near(px(&both, p), want, 2),
            "B1 at {p:?} cut by B2's knock-out: {:?}, want {want:?} (neither {n:?}, B1 {o:?})",
            px(&both, p)
        );
    }
}

/// Part a0's review renders beside the hashed scenes (not hashed, not committed): a selected Bell
/// whose fill runs under the gain labels with another band's dot on a gain label, a held lasso
/// over a dot, a solo (a cut's stem under the veil), a dot under the range button with the meter
/// lit — at 920 × 384 and 1899 × 1139, each in the dark and the light mode. Writes
/// `<dir>/a0-<case>-<w>x<h>-<mode>.png` for the directory in `PLOT_LAYERS_RENDERS`; run by hand with
/// `--ignored`.
#[cfg(feature = "render")]
#[test]
#[ignore = "writes review renders to $PLOT_LAYERS_RENDERS"]
fn plot_layers_review_renders() {
    use crate::scenes::render::{self, Backend};
    use crate::scenes::{MeterFeed, Scene, SceneState, Step};
    use crate::theme::Mode;
    use sauceeq_dsp::band::BandId;

    /// A review case: name, bands, selected band indices, steps, meter feed.
    type Case = (&'static str, Vec<BandSlot>, Vec<u8>, Vec<Step>, MeterFeed);

    let dir = std::env::var("PLOT_LAYERS_RENDERS")
        .expect("PLOT_LAYERS_RENDERS names the output directory");
    let dir = std::path::Path::new(&dir);
    crate::theme::load_fonts();
    let range = DisplayRange::Db12;
    for size in [Size::new(920.0, 384.0), Size::new(1899.0, 1139.0)] {
        let l = Layout::new(size, &Regions::PRODUCT, range, FreqView::full());
        let at_point = |x: f64, y: f64| (l.freq_of_x(x), l.db_of_y(y));
        let band = |shape, (hz, db): (f64, f64)| slot(shape, hz, db);
        let g = l.db_labels().nth(1).expect("a gain label");
        let button = l.range_button();
        let (bx, by) = (
            f64::from(button.x) - 6.0,
            f64::from(button.y + button.height),
        );
        let mut solo_a = slot(Shape::Bell, 1000.0, -6.0);
        solo_a.params.q = 8.0;
        solo_a.solo = true;
        let dot = slot(Shape::Bell, 1000.0, 3.0);
        let c = draw::nodes::centre(&dot.params, &l);
        let lasso = Step::HeldDrag {
            from: Point::new(c.x - 60.0, c.y - 40.0),
            to: Point::new(c.x + 60.0, c.y + 40.0),
        };
        let cases: [Case; 4] = [
            (
                "bell-on-labels",
                vec![
                    slot(Shape::Bell, 8000.0, 9.0),
                    band(Shape::Bell, at_point(g.x - 5.0, g.centre_y)),
                ],
                vec![0],
                vec![],
                MeterFeed::None,
            ),
            (
                "lasso-over-dot",
                vec![dot, slot(Shape::Bell, 4000.0, -3.0)],
                vec![],
                vec![lasso],
                MeterFeed::None,
            ),
            (
                "solo",
                vec![
                    solo_a,
                    slot(Shape::LowCut, 150.0, 0.0),
                    slot(Shape::Bell, 5000.0, 4.0),
                ],
                vec![1],
                vec![],
                MeterFeed::None,
            ),
            (
                "range-meter",
                vec![band(Shape::Bell, at_point(bx, by))],
                vec![],
                vec![],
                MeterFeed::Falling,
            ),
        ];
        for (name, slots, selected, steps, meter) in cases {
            let mut snapshot = EqSnapshot {
                display_range: range,
                ..EqSnapshot::default()
            };
            snapshot.bands[..slots.len()].copy_from_slice(&slots);
            let selection = selected
                .iter()
                .map(|&i| BandId::new(i).expect("a band id"))
                .collect();
            let state = SceneState {
                snapshot,
                selection,
                steps,
                meter,
                ..SceneState::default()
            };
            let scene = Scene {
                id: name,
                size,
                scale: 1.0,
                state,
                demo: None,
                regions: &Regions::PRODUCT,
            };
            for (mode, tag) in [(Mode::Dark, "dark"), (Mode::Light, "light")] {
                let image = render::render_in(&scene, Backend::TinySkia, mode).expect("rendered");
                let png = render::encode_png(&image).expect("encoded");
                let (w, h) = (size.width, size.height);
                let path = dir.join(format!("a0-{name}-{w}x{h}-{tag}.png"));
                render::write_png(&path, &png).expect("written");
            }
        }
    }
}

// ---- Part e1b: the creation-drag preview (without the mark); its fills
// drawn during the hold ----

/// B2, the band a curve drag draws out of the summed curve — a Bell at 2 kHz, `gain_db` — beside
/// B1 (Bell 200 Hz −4 dB, unselected). While `dragging`, B2 is the only selection, hovered on its
/// dot, held ([`Display::held`]) and drawn out ([`Display::drawn_out`]); after the release the
/// same with neither (as built, the release is the moment: no timer).
fn drawn_out(gain_db: f64, dragging: bool) -> Display {
    use crate::model::{Hover, state::BandPart};
    let b2 = sauceeq_dsp::band::BandId::new(1).expect("id");
    let slots = [
        slot(Shape::Bell, 200.0, -4.0),
        slot(Shape::Bell, 2000.0, gain_db),
    ];
    Display {
        hover: Some(Hover {
            band: Some(b2),
            part: BandPart::Dot,
            ..Hover::default()
        }),
        held: if dragging { 0b10 } else { 0 },
        drawn_out: dragging.then_some(b2),
        ..display_of(&slots, DisplayRange::Db12, 0b10)
    }
}

/// The creation drag without the mark (measured: the held
/// drag's frames are the release's): through one live interface (the caches kept from frame to
/// frame), while the button is held the drawn-out band has its hover fill and selected fill, in
/// band order — inside its area at 2 kHz, +3 dB the empty plot's pixel under both, in three drag
/// frames, the second with the band moved, the same pixel as in the frame after the release — its
/// curve is drawn as selected (the curve's top edge at 1.3 kHz reads as in the frame after the
/// release) and its dot is in the held form (around it the frame is not the one with nothing
/// held; the form itself is the dots' test). The kept caches draw each frame as fresh ones do.
#[test]
fn creation_drag_preview() {
    const TOL: i32 = 2;
    let mut r = renderer();
    let palette = crate::theme::palette();
    let range = DisplayRange::Db12;
    let l = layout(range);
    let p = pixel(Point::new(
        l.x_of_freq(2000.0) as f32,
        l.y_of_db(3.0) as f32,
    ));
    let empty = frame(&mut r, display_of(&[], range, 0));
    let shots = frames(
        &mut r,
        &[
            drawn_out(6.0, true),
            drawn_out(7.0, true),
            drawn_out(6.0, true),
            drawn_out(6.0, false),
        ],
    );
    let (drag, released) = (&shots[2], &shots[3]);
    let pop = palette.band_pop(1);
    let want = over(
        over(px(&empty, p), pop, palette.fill_hover),
        pop,
        palette.fill_selected,
    );
    for (i, f) in shots[..3].iter().enumerate() {
        let got = px(f, p);
        assert!(
            near(got, want, TOL),
            "drag frame {i}: the fills at {p:?}: {got:?}, want {want:?}"
        );
    }
    assert_eq!(px(released, p), px(drag, p), "the release: the same fills");
    // The curve as selected: its top edge (the first row from the plot's top that differs from
    // the empty plot) at 1.3 kHz, clear of the dot, as after the release.
    let c = l.x_of_freq(1300.0).floor() as i32;
    let top = (l.plot().y.ceil() as i32..p.1)
        .find(|&y| px(drag, (c, y)) != px(&empty, (c, y)))
        .expect("the curve's top edge");
    for y in [top, top + 1] {
        assert_eq!(
            px(drag, (c, y)),
            px(released, (c, y)),
            "the curve at ({c}, {y})"
        );
    }
    // The dot: held during the drag, selected after the release — each as a fresh frame of its
    // own display draws it (the dot arrives through `held` → `overlay`, not the drawn-out key).
    // The kept caches draw what fresh ones draw, frame for frame (nothing stale at the release).
    assert!(
        *drag == frame(&mut r, drawn_out(6.0, true)),
        "the drag frame"
    );
    assert!(
        *released == frame(&mut r, drawn_out(6.0, false)),
        "the release"
    );
    // The dot is drawn in the held form during the drag: around its centre the drag frame is not
    // the same frame with nothing held.
    let b2 = drawn_out(6.0, true).bands.slots[1].params;
    let c = draw::nodes::centre(&b2, &l);
    let unheld = frame(
        &mut r,
        Display {
            held: 0,
            ..drawn_out(6.0, true)
        },
    );
    let around = (-12..=12).flat_map(|dy| (-12..=12).map(move |dx| (dx, dy)));
    let (cx, cy) = pixel(c);
    let held = around
        .filter(|&(dx, dy)| px(drag, (cx + dx, cy + dy)) != px(&unheld, (cx + dx, cy + dy)))
        .count();
    assert!(held > 0, "the held form around {c:?}");
}

/// Rule C for part e1b with the fills drawn during the hold: [`Display::drawn_out`] enters no
/// [`Cleared`] condition and keys no band-canvas cache — a change of it alone clears no cache of
/// the map and every canvas's `sync` reports nothing; the fills draw the same with it set or not,
/// so the release (the key and `held` both change) clears the dots under `overlay` and not the
/// fills (`creation_drag_preview`: the kept caches' frames are fresh ones'). The mark's key is
/// its own ([`MarkLayers::sync_drag_mark`], `drag_mark_key_clears_only_the_ghost`).
#[test]
fn drawn_out_key_clears_nothing() {
    let during = drawn_out(6.0, true);
    let keyless = Display {
        drawn_out: None,
        ..during
    };
    let none: Vec<&str> = Vec::new();
    for (a, b) in [(&during, &keyless), (&keyless, &during)] {
        assert_eq!(conditions(a, b), Cleared::default());
        assert_eq!(
            cleared_names(a, b),
            [none.clone(), none.clone(), none.clone()]
        );
    }
    let (b, m, rl, bl) = (
        Layers::default(),
        MarkLayers::default(),
        ReadoutLayers::default(),
        BackdropLayers::default(),
    );
    for d in [&during, &keyless, &during] {
        assert_eq!(b.sync(d), Cleared::default());
        assert_eq!(m.sync(d), Cleared::default());
        assert_eq!(rl.sync(d), Cleared::default());
        assert_eq!(bl.sync(d, None), Cleared::default());
    }
    let [band, marks, _] = cleared_names(&during, &drawn_out(6.0, false));
    assert!(!band.contains(&"fills"), "{band:?}");
    assert!(marks.contains(&"dots"), "{marks:?}");
}

/// The creation drag at its frames, the fills drawn during the hold: before the press (B1 alone, nothing selected) the
/// all-bands fill shows inside B1's dip (200 Hz, −2 dB); in the drag's first frame, at once, B2 is
/// drawn out — the all-bands fill gone (B2 is selected), B2's fills at once and at full strength
/// (no fade); in the frame after the release, the same fills.
#[test]
fn drawn_out_band_at_once() {
    const TOL: i32 = 2;
    let mut r = renderer();
    let palette = crate::theme::palette();
    let range = DisplayRange::Db12;
    let l = layout(range);
    let at = |hz: f64, db: f64| pixel(Point::new(l.x_of_freq(hz) as f32, l.y_of_db(db) as f32));
    let (w, p) = (at(200.0, -2.0), at(2000.0, 3.0));
    let empty = frame(&mut r, display_of(&[], range, 0));
    let before = display_of(&[slot(Shape::Bell, 200.0, -4.0)], range, 0);
    let shots = frames(
        &mut r,
        &[before, drawn_out(6.0, true), drawn_out(6.0, false)],
    );
    let warm = over(px(&empty, w), palette.sum_fill, palette.fill_sum);
    assert!(
        near(px(&shots[0], w), warm, TOL),
        "the all-bands fill before"
    );
    assert_eq!(
        px(&shots[1], w),
        px(&empty, w),
        "gone in the drag's first frame"
    );
    let pop = palette.band_pop(1);
    let full = over(
        over(px(&empty, p), pop, palette.fill_hover),
        pop,
        palette.fill_selected,
    );
    assert!(near(px(&shots[1], p), full, TOL), "the fills at once");
    assert_eq!(px(&shots[2], p), px(&shots[1], p), "the same after");
    assert_eq!(px(&shots[2], w), px(&empty, w), "no all-bands fill after");
}

/// The product scene of `slots` (nothing selected), the pointer at `cursor`, after `steps`.
#[cfg(feature = "render")]
fn e1b_scene(
    slots: &[BandSlot],
    cursor: Point,
    steps: Vec<crate::scenes::Step>,
) -> crate::scenes::Scene {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[..slots.len()].copy_from_slice(slots);
    crate::scenes::Scene {
        id: "ds-5-e1b-probe",
        size: crate::scenes::REFERENCE_SIZE,
        scale: 1.0,
        state: crate::scenes::SceneState {
            cursor: Some(cursor),
            snapshot,
            steps,
            ..crate::scenes::SceneState::default()
        },
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// `scene` rendered in the dark mode, as RGB at `p`.
#[cfg(feature = "render")]
fn scene_px(scene: &crate::scenes::Scene, p: (i32, i32)) -> [i32; 3] {
    use crate::scenes::render::{Backend, render_in};
    let image = render_in(scene, Backend::TinySkia, crate::theme::Mode::Dark).expect("rendered");
    px(&image.rgba, p)
}

/// The background point of the e1b scenes: 5 kHz (the pointer's whole column) on the −6.1 dB row.
#[cfg(feature = "render")]
fn e1b_background(l: &Layout) -> Point {
    Point::new(
        l.pointer_x_of_freq(5000.0).round() as f32,
        l.y_of_db(-6.1) as f32,
    )
}

/// The creation preview at its frame: the frame in which the pointer is over the background (B1 60 Hz +4 dB,
/// B2 150 Hz −4 dB, nothing selected) holds the creation preview at once — at the pointer's column
/// inside the would-be band's dip (−3 dB) band 3's pop `#2FD27A` at α 0.15 (dark) over the same
/// frame without the preview.
#[cfg(feature = "render")]
#[test]
fn creation_preview_at_once() {
    let l = layout(DisplayRange::Db12);
    let slots = [slot(Shape::Bell, 60.0, 4.0), slot(Shape::Bell, 150.0, -4.0)];
    let bg = e1b_background(&l);
    let shown = e1b_scene(&slots, bg, Vec::new());
    let hover = shown.app().state().hover.expect("a hover");
    assert!(hover.preview.is_some(), "the preview in that frame");
    let mut bare = shown.clone();
    bare.state.hover = Some(crate::model::Hover {
        preview: None,
        ..hover
    });
    let p = pixel(Point::new(bg.x, l.y_of_db(-3.0) as f32));
    let pop = Color::from_rgb8(0x2F, 0xD2, 0x7A);
    let want = over(scene_px(&bare, p), pop, 0.15);
    let got = scene_px(&shown, p);
    assert!(near(got, want, 2), "at {p:?}: {got:?}, want {want:?}");
}

/// The ghost at its frame: the frame in which the pointer is on the summed curve (no bands: 0 dB at
/// 5 kHz) holds the ghost at once — its centre `--c-ink-2` `#B1B1B1` (dark); without the pointer
/// there, not.
#[cfg(feature = "render")]
#[test]
fn ghost_at_once() {
    let l = layout(DisplayRange::Db12);
    let on = Point::new(
        l.pointer_x_of_freq(5000.0).round() as f32,
        l.y_of_db(0.0) as f32,
    );
    let shown = e1b_scene(&[], on, Vec::new());
    let ink_2 = [0xB1, 0xB1, 0xB1];
    assert_eq!(
        scene_px(&shown, pixel(on)),
        ink_2,
        "the ghost in that frame"
    );
    let mut away = shown.clone();
    away.state.cursor = None;
    assert_ne!(
        scene_px(&away, pixel(on)),
        ink_2,
        "no ghost without the pointer"
    );
}

/// A single click at its frame: the frame right after a single click on the background (B1 Bell 1 kHz
/// 0 dB; the click at 5 kHz, −6.1 dB adds B2 unselected under the still pointer) is, pixel for
/// pixel over the plot, the frame of the state it leaves with the pointer resting there: all of
/// it at once with the band, its hover box included — and no ghost (the pointer has not moved).
#[cfg(feature = "render")]
#[test]
fn single_click_creation_at_once() {
    use crate::scenes::render::{Backend, render_in};
    let l = layout(DisplayRange::Db12);
    let b1 = slot(Shape::Bell, 1000.0, 0.0);
    let bg = e1b_background(&l);
    let click = crate::scenes::Step::Drag { from: bg, to: bg };
    let clicked = e1b_scene(&[b1], bg, vec![click]);
    let at = crate::graph::geometry::Point::new(f64::from(bg.x), f64::from(bg.y));
    let made = BandSlot {
        used: true,
        params: crate::graph::interaction::create::on_background(&l, at),
        solo: false,
    };
    let app = clicked.app();
    let bands = app.state().snapshot.bands;
    assert_eq!(
        (bands[1].used, bands[1].params),
        (true, made.params),
        "B2 added"
    );
    assert!(app.state().selection.bands().is_empty(), "unselected");
    let left = e1b_scene(&[b1, made], bg, Vec::new());
    let dark = crate::theme::Mode::Dark;
    let a = render_in(&clicked, Backend::TinySkia, dark).expect("rendered");
    let b = render_in(&left, Backend::TinySkia, dark).expect("rendered");
    // The plot (the top bar's Undo arrow lights with the creation: not this clause's).
    let plot = l.plot();
    let (x0, x1) = (plot.x as i32, (plot.x + plot.width) as i32);
    let (y0, y1) = (plot.y as i32, (plot.y + plot.height) as i32);
    let differ = (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&p| px(&a.rgba, p) != px(&b.rgba, p))
        .count();
    assert_eq!(differ, 0, "the plot after the click is the state's");
}

/// Part e1b's state renders through one live interface, cropped to the drawn-out band (700 Hz –
/// 6 kHz, +10 … −6 dB): the drag's frame and the frame after the release (as built also the
/// frame at the release's moment), in the dark and the light mode. Writes `<dir>/e1b-<state>-<mode>.png`
/// for the directory in `PLOT_LAYERS_RENDERS`; run by hand with `--ignored`.
#[cfg(feature = "render")]
#[test]
#[ignore = "writes review renders to $PLOT_LAYERS_RENDERS"]
fn drag_release_review_renders() {
    use crate::scenes::render::{self, Rendered};
    use crate::theme::Mode;
    let dir = std::env::var("PLOT_LAYERS_RENDERS")
        .expect("PLOT_LAYERS_RENDERS names the output directory");
    let dir = std::path::Path::new(&dir);
    let l = layout(DisplayRange::Db12);
    let (x0, x1) = (l.x_of_freq(700.0) as u32, l.x_of_freq(6000.0) as u32);
    let (y0, y1) = (l.y_of_db(10.0) as u32, l.y_of_db(-6.0) as u32);
    let w = crate::scenes::REFERENCE_SIZE.width as u32;
    for (mode, tag) in [(Mode::Dark, "dark"), (Mode::Light, "light")] {
        crate::theme::in_mode(mode, || {
            let mut r = renderer();
            let shots = frames(&mut r, &[drawn_out(6.0, true), drawn_out(6.0, false)]);
            for (state, rgba) in ["drag", "released"].into_iter().zip(shots) {
                let rows = (y0..y1).flat_map(|y| {
                    let i = ((y * w + x0) * 4) as usize;
                    rgba[i..i + ((x1 - x0) * 4) as usize].to_vec()
                });
                let image = Rendered {
                    width: x1 - x0,
                    height: y1 - y0,
                    rgba: rows.collect(),
                };
                let png = render::encode_png(&image).expect("encoded");
                let path = dir.join(format!("e1b-{state}-{tag}.png"));
                render::write_png(&path, &png).expect("written");
            }
        });
    }
}

// ---- Part e2a: the creation-shape mark during a creation drag ----

/// B2 of `shape` at 2 kHz `gain_db` drawn out of the summed curve beside B1 (Bell 200 Hz −4 dB):
/// as [`drawn_out`] but with no band hovered unless `hovered` (B2's dot: its hover box shows above
/// the node, so the mark goes below it).
fn drag_of(shape: Shape, gain_db: f64, dragging: bool, hovered: bool) -> Display {
    let mut d = drawn_out(gain_db, dragging);
    d.bands.slots[1].params = BandParams {
        freq_hz: 2000.0,
        gain_db,
        ..BandParams::default_for(shape)
    };
    if !hovered {
        d.hover = None;
    }
    d
}

/// The mark `display` draws on the product layout at the reference window (none without one).
fn mark_of(display: &Display) -> Option<draw::preview::DragMark> {
    let l = layout(display.range);
    let above = super::box_above(display, &l);
    draw::preview::drag_mark(&l, &display.bands, display.drawn_out, above)
}

/// A canvas drawing `F` alone on the reference window, black ground (as `frames` screenshots).
struct Alone<F>(F);

impl<F: Fn(&mut iced::widget::canvas::Frame)> Program<()> for Alone<F> {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: iced::Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry> {
        let mut frame = iced::widget::canvas::Frame::new(renderer, bounds.size());
        (self.0)(&mut frame);
        vec![frame.into_geometry()]
    }
}

/// One frame of `draw` alone ([`Alone`]).
fn alone<F: Fn(&mut iced::widget::canvas::Frame)>(r: &mut iced::Renderer, draw: F) -> Vec<u8> {
    let size = crate::scenes::REFERENCE_SIZE;
    let canvas = iced::widget::Canvas::new(Alone(draw))
        .width(iced::Length::Fill)
        .height(iced::Length::Fill);
    let root = iced::Element::<()>::from(canvas);
    let mut ui = UserInterface::build(root, size, Cache::default(), r);
    let style = Style {
        text_color: Color::WHITE,
    };
    ui.draw(r, &iced::Theme::Dark, &style, mouse::Cursor::Unavailable);
    r.screenshot(
        Size::new(size.width as u32, size.height as u32),
        1.0,
        Color::BLACK,
    )
}

/// The pixels of `rect` (whole-pixel rectangle).
fn pixels_of(rect: iced::Rectangle) -> impl Iterator<Item = (i32, i32)> {
    let (x0, y0) = (rect.x as i32, rect.y as i32);
    let (x1, y1) = (x0 + rect.width as i32, y0 + rect.height as i32);
    (y0..y1).flat_map(move |y| (x0..x1).map(move |x| (x, y)))
}

/// The glyph module's mark `shape` drawn alone at `mark` on `--c-plot` in `--c-ink-2` (the clause:
/// the shape glyph's mark at 20 × 12 in `--c-ink-2`; the one set), as an RGBA frame.
fn glyph_alone(r: &mut iced::Renderer, shape: Shape, mark: iced::Rectangle) -> Vec<u8> {
    let p = crate::theme::palette();
    alone(r, |f| {
        f.fill_rectangle(mark.position(), mark.size(), p.display_bg_mid);
        let g = crate::glyphs::shape_mark(shape.index());
        let rule = crate::glyphs::StrokeRule::PerUnits(
            crate::glyphs::GLYPH_STROKE,
            crate::glyphs::GLYPH_UNITS,
        );
        let size = Size::new(20.0, 12.0);
        crate::glyphs::draw(f, g, mark.position(), size, rule, p.ink_2, p.display_bg_mid);
    })
}

/// Asserts the frame `img` holds `shape`'s creation-shape mark at `m`: inside the mark's 20 × 12
/// box pixel for pixel the glyph module's mark drawn alone there ([`glyph_alone`]) with ink on it;
/// the block's band left of the mark (4 px) and above it (3 px) — inside the block's corners —
/// `--c-plot` exactly.
fn assert_mark(r: &mut iced::Renderer, img: &[u8], m: draw::preview::DragMark, shape: Shape) {
    assert_eq!(m.mark.size(), Size::new(20.0, 12.0), "{shape:?}");
    let want = glyph_alone(r, shape, m.mark);
    let plot = rgb(crate::theme::palette().display_bg_mid);
    let mut inked = 0;
    for q in pixels_of(m.mark) {
        assert_eq!(px(img, q), px(&want, q), "{shape:?}: the mark at {q:?}");
        inked += usize::from(px(img, q) != plot);
    }
    assert!(inked > 20, "{shape:?}: the mark drawn ({inked} px)");
    let (bx, by) = (m.block.x as i32, m.block.y as i32);
    let band = (4..14)
        .map(|dy| (bx + 1, by + dy))
        .chain((4..24).map(|dx| (bx + dx, by + 1)));
    for q in band {
        assert_eq!(px(img, q), plot, "{shape:?}: the block at {q:?}");
    }
}

/// The drag mark as drawn: a Bell drawn out, no hover box — the block above-right of the node
/// (+18, −25), its Bell mark at (+22, −22); with B2's box above its node — below (+7, mark +10).
/// The two frames differ only inside the two blocks: the mark is all the place changes. (Both
/// frames hover B2's dot, the box switched off in the first ([`Display::param_box`]): since
/// the fills are drawn during the hold, the drawn-out band's hover fill is drawn, so a hover change is no longer the box's
/// alone)
#[test]
fn drag_mark_drawn() {
    let mut r = renderer();
    let (free, boxed) = (
        Display {
            param_box: false,
            ..drag_of(Shape::Bell, 6.0, true, true)
        },
        drag_of(Shape::Bell, 6.0, true, true),
    );
    let (up, down) = (
        mark_of(&free).expect("above"),
        mark_of(&boxed).expect("below"),
    );
    let l = layout(DisplayRange::Db12);
    let c = draw::nodes::centre(&free.bands.slots[1].params, &l);
    let (nx, ny) = (c.x.floor(), c.y.floor());
    assert_eq!((up.block.x - nx, up.block.y - ny), (18.0, -25.0));
    assert_eq!((up.mark.x - nx, up.mark.y - ny), (22.0, -22.0));
    assert_eq!((down.block.x - nx, down.block.y - ny), (18.0, 7.0));
    assert_eq!((down.mark.x - nx, down.mark.y - ny), (22.0, 10.0));
    let (a, b) = (frame(&mut r, free), frame(&mut r, boxed));
    assert_mark(&mut r, &a, up, Shape::Bell);
    assert_mark(&mut r, &b, down, Shape::Bell);
    let size = crate::scenes::REFERENCE_SIZE;
    let inside = |q: (i32, i32), m: iced::Rectangle| {
        let (x, y) = (q.0 as f32, q.1 as f32);
        x >= m.x && x < m.x + m.width && y >= m.y && y < m.y + m.height
    };
    let stray = pixels_of(iced::Rectangle::new(Point::ORIGIN, size))
        .filter(|&q| px(&a, q) != px(&b, q) && !inside(q, up.block) && !inside(q, down.block))
        .count();
    assert_eq!(stray, 0, "the frames differ only at the blocks");
}

/// The drag's mark of `shape` is the glyph module's mark at the shape's index,
/// drawn at 20 × 12 pixel for pixel as the glyph module draws it ([`assert_mark`]).
fn drag_mark_of_shape(shape: Shape) {
    let mut r = renderer();
    let d = drag_of(shape, 6.0, true, false);
    let m = mark_of(&d).expect("the mark");
    assert_eq!(m.shape, shape.index(), "{shape:?}");
    let img = frame(&mut r, d);
    assert_mark(&mut r, &img, m, shape);
}

/// One mark per shape, ten, in the shape order (`Shape::ALL[i].index() == i`); no two
/// shapes draw the same mark beside the drag.
#[test]
fn drag_marks_one_per_shape_in_order() {
    let mut r = renderer();
    let mut seen: Vec<Vec<[i32; 3]>> = Vec::new();
    for (i, shape) in Shape::ALL.into_iter().enumerate() {
        assert_eq!(usize::from(shape.index()), i, "the shape order");
        let d = drag_of(shape, 6.0, true, false);
        let m = mark_of(&d).expect("the mark");
        let img = frame(&mut r, d);
        let ink: Vec<[i32; 3]> = pixels_of(m.mark).map(|q| px(&img, q)).collect();
        assert!(!seen.contains(&ink), "{shape:?} draws a mark of its own");
        seen.push(ink);
    }
}

#[test]
fn drag_mark_bell() {
    drag_mark_of_shape(Shape::Bell);
}

#[test]
fn drag_mark_low_shelf() {
    drag_mark_of_shape(Shape::LowShelf);
}

#[test]
fn drag_mark_low_cut() {
    drag_mark_of_shape(Shape::LowCut);
}

#[test]
fn drag_mark_high_shelf() {
    drag_mark_of_shape(Shape::HighShelf);
}

#[test]
fn drag_mark_high_cut() {
    drag_mark_of_shape(Shape::HighCut);
}

#[test]
fn drag_mark_notch() {
    drag_mark_of_shape(Shape::Notch);
}

#[test]
fn drag_mark_band_pass() {
    drag_mark_of_shape(Shape::BandPass);
}

#[test]
fn drag_mark_tilt_shelf() {
    drag_mark_of_shape(Shape::TiltShelf);
}

#[test]
fn drag_mark_even_tilt() {
    drag_mark_of_shape(Shape::FlatTilt);
}

#[test]
fn drag_mark_all_pass() {
    drag_mark_of_shape(Shape::AllPass);
}

/// The release's moment as built for the mark: through one live interface (the caches kept), the mark
/// follows the node in each drag frame (B2 +6, +7, +6 dB) and is gone in the frame
/// [`Display::drawn_out`] turns `None` (the release; no timer) — every kept frame the frame fresh
/// caches draw, and the release frame's mark box no longer the drag's.
#[test]
fn drag_mark_goes_at_the_release() {
    let mut r = renderer();
    let displays = [
        drag_of(Shape::Bell, 6.0, true, false),
        drag_of(Shape::Bell, 7.0, true, false),
        drag_of(Shape::Bell, 6.0, true, false),
        drag_of(Shape::Bell, 6.0, false, false),
    ];
    let shots = frames(&mut r, &displays);
    let marks: Vec<_> = displays.iter().map(mark_of).collect();
    assert_ne!(marks[0], marks[1], "the mark moves with the node");
    assert_eq!(marks[3], None, "no mark after the release");
    for (i, (shot, d)) in shots.iter().zip(displays).enumerate() {
        assert!(*shot == frame(&mut r, d), "kept frame {i} as a fresh one");
    }
    for (shot, m) in shots.iter().zip(&marks).take(3) {
        assert_mark(&mut r, shot, m.expect("the mark"), Shape::Bell);
    }
    let m = marks[2].expect("the mark");
    let gone = pixels_of(m.mark)
        .filter(|&q| px(&shots[3], q) != px(&shots[2], q))
        .count();
    assert!(gone > 20, "the mark gone at the release ({gone} px)");
}

/// Rule C for part e2a: the mark's key ([`MarkLayers::sync_drag_mark`]) clears canvas 3's `ghost`
/// when it changes and only then; it is reported by no [`Cleared`] field. The release with the
/// bands, the hover and the preview unchanged (the key and `held` change) clears the dots under
/// `overlay` and not the ghost — why the key is needed; and a hover that brings B2's box above
/// its node moves the mark below with no condition clearing the ghost.
#[test]
fn drag_mark_key_clears_only_the_ghost() {
    // Two places of one mark (above and below a node at (600, 300)); the places themselves are
    // `drag_mark_drawn`'s.
    let at = |y: f32| draw::preview::DragMark {
        block: iced::Rectangle::new(Point::new(618.0, y), Size::new(28.0, 18.0)),
        mark: iced::Rectangle::new(Point::new(622.0, y + 3.0), Size::new(20.0, 12.0)),
        shape: Shape::Bell.index(),
    };
    let (a, b) = (Some(at(275.0)), Some(at(307.0)));
    let layers = MarkLayers::default();
    let steps = [
        (None, false),
        (a, true),
        (a, false),
        (b, true),
        (None, true),
        (None, false),
    ];
    for (key, cleared) in steps {
        assert_eq!(layers.sync_drag_mark(key), cleared, "{key:?}");
    }
    let during = drag_of(Shape::Bell, 6.0, true, false);
    let released = drag_of(Shape::Bell, 6.0, false, false);
    let [band, marks, readouts] = cleared_names(&during, &released);
    assert!(!marks.contains(&"ghost"), "{marks:?}");
    assert!(marks.contains(&"dots"), "{marks:?}");
    assert!(
        !band.contains(&"preview_fill") && readouts.is_empty(),
        "{band:?} {readouts:?}"
    );
    let hovered = drag_of(Shape::Bell, 6.0, true, true);
    let [_, marks, _] = cleared_names(&during, &hovered);
    assert!(!conditions(&during, &hovered).preview && !marks.contains(&"ghost"));
}

// ---- Part e2b: the creation-shape mark beside the ghost ----

/// B1, a Bell 1 kHz +6 dB, unselected, with the ghost on the summed curve at column `x` (the
/// hover's `Preview::Curve`) and the hover's band `band`: B1's near-curve hover, or none.
fn ghost_of(x: f64, band: Option<sauceeq_dsp::band::BandId>) -> Display {
    use crate::model::Hover;
    use crate::model::state::{BandPart, Preview};
    Display {
        hover: Some(Hover {
            band,
            part: BandPart::Curve,
            preview: Some(Preview::Curve { x }),
            readout_x: None,
        }),
        ..display_of(&[slot(Shape::Bell, 1000.0, 6.0)], DisplayRange::Db12, 0)
    }
}

/// The ghost's centre as drawn in `display` on `l` (`draw::preview::ghost_centre`) and its shape.
fn ghost_pixel(display: &Display, l: &Layout) -> (Point, Shape) {
    let look = crate::graph::preview_look(display, l, true);
    let Some(draw::preview::Look::Ghost { centre, shape }) = look else {
        panic!("a ghost: {look:?}");
    };
    (draw::preview::ghost_centre(centre), shape)
}

/// The mark the marks canvas draws for `display` (its key, [`super::mark_key`], with the box it
/// reads, [`super::drawn_box`]).
fn ghost_key(display: &Display) -> Option<draw::preview::DragMark> {
    let l = layout(display.range);
    super::mark_key(display, &l, super::drawn_box(display))
}

/// The ghost's block and mark from its centre as drawn `g`: above (+9, −25) / (+13, −22), below
/// (+9, +7) / (+13, +10); `shape`'s index.
fn ghost_mark_at(g: Point, below: bool, shape: Shape) -> draw::preview::DragMark {
    let dy = if below { 7.0 } else { -25.0 };
    draw::preview::DragMark {
        block: iced::Rectangle::new(Point::new(g.x + 9.0, g.y + dy), Size::new(28.0, 18.0)),
        mark: iced::Rectangle::new(
            Point::new(g.x + 13.0, g.y + dy + 3.0),
            Size::new(20.0, 12.0),
        ),
        shape: shape.index(),
    }
}

/// Rule C for part e2b: the ghost's mark is the `ghost` cache's key ([`super::mark_key`],
/// [`MarkLayers::sync_drag_mark`]). At one column 14 px right of B1's node (a Bell 1 kHz +6 dB,
/// its box above the node and the ghost's row below the box's middle row): (a) the pointer moving
/// up or down at that column into B1's near-curve hover — the same `Preview::Curve`, so no
/// condition clears the ghost — moves the mark from above (+9, −25) to below (+9, +7), the key
/// changes and the cache clears; (b) the Help menu's box switched off with B1 hovered — no
/// condition again — puts it back above; (c) across the 10 kHz zone edge, within the ghost's
/// pixel, the shape (Bell → High Shelf) alone changes the key; a move that keeps the column, the
/// shape and the place (a sub-pixel move) keeps the key and clears nothing.
#[test]
fn ghost_mark_key_follows_the_box_and_the_zone() {
    let l = layout(DisplayRange::Db12);
    let b1 = sauceeq_dsp::band::BandId::new(0);
    let x = l.x_of_freq(1000.0).round() + 14.0;
    let free = ghost_of(x, None);
    let near = ghost_of(x, b1);
    let off = Display {
        param_box: false,
        ..near
    };
    let (g, shape) = ghost_pixel(&free, &l);
    assert_eq!(shape, Shape::Bell);
    assert_eq!(ghost_pixel(&near, &l), (g, shape), "the same ghost");
    let (above, below) = (
        ghost_mark_at(g, false, shape),
        ghost_mark_at(g, true, shape),
    );
    assert_eq!(ghost_key(&free), Some(above), "(a) no box: above");
    assert_eq!(ghost_key(&near), Some(below), "(a) B1's box: below");
    assert_eq!(ghost_key(&off), Some(above), "(b) the box off: above");
    for (a, b) in [(&free, &near), (&near, &off), (&off, &near)] {
        let [_, marks, _] = cleared_names(a, b);
        assert!(
            !conditions(a, b).preview && !marks.contains(&"ghost"),
            "{marks:?}"
        );
    }
    // (c) The zone edge at 10 kHz: either side of it inside one ghost pixel.
    let edge = l.pointer_x_of_freq(10_000.0);
    let (bell, shelf) = (ghost_of(edge - 0.05, None), ghost_of(edge + 0.05, None));
    let (kb, ks) = (
        ghost_key(&bell).expect("mark"),
        ghost_key(&shelf).expect("mark"),
    );
    assert_eq!((kb.block, kb.mark), (ks.block, ks.mark), "one place");
    assert_eq!(kb.shape, Shape::Bell.index());
    assert_eq!(ks.shape, Shape::HighShelf.index());
    // The same column, shape and place: a sub-pixel move.
    let nudged = ghost_of(x + 0.2, None);
    assert_eq!(
        ghost_key(&nudged),
        Some(above),
        "a sub-pixel move keeps the key"
    );
    let layers = MarkLayers::default();
    let steps = [
        (&free, true),
        (&nudged, false),
        (&near, true),
        (&near, false),
        (&off, true),
        (&free, false),
        (&bell, true),
        (&shelf, true),
    ];
    for (i, (d, cleared)) in steps.into_iter().enumerate() {
        assert_eq!(layers.sync_drag_mark(ghost_key(d)), cleared, "step {i}");
    }
}

/// "While a box shows": after the pointer leaves B1's hover along the summed curve (the ghost
/// 40 px right of the node, no band hovered), B1's box stays drawn — held at full strength until
/// 1.065 s after the first frame after the leave, then fading to α 0 at 1.265 s
/// (`param_display::state::Visibility`, by the clock) — and the ghost's mark stays below the
/// ghost while it is drawn at any strength above 0, and goes above once it is gone.
#[test]
fn ghost_mark_below_while_the_left_box_holds_and_fades() {
    use crate::param_display::Visibility;
    use std::time::{Duration, Instant};
    let l = layout(DisplayRange::Db12);
    let b1 = sauceeq_dsp::band::BandId::new(0).expect("id");
    let left = ghost_of(l.x_of_freq(1000.0).round() + 40.0, None);
    let (g, shape) = ghost_pixel(&left, &l);
    let mut v = Visibility::default();
    v.observe(Some(b1), |_| true);
    v.observe(None, |_| true);
    let t0 = Instant::now();
    // (ms after the first frame after the leave, the box's α, the mark below).
    let clock = [
        (0, Some(1.0), true),
        (500, Some(1.0), true),
        (1065, Some(1.0), true),
        (1165, Some(0.5), true),
        (1264, Some(0.005), true),
        (1265, None, false),
        (2000, None, false),
    ];
    for (ms, alpha, below) in clock {
        v.tick(t0 + Duration::from_millis(ms));
        let shown = v.shown(None);
        match (shown, alpha) {
            (Some((band, a)), Some(want)) => {
                assert_eq!(band, b1, "{ms} ms");
                assert!((a - want).abs() < 1e-3, "{ms} ms: α {a}");
            }
            (None, None) => {}
            other => panic!("{ms} ms: {other:?}"),
        }
        let key = super::mark_key(&left, &l, shown.map(|(band, _)| band));
        assert_eq!(key, Some(ghost_mark_at(g, below, shape)), "{ms} ms");
        // Through the display the app builds: its shown box is the one the marks canvas reads.
        let drawn = Display {
            shown_box: shown.map(|(band, _)| band),
            ..left
        };
        assert_eq!(ghost_key(&drawn), key, "{ms} ms: through the display");
    }
}

/// The ghost's mark through one live interface (the caches kept from frame to frame): the ghost
/// at a column right of B1's node; one column further; the same column with B1's near-curve hover
/// (its box comes, the mark goes below with no condition clearing the cache); the hover back to
/// none (above); the pointer gone (no ghost, no mark). Every kept frame is the frame fresh caches
/// draw, each mark at its place (+9, −25) / (+9, +7), and the last frame has no mark where the
/// one before had it.
#[test]
fn ghost_mark_frames_through_the_cache() {
    let mut r = renderer();
    let l = layout(DisplayRange::Db12);
    let b1 = sauceeq_dsp::band::BandId::new(0);
    let x = l.x_of_freq(1000.0).round() + 14.0;
    let gone = Display {
        hover: None,
        ..ghost_of(x, None)
    };
    let displays = [
        ghost_of(x, None),
        ghost_of(x + 1.0, None),
        ghost_of(x + 1.0, b1),
        ghost_of(x + 1.0, None),
        gone,
    ];
    let shots = frames(&mut r, &displays);
    let marks: Vec<_> = displays.iter().map(ghost_key).collect();
    for (i, below) in [(0, false), (1, false), (2, true), (3, false)] {
        let (g, shape) = ghost_pixel(&displays[i], &l);
        assert_eq!(marks[i], Some(ghost_mark_at(g, below, shape)), "frame {i}");
    }
    assert_ne!(marks[0], marks[1], "the mark moves with the column");
    assert_eq!(marks[4], None, "no mark with the pointer gone");
    for (i, (shot, d)) in shots.iter().zip(displays).enumerate() {
        assert!(*shot == frame(&mut r, d), "kept frame {i} as a fresh one");
    }
    for (shot, m) in shots.iter().zip(&marks).take(4) {
        assert_mark(&mut r, shot, m.expect("the mark"), Shape::Bell);
    }
    let m = marks[3].expect("the mark");
    let away = pixels_of(m.mark)
        .filter(|&q| px(&shots[4], q) != px(&shots[3], q))
        .count();
    assert!(away > 20, "the mark gone with the pointer ({away} px)");
}

/// The mark through the app (the product's `SauceApp`, its scene path): a curve drag from the flat
/// curve at 1 kHz held 60 px up draws B1 out with its hover box above the node (the app's box,
/// `param_display::geometry`'s side) — the mark below the node (+18, +7), the Bell's mark; held
/// 60 px down the box is below the node — the mark above it (+18, −25). Released, the mark is
/// gone from its place.
#[cfg(feature = "render")]
#[test]
fn drag_mark_through_the_app() {
    use crate::param_display::placement::Side;
    use crate::scenes::Step;
    use crate::scenes::render::{Backend, render_in};
    let l = layout(DisplayRange::Db12);
    let from = Point::new(
        l.pointer_x_of_freq(1000.0).round() as f32,
        l.y_of_db(0.0) as f32,
    );
    let mut r = renderer();
    let dark = crate::theme::Mode::Dark;
    let render =
        |s: &crate::scenes::Scene| render_in(s, Backend::TinySkia, dark).expect("rendered");
    for (dy, side, block_dy) in [(60.0, Side::Above, 7.0), (-60.0, Side::Below, -25.0)] {
        let to = Point::new(from.x, from.y - dy);
        let held = e1b_scene(&[], to, vec![Step::HeldDrag { from, to }]);
        let app = held.app();
        let shown = app.param_display().expect("the box during the drag");
        let placed = crate::param_display::geometry(&shown, crate::scenes::REFERENCE_SIZE);
        assert_eq!(placed.placement.side, side, "{dy} px up: the app's box");
        let band = app.state().snapshot.bands[0].params;
        assert_eq!(band.shape, Shape::Bell);
        let c = draw::nodes::centre(&band, &l);
        let (nx, ny) = (c.x.floor(), c.y.floor());
        let m = draw::preview::DragMark {
            block: iced::Rectangle::new(
                Point::new(nx + 18.0, ny + block_dy),
                Size::new(28.0, 18.0),
            ),
            mark: iced::Rectangle::new(
                Point::new(nx + 22.0, ny + block_dy + 3.0),
                Size::new(20.0, 12.0),
            ),
            shape: Shape::Bell.index(),
        };
        let img = render(&held).rgba;
        crate::theme::in_mode(dark, || assert_mark(&mut r, &img, m, Shape::Bell));
        let released = e1b_scene(&[], to, vec![Step::Drag { from, to }]);
        let after = render(&released).rgba;
        let gone = pixels_of(m.mark)
            .filter(|&q| px(&after, q) != px(&img, q))
            .count();
        assert!(
            gone > 20,
            "{dy} px up: the mark gone at the release ({gone} px)"
        );
    }
}

/// The mark with the Help menu's parameter box switched off, through the app as
/// [`drag_mark_through_the_app`]: no box shows, so an upward
/// creation drag puts the mark above the node (+18, −25), not below it; the switch turned back on
/// (a second flip before the drag: the Help menu takes the hover, so no box shows from a flip
/// made while the drag is held) brings the box above the node and the mark below it (+18, +7).
/// The switch reaches [`Display::param_box`] and so [`super::box_above`]; it clears nothing by a
/// [`Cleared`] condition (rule C).
#[cfg(feature = "render")]
#[test]
fn drag_mark_box_switched_off() {
    use crate::backend::DisplaySwitch;
    use crate::scenes::Step;
    use crate::scenes::render::{Backend, render_in};
    let l = layout(DisplayRange::Db12);
    let from = Point::new(
        l.pointer_x_of_freq(1000.0).round() as f32,
        l.y_of_db(0.0) as f32,
    );
    let to = Point::new(from.x, from.y - 60.0);
    let mut r = renderer();
    let dark = crate::theme::Mode::Dark;
    let off = Step::HelpSwitch(DisplaySwitch::ParamBox);
    let drag = Step::HeldDrag { from, to };
    for (steps, box_shown, block_dy) in [
        (vec![off, drag], false, -25.0),
        (vec![off, off, drag], true, 7.0),
    ] {
        let scene = e1b_scene(&[], to, steps);
        let app = scene.app();
        assert_eq!(app.param_display().is_some(), box_shown, "{block_dy}: box");
        let display = crate::graph::display_of(app.state());
        assert_eq!(
            display.param_box, box_shown,
            "{block_dy}: Display::param_box"
        );
        let band = app.state().snapshot.bands[0].params;
        assert_eq!(band.shape, Shape::Bell);
        let c = draw::nodes::centre(&band, &l);
        let (nx, ny) = (c.x.floor(), c.y.floor());
        let m = draw::preview::DragMark {
            block: iced::Rectangle::new(
                Point::new(nx + 18.0, ny + block_dy),
                Size::new(28.0, 18.0),
            ),
            mark: iced::Rectangle::new(
                Point::new(nx + 22.0, ny + block_dy + 3.0),
                Size::new(20.0, 12.0),
            ),
            shape: Shape::Bell.index(),
        };
        let img = render_in(&scene, Backend::TinySkia, dark)
            .expect("rendered")
            .rgba;
        crate::theme::in_mode(dark, || assert_mark(&mut r, &img, m, Shape::Bell));
    }
    // Rule C: the switch alone changes no `Cleared` condition, whichever way it flips.
    let on = drag_of(Shape::Bell, 6.0, true, true);
    let switched = Display {
        param_box: false,
        ..on
    };
    assert_eq!(conditions(&on, &switched), Cleared::default());
    assert_eq!(conditions(&switched, &on), Cleared::default());
    let l = layout(on.range);
    assert!(super::box_above(&on, &l) && !super::box_above(&switched, &l));
}

/// Part e2a's state renders through the product's canvases, cropped to 240 × 160 around the node,
/// dark and light: a Bell, a Low Shelf and a Low Cut being drawn out (the mark above-right), the
/// flipped place near the right edge (a Bell at 18 kHz) and below the node with a box above (B2
/// hovered). Writes `<dir>/e2a-<state>-<mode>.png` for the directory in `PLOT_LAYERS_RENDERS`; run by
/// hand with `--ignored`.
#[cfg(feature = "render")]
#[test]
#[ignore = "writes review renders to $PLOT_LAYERS_RENDERS"]
fn flipped_mark_review_renders() {
    use crate::scenes::render::{self, Rendered};
    use crate::theme::Mode;
    let dir = std::env::var("PLOT_LAYERS_RENDERS")
        .expect("PLOT_LAYERS_RENDERS names the output directory");
    let dir = std::path::Path::new(&dir);
    let l = layout(DisplayRange::Db12);
    let size = crate::scenes::REFERENCE_SIZE;
    let (w, h) = (size.width as i32, size.height as i32);
    let mut flipped = drag_of(Shape::Bell, 6.0, true, false);
    flipped.bands.slots[1].params.freq_hz = 18000.0;
    let states = [
        ("bell", drag_of(Shape::Bell, 6.0, true, false)),
        ("low-shelf", drag_of(Shape::LowShelf, 6.0, true, false)),
        ("low-cut", drag_of(Shape::LowCut, 6.0, true, false)),
        ("flipped", flipped),
        ("below-the-box", drag_of(Shape::Bell, 6.0, true, true)),
    ];
    let (cw, ch) = (240, 160);
    for (mode, tag) in [(Mode::Dark, "dark"), (Mode::Light, "light")] {
        crate::theme::in_mode(mode, || {
            let mut r = renderer();
            for (state, d) in states {
                let c = draw::nodes::centre(&d.bands.slots[1].params, &l);
                let x0 = (c.x as i32 - cw / 2).clamp(0, w - cw);
                let y0 = (c.y as i32 - ch / 2).clamp(0, h - ch);
                let rgba = frame(&mut r, d);
                let rows = (y0..y0 + ch).flat_map(|y| {
                    let i = ((y * w + x0) * 4) as usize;
                    rgba[i..i + (cw * 4) as usize].to_vec()
                });
                let image = Rendered {
                    width: cw as u32,
                    height: ch as u32,
                    rgba: rows.collect(),
                };
                let png = render::encode_png(&image).expect("encoded");
                let path = dir.join(format!("e2a-{state}-{tag}.png"));
                render::write_png(&path, &png).expect("written");
            }
        });
    }
}
