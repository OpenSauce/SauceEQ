//! The dynamics section's value wells through the whole app with real iced events, on the
//! product layout: a drag, a wheel notch, a double-click on the value (its field) and off it
//! (reset), a Ctrl+click (reset); and the press the block takes while it settles after widening.

use std::time::Instant;

use iced::keyboard::Modifiers;
use iced::{Event, Point, Vector, keyboard, mouse};

use super::{Rig, bell1_rig_by, captured, panel_origin, tick, undo_depth};
use crate::backend::params::BandDynamics;
use crate::backend::{BandParam, ParamId, ParamValue};
use crate::panel::dynamics::wells::Well;

/// The rig's only band (a Bell 1 kHz +6 dB) selected and dynamic with `d`.
fn dynamic_bell(d: BandDynamics) -> Rig {
    let mut rig = bell1_rig_by(Rig::product_with);
    let band = rig.app.state().used_bands()[0];
    rig.app.state_mut().select_only(band);
    rig.app.state_mut().snapshot.dynamics[band.index()] = d;
    rig
}

/// Every well active: dynamic, Auto off, the detector Free.
fn manual() -> BandDynamics {
    BandDynamics {
        on: true,
        auto: false,
        free: true,
        ..BandDynamics::default()
    }
}

/// The window point at block-local (`x`, `y`) of the panel as drawn now.
fn at_block(rig: &Rig, x: f32, y: f32) -> (f32, f32) {
    let p = panel_origin(rig) + Vector::new(x, y);
    (p.x, p.y)
}

fn value(rig: &Rig, well: Well) -> f64 {
    let band = rig.app.state().used_bands()[0];
    well.get(&rig.app.state().snapshot.dynamics[band.index()])
}

fn modifiers(rig: &mut Rig, m: Modifiers) {
    rig.send_event(Event::Keyboard(keyboard::Event::ModifiersChanged(m)));
}

/// A press on Threshold (block 650, 21) moved up 1, 2 then 4 px: nothing below the drag
/// threshold, then +1.0 dB (0.25 dB per px from the press); the release ends it. One host
/// gesture, one undo state.
#[test]
fn a_drag_on_threshold_moves_a_quarter_db_per_px() {
    let mut rig = dynamic_bell(manual());
    let (x, y) = at_block(&rig, 650.5, 21.5);
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 1.0);
    rig.move_to(x, y - 2.0);
    assert_eq!(value(&rig, Well::Threshold), -30.0, "below the threshold");
    rig.move_to(x + 30.0, y - 4.0);
    assert_eq!(value(&rig, Well::Threshold), -29.0);
    rig.release();
    assert_eq!(undo_depth(&rig), 1);
    rig.mock.assert_bracketed();
}

/// A wheel notch on Attack (block 470, 52) is +5 %, one undo state.
#[test]
fn a_wheel_notch_on_attack_is_five_percent() {
    let mut rig = dynamic_bell(manual());
    let (x, y) = at_block(&rig, 470.5, 52.5);
    rig.move_to(x, y);
    let delta = mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 };
    rig.send(mouse::Event::WheelScrolled { delta });
    assert_eq!(value(&rig, Well::Attack), 55.0);
    assert_eq!(undo_depth(&rig), 1);
    rig.mock.assert_bracketed();
}

/// A double-click on Range's value (block 540, 21) opens its field on `+9.00 dB`; a
/// double-click on its label (block 460, 21) resets it to −6 dB; a Ctrl+click on Release
/// (block 570, 52) resets it to 50 %.
#[test]
fn double_click_and_ctrl_click_on_a_well() {
    let d = BandDynamics {
        range_db: 9.0,
        release_pct: 80.0,
        ..manual()
    };
    let mut rig = dynamic_bell(d);
    let (x, y) = at_block(&rig, 540.5, 21.5);
    rig.move_to(x, y);
    rig.double_click();
    let open = rig.app.dyn_entry().map(|o| o.session().field());
    assert_eq!(open, Some(Well::Range), "the field opened");
    let text = rig.app.dyn_entry().map(|o| o.session().text().to_owned());
    assert_eq!(text.as_deref(), Some("+9.00 dB"));
    assert_eq!((value(&rig, Well::Range), undo_depth(&rig)), (9.0, 0));
    // A press elsewhere closes it, unchanged: nothing applied.
    let (x, y) = at_block(&rig, 200.5, 60.5);
    rig.move_to(x, y);
    rig.press();
    rig.release();
    assert!(rig.app.dyn_entry().is_none());
    super::past_double_click_window();
    let (x, y) = at_block(&rig, 460.5, 21.5);
    rig.move_to(x, y);
    rig.double_click();
    assert!(rig.app.dyn_entry().is_none(), "no field off the value");
    assert_eq!(value(&rig, Well::Range), -6.0, "reset");
    assert_eq!(undo_depth(&rig), 1);
    let (x, y) = at_block(&rig, 570.5, 52.5);
    rig.move_to(x, y);
    modifiers(&mut rig, Modifiers::COMMAND);
    rig.press();
    rig.release();
    modifiers(&mut rig, Modifiers::empty());
    assert_eq!(value(&rig, Well::Release), 50.0, "Ctrl+click resets");
    assert_eq!(undo_depth(&rig), 2);
    rig.mock.assert_bracketed();
}

/// ⏻ pressed and its release lost; the host makes the band dynamic, so the block widens (the
/// 1 kHz band at the right clamp: it moves) and settles for 400 ms. A press on ⏻ at its new place
/// 100 ms later is the panel's — its move and release are captured, they reach no plot — and on
/// no button: the held ⏻ is taken back (enabled again, no undo state), and the release on ⏻ is
/// no click that would keep the old press.
#[test]
fn a_press_while_the_block_settles_is_the_panels_on_no_button() {
    let mut rig = dynamic_bell(BandDynamics::default());
    let band = rig.app.state().used_bands()[0];
    let enabled = |rig: &Rig| rig.app.state().snapshot.band(band).params.enabled;
    let (x, y) = at_block(&rig, 72.5, 20.5);
    rig.move_to(x, y);
    rig.press();
    assert!(!enabled(&rig), "⏻ held");
    let id = ParamId::Band(band, BandParam::Dynamic);
    assert!(rig.mock.host_set(id, ParamValue::Bool(true)));
    rig.app.update(crate::app::Message::HostChanged);
    let t0 = Instant::now();
    tick(&mut rig, t0, 0);
    let (x2, y2) = at_block(&rig, 72.5, 20.5);
    assert_ne!((x, y), (x2, y2), "the block moved");
    tick(&mut rig, t0, 100);
    rig.move_to(x2, y2);
    rig.press();
    assert!(enabled(&rig), "the held ⏻ taken back");
    let position = Point::new(x2, y2 + 1.0);
    let (moved, _) = captured(&mut rig, mouse::Event::CursorMoved { position });
    let release = mouse::Event::ButtonReleased(mouse::Button::Left);
    let (released, _) = captured(&mut rig, release);
    assert!(moved && released, "the panel's press: {moved} {released}");
    assert!(enabled(&rig), "no click of the old press");
    assert_eq!(undo_depth(&rig), 0);
    rig.mock.assert_bracketed();
}

/// A double-click on the minus sign of Threshold's `-30.0 dBFS` (block 707.5, 21) opens its
/// field: the value's first glyph is on the value, not elsewhere on the well (no reset).
#[test]
fn a_double_click_on_the_values_first_glyph_opens_the_field() {
    let d = BandDynamics {
        threshold_db: -40.0,
        ..manual()
    };
    let mut rig = dynamic_bell(d);
    let (x, y) = at_block(&rig, 707.5, 21.5);
    rig.move_to(x, y);
    rig.double_click();
    let open = rig.app.dyn_entry().map(|o| o.session().field());
    assert_eq!(open, Some(Well::Threshold), "the field opened");
    assert_eq!((value(&rig, Well::Threshold), undo_depth(&rig)), (-40.0, 0));
}

/// A Threshold drag (+8 px, −28 dBFS) whose release is lost; the host turns Dynamic off, so
/// the block narrows and settles. A press on the block (same row) 100 ms later ends the drag:
/// moving 20 px up after it changes nothing, every host edit is bracketed, one undo state.
#[test]
fn a_press_while_the_block_settles_ends_a_held_well_drag() {
    let mut rig = dynamic_bell(manual());
    let band = rig.app.state().used_bands()[0];
    let (x, y) = at_block(&rig, 650.5, 21.5);
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 8.0);
    assert_eq!(value(&rig, Well::Threshold), -28.0);
    let id = ParamId::Band(band, BandParam::Dynamic);
    assert!(rig.mock.host_set(id, ParamValue::Bool(false)));
    rig.app.update(crate::app::Message::HostChanged);
    let t0 = Instant::now();
    tick(&mut rig, t0, 0);
    tick(&mut rig, t0, 100);
    // The same row, so the move there is no drag travel.
    let (x, y) = at_block(&rig, 200.5, 13.5);
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 20.0);
    rig.release();
    assert_eq!(
        value(&rig, Well::Threshold),
        -28.0,
        "the drag ended at the press"
    );
    assert_eq!(undo_depth(&rig), 1);
    rig.mock.assert_bracketed();
}

/// A Threshold drag (+8 px) whose release is lost, then — the pointer moved across on the same
/// row — a press on Range and +10 px: the first drag ends at the new press (−28 dBFS stays), Range
/// moves +3 dB; two undo states, every host edit bracketed.
#[test]
fn a_lost_release_mid_drag_ends_that_drag() {
    let mut rig = dynamic_bell(manual());
    let (x, y) = at_block(&rig, 650.5, 21.5);
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 8.0);
    let (x, _) = at_block(&rig, 470.5, 21.5);
    let y = y - 8.0;
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 10.0);
    rig.release();
    let got = (value(&rig, Well::Threshold), value(&rig, Well::Range));
    assert_eq!(got, (-28.0, -3.0));
    assert_eq!(undo_depth(&rig), 2);
    rig.mock.assert_bracketed();
}
