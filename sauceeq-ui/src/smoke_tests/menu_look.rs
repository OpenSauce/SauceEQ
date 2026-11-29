//! Today's drawing of the range drop-down and of the box after it closes (part d,
//! d, L-d1 and L-d5): the look lines split, word for word, from the drop-down's smoke tests in
//! `smoke_tests.rs` (`range_list_nothing_beneath_hovers_or_takes_the_wheel_while_open`,
//! `range_press_on_the_button_release_on_30_db_chooses_it`,
//! `range_list_down_down_enter_chooses_6_db`,
//! `the_pointer_onto_a_row_takes_the_highlight_over`), each test re-running its
//! function test's setup. They are named for a design row or carry no row id and still assert
//! today's values; the menus' slice retires or re-states them on the slice's conditions (L-d5 not before the
//! slice's Q5 is answered).

use iced::{Point, mouse};

use super::{
    Rig, captured, click_at, corner, key_press, param_box, range_button_middle, range_place,
    range_row_middle, rgb, rig_two_bands_by, theme, token,
};

/// Whether drop-down row `i` (0 = "3 dB") is drawn lit: its item rect's corners and a point left
/// of the text carry the highlight token. (Moved word for word from `smoke_tests::row_lit`, which
/// form R re-defined: d5 – d7.) The corners are read `ROW_RADIUS` in from the item
/// rect's, inside the product row's round-cornered pill (the menus' part d1:
/// corner 6; the points re-derived, the token unchanged).
fn row_lit(rig: &Rig, img: &[u8], i: u32) -> bool {
    let row = range_place(rig).rows().nth(i as usize).expect("four rows");
    let ((x, y), (w, h)) = (corner(row), (row.width as u32, row.height as u32));
    let hl = token(theme::MENU_HIGHLIGHT);
    let r = crate::widgets::list::ROW_RADIUS as u32;
    [
        (x + r, y + r),
        (x + w - 1 - r, y + h - 1 - r),
        (x + 6, y + 8),
    ]
    .into_iter()
    .all(|p| rgb(img, p) == hl)
}

/// L-d1 (no row id): after the drop-down closes, the move onto B2's dot shows
/// its parameter display over more than 100 px of the box's rect against the frame with the
/// drop-down open and the pointer on the dot. The setup is the function test's
/// (`range_list_nothing_beneath_hovers_or_takes_the_wheel_while_open`), which keeps form
/// X for the box.
#[test]
fn the_box_after_closing_covers_100_px_through_the_app() {
    let mut rig = rig_two_bands_by(Rig::product_with);
    let ids = rig.app.state().used_bands();
    let b2 = rig.app.state().snapshot.band(ids[1]).params;
    let dot = rig.centre(&b2);
    let at = (dot.0 as f32 + 0.5, dot.1 as f32 + 0.5);
    let button = range_button_middle(&rig);
    click_at(&mut rig, button.x, button.y);
    let position = Point::new(at.0, at.1);
    let moved = captured(&mut rig, mouse::Event::CursorMoved { position });
    assert!(moved.0, "the drop-down takes the move");
    let on_dot = rig.frame();
    for y in [1.0, -1.0] {
        let delta = mouse::ScrollDelta::Lines { x: 0.0, y };
        let _ = captured(&mut rig, mouse::Event::WheelScrolled { delta });
    }
    key_press(&mut rig, iced::keyboard::key::Named::Escape);
    rig.move_to(at.0, at.1);
    let (p0, p1) = param_box(&rig, &b2);
    let after = rig.frame();
    let in_box = (p0.1..=p1.1).flat_map(|y| (p0.0..=p1.0).map(move |x| (x, y)));
    let shown = in_box
        .filter(|&p| rgb(&after, p) != rgb(&on_dot, p))
        .count();
    assert!(shown > 100, "the parameter display shows: {shown} px");
}

/// L-d5 (d5 – d7; design): a lit drop-down row carries the highlight token
/// at its item rect's corners and left of its text — held on "30 dB" from the press on the button
/// (d5's setup), Down and Down from the open drop-down (d6's), Down then the pointer onto "30 dB"
/// (d7's). The function tests read "lit" by form R; retired only once the slice's Q5 is answered.
#[test]
fn range_rows_light_in_menu_highlight_at_their_corners() {
    use iced::keyboard::key::Named;
    // d5's setup.
    let mut rig = Rig::product();
    let at = range_button_middle(&rig);
    rig.move_to(at.x, at.y);
    rig.press();
    let (six, thirty) = (range_row_middle(&rig, 1), range_row_middle(&rig, 3));
    rig.move_to(six.x, six.y);
    rig.move_to(thirty.x, thirty.y);
    let held = rig.frame();
    assert!(row_lit(&rig, &held, 3), "the 30 dB row is lit while held");
    assert!(!row_lit(&rig, &held, 1), "only that row");
    // d6's setup.
    let mut rig = Rig::product();
    let at = range_button_middle(&rig);
    click_at(&mut rig, at.x, at.y);
    let img = rig.frame();
    assert!((0..4).all(|i| !row_lit(&rig, &img, i)), "no row lit");
    key_press(&mut rig, Named::ArrowDown);
    let img = rig.frame();
    assert!(row_lit(&rig, &img, 0), "3 dB lit");
    key_press(&mut rig, Named::ArrowDown);
    let img = rig.frame();
    assert!(
        row_lit(&rig, &img, 1) && !row_lit(&rig, &img, 0),
        "6 dB lit"
    );
    // d7's setup.
    let mut rig = Rig::product();
    let at = range_button_middle(&rig);
    click_at(&mut rig, at.x, at.y);
    key_press(&mut rig, Named::ArrowDown);
    let thirty = range_row_middle(&rig, 3);
    rig.move_to(thirty.x, thirty.y);
    let img = rig.frame();
    assert!(
        row_lit(&rig, &img, 3) && !row_lit(&rig, &img, 0),
        "30 dB lit, 3 dB not"
    );
}
