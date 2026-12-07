//! Proportional Q on the gestures: event sequences through [`handle`] / [`apply`] (and the knob,
//! box and app paths) with `EqState::gain_q` set directly. Expected values are the measured
//! read-backs of the Gain-Q traces (gain → Q: the host value h of Q; Q → gain: dB), the same
//! literals `gain_q_tests` pins the law to, or — for SauceEQ's own rules that no trace covers,
//! marked so — what the measured law gives from the reference the rule names.
// Tests may index and panic: a panic is a failed test.
#![allow(clippy::indexing_slicing, clippy::panic)]

use std::sync::Arc;

use sauceeq_dsp::band::{BandId, BandParams, Shape};
use sauceeq_dsp::units::{gain, q};

use super::gain_q::{gain_after_q, h, q_after_gain};
use super::measured::{CTRL_PX_UP, NOTCH_DOWN, NOTCH_UP};
use super::{Action, Button, InputEvent, Interaction, Modifiers, apply, handle};
use crate::app::{Message, SauceApp};
use crate::backend::{BandParam, Call, DisplayRange, MockBackend, ParamBackend, ParamId};
use crate::graph::geometry::{Point, node_pos, product_layout};
use crate::graph::layout::Layout;
use crate::knob::KnobAction;
use crate::model::EqState;
use crate::panel::{Gesture, KnobId, gesture as knob};
use crate::param_display::edit::{self, Edit};
use crate::param_display::layout::Field;
use crate::regions::Regions;

/// One read-back step of the gain (3.815e-6 dB) plus margin, as `gain_q_tests`.
const TOL_DB: f64 = 4e-6;

/// One float32 step of the host value `h` above it (the Q read-back's resolution).
fn f32_step(h: f64) -> f64 {
    let x = h as f32;
    f64::from(f32::from_bits(x.to_bits() + 1)) - f64::from(x)
}

fn bell(gain_db: f64, q: f64) -> BandParams {
    BandParams {
        gain_db,
        q,
        ..BandParams::default_for(Shape::Bell)
    }
}

fn shaped(shape: Shape, freq_hz: f64, gain_db: f64, q: f64) -> BandParams {
    BandParams {
        freq_hz,
        gain_db,
        q,
        ..BandParams::default_for(shape)
    }
}

fn mods(shift: bool, ctrl: bool) -> Modifiers {
    Modifiers {
        shift,
        ctrl,
        alt: false,
    }
}

fn id(band: BandId, p: BandParam) -> ParamId {
    ParamId::Band(band, p)
}

/// The display's machine on the product layout (30 dB range, so every value here is on the plot),
/// a mock host recording every call, and `bands` created in order.
struct Rig {
    m: Interaction,
    eq: EqState,
    mock: MockBackend,
    layout: Layout,
    bands: Vec<BandId>,
    t: u64,
    press: Point,
    begun: Vec<Vec<ParamId>>,
}

impl Rig {
    fn new(bands: &[BandParams], gain_q: bool) -> Self {
        let mut eq = EqState::default();
        eq.snapshot.display_range = DisplayRange::Db30;
        let bands = bands.iter().filter_map(|&p| eq.create_band(p)).collect();
        eq.clear_selection();
        eq.gain_q = gain_q;
        let mock = MockBackend::new(eq.snapshot.clone());
        Rig {
            m: Interaction::default(),
            eq,
            mock,
            layout: product_layout(DisplayRange::Db30),
            bands,
            t: 0,
            press: Point::new(0.0, 0.0),
            begun: Vec::new(),
        }
    }

    fn b(&self, i: usize) -> BandId {
        self.bands[i]
    }

    fn p(&self, i: usize) -> BandParams {
        self.eq.snapshot.band(self.b(i)).params
    }

    fn run(&mut self, actions: &[Action]) {
        for a in actions {
            if let Action::BeginGesture(ids) = a {
                self.begun.push(ids.clone());
            }
        }
        apply(actions, &mut self.eq, &self.mock);
    }

    fn send(&mut self, event: InputEvent) {
        let actions = handle(&mut self.m, &self.eq, &self.layout, event);
        self.run(&actions);
    }

    /// The pointer travel (px, + = down) that takes a gain dot from `g0` to `g1` dB.
    fn dy(&self, g0: f64, g1: f64) -> f64 {
        self.layout.y_of_db(g1) - self.layout.y_of_db(g0)
    }

    fn press(&mut self, i: usize, m: Modifiers) {
        self.press = node_pos(&self.p(i), &self.layout);
        self.t += 1;
        let (pos, t_ms) = (self.press, self.t);
        let (button, clicks) = (Button::Left, 1);
        self.send(InputEvent::Press {
            button,
            pos,
            mods: m,
            clicks,
            t_ms,
        });
    }

    /// A move to `(dx, dy)` from the press (within the full-travel time).
    fn to(&mut self, (dx, dy): (f64, f64), m: Modifiers) {
        self.t += 1;
        let pos = Point::new(self.press.x + dx, self.press.y + dy);
        let t_ms = self.t;
        self.send(InputEvent::Move { pos, mods: m, t_ms });
    }

    fn release(&mut self, m: Modifiers) {
        let pos = self.press;
        self.send(InputEvent::Release {
            button: Button::Left,
            pos,
            mods: m,
        });
    }

    /// Band `i`'s dot dragged straight to `dy` px (past the threshold first, 40 px down: the law
    /// is a function of the values, not of the path) and released.
    fn drag(&mut self, i: usize, dy: f64, m: Modifiers) {
        self.press(i, m);
        self.to((0.0, 40.0), m);
        self.to((0.0, dy), m);
        self.release(m);
    }

    /// `notches` of the wheel over band `i`'s dot, 1 s after the last (no acceleration).
    fn wheel(&mut self, i: usize, notches: f64, m: Modifiers) {
        self.t += 1000;
        let pos = node_pos(&self.p(i), &self.layout);
        let t_ms = self.t;
        self.send(InputEvent::Scroll {
            pos,
            notches,
            mods: m,
            t_ms,
        });
    }

    fn knob(&mut self, g: &mut Gesture, which: KnobId, action: KnobAction) {
        let actions = knob::handle(g, &self.eq, &self.layout, which, action);
        self.run(&actions);
    }

    /// One knob notch (or one jump) to normalised `v`: begin, set, end.
    fn knob_to(&mut self, which: KnobId, v: f64) {
        let mut g = Gesture::default();
        for action in [
            KnobAction::BeginEdit,
            KnobAction::Set(v),
            KnobAction::EndEdit,
        ] {
            self.knob(&mut g, which, action);
        }
    }

    fn calls_on(&self, p: ParamId) -> usize {
        let calls = self.mock.calls().into_iter();
        calls
            .filter(|c| matches!(c, Call::Set(set, _) if *set == p))
            .count()
    }
}

fn assert_h(got_q: f64, want_h: f64, what: &str) {
    let got = h(got_q);
    assert!(
        (got - want_h).abs() <= f32_step(want_h),
        "{what}: h {got} (Q {got_q}), measured {want_h} (Δ {:e})",
        got - want_h
    );
}

fn assert_db(got: f64, want: f64, what: &str) {
    assert!(
        (got - want).abs() <= TOL_DB,
        "{what}: {got} dB, measured {want} (Δ {:e})",
        got - want
    );
}

/// The T6 gain drags (the t6 gain drags, repeat 1): press gain, press Q
/// (read back), the gain read back after the drag, Q's host value read back.
#[rustfmt::skip]
const T6_DRAGS: [(f64, f64, f64, f64, &str); 16] = [
    (12.0, 1.0, 10.91891860961914, 0.4956129789352417, "t6-g12-q1 drag-m20"),
    (12.0, 1.0, 9.837837219238281, 0.4913545250892639, "t6-g12-q1 drag-m40"),
    (12.0, 1.0, 7.6756744384765625, 0.48326441645622253, "t6-g12-q1 drag-m80"),
    (12.0, 1.0, 13.08108139038086, 0.5045073628425598, "t6-g12-q1 drag-p20"),
    (12.0, 3.999999120610288, 10.91891860961914, 0.6835147738456726, "t6-g12-q4 drag-m20"),
    (12.0, 3.999999120610288, 9.837837219238281, 0.6792563199996948, "t6-g12-q4 drag-m40"),
    (12.0, 3.999999120610288, 7.6756744384765625, 0.6711662411689758, "t6-g12-q4 drag-m80"),
    (12.0, 3.999999120610288, 13.08108139038086, 0.6924091577529907, "t6-g12-q4 drag-p20"),
    (12.0, 0.5000000549618661, 10.91891860961914, 0.40166208148002625, "t6-g12-q05 drag-m20"),
    (12.0, 0.5000000549618661, 9.837837219238281, 0.39740362763404846, "t6-g12-q05 drag-m40"),
    (12.0, 0.5000000549618661, 7.6756744384765625, 0.3893135190010071, "t6-g12-q05 drag-m80"),
    (12.0, 0.5000000549618661, 13.08108139038086, 0.410556435585022, "t6-g12-q05 drag-p20"),
    (0.0, 1.0, -1.0810813903808594, 0.5016621351242065, "t6-g0-q1 drag-m20"),
    (0.0, 1.0, -2.1621627807617188, 0.5040926933288574, "t6-g0-q1 drag-m40"),
    (0.0, 1.0, -4.324323654174805, 0.5100773572921753, "t6-g0-q1 drag-m80"),
    (0.0, 1.0, 1.0810813903808594, 0.5016621351242065, "t6-g0-q1 drag-p20"),
];

/// The dot drag couples gain → Q: every T6 drag lands on its measured Q (one float32 step of h),
/// a cut narrowing like a boost (`-g0-q1`: Q 1.012338 both ways). One host gesture on Freq,
/// Gain and Q from the first batch; every set inside it.
#[test]
fn g3_dot_drag_gain_to_q_on_the_t6_rows() {
    for (g0, q0, g1, want_h, trace) in T6_DRAGS {
        let mut r = Rig::new(&[bell(g0, q0)], true);
        let dy = r.dy(g0, g1);
        r.drag(0, dy, Modifiers::default());
        let p = r.p(0);
        assert!((p.gain_db - g1).abs() < 1e-9, "{trace}: gain {}", p.gain_db);
        assert_h(p.q, want_h, trace);
        let b = r.b(0);
        let all = vec![
            id(b, BandParam::Freq),
            id(b, BandParam::Gain),
            id(b, BandParam::Q),
        ];
        assert_eq!(r.begun, vec![all], "{trace}: one gesture, Q begun first");
        r.mock.assert_bracketed();
    }
}

/// Held −40 then back: Q returns to the press value bit for bit (`rt-held-back`: h 0.5 exactly);
/// zero vertical travel (a horizontal drag) moves neither gain nor Q and sends neither.
#[test]
fn g3_dot_drag_back_to_the_press_is_bit_for_bit() {
    let mut r = Rig::new(&[bell(12.0, 1.0)], true);
    let none = Modifiers::default();
    r.press(0, none);
    let dy = r.dy(12.0, 9.837837219238281);
    r.to((0.0, dy), none);
    assert_h(r.p(0).q, 0.4913545250892639, "rt-held-down40");
    r.to((0.0, 0.0), none);
    r.release(none);
    assert_eq!((r.p(0).gain_db, r.p(0).q), (12.0, 1.0), "rt-held-back");

    let mut r = Rig::new(&[bell(12.0, 0.7)], true);
    r.press(0, none);
    r.to((60.0, 0.0), none);
    r.release(none);
    let b = r.b(0);
    assert_eq!((r.p(0).gain_db, r.p(0).q), (12.0, 0.7));
    assert_eq!(r.calls_on(id(b, BandParam::Gain)), 0, "no gain sent");
    assert_eq!(r.calls_on(id(b, BandParam::Q)), 0, "no Q sent");
    assert!(r.calls_on(id(b, BandParam::Freq)) > 0);
}

/// A Shift re-base mid-drag keeps the press reference: half the travel plain, the rest at the fine
/// rate, lands on `drag-m20`'s measured Q as the straight drag does.
// SauceEQ's own rule (no trace; T-l would show it): Shift keeps the press reference.
#[test]
fn g3_shift_rebase_keeps_the_press_reference() {
    let mut r = Rig::new(&[bell(12.0, 1.0)], true);
    let (none, shift) = (Modifiers::default(), mods(true, false));
    let dy = r.dy(12.0, 10.91891860961914);
    r.press(0, none);
    r.to((0.0, 40.0), none);
    r.to((0.0, dy / 2.0), none);
    r.to((0.0, dy / 2.0 + (dy / 2.0) / 0.1), shift);
    r.release(shift);
    assert!((r.p(0).gain_db - 10.91891860961914).abs() < 1e-9);
    assert_h(
        r.p(0).q,
        0.4956129789352417,
        "drag-m20 through a Shift re-base",
    );

    // Q → gain is not path-additive, so only a press reference lands a Ctrl drag re-based by
    // Shift on vector 8 (`t6b-down` qdown-held-01-20: +6 dB Q 1 → Q 0.747048, +5.721069 dB).
    let mut r = Rig::new(&[bell(6.0, 1.0)], true);
    let (ctrl, both) = (mods(false, true), mods(true, true));
    let up = (0.7470475915059298f64).ln() / CTRL_PX_UP.ln();
    r.press(0, ctrl);
    r.to((0.0, 40.0), ctrl);
    r.to((0.0, -up / 2.0), ctrl);
    r.to((0.0, -up / 2.0 - (up / 2.0) / 0.1), both);
    r.release(both);
    assert!(
        (r.p(0).q - 0.7470475915059298).abs() < 1e-9,
        "Q {}",
        r.p(0).q
    );
    assert_db(
        r.p(0).gain_db,
        5.7210693359375,
        "qdown-held-01-20 through Shift",
    );
}

/// A Ctrl dot drag couples Q → gain: 20 px up from +6 dB Q 1 gives Q 0.478176 (the
/// Ctrl trace) and the gain the measured law gives there; Gain is begun from the first batch.
// SauceEQ's own rule (no trace; T-g): the Ctrl drag couples as the Q knob.
#[test]
fn g3_ctrl_dot_drag_couples_q_to_gain() {
    let mut r = Rig::new(&[bell(6.0, 1.0)], true);
    let ctrl = mods(false, true);
    r.press(0, ctrl);
    r.to((0.0, -20.0), ctrl);
    r.release(ctrl);
    let p = r.p(0);
    assert!((p.q - 0.478_176).abs() < 1e-6, "Q {}", p.q);
    assert!((p.q / CTRL_PX_UP.powi(20) - 1.0).abs() < 1e-12);
    // The law (gain_q_tests) at Q 0.478176 from +6 dB Q 1.
    assert_db(p.gain_db, 5.589_123_161_985_6, "Ctrl drag 20 px up");
    let b = r.b(0);
    assert!(r.begun[0].contains(&id(b, BandParam::Gain)));
    r.mock.assert_bracketed();
}

/// A Ctrl change re-references at the values reached: a plain drag to +7 dB, then Ctrl and 20 px
/// up; the gain follows the law from (+7 dB, the Q reached), not from the press.
// SauceEQ's own rule (no trace; T-k would show it).
#[test]
fn g3_ctrl_change_re_references_at_the_values_reached() {
    let mut r = Rig::new(&[bell(6.0, 1.0)], true);
    let (none, ctrl) = (Modifiers::default(), mods(false, true));
    let dy = r.dy(6.0, 7.0);
    r.press(0, none);
    r.to((0.0, 40.0), none);
    r.to((0.0, dy), none);
    let reached = r.p(0);
    assert!((reached.q - q_after_gain(6.0, 1.0, 7.0)).abs() < 1e-12);
    r.to((0.0, dy), ctrl);
    r.to((0.0, dy - 20.0), ctrl);
    r.release(ctrl);
    let p = r.p(0);
    let want_q = reached.q * CTRL_PX_UP.powi(20);
    assert!((p.q / want_q - 1.0).abs() < 1e-9, "Q {} vs {want_q}", p.q);
    let want = gain_after_q(reached.gain_db, reached.q, p.q);
    assert!((p.gain_db - want).abs() < 1e-9, "{} vs {want}", p.gain_db);
    assert!((p.gain_db - gain_after_q(6.0, 1.0, p.q)).abs() > 1e-3);
    r.mock.assert_bracketed();
}

/// A wheel notch inside a gain → Q drag re-references at the values reached with the notch's Q:
/// the Q shown × 1.029951 at once, gain unchanged; back at the press the gain is the press's and
/// Q the press's × the notch (the press reference scaled).
// SauceEQ's own rule (no trace; T-m would show it).
#[test]
fn g3_wheel_during_a_gain_drag_scales_the_reference() {
    let mut r = Rig::new(&[bell(12.0, 1.0)], true);
    let none = Modifiers::default();
    let dy = r.dy(12.0, 10.91891860961914);
    r.press(0, none);
    r.to((0.0, dy), none);
    let reached = r.p(0);
    r.t += 1000;
    let (pos, t_ms) = (Point::new(r.press.x, r.press.y + dy), r.t);
    r.send(InputEvent::Scroll {
        pos,
        notches: 1.0,
        mods: none,
        t_ms,
    });
    let p = r.p(0);
    assert_eq!(p.gain_db, reached.gain_db);
    assert!((p.q / (reached.q * NOTCH_DOWN) - 1.0).abs() < 1e-12);
    r.to((0.0, 0.0), none);
    r.release(none);
    let p = r.p(0);
    assert_eq!(p.gain_db, 12.0);
    assert!((p.q / NOTCH_DOWN - 1.0).abs() < 1e-12, "Q {}", p.q);
    r.mock.assert_bracketed();
}

/// A wheel notch inside a Q → gain drag (Ctrl let go, no move yet) adds no gain: Q × the notch,
/// the gain bit for bit; the drag goes on from there.
// SauceEQ's own rule (no trace; T-m would show it). With Ctrl held a notch in a drag scales Q
// as a plain one (`wheel::on_drag`, issue #34) and adds no gain either.
#[test]
fn g3_wheel_during_a_q_drag_adds_no_gain() {
    let mut r = Rig::new(&[bell(6.0, 1.0)], true);
    let (none, ctrl) = (Modifiers::default(), mods(false, true));
    r.press(0, ctrl);
    r.to((0.0, -20.0), ctrl);
    let reached = r.p(0);
    r.t += 1000;
    let (pos, t_ms) = (Point::new(r.press.x, r.press.y - 20.0), r.t);
    let held = |notches, m| InputEvent::Scroll {
        pos,
        notches,
        mods: m,
        t_ms,
    };
    r.send(held(1.0, ctrl));
    let p = r.p(0);
    assert_eq!(
        p.gain_db, reached.gain_db,
        "Ctrl + wheel in a drag: no gain"
    );
    assert!(
        (p.q / (reached.q * NOTCH_DOWN) - 1.0).abs() < 1e-12,
        "Q × a notch"
    );
    r.send(held(1.0, none));
    let p = r.p(0);
    assert_eq!(p.gain_db, reached.gain_db, "no gain from the notch");
    let two = reached.q * NOTCH_DOWN * NOTCH_DOWN;
    assert!((p.q / two - 1.0).abs() < 1e-12);
    r.to((0.0, -20.0), ctrl);
    assert_eq!(r.p(0).gain_db, reached.gain_db, "the next move keeps it");
    r.release(ctrl);
    r.mock.assert_bracketed();
}

/// The dot's wheel couples Q → gain (vectors 10 and 13, `t6b-wheel` dot-notch-up / -down from
/// +6 dB Q 1); its gesture names Gain and Q. On a 0 dB band the gain cannot change and Gain is
/// still begun, so a burst's notches keep one set.
#[test]
fn g3_dot_notch_couples_q_to_gain() {
    for (notches, factor, want, trace) in [
        (1.0, NOTCH_UP, 5.9463348388671875, "dot-notch-up"),
        (-1.0, NOTCH_DOWN, 6.051746368408203, "dot-notch-down"),
    ] {
        let mut r = Rig::new(&[bell(6.0, 1.0)], true);
        r.wheel(0, notches, Modifiers::default());
        assert!((r.p(0).q / factor - 1.0).abs() < 1e-12, "{trace}");
        assert_db(r.p(0).gain_db, want, trace);
        let b = r.b(0);
        let both = vec![id(b, BandParam::Gain), id(b, BandParam::Q)];
        assert_eq!(r.begun, vec![both], "{trace}");
        r.mock.assert_bracketed();
    }
    let mut r = Rig::new(&[bell(0.0, 1.0)], true);
    r.wheel(0, 1.0, Modifiers::default());
    r.wheel(0, 1.0, Modifiers::default());
    assert_eq!(r.p(0).gain_db, 0.0);
    assert_eq!(r.begun.len(), 2);
    assert_eq!(r.begun[0], r.begun[1], "the same set notch to notch");
    assert!(r.begun[0].contains(&id(r.b(0), BandParam::Gain)));
}

/// Ctrl + wheel on a dot couples gain → Q: +0.024 dB and Q by the law; Q begun.
// SauceEQ's own rule (no trace; T-c).
#[test]
fn g3_ctrl_wheel_couples_gain_to_q() {
    let mut r = Rig::new(&[bell(6.0, 1.0)], true);
    r.wheel(0, 1.0, mods(false, true));
    let p = r.p(0);
    assert!((p.gain_db - 6.024).abs() < 1e-12);
    assert_eq!(p.q, q_after_gain(6.0, 1.0, p.gain_db));
    assert!(p.q > 1.0);
    let b = r.b(0);
    assert_eq!(
        r.begun,
        vec![vec![id(b, BandParam::Gain), id(b, BandParam::Q)]]
    );
    r.mock.assert_bracketed();
}

/// The panel's Q knob couples Q → gain (vectors 11 and 12, `t6b-wheel` knob-notch-down / -up from
/// +6 dB Q 1); SauceEQ's own notch (0.01 of the knob's range) gives the law's own value.
#[test]
fn g3_q_knob_couples_q_to_gain() {
    for (to_q, want, trace) in [
        (0.9853527818994021, 5.973411560058594, "knob-notch-down"),
        (1.0148647250967704, 6.0261077880859375, "knob-notch-up"),
    ] {
        let mut r = Rig::new(&[bell(6.0, 1.0)], true);
        r.eq.select_only(r.b(0));
        r.knob_to(KnobId::Q, q::q_to_normalized(to_q));
        assert!((r.p(0).q - to_q).abs() < 1e-9, "{trace}");
        assert_db(r.p(0).gain_db, want, trace);
        r.mock.assert_bracketed();
    }
    let mut r = Rig::new(&[bell(6.0, 1.0)], true);
    r.eq.select_only(r.b(0));
    r.knob_to(KnobId::Q, q::q_to_normalized(1.0) + 0.01);
    let p = r.p(0);
    assert!((p.gain_db - gain_after_q(6.0, 1.0, p.q)).abs() < 1e-12);
    assert!(p.gain_db > 6.0);
}

/// The GAIN knob's notch +12 → +12.200005 dB gives Q 1.006106 (the t6 gesture trace).
#[test]
fn g3_gain_knob_notch_couples_gain_to_q() {
    let mut r = Rig::new(&[bell(12.0, 1.0)], true);
    r.eq.select_only(r.b(0));
    r.knob_to(KnobId::Gain, gain::db_to_normalized(12.200004577636719));
    let p = r.p(0);
    assert!((p.gain_db - 12.200004577636719).abs() < 1e-9);
    assert_h(p.q, 0.500825047492981, "t6-gestures knob-notch-up");
    assert!((p.q - 1.006_106).abs() < 1e-6);
    let b = r.b(0);
    assert_eq!(
        r.begun,
        vec![vec![id(b, BandParam::Gain), id(b, BandParam::Q)]]
    );
    r.mock.assert_bracketed();
}

/// The GAIN knob dragged: begun at once, set over later batches (through `CONTINUING`), Q each
/// time from the press; every set inside the gesture.
// SauceEQ's own rule (no trace; T-a): the knob's drag couples as its notch.
#[test]
fn g3_gain_knob_drag_couples_from_its_press() {
    let mut r = Rig::new(&[bell(12.0, 1.0)], true);
    r.eq.select_only(r.b(0));
    let mut g = Gesture::default();
    r.knob(&mut g, KnobId::Gain, KnobAction::BeginEdit);
    for db in [13.0, 15.0, 9.837837219238281] {
        let v = gain::db_to_normalized(db);
        r.knob(&mut g, KnobId::Gain, KnobAction::Set(v));
    }
    r.knob(&mut g, KnobId::Gain, KnobAction::EndEdit);
    assert_h(
        r.p(0).q,
        0.4913545250892639,
        "t6-g12-q1 drag-m40 by the knob",
    );
    r.mock.assert_bracketed();
}

/// Two presses each reference their own start (vector 29, `t6b-path`): the Q knob from +6 dB Q 1
/// to Q 27.643114, then from there down to Q 1.006373 → +5.676270 dB.
#[test]
fn g3_two_presses_each_from_its_own_start() {
    let mut r = Rig::new(&[bell(6.0, 1.0)], true);
    r.eq.select_only(r.b(0));
    r.knob_to(KnobId::Q, q::q_to_normalized(27.643113909071708));
    assert_db(r.p(0).gain_db, 7.423469543457031, "t6b-path a-released");
    r.knob_to(KnobId::Q, q::q_to_normalized(1.006373272876725));
    assert_db(r.p(0).gain_db, 5.67626953125, "t6b-path b-down-released");
}

/// Typed values never couple (the t6 gesture trace: "+6" and "9" leave Q 1; the t6 Q drag from +6 dB: Q
/// 20 and 40 leave +6 dB), and neither does Ctrl+click: each begins only its own parameter and
/// leaves the other value bit for bit.
// The reset: SauceEQ's own rule (no trace; T-d).
#[test]
fn g3_typed_values_and_reset_do_not_couple() {
    let typed = |start: BandParams, which: KnobId, value: f64| {
        let mut r = Rig::new(&[start], true);
        r.eq.select_only(r.b(0));
        let actions = knob::typed(&mut Gesture::default(), &r.eq, &r.layout, which, value);
        r.run(&actions);
        r.mock.assert_bracketed();
        (r.p(0), r.b(0), r.begun)
    };
    for value in [6.0, 9.0] {
        let (p, b, begun) = typed(bell(12.0, 1.0), KnobId::Gain, value);
        assert_eq!((p.gain_db, p.q), (value, 1.0));
        assert_eq!(begun, vec![vec![id(b, BandParam::Gain)]]);
    }
    for value in [20.0, 40.0] {
        let (p, b, begun) = typed(bell(6.0, 1.0), KnobId::Q, value);
        assert_eq!((p.gain_db, p.q), (6.0, value));
        assert_eq!(begun, vec![vec![id(b, BandParam::Q)]]);
    }
    for (which, own) in [(KnobId::Gain, BandParam::Gain), (KnobId::Q, BandParam::Q)] {
        let mut r = Rig::new(&[bell(6.0, 2.0)], true);
        r.eq.select_only(r.b(0));
        r.knob(&mut Gesture::default(), which, KnobAction::ResetToDefault);
        let p = r.p(0);
        let want = match which {
            KnobId::Gain => (0.0, 2.0),
            _ => (6.0, 1.0),
        };
        assert_eq!((p.gain_db, p.q), want);
        assert_eq!(r.begun, vec![vec![id(r.b(0), own)]]);
        r.mock.assert_bracketed();
    }
}

/// Off, nothing couples (the t6 control: the −40 px drag leaves Q 1.000000), on any arm; and on, a
/// Low Shelf takes nothing (Bell only).
#[test]
fn g3_off_and_other_shapes_do_not_couple() {
    for (start, on) in [
        (bell(12.0, 1.0), false),
        (shaped(Shape::LowShelf, 1000.0, 12.0, 1.0), true),
    ] {
        let mut r = Rig::new(&[start], on);
        let dy = r.dy(12.0, 9.837837219238281);
        r.drag(0, dy, Modifiers::default());
        assert_eq!(r.p(0).q, 1.0, "{start:?} on {on}");
        assert!(!r.begun[0].contains(&id(r.b(0), BandParam::Q)));
        r.wheel(0, 1.0, Modifiers::default());
        assert!((r.p(0).gain_db - 9.837837219238281).abs() < 1e-9);
        r.wheel(0, 1.0, mods(false, true));
        assert!((r.p(0).q / NOTCH_UP - 1.0).abs() < 1e-12);
        r.eq.select_only(r.b(0));
        r.knob_to(KnobId::Q, q::q_to_normalized(4.0));
        r.knob_to(KnobId::Gain, gain::db_to_normalized(3.0));
        assert!((r.p(0).q - 4.0).abs() < 1e-9);
        assert!((r.p(0).gain_db - 3.0).abs() < 1e-9);
        assert_eq!(r.calls_on(id(r.b(0), BandParam::Gain)), 4, "{start:?}");
        r.mock.assert_bracketed();
    }
}

/// The parameter box's value drag and wheel couple as the knobs: a gain drag moves Q from the
/// press, a Q notch moves the gain; both begin Gain and Q.
// SauceEQ's own rule (no trace; T-b).
#[test]
fn g3_box_drag_and_wheel_couple() {
    let mut r = Rig::new(&[bell(12.0, 1.0)], true);
    let b = r.b(0);
    let mut e = Edit::default();
    let to = gain::db_to_normalized(9.837837219238281) - gain::db_to_normalized(12.0);
    for (delta, first) in [(to / 2.0, true), (to / 2.0, false)] {
        let actions = edit::drag(&mut e, &r.eq, &r.layout, (b, Field::Gain), delta, first);
        r.run(&actions);
    }
    let actions = edit::close(&mut e);
    r.run(&actions);
    assert!((r.p(0).gain_db - 9.837837219238281).abs() < 1e-9);
    assert_h(r.p(0).q, 0.4913545250892639, "drag-m40 by the box");

    let before = r.p(0);
    let actions = edit::wheel(&r.eq, &r.layout, (b, Field::Q), 1.0, false);
    r.run(&actions);
    let p = r.p(0);
    assert!(p.q > before.q);
    assert_eq!(p.gain_db, gain_after_q(before.gain_db, before.q, p.q));
    let both = vec![id(b, BandParam::Gain), id(b, BandParam::Q)];
    assert_eq!(r.begun, vec![both.clone(), both]);
    r.mock.assert_bracketed();
}

/// A group: each Bell couples from its own press values and its own new gain; a Low Shelf in it
/// takes nothing, also when it is the pressed dot (the gear dims, the Bell still couples).
// SauceEQ's own rule (no trace; T-f).
#[test]
fn g3_group_each_bell_from_its_own_press() {
    let shelf = shaped(Shape::LowShelf, 200.0, 6.0, 1.0);
    let other = shaped(Shape::Bell, 4000.0, 6.0, 2.0);
    let mut r = Rig::new(&[bell(12.0, 1.0), other, shelf], true);
    let (b1, b2, b3) = (r.b(0), r.b(1), r.b(2));
    r.eq.select_only(b1);
    r.eq.toggle_select(b2);
    r.eq.toggle_select(b3);
    let dy = r.dy(12.0, 10.91891860961914);
    r.drag(0, dy, Modifiers::default());
    assert_h(r.p(0).q, 0.4956129789352417, "the pressed Bell");
    let (p2, p3) = (r.p(1), r.p(2));
    assert!((p2.gain_db - 6.0 * 10.91891860961914 / 12.0).abs() < 1e-9);
    assert_eq!(p2.q, q_after_gain(6.0, 2.0, p2.gain_db));
    assert_eq!(p3.q, 1.0, "the shelf keeps its Q");
    for b in [b1, b2] {
        assert!(r.begun[0].contains(&id(b, BandParam::Q)));
    }
    assert!(!r.begun[0].contains(&id(b3, BandParam::Q)));

    // The shelf pressed: the Bells still couple.
    let before = (r.p(0), r.p(1));
    let dy = r.dy(r.p(2).gain_db, r.p(2).gain_db + 2.0);
    r.drag(2, dy, Modifiers::default());
    for (i, was) in [(0, before.0), (1, before.1)] {
        let p = r.p(i);
        assert!(p.gain_db > was.gain_db);
        assert_eq!(p.q, q_after_gain(was.gain_db, was.q, p.gain_db), "band {i}");
    }
    assert_eq!(r.p(2).q, 1.0);
    r.mock.assert_bracketed();
}

/// A curve-press creation drag couples from 0 dB: the new Bell's Q follows its gain
/// (`-g0-q1`'s law); a click creation (background, double-click on the curve) does not: it
/// creates exactly what it creates with Proportional Q off.
// SauceEQ's own rules (no trace; T-e).
#[test]
fn g3_creation_drag_couples_and_click_creation_does_not() {
    let none = Modifiers::default();
    let created = |on: bool| {
        let mut r = Rig::new(&[], on);
        let start = Point::new(r.layout.x_of_freq(1000.0), r.layout.y_of_db(0.0));
        let dy = r.dy(0.0, -2.1621627807617188);
        r.press = start;
        r.send(InputEvent::Press {
            button: Button::Left,
            pos: start,
            mods: none,
            clicks: 1,
            t_ms: 1,
        });
        r.to((0.0, 40.0), none);
        r.to((0.0, dy), none);
        r.release(none);
        r.mock.assert_bracketed();
        let used = r.eq.used_bands();
        assert_eq!(used.len(), 1, "on {on}: one band created");
        r.eq.snapshot.band(used[0]).params
    };
    // Off, the created band keeps the Q it was created with.
    let (off, on) = (created(false), created(true));
    assert_eq!(on.shape, Shape::Bell, "the curve zone at 1 kHz");
    assert!((on.gain_db + 2.1621627807617188).abs() < 1e-9);
    assert_eq!(on.gain_db, off.gain_db);
    assert_eq!(on.q, q_after_gain(0.0, off.q, on.gain_db));
    assert_ne!(on.q, off.q);

    let clicks = |on: bool, double: bool| {
        let mut r = Rig::new(&[], on);
        let (x, db) = if double { (1000.0, 0.0) } else { (300.0, -9.0) };
        let pos = Point::new(r.layout.x_of_freq(x), r.layout.y_of_db(db));
        let presses = if double { 2 } else { 1 };
        for (clicks, t_ms) in [(1, 10), (2, 90)].into_iter().take(presses) {
            let button = Button::Left;
            r.send(InputEvent::Press {
                button,
                pos,
                mods: none,
                clicks,
                t_ms,
            });
            r.send(InputEvent::Release {
                button,
                pos,
                mods: none,
            });
        }
        let used = r.eq.used_bands();
        assert!(!used.is_empty(), "double {double}: a band created");
        let params = used.iter().map(|&b| r.eq.snapshot.band(b).params);
        params.collect::<Vec<_>>()
    };
    for double in [false, true] {
        assert_eq!(
            clicks(true, double),
            clicks(false, double),
            "double {double}"
        );
    }
}

/// The app: a coupled dot drag, a coupled knob notch and a burst of coupled dot notches are each
/// one undo state — one Undo restores both values, bit for bit.
#[test]
fn g3_one_undo_restores_both() {
    let mut eq = EqState::default();
    eq.snapshot.display_range = DisplayRange::Db30;
    let b = eq.create_band(bell(12.0, 1.0)).expect("a band");
    let mock = MockBackend::new(eq.snapshot.clone());
    let mut app = SauceApp::with_regions(Arc::new(mock.clone()), &Regions::PRODUCT);
    app.state_mut().gain_q = true;
    let layout = product_layout(DisplayRange::Db30);
    let size = iced::Size::new(1187.0, 712.0);
    let band = |app: &SauceApp| app.state().snapshot.band(b).params;
    let send = |app: &mut SauceApp, event| {
        app.update(Message::Interaction { event, size });
    };
    let undo = |app: &mut SauceApp| {
        app.update(Message::Undo);
    };
    let none = Modifiers::default();
    let start = band(&app);

    // The dot drag.
    let at = node_pos(&start, &layout);
    let dy = layout.y_of_db(10.91891860961914) - layout.y_of_db(12.0);
    let (button, mods) = (Button::Left, none);
    send(
        &mut app,
        InputEvent::Press {
            button,
            pos: at,
            mods,
            clicks: 1,
            t_ms: 1,
        },
    );
    for (y, t_ms) in [(at.y + 40.0, 2), (at.y + dy, 3)] {
        let pos = Point::new(at.x, y);
        send(&mut app, InputEvent::Move { pos, mods, t_ms });
    }
    let pos = Point::new(at.x, at.y + dy);
    send(&mut app, InputEvent::Release { button, pos, mods });
    assert_h(band(&app).q, 0.4956129789352417, "drag-m20 in the app");
    undo(&mut app);
    assert_eq!(band(&app), start, "one Undo: gain and Q");

    // The GAIN knob's notch.
    app.state_mut().select_only(b);
    let v = gain::db_to_normalized(12.200004577636719);
    for action in [
        KnobAction::BeginEdit,
        KnobAction::Set(v),
        KnobAction::EndEdit,
    ] {
        let knob = KnobId::Gain;
        app.update(Message::Panel { knob, action, size });
    }
    assert_h(band(&app).q, 0.500825047492981, "knob-notch-up in the app");
    undo(&mut app);
    assert_eq!(band(&app), start, "one Undo: gain and Q");

    // A burst: two dot notches 100 ms apart.
    for t_ms in [5000, 5100] {
        let pos = node_pos(&band(&app), &layout);
        send(
            &mut app,
            InputEvent::Scroll {
                pos,
                notches: 1.0,
                mods,
                t_ms,
            },
        );
    }
    let after = band(&app);
    assert!(after.q < 0.95 && after.gain_db < 12.0, "{after:?}");
    undo(&mut app);
    assert_eq!(band(&app), start, "one Undo for the burst");
    mock.assert_bracketed();
    assert!(mock.read_all().bands[0].used);
}
