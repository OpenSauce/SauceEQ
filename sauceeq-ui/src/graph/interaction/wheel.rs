//! Wheel on a band (exact steps, acceleration, Alt, the direction during a drag): it acts on
//! the band under the pointer (dot, then band curve). If that band is selected, the plain wheel
//! scales the Q of every selected band and Ctrl moves every selected gain by the
//! multi-drag's law; otherwise only that band changes and the
//! selection stays. Each event is one host gesture. A plain notch steps the Q host value by
//! 0.004 × [`accel`] of its interval to the previous plain notch, so a fast
//! spin moves Q further per notch. During a dot drag the wheel scales the dragged bands' Q inside
//! the drag's gesture, up raising it ([`on_drag`]). On a Low / High
//! Cut's dot the plain wheel steps its slope along the list instead and Shift by the fine slope
//! step, and on a cut's curve it does nothing ([`cut_dot`]); a cut selected with other bands takes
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

/// The display times of the last notch of each accelerating kind that stepped a Q: plain
/// and Shift alone; `None` before the first. Each kind is the other's
/// "previous notch" never.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LastNotches {
    plain: Option<u64>,
    shift: Option<u64>,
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
    fn clock(&mut self) -> Option<&mut Option<u64>> {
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

    /// This notch's [`accel`] multiplier from the interval to the last notch of its kind, which
    /// it becomes; 1, and no notch of a kind, with another modifier. A time before the last one's
    /// (a display whose clock started again) counts as no previous notch.
    fn multiplier(&mut self) -> f64 {
        let t_ms = self.t_ms;
        let Some(last) = self.clock() else {
            return 1.0;
        };
        let dt = last.and_then(|last| t_ms.checked_sub(last));
        *last = Some(t_ms);
        accel(dt)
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
    dt_ms.map_or(1.0, |dt| {
        let dt = dt.max(k::WHEEL_ACCEL_MIN_DT_MS) as f64;
        (k::WHEEL_ACCEL_WINDOW_MS / dt).max(1.0)
    })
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
            return cut_dot(eq, &bands, &mut turn);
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

/// `turn` on a Low / High Cut's dot, `bands` the bands it acts on, all cuts (that cut, or a
/// selection of cuts only that it is in; with another band selected see [`q_bands`]): every cut
/// steps its slope one entry per whole notch along its list
/// (`param_display::edit::stepped_slope`), up steeper, stopping at Brickwall and at
/// [`k::CUT_DOT_WHEEL_MIN_SLOPE_DB`]; with Shift one fine step per whole notch instead
/// (`param_display::edit::fine_slope`: ± 0.05 host index, 12 → 12.3 dB/oct), stopping at the
/// same two ends. One host gesture on the slopes that change; nothing, and no previous notch, if
/// none does.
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
fn cut_dot(eq: &EqState, bands: &[BandId], turn: &mut Turn<'_>) -> Vec<Action> {
    let (notches, fine) = (turn.notches, turn.mods.shift);
    let min = Some(k::CUT_DOT_WHEEL_MIN_SLOPE_DB);
    let mut sets: Vec<(BandId, BandParams)> = Vec::new();
    for &b in bands {
        let p = eq.snapshot.band(b).params;
        // Less than a whole notch is no step (a touchpad's fraction), as on the slope text.
        if let Some(slope) = edit::stepped_slope(&p, notches as f32, fine, min) {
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
/// m), otherwise 1600^(−0.004 · notches · m); m = [`accel`] for
/// a plain or a Shift-alone notch, which becomes the last notch of its kind
/// ([`Turn::multiplier`]), and 1 with another modifier. A turn of no notch is no notch: factor 1,
/// the last notches kept.
fn q_factor(turn: &mut Turn<'_>, notches: f64) -> f64 {
    if notches == 0.0 {
        return 1.0;
    }
    let m = turn.multiplier();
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
/// ([`Action::ExtendGesture`], then listed in `begun`, which the drag's `EndGesture` ends). Ctrl,
/// a turn of no notch, and a turn while a lone brickwall cut is dragged (it has no Q,
/// [`drag::q_fixed`]), do nothing.
// VERIFIED: during a held dot drag each isolated
// wheel-up notch raises the Q host value by 0.004 (×1.029951) and each wheel-down notch lowers
// it: three up 1.0 s apart Q 1.029951 / 1.060799 / 1.092571, three down back to 1.000000; the
// frequency unchanged and the drag goes on from the same press anchor.
// INFERRED: Shift keeps its × 1600^−0.0004 magnitude with the same reversed direction, and
// the plain and Shift notches accelerate as over a band ([`accel`]; notches closer than 1.0 s
// during a drag unmeasured); Alt held for the drag's own constraint lets the notch through, as a notch with a
// modifier (not accelerated, not the previous notch). What would measure them: harness notches
// with Shift, with Alt, and 50–400 ms apart during a held drag.
pub fn on_drag(
    d: &mut Drag,
    begun: &mut Vec<ParamId>,
    layout: &Layout,
    mut turn: Turn<'_>,
) -> Vec<Action> {
    // UNVERIFIED: Ctrl + wheel during a drag (the manual describes only the
    // plain wheel's Q); it does nothing.
    if turn.mods.ctrl || turn.notches == 0.0 || drag::q_fixed(d) {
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
