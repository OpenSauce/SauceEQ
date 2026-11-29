//! The frequency scale's zoom and reset through iced: real
//! mouse events into the live widget tree, `SauceApp::update` for every message. Expected values
//! are measured host values read back (0 bands, range 12, 1187 × 712).

use super::*;

/// h7a's press on the scale: the 1 kHz line's pointer column, the label strip's middle row
/// ((664, 678) at the reference; `Layout::label_strip`).
pub(crate) fn on_scale_at_1k(rig: &Rig) -> (f32, f32) {
    let strip = rig.layout().label_strip();
    (rig.spot(1000.0, 0.0).0, strip.center_y())
}

// The traced 100 px zoom (the x 664 row): press the scale at
// (664, 678), 100 px up in 1 px steps, release; a double-click on the flat curve at x 150 then
// creates a Bell at 160.958659 Hz (the view about the 1 kHz line reaches hit-testing and
// creation). The drag calls the host for nothing and records no undo state; the zoomed frame is
// the one a fresh app in that view draws (the caches followed). A double-click on the scale
// returns the full view: a probe at x 300 then creates 75.200746 Hz (the full view's f(300)).
/// Moves the pointer from (`x`, `y`) by (`dx`, `dy`) in 1 px steps (the larger travel's count).
pub(crate) fn steps(rig: &mut Rig, (x, y): (f32, f32), (dx, dy): (f32, f32)) {
    let n = dx.abs().max(dy.abs()) as u16;
    for i in 1..=n {
        let t = f32::from(i) / f32::from(n);
        rig.move_to(x + dx * t, y + dy * t);
    }
}

/// h7a's ×2 drag about the 1 kHz line: press on the scale at 1 kHz ([`on_scale_at_1k`]), 100 px
/// up in 1 px steps, release.
pub(crate) fn zoom_about_1k(rig: &mut Rig) {
    let at = on_scale_at_1k(rig);
    rig.move_to(at.0, at.1);
    rig.press();
    steps(rig, at, (0.0, -100.0));
    rig.release();
    assert!((rig.app.state().view.zoom() - 2.0).abs() < 1e-12);
}

/// [`bell_2k_rig`] built by `make` (`Rig::with` on the reference, `Rig::product_with` for a pixel
/// test).
pub(crate) fn bell_2k_rig_by(make: fn(EqSnapshot) -> Rig) -> (Rig, BandParams) {
    let mut snapshot = EqSnapshot::default();
    let params = BandParams {
        freq_hz: 2000.0,
        gain_db: 6.0,
        ..BandParams::default()
    };
    let (used, solo) = (true, false);
    snapshot.bands[0] = BandSlot { used, params, solo };
    (make(snapshot), params)
}

/// `params`'s dot in `rig`'s window shown in `view`, as the pointer's pixel centre.
pub(crate) fn dot_in(rig: &Rig, params: &BandParams, view: FreqView) -> (f32, f32) {
    let range = rig.app.state().snapshot.display_range;
    let c = nodes::centre(
        params,
        &Layout::new(REFERENCE_SIZE, rig.app.regions(), range, view),
    );
    (c.x.floor() + 0.5, c.y.floor() + 0.5)
}

// The box's layer redraws on a view change. The box of the
// 2 kHz Bell drawn in the full view, then h7a's ×2 drag about 1 kHz with the box still held at
// full strength (the hold; no tick runs it out): the frame is the one a fresh app showing
// the zoomed view, the same box held and the pointer where the drag left it draws.
#[test]
fn a_view_change_redraws_the_held_box() {
    let (mut rig, params) = bell_2k_rig_by(Rig::product_with);
    let old_dot = dot_in(&rig, &params, FreqView::full());
    rig.move_to(old_dot.0, old_dot.1);
    assert!(rig.app.param_display().is_some());
    let _ = rig.frame();
    zoom_about_1k(&mut rig);
    let view = rig.app.state().view;
    let shown = rig.app.param_display().map(|m| (m.alpha, m.view));
    assert_eq!(shown, Some((1.0, view)), "held, in the new view");
    let zoomed = rig.frame();

    let (mut fresh, _) = bell_2k_rig_by(Rig::product_with);
    fresh.app.state_mut().view = view;
    let dot = dot_in(&fresh, &params, view);
    fresh.move_to(dot.0, dot.1);
    let (x, y) = on_scale_at_1k(&fresh);
    fresh.move_to(x, y - 100.0);
    assert_eq!(fresh.app.param_display().map(|m| m.alpha), Some(1.0));
    assert!(fresh.frame() == zoomed, "the frame equals a fresh render");
}
