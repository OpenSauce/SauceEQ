//! A/B and Copy through iced: real mouse events into the live
//! widget tree at 1187 × 712, every published message through `SauceApp::update` ([`Rig`]).
//! A traced sequence of presses — on the bar's A/B (567, 19), Copy (598, 19),
//! Undo (488, 18) and Redo (516, 18), the edits between them at the trace's
//! points — with the measured read-backs and top-bar states as literals.

use super::*;
use crate::backend::{ParamBackend, SlotLetter};

/// A0, the traced A: "B1 Bell 1 kHz +6 dB, Q 1; range 12".
pub(crate) fn a0() -> EqSnapshot {
    let mut s = EqSnapshot::default();
    let params = BandParams {
        freq_hz: 1000.0,
        gain_db: 6.0,
        q: 1.0,
        ..BandParams::default_for(Shape::Bell)
    };
    let (used, solo) = (true, false);
    s.bands[0] = BandSlot { used, params, solo };
    s
}

pub(crate) fn click(rig: &mut Rig, (x, y): (f32, f32)) {
    click_at(rig, x, y);
}

/// The pointer leaves the window (no hover left on the display), as before the first frame.
fn leave(rig: &mut Rig) {
    rig.send(mouse::Event::CursorLeft);
    rig.cursor = mouse::Cursor::Unavailable;
}

// "the active letter is drawn bright (grey level 200), the other dim (84 / 96)"
// (results l.222): with A live "A" is lit and "B" dim; after a click on A/B the two swap, and
// a click back draws the item as at first (its hit box). With both slots holding A0 nothing else
// differs: the frame changes only in A/B, where Undo lights and where the preset name takes its
// modified tone (a history step), and Copy keeps its tone.
//
// Part a (a4): each letter's contrast follows its slot (F-a4); the letters' peaks
// are L-a4.
#[test]
fn the_live_letter_is_drawn_lit() {
    let mut rig = Rig::product_with(a0());
    let pair = crate::backend::AbSlots {
        active: SlotLetter::A,
        other: a0(),
    };
    rig.mock.set_ab_slots(&pair);
    rig.app = SauceApp::with_regions(std::sync::Arc::new(rig.mock.clone()), rig.app.regions());
    rig.app
        .update(crate::app::Message::Resized(crate::scenes::REFERENCE_SIZE));
    let a_live = rig.frame();
    // A/B through the rig's layout ([`AB`] at the reference).
    let ab_at = bar_point(&rig, crate::bar::layout::Content::AB);
    let copy_a = rig.app.bar_state().copy_lit;
    click(&mut rig, ab_at);
    leave(&mut rig);
    let b_live = rig.frame();
    // F-a4: K of each half of the A/B item against its rest block (today, with no block, the
    // bar's ground): the live letter's half has more contrast.
    let (half_a, half_b) = ab_halves(&rig);
    let g = bar_ground(&rig);
    let k = |img: &[u8], half: &Cells| contrast_sum(img, half.clone(), g);
    let (aa, ba) = (k(&a_live, &half_a), k(&b_live, &half_a));
    let (bb, ab) = (k(&b_live, &half_b), k(&a_live, &half_b));
    println!("F-a4: halves {half_a:?} / {half_b:?}, ground {g:?}");
    println!(
        "F-a4: K(a_live, A) {aa:.1}, K(b_live, A) {ba:.1}, K(b_live, B) {bb:.1}, K(a_live, B) {ab:.1}"
    );
    assert!(
        aa > ba && bb > ab,
        "each letter's contrast follows its slot"
    );
    // Form N: only A/B, Undo, the preset name (and Copy's text) may change; Copy's tone does not.
    use crate::bar::layout::{Content as C, Icon::Undo};
    let m = [C::AB, C::Icon(Undo), C::PresetName, C::Text("Copy")];
    assert_nothing_but(&rig, &a_live, &b_live, &m);
    let copy_b = rig.app.bar_state().copy_lit;
    println!("form N: copy_lit A live {copy_a}, B live {copy_b}");
    assert_eq!(copy_a, copy_b, "Copy's tone is the same in both");
    click(&mut rig, ab_at);
    leave(&mut rig);
    let again = rig.frame();
    let (cols, rows) = cells_of(bar_item(&rig, C::AB).hit_rect(REFERENCE_SIZE));
    assert_eq!(
        changed_in_box(&a_live, &again, cols, rows),
        0,
        "A live again"
    );
}

/// The "A" half and the "B" half of the A/B item's cell, from the bar's layout (its box split down
/// its middle; 559–566 / 567–574 × 14–24 today, where `letter_peaks` reads 559–564 / 569–574).
fn ab_halves(rig: &Rig) -> (Cells, Cells) {
    let (cols, rows) =
        cells_of(bar_item(rig, crate::bar::layout::Content::AB).rect(REFERENCE_SIZE));
    let mid = (cols.start() + cols.end()).div_ceil(2);
    (
        (*cols.start()..=mid - 1, rows.clone()),
        (mid..=*cols.end(), rows),
    )
}
