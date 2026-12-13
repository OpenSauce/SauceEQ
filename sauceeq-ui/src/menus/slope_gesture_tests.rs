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

// The row nearest the slope on the index (the row whose press starts the menu's drag): a list
// value's own row, and for a slope in between the nearer row (a tie the steeper).
#[test]
fn row_nearest_row_follows_a_slope_in_between() {
    let nearest = |shape: Shape, s: Slope| {
        let rows = slope::rows(shape, s).expect("a slope menu");
        slope::nearest(&rows, s).map(|i| rows[i].item)
    };
    let row = |s: Slope| Some(Item::Slope(s));
    assert_eq!(nearest(Bell, DB(12.0)), row(DB(12.0)));
    assert_eq!(nearest(Bell, DB(12.3)), row(DB(12.0)));
    assert_eq!(nearest(Bell, DB(14.3)), row(DB(12.0)));
    assert_eq!(nearest(Bell, DB(15.0)), row(DB(18.0)), "a tie");
    assert_eq!(nearest(Bell, DB(16.0)), row(DB(18.0)));
    assert_eq!(nearest(LowCut, DB(21.7)), row(DB(24.0)));
    assert_eq!(nearest(LowCut, DB(80.0)), row(DB(72.0)));
    assert_eq!(nearest(LowCut, DB(84.0)), row(DB(96.0)), "a tie");
    assert_eq!(nearest(LowCut, DB(90.0)), row(DB(96.0)));
    assert_eq!(nearest(LowCut, BW), row(BW));
    assert_eq!(nearest(Bell, DB(f32::NAN)), None);
    assert_eq!(format_slope(DB(12.3)), "12.3 dB/oct");
}

// The design: a row is current only when the band's slope is that row's slope at the
// menu's shown precision (12.04 shows as the 12 row's value); a slope in between marks none.
#[test]
fn row_current_only_on_a_listed_slope() {
    let current = |shape: Shape, s: Slope| {
        let rows = slope::rows(shape, s).expect("a slope menu");
        let marked: Vec<Item> = rows.iter().filter(|r| r.current).map(|r| r.item).collect();
        marked
    };
    for shape in [Bell, LowCut] {
        assert_eq!(
            current(shape, DB(12.0)),
            [Item::Slope(DB(12.0))],
            "{shape:?}"
        );
        assert_eq!(
            current(shape, DB(12.04)),
            [Item::Slope(DB(12.0))],
            "{shape:?}"
        );
        for s in [12.1, 14.3, 21.7] {
            assert_eq!(current(shape, DB(s)), [], "{shape:?} {s}");
        }
    }
    assert_eq!(current(LowCut, DB(48.0)), [Item::Slope(DB(48.0))]);
    assert_eq!(
        current(LowCut, BW),
        [Item::Slope(BW)],
        "Brickwall's own row"
    );
    assert_eq!(current(HighCut, BW), [Item::Slope(BW)]);
    assert_eq!(current(Bell, DB(f32::NAN)), []);
}

// The design: the tab at rest on the current row's centre, or between the two rows around a slope
// in between, in proportion: centre(a) + (v − a) / (b − a) · (centre(b) − centre(a)). Rows 21 px
// apart from y 100; a Low Cut's rows top down: Brickwall 0, 96 1, 72 2, 48 3, 36 4, 30 5, 24 6,
// 18 7, 12 8, 6 9, 0 10 (the 18 row's centre 247, the 12 row's 268).
#[test]
fn row_tab_rest_place_on_a_row_or_between_two() {
    let centre = |i: usize| 100.0 + 21.0 * i as f32;
    let at = |s: Slope| {
        let rows = slope::rows(LowCut, s).expect("a slope menu");
        slope::rest_centre(&rows, s, centre)
    };
    let near = |got: Option<f32>, want: f32, what: &str| {
        let got = got.expect(what);
        assert!((got - want).abs() <= 0.01, "{what}: {got}, want {want}");
    };
    // 21.7 between 18 and 24: 3.7 / 6 of the pitch (12.95 px) up from the 18 row.
    near(at(DB(21.7)), 247.0 - 12.95, "21.7");
    // 12.1: 0.35 px up from the 12 row.
    near(at(DB(12.1)), 268.0 - 0.35, "12.1");
    // 90 between 72 and 96: 18 / 24 of the pitch (15.75 px) up from the 72 row (y 142).
    near(at(DB(90.0)), 142.0 - 15.75, "90");
    // A listed value: exactly on its row; 12.04 is the 12 row's.
    assert_eq!(at(DB(48.0)), Some(163.0));
    assert_eq!(at(DB(12.0)), Some(268.0));
    assert_eq!(at(DB(12.04)), Some(268.0));
    assert_eq!(at(DB(0.0)), Some(310.0));
    assert_eq!(at(BW), Some(100.0), "Brickwall a row of its own");
    assert_eq!(at(DB(f32::NAN)), None);
}

// The dragged tab: 29 × 17 at the menu's left − 15, centred on the pointer's y (unclamped);
// its text the slope the drag sets, one decimal, no unit; `BW` at Brickwall.
#[test]
fn row_tab_dragged_form_and_text() {
    let want = iced::Rectangle::new(iced::Point::new(185.0, 291.5), iced::Size::new(29.0, 17.0));
    assert_eq!(slope::drag_tab(200.0, 300.0), want);
    let far = slope::drag_tab(200.0, -40.0);
    assert_eq!((far.x, far.y), (185.0, -48.5), "unclamped");
    assert_eq!(slope::drag_text(DB(21.7)), "21.7");
    assert_eq!(slope::drag_text(DB(24.0)), "24.0");
    // At the value text's decimal (`Slope::quantised`, half away from zero, f32 noise removed).
    assert_eq!(slope::drag_text(DB(7.75)), "7.8");
    assert_eq!(slope::drag_text(DB(7.749_999_5)), "7.8");
    assert_eq!(slope::drag_text(DB(12.25)), "12.3");
    assert_eq!(slope::drag_text(BW), "BW");
    // The value a drag of 1.5 rows up from 12 sets (SauceEQ's map), as the tab reads it.
    let set = slope::dragged(LowCut, DB(12.0), 1.5);
    same(set, DB(21.0), "the map");
    assert_eq!(slope::drag_text(set), "21.0");
    assert_eq!(
        slope::drag_text(slope::dragged(LowCut, DB(12.0), 8.0)),
        "BW"
    );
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
// the menu stays open and its model carries the live slope for the tab's place (between rows).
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
    assert!(!m.rows.iter().any(|r| r.current), "12.3: no row current");
    let nearest = slope::nearest(&m.rows, m.slope).expect("a nearest row");
    assert_eq!(m.rows[nearest].item, Item::Slope(DB(12.0)));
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
    use crate::menus::shape;
    use crate::theme::{self, Mode};

    /// The product app driven one event at a time as the shell drives it.
    struct Shell {
        app: SauceApp,
        renderer: Renderer,
        cache: Cache,
        cursor: mouse::Cursor,
        mode: Mode,
    }

    impl Shell {
        /// A Low Cut at 12 dB/oct, selected, its panel's slope menu opened with a click on the
        /// slope text.
        fn open() -> (Self, MockBackend, BandId) {
            Self::open_with(BandParams::default_for(LowCut), Mode::Dark)
        }

        /// One band of `params`, selected, in `mode`, its panel's slope menu opened with a click
        /// on the slope text.
        fn open_with(params: BandParams, mode: Mode) -> (Self, MockBackend, BandId) {
            let (app, mock, band) = app_with(params);
            let app = app.with_mode(mode);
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
                mode,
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

        /// `event` through the interface, its messages to the app; whether a widget took it.
        fn event(&mut self, event: IcedEvent) -> iced::event::Status {
            if let IcedEvent::Mouse(mouse::Event::CursorMoved { position }) = event {
                self.cursor = mouse::Cursor::Available(position);
            }
            let (cache, cursor) = (std::mem::take(&mut self.cache), self.cursor);
            let mut messages = Vec::new();
            let status = theme::in_mode(self.mode, || {
                let r = &mut self.renderer;
                let mut ui = UserInterface::build(self.app.view(), WINDOW, cache, r);
                let (_, statuses) =
                    ui.update(&[event], cursor, r, &mut clipboard::Null, &mut messages);
                self.cache = ui.into_cache();
                statuses[0]
            });
            for m in messages {
                self.app.update(m);
            }
            status
        }

        /// The cursor after a redraw where the pointer is (the shell asks the interface after
        /// every update), as `smoke_tests/dyn_display/gestures.rs`'s `cursor`.
        fn cursor(&mut self) -> mouse::Interaction {
            use iced_test::runtime::user_interface::State;
            let (cache, cursor) = (std::mem::take(&mut self.cache), self.cursor);
            let mut messages: Vec<Message> = Vec::new();
            let state = theme::in_mode(self.mode, || {
                let r = &mut self.renderer;
                let mut ui = UserInterface::build(self.app.view(), WINDOW, cache, r);
                let redraw = [IcedEvent::Window(window::Event::RedrawRequested(
                    Instant::now(),
                ))];
                let (state, _) = ui.update(&redraw, cursor, r, &mut clipboard::Null, &mut messages);
                self.cache = ui.into_cache();
                state
            });
            assert!(messages.is_empty(), "a redraw publishes nothing");
            match state {
                State::Updated {
                    mouse_interaction, ..
                } => mouse_interaction,
                State::Outdated => panic!("outdated"),
            }
        }

        /// A press and a release of `button` where the pointer is.
        fn click_with(&mut self, button: Button) {
            let _ = self.event(IcedEvent::Mouse(mouse::Event::ButtonPressed(button)));
            let _ = self.event(IcedEvent::Mouse(mouse::Event::ButtonReleased(button)));
        }

        fn to(&mut self, p: Point) {
            let _ = self.event(IcedEvent::Mouse(mouse::Event::CursorMoved { position: p }));
        }

        fn press(&mut self) {
            let _ = self.event(IcedEvent::Mouse(mouse::Event::ButtonPressed(Button::Left)));
        }

        fn release(&mut self) {
            let _ = self.event(IcedEvent::Mouse(mouse::Event::ButtonReleased(Button::Left)));
        }

        fn wheel(&mut self, y: f32) -> iced::event::Status {
            let delta = ScrollDelta::Lines { x: 0.0, y };
            self.event(IcedEvent::Mouse(mouse::Event::WheelScrolled { delta }))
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
            theme::in_mode(self.mode, || {
                let r = &mut self.renderer;
                let mut ui = UserInterface::build(self.app.view(), WINDOW, cache, r);
                let redraw = [IcedEvent::Window(window::Event::RedrawRequested(t))];
                let mut messages: Vec<Message> = Vec::new();
                let _ = ui.update(&redraw, cursor, r, &mut clipboard::Null, &mut messages);
                let theme = match self.mode {
                    Mode::Dark => Theme::Dark,
                    Mode::Light => Theme::Light,
                };
                let base = theme.base();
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

        /// The open menu's row `i` (`None`: the row nearest the slope, the current row on a
        /// listed slope) in the window, and the row pitch.
        fn row(&self, i: Option<usize>) -> (Rectangle, f32) {
            let state = self.app.state();
            let m = Model::of(state, &Regions::PRODUCT, self.app.menus()).expect("a menu");
            let pl = m.place(WINDOW).expect("placed");
            let nearest = slope::nearest(&m.rows, m.slope);
            let i = i.or(nearest).expect("a nearest row");
            (
                pl.frame.row(i).rect(pl.origin.x, pl.origin.y),
                pl.frame.pitch,
            )
        }

        /// The open menu's model and place.
        fn menu(&self) -> (Model, crate::menus::Place) {
            let state = self.app.state();
            let m = Model::of(state, &Regions::PRODUCT, self.app.menus()).expect("a menu");
            let pl = m.place(WINDOW).expect("placed");
            (m, pl)
        }

        /// The open menu's block (its outline) in the window.
        fn block(&self) -> Rectangle {
            let (_, pl) = self.menu();
            pl.frame.outline_box().rect(pl.origin.x, pl.origin.y)
        }

        /// The tab at rest of the open menu, from the layout.
        fn tab(&self) -> Rectangle {
            let (m, pl) = self.menu();
            slope::rest_tab(&m, pl.origin).expect("a tab")
        }

        /// Row `r`'s box, its marker's right part clear of either tab (row x 10 … 18; the tab
        /// reaches row x 8 dragged) and its text's span (row x 24 … 74, y 4 … 17).
        fn row_parts(&self, r: Rectangle) -> (Rectangle, Rectangle, Rectangle) {
            let text = Rectangle::new(Point::new(r.x + 24.0, r.y + 4.0), Size::new(50.0, 13.0));
            let m = slope::marker_box(r);
            let marker = Rectangle::new(
                Point::new(m.x + 6.0, m.y),
                Size::new(m.width - 6.0, m.height),
            );
            (r, marker, text)
        }

        /// The band colour the open menu draws in (`--b-line`), in the shell's mode.
        fn accent(&self) -> iced::Color {
            theme::in_mode(self.mode, || shape::accent(&self.menu().0))
        }

        fn palette(&self) -> &'static theme::Palette {
            match self.mode {
                Mode::Dark => &theme::DARK,
                Mode::Light => &theme::LIGHT,
            }
        }
    }

    fn rgb(c: iced::Color) -> [u8; 3] {
        let [r, g, b, _] = c.into_rgba8();
        [r, g, b]
    }

    fn px(img: &[u8], (x, y): (f32, f32)) -> [u8; 3] {
        let i = (y as usize * WINDOW.width as usize + x as usize) * 4;
        [img[i], img[i + 1], img[i + 2]]
    }

    /// The largest channel difference between two pixels.
    fn dist(a: [u8; 3], b: [u8; 3]) -> u8 {
        (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0)
    }

    /// How close the pixel of `img` in `r` nearest to `c` comes to it (0: exactly `c`).
    fn nearest_to(img: &[u8], r: Rectangle, c: iced::Color) -> u8 {
        let (x0, y0) = (r.x.floor() as u32, r.y.floor() as u32);
        let (x1, y1) = (
            (r.x + r.width).ceil() as u32,
            (r.y + r.height).ceil() as u32,
        );
        (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| (x as f32, y as f32)))
            .map(|q| dist(px(img, q), rgb(c)))
            .min()
            .unwrap_or(u8::MAX)
    }

    /// Whether `img` at `q` is the band colour `b` (± 2 a channel).
    fn is_band(img: &[u8], q: (f32, f32), b: iced::Color) -> bool {
        dist(px(img, q), rgb(b)) <= 2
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

    // The wheel over the open menu: a notch up, the menu open, 12.3 marks no row: the
    // 12 row (the nearest) drawn at rest, the tab 0.3 / 6 of the pitch (1.05 px) up off it; a
    // click on another row then chooses its fixed slope and closes the menu, as before.
    #[test]
    fn row_wheel_moves_the_tab_off_the_row_and_other_rows_through_iced() {
        let (mut sh, _mock, band) = Shell::open();
        let t0 = Instant::now();
        let (row, _) = sh.row(None);
        sh.to(Point::new(row.x + row.width - 4.0, row.center_y()));
        let _ = sh.frame(t0);
        let before = sh.frame(t0 + Duration::from_millis(300));
        let tab_before = sh.tab();
        sh.wheel(1.0);
        same(slope_of(&sh.app, band), DB(12.3), "a notch over the menu");
        assert_eq!(
            sh.app.menus().kind(),
            Some(MenuKind::Slope),
            "open after the wheel"
        );
        let after = sh.frame(t0 + Duration::from_millis(600));
        assert_eq!(sh.row(None).0, row, "the 12 row stays the nearest");
        let (m, _) = sh.menu();
        assert!(!m.rows.iter().any(|r| r.current), "no row current");
        let tab = sh.tab();
        assert!(
            (tab_before.center_y() - tab.center_y() - 1.05).abs() <= 0.01,
            "{tab_before:?} → {tab:?}"
        );
        assert!(changed_in(&before, &after, tab) > 0, "the tab moved");
        // The pointer moved off the row (the wheel is not a move): the 12 row drawn at rest.
        sh.to(Point::new(row.x + row.width + 40.0, row.center_y()));
        let away = sh.frame(t0 + Duration::from_millis(900));
        let (_, marker, text) = sh.row_parts(row);
        let (p, b) = (sh.palette(), sh.accent());
        assert!(
            nearest_to(&away, marker, b) > 24,
            "the 12 row's marker at rest"
        );
        assert!(
            nearest_to(&away, text, p.menu_text) > 24,
            "its text at rest"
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

    /// A band of `shape` at `db` dB/oct (Brickwall for `None`).
    fn at_slope(shape: Shape, db: f32) -> BandParams {
        BandParams {
            slope: DB(db),
            ..BandParams::default_for(shape)
        }
    }

    // The dragged tab (dark and light): a live drag two pitches up from the 12 row sets 24
    // (SauceEQ's map); meanwhile the tab is 29 × 17 at the menu's left − 15 centred on the
    // pointer's y, reading `24.0` (`--b-on` on `--b-line`), no rest tab on the 12 row, and no row
    // marked — not the 24 row, whose slope it is and which is under the pointer. On the
    // release the tab takes its rest form on the 24 row, which is current, in the release's frame.
    #[test]
    fn row_tab_dragged_follows_the_pointer_and_rests_on_release_through_iced() {
        theme::load_fonts();
        for mode in [Mode::Dark, Mode::Light] {
            let what = |s: &str| format!("{mode:?}: {s}");
            let (mut sh, _mock, band) = Shell::open_with(BandParams::default_for(LowCut), mode);
            let t0 = Instant::now();
            let (p, block) = (sh.palette(), sh.block());
            let (r12, pitch) = sh.row(None);
            let (r24, _) = sh.row(Some(6));
            let rest12 = sh.tab();
            let press = Point::new(r12.x + r12.width - 20.0, r12.center_y());
            sh.to(press);
            sh.press();
            let y = press.y - 4.0 - 2.0 * pitch;
            sh.to(Point::new(press.x, y));
            let want = slope::dragged(LowCut, DB(12.0), 2.0);
            same(want, DB(24.0), "the map: two rows up from 12");
            same(slope_of(&sh.app, band), want, "the drag sets it");
            assert!(
                r24.contains(Point::new(press.x, y)),
                "the pointer on the 24 row"
            );
            let _ = sh.frame(t0);
            let img = sh.frame(t0 + Duration::from_millis(300));
            let (m, _) = sh.menu();
            let b = sh.accent();
            let tab = Rectangle::new(Point::new(block.x - 15.0, y - 8.5), Size::new(29.0, 17.0));
            assert_eq!(slope::drag_tab(block.x, y), tab, "{}", what("the rect"));
            for q in [
                (tab.x + 1.5, tab.center_y()),
                (tab.x + tab.width - 1.5, tab.center_y()),
                (tab.center_x(), tab.y + 1.5),
                (tab.center_x(), tab.y + tab.height - 1.5),
            ] {
                assert!(is_band(&img, q, b), "{}: {q:?}", what("the dragged tab"));
            }
            for q in [
                (tab.x - 1.5, tab.center_y()),
                (tab.center_x(), tab.y - 1.5),
                (tab.center_x(), tab.y + tab.height + 1.5),
            ] {
                assert!(!is_band(&img, q, b), "{}: {q:?}", what("its edge"));
            }
            assert!(
                !is_band(&img, (rest12.x + 2.0, rest12.center_y()), b),
                "{}",
                what("no rest tab on the 12 row")
            );
            // The value in `--b-on`, one decimal, centred: the tab's inside as a tab drawn alone
            // with the text `24.0` at --fs-hint / --fw-value.
            assert_eq!(slope::drag_text(m.slope), "24.0");
            let inner = Rectangle::new(
                Point::new(tab.x + 4.0, tab.y + 3.0),
                Size::new(tab.width - 8.0, tab.height - 6.0),
            );
            assert!(
                nearest_to(&img, inner, p.display_bg_mid) <= 24,
                "{}",
                what("the value's ink")
            );
            let alone = tab_alone(sh.mode, tab, b, p.display_bg_mid, "24.0");
            let w = WINDOW.width as usize;
            let off = (y_range(inner).flat_map(|yy| x_range(inner).map(move |xx| (xx, yy))))
                .filter(|&(xx, yy)| {
                    let i = 4 * (yy * w + xx);
                    img[i..i + 3] != alone[i..i + 3]
                })
                .count();
            assert_eq!(off, 0, "{}", what("the value `24.0`, centred"));
            // No row marked.
            for r in [r24, r12] {
                let (_, marker, text) = sh.row_parts(r);
                assert!(
                    nearest_to(&img, marker, b) > 24,
                    "{}",
                    what("a marker at rest")
                );
                assert!(
                    nearest_to(&img, text, p.menu_text) > 24,
                    "{}",
                    what("a text at rest")
                );
            }
            // The release's frame: the rest form on the 24 row, current.
            sh.release();
            let (m, _) = sh.menu();
            assert_eq!(
                m.rows.iter().position(|r| r.current),
                Some(6),
                "{}",
                what("24 current")
            );
            let rested = sh.frame(t0 + Duration::from_millis(400));
            let rest = sh.tab();
            let on_row = Rectangle::new(
                Point::new(block.x - 11.0, r24.center_y() - 8.5),
                Size::new(22.0, 17.0),
            );
            assert_eq!(rest, on_row, "{}", what("the rest place"));
            assert!(
                is_band(&rested, (rest.x + 2.0, rest.center_y()), b),
                "{}",
                what("the rest tab")
            );
            assert!(
                !is_band(&rested, (tab.x + 1.5, tab.center_y()), b),
                "{}",
                what("the dragged form gone")
            );
            for g in slope::grips(rest) {
                assert!(
                    nearest_to(&rested, g, p.display_bg_mid) <= 24,
                    "{}",
                    what("the grips back")
                );
            }
            let (_, marker, _) = sh.row_parts(r24);
            assert!(nearest_to(&rested, marker, b) <= 8, "{}", what("24 marked"));
        }
    }

    fn x_range(r: Rectangle) -> std::ops::Range<usize> {
        r.x.floor() as usize..(r.x + r.width).ceil() as usize
    }

    fn y_range(r: Rectangle) -> std::ops::Range<usize> {
        r.y.floor() as usize..(r.y + r.height).ceil() as usize
    }

    /// A canvas drawing `0` over the whole window, for [`tab_alone`].
    struct Alone<F>(F);

    impl<F: Fn(&mut iced::widget::canvas::Frame)> iced::widget::canvas::Program<()> for Alone<F> {
        type State = ();

        fn draw(
            &self,
            _: &(),
            renderer: &Renderer,
            _: &Theme,
            bounds: Rectangle,
            _: mouse::Cursor,
        ) -> Vec<iced::widget::canvas::Geometry> {
            let mut frame = iced::widget::canvas::Frame::new(renderer, bounds.size());
            (self.0)(&mut frame);
            vec![frame.into_geometry()]
        }
    }

    /// The dragged tab of the clause drawn alone: `tab` filled `fill` at corner 5, `text` in `ink`
    /// at `--fs-hint` 10 / `--fw-value`, centred.
    fn tab_alone(
        mode: Mode,
        tab: Rectangle,
        fill: iced::Color,
        ink: iced::Color,
        text: &str,
    ) -> Vec<u8> {
        use iced::widget::canvas::{Path, Text};
        let draw = |f: &mut iced::widget::canvas::Frame| {
            f.fill(
                &Path::rounded_rectangle(tab.position(), tab.size(), 5.0.into()),
                fill,
            );
            f.fill_text(Text {
                content: text.to_owned(),
                position: tab.center(),
                color: ink,
                size: Pixels(10.0),
                font: theme::FONT_VALUE,
                align_x: iced::widget::text::Alignment::Center,
                align_y: iced::alignment::Vertical::Center,
                ..Text::default()
            });
        };
        theme::in_mode(mode, || {
            let mut r = iced::futures::executor::block_on(<Renderer as Headless>::new(
                theme::FONT,
                Pixels(16.0),
                Some("tiny-skia"),
            ))
            .expect("headless renderer");
            let canvas = iced::widget::Canvas::new(Alone(draw))
                .width(iced::Length::Fill)
                .height(iced::Length::Fill);
            let root = iced::Element::<()>::from(canvas);
            let mut ui = UserInterface::build(root, WINDOW, Cache::default(), &mut r);
            let base = Theme::Dark.base();
            let style = Style {
                text_color: base.text_color,
            };
            ui.draw(&mut r, &Theme::Dark, &style, mouse::Cursor::Unavailable);
            let size = Size::new(WINDOW.width as u32, WINDOW.height as u32);
            r.screenshot(size, 1.0, base.background_color)
        })
    }

    // A drag released between two rows (1.5 pitches up from 12: 21.0): the tab rests 3 / 6 of the
    // pitch (10.5 px) up from the 18 row in the release's frame, no row current; the row under
    // the pointer (24) is not drawn pointed at until the pointer moves, then is.
    #[test]
    fn row_tab_released_between_rows_and_rows_mark_after_a_move_through_iced() {
        theme::load_fonts();
        let (mut sh, _mock, band) = Shell::open();
        let t0 = Instant::now();
        let (p, block) = (sh.palette(), sh.block());
        let (r12, pitch) = sh.row(None);
        let (r18, _) = sh.row(Some(7));
        let (r24, _) = sh.row(Some(6));
        let press = Point::new(r12.x + r12.width - 20.0, r12.center_y());
        sh.to(press);
        sh.press();
        let at = Point::new(press.x, press.y - 4.0 - 1.5 * pitch);
        sh.to(at);
        same(slope_of(&sh.app, band), DB(21.0), "1.5 rows up from 12");
        assert!(r24.contains(at), "the pointer on the 24 row");
        let _ = sh.frame(t0);
        sh.release();
        let img = sh.frame(t0 + Duration::from_millis(300));
        let (m, _) = sh.menu();
        let b = sh.accent();
        assert!(!m.rows.iter().any(|r| r.current), "21.0: no row current");
        let rest = sh.tab();
        let want = Rectangle::new(
            Point::new(block.x - 11.0, r18.center_y() - 10.5 - 8.5),
            Size::new(22.0, 17.0),
        );
        assert!(
            (rest.y - want.y).abs() <= 0.01 && rest.x == want.x && rest.size() == want.size(),
            "{rest:?}, want {want:?}"
        );
        assert!(
            is_band(&img, (rest.x + 2.0, rest.center_y()), b),
            "the rest tab"
        );
        assert!(
            !is_band(&img, (block.x - 13.5, at.y), b),
            "the dragged form gone"
        );
        let (_, marker, text) = sh.row_parts(r24);
        assert!(nearest_to(&img, marker, b) > 24, "24 not pointed at");
        assert!(nearest_to(&img, text, p.menu_text) > 24, "nor its text");
        sh.to(Point::new(at.x - 1.0, at.y));
        let moved = sh.frame(t0 + Duration::from_millis(600));
        assert!(
            nearest_to(&moved, marker, b) <= 8,
            "pointed at after a move"
        );
        assert!(nearest_to(&moved, text, p.menu_text) <= 8, "its text too");
    }

    // The tab between rows (dark and light): a Low Cut at 21.7 — no row current, the tab at rest
    // 22 × 17 at the menu's left − 11, centred 3.7 / 6 of the pitch (12.95 px) up from the 18
    // row's centre, its grips; the 18 and 24 rows at rest. Every row its own text: at 12.04 the
    // 12 row (current) reads as at 12 (`12 dB/oct`, not the band's `12.0 dB/oct`).
    #[test]
    fn row_tab_rest_between_rows_render_through_iced() {
        theme::load_fonts();
        for mode in [Mode::Dark, Mode::Light] {
            let what = |s: &str| format!("{mode:?}: {s}");
            let (mut sh, _mock, _band) = Shell::open_with(at_slope(LowCut, 21.7), mode);
            let t0 = Instant::now();
            let _ = sh.frame(t0);
            let img = sh.frame(t0 + Duration::from_millis(300));
            let (p, block) = (sh.palette(), sh.block());
            let (m, _) = sh.menu();
            let b = sh.accent();
            assert!(
                !m.rows.iter().any(|r| r.current),
                "{}",
                what("no row current")
            );
            let (r18, _) = sh.row(Some(7));
            let tab = sh.tab();
            let centre = r18.center_y() - 12.95;
            assert!(
                (tab.center_y() - centre).abs() <= 0.01,
                "{}: {tab:?}",
                what("between 18 and 24")
            );
            assert_eq!((tab.x, tab.size()), (block.x - 11.0, Size::new(22.0, 17.0)));
            for q in [
                (tab.x + 2.0, tab.center_y()),
                (tab.x + 19.0, tab.center_y()),
            ] {
                assert!(is_band(&img, q, b), "{}: {q:?}", what("the tab"));
            }
            for g in slope::grips(tab) {
                assert!(
                    nearest_to(&img, g, p.display_bg_mid) <= 24,
                    "{}",
                    what("its grips")
                );
            }
            for i in [6, 7] {
                let (r, _) = sh.row(Some(i));
                let (_, marker, text) = sh.row_parts(r);
                assert!(
                    nearest_to(&img, marker, b) > 24,
                    "{}",
                    what("a marker at rest")
                );
                assert!(
                    nearest_to(&img, text, p.menu_text) > 24,
                    "{}",
                    what("a text at rest")
                );
            }
            // Every row its own text: 12.04 draws the menu as 12 does.
            let menu = |db: f32| {
                let (mut sh, _, _) = Shell::open_with(at_slope(LowCut, db), mode);
                let _ = sh.frame(t0);
                let img = sh.frame(t0 + Duration::from_millis(300));
                let (r12, _) = sh.row(Some(8));
                (img, sh.row_parts(r12).2)
            };
            let ((exact, text), (near, _)) = (menu(12.0), menu(12.04));
            assert!(
                nearest_to(&exact, text, p.menu_text) <= 8,
                "{}",
                what("current")
            );
            assert_eq!(
                changed_in(&exact, &near, text),
                0,
                "{}",
                what("its own text")
            );
        }
    }

    // The press that starts the drag on a slope in between (21.7 on a Low Cut, the 24 row the
    // nearest on the host index): on the tab's outer part, on its inner part over the 18 row, and
    // on the 24 row, each a drag (a pitch up past the dead zone: 27.7 by SauceEQ's map), one host
    // gesture, the menu kept; a click on the 18 row (not the nearest) still chooses 18.
    #[test]
    fn row_press_on_the_tab_or_the_nearest_row_starts_the_drag_through_iced() {
        let want = slope::dragged(LowCut, DB(21.7), 1.0);
        same(want, DB(27.7), "the map: a row up from 21.7");
        type Pick = fn(&Shell) -> Point;
        let picks: [(&str, Pick); 3] = [
            ("the tab's outer part", |sh| {
                let t = sh.tab();
                Point::new(t.x + 2.0, t.center_y())
            }),
            ("the tab's inner part over the 18 row", |sh| {
                let (t, block) = (sh.tab(), sh.block());
                let (r18, _) = sh.row(Some(7));
                let q = Point::new(r18.x + 2.0, r18.y + 3.0);
                assert!(q.x < block.x + 11.0, "{q:?} left of the tab's right edge");
                assert!(
                    t.contains(q) && r18.contains(q),
                    "{q:?} on the tab and the row"
                );
                q
            }),
            ("the nearest row (24)", |sh| {
                let (r24, _) = sh.row(Some(6));
                Point::new(r24.x + r24.width - 20.0, r24.center_y())
            }),
        ];
        for (what, pick) in picks {
            let (mut sh, mock, band) = Shell::open_with(at_slope(LowCut, 21.7), Mode::Dark);
            let (m, pl) = sh.menu();
            assert_eq!(slope::nearest(&m.rows, m.slope), Some(6), "24 the nearest");
            let (_, pitch) = sh.row(Some(6));
            let calls = mock.calls().len();
            let press = pick(&sh);
            if what.contains("inner") {
                assert_eq!(
                    pl.spot(press),
                    crate::menus::Spot::Row(7),
                    "on the 18 row's cell"
                );
            }
            sh.to(press);
            sh.press();
            sh.to(Point::new(press.x, press.y - 4.0 - pitch));
            same(slope_of(&sh.app, band), want, what);
            sh.release();
            same(slope_of(&sh.app, band), want, &format!("{what}: kept"));
            assert_eq!(sh.app.menus().kind(), Some(MenuKind::Slope), "{what}: open");
            assert_eq!(
                begins_ends(&mock, band, calls),
                (1, 1),
                "{what}: one gesture"
            );
            // A click there (no move) chooses nothing and keeps the menu.
            let (mut sh, _, band) = Shell::open_with(at_slope(LowCut, 21.7), Mode::Dark);
            let press = pick(&sh);
            sh.to(press);
            sh.press();
            sh.release();
            if what.contains("row (24)") {
                same(
                    slope_of(&sh.app, band),
                    DB(24.0),
                    "a click on the 24 row chooses it",
                );
                assert_eq!(sh.app.menus().kind(), None, "and closes the menu");
            } else {
                same(
                    slope_of(&sh.app, band),
                    DB(21.7),
                    &format!("{what}: a click"),
                );
                assert_eq!(sh.app.menus().kind(), Some(MenuKind::Slope), "{what}: open");
            }
        }
        let (mut sh, _, band) = Shell::open_with(at_slope(LowCut, 21.7), Mode::Dark);
        let (r18, _) = sh.row(Some(7));
        sh.to(Point::new(r18.x + r18.width - 20.0, r18.center_y()));
        sh.press();
        sh.release();
        same(slope_of(&sh.app, band), DB(18.0), "the 18 row chosen");
        assert_eq!(sh.app.menus().kind(), None, "closed");
    }

    /// The open menu's row of the listed slope `db` (dB/oct) in the window.
    fn row_of(sh: &Shell, db: f32) -> Rectangle {
        let (m, _) = sh.menu();
        let i = (m.rows.iter().position(|r| r.item == Item::Slope(DB(db)))).expect("listed");
        sh.row(Some(i)).0
    }

    /// The tab's points (#81) on the open menu at `from` (`step`: on the 12 row; else between the
    /// 18 and 24 rows), from the layout: its outer part, the block's pad beside it, and its part
    /// over a row (block x + 8: on a step the 12 row's centre; between, the 18 row's top + 3 and
    /// the 24 row's bottom − 3), each asserted on both the tab and that row, with the row's slope.
    fn tab_points(sh: &Shell, from: f32, step: bool) -> Vec<(String, Point, Option<f32>)> {
        let (tab, block) = (sh.tab(), sh.block());
        let mut points = vec![
            (
                format!("{from}: outer"),
                Point::new(tab.x + 2.0, tab.center_y()),
                None,
            ),
            (
                format!("{from}: pad"),
                Point::new(block.x + 3.0, tab.center_y()),
                None,
            ),
        ];
        let over = if step {
            vec![(12.0, row_of(sh, 12.0).center_y())]
        } else {
            let (r18, r24) = (row_of(sh, 18.0), row_of(sh, 24.0));
            vec![(18.0, r18.y + 3.0), (24.0, r24.y + r24.height - 3.0)]
        };
        for (db, y) in over {
            let q = Point::new(block.x + 8.0, y);
            let r = row_of(sh, db);
            assert!(
                tab.contains(q) && r.contains(q),
                "{q:?} on the tab {tab:?} and the {db} row {r:?}"
            );
            points.push((format!("{from}: over the {db} row"), q, Some(db)));
        }
        points
    }

    /// The two slopes the tab is tried at: on a step (12, the 12 row current) and between steps
    /// (21.7, between the 18 and 24 rows).
    const FROMS: [(f32, bool); 2] = [(12.0, true), (21.7, false)];

    // #81: the tab at rest is one target wherever the slope sits. A left press anywhere on it
    // (outer part, pad, over a row) starts the drag (a pitch up past the dead zone: 12 → 18,
    // 21.7 → 27.7 by SauceEQ's map), one host gesture, the menu kept; a click with no move there
    // chooses nothing and keeps the menu, on a step too; a right or middle click there keeps it.
    #[test]
    fn the_tab_is_one_target_on_a_step_and_between_steps() {
        for ((from, step), want) in FROMS.into_iter().zip([18.0, 27.7]) {
            same(
                slope::dragged(LowCut, DB(from), 1.0),
                DB(want),
                "the map: a row up",
            );
            let n = tab_points(
                &Shell::open_with(at_slope(LowCut, from), Mode::Dark).0,
                from,
                step,
            )
            .len();
            assert_eq!(n, if step { 3 } else { 4 }, "{from}: the points");
            for k in 0..n {
                let (mut sh, mock, band) = Shell::open_with(at_slope(LowCut, from), Mode::Dark);
                let (what, q, _) = tab_points(&sh, from, step).swap_remove(k);
                let (_, pitch) = sh.row(None);
                let (calls, states) = (mock.calls().len(), sh.app.state().undo.past.len());
                sh.to(q);
                sh.press();
                assert_eq!(
                    sh.app.menus().kind(),
                    Some(MenuKind::Slope),
                    "{what}: pressed"
                );
                sh.to(Point::new(q.x, q.y - 4.0 - pitch));
                same(slope_of(&sh.app, band), DB(want), &what);
                sh.release();
                same(slope_of(&sh.app, band), DB(want), &format!("{what}: kept"));
                assert_eq!(sh.app.menus().kind(), Some(MenuKind::Slope), "{what}: open");
                assert_eq!(
                    begins_ends(&mock, band, calls),
                    (1, 1),
                    "{what}: one gesture"
                );
                assert_eq!(
                    sh.app.state().undo.past.len(),
                    states + 1,
                    "{what}: one undo step"
                );
                // A click there with no move chooses nothing; a right or middle click is taken.
                // None of them sends the host anything or records an undo step.
                let (mut sh, mock, band) = Shell::open_with(at_slope(LowCut, from), Mode::Dark);
                let (what, q, _) = tab_points(&sh, from, step).swap_remove(k);
                sh.to(q);
                let (calls, states) = (mock.calls().len(), sh.app.state().undo.past.len());
                let quiet = |sh: &Shell, after: &str| {
                    let sent = mock.calls().into_iter().skip(calls).collect::<Vec<_>>();
                    assert!(sent.is_empty(), "{what}: {after}: nothing sent, {sent:?}");
                    let undo = sh.app.state().undo.past.len();
                    assert_eq!(undo, states, "{what}: {after}: no undo step");
                };
                sh.press();
                sh.release();
                same(
                    slope_of(&sh.app, band),
                    DB(from),
                    &format!("{what}: a click"),
                );
                assert_eq!(
                    sh.app.menus().kind(),
                    Some(MenuKind::Slope),
                    "{what}: open after a click"
                );
                quiet(&sh, "a click");
                for button in [Button::Right, Button::Middle] {
                    sh.click_with(button);
                    assert_eq!(
                        sh.app.menus().kind(),
                        Some(MenuKind::Slope),
                        "{what}: open after a {button:?} click"
                    );
                    same(
                        slope_of(&sh.app, band),
                        DB(from),
                        &format!("{what}: {button:?}"),
                    );
                    quiet(&sh, &format!("a {button:?} click"));
                }
            }
            // The tab's edges: a left click 1 px left of its rectangle, and 1 px above and below it
            // at the outer x (outside the block), is outside: it closes the menu, nothing chosen.
            type Edge = fn(Rectangle) -> Point;
            let edges: [(&str, Edge); 3] = [
                ("1 px left", |t| Point::new(t.x - 1.0, t.center_y())),
                ("1 px above", |t| Point::new(t.x + 2.0, t.y - 1.0)),
                ("1 px below", |t| {
                    Point::new(t.x + 2.0, t.y + t.height + 1.0)
                }),
            ];
            for (edge, at) in edges {
                let (mut sh, mock, band) = Shell::open_with(at_slope(LowCut, from), Mode::Dark);
                let (tab, block) = (sh.tab(), sh.block());
                let q = at(tab);
                assert!(
                    !tab.contains(q) && !block.contains(q),
                    "{from}: {edge}: {q:?} off the tab {tab:?} and the block {block:?}"
                );
                let before = sh.app.state().snapshot.band(band).params;
                sh.to(q);
                let calls = mock.calls().len();
                sh.press();
                sh.release();
                assert_eq!(
                    sh.app.menus().kind(),
                    None,
                    "{from}: {edge}: closes the menu"
                );
                assert_eq!(
                    sh.app.state().snapshot.band(band).params,
                    before,
                    "{from}: {edge}: nothing chosen"
                );
                assert_eq!(
                    begins_ends(&mock, band, calls),
                    (0, 0),
                    "{from}: {edge}: no gesture"
                );
            }
        }
    }

    // #81: the pointer on the tab shows the drag cursor wherever the slope sits (a row's right end
    // the menu's plain one, 3 px left of the tab not the drag's); the cursor stays the drag's for a
    // whole live drag from the tab, off it too, until the release. Between steps the rows under
    // the tab stay at rest (marker and text) with the pointer there; the 18 row's right end marks
    // it.
    #[test]
    fn pointing_at_the_tab_shows_the_drag_cursor_and_lights_no_row() {
        let drag = mouse::Interaction::ResizingVertically;
        for (from, step) in FROMS {
            let (mut sh, _, _) = Shell::open_with(at_slope(LowCut, from), Mode::Dark);
            for (what, q, _) in tab_points(&sh, from, step) {
                sh.to(q);
                assert_eq!(sh.cursor(), drag, "{what}");
            }
            let r = row_of(&sh, if step { 12.0 } else { 18.0 });
            sh.to(Point::new(r.x + r.width - 4.0, r.center_y()));
            assert_eq!(
                sh.cursor(),
                mouse::Interaction::Idle,
                "{from}: a row's right end"
            );
            let tab = sh.tab();
            sh.to(Point::new(tab.x - 3.0, tab.center_y()));
            assert_ne!(sh.cursor(), drag, "{from}: 3 px left of the tab");
            // A live drag from the tab's outer part: the drag cursor off the tab, until the release.
            let (mut sh, _, band) = Shell::open_with(at_slope(LowCut, from), Mode::Dark);
            let (tab, (_, pitch)) = (sh.tab(), sh.row(None));
            let q = Point::new(tab.x + 2.0, tab.center_y());
            sh.to(q);
            sh.press();
            let off = Point::new(tab.x - 40.0, q.y - 4.0 - pitch);
            sh.to(off);
            assert_ne!(slope_of(&sh.app, band), DB(from), "{from}: a live drag");
            assert_eq!(sh.cursor(), drag, "{from}: during the drag, off the tab");
            sh.release();
            assert_ne!(sh.cursor(), drag, "{from}: after the release");
        }
        let (mut sh, _, _) = Shell::open_with(at_slope(LowCut, 21.7), Mode::Dark);
        let (p, b) = (sh.palette(), sh.accent());
        let t0 = Instant::now();
        let over = tab_points(&sh, 21.7, false);
        let over = over.into_iter().filter_map(|(w, q, db)| Some((w, q, db?)));
        let mut t = t0;
        for (what, q, db) in over {
            sh.to(q);
            let _ = sh.frame(t);
            let img = sh.frame(t + Duration::from_millis(300));
            t += Duration::from_millis(600);
            let (_, marker, text) = sh.row_parts(row_of(&sh, db));
            assert!(
                nearest_to(&img, marker, b) > 24,
                "{what}: its marker at rest"
            );
            assert!(
                nearest_to(&img, text, p.menu_text) > 24,
                "{what}: its text at rest"
            );
        }
        let r18 = row_of(&sh, 18.0);
        sh.to(Point::new(r18.x + r18.width - 4.0, r18.center_y()));
        let _ = sh.frame(t);
        let img = sh.frame(t + Duration::from_millis(300));
        let (_, marker, text) = sh.row_parts(r18);
        assert!(
            nearest_to(&img, marker, b) <= 8,
            "the 18 row's right end marks it"
        );
        assert!(nearest_to(&img, text, p.menu_text) <= 8, "its text too");
    }

    // #81: a wheel notch over the tab's outer part or the pad beside it steps the slope as a notch
    // over the menu does (at 12: 12.3; at 21.7 the notch at a row's right end), one host gesture
    // on the slope only, every other parameter kept, the event taken, the menu open.
    #[test]
    fn a_wheel_notch_over_the_tab_steps_the_slope_as_over_the_menu() {
        for (from, step) in FROMS {
            let (mut sh, _, band) = Shell::open_with(at_slope(LowCut, from), Mode::Dark);
            let r = row_of(&sh, if step { 12.0 } else { 18.0 });
            sh.to(Point::new(r.x + r.width - 4.0, r.center_y()));
            let status = sh.wheel(1.0);
            assert_eq!(status, iced::event::Status::Captured, "{from}: over a row");
            let want = slope_of(&sh.app, band);
            assert_ne!(want, DB(from), "{from}: a notch over the menu steps");
            if step {
                same(want, DB(12.3), "12 + a notch over the menu");
            }
            for k in 0..2 {
                let (mut sh, mock, band) = Shell::open_with(at_slope(LowCut, from), Mode::Dark);
                let (what, q, _) = tab_points(&sh, from, step).swap_remove(k);
                sh.to(q);
                let before = sh.app.state().snapshot.band(band).params;
                let calls = mock.calls().len();
                let status = sh.wheel(1.0);
                assert_eq!(status, iced::event::Status::Captured, "{what}: taken");
                same(slope_of(&sh.app, band), want, &what);
                assert_eq!(sh.app.menus().kind(), Some(MenuKind::Slope), "{what}: open");
                let got: Vec<Call> = mock.calls().into_iter().skip(calls).collect();
                let id = ParamId::Band(band, BandParam::Slope);
                assert_eq!(got.len(), 3, "{what}: {got:?}");
                assert_eq!(got[0], Call::Begin(id), "{what}");
                assert!(
                    matches!(got[1], Call::Set(p, ParamValue::Slope(_)) if p == id),
                    "{what}: {got:?}"
                );
                assert_eq!(got[2], Call::End(id), "{what}");
                let after = sh.app.state().snapshot.band(band).params;
                let kept = BandParams {
                    slope: before.slope,
                    ..after
                };
                assert_eq!(kept, before, "{what}: the other parameters kept");
            }
        }
    }

    // #81: the scenes' pointer: the open menu takes it on the tab's outer part (outside the
    // block), on a step and between steps; 3 px left of the tab it does not.
    #[test]
    fn the_menu_takes_the_scene_pointer_on_its_tab() {
        for (from, _) in FROMS {
            let (mut app, _, _) = app_with(at_slope(LowCut, from));
            open_slope_menu(&mut app);
            let m = Model::of(app.state(), &Regions::PRODUCT, app.menus()).expect("open");
            let pl = m.place(WINDOW).expect("placed");
            let tab = slope::rest_tab(&m, pl.origin).expect("a tab");
            let takes = |x: f32| {
                let p = Point::new(x, tab.center_y());
                (app.menus()).takes_cursor(app.state(), WINDOW, &Regions::PRODUCT, p)
            };
            assert!(takes(tab.x + 2.0), "{from}: the tab's outer part");
            assert!(!takes(tab.x - 3.0), "{from}: 3 px left of the tab");
        }
    }
}
