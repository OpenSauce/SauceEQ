//! #13 P4c through the app: the "100%" text in the bar drags Depth — 1 % per px, Shift fine,
//! clamped to 0 … 200 % in what is sent, Ctrl+press back to 100 %, a plain click still the
//! output panel's toggle — one host gesture and one undo state per drag
//! (the orchestrator's call 4; review C22). Every point is the product rig's
//! layout ([`bar_point`]); the values are the call's literals.

use std::time::Instant;

use iced::keyboard::{self, Modifiers};
use iced::{Event, Point};

use super::hoverpanel::{Clock, alpha, click};
use super::{Rig, bar_point, past_double_click_window};
use crate::app::Message;
use crate::backend::{Call, EqSnapshot, OutputParam, ParamId, ParamValue};
use crate::bar::OutputEvent;
use crate::bar::layout::{Content, Readout};
use crate::bar::output::Step;
use crate::hoverpanel::{Control, Input, Which};
use crate::scenes::REFERENCE_SIZE;

const SCALE: ParamId = ParamId::Output(OutputParam::GainScale);
const GAIN: ParamId = ParamId::Output(OutputParam::Gain);

/// "100%"'s hit-rect centre on `rig`'s layout.
fn scale_at(rig: &Rig) -> (f32, f32) {
    bar_point(rig, Content::Readout(Readout::GainScale))
}

/// The output-gain text's hit-rect centre on `rig`'s layout.
fn gain_at(rig: &Rig) -> (f32, f32) {
    bar_point(rig, Content::Readout(Readout::OutputGain))
}

/// The app's Depth.
fn depth(rig: &Rig) -> f64 {
    rig.app.state().snapshot.output.gain_scale
}

/// The app's undo states.
fn states(rig: &Rig) -> usize {
    rig.app.state().undo.past.len()
}

fn modifiers(rig: &mut Rig, m: Modifiers) {
    rig.send_event(Event::Keyboard(keyboard::Event::ModifiersChanged(m)));
}

#[track_caller]
fn near(got: f64, want: f64) {
    assert!((got - want).abs() < 1e-9, "got {got}, want {want}");
}

/// The host calls on `id`, in order.
fn calls_on(rig: &Rig, id: ParamId) -> Vec<Call> {
    let on = |c: &Call| matches!(*c, Call::Begin(p) | Call::Set(p, _) | Call::End(p) if p == id);
    rig.mock.calls().into_iter().filter(on).collect()
}

/// `calls` are one gesture on `id`: `Begin`, at least one `Set`, `End`; the last value set.
#[track_caller]
fn one_gesture(calls: &[Call], id: ParamId) -> f64 {
    assert!(calls.len() >= 3, "{calls:?}");
    assert_eq!(calls[0], Call::Begin(id), "{calls:?}");
    assert_eq!(calls[calls.len() - 1], Call::End(id), "{calls:?}");
    let mut last = None;
    for c in &calls[1..calls.len() - 1] {
        match *c {
            Call::Set(p, ParamValue::Float(v)) if p == id => last = Some(v),
            _ => panic!("not a value of {id:?} inside the gesture: {calls:?}"),
        }
    }
    last.expect("a value")
}

/// Press on "100%", drag `px` up (in two moves), release.
fn drag_up(rig: &mut Rig, px: f32) {
    let (x, y) = scale_at(rig);
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - px / 2.0);
    rig.move_to(x, y - px);
    rig.release();
}

#[test]
fn i13_gain_scale_zone_drag_is_one_gesture_one_undo_state() {
    let mut rig = Rig::product();
    rig.mock.clear_calls();
    drag_up(&mut rig, 20.0);
    near(depth(&rig), 1.2);
    near(one_gesture(&calls_on(&rig, SCALE), SCALE), 1.2);
    assert_eq!(calls_on(&rig, GAIN), [], "the output gain is never moved");
    assert_eq!(rig.app.state().snapshot.output.gain_db, 0.0);
    rig.mock.assert_bracketed();
    assert_eq!(states(&rig), 1, "one undo state");
    rig.app.update(Message::Undo);
    assert_eq!(depth(&rig), 1.0, "one Undo returns the start value");
    assert_eq!(states(&rig), 0);

    // Shift held from the press: 0.001 per px, 20 px → 102 %.
    rig.mock.clear_calls();
    modifiers(&mut rig, Modifiers::SHIFT);
    drag_up(&mut rig, 20.0);
    modifiers(&mut rig, Modifiers::empty());
    near(depth(&rig), 1.02);
    near(one_gesture(&calls_on(&rig, SCALE), SCALE), 1.02);
    rig.mock.assert_bracketed();
    assert_eq!(states(&rig), 1, "one undo state");
}

// The gain's drag never moves Depth.
#[test]
fn the_gain_drag_never_moves_depth() {
    let mut rig = Rig::product();
    rig.mock.clear_calls();
    let (x, y) = gain_at(&rig);
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 20.0);
    rig.release();
    near(rig.app.state().snapshot.output.gain_db, 2.0);
    assert_eq!(calls_on(&rig, SCALE), [], "Depth is never moved");
    assert_eq!(depth(&rig), 1.0);
    assert_eq!(states(&rig), 1);
    rig.mock.assert_bracketed();
}

#[test]
fn i13_gain_scale_zone_ctrl_press_resets_to_100() {
    let mut snapshot = EqSnapshot::default();
    snapshot.output.gain_scale = 1.5;
    let mut rig = Rig::product_with(snapshot);
    assert_eq!(depth(&rig), 1.5);
    let (x, y) = scale_at(&rig);
    rig.move_to(x, y);
    modifiers(&mut rig, Modifiers::COMMAND);
    rig.mock.clear_calls();
    rig.press();
    let reset = [
        Call::Begin(SCALE),
        Call::Set(SCALE, ParamValue::Float(1.0)),
        Call::End(SCALE),
    ];
    assert_eq!(rig.mock.calls(), reset, "begin, 100 %, end");
    assert_eq!(depth(&rig), 1.0);
    assert_eq!(states(&rig), 1, "one undo state");
    rig.move_to(x, y - 30.0);
    rig.release();
    assert_eq!(
        rig.mock.calls(),
        reset,
        "its moves and release step nothing"
    );
    // Already at 100 %: nothing at all.
    rig.move_to(x, y);
    rig.press();
    rig.release();
    assert_eq!(rig.mock.calls(), reset, "nothing when already there");
    assert_eq!(states(&rig), 1);
    modifiers(&mut rig, Modifiers::empty());
    rig.app.update(Message::Undo);
    assert_eq!(depth(&rig), 1.5, "one Undo returns the start value");
}

#[test]
fn a_click_on_100_still_toggles_the_panel() {
    let mut rig = Rig::product();
    let (x, y) = scale_at(&rig);
    rig.move_to(x, y);
    rig.mock.clear_calls();
    rig.press();
    rig.release();
    assert!(rig.app.hover.panels().sticky(Which::Output), "opened");
    // A separate press, not the second of a double-click (which opens Depth's field).
    past_double_click_window();
    // A press moved under the threshold (2 px) and released is still the click.
    rig.press();
    rig.move_to(x, y - 2.0);
    rig.release();
    assert!(!rig.app.hover.panels().sticky(Which::Output), "closed");
    assert_eq!(rig.mock.calls(), [], "no host call");
    assert_eq!((depth(&rig), states(&rig)), (1.0, 0));
}

// The clamp is on what is sent: 250 px up is 200 %; back down 60 px (190 px up, 290 %
// unclamped) still 200 %; back down to 90 px up 190 % — the overshoot comes back.
#[test]
fn i13_gain_scale_zone_clamps_and_the_overshoot_comes_back() {
    let mut rig = Rig::product();
    let (x, y) = scale_at(&rig);
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 250.0);
    near(depth(&rig), 2.0);
    rig.move_to(x, y - 190.0);
    near(depth(&rig), 2.0);
    rig.move_to(x, y - 90.0);
    near(depth(&rig), 1.9);
    rig.release();
    assert_eq!(states(&rig), 1, "one undo state");
    rig.mock.assert_bracketed();
}

#[test]
fn a_lost_release_on_100_is_ended_by_the_next_press() {
    let mut rig = Rig::product();
    let (x, y) = scale_at(&rig);
    let (gx, _) = gain_at(&rig);
    rig.move_to(x, y);
    rig.mock.clear_calls();
    rig.press();
    rig.move_to(x, y - 4.0);
    near(depth(&rig), 1.04);
    // The release is lost; the pointer goes on to the gain text and presses there.
    rig.move_to(gx, y - 4.0);
    rig.press();
    near(one_gesture(&calls_on(&rig, SCALE), SCALE), 1.04);
    rig.mock.assert_bracketed();
    assert_eq!(states(&rig), 1, "one undo state");
    rig.release();
    assert_eq!(calls_on(&rig, GAIN), [], "the new press only clicked");

    // Lost again, then a Ctrl press on "100%": the drag ends, then the reset (its own state).
    rig.mock.clear_calls();
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 4.0);
    near(depth(&rig), 1.08);
    modifiers(&mut rig, Modifiers::COMMAND);
    rig.press();
    let calls = calls_on(&rig, SCALE);
    assert_eq!(calls.len(), 6, "{calls:?}");
    near(one_gesture(&calls[..3], SCALE), 1.08);
    assert_eq!(one_gesture(&calls[3..], SCALE), 1.0);
    rig.mock.assert_bracketed();
    assert_eq!(states(&rig), 3, "the drag's state, then the reset's");
    rig.release();
    modifiers(&mut rig, Modifiers::empty());
    assert_eq!(depth(&rig), 1.0);
}

// ---- Review conditions of P4c (its review, lines 10 – 33) ------------------------------------

/// `calls` (all on `id`) as whole gestures in order — each `Begin`, at least one `Set`, `End`;
/// never a `Begin` or an `End` inside one, never an `End` without its `Begin` — and the last
/// value of each.
#[track_caller]
fn gestures(calls: &[Call], id: ParamId) -> Vec<f64> {
    let mut values = Vec::new();
    let mut from = 0;
    while from < calls.len() {
        let Some(k) = calls[from..].iter().position(|c| *c == Call::End(id)) else {
            panic!("a gesture left open: {calls:?}");
        };
        values.push(one_gesture(&calls[from..=from + k], id));
        from += k + 1;
    }
    values
}

/// The product rig with the output drawer opened by a click on "100%" (its trigger), at rest,
/// the calls cleared.
fn rig_drawer() -> Rig {
    let mut rig = Rig::product();
    let mut clock = Clock::start(&mut rig);
    let trigger = scale_at(&rig);
    click(&mut rig, trigger);
    clock.to(&mut rig, 20);
    assert_eq!(alpha(&rig, Which::Output), Some(1.0), "the drawer open");
    rig.mock.clear_calls();
    // The next press on "100%" is a fresh one, not the second of a double-click (which opens
    // Depth's field).
    past_double_click_window();
    rig
}

/// The drawer's Depth slider centre on the rig (the drawer's layout through the rig's regions).
fn slider_at(rig: &Rig) -> (f32, f32) {
    let r = Control::Depth
        .rect(rig.app.regions(), REFERENCE_SIZE)
        .expect("the Depth slider");
    (r.center_x(), r.center_y())
}

/// The slider's release delivered late, as the drawer would send it (`Input::Release` on Depth).
fn late_slider_release(rig: &mut Rig) {
    let (x, y) = slider_at(rig);
    rig.app.update(Message::Drawer(Input::Release {
        control: Control::Depth,
        on: Some(Control::Depth),
        at: Instant::now(),
        pos: Some(Point::new(x, y)),
    }));
}

/// The bar's Depth drag's value and end delivered late (`OutputEvent::Depth`).
fn late_bar_drag(rig: &mut Rig) {
    rig.app
        .update(Message::Output(OutputEvent::Depth(Step::To(0.3))));
    rig.app
        .update(Message::Output(OutputEvent::Depth(Step::End)));
}

/// What every case ends with: bracketed, nothing on the output gain, the two gestures on Depth
/// with their last values `want`, two undo states; one Undo takes back only the second
/// source's state (Depth back to the first's last value).
#[track_caller]
fn two_sources_closed_once(rig: &mut Rig, want: [f64; 2]) {
    rig.mock.assert_bracketed();
    assert_eq!(calls_on(rig, GAIN), [], "the output gain never moved");
    let got = gestures(&calls_on(rig, SCALE), SCALE);
    assert_eq!(
        got.len(),
        2,
        "one gesture per source: {:?}",
        rig.mock.calls()
    );
    near(got[0], want[0]);
    near(got[1], want[1]);
    near(depth(rig), want[1]);
    assert_eq!(states(rig), 2, "one undo state per source");
    rig.app.update(Message::Undo);
    near(depth(rig), want[0]);
    assert_eq!(states(rig), 1, "the first source's state kept");
}

/// The slider's law: 200 % over its 101 px groove, per px past its 3 px threshold (answer 4).
const SLIDER_PER_PX: f64 = 2.0 / 101.0;

/// The slider pressed and dragged 10 px right, its release lost; the pointer on to "100%" (the
/// held slider follows it there). The Depth there.
fn slider_held_then_on_to_100(rig: &mut Rig) -> f64 {
    let ((sx, sy), (x, y)) = (slider_at(rig), scale_at(rig));
    rig.move_to(sx, sy);
    rig.press();
    rig.move_to(sx + 10.0, sy);
    near(depth(rig), 1.0 + 10.0 * SLIDER_PER_PX);
    rig.move_to(x, y);
    depth(rig)
}

/// "100%" pressed and dragged 20 px up (120 %), its release lost; the pointer on to the slider
/// (the bar's drag follows it there). The Depth there.
fn bar_held_then_on_to_the_slider(rig: &mut Rig) -> f64 {
    let ((sx, sy), (x, y)) = (slider_at(rig), scale_at(rig));
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 20.0);
    near(depth(rig), 1.2);
    rig.move_to(sx, sy);
    depth(rig)
}

/// From the slider's centre: press, 10 px right, the bar's late value and end, 20 px right,
/// release, the bar's late value and end again.
fn slider_drag_with_late_bar_messages(rig: &mut Rig) {
    let (sx, sy) = slider_at(rig);
    rig.press();
    rig.move_to(sx + 10.0, sy);
    late_bar_drag(rig);
    rig.move_to(sx + 20.0, sy);
    rig.release();
    late_bar_drag(rig);
}

/// Review P4c Major: both Depth sources — the bar's "100%" (`Owner::Bar`) and the drawer's slider
/// (`Owner::OutputPanel`) — on the one `GainScale` parameter, through the rig; the first source's
/// late messages come while the second's drag is held and again after it. "100%": 1 % per px
/// (call 4). Cases (b) and (d) as the drawer's rule M1 gives them (`hoverpanel/layer.rs`: the
/// first left press after a press that passed beneath lost its release passes beneath too,
/// wherever it lands — over the drawer included — and ends the bar's drag there). M1 is kept
/// (session 60): the press that ends a lost drag acts on nothing else, the next one is the
/// slider's own.
#[test]
fn depth_from_the_bar_and_the_slider_never_leave_a_gesture_open() {
    // (a) The slider's release lost; "100%" pressed (the drawer cancels the slider, C2), dragged
    // 20 px up, released; the slider's release comes late, mid-drag and after.
    let mut rig = rig_drawer();
    let (x, y) = scale_at(&rig);
    let held = slider_held_then_on_to_100(&mut rig);
    rig.press();
    rig.move_to(x, y - 10.0);
    late_slider_release(&mut rig);
    rig.move_to(x, y - 20.0);
    rig.release();
    late_slider_release(&mut rig);
    two_sources_closed_once(&mut rig, [held, (held + 0.2).clamp(0.0, 2.0)]);

    // (b, M1) The bar's release lost; the first press on the slider passes beneath and ends the
    // bar's drag (the slider moves nothing), its release frees the drawer; then a slider drag of
    // 20 px with the bar's late value and end.
    let mut rig = rig_drawer();
    let held = bar_held_then_on_to_the_slider(&mut rig);
    rig.press();
    assert_eq!(
        gestures(&calls_on(&rig, SCALE), SCALE),
        [held],
        "the bar's ended"
    );
    rig.release();
    assert_eq!(
        states(&rig),
        1,
        "the passed press and its release push nothing"
    );
    slider_drag_with_late_bar_messages(&mut rig);
    let slid = (held + 20.0 * SLIDER_PER_PX).clamp(0.0, 2.0);
    two_sources_closed_once(&mut rig, [held, slid]);

    // (c) The slider held mid-drag (Depth ≠ 100 %); Ctrl+press on "100%": the slider's gesture
    // closed, then the reset as its own gesture; the slider's release comes late.
    let mut rig = rig_drawer();
    let held = slider_held_then_on_to_100(&mut rig);
    assert!((held - 1.0).abs() > 1e-6, "Depth off 100 %: {held}");
    modifiers(&mut rig, Modifiers::COMMAND);
    rig.press();
    rig.release();
    modifiers(&mut rig, Modifiers::empty());
    late_slider_release(&mut rig);
    two_sources_closed_once(&mut rig, [held, 1.0]);

    // (d, M1) A "100%" drag held; the first Ctrl+press on the slider passes beneath and ends the
    // bar's drag, its release frees the drawer; the next Ctrl+press on the slider resets Depth
    // as its own gesture; the bar's late value and end.
    let mut rig = rig_drawer();
    let held = bar_held_then_on_to_the_slider(&mut rig);
    assert!((held - 1.0).abs() > 1e-6, "Depth off 100 %: {held}");
    modifiers(&mut rig, Modifiers::COMMAND);
    rig.press();
    assert_eq!(
        gestures(&calls_on(&rig, SCALE), SCALE),
        [held],
        "the bar's ended"
    );
    rig.release();
    rig.press();
    rig.release();
    modifiers(&mut rig, Modifiers::empty());
    late_bar_drag(&mut rig);
    two_sources_closed_once(&mut rig, [held, 1.0]);
}

/// Review P4c Minor: a drag on one text whose release is lost, then Ctrl+press on the **other**
/// text with its value already at its reset — the lost drag is ended (one gesture on its own
/// parameter) and the other parameter gets no call: the gain's drag (20 px up, 0.1 dB per px:
/// +2.0 dB) then "100%" at 100 %; the mirror, a Depth drag (20 px up: 120 %) then the gain text
/// at 0 dB.
#[test]
fn a_lost_drag_is_ended_by_a_ctrl_press_on_the_other_text_at_its_reset() {
    for (from, to, want) in [(GAIN, SCALE, 2.0), (SCALE, GAIN, 1.2)] {
        let mut rig = Rig::product();
        let at = |rig: &Rig, p: ParamId| {
            if p == GAIN {
                gain_at(rig)
            } else {
                scale_at(rig)
            }
        };
        let ((fx, fy), (tx, _)) = (at(&rig, from), at(&rig, to));
        rig.mock.clear_calls();
        rig.move_to(fx, fy);
        rig.press();
        rig.move_to(fx, fy - 10.0);
        rig.move_to(fx, fy - 20.0);
        // The release is lost; the pointer goes on along the row to the other text.
        rig.move_to(tx, fy - 20.0);
        modifiers(&mut rig, Modifiers::COMMAND);
        rig.press();
        let calls = rig.mock.calls();
        near(one_gesture(&calls, from), want);
        assert_eq!(calls_on(&rig, to), [], "{to:?} at its reset: no call");
        rig.mock.assert_bracketed();
        assert_eq!(states(&rig), 1, "{from:?}: the drag's state only");
        rig.release();
        modifiers(&mut rig, Modifiers::empty());
        assert_eq!(
            rig.mock.calls(),
            calls,
            "the Ctrl press's release sends nothing"
        );
        rig.app.update(Message::Undo);
        let o = &rig.app.state().snapshot.output;
        assert_eq!(
            (o.gain_db, o.gain_scale),
            (0.0, 1.0),
            "Undo: the drag taken back"
        );
    }

    // The same through the app's messages alone, where the bar widget's own next-press end does
    // not come first: the `Reset` of the other text ends the lost drag itself (`on_bar_output`
    // ends both bar parameters before the reset) — begin, the value, end on the dragged one.
    let drags = [
        (
            OutputEvent::DragStart(2.0),
            OutputEvent::Depth(Step::Reset),
            GAIN,
        ),
        (
            OutputEvent::Depth(Step::Start(1.2)),
            OutputEvent::Reset,
            SCALE,
        ),
    ];
    for (start, reset, id) in drags {
        let mut rig = Rig::product();
        rig.app.update(Message::Output(start));
        rig.app.update(Message::Output(reset));
        let v = if id == GAIN { 2.0 } else { 1.2 };
        let whole = [
            Call::Begin(id),
            Call::Set(id, ParamValue::Float(v)),
            Call::End(id),
        ];
        assert_eq!(
            rig.mock.calls(),
            whole,
            "{id:?}: ended by the other's reset"
        );
        assert_eq!(states(&rig), 1);
        rig.mock.assert_bracketed();
    }
}
