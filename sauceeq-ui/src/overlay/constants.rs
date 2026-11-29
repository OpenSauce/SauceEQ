//! Overlay timing and placement constants, each with the matrix row it serves.
//!
//! Values marked `_PLACEHOLDER` are not measured: the behaviour is
//! UNVERIFIED and the constant only names the gap until the capture checklist
//! item in its doc comment resolves it. Nothing here is a design choice to keep.

/// Delay between the pointer entering a hover-popup trigger (the bottom-strip
/// analyzer label and output buttons) and the panel opening, in ms.
///
/// The manual says the panels pop up "automatically when you
/// hover" / "as soon as you hover"; the open timing is unknown. Resolve with
/// capture checklist E41: hover each button, time the open from a screen
/// recording.
pub const HOVER_OPEN_DELAY_MS_PLACEHOLDER: u64 = 200;

/// Smallest distance between a placed overlay and the window edge, logical px.
///
/// The measured edge-avoidance margin for the parameter display
/// and its menus is unknown. Resolve with capture checklist D27 / item 27
/// (`paramdisplay-corner-topright`, `panel-edge-left`, `panel-edge-right`).
pub const WINDOW_MARGIN_PLACEHOLDER: f32 = 4.0;

/// Closest a placement's pointer may get to the overlay's left or right edge,
/// logical px: the parameter-box corner radius (6) plus the pointer half-width
/// (6), visual-language §5 "parameter box … radius 6, pointer 6 px",
/// so the pointer never sits on a rounded corner.
pub const POINTER_EDGE_INSET: f32 = 12.0;
