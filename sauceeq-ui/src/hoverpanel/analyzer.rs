//! The analyzer drawer's inside (the drawer's design, part f2): Pre, Post, Freeze and the four
//! setting rows, drawn over the drawer's block ([`super::layer::Block`]) at the machine's α.
//!
//! Part P2a draws the three wells of the top row (the drawer sheet's wells, Freeze and states;
//! texts `Pre`, `Post`, `Freeze`); P2b-2 draws the four setting rows ([`rows`]: the setting rows,
//! their labels and values), their lists are P2b-1's. Each well takes the band
//! controls' one well rule ([`well_look`]): off its well fill and `--c-ink-2` text, on
//! `--c-chip-on` and `--c-chip-on-text`; pointed at, `--band-multi-pop` at `--op-well-hover`
//! over the fill; pressed, the same at `--op-well-press` over the present fill — Freeze, which
//! switches on its press, shows the pressed tint over its on fill while held. Every
//! state is drawn at once (no fade between states); the app builds the look (`app::analyzer_panel::look`) and the
//! layer redraws when it, the pointed-at or the pressed control changes. The fade multiplies every
//! colour by α (answer 5: element by element until group opacity exists).
//!
//! Freeze's press machine is [`freeze`].

pub mod freeze;
pub mod rows;
#[cfg(test)]
mod rows_tests;
#[cfg(test)]
mod scale_tests;

use iced::alignment::Vertical;
use iced::widget::canvas::{Frame, Path, Text};
use iced::widget::text::{Alignment, LineHeight};
use iced::{Color, Pixels, Point, Rectangle};

use super::controls::{Control, Setting};
use crate::backend::{AnalyzerRange, AnalyzerResolution, AnalyzerSpeed};
use crate::bar::draw::{TEXT_FACE, TEXT_PX};
use crate::bar::layout::TEXT_ROWS;
use crate::panel::fade::solid_at;
use crate::panel::widget::{Tint, WellLook, WellState, well_look};
use crate::theme;

/// The wells' corner radius (`--r-btn` 8).
pub const WELL_RADIUS: f32 = 8.0;

/// The three wells of the top row, left to right, with their texts.
pub const TOP_ROW: [(Control, &str); 3] = [
    (Control::Pre, PRE_TEXT),
    (Control::Post, POST_TEXT),
    (Control::Freeze, FREEZE_TEXT),
];

/// Pre's text.
pub const PRE_TEXT: &str = "Pre";
/// Post's text.
pub const POST_TEXT: &str = "Post";
/// Freeze's text.
pub const FREEZE_TEXT: &str = "Freeze";

/// What the analyzer drawer's inside is drawn from (the sources, Freeze, the settings).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AnalyzerLook {
    /// The pre-EQ spectrum on.
    pub pre: bool,
    /// The post-EQ spectrum on.
    pub post: bool,
    /// Freeze on.
    pub freeze: bool,
    /// The Range setting.
    pub range: AnalyzerRange,
    /// The Resolution setting.
    pub resolution: AnalyzerResolution,
    /// The Speed setting.
    pub speed: AnalyzerSpeed,
    /// The Tilt setting in dB/oct.
    pub tilt_db_per_oct: f64,
    /// The setting whose choice list is open (the "list open" state): its value well takes
    /// `--c-chip-press` and no well takes a pointed-at or pressed tint. `None` until
    /// the lists exist (part P2b-1 sets it).
    pub list_open: Option<Setting>,
}

impl AnalyzerLook {
    /// Whether `control`'s well is on (engaged); a setting value never is.
    #[must_use]
    pub fn on(&self, control: Control) -> bool {
        match control {
            Control::Pre => self.pre,
            Control::Post => self.post,
            Control::Freeze => self.freeze,
            _ => false,
        }
    }
}

/// The state `control`'s well is drawn in: engaged when on, the pressed tint while its press is
/// held, else the pointed-at tint while the pointer is on it; none while a choice list
/// is open (tints only with no list open). No drawer control dims.
#[must_use]
pub fn well_state(
    look: &AnalyzerLook,
    control: Control,
    pointed: Option<Control>,
    pressed: Option<Control>,
) -> WellState {
    let tint = if look.list_open.is_some() {
        None
    } else if pressed == Some(control) {
        Some(Tint::Pressed)
    } else if pointed == Some(control) && pressed.is_none() {
        Some(Tint::Pointed)
    } else {
        None
    };
    WellState {
        engaged: look.on(control),
        dimmed: false,
        tint,
    }
}

/// The colours of `control`'s well: [`well_look`] with `--c-ink-2` its rest text and
/// `--band-multi-pop` its tint (no band shown).
#[must_use]
pub fn well_colours(
    look: &AnalyzerLook,
    control: Control,
    pointed: Option<Control>,
    pressed: Option<Control>,
) -> WellLook {
    let palette = theme::palette();
    let state = well_state(look, control, pointed, pressed);
    well_look(state, palette.ink_2, palette.band_multi_pop)
}

/// Draws the analyzer drawer's inside into `frame` on the drawer's `rect` at `alpha`, with the
/// control under the pointer (`pointed`) and the control held pressed (`pressed`).
pub fn draw(
    frame: &mut Frame,
    rect: Rectangle,
    look: &AnalyzerLook,
    alpha: f32,
    pointed: Option<Control>,
    pressed: Option<Control>,
) {
    let fade = |c: Color| Color {
        a: c.a * alpha,
        ..c
    };
    for (control, text) in TOP_ROW {
        let area = control.area();
        let at = Point::new(rect.x + area.x, rect.y + area.y);
        let colours = well_colours(look, control, pointed, pressed);
        let shape = Path::rounded_rectangle(at, area.size(), WELL_RADIUS.into());
        frame.fill(&shape, fade(colours.fill));
        if let Some(tint) = colours.tint {
            frame.fill(&shape, fade(tint));
        }
        // The line box centred on the well, its top on the whole row it starts in: the renderer
        // truncates a glyph's device y, so a top on a fraction of a row (46 − 8.46 / 2 = 41.77)
        // would land `fraction × scale` rows higher at each scale; from row 41 it is 41 × the
        // scale at every scale, and at 100 % the same row as before.
        let top = (at.y + area.height / 2.0 - TEXT_ROWS / 2.0).floor();
        frame.fill_text(Text {
            content: text.to_owned(),
            position: Point::new(at.x + area.width / 2.0, top),
            color: solid_at(colours.glyph, &[colours.fill], alpha),
            size: Pixels(TEXT_PX),
            line_height: LineHeight::Absolute(Pixels(TEXT_ROWS)),
            font: TEXT_FACE,
            align_x: Alignment::Center,
            align_y: Vertical::Top,
            ..Text::default()
        });
    }
    rows::draw(frame, rect.position(), look, alpha, pointed, pressed);
}
