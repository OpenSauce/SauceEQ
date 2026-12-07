//! Wheel on a band (exact steps, acceleration, Alt, the direction during a drag): it acts on
//! the band under the pointer (dot, then band curve). If that band is selected, the plain wheel
//! scales the Q of every selected band and Ctrl moves every selected gain by the
//! multi-drag's law; otherwise only that band changes and the
//! selection stays. Each event is one host gesture. A plain notch steps the Q host value by
//! 0.004 × [`accel`] of its interval to the previous plain notch, so a fast
//! spin moves Q further per notch; a touchpad's fractions of a notch take the speed of the last
//! whole notch of scrolling they end ([`LastNotches`]), so the same distance in the same time moves
//! Q as far as whole notches do. During a dot drag the wheel scales the dragged bands' Q inside
//! the drag's gesture, up raising it ([`on_drag`]). On a Low / High
//! Cut's dot the plain wheel steps its slope along the list instead and Shift by the fine slope
//! step, a touchpad's fractions carried until they make a step, and on a cut's curve it does
//! nothing ([`cut_dot`]); a cut selected with other bands takes
//! nothing, and on its dot their Q steps the other way.

use sauceeq_dsp::band::{BandId, BandParams, Shape};

use super::constants as k;
use super::drag::{self, Drag};
use super::gain_q;
use super::{Action, Modifiers, hit};
use crate::backend::{BandParam, ParamId};
use crate::graph::geometry::Point;
use crate::graph::layout::Layout;
use crate::model::EqState;
use crate::param_display::edit;

/// The wheel's memory on the display: for each accelerating kind that stepped a Q (plain and
/// Shift alone; each kind is the other's "previous notch" never) its last turns ([`Clock`]),
/// and the remainder of a cut dot's slope wheel ([`edit::SlopeCarry`], keyed by the band under
/// the pointer; any other turn on the display drops it).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LastNotches {
    plain: Clock,
    shift: Clock,
    slope: edit::SlopeCarry<BandId>,
}

/// One kind's last turns that stepped a Q, newest last: (display time, |notches|), a ring of
/// [`k::WHEEL_RATE_TURNS`]; empty before the first and after the display's clock restarts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Clock {
    turns: [(u64, f64); k::WHEEL_RATE_TURNS],
    /// How many of `turns` are kept.
    len: usize,
    /// The slot the next turn goes in.
    next: usize,
    /// The distance of the current scrolling so far, held at one notch: it starts again at a
    /// turn 500 ms or more after the previous one (and at the first).
    scrolled: f64,
}

/// How near one notch a sum of fractions counts as one ([`Clock`]): ten 0.1 notches are a notch
/// (their f64 sum is 1 − 1e-16), far below any real fragment.
const RATE_SNAP: f64 = 1e-9;

impl Clock {
    /// The multiplier of a turn of `notches` at `t_ms`, which then becomes the newest turn. The
    /// first notch of distance of a scrolling (from its first turn, or the first turn 500 ms or
    /// more after the previous one) takes 1, as the first notch of a burst; the rest takes the
    /// speed of the scrolling ([`Clock::speed_of`]), and a turn across that first notch the two in
    /// proportion. So a whole notch takes [`accel`] of its interval to the previous turn, bit for
    /// bit, and a stream of fractions covering the same notches at the same speed the same total.
    /// A time before the newest turn's (a display whose clock restarted) forgets them all.
    fn turn(&mut self, notches: f64, t_ms: u64) -> f64 {
        let n = notches.abs();
        let newest = (self.len > 0).then(|| {
            let slot = (self.next + k::WHEEL_RATE_TURNS - 1) % k::WHEEL_RATE_TURNS;
            self.turns[slot].0
        });
        let gap = newest.and_then(|t| t_ms.checked_sub(t));
        if newest.is_some() && gap.is_none() {
            self.len = 0;
        }
        if gap.is_none_or(|g| g as f64 >= k::WHEEL_ACCEL_WINDOW_MS) {
            self.scrolled = 0.0;
        }
        let first = if self.scrolled >= 1.0 - RATE_SNAP {
            0.0
        } else {
            (1.0 - self.scrolled).min(n)
        };
        let m = if first == 0.0 {
            self.speed_of(n, t_ms)
        } else if first >= n {
            1.0
        } else {
            (first + (n - first) * self.speed_of(n, t_ms)) / n
        };
        self.scrolled = (self.scrolled + n).min(1.0);
        self.turns[self.next] = (t_ms, n);
        self.next = (self.next + 1) % k::WHEEL_RATE_TURNS;
        self.len = (self.len + 1).min(k::WHEEL_RATE_TURNS);
        m
    }

    /// The speed ([`speed`]) of a turn of `n` notches at `t_ms` over the last whole notch of
    /// distance: back from this turn to the newest earlier turn with at least one notch after it
    /// (this turn's included), its time to this one; the distance counts this turn as at most one
    /// notch, so a whole notch reads exactly its interval to the previous turn. When the kept
    /// turns hold less than a notch (fractions finer than 1 / [`k::WHEEL_RATE_TURNS`], or a
    /// scrolling that has only just passed its first notch): the speed over all of them. 1 when
    /// the window reaches back 500 ms or more before it holds a notch, and with no earlier turn.
    fn speed_of(&self, n: f64, t_ms: u64) -> f64 {
        // `reach`: the distance from this turn back; `dist`: the same with this turn at most one.
        let (mut reach, mut dist) = (n, n.min(1.0));
        let mut oldest = None;
        for i in 0..self.len {
            let slot = (self.next + k::WHEEL_RATE_TURNS - 1 - i) % k::WHEEL_RATE_TURNS;
            let (t, size) = self.turns[slot];
            let dt = t_ms.saturating_sub(t);
            if reach >= 1.0 - RATE_SNAP {
                return speed(dist, dt);
            }
            if dt as f64 >= k::WHEEL_ACCEL_WINDOW_MS {
                return 1.0;
            }
            oldest = Some((dist, dt));
            reach += size;
            dist += size;
        }
        oldest.map_or(1.0, |(dist, dt)| speed(dist, dt))
    }
}

/// One wheel event as the machine hands it on: `notches` (positive = up), the modifiers, the
/// display's time of the event and the times of the last plain and Shift Q notches, which a
/// notch of that kind that steps a Q reads and replaces ([`accel`]).
#[derive(Debug)]
pub struct Turn<'a> {
    /// Notches, positive = up; a touchpad's are fractional.
    pub notches: f64,
    /// The modifiers held.
    pub mods: Modifiers,
    /// The event's `t_ms` ([`InputEvent::Scroll`](super::InputEvent::Scroll)).
    t_ms: u64,
    /// The machine's times of the last plain and Shift Q notches.
    last: &'a mut LastNotches,
}

impl<'a> Turn<'a> {
    /// The turn of `notches` with `mods` at `t_ms`; `last` is the machine's times of the last
    /// plain and Shift Q notches.
    pub fn new(notches: f64, mods: Modifiers, t_ms: u64, last: &'a mut LastNotches) -> Self {
        Turn {
            notches,
            mods,
            t_ms,
            last,
        }
    }

    /// This notch's clock if it accelerates: no modifier or Shift alone.
    fn clock(&mut self) -> Option<&mut Clock> {
        let shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        match self.mods {
            m if m == Modifiers::default() => Some(&mut self.last.plain),
            m if m == shift => Some(&mut self.last.shift),
            _ => None,
        }
    }

    /// This turn's multiplier, `notches` of it, from the speed of its kind's scrolling
    /// ([`Clock::turn`]; for a whole notch [`accel`] of its interval to the last notch of its
    /// kind), whose newest turn it becomes; 1, and no turn of a kind, with another modifier. A
    /// time before the last one's (a display whose clock started again) counts as no previous
    /// notch.
    fn multiplier(&mut self, notches: f64) -> f64 {
        let t_ms = self.t_ms;
        let Some(clock) = self.clock() else {
            return 1.0;
        };
        clock.turn(notches, t_ms)
    }
}

/// The multiplier of a plain or Shift notch's Q step: `dt_ms` is
/// the interval in whole milliseconds since the previous notch of its kind, `None` for the first.
/// 1 at 500 ms and longer and for the first notch; 500 / Δt below; held at 500 / 10 below 10 ms.
/// Each notch uses only its own interval (no build-up).
// VERIFIED for 33 ms ≤ Δt
// (30 of 30 pair totals are
// 0.004 + 0.004 · 500 / Δt at a whole-ms Δt from 33 to 416 ms; 500 ms and 1000 ms pairs total
// 0.008, 12 of 12; 5-notch bursts on it at 500 / 250 / 150 / 100 / 50 ms, 18 of 28: no build-up,
// supported, not proven). VERIFIED below 33 ms (`-sub10`):
// Δt 17 → 0.1176471, 16 → 0.125, 10 → 0.2.
// INFERRED: held at 10 ms below 10 ms (the results' inference); whether
// the host truncates or rounds Δt (the display truncates); "previous notch" meaning the last notch
// of its kind that stepped a Q on the display, on whatever band, over a band or during a drag
// (every measured burst was on one band, "on the same target"); the same multiplier
// during a held drag (only notches 1.0 s apart measured); a touchpad's fractional
// `notches` scaling the step; Ctrl and Alt notches neither accelerated nor counted, a Shift and a
// plain notch not each other's previous notch, and a notch that stepped no Q (off every band) not
// counted.
// VERIFIED: Shift notches accelerate
// by this law on their own clock, 0.0004 · max(1, 500 / Δt). INFERRED: the same 10 ms floor; the
// 5 × 80 ms Shift burst (measured 0.0105853) depends on event delivery and is not built to.
#[must_use]
pub fn accel(dt_ms: Option<u64>) -> f64 {
    dt_ms.map_or(1.0, |dt| speed(1.0, dt))
}

/// The multiplier of scrolling `notches` in `dt_ms`: 500 / the time per notch, that time held at
/// 10 ms and more, and 1 at 500 ms a notch and slower. For one notch [`accel`]'s law, bit for bit;
/// for a touchpad's fractions the same speed by distance over time (#31, SauceEQ's own).
fn speed(notches: f64, dt_ms: u64) -> f64 {
    let per_notch = (dt_ms as f64 / notches).max(k::WHEEL_ACCEL_MIN_DT_MS as f64);
    (k::WHEEL_ACCEL_WINDOW_MS / per_notch).max(1.0)
}

/// `turn` at `pos`: Q × 1600^(−0.004 · notches · [`accel`]) (up lowers Q; Shift a tenth of it,
/// accelerated on its own clock), for every selected band when the band under the pointer is
/// selected ([`q_bands`]: a cut among other bands takes nothing); Ctrl (also with Alt): the gain
/// up 0.024 dB per notch (Shift a tenth, INFERRED) of that band, or of every selected band by
/// the dot drag's gain law ([`drag::group_gain`]). Nothing off a band, nothing for Ctrl on a gainless
/// band (INFERRED), and nothing at all for Alt without Ctrl. On a Low / High Cut's
/// dot: its slope ([`cut_dot`]; Shift the fine step), or with other bands selected their Q the
/// other way; on a cut's
/// curve: nothing.
///
/// `couple`: Proportional Q (the caller's `EqState::gain_q`). Each Bell band then moves its
/// other value by the law from its values before the notch ([`gain_q`]: a Q notch its gain, a
/// Ctrl notch its Q), and the notch's gesture names both of its parameters.
// Per notch from the values before it: measured for isolated notches; a fast burst referenced
// from its first notch (the burst trace) is not built — SauceEQ's own rule for now.
#[must_use]
pub fn on_scroll(
    eq: &EqState,
    layout: &Layout,
    pos: Point,
    mut turn: Turn<'_>,
    couple: bool,
) -> Vec<Action> {
    let (notches, mods) = (turn.notches, turn.mods);
    // Only a turn on the same cut's dot keeps the slope remainder ([`cut_dot`]).
    let carry = std::mem::take(&mut turn.last.slope);
    // VERIFIED: Alt+wheel on a static band changes
    // neither Q nor gain (it writes the band's Dynamic Range: version 1.1, not built), so no
    // action, no hover refresh, and it is no previous notch. INFERRED: Alt+Shift the same.
    if mods.alt && !mods.ctrl {
        return Vec::new();
    }
    let dot = hit::dot_at(eq, layout, pos);
    let Some(band) = dot.or_else(|| hit::band_curve_at(eq, layout, pos)) else {
        return Vec::new();
    };
    // VERIFIED:
    // on a selected band the wheel acts on every selected band, in one gesture. On an unselected
    // band only it changes and the selection stays: VERIFIED with one other band selected,
    // UNVERIFIED with a multi-selection (Ctrl too).
    let bands: Vec<BandId> = if eq.selection.contains(band) {
        let selected = eq.selection.bands().iter().copied();
        selected.filter(|&b| eq.is_used(b)).collect()
    } else {
        vec![band]
    };
    // VERIFIED: Alt+Ctrl+wheel moves the gain ± 0.024 dB per notch, as Ctrl.
    if mods.ctrl {
        return ctrl_gain(eq, band, &bands, (mods.shift, couple), notches);
    }
    if is_cut(eq, band) {
        if dot.is_none() {
            // VERIFIED: on a cut's curve, off its dot,
            // three notches change nothing (no port, no state); no previous notch either.
            // INFERRED: the same with other bands selected (unmeasured).
            return Vec::new();
        }
        if bands.iter().all(|&b| is_cut(eq, b)) {
            turn.last.slope = carry;
            return cut_dot(eq, band, &bands, &mut turn);
        }
    }
    // VERIFIED (both repeats exact): with a Low Cut
    // among the selected bands, on the cut's dot the others' Q steps the other way (up raises it:
    // Bell Q 0.970920 → 1.000000, host +0.004), on another band's dot as alone (up lowers it).
    let notches = if is_cut(eq, band) { -notches } else { notches };
    let factor = q_factor(&mut turn, notches);
    let sets: Vec<(BandId, BandParams)> = q_bands(eq, &bands)
        .map(|b| {
            let p = eq.snapshot.band(b).params;
            let mut v = BandParams {
                q: p.q * factor,
                ..p
            };
            if coupled(couple, &p) {
                v.gain_db = gain_q::gain_after_q(p.gain_db, p.q, v.q);
            }
            (b, v)
        })
        .collect();
    gesture(BandParam::Q, &sets, couple)
}

/// Whether Proportional Q (`couple`) couples a band at `p`: Bells only.
fn coupled(couple: bool, p: &BandParams) -> bool {
    couple && p.shape == Shape::Bell
}

/// The bands of `bands` (the band under the pointer, or the selection it is in) whose Q a plain
/// notch steps: all of them, but no Low / High Cut when other bands are among them.
// VERIFIED (both repeats exact): in a selection of a
// Bell and a Low Cut the cut takes nothing from the wheel — not its slope, not its Q (1.000000,
// slope index 2) — whichever dot the notch is on, and none of its parameters is begun.
// INFERRED (the orchestrator's rulings; only Low Cut + Bell measured): a High
// Cut as the Low Cut; every cut of a selection with other bands likewise; a selection of cuts
// only keeps the cut's slope step on its dot ([`cut_dot`]) and every Q's step elsewhere.
fn q_bands<'a>(eq: &'a EqState, bands: &'a [BandId]) -> impl Iterator<Item = BandId> + 'a {
    let mixed = bands.iter().any(|&b| !is_cut(eq, b));
    (bands.iter().copied()).filter(move |&b| !(mixed && is_cut(eq, b)))
}

/// A Ctrl notch on `band`, `bands` the bands it acts on (that band, or the selection it is in):
/// every gain band's gain by the dot drag's gain law ([`drag::group_gain`]) with D = ± 0.024 dB per notch
/// (Shift a tenth) from `band`'s dot, in one host gesture on every gain band's gain; gainless
/// bands take nothing and are not begun. Nothing on a gainless `band`. With Proportional Q
/// (`couple`) each Bell's Q follows its new gain by the law, and its Q is begun too.
// VERIFIED (both repeats exact): Ctrl+wheel on a
// selected dot acts on the whole selection by the gain law, D = ±0.024 dB per notch: on B1's
// 0 dB dot both +0.024 (additive); on B2's +6.024 dot B2 +0.024, B1 × (1 + 0.024 / 6.024002);
// a lone band +0.024. One host gesture and one undo state per notch.
// INFERRED: Ctrl+Shift on a selection, the same law at the fine step
// (unmeasured); on a selected band's curve as on its dot (the plain wheel's target);
// Ctrl on a gainless dot does nothing, also in a selection, and a selected gainless band takes
// nothing from a Ctrl notch (only gain dots were measured).
fn ctrl_gain(
    eq: &EqState,
    band: BandId,
    bands: &[BandId],
    (fine, couple): (bool, bool),
    notches: f64,
) -> Vec<Action> {
    if !eq.snapshot.band(band).params.shape.has_gain() {
        return Vec::new();
    }
    let step = k::WHEEL_GAIN_DB_PER_NOTCH * if fine { k::FINE } else { 1.0 };
    let group: Vec<(BandId, BandParams)> = (bands.iter())
        .map(|&b| (b, eq.snapshot.band(b).params))
        .collect();
    let rule = drag::group_gain(&group, band, step * notches);
    let sets: Vec<(BandId, BandParams)> = (group.into_iter())
        .filter(|(_, p)| p.shape.has_gain())
        .map(|(b, p)| {
            let gain_db = rule.map_or(p.gain_db, |r| r.gain(b, p.gain_db));
            let mut v = BandParams { gain_db, ..p };
            if coupled(couple, &p) {
                v.q = gain_q::q_after_gain(p.gain_db, p.q, v.gain_db);
            }
            (b, v)
        })
        .collect();
    gesture(BandParam::Gain, &sets, couple)
}

/// Whether `band` is a Low Cut or a High Cut.
fn is_cut(eq: &EqState, band: BandId) -> bool {
    let shape = eq.snapshot.band(band).params.shape;
    matches!(shape, Shape::LowCut | Shape::HighCut)
}

/// `turn` on a Low / High Cut's dot (`band`'s), `bands` the bands it acts on, all cuts (that cut,
/// or a selection of cuts only that it is in; with another band selected see [`q_bands`]): every
/// cut steps its slope one entry per whole step its notches make with the remainder carried on
/// that dot (`edit::SlopeCarry`: eight 0.125 notches step once, at the eighth) along its list
/// (`param_display::edit::stepped_slope`), up steeper, stopping at Brickwall and at
/// [`k::CUT_DOT_WHEEL_MIN_SLOPE_DB`]; with Shift one fine step per whole notch instead
/// (`param_display::edit::fine_slope`: ± 0.05 host index, 12 → 12.3 dB/oct), stopping at the
/// same two ends; plain and Shift carry their remainders apart. One host gesture on the slopes
/// that change; nothing, and no previous notch, if none does (also a fraction that makes no
/// step).
// VERIFIED for the Low Cut (
// a selected Low Cut 100 Hz 12 dB/oct, notches ≥ 1.2 s apart): up 18, 24, 30, 36, 48,
// 72, 96, Brickwall, then no change (no wrap); down 6, then no change; Q, frequency and gain
// unchanged. Shift: the reference's measured step is ±0.004 normalised slope per notch;
// SauceEQ's own (#21) is ± `SLOPE_FINE_STEP` (0.05) host index, 1/20 of a list step.
// INFERRED: a High Cut as the Low Cut; the slope step not accelerated
// (only notches ≥ 1.2 s apart measured) and no previous notch of the Q clock; with several cuts
// selected (and nothing else) every one steps its slope, in one gesture (kept so
// it); during a held drag of a cut's dot the wheel keeps the Q rule ([`on_drag`]); Ctrl on a cut
// does nothing (gainless, [`ctrl_gain`]).
fn cut_dot(eq: &EqState, band: BandId, bands: &[BandId], turn: &mut Turn<'_>) -> Vec<Action> {
    let fine = turn.mods.shift;
    let steps = turn.last.slope.steps(band, turn.notches as f32, fine);
    if steps == 0.0 {
        return Vec::new();
    }
    let min = Some(k::CUT_DOT_WHEEL_MIN_SLOPE_DB);
    let mut sets: Vec<(BandId, BandParams)> = Vec::new();
    for &b in bands {
        let p = eq.snapshot.band(b).params;
        if let Some(slope) = edit::stepped_slope(&p, steps, fine, min) {
            sets.push((b, BandParams { slope, ..p }));
        }
    }
    if sets.is_empty() {
        return Vec::new();
    }
    let ids: Vec<ParamId> = (sets.iter())
        .map(|&(b, _)| ParamId::Band(b, BandParam::Slope))
        .collect();
    let mut actions = vec![Action::BeginGesture(ids.clone())];
    actions.extend(sets.iter().map(|&(b, p)| Action::SetBand(b, p)));
    actions.push(Action::EndGesture(ids));
    actions
}

/// The Q factor of `turn` taken as `notches` (positive = lowers Q): Shift (1600^−0.0004)^(notches ·
/// m), otherwise 1600^(−0.004 · notches · m); m = the speed of its kind's scrolling for
/// a plain or a Shift-alone turn ([`accel`] for whole notches), which becomes the last turn of
/// its kind ([`Turn::multiplier`]), and 1 with another modifier. A turn of no notch is no notch: factor 1,
/// the last notches kept.
fn q_factor(turn: &mut Turn<'_>, notches: f64) -> f64 {
    if notches == 0.0 {
        return 1.0;
    }
    let m = turn.multiplier(notches);
    if turn.mods.shift {
        return k::WHEEL_Q_PER_NOTCH_FINE.powf(notches * m);
    }
    k::Q_HOST_SPAN.powf(-k::WHEEL_Q_STEP * notches * m)
}

/// `turn` while the dot drag `d` is held: the Q of every dragged
/// band × the wheel's factor with the direction reversed (up raises Q: [`q_factor`] of
/// −notches), each from its own Q, whatever the pointer's position; kept in the drag's own
/// values, so it survives the following moves and multiplies with what the drag does to Q
/// ([`drag::on_wheel`]). Inside the drag's one host gesture: a band's Q the gesture has not begun
/// (not in `begun`, every parameter it began) is added to it at the first notch
/// ([`Action::ExtendGesture`], then listed in `begun`, which the drag's `EndGesture` ends). A
/// turn of no notch, and a turn while a lone brickwall cut is dragged (it has no Q,
/// [`drag::q_fixed`]), do nothing. Ctrl held for the drag (its vertical Q law) does not change
/// the wheel's meaning during it, as Alt held for the drag's constraint does not: a Ctrl notch
/// scales Q as a plain one, ×1.029951 per notch up, and is not accelerated (a notch with a
/// modifier, [`accel`]; issue #34).
// VERIFIED: during a held dot drag each isolated
// wheel-up notch raises the Q host value by 0.004 (×1.029951) and each wheel-down notch lowers
// it: three up 1.0 s apart Q 1.029951 / 1.060799 / 1.092571, three down back to 1.000000; the
// frequency unchanged and the drag goes on from the same press anchor.
// INFERRED: Shift keeps its × 1600^−0.0004 magnitude with the same reversed direction, and
// the plain and Shift notches accelerate as over a band ([`accel`]; notches closer than 1.0 s
// during a drag unmeasured); Alt held for the drag's own constraint lets the notch through, as a notch with a
// modifier (not accelerated, not the previous notch), and so does Ctrl (SauceEQ's own rule,
// issue #34: the alternative, Ctrl+wheel's gain at rest, would fight the Ctrl drag's own
// vertical law). What would measure them: harness notches with Shift, with Alt, with Ctrl, and
// 50–400 ms apart during a held drag.
pub fn on_drag(
    d: &mut Drag,
    begun: &mut Vec<ParamId>,
    layout: &Layout,
    mut turn: Turn<'_>,
) -> Vec<Action> {
    // Another target than a cut's dot: the slope remainder goes.
    turn.last.slope.clear();
    // Ctrl + wheel during a drag scales Q as the plain wheel does (SauceEQ's own rule, issue
    // #34; the manual describes only the plain wheel's Q).
    if turn.notches == 0.0 || drag::q_fixed(d) {
        return Vec::new();
    }
    let new: Vec<ParamId> = (d.start.iter())
        .map(|&(band, _)| ParamId::Band(band, BandParam::Q))
        .filter(|p| !begun.contains(p))
        .collect();
    let mut actions = Vec::new();
    if !new.is_empty() {
        begun.extend(&new);
        actions.push(Action::ExtendGesture(new));
    }
    let notches = turn.notches;
    actions.extend(drag::on_wheel(d, layout, q_factor(&mut turn, -notches)));
    actions
}

/// One host gesture setting `param` of each band in `sets` to its value (clamped): `param` of
/// every band begun, the sets, then every one ended. A band Proportional Q (`couple`) couples is
/// begun on its gain and its Q, whether or not its coupled value changes (a burst's notches
/// keep the same set).
fn gesture(param: BandParam, sets: &[(BandId, BandParams)], couple: bool) -> Vec<Action> {
    let mut ids: Vec<ParamId> = Vec::with_capacity(sets.len() * 2);
    for (b, v) in sets {
        if coupled(couple, v) {
            ids.push(ParamId::Band(*b, BandParam::Gain));
            ids.push(ParamId::Band(*b, BandParam::Q));
        } else {
            ids.push(ParamId::Band(*b, param));
        }
    }
    let mut actions = vec![Action::BeginGesture(ids.clone())];
    actions.extend(sets.iter().map(|&(b, v)| Action::SetBand(b, v.clamp())));
    actions.push(Action::EndGesture(ids));
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- acceleration; Alt -------------------------

    // M = max(1, 500 / Δt), Δt in whole ms, none for a first notch;
    // below 33 ms the law goes on (`-sub10`), held at 500 / 10
    // below 10 ms (the results file's inference).
    #[test]
    fn accel_law() {
        let cases = [
            (None, 1.0),
            (Some(1000), 1.0),
            (Some(500), 1.0),
            (Some(401), 500.0 / 401.0),
            (Some(100), 5.0),
            (Some(50), 10.0),
            (Some(33), 500.0 / 33.0),
            (Some(20), 25.0),
            (Some(10), 50.0),
            (Some(0), 50.0),
        ];
        for (dt, want) in cases {
            assert!((accel(dt) - want).abs() < 1e-12, "{dt:?}: {}", accel(dt));
        }
    }

    // The second plain notch's step on the Q host value, as the probe
    // prints it (7 decimals): Δt 499 / 100 / 50 / 33 ms and 17 / 16
    // / 10 ms (`-sub10`: 0.1176471, 0.125, 0.2); 5 ms the 10 ms ceiling
    // (INFERRED, the results file's).
    #[test]
    fn step_per_notch_below_33_ms() {
        let steps = [
            (499, 0.004_008_0),
            (100, 0.02),
            (50, 0.04),
            (33, 0.060_606_1),
            (17, 0.117_647_1),
            (16, 0.125),
            (10, 0.2),
            (5, 0.2),
        ];
        for (dt, want) in steps {
            let step = k::WHEEL_Q_STEP * accel(Some(dt));
            assert!((step - want).abs() <= 5e-8, "Δt {dt}: {step}");
        }
    }

    // ---- the wheel on a Low / High Cut's dot steps its slope --

    // ---- a multi-selection -------------------------
    // The measured traces run through `SauceApp::update` in `app::tests::undo::wheel_group`; here the
    // INFERRED rulings and the edges, each against a value the measured law gives.
}

// Touchpad and smooth-wheel scrolling (#31): the speed by scrolling speed, the slope remainder.
#[cfg(test)]
#[path = "smooth_wheel_tests.rs"]
mod smooth_wheel_tests;
