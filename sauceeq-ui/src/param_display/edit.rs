//! The box's values change: a
//! drag or a wheel notch on a value, as host gestures. Pure: from the box's events
//! ([`input::Event`](super::input::Event)) and the state, the actions
//! `graph::interaction::apply` carries out (the app passes them through its undo gate).
//!
//! - **Which bands** ([`bands`]): the box's band; if it is selected, every selected used band
//!   too, the box's band the anchor; if not, it alone, and the selection stays as it is.
//! - **Frequency, gain, Q** move through the group drag the panel knobs use
//!   (`panel::gesture`: frequency on the log axis by the anchor's ratio, gain by the knob's gain
//!   rule, Q by the anchor's ratio): the anchor's normalised value plus the drag's amounts,
//!   clamped at every step, becomes the pointer travel that gives it. This duplicates
//!   `panel::gesture::start` / `sets` (private there, `panel/**` another task's); merge them
//!   once both are free.
//! - The host gesture opens with the first step that changes something, not at the press; a
//!   step that changes nothing sends nothing. A drag is one gesture (one undo state), a wheel
//!   event one more.
//! - **Q** takes nothing where the panel's Q knob does ([`Dims::of`]`.q` on a lone band).
//! - **Slope**: the plain wheel steps each band one fixed slope per whole notch
//!   (`Slope::next_fixed`), up steeper, stopping at both ends; Shift + wheel steps it by the fine
//!   slope step in host-index space ([`fine_slope`]); shapes without a slope are left out. A
//!   drag on it does nothing yet. The stepping ([`step_slopes`]) is also the band panel's
//!   slope-text wheel (`panel::widget::slope_wheel`).

use sauceeq_dsp::band::{
    BandId, BandParams, SLOPE_FINE_STEP, SLOPE_INDEX_BRICKWALL, SLOPE_INDEX_DB, SLOPE_INDEX_MAX,
    Shape, Slope, SlopeStep, slope_from_index, slope_index,
};
use sauceeq_dsp::units::{freq, gain, q};

use super::layout::Field;
use crate::backend::{BandParam, ParamId};
use crate::graph::geometry::Point;
use crate::graph::interaction::Action;
use crate::graph::interaction::constants::CTRL_DRAG_Q_PER_PX;
use crate::graph::interaction::drag::{self, Axis, Drag, Kind};
use crate::graph::layout::Layout;
use crate::knob::KnobConstants;
use crate::knob::constants::{NORMALISED_MAX, NORMALISED_MIN};
use crate::model::EqState;
use crate::panel::Dims;
use crate::widgets::drag_value::{Delta, normalised_delta};

/// The rate table of the box's values: the knob's (`knob::constants`). With `DragLogic`'s rules
/// these are the box's laws: vertical only, up raises every value (Q too); 3 px threshold
/// (`widgets::constants`), the whole distance counted; 200 px of drag = the whole normalised
/// range, Shift × 0.1; 0.01 per wheel notch, Shift a tenth; 20 px of touchpad scroll = one
/// notch; the knob's double-click window.
// INFERRED → harness group H6: none of the box's drag or wheel numbers is measured;
// the knob's placeholders stand in until H6.
#[must_use]
pub fn rates() -> KnobConstants {
    KnobConstants::default()
}

/// An open value drag: its field, the group drag holding the bands and their values at its
/// start, the anchor's normalised value now, and whether its host gesture has begun.
#[derive(Clone, Debug, PartialEq)]
struct Open {
    field: Field,
    drag: Drag,
    value: f64,
    begun: bool,
}

/// The box's open value drag, if any (the app holds one).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edit(Option<Open>);

impl Edit {
    /// Whether a value drag is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.0.is_some()
    }

    /// The band whose box value is dragged (the drag's anchor), if a value drag is open.
    #[must_use]
    pub fn band(&self) -> Option<BandId> {
        self.0.as_ref().map(|o| o.drag.anchor)
    }
}

/// The bands a change on `band`'s box applies to: `band` first, then, if it is selected, the
/// other selected used bands.
// The manual: "applies to the band or the selection" (VERIFIED as text).
// INFERRED → harness group H6, from the dot's wheel rule: the
// selection only when the box's band is part of it; otherwise that band alone, the selection
// unchanged.
#[must_use]
pub fn bands(eq: &EqState, band: BandId) -> Vec<BandId> {
    let mut out = vec![band];
    if eq.selection.contains(band) {
        let others = eq.selection.bands().iter().copied();
        out.extend(others.filter(|&b| b != band && eq.is_used(b)));
    }
    out
}

/// `field` of `p`, normalised 0..=1 (`sauceeq_dsp::units`; the slope is never dragged, see
/// [`start`]).
fn normalised(field: Field, p: &BandParams) -> f64 {
    match field {
        Field::Freq => freq::hz_to_normalized(p.freq_hz),
        Field::Gain => gain::db_to_normalized(p.gain_db),
        Field::Q | Field::Slope => q::q_to_normalized(p.q),
    }
}

/// A drag of `band`'s `field` (the group drag a panel knob turn builds, `panel::gesture`):
/// none for the slope, a band not used, or Q where the panel's Q knob takes nothing. `couple`:
/// Proportional Q for it, the caller's decision (the box's drag and wheel pass
/// `EqState::gain_q`); only gain and Q couple.
// SauceEQ's own rule (no trace): the box's gain / Q drag and wheel couple as the knobs do.
fn start(eq: &EqState, band: BandId, field: Field, couple: bool) -> Option<Open> {
    if !eq.is_used(band) {
        return None;
    }
    let bands = bands(eq, band);
    let start: Vec<(BandId, BandParams)> = (bands.iter())
        .map(|&b| (b, eq.snapshot.band(b).params))
        .collect();
    // INFERRED: Q takes nothing where the panel's Q is
    // dimmed and locked (a lone band at 0 / 6 dB/oct, Brickwall, Even Tilt; `panel::gesture::
    // q_locked`); with several bands it moves as the knob does. → harness groups H4 / H6.
    if field == Field::Q && start.len() == 1 && Dims::of(&start[0].1).q {
        return None;
    }
    // INFERRED → harness group H6: several bands move by the panel knobs' group rule
    // (frequency by the anchor's ratio, gain by its ratio or its change from 0 dB, Q by its ratio).
    let (constraint, kind) = match field {
        Field::Freq => (Axis::Freq, Kind::Gain),
        Field::Gain => (Axis::Vertical, Kind::Gain),
        Field::Q => (Axis::Vertical, Kind::CtrlQ),
        // Fractional slopes are not built: a drag on the slope does nothing yet.
        Field::Slope => return None,
    };
    let value = normalised(field, &start[0].1);
    let origin = Point::new(0.0, 0.0);
    let couple = couple && field != Field::Freq;
    let drag = Drag {
        anchor: band,
        origin,
        coupling: drag::coupling(couple, &start),
        start,
        constraint: Some(constraint),
        kind,
        fine: false,
        last: origin,
    };
    let begun = false;
    Some(Open {
        field,
        drag,
        value,
        begun,
    })
}

/// The pointer travel from `d`'s origin that gives its anchor `field` at normalised `v`
/// (`panel::gesture::sets`).
fn travel(d: &Drag, layout: &Layout, field: Field, v: f64) -> Point {
    let a = d.start[0].1;
    let (dx, dy) = match field {
        // A dot drag's horizontal scale: the anchor lands on `v`, the other bands by its ratio.
        Field::Freq => {
            let decades = (freq::normalized_to_hz(v) / a.freq_hz).log10();
            (decades * layout.pointer_px_per_decade(), 0.0)
        }
        Field::Gain => {
            let to = layout.y_of_db(gain::normalized_to_db(v));
            (0.0, to - layout.y_of_db(a.gain_db))
        }
        // A Ctrl drag multiplies Q by CTRL_DRAG_Q_PER_PX per px up.
        Field::Q | Field::Slope => (
            0.0,
            -(q::normalized_to_q(v) / a.q).ln() / CTRL_DRAG_Q_PER_PX.ln(),
        ),
    };
    Point::new(d.origin.x + dx, d.origin.y + dy)
}

/// Whether `to` changes any parameter of `band` that `ids` (the gesture's) names from `now`.
fn changes(ids: &[ParamId], band: BandId, now: &BandParams, to: &BandParams) -> bool {
    ids.iter().any(|&id| match id {
        ParamId::Band(b, BandParam::Freq) if b == band => now.freq_hz != to.freq_hz,
        ParamId::Band(b, BandParam::Gain) if b == band => now.gain_db != to.gain_db,
        ParamId::Band(b, BandParam::Q) if b == band => now.q != to.q,
        _ => false,
    })
}

/// One step of `o` by `delta` (normalised): the anchor's value moved and clamped, every band's
/// new values; the gesture's begin before its first change. Nothing if nothing changes.
fn step(o: &mut Open, eq: &EqState, layout: &Layout, delta: f64) -> Vec<Action> {
    // INFERRED → harness group H6, the knob's law: clamped to the
    // range at every step, with no memory of overshoot (back from past an end, it moves at once).
    o.value = (o.value + delta).clamp(NORMALISED_MIN, NORMALISED_MAX);
    let pos = travel(&o.drag, layout, o.field, o.value);
    let ids = drag::params(&o.drag);
    let sets: Vec<Action> = drag::values(&o.drag, layout, pos)
        .into_iter()
        .filter(|&(b, to)| eq.is_used(b) && changes(&ids, b, &eq.snapshot.band(b).params, &to))
        .map(|(b, to)| Action::SetBand(b, to))
        .collect();
    if sets.is_empty() {
        return sets;
    }
    let mut actions = Vec::with_capacity(sets.len() + 1);
    if !o.begun {
        o.begun = true;
        actions.push(Action::BeginGesture(ids));
    }
    actions.extend(sets);
    actions
}

/// The end of `o`: its gesture's end, if it began.
fn end(o: Open) -> Vec<Action> {
    let ids = o.begun.then(|| drag::params(&o.drag));
    ids.map(Action::EndGesture).into_iter().collect()
}

/// A drag step on `band`'s `field` value by `delta` (normalised; the box's `Event::Drag`);
/// `start_new` opens a new drag (one still open is ended first: its end was lost). A step for
/// another value than the open one, or with none open (closed by Undo, Delete or a key), does
/// nothing; one for a band no longer used ends the drag.
pub fn drag(
    e: &mut Edit,
    eq: &EqState,
    layout: &Layout,
    (band, field): (BandId, Field),
    delta: f64,
    start_new: bool,
) -> Vec<Action> {
    let mut actions = Vec::new();
    if start_new {
        actions.extend(close(e));
        e.0 = start(eq, band, field, eq.gain_q);
    }
    let ours = |o: &Open| o.drag.anchor == band && o.field == field;
    if !e.0.as_ref().is_some_and(ours) {
        return actions;
    }
    if !eq.is_used(band) {
        actions.extend(close(e));
    } else if let Some(o) = e.0.as_mut() {
        actions.extend(step(o, eq, layout, delta));
    }
    actions
}

/// Ends the open drag, if any: its gesture's end if it began (the box's `Event::DragEnd`, Undo,
/// Delete, a key, another box event).
pub fn close(e: &mut Edit) -> Vec<Action> {
    e.0.take().map(end).unwrap_or_default()
}

/// `notches` (positive = up) on `band`'s `field` value, `fine` with Shift: one self-contained
/// host gesture on the bands it applies to ([`bands`]), nothing if nothing changes (an end of
/// the range, a locked Q). The app's undo gate groups notches up to
/// 525 ms apart on one value into one undo state.
// INFERRED: one host gesture per wheel event, as
// the dot's wheel (`wheel::on_scroll`). VERIFIED on the box's Q value
// by pointer traces: two notches 520 ms apart are one undo state, 530 ms two.
#[must_use]
pub fn wheel(
    eq: &EqState,
    layout: &Layout,
    (band, field): (BandId, Field),
    notches: f32,
    fine: bool,
) -> Vec<Action> {
    if field == Field::Slope {
        return slope_wheel(eq, band, notches, fine);
    }
    let Some(mut o) = start(eq, band, field, eq.gain_q) else {
        return Vec::new();
    };
    let delta = normalised_delta(Delta::Notches(notches), fine, &rates());
    let mut actions = step(&mut o, eq, layout, delta);
    actions.extend(end(o));
    actions
}

/// The slope value's plain wheel: [`step_slopes`] on the bands of [`bands`].
// INFERRED → harness group H6: the selection rule of [`bands`].
fn slope_wheel(eq: &EqState, band: BandId, notches: f32, fine: bool) -> Vec<Action> {
    if !eq.is_used(band) {
        return Vec::new();
    }
    step_slopes(eq, &bands(eq, band), notches, fine)
}

/// The wheel on a slope (the box's slope value, the band panel's slope text): each used
/// band of `bands` with a slope one fixed step per whole notch (`Slope::next_fixed`), up steeper,
/// stopping at both ends; with `fine` (Shift) [`fine_slope`]'s step per whole notch instead; one
/// gesture on the slopes that change, nothing if none does.
// VERIFIED on the panel's slope text (Low Cut 0 … 96 … Brickwall, up steeper, stops at both
// ends); "the same holds for the slope value in the EQ parameter
// display". SauceEQ's own (#31): a touchpad's fractions add up into whole notches before they
// reach here ([`SlopeCarry`], kept where each surface reads its wheel).
#[must_use]
pub fn step_slopes(eq: &EqState, bands: &[BandId], notches: f32, fine: bool) -> Vec<Action> {
    let sets: Vec<(BandId, BandParams)> = (bands.iter().copied())
        .filter(|&b| eq.is_used(b))
        .filter_map(|b| {
            let p = eq.snapshot.band(b).params;
            let slope = stepped_slope(&p, notches, fine, None)?;
            Some((b, BandParams { slope, ..p }))
        })
        .collect();
    if sets.is_empty() {
        return Vec::new();
    }
    let ids: Vec<ParamId> = (sets.iter())
        .map(|&(b, _)| ParamId::Band(b, BandParam::Slope))
        .collect();
    let mut actions = vec![Action::BeginGesture(ids.clone())];
    actions.extend(sets.into_iter().map(|(b, p)| Action::SetBand(b, p)));
    actions.push(Action::EndGesture(ids));
    actions
}

/// `p`'s slope after a wheel turn of `notches` on it ([`step_slopes`]; the display's
/// wheel on a cut's dot, `graph::interaction::wheel`): one fixed step per whole notch
/// (`Slope::next_fixed`), up steeper, stopping at the list's ends and, going shallower, before
/// an entry below `min_db` dB/oct; with `fine` (Shift) one [`fine_slope`] step per whole notch.
/// `None` when it does not change: for less than a whole notch, and for a shape without a slope
/// (Even Tilt: its slope text dimmed).
#[must_use]
pub fn stepped_slope(
    p: &BandParams,
    notches: f32,
    fine: bool,
    min_db: Option<f32>,
) -> Option<Slope> {
    let whole = notches.trunc();
    if !whole.is_finite() || whole == 0.0 || Dims::of(p).slope {
        return None;
    }
    let dir = if whole > 0.0 {
        SlopeStep::Steeper
    } else {
        SlopeStep::Shallower
    };
    let below_min =
        |s: Slope| matches!((s.db_per_oct(), min_db), (Some(db), Some(min)) if db < min);
    let slope = if fine {
        // Past the whole index range every further step stays at its end.
        let n = (whole.abs() as usize).min(FINE_NOTCHES_MAX);
        (0..n).fold(p.slope, |s, _| {
            let next = fine_slope(p.shape, s, dir);
            match (min_db, s.db_per_oct()) {
                // Going shallower the step stops at `min_db` from above it; below it, it stays.
                (Some(min), Some(now)) if dir == SlopeStep::Shallower && below_min(next) => {
                    if now > min { Slope::DbPerOct(min) } else { s }
                }
                _ => next,
            }
        })
    } else {
        // Past the list's length every further step stays at its end.
        let n = (whole.abs() as usize).min(p.shape.fixed_slopes().len());
        (0..n).fold(p.slope, |s, _| {
            let next = s.next_fixed(p.shape, dir);
            if dir == SlopeStep::Shallower && below_min(next) {
                s
            } else {
                next
            }
        })
    };
    (slope != p.slope).then_some(slope)
}

/// A slope wheel's carried fraction of a step (a touchpad's or a smooth wheel's fractional
/// notches): the target it belongs to (`K`: the band under the pointer, the box's or the panel's
/// band) and a remainder per kind, plain (list steps) and Shift (fine steps), each kept with its
/// sign until it makes a whole step. A turn on another target drops both, and so does
/// [`SlopeCarry::clear`] (a wheel elsewhere on the surface), as the range button drops its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlopeCarry<K> {
    key: Option<K>,
    plain: f32,
    fine: f32,
}

impl<K> Default for SlopeCarry<K> {
    fn default() -> Self {
        SlopeCarry {
            key: None,
            plain: 0.0,
            fine: 0.0,
        }
    }
}

impl<K: Copy + PartialEq> SlopeCarry<K> {
    /// The whole steps `notches` (positive = up; `fine` with Shift) on `key` make with the
    /// remainder carried so far, which keeps the rest with its sign: eight 0.125 notches make one
    /// step at the eighth, +0.5 then −0.5 none. A remainder within [`SLOPE_CARRY_SNAP`] of a whole
    /// number counts as that number (ten 0.1 notches are one step, not 0.9999999). A turn on
    /// another `key` starts from nothing; a non-finite turn drops the carry and steps nothing.
    pub fn steps(&mut self, key: K, notches: f32, fine: bool) -> f32 {
        if self.key != Some(key) || !notches.is_finite() {
            *self = SlopeCarry {
                key: Some(key),
                ..SlopeCarry::default()
            };
        }
        if !notches.is_finite() {
            return 0.0;
        }
        let r = if fine {
            &mut self.fine
        } else {
            &mut self.plain
        };
        *r += notches;
        let near = r.round();
        let whole = if (*r - near).abs() <= SLOPE_CARRY_SNAP {
            near
        } else {
            r.trunc()
        };
        *r -= whole;
        if r.abs() <= SLOPE_CARRY_SNAP {
            *r = 0.0;
        }
        whole
    }

    /// Drops the carry (a wheel on another target of the surface).
    pub fn clear(&mut self) {
        *self = SlopeCarry::default();
    }
}

/// How near a whole number a slope wheel's carried notches count as it ([`SlopeCarry::steps`]):
/// far above f32 sums' rounding (≈ 1e-7 per notch), far below any real fragment (a 1 px touchpad
/// scroll is 0.02 notch at 50 px a notch).
pub const SLOPE_CARRY_SNAP: f32 = 1e-4;

/// The most Shift notches one wheel event can step: the whole host index range in fine steps
/// (10 / 0.05 = 200); more stays at the end.
const FINE_NOTCHES_MAX: usize = 200;
const _: () = assert!(FINE_NOTCHES_MAX as f64 * SLOPE_FINE_STEP >= SLOPE_INDEX_MAX);

/// The grain a slope's host index is rounded to before a fine step: it drops the f32 slope's
/// rounding noise (≈ 3e-7 index at 96 dB/oct), so twenty steps from 6 land on 12 dB/oct exactly.
const FINE_INDEX_GRAIN: f64 = 1e-6;

/// One Shift notch on `slope` of a `shape` band: the host index ([`slope_index`], rounded to
/// [`FINE_INDEX_GRAIN`]) ± [`SLOPE_FINE_STEP`] (1/20 of a list step), steeper `Steeper`, mapped back
/// ([`slope_from_index`]) and clamped to the shape's range ([`Shape::clamp_slope`]: Brickwall
/// on a cut only, elsewhere 96). 6 → 6.3, 36 → 36.6, 72 → 73.2 dB/oct.
///
/// At the top of the map every index from 9 to 9.5 is 96 dB/oct and every one from 9.5 to 10
/// Brickwall, so a fine step from either one's own index would land on itself and never leave
/// it: there a notch crosses to the next slope the map has instead — 96 (or anything at index
/// ≥ 9) up is Brickwall (index 9.5), Brickwall down is 96 (index 9.45).
// SauceEQ's own rule (#21): the step from the issue; at the top, Brickwall from index 9.5 as the
// map says, reached in one notch because no position inside 96's or Brickwall's index span is
// kept between notches.
#[must_use]
pub fn fine_slope(shape: Shape, slope: Slope, dir: SlopeStep) -> Slope {
    let index = (slope_index(slope) / FINE_INDEX_GRAIN).round() * FINE_INDEX_GRAIN;
    let top = SLOPE_INDEX_DB.len() as f64 - 1.0;
    let next = match (slope, dir) {
        (Slope::Brickwall, SlopeStep::Shallower) => {
            slope_from_index(SLOPE_INDEX_BRICKWALL - SLOPE_FINE_STEP)
        }
        (_, SlopeStep::Steeper) if index >= top => slope_from_index(SLOPE_INDEX_BRICKWALL),
        (_, SlopeStep::Steeper) => slope_from_index(index + SLOPE_FINE_STEP),
        (_, SlopeStep::Shallower) => slope_from_index(index - SLOPE_FINE_STEP),
    };
    shape.clamp_slope(next)
}

// Shift + wheel on the slopes (#21), through the dot, the box, the panel and the app.
#[cfg(test)]
#[path = "fine_slope_tests.rs"]
mod fine_slope_tests;
