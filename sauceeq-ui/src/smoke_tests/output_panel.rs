//! The output drawer's controls through the app (#13; parts P4a / P4b): the toggles, the
//! Depth slider and (P4b) the output knob — each gesture bracketed and one undo state. On the
//! product rig at 1187 × 712: the drawer opened by a click on its trigger, every press and move
//! through the live tree (`SauceApp::view`), the host calls read from the mock. Expected rects
//! are the drawer design's literals; expected values are the slider law's defaults
//! (answer 4: 200 % over the 101 px groove; our own rule, call 2).

use iced::Rectangle;
use iced::keyboard::{self, Modifiers};

use super::hoverpanel::{Clock, alpha, click};
use super::*;
use crate::app::Message;
use crate::backend::OutputParam;
use crate::bar::OutputEvent;
use crate::hoverpanel::layer::{panel_rect, trigger_rect};
use crate::hoverpanel::output::{self, OutputLook};
use crate::hoverpanel::{Control, Which};

const DEPTH: ParamId = ParamId::Output(OutputParam::GainScale);
const GAIN: ParamId = ParamId::Output(OutputParam::Gain);
/// One pixel of Depth drag (answer 4's default: 200 % over 101 px).
const PER_PX: f64 = 2.0 / 101.0;

/// The rig with the output drawer open by a click on its trigger, at rest, the calls cleared.
fn rig_open() -> Rig {
    let mut rig = Rig::product();
    let mut c = Clock::start(&mut rig);
    let r = trigger_rect(Which::Output, rig.app.regions(), REFERENCE_SIZE);
    click(&mut rig, (r.center_x(), r.center_y()));
    c.to(&mut rig, 20);
    assert_eq!(alpha(&rig, Which::Output), Some(1.0), "open");
    rig.mock.clear_calls();
    rig
}

/// `control`'s press area on the rig (the drawer's layout through `Regions::PRODUCT`).
fn area(rig: &Rig, control: Control) -> Rectangle {
    control
        .rect(rig.app.regions(), REFERENCE_SIZE)
        .expect("a drawer control")
}

/// A press and release at the centre of `control`.
fn click_on(rig: &mut Rig, control: Control) {
    let r = area(rig, control);
    click(rig, (r.center_x(), r.center_y()));
}

fn output(rig: &Rig) -> crate::backend::OutputState {
    rig.app.state().snapshot.output.clone()
}

/// The host calls on `p`, as kinds.
fn on(rig: &Rig, p: ParamId) -> Vec<char> {
    let kinds = call_kinds(rig);
    kinds
        .iter()
        .filter(|(q, _)| *q == p)
        .map(|(_, k)| *k)
        .collect()
}

fn undo(rig: &mut Rig) {
    rig.app.update(Message::Undo);
}

fn set_mods(rig: &mut Rig, mods: Modifiers) {
    rig.send_event(Event::Keyboard(keyboard::Event::ModifiersChanged(mods)));
}

/// A toggle's click: one bracketed gesture on `p`, one undo state, the drawer kept; Undo takes
/// it back. A press on the toggle released elsewhere changes nothing (a click: `Acts::OnClick`).
fn toggle_is_one_gesture(control: Control, p: ParamId, read: fn(&Rig) -> bool, fresh: bool) {
    let mut rig = rig_open();
    assert_eq!(read(&rig), fresh, "{control:?}: fresh");
    let r = area(&rig, control);
    rig.move_to(r.center_x(), r.center_y());
    rig.press();
    assert_eq!(read(&rig), fresh, "{control:?}: nothing on the press");
    rig.move_to(300.0, 300.0);
    rig.release();
    assert_eq!(read(&rig), fresh, "{control:?}: released off it");
    assert!(rig.mock.calls().is_empty(), "{control:?}: no call");
    click_on(&mut rig, control);
    assert_eq!(read(&rig), !fresh, "{control:?}: flipped by the click");
    assert_eq!(on(&rig, p), ['b', 's', 'e'], "{control:?}: one gesture");
    assert_eq!(rig.mock.calls().len(), 3, "{control:?}: nothing else");
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1, "{control:?}: one undo state");
    assert!(rig.app.hover.panels().sticky(Which::Output), "kept open");
    undo(&mut rig);
    assert_eq!(read(&rig), fresh, "{control:?}: undone");
    assert_eq!(undo_depth(&rig), 0);
}

#[test]
fn i13_phase_invert_is_one_bracketed_gesture_and_one_undo_state() {
    let p = ParamId::Output(OutputParam::PhaseInvert);
    toggle_is_one_gesture(Control::PhaseInvert, p, |r| output(r).phase_invert, false);
}

#[test]
fn i13_auto_gain_is_one_bracketed_gesture_and_one_undo_state() {
    let p = ParamId::Output(OutputParam::AutoGain);
    toggle_is_one_gesture(Control::AutoGain, p, |r| output(r).auto_gain, false);
}

/// The meter switch (answer 1, call 3): saved through the backend (its UI map, not a host
/// parameter, `backend::ab::through_host`), bracketed, **no undo state** and nothing dimmed;
/// off hides the whole meter at once (as measured on the reference), on shows it again. A press released
/// off it sends nothing.
#[test]
fn i13_meter_toggle_hides_the_meter() {
    let p = ParamId::Output(OutputParam::Metering);
    assert!(!crate::backend::ab::through_host(p), "not a host parameter");
    let mut rig = rig_open();
    assert!(output(&rig).metering, "fresh: on");
    assert!(!rig.app.meter_draw().off, "fresh: shown");
    let r = area(&rig, Control::Meter);
    rig.move_to(r.center_x(), r.center_y());
    rig.press();
    rig.move_to(300.0, 300.0);
    rig.release();
    assert!(output(&rig).metering, "released off it");
    assert!(rig.mock.calls().is_empty(), "no call");
    let dimmed = rig.app.state().undo.differs_from_preset();
    click_on(&mut rig, Control::Meter);
    assert!(!output(&rig).metering, "off");
    assert_eq!(
        rig.mock.calls(),
        [
            Call::Begin(p),
            Call::Set(p, ParamValue::Bool(false)),
            Call::End(p)
        ]
    );
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 0, "no undo state");
    assert!(rig.app.hover.panels().sticky(Which::Output), "kept open");
    assert!(rig.app.meter_draw().off, "off: hidden");
    assert_eq!(
        rig.app.state().undo.differs_from_preset(),
        dimmed,
        "dims nothing"
    );
    click_on(&mut rig, Control::Meter);
    assert!(output(&rig).metering, "on again");
    assert!(!rig.app.meter_draw().off, "on: shown");
    assert_eq!(undo_depth(&rig), 0, "still no undo state");
    rig.mock.assert_bracketed();
}

/// A meter click after a Depth drag is not folded into the drag's state: Undo takes the Depth
/// back and leaves the meter off (call 3).
#[test]
fn a_meter_click_is_not_folded_into_the_last_undo_state() {
    let mut rig = rig_open();
    depth_drag(&mut rig, &[]);
    depth_drag_moves(&mut rig);
    rig.release();
    assert_eq!(undo_depth(&rig), 1);
    click_on(&mut rig, Control::Meter);
    assert!(!output(&rig).metering);
    assert_eq!(undo_depth(&rig), 1, "the meter adds none");
    undo(&mut rig);
    let o = output(&rig);
    assert_eq!(o.gain_scale, 1.0, "Undo: the Depth back to 100 %");
    assert!(!o.metering, "the meter still off");
    assert_eq!(undo_depth(&rig), 0);
    rig.mock.assert_bracketed();
}

/// A Depth drag through the drawer from (x, y): `steps` columns right of the press.
fn depth_drag(rig: &mut Rig, steps: &[f32]) {
    let r = area(rig, Control::Depth);
    let (x, y) = (r.center_x(), r.center_y());
    rig.move_to(x, y);
    rig.press();
    for dx in steps {
        rig.move_to(x + dx, y);
    }
}

#[test]
fn i13_depth_drag_is_one_gesture_one_undo_state() {
    let mut rig = rig_open();
    depth_drag(&mut rig, &[2.0]);
    assert!(rig.mock.calls().is_empty(), "under the 3 px threshold");
    depth_drag_moves(&mut rig);
    rig.release();
    assert!(
        (output(&rig).gain_scale - 1.5).abs() < 1e-6,
        "+25.25 px = +50 %"
    );
    let calls = on(&rig, DEPTH);
    assert_eq!(calls.first(), Some(&'b'));
    assert_eq!(calls.last(), Some(&'e'));
    assert_eq!(
        calls.iter().filter(|k| **k == 's').count(),
        3,
        "a value per move"
    );
    assert_eq!(calls.len(), 5, "one gesture: {calls:?}");
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1, "one undo state");
    undo(&mut rig);
    assert_eq!(output(&rig).gain_scale, 1.0, "undone to 100 %");
}

/// From a held Depth press: 3 px (the threshold, counted in the travel), 10, then 25.25 px.
fn depth_drag_moves(rig: &mut Rig) {
    let r = area(rig, Control::Depth);
    let (x, y) = (r.center_x(), r.center_y());
    rig.move_to(x + 3.0, y);
    let v = output(rig).gain_scale;
    assert!(
        (v - (1.0 + 3.0 * PER_PX)).abs() < 1e-6,
        "the threshold's move: {v}"
    );
    rig.move_to(x + 10.0, y);
    rig.move_to(x + 25.25, y);
}

// The review's C17 (P4a review C-2): a Depth value whose gesture another source has closed is
// dropped — here the bar's output drag, which closes the open Depth gesture as it begins.
#[test]
fn a_depth_value_after_another_source_closed_its_gesture_is_dropped() {
    let mut rig = rig_open();
    depth_drag(&mut rig, &[]);
    depth_drag_moves(&mut rig);
    assert_eq!(on(&rig, DEPTH).first(), Some(&'b'), "gesture open");
    assert_eq!(undo_depth(&rig), 1, "one state");
    rig.app
        .update(Message::Output(OutputEvent::DragStart(-6.0)));
    assert_eq!(on(&rig, DEPTH).last(), Some(&'e'), "the bar closes Depth's");
    let r = area(&rig, Control::Depth);
    let (x, y) = (r.center_x(), r.center_y());
    rig.move_to(x + 40.0, y);
    rig.move_to(x + 60.0, y);
    rig.release();
    rig.app.update(Message::Output(OutputEvent::DragEnd));
    let v = output(&rig).gain_scale;
    assert!((v - 1.5).abs() < 1e-6, "the value at +25.25 px: {v}");
    let calls = on(&rig, DEPTH);
    let end = calls.iter().position(|k| *k == 'e').expect("an end");
    assert!(
        !calls[end..].contains(&'s'),
        "no value after the end: {calls:?}"
    );
    assert_eq!(calls.iter().filter(|k| **k == 'b').count(), 1, "{calls:?}");
    assert_eq!(calls.iter().filter(|k| **k == 'e').count(), 1, "{calls:?}");
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 2, "the drag and the bar's");
}

// The same rule when Undo closes the drag: Depth back to 100 %, the held press's moves and its
// release send nothing on Depth and push nothing.
#[test]
fn a_depth_value_after_undo_closed_its_gesture_is_dropped() {
    let mut rig = rig_open();
    depth_drag(&mut rig, &[]);
    depth_drag_moves(&mut rig);
    undo(&mut rig);
    assert_eq!(output(&rig).gain_scale, 1.0, "undone mid-drag");
    assert_eq!(undo_depth(&rig), 0);
    rig.mock.assert_bracketed();
    rig.mock.clear_calls();
    let r = area(&rig, Control::Depth);
    let (x, y) = (r.center_x(), r.center_y());
    rig.move_to(x + 40.0, y);
    rig.move_to(x + 60.0, y);
    rig.release();
    assert!(on(&rig, DEPTH).is_empty(), "{:?}", rig.mock.calls());
    assert_eq!(output(&rig).gain_scale, 1.0);
    assert_eq!(undo_depth(&rig), 0, "nothing pushed");
    assert!(rig.app.state().undo.can_redo(), "redo available");
}

// Review condition 5: a Depth drag never joins a bar drag whose release was lost.
#[test]
fn i13_depth_drag_after_a_lost_bar_drag_is_its_own_state() {
    let mut rig = rig_open();
    rig.app
        .update(Message::Output(OutputEvent::DragStart(-6.0)));
    assert_eq!(output(&rig).gain_db, -6.0);
    depth_drag(&mut rig, &[]);
    depth_drag_moves(&mut rig);
    rig.release();
    // The bar's late values and end belong to a closed gesture: dropped.
    rig.app.update(Message::Output(OutputEvent::DragTo(-12.0)));
    rig.app.update(Message::Output(OutputEvent::DragEnd));
    assert_eq!(output(&rig).gain_db, -6.0, "the lost drag's value dropped");
    assert_eq!(
        on(&rig, GAIN),
        ['b', 's', 'e'],
        "the bar's gesture closed once"
    );
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 2, "two states");
    undo(&mut rig);
    let o = output(&rig);
    assert_eq!(
        (o.gain_scale, o.gain_db),
        (1.0, -6.0),
        "Undo takes the Depth only"
    );
}

/// Ctrl+press (C17): 100 % at once as one whole gesture, one undo state; its moves and release
/// change nothing; at 100 % nothing at all.
#[test]
fn i13_depth_ctrl_click_resets_to_100() {
    let mut rig = rig_open();
    depth_drag(&mut rig, &[]);
    depth_drag_moves(&mut rig);
    rig.release();
    rig.mock.clear_calls();
    set_mods(&mut rig, Modifiers::COMMAND);
    let r = area(&rig, Control::Depth);
    rig.move_to(r.x + 15.0, r.center_y());
    rig.press();
    assert_eq!(output(&rig).gain_scale, 1.0, "reset on the press");
    assert_eq!(on(&rig, DEPTH), ['b', 's', 'e']);
    rig.move_to(r.x + 90.0, r.center_y());
    rig.release();
    assert_eq!(output(&rig).gain_scale, 1.0, "the held press drags nothing");
    assert_eq!(rig.mock.calls().len(), 3, "nothing more");
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 2, "the drag and the reset");
    rig.mock.clear_calls();
    click_on(&mut rig, Control::Depth);
    assert!(rig.mock.calls().is_empty(), "already at 100 %");
    assert_eq!(undo_depth(&rig), 2);
    set_mods(&mut rig, Modifiers::empty());
    undo(&mut rig);
    assert!(
        (output(&rig).gain_scale - 1.5).abs() < 1e-6,
        "Undo: the drag's value"
    );
}

/// A click on the groove without a drag changes nothing (our own rule, call 2: relative
/// drag, no jump).
#[test]
fn a_depth_groove_click_without_a_drag_does_nothing() {
    let mut rig = rig_open();
    let r = area(&rig, Control::Depth);
    for x in [r.x + 11.0, r.x + 110.0] {
        click(&mut rig, (x, r.center_y()));
    }
    assert!(rig.mock.calls().is_empty());
    assert_eq!(output(&rig).gain_scale, 1.0);
    assert_eq!(undo_depth(&rig), 0);
}

/// The wheel on Depth (C18): one bracketed gesture and one undo state per event, 2 % a notch
/// (the knobs' 1 % of the range; our own rule, call 2); on a toggle it does nothing.
#[test]
fn a_depth_wheel_notch_is_one_state_per_event() {
    let mut rig = rig_open();
    let wheel = mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
    };
    let r = area(&rig, Control::Depth);
    rig.move_to(r.center_x(), r.center_y());
    rig.send(wheel);
    rig.send(wheel);
    assert!((output(&rig).gain_scale - 1.04).abs() < 1e-9);
    assert_eq!(on(&rig, DEPTH), ['b', 's', 'e', 'b', 's', 'e']);
    assert_eq!(undo_depth(&rig), 2, "one state per notch");
    let t = area(&rig, Control::PhaseInvert);
    rig.move_to(t.center_x(), t.center_y());
    rig.send(wheel);
    assert_eq!(undo_depth(&rig), 2, "the wheel on a toggle");
    rig.mock.assert_bracketed();
}

// K2 (i), C2: a Depth press whose release was lost is ended before the next press acts.
#[test]
fn a_lost_depth_press_is_ended_before_the_next_press_acts() {
    let mut rig = rig_open();
    depth_drag(&mut rig, &[]);
    depth_drag_moves(&mut rig);
    // Its release is lost: the next press lands on Phase invert (the move there is the drag's
    // last, 49.5 px right of the press: the same column as Depth's centre would undo it).
    let t = area(&rig, Control::PhaseInvert);
    rig.move_to(t.x + 110.0, t.center_y());
    let held = output(&rig).gain_scale;
    assert!((held - (1.0 + 49.5 * PER_PX)).abs() < 1e-6, "{held}");
    rig.press();
    assert_eq!(on(&rig, DEPTH).last(), Some(&'e'), "ended at the press");
    rig.release();
    assert!(output(&rig).phase_invert, "the new click acts");
    assert_eq!(output(&rig).gain_scale, held, "the drag's value kept");
    let kinds = call_kinds(&rig);
    let end = kinds.iter().position(|c| *c == (DEPTH, 'e'));
    let phase = ParamId::Output(OutputParam::PhaseInvert);
    let begin = kinds.iter().position(|c| *c == (phase, 'b'));
    assert!(end < begin, "the Depth ends first: {kinds:?}");
    assert_eq!(on(&rig, DEPTH).iter().filter(|k| **k == 'e').count(), 1);
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 2, "the drag and the toggle");
}

// K2 (ii), C1: a Depth drag goes on through a window leave — one gesture, one state.
#[test]
fn a_depth_drag_through_a_window_leave_is_one_gesture_one_state() {
    let mut rig = rig_open();
    depth_drag(&mut rig, &[]);
    depth_drag_moves(&mut rig);
    leave_window(&mut rig);
    let r = area(&rig, Control::Depth);
    let out = Point::new(r.center_x() + 50.5, -40.0);
    rig.send(mouse::Event::CursorMoved { position: out });
    assert!(
        (output(&rig).gain_scale - 2.0).abs() < 1e-6,
        "out of the window"
    );
    rig.send(mouse::Event::ButtonReleased(mouse::Button::Left));
    let calls = on(&rig, DEPTH);
    assert_eq!(calls.iter().filter(|k| **k == 'b').count(), 1, "{calls:?}");
    assert_eq!(calls.iter().filter(|k| **k == 'e').count(), 1, "{calls:?}");
    assert_eq!(calls.last(), Some(&'e'));
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1);
}

const EPS: f32 = 1e-4;

fn near(a: Point, b: (f32, f32)) -> bool {
    (a.x - b.0).abs() < EPS && (a.y - b.1).abs() < EPS
}

fn rect_is(r: Rectangle, (x, y, w, h): (f32, f32, f32, f32)) -> bool {
    [r.x - x, r.y - y, r.width - w, r.height - h]
        .iter()
        .all(|d| d.abs() < EPS)
}

/// A colour's 8-bit RGB.
fn rgb8(c: iced::Color) -> [i32; 3] {
    [c.r, c.g, c.b].map(|v| (v * 255.0).round() as i32)
}

fn close(a: [i32; 3], b: [i32; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 2)
}

/// The slider's parts from the drawer's top-left — well (8, 82) 121 × 26, groove
/// x 10 … 111 rows 10 … 16 inside it, centre mark on the groove's middle (top 3, Ø 3.6), head
/// Ø 9 on row 13 at the value's place (100 % the middle), the fill from the mark to the head
/// (none at 100 %), value `100%`, label `Depth` at (8, 66), value right to 129.
#[test]
fn depth_slider_parts_and_places() {
    let o = Point::ORIGIN;
    let at = |scale| {
        let look = OutputLook {
            gain_scale: scale,
            ..OutputLook::default()
        };
        output::slider(o, &look, None, None)
    };
    let s = at(1.0);
    assert!(rect_is(s.well.rect, (8.0, 82.0, 121.0, 26.0)));
    assert!(rect_is(s.groove, (18.0, 92.0, 101.0, 6.0)));
    assert!(near(s.mark, (68.5, 86.8)), "{:?}", s.mark);
    assert!(near(s.head, (68.5, 95.0)), "{:?}", s.head);
    assert_eq!((s.fill, s.value.as_str()), (None, "100%"));
    let s = at(0.5);
    assert!(near(s.head, (43.25, 95.0)), "{:?}", s.head);
    assert!(rect_is(s.fill.expect("fill"), (43.25, 92.0, 25.25, 6.0)));
    assert_eq!(s.value, "50%");
    let s = at(2.0);
    assert!(near(s.head, (119.0, 95.0)), "{:?}", s.head);
    assert!(rect_is(s.fill.expect("fill"), (68.5, 92.0, 50.5, 6.0)));
    assert_eq!(s.value, "200%");
    assert!(near(at(0.0).head, (18.0, 95.0)));
    assert_eq!(output::DEPTH_TEXT, "Depth");
    assert_eq!(output::DEPTH_LABEL_AT, (8.0, 66.0));
    assert_eq!(output::DEPTH_VALUE_AT, (129.0, 66.0));
    assert_eq!(
        (theme::KNOB_HEAD_PX, theme::KNOB_DEFAULT_DOT_PX),
        (4.5, 1.8)
    );
    let pal = theme::palette();
    assert_eq!(s.well.fill, pal.well, "--c-well");
    // The pointed-at and pressed tints of `--band-multi-pop`.
    let look = OutputLook::default();
    let d = Some(Control::Depth);
    let pointed = output::slider(o, &look, d, None)
        .well
        .tint
        .expect("pointed");
    let pressed = output::slider(o, &look, d, d).well.tint.expect("pressed");
    assert_eq!(rgb8(pointed), rgb8(pal.band_multi_pop));
    assert_eq!((pointed.a, pressed.a), (pal.well_hover, pal.well_press));
    // Drawn: the head in `--c-ink` at its centre, the fill in `--c-brand` after a drag.
    let mut rig = rig_open();
    let well = area(&rig, Control::Depth);
    let head = (well.x + 60.5, well.y + 13.0);
    rig.move_to(300.0, 300.0);
    let img = rig.frame();
    assert!(close(
        rgb(&img, (head.0 as u32, head.1 as u32)),
        rgb8(pal.ink)
    ));
    depth_drag(&mut rig, &[]);
    depth_drag_moves(&mut rig);
    rig.release();
    rig.move_to(300.0, 300.0);
    let img = rig.frame();
    let fill = ((head.0 + 5.0) as u32, (well.y + 12.0) as u32);
    assert!(
        close(rgb(&img, fill), rgb8(pal.brand)),
        "{:?}",
        rgb(&img, fill)
    );
}

/// The toggles' wells from the drawer's top-left — Phase invert (8, 116) 121 wide,
/// Auto gain (8, 147) 66, Meter (79, 147) 50, all 26 high; texts as the design words them; a fresh
/// instance off, off, on; off `--c-well` / `--c-ink-2`, on `--c-chip-on` / `--c-chip-on-text`.
#[test]
fn output_toggles_wells_and_texts() {
    let pal = theme::palette();
    let look = OutputLook::default();
    let t = output::toggles(Point::ORIGIN, &look, None, None);
    let want = [
        (
            Control::PhaseInvert,
            (8.0, 116.0, 121.0, 26.0),
            "Phase invert",
            false,
        ),
        (
            Control::AutoGain,
            (8.0, 147.0, 66.0, 26.0),
            "Auto gain",
            false,
        ),
        (Control::Meter, (79.0, 147.0, 50.0, 26.0), "Meter", true),
    ];
    for (t, (control, rect, text, on)) in t.iter().zip(want) {
        assert_eq!((t.control, t.text), (control, text));
        assert!(rect_is(t.well.rect, rect), "{control:?}");
        let roles = if on {
            (pal.bar_chip_on, pal.bar_chip_on_text)
        } else {
            (pal.well, pal.ink_2)
        };
        assert_eq!((t.well.fill, t.ink), roles, "{control:?}");
        assert_eq!(t.well.tint, None);
    }
    let all_on = OutputLook {
        phase_invert: true,
        auto_gain: true,
        metering: false,
        ..look
    };
    let p = Some(Control::AutoGain);
    let t = output::toggles(Point::ORIGIN, &all_on, p, p);
    assert_eq!(t[0].well.fill, pal.bar_chip_on);
    assert_eq!(t[2].well.fill, pal.well);
    assert_eq!(t[1].well.tint.map(|c| c.a), Some(pal.well_press), "pressed");
    // Drawn: the Meter well on, Phase invert off, then swapped by two clicks.
    let mut rig = rig_open();
    let spot = |rig: &Rig, c: Control| {
        let r = area(rig, c);
        ((r.x + 3.0) as u32, (r.center_y()) as u32)
    };
    rig.move_to(300.0, 300.0);
    let img = rig.frame();
    let (meter, phase) = (spot(&rig, Control::Meter), spot(&rig, Control::PhaseInvert));
    assert!(close(rgb(&img, meter), rgb8(pal.bar_chip_on)));
    assert!(close(rgb(&img, phase), rgb8(pal.well)));
    click_on(&mut rig, Control::Meter);
    click_on(&mut rig, Control::PhaseInvert);
    rig.move_to(300.0, 300.0);
    let img = rig.frame();
    assert!(close(rgb(&img, meter), rgb8(pal.well)));
    assert!(close(rgb(&img, phase), rgb8(pal.bar_chip_on)));
}

/// No pan control and no cell kept — five controls, and the drawer ends 8 px under
/// the toggles' row (147 + 26 + 8 = 181, the drawer's height).
#[test]
fn output_drawer_has_no_pan_control() {
    assert_eq!(Control::OUTPUT.len(), 5);
    let d = panel_rect(Which::Output, &Regions::PRODUCT, REFERENCE_SIZE);
    assert_eq!(d.height, 181.0);
    let bottom = Control::OUTPUT
        .iter()
        .map(|c| c.area().y + c.area().height)
        .fold(0.0, f32::max);
    assert_eq!(bottom + 8.0, 181.0);
}

// ---- The output knob (part P4b) ----
//
// Expected values are the knob's map (C21; measured: 36·h dB above h = −0.6, h = 2n − 1) at the
// band knobs' rates (`knob::constants`: 200 px of slow drag for the whole travel, 1 % a wheel
// notch, Shift a tenth): one pixel up = 0.005 of the travel = 0.18 dB on the linear part.

/// The knob's press area's centre on the rig.
fn knob_centre(rig: &Rig) -> (f32, f32) {
    let r = area(rig, Control::OutputKnob);
    (r.center_x(), r.center_y())
}

fn gain(rig: &Rig) -> f64 {
    output(rig).gain_db
}

#[track_caller]
fn gain_is(rig: &Rig, db: f64) {
    let g = gain(rig);
    assert!(
        g == db || (g - db).abs() < 1e-9,
        "output gain {g}, want {db}"
    );
}

/// A press on the knob's centre and moves `ups` px above it, held.
fn knob_drag(rig: &mut Rig, ups: &[f32]) {
    let (x, y) = knob_centre(rig);
    rig.move_to(x, y);
    rig.press();
    for up in ups {
        rig.move_to(x, y - up);
    }
}

fn wheel(rig: &mut Rig, delta: mouse::ScrollDelta) {
    rig.send(mouse::Event::WheelScrolled { delta });
}

/// Waits out the double-click window, so the next knob press is a single press (the layer
/// stamps presses with the wall clock; the band knobs' machine starts no turn on the second press
/// of a double-click).
fn past_double_click() {
    let ms = crate::knob::constants::DOUBLE_CLICK_MS as u64 + 20;
    std::thread::sleep(std::time::Duration::from_millis(ms));
}

/// A drag on the knob is one host gesture (begun at its first change, a value per move, ended
/// on the release) and one undo state; Undo takes it back to 0 dB. A press and release with no
/// move sends nothing.
#[test]
fn i13_output_knob_drag_is_one_gesture() {
    let mut rig = rig_open();
    let c = knob_centre(&rig);
    click(&mut rig, c);
    assert!(rig.mock.calls().is_empty(), "a click without a move");
    past_double_click();
    knob_drag(&mut rig, &[10.0]);
    gain_is(&rig, 3.6);
    rig.move_to(c.0 + 30.0, c.1 - 20.0);
    gain_is(&rig, 7.2);
    rig.move_to(c.0, c.1 - 30.0);
    rig.release();
    gain_is(&rig, 10.8);
    assert_eq!(on(&rig, GAIN), ['b', 's', 's', 's', 'e'], "one gesture");
    assert_eq!(rig.mock.calls().len(), 5, "nothing else");
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1, "one undo state");
    assert!(rig.app.hover.panels().sticky(Which::Output), "kept open");
    // Down past the bottom: −∞ (the host's floor), the travel's end.
    past_double_click();
    knob_drag(&mut rig, &[-200.0]);
    rig.release();
    gain_is(&rig, f64::NEG_INFINITY);
    assert_eq!(undo_depth(&rig), 2);
    undo(&mut rig);
    gain_is(&rig, 10.8);
    undo(&mut rig);
    gain_is(&rig, 0.0);
}

/// Ctrl+press: 0 dB at once as one whole gesture and one undo state; its moves and release
/// change nothing; at 0 dB, nothing at all.
#[test]
fn i13_output_knob_ctrl_click_resets_to_0_db() {
    let mut rig = rig_open();
    knob_drag(&mut rig, &[20.0]);
    rig.release();
    gain_is(&rig, 7.2);
    rig.mock.clear_calls();
    set_mods(&mut rig, Modifiers::COMMAND);
    knob_drag(&mut rig, &[]);
    gain_is(&rig, 0.0);
    assert_eq!(on(&rig, GAIN), ['b', 's', 'e'], "reset on the press");
    let c = knob_centre(&rig);
    rig.move_to(c.0, c.1 - 40.0);
    rig.release();
    gain_is(&rig, 0.0);
    assert_eq!(rig.mock.calls().len(), 3, "the held press drags nothing");
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 2, "the drag and the reset");
    rig.mock.clear_calls();
    click(&mut rig, c);
    assert!(rig.mock.calls().is_empty(), "already at 0 dB");
    assert_eq!(undo_depth(&rig), 2);
    set_mods(&mut rig, Modifiers::empty());
    undo(&mut rig);
    gain_is(&rig, 7.2);
}

/// The wheel on the knob (C20, decided: as the band knobs): one bracketed gesture and one undo
/// state per event — two notches are two states; Shift a tenth; a touchpad's 20 px one notch;
/// down lowers; a host change between turns is where the next notch starts.
#[test]
fn i13_output_knob_wheel_is_one_state_per_notch() {
    let mut rig = rig_open();
    let c = knob_centre(&rig);
    rig.move_to(c.0, c.1);
    let lines = |y| mouse::ScrollDelta::Lines { x: 0.0, y };
    wheel(&mut rig, lines(1.0));
    wheel(&mut rig, lines(1.0));
    gain_is(&rig, 1.44);
    assert_eq!(on(&rig, GAIN), ['b', 's', 'e', 'b', 's', 'e']);
    assert_eq!(undo_depth(&rig), 2, "one state per notch");
    set_mods(&mut rig, Modifiers::SHIFT);
    wheel(&mut rig, lines(1.0));
    gain_is(&rig, 1.512);
    set_mods(&mut rig, Modifiers::empty());
    wheel(&mut rig, mouse::ScrollDelta::Pixels { x: 0.0, y: -20.0 });
    gain_is(&rig, 0.792);
    assert_eq!(undo_depth(&rig), 4);
    rig.mock.assert_bracketed();
    undo(&mut rig);
    gain_is(&rig, 1.512);
    assert!(rig.mock.host_set(GAIN, ParamValue::Float(-6.0)));
    rig.app.update(Message::HostChanged);
    gain_is(&rig, -6.0);
    wheel(&mut rig, lines(1.0));
    gain_is(&rig, -6.0 + 0.72);
}

// C19 and review condition 5: a knob drag never joins a bar drag whose release was lost — the
// knob's begin is another owner's (`Owner::OutputPanel`, the bar's `Owner::Bar`) on the same
// parameter, so the stale rule (`stale_for`) ends the bar's gesture before the knob's begins;
// the bar's late value and end are dropped. And the other way: the bar's drag begun while a
// knob turn is held ends the turn, and the turn's later moves send nothing.
#[test]
fn i13_output_knob_drag_after_a_lost_bar_drag_is_its_own_state() {
    let mut rig = rig_open();
    rig.app
        .update(Message::Output(OutputEvent::DragStart(-6.0)));
    gain_is(&rig, -6.0);
    knob_drag(&mut rig, &[10.0]);
    // −6 dB is travel 5/12; 10 px up adds 0.05: h = −1/15, −2.4 dB.
    gain_is(&rig, -2.4);
    rig.release();
    rig.app.update(Message::Output(OutputEvent::DragTo(-12.0)));
    rig.app.update(Message::Output(OutputEvent::DragEnd));
    gain_is(&rig, -2.4);
    assert_eq!(
        on(&rig, GAIN),
        ['b', 's', 'e', 'b', 's', 'e'],
        "the bar's gesture closed before the knob's began"
    );
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 2, "two states");
    undo(&mut rig);
    gain_is(&rig, -6.0);
    undo(&mut rig);
    gain_is(&rig, 0.0);
    // The other way round.
    rig.mock.clear_calls();
    past_double_click();
    knob_drag(&mut rig, &[10.0]);
    gain_is(&rig, 3.6);
    rig.app
        .update(Message::Output(OutputEvent::DragStart(-6.0)));
    let c = knob_centre(&rig);
    rig.move_to(c.0, c.1 - 50.0);
    rig.release();
    rig.app.update(Message::Output(OutputEvent::DragEnd));
    gain_is(&rig, -6.0);
    assert_eq!(on(&rig, GAIN), ['b', 's', 'e', 'b', 's', 'e']);
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 2, "the turn's state and the bar's");
    undo(&mut rig);
    gain_is(&rig, 3.6);
}

// C2: a knob press whose release was lost is ended before the next press acts.
#[test]
fn a_lost_knob_press_is_ended_before_the_next_press_acts() {
    let mut rig = rig_open();
    knob_drag(&mut rig, &[10.0]);
    let t = area(&rig, Control::PhaseInvert);
    // The drag's last move, then the next press there (its release lost).
    rig.move_to(t.center_x(), t.center_y());
    let held = gain(&rig);
    rig.press();
    assert_eq!(on(&rig, GAIN).last(), Some(&'e'), "ended at the press");
    rig.release();
    assert!(output(&rig).phase_invert, "the new click acts");
    assert_eq!(gain(&rig), held, "the turn's value kept");
    let kinds = call_kinds(&rig);
    let end = kinds.iter().position(|c| *c == (GAIN, 'e'));
    let phase = ParamId::Output(OutputParam::PhaseInvert);
    let begin = kinds.iter().position(|c| *c == (phase, 'b'));
    assert!(end < begin, "the knob's turn ends first: {kinds:?}");
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 2, "the turn and the toggle");
}

/// `input` straight into the app, as the layer publishes it — a press with no `lost`, so the
/// app's own end-first rule is what is under test, not the layer's `Input::Cancel` (C2, C19).
fn drawer(rig: &mut Rig, input: crate::hoverpanel::Input) {
    rig.app.update(Message::Drawer(input));
}

fn press_on(rig: &mut Rig, control: Control, pos: Point) {
    let (at, mods, lost) = (std::time::Instant::now(), Modifiers::empty(), None);
    let input = crate::hoverpanel::Input::Press {
        control,
        lost,
        at,
        pos,
        mods,
    };
    drawer(rig, input);
}

fn move_on(rig: &mut Rig, control: Control, pos: Point) {
    let mods = Modifiers::empty();
    drawer(rig, crate::hoverpanel::Input::Move { control, pos, mods });
}

fn notch_on(rig: &mut Rig, control: Control) {
    let (delta, mods) = (
        mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
        Modifiers::empty(),
    );
    drawer(
        rig,
        crate::hoverpanel::Input::Wheel {
            control,
            delta,
            mods,
        },
    );
}

/// The position of the first `kind` call on `p`.
fn first(rig: &Rig, p: ParamId, kind: char) -> Option<usize> {
    call_kinds(rig).iter().position(|c| *c == (p, kind))
}

// P4b review K-1 (C19): the knob and Depth share `Owner::OutputPanel`. A Depth drag whose release
// was lost, then a knob drag: the Depth gesture ends at the knob's press, the knob's turn is its
// own gesture and undo state, and the Depth's press is gone (a later notch on Depth acts).
#[test]
fn k1_a_knob_drag_after_a_lost_depth_release_is_its_own_state() {
    let mut rig = rig_open();
    let d = area(&rig, Control::Depth);
    let (x, y) = (d.center_x(), d.center_y());
    press_on(&mut rig, Control::Depth, Point::new(x, y));
    move_on(&mut rig, Control::Depth, Point::new(x + 3.0, y));
    move_on(&mut rig, Control::Depth, Point::new(x + 10.0, y));
    assert_eq!(on(&rig, DEPTH), ['b', 's', 's']);
    let held = output(&rig).gain_scale;
    assert!((held - (1.0 + 10.0 * PER_PX)).abs() < 1e-6, "{held}");
    // Its release is lost; the knob's press, then a 10 px turn up and its release.
    let c = knob_centre(&rig);
    press_on(&mut rig, Control::OutputKnob, Point::new(c.0, c.1));
    assert_eq!(on(&rig, DEPTH), ['b', 's', 's', 'e'], "ended at the press");
    move_on(&mut rig, Control::OutputKnob, Point::new(c.0, c.1 - 10.0));
    gain_is(&rig, 3.6);
    let release = crate::hoverpanel::Input::Release {
        control: Control::OutputKnob,
        on: None,
        at: std::time::Instant::now(),
        pos: None,
    };
    drawer(&mut rig, release);
    assert_eq!(on(&rig, GAIN), ['b', 's', 'e'], "the turn's own gesture");
    assert_eq!(
        on(&rig, DEPTH),
        ['b', 's', 's', 'e'],
        "nothing more on Depth"
    );
    assert!(first(&rig, DEPTH, 'e') < first(&rig, GAIN, 'b'));
    assert_eq!(output(&rig).gain_scale, held, "the drag's value kept");
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 2, "the drag and the turn");
    notch_on(&mut rig, Control::Depth);
    assert!(
        (output(&rig).gain_scale - (held + 0.02)).abs() < 1e-9,
        "Depth free"
    );
    assert_eq!(undo_depth(&rig), 3);
    undo(&mut rig);
    undo(&mut rig);
    gain_is(&rig, 0.0);
    assert_eq!(output(&rig).gain_scale, held, "the turn undone alone");
    undo(&mut rig);
    assert_eq!(output(&rig).gain_scale, 1.0);
}

// K-1, the reverse: a knob turn whose release was lost, then a Depth drag — the turn ends at
// Depth's press, Depth's drag is its own gesture and undo state, and the knob's press is gone (a
// later notch on the knob acts).
#[test]
fn k1_a_depth_drag_after_a_lost_knob_release_is_its_own_state() {
    let mut rig = rig_open();
    let c = knob_centre(&rig);
    press_on(&mut rig, Control::OutputKnob, Point::new(c.0, c.1));
    move_on(&mut rig, Control::OutputKnob, Point::new(c.0, c.1 - 10.0));
    gain_is(&rig, 3.6);
    assert_eq!(on(&rig, GAIN), ['b', 's']);
    // Its release is lost; Depth's press, a drag 10 px right and its release.
    let d = area(&rig, Control::Depth);
    let (x, y) = (d.center_x(), d.center_y());
    press_on(&mut rig, Control::Depth, Point::new(x, y));
    assert_eq!(on(&rig, GAIN), ['b', 's', 'e'], "ended at the press");
    move_on(&mut rig, Control::Depth, Point::new(x + 3.0, y));
    move_on(&mut rig, Control::Depth, Point::new(x + 10.0, y));
    drawer(
        &mut rig,
        crate::hoverpanel::Input::Cancel {
            control: Control::Depth,
        },
    );
    assert!((output(&rig).gain_scale - (1.0 + 10.0 * PER_PX)).abs() < 1e-6);
    assert_eq!(
        on(&rig, DEPTH),
        ['b', 's', 's', 'e'],
        "the drag's own gesture"
    );
    assert_eq!(on(&rig, GAIN), ['b', 's', 'e'], "nothing more on the gain");
    assert!(first(&rig, GAIN, 'e') < first(&rig, DEPTH, 'b'));
    gain_is(&rig, 3.6);
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 2, "the turn and the drag");
    notch_on(&mut rig, Control::OutputKnob);
    gain_is(&rig, 3.6 + 0.72);
    assert_eq!(undo_depth(&rig), 3, "the knob free");
    undo(&mut rig);
    undo(&mut rig);
    assert_eq!(output(&rig).gain_scale, 1.0);
    gain_is(&rig, 3.6);
}

// P4b review K-2 (decided: guard): a wheel notch on Depth during a held knob turn does nothing —
// no call, no state — and the turn goes on: its next move still sets the gain, its release ends
// its one gesture. Once released, Depth takes the wheel again.
#[test]
fn k2_a_depth_notch_during_a_knob_drag_is_ignored() {
    let mut rig = rig_open();
    knob_drag(&mut rig, &[10.0]);
    gain_is(&rig, 3.6);
    let d = area(&rig, Control::Depth);
    rig.move_to(d.center_x(), d.center_y());
    let (calls, g) = (rig.mock.calls().len(), gain(&rig));
    wheel(&mut rig, mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 });
    assert_eq!(rig.mock.calls().len(), calls, "no call from the notch");
    assert_eq!((gain(&rig), output(&rig).gain_scale), (g, 1.0));
    // The turn is relative: back 20 px above the press is +0.1 of the travel, 7.2 dB.
    let c = knob_centre(&rig);
    rig.move_to(c.0, c.1 - 20.0);
    gain_is(&rig, 7.2);
    rig.release();
    assert_eq!(on(&rig, GAIN), ['b', 's', 's', 's', 'e'], "one gesture");
    assert!(on(&rig, DEPTH).is_empty());
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1, "one undo state");
    rig.move_to(d.center_x(), d.center_y());
    wheel(&mut rig, mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 });
    assert!(
        (output(&rig).gain_scale - 1.02).abs() < 1e-9,
        "released: Depth acts"
    );
}

// K-2, the reverse: a notch on the knob during a held Depth drag does nothing, and the drag
// goes on; once released, the knob takes the wheel again.
#[test]
fn k2_a_knob_notch_during_a_depth_drag_is_ignored() {
    let mut rig = rig_open();
    depth_drag(&mut rig, &[]);
    depth_drag_moves(&mut rig);
    let c = knob_centre(&rig);
    rig.move_to(c.0, c.1);
    let (calls, v) = (rig.mock.calls().len(), output(&rig).gain_scale);
    wheel(&mut rig, mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 });
    assert_eq!(rig.mock.calls().len(), calls, "no call from the notch");
    assert_eq!((gain(&rig), output(&rig).gain_scale), (0.0, v));
    let d = area(&rig, Control::Depth);
    rig.move_to(d.center_x() + 10.0, d.center_y());
    assert!((output(&rig).gain_scale - (1.0 + 10.0 * PER_PX)).abs() < 1e-6);
    rig.release();
    let calls = on(&rig, DEPTH);
    assert_eq!(calls.iter().filter(|k| **k == 'b').count(), 1, "{calls:?}");
    assert_eq!(calls.iter().filter(|k| **k == 'e').count(), 1, "{calls:?}");
    assert_eq!(calls.last(), Some(&'e'));
    assert!(on(&rig, GAIN).is_empty());
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1, "one undo state");
    rig.move_to(c.0, c.1);
    wheel(&mut rig, mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 });
    gain_is(&rig, 0.72);
}

// C1: a knob drag goes on through a window leave — its moves out of the window still turn it,
// its release there ends it: one gesture, one state.
#[test]
fn a_knob_drag_goes_on_through_a_window_leave() {
    let mut rig = rig_open();
    knob_drag(&mut rig, &[10.0]);
    leave_window(&mut rig);
    let c = knob_centre(&rig);
    let out = Point::new(c.0, c.1 - 30.0 - 400.0);
    assert!(out.y < 0.0, "out of the window");
    rig.send(mouse::Event::CursorMoved { position: out });
    gain_is(&rig, 36.0);
    rig.send(mouse::Event::ButtonReleased(mouse::Button::Left));
    assert_eq!(on(&rig, GAIN), ['b', 's', 's', 'e'], "one gesture");
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1);
}

// C3 (P1 review l. 35 – 37): Shift taken during the turn reaches the next move — that move's
// travel at a tenth of the rate; let go, the full rate again.
#[test]
fn shift_taken_mid_turn_reaches_the_next_knob_move() {
    let mut rig = rig_open();
    knob_drag(&mut rig, &[10.0]);
    gain_is(&rig, 3.6);
    set_mods(&mut rig, Modifiers::SHIFT);
    let c = knob_centre(&rig);
    rig.move_to(c.0, c.1 - 20.0);
    gain_is(&rig, 3.96);
    set_mods(&mut rig, Modifiers::empty());
    rig.move_to(c.0, c.1 - 30.0);
    gain_is(&rig, 7.56);
    rig.release();
    assert_eq!(on(&rig, GAIN), ['b', 's', 's', 's', 'e']);
    assert_eq!(undo_depth(&rig), 1);
}

/// A double-click on the knob: 0 dB on the second press as one whole gesture and one undo
/// state, no typed field; the second press held and dragged turns nothing; at 0 dB the same
/// double-click changes nothing (no call, no state).
#[test]
fn a_double_click_on_the_output_knob_resets_to_0_db() {
    let mut rig = rig_open();
    knob_drag(&mut rig, &[20.0]);
    rig.release();
    gain_is(&rig, 7.2);
    rig.mock.clear_calls();
    // At once on the drag's press point: the drag started no pair, so this is a first click.
    let c = knob_centre(&rig);
    click(&mut rig, c);
    assert!(rig.mock.calls().is_empty(), "the first press: a click");
    rig.press();
    gain_is(&rig, 0.0);
    assert_eq!(on(&rig, GAIN), ['b', 's', 'e'], "reset on the second press");
    rig.move_to(c.0, c.1 - 20.0);
    rig.release();
    gain_is(&rig, 0.0);
    assert_eq!(rig.mock.calls().len(), 3, "the held press turns nothing");
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 2, "the drag and the reset");
    assert!(rig.app.entry().is_none(), "no typed entry");
    assert!(rig.app.hover.panels().sticky(Which::Output), "kept open");
    past_double_click();
    rig.mock.clear_calls();
    click(&mut rig, c);
    click(&mut rig, c);
    assert!(rig.mock.calls().is_empty(), "already at 0 dB");
    assert_eq!(undo_depth(&rig), 2);
    undo(&mut rig);
    gain_is(&rig, 7.2);
}

/// A knob drag, then a press at once on the drag's press point (under 500 ms, the same spot): a
/// fresh turn, never a reset — a press that turned the knob starts no double-click. Then the
/// same on Depth: a drag past its threshold, a press at once where it began, a second drag.
#[test]
fn a_press_at_once_after_a_drag_is_no_double_click() {
    let mut rig = rig_open();
    let start = std::time::Instant::now();
    knob_drag(&mut rig, &[20.0]);
    rig.release();
    gain_is(&rig, 7.2);
    knob_drag(&mut rig, &[10.0]);
    rig.release();
    gain_is(&rig, 10.8);
    assert_eq!(
        on(&rig, GAIN),
        ['b', 's', 'e', 'b', 's', 'e'],
        "two turns, no reset"
    );
    assert_eq!(undo_depth(&rig), 2);
    rig.mock.clear_calls();
    let r = area(&rig, Control::Depth);
    let (x, y) = (r.center_x(), r.center_y());
    for _ in 0..2 {
        rig.move_to(x, y);
        rig.press();
        rig.move_to(x + 10.0, y);
        rig.release();
    }
    let took = start.elapsed().as_secs_f64() * 1000.0;
    assert!(took < crate::widgets::pairing::DOUBLE_CLICK_MS, "{took} ms");
    let want = 1.0 + 20.0 * PER_PX;
    assert!(
        (output(&rig).gain_scale - want).abs() < 1e-6,
        "two Depth drags, no reset"
    );
    assert_eq!(on(&rig, DEPTH), ['b', 's', 'e', 'b', 's', 'e']);
    assert_eq!(undo_depth(&rig), 4);
}

/// A double-click on Depth: 100 % on the second press as one whole gesture and one undo state;
/// the second press held and dragged moves nothing; at 100 % nothing at all. The knob and Depth
/// count their presses apart: a knob click, then a Depth press, is no double-click.
#[test]
fn a_double_click_on_depth_resets_to_100() {
    let mut rig = rig_open();
    depth_drag(&mut rig, &[]);
    depth_drag_moves(&mut rig);
    rig.release();
    assert!((output(&rig).gain_scale - 1.5).abs() < 1e-6);
    rig.mock.clear_calls();
    let r = area(&rig, Control::Depth);
    click(&mut rig, (r.x + 15.0, r.center_y()));
    assert!(rig.mock.calls().is_empty(), "the first press: a click");
    rig.press();
    assert_eq!(output(&rig).gain_scale, 1.0, "reset on the second press");
    assert_eq!(on(&rig, DEPTH), ['b', 's', 'e']);
    rig.move_to(r.x + 90.0, r.center_y());
    rig.release();
    assert_eq!(output(&rig).gain_scale, 1.0, "the held press drags nothing");
    assert_eq!(rig.mock.calls().len(), 3, "nothing more");
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 2, "the drag and the reset");
    past_double_click();
    rig.mock.clear_calls();
    click_on(&mut rig, Control::Depth);
    click_on(&mut rig, Control::Depth);
    assert!(rig.mock.calls().is_empty(), "already at 100 %");
    assert_eq!(undo_depth(&rig), 2);
    undo(&mut rig);
    assert!(
        (output(&rig).gain_scale - 1.5).abs() < 1e-6,
        "Undo: the drag's value"
    );
    // A knob click, then a Depth press at once: no reset.
    past_double_click();
    rig.mock.clear_calls();
    let c = knob_centre(&rig);
    click(&mut rig, c);
    click_on(&mut rig, Control::Depth);
    assert!(
        (output(&rig).gain_scale - 1.5).abs() < 1e-6,
        "no double-click across controls"
    );
    assert!(rig.mock.calls().is_empty());
}

/// The knob's place: the disc 50 × 50 at (8, 8) of the drawer (its press area), its label
/// `Output gain` at (66, 15) and its value at (66, 31), both from the disc + 58; both texts end
/// above y 58 (the look test's output probe, P4a review l. 67 – 72).
#[test]
fn output_knob_place_label_and_value() {
    let d = output::knob::dial(Point::ORIGIN, 0.0, None);
    assert!(rect_is(d.rect, (8.0, 8.0, 50.0, 50.0)), "{:?}", d.rect);
    assert_eq!(d.rect, Control::OutputKnob.area(), "the press area");
    assert!(near(d.centre, (33.0, 33.0)));
    assert!(near(d.label_at, (66.0, 15.0)), "{:?}", d.label_at);
    assert!(near(d.value_at, (66.0, 31.0)), "{:?}", d.value_at);
    assert_eq!(output::knob::TEXT_X, 58.0);
    let value_px = crate::panel::constants::VALUE_TEXT_PX;
    assert!(31.0 + value_px < 58.0 && 15.0 + 10.5 < 58.0);
    // On the rig: from the drawer's own origin.
    let rig = rig_open();
    let o = panel_rect(Which::Output, rig.app.regions(), REFERENCE_SIZE).position();
    let d = output::knob::dial(o, 0.0, None);
    assert_eq!(d.rect, area(&rig, Control::OutputKnob));
    assert!(near(d.label_at, (o.x + 66.0, o.y + 15.0)));
}

/// The band knobs' parts on the drawer — disc `--bc-well` Ø 50, the arc in
/// `--out-dial-arc` (= `--c-brand`) from 0 dB at mid-travel (0°) to the value, the default dot
/// at 0° r 23.6, the head on the arc's radius 19 at the value's angle (−140° … +140°); its
/// pointed-at and pressed tint `--out-dial-hover` (= `--band-multi-pop`) at the wells' two
/// opacities. Drawn: the head in `--c-ink`, the arc in `--c-brand` after a drag.
#[test]
fn output_knob_has_the_band_knobs_parts() {
    let pal = theme::palette();
    let at = |db| output::knob::dial(Point::ORIGIN, db, None);
    let d = at(0.0);
    assert_eq!(
        (d.disc, d.arc_colour, d.arc),
        (pal.knob_body_top, pal.brand, None)
    );
    assert!(near(d.head, (33.0, 14.0)), "{:?}", d.head);
    assert!(near(d.dot, (33.0, 9.4)), "{:?}", d.dot);
    let d = at(36.0);
    assert_eq!(d.arc, Some((0.0, 140.0)));
    assert!(near(d.head, (45.212_97, 47.554_84)), "{:?}", d.head);
    let d = at(f64::NEG_INFINITY);
    assert_eq!(d.arc, Some((-140.0, 0.0)));
    assert!(near(d.head, (20.787_03, 47.554_84)), "{:?}", d.head);
    assert_eq!(at(18.0).arc, Some((0.0, 70.0)));
    // −21.6 dB, the map's knee: travel 0.2, −84°.
    let knee = at(-21.6).head;
    assert!(near(knee, (14.104_08, 31.013_96)), "{knee:?}");
    let k = Some(Control::OutputKnob);
    let tint = |pointed, pressed| output::tint(Control::OutputKnob, pointed, pressed);
    let (hover, press) = (
        tint(k, None).expect("pointed"),
        tint(k, k).expect("pressed"),
    );
    assert_eq!(rgb8(hover), rgb8(pal.band_multi_pop));
    assert_eq!((hover.a, press.a), (pal.well_hover, pal.well_press));
    let look = OutputLook::default();
    let d = output::knob::dial(Point::ORIGIN, look.gain_db, Some(press));
    assert_eq!(d.tint, Some(press));
    // Drawn on the rig.
    let mut rig = rig_open();
    let c = knob_centre(&rig);
    rig.move_to(300.0, 300.0);
    let img = rig.frame();
    let head = (c.0 as u32, (c.1 - 19.0) as u32);
    assert!(
        close(rgb(&img, head), rgb8(pal.ink)),
        "{:?}",
        rgb(&img, head)
    );
    knob_drag(&mut rig, &[30.0]);
    rig.release();
    rig.move_to(300.0, 300.0);
    // +10.8 dB: travel 0.65, the head at 42°; the arc's middle at 21°.
    let img = rig.frame();
    let (s, co) = 21f32.to_radians().sin_cos();
    let arc = ((c.0 + 19.0 * s) as u32, (c.1 - 19.0 * co) as u32);
    assert!(
        close(rgb(&img, arc), rgb8(pal.brand)),
        "{:?}",
        rgb(&img, arc)
    );
}

/// The knob's texts: its label is `Output gain`; its value is the bar's output text
/// (its second part, in the bar's form; `-INF dB` at the floor) — `0.0 dB` at 0,
/// `-9.7 dB` at −9.72, `-INF dB` at −∞ and at the host's −100 dB floor.
#[test]
fn output_knob_label_and_value_texts() {
    assert_eq!(output::knob::LABEL_TEXT, "Output gain");
    let value = |db| output::knob::dial(Point::ORIGIN, db, None).value;
    for (db, text) in [
        (0.0, "0.0 dB"),
        (-0.04, "0.0 dB"),
        (-9.72, "-9.7 dB"),
        (-10.08, "-10 dB"),
        (-21.6, "-22 dB"),
        (36.0, "+36 dB"),
        (f64::NEG_INFINITY, "-INF dB"),
        (-100.0, "-INF dB"),
    ] {
        assert_eq!(value(db), text, "{db}");
    }
    for i in -40..=12 {
        let db = f64::from(i) * 3.0 + 0.37;
        assert_eq!(value(db), crate::bar::output::output_gain_text(db), "{db}");
    }
}
