//! The right-click menus through iced: real mouse and key events into the
//! live widget tree, `SauceApp::update` for every message, frames drawn by the headless renderer.
//! The menu's rows are found with the layer's own placement (`menus::context::Place`) and label
//! measure, at the pointer of the right press.

use iced::Rectangle;

use crate::app::Message;
use crate::menus::context::{Laid, Place, Row, Target, items, place_in_app};

use super::*;

/// The menu for `target` opened at `at`, with row `sub`'s submenu open: its rows, layout and
/// place in the rig's window — the layer's own while that menu is open (`place_in_app`: on the
/// product the place from the box, the submenu's own), else at `at`.
pub(crate) fn menu(
    rig: &Rig,
    target: Target,
    at: Point,
    sub: Option<usize>,
) -> (Vec<Row>, Laid, Place) {
    let rows = items::rows(rig.app.state(), target);
    let laid = Laid::on(&rows, rig.app.regions());
    let open = rig.app.context_menu().current();
    let place = match open.filter(|o| o.target == target && o.at == at) {
        Some(_) => place_in_app(&rig.app, &laid, sub, REFERENCE_SIZE),
        None => Place::new(at, &laid, sub, REFERENCE_SIZE),
    };
    (rows, laid, place)
}

/// The index of row `label` in `rows`.
pub(crate) fn index(rows: &[Row], label: &str) -> usize {
    let i = rows.iter().position(|r| r.label() == Some(label));
    i.unwrap_or_else(|| panic!("no row {label}"))
}

/// The centre of `r`.
pub(crate) fn centre_of(r: Rectangle) -> (f32, f32) {
    (r.x + r.width / 2.0, r.y + r.height / 2.0)
}

/// A right click where the pointer is.
pub(crate) fn right_click(rig: &mut Rig) {
    rig.send(mouse::Event::ButtonPressed(mouse::Button::Right));
    rig.send(mouse::Event::ButtonReleased(mouse::Button::Right));
}

/// The open menu's target.
pub(crate) fn open(rig: &Rig) -> Option<Target> {
    rig.app.context_menu().current().map(|o| o.target)
}

/// The two-band rig's band `i` id and its dot centre (as the pointer's pixel centre).
pub(crate) fn dot(rig: &Rig, i: usize) -> (sauceeq_dsp::band::BandId, (f32, f32)) {
    let id = rig.app.state().used_bands()[i];
    let c = rig.centre(&rig.app.state().snapshot.band(id).params);
    (id, (c.0 as f32 + 0.5, c.1 as f32 + 0.5))
}

/// The hovered band.
pub(crate) fn hovered(rig: &Rig) -> Option<sauceeq_dsp::band::BandId> {
    rig.app.state().hover.and_then(|h| h.band)
}

// LM §3 (VERIFIED, traced): a right click on a
// Bell's dot selects it and opens its menu at the pointer; the band's panel and its parameter box
// stay drawn under it: closing the menu again changes no pixel outside the menu's box. While it is
// open a move over the plot reaches nothing beneath (the range drop-down's rule): no
// hover change, the box stays.
#[test]
fn a_right_click_on_a_dot_opens_its_menu_through_the_app() {
    let mut rig = bell1_rig_by(Rig::product_with);
    let (id, at) = dot(&rig, 0);
    rig.move_to(at.0, at.1);
    assert_eq!(hovered(&rig), Some(id));
    right_click(&mut rig);
    assert_eq!(open(&rig), Some(Target::Band(id)));
    assert_eq!(rig.app.state().selection.bands(), [id], "selected");
    assert!(crate::panel::Model::of(rig.app.state()).is_some(), "panel");
    let shown = rig.app.param_display().map(|m| (m.band, m.alpha));
    assert_eq!(shown, Some((id, 1.0)), "the parameter box");
    assert_eq!(undo_depth(&rig), 0);
    assert!(rig.mock.calls().is_empty(), "{:?}", rig.mock.calls());
    let with_menu = rig.frame();
    let (_, _, place) = menu(&rig, Target::Band(id), Point::new(at.0, at.1), None);
    let o = place.outer;
    let (x0, y0) = (o.x as u32, o.y as u32);
    // The look (design; the menus' part b re-states these lines for the list form):
    // the edge on the middle of the block's top side, the block in the pad 3 px below
    // it, and the rect's own corner pixel outside the 12 px corner.
    let mid = x0 + o.width as u32 / 2;
    assert_eq!(
        rgb(&with_menu, (mid, y0)),
        token(theme::MENU_BORDER),
        "edge"
    );
    assert_eq!(
        rgb(&with_menu, (mid, y0 + 3)),
        token(theme::MENU_BG),
        "block"
    );
    assert_ne!(
        rgb(&with_menu, (x0, y0)),
        token(theme::MENU_BG),
        "the corner"
    );
    let (x1, y1) = (x0 + o.width as u32 - 1, y0 + o.height as u32 - 1);

    // A move over the plot: nothing beneath hears it.
    let moved = publish_move(&mut rig, 300.0, 450.0);
    let display = |m: &Message| matches!(m, Message::Interaction { .. });
    assert!(!moved.iter().any(display), "{moved:?}");
    assert_eq!(hovered(&rig), Some(id), "no hover change");
    assert_eq!(rig.app.param_display().map(|m| m.band), Some(id));

    key_press(&mut rig, iced::keyboard::key::Named::Escape);
    assert_eq!(open(&rig), None, "Escape");
    let closed = rig.frame();
    // Re-stated: outside both the menu's rect and the box's rect (left out of the
    // equality as F-d8 does) no pixel differs.
    let band = rig.app.state().snapshot.band(id).params;
    let the_box = box_rect(param_box(&rig, &band));
    let outside = (0..H).flat_map(|y| (0..W).map(move |x| (x, y)));
    let differ = outside
        .filter(|&p| !holds(place.outer, p) && !holds(the_box, p))
        .filter(|&p| rgb(&with_menu, p) != rgb(&closed, p))
        .count();
    assert_eq!(
        differ, 0,
        "pixels outside the menu's and the box's rects changed"
    );
    let inside = (y0..=y1).flat_map(|y| (x0..=x1).map(move |x| (x, y)));
    let drawn = inside
        .filter(|&p| rgb(&with_menu, p) != rgb(&closed, p))
        .count();
    assert!(drawn > 1000, "menu drawn: {drawn} px");
}

// Part d, F-d8: the function lines of
// `a_right_click_on_a_dot_opens_its_menu_through_the_app` (which stays, unedited, as
// the look test), word for word: a right click on a Bell's dot selects it and opens its
// menu at the pointer, the band's panel and its parameter box shown; a move over the plot while it
// is open reaches nothing beneath. The menu is drawn (its block and every row), the box is
// drawn with the menu open and after Escape closes it (form X), and closing it changes no pixel
// outside the menu's rect and the box's rect.
#[test]
fn a_right_click_on_a_dot_selects_it_and_opens_its_menu_through_the_app() {
    let mut rig = bell1_rig_by(Rig::product_with);
    let (id, at) = dot(&rig, 0);
    rig.move_to(at.0, at.1);
    assert_eq!(hovered(&rig), Some(id));
    right_click(&mut rig);
    assert_eq!(open(&rig), Some(Target::Band(id)));
    assert_eq!(rig.app.state().selection.bands(), [id], "selected");
    assert!(crate::panel::Model::of(rig.app.state()).is_some(), "panel");
    let shown = rig.app.param_display().map(|m| (m.band, m.alpha));
    assert_eq!(shown, Some((id, 1.0)), "the parameter box");
    assert_eq!(undo_depth(&rig), 0);
    assert!(rig.mock.calls().is_empty(), "{:?}", rig.mock.calls());
    let with_menu = rig.frame();
    let with_menu_s0 = frame_without_the_box(&mut rig);

    // A move over the plot: nothing beneath hears it.
    let moved = publish_move(&mut rig, 300.0, 450.0);
    let display = |m: &Message| matches!(m, Message::Interaction { .. });
    assert!(!moved.iter().any(display), "{moved:?}");
    assert_eq!(hovered(&rig), Some(id), "no hover change");
    assert_eq!(rig.app.param_display().map(|m| m.band), Some(id));

    key_press(&mut rig, iced::keyboard::key::Named::Escape);
    assert_eq!(open(&rig), None, "Escape");
    let closed = rig.frame();
    let closed_s0 = frame_without_the_box(&mut rig);
    let (rows, laid, place) = menu(&rig, Target::Band(id), Point::new(at.0, at.1), None);
    let band = rig.app.state().snapshot.band(id).params;
    let the_box = box_rect(param_box(&rig, &band));
    // The menu is drawn: its block (the 4 px pad round the wells and the 4 px gaps between
    // them) changes at least half of its pixels, and every labelled row changes at least 100
    // (its text; `Cut`, the shortest, changes 164 here). The wells may match what lies under
    // them, so the share of the whole rect is not the measure.
    let o = place.outer;
    let strip =
        |x: f32, y: f32, w: f32, h: f32| Rectangle::new(Point::new(x, y), iced::Size::new(w, h));
    let rects = place.rows(&laid);
    let mut block = vec![
        strip(o.x, o.y, o.width, 4.0),
        strip(o.x, o.y + o.height - 4.0, o.width, 4.0),
        strip(o.x, o.y + 4.0, 4.0, o.height - 8.0),
        strip(o.x + o.width - 4.0, o.y + 4.0, 4.0, o.height - 8.0),
    ];
    let gaps = (0..rows.len()).filter(|&i| rows[i].label().is_none());
    block.extend(gaps.map(|i| strip(o.x + 4.0, rects[i].y + 2.0, o.width - 8.0, 4.0)));
    assert_eq!(block.len(), 7, "the pad's four sides and three gaps");
    let drawn: usize = block
        .iter()
        .map(|&r| differing_in(&with_menu, &closed, r))
        .sum();
    let area: usize = block.iter().map(|&r| pixels_of(r).count()).sum();
    assert!(2 * drawn >= area, "the block drawn: {drawn} of {area} px");
    for (i, row) in rows.iter().enumerate().filter(|(_, r)| r.label().is_some()) {
        let text = differing_in(&with_menu, &closed, rects[i]);
        assert!(text >= 100, "{:?} drawn: {text} px", row.label());
    }
    let open_box = box_drawn(&with_menu, &with_menu_s0, the_box);
    assert!(open_box >= 20, "the box with the menu open: {open_box} px");
    let closed_box = box_drawn(&closed, &closed_s0, the_box);
    assert!(closed_box >= 20, "the box after closing: {closed_box} px");
    let all = (0..H).flat_map(|y| (0..W).map(move |x| (x, y)));
    let differ = all
        .filter(|&p| !holds(place.outer, p) && !holds(the_box, p))
        .filter(|&p| rgb(&with_menu, p) != rgb(&closed, p))
        .count();
    assert_eq!(
        differ, 0,
        "pixels outside the menu's and the box's rects changed"
    );
}

// Shape ▸ opens its submenu on hover (here at once, INFERRED → H7);
// a click on "Low Shelf" there makes the Bell a Low Shelf, one undo state, bracketed.
#[test]
fn hover_shape_and_click_low_shelf_through_the_app() {
    let mut rig = bell1_rig_by(Rig::product_with);
    let (id, at) = dot(&rig, 0);
    rig.move_to(at.0, at.1);
    right_click(&mut rig);
    let at = Point::new(at.0, at.1);
    let (rows, laid, place) = menu(&rig, Target::Band(id), at, None);
    let shape = index(&rows, "Shape");
    let (x, y) = centre_of(place.rows(&laid)[shape]);
    rig.move_to(x, y);
    let (_, laid, place) = menu(&rig, Target::Band(id), at, Some(shape));
    let sub = place.sub_rows(&laid);
    assert_eq!(sub.len(), 10, "ten shapes");
    let lit = rig.frame();
    let (sx, sy) = centre_of(sub[1]);
    // The look (design; re-stated by the menus' part b): the Shape row's pill at list x 14 on the
    // row's centre line, the row from the layout.
    assert_eq!(
        rgb(&lit, (place.outer.x as u32 + 14, y as u32)),
        token(theme::MENU_HIGHLIGHT),
        "Shape ▸ lit"
    );
    rig.move_to(sx, sy);
    rig.press();
    rig.release();
    assert_eq!(rig.only().shape, Shape::LowShelf);
    assert_eq!(open(&rig), None);
    assert_eq!(undo_depth(&rig), 1, "one undo state");
    rig.mock.assert_bracketed();
    assert_eq!(rig.mock.snapshot(), rig.app.state().snapshot);
}

// Part d, F-d9: the function lines of
// `hover_shape_and_click_low_shelf_through_the_app` (which stays as the look
// test), word for word: Shape ▸ opens its submenu on hover and lights its row (form R against the
// menu before the hover); a click on "Low Shelf" there makes the Bell a Low Shelf, one undo
// state, bracketed.
#[test]
fn the_band_menu_s_shape_row_sets_a_low_shelf_through_the_app() {
    let mut rig = bell1_rig_by(Rig::product_with);
    let (id, at) = dot(&rig, 0);
    rig.move_to(at.0, at.1);
    right_click(&mut rig);
    // Form R's N: the menu open before the hover, the pointer where the right press opened it.
    let unlit = rig.frame();
    let at = Point::new(at.0, at.1);
    let (rows, laid, place) = menu(&rig, Target::Band(id), at, None);
    let row_rects = place.rows(&laid);
    let shape = index(&rows, "Shape");
    let (x, y) = centre_of(place.rows(&laid)[shape]);
    rig.move_to(x, y);
    let (_, laid, place) = menu(&rig, Target::Band(id), at, Some(shape));
    let sub = place.sub_rows(&laid);
    assert_eq!(sub.len(), 10, "ten shapes");
    let lit = rig.frame();
    let (sx, sy) = centre_of(sub[1]);
    // The submenu opened by the hover is drawn over the menu's right edge (its left border on the
    // rows' last column): form R reads the rows off the submenu's rect (reported).
    let over = place.sub.map(|(_, r)| r);
    assert!(over.is_some(), "the submenu is open");
    let shape_lit = row_is_lit_off(&row_rects, over, &unlit, &lit, shape);
    assert!(shape_lit, "Shape ▸ lit");
    rig.move_to(sx, sy);
    rig.press();
    rig.release();
    assert_eq!(rig.only().shape, Shape::LowShelf);
    assert_eq!(open(&rig), None);
    assert_eq!(undo_depth(&rig), 1, "one undo state");
    rig.mock.assert_bracketed();
    assert_eq!(rig.mock.snapshot(), rig.app.state().snapshot);
}
