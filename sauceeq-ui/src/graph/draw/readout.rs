//! The hover readout: the frequency under the pointer as
//! a short text in the frequency label row, centred on the pointer's column ("991.2 Hz",
//! "1227 Hz").
//!
//! **Function.** Which text a pointer x gives ([`text`]): the measured readout
//! map [`Layout::freq_of_pointer`] (it follows a zoomed view), formatted by
//! `sauceeq_dsp::units::format::format_frequency_short` (4 significant digits, every integer digit
//! kept, so integer Hz from 1 kHz). Where it shows at all: [`frequency`], the one rule, on the
//! pointer columns x 41 … 1145 at 1187 px. When it shows (not on a dot or a control; no button
//! held but a left press that has not become a drag) is the machine's:
//! `graph::interaction::hover::readout_x` puts the pointer x in `Hover::readout_x`.
//!
//! **Look (SauceEQ's own).** A plate in
//! `--c-plot` of its own, never clamped (pad [`theme::HOVER_READOUT_PAD_PX`], corners
//! [`PLATE_RADIUS`]), on every layout (the reference layout, test
//! equipment, no longer keeps a look of its own); the labels give way ([`LabelRamp`]): one whose
//! text comes within [`LABEL_CLEAR_PX`] of the plate is not drawn, one nearer than
//! [`LABEL_RAMP_REACH_PX`] fades with nearness (`scales` draws them).
//!
//! **Layers.** A cache layer of its own on the band canvas (`graph::Layers::readout`), over the
//! others, cleared only when the readout's x changes. iced draws a canvas's text after all of
//! that canvas's geometry, and the `Stack` of `graph::element` draws the band canvas after the
//! backdrop canvas, text included. So the backing (band-canvas geometry) lies over everything the
//! backdrop drew in its box — the frequency labels (backdrop text), the grid, the analyzer — and
//! over what the band canvas's lower layers drew there (curves and fills that cross the strip);
//! the readout's text (band-canvas text) lies over the backing, with the yellow dB labels and the
//! range-button text, none of which reaches the label strip.

use iced::widget::canvas::{Frame, Path};
use iced::{Font, Point, Rectangle, Size, border};
use sauceeq_dsp::units::format::format_frequency_short;

use super::scales::{self, FREQ_LABEL, TextStyle};
use crate::bar::draw::advance;
use crate::graph::layout::Layout;
use crate::theme;

/// The readout's text style: the frequency labels' rows and size in
/// [`theme::HOVER_READOUT_TEXT`], centred on its anchor, in Nunito 850 (`--fw-value`).
pub const STYLE: TextStyle = TextStyle {
    colour: theme::HOVER_READOUT_TEXT,
    font: theme::FONT_VALUE,
    ..FREQ_LABEL
};

/// The readout's face: the face [`STYLE`]'s text is drawn in (`scales::TextStyle::draw` draws in
/// its style's face). `Regions::PRODUCT` measures the plate in it;
/// [`place`] reads the layout's `Regions::text`, so the reference keeps its own face.
pub const FACE: Font = STYLE.font;
/// The frequency labels' face as the product's label ramp measures them: the face
/// `scales::FREQ_LABEL` is drawn in.
pub const LABEL_FACE: Font = FREQ_LABEL.font;

/// The frequency the readout shows for a pointer at `x` on `layout` (the measured readout map,
/// [`Layout::freq_of_pointer`]), whatever it is; `None` off the readout's columns
/// ([`Layout::readout_columns`]: x 41 … 1145 at 1187 px, in every view), where it does not show.
/// The pointer is on column ⌊x⌋.
// VERIFIED (measured at x 40 and zoomed): a column rule, not a frequency rule.
#[must_use]
pub fn frequency(layout: &Layout, x: f64) -> Option<f64> {
    let (first, last) = layout.readout_columns();
    let shown = (first..=last).contains(&x.floor());
    shown.then(|| layout.freq_of_pointer(x))
}

/// The readout's text for a pointer at `x` ("991.2 Hz", "1227 Hz"); `None` where it does not
/// show ([`frequency`]).
#[must_use]
pub fn text(layout: &Layout, x: f64) -> Option<String> {
    frequency(layout, x).map(format_frequency_short)
}

/// The product's readout text centre, px left of the pointer's x ("centred 1.25 px
/// left of the pointer's column"; the function's place, 1 – 1.5 px left of the pointer).
pub const LEFT_OF_POINTER: f32 = 1.25;
/// The product's readout plate rows, px: rows H − 14 … H (`--sz-readout-h` 14).
pub const PLATE_H: f64 = 14.0;
const _: () = assert!(LEFT_OF_POINTER > 1.249 && LEFT_OF_POINTER < 1.251);
const _: () = assert!(PLATE_H > 13.99 && PLATE_H < 14.01);
/// The readout plate's corner radius, px (`--r-label`): the scale labels' plates'.
pub const PLATE_RADIUS: f32 = theme::LABEL_RADIUS;
const _: () = assert!(PLATE_RADIUS > 3.99 && PLATE_RADIUS < 4.01);
const _: () = assert!(theme::HOVER_READOUT_PAD_PX > 4.99 && theme::HOVER_READOUT_PAD_PX < 5.01);

/// Where the readout for a pointer at `x` goes: its text, the canvas x its text is centred on and
/// its plate; `None` where it does not show. The text is measured in the layout's type
/// (`Regions::text`'s readout pair). Centred
/// [`LEFT_OF_POINTER`] left of the pointer's x, the plate the text's whole-px advance +
/// [`theme::HOVER_READOUT_PAD_PX`] a side on rows H − [`PLATE_H`] … H, its edges unsnapped and
/// unclipped (at x 41: 10.25 … 69.25).
#[must_use]
pub fn place(layout: &Layout, x: f64) -> Option<(String, f32, Rectangle)> {
    let content = text(layout, x)?;
    let t = &layout.regions().text;
    let top = (layout.plot_bottom() - PLATE_H) as f32;
    let centre = x as f32 - LEFT_OF_POINTER;
    let half = whole_px_advance(&content, t.readout_face, t.readout_px) / 2.0
        + theme::HOVER_READOUT_PAD_PX;
    let plate = Rectangle::new(
        Point::new(centre - half, top),
        Size::new(2.0 * half, PLATE_H as f32),
    );
    Some((content, centre, plate))
}

/// Px between a frequency label's text and the readout's backing under which the label is not
/// drawn ("within 3 px of the readout's plate").
pub const LABEL_CLEAR_PX: f32 = 3.0;
/// Distance, px, between a frequency label's centre and the readout's from which the label is
/// drawn at full (97).
pub const LABEL_RAMP_REACH_PX: f32 = 97.0;
const _: () = assert!(LABEL_CLEAR_PX > 2.99 && LABEL_CLEAR_PX < 3.01);
const _: () = assert!(LABEL_RAMP_REACH_PX > 96.99 && LABEL_RAMP_REACH_PX < 97.01);

/// `text`'s whole-px advance in `face` at `px`: each glyph's advance rounded, summed — the boards'
/// layout, which the label ramp measures in ("whole-px advances": `991.2 Hz` 49 for
/// the shipped 48.47, `500` 21 for 20.70).
#[must_use]
pub fn whole_px_advance(text: &str, face: Font, px: f32) -> f32 {
    let mut glyph = [0_u8; 4];
    text.chars()
        .map(|c| advance(c.encode_utf8(&mut glyph), face, px).round())
        .sum()
}

/// How the frequency labels give way to the readout of one pointer x: the readout's
/// centre, the distance from it at which a
/// label's centre is d₀ less the label's half width (readout text / 2 + the backing's pad +
/// `clear`, in whole-px advances) and the reach.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabelRamp {
    /// The readout text's centre, canvas x ([`place`]).
    pub centre: f32,
    /// d₀ without the label's half width, px.
    pub near: f32,
    /// The distance from which a label is drawn at full, px.
    pub reach: f32,
}

impl LabelRamp {
    /// The ramp of the readout for a pointer at `x` on `layout`; `None` where no readout shows.
    #[must_use]
    pub fn of(layout: &Layout, x: Option<f64>) -> Option<Self> {
        let (content, centre, _) = place(layout, x?)?;
        let t = &layout.regions().text;
        let text = whole_px_advance(&content, t.readout_face, t.readout_px);
        Some(LabelRamp {
            centre,
            near: text / 2.0 + theme::HOVER_READOUT_PAD_PX + LABEL_CLEAR_PX,
            reach: LABEL_RAMP_REACH_PX,
        })
    }

    /// Whether a label centred at canvas x `centre` is drawn at less than full.
    #[must_use]
    pub fn reaches(&self, centre: f32) -> bool {
        (centre - self.centre).abs() < self.reach
    }

    /// The opacity of the frequency label `label` centred at canvas x `centre` on `layout`:
    /// (d − d₀) / (reach − d₀), d the distance between the two centres, d₀ = [`Self::near`] +
    /// the label's whole-px advance / 2 — 0 (not drawn) to d₀, 1 from the reach on.
    #[must_use]
    pub fn alpha(&self, layout: &Layout, label: &str, centre: f32) -> f32 {
        let d = (centre - self.centre).abs();
        if d >= self.reach {
            return 1.0;
        }
        let t = &layout.regions().text;
        let d0 = self.near + whole_px_advance(label, t.label_face, t.label_px) / 2.0;
        if d <= d0 {
            0.0
        } else {
            ((d - d0) / (self.reach - d0)).min(1.0)
        }
    }
}

/// The `scales` cache's key for the ramp (rule C: the frequency labels
/// clear under the readout's condition): the pointer x while its readout reaches a frequency
/// label ([`LabelRamp::reaches`]), else `None` — so a readout moving where it reaches no label
/// redraws no label.
#[must_use]
pub fn ramp_key(layout: &Layout, x: Option<f64>) -> Option<f64> {
    let ramp = LabelRamp::of(layout, x)?;
    layout
        .freq_labels()
        .any(|l| ramp.reaches(scales::freq_label_centre(&l)))
        .then_some(x?)
}

/// Draws the readout for a pointer at `x` (layer L14): its plate in `--c-plot` with
/// [`PLATE_RADIUS`], then its text in `--c-ink` on the frequency labels' baseline H − 4.5
/// ([`place`]). Nothing where it does not show.
pub fn draw(frame: &mut Frame, layout: &Layout, x: f64) {
    let Some((content, centre, plate)) = place(layout, x) else {
        return;
    };
    let palette = theme::palette();
    let (at, size) = (plate.position(), plate.size());
    let path = Path::rounded_rectangle(at, size, border::Radius::from(PLATE_RADIUS));
    frame.fill(&path, palette.display_bg_mid);
    let baseline = layout.plot_bottom() as f32 - scales::FREQ_BASELINE_ABOVE_PLOT_BOTTOM;
    let top = scales::drawn_text_top(STYLE, &content, baseline - STYLE.rows);
    TextStyle {
        colour: palette.hover_readout_text,
        ..STYLE
    }
    .draw(frame, &content, centre, top);
}

#[cfg(test)]
mod product_tests;
