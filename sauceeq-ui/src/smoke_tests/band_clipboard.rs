//! The clipboard through iced: real mouse and key events
//! into the live widget tree, `SauceApp::update` for every message, frames drawn by the headless
//! renderer. Rows are found with the right-click layer's own placement (`menus::context::Place`)
//! and label measure, at the pointer of the right press. (Named `band_clipboard`: the parent module
//! imports iced's `clipboard`.)

use iced::Rectangle;
use sauceeq_dsp::band::BandId;

use crate::backend::params::BandDynamics;
use crate::clipboard::CopiedBand;
use crate::menus::context::{Laid, Place, Target, items};
use crate::preset::tests::dynamics_section::band3_dynamics;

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

/// Ctrl+`letter` through iced: Ctrl held, the key with Ctrl, Ctrl let go (one shell iteration
/// each).
fn ctrl(rig: &mut Rig, letter: &str) {
    use iced::keyboard::{Event as Key, Modifiers};
    rig.send_event(Event::Keyboard(Key::ModifiersChanged(Modifiers::COMMAND)));
    rig.send_event(super::typed_entry::char_key(letter, Modifiers::COMMAND));
    rig.send_event(Event::Keyboard(Key::ModifiersChanged(Modifiers::empty())));
}

/// Band `i` (0-based) a used Bell at `freq_hz`, +6 dB, carrying `dynamics`.
fn put_bell(s: &mut EqSnapshot, i: usize, freq_hz: f64, dynamics: BandDynamics) {
    let params = BandParams {
        freq_hz,
        gain_db: 6.0,
        ..BandParams::default_for(Shape::Bell)
    };
    s.bands[i] = BandSlot {
        used: true,
        params,
        solo: false,
    };
    s.dynamics[i] = dynamics;
}

fn band(i: u8) -> BandId {
    BandId::new(i).expect("band id")
}

/// The dynamics on the clipboard (#48): band 3 dynamic (on, Auto off, range +9 dB, threshold −50
/// dBFS, attack 10 %, release 90 %, Free on at 300 Hz … 3 kHz) selected by a click on its dot,
/// Ctrl+C (no host call, no undo state), Ctrl+V: band 1 (the lowest free number) is created with
/// band 3's values and exactly its nine dynamics, one undo state, the host's calls bracketed;
/// Undo removes it.
#[test]
fn ctrl_c_ctrl_v_of_a_dynamic_band_carries_its_dynamics() {
    let mut start = EqSnapshot::default();
    put_bell(&mut start, 2, 1000.0, band3_dynamics());
    let mut rig = Rig::product_with(start.clone());
    let at = dot_of(&rig, band(2));
    click_at(&mut rig, at.0, at.1);
    assert_eq!(rig.app.state().selection.bands(), [band(2)], "selected");
    let depth = undo_depth(&rig);
    rig.mock.clear_calls();
    ctrl(&mut rig, "c");
    assert_eq!(rig.mock.calls(), [], "Copy: no host call");
    assert_eq!(undo_depth(&rig), depth, "Copy: no undo state");
    ctrl(&mut rig, "v");
    let state = rig.app.state();
    assert_eq!(state.used_bands(), [band(0), band(2)], "pasted in band 1");
    let pasted = state.snapshot.band(band(0)).params;
    assert_eq!(pasted, state.snapshot.band(band(2)).params);
    assert_eq!(state.snapshot.dynamics[0], band3_dynamics(), "its nine");
    assert_eq!(undo_depth(&rig), depth + 1, "one undo state");
    rig.mock.assert_bracketed();
    assert_eq!(rig.mock.snapshot(), rig.app.state().snapshot);
    rig.app.update(crate::app::Message::Undo);
    assert_eq!(rig.app.state().used_bands(), [band(2)], "Undo removes it");
    assert_eq!(undo_depth(&rig), depth);
    assert_eq!(rig.mock.snapshot(), rig.app.state().snapshot);
}

/// A static band copied and pasted into the lowest free slot, which still holds a deleted dynamic
/// band's values, makes a static band: `Dynamic` written false in the paste's gesture. A
/// clipboard holding values outside the ranges (another build's) pastes them clamped.
#[test]
fn ctrl_v_of_a_static_band_over_a_deleted_dynamic_one_is_static() {
    let mut start = EqSnapshot::default();
    put_bell(&mut start, 0, 200.0, BandDynamics::default());
    // Band 2 deleted while dynamic: unused, its dynamics left as they were.
    put_bell(&mut start, 1, 5000.0, band3_dynamics());
    start.bands[1].used = false;
    start.bands[1].params.enabled = false;
    let mut rig = Rig::product_with(start);
    let at = dot_of(&rig, band(0));
    click_at(&mut rig, at.0, at.1);
    ctrl(&mut rig, "c");
    let depth = undo_depth(&rig);
    rig.mock.clear_calls();
    ctrl(&mut rig, "v");
    let dynamic = ParamId::Band(band(1), BandParam::Dynamic);
    let calls = rig.mock.calls();
    let i = calls
        .iter()
        .position(|&c| c == Call::Set(dynamic, ParamValue::Bool(false)));
    let begun = calls.iter().position(|&c| c == Call::Begin(dynamic));
    assert!(
        matches!((begun, i), (Some(b), Some(i)) if b < i),
        "{calls:?}"
    );
    let state = rig.app.state();
    assert_eq!(state.used_bands(), [band(0), band(1)]);
    assert_eq!(
        state.snapshot.dynamics[1],
        BandDynamics::default(),
        "static"
    );
    assert_eq!(undo_depth(&rig), depth + 1);
    rig.mock.assert_bracketed();
    assert_eq!(rig.mock.snapshot(), rig.app.state().snapshot);

    let wild = BandDynamics {
        range_db: 40.0,
        low_hz: 5.0,
        ..band3_dynamics()
    };
    let params = rig.app.state().snapshot.band(band(0)).params;
    let copied = CopiedBand {
        params,
        dynamics: wild,
    };
    rig.app.clipboard.set(vec![copied]);
    ctrl(&mut rig, "v");
    let clamped = BandDynamics {
        range_db: 30.0,
        low_hz: 10.0,
        ..band3_dynamics()
    };
    assert_eq!(
        rig.app.state().snapshot.dynamics[2],
        clamped,
        "range 40 → 30, low 5 → 10"
    );
    assert_eq!(rig.mock.snapshot(), rig.app.state().snapshot);
}
