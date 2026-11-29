//! Shaped chrome, what is left of it: the band controls' block, the pixel-snapping
//! helpers and the outline helpers. The second layout's hump, logo tab and instance-tab axis
//! live in `regions::second_layout`.
//!
//! - [`geometry`]: pure functions, window size (and anchor) in, outlines out; tested
//!   against pixel measurements of the trial captures (1187 × 712).
//! - [`draw`]: the block and two colour helpers; no text, no icons.
//! - [`constants`]: every measured number with its matrix row and source capture.

pub mod constants;
pub mod draw;
pub mod geometry;

pub use draw::draw_block;
pub use geometry::snap_line;
