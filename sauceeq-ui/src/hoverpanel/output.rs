//! The output drawer's inside (the drawer's design, part g): the output gain knob, the Depth
//! slider and the three toggles, drawn over the drawer's block ([`super::layer::Block`]) at the
//! machine's α.
//!
//! Part P4a builds the Depth slider and the three toggles, each
//! well with its pointed-at and pressed tint; P4b the output knob, its label and
//! value ([`knob`]). No pan control and no cell for
//! one (the design drops it). What is drawn is laid out first as plain parts ([`knob::dial`], [`slider`],
//! [`toggles`]) so its geometry and roles are testable without a renderer; [`draw`]
//! fills them, every colour at the machine's α (element by element until the fork has a
//! group-opacity layer: answer 5). The look values are this file's constants and palette roles
//! (a re-design changes them there); the press areas are the layout's (`super::constants`, through [`Control::area`]).

pub mod knob;
pub mod slider;

use iced::alignment::Vertical;
use iced::widget::canvas::path::Arc;
use iced::widget::canvas::{Frame, LineCap, Path, Stroke, Text};
use iced::widget::text::{Alignment, LineHeight};
use iced::{Color, Font, Pixels, Point, Radians, Rectangle, Size, Vector, border};

use super::controls::Control;
use crate::bar::output::gain_scale_text;
use crate::panel::fade::solid_at;
use crate::theme;

/// The well's corners, px (`--r-btn` 8): the slider's well and the toggles.
pub const WELL_RADIUS: f32 = 8.0;
/// The Depth label's top-left from the drawer's top-left (the design: (8, 66)).
pub const DEPTH_LABEL_AT: (f32, f32) = (8.0, 66.0);
/// The Depth value's right edge and top from the drawer's top-left (the design: right-aligned to
/// x 129 at y 66).
pub const DEPTH_VALUE_AT: (f32, f32) = (129.0, 66.0);
/// The groove's left end inside the well, px (`--sz-slider-in` 10); it runs the travel
/// ([`slider::DEPTH_TRAVEL_PX`], to 111).
pub const GROOVE_IN: f32 = 10.0;
/// The groove's top inside the well, px (6 high, centred: rows 10 … 16 of the 26).
pub const GROOVE_TOP: f32 = 10.0;
/// The groove's height, px (`--sz-groove` 6).
pub const GROOVE_HEIGHT: f32 = 6.0;
/// The groove's corners, px (`--r-groove` 6, clamped to half the groove's height).
pub const GROOVE_RADIUS: f32 = 3.0;
/// The centre mark's top inside the well, px (`--sz-slider-mark-y` 3); its radius is the
/// knobs' default dot's (`--sz-dial-marker`, [`theme::KNOB_DEFAULT_DOT_PX`]).
pub const MARK_TOP: f32 = 3.0;
/// The head's centre row inside the well, px (the groove's middle row, 13); its radius is the
/// knobs' head's (`--sz-dial-head`, [`theme::KNOB_HEAD_PX`]).
pub const HEAD_ROW: f32 = 13.0;
/// The Depth label.
pub const DEPTH_TEXT: &str = "Depth";
/// The toggles' texts.
pub const PHASE_INVERT_TEXT: &str = "Phase invert";
pub const AUTO_GAIN_TEXT: &str = "Auto gain";
pub const METER_TEXT: &str = "Meter";
/// The Depth label's type (`--fs-bar` / `--fw-bar`).
const LABEL_FACE: Font = crate::bar::draw::TEXT_FACE;
const LABEL_PX: f32 = crate::bar::draw::TEXT_PX;
/// The Depth value's type (`--fs-value` / `--fw-value`).
const VALUE_FACE: Font = crate::panel::constants::VALUE_TEXT_FACE;
const VALUE_PX: f32 = crate::panel::constants::VALUE_TEXT_PX;
/// The toggles' type (`--fs-label` 10.5 / `--fw-label`); also the knob's label.
const TOGGLE_FACE: Font = theme::FONT_SEMIBOLD;
const TOGGLE_PX: f32 = 10.5;

const _: () = assert!(WELL_RADIUS == 8.0 && GROOVE_IN == 10.0 && GROOVE_HEIGHT == 6.0);
const _: () = assert!(GROOVE_RADIUS * 2.0 <= GROOVE_HEIGHT && MARK_TOP == 3.0);
const _: () = assert!(TOGGLE_PX == 10.5);

/// What the output drawer's inside is drawn from: the output gain, the Depth and the three
/// toggles.
#[derive(Debug, Clone, PartialEq)]
pub struct OutputLook {
    /// The output gain, dB (−∞ = silence).
    pub gain_db: f64,
    /// The Depth factor (1.0 = 100 %).
    pub gain_scale: f64,
    pub phase_invert: bool,
    pub auto_gain: bool,
    pub metering: bool,
}

impl Default for OutputLook {
    /// A fresh instance's (`OutputState::default`): 0 dB, 100 %, phase invert and Auto gain
    /// off, metering on.
    fn default() -> Self {
        Self {
            gain_db: 0.0,
            gain_scale: slider::DEPTH_RESET,
            phase_invert: false,
            auto_gain: false,
            metering: true,
        }
    }
}

/// A well as drawn: its rectangle (window coordinates), its fill and the pointed-at / pressed tint over it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Well {
    pub rect: Rectangle,
    pub fill: Color,
    pub tint: Option<Color>,
}

/// One toggle as drawn: its well and its centred text in its ink.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Toggle {
    pub control: Control,
    pub well: Well,
    pub text: &'static str,
    pub ink: Color,
}

/// The Depth slider as drawn, window coordinates: the well, the groove, the fill
/// between the centre mark and the head (`None` at 100 %), the centre mark's and the head's
/// centres, and the value's text.
#[derive(Debug, Clone, PartialEq)]
pub struct Slider {
    pub well: Well,
    pub groove: Rectangle,
    pub fill: Option<Rectangle>,
    pub mark: Point,
    pub head: Point,
    pub value: String,
}

/// The pointed-at / pressed tint of `control`'s well (and the knob's disc, `--out-dial-hover`): the pressed one while its press is held, else the
/// pointed-at one while the pointer is on it; `--band-multi-pop` at the mode's opacity.
pub fn tint(control: Control, pointed: Option<Control>, pressed: Option<Control>) -> Option<Color> {
    let palette = theme::palette();
    let a = if pressed == Some(control) {
        palette.well_press
    } else if pointed == Some(control) {
        palette.well_hover
    } else {
        return None;
    };
    Some(Color {
        a,
        ..palette.band_multi_pop
    })
}

/// `control`'s press area moved to the drawer at `origin`: its well.
fn well_rect(control: Control, origin: Point) -> Rectangle {
    let a = control.area();
    Rectangle::new(Point::new(origin.x + a.x, origin.y + a.y), a.size())
}

/// The three toggles of the drawer whose top-left is `origin`, in the bar's slot order: off
/// `--c-well` with `--c-ink-2` text, on `--c-chip-on` with `--c-chip-on-text` (as Pre and Post).
#[must_use]
pub fn toggles(
    origin: Point,
    look: &OutputLook,
    pointed: Option<Control>,
    pressed: Option<Control>,
) -> [Toggle; 3] {
    let palette = theme::palette();
    let one = |control, on: bool, text| {
        let (fill, ink) = if on {
            (palette.bar_chip_on, palette.bar_chip_on_text)
        } else {
            (palette.well, palette.ink_2)
        };
        let rect = well_rect(control, origin);
        let tint = tint(control, pointed, pressed);
        Toggle {
            control,
            well: Well { rect, fill, tint },
            text,
            ink,
        }
    };
    [
        one(Control::PhaseInvert, look.phase_invert, PHASE_INVERT_TEXT),
        one(Control::AutoGain, look.auto_gain, AUTO_GAIN_TEXT),
        one(Control::Meter, look.metering, METER_TEXT),
    ]
}

/// The Depth slider of the drawer whose top-left is `origin`: the head at the
/// value's place on the travel ([`slider::travel_share`]).
#[must_use]
pub fn slider(
    origin: Point,
    look: &OutputLook,
    pointed: Option<Control>,
    pressed: Option<Control>,
) -> Slider {
    let rect = well_rect(Control::Depth, origin);
    let travel = slider::DEPTH_TRAVEL_PX as f32;
    let groove = Rectangle::new(
        Point::new(rect.x + GROOVE_IN, rect.y + GROOVE_TOP),
        Size::new(travel, GROOVE_HEIGHT),
    );
    let middle = groove.x + travel / 2.0;
    let head_x = groove.x + travel * slider::travel_share(look.gain_scale) as f32;
    let fill = (head_x != middle).then(|| {
        let (left, right) = (middle.min(head_x), middle.max(head_x));
        Rectangle::new(
            Point::new(left, groove.y),
            Size::new(right - left, GROOVE_HEIGHT),
        )
    });
    let mark_y = rect.y + MARK_TOP + theme::KNOB_DEFAULT_DOT_PX;
    Slider {
        well: Well {
            rect,
            fill: theme::palette().well,
            tint: tint(Control::Depth, pointed, pressed),
        },
        groove,
        fill,
        mark: Point::new(middle, mark_y),
        head: Point::new(head_x, rect.y + HEAD_ROW),
        value: gain_scale_text(look.gain_scale),
    }
}

/// `c` at the machine's `alpha`.
fn fade(c: Color, alpha: f32) -> Color {
    Color {
        a: c.a * alpha,
        ..c
    }
}

/// A text of `px` in `face` at `at`, aligned by `align_x`, its top at `at.y` (`Vertical::Top`)
/// or its middle (`Vertical::Center`).
fn text(content: String, at: Point, face: Font, px: f32, colour: Color, align: Alignment) -> Text {
    Text {
        content,
        position: at,
        color: colour,
        size: Pixels(px),
        line_height: LineHeight::Absolute(Pixels(px)),
        font: face,
        align_x: align,
        align_y: if align == Alignment::Center {
            Vertical::Center
        } else {
            Vertical::Top
        },
        ..Text::default()
    }
}

/// Fills `well` (its shape, then its tint in the same shape) at `alpha`.
fn fill_well(frame: &mut Frame, well: &Well, alpha: f32) {
    let shape = Path::rounded_rectangle(
        well.rect.position(),
        well.rect.size(),
        border::Radius::from(WELL_RADIUS),
    );
    frame.fill(&shape, fade(well.fill, alpha));
    if let Some(t) = well.tint {
        frame.fill(&shape, fade(t, alpha));
    }
}

/// Draws the knob `d` at `alpha` (the band knobs' parts, `knob::widget`): the disc,
/// its tint, the track over the whole sweep, the value arc from 0 dB, the default dot, the head,
/// then its label and value.
fn draw_dial(frame: &mut Frame, d: &knob::Dial, alpha: f32) {
    use crate::knob::constants::{SWEEP_END_DEG, SWEEP_START_DEG};
    use crate::knob::widget::DIAL_RADIUS;
    let palette = theme::palette();
    let disc = Path::circle(d.centre, DIAL_RADIUS);
    frame.fill(&disc, fade(d.disc, alpha));
    if let Some(t) = d.tint {
        frame.fill(&disc, fade(t, alpha));
    }
    let radius = DIAL_RADIUS * theme::KNOB_ARC_RADIUS_R;
    let screen = |deg: f64| Radians((deg as f32 - 90.0).to_radians());
    let ring = |lo: f64, hi: f64| {
        Path::new(|b| {
            b.arc(Arc {
                center: d.centre,
                radius,
                start_angle: screen(lo),
                end_angle: screen(hi),
            });
        })
    };
    let stroke = |colour: Color| {
        Stroke::default()
            .with_color(fade(colour, alpha))
            .with_width(DIAL_RADIUS * theme::KNOB_ARC_WIDTH_R)
            .with_line_cap(LineCap::Round)
    };
    frame.stroke(
        &ring(SWEEP_START_DEG, SWEEP_END_DEG),
        stroke(palette.knob_track),
    );
    if let Some((lo, hi)) = d.arc {
        frame.stroke(&ring(lo, hi), stroke(d.arc_colour));
    }
    let dot = Path::circle(d.dot, theme::KNOB_DEFAULT_DOT_PX);
    frame.fill(&dot, solid_at(palette.ink_2, &[d.disc], alpha));
    frame.fill(
        &Path::circle(d.head, theme::KNOB_HEAD_PX),
        solid_at(palette.ink, &[d.disc, d.arc_colour], alpha),
    );
    let label = knob::LABEL_TEXT.to_owned();
    let ink_2 = fade(palette.ink_2, alpha);
    let left = Alignment::Left;
    frame.fill_text(text(label, d.label_at, TOGGLE_FACE, TOGGLE_PX, ink_2, left));
    let ink = fade(palette.ink, alpha);
    let value = d.value.clone();
    frame.fill_text(text(value, d.value_at, VALUE_FACE, VALUE_PX, ink, left));
}

/// Draws the output drawer's inside into `frame` on the drawer's `rect` at `alpha`, with the
/// control under the pointer (`pointed`) and the control held pressed (`pressed`): the knob
/// ([`draw_dial`]), the slider, the toggles. Drawn order for the slider: well, tint, groove, fill, centre mark, head.
pub fn draw(
    frame: &mut Frame,
    rect: Rectangle,
    look: &OutputLook,
    alpha: f32,
    pointed: Option<Control>,
    pressed: Option<Control>,
) {
    let palette = theme::palette();
    let origin = rect.position();
    let k = Control::OutputKnob;
    draw_dial(
        frame,
        &knob::dial(origin, look.gain_db, tint(k, pointed, pressed)),
        alpha,
    );
    let s = slider(origin, look, pointed, pressed);
    let label_at = origin + Vector::new(DEPTH_LABEL_AT.0, DEPTH_LABEL_AT.1);
    let value_at = origin + Vector::new(DEPTH_VALUE_AT.0, DEPTH_VALUE_AT.1);
    let ink_2 = fade(palette.ink_2, alpha);
    let label = DEPTH_TEXT.to_owned();
    frame.fill_text(text(
        label,
        label_at,
        LABEL_FACE,
        LABEL_PX,
        ink_2,
        Alignment::Left,
    ));
    let ink = fade(palette.ink, alpha);
    let value = s.value.clone();
    frame.fill_text(text(
        value,
        value_at,
        VALUE_FACE,
        VALUE_PX,
        ink,
        Alignment::Right,
    ));
    fill_well(frame, &s.well, alpha);
    let groove = Path::rounded_rectangle(
        s.groove.position(),
        s.groove.size(),
        border::Radius::from(GROOVE_RADIUS),
    );
    frame.fill(&groove, fade(palette.grid_decade, alpha));
    if let Some(f) = s.fill {
        frame.fill_rectangle(f.position(), f.size(), fade(palette.brand, alpha));
    }
    let mark = Path::circle(s.mark, theme::KNOB_DEFAULT_DOT_PX);
    frame.fill(&mark, solid_at(palette.ink_2, &[s.well.fill], alpha));
    let head = solid_at(palette.ink, &[s.well.fill, palette.brand], alpha);
    frame.fill(&Path::circle(s.head, theme::KNOB_HEAD_PX), head);
    for t in toggles(origin, look, pointed, pressed) {
        fill_well(frame, &t.well, alpha);
        let centre = t.well.rect.center();
        let ink = solid_at(t.ink, &[t.well.fill], alpha);
        let content = t.text.to_owned();
        frame.fill_text(text(
            content,
            centre,
            TOGGLE_FACE,
            TOGGLE_PX,
            ink,
            Alignment::Center,
        ));
    }
}
