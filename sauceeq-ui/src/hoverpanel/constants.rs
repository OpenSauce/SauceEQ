//! The analyzer and output panels' fade lengths, as frame counts of the
//! 60 fps reference clips.
//!
//! The four fade lengths are measured on hover-opened panels. SauceEQ opens and
//! closes these panels by a click only (a user-approved choice), so using
//! the fades on a click is ours; the hover delays (12 / 13 frames) are not used.
//!
//! Kept in frames, not milliseconds: the clips measure frames, and the rounded 167 ms put α 1 one
//! frame late (0.998 at f56). In ms: 10 f = 166.7, 9 f = 150. What the numbers mean (the
//! machine's α law, INFERRED; the pins are the frame counts): the first visible frame comes the
//! frame after the opening click and α reaches 1 FADE_IN later; the first dimmer frame comes the
//! frame after the closing click and α reaches 0 FADE_OUT later. The frame-count tests
//! (`tests.rs`, `analyzer_click_fades_*` / `output_click_fades_*`) pin all four.

/// The clips' frame rate: one frame is 1/60 s, the α step's unit.
pub const FRAMES_PER_SECOND: f64 = 60.0;

/// Analyzer panel: its first visible frame → α 1.
// First frame f46, complete f56 (≈ 0.17 s).
pub const ANALYZER_FADE_IN_FRAMES: u32 = 10;
/// Analyzer panel: the first dimmer frame → gone.
// Fade f166 → f176 (≈ 0.17 s).
pub const ANALYZER_FADE_OUT_FRAMES: u32 = 10;

/// Output panel: its first visible frame → α 1.
// First frame f47, complete f56 (≈ 0.15 s).
pub const OUTPUT_FADE_IN_FRAMES: u32 = 9;
/// Output panel: the first dimmer frame → gone.
// Fade f167 → f176 (≈ 0.15 s).
pub const OUTPUT_FADE_OUT_FRAMES: u32 = 9;

// The panels' look: SauceEQ's own values.
// The reference layout's two sizes are placeholders (`layer::panel_rect`'s rule
// places them); the block's corners, fill and edge are the design's
// on both layouts.

/// The analyzer panel's width and height, px. PROVISIONAL: placeholder until the panels' design
/// slice.
pub const ANALYZER_PANEL_SIZE: (f32, f32) = (360.0, 150.0);
/// The output panel's width and height, px. PROVISIONAL: placeholder until the panels' design
/// slice.
pub const OUTPUT_PANEL_SIZE: (f32, f32) = (300.0, 150.0);
/// The drawer block's two lower corner radii, px (`--r-box` 12: "top
/// corners square, the two lower corners r `--r-box` 12"). The top corners are square.
pub const PANEL_RADIUS: f32 = 12.0;
/// The drawer block's fill (`--c-drawer`), drawn at the machine's α: the dark palette's
/// derived role `hoverpanel_fill` (the layer draws the current mode's field).
pub const PANEL_FILL: iced::Color = crate::theme::DRAWER;

// The product's drawers (the sizes
// `--sz-drawer-anlz-*` / `--sz-drawer-out-*`): `Regions::PRODUCT.panels` reads these, the
// reference keeps the placeholder rule above. The rectangle is the place and the press area;
// the block's look is the four constants above.

/// The drawers' top row: the bar's lower edge ("each drawer hangs from the bar's lower
/// edge (top y 25)").
pub const DRAWER_TOP: f32 = crate::chrome::constants::BAR_HEIGHT;
/// The analyzer drawer's width and height, px (712, 25, 236, 166 at 1187 × 712).
pub const ANALYZER_DRAWER_SIZE: (f32, f32) = (236.0, 166.0);
/// The output drawer's width and height, px (954, 25, 137, 181 at 1187 × 712).
pub const OUTPUT_DRAWER_SIZE: (f32, f32) = (137.0, 181.0);
