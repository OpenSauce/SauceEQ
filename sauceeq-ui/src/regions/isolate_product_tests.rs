//! The product reads nothing of the reference layout at run time, and its
//! two behaviour paths that did keep today's values (the review's C3 and C7).
//!
//! - The peak readout's floor ([`ReadoutFloor::TrackSpan`] on `Regions::PRODUCT`) against
//!   today's rule, the reference tracks' floor ([`ReadoutFloor::TracksOf`] the reference; its comparison in the test-only tree): every window
//!   height from the smallest to the largest the window model allows, every analyzer range,
//!   every drawn range, the full view and a zoomed one. Tolerance 0, exact rather than lucky:
//!   the operands differ (the product's rows sit 25 below the reference's), but the two plots
//!   have the same height (H − 25), the window height is a whole number of pixels (exact in
//!   `f32`) and every offset (25, 50, 3) is a small whole number, so each row and each distance
//!   between rows is exact in `f64` and both rules reach the same readings bit for bit.
//! - The output panel's trigger (`bar::layout::output_trigger`) against today's rule, the hit
//!   span widened to at least the reference's 73 px: every window width and height, on the
//!   product and the reference.

use iced::Size;

use crate::backend::{AnalyzerRange, DisplayRange};
use crate::graph::layout::FreqView;
use crate::regions::Regions;
use crate::window::{CEILING_PX, MIN_UI_SIZE, SYSTEM_SCALE_MIN};

/// The smallest window side the model allows, UI units (920 × 384).
pub(crate) const MIN: (u32, u32) = (MIN_UI_SIZE.width as u32, MIN_UI_SIZE.height as u32);
/// The largest side the model allows, UI units: 8192 ÷ 0.25 = 32 768 (`window.rs`).
pub(crate) const MAX_SIDE: u32 = (CEILING_PX / SYSTEM_SCALE_MIN) as u32;
const _: () = assert!(MIN.0 == 920 && MIN.1 == 384 && MAX_SIDE == 32_768);

/// The floor's readings at the two sizes measured, from the method,
/// Range 90 / Db12 / full view: −99.063 at 1187 × 712 and −111.30 at 920 × 384, the reference
/// tracks' floor (`meter::floor_is_the_tracks_bottom`) — a wrong span fails here.
#[test]
fn r1_readout_floor_literals() {
    let at = |w, h| {
        Regions::PRODUCT.readout_floor_db(
            Size::new(w, h),
            DisplayRange::Db12,
            FreqView::full(),
            AnalyzerRange::Db90,
        )
    };
    assert!(
        (at(1187.0, 712.0) - -99.063).abs() < 5e-3,
        "{}",
        at(1187.0, 712.0)
    );
    assert!(
        (at(920.0, 384.0) - -111.30).abs() < 5e-3,
        "{}",
        at(920.0, 384.0)
    );
}
