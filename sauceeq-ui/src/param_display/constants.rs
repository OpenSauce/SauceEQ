//! Geometry of the EQ parameter display; reference px at 1187 × 712 @ 100 %.
//!
//! Box-relative cells as PD writes them: `x0` = left outline column, `R` = right outline column
//! (`x0 + W − 1`), `top` = top outline row; a row's items are given relative to its digit band
//! (cap top). Text-driven numbers (row pitch, height, the width rule) are the native ones of the
//! official video (the trial's are Wine's font); the rest is the trial's non-text
//! geometry. Colours, opacities and the text size live in `theme` (`PARAM_DISPLAY_*`).

use crate::graph::draw::scales::CAP_HEIGHT_EM;
use crate::graph::layout::constants::{REF_PLOT_LEFT, REF_PLOT_RIGHT, REF_PLOT_TOP};

// ---- size and rows --------------------------------------

/// Box height with three rows, px.
// Native 72–73 video px ÷ 1.25 = 58 (the trial's 54 is
// Wine's font).
pub const HEIGHT_3_ROWS: f32 = 58.0;
/// Box height with the piano note row: three rows plus one pitch, rounded.
// Native 4-row ≈ 75, INFERRED as 58 + 16.8.
pub const HEIGHT_4_ROWS: f32 = 75.0;
/// Row pitch, px.
// Native ≈ 21 video px = 16.8 px at 100 %.
pub const ROW_PITCH: f32 = 16.8;
/// Row 1's digit band top, rows below the top outline row.
// Native 12.5 video px = top+10 (…top+17).
pub const ROW1_CAP_TOP: f32 = 10.0;
/// Digit / cap height of every value and hint, rows: `--fs-box` 11.5 px × Nunito's cap height,
/// the product's; each field takes presses on these rows grown by
/// [`BUTTON_HIT_PAD`] (the rule unchanged). The reference keeps 8 rows
/// (`Regions::REFERENCE`).
pub const CAP_ROWS: f32 = 11.5 * CAP_HEIGHT_EM;
/// The product box's `Ctrl`: its cap (digit) box's rows, `--fs-hint` × Nunito's cap height
/// (7.05).
pub const HINT_CAP_ROWS: f32 = crate::theme::HINT_TEXT_PX * CAP_HEIGHT_EM;
/// The number chip's number: its digit box's rows, `--fs-dot` × Nunito's cap height
/// (7.05).
pub const CHIP_CAP_ROWS: f32 = crate::theme::DOT_NUMBER_PX * CAP_HEIGHT_EM;
/// Fixed part left of the text column: 10 pad + ⏻ 10 + 8 gap.
// W = 28 + w_col + 53 (structural rule; never 126 / 129).
pub const WIDTH_LEFT: f32 = 28.0;
/// Fixed part right of the text column: 12 gap + 🎧 11 + gap + the 22-px ✕ cell.
// The same rule as the left part.
pub const WIDTH_RIGHT: f32 = 53.0;

const _: () = assert!(HEIGHT_3_ROWS == 58.0 && HEIGHT_4_ROWS == 75.0 && ROW_PITCH == 16.8);
const _: () = assert!(WIDTH_LEFT == 28.0 && WIDTH_RIGHT == 53.0);

// ---- cells; x from x0 or R, y from the row's digit band -----------

/// ⏻: columns x0+10…x0+19.
// x0+10…x0+19, top+9…top+19 (row 1 band top+8): 11 rows, band +1.
pub const POWER_X: (f32, f32) = (10.0, 19.0);
/// ⏻: first row below the digit band top, and rows.
pub const POWER_Y: (f32, f32) = (1.0, 11.0);
/// Frequency, gain, note and Q: the right ink column, px left of R.
// Right ink edge R−53, whole (native).
pub const VALUE_RIGHT: f32 = 53.0;
/// 🎧: columns R−41…R−31 (px left of R).
// R−41…R−31, top+9…top+17: 9 rows, band +1.
pub const SOLO_X: (f32, f32) = (41.0, 31.0);
/// 🎧: first row below the digit band top, and rows.
pub const SOLO_Y: (f32, f32) = (1.0, 9.0);
/// 🎧 ear cups (SauceEQ's own glyph): width × height at the cell's bottom corners, and radius.
// SauceEQ's own headphones glyph inside the 🎧 cell.
pub const SOLO_CUP: (f32, f32) = (3.0, 4.0);
/// See [`SOLO_CUP`].
// SauceEQ's own headphones glyph.
pub const SOLO_CUP_RADIUS: f32 = 1.0;
/// ✕ glyph: columns R−14…R−8, centred in the ✕ cell (centre R−11).
// R−14…R−8, top+8…top+14 (7 × 7).
pub const DELETE_X: (f32, f32) = (14.0, 8.0);
/// ✕ glyph: first and last row below the top outline.
pub const DELETE_Y: (f32, f32) = (8.0, 14.0);
/// ✕ cell's divider column, px left of R.
// Divider x = R−22 over rows top+1…top+20.
pub const CELL_DIVIDER: f32 = 22.0;
/// ✕ cell's bevel row below the top outline.
// Bevel at y = top+21 from R−21 toward R−3, inner corner r ≈ 3.
pub const CELL_BEVEL_Y: f32 = 21.0;
/// The ✕ cell's inner (bottom-left) corner radius (`--r-box-btn`).
pub const CELL_CORNER_RADIUS: f32 = 5.0;
/// Shape icon's first column from x0 (its width is `panel::icons::shape_width`).
// x0+9…x0+21 (Bell), rows band −2 … +5 (8 rows).
pub const ICON_X: f32 = 9.0;
/// Shape icon: first row relative to the digit band top, and rows.
pub const ICON_Y: (f32, f32) = (-2.0, 8.0);
/// "Ctrl": its first ink column, px left of R (it ends near R−29).
// R−44…R−29, last row, gain shapes only.
pub const CTRL_LEFT: f32 = 44.0;
/// ⌄: columns R−15…R−8.
// R−15…R−8, top+39…top+43 (row 3 band top+38): band +1, 5 rows.
pub const MENU_X: (f32, f32) = (15.0, 8.0);
/// ⌄: first row below the digit band top, and rows.
pub const MENU_Y: (f32, f32) = (1.0, 5.0);
/// Slope text: the right ink column, px left of R.
// Right ink edge R−55.
pub const SLOPE_RIGHT: f32 = 55.0;
/// ⇕: columns R−41…R−34.
// R−41…R−34, top+36…top+47 (row 3 band top+38): band −2, 12 rows.
pub const UPDOWN_X: (f32, f32) = (41.0, 34.0);
/// ⇕: first row relative to the digit band top, and rows.
pub const UPDOWN_Y: (f32, f32) = (-2.0, 12.0);

// ---- the product's box -------------
//
// The sizes `param_display::rows3` lays the product's box by (`BoxInterior::Rows3`): box px from
// its top-left corner; a column given "from the right" is `w − n`. Look values of SauceEQ's own:
// the design's numbers. The places of the cells are `rows3::CELLS`.

/// The box's least width, px (`--sz-box-w`; the width rule's floor).
pub const BOX_MIN_W: f32 = 126.0;
/// The box's height, px (`--sz-box-h`; three 13-row lines and the button row).
pub const BOX_H: f32 = 54.0;
/// The texts' inset from the box's left and right edges, px (`--sz-box-in`; x 6, w − 6).
pub const BOX_INSET: f32 = 6.0;
/// The least gap between the first line's two texts, px ("at least 6 px between").
pub const BOX_TEXT_GAP: f32 = 6.0;
/// A value line's height, px (`--sz-box-line`).
pub const BOX_LINE: f32 = 13.0;
/// The first line's top row (frequency, gain or slope), box px.
pub const BOX_LINE1_Y: f32 = 3.0;
/// The second line's top row (Q), box px.
pub const BOX_LINE2_Y: f32 = 18.0;
/// `Ctrl`'s line: its left column and top row, box px.
pub const BOX_CTRL: (f32, f32) = (60.0, 19.5);
/// `Ctrl`'s line height, px (`--sz-box-hint-line`).
pub const BOX_HINT_LINE: f32 = 10.0;
/// The button row's top row, box px.
pub const BOX_BTN_Y: f32 = 34.0;
/// A button well's height, px.
pub const BOX_BTN_H: f32 = 16.0;
/// A button well's width, px (`--sz-box-btn`): bypass, solo, delete, the band menu.
pub const BOX_BTN_W: f32 = 15.0;
/// The shape button's width, px (`--sz-box-shape-w`).
pub const BOX_SHAPE_W: f32 = 20.0;
/// The band number chip's width, px (`--sz-box-chip-w`).
pub const BOX_CHIP_W: f32 = 18.0;
/// The slope control's top row, box px, and its two press rectangles' size, px
/// (`--sz-box-step-h`; 15 × 14 at w − 39 and w − 21).
pub const BOX_STEP_Y: f32 = 17.0;
/// The slope control's rectangles' height, px.
pub const BOX_STEP_H: f32 = 14.0;
/// The slope control's rectangles' width, px.
pub const BOX_STEP_W: f32 = 15.0;

const _: () = assert!(BOX_MIN_W == 126.0 && BOX_H == 54.0);
const _: () = assert!(BOX_INSET == 6.0 && BOX_TEXT_GAP == 6.0 && BOX_LINE == 13.0);
const _: () = assert!(
    BOX_BTN_Y + BOX_BTN_H + 4.0 == BOX_H,
    "the row ends 4 px above the bottom"
);
const _: () = assert!(BOX_STEP_Y + BOX_STEP_H == 31.0 && BOX_STEP_W == 15.0);

// ---- the wells' glyphs ------------

/// A button well's glyph, px (`--sz-box-glyph`): 4o's 16-unit glyphs centred in their wells.
pub const BOX_GLYPH_PX: f32 = 13.0;
/// The shape button's mark, px (`--sz-box-mark-w` × `--sz-box-mark-h`): 4o's shape mark.
pub const BOX_MARK_SIZE: (f32, f32) = (14.0, 9.0);
/// The slope well's up-and-down mark, px (`--sz-box-step-glyph`): one 16-unit box.
pub const BOX_STEP_GLYPH_PX: f32 = 12.0;
/// The up-and-down mark: 4o's chevron up and chevron down each moved this many units of the
/// 16-unit box off its middle, up and down.
pub const BOX_STEP_MARK_SHIFT: f32 = 4.0;

const _: () = assert!(BOX_GLYPH_PX == 13.0 && BOX_STEP_GLYPH_PX == 12.0);
const _: () = assert!(BOX_MARK_SIZE.0 == 14.0 && BOX_MARK_SIZE.1 == 9.0);
const _: () = assert!(BOX_STEP_MARK_SHIFT == 4.0);
// The slope well is the two press rectangles and the three columns between them: 33 × 14 from
// w − 39 to the right inset w − 6.
const _: () = assert!(2.0 * BOX_STEP_W + 3.0 == 39.0 - BOX_INSET);

// ---- the shape picker -------------------------------------------------

/// The shape picker's size, px (`--sz-pick-w` × `--sz-pick-h`): five cells by two and the pad.
pub const PICK_SIZE: (f32, f32) = (126.0, 46.0);
/// Its corner radius, px (`--sz-pick-r`, the box's `--r-box`).
pub const PICK_RADIUS: f32 = 12.0;
/// One cell, px (`--sz-pick-cell-w` × `--sz-pick-cell-h`).
pub const PICK_CELL: (f32, f32) = (22.0, 18.0);
/// A cell's corner radius, px (`--sz-pick-cell-r`).
pub const PICK_CELL_RADIUS: f32 = 5.0;
/// The first cell's offset from the picker's top-left corner, px (`--sz-pick-pad`).
pub const PICK_PAD: f32 = 4.0;
/// Between two cells, across and down, px (`--sz-pick-gap`).
pub const PICK_GAP: f32 = 2.0;
/// From one cell to the next across and down, px: a cell and the gap.
pub const PICK_PITCH: (f32, f32) = (PICK_CELL.0 + PICK_GAP, PICK_CELL.1 + PICK_GAP);
/// The clear rows between the picker and its box, above it or below it, px (`--sz-pick-off`).
pub const PICK_OFF: f32 = 4.0;
/// Cells per row.
pub const PICK_COLUMNS: usize = 5;
/// A cell's shape mark, px (`--sz-pick-mark-w` × `-h`): 4o's shape mark.
pub const PICK_MARK: (f32, f32) = (14.0, 9.0);

const _: () = assert!(PICK_SIZE.0 == 126.0 && PICK_SIZE.1 == 46.0 && PICK_RADIUS == 12.0);
const _: () = assert!(PICK_CELL.0 == 22.0 && PICK_CELL.1 == 18.0 && PICK_CELL_RADIUS == 5.0);
const _: () = assert!(PICK_PAD == 4.0 && PICK_PITCH.0 == 24.0 && PICK_PITCH.1 == 20.0);
const _: () = assert!(PICK_GAP == 2.0 && PICK_OFF == 4.0);
const _: () = assert!(PICK_COLUMNS == 5 && PICK_MARK.0 == 14.0 && PICK_MARK.1 == 9.0);
// The pad closes the picker on every side: 4 + 4 · 24 + 22 + 4 = 126, 4 + 20 + 18 + 4 = 46.
const _: () = assert!(PICK_PAD * 2.0 + 4.0 * PICK_PITCH.0 + PICK_CELL.0 == PICK_SIZE.0);
const _: () = assert!(PICK_PAD * 2.0 + PICK_PITCH.1 + PICK_CELL.1 == PICK_SIZE.1);

// ---- frame -------------------------------------------------------

/// Outline corner radius (`--r-box`).
pub const CORNER_RADIUS: f32 = 12.0;
const _: () = assert!(CORNER_RADIUS == 12.0);
/// Pointer: half its base on the near edge (base 13 px, the outline from node−6 to node+6).
// Base 13 px centred on the node x, 6 px high.
pub const POINTER_HALF_BASE: f32 = 6.5;
/// Pointer height beyond the near edge.
pub const POINTER_HEIGHT: f32 = 6.0;

// ---- placement ----------------------------------------------------------

/// Near outline row to the node centre, px.
// Near outline row at node ± 20 (25 video px natively).
pub const NODE_GAP: f32 = 20.0;
/// Smallest x0, px right of the plot's left edge (`placement::Limits::clamp_left`).
// x0 ≥ 10 (scaling of the clamp UNVERIFIED, out of scope).
pub const CLAMP_LEFT: f32 = (10.0 - REF_PLOT_LEFT) as f32;
/// Largest R, px left of the plot's right edge: 1126 at 1187 (`placement::Limits::clamp_right`).
// R ≤ 1126; anchoring to the right edge at other widths INFERRED.
pub const CLAMP_RIGHT_FROM_RIGHT: f32 = (REF_PLOT_RIGHT - 1126.0) as f32;
/// An above-box flips below when its top row would be above this row, px below the plot's top
/// (`placement::Limits::flip_top`).
// Node 109 flipped, 116 did not; for a 58-px box the
// evidence allows 36 < FLIP_TOP ≤ 39 (INFERRED: the top bar's bottom plus a margin).
pub const FLIP_TOP: f32 = (38.0 - REF_PLOT_TOP) as f32;

const _: () = assert!(NODE_GAP == 20.0 && CLAMP_LEFT == 10.0 && CLAMP_RIGHT_FROM_RIGHT == 61.0);
const _: () = assert!(FLIP_TOP > 36.0 && FLIP_TOP <= 39.0);

// ---- pointer ------------------------------------------------------------

/// ⏻, 🎧, a value, the shape icon, ⇕ and ⌄ take a press this many px around their drawn cell
/// (the ✕ button is its whole recessed cell).
// INFERRED: the hit areas are not measured; 2 px keeps ⏻ and 🎧 clear of
// the values and of the ✕ cell (R−21).
pub const BUTTON_HIT_PAD: f32 = 2.0;

const _: () = assert!(BUTTON_HIT_PAD == 2.0);

// ---- visibility --------------------------------------------------------

/// After the pointer leaves the band the box stays at full strength this long, ms, counted from
/// the first frame after the leave.
// VERIFIED (three clips: f33→f108, f33→f110,
// f34→f109): full strength for 1.05–1.08 s after the leave; 1065 is the middle.
pub const HOLD_MS: u64 = 1065;
/// Then it fades out linearly over this long, ms (gone ≈ 1.25 s after the leave).
// VERIFIED (same clips): linear fade over ≈ 0.20 s after the hold.
pub const FADE_OUT_MS: u64 = 200;

const _: () = assert!(HOLD_MS == 1065 && FADE_OUT_MS == 200);
