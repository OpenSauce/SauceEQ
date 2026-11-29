//! The bar's look parts: the lines of the bar's function tests that pin
//! today's drawing (the undo items' glyph peaks at the tones' lumas), moved here word for word on
//! their tests' setups. Their function parts stay under the function rows' names in
//! `smoke_tests.rs` (forms T and N); a slice that redraws the bar retires these.

use super::*;

/// L-a5: the look part of `the_bypass_button_bypasses_through_the_app` (same
/// setup): after two clicks on ⏻ the undo items peak at their tones' lumas.
#[test]
fn bar_peaks_after_two_panel_clicks_are_the_tone_lumas() {
    let mut rig = rig_selected_by(Rig::product_with, &[BandParams::default()]);
    let (x, y) = panel_button(&rig, crate::panel::PanelButton::Bypass);
    rig.move_to(x, y);
    rig.press();
    rig.release();
    rig.press();
    rig.release();
    assert!(rig.only().enabled, "restored");
    let restored = rig.frame();
    use crate::bar::layout::Tone::{Disabled, Modified, Normal};
    assert!(
        near(
            top_bar_peaks(&rig, &restored),
            tone_peaks([Normal, Disabled, Normal, Modified])
        ),
        "two changes: Undo, Copy lit, name dimmed"
    );
}

/// L-a6: the look part of `undo_and_redo_clicks_through_the_app` (same setup
/// to the undo): the undo items' glyph peaks follow the tones each state gives
/// ([`tone_peaks`]).
#[test]
fn the_undo_items_peak_at_their_tone_lumas_through_the_app() {
    use crate::bar::layout::Tone::{Disabled, Modified, Normal};
    let (fresh, changed_once, undone) = (
        tone_peaks([Disabled, Disabled, Disabled, Normal]),
        tone_peaks([Normal, Disabled, Normal, Modified]),
        tone_peaks([Disabled, Normal, Normal, Normal]),
    );
    let mut rig = Rig::product();
    let frame = rig.frame();
    let peaks = top_bar_peaks(&rig, &frame);
    assert!(near(peaks, fresh), "fresh: {peaks:?}");
    let (x, y) = rig.spot(75.201, -9.41);
    rig.move_to(x, y);
    rig.double_click();
    // Below the window, 38 rows under its bottom ((700, 750) at the reference).
    rig.move_to(x + 400.0, REFERENCE_SIZE.height + 38.0);
    let frame = rig.frame();
    let peaks = top_bar_peaks(&rig, &frame);
    assert!(near(peaks, changed_once), "created: {peaks:?}");

    // Undo and Redo through the rig's layout ((488, 18) and (516, 18) at
    // the reference).
    let (undo, redo) = (
        bar_point(&rig, BarContent::Icon(BarIcon::Undo)),
        bar_point(&rig, BarContent::Icon(BarIcon::Redo)),
    );
    let click = |rig: &mut Rig, (x, y): (f32, f32), to: (f32, f32)| {
        rig.move_to(x, y);
        rig.press();
        rig.move_to(to.0, to.1);
        rig.release();
    };
    click(&mut rig, redo, redo);
    click(&mut rig, undo, undo);
    let frame = rig.frame();
    let peaks = top_bar_peaks(&rig, &frame);
    assert!(near(peaks, undone), "undone: {peaks:?}");
}
