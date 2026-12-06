//! The output gain's and Depth's typed fields (#43), in the output drawer over their numbers,
//! each opened by a double-click on its number there, or on the same number in the bar, which
//! opens the drawer with the field open (the bar has no field of its own). A double-click on the
//! knob or the slider resets instead (#26). The same field and keys as the band knobs'
//! (`widgets::entry_logic`, hosted by [`super::layer`]): Enter commits, Escape commits as Enter
//! does (`ESCAPE_CANCELS` is false, as the typed field's design has it), a press outside commits
//! and closes, unchanged text applies nothing, invalid text stays open and selected again, Tab
//! commits and opens the drawer's next field. One applied value is one host gesture and one undo
//! state (the app's `drawer_whole`), and a value equal to the current one sends nothing.
//!
//! **Values** (our own rules): the gain in dB ([`parse_output_gain`]: "-3", "-3 dB",
//! "+1.5", and "-inf" / "−∞" / "-∞" for the range's floor, −∞); Depth in percent
//! ([`parse_depth`]: "50" and "50%" are both 50 %). Out of range clamps ([`clamp`]). The field
//! opens on the number as shown (`bar::output::output_gain_text`, `gain_scale_text`), selected.
//!
//! **Places:** the layout's ([`Regions::output_fields`], drawer-local); a field the layout gives
//! no place never opens. On the product: the gain field 60, 27, 68 × 21 over the knob's value
//! line, the Depth field 65, 64, 68 × 17 over the Depth value, clear of the slider.

use iced::{Element, Point, Rectangle, Size};
use sauceeq_dsp::units::parse::{parse_depth, parse_output_gain};

use super::Then;
use super::layer::{Hosted, Keys, host};
use crate::app::Message;
use crate::backend::params::{GAIN_SCALE_MAX, GAIN_SCALE_MIN};
use crate::backend::{OutputParam, OutputState, ParamId};
use crate::bar::output::{clamp_gain, gain_scale_text, output_gain_text};
use crate::chrome::geometry::snap_edge;
use crate::hoverpanel::Which;
use crate::hoverpanel::layer::panel_rect;
use crate::regions::Regions;
use crate::widgets::entry_logic::{Direction, EntryEvent, EntrySession, SessionOutcome, step};
use crate::widgets::text_entry::{FieldKind, TextEntry};

/// An output value with a typed field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutputField {
    /// The output gain, dB.
    Gain,
    /// Depth, percent.
    Depth,
}

impl OutputField {
    /// Its host parameter.
    #[must_use]
    pub const fn param(self) -> ParamId {
        match self {
            Self::Gain => ParamId::Output(OutputParam::Gain),
            Self::Depth => ParamId::Output(OutputParam::GainScale),
        }
    }
}

/// An open output field: its session (field, open generation, opening and typed text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Open {
    session: EntrySession<OutputField>,
}

impl Open {
    /// Its session.
    #[must_use]
    pub fn session(&self) -> &EntrySession<OutputField> {
        &self.session
    }

    /// The field's text changed; nothing is applied while typing.
    pub fn set_text(&mut self, text: String) {
        self.session.set_text(text);
    }
}

/// What the entry layer publishes for an output field (`Message::OutputEntry`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The field's text changed.
    Input(String),
    /// Enter, Escape, Tab / Shift+Tab or a press outside, from the field.
    Field(EntryEvent<OutputField>),
    /// A press outside after the field already reported an event in the same batch.
    Away,
}

/// [`handle`]'s result: the clamped value to apply first, if any, then what follows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Handled {
    /// The commit: the field and its value, clamped to the range ([`clamp`]).
    pub apply: Option<(OutputField, f64)>,
    /// What follows the apply.
    pub then: Then,
}

/// `v` in `field`'s range: the gain at most +36 dB and −∞ at or below its floor
/// (`bar::output::clamp_gain`), Depth within its range; a typed "-0" is 0 (the values are
/// compared bit for bit, so −0 would differ from the 0 already there).
#[must_use]
pub fn clamp(field: OutputField, v: f64) -> f64 {
    let v = match field {
        OutputField::Gain => clamp_gain(v),
        OutputField::Depth => v.clamp(GAIN_SCALE_MIN, GAIN_SCALE_MAX),
    };
    if v == 0.0 { 0.0 } else { v }
}

/// Typed text for `field`, parsed and not yet clamped ([`parse_output_gain`], [`parse_depth`]).
#[must_use]
pub fn parse(field: OutputField, text: &str) -> Option<f64> {
    match field {
        OutputField::Gain => parse_output_gain(text),
        OutputField::Depth => parse_depth(text),
    }
}

/// The text `field` opens with, selected whole: its number as shown ("0.0 dB", "-INF dB",
/// "100%").
#[must_use]
pub fn opening_text(field: OutputField, output: &OutputState) -> String {
    match field {
        OutputField::Gain => output_gain_text(output.gain_db),
        OutputField::Depth => gain_scale_text(output.gain_scale),
    }
}

/// `field`'s place in the output drawer of `regions` ([`Regions::output_fields`]),
/// drawer-local; `None` where the layout gives none.
#[must_use]
pub fn place(regions: &Regions, field: OutputField) -> Option<Rectangle> {
    let f = regions.output_fields;
    match field {
        OutputField::Gain => f.drawer_gain,
        OutputField::Depth => f.drawer_depth,
    }
}

/// The drawer's fields with a place on `regions`, in Tab order: top to bottom (the gain, then
/// Depth).
// Our own rule: Tab steps through the drawer's numbers as they read.
#[must_use]
pub fn fields(regions: &Regions) -> Vec<OutputField> {
    let order = [OutputField::Gain, OutputField::Depth];
    let placed = |f: &OutputField| place(regions, *f).is_some();
    order.into_iter().filter(placed).collect()
}

/// `field`, open on its opening text; `None` where the layout gives it no place.
#[must_use]
pub fn open(regions: &Regions, output: &OutputState, field: OutputField) -> Option<Open> {
    place(regions, field)?;
    Some(Open {
        session: EntrySession::open(field, opening_text(field, output)),
    })
}

/// Where `open` is drawn in a `window`-sized window on `regions`, at whole pixels: its place
/// from the output drawer's top-left; `None` where it has no place.
#[must_use]
pub fn rect(regions: &Regions, window: Size, open: &Open) -> Option<Rectangle> {
    let at = place(regions, open.session.field())?;
    let origin = panel_rect(Which::Output, regions, window).position();
    let x = snap_edge(origin.x + at.x);
    let y = snap_edge(origin.y + at.y);
    Some(Rectangle::new(Point::new(x, y), at.size()))
}

/// The field's `event` (the band fields' contract, `EntrySession::handle`, with the drawer's
/// Tab list): the value to apply, clamped, then what follows.
pub fn handle(open: &mut Open, regions: &Regions, event: &EntryEvent<OutputField>) -> Handled {
    let list = fields(regions);
    let (apply, then) = match open.session.handle(event, &list, parse) {
        SessionOutcome::Ignored | SessionOutcome::KeepOpen => (None, Then::Stay),
        SessionOutcome::Close { field, apply } => (apply.map(|v| (field, v)), Then::Close),
        SessionOutcome::Step {
            field,
            apply,
            direction,
            ..
        } => (apply.map(|v| (field, v)), Then::Tab(direction)),
    };
    Handled {
        apply: apply.map(|(f, v)| (f, clamp(f, v))),
        then,
    }
}

/// [`Event::Away`]: a press outside the open field with the session's own text.
pub fn away(open: &mut Open, regions: &Regions) -> Handled {
    let field = open.session.field();
    let event = EntryEvent::FocusLost(field, open.session.text().to_owned());
    handle(open, regions, &event)
}

/// After a Tab's apply: the drawer's next field in `direction`, open on its opening text from
/// `output` as it is now, with a new generation. `false` when there is none (close).
pub fn tab(open: &mut Open, regions: &Regions, output: &OutputState, direction: Direction) -> bool {
    let list = fields(regions);
    let Some(next) = step(&list, open.session.field(), direction) else {
        return false;
    };
    open.session.reopen(next, opening_text(next, output));
    true
}

/// The entry layer hosting `open` on `regions`: the output panel's field kind
/// ([`FieldKind::Output`], at the field's place and size), every key the field's own.
#[must_use]
pub fn view<'a>(regions: &'static Regions, open: &'a Open) -> Element<'a, Message> {
    let s = open.session();
    let on_input = |text| Message::OutputEntry(Event::Input(text));
    let on_event = |event| Message::OutputEntry(Event::Field(event));
    let field = TextEntry::new(s.field(), s.generation(), s.text(), on_input, on_event);
    let kind = FieldKind::Output;
    let size = place(regions, s.field()).map_or(Size::ZERO, |r| r.size());
    let padding = kind.look().padding(size.height);
    host(Some(Hosted {
        field: field.kind(kind).width(size.width).padding(padding),
        at: Box::new(move |window| rect(regions, window, open)),
        away: Message::OutputEntry(Event::Away),
        keys: Keys::Field,
        placeholder: None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_ends_at_the_range() {
        assert_eq!(clamp(OutputField::Gain, 50.0), 36.0);
        assert_eq!(clamp(OutputField::Gain, -100.0), f64::NEG_INFINITY);
        assert_eq!(clamp(OutputField::Gain, -150.0), f64::NEG_INFINITY);
        assert_eq!(clamp(OutputField::Gain, -99.5), -99.5);
        assert_eq!(
            clamp(OutputField::Gain, f64::NEG_INFINITY),
            f64::NEG_INFINITY
        );
        assert_eq!(clamp(OutputField::Depth, 3.0), 2.0);
        assert_eq!(clamp(OutputField::Depth, -0.2), 0.0);
        assert_eq!(clamp(OutputField::Depth, 0.5), 0.5);
        assert_eq!(clamp(OutputField::Gain, -0.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(clamp(OutputField::Depth, -0.0).to_bits(), 0.0_f64.to_bits());
    }

    #[test]
    fn opening_texts_are_the_numbers_as_shown() {
        let mut o = OutputState::default();
        assert_eq!(opening_text(OutputField::Gain, &o), "0.0 dB");
        assert_eq!(opening_text(OutputField::Depth, &o), "100%");
        o.gain_db = f64::NEG_INFINITY;
        o.gain_scale = 0.5;
        assert_eq!(opening_text(OutputField::Gain, &o), "-INF dB");
        assert_eq!(opening_text(OutputField::Depth, &o), "50%");
    }

    /// The product's two places: the gain field 60, 27, 68 × 21; the Depth field 65, 64,
    /// 68 × 17 (x 65 … 133, y 64 … 81), which ends above the slider's well (row 82).
    #[test]
    fn product_places_both_drawer_fields() {
        let r = &Regions::PRODUCT;
        let gain = Rectangle::new(Point::new(60.0, 27.0), Size::new(68.0, 21.0));
        let depth = Rectangle::new(Point::new(65.0, 64.0), Size::new(68.0, 17.0));
        assert_eq!(place(r, OutputField::Gain), Some(gain));
        assert_eq!(place(r, OutputField::Depth), Some(depth));
        let slider = crate::hoverpanel::Control::Depth.area();
        assert!(depth.y + depth.height <= slider.y, "clear of the slider");
        assert_eq!(fields(r), [OutputField::Gain, OutputField::Depth]);
    }

    /// One session's events: Enter with a value applies it clamped; unchanged text and invalid
    /// text apply nothing; Tab commits and steps.
    #[test]
    fn handle_applies_clamped_values() {
        let r = &Regions::PRODUCT;
        let o = OutputState::default();
        let g = OutputField::Gain;
        let mut f = open(r, &o, g).expect("placed");
        let h = handle(&mut f, r, &EntryEvent::Commit(g, "+50".into()));
        assert_eq!(h.apply, Some((g, 36.0)));
        assert_eq!(h.then, Then::Close);
        let mut f = open(r, &o, g).expect("placed");
        let h = handle(&mut f, r, &EntryEvent::Commit(g, "-inf".into()));
        assert_eq!(h.apply, Some((g, f64::NEG_INFINITY)));
        let mut f = open(r, &o, g).expect("placed");
        let h = handle(&mut f, r, &EntryEvent::Commit(g, "0.0 dB".into()));
        assert_eq!((h.apply, h.then), (None, Then::Close), "unchanged");
        let mut f = open(r, &o, g).expect("placed");
        let h = handle(&mut f, r, &EntryEvent::Commit(g, "loud".into()));
        assert_eq!((h.apply, h.then), (None, Then::Stay), "invalid stays open");
        let h = handle(&mut f, r, &EntryEvent::Cancel(g));
        assert_eq!((h.apply, h.then), (None, Then::Close));
        let mut f = open(r, &o, g).expect("placed");
        let h = handle(
            &mut f,
            r,
            &EntryEvent::Step(g, Direction::Forward, "-6".into()),
        );
        assert_eq!(h.apply, Some((g, -6.0)));
        assert_eq!(h.then, Then::Tab(Direction::Forward));
    }
}
