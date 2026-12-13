//! The drawers' texts in their wells keep their place at every scale (no position in UI units
//! changes with the scale): the analyzer drawer's
//! Pre / Post / Freeze, its four setting values, the output drawer's Phase invert / Auto gain /
//! Meter. Each label is rendered in a small crop of the product window at the scale, through the
//! drawer's own `draw`, and its ink's centroid y is read relative to its well's top.
//!
//! The cause measured before the fix: the renderer truncates a glyph's device y
//! (cosmic-text 0.15.0 `layout.rs:84`, `truncf`), so a text whose line box starts on a fraction
//! of a row (Pre: centre 46 − 8.46 / 2 = 41.77) lands `frac × s` device rows higher at scale `s`
//! — 0.77 at 1, 0.31 at 3: the label stood 2 device rows lower at 300 % than 100 % × 3 from that
//! alone. A whole line top (41) is `41 s` at every step.

use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::layout::{self, Layout as WidgetLayout};
use iced::advanced::renderer::{self, Headless};
use iced::advanced::widget::{Tree, Widget};
use iced::advanced::{Renderer as _, clipboard};
use iced::widget::canvas::Frame;
use iced::{Color, Element, Length, Pixels, Rectangle, Renderer, Size, Theme, Vector, mouse};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;

use super::rows::{CHEVRON_PX, SETTINGS, VALUE_PAD_RIGHT};
use super::{AnalyzerLook, TOP_ROW};
use crate::hoverpanel::controls::Control;
use crate::hoverpanel::layer::panel_rect;
use crate::hoverpanel::output::{self, OutputLook};
use crate::hoverpanel::{Which, analyzer};
use crate::regions::Regions;
use crate::scenes::PRODUCT_SIZE;
use crate::theme;

/// The steps the test covers (the spec's 1, 1.25, 1.5, 2, 3).
const STEPS: [f32; 5] = [1.0, 1.25, 1.5, 2.0, 3.0];

/// The crop, device px.
const CROP: (u32, u32) = (420, 120);

/// A test-only widget: draws one window-sized frame translated by `-origin`.
struct Crop<F: Fn(&mut Frame)> {
    origin: Vector,
    draw: F,
}

impl<F: Fn(&mut Frame)> Widget<(), Theme, Renderer> for Crop<F> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        _: WidgetLayout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let mut frame = Frame::new(renderer, PRODUCT_SIZE);
        (self.draw)(&mut frame);
        let geometry = frame.into_geometry();
        renderer.with_translation(Vector::new(-self.origin.x, -self.origin.y), |r| {
            r.draw_geometry(geometry);
        });
    }
}

/// One crop render at scale `s` of the window from canvas point `origin`: RGBA over black.
fn crop(s: f32, origin: Vector, draw: impl Fn(&mut Frame)) -> Vec<u8> {
    let mut renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
        theme::FONT,
        Pixels(16.0),
        Some("tiny-skia"),
    ))
    .expect("headless renderer");
    let logical = Size::new(CROP.0 as f32 / s, CROP.1 as f32 / s);
    let root: Element<'_, ()> = Element::new(Crop { origin, draw });
    let mut ui = UserInterface::build(root, logical, Cache::default(), &mut renderer);
    let (cursor, mut messages) = (mouse::Cursor::Unavailable, Vec::new());
    let _ = ui.update(
        &[],
        cursor,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    let style = renderer::Style {
        text_color: Color::WHITE,
    };
    ui.draw(&mut renderer, &Theme::Dark, &style, cursor);
    renderer.screenshot(Size::new(CROP.0, CROP.1), s, Color::BLACK)
}

/// A label in scope: its name, its drawer, its well (window coordinates) and the window columns
/// its ink is read in (clear of the well's corners and, for a setting value, its chevron).
struct Label {
    name: &'static str,
    drawer: Which,
    well: Rectangle,
    cols: (f32, f32),
}

/// Every label in scope, on the product window.
fn labels() -> Vec<Label> {
    let rect = |c: Control| c.rect(&Regions::PRODUCT, PRODUCT_SIZE).expect("drawers");
    let inside = |w: Rectangle| (w.x + 6.0, w.x + w.width - 6.0);
    let mut out: Vec<Label> = TOP_ROW
        .iter()
        .map(|&(c, name)| {
            let well = rect(c);
            Label {
                name,
                drawer: Which::Analyzer,
                well,
                cols: inside(well),
            }
        })
        .collect();
    for (setting, name) in SETTINGS
        .iter()
        .zip(["Range", "Resolution", "Speed", "Tilt"])
    {
        let well = rect(Control::Setting(*setting));
        let chevron = well.x + well.width - VALUE_PAD_RIGHT - CHEVRON_PX;
        out.push(Label {
            name,
            drawer: Which::Analyzer,
            well,
            cols: (well.x + 6.0, chevron - 1.0),
        });
    }
    for (c, name) in [
        (Control::PhaseInvert, "Phase invert"),
        (Control::AutoGain, "Auto gain"),
        (Control::Meter, "Meter"),
    ] {
        let well = rect(c);
        out.push(Label {
            name,
            drawer: Which::Output,
            well,
            cols: inside(well),
        });
    }
    out
}

/// Draws `which`'s drawer inside at rest (α 1, nothing pointed at or pressed), default looks.
fn draw_drawer(frame: &mut Frame, which: Which) {
    let rect = panel_rect(which, &Regions::PRODUCT, PRODUCT_SIZE);
    match which {
        Which::Analyzer => {
            analyzer::draw(frame, rect, &AnalyzerLook::default(), 1.0, None, None);
        }
        Which::Output => output::draw(frame, rect, &OutputLook::default(), 1.0, None, None),
    }
}

/// The ink centroid of `label` at scale `s`, device rows below its well's top (`s · well.y`):
/// each pixel weighted by its worst channel's deviation from the well's fill, sampled inside the
/// well left of the ink columns on its middle row.
fn centroid(label: &Label, s: f32) -> f32 {
    // The crop's origin on a multiple of 4 canvas px, so `s · origin` is whole at every step and
    // the translation adds nothing to the renderer's truncation.
    let o = Vector::new(
        ((label.well.x - 8.0) / 4.0).floor() * 4.0,
        ((label.well.y - 8.0) / 4.0).floor() * 4.0,
    );
    let img = crop(s, o, |f| draw_drawer(f, label.drawer));
    let px = |x: u32, y: u32| {
        let i = ((y * CROP.0 + x) * 4) as usize;
        [img[i], img[i + 1], img[i + 2]]
    };
    let dev = |c: f32| (c - o.x) * s;
    let row = |c: f32| (c - o.y) * s;
    let mid = row(label.well.y + label.well.height / 2.0) as u32;
    let ground = px(dev(label.well.x + 3.0) as u32, mid);
    let (x0, x1) = (dev(label.cols.0).ceil() as u32, dev(label.cols.1) as u32);
    let (y0, y1) = (
        row(label.well.y + 3.0).ceil() as u32,
        row(label.well.y + label.well.height - 3.0) as u32,
    );
    assert!(x1 < CROP.0 && y1 < CROP.1, "{}: crop too small", label.name);
    let (mut sum, mut weighted) = (0.0f64, 0.0f64);
    for y in y0..y1 {
        for x in x0..x1 {
            let p = px(x, y);
            let d = (0..3).map(|c| p[c].abs_diff(ground[c])).max().unwrap_or(0);
            sum += f64::from(d);
            weighted += f64::from(d) * (f64::from(y) + 0.5);
        }
    }
    assert!(sum > 0.0, "{}: no ink at ×{s}", label.name);
    (weighted / sum) as f32 - row(label.well.y)
}

/// Each label's ink centroid at scale 1, rows below its well's top, as measured on the product
/// with [`centroid`] (the audit's Pre / Post / Freeze 44.96 / 45.18 / 45.57 on wells from row 33:
/// 11.96 / 12.18 / 12.57, its own reading method). The setting values and the output toggles
/// are measured here only: before the fix they already held ± 1 device px (at 300 % the values
/// +0.02, the toggles up to +0.99), their fractional tops' truncation (+1 and +2 rows at 300 %)
/// offset by the baseline's rounding (−1), so they keep their drawing.
const AT_1: [(&str, f32); 10] = [
    ("Pre", 11.97),
    ("Post", 12.20),
    ("Freeze", 12.59),
    ("Range", 12.72),
    ("Resolution", 13.41),
    ("Speed", 13.33),
    ("Tilt", 13.08),
    ("Phase invert", 12.93),
    ("Auto gain", 13.34),
    ("Meter", 12.85),
];

/// The glyph raster's own spread, device px: a glyph drawn at 3 × the size is not exactly 3 × its
/// 100 % ink (8-bit coverage, outline sampling); measured 0.004 … 0.025 on Pre / Post / Freeze
/// from a whole top, where the renderer's arithmetic gives the drifts exactly
/// ([`TOP_ROW_DRIFT`]).
const RASTER_SPREAD: f32 = 0.05;

/// Pre / Post / Freeze's drift at each step, device rows, from the renderer's arithmetic with the
/// line box's top on whole row 41: `trunc(s · 41) − 41 s` (0, −0.25, −0.5, 0, 0) plus the
/// baseline's rounding `round(s · L) − s · round(L)` (L = 8.18 rows: 0, 0, 0, 0, +1). Before the
/// fix (top 41.77) the truncation added 0, +0.25, +1, +1, +2: drifts 0, 0, +0.5, +1, +3, the
/// audit's +0.5 / +1 / +3 device px at 150 / 200 / 300 %.
const TOP_ROW_DRIFT: [f32; 5] = [0.0, -0.25, -0.5, 0.0, 1.0];

/// At every step each label's centroid stays within ± 1 device px (plus the raster's
/// spread) of its 100 % offset × the scale, the top row's drift is the whole-top arithmetic's,
/// and the 100 % offsets are the measured ones (the 100 % place does not move).
#[test]
fn drawer_labels_keep_their_place_at_every_scale() {
    theme::load_fonts();
    let mut report = Vec::new();
    let mut failures = Vec::new();
    let top_row: Vec<&str> = TOP_ROW.iter().map(|t| t.1).collect();
    for label in labels() {
        let at: Vec<f32> = STEPS.iter().map(|&s| centroid(&label, s)).collect();
        let base = at[0];
        report.push(format!("{}: {at:?}", label.name));
        let pinned = AT_1.iter().find(|p| p.0 == label.name).expect("pinned").1;
        if (base - pinned).abs() > 0.05 {
            failures.push(format!("{} at ×1: {base} ≠ {pinned}", label.name));
        }
        for (i, (&s, &c)) in STEPS.iter().zip(&at).enumerate() {
            let drift = c - base * s;
            if drift.abs() > 1.0 + RASTER_SPREAD {
                failures.push(format!("{} at ×{s}: drift {drift} device rows", label.name));
            }
            if top_row.contains(&label.name) && (drift - TOP_ROW_DRIFT[i]).abs() > RASTER_SPREAD {
                failures.push(format!(
                    "{} at ×{s}: drift {drift} ≠ {}",
                    label.name, TOP_ROW_DRIFT[i]
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{}\n---\n{}",
        failures.join("\n"),
        report.join("\n")
    );
}
