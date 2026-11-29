//! Where the panel and its knobs sit: pure, window size in,
//! positions out. x is in the display's pixel-index frame (`graph::layout`), canvas positions
//! are pixel centres, so 1 px lines land on whole columns.

use iced::{Point, Size, Vector};

use super::KnobId;
use crate::chrome::constants::PANEL_HALF_WIDTH;
use crate::chrome::snap_line;
use crate::graph::layout::PIXEL_CENTRE;
use crate::knob::{KnobGeometry, KnobSize};
use crate::regions::Regions;
use crate::theme::KNOB_DISC_DIAMETER;

/// Base (FREQ / Q) knob diameter; GAIN and its ring follow `KnobSize`'s 1.16 / 1.56.
// FREQ outer ⌀ 56 (x 548–603).
pub const BASE_DIAMETER: f32 = 56.0;

/// The knob cells' spacing in the band-control block, px: `--sz-cell-w` 124
/// (the discs at block x 60, 184, 308).
pub const KNOB_DX: f32 = 124.0;
/// From a knob's centre to its label's and value line's left edge, px: `--sz-cell-text-x` 57 from
/// the 50 px disc's left (57 − 25 = 32).
pub const KNOB_TEXT_DX: f32 = 57.0 - KNOB_DISC_DIAMETER / 2.0;
/// From a knob's centre to its label's line-box top, px: the disc's top + 7 (block y 63
/// on a disc centred on y 81).
pub const KNOB_LABEL_DY: f32 = 7.0 - KNOB_DISC_DIAMETER / 2.0;
/// From a knob's centre to its value line's line-box top, px: the disc's top + 23
/// (block y 79 on a disc centred on y 81).
pub const KNOB_VALUE_DY: f32 = 23.0 - KNOB_DISC_DIAMETER / 2.0;
// The value line's size and face are `--fs-value` / `--fw-value`'s one constant,
// `panel::constants::VALUE_TEXT_PX` / `VALUE_TEXT_FACE`.

const _: () = assert!(KNOB_DX == 124.0 && KNOB_TEXT_DX == 32.0 && KNOB_LABEL_DY == -18.0);
const _: () = assert!(KNOB_VALUE_DY == -2.0);
const _: () = assert!(BASE_DIAMETER == 56.0);

/// [`centre_x`] with the left border column held in `clamps.0 ..= width − clamps.1` (a layout's
/// [`Regions::panel_x_clamps`]).
#[must_use]
pub fn centre_x_in(mean_x: f64, width: f32, clamps: (f32, f32)) -> f32 {
    let c = snap_line((mean_x + PIXEL_CENTRE) as f32);
    let lo = clamps.0 + PANEL_HALF_WIDTH + 0.5;
    let hi = width.round() - clamps.1 + PANEL_HALF_WIDTH + 0.5;
    c.min(hi).max(lo)
}

/// The panel's left and right border columns for centre `c`.
#[must_use]
pub fn border_columns(c: f32) -> (f32, f32) {
    (c - 0.5 - PANEL_HALF_WIDTH, c - 0.5 + PANEL_HALF_WIDTH)
}

impl KnobId {
    /// Size class.
    #[must_use]
    pub const fn size(self) -> KnobSize {
        match self {
            Self::Gain => KnobSize::Gain,
            Self::Freq | Self::Q => KnobSize::Normal,
        }
    }

    /// The knob widget's geometry (box size, centre in the box, label and marker offsets).
    #[must_use]
    pub fn geometry(self) -> KnobGeometry {
        KnobGeometry::new(self.size(), BASE_DIAMETER)
    }

    /// Knob centre in the window for the panel origin `o` (left border column, top border row)
    /// on `regions` ([`Regions::panel_knob_centres`]).
    #[must_use]
    pub fn centre_on(self, o: Point, regions: &Regions) -> Point {
        o + regions.panel_knob_centres[self.index()]
    }

    /// The top-left of the label's line box (left-aligned, line height 1) for the panel origin
    /// `o` on `regions`: the knob centre + ([`KNOB_TEXT_DX`], [`KNOB_LABEL_DY`])
    /// (the disc's origin + (57, 7)).
    #[must_use]
    pub fn label_line(self, o: Point, regions: &Regions) -> Point {
        self.centre_on(o, regions) + Vector::new(KNOB_TEXT_DX, KNOB_LABEL_DY)
    }

    /// The top-left of the value line's line box (left-aligned, line height 1) for the panel
    /// origin `o` on `regions`: the knob centre + ([`KNOB_TEXT_DX`], [`KNOB_VALUE_DY`])
    /// (block 117, 79 · 241, 79 · 365, 79).
    #[must_use]
    pub fn value_line(self, o: Point, regions: &Regions) -> Point {
        self.centre_on(o, regions) + Vector::new(KNOB_TEXT_DX, KNOB_VALUE_DY)
    }

    /// Its place in [`KnobId::ALL`] (and in [`Regions::panel_knob_centres`]).
    const fn index(self) -> usize {
        match self {
            Self::Freq => 0,
            Self::Gain => 1,
            Self::Q => 2,
        }
    }
}

/// Radius of the GAIN ring's 1 px line: half the ring diameter, the line inside it.
#[must_use]
pub fn ring_radius() -> f32 {
    crate::knob::widget::diameter(KnobSize::Ring, BASE_DIAMETER) / 2.0 - 0.5
}

/// [`marker`] for the panel origin `o` on `regions`.
#[must_use]
pub fn marker_on(knob: KnobId, o: Point, regions: &Regions) -> Point {
    marker_over(knob, knob.centre_on(o, regions))
}

/// The marker's centre over `knob` centred on `centre`.
pub(crate) fn marker_over(knob: KnobId, centre: Point) -> Point {
    let q = KnobId::Q.geometry();
    let above_edge = q.centre.y - q.marker_label.y - q.radius;
    let edge = match knob {
        KnobId::Gain => ring_radius() + 0.5,
        KnobId::Freq | KnobId::Q => knob.geometry().radius,
    };
    Point::new(centre.x, centre.y - edge - above_edge)
}

/// Whether the panel fits `window` (a degenerate first layout is skipped).
#[must_use]
pub fn fits(window: Size) -> bool {
    use crate::chrome::constants::{MIN_WINDOW_WIDTH, PANEL_APEX_UP};
    window.width >= MIN_WINDOW_WIDTH && window.height >= PANEL_APEX_UP
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knob_and_ring_diameters() {
        let d = |k: KnobId| 2.0 * k.geometry().radius;
        assert!((d(KnobId::Freq) - 56.0).abs() <= 0.5);
        // Rim radius between its pixel centres (create-dbl-1k-mid row 597 /
        // 594): FREQ 548.5–602.5 → 27, GAIN 632.5–696.5 → 32. The knob widget strokes its
        // 2/55 R rim inside R. (The first count's "GAIN ≈ 66, x 632–697" counts the dark column 697.)
        let rim = |k: KnobId| k.geometry().radius * (1.0 - 1.0 / 55.0);
        assert!(
            (rim(KnobId::Freq) - 27.0).abs() <= 0.5,
            "{}",
            rim(KnobId::Freq)
        );
        assert!(
            (rim(KnobId::Gain) - 32.0).abs() <= 0.5,
            "{}",
            rim(KnobId::Gain)
        );
        // Ring ⌀ 87 (x 621–707): its 1 px line within 0.5 px of the pixel centres 621.5/707.5.
        assert!((ring_radius() - 43.0).abs() <= 0.5, "{}", ring_radius());
    }
}
