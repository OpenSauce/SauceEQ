//! The slope menu's wheel and drag (#21): the wheel over the open menu nudges the band's slope
//! by 0.05 of the host index per notch, the current row drags any slope (4 px dead zone, one row
//! pitch per list step, read from the press), the current row shows the value, Escape puts it
//! back, the menu stays open. Expected slopes are the host index map's
//! (`sauceeq_dsp::band::SLOPE_INDEX_DB`: 0, 6, 12, 18, 24, 30, 36, 48, 72, 96, Brickwall at 10),
//! written out.

use std::sync::Arc;

use sauceeq_dsp::band::Shape::{self, *};
use sauceeq_dsp::band::{BandId, BandParams, Slope};
use sauceeq_dsp::units::format::format_slope;

use super::slope::{self, DRAG_DEAD_ZONE_PX, RowDrag};
use super::{Event, Item, MenuKind, Menus, Model};
use crate::app::{Message, SauceApp};
use crate::backend::{BandParam, BandSlot, Call, EqSnapshot, MockBackend, ParamId, ParamValue};
use crate::graph::interaction::Action;
use crate::panel::PanelButton;
use crate::regions::Regions;

const DB: fn(f32) -> Slope = Slope::DbPerOct;
const BW: Slope = Slope::Brickwall;
/// The reference-size window the app tests run in.
const WINDOW: iced::Size = iced::Size::new(1187.0, 712.0);

/// `got` is `want`: Brickwall exactly, dB/oct within 1e-4 (the map's f32 arithmetic).
#[track_caller]
fn same(got: Slope, want: Slope, what: &str) {
    match (got, want) {
        (Slope::DbPerOct(g), Slope::DbPerOct(w)) => {
            assert!((g - w).abs() < 1e-4, "{what}: {got:?}, want {want:?}");
        }
        _ => assert_eq!(got, want, "{what}"),
    }
}

// One notch is 0.05 of the index: 1/20 of the step it sits in (12 → 18: 0.3; 36 → 48: 0.6;
// 72 → 96: 1.2; 6 → 12: 0.3; 0 → 6: 0.3), up steeper; the shape clamps (a Bell stops at 12 and
// 96); one notch up from 96 is a cut's Brickwall and one down from Brickwall is 96; less than a
// notch does nothing.
#[test]
fn row_wheel_notch_size_at_several_slopes() {
    let cases: [(Shape, Slope, f32, Slope); 18] = [
        (Bell, DB(12.0), 1.0, DB(12.3)),
        (Bell, DB(12.0), 2.0, DB(12.6)),
        (Bell, DB(36.0), 1.0, DB(36.6)),
        (LowCut, DB(72.0), 1.0, DB(73.2)),
        (LowShelf, DB(6.0), 1.0, DB(6.3)),
        (LowCut, DB(0.0), 1.0, DB(0.3)),
        (LowCut, DB(24.0), -1.0, DB(23.7)),
        (LowCut, DB(12.3), -1.0, DB(12.0)),
        (Bell, DB(12.0), -1.0, DB(12.0)),
        (LowCut, DB(0.0), -1.0, DB(0.0)),
        (LowCut, DB(95.5), 1.0, DB(96.0)),
        (LowCut, DB(96.0), 1.0, BW),
        (HighCut, DB(96.0), 1.0, BW),
        (Bell, DB(96.0), 1.0, DB(96.0)),
        (LowCut, BW, 1.0, BW),
        (LowCut, BW, -1.0, DB(96.0)),
        (LowCut, DB(96.0), -1.0, DB(94.8)),
        (Bell, DB(12.0), 0.5, DB(12.0)),
    ];
    for (shape, from, notches, want) in cases {
        let got = slope::nudged(shape, from, notches);
        same(got, want, &format!("{shape:?} {from:?} {notches:+}"));
    }
    // The Shift + wheel's step on its grain: 20 notches are one list step, exactly.
    assert_eq!(
        slope::nudged(LowCut, DB(36.0), 20.0),
        DB(48.0),
        "36 + 20 notches"
    );
    assert_eq!(
        slope::nudged(Bell, DB(12.0), 20.0),
        DB(18.0),
        "12 + 20 notches"
    );
    let one_by_one = (0..20).fold(DB(36.0), |s, _| slope::nudged(LowCut, s, 1.0));
    assert_eq!(one_by_one, DB(48.0), "20 wheel events of a notch");
}

// The law: one row pitch is one list step (1.0 index), up steeper, from the slope at the press;
// clamped by the index's ends and the shape (a Bell's Brickwall is 96, its floor 12).
#[test]
fn row_drag_law_one_row_one_step_and_clamps() {
    let cases: [(Shape, Slope, f32, Slope); 11] = [
        (Bell, DB(12.0), 1.0, DB(18.0)),
        (Bell, DB(12.0), 0.5, DB(15.0)),
        (Bell, DB(12.0), -1.0, DB(12.0)),
        (Bell, DB(12.0), 8.0, DB(96.0)),
        (LowCut, DB(12.0), -0.25, DB(10.5)),
        (LowCut, DB(12.0), -3.0, DB(0.0)),
        (LowCut, DB(12.0), 5.0, DB(48.0)),
        (LowCut, DB(12.0), 8.0, BW),
        (LowCut, DB(12.0), 20.0, BW),
        (LowCut, BW, -0.5, BW),
        (LowCut, BW, -1.0, DB(96.0)),
    ];
    for (shape, from, rows, want) in cases {
        let got = slope::dragged(shape, from, rows);
        same(got, want, &format!("{shape:?} {from:?} {rows:+} rows"));
    }
}

// Dead inside 4 px of the press, either way; live from 4 px on, for good, at no travel (counted
// from the edge it crossed, so going live moves nothing); each position read from that edge, so
// the path there does not matter.
#[test]
fn row_drag_dead_zone_and_position_from_the_press() {
    const _: () = assert!(DRAG_DEAD_ZONE_PX == 4.0);
    let pitch = 21.0;
    let mut d = RowDrag::new(7, 300.0);
    assert_eq!(d.moved(296.1, pitch), None, "3.9 px up");
    assert_eq!(d.moved(303.9, pitch), None, "3.9 px down");
    assert!(!d.live());
    assert_eq!(
        d.moved(296.0, pitch),
        Some(0.0),
        "4 px up: live, no travel yet"
    );
    assert!(d.live());
    assert_eq!(d.moved(275.0, pitch), Some(1.0), "a row past the edge");
    assert_eq!(
        d.moved(298.0, pitch),
        Some(-2.0 / 21.0),
        "back inside: still live"
    );
    assert_eq!(
        d.moved(317.0, pitch),
        Some(-1.0),
        "a row below the upper edge"
    );
    // Live downward: the lower edge.
    let mut down = RowDrag::new(7, 300.0);
    assert_eq!(down.moved(304.0, pitch), Some(0.0), "4 px down");
    assert_eq!(down.moved(325.0, pitch), Some(-1.0), "a row past it");
    let mut direct = RowDrag::new(7, 300.0);
    let mut stepped = RowDrag::new(7, 300.0);
    for y in [290.0, 280.0, 270.0] {
        let _ = stepped.moved(y, pitch);
    }
    assert_eq!(stepped.moved(254.0, pitch), direct.moved(254.0, pitch));
    assert_eq!(direct.moved(254.0, pitch), Some(2.0));
}

// The current row is the row nearest the slope on the index: a list value's own row, and for a
// slope in between the nearer row (a tie the steeper), whose text then shows the slope.
#[test]
fn row_current_row_follows_a_slope_in_between() {
    let current = |shape: Shape, s: Slope| {
        let rows = slope::rows(shape, s).expect("a slope menu");
        let marked: Vec<Item> = rows.iter().filter(|r| r.current).map(|r| r.item).collect();
        marked
    };
    assert_eq!(current(Bell, DB(12.0)), [Item::Slope(DB(12.0))]);
    assert_eq!(current(Bell, DB(12.3)), [Item::Slope(DB(12.0))]);
    assert_eq!(current(Bell, DB(14.3)), [Item::Slope(DB(12.0))]);
    assert_eq!(current(Bell, DB(15.0)), [Item::Slope(DB(18.0))], "a tie");
    assert_eq!(current(Bell, DB(16.0)), [Item::Slope(DB(18.0))]);
    assert_eq!(current(LowCut, DB(80.0)), [Item::Slope(DB(72.0))]);
    assert_eq!(current(LowCut, DB(84.0)), [Item::Slope(DB(96.0))], "a tie");
    assert_eq!(current(LowCut, DB(90.0)), [Item::Slope(DB(96.0))]);
    assert_eq!(current(LowCut, BW), [Item::Slope(BW)]);
    assert_eq!(current(Bell, DB(f32::NAN)), []);
    assert_eq!(format_slope(DB(12.3)), "12.3 dB/oct");
}

/// One used band of `params`, selected, in a fresh app on the product layout with its mock.
fn app_with(params: BandParams) -> (SauceApp, MockBackend, BandId) {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[0] = BandSlot {
        used: true,
        params,
        solo: false,
    };
    let mock = MockBackend::new(snapshot);
    let mut app = SauceApp::with_regions(Arc::new(mock.clone()), &Regions::PRODUCT);
    app.update(Message::Resized(WINDOW));
    let band = app.state().used_bands()[0];
    app.state_mut().select_only(band);
    (app, mock, band)
}

/// Opens the panel's slope menu.
fn open_slope_menu(app: &mut SauceApp) {
    let (button, size) = (PanelButton::Slope, WINDOW);
    app.update(Message::PanelButton { button, size });
    assert_eq!(
        app.menus().kind(),
        Some(MenuKind::Slope),
        "the slope menu opened"
    );
}

fn slope_of(app: &SauceApp, band: BandId) -> Slope {
    app.state().snapshot.band(band).params.slope
}

/// The mock's slope calls for `band` since `from` (begin, set's value, end).
fn slope_calls(mock: &MockBackend, band: BandId, from: usize) -> Vec<Call> {
    let id = ParamId::Band(band, BandParam::Slope);
    (mock.calls().into_iter().skip(from))
        .filter(|c| matches!(c, Call::Begin(p) | Call::Set(p, _) | Call::End(p) if *p == id))
        .collect()
}

// Each wheel event over the open menu is one host gesture (begin, set, end) and one undo state
// (the panel's slope-text wheel, `Message::PanelSlopeWheel`, is also one gesture per event, but its
// notches group into one undo step under the 525 ms rule);
// the menu stays open and its model carries the live slope for the current row's text.
#[test]
fn row_wheel_over_the_menu_one_gesture_per_notch_menu_stays_open() {
    let (mut app, mock, band) = app_with(BandParams::default_for(Bell));
    same(slope_of(&app, band), DB(12.0), "a Bell starts at 12");
    open_slope_menu(&mut app);
    let (calls, states) = (mock.calls().len(), app.state().undo.past.len());
    app.update(Message::Menu(Event::Wheel(1.0)));
    same(slope_of(&app, band), DB(12.3), "one notch");
    assert_eq!(app.menus().kind(), Some(MenuKind::Slope), "still open");
    let id = ParamId::Band(band, BandParam::Slope);
    let got = slope_calls(&mock, band, calls);
    assert_eq!(got.len(), 3, "{got:?}");
    assert_eq!(got[0], Call::Begin(id));
    assert!(
        matches!(got[1], Call::Set(_, ParamValue::Slope(s)) if (s.db_per_oct().unwrap() - 12.3).abs() < 1e-4)
    );
    assert_eq!(got[2], Call::End(id));
    let m = Model::of(app.state(), &Regions::PRODUCT, app.menus()).expect("open");
    same(m.slope, DB(12.3), "the model's live slope");
    let current = m
        .rows
        .iter()
        .position(|r| r.current)
        .expect("a current row");
    assert_eq!(m.rows[current].item, Item::Slope(DB(12.0)));
    app.update(Message::Menu(Event::Wheel(1.0)));
    same(slope_of(&app, band), DB(12.6), "two notches");
    assert_eq!(
        app.state().undo.past.len(),
        states + 2,
        "one state per wheel event"
    );
    app.update(Message::Undo);
    same(slope_of(&app, band), DB(12.3), "undo: one notch back");
    // At the clamp nothing is sent and nothing recorded.
    let (mut app, mock, band) = app_with(BandParams::default_for(Bell));
    open_slope_menu(&mut app);
    let (calls, states) = (mock.calls().len(), app.state().undo.past.len());
    app.update(Message::Menu(Event::Wheel(-1.0)));
    assert!(
        slope_calls(&mock, band, calls).is_empty(),
        "at 12: nothing sent"
    );
    assert_eq!(app.state().undo.past.len(), states);
}

// The drag is one host gesture (one begin, its sets, one end) and one undo state; its release
// keeps the value and the menu; Escape (`DragCancel`) puts back the slope from before the press
// and leaves no undo state.
#[test]
fn row_drag_one_gesture_one_undo_and_escape_restores() {
    let (mut app, mock, band) = app_with(BandParams::default_for(Bell));
    open_slope_menu(&mut app);
    let (calls, states) = (mock.calls().len(), app.state().undo.past.len());
    for rows in [0.2, 0.5, 1.0, 1.5] {
        app.update(Message::Menu(Event::Drag(rows)));
    }
    same(slope_of(&app, band), DB(21.0), "1.5 rows up from 12");
    app.update(Message::Menu(Event::DragEnd));
    assert_eq!(app.menus().kind(), Some(MenuKind::Slope), "still open");
    same(slope_of(&app, band), DB(21.0), "kept");
    let got = slope_calls(&mock, band, calls);
    let begins = got.iter().filter(|c| matches!(c, Call::Begin(_))).count();
    let ends = got.iter().filter(|c| matches!(c, Call::End(_))).count();
    let sets = got.iter().filter(|c| matches!(c, Call::Set(..))).count();
    assert_eq!((begins, sets, ends), (1, 4, 1), "{got:?}");
    assert_eq!(
        got.first(),
        Some(&Call::Begin(ParamId::Band(band, BandParam::Slope)))
    );
    assert_eq!(
        got.last(),
        Some(&Call::End(ParamId::Band(band, BandParam::Slope)))
    );
    assert_eq!(app.state().undo.past.len(), states + 1, "one state");
    app.update(Message::Undo);
    same(slope_of(&app, band), DB(12.0), "one undo: back at 12");
    // Escape.
    let (mut app, _mock, band) = app_with(BandParams::default_for(LowCut));
    open_slope_menu(&mut app);
    let states = app.state().undo.past.len();
    app.update(Message::Menu(Event::Drag(2.0)));
    same(slope_of(&app, band), DB(24.0), "two rows up from 12");
    app.update(Message::Menu(Event::DragCancel));
    same(slope_of(&app, band), DB(12.0), "restored");
    assert_eq!(app.state().undo.past.len(), states, "no undo state");
    assert_eq!(app.menus().kind(), Some(MenuKind::Slope), "still open");
}

// The pure actions: the wheel is nothing during a drag; a drag's first move begins the held
// slopes; with two bands selected both move, each from its own slope at the press; a row's
// click still chooses its fixed slope and closes the menu.
#[test]
fn row_menu_actions_wheel_drag_and_other_rows() {
    let mut eq = crate::model::EqState::default();
    let a = eq.create_band(BandParams::default_for(Bell)).expect("a");
    let b = eq
        .create_band(BandParams {
            slope: DB(24.0),
            ..BandParams::default_for(LowCut)
        })
        .expect("b");
    eq.selection.set_only(a);
    assert!(eq.selection.toggle(b));
    let mut menus = Menus::default();
    menus.toggle(&eq, MenuKind::Slope);
    assert_eq!(menus.kind(), Some(MenuKind::Slope));
    // The menu's band first (the shown one), then the other selected band.
    let first = menus.open().expect("open").band;
    let order = if first == a { [a, b] } else { [b, a] };
    let ids: Vec<ParamId> = order
        .iter()
        .map(|&x| ParamId::Band(x, BandParam::Slope))
        .collect();
    let set = |band: BandId, s: f32| {
        let p = eq.snapshot.band(band).params;
        Action::SetBand(band, BandParams { slope: DB(s), ..p })
    };
    // Bell 12 → 18, Low Cut 24 → 30 a row up; 12.3 and 24.3 a notch up.
    let step = |band: BandId, dragged: bool| match (band == a, dragged) {
        (true, true) => set(a, 18.0),
        (false, true) => set(b, 30.0),
        (true, false) => set(a, 12.3),
        (false, false) => set(b, 24.3),
    };
    let actions = menus.on_event(&eq, Event::Drag(1.0));
    let mut want = vec![Action::BeginGesture(ids.clone())];
    want.extend(order.iter().map(|&x| step(x, true)));
    assert_eq!(actions, want, "both, each a step up");
    // A later move names the held slopes (no second begin) and sets each from its press slope:
    // Bell 12 → 24, Low Cut 24 → 36 two rows up.
    let again = menus.on_event(&eq, Event::Drag(2.0));
    let mut want = vec![Action::ContinueGesture(ids.clone())];
    want.extend(
        order
            .iter()
            .map(|&x| set(x, if x == a { 24.0 } else { 36.0 })),
    );
    assert_eq!(again, want, "a later move");
    assert!(
        menus.on_event(&eq, Event::Wheel(1.0)).is_empty(),
        "no wheel mid-drag"
    );
    let end = menus.on_event(&eq, Event::DragEnd);
    let want = vec![
        Action::ContinueGesture(ids.clone()),
        Action::EndGesture(ids.clone()),
    ];
    assert_eq!(end, want, "the release: no set, one end");
    assert!(menus.on_event(&eq, Event::DragEnd).is_empty(), "ended once");
    let wheel = menus.on_event(&eq, Event::Wheel(1.0));
    let mut want = vec![Action::BeginGesture(ids.clone())];
    want.extend(order.iter().map(|&x| step(x, false)));
    want.push(Action::EndGesture(ids.clone()));
    assert_eq!(wheel.len(), want.len(), "{wheel:?}");
    for (got, want) in wheel.iter().zip(&want) {
        match (got, want) {
            (Action::SetBand(gb, gp), Action::SetBand(wb, wp)) => {
                assert_eq!(gb, wb);
                same(gp.slope, wp.slope, "the wheel, both bands");
            }
            _ => assert_eq!(got, want),
        }
    }
    assert_eq!(
        menus.kind(),
        Some(MenuKind::Slope),
        "open after wheel and drag"
    );
    let chose = menus.on_event(&eq, Event::Choose(Item::Slope(DB(48.0))));
    assert_eq!(chose.len(), 4, "{chose:?}");
    assert_eq!(menus.kind(), None, "another row closes it");
    assert!(
        menus.on_event(&eq, Event::Wheel(1.0)).is_empty(),
        "closed: no wheel"
    );
    assert!(
        menus.on_event(&eq, Event::Drag(1.0)).is_empty(),
        "closed: no drag"
    );
}

/// Through iced: the layer turns a wheel over the open menu, a press-and-drag on its current row,
/// Escape during a drag and a click on another row into the menu's events.
mod through_iced {
    use std::time::{Duration, Instant};

    use iced::advanced::clipboard;
    use iced::advanced::renderer::{Headless, Style};
    use iced::keyboard::{self, key};
    use iced::mouse::{self, Button, ScrollDelta};
    use iced::theme::Base;
    use iced::{Event as IcedEvent, Pixels, Point, Rectangle, Renderer, Size, Theme, window};
    use iced_test::runtime::UserInterface;
    use iced_test::runtime::user_interface::Cache;

    use super::*;
    use crate::theme::{self, Mode};

    /// The product app driven one event at a time as the shell drives it.
    struct Shell {
        app: SauceApp,
        renderer: Renderer,
        cache: Cache,
        cursor: mouse::Cursor,
    }

    impl Shell {
        /// A Low Cut at 12 dB/oct, selected, its panel's slope menu opened with a click on the
        /// slope text.
        fn open() -> (Self, MockBackend, BandId) {
            let (app, mock, band) = app_with(BandParams::default_for(LowCut));
            let renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
                theme::FONT,
                Pixels(16.0),
                Some("tiny-skia"),
            ))
            .expect("headless renderer");
            let mut sh = Shell {
                app,
                renderer,
                cache: Cache::default(),
                cursor: mouse::Cursor::Unavailable,
            };
            let m = crate::panel::Model::of(sh.app.state()).expect("a panel");
            let o = crate::panel::widget::origin(&m, WINDOW, &Regions::PRODUCT).expect("fits");
            let (_, cell) = (Regions::PRODUCT.panel_cells.iter().copied())
                .find(|(b, _)| *b == PanelButton::Slope)
                .expect("the cell");
            sh.to(cell.rect(o.x, o.y).center());
            sh.press();
            sh.release();
            assert_eq!(sh.app.menus().kind(), Some(MenuKind::Slope), "opened");
            (sh, mock, band)
        }

        fn event(&mut self, event: IcedEvent) {
            if let IcedEvent::Mouse(mouse::Event::CursorMoved { position }) = event {
                self.cursor = mouse::Cursor::Available(position);
            }
            let (cache, cursor) = (std::mem::take(&mut self.cache), self.cursor);
            let mut messages = Vec::new();
            theme::in_mode(Mode::Dark, || {
                let r = &mut self.renderer;
                let mut ui = UserInterface::build(self.app.view(), WINDOW, cache, r);
                let _ = ui.update(&[event], cursor, r, &mut clipboard::Null, &mut messages);
                self.cache = ui.into_cache();
            });
            for m in messages {
                self.app.update(m);
            }
        }

        fn to(&mut self, p: Point) {
            self.event(IcedEvent::Mouse(mouse::Event::CursorMoved { position: p }));
        }

        fn press(&mut self) {
            self.event(IcedEvent::Mouse(mouse::Event::ButtonPressed(Button::Left)));
        }

        fn release(&mut self) {
            self.event(IcedEvent::Mouse(mouse::Event::ButtonReleased(Button::Left)));
        }

        fn wheel(&mut self, y: f32) {
            let delta = ScrollDelta::Lines { x: 0.0, y };
            self.event(IcedEvent::Mouse(mouse::Event::WheelScrolled { delta }));
        }

        fn escape(&mut self) {
            let escape = key::Named::Escape;
            self.event(IcedEvent::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(escape),
                modified_key: keyboard::Key::Named(escape),
                physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
                location: keyboard::Location::Standard,
                modifiers: keyboard::Modifiers::empty(),
                text: None,
                repeat: false,
            }));
        }

        /// The frame at `t`, drawn: RGBA rows.
        fn frame(&mut self, t: Instant) -> Vec<u8> {
            let (cache, cursor) = (std::mem::take(&mut self.cache), self.cursor);
            theme::in_mode(Mode::Dark, || {
                let r = &mut self.renderer;
                let mut ui = UserInterface::build(self.app.view(), WINDOW, cache, r);
                let redraw = [IcedEvent::Window(window::Event::RedrawRequested(t))];
                let mut messages: Vec<Message> = Vec::new();
                let _ = ui.update(&redraw, cursor, r, &mut clipboard::Null, &mut messages);
                let (theme, base) = (Theme::Dark, Theme::Dark.base());
                let style = Style {
                    text_color: base.text_color,
                };
                ui.draw(r, &theme, &style, cursor);
                let size = Size::new(WINDOW.width as u32, WINDOW.height as u32);
                let rgba = r.screenshot(size, 1.0, base.background_color);
                self.cache = ui.into_cache();
                rgba
            })
        }

        /// The open menu's row `i` (`None`: the current row) in the window, and the row pitch.
        fn row(&self, i: Option<usize>) -> (Rectangle, f32) {
            let state = self.app.state();
            let m = Model::of(state, &Regions::PRODUCT, self.app.menus()).expect("a menu");
            let pl = m.place(WINDOW).expect("placed");
            let current = m.rows.iter().position(|r| r.current);
            let i = i.or(current).expect("a current row");
            (
                pl.frame.row(i).rect(pl.origin.x, pl.origin.y),
                pl.frame.pitch,
            )
        }
    }

    /// Pixels inside `r` that differ between frames `a` and `b`.
    fn changed_in(a: &[u8], b: &[u8], r: Rectangle) -> usize {
        let w = WINDOW.width as usize;
        let (x0, y0) = (r.x.round() as usize, r.y.round() as usize);
        let (x1, y1) = ((r.x + r.width) as usize, (r.y + r.height) as usize);
        (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| 4 * (y * w + x)))
            .filter(|&i| a[i..i + 3] != b[i..i + 3])
            .count()
    }

    // The wheel over the open menu: a notch up, the menu open, the current row's text redrawn
    // (12 → 12.3 on the same row); a click on another row then chooses its fixed slope and
    // closes the menu, as before.
    #[test]
    fn row_wheel_live_text_and_other_rows_through_iced() {
        let (mut sh, _mock, band) = Shell::open();
        let t0 = Instant::now();
        let (row, _) = sh.row(None);
        sh.to(row.center());
        let _ = sh.frame(t0);
        let before = sh.frame(t0 + Duration::from_millis(300));
        sh.wheel(1.0);
        same(slope_of(&sh.app, band), DB(12.3), "a notch over the menu");
        assert_eq!(
            sh.app.menus().kind(),
            Some(MenuKind::Slope),
            "open after the wheel"
        );
        let after = sh.frame(t0 + Duration::from_millis(600));
        assert_eq!(sh.row(None).0, row, "the 12 row stays current");
        assert!(
            changed_in(&before, &after, row) > 20,
            "the current row's text follows"
        );
        let (top, _) = sh.row(Some(1));
        sh.to(top.center());
        sh.press();
        sh.release();
        assert_eq!(sh.app.menus().kind(), None, "another row closes it");
        same(
            slope_of(&sh.app, band),
            DB(96.0),
            "row 1 of a cut's list: 96",
        );
    }

    // The drag on the current row: dead inside 4 px, a pitch up is a step, the release keeps the
    // value and the menu, one host gesture; Escape during a drag puts the slope back, keeps the
    // menu, and the held press's release chooses nothing.
    #[test]
    fn row_drag_and_escape_through_iced() {
        let (mut sh, mock, band) = Shell::open();
        let (row, pitch) = sh.row(None);
        let calls = mock.calls().len();
        let press = row.center();
        sh.to(press);
        sh.press();
        sh.to(Point::new(press.x, press.y - 3.0));
        same(slope_of(&sh.app, band), DB(12.0), "3 px: the dead zone");
        sh.to(Point::new(press.x, press.y - 4.0));
        same(slope_of(&sh.app, band), DB(12.0), "live at 4 px, no jump");
        sh.to(Point::new(press.x + 30.0, press.y - 4.0 - pitch / 2.0));
        same(
            slope_of(&sh.app, band),
            DB(15.0),
            "half a pitch past the edge",
        );
        sh.to(Point::new(press.x + 30.0, press.y - 4.0 - pitch));
        same(slope_of(&sh.app, band), DB(18.0), "a pitch past it: a step");
        sh.release();
        same(slope_of(&sh.app, band), DB(18.0), "kept");
        assert_eq!(
            sh.app.menus().kind(),
            Some(MenuKind::Slope),
            "open after the drag"
        );
        let got = slope_calls(&mock, band, calls);
        let begins = got.iter().filter(|c| matches!(c, Call::Begin(_))).count();
        let ends = got.iter().filter(|c| matches!(c, Call::End(_))).count();
        assert_eq!((begins, ends), (1, 1), "one gesture: {got:?}");
        // Escape.
        let (row, _) = sh.row(None);
        let press = row.center();
        sh.to(press);
        sh.press();
        sh.to(Point::new(press.x, press.y + 4.0 + 2.0 * pitch));
        same(
            slope_of(&sh.app, band),
            DB(6.0),
            "two pitches past the lower edge",
        );
        sh.escape();
        same(slope_of(&sh.app, band), DB(18.0), "Escape restores");
        assert_eq!(
            sh.app.menus().kind(),
            Some(MenuKind::Slope),
            "Escape kept it open"
        );
        sh.to(press);
        sh.release();
        assert_eq!(
            sh.app.menus().kind(),
            Some(MenuKind::Slope),
            "its release chose nothing"
        );
        same(slope_of(&sh.app, band), DB(18.0), "unchanged");
    }

    /// The slope calls' (begins, ends) since `from`.
    fn begins_ends(mock: &MockBackend, band: BandId, from: usize) -> (usize, usize) {
        let got = slope_calls(mock, band, from);
        let begins = got.iter().filter(|c| matches!(c, Call::Begin(_))).count();
        let ends = got.iter().filter(|c| matches!(c, Call::End(_))).count();
        (begins, ends)
    }

    /// A live drag a pitch up from 12 (the release not sent yet).
    fn live_drag_to_18(sh: &mut Shell, band: BandId) {
        let (row, pitch) = sh.row(None);
        let press = row.center();
        sh.to(press);
        sh.press();
        sh.to(Point::new(press.x, press.y - 4.0 - pitch));
        same(slope_of(&sh.app, band), DB(18.0), "a live drag");
    }

    // A live drag whose release was lost: the next press ends its gesture (one end), the value
    // stays, and it is one undo state.
    #[test]
    fn row_drag_lost_release_ends_the_gesture_through_iced() {
        let (mut sh, mock, band) = Shell::open();
        let (calls, states) = (mock.calls().len(), sh.app.state().undo.past.len());
        live_drag_to_18(&mut sh, band);
        assert_eq!(begins_ends(&mock, band, calls), (1, 0), "begun, not ended");
        sh.press();
        assert_eq!(
            begins_ends(&mock, band, calls),
            (1, 1),
            "the next press ends it"
        );
        same(slope_of(&sh.app, band), DB(18.0), "kept");
        assert_eq!(sh.app.state().undo.past.len(), states + 1, "one undo state");
    }

    // A live drag whose menu closes under it (another menu opens): the next event ends its
    // gesture (one end) and the value stays.
    #[test]
    fn row_drag_menu_closed_under_it_ends_the_gesture_through_iced() {
        let (mut sh, mock, band) = Shell::open();
        let (calls, states) = (mock.calls().len(), sh.app.state().undo.past.len());
        live_drag_to_18(&mut sh, band);
        sh.app.update(Message::OpenHelp);
        assert_eq!(sh.app.menus().kind(), None, "the slope menu closed");
        assert_eq!(begins_ends(&mock, band, calls), (1, 0), "not ended yet");
        let at = sh.cursor.position().expect("a pointer");
        sh.to(Point::new(at.x, at.y - 3.0));
        assert_eq!(
            begins_ends(&mock, band, calls),
            (1, 1),
            "the next event ends it"
        );
        same(slope_of(&sh.app, band), DB(18.0), "kept");
        assert_eq!(sh.app.state().undo.past.len(), states + 1, "one undo state");
        sh.release();
        assert_eq!(begins_ends(&mock, band, calls), (1, 1), "ended once");
    }
}
