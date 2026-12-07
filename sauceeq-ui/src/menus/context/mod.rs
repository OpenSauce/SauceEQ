//! The right-click band and background menus.
//!
//! - [`ContextMenu`]: which menu is open, for what and where, as pure state; [`opening`] reads the
//!   display's [`Action::ContextMenu`]; [`ContextMenu::on_event`] turns a choice into actions and,
//!   for Cut and Copy, the clipboard's new contents.
//! - [`items`]: each menu's rows (SauceEQ's own wording and order; "Paste" by the clipboard read
//!   at every view, so at the opening and after any change); [`actions`]: what a row does.
//! - [`Core`]: the pointer and key rules while a menu is open, pure; [`ContextLayer`]: the iced
//!   widget, and its [`Shield`] (the range drop-down's, `menus::range`).
//!
//! **Rules.** The band and background menus are OS popups like the range drop-down, whose
//! rules are measured; those are the default for everything the band menu's
//! captures do not show:
//! 1. A right press on a dot opens that band's menu, elsewhere on the display (the background, a
//!    band's area, the overall curve) the background menu, on the press (`graph::interaction`'s
//!    `right_press`, which also selects). Where it opens is the layout's
//!    `Regions::lists.band_menu_place` ([`Place::opened`]): on the reference its top-left at the
//!    pointer's pixel + `context_offset` ([`OFFSET_X`], [`OFFSET_Y`]), kept inside the window
//!    (`widgets::menu::at_point`); on the product the band menu's place rules at the pressed pixel, a band
//!    menu growing away from its hover box ([`away_from_box`]). The parameter box opens its
//!    band's menu with the dot's selection rule by a left press on its ⌄ (anchored at ⌄'s cell);
//!    a right press on the box opens nothing. These three — a right press on a dot, one
//!    elsewhere on the display, ⌄ —
//!    are the only openers.
//! 2. The opening right press released on an enabled row chooses it; released anywhere else the
//!    menu stays open. Only the release of the right press that opened this menu chooses: any other
//!    right release over it (a right press the box took, then ⌄ opened the menu; a right press
//!    that ended at the window's edge) chooses nothing. The
//!    opening left press (⌄) chooses nothing at its release, wherever it lands. A left click (press
//!    and release on one row) on an enabled row chooses it; a separator, a disabled row and a ▸ row
//!    choose nothing (a right click on a row neither).
//! 3. A row of "Shape ▸" / "Slope ▸" opens its submenu beside it as soon as the pointer is on it
//!    ([`Place::around`], the layout's gap: from the row on the reference, from the parent block
//!    on the product); it stays open while the pointer is on it, on the
//!    menu's frame or off both menus, and closes on another row.
//! 4. While it is open no pointer move and no wheel goes beneath it, wherever the pointer is: the
//!    hover beneath does not change, so the parameter box of a hovered band stays.
//! 5. Escape and the window losing focus close it. A press outside it closes it and goes on to
//!    what is under it: a left press on a dot selects that band; a left press on the empty display
//!    or the overall curve goes on to the display, which then has that press, its moves and its
//!    release as with no menu open — it creates, deselects, lassos, drags or makes a double
//!    click's first press there as it would (pointer traces; the route:
//!    [`range::DELIVERED`](super::range::DELIVERED),
//!    [`Shield`]); on the parameter box (over a dot too), a band's area, the scales and the meter
//!    it does nothing else; a right press opens the menu for the new place. The pointer leaving
//!    the window does not close it.
//! 6. The releases of buttons held from before it opened pass on, the opening right release too,
//!    so the display never keeps a button counted as held (its creation preview comes back after
//!    closing). No press or release is delivered twice.
//! 7. The second press of a double-click on a row that chose goes no further (`crate::menus` rule 5).
//! 8. While a left press is held anywhere beneath it (a knob turn, ⏻ or 🎧 held on the panel or
//!    the parameter box, ⌄ held on the box after its press opened this menu, a box value drag,
//!    the output drag), a right press and exactly its release go no further: no menu opens, no
//!    selection changes, the held gesture goes on to its own release, and nothing beneath counts
//!    the right button as held (⌄: its
//!    tag below). The layer sees every press the layers beneath get (only the shape / slope menu
//!    and the typed-entry field are above it, and each takes its own presses and any press outside
//!    it), so this one place covers them all. A left press held on the display is the exception:
//!    its right press goes on to the display as before, whose machine opens no menu and changes no
//!    selection during its own press, and counts the right button held (no creation preview until
//!    it is up).
//!
//! The app closes it when another menu opens, on Undo / Redo, and when its band is no longer used.
//!
//! The top bar's Help menu (`crate::menus::help`) is this layer's third
//! target, [`Target::Help`]: opened by a left press on the bar's Help item instead of rule 1's
//! openers, hung under that item instead of at the pointer, and otherwise under rules 2 and 4 – 8
//! as they stand (its opening press is a left press that went past the layer, as ⌄'s); rule 5's
//! delivered press is measured for it by pointer traces.
//!
//! The window size list (`crate::menus::window_size`) is its fourth,
//! [`Target::WindowSize`]: opened by a left press on the resize grip, placed by
//! `window_size::place` with its scaling list beside it as rule 3's
//! submenus (from the grip upward, its last row level with `Scaling`: [`place_of`]), drawn in the
//! list form, and otherwise under rules 2 and 4 – 8 as they stand. A frame drawn with the pointer
//! resting on a ▸ row opens that row's submenu as a move onto it would (rule 3; the menu may open
//! under a resting pointer). On the product the same lists hang from the `?` menu's `Window size
//! ▸` row as its submenu and the submenu's: there they are part of
//! the Help target, so the Help menu's rules hold for the whole path. Rule 5's delivered press is
//! the same from either opener (traced).
//!
//! The preset list (`crate::menus::presets`) is its fifth, [`Target::Presets`]: opened by a left
//! press on the bar's preset name instead of rule 1's openers (a left press that went past the
//! layer, as `?`'s), hung under the name, laid out with the window ([`Laid::presets`]: presets
//! past the first column in further columns, each a box of its own whose rows are the menu's
//! rows), and otherwise under rules 2 and 4 – 8 as they stand.
// INFERRED: press vs release, the opening release choosing, and every way of closing
// other than a choice are not captured for the band menu; the range drop-down's measured rules
// are taken (an open check). Also INFERRED
// (an open check): a right click on a row chooses nothing; the pointer leaving the window does not close it
// (as the range drop-down's, not measured either); a middle press outside goes on as a left one;
// rule 8 (a right press during another held press is not captured).
// INFERRED (a right press while ⌄ is held does nothing; unmeasured).

pub mod actions;
#[cfg(test)]
mod help_ring_product_tests;
pub mod items;
#[cfg(test)]
pub(crate) mod tests;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use iced::advanced::Renderer as _;
use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell};
use iced::keyboard::{self, key};
use iced::widget::canvas;
use iced::{Element, Event as IcedEvent, Length, Point, Rectangle, Renderer, Size, Vector};
use iced::{Theme, mouse, window};
use sauceeq_dsp::band::BandId;

use super::range::{Passed, Shield};
use super::{Routing, RowEvent, Spot, bit, route_paired};
use crate::app::Message;
use crate::clipboard::BandClipboard;
use crate::graph::geometry;
use crate::graph::interaction::Action;
use crate::model::EqState;
use crate::overlay::constants::WINDOW_MARGIN_PLACEHOLDER;
use crate::overlay::{Placement, Side};
use crate::regions::{BandMenuPlace, ListForm, ListKind, ListPad, Lists, Regions, TextMeasure};
use crate::widgets::list::{self, ListState};
use crate::widgets::menu::{self as light, MenuItem};
use crate::widgets::pairing::Pairing;

pub use items::{Command, Row};

// Rule 2 on the reference: a box opened right of and below the pressed pixel never lies under the
// opening release unless the window leaves no room (`widgets::menu::at_point`; the reference's
// `context_offset` is asserted positive in `regions.rs`). The product opens at the pressed pixel,
// where that release lands on the block's pad (`lists_product_tests`'
// `the_opening_release_lands_on_the_pad`).

/// A band menu beside its box keeps this many px from the box's side edge (the product's
/// `BandMenuPlace::AwayFromBox`).
pub const BOX_GAP_PX: f32 = 4.0;
/// The band menu the box's band-menu button opens keeps this many px from the box's
/// bottom (or top) edge.
pub const BUTTON_GAP_PX: f32 = 2.0;

const _: () = assert!(BOX_GAP_PX == 4.0 && BUTTON_GAP_PX == 2.0);

/// What a menu is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    /// The band menu of this band's dot.
    Band(BandId),
    /// The background menu.
    Background,
    /// The top bar's Help menu (`crate::menus::help`), with what its `Window size ▸` row's lists
    /// show, asked at the opening (`window_size::Lists::ask`; the WINDOW-SIZE-IN-HELP review's
    /// decision on item 3). `None`: a layout whose menu has no such row (`help::has_window_size`;
    /// the reference keeps its three rows).
    Help(Option<super::window_size::Lists>),
    /// The window size list and its scaling list (`crate::menus::window_size`),
    /// with what they show, asked at the opening.
    WindowSize(super::window_size::Lists),
    /// The preset list (`crate::menus::presets`): its rows read the listing the app read from
    /// disk at the opening.
    Presets,
}

/// The open menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Open {
    /// What it is for.
    pub target: Target,
    /// The window point of the press that opened it.
    pub at: Point,
    /// Counts openings, so the layer knows a menu it already closed from a new one.
    pub serial: u64,
}

/// What the layer publishes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Escape, a press outside, the window losing focus: the menu of this opening closes.
    Dismiss(u64),
    /// A row of the menu of this opening was chosen.
    Choose(u64, Command),
    /// The Help menu of this opening ([`Target::Help`]) opened the submenu of this row, or closed
    /// every submenu (`None`): published by a move or a frame at rest (rule 3) only when the open
    /// submenu's parent row changed, never on a press, and only while the layer has that menu
    /// open (the app hides the selected ring while `Window size ▸` is
    /// open). It closes nothing and chooses nothing; the app takes it on its own route.
    Submenu(u64, Option<usize>),
}

/// Which menu is open (pure; the app's field).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContextMenu {
    open: Option<Open>,
    serial: u64,
}

impl ContextMenu {
    /// The open menu.
    #[must_use]
    pub fn current(self) -> Option<Open> {
        self.open
    }

    /// Whether a menu is open.
    #[must_use]
    pub fn is_open(self) -> bool {
        self.open.is_some()
    }

    /// Opens the menu for `target` at the window point `at`: always a new opening (a right press
    /// outside an open menu opens the one for the new place).
    pub fn open(&mut self, target: Target, at: Point) {
        self.serial += 1;
        let serial = self.serial;
        self.open = Some(Open { target, at, serial });
    }

    /// Closes it.
    pub fn close(&mut self) {
        self.open = None;
    }

    /// Closes a band menu whose band is no longer used (deleted by the host, by Undo).
    // INFERRED: a band menu with its band deleted meanwhile is not measured; with
    // nothing left to act on it closes.
    pub fn close_if_stale(&mut self, eq: &EqState) {
        if let Some(Open {
            target: Target::Band(band),
            ..
        }) = self.open
            && !eq.is_used(band)
        {
            self.open = None;
        }
    }

    /// The layer's `event` for the open menu: it closes; a choice becomes its actions
    /// ([`actions::of`], Paste reading `clipboard`), and a Cut or Copy first replaces what
    /// `clipboard` holds ([`actions::copied`]: no action of its own). An event of an opening
    /// already closed does nothing.
    pub fn on_event(
        &mut self,
        eq: &EqState,
        clipboard: &BandClipboard,
        event: Event,
    ) -> Vec<Action> {
        let Some(open) = self.open else {
            return Vec::new();
        };
        match event {
            Event::Dismiss(serial) if serial == open.serial => self.open = None,
            Event::Choose(serial, command) if serial == open.serial => {
                self.open = None;
                if let Some(bands) = actions::copied(eq, open.target, command) {
                    clipboard.set(bands);
                }
                // INFERRED (an open check): Paste only reads the clipboard, so a
                // second Paste makes a second copy; the clipboard is not part of undo either.
                return actions::of(eq, open.target, command, &clipboard.bands());
            }
            Event::Dismiss(_) | Event::Choose(..) => {}
            // A hover fact (rule 3), not a close or a choice: nothing here (the app routes it
            // before this).
            Event::Submenu(..) => {}
        }
        Vec::new()
    }
}

/// The menu a display action batch opens: its [`Action::ContextMenu`] (the last one), as a target
/// and a window point.
#[must_use]
pub fn opening(actions: &[Action]) -> Option<(Target, Point)> {
    actions.iter().rev().find_map(|a| match *a {
        Action::ContextMenu { band, pos } => {
            let target = band.map_or(Target::Background, Target::Band);
            Some((target, Point::new(pos.x as f32, pos.y as f32)))
        }
        _ => None,
    })
}

/// A menu's rows as the light-menu box model lays them out: the main box's items and size, for
/// each row that opens a submenu its items and size, and the list form and opening they were laid
/// out for (a layout's `Regions::lists`: every list the layer opens in its form, the
/// window size and scaling lists too).
#[derive(Clone, Debug, PartialEq)]
pub struct Laid {
    pub(crate) items: Vec<MenuItem>,
    size: Size,
    subs: Vec<Option<(Vec<MenuItem>, Size)>>,
    /// For each row's submenu, each of its rows' submenu (the third box, depth 2), likewise.
    deep: Vec<Vec<Option<LaidBox>>>,
    /// The rows' form (`Regions::lists`' `form`).
    form: ListForm,
    /// The box's top-left from the pressed pixel (`Regions::lists`' `context_offset`).
    offset: Vector,
    /// Where the box opens (`Regions::lists`' `band_menu_place`).
    place: BandMenuPlace,
    /// Which list the rows are ([`kind_of`]): the band menu's place reads its box, the others'
    /// do not.
    kind: ListKind,
    /// The preset list's columns ([`Laid::presets`]); `None` for every other list.
    columns: Option<Columns>,
}

/// The preset list's columns as [`Laid::presets`] lays them out: the window they were laid out
/// for, each first-column item's row (the menu's `items` are the first column's), each
/// further column's box, items and first row, in the order they fill
/// (`menus::presets::column_xs`), and the row carrying the `Default` tag
/// (`menus::presets::tagged_row`). A row of a further column is the menu's row
/// `first row + its place in the column`, so routing and choosing read the menu's rows as for
/// every other list.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Columns {
    window: Size,
    first: Vec<usize>,
    further: Vec<(Rectangle, Vec<MenuItem>, usize)>,
    tagged: Option<usize>,
}

impl Columns {
    /// The first column's item showing row `row`.
    fn first_item(&self, row: usize) -> Option<usize> {
        self.first.iter().position(|&r| r == row)
    }

    /// The item carrying the tag in the box whose items start at row `start` (`None`: the first
    /// column) and number `len`, if that box shows the tagged row.
    fn tagged_item(&self, start: Option<usize>, len: usize) -> Option<usize> {
        let row = self.tagged?;
        match start {
            None => self.first_item(row),
            Some(start) => row.checked_sub(start).filter(|&j| j < len),
        }
    }

    /// What window point `p` is on, the first column's box `outer` holding `items` in `form`: a
    /// further column first, then the first column; a row as the menu's row.
    fn hit(&self, form: ListForm, outer: Rectangle, items: &[MenuItem], p: Point) -> Hit {
        let row = |outer: Rectangle, items: &[MenuItem]| {
            light::item_rects_on(form, outer, items).position(|r| covers(r, p))
        };
        for (rect, items, start) in &self.further {
            if covers(*rect, p) {
                return row(*rect, items).map_or(Hit::Frame, |j| Hit::Main(start + j));
            }
        }
        if covers(outer, p) {
            let at = row(outer, items).and_then(|q| self.first.get(q));
            return at.map_or(Hit::Frame, |&r| Hit::Main(r));
        }
        Hit::Outside
    }
}

/// A submenu's box as [`Laid`] lays it out: its items and size.
type LaidBox = (Vec<MenuItem>, Size);

impl Laid {
    /// `rows` laid out as the context layer lays them over `regions`: each label measured in its
    /// menu face and size (`Regions::text`'s `menu_face`, `menu_px`),
    /// the rows, widths, submenus and opening of its `Regions::lists`. The
    /// layer's measure.
    #[must_use]
    pub fn on(rows: &[Row], regions: &Regions) -> Self {
        let (text, lists) = (regions.text, regions.lists);
        let width = |s: &str| light::label_width_in(s, text.menu_face, text.menu_px);
        let opening = (lists.context_offset, lists.band_menu_place);
        Self::lay_out(rows, lists.form(), opening, width)
    }

    /// Whether `rows` laid out as these were laid out in `lists` (its form and opening).
    fn is_in(&self, lists: &Lists) -> bool {
        self.form == lists.form()
            && self.offset == lists.context_offset
            && self.place == lists.band_menu_place
    }

    /// `rows` laid out in `form`, opened by `(offset, place)`, with `width` measuring a label.
    pub(crate) fn lay_out(
        rows: &[Row],
        form: ListForm,
        (offset, place): (Vector, BandMenuPlace),
        width: impl Fn(&str) -> f32,
    ) -> Self {
        let lay = |rows: &[Row]| {
            let items = items::menu_items(rows);
            let (_, size) = light::layout_rows_on(form, kind_of(rows), &items, &width);
            (items, size)
        };
        let (items, size) = lay(rows);
        let subs = rows.iter().map(|r| r.submenu().map(lay)).collect();
        let deep_of = |sub: &[Row]| sub.iter().map(|r| r.submenu().map(lay)).collect();
        let deep = rows
            .iter()
            .map(|r| r.submenu().map_or_else(Vec::new, deep_of));
        Self {
            items,
            size,
            subs,
            deep: deep.collect(),
            form,
            offset,
            place,
            kind: kind_of(rows),
            columns: None,
        }
    }

    /// The preset list's `rows` (`menus::presets::rows`) laid out over `regions` in a `window`
    /// window: the first column at `menus::presets::anchor`, its items the rows of
    /// `menus::presets::split`'s first column, the further columns beside it where
    /// `menus::presets::column_xs` finds room, every label cut to its row's text room in the
    /// layout's menu type (P-4), the room of row `tagged` (the `Default` tag's, L-10) less the
    /// tag's. [`Laid::on`] on a layout without the preset name.
    #[must_use]
    pub fn presets(rows: &[Row], regions: &Regions, window: Size, tagged: Option<usize>) -> Self {
        use super::presets;
        let Some((at, width)) = presets::anchor(regions, window) else {
            return Self::on(rows, regions);
        };
        let (text, lists) = (regions.text, regions.lists);
        let form = lists.form();
        let measure = |s: &str| light::label_width_in(s, text.menu_face, text.menu_px);
        let room = |i| presets::row_room(form, width, i, tagged);
        let all: Vec<MenuItem> = (items::menu_items(rows).iter().enumerate())
            .map(|(i, item)| presets::cut(item, room(i), measure))
            .collect();
        let xs = presets::column_xs(at.x, width, window);
        let split = presets::split(rows, form, at.y, window, xs.len());
        let items: Vec<MenuItem> = split.first.iter().map(|&i| all[i].clone()).collect();
        let size = Size::new(width, light::menu_height_on(form, &items));
        let column = |(run, &x): (&std::ops::Range<usize>, &f32)| {
            let items = all[run.clone()].to_vec();
            let height = light::menu_height_on(form, &items);
            let outer = Rectangle::new(Point::new(x, at.y), Size::new(width, height));
            (outer, items, run.start)
        };
        let further = split.further.iter().zip(&xs).map(column).collect();
        Self {
            items,
            size,
            subs: Vec::new(),
            deep: Vec::new(),
            form,
            offset: lists.context_offset,
            place: lists.band_menu_place,
            kind: kind_of(rows),
            columns: Some(Columns {
                window,
                first: split.first,
                further,
                tagged,
            }),
        }
    }

    /// The row carrying the preset list's `Default` tag; none for every other list.
    fn tagged(&self) -> Option<usize> {
        self.columns.as_ref().and_then(|c| c.tagged)
    }

    /// Whether these rows were laid out for `window`: always, but for the preset list
    /// ([`Laid::presets`]), laid out again for a new window.
    fn is_for(&self, window: Size) -> bool {
        self.columns.as_ref().is_none_or(|c| c.window == window)
    }

    /// The preset list's further columns' boxes, in the order they fill; none for every other
    /// list.
    #[must_use]
    pub fn further_columns(&self) -> Vec<Rectangle> {
        let further = self.columns.as_ref().map_or(&[][..], |c| &c.further);
        further.iter().map(|(r, _, _)| *r).collect()
    }

    /// The main box's size.
    #[must_use]
    pub fn size(&self) -> Size {
        self.size
    }

    /// The items of row `parent`'s submenu.
    pub(crate) fn sub(&self, parent: usize) -> Option<&(Vec<MenuItem>, Size)> {
        self.subs.get(parent)?.as_ref()
    }

    /// The items of row `row`'s submenu in row `parent`'s submenu (the third box).
    pub(crate) fn deep(&self, parent: usize, row: usize) -> Option<&LaidBox> {
        self.deep.get(parent)?.get(row)?.as_ref()
    }
}

/// Which list `rows` are, for a layout whose lists take token widths (`ListWidth::Token`, the
/// product): told by the first command the rows carry (a disabled row's too;
/// `Paste`, which two menus share, tells nothing); where none tells, by a submenu's rows — the
/// shape and slope submenus hang from the band menu, the scaling list from the size list; else
/// the band menu, a fallback no list the layer opens reaches (`lists_product_tests`'
/// `kind_of_tells_every_list_the_layer_opens`).
pub(in crate::menus) fn kind_of(rows: &[Row]) -> ListKind {
    let parent = |sub: &[Row]| match told_by_commands(sub)? {
        ListKind::ShapeSub | ListKind::SlopeSub => Some(ListKind::Band),
        ListKind::Scaling => Some(ListKind::Size),
        _ => None,
    };
    told_by_commands(rows)
        .or_else(|| {
            rows.iter().find_map(|r| match r {
                Row::Submenu { rows, .. } => parent(rows),
                Row::Action { .. } | Row::Separator => None,
            })
        })
        .unwrap_or(ListKind::Band)
}

/// [`kind_of`]'s first step: the list the first telling command of `rows` names.
fn told_by_commands(rows: &[Row]) -> Option<ListKind> {
    let commands = rows.iter().filter_map(|r| match r {
        Row::Action { command, .. } => Some(*command),
        Row::Submenu { .. } | Row::Separator => None,
    });
    for command in commands {
        return Some(match command {
            Command::Paste => continue,
            Command::Bypass
            | Command::Dynamic
            | Command::InvertGain
            | Command::Cut
            | Command::Copy
            | Command::Delete => ListKind::Band,
            Command::SelectAll
            | Command::BypassAll
            | Command::InvertAllGains
            | Command::CutAll
            | Command::CopyAll
            | Command::DeleteAll => ListKind::Background,
            Command::Shape(_) => ListKind::ShapeSub,
            Command::Slope(_) => ListKind::SlopeSub,
            Command::Switch(_) | Command::About => ListKind::Help,
            Command::WindowSize(_) => ListKind::Size,
            Command::Scaling(_) => ListKind::Scaling,
            Command::AnalyzerColours(_) => ListKind::Choice,
            // The preset list hangs from the bar as `?`'s menu does; its width is its own
            // (`menus::presets::anchor`, [`Laid::presets`]), never a token's.
            Command::Preset(_)
            | Command::SavePreset
            | Command::SaveAs
            | Command::SetDefault
            | Command::RenamePreset
            | Command::DeletePreset => ListKind::Help,
        });
    }
    None
}

/// A box's `items` as the list form draws them and their tags: the scaling list's
/// system step drawn as its percentage with `System` at the row's end
/// (`window_size::split_tag`); every other item as it is. Built in the draw cache's closure only.
fn tagged(items: &[MenuItem]) -> (Vec<MenuItem>, Vec<(usize, &'static str)>) {
    let mut tags = Vec::new();
    let mut split = |(i, item): (usize, &MenuItem)| match item {
        MenuItem::Action {
            label,
            checked,
            enabled,
            id,
        } => {
            let (text, tag) = super::window_size::split_tag(label);
            tags.extend(tag.map(|t| (i, t)));
            MenuItem::Action {
                label: text.to_owned(),
                checked: *checked,
                enabled: *enabled,
                id: *id,
            }
        }
        other => other.clone(),
    };
    let items = items.iter().enumerate().map(&mut split).collect();
    (items, tags)
}

/// The shape marks of a submenu's `rows`: each shape row's, by its row.
fn shape_marks(rows: Option<&[Row]>) -> Vec<(usize, &'static crate::glyphs::Glyph)> {
    let mark = |(i, row): (usize, &Row)| match row {
        Row::Action {
            command: Command::Shape(shape),
            ..
        } => Some((i, crate::glyphs::shape_mark(shape.index()))),
        _ => None,
    };
    rows.unwrap_or_default()
        .iter()
        .enumerate()
        .filter_map(mark)
        .collect()
}

/// Where a point is on the open menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hit {
    /// Off both boxes.
    Outside,
    /// On a box's border or padding.
    Frame,
    /// On row `n` of the menu (separators included).
    Main(usize),
    /// On row `n` of the open submenu.
    Sub(usize),
    /// On row `n` of the open submenu's open submenu (the third box).
    Third(usize),
}

/// Where the open menu is in the window: its box, and the open submenu's parent row and box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// The menu's outer rect, border included.
    pub outer: Rectangle,
    /// The open submenu: its parent row and its outer rect.
    pub sub: Option<(usize, Rectangle)>,
}

/// Whether `p` is on a pixel of `r` (`graph::geometry::covers`' `(first, count)` convention).
pub(crate) fn covers(r: Rectangle, p: Point) -> bool {
    geometry::covers(r, geometry::Point::new(f64::from(p.x), f64::from(p.y)))
}

impl Place {
    /// The menu laid out as `laid`, opened at the window point `at` with no hover box shown, with
    /// row `sub`'s submenu open, in a `window` window (rules 1 and 3; [`Place::opened`]).
    #[must_use]
    pub fn new(at: Point, laid: &Laid, sub: Option<usize>, window: Size) -> Self {
        Self::opened(at, laid, sub, window, None)
    }

    /// The menu laid out as `laid`, opened at the window point `at`, its band's hover box
    /// `shown` (a band menu's; none for the other menus), with row `sub`'s submenu open, in a
    /// `window` window, by its layout's `band_menu_place`: today's at the pressed pixel, or
    /// the three place rules ([`away_from_box`]).
    #[must_use]
    pub fn opened(
        at: Point,
        laid: &Laid,
        sub: Option<usize>,
        window: Size,
        shown: Option<&BoxAt>,
    ) -> Self {
        let outer = match laid.place {
            BandMenuPlace::AtPoint => light::at_point(at, laid.offset, laid.size, window),
            BandMenuPlace::AwayFromBox {
                box_gap,
                button_gap,
            } => {
                let shown = shown.filter(|_| laid.kind == ListKind::Band);
                let gaps = (box_gap, button_gap);
                away_from_box(at, laid.offset, laid.size, window, shown, gaps)
            }
        };
        Self::around(outer, laid, sub, window)
    }

    /// The menu laid out as `laid` in its box `outer`, with row `sub`'s submenu open beside it,
    /// in a `window` window (rule 3): its first row level with the parent row, `submenu_gap` px
    /// beside the parent row (today's box) or the parent block (the list form), on the
    /// other side when it would pass the window's 4 px margin, then kept inside it.
    #[must_use]
    pub fn around(outer: Rectangle, laid: &Laid, sub: Option<usize>, window: Size) -> Self {
        let sub = sub.and_then(|parent| {
            let (_, size) = laid.sub(parent)?;
            let from = parent_from(laid.form, outer, &laid.items, parent)?;
            let rect = light::submenu_placement_on(laid.form, from, *size, window).rect;
            Some((parent, rect))
        });
        Self { outer, sub }
    }

    /// What window point `p` is on: the submenu first (it is drawn over the menu), then the menu.
    #[must_use]
    pub(crate) fn hit(&self, laid: &Laid, p: Point) -> Hit {
        if let Some(columns) = &laid.columns {
            return columns.hit(laid.form, self.outer, &laid.items, p);
        }
        let row = |outer: Rectangle, items: &[MenuItem]| {
            light::item_rects_on(laid.form, outer, items).position(|r| covers(r, p))
        };
        if let Some((parent, outer)) = self.sub
            && covers(outer, p)
        {
            let items = laid.sub(parent).map_or(&[][..], |(items, _)| items);
            return row(outer, items).map_or(Hit::Frame, Hit::Sub);
        }
        if covers(self.outer, p) {
            return row(self.outer, &laid.items).map_or(Hit::Frame, Hit::Main);
        }
        Hit::Outside
    }

    /// The menu's item rects, top to bottom (separators included).
    #[must_use]
    pub fn rows(&self, laid: &Laid) -> Vec<Rectangle> {
        light::item_rects_on(laid.form, self.outer, &laid.items).collect()
    }

    /// The rect of the menu's row `row` (separators counted), in whichever column of the preset
    /// list it lies; `None` for a row in no box.
    #[must_use]
    pub fn row_rect(&self, laid: &Laid, row: usize) -> Option<Rectangle> {
        let Some(columns) = &laid.columns else {
            return self.rows(laid).get(row).copied();
        };
        if let Some(q) = columns.first_item(row) {
            return light::item_rects_on(laid.form, self.outer, &laid.items).nth(q);
        }
        let (outer, items, start) = (columns.further.iter())
            .find(|(_, items, start)| (*start..start + items.len()).contains(&row))?;
        light::item_rects_on(laid.form, *outer, items).nth(row - start)
    }

    /// The open submenu's item rects, top to bottom; none with no submenu open.
    #[must_use]
    pub fn sub_rows(&self, laid: &Laid) -> Vec<Rectangle> {
        let sub = self
            .sub
            .and_then(|(parent, outer)| Some((laid.sub(parent)?, outer)));
        sub.map_or_else(Vec::new, |((items, _), outer)| {
            light::item_rects_on(laid.form, outer, items).collect()
        })
    }

    /// Whether `p` is on either box.
    pub(crate) fn covers(&self, p: Point) -> bool {
        covers(self.outer, p) || self.sub.is_some_and(|(_, r)| covers(r, p))
    }
}

/// What a submenu of row `parent` of the box `outer` holding `items` opens beside in `form`: the
/// row (today's box) or the row across its block (the list form).
fn parent_from(
    form: ListForm,
    outer: Rectangle,
    items: &[MenuItem],
    parent: usize,
) -> Option<Rectangle> {
    let row = light::item_rects_on(form, outer, items).nth(parent)?;
    Some(match form.pad {
        ListPad::Border { .. } => row,
        ListPad::Wells { .. } => Rectangle {
            x: outer.x,
            width: outer.width,
            ..row
        },
    })
}

/// Where a box of `size` opens beside `from` ([`parent_from`]) in `form` in a `window` window,
/// preferring the side `toward`: `submenu_placement_on`'s rule (first row level with the parent
/// row, `submenu_gap` px off, flipped only when that side passes the 4 px margin), mirrored across
/// the window for the left so the one rule serves both sides.
fn beside(form: ListForm, from: Rectangle, size: Size, window: Size, toward: Side) -> Placement {
    if toward != Side::Left {
        return light::submenu_placement_on(form, from, size, window);
    }
    let mirror = |r: Rectangle| Rectangle {
        x: window.width - r.x - r.width,
        ..r
    };
    let p = light::submenu_placement_on(form, mirror(from), size, window);
    Placement {
        rect: mirror(p.rect),
        side: p.side.flipped(),
        ..p
    }
}

/// The open path's boxes as the layer places them: the menu and its submenu ([`Place`], the shape
/// the tests outside this module read) and the submenu's open submenu, the third box (its parent
/// row in the submenu and its outer rect).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placed {
    pub(crate) place: Place,
    pub(crate) third: Option<(usize, Rectangle)>,
}

impl Placed {
    /// `place` with row `deeper`'s submenu of its open submenu open, laid out as `laid`, in a
    /// `window` window: beside its parent box's row or block, first row level with its parent
    /// row, on the side its parent box opened toward, flipped only at the 4 px margin
    /// (WINDOW-SIZE-IN-HELP review A8).
    pub(crate) fn of(place: Place, laid: &Laid, deeper: Option<usize>, window: Size) -> Self {
        let third = place.sub.zip(deeper).and_then(|((parent, sub), row)| {
            let (sub_items, sub_size) = laid.sub(parent)?;
            let (_, size) = laid.deep(parent, row)?;
            let from = parent_from(laid.form, place.outer, &laid.items, parent)?;
            let toward = light::submenu_placement_on(laid.form, from, *sub_size, window).side;
            let from = parent_from(laid.form, sub, sub_items, row)?;
            Some((row, beside(laid.form, from, *size, window, toward).rect))
        });
        Self { place, third }
    }

    /// What window point `p` is on: the third box first (drawn over the others), then
    /// [`Place::hit`].
    pub(crate) fn hit(&self, laid: &Laid, p: Point) -> Hit {
        if let (Some((parent, _)), Some((row, outer))) = (self.place.sub, self.third)
            && covers(outer, p)
        {
            let items = laid.deep(parent, row).map_or(&[][..], |(items, _)| items);
            let mut rows = light::item_rects_on(laid.form, outer, items);
            return rows
                .position(|r| covers(r, p))
                .map_or(Hit::Frame, Hit::Third);
        }
        self.place.hit(laid, p)
    }

    /// Whether `p` is on any of the three boxes (rule 7).
    fn covers(&self, p: Point) -> bool {
        self.place.covers(p) || self.third.is_some_and(|(_, r)| covers(r, p))
    }

    /// The rows drawn open: the menu's row whose submenu is open, and the submenu's
    /// row whose box is open.
    pub(crate) fn open_rows(&self) -> (Option<usize>, Option<usize>) {
        let open = self.place.sub.map(|(parent, _)| parent);
        (open, open.and(self.third.map(|(row, _)| row)))
    }
}

/// The hover box a band menu's place reads: its rectangle, its side of its node, its
/// band-menu button's cell and whether it takes the pointer (`param_display::Model::
/// takes_pointer`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxAt {
    /// The box's rectangle, window px (`PlacedBox::rect`).
    pub rect: Rectangle,
    /// The box lies below its node (its near edge on top).
    pub below: bool,
    /// The band-menu button's cell, window px; none in a box without one.
    pub button: Option<Rectangle>,
    /// The box takes the pointer (at full strength): a press inside it is the box's.
    pub takes_pointer: bool,
}

impl BoxAt {
    /// The box of `shown` as it is placed in a `window` window (`param_display::geometry`).
    #[must_use]
    pub fn of(shown: &crate::param_display::Model, window: Size) -> Self {
        use crate::param_display::layout::Item;
        use crate::param_display::placement::Side;
        let placed = crate::param_display::geometry(shown, window);
        let button = placed.items.iter().find_map(|item| match *item {
            Item::Menu(c) => Some(Rectangle {
                x: c.x.0,
                y: c.y.0,
                width: c.x.1 - c.x.0 + 1.0,
                height: c.y.1 - c.y.0 + 1.0,
            }),
            _ => None,
        });
        Self {
            rect: placed.rect(),
            below: placed.placement.side == Side::Below,
            button,
            takes_pointer: shown.takes_pointer(),
        }
    }

    /// The box of `shown` for the menu of `target`: only a band menu's, and only its own band's
    /// box.
    #[must_use]
    pub fn for_menu(
        target: Target,
        shown: Option<&crate::param_display::Model>,
        window: Size,
    ) -> Option<Self> {
        let Target::Band(band) = target else {
            return None;
        };
        shown
            .filter(|m| m.band == band)
            .map(|m| Self::of(m, window))
    }
}

/// The three place rules for a `size` menu opened at the window point `at` (+ `offset`, mirrored
/// as `widgets::menu::at_point` does) in a `window` window, the band's hover box `shown` (none:
/// the background menu, or a band menu with no box), `(box_gap, button_gap)`; then the window margin: kept
/// [`WINDOW_MARGIN_PLACEHOLDER`] (4) px inside every edge.
/// - From the box's band-menu button (the opening point inside a box that takes the pointer: a
///   right press there is the box's and opens nothing, rule 1): `button_gap` under the box at the
///   button's left edge, flipped left (right edge = the button's) past the right margin; over the
///   box when there is no room below; beside the box when neither side has room.
/// - From a dot: at the press, down (top = the press row) when the box is above its node, up
///   (bottom = the press row) when it is below, flipped left (right edge = the press column) past
///   the right margin; beside the box when that side has no room — `box_gap` right of it, or
///   left of it past the right margin — its top at the press row.
/// - With no box: at the press, flipped left and up at the margins.
fn away_from_box(
    at: Point,
    offset: Vector,
    size: Size,
    window: Size,
    shown: Option<&BoxAt>,
    (box_gap, button_gap): (f32, f32),
) -> Rectangle {
    let m = WINDOW_MARGIN_PLACEHOLDER;
    let (w, h) = (size.width, size.height);
    let (x, y) = (at.x.floor(), at.y.floor());
    let fits_x = |left: f32| left + w <= window.width - m;
    let fits_y = |top: f32| top >= m && top + h <= window.height - m;
    let keep = |left: f32, top: f32| {
        let clamp = |v: f32, len: f32, total: f32| v.min(total - m - len).max(m);
        Rectangle::new(
            Point::new(clamp(left, w, window.width), clamp(top, h, window.height)),
            size,
        )
    };
    let (right, left) = (x + offset.x, x - offset.x - w);
    let (down, up) = (y + offset.y, y - offset.y - h);
    let from_press = if fits_x(right) { right } else { left };
    let beside = |b: &BoxAt, top: f32| {
        let after = b.rect.x + b.rect.width + box_gap;
        let before = b.rect.x - box_gap - w;
        keep(if fits_x(after) { after } else { before }, top)
    };
    match shown {
        None => keep(from_press, if fits_y(down) { down } else { up }),
        Some(b) if b.takes_pointer && covers(b.rect, at) => {
            let button = b.button.unwrap_or(b.rect);
            let x = if fits_x(button.x) {
                button.x
            } else {
                button.x + button.width - w
            };
            let under = b.rect.y + b.rect.height + button_gap;
            let over = b.rect.y - button_gap - h;
            if fits_y(under) {
                keep(x, under)
            } else if fits_y(over) {
                keep(x, over)
            } else {
                beside(b, down)
            }
        }
        Some(b) => {
            let top = if b.below { up } else { down };
            if fits_y(top) {
                keep(from_press, top)
            } else {
                beside(b, down)
            }
        }
    }
}

/// Where the menu of `open`, laid out as `laid`, lies in a `window` window on `regions` with row
/// `sub`'s submenu open, its band's hover box `shown` ([`BoxAt::for_menu`]): the Help menu where
/// `help::place` hangs it, its size list beside it; the grip's window size list where
/// `window_size::place` puts it, its scaling list beside it, upward; the band and background menus by
/// [`Place::opened`]. The layer's place, and the one the tests that press a row read.
#[must_use]
pub fn place_of(
    open: Open,
    laid: &Laid,
    sub: Option<usize>,
    (regions, window): (&Regions, Size),
    shown: Option<&BoxAt>,
) -> Place {
    match open.target {
        // From `?` the size list is its submenu (rule 3: first row level with `Window
        // size`, left of `?` at the margin) and the scaling list the third box continuing left
        // (`Placed::of`), never upward.
        Target::Help(_) => {
            let outer = super::help::place(laid.size, regions, window);
            Place::around(outer, laid, sub, window)
        }
        // The grip's list (`Opener::Grip`, the only opener): its scaling list upward.
        Target::WindowSize(_) => {
            let outer = super::window_size::place(laid.size, regions, window);
            upward(Place::around(outer, laid, sub, window), laid)
        }
        // Under the preset name (`menus::presets::anchor`), never a submenu.
        Target::Presets => {
            let at = super::presets::anchor(regions, window).map_or(Point::ORIGIN, |(at, _)| at);
            Place {
                outer: Rectangle::new(at, laid.size),
                sub: None,
            }
        }
        Target::Band(_) | Target::Background => Place::opened(open.at, laid, sub, window, shown),
    }
}

/// `place` with its open submenu moved up so that its **last** row is level with its parent row,
/// kept inside the window's top margin: the scaling list of the size list the resize grip opens
/// (the one departure from the submenu rule: a first row level with `Scaling` would run past H − 4 at
/// every height — this list only, never
/// `submenu_placement_on`'s rule). Its side and x are [`Place::around`]'s.
fn upward(place: Place, laid: &Laid) -> Place {
    let sub = place.sub.and_then(|(parent, rect)| {
        let from = parent_from(laid.form, place.outer, &laid.items, parent)?;
        let bottom = from.y + from.height + laid.form.pad.inset();
        let y = (bottom - rect.height).max(WINDOW_MARGIN_PLACEHOLDER);
        Some((parent, Rectangle { y, ..rect }))
    });
    Place { sub, ..place }
}

/// The open menu's place in `app` in a `window` window, laid out as `laid` with row `sub`'s
/// submenu open: [`place_of`] with the app's opening, layout and hover box, as its layer has it
/// while the box is the one shown when the menu opened (the layer keeps that one, [`BoxKey`]).
#[cfg(test)]
#[must_use]
pub fn place_in_app(
    app: &crate::app::SauceApp,
    laid: &Laid,
    sub: Option<usize>,
    window: Size,
) -> Place {
    let open = app.context_menu().current().expect("a menu is open");
    let shown = BoxAt::for_menu(open.target, app.param_display().as_ref(), window);
    place_of(open, laid, sub, (app.regions(), window), shown.as_ref())
}

/// The third box of `place` (laid out as `laid`, its submenu open) with row `row`'s box of that
/// submenu open, in a `window` window, as the layer places it ([`Placed::of`]): the outer rect.
#[cfg(test)]
#[must_use]
pub fn third_of(place: Place, laid: &Laid, row: usize, window: Size) -> Option<Rectangle> {
    Placed::of(place, laid, Some(row), window)
        .third
        .map(|(_, r)| r)
}

/// The rows of [`third_of`]'s box, top to bottom (separators included); none when it is closed.
#[cfg(test)]
#[must_use]
pub fn third_rows(place: Place, laid: &Laid, row: usize, window: Size) -> Vec<Rectangle> {
    let (Some((parent, _)), Some(outer)) = (place.sub, third_of(place, laid, row, window)) else {
        return Vec::new();
    };
    let items = laid.deep(parent, row).map_or(&[][..], |(items, _)| items);
    light::item_rects_on(laid.form, outer, items).collect()
}

/// Rows per box in [`Routing`]'s row numbers ([`routing_row`]): wide enough that only the
/// window's room limits how many presets the list shows (P-5; at 1968 × 1002 well past 256).
const SUB_ROWS: usize = 1 << 16;

/// How many rows of a menu [`Routing`] can number: rows `0 .. MENU_ROWS` (every row below
/// `SUB_ROWS − 1`, [`routing_row`]). `menus::presets::split` places no row past it.
pub(crate) const MENU_ROWS: usize = SUB_ROWS - 1;

// The deepest row number (`routing_row` of a third-box row, < SUB_ROWS³) fits a `usize`.
const _: () = assert!(SUB_ROWS.checked_pow(3).is_some());

/// A row of the open path: row `i` of the menu, row `j` of row `i`'s submenu, row `k` of row
/// `j`'s submenu in it (the third box).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowAt {
    Main(usize),
    Sub(usize, usize),
    Third(usize, usize, usize),
}

/// The open submenus' parent rows: the menu's, and the submenu's whose box is open (at most two).
pub(crate) type Path = (usize, Option<usize>);

/// [`Routing`]'s row number of `at`, in base [`SUB_ROWS`] with each parent row + 1: a menu row
/// `i` is `i`, row `j` of row `i`'s submenu `SUB_ROWS · (i + 1) + j`, row `k` of the third box
/// `SUB_ROWS · (SUB_ROWS · (i + 1) + j + 1) + k` (every row below `SUB_ROWS − 1`). [`row_at`]
/// reads it back.
fn routing_row(at: RowAt) -> usize {
    match at {
        RowAt::Main(i) => i,
        RowAt::Sub(i, j) => SUB_ROWS * (i + 1) + j,
        RowAt::Third(i, j, k) => SUB_ROWS * (SUB_ROWS * (i + 1) + j + 1) + k,
    }
}

/// The row of [`Routing`]'s row number `row` ([`routing_row`]).
fn row_at(row: usize) -> RowAt {
    let (rest, leaf) = (row / SUB_ROWS, row % SUB_ROWS);
    match (rest / SUB_ROWS, rest % SUB_ROWS) {
        (0, 0) => RowAt::Main(leaf),
        (_, 0) | (0, _) => RowAt::Sub(rest - 1, leaf),
        (top, mid) => RowAt::Third(top - 1, mid - 1, leaf),
    }
}

/// The row of the menu of `rows` at `at`.
fn row_of(rows: &[Row], at: RowAt) -> Option<&Row> {
    let sub = |i: usize| rows.get(i)?.submenu();
    match at {
        RowAt::Main(i) => rows.get(i),
        RowAt::Sub(i, j) => sub(i)?.get(j),
        RowAt::Third(i, j, k) => sub(i)?.get(j)?.submenu()?.get(k),
    }
}

/// The routing spot of `hit` on the open menu of `rows` with `path` open: a row only for a row
/// that can be chosen (an enabled action), so a separator, a disabled row and a ▸ row are frame
/// and choose nothing at every depth (rule 2).
fn spot(rows: &[Row], path: Option<Path>, hit: Hit) -> Spot {
    let at = match (hit, path) {
        (Hit::Outside, _) => return Spot::Outside,
        (Hit::Main(i), _) => RowAt::Main(i),
        (Hit::Sub(j), Some((i, _))) => RowAt::Sub(i, j),
        (Hit::Third(k), Some((i, Some(j)))) => RowAt::Third(i, j, k),
        _ => return Spot::Frame,
    };
    match row_of(rows, at).and_then(Row::command) {
        Some(_) => Spot::Row(routing_row(at)),
        None => Spot::Frame,
    }
}

/// The command of routing row `row` ([`routing_row`]) of the menu of `rows`.
fn command_at(rows: &[Row], row: usize) -> Option<Command> {
    row_of(rows, row_at(row))?.command()
}

/// Rule 3, a move: the open path of the menu of `rows` after the pointer moves onto `hit` with
/// `path` open. Onto a ▸ row at depth d its box opens and every deeper box closes; onto any other
/// row at depth d (a separator, a greyed row) every box deeper than d closes; onto the parent row
/// of an open box the whole path stays (INFERRED: today's depth-1 rule generalised); onto a frame,
/// the third box or outside nothing changes. Every box opens at once (INFERRED, below).
fn moved(rows: &[Row], path: Option<Path>, hit: Hit) -> Option<Path> {
    let opens = |row: Option<&Row>| row.and_then(Row::submenu).is_some();
    match (hit, path) {
        (Hit::Main(i), Some((parent, _))) if parent == i => path,
        (Hit::Main(i), _) => opens(rows.get(i)).then_some((i, None)),
        (Hit::Sub(j), Some((i, deeper))) if deeper != Some(j) => {
            let row = rows
                .get(i)
                .and_then(Row::submenu)
                .and_then(|sub| sub.get(j));
            Some((i, opens(row).then_some(j)))
        }
        _ => path,
    }
}

/// Rule 3, a frame drawn with the pointer at rest on `hit`: a ▸ row's box opens as a move there
/// would open it ([`moved`]); no box ever closes.
fn rested(rows: &[Row], path: Option<Path>, hit: Hit) -> Option<Path> {
    let next = moved(rows, path, hit);
    let opened = match (hit, next) {
        (Hit::Main(i), Some((parent, _))) => parent == i,
        (Hit::Sub(j), Some((_, deeper))) => deeper == Some(j),
        _ => false,
    };
    if opened { next } else { path }
}

/// The open menu as the layer sees it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Menu<'a> {
    /// Which opening, for what, where.
    pub(crate) open: Open,
    /// Its rows.
    pub(crate) rows: &'a [Row],
    /// Its layout.
    pub(crate) laid: &'a Laid,
    /// Its band's hover box, for a band menu ([`BoxAt::for_menu`]).
    pub(crate) shown: Option<BoxAt>,
}

/// What [`Core::event`] asks of the widget.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Out {
    /// A message for the app.
    pub(crate) publish: Option<Event>,
    /// Whether the event goes no further.
    pub(crate) capture: bool,
    /// For a press: whether it closed the menu and goes on under the shield's rule ([`Shield`]:
    /// taken unless on a dot the parameter box does not cover, or a left press on the empty
    /// display or the overall curve); a right press goes on to the display (rule 5).
    pub(crate) passed: Option<bool>,
    /// Whether a frame is needed (the lit row or the submenu changed).
    pub(crate) redraw: bool,
}

/// The pointer and key rules of the layer, pure (no iced tree or shell): the open-menu routing
/// ([`Routing::light`], the range drop-down's), the double-click pairing, the buttons held from
/// presses that went past the layer, whether the event being handled is a release that goes on
/// (read by `mouse_interaction`), the open submenus (a [`Path`]), the row under the pointer and whether the
/// pointer has left the window since, where the menu last was (rule 7), the right release it
/// owes for a right press it took during a held left press, whether the display holds a left
/// press of its own (the app's, rule 8), and the held right press that went past it with the menu
/// that press opened (rule 2).
#[derive(Clone, Debug)]
pub(crate) struct Core {
    routing: Routing,
    pairing: Pairing,
    pub(crate) held: u8,
    swallowed: u8,
    pub(crate) display_held: bool,
    passing: bool,
    sub: Option<(u64, Path)>,
    pointer: Option<(u64, Hit)>,
    left: bool,
    last: Option<Placed>,
    /// The preset list's further columns where the menu last was (rule 7, beside `last`).
    last_columns: Vec<Rectangle>,
    right: Option<RightPress>,
}

/// The right press that went past the layer, while it is held: the menu it opened (rule 2).
#[derive(Clone, Copy, Debug, PartialEq)]
enum RightPress {
    /// No menu has shown since the press other than the one open at it (`None`: none was).
    Pending(Option<u64>),
    /// The menu of this serial showed first after the press, with no other press between.
    Opened(u64),
}

impl Default for Core {
    fn default() -> Self {
        Self {
            routing: Routing::light(),
            pairing: Pairing::default(),
            held: 0,
            swallowed: 0,
            display_held: false,
            passing: false,
            sub: None,
            pointer: None,
            left: false,
            last: None,
            last_columns: Vec::new(),
            right: None,
        }
    }
}

impl Core {
    /// The submenu open on the menu of `serial`: its parent row.
    pub(crate) fn sub_of(&self, serial: u64) -> Option<usize> {
        self.path_of(serial).map(|(i, _)| i)
    }

    /// The submenus open on the menu of `serial` (keyed by the opening: a stale path never
    /// shows on a new one).
    pub(crate) fn path_of(&self, serial: u64) -> Option<Path> {
        self.sub.filter(|&(s, _)| s == serial).map(|(_, path)| path)
    }

    /// Whether the menu of `serial` is open as far as the layer knows (not closed by it in this
    /// event batch).
    #[must_use]
    pub(crate) fn is_open(&self, serial: u64) -> bool {
        self.routing.is_open(serial)
    }

    /// Whether the event just handled is a release that goes on beneath (rule 6).
    #[must_use]
    pub(crate) fn passing(&self) -> bool {
        self.passing
    }

    /// The lit rows of the menu of `serial`, one per box of the open path: the menu's and the
    /// submenu's (the row under the pointer, else the open box's parent) and the third box's (the
    /// row under the pointer). `draw_box` lights only a row that can be.
    #[must_use]
    pub(crate) fn lit(&self, serial: u64) -> Lit {
        let pointer = self.pointer.filter(|&(s, _)| s == serial && !self.left);
        let (sub, deeper) = self
            .path_of(serial)
            .map_or((None, None), |(i, j)| (Some(i), j));
        match pointer.map(|(_, hit)| hit) {
            Some(Hit::Main(i)) => (Some(i), None, None),
            Some(Hit::Sub(j)) => (sub, Some(j), None),
            Some(Hit::Third(k)) => (sub, deeper, Some(k)),
            _ => (sub, deeper, None),
        }
    }

    /// The rows of the menu of `serial` under the pointer, one per box of the open path. The list
    /// form lights only these; an open box's parent row takes its own look
    /// (`--mn-open`) when the pointer is not on it.
    #[must_use]
    pub(crate) fn pointed(&self, serial: u64) -> Lit {
        let pointer = self.pointer.filter(|&(s, _)| s == serial && !self.left);
        match pointer.map(|(_, hit)| hit) {
            Some(Hit::Main(i)) => (Some(i), None, None),
            Some(Hit::Sub(j)) => (None, Some(j), None),
            Some(Hit::Third(k)) => (None, None, Some(k)),
            _ => (None, None, None),
        }
    }

    /// The place of `menu` in a `window` window on `regions`, the app's, with its submenu as the
    /// layer has it ([`place_of`]).
    #[must_use]
    pub(crate) fn place(&self, menu: &Menu<'_>, regions: &Regions, window: Size) -> Place {
        let sub = self.sub_of(menu.open.serial);
        let shown = menu.shown.as_ref();
        place_of(menu.open, menu.laid, sub, (regions, window), shown)
    }

    /// [`Core::place`] with the third box of the path the layer has open ([`Placed::of`]).
    #[must_use]
    pub(crate) fn placed(&self, menu: &Menu<'_>, regions: &Regions, window: Size) -> Placed {
        let deeper = self.path_of(menu.open.serial).and_then(|(_, j)| j);
        Placed::of(self.place(menu, regions, window), menu.laid, deeper, window)
    }

    /// `event` with the app's open `menu` (or none) in a `window` window on the app's `regions`,
    /// the pointer at `at` (window coordinates; `None`: no pointer).
    pub(crate) fn event(
        &mut self,
        menu: Option<&Menu<'_>>,
        regions: &Regions,
        window: Size,
        at: Option<Point>,
        event: &IcedEvent,
    ) -> Out {
        // For this event only: a release that goes on sets it again.
        self.passing = false;
        let serial = menu.map(|m| m.open.serial);
        // Rule 2: the first menu to show after a held right press went past the layer, other than
        // the one open at that press, is the one the press opened (the display opens it on the
        // press; the layer sees it from the next event).
        if let (Some(RightPress::Pending(before)), Some(s)) = (self.right, serial)
            && before != Some(s)
        {
            self.right = Some(RightPress::Opened(s));
        }
        let open = serial.filter(|&s| self.routing.is_open(s));
        let place = menu.map(|m| self.placed(m, regions, window));
        if place.is_some() {
            self.last = place;
        }
        if let Some(m) = menu {
            let further = m.laid.columns.as_ref().map_or(&[][..], |c| &c.further);
            let rects = further.iter().map(|(r, _, _)| r);
            // Copied only when they changed: no allocation per event.
            if !self.last_columns.iter().eq(rects.clone()) {
                self.last_columns = rects.copied().collect();
            }
        }
        let last_covers = |p: Point| {
            self.last.is_some_and(|pl| pl.covers(p))
                || self.last_columns.iter().any(|&r| covers(r, p))
        };
        let hit = match (menu, place, at) {
            (Some(m), Some(pl), Some(p)) => pl.hit(m.laid, p),
            // Closed: only whether the menu last open is there (rule 7).
            (None, _, Some(p)) if last_covers(p) => Hit::Frame,
            _ => Hit::Outside,
        };
        let spot = match (menu, open) {
            (Some(m), Some(s)) => spot(m.rows, self.path_of(s), hit),
            _ if hit == Hit::Outside => Spot::Outside,
            _ => Spot::Frame,
        };
        let before = open.map(|s| (self.lit(s), self.path_of(s)));
        let sub_before = open.map(|s| self.sub_of(s));
        let rows = menu.map_or(&[][..], |m| m.rows);
        let mut out = Out::default();
        match event {
            IcedEvent::Mouse(e) => self.mouse(&mut out, e, at, spot, (serial, open), (rows, hit)),
            // Rule 5 — as the range drop-down's (measured): Escape closes it.
            IcedEvent::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(key::Named::Escape),
                ..
            }) => {
                if let Some(s) = open
                    && self.routing.hide(s)
                {
                    out.publish = Some(Event::Dismiss(s));
                    out.capture = true;
                }
            }
            // Rule 5 — as the range drop-down's (measured): a click outside the plug-in closes it;
            // here the window losing the keyboard focus.
            IcedEvent::Window(window::Event::Unfocused) => {
                if let Some(s) = open
                    && self.routing.hide(s)
                {
                    out.publish = Some(Event::Dismiss(s));
                }
            }
            // A frame drawn for another reason lights the row under the pointer then, and opens
            // the box of a ▸ row under it at any depth, closing none (rule 3, [`rested`]).
            IcedEvent::Window(window::Event::RedrawRequested(_)) => {
                if let Some(s) = open.filter(|_| !self.left && at.is_some()) {
                    self.pointer = Some((s, hit));
                    if let Some(path) = rested(rows, self.path_of(s), hit) {
                        self.sub = Some((s, path));
                    }
                }
            }
            _ => {}
        }
        let after = open.map(|s| (self.lit(s), self.path_of(s)));
        let pointer = matches!(event, IcedEvent::Mouse(_));
        out.redraw = pointer && before != after;
        // The Help menu's open submenu, published when its parent row changed (a deeper box
        // opening under the same parent publishes nothing). Only the two arms that change
        // `self.sub` (a move, a frame at rest) and only when nothing else is published: a
        // Dismiss / Choose closes the opening, which the app's serial check reads instead
        // It changes no capture, press or held state.
        let help = menu.is_some_and(|m| matches!(m.open.target, Target::Help(_)));
        let resting = matches!(
            event,
            IcedEvent::Mouse(mouse::Event::CursorMoved { .. })
                | IcedEvent::Window(window::Event::RedrawRequested(_))
        );
        if let Some(s) = open.filter(|_| help && resting && out.publish.is_none()) {
            let sub = self.sub_of(s);
            if sub_before != Some(sub) {
                out.publish = Some(Event::Submenu(s, sub));
            }
        }
        out
    }

    /// A mouse `event` with the pointer at `at` on `spot` / `hit`, the app's menu of `serial`,
    /// `open` if the layer has not closed it, its `rows`.
    fn mouse(
        &mut self,
        out: &mut Out,
        event: &mouse::Event,
        at: Option<Point>,
        spot: Spot,
        (serial, open): (Option<u64>, Option<u64>),
        (rows, hit): (&[Row], Hit),
    ) {
        // Rule 8: while a left press that went past the layer is held, other than the display's
        // own, a right press and exactly its release go no further.
        let left_held = self.held & bit(mouse::Button::Left) != 0;
        match *event {
            mouse::Event::ButtonPressed(mouse::Button::Right)
                if left_held && !self.display_held =>
            {
                self.right = None;
                self.swallowed |= bit(mouse::Button::Right);
                out.passed = Some(false);
                out.capture = true;
                return;
            }
            // A new press of a button whose release was owed means that release was lost.
            mouse::Event::ButtonPressed(b) => self.swallowed &= !bit(b),
            mouse::Event::ButtonReleased(b) if self.swallowed & bit(b) != 0 => {
                self.swallowed &= !bit(b);
                out.capture = true;
                return;
            }
            // A right press ends at the window's edge (below), so does what is owed for it, and
            // its release opens nothing any more (rule 2).
            mouse::Event::CursorLeft => {
                self.swallowed = 0;
                self.right = None;
            }
            _ => {}
        }
        // Rule 2: the release of a left press that went past the layer (⌄ of the parameter box,
        // which opened the menu on that press) chooses nothing wherever it lands,
        // also on a row an earlier press left behind (its release lost); it goes on (rule 6).
        // INFERRED (the opening press's release; unmeasured)
        let spot = match *event {
            mouse::Event::ButtonReleased(mouse::Button::Left) if left_held => Spot::Frame,
            _ => spot,
        };
        let (routing, pairing) = (&mut self.routing, &mut self.pairing);
        let (routed, mut capture) = route_paired(routing, pairing, event, at, serial, spot);
        if let Some(s) = serial {
            out.publish = match routed {
                Some(RowEvent::Choose(row)) => command_at(rows, row).map(|c| Event::Choose(s, c)),
                // Rule 5 — as the range drop-down's (measured): the press outside goes on.
                Some(RowEvent::Dismiss) => Some(Event::Dismiss(s)),
                None => None,
            };
        }
        match *event {
            mouse::Event::ButtonPressed(b) => {
                let dismissed = matches!(routed, Some(RowEvent::Dismiss));
                out.passed = Some(dismissed && !capture && b != mouse::Button::Right);
                // A press that went past the layer holds its button down there (rule 6).
                self.held = match capture {
                    true => self.held & !bit(b),
                    false => self.held | bit(b),
                };
                // Rule 2: a right press that went past may open the next menu; any other press
                // before that menu shows may be the one that opens it (⌄'s), so the right press
                // has opened none.
                self.right = match (b, self.right) {
                    (mouse::Button::Right, _) if !capture => Some(RightPress::Pending(serial)),
                    (mouse::Button::Right, _) | (_, Some(RightPress::Pending(_))) => None,
                    (_, kept) => kept,
                };
            }
            mouse::Event::ButtonReleased(b) => {
                let held = self.held & bit(b) != 0;
                self.held &= !bit(b);
                let opened = match (b, self.right) {
                    (mouse::Button::Right, Some(RightPress::Opened(s))) => Some(s),
                    _ => None,
                };
                if b == mouse::Button::Right {
                    self.right = None;
                }
                // Rule 2: the opening right press, released on an enabled row (of the menu or the
                // open submenu), chooses it; released elsewhere the menu stays open. Its release
                // goes on either way (rule 6). Any other right release chooses nothing and goes on
                // (a right press the parameter box took, then
                // ⌄'s left press opened the menu). INFERRED: the range drop-down's
                // press-drag-release (an open check).
                if b == mouse::Button::Right
                    && held
                    && let (Some(s), Spot::Row(row)) = (open, spot)
                    && opened == Some(s)
                    && self.routing.hide(s)
                {
                    out.publish = command_at(rows, row).map(|c| Event::Choose(s, c));
                }
            }
            // Rule 4 — as the range drop-down's (measured): no wheel beneath while it is open.
            mouse::Event::WheelScrolled { .. } => capture |= open.is_some(),
            // Rules 3 and 4: the submenus follow the pointer ([`moved`]); no move goes beneath.
            mouse::Event::CursorMoved { .. } => {
                if let Some(s) = open {
                    self.left = false;
                    // INFERRED: a measured trace saw Shape ▸'s submenu open after a 1.0 s
                    // hover; the delay is unmeasured, every box opens at once (an open check).
                    self.sub = moved(rows, self.path_of(s), hit).map(|path| (s, path));
                    self.pointer = Some((s, hit));
                    capture = true;
                }
            }
            // A right or middle press ends at the window's edge, as on the display.
            mouse::Event::CursorLeft => {
                self.held &= bit(mouse::Button::Left);
                self.left = true;
            }
            mouse::Event::CursorEntered => {}
        }
        // Rule 6: a release the layer does not take goes on with the cursor (`mouse_interaction`
        // is `None` for it), so the display ends that press.
        self.passing = matches!(event, mouse::Event::ButtonReleased(_)) && !capture;
        out.capture = capture;
    }
}

/// What the layer shows: the open menu, its rows and the row carrying the preset list's
/// `Default` tag (none for every other menu).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Model {
    pub(crate) open: Open,
    pub(crate) rows: Vec<Row>,
    pub(crate) tagged: Option<usize>,
}

/// The menu layer: always in the tree; closed, it draws nothing and takes only the presses of
/// rules 7 and 8.
pub struct ContextLayer {
    pub(crate) model: Option<Model>,
    /// Set for each press: whether it closed the menu and goes on ([`Shield`]).
    pub(crate) passed: Rc<Cell<bool>>,
    /// Whether the display holds a left press of its own (rule 8).
    pub(crate) display_held: bool,
    /// The app's layout: its menus are measured in its type and laid out in its lists
    /// ([`Laid::on`]).
    pub(crate) regions: &'static Regions,
    /// The hover box the app shows: a band menu's place reads its band's ([`BoxAt`]).
    pub(crate) shown: Option<crate::param_display::Model>,
}

/// The layer for `menu` over `eq`, filling the window, and its [`Shield`] for the stack just above
/// the display (`menus::range`'s widget and rule: of a press that closed the menu it sees only
/// what reaches the display and the parameter box `shown`, and takes it unless it lands on a dot
/// that box at full strength does not cover or is a left press on the empty display or the
/// overall curve), and a [`Passed`] look at the cell that shield reads
/// (every press the layer sees writes it: rule 8's swallowed right press, or `Core::mouse`'s press
/// arm), for a box between them; `clipboard`: read while a menu is open, for "Paste";
/// `display_held`: whether the display's machine holds a left press (rule 8); `regions`: the
/// app's layout, which the shield's hit test and the menus' measure read; `presets`: what the
/// preset list shows (the listing and default the app read when it opened, the loaded preset's
/// name and whether it is dimmed), which that list's rows and tag read (`menus::presets::Listed`);
/// `style`: the spectrum's colour style in force, which the `?` menu's analyzer colours list
/// checks.
#[must_use]
#[allow(clippy::too_many_arguments)] // One input per thing the layer shows; a bundle would only rename them.
pub fn view<'a>(
    menu: ContextMenu,
    eq: &'a EqState,
    regions: &'static Regions,
    clipboard: &BandClipboard,
    display_held: bool,
    presets: super::presets::Listed<'_>,
    shown: Option<crate::param_display::Model>,
    style: crate::graph::draw::analyzer::AnalyzerStyle,
) -> (Element<'static, Message>, Element<'a, Message>, Passed) {
    let passed = Rc::new(Cell::new(false));
    let look = Passed::new(&passed);
    let model = menu.current().map(|open| match open.target {
        Target::Presets => Model {
            open,
            rows: presets.rows(),
            tagged: Some(presets.tagged_row()),
        },
        target => Model {
            open,
            rows: items::rows_for(eq, target, &clipboard.bands(), style),
            tagged: None,
        },
    });
    let layer = ContextLayer {
        model,
        passed: Rc::clone(&passed),
        display_held,
        regions,
        shown,
    };
    (
        Element::new(layer),
        // Rule 5: a left press on the empty display or the overall curve that closes any of its
        // menus goes on to the display (traced for `?` and for the others).
        Element::new(Shield::new(eq, regions, shown, passed)),
        look,
    )
}

/// Widget state: the rules ([`Core`]), the rows last measured and the type they were measured
/// in, their layout and a count of the measurements, the cache and what it drew.
#[derive(Default)]
pub(crate) struct State {
    core: Core,
    pub(crate) laid: Option<(Vec<Row>, TextMeasure, Laid)>,
    pub(crate) measured: u64,
    boxed: Option<(BoxKey, Option<BoxAt>)>,
    cache: canvas::Cache,
    drawn: RefCell<Option<Drawn>>,
}

/// When a band menu's [`BoxAt`] is worked out: once per opening (its `serial`), from the box
/// shown then, so the menu's place and press rectangles stay where it opened while the band's
/// parameters change under it (rule 2: the opening release chooses the row it lands on); again
/// for a new window size.
type BoxKey = (u64, Size);

/// What a cached frame shows: the opening, the measurement of its rows, where, its lit rows (no
/// row text: a new measurement stands for new rows, so the key is copied, not cloned) and the
/// palette it was filled in.
type Drawn = (u64, u64, Placed, Lit, &'static crate::theme::Palette);

/// One row per box of the open path: the menu's, the submenu's, the third box's.
type Lit = (Option<usize>, Option<usize>, Option<usize>);

impl State {
    /// The open menu of `model` as [`Core`] sees it, once measured.
    fn menu<'a>(&'a self, model: Option<&'a Model>) -> Option<Menu<'a>> {
        let model = model?;
        let (rows, _, laid) = self.laid.as_ref()?;
        (*rows == model.rows).then_some(Menu {
            open: model.open,
            rows: &model.rows,
            laid,
            shown: self.shown(model),
        })
    }

    /// The band's box of the menu of `model`, as [`Widget::layout`] worked it out when the menu
    /// opened.
    fn shown(&self, model: &Model) -> Option<BoxAt> {
        let ((serial, _), shown) = self.boxed.as_ref()?;
        shown.filter(|_| *serial == model.open.serial)
    }
}

impl Widget<Message, Theme, Renderer> for ContextLayer {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    /// Fills the window; measures the open menu's labels in the layout's type when its rows
    /// changed.
    fn layout(&mut self, tree: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        let state = tree.state.downcast_mut::<State>();
        // Keyed on the rows, the type they are measured in and the lists they are laid out in
        // (`Regions::text`, `Regions::lists`): the same rows under a layer on other regions
        // (another app on the same widget tree) measure again.
        // The preset list is laid out with the window too ([`Laid::presets`]).
        let (text, lists) = (self.regions.text, &self.regions.lists);
        let window = limits.max();
        if let Some(m) = &self.model
            && state.laid.as_ref().is_none_or(|(rows, measure, laid)| {
                *rows != m.rows
                    || *measure != text
                    || !laid.is_in(lists)
                    || !laid.is_for(window)
                    || laid.tagged() != m.tagged
            })
        {
            let laid = match m.open.target {
                Target::Presets => Laid::presets(&m.rows, self.regions, window, m.tagged),
                _ => Laid::on(&m.rows, self.regions),
            };
            state.laid = Some((m.rows.clone(), text, laid));
            state.measured += 1;
        }
        // A band menu's box, placed in the window the layer fills: fixed for the
        // opening ([`BoxKey`]).
        if let Some(m) = &self.model {
            let key = (m.open.serial, window);
            if state.boxed.as_ref().is_none_or(|(k, _)| *k != key) {
                let shown = BoxAt::for_menu(m.open.target, self.shown.as_ref(), window);
                state.boxed = Some((key, shown));
            }
        }
        layout::Node::new(window)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &IcedEvent,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let window = match event {
            IcedEvent::Window(window::Event::Resized(size)) => *size,
            _ => layout.bounds().size(),
        };
        let at = cursor.position_in(layout.bounds());
        let shown = self.model.as_ref().and_then(|m| state.shown(m));
        let (core, menu) = {
            let State { core, laid, .. } = state;
            let menu = self.model.as_ref().zip(laid.as_ref());
            let menu = menu.filter(|(m, (rows, _, _))| *rows == m.rows);
            let menu = menu.map(|(m, (_, _, laid))| Menu {
                open: m.open,
                rows: &m.rows,
                laid,
                shown,
            });
            (core, menu)
        };
        core.display_held = self.display_held;
        let out = core.event(menu.as_ref(), self.regions, window, at, event);
        if let Some(passed) = out.passed {
            self.passed.set(passed);
        }
        if let Some(event) = out.publish {
            shell.publish(Message::ContextMenu(event));
        }
        if out.capture {
            shell.capture_event();
        }
        if out.redraw {
            shell.request_redraw();
        }
    }

    /// `Idle` anywhere while the menu is open (rule 4), so the layers beneath lose the cursor;
    /// `None` when closed, once the layer closed it (a press outside that goes on finds the
    /// cursor beneath), and for a release that goes on (rule 6).
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let core = &tree.state.downcast_ref::<State>().core;
        let open = self.model.as_ref().map(|m| m.open.serial);
        let open = open.is_some_and(|s| core.is_open(s)) && !core.passing();
        if open && cursor.position_in(layout.bounds()).is_some() {
            mouse::Interaction::Idle
        } else {
            mouse::Interaction::None
        }
    }

    /// The open menu and its open submenus (each drawn over its parent), with the rows [`Core`]
    /// lights.
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let Some(menu) = state.menu(self.model.as_ref()) else {
            return;
        };
        let bounds = layout.bounds();
        let placed = state.core.placed(&menu, self.regions, bounds.size());
        let place = placed.place;
        let lit = state.core.pointed(menu.open.serial);
        let palette = crate::theme::palette();
        let key = Some((menu.open.serial, state.measured, placed, lit, palette));
        if *state.drawn.borrow() != key {
            state.cache.clear();
            *state.drawn.borrow_mut() = key;
        }
        // The list form (the window size lists since part e) where the menu is laid
        // out in it; today's box otherwise (the reference's lists, positions for replaying
        // traces), lit as before.
        let form = menu.laid.form;
        let in_form = matches!(form.pad, ListPad::Wells { .. });
        let open = placed.open_rows();
        type Marks<'m> = &'m [(usize, &'static crate::glyphs::Glyph)];
        // The preset list's `Default` tag (L-10): the tagged item of the box whose items start
        // at row `start` (`None`: the first column).
        let columns = menu.laid.columns.as_ref();
        let tag_in =
            |start: Option<usize>, len: usize| columns.and_then(|c| c.tagged_item(start, len));
        // Each box's lit row, open row and tagged row.
        type Shown = (Option<usize>, Option<usize>, Option<usize>);
        let draw = |f: &mut canvas::Frame,
                    outer,
                    items: &[MenuItem],
                    (lit, open, tag): Shown,
                    marks: Marks| {
            if in_form {
                let (items, mut tags) = tagged(items);
                tags.extend(tag.map(|t| (t, super::presets::DEFAULT_TAG)));
                let shown = ListState {
                    lit,
                    open,
                    marks,
                    tags: &tags,
                    ..ListState::default()
                };
                list::draw_list(f, form, outer, &items, shown);
            } else {
                light::draw_box_on(f, form, outer, items, lit.or(open));
            }
        };
        // The preset list: its first column's lit item, and its further columns, each lit at
        // the pointed row's place in it.
        let first_lit = match columns {
            Some(c) => lit.0.and_then(|row| c.first_item(row)),
            None => lit.0,
        };
        let geometry = state.cache.draw(renderer, bounds.size(), |f| {
            let items = &menu.laid.items;
            let first_tag = tag_in(None, items.len());
            draw(f, place.outer, items, (first_lit, open.0, first_tag), &[]);
            let further = columns.map_or(&[][..], |c| &c.further);
            for (outer, items, start) in further {
                let lit = lit.0.and_then(|row| row.checked_sub(*start));
                let lit = lit.filter(|&j| j < items.len());
                let tag = tag_in(Some(*start), items.len());
                draw(f, *outer, items, (lit, None, tag), &[]);
            }
            if let Some((parent, outer)) = place.sub
                && let Some((items, _)) = menu.laid.sub(parent)
            {
                let sub = menu.rows.get(parent).and_then(Row::submenu);
                draw(f, outer, items, (lit.1, open.1, None), &shape_marks(sub));
                if let Some((row, outer)) = placed.third
                    && let Some((items, _)) = menu.laid.deep(parent, row)
                {
                    let deeper = sub.and_then(|s| s.get(row)).and_then(Row::submenu);
                    draw(f, outer, items, (lit.2, None, None), &shape_marks(deeper));
                }
            }
        });
        renderer.with_translation(Vector::new(bounds.x, bounds.y), |renderer| {
            renderer.draw_geometry(geometry);
        });
    }
}
