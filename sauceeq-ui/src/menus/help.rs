//! The top bar's Help menu: five switches,
//! each a row with a check while it is on — the help hints, the floating parameter box, the
//! frequency readout at the pointer, the hover's creation previews, the display range expanding
//! while a dot is dragged ([`DisplaySwitch`]). All on in a new instance; saved with the project
//! through the backend
//! ([`ParamBackend::display_switches`](crate::backend::ParamBackend::display_switches)), never a
//! host parameter or an undo state. Each switch's effect is gated at one place: `SauceApp`'s
//! `hint_target` (hints), `param_display::model` (the box), `graph::display_of` (previews, and
//! the readout, with the bars' grip told no plate: `readout_plate_over_grip`), `SauceApp`'s
//! `refresh_drawn_range` (auto range).
//!
//! **Routing.** The menu is the right-click menu's third target ([`Target::Help`]): it is drawn,
//! routed and shielded by that layer (`crate::menus::context`, its rules 2 and 4 – 8 and its
//! [`Shield`](super::range::Shield)), and the app's one [`ContextMenu`] field holds it, so it is
//! never open together with the band or background menu, and opening it closes the range
//! drop-down and the shape / slope menu. What is its own:
//! - A left press on the bar's Help item opens it, on the press (`crate::bar`'s `Routed::help`;
//!   `Message::OpenHelp`); while it is open the item is drawn pressed (`BarState::help_open`).
//! - It hangs under the Help item on the reference; on the product its right edge is W − 4 and its
//!   top row 27, under the bar ([`place`]); kept in the window.
//! - A click (left press and release on one row) toggles that row's switch and closes the menu.
//! - On the product the third well's first row, `Window size ▸`, opens the window size list as its submenu, beside the menu to its left,
//!   and the list's `Scaling ▸` the scaling list further left; the menu stays open under both. A
//!   size or a step chosen there does what it does from the grip (`menus::window_size`). The
//!   window and the monitor are asked when the menu opens ([`Target::Help`]'s lists). Every rule
//!   of this list holds for the whole path, the next rule included.
//! - On the product the third well's last row, `Analyzer colours ▸` (after `Window size ▸`),
//!   opens the analyzer colours list as its submenu, beside the menu to its left, its first row
//!   level with its own (`context::items::analyzer_colours_rows`: `Grey`, `Two-tone`, `Prism`,
//!   `Heat`, the style in force checked). A click on a style draws the spectrum in it at once in
//!   every window on the kept settings' holder, keeps it on the machine
//!   (`settings::KeptHolder::set_analyzer_colours`) and closes the menu; no host parameter, no
//!   undo state, not in the session or a preset.
//! - On the product the last row, `About SauceEQ`, in its own group after a separator,
//!   opens the about view (`crate::about`) as every row acts: a click on it, the menu closed.
//! - A left press on the empty display or the overall curve that closes it goes on to the display,
//!   which does with it, its moves and its release what it does with no menu open: a click
//!   creates or deselects, a drag lassos or creates and drags a band, and it is a double click's
//!   first press (the shield's delivered set, `range::DELIVERED`). It
//!   starts a new pair (`range::take_closing_press`). Elsewhere off a dot it only closes the menu.
//!   The same holds for every light menu, so the
//!   size list does it from the grip as from here.
//!
//! The look, place, row names and order are SauceEQ's own: the names below, the
//! light menu's box (`widgets::menu`), [`DROP_PX`].
// The measured Help menu
// lists three switches (parameter display, sketch, auto-expand range),
// each checked in a fresh instance; none of the "off" states and none of the menu's routing is
// captured.
// INFERRED: the menu opens on the press on Help, as the range drop-down's button,
// and the item shows pressed while it is open; a click on a row toggles it and
// closes the menu; Escape, the window losing focus and a press outside close it and do nothing
// else beyond the right-click menu's rule 5 (a press on a dot still selects that band, a right
// press on the display opens the right-click menu there; on the box, the scale, a band's area or
// the meter it only closes); a second press on Help leaves it open (as the range button:
// the press closes it and the bar opens it again); the opening press's release chooses nothing
// (the right-click menu's rule 2 for a left press that went past it, ⌄'s); the switches are per
// instance and saved with the project (global preferences are possible — unmeasured).
// VERIFIED (by pointer traces): a press outside the open menu closes it and
// acts in that press — on the range button the list opens, on a dot the band is selected or
// dragged; on the empty display or the overall curve it does exactly what it does with no menu
// (a held click deselects or creates; a lasso; a curve drag; a double click).
// The double click on the zoomed scale (the full view in 2 traces of 10)
// is not decided; the press there only closes the menu (the view kept).

use iced::{Point, Rectangle, Size};

use super::context::{Command, Row};
use super::window_size::Lists;
use crate::backend::{DisplaySwitch, DisplaySwitches};
use crate::bar::layout;
use crate::graph::draw::analyzer::AnalyzerStyle;
use crate::regions::{HelpMenuPlace, Regions};
use crate::widgets::menu as light;

/// The menu's top edge this many px below the Help item's hit rectangle (SauceEQ's own layout).
pub const DROP_PX: f32 = 2.0;

const _: () = assert!(DROP_PX >= 0.0);

/// The product's third well's last row: it opens the analyzer colours list
/// ([`analyzer_colours_row`]).
pub const ANALYZER_COLOURS: &str = "Analyzer colours";

/// The product's last row, in its own group: it opens the about view
/// ([`Command::About`]).
pub const ABOUT: &str = "About SauceEQ";

/// A row's label: SauceEQ's own wording.
#[must_use]
pub const fn label(switch: DisplaySwitch) -> &'static str {
    match switch {
        DisplaySwitch::AutoRange => "Auto-expand range",
        DisplaySwitch::Previews => "New-band preview",
        DisplaySwitch::ParamBox => "Hover box",
        DisplaySwitch::Hints => "Hints",
        DisplaySwitch::Readout => "Frequency readout",
    }
}

/// The menu's switch wells top to bottom, on both layouts (the menu's full form): `Hints` alone, then
/// `Hover box`, `Frequency readout`, `New-band preview`, `Auto-expand range`; a separator between
/// them. The order is placement, the look's; what each row toggles is its [`DisplaySwitch`],
/// whatever its place. [`DisplaySwitch::ALL`] keeps its own order (the backend's save and load
/// walk it).
pub const WELLS: [&[DisplaySwitch]; 2] = [
    &[DisplaySwitch::Hints],
    &[
        DisplaySwitch::ParamBox,
        DisplaySwitch::Readout,
        DisplaySwitch::Previews,
        DisplaySwitch::AutoRange,
    ],
];

/// The menu's switches top to bottom ([`WELLS`] in their order, separators left out).
pub const ORDER: [DisplaySwitch; 5] = [
    DisplaySwitch::Hints,
    DisplaySwitch::ParamBox,
    DisplaySwitch::Readout,
    DisplaySwitch::Previews,
    DisplaySwitch::AutoRange,
];

/// The rows the switch wells take at the top of [`rows`], separators counted: the switches and
/// the separator between their wells. The product's other wells follow them.
pub const SWITCH_ROWS: usize = ORDER.len() + WELLS.len() - 1;

/// The row of `switch` in [`rows`], separators counted (its place in [`WELLS`]).
#[must_use]
pub fn row_of(switch: DisplaySwitch) -> usize {
    let mut row = 0;
    for well in WELLS {
        if let Some(i) = well.iter().position(|&s| s == switch) {
            return row + i;
        }
        row += well.len() + 1;
    }
    // `WELLS` holds every switch once (`rows_check_the_switches_that_are_on`), so it is found.
    0
}

/// [`rows_checking`] as a new instance shows them: Grey, the default style, checked in the
/// analyzer colours list.
#[must_use]
pub fn rows(switches: DisplaySwitches, lists: Option<&Lists>) -> Vec<Row> {
    rows_checking(switches, lists, AnalyzerStyle::default())
}

/// The `?` menu's `Analyzer colours ▸` row: the analyzer colours list as its submenu, `style`
/// checked.
#[must_use]
pub fn analyzer_colours_row(style: AnalyzerStyle) -> Row {
    Row::Submenu {
        label: ANALYZER_COLOURS.to_owned(),
        rows: super::context::items::analyzer_colours_rows(style),
    }
}

/// The menu's rows top to bottom, by the menu's wells in their order, a separator between wells:
/// the two switch wells ([`WELLS`]), each switch checked while it is on in `switches`; then, with
/// `lists` (the product's menu, [`has_window_size`]), the third well — `Window size ▸` opening
/// the size list as its submenu (`window_size::help_row`), then `Analyzer colours ▸` opening the
/// analyzer colours list with `style` checked ([`analyzer_colours_row`]) — and the last well,
/// [`ABOUT`] (`About SauceEQ` the last row, in its own group): the full menu's eight rows in four
/// wells. The rows' tops and the menu's height follow from the rows present (the light menu's
/// layout), never from a figure here.
#[must_use]
pub fn rows_checking(
    switches: DisplaySwitches,
    lists: Option<&Lists>,
    style: AnalyzerStyle,
) -> Vec<Row> {
    let row = |&switch: &DisplaySwitch| Row::Action {
        label: label(switch).to_owned(),
        command: Command::Switch(switch),
        enabled: true,
        checked: switches.get(switch),
    };
    let mut rows: Vec<Row> = Vec::new();
    for (i, well) in WELLS.iter().enumerate() {
        if i > 0 {
            rows.push(Row::Separator);
        }
        rows.extend(well.iter().map(row));
    }
    if let Some(lists) = lists {
        rows.push(Row::Separator);
        rows.push(super::window_size::help_row(lists));
        rows.push(analyzer_colours_row(style));
        rows.push(Row::Separator);
        rows.push(Row::Action {
            label: ABOUT.to_owned(),
            command: Command::About,
            enabled: true,
            checked: false,
        });
    }
    rows
}

/// The about view's shield (`crate::about`): the light menus' [`Shield`](super::range::Shield)
/// over `eq` on `regions` with the parameter box `shown`, armed by the about layer's `passed`
/// for each press outside the view that closed it, so that press goes on as one outside an open
/// light menu does (`range::DELIVERED`, `range::take_closing_press`).
#[must_use]
pub fn about_shield<'a>(
    eq: &'a crate::model::EqState,
    regions: &'static Regions,
    shown: Option<crate::param_display::Model>,
    passed: std::rc::Rc<std::cell::Cell<bool>>,
) -> iced::Element<'a, crate::app::Message> {
    iced::Element::new(super::range::Shield::new(eq, regions, shown, passed))
}

/// Whether the `?` menu of `regions` has the `Window size ▸` row: the product's, which hangs at
/// the window's right edge ([`HelpMenuPlace::RightEdge`]). The reference's keeps
/// two switch wells (test equipment).
#[must_use]
pub fn has_window_size(regions: &Regions) -> bool {
    matches!(regions.help_menu, HelpMenuPlace::RightEdge { .. })
}

/// The Help item's hit rectangle of `regions` in a `window` window, [`DROP_PX`] taller: the
/// outline the menu hangs from.
#[must_use]
pub fn anchor(regions: &Regions, window: Size) -> Rectangle {
    let item = layout::help_rect(regions, window);
    Rectangle {
        height: item.height + DROP_PX,
        ..item
    }
}

/// The product's menu: its right edge this many px from the window's right edge ("right
/// edge at W − 4"; `Regions::PRODUCT.help_menu`).
pub const RIGHT_INSET_PX: f32 = 4.0;
/// The product's menu: its top row ("top y 27 (2 px under the bar)").
pub const TOP_PX: f32 = 27.0;

const _: () = assert!(RIGHT_INSET_PX == 4.0 && TOP_PX == 27.0);

/// The menu's outer rect for a box of `size` in a `window` window on `regions`, by the layout's
/// [`HelpMenuPlace`]: `RightEdge` (the product) its right edge
/// `right_inset` px from the window's and its top on row `top`, whatever its size, then kept
/// ≥ 4 px inside the window (1039 … 1182 × 27 … 83 for today's 144 × 57 at 1187 × 712,
/// 772 … 915 at W 920); `UnderItem` (the reference) its top-left under the Help item's left edge
/// ([`anchor`]), flipped or shifted to stay in the window (`widgets::menu::anchored_below`). The
/// menu opens on the press on the Help item's press rect either way.
#[must_use]
pub fn place(size: Size, regions: &Regions, window: Size) -> Rectangle {
    match regions.help_menu {
        HelpMenuPlace::UnderItem => light::anchored_below(anchor(regions, window), size, window),
        HelpMenuPlace::RightEdge { right_inset, top } => {
            let x = window.width.round() - right_inset - size.width;
            crate::bar::hint::keep_inside(Rectangle::new(Point::new(x, top), size), window)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The product's menu ends with a separator and `About SauceEQ`,
    /// enabled, unchecked, choosing [`Command::About`]; the reference's switch wells have none.
    #[test]
    fn the_products_last_row_is_about() {
        let product = rows(DisplaySwitches::default(), Some(&Lists::fresh()));
        let n = product.len();
        assert_eq!(product[n - 2], Row::Separator);
        assert_eq!(
            product[n - 1],
            Row::Action {
                label: "About SauceEQ".to_owned(),
                command: Command::About,
                enabled: true,
                checked: false,
            }
        );
        let reference = rows(DisplaySwitches::default(), None);
        assert!(
            reference
                .iter()
                .all(|r| r.command() != Some(Command::About))
        );
    }

    /// A switch row's (command, checked); `None` for a separator.
    fn seen(rows: &[Row]) -> Vec<Option<(Command, bool)>> {
        rows.iter()
            .map(|r| match r {
                Row::Action {
                    command, checked, ..
                } => Some((*command, *checked)),
                Row::Separator => None,
                _ => panic!("only actions and separators: {r:?}"),
            })
            .collect()
    }

    /// Without the product's lists (the full menu's first two wells): `Hints`, a separator, then
    /// `Hover box`, `Frequency readout`, `New-band preview`, `Auto-expand range`; each checked
    /// exactly while its switch is on, each choosing that switch; every switch of `ALL` has
    /// exactly one row, found by [`row_of`].
    #[test]
    fn rows_check_the_switches_that_are_on() {
        use DisplaySwitch::{AutoRange, Hints, ParamBox, Previews, Readout};
        let on = DisplaySwitches::default();
        assert!(on.hints && on.readout, "both new switches on by default");
        for off in [Previews, Hints, Readout] {
            let switches = on.with(off, false);
            let rows = rows(switches, None);
            let want = [
                Some((Command::Switch(Hints), off != Hints)),
                None,
                Some((Command::Switch(ParamBox), true)),
                Some((Command::Switch(Readout), off != Readout)),
                Some((Command::Switch(Previews), off != Previews)),
                Some((Command::Switch(AutoRange), true)),
            ];
            assert_eq!(seen(&rows), want, "{off:?} off");
            assert_eq!(rows.len(), SWITCH_ROWS);
        }
        let rows = rows(on, None);
        let labels: Vec<_> = rows.iter().map(Row::label).collect();
        let want = [
            Some("Hints"),
            None,
            Some("Hover box"),
            Some("Frequency readout"),
            Some("New-band preview"),
            Some("Auto-expand range"),
        ];
        assert_eq!(labels, want);
        for &switch in DisplaySwitch::ALL {
            let n = ORDER.iter().filter(|&&s| s == switch).count();
            assert_eq!(n, 1, "{switch:?}: one row");
            let n: usize = WELLS
                .iter()
                .map(|w| w.iter().filter(|&&s| s == switch).count())
                .sum();
            assert_eq!(n, 1, "{switch:?}: in one well");
            assert_eq!(
                rows[row_of(switch)].command(),
                Some(Command::Switch(switch))
            );
        }
        assert_eq!(
            [Hints, ParamBox, Readout, Previews, AutoRange].map(row_of),
            [0, 2, 3, 4, 5]
        );
    }

    /// The product's menu, in its full form: eight rows in four wells, `Hints` · `Hover box`,
    /// `Frequency readout`, `New-band preview`, `Auto-expand range` · `Window size ▸`,
    /// `Analyzer colours ▸` · `About SauceEQ`, separators between; each switch checked while on.
    #[test]
    fn the_products_eight_rows_in_four_wells() {
        let switches = DisplaySwitches::default().with(DisplaySwitch::Hints, false);
        let rows = rows(switches, Some(&Lists::fresh()));
        let labels: Vec<_> = rows.iter().map(Row::label).collect();
        let want = [
            Some("Hints"),
            None,
            Some("Hover box"),
            Some("Frequency readout"),
            Some("New-band preview"),
            Some("Auto-expand range"),
            None,
            Some("Window size"),
            Some("Analyzer colours"),
            None,
            Some("About SauceEQ"),
        ];
        assert_eq!(labels, want);
        let n = rows.iter().filter(|r| !matches!(r, Row::Separator)).count();
        assert_eq!(n, 8, "eight rows");
        assert!(rows[7].submenu().is_some() && rows[8].submenu().is_some());
        let checked: Vec<bool> = rows[..SWITCH_ROWS]
            .iter()
            .filter_map(|r| match r {
                Row::Action { checked, .. } => Some(*checked),
                _ => None,
            })
            .collect();
        assert_eq!(checked, [false, true, true, true, true]);
    }
}
