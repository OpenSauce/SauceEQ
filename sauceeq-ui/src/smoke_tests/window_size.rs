//! The window size list and its scaling list through iced
//! (the amended rules 2 and 3, trace T9): the bar's press on the
//! resize grip, the right-click layer routing the list, its rows and greyed rows, a choice reaching
//! the backend. Every event goes through `SauceApp::view`'s live widget tree ([`Rig`], or
//! [`SizedRig`] for another window size): the model on the reference layout, pixels on the
//! product's. Every point is found through the rig's layout (`window_size::grip`,
//! `window_size::place`, the layer's `Laid` / `Place`), never a literal.

use iced::Rectangle;

use crate::menus::context::{Command, Laid, Place, Row, Target, place_in_app};
use crate::menus::window_size::{self, Lists};
use crate::window::{PhysicalSize, Scaling, Step, SystemScale, WindowState};

use super::*;

/// What the right-click layer has open.
pub(crate) fn open(rig: &Rig) -> Option<Target> {
    rig.app.context_menu().current().map(|o| o.target)
}

/// The open size list's lists, if the size list is open.
pub(crate) fn lists(rig: &Rig) -> Option<Lists> {
    match open(rig) {
        Some(Target::WindowSize(lists)) => Some(lists),
        _ => None,
    }
}

/// The serial of the layer's open menu (each opening has its own).
pub(crate) fn serial(rig: &Rig) -> u64 {
    rig.app
        .context_menu()
        .current()
        .expect("a menu open")
        .serial
}

/// An empty point of the display, clear of the size list if it is open: 100 Hz at −9 dB on the
/// rig's own layout (`Rig::spot`), away from the lasso set's dots (1 kHz, 3 kHz) and their curve.
pub(crate) fn empty_display(rig: &Rig) -> (f32, f32) {
    let at = rig.spot(100.0, -9.0);
    if lists(rig).is_some() {
        let (_, _, place) = laid_out(rig, None);
        assert!(!place.outer.contains(Point::new(at.0, at.1)), "clear");
    }
    at
}

/// The centre of the rig's grip at its window (`window_size::grip`).
pub(crate) fn grip_at(rig: &Rig) -> (f32, f32) {
    let g = window_size::grip(rig.app.regions(), REFERENCE_SIZE).expect("a grip");
    (g.center_x(), g.center_y())
}

/// The open list's rows, as the layer lays them out (`Laid::on`), and its place with row `sub`'s
/// submenu open, as the layer places it (`place_in_app`: from the grip its scaling list upward).
pub(crate) fn laid_out(rig: &Rig, sub: Option<usize>) -> (Vec<Row>, Laid, Place) {
    let lists = lists(rig).expect("the size list is open");
    let rows = window_size::rows(&lists);
    let laid = Laid::on(&rows, rig.app.regions());
    let place = place_in_app(&rig.app, &laid, sub, REFERENCE_SIZE);
    (rows, laid, place)
}

/// The index of the `Scaling ▸` row.
pub(crate) fn scaling_row(rows: &[Row]) -> usize {
    let at = rows.iter().position(|r| r.submenu().is_some());
    at.expect("a Scaling row")
}

/// The centre of `r`.
pub(crate) fn centre_of(r: Rectangle) -> (f32, f32) {
    (r.center_x(), r.center_y())
}

/// A press on the grip and its release there: the list opens on the press.
pub(crate) fn open_from_grip(rig: &mut Rig) {
    let (x, y) = grip_at(rig);
    rig.move_to(x, y);
    rig.press();
    assert!(lists(rig).is_some(), "open on the press");
    rig.release();
    assert!(lists(rig).is_some(), "its release closes nothing");
}

/// With the list open: the pointer onto `Scaling ▸` (its submenu opens), returning the submenu's
/// row rects.
pub(crate) fn hover_scaling(rig: &mut Rig) -> Vec<Rectangle> {
    let (rows, laid, place) = laid_out(rig, None);
    let s = scaling_row(&rows);
    let (x, y) = centre_of(place.rows(&laid)[s]);
    rig.move_to(x, y);
    let (_, laid, place) = laid_out(rig, Some(s));
    place.sub_rows(&laid)
}

/// A click on row rect `r`.
pub(crate) fn click(rig: &mut Rig, r: Rectangle) {
    let (x, y) = centre_of(r);
    rig.move_to(x, y);
    rig.press();
    rig.release();
}

/// A rig built by `make` whose mock plays `state` and `monitor`.
pub(crate) fn rig_at(make: fn() -> Rig, state: WindowState, monitor: Option<PhysicalSize>) -> Rig {
    let rig = make();
    rig.mock.set_window_state(state);
    rig.mock.set_monitor_size(monitor);
    rig
}

pub(crate) fn monitor(width: f64, height: f64) -> Option<PhysicalSize> {
    Some(PhysicalSize { width, height })
}

pub(crate) fn step(percent: u16) -> Scaling {
    Scaling::Step(Step::from_percent(percent).expect("on the list"))
}

/// The scaling list's rows as (label, checked, enabled, what choosing sets).
pub(crate) fn scaling_seen(lists: &Lists) -> Vec<(String, bool, bool, Scaling)> {
    let seen = |r: Row| match r {
        Row::Action {
            label,
            checked,
            enabled,
            command: Command::Scaling(s),
        } => (label, checked, enabled, s),
        other => panic!("a step row: {other:?}"),
    };
    window_size::scaling_list(lists)
        .into_iter()
        .map(seen)
        .collect()
}

// The amended rule 2 with its b: the eight absolute steps 100 … 300 %,
// the system's own step marked (its row sets the monitor's default), the current one checked.
// System 1.25: `125%  System`, checked in a fresh instance (the monitor's default); system 1.0:
// `100%  System`. The list opens from the grip and its Scaling row shows them on screen.
#[test]
fn scaling_list_absolute_steps_system_marked() {
    let sys = SystemScale::new(1.25);
    let mut rig = rig_at(
        Rig::product,
        WindowState::default().rescaled(sys),
        monitor(2560.0, 1440.0),
    );
    let before = rig.frame();
    open_from_grip(&mut rig);
    let subs = hover_scaling(&mut rig);
    let with_list = rig.frame();
    let lists = lists(&rig).expect("open");
    let seen = scaling_seen(&lists);
    let labels: Vec<&str> = seen.iter().map(|s| s.0.as_str()).collect();
    assert_eq!(
        labels,
        [
            "100%",
            "125%  System",
            "150%",
            "175%",
            "200%",
            "225%",
            "250%",
            "300%"
        ]
    );
    let checked: Vec<bool> = seen.iter().map(|s| s.1).collect();
    assert_eq!(
        checked,
        [false, true, false, false, false, false, false, false]
    );
    assert_eq!(seen[1].3, Scaling::MonitorDefault, "the marked row");
    assert_eq!(seen[0].3, step(100));
    assert_eq!(seen[7].3, step(300));
    // Each of the eight is drawn.
    assert_eq!(subs.len(), 8, "the submenu is open: eight rows");
    for (i, &r) in subs.iter().enumerate() {
        let drawn = differing_in(&before, &with_list, r);
        assert!(drawn >= 20, "step row {i} is drawn: {drawn} px");
    }
    // System 1.0: the 100 % row is the marked one.
    let lists = Lists {
        state: WindowState::default(),
        ..lists
    };
    let seen = scaling_seen(&lists);
    assert_eq!(seen[0].0, "100%  System");
    assert_eq!(seen[0].3, Scaling::MonitorDefault);
    assert_eq!(seen[1].0, "125%");
    assert!(rig.mock.calls().is_empty() && rig.mock.steps().is_empty());
}

// The list is drawn from the frame it opens (at once): each size row differs from the
// closed frame.
#[test]
fn the_size_list_is_drawn_on_the_press() {
    let mut rig = Rig::product();
    let (x, y) = grip_at(&rig);
    rig.move_to(x, y);
    let before = rig.frame();
    rig.press();
    let with_list = rig.frame();
    let (rows, laid, place) = laid_out(&rig, None);
    let rects = place.rows(&laid);
    for (i, (row, &r)) in rows.iter().zip(&rects).enumerate() {
        if *row == Row::Separator {
            continue;
        }
        let drawn = differing_in(&before, &with_list, r);
        assert!(drawn >= 20, "row {i} is drawn: {drawn} px");
    }
}

// ---- task WINDOW-SIZE-IN-HELP B2: the `?` menu's `Window size ▸` ----

/// The `?` menu's lists, if `?` is open with them (the product's).
fn help_lists(rig: &Rig) -> Option<Lists> {
    match open(rig) {
        Some(Target::Help(lists)) => lists,
        _ => None,
    }
}

/// The open `?` path as the layer lays it out: `?`'s rows, layout and place with its size list
/// open ([`Place::sub`]), the index of `Window size` in `?` and of `Scaling` in the size list.
struct HelpPath {
    rows: Vec<Row>,
    laid: Laid,
    place: Place,
    window_size: usize,
    scaling: usize,
}

impl HelpPath {
    /// The size list's row rects.
    fn sizes(&self) -> Vec<Rectangle> {
        self.place.sub_rows(&self.laid)
    }

    /// The scaling list's (the third box's) row rects; none while it is closed.
    fn steps(&self) -> Vec<Rectangle> {
        crate::menus::context::third_rows(self.place, &self.laid, self.scaling, REFERENCE_SIZE)
    }
}

/// `?`'s rows laid out and placed on `rig` with `Window size`'s list open.
fn help_path(rig: &Rig) -> HelpPath {
    let target = open(rig).expect("`?` open");
    let rows = crate::menus::context::items::rows(rig.app.state(), target);
    let laid = Laid::on(&rows, rig.app.regions());
    let window_size = scaling_row(&rows);
    let place = place_in_app(&rig.app, &laid, Some(window_size), REFERENCE_SIZE);
    let lists = help_lists(rig).expect("the product's `?`");
    let scaling = scaling_row(&window_size::rows(&lists));
    HelpPath {
        rows,
        laid,
        place,
        window_size,
        scaling,
    }
}

/// The centre of the `?` item's press area on `rig`.
fn help_item(rig: &Rig) -> (f32, f32) {
    centre_of(crate::bar::layout::help_rect(
        rig.app.regions(),
        REFERENCE_SIZE,
    ))
}

/// A click on `?` (it opens on the press), then the pointer onto `Window size` (its list opens at
/// once, rule 3) and, if `scaling`, onto the size list's `Scaling` (the third box opens); each
/// box checked drawn (≥ 20 px of each of its rows differ from the frame before it opened).
fn open_help_path(rig: &mut Rig, scaling: bool) -> HelpPath {
    let (x, y) = help_item(rig);
    rig.move_to(x, y);
    rig.press();
    rig.release();
    assert!(help_lists(rig).is_some(), "`?` open with its lists");
    let path = help_path(rig);
    let before = rig.frame();
    let (x, y) = centre_of(path.place.rows(&path.laid)[path.window_size]);
    rig.move_to(x, y);
    let with_sizes = rig.frame();
    for r in path.sizes() {
        assert!(
            differing_in(&before, &with_sizes, r) >= 20,
            "the size list drawn"
        );
    }
    if scaling {
        let (x, y) = centre_of(path.sizes()[path.scaling]);
        rig.move_to(x, y);
        let with_steps = rig.frame();
        let steps = path.steps();
        assert_eq!(steps.len(), 8);
        for r in steps {
            assert!(
                differing_in(&with_sizes, &with_steps, r) >= 20,
                "the scaling list drawn"
            );
        }
    }
    assert!(rig.app.bar_state().help_open, "`?` drawn open (B2-9)");
    path
}

// Review B2-1, B2-3: on the product `?` opens with the lists the grip's list would show
// (asked at the opening, the same mock values) and its `Window size ▸` holds the grip's rows; the
// size list opens beside `?` (its right edge 2 px left of `?`'s left edge, its first row level with
// `Window size`) and `?` stays open under it (the target is still `?`'s). A size row clicked there
// chooses it, as from the grip, and closes everything.
#[test]
fn the_help_path_opens_the_same_list() {
    let mut rig = rig_at(
        Rig::product,
        WindowState::default(),
        monitor(2560.0, 1440.0),
    );
    let path = open_help_path(&mut rig, false);
    let from_help = help_lists(&rig).expect("open");
    assert_eq!(from_help, Lists::ask(&rig.mock), "the grip's lists");
    let held = path.rows[path.window_size].submenu().expect("▸");
    assert_eq!(held, window_size::rows(&from_help), "the same list");
    let (_, list) = path.place.sub.expect("the size list open");
    assert_eq!(list.x + list.width, path.place.outer.x - 2.0, "beside `?`");
    let parent = path.place.rows(&path.laid)[path.window_size];
    assert_eq!(path.sizes()[0].y, parent.y, "level with `Window size`");
    assert!(help_lists(&rig).is_some(), "`?` stays open");
    click(&mut rig, path.sizes()[0]);
    assert_eq!(rig.mock.calls(), [Call::Resize(1050, 534)]);
    assert_eq!(open(&rig), None, "a choice closes everything");
    assert_eq!(undo_depth(&rig), 0);
}

// Review B2-3: the same size row and the same step chosen from the grip's list and from `?`'s
// give the same backend calls and no undo state.
#[test]
fn the_same_size_and_step_from_both_paths_make_the_same_calls() {
    let from_grip = {
        let mut rig = rig_at(Rig::product, WindowState::default(), None);
        open_from_grip(&mut rig);
        let (_, laid, place) = laid_out(&rig, None);
        click(&mut rig, place.rows(&laid)[0]);
        open_from_grip(&mut rig);
        let subs = hover_scaling(&mut rig);
        click(&mut rig, subs[2]);
        (rig.mock.calls(), rig.mock.steps(), undo_depth(&rig))
    };
    let from_help = {
        let mut rig = rig_at(Rig::product, WindowState::default(), None);
        let path = open_help_path(&mut rig, false);
        click(&mut rig, path.sizes()[0]);
        let path = open_help_path(&mut rig, true);
        click(&mut rig, path.steps()[2]);
        (rig.mock.calls(), rig.mock.steps(), undo_depth(&rig))
    };
    assert_eq!(
        from_grip,
        (vec![Call::Resize(1050, 534)], vec![step(150)], 0)
    );
    assert_eq!(from_help, from_grip);
}

// Review B2-7 (rule 2, INFERRED): the press on `?` held, dragged onto `Window size` and into its
// size list, released on a size row: nothing chosen, everything stays open; a click there then
// chooses.
#[test]
fn the_help_press_released_on_a_size_row_chooses_nothing() {
    let mut rig = Rig::product();
    let (x, y) = help_item(&rig);
    rig.move_to(x, y);
    let before = rig.frame();
    rig.press();
    let path = help_path(&rig);
    let (x, y) = centre_of(path.place.rows(&path.laid)[path.window_size]);
    rig.move_to(x, y);
    let (x, y) = centre_of(path.sizes()[0]);
    rig.move_to(x, y);
    rig.release();
    assert!(rig.mock.calls().is_empty(), "nothing chosen");
    assert!(help_lists(&rig).is_some(), "`?` open");
    let (_, list) = path.place.sub.expect("the size list's rect");
    let drawn = differing_in(&before, &rig.frame(), list);
    assert!(drawn >= 1000, "the size list still drawn: {drawn} px");
    click(&mut rig, path.sizes()[0]);
    assert_eq!(
        rig.mock.calls(),
        [Call::Resize(1050, 534)],
        "the list was open"
    );
    assert_eq!(open(&rig), None);
}

// The note's `a_switch_row_closes_the_size_list_and_toggles` (rule 3, INFERRED): with the size list
// open, the pointer onto a switch row closes the list and a click there toggles that switch and
// closes `?`; nothing else changes.
#[test]
fn a_switch_row_closes_the_size_list_and_toggles() {
    let mut rig = Rig::product();
    let path = open_help_path(&mut rig, true);
    let with_path = rig.frame();
    let switch = path.place.rows(&path.laid)[0];
    let (x, y) = centre_of(switch);
    rig.move_to(x, y);
    let closed = rig.frame();
    let (_, list) = path.place.sub.expect("the size list's rect");
    assert!(
        differing_in(&with_path, &closed, list) >= 1000,
        "the size list closed"
    );
    rig.press();
    rig.release();
    // The first row's switch off, the others still on (every switch on in a fresh instance).
    let switches = rig.app.state().switches;
    let on: Vec<bool> = crate::menus::help::ORDER
        .iter()
        .map(|&s| switches.get(s))
        .collect();
    assert_eq!(on, [false, true, true, true, true]);
    assert_eq!(open(&rig), None);
    assert!(rig.mock.calls().is_empty() && undo_depth(&rig) == 0);
}

// The A review's minor 2 (review A2): a new opening shows no old path — with the size and scaling
// lists open, a press on `?` opens `?` again (closed and reopened, `app.rs`'s `OpenHelp`), drawn
// with neither list: their rects are as before `?` first opened.
#[test]
fn a_new_help_opening_shows_no_old_path() {
    let mut rig = Rig::product();
    let (x, y) = help_item(&rig);
    rig.move_to(x, y);
    let before = rig.frame();
    let path = open_help_path(&mut rig, true);
    let opening = serial(&rig);
    let (x, y) = help_item(&rig);
    rig.move_to(x, y);
    rig.press();
    rig.release();
    assert_ne!(serial(&rig), opening, "a new opening");
    let again = rig.frame();
    let (_, list) = path.place.sub.expect("the size list's rect");
    let third =
        crate::menus::context::third_of(path.place, &path.laid, path.scaling, REFERENCE_SIZE);
    for r in [list, third.expect("the scaling list's rect")] {
        assert_eq!(differing_in(&before, &again, r), 0, "{r:?}: no old box");
    }
}

// Review B2-9: with the path open a press on another bar item acts as with `?` alone (as
// the help menu's undo test; the bars sit
// between the shield and the layer): on the grip it closes everything and opens the grip's list
// (one menu at a time).
#[test]
fn a_bar_press_with_the_help_path_open_acts_as_with_help_alone() {
    let mut rig = Rig::product();
    open_help_path(&mut rig, true);
    let (x, y) = grip_at(&rig);
    rig.move_to(x, y);
    rig.press();
    assert!(lists(&rig).is_some(), "the grip's list, on the press");
    assert!(!rig.app.bar_state().help_open, "`?` closed");
    rig.release();
    assert!(lists(&rig).is_some(), "its release closes nothing");
    assert!(rig.mock.calls().is_empty() && undo_depth(&rig) == 0);
}

// The traced resize, p1, on the product (the grip in its corner zone; every point
// through the rig's layout): B1 selected, the size list opened by a click on the grip, a held press
// (0.2 s) on the empty display closes the list on the press, keeps B1 selected while held and
// deselects it on the release — nothing created, no call, no undo state, as the no-menu control.
#[test]
fn resize_held_press_deselects_on_the_product() {
    let run = |list: bool| {
        let mut rig = rig_two_bands_by(Rig::product_with);
        let b1 = rig.app.state().used_bands()[0];
        rig.app.state_mut().select_only(b1);
        if list {
            open_from_grip(&mut rig);
        }
        let (x, y) = empty_display(&rig);
        rig.move_to(x, y);
        rig.press();
        assert_eq!(open(&rig), None, "{list}: closed on the press");
        assert_eq!(rig.app.state().selection.bands(), [b1], "{list}: held");
        std::thread::sleep(std::time::Duration::from_millis(200));
        rig.release();
        let state = rig.app.state();
        let got = (state.used_bands(), state.selection.bands().to_vec());
        (got, rig.mock.calls(), undo_depth(&rig))
    };
    let (got, control) = (run(true), run(false));
    assert_eq!(got, control, "as with no menu");
    let ((used, selection), calls, undo) = got;
    assert_eq!(used.len(), 2, "nothing created");
    assert!(selection.is_empty(), "B1 deselected");
    assert!(calls.is_empty(), "{calls:?}");
    assert_eq!(undo, 0, "no undo state");
}
