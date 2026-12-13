//! The Dynamic switch and the dynamics section through the whole app with real iced events, on
//! the product layout: the switch acts on its press (one host gesture, one undo state), the
//! section's switches take their presses, and the wide block takes a press the plot would
//! otherwise get only while the shown band is dynamic.

use std::time::Instant;

use iced::Vector;

use super::{Rig, bell1_rig_by, panel_origin, tick, undo_depth};

/// The rig's only band (a Bell 1 kHz +6 dB) selected.
fn selected_bell() -> Rig {
    let mut rig = bell1_rig_by(Rig::product_with);
    let band = rig.app.state().used_bands()[0];
    rig.app.state_mut().select_only(band);
    rig
}

/// The window point at block-local (`x`, `y`) of the panel as drawn now.
fn at_block(rig: &Rig, x: f32, y: f32) -> (f32, f32) {
    let p = panel_origin(rig) + Vector::new(x, y);
    (p.x, p.y)
}

/// A click at block-local (`x`, `y`) of the panel as drawn now.
fn click_block(rig: &mut Rig, x: f32, y: f32) {
    let p = at_block(rig, x, y);
    click(rig, p);
}

/// A move from the Dynamic switch to block (350, 50), below it on the block as drawn now.
fn leave_switch(rig: &mut Rig) {
    let (x, y) = at_block(rig, 350.5, 50.5);
    rig.move_to(x, y);
}

fn click(rig: &mut Rig, (x, y): (f32, f32)) {
    rig.move_to(x, y);
    rig.press();
    rig.release();
}

/// A press on the switch (block 350, 20) makes the band dynamic at once, before the release;
/// the release adds nothing: one host gesture on `band_dyn`, one undo state.
#[test]
fn the_switch_acts_on_its_press() {
    let mut rig = selected_bell();
    let band = rig.app.state().used_bands()[0];
    let (x, y) = at_block(&rig, 350.5, 20.5);
    rig.move_to(x, y);
    rig.press();
    assert!(
        rig.app.state().snapshot.dynamics[band.index()].on,
        "on the press"
    );
    rig.release();
    assert!(rig.app.state().snapshot.dynamics[band.index()].on);
    assert_eq!(undo_depth(&rig), 1);
    rig.mock.assert_bracketed();
}

/// While the band is dynamic a click at block (600, 60) — the section, past the 441 block —
/// lands on the block and the band stays selected; Auto (block 600, 20) and the detector's
/// `Free` cell (block 520, 80) take their presses. Static, the same click reaches the plot,
/// which deselects the band.
#[test]
fn the_section_takes_its_presses_only_while_open() {
    let mut rig = selected_bell();
    let band = rig.app.state().used_bands()[0];
    click_block(&mut rig, 350.5, 20.5);
    // At the right clamp the block is held at the press until the pointer leaves the switch.
    leave_switch(&mut rig);
    // The widened block settles before it takes a press.
    let t0 = Instant::now();
    tick(&mut rig, t0, 0);
    tick(&mut rig, t0, 400);
    // At 1187 the 793 block meets the right clamp and moves left: read it as drawn now.
    let wide = at_block(&rig, 600.5, 60.5);
    click(&mut rig, wide);
    assert_eq!(
        rig.app.state().selection.bands(),
        [band],
        "the block took it"
    );
    click_block(&mut rig, 600.5, 20.5);
    click_block(&mut rig, 520.5, 80.5);
    let d = rig.app.state().snapshot.dynamics[band.index()];
    assert!(!d.auto && d.free, "{d:?}");
    assert_eq!(undo_depth(&rig), 3);
    rig.mock.assert_bracketed();
    let mut static_rig = selected_bell();
    click(&mut static_rig, wide);
    assert!(
        static_rig.app.state().selection.bands().is_empty(),
        "the plot took it"
    );
}

/// ⏻ pressed and its release lost, then a press on the switch: the new press takes the held
/// ⏻ back (the band enabled again, its gesture closed, no undo state for it) and the switch
/// acts as usual — one undo state, the band dynamic.
#[test]
fn a_press_on_the_switch_takes_a_held_bypass_back() {
    let mut rig = selected_bell();
    let band = rig.app.state().used_bands()[0];
    let (x, y) = at_block(&rig, 72.5, 20.5);
    rig.move_to(x, y);
    rig.press();
    assert!(
        !rig.app.state().snapshot.band(band).params.enabled,
        "held: bypassed"
    );
    let (x, y) = at_block(&rig, 350.5, 20.5);
    rig.move_to(x, y);
    rig.press();
    rig.release();
    let slot = rig.app.state().snapshot.band(band);
    assert!(slot.params.enabled, "the held bypass taken back");
    assert!(
        rig.app.state().snapshot.dynamics[band.index()].on,
        "the switch acts"
    );
    assert_eq!(undo_depth(&rig), 1, "the switch's undo state only");
    rig.mock.assert_bracketed();
}

/// The block widened or narrowed by the switch at the right clamp (the 1 kHz band), once the
/// pointer has left the switch, moves its controls under the pointer, so for 400 ms on the app's frame clock a press on the block does
/// nothing. Widened: a click on ⏻ at its new place 100 ms later — no call, no undo state, the
/// band kept on; at 450 ms the same click bypasses it. Narrowed: a second click at the switch's
/// point, now on the slope text, 100 ms later opens nothing; at 450 ms it opens the slope menu.
/// A click on the plot 100 ms after the switch acts (the band deselected).
#[test]
fn a_press_on_the_moved_block_waits_400_ms() {
    let switched = || {
        let mut rig = selected_bell();
        let p = at_block(&rig, 350.5, 20.5);
        click(&mut rig, p);
        let band = rig.app.state().used_bands()[0];
        assert!(rig.app.state().snapshot.dynamics[band.index()].on);
        // Held at the press: the block moves once the pointer leaves the switch.
        leave_switch(&mut rig);
        let t0 = Instant::now();
        tick(&mut rig, t0, 0);
        (rig, band, p, t0)
    };
    let enabled = |rig: &Rig, band| rig.app.state().snapshot.band(band).params.enabled;
    let (mut rig, band, p, t0) = switched();
    assert_ne!(p, at_block(&rig, 350.5, 20.5), "the block moved");
    let power = at_block(&rig, 72.5, 20.5);
    let calls = rig.mock.calls().len();
    tick(&mut rig, t0, 100);
    click(&mut rig, power);
    assert!(enabled(&rig, band), "kept on at 100 ms");
    assert_eq!(rig.mock.calls().len(), calls, "no call at 100 ms");
    assert_eq!(undo_depth(&rig), 1, "no undo state at 100 ms");
    tick(&mut rig, t0, 450);
    click(&mut rig, power);
    assert!(!enabled(&rig, band), "bypassed at 450 ms");
    assert_eq!(undo_depth(&rig), 2);
    rig.mock.assert_bracketed();

    let (mut rig, band, _, t0) = switched();
    tick(&mut rig, t0, 450);
    let p = at_block(&rig, 350.5, 20.5);
    click(&mut rig, p);
    assert!(!rig.app.state().snapshot.dynamics[band.index()].on);
    leave_switch(&mut rig);
    assert_ne!(p, at_block(&rig, 350.5, 20.5), "the block moved back");
    let calls = rig.mock.calls().len();
    tick(&mut rig, t0, 500);
    tick(&mut rig, t0, 600);
    click(&mut rig, p);
    assert_eq!(rig.app.menus().kind(), None, "nothing opens at 100 ms");
    assert_eq!(rig.mock.calls().len(), calls, "no call at 100 ms");
    tick(&mut rig, t0, 950);
    click(&mut rig, p);
    let slope = Some(crate::menus::MenuKind::Slope);
    assert_eq!(rig.app.menus().kind(), slope, "the slope menu at 450 ms");

    let (mut rig, _, _, t0) = switched();
    tick(&mut rig, t0, 100);
    let plot = rig.spot(200.0, 9.0);
    click(&mut rig, plot);
    assert!(
        rig.app.state().selection.bands().is_empty(),
        "the plot took it at 100 ms"
    );
}
