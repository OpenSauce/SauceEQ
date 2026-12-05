//! The analyzer drawer's controls through the app (#12; parts P2a / P2b): Pre, Post and
//! Freeze, the setting rows and their lists — each change one undo state, saved with the
//! session.
//!
//! P2a: Pre / Post / Freeze through real events on the product rig (the drawer open by a click
//! on its trigger), and Freeze's timing through `Message::Drawer` with chosen instants (the
//! review's C12: never a sleep). The wells' look by pixel samples against the design's palette
//! roles (the wells, Freeze and the pointed-at / pressed states), each drawn on the first frame
//! after its event (a change is drawn at once, no fade).

use std::time::{Duration, Instant};

use iced::keyboard::Modifiers;
use iced::{Color, Rectangle};

use super::hoverpanel::{Clock, alpha, click};
use super::*;
use crate::app::Message;
use crate::backend::AnalyzerParam;
use crate::chrome::draw::mix;
use crate::hoverpanel::controls::Setting;
use crate::hoverpanel::layer::trigger_rect;
use crate::hoverpanel::{Control, Input, Which};
use crate::panel::PanelButton;

const LEFT: mouse::Button = mouse::Button::Left;
const PRE: ParamId = ParamId::Analyzer(AnalyzerParam::Pre);
const POST: ParamId = ParamId::Analyzer(AnalyzerParam::Post);
const FREEZE: ParamId = ParamId::Analyzer(AnalyzerParam::Freeze);

/// `rig` with the analyzer drawer open by a click on its trigger, at rest.
fn open(mut rig: Rig) -> Rig {
    let mut c = Clock::start(&mut rig);
    let r = trigger_rect(Which::Analyzer, rig.app.regions(), REFERENCE_SIZE);
    click(&mut rig, (r.center_x(), r.center_y()));
    c.to(&mut rig, 20);
    assert_eq!(alpha(&rig, Which::Analyzer), Some(1.0), "open");
    rig
}

/// `control`'s well on the rig, through the product's layout.
fn well(rig: &Rig, control: Control) -> Rectangle {
    control
        .rect(rig.app.regions(), REFERENCE_SIZE)
        .expect("a drawer control")
}

/// The centre of `control`'s well.
fn on(rig: &Rig, control: Control) -> (f32, f32) {
    let r = well(rig, control);
    (r.center_x(), r.center_y())
}

/// A click on `control`'s well.
fn click_on(rig: &mut Rig, control: Control) {
    let at = on(rig, control);
    click(rig, at);
}

fn analyzer(rig: &Rig) -> (bool, bool, bool) {
    let a = &rig.app.state().snapshot.analyzer;
    (a.pre, a.post, a.freeze)
}

fn bar_text(rig: &Rig) -> &'static str {
    rig.app.bar_look().sources.text()
}

/// The Begin / Set / End calls on `p`, in order (`'b'`, `'s'`, `'e'`).
fn calls_on(rig: &Rig, p: ParamId) -> String {
    call_kinds(rig)
        .into_iter()
        .filter(|&(q, _)| q == p)
        .map(|(_, k)| k)
        .collect()
}

/// The Set values sent for `p`.
fn sets_of(rig: &Rig, p: ParamId) -> Vec<ParamValue> {
    let set = |c: &Call| match *c {
        Call::Set(q, v) if q == p => Some(v),
        _ => None,
    };
    rig.mock.calls().iter().filter_map(set).collect()
}

fn send(rig: &mut Rig, input: Input) {
    rig.app.update(Message::Drawer(input));
}

fn press_freeze(rig: &mut Rig, at: Instant) {
    let pos = Point::ORIGIN;
    let mods = Modifiers::empty();
    let (control, lost) = (Control::Freeze, None);
    send(
        rig,
        Input::Press {
            control,
            lost,
            at,
            pos,
            mods,
        },
    );
}

fn release_freeze(rig: &mut Rig, at: Instant, on: Option<Control>) {
    let control = Control::Freeze;
    let pos = None;
    send(
        rig,
        Input::Release {
            control,
            on,
            at,
            pos,
        },
    );
}

fn ms(t0: Instant, n: u64) -> Instant {
    t0 + Duration::from_millis(n)
}

/// A rig whose snapshot has Freeze `freeze`.
fn rig_with_freeze(freeze: bool) -> Rig {
    let mut snapshot = EqSnapshot::default();
    snapshot.analyzer.freeze = freeze;
    Rig::product_with(snapshot)
}

// #12: Pre and Post are clicks, one undo state each, bracketed, the bar naming the sources —
// "Off" with none.
#[test]
fn i12_pre_and_post_toggle_one_undo_state_each() {
    let mut rig = open(Rig::product());
    assert_eq!(analyzer(&rig), (true, true, false), "fresh: both on");
    assert_eq!(bar_text(&rig), "Pre+Post");
    // A press alone changes nothing (a click control).
    let (x, y) = on(&rig, Control::Pre);
    rig.move_to(x, y);
    rig.press();
    assert_eq!(analyzer(&rig), (true, true, false), "on the press: nothing");
    rig.release();
    assert_eq!(analyzer(&rig), (false, true, false), "Pre off");
    assert_eq!((bar_text(&rig), undo_depth(&rig)), ("Post", 1));
    click_on(&mut rig, Control::Post);
    assert_eq!(analyzer(&rig), (false, false, false), "Post off");
    assert_eq!((bar_text(&rig), undo_depth(&rig)), ("Off", 2));
    click_on(&mut rig, Control::Pre);
    assert_eq!((bar_text(&rig), undo_depth(&rig)), ("Pre", 3));
    // Saved through the backend, each a bracketed gesture of its own.
    assert_eq!(calls_on(&rig, PRE), "bsebse");
    assert_eq!(calls_on(&rig, POST), "bse");
    let (off, on_) = (ParamValue::Bool(false), ParamValue::Bool(true));
    assert_eq!(sets_of(&rig, PRE), vec![off, on_]);
    rig.mock.assert_bracketed();
    // Each is one undo step.
    for (depth, text) in [(2, "Off"), (1, "Post"), (0, "Pre+Post")] {
        rig.app.update(Message::Undo);
        assert_eq!((undo_depth(&rig), bar_text(&rig)), (depth, text));
    }
    // A press on Pre released off it is no click.
    let (x, y) = on(&rig, Control::Pre);
    rig.move_to(x, y);
    rig.press();
    let (px, py) = on(&rig, Control::Post);
    rig.move_to(px, py);
    rig.release();
    assert_eq!(analyzer(&rig), (true, true, false), "released on Post");
}

// #12, H-PANELS 8, C12: a real press on Freeze publishes its press with an instant and turns
// Freeze on at once; its quick release keeps it: one undo state, one bracketed gesture.
#[test]
fn i12_freeze_click_latches_one_undo_state() {
    let mut rig = open(Rig::product());
    let (x, y) = on(&rig, Control::Freeze);
    rig.move_to(x, y);
    let before = Instant::now();
    let seen = rig.send_seen(mouse::Event::ButtonPressed(LEFT));
    let ok = matches!(seen[..], [Message::Drawer(Input::Press { control: Control::Freeze, lost: None, at, .. })]
        if at >= before);
    assert!(ok, "{seen:?}");
    assert_eq!(analyzer(&rig), (true, true, true), "on at the press");
    assert!(rig.app.bar_look().freeze, "the bar's mark at the press");
    assert_eq!(calls_on(&rig, FREEZE), "bs", "the press's gesture open");
    rig.release();
    assert_eq!(analyzer(&rig), (true, true, true), "kept");
    assert_eq!(undo_depth(&rig), 1);
    assert_eq!(calls_on(&rig, FREEZE), "bse");
    rig.mock.assert_bracketed();
    rig.app.update(Message::Undo);
    assert_eq!((analyzer(&rig).2, undo_depth(&rig)), (false, 0), "one step");
    // A second click turns it off: one more state.
    click_on(&mut rig, Control::Freeze);
    click_on(&mut rig, Control::Freeze);
    assert_eq!((analyzer(&rig).2, undo_depth(&rig)), (false, 2));
}

// H-PANELS 8: released 0.50 s after the press, Freeze latches.
#[test]
fn i12_freeze_released_at_500_ms_latches() {
    let mut rig = Rig::product();
    let t0 = Instant::now();
    press_freeze(&mut rig, t0);
    release_freeze(&mut rig, ms(t0, 500), Some(Control::Freeze));
    assert_eq!((analyzer(&rig).2, undo_depth(&rig)), (true, 1));
    assert_eq!(calls_on(&rig, FREEZE), "bse");
}

// H-PANELS 8: released 0.52 s after the press, Freeze was momentary: back off, no undo state,
// the redo history as before the press.
#[test]
fn i12_freeze_released_at_520_ms_is_momentary_no_state() {
    let mut rig = Rig::product();
    click_pre_by_message(&mut rig);
    rig.app.update(Message::Undo);
    let future = rig.app.state().undo.future.len();
    assert_eq!((undo_depth(&rig), future), (0, 1), "one redo step");
    let t0 = Instant::now();
    press_freeze(&mut rig, t0);
    assert!(analyzer(&rig).2, "on while held");
    release_freeze(&mut rig, ms(t0, 520), Some(Control::Freeze));
    assert_eq!((analyzer(&rig).2, undo_depth(&rig)), (false, 0));
    assert_eq!(rig.app.state().undo.future.len(), 1, "redo kept");
    assert_eq!(
        sets_of(&rig, FREEZE),
        vec![ParamValue::Bool(true), ParamValue::Bool(false)]
    );
    assert_eq!(calls_on(&rig, FREEZE), "bsse");
    rig.mock.assert_bracketed();
}

/// A click on Pre as the drawer's messages (press, release on it).
fn click_pre_by_message(rig: &mut Rig) {
    let (at, pos, mods) = (Instant::now(), Point::ORIGIN, Modifiers::empty());
    let (control, lost) = (Control::Pre, None);
    let press = Input::Press {
        control,
        lost,
        at,
        pos,
        mods,
    };
    let (on, pos) = (Some(control), None);
    send(rig, press);
    send(
        rig,
        Input::Release {
            control,
            on,
            at,
            pos,
        },
    );
}

// C14, INFERRED (`freeze::RELEASE_COUNTS_ANYWHERE`): Freeze's release counts by its time wherever
// it lands — off every control, on another control.
#[test]
fn i12_freeze_release_counts_by_time_wherever_it_lands() {
    const _: () = assert!(crate::hoverpanel::analyzer::freeze::RELEASE_COUNTS_ANYWHERE);
    let mut rig = Rig::product();
    let t0 = Instant::now();
    press_freeze(&mut rig, t0);
    release_freeze(&mut rig, ms(t0, 100), None);
    assert_eq!((analyzer(&rig).2, undo_depth(&rig)), (true, 1), "off: kept");
    // Call 1: from on, any release turns it off (one state).
    press_freeze(&mut rig, t0);
    release_freeze(&mut rig, ms(t0, 300), Some(Control::Pre));
    assert_eq!(
        (analyzer(&rig).2, undo_depth(&rig)),
        (false, 2),
        "from on: off at any release"
    );
    press_freeze(&mut rig, t0);
    release_freeze(&mut rig, ms(t0, 900), None);
    assert_eq!(
        (analyzer(&rig).2, undo_depth(&rig)),
        (false, 2),
        "off, long: momentary"
    );
    press_freeze(&mut rig, t0);
    release_freeze(&mut rig, ms(t0, 300), Some(Control::Pre));
    assert_eq!(
        (analyzer(&rig).2, undo_depth(&rig)),
        (true, 3),
        "from off, on Pre: kept"
    );
    assert!(analyzer(&rig).0, "Pre untouched");
}

// LC-H-PANELS2 facts 1, call 1 (`freeze::FROM_ON_ANY_RELEASE_TURNS_OFF`): from on, the press
// changes nothing (its gesture open, no state); every release turns Freeze off with one undo
// state, whatever its length and wherever it lands.
#[test]
fn i12_freeze_from_on_stays_on_while_held_and_any_release_turns_it_off() {
    let mut rig = rig_with_freeze(true);
    let t0 = Instant::now();
    press_freeze(&mut rig, t0);
    assert_eq!((analyzer(&rig).2, undo_depth(&rig)), (true, 0), "held: on");
    assert_eq!(calls_on(&rig, FREEZE), "b", "the press's gesture open");
    release_freeze(&mut rig, ms(t0, 900), Some(Control::Freeze));
    assert_eq!(
        (analyzer(&rig).2, undo_depth(&rig)),
        (false, 1),
        "long: off"
    );
    assert_eq!(calls_on(&rig, FREEZE), "bse");
    rig.app.update(Message::Undo);
    assert_eq!((analyzer(&rig).2, undo_depth(&rig)), (true, 0), "one step");
    press_freeze(&mut rig, t0);
    release_freeze(&mut rig, ms(t0, 200), None);
    assert_eq!(
        (analyzer(&rig).2, undo_depth(&rig)),
        (false, 1),
        "short, off the well: off"
    );
    rig.mock.assert_bracketed();
}

// C1 (K2 ii): a press on Freeze that the pointer takes out of the window is cancelled: one
// gesture, begun and ended, taken back — no state, Freeze off; the later release does nothing.
#[test]
fn i12_freeze_cancelled_by_leaving_reverts() {
    let mut rig = open(Rig::product());
    let (x, y) = on(&rig, Control::Freeze);
    rig.move_to(x, y);
    rig.press();
    assert!(analyzer(&rig).2);
    leave_window(&mut rig);
    assert_eq!(
        (analyzer(&rig).2, undo_depth(&rig)),
        (false, 0),
        "taken back"
    );
    assert_eq!(calls_on(&rig, FREEZE), "bsse", "one gesture");
    rig.send(mouse::Event::CursorMoved {
        position: Point::new(x, y),
    });
    rig.release();
    assert_eq!(
        (analyzer(&rig).2, undo_depth(&rig)),
        (false, 0),
        "release: nothing"
    );
    assert_eq!(calls_on(&rig, FREEZE), "bsse");
    rig.mock.assert_bracketed();
}

// C2 (K2 i): a Freeze press whose release was lost is taken back before the next press acts —
// the Pre click then is the one undo state.
#[test]
fn k2_a_lost_freeze_press_is_cancelled_before_the_next_press() {
    let mut rig = open(Rig::product());
    let (x, y) = on(&rig, Control::Freeze);
    rig.move_to(x, y);
    rig.press();
    assert!(analyzer(&rig).2);
    let (px, py) = on(&rig, Control::Pre);
    rig.move_to(px, py);
    let seen = rig.send_seen(mouse::Event::ButtonPressed(LEFT));
    let ok = matches!(
        seen[..],
        [Message::Drawer(Input::Press {
            control: Control::Pre,
            lost: Some(Control::Freeze),
            ..
        })]
    );
    assert!(ok, "{seen:?}");
    assert_eq!((analyzer(&rig), undo_depth(&rig)), ((true, true, false), 0));
    rig.release();
    assert_eq!(
        (analyzer(&rig), undo_depth(&rig)),
        ((false, true, false), 1)
    );
    assert_eq!(calls_on(&rig, FREEZE), "bsse");
    rig.mock.assert_bracketed();
    rig.app.update(Message::Undo);
    assert_eq!((analyzer(&rig), undo_depth(&rig)), ((true, true, false), 0));
}

/// The rig with one Bell selected (⏻ acts on it).
fn rig_bell_selected() -> Rig {
    rig_selected_by(Rig::product_with, &[BandParams::default()])
}

fn enabled(rig: &Rig) -> bool {
    let b = sauceeq_dsp::band::BandId::new(0).expect("id");
    rig.app.state().snapshot.band(b).params.enabled
}

fn bypass_press(rig: &mut Rig) {
    let (button, size) = (PanelButton::Bypass, REFERENCE_SIZE);
    rig.app.update(Message::PanelPress { button, size });
}

fn bypass_release(rig: &mut Rig) {
    let (button, size) = (PanelButton::Bypass, REFERENCE_SIZE);
    rig.app.update(Message::PanelButton { button, size });
}

/// The rig with one Bell selected and Freeze on.
fn rig_bell_selected_freeze_on() -> Rig {
    fn make(mut s: EqSnapshot) -> Rig {
        s.analyzer.freeze = true;
        Rig::product_with(s)
    }
    rig_selected_by(make, &[BandParams::default()])
}

/// A press on the first band's dot dragged 40 px up, past the drag threshold; the button held.
fn drag_first_dot_held(rig: &mut Rig) {
    let b = sauceeq_dsp::band::BandId::new(0).expect("id");
    let c = rig.centre(&rig.app.state().snapshot.band(b).params);
    let (x, y) = (c.0 as f32 + 0.5, c.1 as f32 + 0.5);
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 20.0);
    rig.move_to(x, y - 40.0);
}

/// Freeze's lost release at `late` ms after `t0`, or (`None`) its cancel.
fn late_freeze(rig: &mut Rig, t0: Instant, late: Option<u64>) {
    match late {
        Some(n) => release_freeze(rig, ms(t0, n), Some(Control::Freeze)),
        None => send(
            rig,
            Input::Cancel {
                control: Control::Freeze,
            },
        ),
    }
}

// C13: a ⏻ press during a held Freeze (its release lost) takes Freeze back first (no state, as
// a drawer press does); Freeze's later release or cancel changes nothing: the values and the
// history agree (⏻'s one state, undone by one step).
#[test]
fn a_bypass_press_during_a_lost_freeze_hold_leaves_one_consistent_state() {
    for late in [Some(900), Some(100), None] {
        let mut rig = rig_bell_selected();
        let t0 = Instant::now();
        press_freeze(&mut rig, t0);
        bypass_press(&mut rig);
        assert_eq!(
            (analyzer(&rig).2, enabled(&rig)),
            (false, false),
            "{late:?}"
        );
        assert_eq!(undo_depth(&rig), 1, "{late:?}: ⏻'s alone");
        assert_eq!(calls_on(&rig, FREEZE), "bsse", "{late:?}");
        late_freeze(&mut rig, t0, late);
        assert_eq!(
            (analyzer(&rig).2, enabled(&rig)),
            (false, false),
            "{late:?}"
        );
        assert_eq!(undo_depth(&rig), 1, "{late:?}: ⏻'s state still there");
        bypass_release(&mut rig);
        assert_eq!(undo_depth(&rig), 1, "{late:?}");
        rig.mock.assert_bracketed();
        rig.app.update(Message::Undo);
        assert_eq!(
            (analyzer(&rig).2, enabled(&rig), undo_depth(&rig)),
            (false, true, 0),
            "{late:?}"
        );
    }
}

// Call 1, C13: from on, a ⏻ press during a held Freeze takes it back — it stays on, no state;
// the later release or cancel changes nothing (⏻'s one state).
#[test]
fn a_bypass_press_during_a_lost_freeze_hold_from_on_leaves_it_on() {
    for late in [Some(100), Some(900), None] {
        let mut rig = rig_bell_selected_freeze_on();
        let t0 = Instant::now();
        press_freeze(&mut rig, t0);
        bypass_press(&mut rig);
        assert_eq!((analyzer(&rig).2, undo_depth(&rig)), (true, 1), "{late:?}");
        assert_eq!(calls_on(&rig, FREEZE), "be", "{late:?}: taken back");
        late_freeze(&mut rig, t0, late);
        assert_eq!((analyzer(&rig).2, undo_depth(&rig)), (true, 1), "{late:?}");
        assert_eq!(calls_on(&rig, FREEZE), "be", "{late:?}: nothing more");
        bypass_release(&mut rig);
        assert_eq!((analyzer(&rig).2, undo_depth(&rig)), (true, 1), "{late:?}");
        rig.mock.assert_bracketed();
    }
}

// Call 1, the `holds` guard on `Released::Off`: a held Freeze from on whose gesture another
// source closed (a display drag, by the owner rule) is resolved — kept on, no state — and its
// later release changes nothing (without the guard it would turn Freeze off inside the drag's
// state, with no bracket).
#[test]
fn a_display_drag_during_a_held_freeze_from_on_leaves_it_on() {
    let mut rig = rig_bell_selected_freeze_on();
    let t0 = Instant::now();
    press_freeze(&mut rig, t0);
    drag_first_dot_held(&mut rig);
    let depth = undo_depth(&rig);
    assert_eq!(depth, 1, "the drag's state");
    assert_eq!(calls_on(&rig, FREEZE), "be", "closed by the drag");
    release_freeze(&mut rig, ms(t0, 900), Some(Control::Freeze));
    assert_eq!((analyzer(&rig).2, undo_depth(&rig)), (true, depth));
    assert_eq!(calls_on(&rig, FREEZE), "be", "the release: nothing");
    rig.release();
    rig.mock.assert_bracketed();
}

// C13: a Freeze press first takes back a held ⏻ (no state for it), then flips Freeze.
#[test]
fn a_freeze_press_takes_back_a_held_bypass() {
    let mut rig = rig_bell_selected();
    bypass_press(&mut rig);
    assert_eq!((enabled(&rig), undo_depth(&rig)), (false, 1));
    let t0 = Instant::now();
    press_freeze(&mut rig, t0);
    assert_eq!((enabled(&rig), analyzer(&rig).2), (true, true));
    assert_eq!(undo_depth(&rig), 1, "Freeze's state alone");
    release_freeze(&mut rig, ms(t0, 50), Some(Control::Freeze));
    bypass_release(&mut rig);
    assert_eq!(
        (enabled(&rig), analyzer(&rig).2, undo_depth(&rig)),
        (true, true, 1)
    );
    rig.mock.assert_bracketed();
}

// C13: any other press on the analyzer drawer resolves a held Freeze first — taken back — even
// when the layer names no lost press (the dispatcher keeps no state; the handler does).
#[test]
fn any_other_analyzer_press_resolves_a_held_freeze() {
    let mut rig = Rig::product();
    let t0 = Instant::now();
    press_freeze(&mut rig, t0);
    assert_eq!(undo_depth(&rig), 1);
    let (pos, mods, lost) = (Point::ORIGIN, Modifiers::empty(), None);
    for control in [Control::Pre, Control::Setting(Setting::Range)] {
        send(
            &mut rig,
            Input::Press {
                control,
                lost,
                at: ms(t0, 50),
                pos,
                mods,
            },
        );
        assert_eq!(
            (analyzer(&rig).2, undo_depth(&rig)),
            (false, 0),
            "{control:?}"
        );
        press_freeze(&mut rig, t0);
    }
    release_freeze(&mut rig, ms(t0, 900), Some(Control::Freeze));
    assert_eq!((analyzer(&rig).2, undo_depth(&rig)), (false, 0));
    assert_eq!(calls_on(&rig, FREEZE), "bssebssebsse");
    rig.mock.assert_bracketed();
}

// As a held ⏻: Undo while Freeze is held takes the press back first, then steps the history
// before it; the later release does nothing.
#[test]
fn undo_while_freeze_is_held_takes_it_back_first() {
    let mut rig = Rig::product();
    click_pre_by_message(&mut rig);
    let t0 = Instant::now();
    press_freeze(&mut rig, t0);
    assert_eq!(undo_depth(&rig), 2);
    rig.app.update(Message::Undo);
    assert_eq!((analyzer(&rig), undo_depth(&rig)), ((true, true, false), 0));
    release_freeze(&mut rig, ms(t0, 100), Some(Control::Freeze));
    assert_eq!((analyzer(&rig), undo_depth(&rig)), ((true, true, false), 0));
    rig.mock.assert_bracketed();
    // From on (call 1): Undo while held leaves Freeze on and steps the history once.
    let mut rig = rig_with_freeze(true);
    click_pre_by_message(&mut rig);
    press_freeze(&mut rig, t0);
    assert_eq!(undo_depth(&rig), 1, "the press pushes nothing");
    rig.app.update(Message::Undo);
    assert_eq!((analyzer(&rig), undo_depth(&rig)), ((true, true, true), 0));
    release_freeze(&mut rig, ms(t0, 100), Some(Control::Freeze));
    assert_eq!((analyzer(&rig), undo_depth(&rig)), ((true, true, true), 0));
    rig.mock.assert_bracketed();
}

// Call 1: a press on Freeze from on cancelled by leaving the window leaves it on with no state —
// the redo history as before, one gesture begun and ended; the later release does nothing.
#[test]
fn i12_freeze_cancelled_from_on_stays_on_no_state() {
    let mut rig = open(rig_with_freeze(true));
    click_pre_by_message(&mut rig);
    rig.app.update(Message::Undo);
    let future = rig.app.state().undo.future.len();
    assert_eq!((undo_depth(&rig), future), (0, 1), "one redo step");
    let (x, y) = on(&rig, Control::Freeze);
    rig.move_to(x, y);
    rig.press();
    assert_eq!(calls_on(&rig, FREEZE), "b");
    leave_window(&mut rig);
    assert_eq!((analyzer(&rig).2, undo_depth(&rig)), (true, 0), "stays on");
    assert_eq!(rig.app.state().undo.future.len(), 1, "redo kept");
    assert_eq!(calls_on(&rig, FREEZE), "be", "one gesture");
    rig.send(mouse::Event::CursorMoved {
        position: Point::new(x, y),
    });
    rig.release();
    assert_eq!(
        (analyzer(&rig).2, undo_depth(&rig)),
        (true, 0),
        "release: nothing"
    );
    assert_eq!(calls_on(&rig, FREEZE), "be");
    rig.mock.assert_bracketed();
}

// --- The look (sheet 4g) -------------------------------------------------------------------

/// A sample point in `control`'s well clear of its text: 5 px in from its left edge, on its
/// centre row.
fn sample(rig: &Rig, control: Control) -> Px {
    let r = well(rig, control);
    ((r.x + 5.0) as u32, r.center_y() as u32)
}

fn rgb_of(c: Color) -> [i32; 3] {
    [c.r, c.g, c.b].map(|v| (v * 255.0).round() as i32)
}

#[track_caller]
fn assert_px(img: &[u8], at: Px, want: Color, what: &str) {
    let (got, want) = (rgb(img, at), rgb_of(want));
    let near = got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 2);
    assert!(near, "{what} at {at:?}: {got:?}, want {want:?}");
}

/// The well fill off (`--c-well`, the wells' interim field) and on (`--c-chip-on`).
fn fills() -> (Color, Color) {
    let p = theme::palette();
    (p.knob_body_top, p.bar_chip_on)
}

/// `fill` under the pop tint at `op` (the pointed-at / pressed tint).
fn tinted(fill: Color, op: f32) -> Color {
    mix(fill, theme::palette().band_multi_pop, op)
}

// Pre and Post wells — on in `--c-chip-on`, off in the well fill, both on fresh.
#[test]
fn pre_and_post_wells_on_and_off_fills() {
    let mut rig = open(Rig::product());
    rig.move_to(300.0, 300.0);
    let (off, on_) = fills();
    let img = rig.frame();
    for c in [Control::Pre, Control::Post] {
        assert_px(&img, sample(&rig, c), on_, &format!("{c:?} on"));
    }
    assert_px(&img, sample(&rig, Control::Freeze), off, "Freeze off");
    click_on(&mut rig, Control::Pre);
    rig.move_to(300.0, 300.0);
    let img = rig.frame();
    assert_px(&img, sample(&rig, Control::Pre), off, "Pre off");
    assert_px(&img, sample(&rig, Control::Post), on_, "Post on");
}

// Freeze held — the pressed tint over its on fill (the press turned it on);
// released, on with no tint once the pointer is off it; held from on, the same pressed reading.
#[test]
fn freeze_held_shows_the_pressed_tint_over_on() {
    let mut rig = open(Rig::product());
    let (off, on_) = fills();
    let p = theme::palette();
    let (x, y) = on(&rig, Control::Freeze);
    rig.move_to(x, y);
    rig.press();
    let at = sample(&rig, Control::Freeze);
    assert_px(&rig.frame(), at, tinted(on_, p.well_press), "held");
    rig.release();
    rig.move_to(300.0, 300.0);
    assert_px(&rig.frame(), at, on_, "latched");
    // Held from on (call 1, call 6): the on fill under the pressed tint; released, off.
    rig.move_to(x, y);
    rig.press();
    assert_px(&rig.frame(), at, tinted(on_, p.well_press), "held from on");
    rig.release();
    rig.move_to(300.0, 300.0);
    assert_px(&rig.frame(), at, off, "off again");
}

// Pointed at, the pop tint at `--op-well-hover` over the present fill; pressed, at
// `--op-well-press`; only on the well under the pointer.
#[test]
fn drawer_wells_pointed_at_and_pressed_tints() {
    let mut rig = open(Rig::product());
    let (off, on_) = fills();
    let p = theme::palette();
    let (x, y) = on(&rig, Control::Post);
    rig.move_to(x, y);
    let img = rig.frame();
    let post = sample(&rig, Control::Post);
    assert_px(&img, post, tinted(on_, p.well_hover), "Post pointed");
    assert_px(&img, sample(&rig, Control::Pre), on_, "Pre untinted");
    rig.press();
    assert_px(
        &rig.frame(),
        post,
        tinted(on_, p.well_press),
        "Post pressed",
    );
    rig.release();
    assert_px(
        &rig.frame(),
        post,
        tinted(off, p.well_hover),
        "off, pointed",
    );
    let (fx, fy) = on(&rig, Control::Freeze);
    rig.move_to(fx, fy);
    let img = rig.frame();
    let freeze = sample(&rig, Control::Freeze);
    assert_px(&img, freeze, tinted(off, p.well_hover), "Freeze pointed");
    assert_px(&img, post, off, "Post no longer pointed");
}

// Each change is drawn on the first frame after its event — no tick between.
#[test]
fn drawer_controls_redraw_on_the_next_frame() {
    let mut rig = open(Rig::product());
    let (off, on_) = fills();
    let p = theme::palette();
    let pre = sample(&rig, Control::Pre);
    let (x, y) = on(&rig, Control::Pre);
    rig.move_to(x, y);
    rig.press();
    rig.release();
    assert_px(
        &rig.frame(),
        pre,
        tinted(off, p.well_hover),
        "Pre off at once",
    );
    let (fx, fy) = on(&rig, Control::Freeze);
    rig.move_to(fx, fy);
    rig.press();
    let freeze = sample(&rig, Control::Freeze);
    assert_px(
        &rig.frame(),
        freeze,
        tinted(on_, p.well_press),
        "Freeze at once",
    );
    rig.release();
}
