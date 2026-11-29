//! The window size list and its scaling list.
//!
//! - **Rows** ([`rows`]): the four sizes ([`SIZES`], UI units; the current size
//!   checked), a separator, then `Scaling ▸` ([`SCALING`]) opening the scaling list: the eight
//!   absolute steps 100 … 300 % (`window::Step::ALL`), the system's own step marked with
//!   [`SYSTEM_TAG`], and a ninth row for a system scale that is none of the eight, in its order
//!   (`window::scaling_rows`). The current scaling is checked.
//! - **Greying**: a step is greyed when the window at it would not fit the usable
//!   area of the monitor (`window::fits`'s plain fit, and the 8192 px ceiling); a size row is
//!   greyed by the same fit at the current scaling ([`size_fits`]). The monitor's usable size is
//!   asked once, when the list opens ([`Lists::ask`]), never
//!   per frame. Unknown → nothing greyed but by the ceiling.
//! - **A choice** goes to the backend (the app's, `SauceApp`): a size row →
//!   `ParamBackend::choose_size` (the scaling kept, the UI size set), a step →
//!   `ParamBackend::choose_step` (the marked row sets the monitor's default). Either becomes the
//!   new-instance default (B2, rule 4). A greyed row takes nothing (the right-click layer's rule 2).
//!
//! **Routing.** The list is the right-click menu layer's fourth target
//! (`menus::context::Target::WindowSize`): drawn, routed and shielded by that layer, held in the
//! app's one `ContextMenu` field, so it is a menu like the others for every press elsewhere
//! (a press outside closes it and goes on). What is its own:
//! - A left press on the resize grip ([`on_grip`]) opens it **on the press**, at once
//!   (`bar`'s `Routed::grip`; `Message::OpenWindowSize`). Its release does not close it, on the
//!   grip or after a drag away (the layer's rule 2: the opening left press chooses nothing at its
//!   release). Escape closes it at once (rule 5). No time is added.
//! - It opens above the grip, its right edge [`GRIP_RIGHT_INSET`] px from the window's, its bottom
//!   [`GRIP_GAP`] px above the grip's top, kept inside the window ([`place`]); its
//!   scaling list opens to its left, upward (its last row level with `Scaling`).
//! - On the product the `?` menu has a `Window size ▸` row ([`help_row`]):
//!   the same rows as `?`'s submenu, beside `?` to its left (`?` stays
//!   open), the scaling list a submenu of that submenu continuing left, its first row level with
//!   `Scaling`. The lists are asked when `?` opens (`Target::Help`).
//!
//! The look is the layout's list form (the system's tag at the
//! row's end, [`split_tag`]); from the grip the scaling list opens upward, its last row
//! level with `Scaling` (`menus::context::place_of`). The words are the design's.
// SauceEQ's own rules: the plain fit of the
// greying rule is ours.
// Pointer traces: the list is open
// during the hold, before any release; a release does not close it; Escape does.

use iced::{Point, Rectangle, Size};

use super::context::{Command, Row};
use crate::backend::ParamBackend;
use crate::bar::layout::{Content, Icon};
use crate::regions::{Regions, WindowCorner};
use crate::window::{PhysicalSize, ScalingRow, UiSize, WindowState, scaling_rows};

/// The size rows, UI units, top to bottom: × 0.8, 1, 1.25 and 1.5 of the default window
/// (`window::PRODUCT_WINDOW`, 1312 × 668), each rounded to whole UI units.
pub const SIZES: [UiSize; 4] = [
    UiSize {
        width: 1050.0,
        height: 534.0,
    },
    UiSize {
        width: 1312.0,
        height: 668.0,
    },
    UiSize {
        width: 1640.0,
        height: 835.0,
    },
    UiSize {
        width: 1968.0,
        height: 1002.0,
    },
];

const _: () = assert!(
    SIZES[0].width == 1050.0
        && SIZES[0].height == 534.0
        && SIZES[1].width == 1312.0
        && SIZES[1].height == 668.0
        && SIZES[2].width == 1640.0
        && SIZES[2].height == 835.0
        && SIZES[3].width == 1968.0
        && SIZES[3].height == 1002.0
);
// The default row is the default window.
const _: () = assert!(
    SIZES[1].width == crate::window::DEFAULT_UI_SIZE.width
        && SIZES[1].height == crate::window::DEFAULT_UI_SIZE.height
);

/// The `?` menu's row that opens the size list.
pub const WINDOW_SIZE: &str = "Window size";
/// The scaling list's row.
pub const SCALING: &str = "Scaling";
/// The tag after the percentage on the system's own step.
pub const SYSTEM_TAG: &str = "System";
/// Between a step's percentage and [`SYSTEM_TAG`] in the row's label; the list form draws the tag
/// at the row's end instead ([`split_tag`]; today's light box, the reference's, draws the label).
pub const TAG_GAP: &str = "  ";
/// The grip's list: its right edge this many px from the window's right edge ("right
/// edge at W − 4"; provisional look).
pub const GRIP_RIGHT_INSET: f32 = 4.0;
/// The grip's list: its bottom edge this many px above the grip's top ("bottom at
/// H − 24 (2 px above the grip's top)").
pub const GRIP_GAP: f32 = 2.0;

const _: () = assert!(GRIP_RIGHT_INSET == 4.0 && GRIP_GAP == 2.0);

/// What opened the list as a menu of its own (`menus::context::Target::WindowSize`). From the
/// `?` menu the list is that menu's submenu (`menus::context::Target::Help`, [`help_row`]), not an
/// opening of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opener {
    /// A left press on the resize grip.
    Grip,
}

/// What the lists show, asked once when they open: the window's model and the monitor's usable
/// size (physical px; `None`: unknown).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lists {
    /// The window's size, scaling and system scale at the opening.
    pub state: WindowState,
    /// The usable size of the monitor the window is on, at the opening.
    pub monitor: Option<PhysicalSize>,
}

impl Lists {
    /// The lists as `backend` reports the window and its monitor now (the monitor asked here, on
    /// the UI thread, once per opening of the grip's list or of the `?` menu: condition 7).
    #[must_use]
    pub fn ask(backend: &dyn ParamBackend) -> Self {
        Self {
            state: backend.window_state(),
            monitor: backend.monitor_size(),
        }
    }

    /// A fresh instance's lists, the monitor unknown: for tests that need the rows' shape only.
    #[cfg(test)]
    #[must_use]
    pub fn fresh() -> Self {
        Self {
            state: WindowState::default(),
            monitor: None,
        }
    }
}

/// The `?` menu's row for these lists (the menu's third well): `Window size ▸`, opening
/// the size list ([`rows`]) beside the `?` menu as its submenu.
#[must_use]
pub fn help_row(lists: &Lists) -> Row {
    Row::Submenu {
        label: WINDOW_SIZE.to_owned(),
        rows: rows(lists),
    }
}

/// A size row's label: `W × H` in whole UI units, `×` with one space on each side.
#[must_use]
pub fn size_label(size: UiSize) -> String {
    format!("{} × {}", size.width.round(), size.height.round())
}

/// A step row's label: its percentage, the system's own step with [`SYSTEM_TAG`] after it.
#[must_use]
pub fn step_label(row: &ScalingRow) -> String {
    if row.monitor_default {
        format!("{}%{TAG_GAP}{SYSTEM_TAG}", row.percent)
    } else {
        format!("{}%", row.percent)
    }
}

/// A row label as the list form draws it: the system's step ([`step_label`]
/// with [`SYSTEM_TAG`]) split into its percentage and the tag drawn at the row's end; any other
/// label whole, with no tag.
#[must_use]
pub fn split_tag(label: &str) -> (&str, Option<&'static str>) {
    let percent = label.strip_suffix(SYSTEM_TAG);
    match percent.and_then(|l| l.strip_suffix(TAG_GAP)) {
        Some(percent) => (percent, Some(SYSTEM_TAG)),
        None => (label, None),
    }
}

/// Whether the window at `size` (UI units) fits `monitor` at `state`'s current scaling: the
/// scaling list's own fit for the current choice (`window::scaling_rows`' checked row, which
/// applies `window::fits`' rule at its effective scale) over the window at that size.
#[must_use]
pub fn size_fits(state: &WindowState, size: UiSize, monitor: Option<PhysicalSize>) -> bool {
    let at = state.resized(size);
    scaling_rows(&at, monitor)
        .find(|r| r.checked)
        .is_none_or(|r| r.enabled)
}

/// Whether `state` is at `size` (whole UI units, as the rows name them).
fn is_at(state: &WindowState, size: UiSize) -> bool {
    let now = state.size();
    now.width.round() == size.width && now.height.round() == size.height
}

/// The scaling list's rows for `lists` (`window::scaling_rows`: eight steps, a ninth for an
/// off-list system scale; the current one checked; too-large ones greyed).
#[must_use]
pub fn scaling_list(lists: &Lists) -> Vec<Row> {
    let row = |r: ScalingRow| Row::Action {
        label: step_label(&r),
        command: Command::Scaling(r.scaling),
        enabled: r.enabled,
        checked: r.checked,
    };
    scaling_rows(&lists.state, lists.monitor).map(row).collect()
}

/// The size list's rows for `lists` (module docs): the four sizes, a separator, `Scaling ▸`.
#[must_use]
pub fn rows(lists: &Lists) -> Vec<Row> {
    let size = |&size: &UiSize| Row::Action {
        label: size_label(size),
        command: Command::WindowSize(size),
        enabled: size_fits(&lists.state, size, lists.monitor),
        checked: is_at(&lists.state, size),
    };
    let mut rows: Vec<Row> = SIZES.iter().map(size).collect();
    rows.push(Row::Separator);
    rows.push(Row::Submenu {
        label: SCALING.to_owned(),
        rows: scaling_list(lists),
    });
    rows
}

/// The resize grip's press area in `window` on `regions`: the layout's bottom-right corner zone
/// (the product: 21 × 22), else the resize icon's hit rectangle (the
/// reference).
#[must_use]
pub fn grip(regions: &Regions, window: Size) -> Option<Rectangle> {
    let corner = regions
        .corners
        .iter()
        .find(|c| c.at == WindowCorner::BottomRight);
    let icon = || {
        let items = regions.bar.items.iter();
        let mut icons = items.filter(|i| i.content == Content::Icon(Icon::Resize));
        icons.next().map(|i| i.hit_rect(window))
    };
    corner.map(|c| c.rect(window)).or_else(icon)
}

/// Whether a press at `p` in `window` lands on the resize grip of `regions` ([`grip`]; the corner
/// zone's own rule, its right and bottom edges out).
#[must_use]
pub fn on_grip(regions: &Regions, window: Size, p: Point) -> bool {
    let corner = regions
        .corners
        .iter()
        .find(|c| c.at == WindowCorner::BottomRight);
    match corner {
        Some(c) => c.holds(window, p),
        None => grip(regions, window).is_some_and(|r| r.contains(p)),
    }
}

/// The grip's list's outer rect for a box of `size` in a `window` window on `regions`: its right
/// edge [`GRIP_RIGHT_INSET`] px from the window's and its bottom [`GRIP_GAP`] px above the grip's
/// top, kept ≥ 4 px inside the window. (From the `?` menu the list is that menu's submenu, placed
/// beside it by the layer: `menus::context::place_of`.)
#[must_use]
pub fn place(size: Size, regions: &Regions, window: Size) -> Rectangle {
    let w = window.width.round();
    let top = grip(regions, window).map_or(window.height.round(), |g| g.y);
    let x = w - GRIP_RIGHT_INSET - size.width;
    let y = top - GRIP_GAP - size.height;
    crate::bar::hint::keep_inside(Rectangle::new(Point::new(x, y), size), window)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::{Scaling, Step, SystemScale};

    fn lists(state: WindowState, monitor: Option<PhysicalSize>) -> Lists {
        Lists { state, monitor }
    }

    fn labels(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|r| r.label().unwrap_or("—")).collect()
    }

    /// A2P-02: the four sizes by name — 1050 × 534, 1312 × 668, 1640 × 835,
    /// 1968 × 1002 — a separator, `Scaling`; the fresh instance's 1312 × 668 checked. A session
    /// at 1187 × 712 (or today's 920 × 552) shows the four rows with none checked.
    #[test]
    fn size_list_four_sizes() {
        let rows = rows(&lists(WindowState::default(), None));
        assert_eq!(
            labels(&rows),
            [
                "1050 × 534",
                "1312 × 668",
                "1640 × 835",
                "1968 × 1002",
                "—",
                "Scaling"
            ]
        );
        let checked = |rows: &[Row]| -> Vec<bool> {
            rows.iter()
                .map(|r| matches!(r, Row::Action { checked: true, .. }))
                .collect()
        };
        assert_eq!(checked(&rows), [false, true, false, false, false, false]);
        assert!(rows[4] == Row::Separator && rows[5].submenu().is_some());
        for (w, h) in [(1187.0, 712.0), (920.0, 552.0)] {
            let at = WindowState::default().resized(UiSize {
                width: w,
                height: h,
            });
            assert_eq!(at.size().width, w);
            assert_eq!(at.size().height, h);
            let rows = rows_of(&lists(at, None));
            assert_eq!(checked(&rows), [false; 6], "{w} × {h}: none checked");
        }
    }

    /// [`rows`], under a name the test above can call beside its local `rows`.
    fn rows_of(lists: &Lists) -> Vec<Row> {
        rows(lists)
    }

    /// The eight steps, the system's tagged (system 1.0 → `100%  System`).
    #[test]
    fn the_scaling_list_tags_the_system_step() {
        let rows = scaling_list(&lists(WindowState::default(), None));
        assert_eq!(
            labels(&rows),
            [
                "100%  System",
                "125%",
                "150%",
                "175%",
                "200%",
                "225%",
                "250%",
                "300%"
            ]
        );
        assert_eq!(
            rows[0].command(),
            Some(Command::Scaling(Scaling::MonitorDefault))
        );
        let step = Step::from_percent(150).map(Scaling::Step);
        assert_eq!(rows[2].command(), step.map(Command::Scaling));
    }

    /// The greying rule: on a 2560 × 1440 monitor at system 1.0 the 1968 × 1002 row fits (1968 ≤
    /// 2560, 1002 ≤ 1440); at 150 % it would be 2952 wide: greyed; 1640 × 835 at 150 % is
    /// 2460 × 1252.5: offered.
    #[test]
    fn size_rows_grey_by_the_fit_at_the_current_scaling() {
        let monitor = Some(PhysicalSize {
            width: 2560.0,
            height: 1440.0,
        });
        let enabled = |state: WindowState| -> Vec<bool> {
            let rows = rows(&lists(state, monitor));
            rows[..4].iter().map(|r| r.command().is_some()).collect()
        };
        assert_eq!(enabled(WindowState::default()), [true; 4]);
        let at_150 = WindowState::default()
            .with_scaling(Scaling::Step(Step::ALL[2]))
            .expect("under the ceiling");
        assert_eq!(enabled(at_150), [true, true, true, false]);
        // A system scale of 1.25 at the monitor's default: 1640 × 835 → 2050 × 1043.75 fits,
        // 1968 × 1002 → 2460 × 1252.5 fits too.
        let sys_125 = WindowState::default().rescaled(SystemScale::new(1.25));
        assert_eq!(enabled(sys_125), [true; 4]);
    }
}
