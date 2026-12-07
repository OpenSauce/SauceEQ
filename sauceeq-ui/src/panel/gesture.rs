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

use super::{Dims, KnobId};
use crate::backend::{BandParam, ParamId};
use crate::graph::geometry::Point;
use crate::graph::interaction::Action;
use crate::graph::interaction::constants::CTRL_DRAG_Q_PER_PX;
use crate::graph::interaction::drag::{self, Axis, Drag, Kind};
use crate::graph::layout::Layout;
use crate::knob::KnobAction;
use crate::model::EqState;

/// The open knob gesture, if any.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gesture(Option<(KnobId, Drag)>);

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
    match &g.0 {
        Some(_) if shown_band(eq).is_none() => close(g),
        _ => Vec::new(),
    }
}

fn close(g: &mut Gesture) -> Vec<Action> {
    let open =
        g.0.take()
            .map(|(_, d)| Action::EndGesture(drag::params(&d)));
    open.into_iter().collect()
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
