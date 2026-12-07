//! Typed entry on a band, the part that is neither the widget nor the key handling:
//! which value fields a band's entry steps through, in which Tab order, and the text each field
//! opens with. Pure. The keys and the owner's session are `widgets::entry_logic`; the commit of a
//! FREQ / GAIN / Q value is `panel::gesture::typed`, of a slope `menus::choose` with
//! `Item::Slope`.
//!
//! The open field: [`Open`] — where it sits ([`Place`]), its band and its session —
//! held by the app; [`open`] opens it, [`handle`] / [`away`] turn the field's events into the
//! value to apply and what follows, [`tab`] opens the next field from the band's values after
//! that apply, [`stale`] says when it must close untouched. [`layer`] is the widget layer on top
//! of the app's stack; [`constants`] its size and place. [`save`] is the preset save field's
//! owner, hosted by the same layer, and so are [`output`], the output gain's and Depth's fields,
//! and [`dynamics`], the dynamics section's value wells' fields.
//! The parameter box is the other [`Place`] ([`Place::Box`]), opened from a value's
//! double-click there or from a double-click on the band's dot, through the app's one opener.

pub mod constants;
pub mod dynamics;
pub mod layer;
pub mod output;
pub mod save;

#[cfg(test)]
pub(crate) mod tests;

use iced::{Point, Rectangle, Size};
use sauceeq_dsp::band::{BandId, BandParams, Slope};

use crate::chrome::geometry::snap_edge;
use crate::model::EqState;
use crate::panel::KnobId;
use crate::panel::gesture::{gain_locked, q_locked, shown_band};
use crate::param_display::layout::has_gain;
use crate::regions::Regions;
use crate::widgets::entry_logic::{
    Direction, EntryEvent, EntrySession, FieldId, FieldValue, SessionOutcome, format_field, step,
};

/// The fields a band with `params` steps through on Tab, in order (Shift+Tab backwards, both
/// wrapping: `entry_logic::step`). Shapes with gain: Frequency → Gain → Q; the others (the box's
/// slope-row shapes, [`has_gain`]): Frequency → Q → Slope. `q_locked` leaves Q out: pass the
/// panel's lock (`panel::gesture::q_locked`) for the shown band.
// VERIFIED for a Bell (Tab from the frequency opens the gain with
// "0.00 dB" selected, two Tabs reach Q) and a Low Cut (Frequency → Q →
// Slope → Frequency, Shift+Tab Frequency → Slope; the slope is a text field).
// INFERRED: the other shapes follow their box rows (both shelves, Tilt
// Shelf and Even Tilt with gain; High Cut, Notch, Band Pass and All Pass with the slope row); a
// Bell's wrap Q → Frequency is inferred from the Low Cut's. Tab through a shelf's, a High Cut's
// and a Notch's fields would measure them.
// INFERRED: whether a dimmed Q stays in the Tab list is unmeasured (a 6 dB/oct Low
// Cut, Tab twice from the frequency, would show it).
#[must_use]
pub fn fields(params: &BandParams, q_locked: bool) -> Vec<FieldId> {
    let third = if has_gain(params.shape) {
        [FieldId::Frequency, FieldId::Gain, FieldId::Q]
    } else {
        [FieldId::Frequency, FieldId::Q, FieldId::Slope]
    };
    third
        .into_iter()
        .filter(|&f| !(q_locked && f == FieldId::Q))
        .collect()
}

/// The value `field` edits in `params`.
#[must_use]
pub fn value(field: FieldId, params: &BandParams) -> FieldValue {
    match field {
        FieldId::Frequency => FieldValue::Number(params.freq_hz),
        FieldId::Gain => FieldValue::Number(params.gain_db),
        FieldId::Q => FieldValue::Number(params.q),
        FieldId::Slope => FieldValue::Slope(params.slope),
    }
}

/// The text `field` opens with, selected whole: the value exactly as the box shows it
/// ("1000.0 Hz", "0.00 dB", "Q: 1.000", "12 dB/oct"; `param_display::layout::rows` uses the
/// same `units::format`). Pass it to `EntrySession::open`.
// VERIFIED preselected texts: "1000.0 Hz",
// "0.00 dB", "Q: 1.000" and "12 dB/oct"
// (the whole text, "Q: " included, highlighted).
#[must_use]
pub fn opening_text(field: FieldId, params: &BandParams) -> String {
    format_field(field, value(field, params))
}

/// The panel knob whose value `field` is, `None` for the slope (it has no knob; its commit is
/// `menus::choose`).
#[must_use]
pub fn knob(field: FieldId) -> Option<KnobId> {
    match field {
        FieldId::Frequency => Some(KnobId::Freq),
        FieldId::Gain => Some(KnobId::Gain),
        FieldId::Q => Some(KnobId::Q),
        FieldId::Slope => None,
    }
}

/// The field of `knob` ([`knob`]'s inverse).
#[must_use]
pub fn field_of(knob: KnobId) -> FieldId {
    match knob {
        KnobId::Freq => FieldId::Frequency,
        KnobId::Gain => FieldId::Gain,
        KnobId::Q => FieldId::Q,
    }
}

/// Where an open field sits, which band it follows and which locks apply. The
/// parameter box and the dot are places too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The band panel: FREQ, GAIN and Q on their knobs, the slope on the panel's slope text; the
    /// panel's shown band, its knob locks (`panel::gesture::gain_locked` / `q_locked`).
    // The manual: "Double-click a knob to enter an exact value using the
    // keyboard". INFERRED: the panel's field steps with the box's Tab order
    // ([`fields`]); Tab was measured in the box's field only. Tab
    // in the trial's field opened by a double-click on FREQ, captured, would show the panel's.
    Panel,
    /// The band's parameter box: a value's double-click there, or a double-click on the band's
    /// dot (the frequency field). The box shows the band while the field is open (the app pins
    /// it, `param_display::Visibility::pin`; also with the box switched off in Help),
    /// fields over its values ([`Regions::hover_box`]'s `field`), the box's own locks
    /// (Q takes nothing where the box's Q drag does, `param_display::edit`), and a commit applies
    /// to the box's bands (`param_display::edit::bands`: the band, with the selection when it is
    /// selected).
    Box,
}

/// An open typed-entry field: where, on which band, and its session (field, open generation,
/// opening text, typed text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Open {
    place: Place,
    band: BandId,
    session: EntrySession<FieldId>,
}

impl Open {
    /// Where it sits.
    #[must_use]
    pub fn place(&self) -> Place {
        self.place
    }

    /// The band it edits.
    #[must_use]
    pub fn band(&self) -> BandId {
        self.band
    }

    /// Its session: [`EntrySession::field`], [`EntrySession::generation`] and
    /// [`EntrySession::text`] build the widget.
    #[must_use]
    pub fn session(&self) -> &EntrySession<FieldId> {
        &self.session
    }

    /// The field's text changed (`text_input`'s `on_input`); nothing is applied while typing.
    pub fn set_text(&mut self, text: String) {
        self.session.set_text(text);
    }
}

/// What the entry layer publishes (`Message::Entry`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The field's text changed.
    Input(String),
    /// Enter, Escape, Tab / Shift+Tab or a press outside, from the field.
    Field(EntryEvent<FieldId>),
    /// A press outside the field after the field had already reported an event in the same
    /// event batch (a Tab, then the press): a click-away for whatever field is open once that
    /// event is handled ([`away`]).
    Away,
}

/// A committed value, applied by the app as one undo state with balanced host begin / end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Apply {
    /// FREQ, GAIN or Q: `panel::gesture::typed` with the parsed value, as `Owner::Panel`.
    Knob(KnobId, f64),
    /// The slope: `menus::choose` with `Item::Slope`, as `Owner::OneShot`.
    Slope(Slope),
}

/// What follows [`handle`]'s apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Then {
    /// The field stays open: an event for another field, or invalid text (then with a new open
    /// generation, so the widget selects the text again).
    Stay,
    /// The field closes.
    Close,
    /// After the apply, [`tab`] in this direction (Tab / Shift+Tab).
    Tab(Direction),
}

/// [`handle`]'s result: the value to apply first, if any, then what follows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Handled {
    /// The commit, `None` for unchanged or invalid text.
    pub apply: Option<Apply>,
    /// What follows the apply.
    pub then: Then,
}

/// Whether Q is locked where `place` shows a band.
fn q_lock(eq: &EqState, place: Place, band: BandId) -> bool {
    match place {
        Place::Panel => q_locked(eq),
        // As the box's Q drag and wheel (`param_display::edit`): a lone band (not selected, or
        // the only one selected) whose Q is dimmed.
        Place::Box => {
            let p = eq.snapshot.band(band).params;
            bands(eq, place, band).len() == 1 && crate::panel::Dims::of(&p).q
        }
    }
}

/// The bands a commit at `place` on `band` applies to, the anchor first: the panel's shown band
/// and the other selected bands, or the box's band and, when it is selected, the other selected
/// bands (`param_display::edit::bands`).
#[must_use]
pub fn bands(eq: &EqState, place: Place, band: BandId) -> Vec<BandId> {
    match place {
        Place::Panel => {
            let others = eq.selection.bands().iter().copied();
            let others = others.filter(|&b| b != band && eq.is_used(b));
            std::iter::once(band).chain(others).collect()
        }
        Place::Box => crate::param_display::edit::bands(eq, band),
    }
}

/// The fields `band` steps through at `place`, from its current values ([`fields`]).
#[must_use]
pub fn list(eq: &EqState, place: Place, band: BandId) -> Vec<FieldId> {
    fields(&eq.snapshot.band(band).params, q_lock(eq, place, band))
}

/// Whether `place` shows `band`: the panel's shown band; any used band for the box, which shows
/// the band of a field open on it (the app pins it).
fn shows(eq: &EqState, place: Place, band: BandId) -> bool {
    match place {
        Place::Panel => shown_band(eq) == Some(band),
        Place::Box => eq.is_used(band),
    }
}

/// Whether `field` takes no entry at `place` for `band`: the panel's locked GAIN or Q knob
/// (`panel::gesture`), or a slope the band's list does not hold.
// INFERRED: a locked knob opens no field, as it takes no turn, wheel or reset (its
// panel widget gives it no events) — a double-click on a lone Low Cut's
// dimmed GAIN in the trial would show it. With several bands selected the knobs work, and
// GAIN opens on a shown band without gain; Tab from it steps into the list (`step`: first /
// last) — a Low Cut and a Bell selected, the Low Cut shown, double-click GAIN, Tab, would show it.
fn locked(eq: &EqState, place: Place, band: BandId, field: FieldId) -> bool {
    match (place, field) {
        (Place::Panel, FieldId::Frequency) => false,
        (Place::Panel, FieldId::Gain) => gain_locked(eq),
        (Place::Panel, FieldId::Q) => q_locked(eq),
        // The box has a field for each value it shows: its band's list.
        (Place::Box, f) => !list(eq, place, band).contains(&f),
        (_, FieldId::Slope) => !list(eq, place, band).contains(&FieldId::Slope),
    }
}

/// The field `field` of `band` at `place`, open on its opening text ([`opening_text`], selected
/// whole by the widget); `None` where `band` is not used, `place` does not show it, or the field
/// is [`locked`].
#[must_use]
pub fn open(eq: &EqState, place: Place, band: BandId, field: FieldId) -> Option<Open> {
    let usable = eq.is_used(band) && shows(eq, place, band) && !locked(eq, place, band, field);
    usable.then(|| Open {
        place,
        band,
        session: EntrySession::open(field, opening_text(field, &eq.snapshot.band(band).params)),
    })
}

/// Whether `open` must close with nothing applied: its band is no longer used, `place` no longer
/// shows it (another band selected, the selection cleared), its field became locked, or it has
/// no place in a `window` this size (the panel does not fit).
// INFERRED: a field open while the host deletes or changes the band is
// unmeasured; the field closes untouched, as the panel's open menus do. Host automation of the
// band's shape during an open GAIN field in the trial would show it.
#[must_use]
pub fn stale(eq: &EqState, open: &Open, window: Size, regions: &'static Regions) -> bool {
    let (place, band) = (open.place, open.band);
    !eq.is_used(band)
        || !shows(eq, place, band)
        || locked(eq, place, band, open.session.field())
        || rect(eq, open, window, regions).is_none()
}

/// The value `field` commits for a parsed `value`.
fn to_apply(field: FieldId, value: FieldValue) -> Option<Apply> {
    match (knob(field), value) {
        (Some(k), FieldValue::Number(v)) => Some(Apply::Knob(k, v)),
        (None, FieldValue::Slope(s)) => Some(Apply::Slope(s)),
        _ => None,
    }
}

/// The field's `event` (`EntrySession::handle_band` with the band's list): Enter and Escape
/// commit and close (VERIFIED), Tab / Shift+Tab commit and step, a press
/// outside commits and closes (closing VERIFIED, the commit INFERRED,
/// `CLICK_AWAY_COMMITS`); unchanged text applies nothing; invalid text keeps the field open,
/// selected again (measured for Enter; INFERRED for Escape and Tab), and a press outside then
/// closes it with nothing applied. The app applies [`Handled::apply`] **before**
/// [`Handled::then`].
pub fn handle(open: &mut Open, eq: &EqState, event: &EntryEvent<FieldId>) -> Handled {
    let field = open.session.field();
    let list = list(eq, open.place, open.band);
    let (apply, then) = match open.session.handle_band(event, &list) {
        SessionOutcome::Ignored | SessionOutcome::KeepOpen => (None, Then::Stay),
        SessionOutcome::Close { apply, .. } => (apply, Then::Close),
        SessionOutcome::Step {
            apply, direction, ..
        } => (apply, Then::Tab(direction)),
    };
    Handled {
        apply: apply.and_then(|v| to_apply(field, v)),
        then,
    }
}

/// [`Event::Away`]: a press outside the open field with the session's own text.
pub fn away(open: &mut Open, eq: &EqState) -> Handled {
    let field = open.session.field();
    let event = EntryEvent::FocusLost(field, open.session.text().to_owned());
    handle(open, eq, &event)
}

/// After a Tab's apply: the next field in `direction` from the band's list **as it is now**
/// (a Low Cut's slope set to 6 dB/oct locks Q, so Shift+Tab from the
/// slope reaches the frequency), open on its opening text with a new generation. `false` when
/// the list is empty (close).
// Tab commits at once and opens the next field selected.
pub fn tab(open: &mut Open, eq: &EqState, direction: Direction) -> bool {
    let params = eq.snapshot.band(open.band).params;
    let list = list(eq, open.place, open.band);
    let Some(next) = step(&list, open.session.field(), direction) else {
        return false;
    };
    open.session.reopen(next, opening_text(next, &params));
    true
}

/// The size of `field`'s box on `regions` at `place`: the box's one field size
/// (`hover_box.field`, 68 × 17), or at [`Place::Panel`] [`size`].
#[must_use]
pub fn size_at(regions: &Regions, place: Place, field: FieldId) -> Size {
    match place {
        Place::Panel => size(regions, field),
        Place::Box => regions.hover_box.field.size,
    }
}

/// The size of `field`'s box on `regions` at [`Place::Panel`]: [`Regions::panel_field`]'s size,
/// or the slope's own rectangle's where the layout gives one (the product's
/// slope field is the slope well, 80 × 24).
#[must_use]
pub fn size(regions: &Regions, field: FieldId) -> Size {
    let place = regions.panel_field;
    match (knob(field), place.slope_rect) {
        (None, Some(r)) => r.size(),
        _ => place.size,
    }
}

/// Where `knob`'s typed field lies on `regions`, from the knob's centre: [`Regions::panel_field`]'s
/// size centred at its knob offset, over the knob's value text. A double-click there opens the
/// field (`knob::Knob::value_area`); [`rect`] draws the field there, at whole pixels.
#[must_use]
pub fn value_area(regions: &Regions, knob: KnobId) -> Rectangle {
    let size = size(regions, field_of(knob));
    let mid = Point::ORIGIN + regions.panel_field.knob_offset;
    Rectangle::new(
        Point::new(mid.x - size.width / 2.0, mid.y - size.height / 2.0),
        size,
    )
}

/// Where `open`'s field is drawn in a `window`-sized window on `regions`: its
/// [`Regions::panel_field`] (on the reference today's `second_layout::FIELD_WIDTH` ×
/// `FIELD_HEIGHT`, on the product the block's 68 × 21, c6) centred on its knob by
/// its offset, or for the slope at the layout's slope rectangle (the product's slope well, c6),
/// else on the slope button's press cell by its offset — at whole pixels; `None` where the
/// panel is not drawn. At [`Place::Box`] [`box_rect`].
#[must_use]
pub fn rect(
    eq: &EqState,
    open: &Open,
    window: Size,
    regions: &'static Regions,
) -> Option<Rectangle> {
    use crate::panel::PanelButton;
    use crate::panel::widget::origin;
    let field = regions.panel_field;
    let size = size(regions, open.session.field());
    let mid = match open.place {
        Place::Box => return box_rect(eq, open.band, open.session.field(), window, regions),
        Place::Panel => {
            let model = crate::panel::Model::of(eq)?;
            let o = origin(&model, window, regions)?;
            match (knob(open.session.field()), field.slope_rect) {
                (Some(k), _) => {
                    let area = value_area(regions, k);
                    k.centre_on(o, regions) + (area.center() - Point::ORIGIN)
                }
                (None, Some(r)) => r.center() + (o - Point::ORIGIN),
                (None, None) => {
                    let mut cells = regions.panel_cells.iter();
                    let (_, cells) = cells.find(|(b, _)| *b == PanelButton::Slope)?;
                    cells.rect(o.x, o.y).center() + field.slope_offset
                }
            }
        }
    };
    let at = Point::new(
        snap_edge(mid.x - size.width / 2.0),
        snap_edge(mid.y - size.height / 2.0),
    );
    Some(Rectangle::new(at, size))
}

/// Where `band`'s box field for `field` lies in a `window`-sized window on `regions`:
/// the box placed as its layer places it now (`param_display::geometry`, at full strength), the
/// frequency field at box 2, 1, the gain — or a cut's slope, in the gain's place — at box
/// w − 70, 1, Q at box 2, 16, each 68 × 17 (`hover_box.field`), at whole pixels. Between two
/// commits nothing moves it; after a commit that moves the dot (a Tab's) it follows the box.
/// `None` for a band not used.
#[must_use]
pub fn box_rect(
    eq: &EqState,
    band: BandId,
    field: FieldId,
    window: Size,
    regions: &'static Regions,
) -> Option<Rectangle> {
    let model = crate::param_display::model_of(eq, regions, band)?;
    let r = crate::param_display::geometry(&model, window).rect();
    let f = regions.hover_box.field;
    let at = match field {
        FieldId::Frequency => r.position() + f.freq,
        FieldId::Gain | FieldId::Slope => Point::new(r.x + r.width, r.y) + f.gain,
        FieldId::Q => r.position() + f.q,
    };
    Some(Rectangle::new(
        Point::new(snap_edge(at.x), snap_edge(at.y)),
        f.size,
    ))
}
