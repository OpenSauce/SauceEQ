//! Presses where a band dot meets the members over the plot's edges, and the plot's gestures
//! under the level meter, through the app's whole view (`SauceApp::view`'s stack, the range
//! layer included) at the default window 1312 × 668.
//!
//! - A dot over the closed range button takes the press (a single one, a double-click, a right
//!   press, a group drag), the pointer's look and the hover; the button keeps the wheel; with the list open the button and the list are above the dots.
//! - Under the meter's groove a background drag starts a lasso and a right press opens the
//!   background menu, as on the rest of the plot.

use iced::advanced::clipboard;
use iced::advanced::renderer::{Headless, Style};
use iced::theme::Base;
use iced::{Event, Pixels, Point, Renderer, Size, keyboard, mouse};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;
use sauceeq_dsp::band::{BandId, BandParams};

use crate::app::{Message, SauceApp};
use crate::backend::{DisplayRange, EqSnapshot};
use crate::graph::interaction::InputEvent;
use crate::layout_product_tests::{Driven, bell, near, product, with_bands};
use crate::menus::context::Target as MenuTarget;
use crate::model::state::BandPart;

/// The default window.
const LONG: Size = Size::new(1312.0, 668.0);

/// Band 1.
const B1: BandId = BandId::new(0).expect("band 1");

/// Band 2.
const B2: BandId = BandId::new(1).expect("band 2");

/// A Bell at 30 kHz, +12 dB (Q 1) at range 12: its centre (1268.27, 79) lies 9.27 px inside the
/// range button (1259 … 1303 × 69 … 88) on its rows.
fn dot_on_the_button() -> EqSnapshot {
    let mut snapshot = with_bands(&[BandParams {
        freq_hz: 30_000.0,
        ..bell(12.0)
    }]);
    snapshot.display_range = DisplayRange::Db12;
    snapshot
}

/// The dot's centre, checked against the layout, and the button, at 1312 × 668.
fn centre_and_button() -> ((f32, f32), iced::Rectangle) {
    let l = product(LONG, DisplayRange::Db12);
    near(l.x_of_freq(30_000.0), 1268.27, 0.005, "30 kHz at x 1268.27");
    near(l.y_of_db(12.0), 79.0, 1e-9, "+12 dB on row 79");
    let button = l.range_button();
    assert_eq!(
        (button.x, button.y, button.width, button.height),
        (1259.0, 69.0, 45.0, 20.0)
    );
    ((1268.0, 79.0), button)
}

/// `app`'s frame at 1312 × 668 with the pointer `cursor` (one `UserInterface` pass with a
/// redraw, tiny-skia, as shipped).
fn frame(app: &SauceApp, cursor: mouse::Cursor) -> Vec<u8> {
    let mut renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
        crate::theme::FONT,
        Pixels(16.0),
        Some("tiny-skia"),
    ))
    .expect("headless tiny-skia renderer");
    let mut ui = UserInterface::build(app.view(), LONG, Cache::default(), &mut renderer);
    let redraw = [Event::Window(iced::window::Event::RedrawRequested(
        std::time::Instant::now(),
    ))];
    let mut messages = Vec::new();
    let r = &mut renderer;
    let _ = ui.update(&redraw, cursor, r, &mut clipboard::Null, &mut messages);
    let theme = iced::Theme::Dark;
    let text_color = theme.base().text_color;
    ui.draw(&mut renderer, &theme, &Style { text_color }, cursor);
    let px = Size::new(LONG.width as u32, LONG.height as u32);
    renderer.screenshot(px, 1.0, theme.base().background_color)
}

/// The RGBA of pixel (x, y) in a 1312-wide frame.
fn pixel(img: &[u8], (x, y): (u32, u32)) -> [u8; 4] {
    let i = ((y * LONG.width as u32 + x) * 4) as usize;
    [img[i], img[i + 1], img[i + 2], img[i + 3]]
}

/// The list closed, a press on the centre of a dot that lies on the range button is the dot's:
/// it selects B1 and its drag moves it (gain down), the list stays closed. Before the press the
/// pointer there hovers B1's dot, and the button is not in its pointed look (a button pixel
/// 33 px from the dot is its rest colour), while 21.7 px from the dot on the button it is.
#[test]
fn a_dot_over_the_closed_range_button_takes_the_press() {
    let ((x, y), _) = centre_and_button();
    let mut d = Driven::product_at(dot_on_the_button(), LONG);
    d.move_to(x, y);
    let hover = d.app.state().hover.expect("a hover");
    assert_eq!((hover.band, hover.part), (Some(B1), BandPart::Dot));
    let face = (1301, 79);
    let rest = pixel(&frame(&d.app, mouse::Cursor::Unavailable), face);
    let on_dot = pixel(
        &frame(&d.app, mouse::Cursor::Available(Point::new(x, y))),
        face,
    );
    let beside = Point::new(1290.0, 72.0);
    assert!((beside.x - 1268.27f32).hypot(beside.y - 79.0) > 10.76);
    let pointed = pixel(&frame(&d.app, mouse::Cursor::Available(beside)), face);
    assert_ne!(pointed, rest, "the button's pointed look off the dot");
    assert_eq!(on_dot, rest, "no pointed look with the pointer on the dot");

    d.press();
    assert!(!d.app.range_menu().is_open(), "the press opens no list");
    assert!(d.app.state().selection.contains(B1), "the press selects B1");
    d.move_to(x, y + 20.0);
    d.move_to(x, y + 40.0);
    d.release();
    assert!(!d.app.range_menu().is_open(), "still closed");
    let gain = d.bands()[0].gain_db;
    assert!(gain < 11.0, "the drag moved B1 down: {gain}");
    d.mock.assert_bracketed();
}

/// The `clicks` of every press the display was given since `from` (its `Interaction` messages).
fn press_clicks(d: &Driven, from: usize) -> Vec<u8> {
    let press = |m: &Message| match m {
        Message::Interaction {
            event: InputEvent::Press { clicks, .. },
            ..
        } => Some(*clicks),
        _ => None,
    };
    d.published[from..].iter().filter_map(press).collect()
}

/// The list closed, a double-click on the centre of the dot on the range button is the dot's,
/// both presses (on main the second press opened the list): the display gets a single press and
/// a double-click's second press (`clicks` 1, 2); the dot's double-click does what its single
/// click does — it selects B1 and changes no parameter (a double-click's second press on a dot
/// is a press on it: `graph::interaction::press`, `select::on_press`); the list stays closed.
#[test]
fn a_double_click_on_a_dot_over_the_closed_range_button_is_the_dots() {
    let ((x, y), _) = centre_and_button();
    let mut d = Driven::product_at(dot_on_the_button(), LONG);
    let before = d.bands();
    let from = d.published.len();
    d.click_at(x, y);
    d.press();
    assert!(
        !d.app.range_menu().is_open(),
        "the second press opens no list"
    );
    d.release();
    assert_eq!(
        press_clicks(&d, from),
        [1, 2],
        "a single press, then a double's second"
    );
    assert!(!d.app.range_menu().is_open(), "still closed");
    assert_eq!(d.app.state().selection.bands(), [B1], "B1 selected");
    assert_eq!(d.bands(), before, "no parameter changed");
    d.mock.assert_bracketed();
}

/// The list closed, a right press and release on the centre of the dot on the range button opens
/// the dot's band menu (B1's), not the range list.
#[test]
fn a_right_press_on_a_dot_over_the_closed_range_button_opens_its_menu() {
    let ((x, y), _) = centre_and_button();
    let mut d = Driven::product_at(dot_on_the_button(), LONG);
    d.move_to(x, y);
    d.send(mouse::Event::ButtonPressed(mouse::Button::Right));
    d.send(mouse::Event::ButtonReleased(mouse::Button::Right));
    let target = d.app.context_menu().current().map(|o| o.target);
    assert_eq!(target, Some(MenuTarget::Band(B1)), "B1's band menu");
    assert!(!d.app.range_menu().is_open(), "no range list");
}

/// The list closed, with B2 (a Bell at 1 kHz, +6 dB) selected, a Ctrl-click on the dot on the
/// range button adds B1; a drag started on that dot (2 px below the click, so a single press,
/// not a double-click's second: `widgets::pairing::DOUBLE_CLICK_MAX_PX`) then moves both, 40 px
/// down, by the group's gain law (`drag::group_gain`, VERIFIED: B1 +12 dB dragged, B2 keeps its
/// ratio ½ to it) and the list stays closed throughout.
#[test]
fn a_group_drag_from_a_dot_over_the_closed_range_button_moves_both() {
    let ((x, y), _) = centre_and_button();
    let l = product(LONG, DisplayRange::Db12);
    let (bx, by) = (l.x_of_freq(1000.0) as f32, l.y_of_db(6.0) as f32);
    let mut snapshot = dot_on_the_button();
    let b2 = bell(6.0);
    snapshot.bands[1] = with_bands(&[b2]).bands[0];
    let mut d = Driven::product_at(snapshot, LONG);
    d.click_at(bx, by);
    assert_eq!(d.app.state().selection.bands(), [B2], "B2 selected");
    d.modifiers(keyboard::Modifiers::COMMAND);
    d.click_at(x, y);
    d.modifiers(keyboard::Modifiers::empty());
    let selection = &d.app.state().selection;
    assert!(
        selection.contains(B1) && selection.contains(B2),
        "both selected"
    );
    assert!(
        !d.app.range_menu().is_open(),
        "the Ctrl-click opens no list"
    );
    let before = d.bands();
    let (y, from) = (y + 2.0, d.published.len());
    d.move_to(x, y);
    d.press();
    assert_eq!(press_clicks(&d, from), [1], "a single press");
    assert!(!d.app.range_menu().is_open(), "the press opens no list");
    d.move_to(x, y + 20.0);
    d.move_to(x, y + 40.0);
    d.release();
    assert!(!d.app.range_menu().is_open(), "still closed");
    let after = d.bands();
    let (g1, g2) = (after[0].gain_db, after[1].gain_db);
    assert_eq!((before[0].gain_db, before[1].gain_db), (12.0, 6.0));
    assert!(g1 < 11.0, "B1 moved down: {g1}");
    assert!(g2 < 5.5, "B2 moved down with it: {g2}");
    assert!(
        (g2 / g1 - 0.5).abs() < 1e-6,
        "B2 kept its ratio: {g1} / {g2}"
    );
    assert_eq!(after[0].freq_hz, before[0].freq_hz, "B1's frequency kept");
    assert_eq!(after[1].freq_hz, before[1].freq_hz, "B2's frequency kept");
    d.mock.assert_bracketed();
}

/// The list closed, a press on the button 13 px right of the dot's centre — outside its grab
/// reach (10.5) — is the button's: the list opens on the press; B1 is neither selected nor moved.
/// Then, the list open, a press on the dot's centre is the open button's (the button and the
/// list are above the dots; a press on the open button leaves it open): the list stays open and
/// B1 is neither selected nor moved by it or by a drag from it.
#[test]
fn the_button_beside_the_dot_opens_and_the_open_button_is_above_it() {
    let ((x, y), button) = centre_and_button();
    let mut d = Driven::product_at(dot_on_the_button(), LONG);
    let at = (x + 13.0, y);
    assert!(at.0 < button.x + button.width, "on the button");
    d.move_to(at.0, at.1);
    d.press();
    assert!(d.app.range_menu().is_open(), "open on the press");
    d.release();
    assert!(
        d.app.range_menu().is_open(),
        "released on the button it stays open"
    );
    assert!(d.app.state().selection.is_empty(), "B1 not selected");

    d.move_to(x, y);
    d.press();
    d.move_to(x, y + 3.0);
    d.move_to(x, y);
    d.release();
    assert!(
        d.app.range_menu().is_open(),
        "the open button took the press"
    );
    assert!(d.app.state().selection.is_empty(), "B1 not selected");
    assert_eq!(d.bands()[0].gain_db, 12.0, "B1 not moved");
    assert_eq!(d.bands()[0].freq_hz, 30_000.0, "B1 not moved");
    d.mock.assert_bracketed();
}

/// The list closed, the wheel over the dot's centre on the button steps the range (one notch up:
/// 12 → 6 dB) and leaves B1's Q: over the closed button the wheel is the button's whatever
/// lies under it — the order kept from before the members moved (the wheel's order between the
/// button's notch and a dot under it is unchanged; only the press goes to the dot).
#[test]
fn the_wheel_over_a_dot_on_the_closed_button_steps_the_range() {
    let ((x, y), _) = centre_and_button();
    let mut d = Driven::product_at(dot_on_the_button(), LONG);
    d.move_to(x, y);
    let q = d.bands()[0].q;
    d.notch(1.0);
    let range = d.app.state().snapshot.display_range;
    assert_eq!(range, DisplayRange::Db6, "up: 12 → 6 dB");
    assert_eq!(d.bands()[0].q, q, "B1's Q unchanged");
    assert!(!d.app.range_menu().is_open(), "no list");
}

/// With a band (a Bell at 1 kHz, 0 dB: no area, its dot at x 736), a background press-drag that
/// starts under the meter's groove (x 4, 14, 24 on row 428, off the flat curve) draws a lasso and
/// creates nothing, as one from x 30.
#[test]
fn a_lasso_starts_under_the_meter() {
    let l = product(LONG, EqSnapshot::default().display_range);
    near(l.y_of_db(0.0), 279.0, 1e-9, "0 dB on row 279");
    for x in [4.0, 14.0, 24.0, 30.0] {
        let mut d = Driven::product_at(with_bands(&[bell(0.0)]), LONG);
        d.move_to(x, 428.0);
        d.press();
        for i in 1..=4u8 {
            let t = f32::from(i) * 40.0;
            d.move_to(x + t, 428.0 + t / 2.0);
        }
        assert!(d.app.state().lasso.is_some(), "a lasso from ({x}, 428)");
        d.release();
        assert!(
            d.app.state().lasso.is_none(),
            "({x}, 428): gone at the release"
        );
        assert_eq!(d.bands().len(), 1, "({x}, 428): nothing created");
    }
}

/// A right press and release under the meter's groove (x 4, 14, 24 on row 428) opens the
/// background menu, as at x 30.
#[test]
fn a_right_press_under_the_meter_opens_the_background_menu() {
    for x in [4.0, 14.0, 24.0, 30.0] {
        let mut d = Driven::product_at(EqSnapshot::default(), LONG);
        d.move_to(x, 428.0);
        d.send(mouse::Event::ButtonPressed(mouse::Button::Right));
        d.send(mouse::Event::ButtonReleased(mouse::Button::Right));
        let target = d.app.context_menu().current().map(|o| o.target);
        assert_eq!(target, Some(MenuTarget::Background), "({x}, 428)");
    }
}
