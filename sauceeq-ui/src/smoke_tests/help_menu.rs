//! The top bar's Help menu through iced: the
//! bar's press on "Help", the right-click menu's layer and shield routing it, the switches' gates
//! on screen. Every event goes through `SauceApp::view`'s live widget tree ([`Rig`]).

use iced::Rectangle;
use sauceeq_dsp::band::BandId;

use crate::app::Message;
use crate::backend::{DisplaySwitch, DisplaySwitches};
use crate::graph::interaction::Target::{Background, CompositeCurve};
use crate::menus::context::{Laid, Place, Target};
use crate::menus::help;

use super::*;

/// What the right-click menu's layer has open.
pub(crate) fn open(rig: &Rig) -> Option<Target> {
    rig.app.context_menu().current().map(|o| o.target)
}

/// Whether `open` is the Help menu, with or without its `Window size ▸` row's lists (the product
/// opens it with them, the reference without: task WINDOW-SIZE-IN-HELP B2).
fn is_help(open: Option<Target>) -> bool {
    matches!(open, Some(Target::Help(_)))
}

/// The Help menu's rows as the layer has them for the open opening (none open: the two
/// switch wells): on the product the `Window size ▸` well follows the switches.
fn menu_rows(rig: &Rig) -> Vec<crate::menus::context::Row> {
    let lists = match open(rig) {
        Some(Target::Help(lists)) => lists,
        _ => None,
    };
    help::rows(rig.app.state().switches, lists.as_ref())
}

/// The Help menu's switch wells' rects (`help::SWITCH_ROWS`, the first rows, the separator
/// between the two wells counted) as its layer lays the menu out now (`help::place`).
pub(crate) fn rows(rig: &Rig) -> Vec<Rectangle> {
    let rows = menu_rows(rig);
    let laid = Laid::on(&rows, rig.app.regions());
    let outer = help::place(laid.size(), rig.app.regions(), REFERENCE_SIZE);
    let mut rects = Place { outer, sub: None }.rows(&laid);
    rects.truncate(help::SWITCH_ROWS);
    rects
}

/// The open Help menu's rect as its layer lays it out now (`help::place`: the outer rect [`rows`]
/// lays its rows in).
fn menu_rect(rig: &Rig) -> Rectangle {
    let rows = menu_rows(rig);
    let laid = Laid::on(&rows, rig.app.regions());
    help::place(laid.size(), rig.app.regions(), REFERENCE_SIZE)
}

/// The centre of `switch`'s row of the open Help menu: the row whose command is that switch
/// (the rows' order is `help::ORDER`, not `DisplaySwitch::ALL`), its rect through
/// the layout ([`rows`]).
pub(crate) fn row(rig: &Rig, switch: DisplaySwitch) -> (f32, f32) {
    let wanted = Some(crate::menus::context::Command::Switch(switch));
    let shown = menu_rows(rig);
    let i = shown.iter().position(|r| r.command() == wanted);
    let r = rows(rig)[i.expect("a row per switch")];
    (r.center_x(), r.center_y())
}

/// The centre of the `?` item's press area in `rig`'s regions (`bar::layout::help_rect`): where a
/// test on the product rig presses it ([`HELP`] at the reference).
fn help_at(rig: &Rig) -> (f32, f32) {
    let r = crate::bar::layout::help_rect(rig.app.regions(), REFERENCE_SIZE);
    (r.center_x(), r.center_y())
}

/// [`open_help`] with the press at `at` (the product rig's [`help_at`]).
pub(crate) fn open_help_at(rig: &mut Rig, at: (f32, f32)) {
    rig.move_to(at.0, at.1);
    rig.press();
    assert!(is_help(open(rig)), "open on the press");
    rig.release();
    assert!(is_help(open(rig)), "its release chooses nothing");
}

/// A click on `switch`'s row of the open Help menu.
pub(crate) fn click_row(rig: &mut Rig, switch: DisplaySwitch) {
    let (x, y) = row(rig, switch);
    rig.move_to(x, y);
    rig.press();
    rig.release();
}

/// Every switch on (traced: all checked in a fresh instance).
pub(crate) const ON: DisplaySwitches = DisplaySwitches {
    auto_range: true,
    previews: true,
    param_box: true,
    hints: true,
    readout: true,
};

// INFERRED: the menu opens on the
// press on Help (as the traced range button) with the item drawn pressed; the opening press's
// release chooses nothing, also on a row; a second press on Help leaves it open. No parameter, no
// host call, no undo state.
#[test]
fn help_opens_on_the_press_and_its_release_chooses_nothing() {
    let mut rig = Rig::product();
    let on_help = help_at(&rig);
    // d2: the item at rest first — the pointer off every bar item, the menu closed.
    let rest = rig.frame();
    rig.move_to(on_help.0, on_help.1);
    let before = rig.frame();
    rig.press();
    assert!(
        matches!(open(&rig), Some(Target::Help(Some(_)))),
        "the product's, with its lists"
    );
    assert!(rig.app.bar_state().help_open, "the item shows pressed");
    // Held from the press onto the Previews row and released there: nothing chosen.
    let (x, y) = row(&rig, DisplaySwitch::Previews);
    rig.move_to(x, y);
    rig.release();
    assert!(is_help(open(&rig)), "still open");
    assert_eq!(rig.app.state().switches, ON);
    let with_menu = rig.frame();
    // Each row of the menu's switch wells is drawn; their union's 1000 px and the open
    // backing's corner pixel are `the_open_help_backing_reaches_its_corner_through_the_app`'s.
    let laid_rows = rows(&rig);
    assert_eq!(laid_rows.len(), 6, "Hints, a separator, four switches");
    for (i, &r) in laid_rows.iter().enumerate() {
        let drawn = differing_in(&before, &with_menu, r);
        assert!(drawn >= 20, "row {i} is drawn: {drawn} px");
    }
    // The open item is drawn unlike its rest, off the menu's rect.
    let help = crate::bar::layout::help_rect(rig.app.regions(), REFERENCE_SIZE);
    let menu = menu_rect(&rig);
    let opened = pixels_of(help)
        .filter(|&p| !holds(menu, p) && rgb(&rest, p) != rgb(&with_menu, p))
        .count();
    assert!(opened >= 1, "the item shows open: {opened} px");
    let serial = rig.app.context_menu().current().map(|o| o.serial);
    rig.move_to(on_help.0, on_help.1);
    rig.press();
    rig.release();
    assert!(is_help(open(&rig)), "a second press leaves it open");
    assert_ne!(rig.app.context_menu().current().map(|o| o.serial), serial);
    assert!(rig.mock.calls().is_empty() && undo_depth(&rig) == 0);
}

// L-d2 (design): with the Help menu open on the press and held onto the
// Previews row, the rows' union differs from the frame before the press over more than 1000 px,
// and the open backing reaches inside its rounded top-left corner. The setup is the function
// test's (`help_opens_on_the_press_and_its_release_chooses_nothing`).
#[test]
fn the_open_help_backing_reaches_its_corner_through_the_app() {
    let mut rig = Rig::product();
    let on_help = help_at(&rig);
    rig.move_to(on_help.0, on_help.1);
    let before = rig.frame();
    rig.press();
    let (x, y) = row(&rig, DisplaySwitch::Previews);
    rig.move_to(x, y);
    rig.release();
    assert!(is_help(open(&rig)), "still open");
    let with_menu = rig.frame();
    let [r0, .., r2] = rows(&rig)[..] else {
        panic!("the switch wells' rows")
    };
    let in_rows = |(x, y): Px| {
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        (r0.x..r0.x + r0.width).contains(&x) && (r0.y..r2.y + r2.height).contains(&y)
    };
    let all = (0..H).flat_map(|y| (0..W).map(move |x| (x, y)));
    let drawn = all.filter(|&p| in_rows(p) && rgb(&before, p) != rgb(&with_menu, p));
    assert!(drawn.count() > 1000, "the menu's rows are drawn");
    let help = crate::bar::layout::help_rect(rig.app.regions(), REFERENCE_SIZE);
    // Inside the backing's rounded top-left corner (r `BAR_ITEM_OPEN_RADIUS` 7;
    // the corner pixel itself lies outside the fill), above the glyph.
    let corner = (help.x as u32 + 7, help.y as u32 + 1);
    assert_ne!(
        rgb(&before, corner),
        rgb(&with_menu, corner),
        "the pressed backing"
    );
}

// INFERRED (the right-click menu's rule 5):
// Escape closes it and does nothing else: the frame is the one before it opened.
#[test]
fn escape_closes_the_help_menu_and_changes_nothing() {
    let mut rig = Rig::product();
    let on_help = help_at(&rig);
    rig.move_to(on_help.0, on_help.1);
    let before = rig.frame();
    open_help_at(&mut rig, on_help);
    key_press(&mut rig, iced::keyboard::key::Named::Escape);
    assert_eq!(open(&rig), None);
    assert_eq!(rig.app.state().switches, ON);
    assert_eq!(changed(&before, &rig.frame()), 0, "as before");
    assert!(rig.mock.calls().is_empty() && undo_depth(&rig) == 0);
}

// On screen: at
// (891, 389) the preview curve's rows (`hover_shows_the_preview_near_the_pointer`) show nothing of
// it with previews off, and again with them on; a click there still creates a band (INFERRED).
#[test]
fn previews_off_draws_no_preview_and_a_click_still_creates() {
    let mut rig = Rig::product();
    let on_help = help_at(&rig);
    let outside = rig.frame();
    open_help_at(&mut rig, on_help);
    click_row(&mut rig, DisplaySwitch::Previews);
    // 5 kHz on the −6.1 dB row ((891, 389) at the reference); columns around it.
    let (x, y) = rig.spot(5000.0, -6.1);
    let at = px((x, y)).0;
    rig.move_to(x, y);
    assert!(rig.app.state().hover.is_some_and(|h| h.preview.is_some()));
    let off = rig.frame();
    let pointer = (f64::from(x), f64::from(y));
    let cols = [-20, -10, 0, 10, 20, 40].map(|d: i32| {
        let c = at.saturating_add_signed(d);
        (c, preview_row(&rig, pointer, c))
    });
    let near = |frame: &[u8], (c, r): (u32, u32)| {
        (r - 2..=r + 2)
            .map(|y| luma_change(&outside, frame, (c, y)))
            .fold(0.0, f64::max)
    };
    // The minor grid lines within the near tint's reach of the pointer, each grown by 1 px, are
    // left out: the tint brightens them, previews on or off
    // (`near_tint_column`).
    let layout = rig.layout();
    let on_a_line = |c: u32| near_tint_column(&layout, x, c);
    for col in cols.into_iter().filter(|&(c, _)| !on_a_line(c)) {
        assert_eq!(near(&off, col), 0.0, "column {col:?}: no preview drawn");
    }
    open_help_at(&mut rig, on_help);
    click_row(&mut rig, DisplaySwitch::Previews);
    rig.move_to(x, y);
    let on = rig.frame();
    for col in cols.into_iter().filter(|&(c, _)| c != at) {
        assert!(near(&on, col) > 0.0, "column {col:?}: the preview is back");
    }
    open_help_at(&mut rig, on_help);
    click_row(&mut rig, DisplaySwitch::Previews);
    click_at(&mut rig, x, y);
    assert_eq!(rig.app.state().used_bands().len(), 1, "a click creates");
}

/// L-b2-8: the look part of `previews_off_draws_no_preview_and_a_click_still_creates`
/// (same setup to the switch back on): the preview is back at its strength, ≥ 18 in its columns.
#[test]
fn preview_back_at_18_after_the_switch_through_the_app() {
    let mut rig = Rig::product();
    let on_help = help_at(&rig);
    let outside = rig.frame();
    open_help_at(&mut rig, on_help);
    click_row(&mut rig, DisplaySwitch::Previews);
    // 5 kHz on the −6.1 dB row ((891, 389) at the reference); columns around it.
    let (x, y) = rig.spot(5000.0, -6.1);
    let at = px((x, y)).0;
    rig.move_to(x, y);
    assert!(rig.app.state().hover.is_some_and(|h| h.preview.is_some()));
    // The switched-off frame the function test reads (`Rig::frame` publishes nothing).
    let _ = rig.frame();
    let pointer = (f64::from(x), f64::from(y));
    let cols = [-20, -10, 0, 10, 20, 40].map(|d: i32| {
        let c = at.saturating_add_signed(d);
        (c, preview_row(&rig, pointer, c))
    });
    let near = |frame: &[u8], (c, r): (u32, u32)| {
        (r - 2..=r + 2)
            .map(|y| luma_change(&outside, frame, (c, y)))
            .fold(0.0, f64::max)
    };
    open_help_at(&mut rig, on_help);
    click_row(&mut rig, DisplaySwitch::Previews);
    rig.move_to(x, y);
    let on = rig.frame();
    for col in cols.into_iter().filter(|&(c, _)| c != at) {
        assert!(
            near(&on, col) >= 18.0,
            "column {col:?}: the preview is back"
        );
    }
}

// On screen: the box showing on a hovered
// dot disappears when the switch goes off and comes back, the same pixels, when it goes on.
#[test]
fn the_box_off_hides_it_and_on_brings_it_back() {
    let (mut rig, _, at) = rig_with_bell_by(Rig::product_with, 0.0);
    let toggle = |rig: &mut Rig| {
        rig.app.update(Message::OpenHelp);
        let serial = rig.app.context_menu().current().map(|o| o.serial);
        let command = crate::menus::context::Command::Switch(DisplaySwitch::ParamBox);
        let event = crate::menus::context::Event::Choose(serial.expect("open"), command);
        rig.app.update(Message::ContextMenu(event));
    };
    rig.move_to(at.0, at.1);
    assert!(rig.app.param_display().is_some(), "the box shows");
    let with_box = rig.frame();
    toggle(&mut rig);
    assert!(rig.app.param_display().is_none(), "gone at once");
    let without = rig.frame();
    assert!(changed(&with_box, &without) > 500, "the box's pixels");
    toggle(&mut rig);
    assert!(rig.app.param_display().is_some());
    assert_eq!(changed(&with_box, &rig.frame()), 0, "back as it was");
}

// ---- A press outside the open help menu ------------------------------------------

/// What a run leaves: every used band with its parameters, the selection, the undo states.
pub(crate) fn outcome(rig: &Rig) -> (Vec<(BandId, BandParams)>, Vec<BandId>, usize) {
    let state = rig.app.state();
    let bands = (state.used_bands().into_iter())
        .map(|id| (id, state.snapshot.band(id).params))
        .collect();
    (bands, state.selection.bands().to_vec(), undo_depth(rig))
}

/// Whether two presses `took` apart pair by time.
pub(crate) fn pairs_in_time(took: Duration) -> bool {
    took.as_secs_f64() * 1000.0 < DOUBLE_CLICK_MS
}

// ---- The closing press acts as with no menu -------
// Each case runs with the menu open and as its no-menu control, on the reference layout, and the
// two outcomes are compared, then pinned at the measured read-back values.

/// Neither light menu open.
pub(crate) fn closed(rig: &Rig) -> bool {
    open(rig).is_none() && !rig.app.range_menu().is_open()
}

/// The harness's held press (press, 0.2 s, release), the pointer moved to `at` first;
/// checks every menu closed on the press.
pub(crate) fn held_click_at(rig: &mut Rig, at: (f32, f32)) {
    rig.move_to(at.0, at.1);
    rig.press();
    assert!(closed(rig), "closed on the press");
    std::thread::sleep(Duration::from_millis(200));
    rig.release();
}

/// Two clicks 0.08 s apart at `at` (the traced double click); checks every menu closed on
/// the first press and the presses pairing by time.
pub(crate) fn double_click_at(rig: &mut Rig, at: (f32, f32)) {
    rig.move_to(at.0, at.1);
    let start = Instant::now();
    rig.press();
    assert!(closed(rig), "closed on the first press");
    rig.release();
    std::thread::sleep(Duration::from_millis(80).saturating_sub(start.elapsed()));
    let took = start.elapsed();
    rig.press();
    rig.release();
    assert!(pairs_in_time(took), "{took:?}");
}

/// What [`outcome`] gives.
pub(crate) type Outcome = (Vec<(BandId, BandParams)>, Vec<BandId>, usize);

// ---- Every light menu's closing press ----
// The traced closing press: with the Resize menu, a band's menu or the
// background menu open, a held press on the empty display (400, 300) closes the menu and acts as
// with no menu — each shot = the no-menu control's. Each case runs with the menu open by a real click
// and as its no-menu control on the reference layout (B1 Bell 1 kHz 0 dB Q 1, dot (664, 276)),
// comparing bands, selection, undo depth and the host calls.

// ---- task WINDOW-SIZE-IN-HELP B2: the rule on the whole `?` path (review B2-2) --
// The product's `?` has `Window size ▸`; with its size list open, and with the scaling list open
// too, the closing press is the display's own as with `?` alone (the shield's delivered set for the
// whole Help target; INFERRED with the submenus open, the approach note's F6). Each case runs with
// the path open and as its no-menu control on the product, and the outcomes are compared. Every
// point is found through the rig's layout.

/// How far the `?` path is open before the closing press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Depth {
    /// The control: no menu.
    NoMenu,
    /// `?` and its size list.
    Sizes,
    /// `?`, its size list and the scaling list.
    Steps,
}

/// The product rig with B1 Bell 1 kHz 0 dB Q 1 (the traced set: the overall curve flat at 0 dB) and,
/// if `two`, B2 Bell 300 Hz +6 dB Q 1 (its area left of every box of the path); nothing selected.
fn path_rig(two: bool) -> Rig {
    let mut snapshot = EqSnapshot::default();
    let (used, solo) = (true, false);
    snapshot.bands[0] = BandSlot {
        used,
        params: BandParams::default(),
        solo,
    };
    if two {
        let params = BandParams {
            freq_hz: 300.0,
            gain_db: 6.0,
            ..BandParams::default()
        };
        snapshot.bands[1] = BandSlot { used, params, solo };
    }
    Rig::product_with(snapshot)
}

/// Opens the `?` path to `depth` on `rig` by a click on `?` and the pointer onto `Window size` (and
/// the size list's `Scaling`); if `check`, each box is checked drawn (≥ 1000 px of its rect differ
/// from the frame before it opened). Returns the open boxes' rects.
fn open_path(rig: &mut Rig, depth: Depth, check: bool) -> Vec<Rectangle> {
    use crate::menus::context::{items, place_in_app, third_of};
    if depth == Depth::NoMenu {
        return Vec::new();
    }
    open_help_at(rig, help_at(rig));
    let target = open(rig).expect("open");
    let rows = items::rows(rig.app.state(), target);
    let laid = Laid::on(&rows, rig.app.regions());
    let parent = |rows: &[crate::menus::context::Row]| {
        rows.iter().position(|r| r.submenu().is_some()).expect("▸")
    };
    let w = parent(&rows);
    let place = place_in_app(&rig.app, &laid, Some(w), REFERENCE_SIZE);
    let s = parent(rows[w].submenu().expect("the size list"));
    let (_, list) = place.sub.expect("the size list's rect");
    let third = third_of(place, &laid, s, REFERENCE_SIZE).expect("the scaling list's rect");
    let mut steps = vec![(place.rows(&laid)[w], list)];
    if depth == Depth::Steps {
        steps.push((place.sub_rows(&laid)[s], third));
    }
    let mut boxes = vec![place.outer];
    for (row, opened) in steps {
        let before = check.then(|| rig.frame());
        rig.move_to(row.center_x(), row.center_y());
        if let Some(before) = before {
            let drawn = differing_in(&before, &rig.frame(), opened);
            assert!(drawn >= 1000, "{depth:?}: {opened:?} drawn ({drawn} px)");
        }
        boxes.push(opened);
    }
    boxes
}

/// `gesture` on [`path_rig`] (`two`), B1 selected by its dot first if `selected`, with the path
/// open to `depth` before it; asserts `at` clear of every open box; the outcome.
fn path_case(
    depth: Depth,
    (two, selected): (bool, bool),
    at: Point,
    gesture: impl Fn(&mut Rig),
) -> Outcome {
    let mut rig = path_rig(two);
    if selected {
        let b1 = rig.app.state().used_bands()[0];
        let (x, y) = rig.centre(&rig.app.state().snapshot.band(b1).params);
        click_at(&mut rig, x as f32 + 0.5, y as f32 + 0.5);
        assert_eq!(rig.app.state().selection.bands(), [b1], "B1 selected");
        past_double_click_window();
    }
    let boxes = open_path(&mut rig, depth, true);
    let clear = boxes.iter().all(|b| !b.contains(at));
    assert!(clear, "{depth:?}: {at:?} clear of {boxes:?}");
    gesture(&mut rig);
    assert!(closed(&rig), "{depth:?}: closed");
    rig.mock.assert_bracketed();
    outcome(&rig)
}

/// [`path_case`] at `depth` and as its no-menu control: the two outcomes equal; it.
fn path_as_the_control(
    depth: Depth,
    rig: (bool, bool),
    at: Point,
    gesture: impl Fn(&mut Rig),
) -> Outcome {
    let got = path_case(depth, rig, at, &gesture);
    let control = path_case(Depth::NoMenu, rig, at, &gesture);
    assert_eq!(got, control, "{depth:?}: as with no menu open");
    got
}

/// The empty display 24 px below the flat overall curve at 100 Hz (in the clear band, as
/// the traced (400, 300) on the reference: a click there creates nothing) and that curve point.
fn path_points() -> (Point, Point) {
    let rig = path_rig(false);
    let target = |(x, y): (f32, f32)| {
        let p = crate::graph::geometry::Point::new(f64::from(x), f64::from(y));
        crate::graph::interaction::hit::hit(rig.app.state(), &rig.layout(), p)
    };
    let curve = rig.spot(100.0, 0.0);
    let empty = (curve.0, curve.1 + 24.0);
    assert_eq!(target(empty), Background);
    assert_eq!(target(curve), CompositeCurve);
    (Point::new(empty.0, empty.1), Point::new(curve.0, curve.1))
}

/// Review B2-2 at `depth`: B1 selected, a held click on the empty display closes the path on the
/// press and deselects B1 on its release; a double click there creates a band in its second press
/// (the closing press was its first); B1 selected, a held click on the curve deselects it — each
/// as with no menu open, nothing else.
fn display_presses_go_on(depth: Depth) {
    let (empty, curve) = path_points();
    let held = |at: Point| move |rig: &mut Rig| held_click_at(rig, (at.x, at.y));
    let (bands, selection, undo) = path_as_the_control(depth, (false, true), empty, held(empty));
    assert_eq!(
        (bands.len(), selection.len(), undo),
        (1, 0, 0),
        "deselected"
    );
    let double = |rig: &mut Rig| double_click_at(rig, (empty.x, empty.y));
    let (bands, _, undo) = path_as_the_control(depth, (false, false), empty, double);
    assert_eq!((bands.len(), undo), (2, 1), "created by the double click");
    let (bands, selection, _) = path_as_the_control(depth, (false, true), curve, held(curve));
    assert_eq!(
        (bands.len(), selection.len()),
        (1, 0),
        "deselected from the curve"
    );
}

#[test]
fn a_press_on_the_display_closing_the_help_size_list_goes_on() {
    display_presses_go_on(Depth::Sizes);
}

#[test]
fn a_press_on_the_display_closing_the_help_scaling_list_goes_on() {
    display_presses_go_on(Depth::Steps);
}

// Review B2-2, the dot case (`help.rs`'s rule, measured for `?` alone): with the size list open and
// with the scaling list open, a held click on B1's dot closes the path and selects B1, as with no
// menu open.
#[test]
fn a_press_on_a_dot_closing_the_help_path_selects_it() {
    let rig = path_rig(false);
    let (x, y) = rig.centre(&rig.only());
    let dot = Point::new(x as f32 + 0.5, y as f32 + 0.5);
    for depth in [Depth::Sizes, Depth::Steps] {
        let click = |rig: &mut Rig| held_click_at(rig, (dot.x, dot.y));
        let (bands, selection, undo) = path_as_the_control(depth, (false, false), dot, click);
        assert_eq!(
            (selection, undo),
            (vec![bands[0].0], 0),
            "{depth:?}: B1 selected"
        );
    }
}

// Review B2-2, the area case (the "Area press: kept shielded", traced): with
// the path open a held click in B2's coloured area, 40 px below its dot, only closes it: nothing
// selected, created or changed.
#[test]
fn a_press_in_a_bands_area_closing_the_help_path_only_closes() {
    let rig = path_rig(true);
    let b2 = rig.app.state().used_bands()[1];
    let (x, y) = rig.centre(&rig.app.state().snapshot.band(b2).params);
    let at = Point::new(x as f32 + 0.5, y as f32 + 40.5);
    let p = crate::graph::geometry::Point::new(f64::from(at.x), f64::from(at.y));
    let target = crate::graph::interaction::hit::hit(rig.app.state(), &rig.layout(), p);
    assert_eq!(target, crate::graph::interaction::Target::Area(b2));
    let before = outcome(&rig);
    for depth in [Depth::Sizes, Depth::Steps] {
        let click = |rig: &mut Rig| held_click_at(rig, (at.x, at.y));
        assert_eq!(
            path_case(depth, (true, false), at, click),
            before,
            "{depth:?}"
        );
    }
}

// Review B2-2 (`range::take_closing_press`; the review condition 1): the press
// closing the path starts a new pair — a click on the empty display, the path opened, a press
// there within the double-click time of the first: a single press, no band.
#[test]
fn the_help_paths_closing_press_starts_a_new_pair() {
    let (empty, _) = path_points();
    for depth in [Depth::Sizes, Depth::Steps] {
        let mut rig = path_rig(false);
        rig.move_to(empty.x, empty.y);
        let start = Instant::now();
        rig.press();
        rig.release();
        assert_eq!(
            rig.app.state().used_bands().len(),
            1,
            "{depth:?}: the click, none"
        );
        open_path(&mut rig, depth, false);
        rig.move_to(empty.x, empty.y);
        rig.press();
        let took = start.elapsed();
        assert!(
            pairs_in_time(took),
            "{depth:?}: within the window: {took:?}"
        );
        assert!(closed(&rig), "{depth:?}: closed");
        assert_eq!(rig.app.state().used_bands().len(), 1, "{depth:?}: no band");
        rig.release();
        assert_eq!(
            rig.app.state().used_bands().len(),
            1,
            "{depth:?}: nor after"
        );
    }
}
