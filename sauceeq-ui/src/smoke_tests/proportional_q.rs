//! Proportional Q's switch (issue #23, piece G4): the band controls' link well toggles
//! `EqState::gain_q` on its click, through the live iced tree on the product layout. The switch is
//! one setting per instance and no host parameter: a click makes no host call, no undo state and
//! no generation, and leaves an open gesture alone; the well draws engaged from the model; a
//! reopened editor reads it back; with it on a dot drag on a Bell couples Q (the law is
//! `graph::interaction::gain_q`, pinned to its measured literals there).

use super::*;
use crate::app::Message;
use crate::backend::ParamBackend;
use crate::graph::interaction::gain_q::q_after_gain;
use crate::panel::PanelButton;

/// Q through the host's read-back (the mock's stored value) plus margin.
const Q_TOL: f64 = 1e-4;

/// The link well's hit cell on the panel as drawn now (the rig's layout's `panel_cells`).
fn link_cell(rig: &Rig) -> iced::Rectangle {
    let (_, cells) = (rig.app.regions().panel_cells.iter().copied())
        .find(|(b, _)| *b == PanelButton::ProportionalQ)
        .expect("the link well");
    let o = panel_origin(rig);
    cells.rect(o.x, o.y)
}

/// The pixels that differ between `a` and `b`, and how many of them lie outside `cell`.
fn diff_in(a: &[u8], b: &[u8], cell: iced::Rectangle) -> (usize, usize) {
    let (mut all, mut outside) = (0, 0);
    for (i, (p, q)) in a
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .enumerate()
    {
        if p != q {
            all += 1;
            let (x, y) = ((i as u32 % W) as f32 + 0.5, (i as u32 / W) as f32 + 0.5);
            outside += usize::from(!cell.contains(Point::new(x, y)));
        }
    }
    (all, outside)
}

/// What a click must leave: no host call, no generation, no undo state, the switch `on` in the
/// model and in the instance.
fn assert_quiet(rig: &Rig, generation: u64, on: bool, what: &str) {
    assert!(rig.mock.calls().is_empty(), "{what}: host calls");
    assert_eq!(rig.mock.generation(), generation, "{what}: generation");
    let state = rig.app.state();
    assert!(!state.undo.can_undo(), "{what}: an undo state");
    assert_eq!(state.gain_q, on, "{what}: the model");
    assert_eq!(rig.mock.gain_q(), on, "{what}: the instance");
}

/// A click on a Bell's link well (the pointer resting on it) turns Proportional Q on and the
/// next turns it off, quietly; the well, and nothing else, draws engaged while it is on, and off
/// the frame is the one before the first click.
#[test]
fn g4_link_click_toggles_through_iced() {
    let mut rig = rig_selected_by(Rig::product_with, &[BandParams::default()]);
    assert!(
        !rig.app.state().gain_q && !rig.mock.gain_q(),
        "off at first"
    );
    rig.mock.clear_calls();
    let generation = rig.mock.generation();
    let (x, y) = panel_button(&rig, PanelButton::ProportionalQ);
    let cell = link_cell(&rig);
    rig.move_to(x, y);
    let off = rig.frame();
    rig.press();
    assert!(!rig.app.state().gain_q, "the press does not act");
    rig.release();
    assert_quiet(&rig, generation, true, "on");
    let on = rig.frame();
    let (all, outside) = diff_in(&off, &on, cell);
    assert!(all >= 100, "the well drawn engaged: {all} px changed");
    assert_eq!(outside, 0, "pixels changed outside the well");
    click_at(&mut rig, x, y);
    assert_quiet(&rig, generation, false, "off again");
    assert_eq!(
        diff_in(&off, &rig.frame(), cell).0,
        0,
        "off draws as before"
    );
}

/// The dimmed well (a Low Cut's: Proportional Q acts on Bells only) toggles too — one setting
/// per instance, not per band — and draws on-and-dimmed: the engaged fill at the dim opacity
/// (`well_seven_states`), within the well.
#[test]
fn g4_dimmed_link_click_toggles() {
    let cut = BandParams {
        shape: Shape::LowCut,
        ..BandParams::default()
    };
    let mut rig = rig_selected_by(Rig::product_with, &[cut]);
    rig.mock.clear_calls();
    let generation = rig.mock.generation();
    let (x, y) = panel_button(&rig, PanelButton::ProportionalQ);
    let cell = link_cell(&rig);
    rig.move_to(x, y);
    let off = rig.frame();
    rig.press();
    rig.release();
    assert_quiet(&rig, generation, true, "dimmed, on");
    let (all, outside) = diff_in(&off, &rig.frame(), cell);
    assert!(all >= 100, "on and dimmed drawn: {all} px changed");
    assert_eq!(outside, 0, "pixels changed outside the well");
    click_at(&mut rig, x, y);
    assert_quiet(&rig, generation, false, "dimmed, off again");
}

/// The engaged look comes from the model: the panel's model carries `EqState::gain_q`.
#[test]
fn g4_panel_model_carries_the_switch() {
    let mut rig = rig_selected_by(Rig::product_with, &[BandParams::default()]);
    let model = |rig: &Rig| crate::panel::Model::of(rig.app.state()).expect("a panel");
    assert!(!model(&rig).gain_q);
    let (x, y) = panel_button(&rig, PanelButton::ProportionalQ);
    click_at(&mut rig, x, y);
    assert!(model(&rig).gain_q);
}

/// A click arriving while a dot drag is held (the app's message, as a click can only come from
/// another source then) leaves that gesture open — no host call, no end — and the drag keeps the
/// coupling its press read (off: Q stays 1). The drag still ends as one undo state.
#[test]
fn g4_click_leaves_an_open_gesture_alone() {
    let (mut rig, band, dot) = rig_with_bell_by(Rig::product_with, 0.0);
    click_dot(&mut rig, dot);
    // A separate press, not the second of a double-click on the dot (which opens a field).
    crate::smoke_tests::past_double_click_window();
    rig.move_to(dot.0, dot.1);
    rig.press();
    rig.move_to(dot.0, dot.1 - 20.0);
    rig.move_to(dot.0, dot.1 - 40.0);
    let calls = rig.mock.calls().len();
    let generation = rig.mock.generation();
    let size = REFERENCE_SIZE;
    let button = PanelButton::ProportionalQ;
    rig.app.update(Message::PanelButton { button, size });
    assert!(rig.app.state().gain_q && rig.mock.gain_q(), "toggled on");
    assert_eq!(rig.mock.calls().len(), calls, "the toggle called the host");
    assert_eq!(rig.mock.generation(), generation, "generation");
    rig.move_to(dot.0, dot.1 - 60.0);
    rig.release();
    let after = rig.only();
    assert!(
        after.gain_db > band.gain_db + 1.0,
        "the drag moved the gain"
    );
    assert_eq!(after.q, band.q, "the press read the switch off");
    rig.mock.assert_bracketed();
    assert!(call_kinds(&rig).iter().any(|&(_, k)| k == 'e'), "ended");
    rig.app.update(Message::Undo);
    assert_eq!(rig.only(), band, "one Undo takes the drag back");
    assert!(!rig.app.state().undo.can_undo(), "one undo state");
    assert!(rig.app.state().gain_q, "Undo leaves the switch");
}

/// The instance keeps the switch: an editor built again on the same instance reads it on; a new
/// instance is off.
#[test]
fn g4_reopened_editor_keeps_the_switch() {
    let mut rig = rig_selected_by(Rig::product_with, &[BandParams::default()]);
    let (x, y) = panel_button(&rig, PanelButton::ProportionalQ);
    click_at(&mut rig, x, y);
    let reopened = SauceApp::new(Arc::new(rig.mock.clone()));
    assert!(reopened.state().gain_q, "reopened: on");
    let fresh = SauceApp::new(Arc::new(MockBackend::new(EqSnapshot::default())));
    assert!(!fresh.state().gain_q, "a new instance: off");
}

/// End to end: the well clicked on, a vertical drag of a Bell's dot moves its Q by the law from
/// its values at the press; the same drag with it off leaves Q at 1.
#[test]
fn g4_with_it_on_a_dot_drag_on_a_bell_couples() {
    let drag = |on: bool| {
        let (mut rig, band, dot) = rig_with_bell_by(Rig::product_with, 0.0);
        click_dot(&mut rig, dot);
        if on {
            let (x, y) = panel_button(&rig, PanelButton::ProportionalQ);
            click_at(&mut rig, x, y);
        }
        assert_eq!(rig.app.state().gain_q, on);
        // A separate press, not the second of a double-click on the dot (which opens a field).
        crate::smoke_tests::past_double_click_window();
        knob_drag(&mut rig, dot, -40.0);
        (band, rig.only())
    };
    let (band, off) = drag(false);
    assert!(off.gain_db > band.gain_db + 1.0, "off: the gain moved");
    assert_eq!(off.q, band.q, "off: Q stays");
    let (band, on) = drag(true);
    assert_eq!(
        on.gain_db, off.gain_db,
        "the same drag moves the gain the same"
    );
    let want = q_after_gain(band.gain_db, band.q, on.gain_db);
    assert!(want > band.q + 0.01, "the law moves Q at {}", on.gain_db);
    assert!((on.q - want).abs() < Q_TOL, "on: Q {} want {want}", on.q);
}
