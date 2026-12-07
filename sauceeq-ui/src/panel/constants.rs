//! Panel button levels and bypass factors, read at 1187 × 712 over a panel of L ≈ 31–33.
//!
//! Glyph and text levels (`*_L`) are target lumas (`theme::luma`) drawn in the panel's own hue
//! ([`level`]); face and edge levels (`*_LEVELS`) are offsets over `theme::PANEL_BG`. A bypassed
//! band multiplies each element's normal level by one factor.
//!
//! The levels themselves live in `theme::panel` and are re-exported here.

use iced::{Color, Font};

use crate::bar::shift_luma;
use crate::theme;
pub use crate::theme::panel::{
    MENU_BORDER_LEVELS, MENU_CURRENT_TEXT_L, MENU_FACE_BOTTOM_LEVELS, MENU_FACE_TOP_LEVELS,
    MENU_OUTLINE_LEVELS, MENU_ROW_HOVER_L, MENU_SEPARATOR_LEVELS, MENU_SHADOW, MENU_SHADOW_ALPHA,
    SHAPE_MENU_ICON_L, SHAPE_MENU_TEXT_L, SLOPE_DOT_GLOW_ALPHA, SLOPE_MENU_CURRENT_L,
    SLOPE_MENU_DOT_L, SLOPE_MENU_TEXT_L, SLOPE_TAB_EDGE_LEVELS, SLOPE_TAB_FILL_LEVELS,
};

// ---- The number block and its steps ---
// Block-local px. The design names the block's, the steps' and the number's size constants in
// `chrome::constants` (`NUMBER_BLOCK`, `NUMBER_BLOCK_RADIUS`, `STEP_SIZE`, `STEP_RADIUS`,
// `NUMBER_TEXT_PX`); part c3 owns this file, so they stand here under those names.

/// The number block: x, y, width, height in the band controls' block (`--sz-panel-pad` 8,
/// `--sz-id-w` 46, `--sz-id-h` 110).
pub const NUMBER_BLOCK: [f32; 4] = [8.0, 8.0, 46.0, 110.0];
/// Its corners (`--r-id`).
pub const NUMBER_BLOCK_RADIUS: f32 = 12.0;
/// The band number's face: Fredoka 600 (`--font-mark`, `--fw-number`).
pub const NUMBER_FACE: Font = theme::FONT_MARK;
/// The band number's size and its line box's height, px (`--fs-number` 28, line height 1).
pub const NUMBER_TEXT_PX: f32 = 28.0;
/// The number's line box top in the number block (`--sz-id-num-top` 16: block y 24), centred
/// across it (block x 31).
pub const NUMBER_TEXT_TOP: f32 = 16.0;
/// The several-bands mark's box (`--sz-multi-mark-w`, `-h`) …
pub const MULTI_MARK: (f32, f32) = (30.0, 26.0);
/// … its top in the number block (`--sz-multi-mark-y` 17: block y 25), centred across it (x 8:
/// block x 16).
pub const MULTI_MARK_Y: f32 = 17.0;
/// A step button (`--sz-step-w`, `-h`) …
pub const STEP_SIZE: (f32, f32) = (18.0, 22.0);
/// … its corners (`--r-step`) …
pub const STEP_RADIUS: f32 = 6.0;
/// … the first's x, the gap to the second and their top in the number block (`--sz-step-x` 3,
/// `--sz-step-gap` 4, `--sz-step-y` 82: block (11, 90) and (33, 90)).
pub const STEP_X: f32 = 3.0;
/// See [`STEP_X`].
pub const STEP_GAP: f32 = 4.0;
/// See [`STEP_X`].
pub const STEP_Y: f32 = 82.0;
/// The chevron's box in a step, centred (`--sz-glyph-sm` 14: at the button's + (2, 4)).
pub const STEP_GLYPH_PX: f32 = 14.0;

const _: () = assert!(
    NUMBER_BLOCK[0] == 8.0
        && NUMBER_BLOCK[1] == 8.0
        && NUMBER_BLOCK[2] == 46.0
        && NUMBER_BLOCK[3] == 110.0
        && NUMBER_BLOCK_RADIUS == 12.0,
    "the number block 8, 8, 46 × 110, r 12"
);
const _: () = assert!(
    NUMBER_TEXT_PX == 28.0 && NUMBER_TEXT_TOP == 16.0,
    "the number: Fredoka 28, line top y 24"
);
const _: () = assert!(
    MULTI_MARK.0 == 30.0 && MULTI_MARK.1 == 26.0 && MULTI_MARK_Y == 17.0,
    "the mark's 30 × 26 box at block (16, 25)"
);
const _: () = assert!(
    STEP_SIZE.0 == 18.0
        && STEP_SIZE.1 == 22.0
        && STEP_RADIUS == 6.0
        && STEP_X == 3.0
        && STEP_GAP == 4.0
        && STEP_Y == 82.0
        && STEP_GLYPH_PX == 14.0,
    "steps 11, 90 / 33, 90, 18 × 22, r 6; chevrons 14 px"
);

// ---- The square wells of the top row --
// Block-local px, each well's top-left; the design's `WELL_*` names.

/// A square well's side (`--sz-btn` 26: block y 8 … 34) …
pub const WELL_SIZE: f32 = 26.0;
/// … its corners (`--r-btn` 8) …
pub const WELL_RADIUS: f32 = 8.0;
/// … and its glyph's box, centred in it on the centre line y 21 (`--sz-glyph` 16: y 13 … 29).
pub const WELL_GLYPH_PX: f32 = 16.0;
/// The bypass well (60, 8; its drawn right edge x 86).
pub const WELL_BYPASS: (f32, f32) = (60.0, 8.0);
/// The Proportional Q well (309, 8).
pub const WELL_LINK: (f32, f32) = (309.0, 8.0);
/// The delete well (407, 8).
pub const WELL_DELETE: (f32, f32) = (407.0, 8.0);
/// The Dynamic switch (341, 8): the left slot of the room between the link and delete.
pub const WELL_DYNAMIC: (f32, f32) = (341.0, 8.0);
/// The dynamics section's toggle word and the detector's two cells' words.
pub const DYN_AUTO: &str = "Auto";
/// See [`DYN_AUTO`].
pub const DYN_BAND: &str = "Band";
/// See [`DYN_AUTO`].
pub const DYN_FREE: &str = "Free";
/// The room still kept empty between the Dynamic switch and delete: x, y, width, height.
pub const ROOM_KEPT: [f32; 4] = [373.0, 8.0, 26.0, 26.0];

const _: () = assert!(
    WELL_SIZE == 26.0 && WELL_RADIUS == 8.0 && WELL_GLYPH_PX == 16.0,
    "wells 26 × 26, r 8; glyphs 16 px"
);
const _: () = assert!(
    WELL_BYPASS.0 == 60.0
        && WELL_LINK.0 == 309.0
        && WELL_DELETE.0 == 407.0
        && WELL_BYPASS.1 == 8.0
        && WELL_LINK.1 == 8.0
        && WELL_DELETE.1 == 8.0,
    "wells at 60, 309, 407 on y 8"
);
const _: () = assert!(
    ROOM_KEPT[0] == 373.0 && ROOM_KEPT[1] == 8.0 && ROOM_KEPT[2] == 26.0 && ROOM_KEPT[3] == 26.0,
    "the room 373, 8, 26 × 26"
);
const _: () = assert!(
    WELL_DYNAMIC.0 == 341.0 && WELL_DYNAMIC.1 == 8.0,
    "the Dynamic switch at 341, 8"
);

// ---- The wide wells of the top row -------
// Block-local px; the design's names (`WELL_SHAPE`, `WELL_SLOPE`, `SHAPE_MARK_DX`, `SHAPE_NAME_DX`).

/// The shape well: x, y, width, height (`--sz-panel-x-shape` 92, `--sz-panel-pad` 8,
/// `--sz-shape-w` 125, `--sz-btn` 26).
pub const WELL_SHAPE: [f32; 4] = [92.0, 8.0, 125.0, 26.0];
/// The slope well (`--sz-panel-gap` 6 right of the shape well, `--sz-slope-w` 80,
/// `--sz-slope-h` 24 on y 9 … 33).
pub const WELL_SLOPE: [f32; 4] = [223.0, 9.0, 80.0, 24.0];
/// The top row's centre line (block y 21).
pub const WELL_CENTRE_Y: f32 = 21.0;
/// The shape mark's left from its well's (`--sz-btn-pad` 8) …
pub const SHAPE_MARK_DX: f32 = 8.0;
/// … and its box (`--sz-shape-mark-w`, `-h`), centred on the centre line (rows 15 … 27).
pub const SHAPE_MARK: (f32, f32) = (20.0, 12.0);
/// The shape name's pen from its well's left: the mark's 8 + 20 and `--sz-btn-gap` 6.
pub const SHAPE_NAME_DX: f32 = 34.0;
/// The shape well's chevron box (`--sz-glyph-sm` 14), centred on the centre line …
pub const SHAPE_CHEVRON_PX: f32 = 14.0;
/// … ending `--sz-btn-pad-r` 4 from the well's right edge (block (199, 14)).
pub const SHAPE_CHEVRON_PAD_R: f32 = 4.0;
/// `--fs-value` 12.5 px (`VALUE_TEXT_PX`), the one constant for the token:
/// the text in a well, one line, placed by its cap box, and the knobs'
/// value lines, line height 1 …
pub const VALUE_TEXT_PX: f32 = 12.5;
/// … in `--font-ui` at `--fw-value` 850 (Nunito).
pub const VALUE_TEXT_FACE: Font = theme::FONT_VALUE;
/// The slope text's cap centre below its well's centre (`--sz-slope-pad-t` 2 of the well's 24:
/// 1 px; 7 rows above its ink, 6 below).
pub const SLOPE_TEXT_DROP: f32 = 1.0;

const _: () = assert!(
    WELL_SHAPE[0] == 92.0
        && WELL_SHAPE[1] == 8.0
        && WELL_SHAPE[2] == 125.0
        && WELL_SHAPE[3] == 26.0,
    "the shape well 92, 8, 125 × 26"
);
const _: () = assert!(
    WELL_SLOPE[0] == 223.0
        && WELL_SLOPE[1] == 9.0
        && WELL_SLOPE[2] == 80.0
        && WELL_SLOPE[3] == 24.0
        && SLOPE_TEXT_DROP == 1.0,
    "the slope well 223, 9, 80 × 24, its text 1 px low"
);
const _: () = assert!(
    WELL_CENTRE_Y == 21.0
        && SHAPE_MARK_DX == 8.0
        && SHAPE_MARK.0 == 20.0
        && SHAPE_MARK.1 == 12.0
        && SHAPE_NAME_DX == 34.0
        && SHAPE_CHEVRON_PX == 14.0
        && SHAPE_CHEVRON_PAD_R == 4.0
        && VALUE_TEXT_PX == 12.5,
    "the shape well: mark at +8 (20 × 12), name at +34 (12.5), chevron 14 px box at 199, 14"
);

// ---- Shape and slope menus ---------------------------------------

/// See [`MENU_SHADOW_ALPHA`].
pub const MENU_SHADOW_PX: f32 = 2.0;
/// The light border's top corners (r ≈ 3).
pub const MENU_RADIUS: f32 = 3.0;
/// The tab edge's width, px.
pub const SLOPE_TAB_EDGE_PX: f32 = 1.0;
/// See [`SLOPE_DOT_GLOW_ALPHA`].
pub const SLOPE_DOT_GLOW_RADIUS: f32 = 3.0;

const _: () = assert!(MENU_OUTLINE_LEVELS == -16.0 && MENU_BORDER_LEVELS == 19.0);
const _: () = assert!(MENU_FACE_TOP_LEVELS == 4.0 && MENU_FACE_BOTTOM_LEVELS == 10.0);
const _: () = assert!(SHAPE_MENU_TEXT_L == 130.0 && SLOPE_MENU_TEXT_L == 107.0);
const _: () = assert!(SLOPE_MENU_CURRENT_L == 210.0 && MENU_CURRENT_TEXT_L == 255.0);
const _: () = assert!(MENU_ROW_HOVER_L == 255.0);

/// Width of the veil the panel drew over a dimmed knob's default tick until the knob drew its own dimmed form. No
/// drawing reads it now (the tick is gone, the knob draws its own dimmed form);
/// `tests/layout_literals.rs` still pins it.
pub const VEIL_TICK_WIDTH: f32 = 2.0;
/// How far a dimmed knob's faded ground reaches past the knob's drawn disc: none — the disc has
/// no outline, so the dimming covers r 25 exactly. Now
/// the knob draws the faded ground itself on its disc; this name stays the
/// value's pin (`tests/layout_literals.rs`, `knob_product_tests::knob_tokens`).
pub const VEIL_OUTLINE_PX: f32 = 0.0;
const _: () = assert!(VEIL_OUTLINE_PX == 0.0, "the veil covers r 25 exactly");

/// The panel's hue at luma `l`.
#[must_use]
pub fn level(l: f32) -> Color {
    shift_luma(
        theme::palette().panel_bg,
        l - theme::luma(theme::palette().panel_bg),
    )
}

/// `l` times `factor` when `bypassed`.
#[must_use]
pub fn bypassed(l: f32, bypassed: bool, factor: f32) -> f32 {
    if bypassed { l * factor } else { l }
}

/// `factor` when `on`, else 1: one dim's share of an opacity.
#[must_use]
pub fn keep(on: bool, factor: f32) -> f32 {
    if on { factor } else { 1.0 }
}
