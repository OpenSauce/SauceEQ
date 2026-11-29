//! TEXT-CENTRE-SWEEP round 2 — whether a `Vertical::Center` text whose cap box starts on a whole
//! row lands there at every scale factor: the range value (`range_value`, top = range button's top
//! 69 + [`RANGE_TEXT_TOP_BELOW_BUTTON`] 6 = 75 on the product), the meter readout
//! (`draw_meter_readout`, top `cap_top(65, 8.1075)` = 61) and the bar's texts (`bar::draw`'s
//!   `styled`, top `text_cap_top` 9, rows 12 × 0.705; read only here).
//!
//! The renderer's path (iced_tiny_skia 0.14.1 `src/text.rs:136-140` `draw_cached`): the anchor y
//! less half the line height (`min_bounds.height` = the one line's `rows`); `src/text.rs:193`
//! multiplies by the layer's transformation (`fl(s · y) + fl(s · ty)`, glam's `mul_vec4`), and
//! cosmic-text 0.15.0 `src/layout.rs:84` truncates the glyph's device y (`truncf`; the glyph's
//! own y and y offset are 0 on a horizontal Latin run). A text is a row high exactly when
//! `fl(fl(top + rows / 2) − rows / 2)` comes out under `top`.
//!
//! Expected values are the clauses' literals (tops 75, 61, 9; rows 8.1075 and 8.46), never the
//! constants under test.

use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::layout::{self, Layout as WidgetLayout};
use iced::advanced::renderer::{self, Headless};
use iced::advanced::widget::{Tree, Widget};
use iced::advanced::{Renderer as _, clipboard};
use iced::{Element, Length, Renderer, Theme, Vector, mouse};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;

use super::*;
use crate::bar::layout::TEXT_ROWS as BAR_TEXT_ROWS;
use crate::graph::layout::{DisplayRange, FreqView};
use crate::regions::Regions;

/// Every step the `Scaling ▸` list offers (`window::Step::ALL`), which holds the
/// spec's 1, 1.25, 1.5, 1.75, 2, 2.5 and 3.
const STEPS: [f32; 8] = [1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 3.0];

/// The product layout at the default window.
fn product() -> Layout {
    theme::load_fonts();
    Layout::new(
        Size::new(1187.0, 712.0),
        &Regions::PRODUCT,
        DisplayRange::default(),
        FreqView::full(),
    )
}

/// The renderer's arithmetic for a `Vertical::Center` text drawn by [`TextStyle::draw`] (anchor
/// `top + rows / 2`) at layer translation `ty` and scale `s`: the device row its glyphs land on.
fn centre_row(top: f32, rows: f32, s: f32, ty: f32) -> i32 {
    let anchor = top + rows / 2.0;
    let y = anchor - rows / 2.0;
    ((s * y) + (s * ty)).trunc() as i32
}

/// The same for `Vertical::Top` at the whole `top`: the row the cap box is meant to start on.
fn top_row(top: f32, s: f32, ty: f32) -> i32 {
    ((s * top) + (s * ty)).trunc() as i32
}

/// The three candidates as the product draws them: (name, cap top, rows).
fn candidates() -> [(&'static str, f32, f32); 3] {
    let layout = product();
    let range_top = layout.range_button().y + RANGE_TEXT_TOP_BELOW_BUTTON;
    let block = meter_readout_block(&layout);
    let readout_top = cap_top(
        f64::from(block.y + block.height / 2.0).floor(),
        READOUT.rows,
    );
    [
        ("range value", range_top, RANGE_TEXT.rows),
        ("meter readout", readout_top, READOUT.rows),
        (
            "bar texts",
            Regions::PRODUCT.bar.text_cap_top,
            BAR_TEXT_ROWS,
        ),
    ]
}

/// Step 1: at every step, each candidate's centre path lands on the row its whole top gives —
/// because `top + rows / 2 − rows / 2` comes back to `top` bit-exactly, so no scale (nor any
/// layer translation) can move it. A top or rows other than the clauses' fails the first lines.
#[test]
fn centre_texts_land_on_their_whole_top_at_every_step() {
    let [range, readout, bar] = candidates();
    assert_eq!((range.1, readout.1, bar.1), (75.0, 61.0, 9.0));
    assert!((range.2 - 8.1075).abs() < 1e-5 && (readout.2 - 8.1075).abs() < 1e-5);
    assert!((bar.2 - 8.46).abs() < 1e-5);
    for (name, top, rows) in [range, readout, bar] {
        let back = (top + rows / 2.0) - rows / 2.0;
        assert_eq!(back.to_bits(), top.to_bits(), "{name}: {back} ≠ {top}");
        for s in STEPS {
            for ty in [0.0, 25.0, -40.0] {
                let (landed, meant) = (centre_row(top, rows, s, ty), top_row(top, s, ty));
                assert_eq!(landed, meant, "{name} at ×{s}, ty {ty}");
            }
        }
    }
}

/// The emulation can see a hit: FADE-TEXT's measured case (the
/// "Cause": `Ctrl`, rows 7.05, its cap 21 rows into the box, one row high at box tops 104 … 107
/// at ×1, untranslated) comes out a row high at exactly those boxes, so the test above is not
/// blind.
#[test]
fn the_emulation_finds_fade_texts_measured_hits() {
    let rows = 10.0 * CAP_HEIGHT_EM;
    let hits: Vec<i32> = (90..140)
        .filter(|&b| {
            let t = (b + 21) as f32;
            centre_row(t, rows, 1.0, 0.0) != top_row(t, 1.0, 0.0)
        })
        .collect();
    assert_eq!(hits, [104, 105, 106, 107]);
}

/// A test-only widget: draws one frame (the product's whole-window canvas) translated by
/// `-origin`, so a crop of the window renders into a small screenshot at the product's own
/// anchor arithmetic (the translation adds a whole `s · ty` after it).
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
        let mut frame = Frame::new(renderer, Size::new(1187.0, 712.0));
        (self.draw)(&mut frame);
        let geometry = frame.into_geometry();
        renderer.with_translation(Vector::new(-self.origin.x, -self.origin.y), |r| {
            r.draw_geometry(geometry);
        });
    }
}

/// Crop size, device px (the spec's ≤ 120 × 60).
const CROP: (u32, u32) = (120, 60);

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

/// The coverage a row of a text sums to for [`ink_rows`] to count it as ink, px — FADE-TEXT's
/// rule (the type tests' `INK_SUM` 0.8: a pixel's coverage is its worst channel's
/// deviation from the ground over the region's strongest).
const INK_SUM: f32 = 0.8;

/// First and last device rows (in the crop) of the text in columns `cols`, rows `from .. to`,
/// whose coverage sums to [`INK_SUM`].
fn ink_rows(
    img: &[u8],
    cols: std::ops::Range<u32>,
    (from, to): (u32, u32),
    ground: [u8; 3],
) -> (u32, u32) {
    let dev = |x: u32, y: u32| {
        let i = ((y * CROP.0 + x) * 4) as usize;
        (0..3)
            .map(|c| img[i + c].abs_diff(ground[c]))
            .max()
            .unwrap_or(0)
    };
    let rows = from..to;
    let strongest = rows
        .clone()
        .flat_map(|y| cols.clone().map(move |x| (x, y)))
        .map(|(x, y)| dev(x, y))
        .max()
        .unwrap_or(1)
        .max(1);
    let sums: Vec<(u32, f32)> = rows
        .map(|y| {
            let sum = cols.clone().map(|x| f32::from(dev(x, y))).sum::<f32>();
            (y, sum / f32::from(strongest))
        })
        .collect();
    let mut on = sums.iter().filter(|s| s.1 >= INK_SUM).map(|s| s.0);
    let first = on.next().expect("ink");
    let last = on.next_back().unwrap_or(first);
    (first, last)
}

/// `style` drawn with its cap box from the whole row `top` with `Vertical::Top` — what each
/// candidate is meant to give (the control's other half).
fn draw_from_top(frame: &mut Frame, style: TextStyle, content: &str, x: f32, top: f32) {
    frame.fill_text(Text {
        content: content.to_owned(),
        position: Point::new(x, top),
        color: style.colour,
        size: Pixels(style.size),
        line_height: LineHeight::Absolute(Pixels(style.rows)),
        font: style.font,
        align_x: style.align_x,
        align_y: Vertical::Top,
        ..Text::default()
    });
}

/// The bar's text exactly as `bar::draw`'s `styled` builds it (centre `top + rows / 2`,
/// `Vertical::Center`), its face and rows `bar::draw::TEXT_FACE` and `bar::layout::TEXT_ROWS`.
fn bar_style() -> TextStyle {
    TextStyle {
        rows: BAR_TEXT_ROWS,
        size: text_size(BAR_TEXT_ROWS),
        font: crate::bar::draw::TEXT_FACE,
        colour: Color::WHITE,
        align_x: Alignment::Center,
    }
}

/// Step 2, the controls: one candidate at one scale, the product's centre path against the
/// whole-top path — the two crops are the same pixels, and its first ink row (window device row)
/// is returned.
fn control(name: &str, s: f32) -> (u32, u32) {
    let layout = product();
    let palette = theme::palette();
    let block = meter_readout_block(&layout);
    let button = layout.range_button();
    let (x, top) = match name {
        "range value" => (button.x + button.width / 2.0, 75.0),
        "meter readout" => (block.x + block.width / 2.0, 61.0),
        _ => (200.0, 9.0),
    };
    let origin = Vector::new((x - 60.0 / s).floor(), top - 5.0);
    let range = range_text(&layout);
    let readout = readout_text(None);
    let centre = crop(s, origin, |f| match name {
        "range value" => draw_range_text(f, &layout),
        "meter readout" => draw_meter_readout(f, &layout, &MeterDraw::default()),
        _ => bar_style().draw(f, "Preset", x, top),
    });
    let from_top = crop(s, origin, |f| match name {
        "range value" => {
            let style = TextStyle {
                colour: palette.range_text,
                ..RANGE_TEXT
            };
            draw_from_top(f, style, &range, x, top);
        }
        "meter readout" => {
            let radius = border::Radius::from(LABEL_BLOCK_RADIUS);
            let path = Path::rounded_rectangle(block.position(), block.size(), radius);
            f.fill(&path, palette.display_bg_mid);
            let style = TextStyle {
                colour: palette.ink,
                ..READOUT
            };
            draw_from_top(f, style, &readout, x, top);
        }
        _ => draw_from_top(f, bar_style(), "Preset", x, top),
    });
    assert!(
        centre == from_top,
        "{name} at ×{s}: the centre path differs from the top path"
    );
    // Ground: black, or inside the readout's block its fill, sampled on the block's second row
    // at the text's column (above the caps at 61), down to the block's last whole row.
    let (span, ground) = if name == "meter readout" {
        let row = ((block.y + 1.5) * s - origin.y * s) as u32;
        let i = ((row * CROP.0 + CROP.0 / 2) * 4) as usize;
        let bottom = ((block.y + block.height - 1.5) * s - origin.y * s) as u32;
        ((row, bottom), [centre[i], centre[i + 1], centre[i + 2]])
    } else {
        ((0, CROP.1), [0, 0, 0])
    };
    // Columns read (canvas px): a cap-high run only — the range value's digits (its "d" rises
    // above the digit box), the readout block's inside clear of its corners, the bar text's "P"
    // (its lower-case letters start lower).
    let (style, content, part) = match name {
        "range value" => (
            RANGE_TEXT,
            range.as_str(),
            range.split(' ').next().unwrap_or(""),
        ),
        "meter readout" => (READOUT, readout.as_str(), ""),
        _ => (bar_style(), "Preset", "P"),
    };
    let left = x - advance(content, style.font, style.size) / 2.0;
    let (a, b) = match name {
        "meter readout" => (block.x + 5.0, block.x + block.width - 5.0),
        _ => (left, left + advance(part, style.font, style.size)),
    };
    let device = |c: f32| (((c - origin.x) * s).floor().max(0.0) as u32).min(CROP.0);
    let (first, last) = ink_rows(&centre, device(a)..device(b), span, ground);
    let o = (origin.y * s) as u32;
    (o + first, o + last)
}

/// Step 2: one control per candidate at ×1 and at one other step (step 1 found no hit, so there
/// is nothing else to confirm): 12 crop renders of 120 × 60. Each centre crop equals its
/// whole-top crop, and the ink's first and last window device rows are pinned as measured: at
/// ×1 the range value's caps 75 … 82 and the readout's 61 … 68 start on their clauses' rows (75,
/// 61); the bar's "P" 8 … 16 is centred on 12.5, the bar's caps centre (its cap
/// top 9 is the type pass's choice for it). At ×2.5, ×1.75 and ×3 both paths draw the same rows (the
/// renderer truncates a fractional device y; reported, not this part's defect).
#[test]
fn control_crops_centre_equals_whole_top() {
    let measured: Vec<(&str, f32, (u32, u32))> = [
        ("range value", 1.0),
        ("range value", 2.5),
        ("meter readout", 1.0),
        ("meter readout", 1.75),
        ("bar texts", 1.0),
        ("bar texts", 3.0),
    ]
    .into_iter()
    .map(|(name, s)| (name, s, control(name, s)))
    .collect();
    let rows = |m: &[(&str, f32, (u32, u32))]| m.iter().map(|r| r.2).collect::<Vec<_>>();
    assert_eq!(
        rows(&measured),
        [
            (75, 82),
            (186, 206),
            (61, 68),
            (105, 119),
            (8, 16),
            (26, 51)
        ],
        "{measured:?}"
    );
}
