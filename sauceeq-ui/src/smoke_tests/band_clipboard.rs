//! The clipboard through iced: real mouse and key events
//! into the live widget tree, `SauceApp::update` for every message, frames drawn by the headless
//! renderer. Rows are found with the right-click layer's own placement (`menus::context::Place`)
//! and label measure, at the pointer of the right press. (Named `band_clipboard`: the parent module
//! imports iced's `clipboard`.)

use iced::Rectangle;

use crate::menus::context::{Laid, Place, Target, items};

use super::*;

/// A right click where the pointer is.
fn right_click(rig: &mut Rig) {
    rig.send(mouse::Event::ButtonPressed(mouse::Button::Right));
    rig.send(mouse::Event::ButtonReleased(mouse::Button::Right));
}

/// The open menu's target.
fn open(rig: &Rig) -> Option<Target> {
    rig.app.context_menu().current().map(|o| o.target)
}

/// The rect of row `label` of the menu for `target` opened at `at` (the clipboard moves no row).
fn row_rect(rig: &Rig, target: Target, at: Point, label: &str) -> Rectangle {
    let rows = items::rows(rig.app.state(), target);
    let laid = Laid::on(&rows, rig.app.regions());
    let place = Place::new(at, &laid, None, REFERENCE_SIZE);
    let i = rows.iter().position(|r| r.label() == Some(label));
    place.rows(&laid)[i.unwrap_or_else(|| panic!("no row {label}"))]
}

/// The centre of `r`.
fn centre_of(r: Rectangle) -> (f32, f32) {
    (r.x + r.width / 2.0, r.y + r.height / 2.0)
}

/// The pixels of `r` that differ between frames `a` and `b`.
fn differ_in(a: &[u8], b: &[u8], r: Rectangle) -> usize {
    let (x0, y0) = (r.x as u32, r.y as u32);
    let (x1, y1) = (x0 + r.width as u32, y0 + r.height as u32);
    let px = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y)));
    px.filter(|&p| rgb(a, p) != rgb(b, p)).count()
}

/// Band `id`'s dot centre, as the pointer's pixel centre.
fn dot_of(rig: &Rig, id: sauceeq_dsp::band::BandId) -> (f32, f32) {
    let c = rig.centre(&rig.app.state().snapshot.band(id).params);
    (c.0 as f32 + 0.5, c.1 as f32 + 0.5)
}

/// The empty display (off BELL1's dot, area and curve).
const EMPTY: (f32, f32) = (400.0, 450.0);

// Traced (VERIFIED: Paste dim with nothing copied, enabled after a Copy) and
// the manual (Copy on a dot, Paste on the background); INFERRED placement and selection →
// a harness group. BELL1 (Bell 1 kHz +6 dB): with nothing copied the background menu's "Paste" is drawn
// dim and a click on it chooses nothing. A right press on the dot, a click on "Copy": nothing
// changes. A right press on the empty display, the background menu again: its "Paste" row is drawn
// differently now (the row above, "Copy all", not), and a click on it creates B2 with B1's values,
// the only selection, one undo state, the host's calls bracketed.
#[test]
fn copy_on_a_dot_then_paste_on_the_empty_display_through_the_app() {
    let mut rig = bell1_rig_by(Rig::product_with);
    let b1 = rig.app.state().used_bands()[0];
    let empty = Point::new(EMPTY.0, EMPTY.1);
    rig.move_to(EMPTY.0, EMPTY.1);
    right_click(&mut rig);
    assert_eq!(open(&rig), Some(Target::Background));
    let paste = row_rect(&rig, Target::Background, empty, items::PASTE);
    let copy_all = row_rect(&rig, Target::Background, empty, items::COPY_ALL);
    let dim = rig.frame();
    let (px, py) = centre_of(paste);
    click_at(&mut rig, px, py);
    assert_eq!(
        open(&rig),
        Some(Target::Background),
        "a dim row chooses nothing"
    );
    assert_eq!(rig.app.state().used_bands(), [b1]);
    key_press(&mut rig, iced::keyboard::key::Named::Escape);
    assert_eq!(open(&rig), None);

    let at = dot_of(&rig, b1);
    rig.move_to(at.0, at.1);
    right_click(&mut rig);
    assert_eq!(open(&rig), Some(Target::Band(b1)));
    let copy = row_rect(&rig, Target::Band(b1), Point::new(at.0, at.1), items::COPY);
    let (cx, cy) = centre_of(copy);
    click_at(&mut rig, cx, cy);
    assert_eq!(open(&rig), None, "chosen");
    assert_eq!(undo_depth(&rig), 0, "Copy: no undo state");
    assert!(rig.mock.calls().is_empty(), "{:?}", rig.mock.calls());

    rig.move_to(EMPTY.0, EMPTY.1);
    right_click(&mut rig);
    assert_eq!(open(&rig), Some(Target::Background));
    let lit = rig.frame();
    let changed = differ_in(&dim, &lit, paste);
    assert!(changed > 20, "Paste drawn enabled: {changed} px changed");
    assert_eq!(
        differ_in(&dim, &lit, copy_all),
        0,
        "Copy all's row the same"
    );
    click_at(&mut rig, px, py);
    assert_eq!(open(&rig), None);
    let state = rig.app.state();
    let used = state.used_bands();
    assert_eq!(used.len(), 2, "pasted: {used:?}");
    let b2 = used[1];
    assert_eq!(b2.get(), 1, "the lowest free number");
    assert_eq!(
        state.snapshot.band(b2).params,
        state.snapshot.band(b1).params
    );
    assert_eq!(state.snapshot.band(b2).params.gain_db, 6.0);
    assert_eq!(state.selection.bands(), [b2], "the pasted band selected");
    assert_eq!(undo_depth(&rig), 1);
    rig.mock.assert_bracketed();
    assert_eq!(rig.mock.snapshot(), rig.app.state().snapshot);
}
