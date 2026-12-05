//! The preset list: the light list a left press on the bar's preset name opens (issue #1;
//! P-1 – P-17, P-20, P-22).
//!
//! **Routing.** The list is the right-click layer's fifth target (`menus::context::Target::Presets`):
//! drawn, routed and shielded by that layer under its rules 2 and 4 – 8 as they stand, held in the
//! app's one `ContextMenu` field, so it is never open together with another of that layer's
//! menus, and opening it closes the range drop-down and the shape / slope menu. What is its own:
//! - A left press on the preset name opens it on the press (the `?` rule; `crate::bar`'s
//!   `Routed::presets`, `Message::OpenPresets`); a right press on the name does nothing (P-1).
//!   A press on the name while it is open closes it and the same press opens it again: net, open
//!   (P-9). The opening press's release chooses nothing; a row acts on a left press and its
//!   release on that same row (P-10). Escape, the window losing focus and a press outside close
//!   it; the press outside goes on, as with every light list (P-9).
//! - What it lists is read from disk at each opening (`preset::Store::list`, P-7), never cached:
//!   the app keeps that listing while the list is open and [`rows`] reads it (the target stays
//!   `Copy`).
//! - Three wells (P-2): (1) [`BUILT_IN`]; (2) the saved presets in the store's order (by name
//!   without regard to case, then by bytes: P-3), a file that does not read greyed in its place
//!   (P-8, P-34, P-42), not drawn with no saved preset; (3) the actions `Save`, `Save as` and
//!   `Set as default` (P-20, P-22, P-35), the last greyed while the name is dimmed (P-36) or
//!   the loaded preset's file is gone or greyed (P-35: no file to point at; [`can_set_default`]).
//!   The loaded preset's row carries the check, also while the name is dimmed (P-6).
//! - The [`DEFAULT_TAG`] on exactly one row of wells (1) and (2): the preset a
//!   new instance starts from, the marker's preset while it is listed readable, else
//!   [`BUILT_IN`] ([`tagged_row`], P-37). That row's text room is [`TAG_ROOM_LESS_PX`] less.
//! - Place (P-2, P-5): left = the name's block's left edge, top [`DROP_PX`] under it (y 23 on the
//!   product), width max(n, [`MIN_WIDTH_PX`]); rows in the layout's list form. Presets past
//!   what the first column holds above the window's 4 px margin go into further columns
//!   ([`split`], [`column_xs`]); a name wider than its row's text room is cut, `…` after the
//!   longest start that fits (P-4; `bar::layout::fit_name`).
//! - A pick is a load through the app's load path (P-12 – P-17), `Save` the bar's button (P-20),
//!   `Save as` the save field on the loaded name (P-22), `Set as default` the marker written or
//!   removed (P-35): `SauceApp`'s `take_preset_choice`.
//!
//! The list opens only on a layout whose bar is a top strip with the preset name ([`has_list`]).
//!
//! A greyed row says why it does not load while the pointer is on it, and a failed pick says so
//! under the name: `crate::bar::message`, drawn above the list and taking
//! none of its presses.

use std::ops::Range;

use iced::{Point, Rectangle, Size};

use super::context::items::DELETE;
use super::context::{Command, Row};
use crate::bar::layout::{Capture, Content};
use crate::overlay::constants::WINDOW_MARGIN_PLACEHOLDER;
use crate::preset::BUILT_IN;
use crate::preset::store::Entry;
use crate::regions::{ListForm, Regions};
use crate::widgets::menu::{self as light, MenuItem};

/// The action row that saves over the loaded preset (the bar button's word).
pub const SAVE: &str = "Save";
/// The action row that opens the save field.
pub const SAVE_AS: &str = "Save as";
/// The action row that makes the loaded preset the default.
pub const SET_DEFAULT: &str = "Set as default";
/// The action row that renames the loaded preset's file. Its neighbour `Delete` is the
/// band menu's word, `context::items::DELETE` (one constant).
pub const RENAME: &str = "Rename";
/// The tag on the default preset's row (L-10).
pub const DEFAULT_TAG: &str = "Default";

/// The [`DEFAULT_TAG`]'s room, px: its width at `--fs-label` 10.5 / `--fw-label` 750 (37, L-10).
pub const TAG_W_PX: f32 = 37.0;
/// How much less text room the tagged row has, px: the tag's room and `--sz-row-gap` 6 (L-10:
/// w − 89 against every other row's w − 46).
pub const TAG_ROOM_LESS_PX: f32 = TAG_W_PX + crate::widgets::list::ROW_GAP;

const _: () = assert!(TAG_W_PX == 37.0 && TAG_ROOM_LESS_PX == 43.0);

/// The list's least width, px (`--sz-mn-preset-min-w`): the name's width n where that is
/// wider.
pub const MIN_WIDTH_PX: f32 = 138.0;
/// The list's top this many px under the name's block (y 23 under the block's 3 … 22).
pub const DROP_PX: f32 = 1.0;
/// Between two columns, px.
pub const COLUMN_GAP_PX: f32 = 2.0;
/// Every column keeps this far inside the window.
pub const MARGIN_PX: f32 = WINDOW_MARGIN_PLACEHOLDER;

const _: () = assert!(MIN_WIDTH_PX == 138.0 && DROP_PX == 1.0 && COLUMN_GAP_PX == 2.0);
const _: () = assert!(MARGIN_PX == 4.0);

/// Whether a press on the preset name of `regions` opens the list: the product's top strip with a
/// name item.
#[must_use]
pub fn has_list(regions: &Regions) -> bool {
    matches!(regions.bar.capture, Capture::TopStrip { .. }) && name_block_of(regions).is_some()
}

/// The preset name item of `regions`.
fn name_block_of(regions: &Regions) -> Option<&'static crate::bar::layout::Item> {
    let mut items = regions.bar.items.iter();
    items.find(|i| i.content == Content::PresetName)
}

/// The list's first column at `window` on `regions`: its top-left (the name block's left edge,
/// [`DROP_PX`] under the block) and its width max(n, [`MIN_WIDTH_PX`]); `None` without a name.
/// (394, 23) × 180 at 1187 × 712, (222, 23) × 138 at 920 × 384.
#[must_use]
pub fn anchor(regions: &Regions, window: Size) -> Option<(Point, f32)> {
    let block = name_block_of(regions)?.block_rect(window);
    let top = block.y + block.height + DROP_PX;
    Some((Point::new(block.x, top), block.width.max(MIN_WIDTH_PX)))
}

/// What the open list shows: the listing read at its opening, the loaded preset's name, whether
/// that name is dimmed (the state is not the preset's file) and the default the marker named at
/// the opening (`preset::Store::default_name`).
#[derive(Clone, Copy, Debug)]
pub struct Listed<'a> {
    /// The store's listing (`preset::Listing::entries`).
    pub entries: &'a [Entry],
    /// The loaded preset's name ([`BUILT_IN`] while none is).
    pub loaded: &'a str,
    /// Whether the name is dimmed.
    pub dimmed: bool,
    /// The marker's preset, if it names one whose file exists.
    pub default: Option<&'a str>,
}

impl Listed<'_> {
    /// Its rows ([`rows`]).
    #[must_use]
    pub fn rows(&self) -> Vec<Row> {
        rows(self.entries, self.loaded, self.dimmed)
    }

    /// The row carrying the [`DEFAULT_TAG`] ([`tagged_row`]).
    #[must_use]
    pub fn tagged_row(&self) -> usize {
        tagged_row(self.entries, self.default)
    }
}

/// Which of the edit rows (`Rename`, `Delete`: the preset-edit design's E-1) the list carries after
/// `Set as default`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edits {
    /// The [`RENAME`] row.
    pub rename: bool,
    /// The `Delete` row (`context::items::DELETE`).
    pub delete: bool,
}

impl Edits {
    /// Neither row: the list as 0.2 shipped it.
    pub const NONE: Self = Self {
        rename: false,
        delete: false,
    };
    /// `Rename` alone.
    pub const RENAME: Self = Self {
        rename: true,
        delete: false,
    };
    /// `Rename`, then `Delete`.
    pub const BOTH: Self = Self {
        rename: true,
        delete: true,
    };
}

/// The edit rows the shown list ([`rows`], [`Listed::rows`]) carries: each only once the act it
/// starts has landed (issue #10's review, B5 (a)); the one place that turns them on. Both since
/// the delete confirm's wiring (`Rename` since part 3): five action rows.
pub const SHOWN: Edits = Edits::BOTH;

/// The list's rows for the listing `entries` (the store's, read at the opening) with `loaded` the
/// loaded preset's name: [`rows_with`] carrying the [`SHOWN`] edit rows.
#[must_use]
pub fn rows(entries: &[Entry], loaded: &str, dimmed: bool) -> Vec<Row> {
    rows_with(entries, loaded, dimmed, SHOWN)
}

/// The list's rows for the listing `entries` with `loaded` the loaded preset's name:
/// [`BUILT_IN`] (`Command::Preset(0)`); with any saved preset a separator, then each entry
/// (`Command::Preset(i + 1)` for entry `i`), greyed where it does not read; a separator, `Save`,
/// `Save as`, `Set as default` (greyed unless [`can_set_default`]: P-35, P-36), then as `edits`
/// names them [`RENAME`] and `Delete` (E-1; both greyed unless [`can_edit`], E-2). The loaded
/// preset's row is checked (greyed or not); no action row is.
#[must_use]
pub fn rows_with(entries: &[Entry], loaded: &str, dimmed: bool, edits: Edits) -> Vec<Row> {
    let row = |label: &str, command, enabled| Row::Action {
        label: label.to_owned(),
        command,
        enabled,
        checked: label == loaded && matches!(command, Command::Preset(_)),
    };
    let mut rows = vec![row(BUILT_IN, Command::Preset(0), true)];
    if !entries.is_empty() {
        rows.push(Row::Separator);
        for (i, e) in entries.iter().enumerate() {
            rows.push(row(&e.name, Command::Preset(i + 1), !e.is_greyed()));
        }
    }
    rows.push(Row::Separator);
    rows.push(row(SAVE, Command::SavePreset, true));
    rows.push(row(SAVE_AS, Command::SaveAs, true));
    let set_default = can_set_default(entries, loaded, dimmed);
    rows.push(row(SET_DEFAULT, Command::SetDefault, set_default));
    let edit = can_edit(entries, loaded);
    if edits.rename {
        rows.push(row(RENAME, Command::RenamePreset, edit));
    }
    if edits.delete {
        rows.push(row(DELETE, Command::DeletePreset, edit));
    }
    rows
}

/// Whether `Rename` and `Delete` are enabled over the listing `entries` with `loaded` the loaded
/// preset's name (E-2): a saved preset is loaded — not [`BUILT_IN`], and listed under that name
/// letter for letter (a case variant is not it). A greyed entry counts (F-2: its broken file is
/// what the user may rename or delete); the name being dimmed does not matter (B-2).
#[must_use]
pub fn can_edit(entries: &[Entry], loaded: &str) -> bool {
    loaded != BUILT_IN && entries.iter().any(|e| e.name == loaded)
}

/// Whether `Set as default` is enabled over the listing `entries` with `loaded` the loaded
/// preset's name: not while the name is `dimmed` (P-36), and only with [`BUILT_IN`] loaded or
/// the loaded preset listed and reading — the default is a file, so with the loaded preset's
/// file gone (not listed) or greyed there is nothing to point at (P-35, the orchestrator's
/// ruling, rev. 1).
#[must_use]
pub fn can_set_default(entries: &[Entry], loaded: &str, dimmed: bool) -> bool {
    let reads = |e: &Entry| e.name == loaded && !e.is_greyed();
    !dimmed && (loaded == BUILT_IN || entries.iter().any(reads))
}

/// The row of [`rows`] over `entries` that carries the [`DEFAULT_TAG`] (L-10, P-37): the entry
/// named `default` (the marker's) while it is listed and reads; [`BUILT_IN`]'s row (0) with no
/// default, a default that names [`BUILT_IN`], one no longer listed, or a greyed one.
#[must_use]
pub fn tagged_row(entries: &[Entry], default: Option<&str>) -> usize {
    let listed = |d: &str| entries.iter().position(|e| e.name == d && !e.is_greyed());
    default.and_then(listed).map_or(0, |i| i + 2)
}

/// The preset ‹ (`forward` false) or › loads from `loaded` over the store's listing `entries`:
/// in the list's order ([`BUILT_IN`], then the entries), the next one that reads in that
/// direction, wrapping at the ends; a greyed entry is skipped (P-8), also when it is the loaded
/// one (it steps from its place). A name not listed: › the first ([`BUILT_IN`]), ‹ the last
/// readable one.
#[must_use]
pub fn step_target<'a>(entries: &'a [Entry], loaded: &str, forward: bool) -> &'a str {
    let len = entries.len() + 1;
    let name = |i: usize| entries.get(i.wrapping_sub(1)).map_or(BUILT_IN, |e| &e.name);
    let reads = |i: usize| entry_of(entries, i).is_none_or(|e| !e.is_greyed());
    let at = if loaded == BUILT_IN {
        Some(0)
    } else {
        entries.iter().position(|e| e.name == loaded).map(|i| i + 1)
    };
    // Not listed: from just before the first (›) or just after the last (‹).
    let from = at.unwrap_or(if forward { len - 1 } else { 0 });
    let step = |k: usize| {
        if forward {
            (from + k) % len
        } else {
            (from + len - k % len) % len
        }
    };
    let next = (1..=len).map(step).find(|&i| reads(i)).unwrap_or(0);
    name(next)
}

/// The listing entry a `Command::Preset(index)` row names: `None` for [`BUILT_IN`] (index 0).
#[must_use]
pub fn entry_of(entries: &[Entry], index: usize) -> Option<&Entry> {
    entries.get(index.checked_sub(1)?)
}

/// How the list's `rows` ([`rows`]' shape) fall into columns: the first column's rows (`Flat`,
/// the presets that fit, the actions), then each further column's run of presets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Split {
    /// The first column's rows, top to bottom, as indexes into the rows.
    pub first: Vec<usize>,
    /// The further columns' rows, in the order they are filled ([`column_xs`]' order).
    pub further: Vec<Range<usize>>,
}

/// [`Split`] of `rows` laid out in `form` from the top row `top` in a `window` window: the first
/// column holds as many saved presets as fit with its actions above the window's bottom margin
/// (H − [`MARGIN_PX`]); the rest go into further columns of one well each, as many rows as fit
/// there, as many columns as the presets need and [`column_xs`] finds room for (`room` of them);
/// presets past those are in no column. With its three action rows the first column holds 27
/// saved presets at H 712 and 11 at H 384, a further column 32 and 16. No row
/// past the rows the context layer can number (`context::MENU_ROWS`) is in any column.
#[must_use]
pub fn split(rows: &[Row], form: ListForm, top: f32, window: Size, room: usize) -> Split {
    split_within(rows, form, top, window, room, super::context::MENU_ROWS)
}

/// [`split`] placing only rows `0 .. cap`: a row from `cap` on is in no column.
fn split_within(
    rows: &[Row],
    form: ListForm,
    top: f32,
    window: Size,
    room: usize,
    cap: usize,
) -> Split {
    let seps: Vec<usize> = (rows.iter().enumerate())
        .filter(|(_, r)| matches!(r, Row::Separator))
        .map(|(i, _)| i)
        .collect();
    let presets = match seps[..] {
        [a, b, ..] => a + 1..b,
        _ => 0..0,
    };
    let bottom = window.height - MARGIN_PX - top;
    let base: Vec<MenuItem> = (rows.iter().enumerate())
        .filter(|(i, _)| !presets.contains(i))
        .map(|(_, r)| item_of(r))
        .collect();
    let fixed = light::menu_height_on(form, &base);
    let fits = |space: f32| ((space / form.row).floor().max(0.0)) as usize;
    let kept = fits(bottom - fixed).min(presets.len());
    let first = (0..rows.len().min(cap))
        .filter(|i| !presets.contains(i) || *i < presets.start + kept)
        .collect();
    let per = fits(bottom - 2.0 * form.pad.inset()).max(1);
    let rest = presets.start + kept..presets.end.min(cap).max(presets.start + kept);
    let further = (rest.clone().step_by(per))
        .map(|start| start..(start + per).min(rest.end))
        .take(room)
        .collect();
    Split { first, further }
}

/// A row's item for measuring heights only.
fn item_of(row: &Row) -> MenuItem {
    match row {
        Row::Separator => MenuItem::Separator,
        _ => MenuItem::action("", light::MenuActionId(0)),
    }
}

/// The left edges of the further columns beside a first column at `x`, `width` wide, in a
/// `window` window, in the order they fill: [`COLUMN_GAP_PX`] apart, rightward while a column
/// ends ≥ [`MARGIN_PX`] inside the right edge, then leftward while one starts ≥ [`MARGIN_PX`]
/// inside the left edge. Five at 1187 (576, 758, 940, 212, 30 for the first at 394, 180 wide),
/// four at 920 (362, 502, 642, 82 for the first at 222, 138 wide).
#[must_use]
pub fn column_xs(x: f32, width: f32, window: Size) -> Vec<f32> {
    let step = width + COLUMN_GAP_PX;
    let right = (1..)
        .map(|c| x + step * c as f32)
        .take_while(|&l| l + width <= window.width - MARGIN_PX);
    let left = (1..)
        .map(|c| x - step * c as f32)
        .take_while(|&l| l >= MARGIN_PX);
    right.chain(left).collect()
}

/// The rects of `items` (a column's) in its box `outer`, in `form`.
#[must_use]
pub fn item_rects(form: ListForm, outer: Rectangle, items: &[MenuItem]) -> Vec<Rectangle> {
    light::item_rects_on(form, outer, items).collect()
}

/// A row's text room in a list `width` wide in `form`: the list form's row parts
/// (`widgets::list::row_parts`, width − 46 on the product's form).
#[must_use]
pub fn text_room(form: ListForm, width: f32) -> f32 {
    let row = Rectangle::new(
        Point::ORIGIN,
        Size::new(width - 2.0 * form.pad.inset(), form.row),
    );
    crate::widgets::list::row_parts(row, false).text_room
}

/// The text room of row `row` in a list `width` wide in `form` whose [`DEFAULT_TAG`] is on row
/// `tagged`: [`text_room`], [`TAG_ROOM_LESS_PX`] less on the tagged row (L-10: 91 at 180, 49 at
/// 138).
#[must_use]
pub fn row_room(form: ListForm, width: f32, row: usize, tagged: Option<usize>) -> f32 {
    let less = if tagged == Some(row) {
        TAG_ROOM_LESS_PX
    } else {
        0.0
    };
    text_room(form, width) - less
}

/// `item` with its label cut to `room` px measured by `measure` (P-4): the longest start that
/// fits, then `…` (`bar::layout::fit_name`).
#[must_use]
pub fn cut(item: &MenuItem, room: f32, measure: impl Fn(&str) -> f32) -> MenuItem {
    match item {
        MenuItem::Action {
            label,
            checked,
            enabled,
            id,
        } => MenuItem::Action {
            label: crate::bar::layout::fit_name(label, room, measure).into_owned(),
            checked: *checked,
            enabled: *enabled,
            id: *id,
        },
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preset::PresetError;

    fn entry(name: &str, readable: bool) -> Entry {
        Entry {
            name: name.to_owned(),
            unreadable: (!readable).then_some(PresetError::TooLarge),
        }
    }

    fn product_form() -> ListForm {
        Regions::PRODUCT.lists.form()
    }

    /// P-2 / P-6 / P-8 / P-35: `Flat`, a separator, the entries in their order (a greyed one in
    /// its place, not pickable), a separator, `Save`, `Save as`, `Set as default` (greyed: the
    /// loaded preset's file is greyed, P-35 rev. 1), `Rename` and `Delete` (enabled on a greyed
    /// file, F-2); the loaded preset checked also when greyed; with no entry no second well.
    #[test]
    fn p2_p6_p8_rows_are_flat_the_entries_and_four_actions() {
        let entries = [
            entry("Alpha", true),
            entry("bad", false),
            entry("Zed", true),
        ];
        let rows = rows(&entries, "bad", false);
        let seen: Vec<_> = rows
            .iter()
            .map(|r| (r.label().map(str::to_owned), r.command()))
            .collect();
        let s = |l: &str| Some(l.to_owned());
        assert_eq!(
            seen,
            [
                (s("Flat"), Some(Command::Preset(0))),
                (None, None),
                (s("Alpha"), Some(Command::Preset(1))),
                (s("bad"), None),
                (s("Zed"), Some(Command::Preset(3))),
                (None, None),
                (s("Save"), Some(Command::SavePreset)),
                (s("Save as"), Some(Command::SaveAs)),
                // `bad`, the loaded one, is greyed: no file to point at (P-35, rev. 1).
                (s("Set as default"), None),
                (s("Rename"), Some(Command::RenamePreset)),
                (s("Delete"), Some(Command::DeletePreset)),
            ]
        );
        let checked: Vec<bool> = rows
            .iter()
            .map(|r| matches!(r, Row::Action { checked: true, .. }))
            .collect();
        assert_eq!(
            checked,
            [
                false, false, false, true, false, false, false, false, false, false, false
            ]
        );
        let none = super::rows(&[], "Flat", false);
        assert_eq!(none.len(), 7, "Flat, a separator, five actions: {none:?}");
        assert!(matches!(none[0], Row::Action { checked: true, .. }));
        assert_eq!(entry_of(&entries, 0), None);
        assert_eq!(entry_of(&entries, 3).map(|e| e.name.as_str()), Some("Zed"));
    }

    /// P-2: the first column at (394, 23) × 180 at 1187 × 712 and (222, 23) × 138 at 920 × 384
    /// (n 85 there, so the least width).
    #[test]
    fn p2_the_list_hangs_under_the_name() {
        let at = |w, h| anchor(&Regions::PRODUCT, Size::new(w, h));
        assert_eq!(at(1187.0, 712.0), Some((Point::new(394.0, 23.0), 180.0)));
        assert_eq!(at(920.0, 384.0), Some((Point::new(222.0, 23.0), 138.0)));
        assert!(has_list(&Regions::PRODUCT));
    }

    fn saved(n: usize) -> Vec<Row> {
        let entries: Vec<Entry> = (0..n).map(|i| entry(&format!("p{i:03}"), true)).collect();
        rows(&entries, "Flat", false)
    }

    /// P-5, the list's column rule with five action rows (E-2): the first column holds 25 saved
    /// presets at H 712 (its bottom at 702 ≤ H − 4) and 9 at H 384; a further column 32 and 16;
    /// past them a preset is in no column.
    #[test]
    fn p5_columns_hold_25_then_32_at_712_and_9_then_16_at_384() {
        let form = product_form();
        let at = |rows: &[Row], h: f32, room| split(rows, form, 23.0, Size::new(1187.0, h), room);
        let s = at(&saved(25), 712.0, 5);
        assert_eq!(s.first.len(), 25 + 8);
        assert!(s.further.is_empty());
        let s = at(&saved(26), 712.0, 5);
        assert_eq!(s.first.len(), 25 + 8);
        assert_eq!((s.further.len(), &s.further[0]), (1, &(27..28)));
        let s = at(&saved(100), 712.0, 5);
        assert_eq!(s.further, [27..59, 59..91, 91..102]);
        let s = at(&saved(10), 384.0, 4);
        assert_eq!(s.first.len(), 9 + 8);
        assert_eq!((s.further.len(), &s.further[0]), (1, &(11..12)));
        let s = at(&saved(9 + 16 * 5), 384.0, 4);
        assert_eq!(s.further.len(), 4, "four further columns at most at 920");
        assert_eq!(s.further[0], 11..27);
        // The first column's height: 21 × rows + 28 (three wells), 21 × 6 + 20 = 146 with none
        // (five action rows): 21 s + 154 with s saved presets (E-2).
        let height = |rows: &[Row], s: &Split| {
            let items: Vec<MenuItem> = s.first.iter().map(|&i| item_of(&rows[i])).collect();
            light::menu_height_on(form, &items)
        };
        let full = saved(25);
        assert_eq!(height(&full, &at(&full, 712.0, 5)), 679.0, "23 … 702");
        let none = saved(0);
        assert_eq!(height(&none, &at(&none, 712.0, 5)), 146.0);
        let three = saved(3);
        assert_eq!(height(&three, &at(&three, 712.0, 5)), 217.0);
    }

    /// L-10 / P-37: the tag on the marker's preset while it is listed and reads; on `Flat` with
    /// no marker, a marker naming `Flat`, one whose file is gone (not listed) or greyed.
    #[test]
    fn ds_v02_l10_the_tag_is_on_one_row() {
        let entries = [
            entry("Bright", true),
            entry("Broken", false),
            entry("Lead vocal air", true),
        ];
        assert_eq!(tagged_row(&entries, Some("Lead vocal air")), 4);
        assert_eq!(tagged_row(&entries, Some("Bright")), 2);
        assert_eq!(tagged_row(&entries, None), 0);
        assert_eq!(tagged_row(&entries, Some("Flat")), 0);
        assert_eq!(tagged_row(&entries, Some("Gone")), 0);
        assert_eq!(
            tagged_row(&entries, Some("Broken")),
            0,
            "never a greyed row"
        );
        assert_eq!(tagged_row(&[], Some("Bright")), 0);
        let rows = rows(&entries, "Flat", false);
        assert_eq!(rows[4].label(), Some("Lead vocal air"));
    }

    /// L-10: the tagged row's text room is w − 89 (91 at 180, 49 at 138); every other row's
    /// w − 46; the tag fits its 37 px in the label face.
    #[test]
    fn ds_v02_l10_the_tagged_rows_room() {
        let form = product_form();
        assert_eq!(row_room(form, 180.0, 4, Some(4)), 91.0);
        assert_eq!(row_room(form, 138.0, 0, Some(0)), 49.0);
        assert_eq!(row_room(form, 180.0, 2, Some(4)), 134.0);
        assert_eq!(row_room(form, 138.0, 0, None), 92.0);
        let tag = light::label_width_in(
            DEFAULT_TAG,
            crate::theme::FONT_SEMIBOLD,
            crate::widgets::list::TAG_PX,
        );
        assert!(tag > 30.0 && tag <= TAG_W_PX, "the tag's width {tag}");
    }

    /// P-8: ‹ › skip a greyed entry both ways, also from a loaded name that is now greyed (from
    /// its place); wrap at the ends; a name not listed: › `Flat`, ‹ the last readable one.
    #[test]
    fn p8_steps_skip_greyed_entries() {
        let entries = [
            entry("A", true),
            entry("B", false),
            entry("C", true),
            entry("D", false),
        ];
        let step = |from, forward| step_target(&entries, from, forward);
        assert_eq!(step("A", true), "C", "over B");
        assert_eq!(step("C", false), "A", "over B");
        assert_eq!(step("C", true), "Flat", "over D, wrapping");
        assert_eq!(step("Flat", false), "C", "over D, wrapping");
        assert_eq!(step("Flat", true), "A");
        assert_eq!(step("B", true), "C", "from the greyed one's place");
        assert_eq!(step("B", false), "A");
        assert_eq!(step("D", true), "Flat");
        assert_eq!(step("Gone", true), "Flat");
        assert_eq!(step("Gone", false), "C", "the last readable");
        assert_eq!(step_target(&[], "Flat", true), "Flat");
        assert_eq!(step_target(&[entry("X", false)], "Flat", false), "Flat");
    }

    /// P-36: `Set as default` greyed while the name is dimmed; `Save` and `Save as` never.
    #[test]
    fn p36_set_as_default_is_greyed_while_dimmed() {
        let enabled = |dimmed| {
            let rows = rows(&[entry("Low", true)], "Low", dimmed);
            // `Save`, `Save as`, `Set as default` (`Rename` after them since part 3).
            let tail: Vec<_> = rows[4..7].iter().map(Row::command).collect();
            tail
        };
        assert_eq!(
            enabled(true),
            [Some(Command::SavePreset), Some(Command::SaveAs), None]
        );
        assert_eq!(
            enabled(false),
            [
                Some(Command::SavePreset),
                Some(Command::SaveAs),
                Some(Command::SetDefault)
            ]
        );
    }

    /// P-35 (rev. 1): `Set as default` greyed while the loaded preset's file is gone (not
    /// listed) or greyed, also with the name not dimmed; enabled for a listed readable one and
    /// for `Flat` (no file: the marker removed).
    #[test]
    fn p35_set_as_default_is_greyed_for_a_gone_or_greyed_loaded_preset() {
        let listing = [entry("Low", true), entry("Newer", false)];
        // The `Set as default` row by its label (`Rename` follows it since part 3).
        let of = |rows: Vec<Row>| {
            let row = rows.into_iter().find(|r| r.label() == Some(SET_DEFAULT));
            row.and_then(|r| r.command())
        };
        let set_default = |loaded| of(rows(&listing, loaded, false));
        assert_eq!(
            set_default("Low"),
            Some(Command::SetDefault),
            "listed, reads"
        );
        assert_eq!(set_default("Flat"), Some(Command::SetDefault), "Flat");
        assert_eq!(set_default("Newer"), None, "greyed");
        assert_eq!(set_default("Gone"), None, "not listed");
        assert_eq!(of(rows(&[], "Low", false)), None);
        assert!(!can_set_default(&listing, "Flat", true), "dimmed");
    }

    /// The defence behind P-5: no column holds a row the context layer cannot number. With a
    /// cap of 50 the first column keeps rows 0 … 26 (its actions, rows 103 … 107, dropped) and
    /// one further column rows 27 … 49; with the real cap (`MENU_ROWS`, 65 535) in a window tall
    /// enough for all 70 000 presets the last placed row is 65 534.
    #[test]
    fn p5_no_row_past_the_routable_rows_is_placed() {
        let form = product_form();
        let s = split_within(&saved(100), form, 23.0, Size::new(1187.0, 712.0), 5, 50);
        assert_eq!(s.first, (0..27).collect::<Vec<_>>());
        assert_eq!((s.further.len(), &s.further[0]), (1, &(27..50)));
        let tall = Size::new(1187.0, 2_000_000.0);
        let s = split(&saved(70_000), form, 23.0, tall, 5);
        let last = s.further.iter().map(|r| r.end - 1).chain(s.first.clone());
        assert_eq!(last.max(), Some(65_534));
        assert!(s.further.iter().all(|r| !r.is_empty()));
    }

    /// P-5: further columns right of the first, then left, 2 px apart, ≥ 4 px inside: six
    /// columns x 30 … 1120 at 1187, five x 82 … 780 at 920.
    #[test]
    fn p5_further_columns_go_right_then_left() {
        let w = |width| Size::new(width, 712.0);
        assert_eq!(
            column_xs(394.0, 180.0, w(1187.0)),
            [576.0, 758.0, 940.0, 212.0, 30.0]
        );
        assert_eq!(
            column_xs(222.0, 138.0, w(920.0)),
            [362.0, 502.0, 642.0, 82.0]
        );
    }

    /// P-4: a row's text room is the width − 46 (134 at 180, 92 at 138); a longer name keeps
    /// its longest fitting start and `…`.
    #[test]
    fn p4_a_long_name_is_cut_to_the_rows_room() {
        let form = product_form();
        assert_eq!(text_room(form, 180.0), 134.0);
        assert_eq!(text_room(form, 138.0), 92.0);
        let per_char = |s: &str| 10.0 * s.chars().count() as f32;
        let item = MenuItem::action("abcdefghijklmnop", light::MenuActionId(2));
        let cut = cut(&item, 92.0, per_char);
        assert_eq!(cut.label(), Some("abcdefgh\u{2026}"));
        let short = MenuItem::action("abc", light::MenuActionId(2));
        assert_eq!(super::cut(&short, 92.0, per_char), short);
    }

    /// The last `n` rows' labels and commands (`None` for a greyed row or a separator).
    fn tail(rows: &[Row], n: usize) -> Vec<(Option<String>, Option<Command>)> {
        let seen = rows[rows.len() - n..].iter();
        seen.map(|r| (r.label().map(str::to_owned), r.command()))
            .collect()
    }

    /// The preset-edit design's E-1: the action well is `Save`, `Save as`, `Set as default`, `Rename`,
    /// `Delete` in that order, with their commands; no action row is checked (the loaded
    /// preset's row is); `Edits::RENAME` ends with `Rename`; `Delete` is the band menu's word.
    #[test]
    fn ds_v03_e1_rows() {
        let entries = [entry("Low", true), entry("Zed", true)];
        let s = |l: &str| Some(l.to_owned());
        let both = rows_with(&entries, "Low", false, Edits::BOTH);
        assert_eq!(
            tail(&both, 6),
            [
                (None, None),
                (s("Save"), Some(Command::SavePreset)),
                (s("Save as"), Some(Command::SaveAs)),
                (s("Set as default"), Some(Command::SetDefault)),
                (s("Rename"), Some(Command::RenamePreset)),
                (s("Delete"), Some(Command::DeletePreset)),
            ]
        );
        assert_eq!(
            both.len(),
            10,
            "Flat, a separator, two entries, a separator, five"
        );
        let checked: Vec<bool> = (both.iter())
            .map(|r| matches!(r, Row::Action { checked: true, .. }))
            .collect();
        let mut want = [false; 10];
        want[2] = true;
        assert_eq!(checked, want, "only `Low`, the loaded one");
        let rename = rows_with(&entries, "Low", false, Edits::RENAME);
        assert_eq!(rename.len(), 9);
        assert_eq!(
            tail(&rename, 2),
            [
                (s("Set as default"), Some(Command::SetDefault)),
                (s("Rename"), Some(Command::RenamePreset)),
            ]
        );
        let none = rows_with(&entries, "Low", false, Edits::NONE);
        assert_eq!(none, both[..8], "the 0.2 rows keep their places");
    }

    /// E-2: `Rename` and `Delete` greyed together with `Flat` loaded, with a loaded name not
    /// listed and with one differing from a listed name only in case; enabled with a listed
    /// one, with it dimmed (B-2), and with it greyed (F-2) — where `Set as default` is greyed
    /// in the same rows (P-35).
    #[test]
    fn ds_v03_e2_greyed() {
        let listing = [entry("Low", true), entry("Broken", false)];
        let last3 = |loaded, dimmed| {
            let rows = rows_with(&listing, loaded, dimmed, Edits::BOTH);
            tail(&rows, 3)
                .into_iter()
                .map(|(_, c)| c)
                .collect::<Vec<_>>()
        };
        let (set, ren, del) = (
            Some(Command::SetDefault),
            Some(Command::RenamePreset),
            Some(Command::DeletePreset),
        );
        assert_eq!(last3("Flat", false), [set, None, None], "Flat");
        assert_eq!(last3("Gone", false), [None, None, None], "not listed");
        assert_eq!(last3("low", false), [None, None, None], "a case variant");
        assert_eq!(last3("Low", false), [set, ren, del], "listed");
        assert_eq!(last3("Low", true), [None, ren, del], "dimmed");
        assert_eq!(
            last3("Broken", false),
            [None, ren, del],
            "greyed (F-2, P-35)"
        );
        assert!(!can_edit(&listing, "Flat"));
        assert!(
            !can_edit(&[entry("Flat", true)], "Flat"),
            "Flat is never a file"
        );
        assert!(!can_edit(&[], "Low"));
        assert!(can_edit(&listing, "Broken"));
    }

    fn saved_with(n: usize, edits: Edits) -> Vec<Row> {
        let entries: Vec<Entry> = (0..n).map(|i| entry(&format!("p{i:03}"), true)).collect();
        rows_with(&entries, "Flat", false, edits)
    }

    /// E-2 (the preset list's column rule with five action rows): the first column is 146 high with no saved
    /// preset, 21 s + 154 with s (217 with 3, 679 with 25); it holds 25 saved at H 712, 23 at
    /// H 668 and 9 at H 384; further columns hold 32, 29 and 16. With `Rename` alone: 125,
    /// 21 s + 133, 26 at H 712, 10 at H 384.
    #[test]
    fn ds_v03_e2_height() {
        let form = product_form();
        let at = |rows: &[Row], h: f32| split(rows, form, 23.0, Size::new(1187.0, h), 5);
        let height = |rows: &[Row], h: f32| {
            let s = at(rows, h);
            let items: Vec<MenuItem> = s.first.iter().map(|&i| item_of(&rows[i])).collect();
            light::menu_height_on(form, &items)
        };
        let both = |n| saved_with(n, Edits::BOTH);
        assert_eq!(height(&both(0), 712.0), 146.0);
        assert_eq!(height(&both(3), 712.0), 217.0);
        assert_eq!(height(&both(25), 712.0), 679.0, "23 … 702");
        assert_eq!(at(&both(25), 712.0).first.len(), 25 + 8);
        assert!(at(&both(25), 712.0).further.is_empty());
        let s = at(&both(25 + 32 + 1), 712.0);
        assert_eq!(s.first.len(), 25 + 8);
        assert_eq!(s.further, [27..59, 59..60]);
        let s = at(&both(23 + 1), 668.0);
        assert_eq!(s.first.len(), 23 + 8);
        assert_eq!((s.further.len(), &s.further[0]), (1, &(25..26)));
        let s = at(&both(23 + 29 + 1), 668.0);
        assert_eq!(s.further, [25..54, 54..55]);
        let s = at(&both(9 + 16 + 1), 384.0);
        assert_eq!(s.first.len(), 9 + 8);
        assert_eq!(s.further, [11..27, 27..28]);

        let rename = |n| saved_with(n, Edits::RENAME);
        assert_eq!(height(&rename(0), 712.0), 125.0);
        assert_eq!(height(&rename(3), 712.0), 196.0);
        assert_eq!(height(&rename(26), 712.0), 679.0);
        let s = at(&rename(27), 712.0);
        assert_eq!(s.first.len(), 26 + 7);
        assert_eq!((s.further.len(), &s.further[0]), (1, &(28..29)));
        let s = at(&rename(11), 384.0);
        assert_eq!(s.first.len(), 10 + 7);
        assert_eq!((s.further.len(), &s.further[0]), (1, &(12..13)));
    }

    /// B5 (a): the shown list carries an edit row only once its act lands — [`rows`] and
    /// [`Listed::rows`] are [`rows_with`] at [`SHOWN`], and that is [`Edits::BOTH`] since the
    /// delete confirm's wiring: `Rename`, then `Delete`, the list's last two rows, enabled
    /// together (E-1, E-2).
    #[test]
    fn rows_shown_today_are_unchanged() {
        assert_eq!(SHOWN, Edits::BOTH);
        let entries = [entry("Low", true), entry("Broken", false)];
        for loaded in ["Flat", "Low", "Broken", "Gone"] {
            for dimmed in [false, true] {
                let shown = rows(&entries, loaded, dimmed);
                assert_eq!(shown, rows_with(&entries, loaded, dimmed, Edits::BOTH));
                let listed = Listed {
                    entries: &entries,
                    loaded,
                    dimmed,
                    default: None,
                };
                assert_eq!(listed.rows(), shown);
                let renames = shown.iter().filter(|r| r.label() == Some(RENAME));
                assert_eq!(renames.count(), 1, "{loaded}");
                let deletes = shown.iter().filter(|r| r.label() == Some(DELETE));
                assert_eq!(deletes.count(), 1, "{loaded}");
                let last_two: Vec<_> = shown[shown.len() - 2..].iter().collect();
                assert_eq!(last_two[0].label(), Some(RENAME));
                assert_eq!(last_two[1].label(), Some(DELETE));
                // Greyed together: enabled with a listed preset loaded, a greyed one too (F-2).
                let listed = ["Low", "Broken"].contains(&loaded);
                let mut enabled = last_two.iter().map(|r| r.command().is_some());
                assert!(enabled.all(|e| e == listed), "{loaded}");
            }
        }
        assert_eq!((RENAME, DELETE), ("Rename", "Delete"));
    }
}
