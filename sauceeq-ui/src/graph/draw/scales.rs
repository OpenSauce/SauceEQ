//! Scales and right-hand controls of the empty display: frequency labels,
//! yellow-role dB labels, the gray analyzer scale,
//! the range button's look and the empty output meter.
//! Positions from [`Layout`], colours from `theme`.
//!
//! **Text.** Each style names its face ([`TextStyle::font`] — the scale
//! labels in Nunito 750, the analyzer scale in Nunito 700, the range value and the meter readout in
//! Nunito 850) and its size (all four at 11.5 px). A style's rows are its cap box: its
//! size × Nunito's cap and digit height, [`CAP_HEIGHT_EM`] (705 / 1000), so [`text_size`] of the
//! rows returns the size exactly. With a line height of `rows` and `Vertical::Center` the line
//! box stands where the cap box is asked for, and its top is snapped with `snap_edge`
//! ([`cap_top`]): every text keeps the cap-top rows it had at Inter's sizes (the type scale states no
//! offset for today's layout; where capitals land is the component clauses').
//! Right-aligned text aligns its advance box with the right edge of its right ink column.
//!
//! **Plates**: every scale
//! label lies on a plate in the plot's colour ([`Plate`]: the advance +
//! [`theme::LABEL_PAD`] a side, [`theme::LABEL_H`] high, [`theme::LABEL_RADIUS`]), all plates of
//! a set drawn before its texts; the frequency labels centred on their line's x on baseline
//! H − 4.5 and giving way to the hover readout ([`readout::LabelRamp`]); the gain and analyzer
//! labels' digits centred on their rows, `+5` giving way to the range button. Each label as drawn
//! is a [`Placed`] of [`freq_labels`], [`gain_labels`] or [`gray_labels`], so tests read the
//! drawing's own places — on every layout (the reference layout keeps
//! no labels of its own).
//!
//! **Shades.** The range button is `--c-chip` at rest, `--c-chip-hover` pointed at and
//! `--c-chip-press` pressed or open ([`RangeButtonLook`], [`range_button`]), the
//! meter's groove `METER_TRACK`, flat.
//!
//! **The meter**: one opaque rounded groove over the tracks'
//! span ([`meter_groove`]), in each track a rounded lit part from its level's row down
//! to the groove's last row, a 3-row hold mark, in `--c-meter-over` while
//! its track is in its over state (no mark of its own); the peak
//! readout's text on a plot-coloured block ([`meter_readout_block`]), the block
//! `--mt-warn` and the text `--mt-warn-text` in the warning state. Every block
//! is a [`MeterPart`] of [`meter_parts`], so tests read the drawing's own rectangles. A mono
//! instance has one lit part and one hold mark, on the one track
//! [`Layout::meter_mono_track`] centred in the same groove.

use iced::alignment::Vertical;
use iced::widget::canvas::{Frame, Path, Text};
use iced::widget::text::{Alignment, LineHeight};
use iced::{Color, Font, Pixels, Point, Rectangle, Size, border};

use super::grid::window;
use super::readout;
use crate::bar::draw::advance;
use crate::chrome::geometry::snap_edge;
use crate::graph::geometry::meter_rows;
use crate::graph::layout::constants as k;
use crate::graph::layout::{Label, Layout, PIXEL_CENTRE};
use crate::meter::{MeterDraw, readout_text};
use crate::theme;

/// Nunito's cap and digit height in em: 705 of 1000 units ("cap height Nunito × 0.705
/// (= its digit height)"; the flat tops of "5" and "7" reach 705 in all four Nunito files).
pub const CAP_HEIGHT_EM: f32 = 705.0 / 1000.0;

/// Frequency-label cap height, rows: `--fs-scale` 11.5 px.
pub const FREQ_LABEL_ROWS: f32 = 11.5 * CAP_HEIGHT_EM;
/// Gain-label cap height, rows: `--fs-scale` 11.5 px.
pub const DB_LABEL_ROWS: f32 = 11.5 * CAP_HEIGHT_EM;
/// Analyzer-scale cap height, rows: `--fs-anlz-scale` 11.5 px.
pub const GRAY_LABEL_ROWS: f32 = 11.5 * CAP_HEIGHT_EM;
/// Range-button value cap height, rows: `--fs-chip` 11.5 px.
pub const RANGE_TEXT_ROWS: f32 = 11.5 * CAP_HEIGHT_EM;
/// Range-button digit top row below the button's top row (50 − 44).
// Digits y 50–57.
pub const RANGE_TEXT_TOP_BELOW_BUTTON: f32 = 6.0;
/// Range-button value size, px: `--fs-chip` 11.5, drawn as one run ([`RANGE_TEXT`]).
pub const RANGE_TEXT_PX: f32 = 11.5;
/// Size of the unit's "d" ([`RANGE_TEXT_TALL`]): the value's own size, `--fs-chip` 11.5
/// (the range value is one run, so no run is drawn at it today).
pub const RANGE_ASCENDER_PX: f32 = 11.5;
/// The range value's unit, as [`range_text`] spells it: "d" then "B".
pub const RANGE_UNIT: (&str, &str) = ("d", "B");
/// Meter readout cap height, rows: `--fs-readout` 11.5 px.
pub const READOUT_ROWS: f32 = 11.5 * CAP_HEIGHT_EM;
/// Meter readout size, px: `--fs-readout` 11.5.
pub const READOUT_TEXT_PX: f32 = 11.5;

/// Background row the range drop-down's open look is an offset from (`menus::range`): the measured
/// local background at the +range row.
pub const SHADE_BG_ROW: f64 = 54.0;
/// The meter groove's corner radius, px (`--r-groove` 6).
pub const METER_GROOVE_RADIUS: f32 = 6.0;
/// A lit part's corner radius, px (`--r-meter` 4), clamped to half its height.
pub const METER_BAR_RADIUS: f32 = 4.0;
/// The hold mark's corner radius in either state, px (`--r-meter-mark` 1.5;
/// the token's name).
pub const METER_CLIP_RADIUS: f32 = 1.5;
/// The peak readout block's corner radius, px (`--r-label` 4).
pub const LABEL_BLOCK_RADIUS: f32 = 4.0;
const _: () = assert!(METER_GROOVE_RADIUS > 5.99 && METER_GROOVE_RADIUS < 6.01);
const _: () = assert!(METER_BAR_RADIUS > 3.99 && METER_BAR_RADIUS < 4.01);
const _: () = assert!(METER_CLIP_RADIUS > 1.49 && METER_CLIP_RADIUS < 1.51);
const _: () = assert!(LABEL_BLOCK_RADIUS > 3.99 && LABEL_BLOCK_RADIUS < 4.01);

/// Font size whose cap / digit height is `rows` px.
#[must_use]
pub const fn text_size(rows: f32) -> f32 {
    rows / CAP_HEIGHT_EM
}

/// One kind of text: cap-box height, font size, face, colour and horizontal alignment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    /// Cap / digit height, rows.
    pub rows: f32,
    /// Font size, px.
    pub size: f32,
    /// The face it is drawn and measured in (a `theme` face constant).
    pub font: Font,
    /// Text colour.
    pub colour: Color,
    /// Where the anchor x sits on the advance box.
    pub align_x: Alignment,
}

impl TextStyle {
    /// Size from the cap-height rule ([`text_size`]).
    const fn by_rule(rows: f32, font: Font, colour: Color, align_x: Alignment) -> Self {
        TextStyle {
            rows,
            size: text_size(rows),
            font,
            colour,
            align_x,
        }
    }

    /// Draws `content` with its cap box starting at canvas row `top`, anchored at `x`.
    pub(super) fn draw(self, frame: &mut Frame, content: &str, x: f32, top: f32) {
        frame.fill_text(Text {
            content: content.to_owned(),
            position: Point::new(x, top + self.rows / 2.0),
            color: self.colour,
            size: Pixels(self.size),
            line_height: LineHeight::Absolute(Pixels(self.rows)),
            font: self.font,
            align_x: self.align_x,
            align_y: Vertical::Center,
            ..Text::default()
        });
    }
}

/// Frequency labels: `label_dim`, centred on their anchor; Nunito 750 (`--fw-scale`).
pub const FREQ_LABEL: TextStyle = TextStyle::by_rule(
    FREQ_LABEL_ROWS,
    theme::FONT,
    theme::LABEL_DIM,
    Alignment::Center,
);
/// Gain labels: `label_dim`, right-aligned; Nunito 750 (`--fw-scale`).
pub const DB_LABEL: TextStyle = TextStyle::by_rule(
    DB_LABEL_ROWS,
    theme::FONT,
    theme::LABEL_DIM,
    Alignment::Right,
);
/// Gray analyzer labels: `scale_gray`, right-aligned; Nunito 700 (`--fw-anlz-scale`).
pub const GRAY_LABEL: TextStyle = TextStyle::by_rule(
    GRAY_LABEL_ROWS,
    theme::FONT_ANALYZER_SCALE,
    theme::SCALE_GRAY,
    Alignment::Right,
);
/// Range-button value: `ink`, one run centred on the button's centre;
/// Nunito 850 (`--fw-value`) at `--fs-chip`.
pub const RANGE_TEXT: TextStyle = TextStyle {
    size: RANGE_TEXT_PX,
    ..TextStyle::by_rule(
        RANGE_TEXT_ROWS,
        theme::FONT_VALUE,
        theme::INK,
        Alignment::Center,
    )
};
/// The unit's "d": [`RANGE_TEXT`] at [`RANGE_ASCENDER_PX`].
pub const RANGE_TEXT_TALL: TextStyle = TextStyle {
    size: RANGE_ASCENDER_PX,
    ..RANGE_TEXT
};
/// Meter readout: `ink`, centred on its box; Nunito 850
/// (`--fw-readout`).
pub const READOUT: TextStyle = TextStyle {
    size: READOUT_TEXT_PX,
    ..TextStyle::by_rule(
        READOUT_ROWS,
        theme::FONT_VALUE,
        theme::INK,
        Alignment::Center,
    )
};

/// Top row (canvas px, a whole pixel) of a `rows`-tall cap box centred on pixel index
/// `centre_y`.
#[must_use]
pub fn cap_top(centre_y: f64, rows: f32) -> f32 {
    snap_edge((centre_y + PIXEL_CENTRE) as f32 - rows / 2.0)
}

/// Canvas x of the right edge of pixel column `column`.
fn right_edge(column: f64) -> f32 {
    (column + 2.0 * PIXEL_CENTRE) as f32
}

/// Range-button number: the current display range, e.g. "12".
#[must_use]
pub fn range_number(layout: &Layout) -> String {
    // `db_lines` starts at +range.
    let range = layout.db_lines().next().map_or(0.0, |h| h.db);
    format!("{range:.0}")
}

/// Range-button text as read, e.g. "12 dB".
#[must_use]
pub fn range_text(layout: &Layout) -> String {
    let (d, rest) = RANGE_UNIT;
    format!("{} {d}{rest}", range_number(layout))
}

/// Range-button fill and border: both `BAR_CHIP`, at any window
/// height.
#[must_use]
pub fn range_button_shades(_height: f64) -> (Color, Color) {
    let chip = theme::palette().bar_chip;
    (chip, chip)
}

/// Draws the frequency and gray labels, the range button's fill and the idle meter's groove (the
/// spike's and `draw::display`'s empty display; the product draws each in its own layer of
/// [`draw_scale_labels`], [`draw_range_button`], [`draw_meter`]).
pub fn draw(frame: &mut Frame, layout: &Layout) {
    draw_scale_labels(frame, layout);
    draw_range_button(frame, layout);
    draw_meter(frame, layout, &MeterDraw::default());
}

/// The frequency labels' baseline, px above the plot's bottom edge (
/// "baseline H − 4.5"; the product's).
pub const FREQ_BASELINE_ABOVE_PLOT_BOTTOM: f32 = 4.5;
/// The knock-out box's clearance around a frequency label's advance and ink rows, px
/// (`--sz-anlz-knock` 2).
pub const KNOCK_PAD: f32 = 2.0;
/// The knock-out box's top edge, px above the plot's bottom edge (rows H − 14 … H − 3,
/// edges y H − 14 … H − 2).
pub const KNOCK_TOP_ABOVE_PLOT_BOTTOM: f32 = 14.0;
/// The knock-out box's bottom edge, px above the plot's bottom edge.
pub const KNOCK_BOTTOM_ABOVE_PLOT_BOTTOM: f32 = 2.0;
const _: () =
    assert!(FREQ_BASELINE_ABOVE_PLOT_BOTTOM > 4.49 && FREQ_BASELINE_ABOVE_PLOT_BOTTOM < 4.51);
const _: () = assert!(KNOCK_PAD > 1.99 && KNOCK_PAD < 2.01);
const _: () = assert!(KNOCK_TOP_ABOVE_PLOT_BOTTOM > 13.99 && KNOCK_TOP_ABOVE_PLOT_BOTTOM < 14.01);
const _: () =
    assert!(KNOCK_BOTTOM_ABOVE_PLOT_BOTTOM > 1.99 && KNOCK_BOTTOM_ABOVE_PLOT_BOTTOM < 2.01);
const _: () = assert!(theme::LABEL_RADIUS > 3.99 && theme::LABEL_RADIUS < 4.01);
const _: () = assert!(theme::LABEL_PAD > 2.49 && theme::LABEL_PAD < 2.51);
const _: () = assert!(theme::LABEL_H > 14.99 && theme::LABEL_H < 15.01);

/// A scale label's plate: `--c-plot`, opaque, under its text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plate {
    /// Its rectangle, canvas px: the text's advance + [`theme::LABEL_PAD`] a side wide,
    /// [`theme::LABEL_H`] high.
    pub rect: Rectangle,
    /// Its corner radius, px ([`theme::LABEL_RADIUS`]).
    pub radius: f32,
}

/// One scale label as it is drawn ([`freq_labels`], [`gain_labels`], [`gray_labels`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    /// Its text.
    pub text: &'static str,
    /// The canvas x its text is anchored at (its style's `align_x`: the advance box's centre for
    /// a frequency label, its right edge for a gain or analyzer label).
    pub x: f32,
    /// Its cap box's top, canvas px.
    pub top: f32,
    /// Its plate.
    pub plate: Plate,
    /// Its text's opacity: 1 but beside the readout; its plate is drawn at full.
    pub alpha: f32,
}

/// The plate of a `advance`-wide text whose advance box spans `left` … `left + advance`, its
/// rows `top` … `top + LABEL_H`.
fn plate(left: f32, advance: f32, top: f32) -> Plate {
    Plate {
        rect: Rectangle::new(
            Point::new(left - theme::LABEL_PAD, top),
            Size::new(advance + 2.0 * theme::LABEL_PAD, theme::LABEL_H),
        ),
        radius: theme::LABEL_RADIUS,
    }
}

/// The canvas x a frequency label is centred on: its line's x ("the advance box's
/// centre" on the line; the layout's value read as the canvas coordinate, as the clause's numbers
/// read it — `1k` at 664.4).
#[must_use]
pub fn freq_label_centre(label: &Label) -> f32 {
    label.x as f32
}

/// The frequency labels as drawn with the hover readout for a pointer at `readout_x` (`None`:
/// none shows), low to high: each on its plate, rows H − 15 … H; a label the
/// readout's ramp hides is left out, plate and all; a fading one keeps its plate at full
/// ([`readout::LabelRamp`]).
pub fn freq_labels(layout: &Layout, readout_x: Option<f64>) -> impl Iterator<Item = Placed> + '_ {
    let ramp = readout::LabelRamp::of(layout, readout_x);
    let bottom = layout.plot_bottom() as f32;
    layout.freq_labels().filter_map(move |l| {
        let x = freq_label_centre(&l);
        let alpha = ramp.map_or(1.0, |r| r.alpha(layout, l.text, x));
        if alpha <= 0.0 {
            return None;
        }
        let a = advance(l.text, FREQ_LABEL.font, FREQ_LABEL.size);
        Some(Placed {
            text: l.text,
            x,
            top: bottom - FREQ_BASELINE_ABOVE_PLOT_BOTTOM - FREQ_LABEL.rows,
            plate: plate(x - a / 2.0, a, bottom - theme::LABEL_H),
            alpha,
        })
    })
}

/// A right-aligned label of `style` at the label `l`, its digits centred on canvas row `row`, on
/// its plate.
fn right_aligned(l: &Label, style: TextStyle, row: f64) -> Placed {
    let right = right_edge(l.x);
    let a = advance(l.text, style.font, style.size);
    let row = row as f32;
    Placed {
        text: l.text,
        x: right,
        top: row - style.rows / 2.0,
        plate: plate(right - a, a, row - theme::LABEL_H / 2.0),
        alpha: 1.0,
    }
}

/// Whether the range button would cover a gain label's digits centred on canvas row `row`
/// (their ink, [`DB_LABEL_ROWS`] centred on the row, reaching the button's
/// rows): at any height from 384 only `+5` at range 6, below H 436.645.
fn under_range_button(layout: &Layout, row: f64) -> bool {
    let b = layout.range_button();
    let (top, bottom) = (
        row as f32 - DB_LABEL.rows / 2.0,
        row as f32 + DB_LABEL.rows / 2.0,
    );
    top < b.y + b.height && bottom > b.y
}

/// The gain labels as drawn, top to bottom (the gain set without +range):
/// right-aligned at x W − 26 (the gain side), the digits centred on the label's dB row, each on its plate (right
/// edge W − 23.5, 15 high, centred on the row); a label the range button would cover is not
/// drawn, nor its plate — its grid line stays.
pub fn gain_labels(layout: &Layout) -> impl Iterator<Item = Placed> + '_ {
    layout
        .db_labels()
        .filter(move |l| !under_range_button(layout, l.centre_y))
        .map(move |l| right_aligned(&l, DB_LABEL, l.centre_y))
}

/// The analyzer labels as drawn, 0 dB down (the analyzer set on the analyzer range's map):
/// right-aligned at x 59 (the level side), the digits centred on the level's row (the layout's label box sits
/// [`LABEL_CENTRE_ABOVE_LINE`](k::LABEL_CENTRE_ABOVE_LINE) above it), each on its plate (right edge
/// 61.5).
pub fn gray_labels(layout: &Layout) -> impl Iterator<Item = Placed> + '_ {
    layout.gray_labels().map(move |l| {
        let row = l.centre_y + k::LABEL_CENTRE_ABOVE_LINE;
        right_aligned(&l, GRAY_LABEL, row)
    })
}

/// Every scale label's plate as drawn now: the frequency labels' with the readout at `readout_x`,
/// then the gain and analyzer labels'. The one
/// list of the plated labels (the knock-out under a dot, reads it).
pub(crate) fn plates(layout: &Layout, readout_x: Option<f64>) -> impl Iterator<Item = Plate> + '_ {
    freq_labels(layout, readout_x)
        .chain(gain_labels(layout))
        .chain(gray_labels(layout))
        .map(|l| l.plate)
}

/// The knock-out box of the frequency label `label` (defined here, drawn by part f): its
/// advance centred on its line grown by [`KNOCK_PAD`], rows H − 14 … H − 3 — inside its plate.
#[must_use]
pub fn knockout_box(layout: &Layout, label: &Label) -> Rectangle {
    let c = freq_label_centre(label);
    let half = advance(label.text, FREQ_LABEL.font, FREQ_LABEL.size) / 2.0 + KNOCK_PAD;
    let bottom = layout.plot_bottom() as f32;
    let top = bottom - KNOCK_TOP_ABOVE_PLOT_BOTTOM;
    Rectangle::new(
        Point::new(c - half, top),
        Size::new(
            2.0 * half,
            KNOCK_TOP_ABOVE_PLOT_BOTTOM - KNOCK_BOTTOM_ABOVE_PLOT_BOTTOM,
        ),
    )
}

/// Fills each label's plate in the plot's colour (`--c-plot`, opaque).
fn draw_plates(frame: &mut Frame, labels: &[Placed]) {
    let colour = theme::palette().display_bg_mid;
    for p in labels.iter().map(|l| l.plate) {
        let radius = border::Radius::from(p.radius);
        frame.fill(
            &Path::rounded_rectangle(p.rect.position(), p.rect.size(), radius),
            colour,
        );
    }
}

/// How far into its whole pixel the top handed to the renderer is set, px: any fraction under ½
/// keeps the pixel under the renderer's truncation (cosmic-text's "hinting in Y axis") and under a
/// rounding one, clear of float error either way.
const TEXT_TOP_INTO_PIXEL: f32 = 0.25;
const _: () = assert!(TEXT_TOP_INTO_PIXEL > 0.0 && TEXT_TOP_INTO_PIXEL < 0.5);

/// Whole pixels from the top of a `style` line box to the baseline the renderer draws `content`
/// on: cosmic-text's `line_y` (the font's ascent and descent centred in the [`TextStyle::rows`]
/// line), rounded as both of iced's text renderers round it (`iced_tiny_skia` `text::draw`,
/// cryoglyph `text_render`).
pub(crate) fn drawn_baseline_below_top(style: TextStyle, content: &str) -> f32 {
    use iced::advanced::graphics::text::cosmic_text::{Buffer, Metrics};
    use iced::advanced::graphics::text::{font_system, to_attributes, to_shaping};
    use iced::widget::text::Shaping;

    let mut system = font_system()
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let raw = system.raw();
    let mut buffer = Buffer::new(raw, Metrics::new(style.size, style.rows));
    buffer.set_size(raw, None, None);
    let shaping = to_shaping(Shaping::default(), content);
    buffer.set_text(raw, content, &to_attributes(style.font), shaping, None);
    buffer.shape_until_scroll(raw, false);
    buffer
        .layout_runs()
        .next()
        .map_or(style.rows, |run| run.line_y)
        .round()
}

/// The cap-box top to hand the renderer for `content` in `style` asked at canvas row `top`, so
/// that the drawn baseline is the pixel boundary nearest the asked one (`top` + rows). The
/// renderer puts a text's line box on a whole pixel by truncating its top (cosmic-text 0.15
/// `LayoutGlyph::physical`: `truncf` of the glyph's y, then the rounded `line_y`), so a top asked
/// between pixels drew its ink up to one pixel high — `floor`, not the nearest (built audit
/// session 46, l. 32 – 34). The product's scale labels go through here;
/// at the harness's scale 1.
#[must_use]
pub fn drawn_text_top(style: TextStyle, content: &str, top: f32) -> f32 {
    snap_edge(top + style.rows) - drawn_baseline_below_top(style, content) + TEXT_TOP_INTO_PIXEL
}

/// Draws each label's text in `style` at `colour` × its opacity, on the baseline nearest its
/// asked one ([`drawn_text_top`]).
fn draw_texts(frame: &mut Frame, labels: &[Placed], style: TextStyle, colour: Color) {
    for l in labels {
        let top = drawn_text_top(style, l.text, l.top);
        TextStyle {
            colour: Color {
                a: colour.a * l.alpha,
                ..colour
            },
            ..style
        }
        .draw(frame, l.text, l.x, top);
    }
}

/// The frequency and gray (analyzer) labels with no hover readout ([`draw_scale_labels_near`]).
pub fn draw_scale_labels(frame: &mut Frame, layout: &Layout) {
    draw_scale_labels_near(frame, layout, None);
}

/// The frequency and gray (analyzer) labels with the hover readout of a pointer at `readout_x`:
/// L12a (every frequency plate, then the labels) and L12c / L12e (the analyzer plates, then
/// labels) — the band canvas's, over the curves, fills, stems and lasso;
/// plates before every text (iced draws a canvas's text after its geometry).
pub fn draw_scale_labels_near(frame: &mut Frame, layout: &Layout, readout_x: Option<f64>) {
    let palette = theme::palette();
    let freq: Vec<Placed> = freq_labels(layout, readout_x).collect();
    let gray: Vec<Placed> = gray_labels(layout).collect();
    draw_plates(frame, &freq);
    draw_texts(frame, &freq, FREQ_LABEL, palette.label_dim);
    draw_plates(frame, &gray);
    draw_texts(frame, &gray, GRAY_LABEL, palette.scale_gray);
}

/// The yellow-role dB labels, "0" included: L12b (their plates) and L12d of the layer order.
pub fn draw_gain_labels(frame: &mut Frame, layout: &Layout) {
    let gain: Vec<Placed> = gain_labels(layout).collect();
    draw_plates(frame, &gain);
    draw_texts(frame, &gain, DB_LABEL, theme::palette().db_label);
}

/// Draws the gain labels, the range-button text and the meter readout ([`draw_gain_labels`],
/// [`draw_range_text`], [`draw_meter_readout`]; the spike's labels layer).
pub fn draw_top_text(frame: &mut Frame, layout: &Layout, meter: &MeterDraw) {
    draw_gain_labels(frame, layout);
    draw_range_text(frame, layout);
    draw_meter_readout(frame, layout, meter);
}

/// The peak readout's block: [`Layout::meter_readout_block`] (x 1 … 31 × 58 … 73 on the product,
/// 30 × 15). Its look only: the press rectangle is [`Layout::meter_readout`] (the function's, F6).
#[must_use]
pub fn meter_readout_block(layout: &Layout) -> Rectangle {
    layout.meter_readout_block()
}

/// The meter's readout of `meter` (L13b's block and text): the block
/// ([`meter_readout_block`]) in the plot's colour, then the text — "-INF" until a signal arrived
/// — its advance centred on the block's centre and its cap box centred on the block's
/// middle row. In the warning state the block takes `--mt-warn` (`meter_clip`) and the
/// text `--mt-warn-text` (`display_bg_mid`), place, size and text unchanged. Nothing while
/// metering is off.
pub fn draw_meter_readout(frame: &mut Frame, layout: &Layout, meter: &MeterDraw) {
    if meter.off {
        return;
    }
    let palette = theme::palette();
    let (fill, ink) = if meter.warning() {
        (palette.meter_clip, palette.display_bg_mid)
    } else {
        (palette.display_bg_mid, palette.ink)
    };
    let block = meter_readout_block(layout);
    let radius = border::Radius::from(LABEL_BLOCK_RADIUS);
    let path = Path::rounded_rectangle(block.position(), block.size(), radius);
    frame.fill(&path, fill);
    let middle_row = f64::from(block.y + block.height / 2.0).floor();
    TextStyle {
        colour: ink,
        ..READOUT
    }
    .draw(
        frame,
        &readout_text(meter.readout),
        block.x + block.width / 2.0,
        cap_top(middle_row, READOUT.rows),
    );
}

/// The meter's groove: the two tracks' span ([`Layout::meter_tracks`])
/// outset by [`METER_GROOVE_PAD`](k::METER_GROOVE_PAD) in x only, the tracks' own rows in y.
#[must_use]
pub fn meter_groove(layout: &Layout) -> Rectangle {
    let [a, b] = layout.meter_tracks();
    let pad = k::METER_GROOVE_PAD as f32;
    let left = a.x.min(b.x) - pad;
    let right = (a.x + a.width).max(b.x + b.width) + pad;
    Rectangle::new(Point::new(left, a.y), Size::new(right - left, a.height))
}

/// One filled rounded block of the meter's drawing ([`meter_parts`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeterPart {
    /// Its rectangle, canvas px.
    pub rect: Rectangle,
    /// Its corner radius, px.
    pub radius: f32,
    /// Its fill.
    pub colour: Color,
}

/// Index of the groove in [`meter_parts`]; the lit parts are at 1 and 2, the hold marks at 3
/// and 4 (left track first).
pub const GROOVE_PART: usize = 0;

/// How many blocks [`meter_parts`] gives: the groove, two lit parts, two hold marks. An over has
/// no mark of its own.
pub const METER_PARTS: usize = 5;

/// The meter's blocks of `meter` in `layout`, in drawing order: the groove, the two
/// lit parts, the two hold marks (each in its over state's colour while its track's over flag is
/// on); `None` for a part not drawn, and nothing while metering is off.
/// Rows are the function's whole rows (`MeterDraw`); a lit part ends on the groove's last row,
/// read from the tracks' rectangle; a mark's top is never above the function's first
/// row, [`meter_rows`]' first, in either state.
#[must_use]
pub fn meter_parts(layout: &Layout, meter: &MeterDraw) -> [Option<MeterPart>; METER_PARTS] {
    let mut parts = [None; METER_PARTS];
    if meter.off {
        return parts;
    }
    let palette = theme::palette();
    let groove = meter_groove(layout);
    if groove.height > 0.0 {
        parts[GROOVE_PART] = Some(MeterPart {
            rect: groove,
            radius: METER_GROOVE_RADIUS,
            colour: palette.meter_track,
        });
    }
    let (first_row, _) = meter_rows(layout);
    let rows = k::METER_HOLD_ROWS as i32;
    let mark = |track: Rectangle, top: i32, colour: Color| MeterPart {
        rect: Rectangle::new(
            Point::new(track.x, top as f32),
            Size::new(track.width, rows as f32),
        ),
        radius: METER_CLIP_RADIUS,
        colour,
    };
    // A mono key draws its slot 0 alone, on the one centred track: slot 1 is never read,
    // so its parts stay `None` whatever a key built by hand holds there.
    let (tracks, drawn) = if meter.mono {
        let one = layout.meter_mono_track();
        ([one, one], 1)
    } else {
        (layout.meter_tracks(), 2)
    };
    for (i, track) in tracks.into_iter().enumerate().take(drawn) {
        let end = track.y + track.height;
        parts[1 + i] = meter.bars[i].map(|row| {
            let height = end - row as f32;
            MeterPart {
                rect: Rectangle::new(
                    Point::new(track.x, row as f32),
                    Size::new(track.width, height),
                ),
                radius: METER_BAR_RADIUS.min(height / 2.0),
                colour: palette.meter_bar,
            }
        });
        // The over state is the hold mark's colour (`--c-meter-over` = `meter_clip`),
        // in the hold mark's place.
        let colour = if meter.overs[i] {
            palette.meter_clip
        } else {
            palette.meter_hold
        };
        parts[3 + i] =
            meter.holds[i].map(|row| mark(track, (row - (rows - 1) / 2).max(first_row), colour));
    }
    parts
}

/// The output meter of `meter`: every
/// block of [`meter_parts`] in its order — the groove, the lit parts, the hold marks in either
/// state — L13b's geometry. Nothing while metering is off.
pub fn draw_meter(frame: &mut Frame, layout: &Layout, meter: &MeterDraw) {
    for part in meter_parts(layout, meter).into_iter().flatten() {
        let radius = border::Radius::from(part.radius);
        let path = Path::rounded_rectangle(part.rect.position(), part.rect.size(), radius);
        frame.fill(&path, part.colour);
    }
}

/// The range-button value `text` as one run in [`RANGE_TEXT`], centred on the button `rect`'s
/// centre, its digit box [`RANGE_TEXT_TOP_BELOW_BUTTON`] below its top — the
/// same place in every state.
fn range_value(frame: &mut Frame, rect: Rectangle, text: &str) {
    let centre = rect.x + rect.width / 2.0;
    let top = rect.y + RANGE_TEXT_TOP_BELOW_BUTTON;
    TextStyle {
        colour: theme::palette().range_text,
        ..RANGE_TEXT
    }
    .draw(frame, text, centre, top);
}

/// The range-button value on `layout`'s button, [`range_text`] ([`range_value`]).
pub(crate) fn draw_range_text(frame: &mut Frame, layout: &Layout) {
    range_value(frame, layout.range_button(), &range_text(layout));
}

/// The range button's corner radius, px (`--r-chip`).
pub const RANGE_BUTTON_RADIUS: f32 = 7.0;

/// The range button's state as drawn: its fill only — the block, its place and its
/// value are the same in each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeButtonLook {
    /// `--c-chip`.
    Rest,
    /// The pointer on its press rectangle: `--c-chip-hover`.
    Pointed,
    /// Pressed and while its list is open: `--c-chip-press`.
    Pressed,
}

impl RangeButtonLook {
    /// The block's fill in the current palette.
    #[must_use]
    pub fn fill(self) -> Color {
        let p = theme::palette();
        match self {
            RangeButtonLook::Rest => p.bar_chip,
            RangeButtonLook::Pointed => p.chip_hover,
            RangeButtonLook::Pressed => p.bar_item_open_fill,
        }
    }
}

/// The range button in `look` (one drawing, two callers — canvas 4's L13a at rest and
/// pointed at, the range list's layer pressed over its list): the block `rect` (its press
/// rectangle), corners [`RANGE_BUTTON_RADIUS`], no edge, and its value `text` ([`range_value`]).
pub fn range_button(frame: &mut Frame, rect: Rectangle, look: RangeButtonLook, text: &str) {
    range_block(frame, rect, look.fill());
    range_value(frame, rect, text);
}

/// The range button's block `rect` in `fill`, corners [`RANGE_BUTTON_RADIUS`].
fn range_block(frame: &mut Frame, rect: Rectangle, fill: Color) {
    let radius = border::Radius::from(RANGE_BUTTON_RADIUS);
    let path = Path::rounded_rectangle(rect.position(), rect.size(), radius);
    frame.fill(&path, fill);
}

/// The range button's fill at rest over its whole box ([`range_block`]; the spike's empty
/// display, whose labels layer draws the value: [`draw_range_text`]).
pub fn draw_range_button(frame: &mut Frame, layout: &Layout) {
    let (_, height) = window(layout);
    let (fill, _border) = range_button_shades(height);
    range_block(frame, layout.range_button(), fill);
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod product_tests;

#[cfg(test)]
mod ds_tests;

#[cfg(test)]
mod text_rows_product_tests;
