//! The Dynamic switch stays under the pointer (issue #83): a press on it that would move the band
//! block (a band at the window's right clamp) holds the block 441 wide at its place until the
//! pointer leaves the switch's cell or the window, so a second press lands on the switch again.
//! Through the whole app with real iced events, at any window size and scale
//! ([`Window`]); the block's place read as every reader reads it (`panel::Model::of`,
//! `panel::widget::origin`, `panel::dynamics::block_width`).

use std::sync::Arc;
use std::time::Instant;

use iced::advanced::clipboard;
use iced::{Event, Point, Size, Vector, mouse};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;
use sauceeq_dsp::band::{BandId, BandParams};

use crate::app::{Message, SauceApp};
use crate::backend::{BandParam, BandSlot, Call, EqSnapshot, MockBackend, ParamId, ParamValue};
use crate::graph::draw::nodes;
use crate::graph::layout::Layout;
use crate::menus::context::{self, items::Command};
use crate::mode_cache_product_tests::Window;
use crate::panel::{self, PanelButton};
use crate::regions::Regions;

/// The default window and the smallest one.
const DEFAULT: Size = Size::new(1312.0, 668.0);
const SMALLEST: Size = Size::new(920.0, 384.0);
/// The switch's press cell is block 341 … 366 × 8 … 33: its left, middle and right column.
const SWITCH_XS: [f32; 3] = [343.5, 353.5, 365.5];
const SWITCH_Y: f32 = 20.5;
/// A point below the switch, still on the block's 441 part.
const BELOW_SWITCH: (f32, f32) = (353.5, 50.5);

/// The app on the product layout over one used Bell at `hz` +6 dB, dynamic when `on`, selected,
/// in a `size` × `scale` window with the pointer outside.
fn bell(hz: f64, on: bool, size: Size, scale: f32) -> (Window, MockBackend) {
    let mut snapshot = EqSnapshot::default();
    let params = BandParams {
        freq_hz: hz,
        gain_db: 6.0,
        ..BandParams::default()
    };
    snapshot.bands[0] = BandSlot {
        used: true,
        params,
        solo: false,
    };
    snapshot.dynamics[0].on = on;
    let mock = MockBackend::new(snapshot);
    let app = SauceApp::with_regions(Arc::new(mock.clone()), &Regions::PRODUCT);
    let mut w = Window::new(app, size, scale, None);
    w.set_scale(scale);
    w.app.state_mut().select_only(band());
    (w, mock)
}

fn band() -> BandId {
    BandId::new(0).expect("band id")
}

fn dynamic(w: &Window) -> bool {
    w.app.state().snapshot.dynamics[0].on
}

/// The block as drawn now in a `size` window: its left column and its width.
fn block(w: &Window, size: Size) -> (f32, f32) {
    let m = panel::Model::of(w.app.state()).expect("a block");
    let o = panel::widget::origin(&m, size, &Regions::PRODUCT).expect("fits");
    (o.x, panel::dynamics::block_width(&m, &Regions::PRODUCT))
}

/// The window point at block-local (`x`, `y`) of the block as drawn now.
fn at(w: &Window, size: Size, (x, y): (f32, f32)) -> Point {
    let m = panel::Model::of(w.app.state()).expect("a block");
    let o = panel::widget::origin(&m, size, &Regions::PRODUCT).expect("fits");
    o + Vector::new(x, y)
}

/// The panel button at block-local `p` of the block as drawn now.
fn cell(w: &Window, size: Size, p: (f32, f32)) -> Option<PanelButton> {
    let m = panel::Model::of(w.app.state()).expect("a block");
    let o = panel::widget::origin(&m, size, &Regions::PRODUCT).expect("fits");
    panel::widget::cell_at(&m, &Regions::PRODUCT, at(w, size, p), o)
}

/// The block's left by the place rule, `clamp(round(x − 220.5), 64, W − 46 − width)`, for a band
/// at `hz` in a `size` window: the rule restated from the design, not read from the panel.
fn rule_left(w: &Window, size: Size, hz: f64, width: f32) -> f32 {
    let state = w.app.state();
    let layout = Layout::new(size, &Regions::PRODUCT, state.drawn_range(), state.view);
    // x_n: the node's column as a pixel centre.
    let x = (layout.x_of_freq(hz) + crate::graph::layout::PIXEL_CENTRE) as f32;
    (x - 220.5).round().clamp(64.0, size.width - 46.0 - width)
}

/// A move to block-local `p` of the block as drawn now.
fn move_on(w: &mut Window, size: Size, p: (f32, f32)) {
    let p = at(w, size, p);
    move_to(w, p);
}

fn move_to(w: &mut Window, p: Point) {
    w.send(Event::Mouse(mouse::Event::CursorMoved { position: p }));
}

fn press(w: &mut Window) {
    w.send(Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Left,
    )));
}

fn release(w: &mut Window) {
    w.send(Event::Mouse(mouse::Event::ButtonReleased(
        mouse::Button::Left,
    )));
}

fn click(w: &mut Window, p: Point) {
    move_to(w, p);
    press(w);
    release(w);
}

/// `events` in one pass of a `size` interface with the pointer at `cursor` (the shell's batch:
/// every event sees the same tree), each published message then applied to the app.
fn batch(w: &mut Window, size: Size, events: &[Event], cursor: mouse::Cursor) -> Vec<Message> {
    let mut renderer = crate::smoke_tests::headless();
    let mut ui = UserInterface::build(w.app.view(), size, Cache::default(), &mut renderer);
    let mut messages = Vec::new();
    let _ = ui.update(
        events,
        cursor,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    drop(ui);
    for message in &messages {
        w.app.update(message.clone());
    }
    messages
}

fn tick(w: &mut Window, t0: Instant, ms: u64) {
    let now = t0 + std::time::Duration::from_millis(ms);
    w.app.update(Message::Tick(now));
}

fn undo_depth(w: &Window) -> usize {
    w.app.state().undo.past.len()
}

/// Every host call on band 1's `band_dyn`, and two gestures of it.
fn two_dyn_gestures(mock: &MockBackend) {
    let id = ParamId::Band(band(), BandParam::Dynamic);
    let calls = mock.calls();
    let on_dyn =
        |c: &Call| matches!(c, Call::Begin(p) | Call::Set(p, _) | Call::End(p) if *p == id);
    assert!(calls.iter().all(on_dyn), "only band_dyn: {calls:?}");
    let begins = calls.iter().filter(|c| **c == Call::Begin(id)).count();
    let ends = calls.iter().filter(|c| **c == Call::End(id)).count();
    assert_eq!((begins, ends), (2, 2), "{calls:?}");
    mock.assert_bracketed();
}

/// Press, release, press, release on the switch at each of its columns, no move between, for a
/// Bell at 1 kHz, 2 kHz and 8 kHz in a `size` × `scale` window whose static lefts are `lefts`
/// (`None`: the rule's own): on, then off, every value back, two undo states, two gestures on
/// `band_dyn` and nothing else; the block 441 at the same left before, between and after. Then
/// one more press and a move off the switch: the block 793 at `wide_left` at once.
fn second_press_table(size: Size, scale: f32, lefts: [Option<f32>; 3], wide_left: f32) {
    for (hz, left) in [1000.0, 2000.0, 8000.0].into_iter().zip(lefts) {
        for x in SWITCH_XS {
            let (mut w, mock) = bell(hz, false, size, scale);
            let left = left.unwrap_or_else(|| rule_left(&w, size, hz, 441.0));
            let case = format!("{hz} Hz at {x}, {size:?} × {scale}");
            let before = w.app.state().snapshot.clone();
            let gain_q = w.app.state().gain_q;
            assert_eq!(block(&w, size), (left, 441.0), "before, {case}");
            move_on(&mut w, size, (x, SWITCH_Y));
            press(&mut w);
            assert!(dynamic(&w), "on after the first press, {case}");
            release(&mut w);
            assert_eq!(block(&w, size), (left, 441.0), "between, {case}");
            press(&mut w);
            assert!(!dynamic(&w), "off after the second press, {case}");
            release(&mut w);
            assert_eq!(block(&w, size), (left, 441.0), "after, {case}");
            let state = w.app.state();
            assert!(state.snapshot.band(band()).used, "the band kept, {case}");
            assert_eq!(state.snapshot, before, "every value back, {case}");
            assert_eq!(state.gain_q, gain_q, "{case}");
            assert_eq!(undo_depth(&w), 2, "{case}");
            two_dyn_gestures(&mock);
            press(&mut w);
            move_on(&mut w, size, BELOW_SWITCH);
            assert_eq!(
                block(&w, size),
                (wide_left, 793.0),
                "left the switch, {case}"
            );
        }
    }
}

/// At 1312 × 668: 516 at 1 kHz, the rule's left at 2 kHz, 825 (W − 487) at 8 kHz; 793 at 473
/// once the pointer leaves.
#[test]
fn the_switch_stays_under_the_pointer_for_a_second_press() {
    let (w, _) = bell(1000.0, false, DEFAULT, 1.0);
    assert_eq!(rule_left(&w, DEFAULT, 1000.0, 441.0), 516.0);
    assert_eq!(rule_left(&w, DEFAULT, 8000.0, 441.0), 825.0);
    second_press_table(DEFAULT, 1.0, [Some(516.0), None, Some(825.0)], 473.0);
}

/// At 920 × 384: 433 at 8 kHz, and 793 at 81 once the pointer leaves.
#[test]
fn the_switch_stays_under_the_pointer_in_the_smallest_window() {
    second_press_table(SMALLEST, 1.0, [None, None, Some(433.0)], 81.0);
}

/// At 1312 × 668 and scale 1.5: test 1's logical lefts (placement is in logical px).
#[test]
fn the_switch_stays_under_the_pointer_at_150_percent() {
    second_press_table(DEFAULT, 1.5, [Some(516.0), None, Some(825.0)], 473.0);
}

/// Dynamic Bells at 1 kHz and 8 kHz (793 at 473): a press makes the block 441 at 473, a second
/// one 793 at 473 again, dynamic, every value kept.
#[test]
fn a_dynamic_band_switched_off_keeps_the_switch_too() {
    for hz in [1000.0, 8000.0] {
        for x in SWITCH_XS {
            let (mut w, mock) = bell(hz, true, DEFAULT, 1.0);
            let case = format!("{hz} Hz at {x}");
            let before = w.app.state().snapshot.clone();
            assert_eq!(block(&w, DEFAULT), (473.0, 793.0), "{case}");
            move_on(&mut w, DEFAULT, (x, SWITCH_Y));
            press(&mut w);
            release(&mut w);
            assert!(!dynamic(&w), "{case}");
            assert_eq!(block(&w, DEFAULT), (473.0, 441.0), "held, {case}");
            press(&mut w);
            release(&mut w);
            assert!(dynamic(&w), "{case}");
            assert_eq!(block(&w, DEFAULT), (473.0, 793.0), "{case}");
            assert_eq!(w.app.state().snapshot, before, "every value kept, {case}");
            assert_eq!(undo_depth(&w), 2, "{case}");
            two_dyn_gestures(&mock);
        }
    }
}

/// One press at 1 kHz: held, block (600, 20) is no cell. A move to block (353, 50) — off the
/// switch, still on the block — makes it 793 at 473 at once with Auto's cell live; a press on ⏻
/// at its new place 100 ms later does nothing, at 450 ms it bypasses. The same when the pointer
/// leaves the window instead.
#[test]
fn the_section_opens_once_the_pointer_leaves_the_switch() {
    for by_leaving in [false, true] {
        let (mut w, mock) = bell(1000.0, false, DEFAULT, 1.0);
        move_on(&mut w, DEFAULT, (353.5, SWITCH_Y));
        press(&mut w);
        release(&mut w);
        assert_eq!(block(&w, DEFAULT), (516.0, 441.0), "held");
        assert_eq!(
            cell(&w, DEFAULT, (600.5, 20.5)),
            None,
            "no section while held"
        );
        if by_leaving {
            let left = Event::Mouse(mouse::Event::CursorLeft);
            batch(&mut w, DEFAULT, &[left], mouse::Cursor::Unavailable);
        } else {
            move_on(&mut w, DEFAULT, BELOW_SWITCH);
        }
        let case = format!("by leaving the window: {by_leaving}");
        assert_eq!(block(&w, DEFAULT), (473.0, 793.0), "{case}");
        let auto = cell(&w, DEFAULT, (600.5, 20.5));
        assert_eq!(auto, Some(PanelButton::Auto), "{case}");
        let power = at(&w, DEFAULT, (72.5, 20.5));
        let t0 = Instant::now();
        tick(&mut w, t0, 0);
        tick(&mut w, t0, 100);
        let calls = mock.calls().len();
        click(&mut w, power);
        let enabled = |w: &Window| w.app.state().snapshot.band(band()).params.enabled;
        assert!(enabled(&w), "kept on at 100 ms, {case}");
        assert_eq!(mock.calls().len(), calls, "no call at 100 ms, {case}");
        assert_eq!(undo_depth(&w), 1, "{case}");
        tick(&mut w, t0, 450);
        click(&mut w, power);
        assert!(!enabled(&w), "bypassed at 450 ms, {case}");
        mock.assert_bracketed();
    }
}

/// A Bell at 100 Hz, clear of the right clamp: the press makes the block 793 at the same left
/// at once, the section's cells live; a second press with no move and no tick turns it off,
/// 441 at the same left.
#[test]
fn a_band_clear_of_the_right_clamp_opens_at_once() {
    let (mut w, mock) = bell(100.0, false, DEFAULT, 1.0);
    let (left, width) = block(&w, DEFAULT);
    assert_eq!(width, 441.0);
    assert_eq!(
        left,
        rule_left(&w, DEFAULT, 100.0, 793.0),
        "clear of the clamp"
    );
    move_on(&mut w, DEFAULT, (353.5, SWITCH_Y));
    press(&mut w);
    release(&mut w);
    assert!(dynamic(&w));
    assert_eq!(block(&w, DEFAULT), (left, 793.0), "open at once");
    let auto = cell(&w, DEFAULT, (600.5, 20.5));
    assert_eq!(auto, Some(PanelButton::Auto));
    press(&mut w);
    release(&mut w);
    assert!(!dynamic(&w), "the second press");
    assert_eq!(block(&w, DEFAULT), (left, 441.0));
    assert_eq!(undo_depth(&w), 2);
    two_dyn_gestures(&mock);
}

/// The pointer rests on the switch at 1 kHz. The host making the band dynamic, or the band
/// menu's `Dynamic` row: 793 at 473 at once, no hold. After a press on the switch, Undo ends
/// the hold: 441 at 516.
#[test]
fn other_ways_take_the_rules_place_at_once() {
    let on_switch = |w: &mut Window| move_on(w, DEFAULT, (353.5, SWITCH_Y));
    // The host.
    let (mut w, mock) = bell(1000.0, false, DEFAULT, 1.0);
    on_switch(&mut w);
    let id = ParamId::Band(band(), BandParam::Dynamic);
    assert!(mock.host_set(id, ParamValue::Bool(true)));
    w.app.update(Message::HostChanged);
    assert!(dynamic(&w));
    assert_eq!(block(&w, DEFAULT), (473.0, 793.0), "the host");
    assert_eq!(w.app.state().block_hold, None);
    // The band menu's row, opened on the band's dot.
    let (mut w, _) = bell(1000.0, false, DEFAULT, 1.0);
    let state = w.app.state();
    let layout = Layout::new(DEFAULT, &Regions::PRODUCT, state.drawn_range(), state.view);
    let c = nodes::centre(&state.snapshot.band(band()).params, &layout);
    move_to(&mut w, Point::new(c.x.floor() + 0.5, c.y.floor() + 0.5));
    w.send(Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Right,
    )));
    w.send(Event::Mouse(mouse::Event::ButtonReleased(
        mouse::Button::Right,
    )));
    let serial = w
        .app
        .context_menu()
        .current()
        .expect("the band menu")
        .serial;
    w.app.update(Message::ContextMenu(context::Event::Choose(
        serial,
        Command::Dynamic,
    )));
    assert!(dynamic(&w));
    assert_eq!(block(&w, DEFAULT), (473.0, 793.0), "the band menu");
    on_switch(&mut w);
    assert_eq!(block(&w, DEFAULT), (473.0, 793.0), "no hold on the switch");
    // Undo after a press on the switch.
    let (mut w, _) = bell(1000.0, false, DEFAULT, 1.0);
    on_switch(&mut w);
    press(&mut w);
    release(&mut w);
    assert!(w.app.state().block_hold.is_some(), "held at the press");
    w.app.update(Message::Undo);
    assert!(!dynamic(&w));
    assert_eq!(w.app.state().block_hold, None, "Undo ends the hold");
    assert_eq!(block(&w, DEFAULT), (516.0, 441.0), "Undo");
}

/// While held, one pass with a move onto ⏻ (block 72, 20) and a press: the hold ends and the
/// press does nothing — the band not bypassed, no undo state.
#[test]
fn a_move_off_the_switch_and_a_press_in_one_pass_do_nothing() {
    let (mut w, mock) = bell(1000.0, false, DEFAULT, 1.0);
    move_on(&mut w, DEFAULT, (353.5, SWITCH_Y));
    press(&mut w);
    release(&mut w);
    assert_eq!(block(&w, DEFAULT), (516.0, 441.0), "held");
    let power = at(&w, DEFAULT, (72.5, 20.5));
    let events = [
        Event::Mouse(mouse::Event::CursorMoved { position: power }),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
    ];
    let messages = batch(&mut w, DEFAULT, &events, mouse::Cursor::Available(power));
    assert!(messages.contains(&Message::PanelSwitchLeft), "{messages:?}");
    let slot = w.app.state().snapshot.band(band());
    assert!(slot.params.enabled, "not bypassed");
    assert_eq!(undo_depth(&w), 1, "no undo state");
    assert_eq!(block(&w, DEFAULT), (473.0, 793.0), "the hold ended");
    mock.assert_bracketed();
}
