//! The dynamics section's value wells' typed fields, each opened by a double-click on its well's
//! value (`panel::dynamics::wells::Press`). The band knobs' field and keys
//! (`widgets::entry_logic`, hosted by [`super::layer`]): Enter commits, Escape commits as Enter
//! does, a press outside commits and closes, unchanged text applies nothing, invalid text stays
//! open and selected again, Tab commits and opens the next well of the section that takes input
//! (reading order, `Well::ALL`). The text parses through the units (`Well::parse`); the commit is
//! `panel::gesture::well_typed` (clamped; the other selected bands follow), one host gesture and
//! one undo state.
//!
//! **Places:** a labelled well's field is the band-controls kind, 68 × 21, right-anchored 3 px in
//! from the well's right edge and vertically centred; a corner's is its whole 80 × 24 well, the
//! slope field's kind (`Well::field`).

use iced::{Element, Point, Rectangle, Size};
use sauceeq_dsp::band::BandId;

use super::Then;
use super::layer::{Hosted, Keys, host};
use crate::app::Message;
use crate::chrome::geometry::snap_edge;
use crate::model::EqState;
use crate::panel::dynamics::wells::{Well, takes};
use crate::panel::gesture::shown_band;
use crate::regions::Regions;
use crate::widgets::entry_logic::{Direction, EntryEvent, EntrySession, SessionOutcome, step};
use crate::widgets::text_entry::{FieldKind, TextEntry};

/// An open well field: the band it edits and its session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Open {
    band: BandId,
    session: EntrySession<Well>,
}

impl Open {
    /// Its session.
    #[must_use]
    pub fn session(&self) -> &EntrySession<Well> {
        &self.session
    }

    /// The field's text changed; nothing is applied while typing.
    pub fn set_text(&mut self, text: String) {
        self.session.set_text(text);
    }
}

/// What the entry layer publishes for a well field (`Message::DynEntry`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The field's text changed.
    Input(String),
    /// Enter, Escape, Tab / Shift+Tab or a press outside, from the field.
    Field(EntryEvent<Well>),
    /// A press outside after the field already reported an event in the same batch.
    Away,
}

/// [`handle`]'s result: the parsed value to apply first (not clamped; the commit clamps), then
/// what follows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Handled {
    /// The commit: the well and its typed value.
    pub apply: Option<(Well, f64)>,
    /// What follows the apply.
    pub then: Then,
}

/// The wells of `eq`'s shown band that take input, in Tab order.
#[must_use]
pub fn fields(eq: &EqState) -> Vec<Well> {
    Well::ALL.into_iter().filter(|&w| takes(eq, w)).collect()
}

/// `well`'s field on `eq`'s shown band, open on its value as shown, selected; `None` where the
/// well takes no input.
#[must_use]
pub fn open(eq: &EqState, well: Well) -> Option<Open> {
    let band = shown_band(eq).filter(|_| takes(eq, well))?;
    let text = well.text(well.get(&eq.snapshot.dynamics[band.index()]));
    Some(Open {
        band,
        session: EntrySession::open(well, text),
    })
}

/// Whether `open` must close with nothing applied: another band is shown (or none), its well no
/// longer takes input, or it has no place in a `window` this size.
#[must_use]
pub fn stale(eq: &EqState, open: &Open, window: Size, regions: &'static Regions) -> bool {
    shown_band(eq) != Some(open.band)
        || !takes(eq, open.session.field())
        || rect(eq, open, window, regions).is_none()
}

/// The field's `event` with the section's Tab list: the value to apply, then what follows.
pub fn handle(open: &mut Open, eq: &EqState, event: &EntryEvent<Well>) -> Handled {
    let list = fields(eq);
    let parse = |w: Well, s: &str| w.parse(s);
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
    Handled { apply, then }
}

/// [`Event::Away`]: a press outside the open field with the session's own text.
pub fn away(open: &mut Open, eq: &EqState) -> Handled {
    let field = open.session.field();
    let event = EntryEvent::FocusLost(field, open.session.text().to_owned());
    handle(open, eq, &event)
}

/// After a Tab's apply: the next well in `direction` that takes input now, open on its value with
/// a new generation. `false` when there is none (close).
pub fn tab(open: &mut Open, eq: &EqState, direction: Direction) -> bool {
    let Some(next) = step(&fields(eq), open.session.field(), direction) else {
        return false;
    };
    let d = eq.snapshot.dynamics[open.band.index()];
    open.session.reopen(next, next.text(next.get(&d)));
    true
}

/// Where `open` is drawn in a `window`-sized window on `regions`, at whole pixels: its well's
/// field place from the block's origin; `None` where the section is not drawn.
#[must_use]
pub fn rect(
    eq: &EqState,
    open: &Open,
    window: Size,
    regions: &'static Regions,
) -> Option<Rectangle> {
    let model = crate::panel::Model::of(eq)?;
    if !crate::panel::dynamics::open_on(&model, regions) {
        return None;
    }
    let o = crate::panel::widget::origin(&model, window, regions)?;
    let d = eq.snapshot.dynamics[open.band.index()];
    let [x, y, w, h] = open.session.field().field(&d);
    let at = Point::new(snap_edge(o.x + x), snap_edge(o.y + y));
    Some(Rectangle::new(at, Size::new(w, h)))
}

/// The entry layer hosting `open` over `eq` on `regions`: a labelled well's field the
/// band-controls kind, a corner's the slope field's kind, every key the field's own.
#[must_use]
pub fn view<'a>(
    eq: &'a EqState,
    regions: &'static Regions,
    open: &'a Open,
) -> Element<'a, Message> {
    let s = open.session();
    let on_input = |text| Message::DynEntry(Event::Input(text));
    let on_event = |event| Message::DynEntry(Event::Field(event));
    let field = TextEntry::new(s.field(), s.generation(), s.text(), on_input, on_event);
    let kind = match s.field().label() {
        Some(_) => FieldKind::Knob,
        None => FieldKind::Slope,
    };
    let [_, _, w, h] = s.field().field(&eq.snapshot.dynamics[open.band.index()]);
    let padding = kind.look().padding(h);
    host(Some(Hosted {
        field: field.kind(kind).width(w).padding(padding),
        at: Box::new(move |window| rect(eq, open, window, regions)),
        away: Message::DynEntry(Event::Away),
        keys: Keys::Field,
        placeholder: None,
    }))
}
