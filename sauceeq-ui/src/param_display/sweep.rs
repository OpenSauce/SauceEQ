//! The solo sweep (issue #37): while a band's 🎧 is held on the parameter box, dragging sideways
//! sweeps the band's frequency so its range can be found by ear; with Ctrl (Cmd on macOS) the
//! drag changes its Q instead. Pure: the box publishes the moves ([`super::Event::SoloMove`]),
//! the app feeds them here and carries out the actions through its undo gate.
//!
//! - **Threshold and time** as a dot drag: nothing until the pointer has travelled
//!   [`DRAG_THRESHOLD_PER_AXIS_PX`](crate::graph::interaction::constants::DRAG_THRESHOLD_PER_AXIS_PX)
//!   on either axis from the 🎧 press ([`drag::past_threshold`]); the travel counts from the
//!   press when that happens within the dot drag's full-travel time, from the crossing point
//!   after ([`drag::travel_from`]).
//! - **Plain:** the horizontal travel moves the frequency exactly as a dot drag's (the
//!   display's pointer map, [`drag::values`] on a fixed [`Axis::Freq`]); vertical travel changes
//!   nothing. **Ctrl:** vertical travel changes Q at the Ctrl dot drag's rate ([`Kind::CtrlQ`]
//!   on a fixed [`Axis::Vertical`]) and the frequency holds; nothing on a band whose Q is
//!   locked ([`Dims::of`]`.q`, the box's own rule for its Q value). Gain never changes.
//! - **Shift:** the dot drag's fine rate, re-based at the previous pointer position (no jump);
//!   **a Ctrl change** re-bases at the values reached there too: Ctrl down keeps the frequency
//!   reached and moves Q from there, Ctrl up keeps the Q reached and moves the frequency from
//!   there. Alt adds nothing.
//! - **The soloed band alone:** no selection action, no other band, no Proportional Q coupling.
//! - **One gesture:** its host gesture begins at the first change past the threshold (the box
//!   value drag's pattern: a hold or a drag that changes nothing begins nothing), on the
//!   parameter that changes; one that changes later joins the open gesture
//!   ([`Action::ExtendGesture`]); [`Sweep::end`] ends it.

use sauceeq_dsp::band::{BandId, BandParams};

use crate::backend::{BandParam, ParamId};
use crate::graph::geometry::Point;
use crate::graph::interaction::Action;
use crate::graph::interaction::drag::{self, Axis, Drag, Kind};
use crate::graph::layout::Layout;
use crate::model::EqState;
use crate::panel::Dims;

/// A move of the pointer while 🎧 is held: where (window px), when (whole ms, the box's clock)
/// and the modifiers held now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Move {
    /// The pointer.
    pub at: Point,
    /// When.
    pub t_ms: u64,
    /// Shift: the fine rate.
    pub fine: bool,
    /// Ctrl / Cmd: Q instead of the frequency.
    pub ctrl: bool,
}

/// One held 🎧 press's sweep: the soloed band, the press (point and time), the drag once the
/// threshold is passed, and every parameter its host gesture has begun.
#[derive(Debug, Clone, PartialEq)]
pub struct Sweep {
    band: BandId,
    press: (Point, u64),
    drag: Option<Drag>,
    begun: Vec<ParamId>,
}

impl Sweep {
    /// The sweep of `band`'s 🎧 pressed at `press` (window px, whole ms).
    #[must_use]
    pub fn new(band: BandId, press: (Point, u64)) -> Self {
        Self {
            band,
            press,
            drag: None,
            begun: Vec::new(),
        }
    }

    /// The soloed band.
    #[must_use]
    pub fn band(&self) -> BandId {
        self.band
    }

    /// The press this sweep counts from (point, ms).
    #[must_use]
    pub fn press(&self) -> (Point, u64) {
        self.press
    }

    /// The pointer moved (`m`) with `eq` as it is now, on the display's `layout`: the actions it
    /// takes — nothing below the threshold, the gesture's begin (or a joining parameter's
    /// extend) before the first change of each parameter, the band's new values. Nothing for a
    /// band no longer used (the app ends the sweep then).
    pub fn on_move(&mut self, eq: &EqState, layout: &Layout, m: Move) -> Vec<Action> {
        if !eq.is_used(self.band) {
            return Vec::new();
        }
        match self.drag.as_mut() {
            None => {
                if !drag::past_threshold(self.press.0, m.at) {
                    return Vec::new();
                }
                let from = drag::travel_from(self.press, (m.at, m.t_ms));
                let params = eq.snapshot.band(self.band).params;
                let (constraint, kind) = axis(m.ctrl);
                self.drag = Some(Drag {
                    anchor: self.band,
                    origin: from,
                    start: vec![(self.band, params)],
                    constraint: Some(constraint),
                    kind,
                    fine: m.fine,
                    last: m.at,
                    coupling: None,
                });
            }
            Some(d) => {
                // Shift first (its travel up to here at the old rate), then Ctrl: both re-base
                // at the previous pointer position, the values reached there kept.
                if m.fine != d.fine {
                    rebase(d, layout);
                    d.fine = m.fine;
                }
                if m.ctrl != (d.kind == Kind::CtrlQ) {
                    rebase(d, layout);
                    let (constraint, kind) = axis(m.ctrl);
                    (d.constraint, d.kind) = (Some(constraint), kind);
                }
                d.last = m.at;
            }
        }
        self.sets(eq, layout, m.at)
    }

    /// The end of the sweep (the solo's): its gesture's end if it began, else nothing.
    #[must_use]
    pub fn end(self) -> Vec<Action> {
        if self.begun.is_empty() {
            return Vec::new();
        }
        vec![Action::EndGesture(self.begun)]
    }

    /// The band's values with the pointer at `pos`, if they change a parameter the drag moves:
    /// the parameters that change and have not begun begin (or join) first.
    fn sets(&mut self, eq: &EqState, layout: &Layout, pos: Point) -> Vec<Action> {
        let Some(d) = self.drag.as_ref() else {
            return Vec::new();
        };
        let to = reached(d, layout, pos);
        let now = eq.snapshot.band(self.band).params;
        let changed: Vec<ParamId> = (drag::params(d).into_iter())
            .filter(|&id| match id {
                ParamId::Band(_, BandParam::Freq) => now.freq_hz != to.freq_hz,
                ParamId::Band(_, BandParam::Gain) => now.gain_db != to.gain_db,
                ParamId::Band(_, BandParam::Q) => now.q != to.q,
                _ => false,
            })
            .collect();
        if changed.is_empty() {
            return Vec::new();
        }
        let new: Vec<ParamId> = (changed.into_iter())
            .filter(|id| !self.begun.contains(id))
            .collect();
        let mut actions = Vec::with_capacity(2);
        if !new.is_empty() {
            let first = self.begun.is_empty();
            self.begun.extend(&new);
            actions.push(if first {
                Action::BeginGesture(new)
            } else {
                Action::ExtendGesture(new)
            });
        }
        actions.push(Action::SetBand(self.band, to));
        actions
    }
}

/// The fixed axis and kind of a sweep: Ctrl → Q from the vertical travel, else the frequency
/// from the horizontal travel.
fn axis(ctrl: bool) -> (Axis, Kind) {
    if ctrl {
        (Axis::Vertical, Kind::CtrlQ)
    } else {
        (Axis::Freq, Kind::ByShape)
    }
}

/// The swept band's values with the pointer at `pos`: [`drag::values`], but a Q the box locks
/// ([`Dims::of`]`.q`) stays as it is — a Ctrl sweep changes nothing there.
fn reached(d: &Drag, layout: &Layout, pos: Point) -> BandParams {
    let start = d.start[0].1;
    let mut to = (drag::values(d, layout, pos).first()).map_or(start, |&(_, p)| p);
    if Dims::of(&start).q {
        to.q = start.q;
    }
    to
}

/// Re-bases `d` at its last pointer position: the values reached there become its start and the
/// travel counts from there, so the next move moves by its own travel only.
fn rebase(d: &mut Drag, layout: &Layout) {
    d.start = vec![(d.anchor, reached(d, layout, d.last))];
    d.origin = d.last;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::DisplayRange;
    use crate::graph::geometry::product_layout;
    use sauceeq_dsp::band::{Shape, Slope};

    /// The product layout in the 1187 px window (324.119 px per decade on the pointer map, the
    /// scale the measured dot-drag literals below were read at).
    fn layout() -> Layout {
        product_layout(DisplayRange::Db30)
    }

    /// B1 Bell 1 kHz +6 dB Q 1 and B2 Bell 200 Hz −4 dB, B2 selected; the sweep of B1 pressed
    /// at (500, 300) at 1000 ms.
    fn rig() -> (EqState, BandId, BandId, Sweep) {
        let mut eq = EqState::default();
        let bell = |freq_hz, gain_db| BandParams {
            freq_hz,
            gain_db,
            q: 1.0,
            ..BandParams::default()
        };
        let b1 = eq.create_band(bell(1000.0, 6.0)).expect("a slot");
        let b2 = eq.create_band(bell(200.0, -4.0)).expect("a slot");
        eq.selection.set_only(b2);
        let sweep = Sweep::new(b1, (Point::new(500.0, 300.0), 1000));
        (eq, b1, b2, sweep)
    }

    fn mv(x: f64, y: f64, t_ms: u64) -> Move {
        Move {
            at: Point::new(500.0 + x, 300.0 + y),
            t_ms,
            fine: false,
            ctrl: false,
        }
    }

    /// `s`'s move `m` carried out on `eq` (the band values only); its actions.
    fn step(s: &mut Sweep, eq: &mut EqState, l: &Layout, m: Move) -> Vec<Action> {
        let actions = s.on_move(eq, l, m);
        for a in &actions {
            if let Action::SetBand(b, p) = a {
                eq.snapshot.bands[b.index()].params = *p;
            }
        }
        actions
    }

    fn freq(b: BandId) -> ParamId {
        ParamId::Band(b, BandParam::Freq)
    }

    fn q_of(b: BandId) -> ParamId {
        ParamId::Band(b, BandParam::Q)
    }

    fn params(eq: &EqState, b: BandId) -> BandParams {
        eq.snapshot.band(b).params
    }

    /// 1 … 4 px on either axis do nothing; at 5 px right the gesture begins on the frequency
    /// and the full travel from the press applies (the dot drag's measured (5, 0) → 1036.159 Hz).
    #[test]
    fn the_threshold_is_the_dot_drags() {
        let (mut eq, b1, _, mut s) = rig();
        let l = layout();
        for px in 1..5 {
            let px = f64::from(px);
            assert!(
                s.on_move(&eq, &l, mv(px, 0.0, 1010)).is_empty(),
                "{px} right"
            );
            assert!(s.on_move(&eq, &l, mv(0.0, -px, 1010)).is_empty(), "{px} up");
        }
        let a = step(&mut s, &mut eq, &l, mv(5.0, 0.0, 1020));
        assert_eq!(a[0], Action::BeginGesture(vec![freq(b1)]));
        assert_eq!(a.len(), 2, "{a:?}");
        let p = params(&eq, b1);
        assert!((p.freq_hz - 1036.159).abs() < 1e-3, "{p:?}");
        assert_eq!((p.gain_db, p.q), (6.0, 1.0));
        assert_eq!(s.end(), vec![Action::EndGesture(vec![freq(b1)])]);
    }

    /// Passed 312 ms or more after the press, the travel counts from the crossing point: the
    /// crossing move changes nothing, the next 5 px give the 5 px value (1036.159 Hz).
    #[test]
    fn a_late_crossing_counts_from_the_crossing() {
        let (mut eq, b1, _, mut s) = rig();
        let l = layout();
        assert!(s.on_move(&eq, &l, mv(3.0, 0.0, 1100)).is_empty());
        assert!(s.on_move(&eq, &l, mv(12.0, 0.0, 1312)).is_empty(), "late");
        step(&mut s, &mut eq, &l, mv(17.0, 0.0, 1320));
        assert!((params(&eq, b1).freq_hz - 1036.159).abs() < 1e-3);
        // 311 ms after the press the full travel counts.
        let (mut eq, b1, _, mut s) = rig();
        step(&mut s, &mut eq, &l, mv(10.0, 0.0, 1311));
        assert!((params(&eq, b1).freq_hz - 1073.626).abs() < 2e-3);
    }

    /// Vertical travel alone changes nothing and begins nothing; a vertical move after a
    /// horizontal one leaves the frequency where the horizontal travel put it. Gain never moves.
    #[test]
    fn vertical_travel_changes_nothing() {
        let (mut eq, b1, _, mut s) = rig();
        let l = layout();
        for dy in [-5.0, -30.0, 40.0] {
            assert!(s.on_move(&eq, &l, mv(0.0, dy, 1010)).is_empty(), "{dy}");
        }
        assert!(s.clone().end().is_empty(), "nothing began");
        step(&mut s, &mut eq, &l, mv(5.0, 40.0, 1020));
        let p = params(&eq, b1);
        assert!((p.freq_hz - 1036.159).abs() < 1e-3);
        assert_eq!((p.gain_db, p.q), (6.0, 1.0));
    }

    /// Ctrl from the press: 20 px up → Q 0.478176 (the Ctrl dot drag's measured value), the
    /// frequency and gain held; Ctrl + horizontal travel changes nothing.
    #[test]
    fn ctrl_changes_q_only() {
        let (mut eq, b1, _, mut s) = rig();
        let l = layout();
        let ctrl = |m: Move| Move { ctrl: true, ..m };
        assert!(s.on_move(&eq, &l, ctrl(mv(20.0, 0.0, 1010))).is_empty());
        assert!(s.clone().end().is_empty(), "nothing began");
        let a = step(&mut s, &mut eq, &l, ctrl(mv(20.0, -20.0, 1020)));
        assert_eq!(a[0], Action::BeginGesture(vec![q_of(b1)]));
        let p = params(&eq, b1);
        assert!((p.q - 0.478_176).abs() < 1e-5, "{p:?}");
        assert_eq!((p.freq_hz, p.gain_db), (1000.0, 6.0));
    }

    /// A Ctrl change re-bases at the values reached: 30 px right, Ctrl, 20 up → the 30 px
    /// frequency kept, Q 0.478176 (Q joins the open gesture); Ctrl up, 30 more right → Q kept,
    /// the frequency moved by those 30 px only (× the 30 px ratio again).
    #[test]
    fn a_ctrl_change_rebases_with_no_jump() {
        let (mut eq, b1, _, mut s) = rig();
        let l = layout();
        step(&mut s, &mut eq, &l, mv(30.0, 0.0, 1010));
        let f30 = params(&eq, b1).freq_hz;
        let ratio = f30 / 1000.0;
        let ctrl = |m: Move| Move { ctrl: true, ..m };
        assert!(s.on_move(&eq, &l, ctrl(mv(30.0, 0.0, 1020))).is_empty());
        let a = step(&mut s, &mut eq, &l, ctrl(mv(30.0, -20.0, 1030)));
        assert_eq!(a[0], Action::ExtendGesture(vec![q_of(b1)]));
        let p = params(&eq, b1);
        assert_eq!(p.freq_hz, f30);
        assert!((p.q - 0.478_176).abs() < 1e-5, "{p:?}");
        // Ctrl up: the first move moves by its own travel only.
        step(&mut s, &mut eq, &l, mv(40.0, -20.0, 1040));
        let p = params(&eq, b1);
        assert!((p.q - 0.478_176).abs() < 1e-5, "Q kept {p:?}");
        let ten = (p.freq_hz / f30).log10() * 324.119;
        assert!((ten - 10.0).abs() < 1e-2, "{ten} px");
        step(&mut s, &mut eq, &l, mv(60.0, -20.0, 1050));
        let p = params(&eq, b1);
        assert!((p.freq_hz / (f30 * ratio) - 1.0).abs() < 1e-9, "{p:?}");
        assert_eq!(p.gain_db, 6.0);
        assert_eq!(s.end(), vec![Action::EndGesture(vec![freq(b1), q_of(b1)])]);
    }

    /// Shift re-bases at the previous position: 5 px plain, then Shift and 50 more px → the
    /// 5 px value moved by 5 px (50 × 0.1): 1073.626 Hz, no jump.
    #[test]
    fn shift_is_the_fine_rate_with_no_jump() {
        let (mut eq, b1, _, mut s) = rig();
        let l = layout();
        step(&mut s, &mut eq, &l, mv(5.0, 0.0, 1010));
        let fine = |m: Move| Move { fine: true, ..m };
        step(&mut s, &mut eq, &l, fine(mv(55.0, 0.0, 1020)));
        assert!((params(&eq, b1).freq_hz - 1073.626).abs() < 2e-3);
    }

    /// Only the soloed band moves; no selection action, the selected band untouched.
    #[test]
    fn the_soloed_band_alone() {
        let (mut eq, b1, b2, mut s) = rig();
        let l = layout();
        let a = step(&mut s, &mut eq, &l, mv(30.0, 0.0, 1010));
        assert!(a.iter().all(|a| match a {
            Action::SetBand(b, _) => *b == b1,
            Action::BeginGesture(ids) => ids == &vec![freq(b1)],
            _ => false,
        }));
        assert_eq!(params(&eq, b2).freq_hz, 200.0);
        assert_eq!(eq.selection.bands(), &[b2]);
    }

    /// A Ctrl sweep on a 6 dB/oct cut (its Q locked) changes nothing; its plain sweep still moves
    /// the frequency.
    #[test]
    fn a_locked_q_takes_no_ctrl_sweep() {
        let (mut eq, _, _, _) = rig();
        let cut = BandParams {
            shape: Shape::LowCut,
            slope: Slope::DbPerOct(6.0),
            freq_hz: 1000.0,
            ..BandParams::default()
        };
        let b = eq.create_band(cut).expect("a slot");
        let l = layout();
        let mut s = Sweep::new(b, (Point::new(500.0, 300.0), 1000));
        let ctrl = Move {
            ctrl: true,
            ..mv(0.0, -20.0, 1010)
        };
        assert!(s.on_move(&eq, &l, ctrl).is_empty());
        let a = step(&mut s, &mut eq, &l, mv(30.0, -20.0, 1020));
        assert_eq!(a[0], Action::BeginGesture(vec![freq(b)]));
        assert_eq!(params(&eq, b).q, cut.q, "Q untouched");
    }
}
