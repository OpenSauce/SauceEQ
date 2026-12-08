//! Every measured chrome number.
//!
//! **Reference window.** All numbers are logical px measured at **1187 × 712 content px,
//! 100 % scaling**, not at 1200 × 720. Measured with PIL/numpy column/row profiles
//! (scripts kept out of the repo); a "row" is a pixel row index, a
//! "centreline" coordinate is the centre of the 1 px line (`row + 0.5`).
//!
//! **Fixed UI units.** Sizes do not scale with the
//! window: the bar keeps its height, the panel its size; each shape is anchored to the window
//! edge it sits on (bar to the bottom, logo tab to the left). How the shapes anchor at other
//! window sizes is UNVERIFIED (Medium vs Large vs Very Large at 100 %).
//!
//! **Colours.** No sampled colour value appears in this crate. Where a shape needs
//! shades beyond the visual-language tokens, the shade is the token moved by the number of
//! 8-bit levels the measured shade sits from its own base colour (the rule `theme`
//! uses for the grid levels), or mixed towards a colour by a measured ratio. Only those offsets
//! and ratios are recorded here; the samples they were computed from are in the report.

use crate::panel::buttons::TOP_UP;

/// Reference window the numbers were measured in.
pub const REFERENCE_WINDOW: (f32, f32) = (1187.0, 712.0);

// ---------------------------------------------------------------------------------------
// Bottom strip — [de] rows 686..711.
// ---------------------------------------------------------------------------------------

/// Bar height: from the highlight row (687) to the window bottom (712).
// [de] column x 300 (the 1200 × 720 manual image: 24 px).
pub const BAR_HEIGHT: f32 = 25.0;

/// Narrowest window: the width the trial's bottom strip supported with its measured instance tab
/// (below it the tab's bottom-left corner ran into the left shoulder; the shapes left with
/// the reference outlines, the width stays). The smallest size is UNVERIFIED.
// Derived: 2 · (shoulder top x 172.5 + tab half-width at the bottom − axis
// offset).
pub const MIN_WINDOW_WIDTH: f32 = 588.0;

// ---------------------------------------------------------------------------------------
// Top-bar logo tab — [de] rows 0..38, x 95..445.
// ---------------------------------------------------------------------------------------

/// Mirror axis of the tab. The trial's "BUY NOW" button hides the right end above y 28;
/// assumed symmetric.
// [de] highlight rows pair about x 289.5 over y 28..35.
pub const LOGO_TAB_AXIS: f32 = 289.5;

// ---------------------------------------------------------------------------------------
// Band panel — [fbos], B3 selected, panel x 413..853.
// ---------------------------------------------------------------------------------------

/// Half the distance between the left and right border centrelines (outer width 441 px).
// [fbos] border columns 413 and 853 about the centre 633.5
// (the 1200 × 720 manual image: 462 px).
pub const PANEL_HALF_WIDTH: f32 = 220.0;
/// Hump apex (flat top border) centreline, px above the window bottom (row 531 of 712), stated
/// from the panel's top border row ([`TOP_UP`], row 554); the hump rises 23 px over the side top.
// [fbos] row 531 at x 614–652 (21 px to y 533 of 720).
pub const PANEL_APEX_UP: f32 = TOP_UP + (554.0 - 531.5);
/// Accent share of the top border at the hump apex (mix from the neutral border towards the
/// accent) — none (no border). Read by today's shape button.
pub const PANEL_BORDER_ACCENT: f32 = 0.0;

/// The band controls' block, px: 441 × 126, fixed at every window size (`--sz-panel-w`,
/// `--sz-panel-h`). Its top-left pixel is the panel origin
/// (`panel::widget::origin`); its rectangle less its corners is the product's body press area
/// (`regions::PanelBody::Block`).
pub const BLOCK_SIZE: (f32, f32) = (441.0, 126.0);
/// The block's corner radius, px (`--r-panel`).
pub const BLOCK_RADIUS: f32 = 18.0;

const _: () = assert!(BLOCK_SIZE.0 == 441.0 && BLOCK_SIZE.1 == 126.0 && BLOCK_RADIUS == 18.0);
// The block is the hump's width: its border columns are the panel's (`panel::placement`).
const _: () = assert!(BLOCK_SIZE.0 == 2.0 * PANEL_HALF_WIDTH + 1.0);

// ---------------------------------------------------------------------------------------
// The dynamic band's block sizes (`--sz-dyn-*`, `--sw-dyn-*`, `--r-dyn-*`; the plot's own sizes
// are added by the plot's pieces).
// ---------------------------------------------------------------------------------------

/// The dynamics section's width, px (`--sz-dyn-wing-w`): while the shown band is dynamic the
/// block is [`BLOCK_SIZE`] + this wide, [`DYN_BLOCK_W`].
pub const DYN_WING_W: f32 = 352.0;
/// The block's width while the shown band is dynamic, px: `--sz-panel-w` + `--sz-dyn-wing-w`.
pub const DYN_BLOCK_W: f32 = BLOCK_SIZE.0 + DYN_WING_W;
/// The section's second and third rows' height, px (`--sz-dyn-row-h`) …
pub const DYN_ROW_H: f32 = 24.0;
/// … and the live line's (`--sz-dyn-live-h`).
pub const DYN_LIVE_H: f32 = 18.0;
/// A labelled well's text inset, px (`--sz-dyn-well-pad`).
pub const DYN_WELL_PAD: f32 = 8.0;
/// A segmented well's chosen cell: its inset in the well and its radius, px
/// (`--sz-dyn-seg-inset`, `--r-dyn-seg`).
pub const DYN_SEG_INSET: f32 = 2.0;
/// See [`DYN_SEG_INSET`].
pub const DYN_SEG_RADIUS: f32 = 6.0;
/// The move and level bars: height, distance above the well's bottom, radius, px
/// (`--sz-dyn-bar-h`, `--sz-dyn-bar-b`, `--r-dyn-bar`).
pub const DYN_BAR: (f32, f32, f32) = (3.0, 3.0, 1.5);
/// The threshold tick: width, height, radius, px (`--sz-dyn-tick-w`, `-h`, `--r-dyn-tick`).
pub const DYN_TICK: (f32, f32, f32) = (2.0, 7.0, 1.0);
/// The live line's gaps, px: between pairs, label to value, the notice's
/// (`--sz-dyn-live-gap`, `--sz-dyn-pair-gap`, `--sz-dyn-notice-gap`).
pub const DYN_LIVE_GAPS: (f32, f32, f32) = (14.0, 4.0, 6.0);
/// The rule parting the section from the 441 part: its width and its inset from the block's
/// top and bottom, px (`--sw-dyn-rule`, `--sz-dyn-rule-inset`).
pub const DYN_RULE: (f32, f32) = (1.0, 16.0);
/// The order sign's cell width, px (`--sz-dyn-ord-w`).
pub const DYN_ORD_W: f32 = 20.0;

const _: () = assert!(DYN_WING_W == 352.0 && DYN_BLOCK_W == 793.0);
const _: () = assert!(DYN_ROW_H == 24.0 && DYN_LIVE_H == 18.0 && DYN_WELL_PAD == 8.0);
const _: () = assert!(DYN_SEG_INSET == 2.0 && DYN_SEG_RADIUS == 6.0 && DYN_ORD_W == 20.0);
const _: () = assert!(DYN_BAR.0 == 3.0 && DYN_BAR.1 == 3.0 && DYN_BAR.2 == 1.5);
const _: () = assert!(DYN_TICK.0 == 2.0 && DYN_TICK.1 == 7.0 && DYN_TICK.2 == 1.0);
const _: () = assert!(DYN_LIVE_GAPS.0 == 14.0 && DYN_LIVE_GAPS.1 == 4.0);
const _: () = assert!(DYN_LIVE_GAPS.2 == 6.0 && DYN_RULE.0 == 1.0 && DYN_RULE.1 == 16.0);
