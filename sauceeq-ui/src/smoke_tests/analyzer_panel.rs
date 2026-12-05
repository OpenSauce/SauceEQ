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
use crate::backend::{AnalyzerParam, AnalyzerRange, AnalyzerResolution, AnalyzerSpeed};
use crate::chrome::draw::mix;
use crate::hoverpanel::controls::Setting;
use crate::hoverpanel::layer::trigger_rect;
use crate::hoverpanel::{Control, Input, Which};
use crate::panel::PanelButton;
use crate::widgets::menu::MenuItem;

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

// ---- P2b-1: the setting values' choice lists (`menus::analyzer`) ----

const RANGE: ParamId = ParamId::Analyzer(AnalyzerParam::Range);
const TILT: ParamId = ParamId::Analyzer(AnalyzerParam::Tilt);
const SETTINGS: [Setting; 4] = [
    Setting::Range,
    Setting::Resolution,
    Setting::Speed,
    Setting::Tilt,
];

/// `setting`'s list place on the rig, through the product's layout.
fn list_place(rig: &Rig, setting: Setting) -> crate::menus::analyzer::Place {
    let regions = rig.app.regions();
    crate::menus::analyzer::Place::new(setting, REFERENCE_SIZE, regions).expect("product")
}

/// The centre of row `row` of `setting`'s list.
fn on_row(rig: &Rig, setting: Setting, row: usize) -> (f32, f32) {
    let r = list_place(rig, setting).rows().nth(row).expect("a row");
    (r.center_x(), r.center_y())
}

/// A click on `setting`'s value: its list opens.
fn open_list(rig: &mut Rig, setting: Setting) {
    click_on(rig, Control::Setting(setting));
    assert_eq!(
        rig.app.analyzer_list_open(),
        Some(setting),
        "{setting:?} open"
    );
}

/// A press of `named` as one shell iteration, and whether the interface captured it.
fn key_captured(rig: &mut Rig, named: iced::keyboard::key::Named) -> bool {
    let event = super::key_event(named);
    let cache = std::mem::take(&mut rig.cache);
    let mut ui = UserInterface::build(rig.app.view(), REFERENCE_SIZE, cache, &mut rig.renderer);
    let mut messages = Vec::new();
    let r = &mut rig.renderer;
    let (_, statuses) = ui.update(&[event], rig.cursor, r, &mut clipboard::Null, &mut messages);
    rig.cache = ui.into_cache();
    for message in messages {
        rig.app.update(message);
    }
    statuses == [iced::event::Status::Captured]
}

fn key(rig: &mut Rig, named: iced::keyboard::key::Named) {
    assert!(key_captured(rig, named), "{named:?} captured");
}

/// A rig whose snapshot's analyzer settings are off the defaults (Range 120, Low, Fast, 1.5).
fn rig_with_settings() -> Rig {
    let mut snapshot = EqSnapshot::default();
    let a = &mut snapshot.analyzer;
    a.range = AnalyzerRange::Db120;
    a.resolution = AnalyzerResolution::Low;
    a.speed = AnalyzerSpeed::Fast;
    a.tilt_db_per_oct = 1.5;
    Rig::product_with(snapshot)
}

// #12: a press on each setting's value opens its list (on the press: the value acts on press)
// with the current value's row checked — Range 120 the third row, Low the first, Fast the
// fourth, 1.5 dB/oct the second —, drawn on the next frame under the value; Escape closes it.
#[test]
fn i12_each_setting_row_opens_its_list_with_the_current_row_checked() {
    let mut rig = open(rig_with_settings());
    rig.move_to(300.0, 300.0);
    let bare = rig.frame();
    for (setting, row) in SETTINGS.into_iter().zip([2, 0, 3, 1]) {
        let (x, y) = on(&rig, Control::Setting(setting));
        rig.move_to(x, y);
        rig.press();
        assert_eq!(rig.app.analyzer_list_open(), Some(setting), "on the press");
        rig.release();
        let look = rig.app.analyzer_look();
        let checked = crate::menus::analyzer::checked(&look, setting);
        assert_eq!(checked, Some(row), "{setting:?} checked");
        let items = crate::menus::analyzer::items(&look, setting);
        let ticks: Vec<bool> = items
            .iter()
            .map(|i| matches!(i, MenuItem::Action { checked: true, .. }))
            .collect();
        assert_eq!(
            ticks.iter().filter(|&&t| t).count(),
            1,
            "{setting:?}: one check"
        );
        assert!(ticks[row]);
        let img = rig.frame();
        let r = list_place(&rig, setting).outer;
        let inside = (r.center_x() as u32, r.center_y() as u32);
        assert_ne!(rgb(&img, inside), rgb(&bare, inside), "{setting:?} drawn");
        key(&mut rig, iced::keyboard::key::Named::Escape);
        assert_eq!(rig.app.analyzer_list_open(), None, "Escape closes");
        assert_eq!(alpha(&rig, Which::Analyzer), Some(1.0), "the drawer stays");
    }
    assert_eq!(undo_depth(&rig), 0, "opening and closing write nothing");
    assert!(rig.mock.calls().is_empty(), "no backend call");
}

// #12, H-PANELS 7: Range 90 → a click on "120 dB" sets 120: one bracketed change, one undo
// state; the list closes, the drawer stays open; Undo → 90.
#[test]
fn i12_a_list_choice_is_one_undo_state() {
    let mut rig = open(Rig::product());
    let range = |rig: &Rig| rig.app.state().snapshot.analyzer.range;
    assert_eq!(range(&rig), AnalyzerRange::Db90);
    open_list(&mut rig, Setting::Range);
    let at = on_row(&rig, Setting::Range, 2);
    click(&mut rig, at);
    assert_eq!(range(&rig), AnalyzerRange::Db120);
    assert_eq!(undo_depth(&rig), 1);
    assert_eq!(calls_on(&rig, RANGE), "bse");
    assert_eq!(sets_of(&rig, RANGE), vec![ParamValue::Int(2)]);
    rig.mock.assert_bracketed();
    assert_eq!(rig.app.analyzer_list_open(), None, "the list closed");
    assert!(
        rig.app.hover.panels().sticky(Which::Analyzer),
        "the panel open"
    );
    assert_eq!(alpha(&rig, Which::Analyzer), Some(1.0));
    // Choosing the current value writes nothing.
    open_list(&mut rig, Setting::Range);
    let at = on_row(&rig, Setting::Range, 2);
    click(&mut rig, at);
    assert_eq!((undo_depth(&rig), calls_on(&rig, RANGE).len()), (1, 3));
    rig.app.update(Message::Undo);
    assert_eq!(range(&rig), AnalyzerRange::Db90, "Undo");
    assert_eq!(undo_depth(&rig), 0);
    // A press on a row released off it chooses nothing; the list stays.
    open_list(&mut rig, Setting::Range);
    let (x, y) = on_row(&rig, Setting::Range, 0);
    rig.move_to(x, y);
    rig.press();
    let (x, y) = on_row(&rig, Setting::Range, 1);
    rig.move_to(x, y);
    rig.release();
    assert_eq!(range(&rig), AnalyzerRange::Db90);
    assert_eq!(rig.app.analyzer_list_open(), Some(Setting::Range));
}

// #12: the keys — End then Enter chooses the last row, Home then Enter the first; Down, Down,
// Enter from no lit row the second; Up from none the last; Enter with no row lit does nothing.
#[test]
fn i12_list_keys_home_end_enter() {
    use iced::keyboard::key::Named::{ArrowDown, ArrowUp, End, Enter, Home};
    let mut rig = open(Rig::product());
    let range = |rig: &Rig| rig.app.state().snapshot.analyzer.range;
    let cases: [(&[_], AnalyzerRange); 4] = [
        (&[End, Enter], AnalyzerRange::Db120),
        (&[Home, Enter], AnalyzerRange::Db60),
        (&[ArrowDown, ArrowDown, Enter], AnalyzerRange::Db90),
        (&[ArrowUp, Enter], AnalyzerRange::Db120),
    ];
    for (keys, want) in cases {
        open_list(&mut rig, Setting::Range);
        rig.move_to(300.0, 300.0);
        for &k in keys {
            key(&mut rig, k);
        }
        assert_eq!(range(&rig), want, "{keys:?}");
        assert_eq!(rig.app.analyzer_list_open(), None, "{keys:?}: closed");
    }
    assert_eq!(undo_depth(&rig), 4, "one state per choice");
    open_list(&mut rig, Setting::Speed);
    rig.move_to(300.0, 300.0);
    key(&mut rig, Enter);
    assert_eq!(
        rig.app.analyzer_list_open(),
        Some(Setting::Speed),
        "nothing lit"
    );
    assert_eq!(undo_depth(&rig), 4);
}

// C16: while a list is open Up / Down / Home / End / Enter / Escape are captured, so the
// display's key commands never see them; with no list open the same keys go past every layer.
#[test]
fn list_keys_are_captured_while_open_and_only_then() {
    use iced::keyboard::key::Named::{ArrowDown, ArrowUp, End, Enter, Escape, Home};
    // Enter first, with no row lit: it chooses nothing, so the list stays for the rest.
    let keys = [Enter, ArrowDown, ArrowUp, Home, End, Escape];
    let mut rig = open(Rig::product());
    rig.move_to(300.0, 300.0);
    for k in keys {
        assert!(!key_captured(&mut rig, k), "{k:?} with no list: not taken");
    }
    open_list(&mut rig, Setting::Speed);
    rig.move_to(300.0, 300.0);
    for k in keys {
        assert!(key_captured(&mut rig, k), "{k:?} with the list open");
    }
    assert_eq!(rig.app.analyzer_list_open(), None, "Escape closed it");
    assert_eq!(undo_depth(&rig), 0, "Enter with nothing lit chose nothing");
    // The app's key commands do nothing while a list is open, as under the range, context and
    // `?` menus (`keyboard_taken`): Delete pressed on the live interface keeps the selected
    // band, and the list stays open.
    let mut rig = open(rig_bell_selected());
    open_list(&mut rig, Setting::Speed);
    let _ = key_captured(&mut rig, iced::keyboard::key::Named::Delete);
    assert_eq!(rig.app.state().used_bands().len(), 1, "Delete did nothing");
    assert_eq!(rig.app.analyzer_list_open(), Some(Setting::Speed), "open");
}

// The app's six key commands with a list open: none acts — no band deleted, no undo step, no
// selection change, nothing copied (a Paste after the list closed adds nothing), no backend
// call; with the list closed the same commands act (Undo takes Pre's click back).
#[test]
fn key_commands_do_nothing_while_a_list_is_open() {
    use crate::keys::KeyCommand;
    let mut rig = open(rig_bell_selected());
    // Pre off, on, and the second click undone: one step to undo, one to redo.
    click_on(&mut rig, Control::Pre);
    click_on(&mut rig, Control::Pre);
    rig.app.update(Message::Undo);
    assert_eq!((analyzer(&rig).0, undo_depth(&rig)), (false, 1), "Pre off");
    open_list(&mut rig, Setting::Range);
    let (snapshot, selection) = (rig.mock.snapshot(), rig.app.state().selection.clone());
    let calls = rig.mock.calls().len();
    for command in [
        KeyCommand::Delete,
        KeyCommand::Undo,
        KeyCommand::Copy,
        KeyCommand::SelectAll,
        KeyCommand::Paste,
        KeyCommand::Redo,
    ] {
        rig.app.update(Message::Key(command));
        assert_eq!(
            rig.mock.snapshot(),
            snapshot,
            "{command:?}: nothing changed"
        );
        assert_eq!(rig.app.state().selection, selection, "{command:?}");
        assert_eq!(undo_depth(&rig), 1, "{command:?}: no undo step");
        assert_eq!(
            rig.mock.calls().len(),
            calls,
            "{command:?}: no backend call"
        );
    }
    assert_eq!(rig.app.analyzer_list_open(), Some(Setting::Range), "open");
    key(&mut rig, iced::keyboard::key::Named::Escape);
    rig.app.update(Message::Key(KeyCommand::Paste));
    assert_eq!(rig.app.state().used_bands().len(), 1, "nothing was copied");
    rig.app.update(Message::Key(KeyCommand::Undo));
    assert!(analyzer(&rig).0, "closed: Undo acts (Pre back on)");
    assert_eq!(undo_depth(&rig), 0);
}

// A press on a value dragged down and released on a row of the list it opened chooses that row,
// as the range drop-down's: Range 90 → released on "120 dB" sets 120, one bracketed change, one
// undo state, the list closed, the drawer open. Released on the value, or off the rows, the list
// stays open and nothing is chosen. From an open list, a press on another value opens that
// value's list and its drag-release chooses there too (Tilt's open → Range's "60 dB").
#[test]
fn a_press_on_a_value_dragged_to_a_row_chooses_it() {
    let mut rig = open(Rig::product());
    let range = |rig: &Rig| rig.app.state().snapshot.analyzer.range;
    let value = on(&rig, Control::Setting(Setting::Range));
    rig.move_to(value.0, value.1);
    rig.press();
    assert_eq!(
        rig.app.analyzer_list_open(),
        Some(Setting::Range),
        "on the press"
    );
    let (x, y) = on_row(&rig, Setting::Range, 2);
    rig.move_to(x, y);
    rig.release();
    assert_eq!(range(&rig), AnalyzerRange::Db120);
    assert_eq!(undo_depth(&rig), 1);
    assert_eq!(calls_on(&rig, RANGE), "bse");
    assert_eq!(sets_of(&rig, RANGE), vec![ParamValue::Int(2)]);
    rig.mock.assert_bracketed();
    assert_eq!(rig.app.analyzer_list_open(), None, "the list closed");
    assert_eq!(alpha(&rig, Which::Analyzer), Some(1.0), "the drawer stays");
    // Released on the value (moved within it), then off the rows (beside the list): open, no
    // choice; each closed by Escape.
    let beside = list_place(&rig, Setting::Range).outer;
    let off = (beside.x + beside.width + 20.0, beside.y + 10.0);
    for (to, what) in [
        ((value.0 + 3.0, value.1), "the value"),
        (off, "off the rows"),
    ] {
        rig.move_to(value.0, value.1);
        rig.press();
        rig.move_to(to.0, to.1);
        rig.release();
        assert_eq!(rig.app.analyzer_list_open(), Some(Setting::Range), "{what}");
        assert_eq!(
            (range(&rig), undo_depth(&rig)),
            (AnalyzerRange::Db120, 1),
            "{what}"
        );
        key(&mut rig, iced::keyboard::key::Named::Escape);
    }
    open_list(&mut rig, Setting::Tilt);
    rig.move_to(value.0, value.1);
    rig.press();
    assert_eq!(
        rig.app.analyzer_list_open(),
        Some(Setting::Range),
        "Range's own"
    );
    let (x, y) = on_row(&rig, Setting::Range, 0);
    rig.move_to(x, y);
    rig.release();
    assert_eq!((range(&rig), undo_depth(&rig)), (AnalyzerRange::Db60, 2));
    assert_eq!(rig.app.analyzer_list_open(), None);
}

// With a list open, a press on the parameter box over the band controls only closes the list and
// points at the band, as with the range and context menus: on the box's ⏻ the press publishes
// the list's dismiss and the box's `Over` only, its release nothing; the band stays enabled, no
// backend call. Then a click on ⏻ bypasses.
#[test]
fn a_press_on_the_box_with_a_list_open_only_closes_the_list() {
    use crate::param_display::Event as BoxEvent;
    use crate::param_display::input::Target;
    let mut rig = open(rig_bell_selected());
    let b = sauceeq_dsp::band::BandId::new(0).expect("id");
    let c = rig.centre(&rig.app.state().snapshot.band(b).params);
    rig.move_to(c.0 as f32 + 0.5, c.1 as f32 + 0.5);
    let shown = rig.app.param_display().expect("the box shows");
    let placed = crate::param_display::geometry(&shown, REFERENCE_SIZE);
    let power = (placed.targets.iter())
        .find(|a| a.target == Target::Power)
        .expect("⏻")
        .rect()
        .center();
    open_list(&mut rig, Setting::Tilt);
    let list = list_place(&rig, Setting::Tilt);
    assert!(!list.outer.contains(power) && !list.value.contains(power));
    let alpha_now = rig.app.param_display().map(|m| m.alpha);
    assert_eq!(alpha_now, Some(1.0), "the box at full strength");
    let calls = rig.mock.calls().len();
    rig.move_to(power.x, power.y);
    let press = rig.send_seen(mouse::Event::ButtonPressed(LEFT));
    let release = rig.send_seen(mouse::Event::ButtonReleased(LEFT));
    let dismiss = Message::AnalyzerList(crate::menus::analyzer::Event::Dismiss);
    assert_eq!(
        press,
        vec![dismiss, Message::ParamDisplay(BoxEvent::Over(b))]
    );
    assert_eq!(release, vec![]);
    assert!(enabled(&rig), "not bypassed");
    assert_eq!(rig.mock.calls().len(), calls, "no backend call");
    assert_eq!(rig.app.analyzer_list_open(), None);
    click(&mut rig, (power.x, power.y));
    assert!(!enabled(&rig), "then ⏻ works");
}

// A list held while its drawer stops being live without a press reaching the list (the drawer's
// value clicked through a message straight to the app) is cleared, not only hidden: nothing
// holds it, the keys are free, and the drawer shown again shows no list.
#[test]
fn a_list_whose_drawer_hides_is_cleared() {
    let mut rig = open(Rig::product());
    let mut c = Clock::start(&mut rig);
    open_list(&mut rig, Setting::Speed);
    assert!(rig.app.keyboard_taken(), "the list takes the keys");
    let click_value = |rig: &mut Rig| {
        let at = Instant::now();
        let which = Which::Analyzer;
        let event = crate::hoverpanel::Event::Click { which, at };
        rig.app.update(Message::HoverPanel(event));
    };
    click_value(&mut rig);
    assert!(!rig.app.hover.panels().sticky(Which::Analyzer), "closing");
    assert_eq!(rig.app.analyzer_list_held(), None, "cleared");
    assert!(!rig.app.keyboard_taken(), "the keys free");
    c.to(&mut rig, 40);
    click_value(&mut rig);
    c.to(&mut rig, 80);
    assert_eq!(alpha(&rig, Which::Analyzer), Some(1.0), "shown again");
    assert_eq!(rig.app.analyzer_list_open(), None, "no list");
    assert_eq!(undo_depth(&rig), 0);
}

// Rule 5: the window losing focus closes the list (its dismiss, nothing else; the drawer stays);
// while a list is open no move and no wheel reaches anything beneath it — over the selected
// band's dot a move publishes nothing and hovers nothing, a wheel notch publishes nothing and
// changes nothing.
#[test]
fn focus_loss_closes_the_list_and_moves_and_wheel_reach_nothing_beneath() {
    let mut rig = open(rig_bell_selected());
    open_list(&mut rig, Setting::Resolution);
    let seen = rig.send_event_seen(iced::Event::Window(iced::window::Event::Unfocused));
    let dismiss = Message::AnalyzerList(crate::menus::analyzer::Event::Dismiss);
    assert!(seen.contains(&dismiss), "{seen:?}");
    assert_eq!(rig.app.analyzer_list_open(), None, "closed");
    assert_eq!(alpha(&rig, Which::Analyzer), Some(1.0), "the drawer stays");
    let b = sauceeq_dsp::band::BandId::new(0).expect("id");
    let params = rig.app.state().snapshot.band(b).params;
    let c = rig.centre(&params);
    let dot = iced::Point::new(c.0 as f32 + 0.5, c.1 as f32 + 0.5);
    open_list(&mut rig, Setting::Resolution);
    let calls = rig.mock.calls().len();
    let seen = rig.send_seen(mouse::Event::CursorMoved { position: dot });
    assert_eq!(seen, vec![], "a move: nothing");
    assert_eq!(rig.app.state().hover, None, "nothing hovered");
    let delta = mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 };
    let seen = rig.send_seen(mouse::Event::WheelScrolled { delta });
    assert_eq!(seen, vec![], "a wheel notch: nothing");
    assert_eq!(rig.app.state().snapshot.band(b).params, params, "unchanged");
    assert_eq!(rig.mock.calls().len(), calls, "no backend call");
    assert_eq!(rig.app.analyzer_list_open(), Some(Setting::Resolution));
}

// A tilt restored through the host path (the backend's value re-read on `HostChanged`) a hair
// off 4.5 is 4.5 — Tilt is a UI-only id with no normalised host range: the plug-in keeps it as
// the number itself — within 0.01 dB/oct it reads `4.5 dB/oct` with row 4 checked; 0.02 off it
// reads its own rounding with no row checked.
#[test]
fn a_restored_tilt_a_hair_off_a_listed_value_is_that_value() {
    let mut rig = open(Rig::product());
    for (stored, text, checked) in [
        (4.5, "4.5 dB/oct", Some(3)),
        (4.5 + 1e-6, "4.5 dB/oct", Some(3)),
        (f64::from(4.5_f32 + f32::EPSILON), "4.5 dB/oct", Some(3)),
        (4.509, "4.5 dB/oct", Some(3)),
        (4.491, "4.5 dB/oct", Some(3)),
        (4.52, "4.5 dB/oct", None),
        (1.5 - 0.009, "1.5 dB/oct", Some(1)),
    ] {
        rig.mock.host_set(TILT, ParamValue::Float(stored));
        rig.app.update(Message::HostChanged);
        assert_eq!(rig.app.state().snapshot.analyzer.tilt_db_per_oct, stored);
        let look = rig.app.analyzer_look();
        let shown = crate::hoverpanel::analyzer::rows::value_text(&look, Setting::Tilt);
        assert_eq!(shown, text, "{stored}");
        let row = crate::menus::analyzer::checked(&look, Setting::Tilt);
        assert_eq!(row, checked, "{stored}");
    }
}

// C16: the list closes whenever its drawer is not live — a second click on the trigger closes
// both, and a third click opens the drawer with no list; a click on the output trigger swaps the
// panels and closes the list, and the analyzer panel comes back with none.
#[test]
fn a_list_closes_with_its_drawer() {
    let trigger = |rig: &Rig, w| {
        let r = trigger_rect(w, rig.app.regions(), REFERENCE_SIZE);
        (r.center_x(), r.center_y())
    };
    let mut rig = open(Rig::product());
    let mut c = Clock::start(&mut rig);
    open_list(&mut rig, Setting::Tilt);
    let at = trigger(&rig, Which::Analyzer);
    click(&mut rig, at);
    assert_eq!(rig.app.analyzer_list_open(), None, "second click");
    assert!(
        !rig.app.hover.panels().sticky(Which::Analyzer),
        "drawer closing"
    );
    c.to(&mut rig, 30);
    click(&mut rig, at);
    c.to(&mut rig, 60);
    assert_eq!(alpha(&rig, Which::Analyzer), Some(1.0), "reopened");
    assert_eq!(
        rig.app.analyzer_list_open(),
        None,
        "no list after reopening"
    );
    open_list(&mut rig, Setting::Range);
    let out = trigger(&rig, Which::Output);
    click(&mut rig, out);
    assert_eq!(rig.app.analyzer_list_open(), None, "the swap");
    assert!(rig.app.hover.panels().sticky(Which::Output));
    c.to(&mut rig, 90);
    click(&mut rig, at);
    c.to(&mut rig, 120);
    assert_eq!(alpha(&rig, Which::Analyzer), Some(1.0), "back");
    assert_eq!(
        rig.app.analyzer_list_open(),
        None,
        "no list after the swap back"
    );
    assert_eq!(undo_depth(&rig), 0);
}

// C16, the range drop-down's rule (`menus::range::Shield`): a left click on the empty display
// with a list open closes it and goes on — the same band as the click adds with no list, the
// drawer kept; a right click there closes it and is the shield's (no background menu), where
// with no list it opens the menu.
#[test]
fn a_press_on_the_plot_closes_the_list_by_the_range_rule() {
    let at = crate::scenes::on_plot(&Regions::PRODUCT, crate::scenes::SINGLE_CLICK_AT);
    let mut bare = open(Rig::product());
    click(&mut bare, (at.x, at.y));
    let mut rig = open(Rig::product());
    open_list(&mut rig, Setting::Resolution);
    click(&mut rig, (at.x, at.y));
    assert_eq!(rig.app.analyzer_list_open(), None);
    assert_eq!(
        bare.app.state().used_bands().len(),
        1,
        "the bare click adds one"
    );
    assert_eq!(rig.mock.snapshot(), bare.mock.snapshot(), "the same band");
    assert_eq!(undo_depth(&rig), 1);
    assert_eq!(alpha(&rig, Which::Analyzer), Some(1.0), "the drawer stays");
    let right = |rig: &mut Rig| {
        rig.move_to(400.0, 300.0);
        rig.send(mouse::Event::ButtonPressed(mouse::Button::Right));
        rig.send(mouse::Event::ButtonReleased(mouse::Button::Right));
    };
    let mut bare = open(Rig::product());
    right(&mut bare);
    assert!(bare.app.context_menu().is_open(), "with no list: the menu");
    let mut rig = open(Rig::product());
    open_list(&mut rig, Setting::Resolution);
    right(&mut rig);
    assert_eq!(rig.app.analyzer_list_open(), None);
    assert!(!rig.app.context_menu().is_open(), "the shield took it");
}

// C16: a press on the drawer outside the list closes it and reaches the control under it — Pre
// toggles (one undo state), another value clear of the list opens its own list (Range's, from
// Tilt's, which hangs below Tilt); a re-press on the list's own value closes it and does nothing
// else (INFERRED), and the next press there opens it again.
#[test]
fn a_press_on_the_drawer_outside_the_list_goes_on_and_a_repress_only_closes() {
    let mut rig = open(Rig::product());
    open_list(&mut rig, Setting::Range);
    click_on(&mut rig, Control::Pre);
    assert_eq!(rig.app.analyzer_list_open(), None);
    assert_eq!(analyzer(&rig), (false, true, false), "Pre toggled");
    assert_eq!(undo_depth(&rig), 1);
    open_list(&mut rig, Setting::Tilt);
    click_on(&mut rig, Control::Setting(Setting::Range));
    assert_eq!(
        rig.app.analyzer_list_open(),
        Some(Setting::Range),
        "Range's own"
    );
    let (x, y) = on(&rig, Control::Setting(Setting::Range));
    rig.move_to(x, y);
    let mut seen = rig.send_seen(mouse::Event::ButtonPressed(LEFT));
    seen.extend(rig.send_seen(mouse::Event::ButtonReleased(LEFT)));
    let dismiss = Message::AnalyzerList(crate::menus::analyzer::Event::Dismiss);
    assert_eq!(seen, vec![dismiss], "the re-press: closed, nothing else");
    assert_eq!(rig.app.analyzer_list_open(), None);
    assert_eq!(undo_depth(&rig), 1);
    open_list(&mut rig, Setting::Range);
}

// The odd tilt (a stored 2 dB/oct): the value reads `2 dB/oct`, its list opens with no row
// checked, and nothing is written until a row is chosen (Escape writes nothing); `0 dB/oct`
// then sets 0, one undo state.
#[test]
fn an_odd_tilt_shows_its_number_and_checks_no_row_until_chosen() {
    let mut snapshot = EqSnapshot::default();
    snapshot.analyzer.tilt_db_per_oct = 2.0;
    let mut rig = open(Rig::product_with(snapshot));
    let look = rig.app.analyzer_look();
    let text = crate::hoverpanel::analyzer::rows::value_text(&look, Setting::Tilt);
    assert_eq!(text, "2 dB/oct");
    open_list(&mut rig, Setting::Tilt);
    let look = rig.app.analyzer_look();
    assert_eq!(crate::menus::analyzer::checked(&look, Setting::Tilt), None);
    key(&mut rig, iced::keyboard::key::Named::Escape);
    assert_eq!(rig.app.state().snapshot.analyzer.tilt_db_per_oct, 2.0);
    assert!(calls_on(&rig, TILT).is_empty(), "nothing written");
    open_list(&mut rig, Setting::Tilt);
    let at = on_row(&rig, Setting::Tilt, 0);
    click(&mut rig, at);
    assert_eq!(rig.app.state().snapshot.analyzer.tilt_db_per_oct, 0.0);
    assert_eq!(
        (calls_on(&rig, TILT).as_str(), undo_depth(&rig)),
        ("bse", 1)
    );
}
