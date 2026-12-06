//! Issue #16 through the app: modifiers are read fresh after the window loses focus.
//!
//! The shell (`iced_baseview`) empties its own copy of the modifiers on `window::Event::Focused`
//! and `Unfocused` without a `ModifiersChanged`, and from then on reports only a change against
//! that empty copy (`keys::held_after`). So a Shift held, the focus lost, Shift released out of
//! the window and the focus back reach the app as `ModifiersChanged(SHIFT)`, `Unfocused`,
//! `Focused` — no release. Every widget that keeps the held modifiers then drags at the normal
//! rate; a Shift still held is reported again (a fresh `ModifiersChanged`, the modifiers of the
//! next pointer event) and drags fine. Each surface that keeps them is driven here with the
//! same scripts ([`scripts`]); the values are each surface's own normal and fine literals.
//! A drag in progress when the focus goes stays one host gesture and one undo state: with Shift
//! released while away it continues at the normal rate, as a Shift released mid-drag does (a
//! Shift still held is reported again at the next move, and the drag stays fine).

use iced::keyboard::{self, Modifiers};
use iced::{Event, mouse, window};
use std::time::Instant;

use sauceeq_dsp::band::{BandParams, Shape, Slope};

use super::hoverpanel::{Clock, alpha, click};
use super::reset_and_slope_wheel::{low_cut, slope_text};
use super::{Rig, bar_point, rig_selected_by, rig_with_bell_by, undo_depth};
use crate::app::Message;
use crate::backend::{BandParam, Call, ParamId, ParamValue};
use crate::bar::layout::{Content, Readout};
use crate::hoverpanel::layer::trigger_rect;
use crate::hoverpanel::{Control, Which};
use crate::panel::{KnobId, Model, widget};
use crate::param_display::input::Target;
use crate::param_display::layout::Field;
use crate::scenes::REFERENCE_SIZE;

fn held(m: Modifiers) -> Event {
    Event::Keyboard(keyboard::Event::ModifiersChanged(m))
}

const LOST: Event = Event::Window(window::Event::Unfocused);
const BACK: Event = Event::Window(window::Event::Focused);

/// The scripts sent before each drag: what they are, the events, and whether the drag after them
/// is fine (Shift held as far as the app can know).
fn scripts() -> [(&'static str, Vec<Event>, bool); 6] {
    let shift = Modifiers::SHIFT;
    [
        ("nothing held", vec![], false),
        ("Shift held", vec![held(shift)], true),
        (
            "Shift, focus lost, no release, focus back",
            vec![held(shift), LOST, BACK],
            false,
        ),
        (
            "Shift, focus lost, no release",
            vec![held(shift), LOST],
            false,
        ),
        // Shift reported over the unfocused window (pointer events carry it), released away: the
        // focus coming back clears it, as it clears the shell's own copy.
        (
            "focus lost, Shift over the window, no release, focus back",
            vec![LOST, held(shift), BACK],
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

/// The display (`graph`): a Bell 1 kHz 0 dB's dot dragged 20 px up.
fn dot_drag(script: Vec<Event>) -> BandParams {
    let (mut rig, _, at) = rig_with_bell_by(Rig::product_with, 0.0);
    send_all(&mut rig, script);
    drag_up_20(&mut rig, at);
    rig.mock.assert_bracketed();
    rig.only()
}

#[test]
fn a_dot_drag_after_focus_back_is_at_the_normal_rate() {
    // 20 px at the product layout's 2/37 dB per px; Shift a tenth.
    each_script("dot", |s| dot_drag(s).gain_db, 40.0 / 37.0, 4.0 / 37.0);
    // Ctrl (the dot drag's Q) released while the focus was away: the drag moves the gain.
    let ctrl = dot_drag(vec![held(Modifiers::COMMAND), LOST, BACK]);
    assert_eq!(ctrl, dot_drag(vec![]), "Ctrl not kept");
    assert!(dot_drag(vec![held(Modifiers::COMMAND)]).q != BandParams::default().q);
}

/// A Shift dot drag the focus leaves mid-drag, Shift released while away (no `ModifiersChanged`
/// after the focus is back): the moves after it are at the normal rate, the whole drag one host
/// gesture and one undo state.
#[test]
fn a_dot_drag_in_progress_when_the_focus_goes_continues_at_the_normal_rate() {
    let (mut rig, _, (x, y)) = rig_with_bell_by(Rig::product_with, 0.0);
    rig.mock.clear_calls();
    rig.send_event(held(Modifiers::SHIFT));
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 10.0);
    rig.move_to(x, y - 20.0);
    near(rig.only().gain_db, 4.0 / 37.0);
    rig.send_event(LOST);
    rig.send_event(BACK);
    rig.move_to(x, y - 30.0);
    rig.release();
    // 10 more px at the normal rate (2/37 dB per px), not Shift's tenth.
    near(rig.only().gain_db, 4.0 / 37.0 + 20.0 / 37.0);
    let gain = ParamId::Band(rig.app.state().used_bands()[0], BandParam::Gain);
    let calls = rig.mock.calls();
    let begins = calls
        .iter()
        .filter(|c| matches!(c, Call::Begin(p) if *p == gain));
    let ends = calls
        .iter()
        .filter(|c| matches!(c, Call::End(p) if *p == gain));
    assert_eq!(
        (begins.count(), ends.count()),
        (1, 1),
        "one gesture: {calls:?}"
    );
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1, "one undo state");
}

#[track_caller]
fn near(got: f64, want: f64) {
    assert!((got - want).abs() < 1e-9, "got {got}, want {want}");
}

/// The band panel's knobs (`panel::widget` routing, `knob::widget`): a selected Bell 1 kHz 0 dB's
/// gain knob dragged 20 px up.
fn band_knob_drag(script: Vec<Event>) -> f64 {
    let mut rig = rig_selected_by(Rig::product_with, &[BandParams::default()]);
    send_all(&mut rig, script);
    let model = Model::of(rig.app.state()).expect("a panel");
    let regions = rig.app.regions();
    let o = widget::origin(&model, REFERENCE_SIZE, regions).expect("fits");
    let c = KnobId::Gain.centre_on(o, regions);
    drag_up_20(&mut rig, (c.x, c.y));
    rig.mock.assert_bracketed();
    rig.only().gain_db
}

#[test]
fn a_band_knob_drag_after_focus_back_is_at_the_normal_rate() {
    // 20 px at 0.3 dB per px; Shift a tenth.
    each_script("band gain knob", band_knob_drag, 6.0, 0.6);
}

/// The modifiers reach a locked knob too: Shift held over a selected Bell, the band made a Low
/// Cut by the host (the gain knob locked), Shift released, the band a Bell again — the gain knob
/// drags at the normal rate; and the other way, Shift taken while it is locked drags fine.
#[test]
fn a_locked_band_knob_follows_the_modifiers() {
    let (shift, none) = (Modifiers::SHIFT, Modifiers::empty());
    for (before, locked, want) in [(shift, none, 6.0), (none, shift, 0.6)] {
        let mut rig = rig_selected_by(Rig::product_with, &[BandParams::default()]);
        let shape = ParamId::Band(rig.app.state().used_bands()[0], BandParam::Shape);
        let host_shape = |rig: &mut Rig, s: Shape| {
            assert!(rig.mock.host_set(shape, ParamValue::Shape(s)));
            rig.app.update(Message::HostChanged);
            // A frame, so the panel's knobs are built with the new lock.
            rig.send_event(Event::Window(
                window::Event::RedrawRequested(Instant::now()),
            ));
        };
        rig.send_event(held(before));
        host_shape(&mut rig, Shape::LowCut);
        let model = Model::of(rig.app.state()).expect("a panel");
        assert!(
            model.locked(KnobId::Gain),
            "a Low Cut's gain knob is locked"
        );
        rig.send_event(held(locked));
        host_shape(&mut rig, Shape::Bell);
        let model = Model::of(rig.app.state()).expect("a panel");
        let what = format!("{before:?} then {locked:?}");
        assert!(!model.locked(KnobId::Gain), "{what}: a Bell's gain knob");
        let regions = rig.app.regions();
        let o = widget::origin(&model, REFERENCE_SIZE, regions).expect("fits");
        let c = KnobId::Gain.centre_on(o, regions);
        drag_up_20(&mut rig, (c.x, c.y));
        let got = rig.only().gain_db;
        assert!((got - want).abs() < 1e-12, "{what}: {got}, want {want}");
    }
}

/// The band panel's slope text (`panel::widget`'s own Shift): whether a wheel notch on a
/// selected Low Cut's slope is fine.
fn slope_wheel_fine(script: Vec<Event>) -> f64 {
    let mut rig = rig_selected_by(Rig::product_with, &[low_cut(Slope::DbPerOct(12.0))]);
    send_all(&mut rig, script);
    let (x, y) = slope_text(&rig);
    rig.move_to(x, y);
    let delta = mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 };
    let seen = rig.send_seen(mouse::Event::WheelScrolled { delta });
    let fine = seen.iter().find_map(|m| match m {
        Message::PanelSlopeWheel { fine, .. } => Some(*fine),
        _ => None,
    });
    f64::from(u8::from(fine.expect("the slope wheel")))
}

#[test]
fn the_panel_slope_wheel_after_focus_back_is_not_fine() {
    each_script("panel slope wheel", slope_wheel_fine, 0.0, 1.0);
}

/// The bar widget (`bar`): the output-gain text dragged 20 px up.
fn bar_gain_drag(script: Vec<Event>) -> f64 {
    let mut rig = Rig::product();
    send_all(&mut rig, script);
    let at = bar_point(&rig, Content::Readout(Readout::OutputGain));
    drag_up_20(&mut rig, at);
    rig.mock.assert_bracketed();
    rig.app.state().snapshot.output.gain_db
}

/// The bar widget (`bar`): "100%" (Depth) dragged 20 px up.
fn bar_depth_drag(script: Vec<Event>) -> f64 {
    let mut rig = Rig::product();
    send_all(&mut rig, script);
    let at = bar_point(&rig, Content::Readout(Readout::GainScale));
    drag_up_20(&mut rig, at);
    rig.mock.assert_bracketed();
    rig.app.state().snapshot.output.gain_scale
}

#[test]
fn bar_drags_after_focus_back_are_at_the_normal_rate() {
    each_script("bar output gain", bar_gain_drag, 2.0, 0.2);
    each_script("bar Depth", bar_depth_drag, 1.2, 1.02);
    // Ctrl (the reset) released while the focus was away: a press drags, it does not reset.
    let mut rig = Rig::product();
    send_all(&mut rig, vec![held(Modifiers::COMMAND), LOST, BACK]);
    let (x, y) = bar_point(&rig, Content::Readout(Readout::GainScale));
    rig.move_to(x, y);
    rig.press();
    rig.release();
    assert_eq!(rig.mock.calls(), [], "no reset at 100 %, no gesture");
}

/// The output drawer's knob (`hoverpanel::layer`): the drawer opened, the knob dragged 10 px up.
fn output_knob_drag(script: Vec<Event>) -> f64 {
    let mut rig = Rig::product();
    let mut c = Clock::start(&mut rig);
    let r = trigger_rect(Which::Output, rig.app.regions(), REFERENCE_SIZE);
    click(&mut rig, (r.center_x(), r.center_y()));
    c.to(&mut rig, 20);
    assert_eq!(alpha(&rig, Which::Output), Some(1.0), "open");
    send_all(&mut rig, script);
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
fn the_output_knob_drag_after_focus_back_is_at_the_normal_rate() {
    each_script("output knob", output_knob_drag, 3.6, 0.36);
}

/// The parameter box (`param_display::draw`): a Bell 1 kHz 0 dB hovered, its box's gain value
/// dragged 20 px up.
fn box_value_drag(script: Vec<Event>) -> f64 {
    let (mut rig, _, (x, y)) = rig_with_bell_by(Rig::product_with, 0.0);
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
    send_all(&mut rig, script);
    drag_up_20(&mut rig, (value.x, value.y));
    rig.mock.assert_bracketed();
    rig.only().gain_db
}

#[test]
fn a_box_value_drag_after_focus_back_is_at_the_normal_rate() {
    // 20 px at 0.3 dB per px (as the knobs); Shift a tenth.
    each_script("box gain value", box_value_drag, 6.0, 0.6);
}
