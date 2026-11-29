//! The band panel's look values (`crate::panel`, `crate::menus`): colours, luma levels and keep
//! shares of its widgets and menus. `panel::constants` re-exports the ones its users read as `k::…`.

use iced::Color;

/// Share of a dimmed label's or marker's contrast that stays. No drawing reads
/// it (a dimmed knob's label takes `--bc-ink-dim` at full strength);
/// a later sweep retires it with its asserts.
pub const TEXT_KEEP: f32 = 0.51;
/// The panel menus' shadow right of the outline: this colour at
/// `panel::constants::MENU_SHADOW_ALPHA` over `panel::constants::MENU_SHADOW_PX` columns.
pub const MENU_SHADOW: Color = Color::BLACK;

// Glyph and text levels (`*_L`) are target lumas in the panel's hue (`panel::constants::level`);
// `*_LEVELS` are offsets over [`crate::theme::PANEL_BG`]. Today's shape and slope faces' levels
// went with their drawing (the wide wells).
/// Shape and slope menus: dark outline.
pub const MENU_OUTLINE_LEVELS: f32 = -16.0;
/// Light border inside it.
pub const MENU_BORDER_LEVELS: f32 = 19.0;
/// Face, at the top of the box …
pub const MENU_FACE_TOP_LEVELS: f32 = 4.0;
/// … and at the bottom.
pub const MENU_FACE_BOTTOM_LEVELS: f32 = 10.0;
/// 1 px separators between rows.
pub const MENU_SEPARATOR_LEVELS: f32 = -6.0;
/// Shadow right of the outline: [`MENU_SHADOW`] at this opacity over
/// `panel::constants::MENU_SHADOW_PX` columns.
pub const MENU_SHADOW_ALPHA: f32 = 0.3;
/// Current row's text.
pub const MENU_CURRENT_TEXT_L: f32 = 255.0;
/// The text of the row under the pointer (not the current row), shape and slope menus: the
/// brightest level, above the current row's; the shape menu's icon takes it too.
pub const MENU_ROW_HOVER_L: f32 = 255.0;
/// Shape menu: other rows' names …
pub const SHAPE_MENU_TEXT_L: f32 = 130.0;
/// … and icons.
pub const SHAPE_MENU_ICON_L: f32 = 124.0;
/// Slope menu: other rows' text …
pub const SLOPE_MENU_TEXT_L: f32 = 107.0;
/// … their dots …
pub const SLOPE_MENU_DOT_L: f32 = 110.0;
/// … and the current row's text.
pub const SLOPE_MENU_CURRENT_L: f32 = 210.0;
/// The current row's tab: fill …
pub const SLOPE_TAB_FILL_LEVELS: f32 = 16.0;
/// … and 1 px edge (its width: `panel::constants::SLOPE_TAB_EDGE_PX`).
pub const SLOPE_TAB_EDGE_LEVELS: f32 = 48.0;
/// The current dot's glow: the accent at this opacity over a disc of radius
/// `panel::constants::SLOPE_DOT_GLOW_RADIUS` — none (C4.8: no glow).
pub const SLOPE_DOT_GLOW_ALPHA: f32 = 0.0;
