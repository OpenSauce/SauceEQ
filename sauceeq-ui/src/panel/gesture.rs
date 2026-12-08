//! Knob turns as host gestures (pure): a knob's `BeginEdit … Set … EndEdit` is one
//! `BeginGesture … SetBand … EndGesture` for `graph::interaction::apply`.
//!
//! A turn moves every selected band through [`drag::values`] on one fixed axis: the knob's value
//! for the shown band (the anchor) becomes the pointer travel that gives it on the display
//! (FREQ: x on the pointer scale, GAIN: y on the dB scale, Q: a Ctrl drag's travel), so frequency
//! moves in parallel on the log axis and Q by the anchor's ratio. The GAIN knob uses
//! [`Kind::Gain`]: the other gains scale by the shown band's ratio and gainless bands' Q stays.
//! Dot drags use [`Kind::ByShape`] instead (the largest gain takes the travel; a
//! gainless band takes Q); whether the knobs should follow the dot-drag rule is
//! UNVERIFIED. Every `Set` recomputes from the values at `BeginEdit`.
//!
//! A Ctrl+click (`ResetToDefault`) is one self-contained gesture on the same bands and
//! parameters a turn of that knob would open, each band to the knob's target. A typed value
//! committed on a knob's field ([`typed`]) is one too: the shown band to the
//! typed value, the other selected bands as a turn to it would move them.

use sauceeq_dsp::band::{BandId, BandParams};
use sauceeq_dsp::units::{freq, gain, q};

use super::dynamics;
use super::dynamics::wells::{self, Input, Well};
use super::{Dims, KnobId};
use crate::backend::params::BandDynamics;
use crate::backend::{BandParam, ParamId};
use crate::graph::geometry::Point;
use crate::graph::interaction::Action;
use crate::graph::interaction::constants::{CTRL_DRAG_Q_PER_PX, MULTI_DRAG_ZERO_DB};
use crate::graph::interaction::drag::{self, Axis, Drag, Kind};
use crate::graph::layout::Layout;
use crate::knob::KnobAction;
use crate::model::EqState;
use crate::widgets::drag_value::{Delta, normalised_delta};

/// The open knob gesture, if any, and the open drag of a dynamics value well ([`well`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gesture(Option<(KnobId, Drag)>, Option<WellDrag>);

/// A dynamics value well's drag: the well, the bands it moves with their settings at its begin
/// (the shown band first) and the normalised travel so far, kept so the shown band stays in
/// its range (a drag past an end and back moves at once, as a knob's).
#[derive(Clone, Debug, PartialEq)]
pub struct WellDrag {
    well: Well,
    start: Vec<(BandId, BandDynamics)>,
    travel: f64,
}

/// The band the knobs show: [`EqState::shown_band`], the first-clicked selected used band
/// (`Selection::clicked`; a Shift+click range starts with its Shift+clicked band). It is the knob
/// group's anchor ([`handle`]) and sets ⏻'s direction (`buttons::bypass`).
// VERIFIED (multi-select-two): B2 clicked then B4 Ctrl+clicked, the
// knobs keep showing B2. A range shows its Shift+clicked band: UNVERIFIED
// (`Selection::set_many`).
#[must_use]
pub fn shown_band(eq: &EqState) -> Option<BandId> {
    eq.shown_band()
}

/// Whether the GAIN knob takes no input: the only selected band has no gain. With several
/// bands selected it turns their gains as usual.
// INFERRED (open question: does a dimmed GAIN knob respond?).
#[must_use]
pub fn gain_locked(eq: &EqState) -> bool {
    lone_band(eq).is_some_and(|p| !p.shape.has_gain())
}

/// Whether the Q knob takes no input: the only selected band has its Q dimmed ([`Dims::of`]:
/// Even Tilt, 0 and 6 dB/oct, Brickwall). With several bands selected it turns their Q as usual.
// User hands-on 2026-11-13: "Q is dimmed, and
// it doesn't respond to ctrl clicks, probably because the value can't change anyway".
// INFERRED: from the user's note; the harness sweep (group H4) measures the
// turn. INFERRED, as for GAIN: with several bands selected the knob works.
#[must_use]
pub fn q_locked(eq: &EqState) -> bool {
    lone_band(eq).is_some_and(|p| Dims::of(&p).q)
}

/// The shown band's values when it is the only selected used band.
fn lone_band(eq: &EqState) -> Option<BandParams> {
    let used = eq
        .selection
        .bands()
        .iter()
        .filter(|&&b| eq.is_used(b))
        .count();
    let band = shown_band(eq).filter(|_| used == 1)?;
    Some(eq.snapshot.band(band).params)
}

/// Closes an open knob gesture once nothing is selected any more (the panel hid mid-turn:
/// host sync, a later delete button), so its parameters are never left open.
pub fn close_if_hidden(g: &mut Gesture, eq: &EqState) -> Vec<Action> {
    if (g.0.is_some() || g.1.is_some()) && shown_band(eq).is_none() {
        close(g)
    } else {
        Vec::new()
    }
}

/// Ends the open knob turn and the open well drag (at most one is open).
fn close(g: &mut Gesture) -> Vec<Action> {
    let knob =
        g.0.take()
            .map(|(_, d)| Action::EndGesture(drag::params(&d)));
    let well = g.1.take().map(|d| Action::EndGesture(well_ids(&d)));
    knob.into_iter().chain(well).collect()
}

/// The value `knob` shows for `p`, normalised 0..=1 (`sauceeq_dsp::units`).
#[must_use]
pub fn normalised(knob: KnobId, p: &BandParams) -> f64 {
    match knob {
        KnobId::Freq => freq::hz_to_normalized(p.freq_hz),
        KnobId::Gain => gain::db_to_normalized(p.gain_db),
        KnobId::Q => q::q_to_normalized(p.q),
    }
}

/// The FREQ knob's Ctrl+click target.
// VERIFIED ("1000.0 Hz"), confirmed by
// the user hands-on 2026-11-13.
pub const RESET_FREQ_HZ: f64 = 1000.0;

/// The GAIN knob's Ctrl+click target.
// VERIFIED ("0.00 dB"), confirmed by
// the user hands-on 2026-11-13 ("Gain goes to 0").
pub const RESET_GAIN_DB: f64 = 0.0;

/// The Q knob's Ctrl+click target.
// VERIFIED ("Q: 1.000"), confirmed by the
// user hands-on 2026-11-13 ("q is 1").
pub const RESET_Q: f64 = 1.0;

/// Feeds a knob action to the gesture; returns what `graph::interaction::apply` must do.
/// Opening typed entry on `RequestTextEntry` is the app's; its commit is [`typed`].
pub fn handle(
    g: &mut Gesture,
    eq: &EqState,
    layout: &Layout,
    knob: KnobId,
    action: KnobAction,
) -> Vec<Action> {
    match action {
        KnobAction::BeginEdit => {
            // A begin while one is open means its end was lost: close that one first.
            let mut actions = close(g);
            if let Some(d) = start(eq, knob, eq.gain_q) {
                actions.push(Action::BeginGesture(drag::params(&d)));
                g.0 = Some((knob, d));
            }
            actions
        }
        KnobAction::Set(v) => match &g.0 {
            Some((k, d)) if *k == knob => sets(d, layout, knob, v),
            _ => Vec::new(),
        },
        KnobAction::EndEdit => close(g),
        KnobAction::ResetToDefault => {
            // As a begin: a turn still open means its end was lost; close it first.
            let mut actions = close(g);
            actions.extend(reset(eq, knob));
            actions
        }
        KnobAction::Hover(_) | KnobAction::RequestTextEntry => Vec::new(),
    }
}

/// Ctrl+click on `knob`: one self-contained gesture — begin, set, end — taking the
/// bands a turn of `knob` would move ([`start`]) to the knob's target, each on the parameter the
/// turn would open for it ([`drag::params`]). Bands already there are left out; with none left,
/// nothing (no host call, no undo state). Proportional Q never couples a reset (a set to a
/// value, like typing): only the knob's own parameter is begun.
// VERIFIED for one band. INFERRED: the reset with
// several bands selected is unmeasured; each selected band goes to the target, as the shown one.
// SauceEQ's own rule (no trace): no coupling on a reset.
fn reset(eq: &EqState, knob: KnobId) -> Vec<Action> {
    let Some(turn) = start(eq, knob, false) else {
        return Vec::new();
    };
    let target = |p: BandParams| match knob {
        KnobId::Freq => BandParams {
            freq_hz: RESET_FREQ_HZ,
            ..p
        },
        KnobId::Gain => BandParams {
            gain_db: RESET_GAIN_DB,
            ..p
        },
        KnobId::Q => BandParams { q: RESET_Q, ..p },
    };
    // The turn's parameters (one per band on its fixed axis; a GAIN turn opens gain bands only,
    // so a gainless band in the selection keeps its stored gain), less the bands already there.
    let (ids, sets): (Vec<ParamId>, Vec<Action>) = drag::params(&turn)
        .into_iter()
        .filter_map(|id| {
            let ParamId::Band(b, _) = id else {
                return None;
            };
            let &(_, p) = turn.start.iter().find(|&&(band, _)| band == b)?;
            (target(p) != p).then(|| (id, Action::SetBand(b, target(p))))
        })
        .unzip();
    if ids.is_empty() {
        return Vec::new();
    }
    let mut actions = vec![Action::BeginGesture(ids.clone())];
    actions.extend(sets);
    actions.push(Action::EndGesture(ids));
    actions
}

/// A typed value committed on `knob`'s field (Enter, Escape or Tab): closes a
/// turn still open (its end was lost, as for [`handle`]'s reset), then one self-contained gesture
/// — begin, set, end — on the bands a turn of `knob` moves ([`start`]: the shown band first, then
/// the other selected bands; nothing where the knob is locked). The shown band gets exactly
/// `value` through the band model's clamp (`"99999"` → 30000 Hz); the other bands move as a turn
/// of `knob` to that value moves them (FREQ in parallel on the log axis, GAIN by the shown band's
/// ratio, Q by its ratio). Each band is listed on the parameter the turn opens for it
/// ([`drag::params`]); bands already at their target are left out, and with none left there is
/// no gesture at all (no host call, no undo state). A NaN `value` changes nothing.
///
/// The batch is one undo state when the app applies it as `Owner::Panel`. A typed
/// slope needs no builder here: `menus::choose` with `Item::Slope` is the same batch.
// The commit applies the clamped value.
// INFERRED: the typed commit with several bands selected is unmeasured; the other
// bands follow as a turn of the knob would take them (the knobs' group rule).
pub fn typed(
    g: &mut Gesture,
    eq: &EqState,
    layout: &Layout,
    knob: KnobId,
    value: f64,
) -> Vec<Action> {
    let mut actions = close(g);
    actions.extend(typed_batch(layout, knob, value, start(eq, knob, false)));
    actions
}

/// [`typed`] anchored on `bands[0]` with `bands` as the group (the parameter box's field:
/// `param_display::edit::bands` — the box's band, with the other selected bands when it is
/// selected): closes a turn still open, then one self-contained gesture in which the anchor gets
/// exactly `value` (clamped) and the other bands move as a turn of `knob` anchored on it would
/// move them (FREQ in parallel on the log axis, GAIN by the anchor's ratio, Q by its ratio).
/// The caller decides what is locked (the box's own rule, `entry`); no band, a band not used or
/// a NaN `value`: nothing. Never couples Proportional Q, as [`typed`].
pub fn typed_on(
    g: &mut Gesture,
    eq: &EqState,
    layout: &Layout,
    knob: KnobId,
    value: f64,
    bands: &[BandId],
) -> Vec<Action> {
    let mut actions = close(g);
    actions.extend(typed_batch(
        layout,
        knob,
        value,
        group(eq, knob, false, bands),
    ));
    actions
}

/// The gesture of [`typed`] / [`typed_on`] on the group drag `turn`, without closing an open
/// turn. A typed value never couples Proportional Q: typed "+6" / "9" leave Q, typed Q 20 / 40
/// leave the gain (measured).
fn typed_batch(layout: &Layout, knob: KnobId, value: f64, turn: Option<Drag>) -> Vec<Action> {
    if value.is_nan() {
        return Vec::new();
    }
    let Some(turn) = turn else {
        return Vec::new();
    };
    let param = band_param(knob);
    let (anchor, from) = turn.start[0];
    // The shown band's target: the typed value through the band model's clamp.
    let target = knob_value(knob, &with_knob(knob, from, value).clamp());
    let ids = drag::params(&turn);
    let mut values = drag::values(&turn, layout, travel(&turn, layout, knob, target));
    // The turn's travel lands the shown band on the target up to rounding; give it the value
    // exactly, where the turn moves that parameter at all (a gainless shown band's gain is not
    // in a GAIN turn).
    if ids.contains(&ParamId::Band(anchor, param))
        && let Some((_, v)) = values.iter_mut().find(|(b, _)| *b == anchor)
    {
        *v = with_knob(knob, *v, target);
    }
    let moved = |b: BandId| {
        let to = values.iter().find(|(band, _)| *band == b).map(|(_, p)| p);
        let from = turn
            .start
            .iter()
            .find(|(band, _)| *band == b)
            .map(|(_, p)| p);
        to.zip(from)
            .is_some_and(|(to, from)| knob_value(knob, to) != knob_value(knob, from))
    };
    // One parameter per band (the turn's fixed axis), less the bands it leaves where they are.
    let ids: Vec<ParamId> = ids
        .into_iter()
        .filter(|&id| matches!(id, ParamId::Band(b, p) if p == param && moved(b)))
        .collect();
    if ids.is_empty() {
        return Vec::new();
    }
    let sets = values
        .into_iter()
        .filter(|&(b, _)| ids.contains(&ParamId::Band(b, param)))
        .map(|(b, p)| Action::SetBand(b, p));
    let mut actions = vec![Action::BeginGesture(ids.clone())];
    actions.extend(sets);
    actions.push(Action::EndGesture(ids));
    actions
}

/// The band parameter `knob` turns.
fn band_param(knob: KnobId) -> BandParam {
    match knob {
        KnobId::Freq => BandParam::Freq,
        KnobId::Gain => BandParam::Gain,
        KnobId::Q => BandParam::Q,
    }
}

/// `knob`'s value in `p` (Hz, dB or Q).
fn knob_value(knob: KnobId, p: &BandParams) -> f64 {
    match knob {
        KnobId::Freq => p.freq_hz,
        KnobId::Gain => p.gain_db,
        KnobId::Q => p.q,
    }
}

/// `p` with `knob`'s value set to `value`, unclamped.
fn with_knob(knob: KnobId, p: BandParams, value: f64) -> BandParams {
    match knob {
        KnobId::Freq => BandParams {
            freq_hz: value,
            ..p
        },
        KnobId::Gain => BandParams {
            gain_db: value,
            ..p
        },
        KnobId::Q => BandParams { q: value, ..p },
    }
}

/// The group drag a turn of `knob` is: the shown band first, then the other selected bands.
/// `couple`: Proportional Q for the turn, the caller's decision (a turn's begin passes
/// `EqState::gain_q`, a reset and a typed value pass off); only the GAIN and Q knobs couple.
// The GAIN knob's drag and every Bell of a group coupling from its own press: SauceEQ's own
// rule (no trace; the GAIN wheel notch is measured).
fn start(eq: &EqState, knob: KnobId, couple: bool) -> Option<Drag> {
    let locked = match knob {
        KnobId::Freq => false,
        KnobId::Gain => gain_locked(eq),
        KnobId::Q => q_locked(eq),
    };
    if locked {
        return None;
    }
    let anchor = shown_band(eq)?;
    let others = eq.selection.bands().iter().copied();
    let bands = std::iter::once(anchor).chain(others.filter(|&b| b != anchor && eq.is_used(b)));
    group(eq, knob, couple, &bands.collect::<Vec<_>>())
}

/// The group drag of a turn of `knob` on `bands`, the first the anchor; `None` without bands or
/// with an anchor not used.
fn group(eq: &EqState, knob: KnobId, couple: bool, bands: &[BandId]) -> Option<Drag> {
    let &anchor = bands.first().filter(|&&b| eq.is_used(b))?;
    let bands = bands.iter().copied();
    let (constraint, kind) = match knob {
        KnobId::Freq => (Axis::Freq, Kind::Gain),
        KnobId::Gain => (Axis::Vertical, Kind::Gain),
        KnobId::Q => (Axis::Vertical, Kind::CtrlQ),
    };
    let origin = Point::new(0.0, 0.0);
    let start: Vec<_> = bands.map(|b| (b, eq.snapshot.band(b).params)).collect();
    let couple = couple && knob != KnobId::Freq;
    Some(Drag {
        anchor,
        origin,
        coupling: drag::coupling(couple, &start),
        start,
        constraint: Some(constraint),
        kind,
        fine: false,
        last: origin,
    })
}

/// `SetBand` for every band of `d`, the anchor's `knob` at normalised `v`.
fn sets(d: &Drag, layout: &Layout, knob: KnobId, v: f64) -> Vec<Action> {
    let target = match knob {
        KnobId::Freq => freq::normalized_to_hz(v),
        KnobId::Gain => gain::normalized_to_db(v),
        KnobId::Q => q::normalized_to_q(v),
    };
    let values = drag::values(d, layout, travel(d, layout, knob, target)).into_iter();
    values.map(|(b, p)| Action::SetBand(b, p)).collect()
}

/// The pointer position of `d` that takes its anchor's `knob` to `target` (Hz, dB or Q).
fn travel(d: &Drag, layout: &Layout, knob: KnobId, target: f64) -> Point {
    let a = d.start[0].1;
    let (dx, dy) = match knob {
        // A dot drag's horizontal scale: the anchor lands on the knob's value and
        // the other bands move by the same ratio.
        KnobId::Freq => {
            let decades = (target / a.freq_hz).log10();
            (decades * layout.pointer_px_per_decade(), 0.0)
        }
        KnobId::Gain => {
            let to = layout.y_of_db(target);
            (0.0, to - layout.y_of_db(a.gain_db))
        }
        // A Ctrl drag multiplies Q by CTRL_DRAG_Q_PER_PX per px up.
        KnobId::Q => (0.0, -(target / a.q).ln() / CTRL_DRAG_Q_PER_PX.ln()),
    };
    Point::new(d.origin.x + dx, d.origin.y + dy)
}

/// The bands a dynamics value well of `eq` moves, the shown band first, then the other selected
/// used bands (the section's rule for several bands); none unless the shown band's section is
/// open and `well` takes input there (`dynamics::active`: not under Auto for Threshold, Attack and
/// Release, the corners only while Free; nothing on a shape without gain or a bypassed band).
fn well_bands(eq: &EqState, well: Well) -> Vec<BandId> {
    let Some(band) = shown_band(eq).filter(|_| wells::takes(eq, well)) else {
        return Vec::new();
    };
    let others = super::buttons::selected(eq).into_iter();
    std::iter::once(band)
        .chain(others.filter(|&b| b != band))
        .collect()
}

/// The host ids of `d`: the well's parameter of each of its bands.
fn well_ids(d: &WellDrag) -> Vec<ParamId> {
    let param = d.well.param();
    d.start
        .iter()
        .map(|&(b, _)| ParamId::Band(b, param))
        .collect()
}

/// `travel` plus `delta` (normalised), limited so the shown band's value, `from`, stays inside
/// `well`'s range: travel past an end is not kept.
fn limited(well: Well, from: f64, travel: f64, delta: f64) -> f64 {
    let (lo, hi) = well.bounds();
    let to = travel + delta;
    match well.offset(from, to) {
        v if v < lo => well.norm(lo) - well.norm(from),
        v if v > hi => well.norm(hi) - well.norm(from),
        _ => to,
    }
}

/// How the shown band's change of a well moves the other bands: the shown band goes from `from`
/// to `to` (clamped), a `travel` on the well's scale.
#[derive(Clone, Copy, Debug)]
struct Follow {
    from: f64,
    to: f64,
    travel: f64,
}

impl Follow {
    /// The shown band at `from` moved by `travel` (limited to the range, [`limited`]).
    fn by(well: Well, from: f64, travel: f64) -> Self {
        let to = clamped(well, well.offset(from, travel));
        Follow { from, to, travel }
    }

    /// The shown band at `from` set to `value`, clamped.
    fn to(well: Well, from: f64, value: f64) -> Self {
        let to = clamped(well, value);
        let travel = well.norm(to) - well.norm(from);
        Follow { from, to, travel }
    }

    /// Another band's settings `d` moved with the shown band, clamped: Range as the GAIN knob's
    /// turn moves the others' gains (`drag`'s gain rule for a knob: by the shown band's ratio, or
    /// adding its change while the shown band is within `MULTI_DRAG_ZERO_DB` of 0 dB — so under a
    /// ratio a band at 0 dB stays there), the other wells by the same travel on their scale.
    fn other(self, well: Well, d: BandDynamics) -> BandDynamics {
        let g = well.get(&d);
        let v = match well {
            Well::Range if self.from.abs() < MULTI_DRAG_ZERO_DB => g + (self.to - self.from),
            Well::Range => g * (self.to / self.from),
            _ => well.offset(g, self.travel),
        };
        well.with(d, v).clamp()
    }
}

/// `v` in `well`'s range (`BandDynamics::clamp`).
fn clamped(well: Well, v: f64) -> f64 {
    well.get(&well.with(BandDynamics::default(), v).clamp())
}

/// A dynamics value well's pointer input (`panel::dynamics::wells::Press`) as host writes, for
/// `graph::interaction::apply` as `Owner::Panel`: a drag is one gesture on the well's parameter of
/// every band it moves ([`well_bands`]) — `Begin` opens it, each `Drag` names those ids
/// (`ContinueGesture`) and moves the bands from their values at the begin ([`Follow`]: Range as
/// the GAIN knob, the others by the same travel), `End` closes it; a wheel turn and a reset are
/// each one gesture on the bands they change (none: nothing; a reset sends each to its default).
/// Every rate is the well's ([`Well::rates`]). Opening the typed field (`Input::Entry`) is the
/// app's; its commit is [`well_typed`].
pub fn well(g: &mut Gesture, eq: &EqState, well: Well, input: Input) -> Vec<Action> {
    match input {
        Input::Begin => {
            // A begin while a turn or drag is open means its end was lost: close that first.
            let mut actions = close(g);
            let bands = well_bands(eq, well);
            if !bands.is_empty() {
                let start = bands
                    .iter()
                    .map(|&b| (b, eq.snapshot.dynamics[b.index()]))
                    .collect();
                let d = WellDrag {
                    well,
                    start,
                    travel: 0.0,
                };
                actions.push(Action::BeginGesture(well_ids(&d)));
                g.1 = Some(d);
            }
            actions
        }
        Input::Drag { delta, fine } => {
            let Some(d) = g.1.as_mut().filter(|d| d.well == well) else {
                return Vec::new();
            };
            let from = well.get(&d.start[0].1);
            let step = normalised_delta(delta, fine, &well.rates());
            d.travel = limited(well, from, d.travel, step);
            let rule = Follow::by(well, from, d.travel);
            let mut actions = vec![Action::ContinueGesture(well_ids(d))];
            let sets = d.start.iter().enumerate().map(|(i, &(b, s))| {
                let to = if i == 0 {
                    well.with(s, rule.to)
                } else {
                    rule.other(well, s)
                };
                Action::SetDynamics(b, to)
            });
            actions.extend(sets);
            actions
        }
        Input::End => match &g.1 {
            Some(d) if d.well == well => close(g),
            _ => Vec::new(),
        },
        Input::Wheel { notches, fine } => {
            let mut actions = close(g);
            let bands = well_bands(eq, well);
            if let Some(&anchor) = bands.first() {
                let now = eq.snapshot.dynamics[anchor.index()];
                let from = well.get(&now);
                let step = normalised_delta(Delta::Notches(notches), fine, &well.rates());
                let rule = Follow::by(well, from, limited(well, from, 0.0, step));
                actions.extend(group_write(eq, &bands, well, now, rule));
            }
            actions
        }
        Input::Reset => {
            let mut actions = close(g);
            let to = |d| well.with(d, well.default_value());
            actions.extend(dynamics::write(eq, &well_bands(eq, well), well.param(), to));
            actions
        }
        Input::Entry => Vec::new(),
    }
}

/// A typed `value` committed on a dynamics value well's field: closes a turn or drag still open,
/// then one gesture in which the shown band gets `value` through the settings' clamp
/// (`BandDynamics::clamp`: typed `40` in Range is +30 dB, `5` in Low is 10 Hz) and the other
/// selected bands follow as a drag to it would move them ([`Follow`]);
/// bands already there are left out, and with none left nothing is sent. A NaN `value`, or a well
/// that takes no input, changes nothing.
pub fn well_typed(g: &mut Gesture, eq: &EqState, well: Well, value: f64) -> Vec<Action> {
    let mut actions = close(g);
    let bands = well_bands(eq, well);
    let Some(&anchor) = bands.first().filter(|_| !value.is_nan()) else {
        return actions;
    };
    let now = eq.snapshot.dynamics[anchor.index()];
    let rule = Follow::to(well, well.get(&now), value);
    actions.extend(group_write(eq, &bands, well, now, rule));
    actions
}

/// One gesture on `well` of `bands` (the shown band first, at `now`): the shown band to the
/// rule's value exactly, the others as it moves them ([`Follow::other`]); bands left where they
/// are send nothing.
fn group_write(
    eq: &EqState,
    bands: &[BandId],
    well: Well,
    now: BandDynamics,
    rule: Follow,
) -> Vec<Action> {
    // A band with the shown band's very settings ends where the shown band does.
    let to = |d: BandDynamics| {
        if d == now {
            well.with(d, rule.to)
        } else {
            rule.other(well, d)
        }
    };
    dynamics::write(eq, bands, well.param(), to)
}
