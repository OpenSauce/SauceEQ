//! Dot drags: gain, frequency, Q and the
//! modifier rules. A drag starts when a press on a dot passes the threshold on one
//! axis ([`past_threshold`]) and is one host gesture: begin there, set per move, end on release.
//! Every move recomputes from the values at the start plus the total pointer displacement mapped
//! through [`Layout`], so nothing accumulates. Shift, Ctrl and Alt are read on every move
//! ([`on_move`]).
//!
//! `panel::gesture` drives a knob turn through the same [`Drag`] / [`values`] with a fixed axis
//! and [`Kind::Gain`] / [`Kind::CtrlQ`]; a dot drag uses [`Kind::ByShape`] or [`Kind::CtrlQ`] and
//! [`Axis::Alt`].

use sauceeq_dsp::band::{BandId, BandParams, Shape, Slope};
use sauceeq_dsp::units::q;

use super::constants as k;
use super::gain_q;
use super::{Action, Modifiers};
use crate::backend::{BandParam, ParamId};
use crate::graph::geometry::Point;
use crate::graph::layout::Layout;
use crate::model::EqState;

/// Whether a press at `origin` with the pointer now at `pos` has passed the dot-drag threshold:
/// [`DRAG_THRESHOLD_PER_AXIS_PX`](k::DRAG_THRESHOLD_PER_AXIS_PX) on one axis,
/// max(|dx|, |dy|) ≥ 5. Below it on both axes the release is a click. The one rule for a press
/// on a dot (plain, Alt, Ctrl or Shift) or a band's area, at the move and at the release.
// VERIFIED: see the
// constant. Passed soon after the press, the full offset from the press applies (the threshold
// is not subtracted: (5, 0) → 1036.159 Hz, (0, 5) → −0.270271 dB); passed late, a dot drag counts
// from there ([`travel_from`]).
#[must_use]
pub fn past_threshold(origin: Point, pos: Point) -> bool {
    let travel = (pos.x - origin.x).abs().max((pos.y - origin.y).abs());
    travel >= k::DRAG_THRESHOLD_PER_AXIS_PX
}

/// The axis a drag keeps.
#[derive(Clone, Debug, PartialEq)]
pub enum Axis {
    /// Frequency only; the other axis stays at its value in [`Drag::start`].
    Freq,
    /// Gain (or Q) only; the frequency stays at its value in [`Drag::start`].
    Vertical,
    /// A dot drag's Alt, read on every move: with Alt `held` now, the axis
    /// of the larger total pointer travel since the press at `press` (a tie keeps the vertical
    /// one), whenever Alt went down; the other axis shows each band's value at the press,
    /// `at_press` (the dragged bands in [`Drag::start`]'s order), bit for bit, whatever a Shift or
    /// Ctrl re-base did in between; the kept one moves as without Alt. With Alt up, no axis is
    /// kept: a free drag from [`Drag::start`]. Every dot drag carries it, from its start.
    // VERIFIED by hand
    // and in the pointer traces: the later, larger travel wins on both
    // paths; at 30 px up against 30 right it has flipped, at 29 not; when it flips the frequency
    // returns to its press value. That the axis can flip back and forth during one drag follows
    // from deciding per move; UNVERIFIED as such.
    // VERIFIED (Alt traces): Alt released
    // during the drag frees it at once (10 px right, Alt up, 80 up → 1073.626 Hz, +4.324326 dB);
    // Alt pressed during it constrains it at once from the press (30 right, Alt, 10 up →
    // unchanged; 40 up → 999.999853 Hz, +2.162163 dB).
    // UNVERIFIED: a mostly vertical Ctrl+Alt drag (not run; the Ctrl+Alt trace is mostly
    // horizontal): Q only, the frequency at its press value, as before.
    Alt {
        press: Point,
        at_press: Vec<(BandId, BandParams)>,
        held: bool,
    },
}

impl Axis {
    /// The axis kept with the pointer at `pos`: [`Axis::Freq`] or [`Axis::Vertical`]; none for
    /// [`Axis::Alt`] with Alt up.
    fn at(&self, pos: Point) -> Option<Axis> {
        match self {
            Axis::Freq => Some(Axis::Freq),
            Axis::Alt { held: false, .. } => None,
            Axis::Alt { press, .. } if (pos.x - press.x).abs() > (pos.y - press.y).abs() => {
                Some(Axis::Freq)
            }
            Axis::Vertical | Axis::Alt { .. } => Some(Axis::Vertical),
        }
    }

    /// Whether the axis is a knob's fixed one ([`Axis::Freq`] / [`Axis::Vertical`]), not a dot
    /// drag's Alt.
    fn is_fixed(&self) -> bool {
        !matches!(self, Axis::Alt { .. })
    }
}

/// What vertical travel changes, band by band.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A dot drag without Ctrl: each band by its own shape, whichever dot is pressed.
    /// A band with gain takes gain and keeps its Q, by the selection's law ([`group_gain`]:
    /// every gain × (1 + s·D/G), or + D when the pressed band is at 0 dB or gainless;
    /// the gain law below). A gainless band takes Q × 10 per
    /// [`GAINLESS_Q_DB_PER_DECADE`](k::GAINLESS_Q_DB_PER_DECADE) dB of travel up in an
    /// additive drag only ([`is_additive`]); in a proportional one its Q stays.
    ByShape,
    /// Gain only, from the anchor: it takes the pointer's dB travel and the other gain bands its
    /// ratio; gainless bands and every Q stay. The panel's FREQ / GAIN knob turn
    /// (`panel::gesture`), where the shown band must take the knob's value.
    Gain,
    /// Ctrl: Q × [`CTRL_DRAG_Q_PER_PX`](k::CTRL_DRAG_Q_PER_PX) per px up on every band,
    /// gains unchanged; horizontal travel still moves the frequency.
    CtrlQ,
}

/// A drag in progress.
#[derive(Clone, Debug, PartialEq)]
pub struct Drag {
    /// The pressed band.
    pub anchor: BandId,
    /// Pointer position the displacement is measured from: the press, or the last Shift change;
    /// its `y` also the last Ctrl change (a Ctrl change re-bases the vertical axis only).
    pub origin: Point,
    /// Every dragged band with its values at `origin`; the anchor first. After a Shift re-base
    /// of an Alt drag they hold the travel on both axes, the dropped one's too ([`on_move`]).
    pub start: Vec<(BandId, BandParams)>,
    /// The axis kept: a knob's fixed one, or a dot drag's Alt decided per move ([`Axis::Alt`]).
    pub constraint: Option<Axis>,
    /// What vertical travel changes: a knob's, or a dot drag's as of the last Ctrl change.
    pub kind: Kind,
    /// Shift (×0.1) as of `origin`.
    pub fine: bool,
    /// Pointer position at the last event.
    pub last: Point,
    /// Proportional Q ([`EqState::gain_q`]) for this gesture: each coupled band's values at its
    /// press, the reference both laws read ([`gain_q`]); `None` with it off. Bells only
    /// ([`coupling`]). Kept apart from `start`: a Shift re-base rewrites `start` and keeps it; a
    /// Ctrl change and a wheel notch during the drag re-reference it at the values reached
    /// ([`on_move`], [`on_wheel`]).
    pub coupling: Option<Vec<(BandId, BandParams)>>,
}

/// Proportional Q's press reference for a gesture on the bands `start` (values at its press):
/// with `couple`, each Bell band's values; `None` without. Every other shape, and every
/// non-Bell band of a mixed selection, moves as with it off.
#[must_use]
pub fn coupling(couple: bool, start: &[(BandId, BandParams)]) -> Option<Vec<(BandId, BandParams)>> {
    couple.then(|| {
        (start.iter())
            .filter(|(_, p)| p.shape == Shape::Bell)
            .copied()
            .collect()
    })
}

/// `band`'s press reference in `d`, if Proportional Q couples it.
fn reference(d: &Drag, band: BandId) -> Option<BandParams> {
    let refs = d.coupling.as_ref()?;
    refs.iter().find(|(b, _)| *b == band).map(|&(_, p)| p)
}

/// Proportional Q on the values `v` a move gives a coupled band whose press values are `r`:
/// a gain gesture ([`Kind::ByShape`], [`Kind::Gain`]) sets Q from the new gain, a Q gesture
/// ([`Kind::CtrlQ`]) the gain from the new Q, each by its law from the press ([`gain_q`]: the
/// driving value clamped first, the coupled one clamped; the press values give the press's
/// value back bit for bit).
fn couple(kind: Kind, r: BandParams, v: &mut BandParams) {
    match kind {
        Kind::ByShape | Kind::Gain => v.q = gain_q::q_after_gain(r.gain_db, r.q, v.gain_db),
        Kind::CtrlQ => v.gain_db = gain_q::gain_after_q(r.gain_db, r.q, v.q),
    }
}

/// Where a dot drag's travel counts from (the time rule): the press at `press` (its point
/// and its `t_ms`) passed the threshold with the move at `moved`. Less than
/// [`DOT_DRAG_FULL_TRAVEL_MS`](k::DOT_DRAG_FULL_TRAVEL_MS) after the press the press point (the
/// full travel); from then on that move's point, so the travel up to the threshold is lost and
/// the band follows 1:1 from there.
// VERIFIED (measured, one pixel at a time): see the constant; 1 … 5 px
// read 0, 6 px +0.054056 dB (1 px).
// INFERRED: every trace crossed at exactly 5 px, straight up, with no modifier: that a
// late move past 5 px in one step loses all its travel, that the other axis restarts there too,
// that horizontal travel follows the same rule, and that it holds with Shift, Ctrl or Alt held
// (Alt's axis is still decided from the press, [`start`]) are unmeasured.
#[must_use]
pub fn travel_from(press: (Point, u64), moved: (Point, u64)) -> Point {
    let late = moved.1.saturating_sub(press.1) >= k::DOT_DRAG_FULL_TRAVEL_MS;
    if late { moved.0 } else { press.0 }
}

/// The press on `anchor` at `press` passed the threshold at `pos`: the drag, its travel counted
/// from `from` ([`travel_from`]), and its first actions (exclusive selection of an unselected
/// dot, the gesture's begin, the first values). Alt's axis is decided from the press. `couple`:
/// Proportional Q for this gesture (the caller's [`EqState::gain_q`]; [`coupling`]).
#[must_use]
pub fn start(
    eq: &EqState,
    layout: &Layout,
    anchor: BandId,
    (press, from): (Point, Point),
    pos: Point,
    mods: Modifiers,
    couple: bool,
) -> (Drag, Vec<Action>) {
    let mut actions = Vec::new();
    // VERIFIED: an unselected dot moves alone and becomes the only selection;
    // VERIFIED: a selected one moves the whole selection.
    let mut bands = vec![anchor];
    if eq.selection.contains(anchor) {
        let others = eq.selection.bands().iter().filter(|&&b| b != anchor);
        bands.extend(others.filter(|&&b| eq.is_used(b)));
    } else {
        actions.push(Action::SelectOnly(anchor));
    }
    let start = bands
        .into_iter()
        .map(|b| (b, eq.snapshot.band(b).params))
        .collect::<Vec<_>>();
    let drag = Drag {
        anchor,
        origin: from,
        constraint: Some(alt_axis(press, &start, mods)),
        coupling: coupling(couple, &start),
        start,
        kind: kind_of(mods),
        fine: mods.shift,
        last: pos,
    };
    actions.extend(begin(&drag, layout, pos));
    (drag, actions)
}

/// A press on the overall curve at `origin` passed the threshold at `pos` and creates `band`
/// with `params` in the same action batch: the dot drag of that
/// band alone, from `params` (it is not in `eq` yet), and its first actions — the gesture's begin
/// and the values for the full travel from the press (the dot drag's pattern). No selection action
/// (the creation selects it) and Alt up at the start (with Alt at the threshold the curve press
/// creates nothing: Alt creation is extended); Ctrl and Shift as on a dot ([`start`]),
/// and all three read live afterwards ([`on_move`]). `params` stand at `pos`'s column
/// (`create::on_curve_drag`), so the x travel up to the threshold counts twice and the vertical
/// travel once (0 dB at the creation). `couple` as for [`start`]: a created Bell's Q follows its
/// gain from 0 dB.
// SauceEQ's own rule (no trace): the creation drag couples as a dot drag of the new band.
// VERIFIED (curve-drag traces in every direction and on the diagonal):
// band x = pointer x + the x travel at the creation event, both directions,
// for the rest of the drag; gain = the vertical travel from the press 1:1, from 0 dB on a raised
// curve too (`-c700down`).
// INFERRED: Shift / Ctrl / Alt during a creation drag are the dot drag's rules.
#[must_use]
pub fn start_created(
    layout: &Layout,
    band: BandId,
    params: BandParams,
    origin: Point,
    pos: Point,
    mods: Modifiers,
    couple: bool,
) -> (Drag, Vec<Action>) {
    let start = vec![(band, params)];
    let drag = Drag {
        anchor: band,
        origin,
        constraint: Some(alt_axis(origin, &start, mods)),
        coupling: coupling(couple, &start),
        start,
        kind: kind_of(mods),
        fine: mods.shift,
        last: pos,
    };
    let actions = begin(&drag, layout, pos);
    (drag, actions)
}

/// A dot drag's [`Axis::Alt`] for a press at `press` with the dragged bands at `start`, Alt as in
/// `mods`. Decided from the press, not from a later Shift or Ctrl re-base of `origin`.
fn alt_axis(press: Point, start: &[(BandId, BandParams)], mods: Modifiers) -> Axis {
    Axis::Alt {
        press,
        at_press: start.to_vec(),
        held: mods.alt,
    }
}

/// Ctrl → Q on every band (and frequency), else each band by its shape.
fn kind_of(mods: Modifiers) -> Kind {
    if mods.ctrl {
        Kind::CtrlQ
    } else {
        Kind::ByShape
    }
}

/// The gesture's begin on the drag's parameters, then its values with the pointer at `pos`.
fn begin(d: &Drag, layout: &Layout, pos: Point) -> Vec<Action> {
    let mut actions = vec![Action::BeginGesture(params(d))];
    actions.extend(sets(d, layout, pos));
    actions
}

/// A move of the dot drag `d` to `pos` with `mods` held now; `begun` is every parameter its host
/// gesture has begun (the machine's list, which the drag's `EndGesture` ends). The modifiers are
/// read on every move, so a change takes effect at the first move after it; the change itself
/// moves nothing.
/// - Shift: re-bases the drag at the previous pointer position (the travel up to there at the
///   old rate), and this event's travel applies at the new rate: no jump, and no motion lost.
/// - Ctrl: re-bases the vertical axis there ([`rebase_vertical`]): the values reached are kept,
///   and the vertical travel after it goes to Q (Ctrl down: [`Kind::CtrlQ`]) or to gain / each
///   shape's own rule (Ctrl up: [`Kind::ByShape`]). The horizontal travel stays counted from the
///   press or the last Shift re-base.
/// - Alt: [`Axis::Alt`]'s `held`. Down: the axis of the larger total travel since the press, the
///   other at its press value; up: a free drag from [`Drag::start`].
///
/// A parameter the drag moves now that its gesture has not begun (Q after Ctrl goes down, gain
/// after Ctrl goes up on a drag begun with Ctrl) joins the open gesture first, in this batch
/// ([`Action::ExtendGesture`], added to `begun`): one gesture, one undo state.
// VERIFIED (Ctrl traces): Ctrl released
// during a Ctrl drag (20 px up: Q 0.478176) → 20 px more up give +1.081081 dB and Q stays; Ctrl
// pressed during a plain drag (20 px up: +1.081081 dB) → 20 px more up give Q 0.478177 and the
// gain stays; each part one Undo back to 1000 Hz / 0 dB / Q 1.
// INFERRED: the horizontal travel is not re-based by a Ctrl change (unmeasured across
// one); the vertical values reached under Alt are the travel on both axes, as a Shift re-base
// keeps them (a Ctrl change during an Alt drag unmeasured).
// UNVERIFIED: when Shift takes effect relative to Alt / Ctrl (a Shift and a
// Ctrl change on one move: Shift's re-base first, then Ctrl's).
pub fn on_move(
    d: &mut Drag,
    begun: &mut Vec<ParamId>,
    layout: &Layout,
    pos: Point,
    mods: Modifiers,
) -> Vec<Action> {
    if mods.shift != d.fine {
        // An Alt drag keeps the travel on both axes: the dropped axis still shows its press
        // value ([`values`]), and if it wins later it resumes from this travel at the old rate.
        // Alt's press values are not touched: a later Alt
        // shows them whatever was re-based in between.
        let fixed = d.constraint.as_ref().filter(|axis| axis.is_fixed());
        d.start = moved(d, layout, d.last, fixed.cloned());
        d.origin = d.last;
        d.fine = mods.shift;
    }
    // A knob turn's `Kind::Gain` never comes here; a dot drag is `ByShape` or `CtrlQ`.
    let kind = kind_of(mods);
    if kind != d.kind && d.kind != Kind::Gain {
        rebase_vertical(d, layout);
        d.kind = kind;
    }
    if let Some(Axis::Alt { held, .. }) = &mut d.constraint {
        *held = mods.alt;
    }
    let new: Vec<ParamId> = (params(d).into_iter())
        .filter(|p| !begun.contains(p))
        .collect();
    let mut actions = Vec::new();
    if !new.is_empty() {
        begun.extend(&new);
        actions.push(Action::ExtendGesture(new));
    }
    d.last = pos;
    actions.extend(sets(d, layout, pos));
    actions
}

/// A Ctrl change during the drag: each band's vertical values (gain and Q) reached at the
/// previous pointer position, by the kind in effect until now, become its start values, and the
/// vertical travel counts from there. The travel on both axes is taken, as a Shift re-base takes
/// it (an Alt drag's dropped axis still shows its press value, [`values`]); the frequency keeps
/// its start value and the horizontal travel its origin, so a Ctrl change moves no frequency.
fn rebase_vertical(d: &mut Drag, layout: &Layout) {
    let fixed = d
        .constraint
        .as_ref()
        .filter(|axis| axis.is_fixed())
        .cloned();
    let reached = moved(d, layout, d.last, fixed);
    for ((_, start), (_, at)) in d.start.iter_mut().zip(reached) {
        (start.gain_db, start.q) = (at.gain_db, at.q);
    }
    // Proportional Q re-references there too: the law that now drives starts from the values
    // reached. SauceEQ's own rule (no trace).
    let starts = &d.start;
    if let Some(refs) = &mut d.coupling {
        for (band, r) in refs.iter_mut() {
            if let Some((_, s)) = starts.iter().find(|(b, _)| b == band) {
                (r.gain_db, r.q) = (s.gain_db, s.q);
            }
        }
    }
    d.origin.y = d.last.y;
}

/// Whether the drag leaves Q alone: one band dragged, and it is a brickwall cut, which has no Q
/// (its design ignores Q; the panel locks a lone band's Q there, `panel::gesture::q_locked`). Its
/// plain vertical travel, a Ctrl drag's and a wheel notch during the drag then write no Q, and
/// the gesture never begins Q ([`params`]). With several bands dragged every Q moves as usual
/// (the panel's rule for several bands). Only the brickwall: a 0 / 6 dB/oct cut or an Even Tilt,
/// whose Q the panel also dims, keeps its drag Q.
// SauceEQ's own rule (no trace): a brickwall cut has no Q.
#[must_use]
pub fn q_fixed(d: &Drag) -> bool {
    matches!(d.start.as_slice(), [(_, p)] if p.slope == Slope::Brickwall)
}

/// A wheel turn during the drag (`wheel::on_drag`): every dragged band's Q × `factor`
/// in the drag's own values — [`Drag::start`], and an Alt drag's press values, which its dropped
/// axis shows — each clamped to the Q range. Every later move then keeps it, a Shift re-base
/// carries it, and it multiplies with what the drag does to Q (a gainless band's vertical travel,
/// a Ctrl drag's); gains and frequencies are untouched. The values at the pointer's last position.
// UNVERIFIED at the ends of the Q range: the wheel scales the drag's start Q
// and that is clamped, so on a band whose Q the drag does not move (a gain band) a notch acts on
// the shown Q exactly as outside a drag (the wheel's clamp); on one it moves, past an end of the
// range, on the start Q.
///
/// With Proportional Q each coupled band re-references at the values reached, with the notch's
/// Q: in a gain → Q drag that is the press reference's Q scaled; in a Q → gain one the notch
/// adds no gain. Nothing when the drag leaves Q alone ([`q_fixed`]).
// SauceEQ's own rule (no trace; the approach review's one rule for both drags).
pub fn on_wheel(d: &mut Drag, layout: &Layout, factor: f64) -> Vec<Action> {
    if q_fixed(d) {
        return Vec::new();
    }
    // `BandParams::clamp`'s rule for Q.
    let scaled = |from: f64| q::clamp_q(from * factor, q::Q_DEFAULT);
    let scale = |(_, p): &mut (BandId, BandParams)| p.q = scaled(p.q);
    let fixed = (d.constraint.as_ref())
        .filter(|axis| axis.is_fixed())
        .cloned();
    let reached = d
        .coupling
        .is_some()
        .then(|| moved(d, layout, d.last, fixed.clone()));
    d.start.iter_mut().for_each(scale);
    if let Some(Axis::Alt { at_press, .. }) = &mut d.constraint {
        at_press.iter_mut().for_each(scale);
    }
    if let Some(reached) = reached {
        // A Q drag's Q at the last position, from the scaled start (its gain is re-derived).
        let after = moved(d, layout, d.last, fixed);
        let kind = d.kind;
        for (band, r) in d.coupling.iter_mut().flatten() {
            let at = |list: &[(BandId, BandParams)]| {
                list.iter().find(|(b, _)| b == band).map(|&(_, p)| p)
            };
            if let (Some(was), Some(now)) = (at(&reached), at(&after)) {
                r.gain_db = was.gain_db;
                r.q = if kind == Kind::CtrlQ {
                    now.q
                } else {
                    scaled(was.q)
                };
            }
        }
    }
    sets(d, layout, d.last)
}

/// The parameters the drag can change now: its frequency and the vertical parameter of its kind
/// (gain or Q) of every band — none for a gainless band in a proportional [`Kind::ByShape`]
/// drag, whose Q stays, nor for a lone brickwall cut ([`q_fixed`]); a knob's fixed axis only its
/// own. A dot drag ([`Axis::Alt`])
/// may end on either axis, so it lists both. A dot drag's gesture begins this list at the start;
/// a Ctrl change, or a Shift re-base that makes the drag additive, may add to it ([`on_move`]).
#[must_use]
pub fn params(d: &Drag) -> Vec<ParamId> {
    let additive = is_additive(&d.start, d.anchor);
    let q_fixed = q_fixed(d);
    let mut out = Vec::new();
    for &(band, p) in &d.start {
        if d.constraint != Some(Axis::Vertical) {
            out.push(ParamId::Band(band, BandParam::Freq));
        }
        if d.constraint == Some(Axis::Freq) {
            continue;
        }
        // A band Proportional Q couples lists both from the gesture's begin, whether or not
        // its coupled value can change (a burst's notches keep the same set).
        if reference(d, band).is_some() {
            out.push(ParamId::Band(band, BandParam::Gain));
            out.push(ParamId::Band(band, BandParam::Q));
            continue;
        }
        let vertical = match d.kind {
            Kind::ByShape | Kind::Gain if p.shape.has_gain() => Some(BandParam::Gain),
            Kind::Gain => None,
            _ if q_fixed => None,
            Kind::ByShape if !additive => None,
            Kind::ByShape | Kind::CtrlQ => Some(BandParam::Q),
        };
        out.extend(vertical.map(|bp| ParamId::Band(band, bp)));
    }
    out
}

fn sets(d: &Drag, layout: &Layout, pos: Point) -> Vec<Action> {
    let values = values(d, layout, pos);
    values
        .into_iter()
        .map(|(b, p)| Action::SetBand(b, p))
        .collect()
}

/// Every dragged band's values with the pointer at `pos`.
#[must_use]
pub fn values(d: &Drag, layout: &Layout, pos: Point) -> Vec<(BandId, BandParams)> {
    let kept = d.constraint.as_ref().and_then(|axis| axis.at(pos));
    let mut out = moved(d, layout, pos, kept.clone());
    // Alt's dropped axis shows each band's value at the press, bit for bit, even after
    // a Shift or Ctrl re-base moved it in `start`.
    if let (Some(Axis::Alt { at_press, .. }), Some(kept)) = (&d.constraint, kept) {
        for ((_, v), (_, p)) in out.iter_mut().zip(at_press) {
            if kept == Axis::Freq {
                (v.gain_db, v.q) = (p.gain_db, p.q);
            } else {
                v.freq_hz = p.freq_hz;
            }
        }
    }
    out
}

/// Every dragged band's values at `pos` from [`Drag::start`], keeping only axis `kept` if any
/// (the other at its value in `start`).
fn moved(d: &Drag, layout: &Layout, pos: Point, kept: Option<Axis>) -> Vec<(BandId, BandParams)> {
    let scale = if d.fine { k::FINE } else { 1.0 };
    let (mut dx, mut dy) = ((pos.x - d.origin.x) * scale, (pos.y - d.origin.y) * scale);
    // A Ctrl drag keeps its horizontal travel; only an axis constraint
    // drops one.
    match kept {
        Some(Axis::Freq) => dy = 0.0,
        Some(Axis::Vertical) => dx = 0.0,
        _ => {}
    }
    // Frequency on the pointer (readout) scale, 324.119 px/decade in
    // the full view, by the same ratio for every band; VERIFIED by five drag
    // readouts. The dot is drawn on the grid
    // map, so it sits up to ≈ 0.016 % of the travel from the pointer (0.013 px per
    // 80 px), as measured. Gain by the pointer's dB displacement (the Layout
    // inverse), also on shelves, whose node shows half of it.
    let ratio = 10f64.powf(dx / layout.pointer_px_per_decade());
    let db = layout.db_of_y(d.origin.y + dy) - layout.db_of_y(d.origin.y);
    let gains = if dy == 0.0 { None } else { gain_rule(d, db) };
    let additive = is_additive(&d.start, d.anchor);
    let q_fixed = q_fixed(d);
    // A value the drag does not move stays bit-identical, so the host gets no value for a
    // parameter outside the gesture's list (a knob's fixed axis) and no spurious one.
    d.start
        .iter()
        .map(|&(band, p)| {
            let mut v = p;
            if dx != 0.0 {
                v.freq_hz = p.freq_hz * ratio;
            }
            if let Some(g) = gains.filter(|_| p.shape.has_gain()) {
                v.gain_db = g.gain(band, p.gain_db);
            }
            if dy != 0.0 && !q_fixed {
                match d.kind {
                    // Up (dy < 0) lowers Q.
                    Kind::CtrlQ => v.q = p.q * k::CTRL_DRAG_Q_PER_PX.powf(-dy),
                    // VERIFIED by hand:
                    // a gainless band in the selection takes Q (up raises it),
                    // a gain band takes gain and keeps its Q (the gainless dot dragged).
                    // VERIFIED (gain dots at 0 dB and +3 dB): a
                    // gain dot dragged moves a selected gainless band's Q only when the drag is
                    // additive (the dragged Bell at 0 dB: Q 1.450939 at 56 px up, 1/1110 host
                    // per px); in a proportional one (the Bell at +3 dB) its Q stays 1.000000.
                    Kind::ByShape if !p.shape.has_gain() && additive => {
                        v.q = p.q * 10f64.powf(db / k::GAINLESS_Q_DB_PER_DECADE);
                    }
                    Kind::ByShape | Kind::Gain => {}
                }
            }
            // Proportional Q from the band's press reference (not `start`, which a Shift
            // re-base rewrites); unchanged driving value → the reference's value bit for bit.
            if let Some(r) = reference(d, band) {
                couple(d.kind, r, &mut v);
            }
            // Edges UNVERIFIED: the parameter ranges clamp.
            (band, v.clamp())
        })
        .collect()
}

/// How a drag (or a Ctrl wheel notch, `wheel::on_scroll`) moves gains: the reference band goes
/// from `from` to `to` dB and every other gain adds that change (`additive`) or is multiplied by
/// its ratio.
#[derive(Clone, Copy, Debug)]
pub(super) struct GainRule {
    /// The band that takes `to` exactly (no rounding: a lone band follows the pointer bit for
    /// bit); none when the pressed band is gainless.
    reference: Option<BandId>,
    from: f64,
    to: f64,
    additive: bool,
}

impl GainRule {
    /// The new gain of gain band `band` that starts at `g` dB.
    pub(super) fn gain(self, band: BandId, g: f64) -> f64 {
        if Some(band) == self.reference {
            self.to
        } else if self.additive {
            g + (self.to - self.from)
        } else {
            g * (self.to / self.from)
        }
    }
}

/// The gain rule of `d` for `db` of pointer travel; `None` when no gain moves (Ctrl, or the
/// reference's gain unchanged after its clamp).
fn gain_rule(d: &Drag, db: f64) -> Option<GainRule> {
    match d.kind {
        Kind::CtrlQ => None,
        // A knob turn: the shown band takes the knob's value, the others its ratio (its change
        // from 0 dB).
        Kind::Gain => {
            let &(band, p) = d.start.first()?;
            moved_to(band, p, db, p.gain_db.abs() < k::MULTI_DRAG_ZERO_DB)
        }
        Kind::ByShape => group_gain(&d.start, d.anchor, db),
    }
}

/// Whether the gain law is additive for the bands `group` (values at the press) moved from
/// band `pressed`'s dot: `pressed` is gainless or within
/// [`MULTI_DRAG_ZERO_DB`](k::MULTI_DRAG_ZERO_DB) of 0 dB. Then every gain adds the travel and a
/// [`Kind::ByShape`] drag moves the gainless bands' Q.
// VERIFIED (a 0 dB and a +0.117 dB dot): a
// dragged 0 dB band → additive; a dragged +0.1171875 dB band → proportional.
// INFERRED: a gainless pressed band is additive too (the results file: "a gainless band behaves as
// a 0 dB band under k"; only a gainless dot with a 0 dB band selected is measured);
// the 0.005 dB edge between exact 0 and +0.1171875 (not verified).
pub(super) fn is_additive(group: &[(BandId, BandParams)], pressed: BandId) -> bool {
    group
        .iter()
        .find(|&&(b, _)| b == pressed)
        .is_some_and(|(_, p)| !p.shape.has_gain() || p.gain_db.abs() < k::MULTI_DRAG_ZERO_DB)
}

/// The dot drag's gain law for the bands `group` (values at the press, gainless ones included)
/// moved by `db` dB of travel from band `pressed`'s dot: with G the largest |gain| in `group` and
/// s the sign of `pressed`'s gain, every gain × k = 1 + s·D/G; additive ([`is_additive`]): every
/// gain + D. k is carried by the largest band ([`largest`]), which moves by D in magnitude —
/// outward when its sign is `pressed`'s, inward otherwise — and clamps at ±30 dB, the others
/// keeping their ratio to it. `None` when no gain moves.
// VERIFIED (mixed, tied and zero-gain groups;
// both repeats exact, ≤ 2.4·10⁻⁶ dB): k = 1 + s·D/G with s from
// the **dragged** band (`mixed-b1`: +3 dragged drives −6 outward, 56 px up → +4.513512 /
// −9.027027); ties need no rule (k is the same whichever tied band carries it); k passes through
// 0 (`tie-b2`: 56 px → −0.027027 / +0.027025); a non-dragged 0 dB band stays 0 (`zero-b2`).
// INFERRED: a dragged 0 dB band with another selected gain nonzero adds D to every gain (the
// results file's Facts line; each additive source had the other gains at 0; not verified); the
// ±30 dB clamp holds k at the largest band's end (edges unmeasured).
pub(super) fn group_gain(
    group: &[(BandId, BandParams)],
    pressed: BandId,
    db: f64,
) -> Option<GainRule> {
    let &(_, p) = group.iter().find(|&&(b, _)| b == pressed)?;
    if !p.shape.has_gain() {
        // INFERRED (see `is_additive`): every gain + D, each clamped on its own.
        let additive = true;
        return (db != 0.0).then_some(GainRule {
            reference: None,
            from: 0.0,
            to: db,
            additive,
        });
    }
    if is_additive(group, pressed) {
        return moved_to(pressed, p, db, true);
    }
    let &(band, l) = largest(group, pressed)?;
    let s = p.gain_db.signum() * l.gain_db.signum();
    moved_to(band, l, s * db, false)
}

/// The rule that takes `band` (at `p`) by `db` dB, clamped, the others `additive` or by its
/// ratio; `None` when its gain does not change.
fn moved_to(band: BandId, p: BandParams, db: f64, additive: bool) -> Option<GainRule> {
    let to = BandParams {
        gain_db: p.gain_db + db,
        ..p
    }
    .clamp()
    .gain_db;
    let from = p.gain_db;
    (to != from).then_some(GainRule {
        reference: Some(band),
        from,
        to,
        additive,
    })
}

/// The gain band of `group` with the largest |gain| (G), which carries k; a tie goes to the
/// pressed band if it is among the tied (so that it takes the exact value), else to the lowest
/// band number — the choice changes no gain beyond rounding.
fn largest(group: &[(BandId, BandParams)], pressed: BandId) -> Option<&(BandId, BandParams)> {
    let gain_bands = group.iter().filter(|(_, p)| p.shape.has_gain());
    gain_bands.max_by(|(a, pa), (b, pb)| {
        let size = pa.gain_db.abs().total_cmp(&pb.gain_db.abs());
        let is_pressed = (*a == pressed).cmp(&(*b == pressed));
        size.then(is_pressed).then(b.cmp(a))
    })
}

/// A brickwall cut has no Q ([`q_fixed`]): every Q path of a dot drag, by event sequence through
/// the display's machine and a mock host. Each case runs the same events on the same band at
/// 96 dB/oct as the control, whose Q does move.
#[cfg(test)]
mod brickwall_q_tests {
    // Tests may index and panic: a panic is a failed test.
    #![allow(clippy::indexing_slicing, clippy::panic)]

    use sauceeq_dsp::band::{BandId, BandParams, Shape, Slope};

    use super::super::{Button, InputEvent, Interaction, Modifiers, apply, handle};
    use crate::backend::{BandParam, Call, DisplayRange, MockBackend, ParamId};
    use crate::graph::geometry::{Point, node_pos, product_layout};
    use crate::graph::layout::Layout;
    use crate::model::EqState;

    const CTRL: Modifiers = Modifiers {
        shift: false,
        ctrl: true,
        alt: false,
    };
    const NONE: Modifiers = Modifiers {
        shift: false,
        ctrl: false,
        alt: false,
    };

    /// The machine on the product layout, a mock host, `bands` created, the first `selected`
    /// of them selected.
    struct Rig {
        m: Interaction,
        eq: EqState,
        mock: MockBackend,
        layout: Layout,
        bands: Vec<BandId>,
        t: u64,
        press: Point,
    }

    impl Rig {
        fn new(bands: &[BandParams], selected: usize) -> Self {
            let mut eq = EqState::default();
            eq.snapshot.display_range = DisplayRange::Db30;
            let bands: Vec<BandId> = bands.iter().filter_map(|&p| eq.create_band(p)).collect();
            eq.clear_selection();
            eq.selection.set_many(bands.iter().copied().take(selected));
            let mock = MockBackend::new(eq.snapshot.clone());
            Rig {
                m: Interaction::default(),
                eq,
                mock,
                layout: product_layout(DisplayRange::Db30),
                bands,
                t: 0,
                press: Point::new(0.0, 0.0),
            }
        }

        fn q(&self, i: usize) -> f64 {
            self.eq.snapshot.band(self.bands[i]).params.q
        }

        fn send(&mut self, event: InputEvent) {
            let actions = handle(&mut self.m, &self.eq, &self.layout, event);
            apply(&actions, &mut self.eq, &self.mock);
        }

        fn press(&mut self, i: usize, mods: Modifiers) {
            self.press = node_pos(&self.eq.snapshot.band(self.bands[i]).params, &self.layout);
            self.t += 1;
            let (pos, t_ms) = (self.press, self.t);
            self.send(InputEvent::Press {
                button: Button::Left,
                pos,
                mods,
                clicks: 1,
                t_ms,
            });
        }

        /// A move `dy` px below the press.
        fn to(&mut self, dy: f64, mods: Modifiers) {
            self.t += 1;
            let pos = Point::new(self.press.x, self.press.y + dy);
            let t_ms = self.t;
            self.send(InputEvent::Move { pos, mods, t_ms });
        }

        /// One wheel notch up over the press point, 1 s after the last event.
        fn notch(&mut self) {
            self.t += 1000;
            let (pos, t_ms) = (self.press, self.t);
            self.send(InputEvent::Scroll {
                pos,
                notches: 1.0,
                mods: NONE,
                t_ms,
            });
        }

        fn release(&mut self) {
            let pos = self.press;
            self.send(InputEvent::Release {
                button: Button::Left,
                pos,
                mods: NONE,
            });
        }

        /// Host calls on band `i`'s Q: begins and sets.
        fn q_calls(&self, i: usize) -> usize {
            let q = ParamId::Band(self.bands[i], BandParam::Q);
            let calls = self.mock.calls().into_iter();
            calls
                .filter(|c| matches!(c, Call::Begin(p) | Call::Set(p, _) if *p == q))
                .count()
        }

        /// Whether the host got a begin on band `i`'s frequency (the gesture ran).
        fn freq_begun(&self, i: usize) -> bool {
            let f = ParamId::Band(self.bands[i], BandParam::Freq);
            self.mock
                .calls()
                .iter()
                .any(|c| matches!(c, Call::Begin(p) if *p == f))
        }
    }

    /// One case: its name and its events.
    type Case = (&'static str, fn(&mut Rig));

    fn cut(shape: Shape, slope: Slope, freq_hz: f64) -> BandParams {
        BandParams {
            slope,
            freq_hz,
            ..BandParams::default_for(shape)
        }
    }

    /// Every case's events, on a lone Low Cut at 1 kHz.
    fn plain(r: &mut Rig) {
        r.press(0, NONE);
        r.to(-10.0, NONE);
        r.to(-60.0, NONE);
        r.release();
    }
    fn ctrl(r: &mut Rig) {
        r.press(0, CTRL);
        r.to(-10.0, CTRL);
        r.to(-30.0, CTRL);
        r.release();
    }
    fn ctrl_mid_drag(r: &mut Rig) {
        r.press(0, NONE);
        r.to(-10.0, NONE);
        r.to(-20.0, CTRL);
        r.to(-50.0, CTRL);
        r.release();
    }
    fn wheel_held(r: &mut Rig) {
        r.press(0, NONE);
        r.to(10.0, NONE);
        r.notch();
        r.notch();
        r.to(12.0, NONE);
        r.release();
    }

    // C6: a lone brickwall cut's dot. Its plain vertical drag (gainless: Q × 10 per decade of
    // travel on any other cut), its Ctrl drag (Kind::CtrlQ), a Ctrl change mid-drag, and the
    // wheel during a held drag write no Q and never begin it: no host call on Q, Q bit for bit
    // as before. The gesture still runs (Freq begun). The same events on the cut at 96 dB/oct
    // move its Q.
    #[test]
    fn a_lone_brickwall_cut_drag_writes_no_q() {
        let cases: [Case; 4] = [
            ("plain drag", plain),
            ("Ctrl drag", ctrl),
            ("Ctrl mid-drag", ctrl_mid_drag),
            ("wheel during a held drag", wheel_held),
        ];
        for shape in [Shape::LowCut, Shape::HighCut] {
            for (case, events) in cases {
                let mut wall = Rig::new(&[cut(shape, Slope::Brickwall, 1000.0)], 1);
                events(&mut wall);
                assert_eq!(wall.q(0).to_bits(), 1f64.to_bits(), "{shape:?} {case}");
                assert_eq!(
                    wall.q_calls(0),
                    0,
                    "{shape:?} {case}: {:?}",
                    wall.mock.calls()
                );
                assert!(wall.freq_begun(0), "{shape:?} {case}: the gesture ran");
                let mut steep = Rig::new(&[cut(shape, Slope::DbPerOct(96.0), 1000.0)], 1);
                events(&mut steep);
                assert_ne!(steep.q(0), 1.0, "{shape:?} {case}: control");
                assert!(steep.q_calls(0) > 0, "{shape:?} {case}: control");
            }
        }
    }

    // C6, not wider: a lone 0 or 6 dB/oct cut and a lone Even Tilt, whose Q the panel also dims,
    // keep their drag Q (a Ctrl drag moves it); only the brickwall is fixed.
    #[test]
    fn only_the_brickwall_fixes_the_drag_q() {
        let tilt = BandParams::default_for(Shape::FlatTilt);
        for band in [
            cut(Shape::LowCut, Slope::DbPerOct(0.0), 1000.0),
            cut(Shape::HighCut, Slope::DbPerOct(6.0), 1000.0),
            tilt,
        ] {
            let mut r = Rig::new(&[band], 1);
            ctrl(&mut r);
            assert_ne!(r.q(0), 1.0, "{band:?}");
            assert!(r.q_calls(0) > 0, "{band:?}");
        }
    }

    // C6, several bands selected (the panel's rule: with several bands the Q turns as usual):
    // two brickwall cuts selected, the plain drag, the Ctrl drag and the wheel during a held
    // drag on one's dot move both Qs, each exactly as the same events move two 96 dB/oct cuts'.
    #[test]
    fn several_bands_selected_move_a_brickwall_q_as_usual() {
        let cases: [Case; 3] = [
            ("plain drag", plain),
            ("Ctrl drag", ctrl),
            ("wheel during a held drag", wheel_held),
        ];
        for (case, events) in cases {
            let pair = |slope| {
                [
                    cut(Shape::LowCut, slope, 1000.0),
                    cut(Shape::HighCut, slope, 8000.0),
                ]
            };
            let mut wall = Rig::new(&pair(Slope::Brickwall), 2);
            events(&mut wall);
            let mut steep = Rig::new(&pair(Slope::DbPerOct(96.0)), 2);
            events(&mut steep);
            for i in 0..2 {
                assert_ne!(wall.q(i), 1.0, "{case}: band {i}");
                assert_eq!(
                    wall.q(i).to_bits(),
                    steep.q(i).to_bits(),
                    "{case}: band {i}"
                );
                assert!(wall.q_calls(i) > 0, "{case}: band {i}");
            }
        }
    }
}
