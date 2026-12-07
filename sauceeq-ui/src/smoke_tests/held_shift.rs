//! Issue #38 through the app: a control that appears while Shift or Ctrl is held knows it.
//!
//! The shell reports a modifier only when it changes (`keys::held_after`), so a widget created
//! after the `ModifiersChanged` never hears of it unless it starts from what the shell last
//! reported (`keys::held_now`, kept by the window's root `keys::HeldWatch`). Each test sends its
//! script **before** the surface exists, brings the surface up by the user's own action (a click
//! on a dot, the pointer onto a dot, the drawer's click), then drags it; the values are each
//! surface's own normal and fine literals (issue #16's, `modifiers_focus`).

use iced::advanced::clipboard;
use iced::keyboard::{self, Modifiers};
use iced::widget::{Space, column};
use iced::{Element, Event, Point, Size, mouse, window};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;

use super::hoverpanel::{Clock, alpha, click};
use super::{Rig, bar_point, headless, rig_with_bell_by, undo_depth};
use crate::backend::{BandParam, Call, ParamId};
use crate::bar::layout::{Content, Readout};
use crate::entry;
use crate::hoverpanel::layer::trigger_rect;
use crate::hoverpanel::{Control, Which};
use crate::keys::HeldWatch;
use crate::panel::{KnobId, Model, widget};
use crate::param_display::input::Target;
use crate::param_display::layout::Field;
use crate::scenes::REFERENCE_SIZE;
use crate::widgets::drag_value::{Delta, DragOutput, DragValue};

fn held(m: Modifiers) -> Event {
    Event::Keyboard(keyboard::Event::ModifiersChanged(m))
}

const LOST: Event = Event::Window(window::Event::Unfocused);
const BACK: Event = Event::Window(window::Event::Focused);

/// The scripts sent before the surface exists: what they are, the events, and whether the drag
/// after them is fine (Shift held as far as the app can know).
fn scripts() -> [(&'static str, Vec<Event>, bool); 5] {
    let shift = Modifiers::SHIFT;
    [
        ("nothing held", vec![], false),
        ("Shift held", vec![held(shift)], true),
        (
            "Shift, then released",
            vec![held(shift), held(Modifiers::empty())],
            false,
        ),
        (
            "Shift, focus lost and back",
            vec![held(shift), LOST, BACK],
            false,
        ),
        (
            "Shift, focus lost and back, Shift still held",
            vec![held(shift), LOST, BACK, held(shift)],
            true,
        ),
    ]
}

/// Each script before `drag` on a fresh rig: the value the drag left is `normal` or `fine`.
#[track_caller]
fn each_script(surface: &str, drag: impl Fn(Vec<Event>) -> f64, normal: f64, fine: f64) {
    let mut wrong = Vec::new();
    for (what, script, is_fine) in scripts() {
        let got = drag(script);
        let want = if is_fine { fine } else { normal };
        if (got - want).abs() >= 1e-12 {
            wrong.push(format!("{what}: {got}, want {want}"));
        }
    }
    assert!(wrong.is_empty(), "{surface}: {wrong:#?}");
}

fn send_all(rig: &mut Rig, events: Vec<Event>) {
    for e in events {
        rig.send_event(e);
    }
}

/// A press at `(x, y)`, moves 10 and 20 px up, the release.
fn drag_up_20(rig: &mut Rig, (x, y): (f32, f32)) {
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 10.0);
    rig.move_to(x, y - 20.0);
    rig.release();
}

/// A press and release at `at`.
fn click_at(rig: &mut Rig, (x, y): (f32, f32)) {
    rig.move_to(x, y);
    rig.press();
    rig.release();
}

/// A product rig with one Bell 1 kHz at `gain_db`, nothing selected and no band panel, after
/// `script`; then a click on the Bell's dot, which shows its panel and knobs.
fn bell_clicked_after(gain_db: f64, script: Vec<Event>) -> Rig {
    let (mut rig, _, at) = rig_with_bell_by(Rig::product_with, gain_db);
    assert!(Model::of(rig.app.state()).is_none(), "no panel before");
    send_all(&mut rig, script);
    click_at(&mut rig, at);
    assert!(
        Model::of(rig.app.state()).is_some(),
        "the click shows the panel"
    );
    rig
}

/// The centre of `knob` on the panel as drawn now.
fn knob_at(rig: &Rig, knob: KnobId) -> Point {
    let model = Model::of(rig.app.state()).expect("a panel");
    let regions = rig.app.regions();
    let o = widget::origin(&model, REFERENCE_SIZE, regions).expect("fits");
    knob.centre_on(o, regions)
}

/// The band panel's gain knob (`knob::widget`), created by the click on the dot after the script,
/// dragged 20 px up.
fn band_knob_drag(script: Vec<Event>) -> f64 {
    let mut rig = bell_clicked_after(0.0, script);
    rig.mock.clear_calls();
    let c = knob_at(&rig, KnobId::Gain);
    drag_up_20(&mut rig, (c.x, c.y));
    rig.mock.assert_bracketed();
    rig.only().gain_db
}

#[test]
fn a_band_knob_made_while_shift_is_held_drags_fine() {
    // 20 px at 0.3 dB per px; Shift a tenth.
    each_script("band gain knob", band_knob_drag, 6.0, 0.6);
}

/// A Bell +6 dB, not selected; `script`; a click on its dot; one press on the new gain knob's
/// value text (`entry::value_area`). Returns the rig.
fn value_text_press_after(script: Vec<Event>) -> Rig {
    let mut rig = bell_clicked_after(6.0, script);
    assert_eq!(undo_depth(&rig), 0, "the click on the dot changes nothing");
    rig.mock.clear_calls();
    let area = entry::value_area(rig.app.regions(), KnobId::Gain);
    let at = knob_at(&rig, KnobId::Gain) + (area.center() - Point::ORIGIN);
    click_at(&mut rig, (at.x, at.y));
    rig
}

#[test]
fn a_band_knob_made_while_ctrl_is_held_resets_at_a_press_on_its_value() {
    let rig = value_text_press_after(vec![held(Modifiers::COMMAND)]);
    assert_eq!(rig.only().gain_db, 0.0, "Ctrl press on the value: reset");
    let gain = ParamId::Band(rig.app.state().used_bands()[0], BandParam::Gain);
    let calls = rig.mock.calls();
    let begins = calls
        .iter()
        .filter(|c| matches!(c, Call::Begin(p) if *p == gain));
    assert_eq!(begins.count(), 1, "one gesture: {calls:?}");
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1, "one undo state");
    // No Ctrl in the script: the same press resets nothing.
    let rig = value_text_press_after(vec![]);
    assert_eq!(rig.only().gain_db, 6.0, "a plain press on the value");
    assert_eq!(rig.mock.calls(), [], "no gesture");
    // Ctrl taken and released before the click: nothing either.
    let rig = value_text_press_after(vec![held(Modifiers::COMMAND), held(Modifiers::empty())]);
    assert_eq!(rig.only().gain_db, 6.0, "Ctrl released before");
}

/// The parameter box (`param_display::draw`): the pointer off every dot, `script`, the pointer
/// onto the Bell's dot (the box shows), its gain value dragged 20 px up.
fn box_value_drag(script: Vec<Event>) -> f64 {
    let (mut rig, _, (x, y)) = rig_with_bell_by(Rig::product_with, 0.0);
    // 120 px under the dot of a Bell at 0 dB: the display, off every dot.
    rig.move_to(x, y + 120.0);
    assert!(rig.app.param_display().is_none(), "no box off the dots");
    send_all(&mut rig, script);
    rig.move_to(x, y);
    let model = rig
        .app
        .param_display()
        .expect("the box over the hovered band");
    let placed = crate::param_display::geometry(&model, REFERENCE_SIZE);
    let value = (placed.targets.iter())
        .find(|a| a.target == Target::Value(Field::Gain))
        .expect("the gain value")
        .rect()
        .center();
    drag_up_20(&mut rig, (value.x, value.y));
    rig.mock.assert_bracketed();
    rig.only().gain_db
}

#[test]
fn a_box_shown_while_shift_is_held_drags_fine() {
    // 20 px at 0.3 dB per px (as the knobs); Shift a tenth.
    each_script("box gain value", box_value_drag, 6.0, 0.6);
}

/// The bar (`bar`, always shown): `script`, then the readout `which` dragged 20 px up.
fn bar_drag(script: Vec<Event>, which: Readout) -> Rig {
    let mut rig = Rig::product();
    send_all(&mut rig, script);
    let at = bar_point(&rig, Content::Readout(which));
    drag_up_20(&mut rig, at);
    rig.mock.assert_bracketed();
    rig
}

#[test]
fn bar_drags_after_a_held_shift_follow_the_shell() {
    let gain = |s| {
        bar_drag(s, Readout::OutputGain)
            .app
            .state()
            .snapshot
            .output
            .gain_db
    };
    each_script("bar output gain", gain, 2.0, 0.2);
    let depth = |s| {
        bar_drag(s, Readout::GainScale)
            .app
            .state()
            .snapshot
            .output
            .gain_scale
    };
    each_script("bar Depth", depth, 1.2, 1.02);
}

/// The output drawer's knob (`hoverpanel::layer`): the drawer closed, `script`, the drawer opened
/// by its click, the knob dragged 10 px up.
fn output_knob_drag(script: Vec<Event>) -> f64 {
    let mut rig = Rig::product();
    let mut c = Clock::start(&mut rig);
    assert_ne!(alpha(&rig, Which::Output), Some(1.0), "closed");
    send_all(&mut rig, script);
    let r = trigger_rect(Which::Output, rig.app.regions(), REFERENCE_SIZE);
    click(&mut rig, (r.center_x(), r.center_y()));
    c.to(&mut rig, 20);
    assert_eq!(alpha(&rig, Which::Output), Some(1.0), "open");
    let k = Control::OutputKnob
        .rect(rig.app.regions(), REFERENCE_SIZE)
        .expect("the knob");
    let (x, y) = (k.center_x(), k.center_y());
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 10.0);
    rig.release();
    rig.mock.assert_bracketed();
    rig.app.state().snapshot.output.gain_db
}

#[test]
fn the_output_knob_opened_while_shift_is_held_drags_fine() {
    each_script("output knob", output_knob_drag, 3.6, 0.36);
}

/// The drag-value field (`widgets::drag_value`; the product shows it only in a scene today) made
/// after `script` under the window's root: the `fine` flag of its first move's `Set`.
fn drag_value_first_move_fine(script: Vec<Event>) -> bool {
    type Out = (u8, DragOutput);
    let field = |shown: bool| -> Element<'static, Out> {
        let value = DragValue::new(0_u8, "1.00 kHz").on_output(|k, out| (k, out));
        let content = if shown {
            column![Space::new(), value]
        } else {
            column![Space::new()]
        };
        HeldWatch::new(content).into()
    };
    let size = Size::new(400.0, 200.0);
    let mut renderer = headless();
    let mut cache = Cache::default();
    let mut send = |shown: bool, events: &[Event], cursor: mouse::Cursor| -> Vec<Out> {
        let mut ui = UserInterface::build(
            field(shown),
            size,
            std::mem::take(&mut cache),
            &mut renderer,
        );
        let mut out = Vec::new();
        let _ = ui.update(
            events,
            cursor,
            &mut renderer,
            &mut clipboard::Null,
            &mut out,
        );
        cache = ui.into_cache();
        out
    };
    let away = mouse::Cursor::Unavailable;
    let _ = send(false, &script, away);
    // The field appears at the next frame; the text's box is at the column's top left.
    let at = Point::new(5.0, 5.0);
    let on = mouse::Cursor::Available(at);
    let _ = send(
        true,
        &[Event::Mouse(mouse::Event::CursorMoved { position: at })],
        on,
    );
    let _ = send(
        true,
        &[Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        ))],
        on,
    );
    let up = Point::new(at.x, at.y - 20.0);
    let moved = Event::Mouse(mouse::Event::CursorMoved { position: up });
    let out = send(true, &[moved], mouse::Cursor::Available(up));
    let fine = out.iter().find_map(|(_, o)| match o {
        DragOutput::Set {
            delta: Delta::Pixels { .. },
            fine,
        } => Some(*fine),
        _ => None,
    });
    fine.expect("the first move sets")
}

#[test]
fn a_drag_value_made_while_shift_is_held_drags_fine() {
    let mut wrong = Vec::new();
    for (what, script, is_fine) in scripts() {
        let got = drag_value_first_move_fine(script);
        if got != is_fine {
            wrong.push(format!("{what}: fine {got}, want {is_fine}"));
        }
    }
    assert!(wrong.is_empty(), "drag value: {wrong:#?}");
}
