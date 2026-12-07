//! The rows of the right-click menus. The wording, the order and the separators
//! are SauceEQ's own; which
//! functions exist, and when a row can be chosen, is the function part:
//!
//! - **Band menu:** "Bypass" or "Enable" (by the band's state) · "Flip gain" (shapes with gain
//!   only) — "Shape ▸" (the ten shapes, the band's checked) · "Slope ▸" (the slope menu's rows, the
//!   band's checked; disabled for a shape without slope) — "Cut" · "Copy" · "Paste" — "Delete".
//! - **Background menu:** "Select all" — "Bypass all bands" or "Enable all" · "Flip all gains" —
//!   "Cut all bands" · "Copy all bands" · "Paste" — "Delete all bands"; with no band its seven
//!   rows stay, every row but "Paste" disabled.
//!
//! The texts are the design's: "Enable" and "Enable all" are the
//! build's, held.
//!
//! "Paste" (both menus) can be chosen exactly when the clipboard holds bands and a band is free
//! (`crate::clipboard`); the band menu's "Cut" and "Copy" always. Rows for
//! features outside the scope (Make Dynamic, Make Spectral, Stereo Placement, Split) are
//! absent on purpose.
// The measured band menu has
// Disable, Flip gain, Shape ▸ (ten shapes, the current checked), Slope ▸, Cut, Copy, Paste (dim
// with an empty clipboard), Delete; a Low Cut's has no Flip gain. The measured
// background menu: Select All,
// Disable All, Flip gain, Cut, Copy, Paste, Delete All.

use sauceeq_dsp::band::{BandId, Shape, Slope};
use sauceeq_dsp::units::format::format_slope;

use super::Target;
use crate::backend::DisplaySwitch;
use crate::clipboard::CopiedBand;
use crate::graph::draw::analyzer::AnalyzerStyle;
use crate::menus::{Item, help, shape, slope, window_size};
use crate::model::EqState;
use crate::widgets::menu::{MenuActionId, MenuItem};
use crate::window::{Scaling, UiSize};

/// Band menu: bypasses an enabled band.
pub const BYPASS: &str = "Bypass";
/// Band menu: enables a bypassed band.
pub const ENABLE: &str = "Enable";
/// Band menu: gain → −gain.
pub const INVERT_GAIN: &str = "Flip gain";
/// Band menu: the shape submenu.
pub const SHAPE: &str = "Shape";
/// Band menu: the slope submenu.
pub const SLOPE: &str = "Slope";
/// Band menu: cut the bands.
pub const CUT: &str = "Cut";
/// Band menu: copy the bands.
pub const COPY: &str = "Copy";
/// Both menus: paste the clipboard's bands.
pub const PASTE: &str = "Paste";
/// Band menu: delete the bands; the preset list: delete the loaded preset's file
/// (`menus::presets::rows_with`, one word for both).
pub const DELETE: &str = "Delete";
/// Background menu: select every band.
pub const SELECT_ALL: &str = "Select all";
/// Background menu: bypass every band (some band is enabled).
pub const BYPASS_ALL: &str = "Bypass all bands";
/// Band menu: the band dynamic (a check row, checked while it is).
pub const DYNAMIC: &str = "Dynamic";
/// Background menu: enable every band (every band is bypassed).
pub const ENABLE_ALL: &str = "Enable all";
/// Background menu: every gain → −gain.
pub const INVERT_ALL: &str = "Flip all gains";
/// Background menu: cut every band.
pub const CUT_ALL: &str = "Cut all bands";
/// Background menu: copy every band.
pub const COPY_ALL: &str = "Copy all bands";
/// Background menu: delete every band.
pub const DELETE_ALL: &str = "Delete all bands";

/// What a row does; `actions::of` turns it into the app's actions for the menu's target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// The menu's band, and the selection with it, to the opposite of the band's bypass state.
    Bypass,
    /// The menu's band, and the selection with it, made dynamic or static: the opposite of the
    /// band's state, as the band controls' Dynamic switch.
    Dynamic,
    /// Gain → −gain on the menu's band, and the selection with it.
    InvertGain,
    /// This shape ([`crate::menus::choose`]).
    Shape(Shape),
    /// This slope ([`crate::menus::choose`]).
    Slope(Slope),
    /// The band menu's Copy, then its Delete (one undo state, the delete's).
    Cut,
    /// The menu's band, and the selection with it, onto the clipboard (no parameter changes).
    Copy,
    /// Either menu's Paste: the clipboard's bands created as new bands, selected.
    Paste,
    /// The menu's band, and the selection with it, deleted as the panel's ✕ deletes.
    Delete,
    /// Every band selected (Ctrl+A's action).
    SelectAll,
    /// Every band bypassed, or every band enabled when all are bypassed.
    BypassAll,
    /// Gain → −gain on every band.
    InvertAllGains,
    /// Copy all, then Delete all.
    CutAll,
    /// Every band onto the clipboard.
    CopyAll,
    /// Every band deleted.
    DeleteAll,
    /// The Help menu: this switch toggled (the app's, no action here).
    Switch(DisplaySwitch),
    /// The window size list: the window at this UI size, its scaling kept
    /// (`ParamBackend::choose_size`; the app's, no action here).
    WindowSize(UiSize),
    /// The scaling list: this scaling (`ParamBackend::choose_step`; the
    /// app's, no action here).
    Scaling(Scaling),
    /// The preset list: load this row of the listing read at the opening, 0 the built-in preset
    /// (`menus::presets::entry_of`; the app's load path, no action here).
    Preset(usize),
    /// The preset list's `Save`: the bar's `Save` (the app's, no action here).
    SavePreset,
    /// The preset list's `Save as`: the save field on the loaded name (the app's, no action here).
    SaveAs,
    /// The preset list's `Set as default`: the loaded preset made the default (the app's, no
    /// action here).
    SetDefault,
    /// The preset list's `Rename`: the loaded preset's file renamed (the app's, no action here).
    RenamePreset,
    /// The preset list's `Delete`: the loaded preset's file deleted (the app's, no action here).
    DeletePreset,
    /// The Help menu's `About SauceEQ`: the about view opens (`crate::about`; the app's, no
    /// action here).
    About,
    /// The analyzer colours list (the `?` menu's `Analyzer colours ▸`): the spectrum drawn in
    /// this style in every window, the choice kept on the machine
    /// (`settings::KeptHolder::set_analyzer_colours`; the app's, no action here). No host
    /// parameter, no undo state, not in the session or a preset.
    AnalyzerColours(AnalyzerStyle),
}

/// One row of a menu.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    /// A row that does `command` when chosen; `checked` marks the band's current shape / slope.
    Action {
        /// Its label.
        label: String,
        /// What it does.
        command: Command,
        /// Whether it can be chosen (drawn greyed when not).
        enabled: bool,
        /// Drawn with a check.
        checked: bool,
    },
    /// A row whose `rows` open beside it on hover; with no rows it is disabled.
    Submenu {
        /// Its label.
        label: String,
        /// The submenu's rows.
        rows: Vec<Row>,
    },
    /// A line between groups.
    Separator,
}

impl Row {
    fn action(label: &str, command: Command, enabled: bool) -> Self {
        Self::Action {
            label: label.to_owned(),
            command,
            enabled,
            checked: false,
        }
    }

    /// Its label (none for a separator).
    #[must_use]
    pub fn label(&self) -> Option<&str> {
        match self {
            Self::Action { label, .. } | Self::Submenu { label, .. } => Some(label),
            Self::Separator => None,
        }
    }

    /// What choosing it does: an enabled action's command; nothing for a disabled row, a
    /// separator or a submenu row.
    #[must_use]
    pub fn command(&self) -> Option<Command> {
        match *self {
            Self::Action {
                command,
                enabled: true,
                ..
            } => Some(command),
            _ => None,
        }
    }

    /// The rows it opens: a submenu row's, when it has any.
    #[must_use]
    pub fn submenu(&self) -> Option<&[Row]> {
        match self {
            Self::Submenu { rows, .. } if !rows.is_empty() => Some(rows),
            _ => None,
        }
    }
}

/// The rows of the menu for `target` over `eq`, the clipboard holding `clipboard`, the spectrum
/// drawn in `style` (the `?` menu's analyzer colours list checks it).
#[must_use]
pub fn rows_for(
    eq: &EqState,
    target: Target,
    clipboard: &[CopiedBand],
    style: AnalyzerStyle,
) -> Vec<Row> {
    match target {
        Target::Band(band) => band_rows(eq, band, clipboard),
        Target::Background => background_rows(eq, clipboard),
        Target::Help(lists) => help::rows_checking(eq.switches, lists.as_ref(), style),
        Target::WindowSize(lists) => window_size::rows(&lists),
        // The listing is the app's, read at the opening: `menus::presets::rows` (as
        // `context::view` builds them).
        Target::Presets => Vec::new(),
    }
}

/// [`rows_for`] with an empty clipboard and the default style, for tests that only need where the
/// rows are (the clipboard moves no row: it only enables "Paste"; the style only moves a check).
#[cfg(test)]
#[must_use]
pub fn rows(eq: &EqState, target: Target) -> Vec<Row> {
    rows_for(eq, target, &[], AnalyzerStyle::default())
}

/// A row's text in the analyzer colours list: SauceEQ's own names.
#[must_use]
pub const fn style_label(style: AnalyzerStyle) -> &'static str {
    match style {
        AnalyzerStyle::Grey => "Grey",
        AnalyzerStyle::TwoTone => "Two-tone",
        AnalyzerStyle::Prism => "Prism",
        AnalyzerStyle::Heat => "Heat",
    }
}

/// The analyzer colours list (the `?` menu's `Analyzer colours ▸` submenu): one well, a row per
/// style in [`AnalyzerStyle::ALL`]'s order (`Grey`, `Two-tone`, `Prism`, `Heat`), each enabled,
/// `current` checked; a click on a row chooses [`Command::AnalyzerColours`].
#[must_use]
pub fn analyzer_colours_rows(current: AnalyzerStyle) -> Vec<Row> {
    let row = |&style: &AnalyzerStyle| {
        checked(
            style_label(style).to_owned(),
            Command::AnalyzerColours(style),
            style == current,
        )
    };
    AnalyzerStyle::ALL.iter().map(row).collect()
}

/// The band menu of `band` (module docs), the clipboard holding `clipboard`.
#[must_use]
pub fn band_rows(eq: &EqState, band: BandId, clipboard: &[CopiedBand]) -> Vec<Row> {
    let p = eq.snapshot.band(band).params;
    let bypass = if p.enabled { BYPASS } else { ENABLE };
    let mut rows = vec![Row::action(bypass, Command::Bypass, true)];
    // Checked while the band is dynamic; dimmed where the switch is: a shape without gain, or
    // the band bypassed.
    rows.push(Row::Action {
        label: DYNAMIC.to_owned(),
        command: Command::Dynamic,
        enabled: p.shape.has_gain() && p.enabled,
        checked: eq.snapshot.dynamics[band.index()].on,
    });
    // A Low Cut's band menu has no Flip gain:
    // the row follows `Shape::has_gain`.
    if p.shape.has_gain() {
        rows.push(Row::action(INVERT_GAIN, Command::InvertGain, true));
    }
    rows.push(Row::Separator);
    let shapes = shape::rows(p.shape).into_iter().map(|r| match r.item {
        Item::Shape(s) => checked(s.name().to_owned(), Command::Shape(s), r.current),
        Item::Slope(s) => checked(format_slope(s), Command::Slope(s), r.current),
    });
    rows.push(Row::Submenu {
        label: SHAPE.to_owned(),
        rows: shapes.collect(),
    });
    // The slope menu's rows (its check by the displayed value); none for Even Tilt.
    let slopes = slope::rows(p.shape, p.slope).unwrap_or_default();
    let slopes = slopes.into_iter().map(|r| match r.item {
        Item::Slope(s) => checked(format_slope(s), Command::Slope(s), r.current),
        Item::Shape(s) => checked(s.name().to_owned(), Command::Shape(s), r.current),
    });
    rows.push(Row::Submenu {
        label: SLOPE.to_owned(),
        rows: slopes.collect(),
    });
    rows.push(Row::Separator);
    let cut_copy = [(CUT, Command::Cut), (COPY, Command::Copy)];
    rows.extend(clipboard_rows(eq, clipboard, cut_copy, true));
    rows.push(Row::Separator);
    rows.push(Row::action(DELETE, Command::Delete, true));
    rows
}

/// The background menu (module docs), the clipboard holding `clipboard`.
#[must_use]
pub fn background_rows(eq: &EqState, clipboard: &[CopiedBand]) -> Vec<Row> {
    let used = eq.used_bands();
    let any = !used.is_empty();
    let enabled = |b: &BandId| eq.snapshot.band(*b).params.enabled;
    let bypass = if any && !used.iter().any(enabled) {
        ENABLE_ALL
    } else {
        BYPASS_ALL
    };
    let mut rows = vec![
        Row::action(SELECT_ALL, Command::SelectAll, any),
        Row::Separator,
        Row::action(bypass, Command::BypassAll, any),
        Row::action(INVERT_ALL, Command::InvertAllGains, any),
        Row::Separator,
    ];
    let cut_copy = [(CUT_ALL, Command::CutAll), (COPY_ALL, Command::CopyAll)];
    rows.extend(clipboard_rows(eq, clipboard, cut_copy, any));
    rows.push(Row::Separator);
    rows.push(Row::action(DELETE_ALL, Command::DeleteAll, any));
    rows
}

/// A submenu row: enabled, checked when `current`.
fn checked(label: String, command: Command, current: bool) -> Row {
    Row::Action {
        label,
        command,
        enabled: true,
        checked: current,
    }
}

/// Whether "Paste" can be chosen over `eq` with `clipboard` on the clipboard.
// VERIFIED (measured):
// Paste is dim
// while nothing was copied and enabled after a Copy, in the background menu and in another band's
// menu. INFERRED (24 bands is unmeasured): dim too with every band used,
// as nothing could be pasted.
fn can_paste(eq: &EqState, clipboard: &[CopiedBand]) -> bool {
    !clipboard.is_empty() && eq.next_free_band().is_some()
}

/// The clipboard group over `eq` with `clipboard` on the clipboard: the menu's cut and copy rows
/// (`cut_copy`, enabled when `enabled`), then "Paste" ([`can_paste`]).
fn clipboard_rows(
    eq: &EqState,
    clipboard: &[CopiedBand],
    cut_copy: [(&str, Command); 2],
    enabled: bool,
) -> [Row; 3] {
    let [(cut, cut_command), (copy, copy_command)] = cut_copy;
    [
        Row::action(cut, cut_command, enabled),
        Row::action(copy, copy_command, enabled),
        Row::action(PASTE, Command::Paste, can_paste(eq, clipboard)),
    ]
}

/// The rows as the light-menu box model draws and measures them (`widgets::menu`): an action's
/// id is its index; a submenu's rows come along for its ▸ (and its greyed look with none).
#[must_use]
pub fn menu_items(rows: &[Row]) -> Vec<MenuItem> {
    let item = |(i, row): (usize, &Row)| match row {
        Row::Action {
            label,
            enabled,
            checked,
            ..
        } => MenuItem::Action {
            label: label.clone(),
            checked: *checked,
            enabled: *enabled,
            id: MenuActionId(u32::try_from(i).unwrap_or(u32::MAX)),
        },
        Row::Submenu { label, rows } => MenuItem::Submenu {
            label: label.clone(),
            items: menu_items(rows),
        },
        Row::Separator => MenuItem::Separator,
    };
    rows.iter().enumerate().map(item).collect()
}
