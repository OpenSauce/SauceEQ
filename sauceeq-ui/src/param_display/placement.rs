//! Where the box sits: centred on the node, its near outline row 20 px from
//! the node centre, clamped to the plot's edges, on its preferred side unless that side does not
//! fit.
//! Pure; pixel-index coordinates (`graph::layout`).

use super::constants as k;

/// Which side of the node the box is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Above the node: the near edge (pointer, tint) is the bottom.
    Above,
    /// Below the node: the near edge is the top.
    Below,
}

/// The box's place: outline columns and rows, side, the pointer's column, and the rows of a
/// value field's press area in its layout's type.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// Left outline column.
    pub x0: f32,
    /// Top outline row.
    pub top: f32,
    /// Width, px (`R = x0 + w − 1`).
    pub w: f32,
    /// Height, px (bottom outline row `top + h − 1`).
    pub h: f32,
    /// Side of the node.
    pub side: Side,
    /// The pointer's centre column (the node's), `None` when the box was clamped.
    pub pointer: Option<f32>,
    /// The cap rows of one value field's press area, before the pad: the layout's text measure
    /// (`Regions::text.field_cap_rows`), which
    /// `input::target` reads.
    pub field_cap_rows: f32,
}

impl Placement {
    /// Right outline column.
    #[must_use]
    pub fn right(&self) -> f32 {
        self.x0 + self.w - 1.0
    }

    /// Bottom outline row.
    #[must_use]
    pub fn bottom(&self) -> f32 {
        self.top + self.h - 1.0
    }
}

/// The limits of the display the clamps and the flip rule read, in pixel-index coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// The plot's top row (the flip row keeps its distance from it).
    pub plot_top: f32,
    /// The plot's left edge (the left clamp keeps its distance from it).
    pub plot_left: f32,
    /// The plot's right edge, its last column + 1 (the right clamp keeps its distance from it).
    pub plot_right: f32,
    /// The 0 dB line: a node at or above it prefers the box above.
    pub zero_db_y: f32,
    /// The −range grid line: a below-box whose bottom row passes it flips above.
    pub bottom_y: f32,
}

impl Limits {
    /// An above-box flips below when its top row would be above this row: [`k::FLIP_TOP`] below
    /// the plot's top (row 38 at 712 px).
    #[must_use]
    pub fn flip_top(&self) -> f32 {
        self.plot_top + k::FLIP_TOP
    }

    /// The smallest x0: [`k::CLAMP_LEFT`] right of the plot's left edge (10 at 1187 px).
    #[must_use]
    pub fn clamp_left(&self) -> f32 {
        self.plot_left + k::CLAMP_LEFT
    }

    /// The largest R: [`k::CLAMP_RIGHT_FROM_RIGHT`] left of the plot's right edge (1126 at
    /// 1187 px).
    #[must_use]
    pub fn clamp_right(&self) -> f32 {
        self.plot_right - k::CLAMP_RIGHT_FROM_RIGHT
    }
}

/// The place of a `w` × `h` box for a node centred at (`node_x`, `node_y`), its value fields
/// `field_cap_rows` rows high (the layout's text measure).
///
/// - x0 = round(node_x − (w − 1) / 2), then x0 ≥ [`Limits::clamp_left`] and R ≤
///   [`Limits::clamp_right`]; a clamped box has no pointer (VERIFIED).
/// - Near outline row at node ± [`k::NODE_GAP`]. Preferred side above when the node is at or
///   above the 0 dB line, else below (INFERRED). Above flips below when the top row would be
///   above [`Limits::flip_top`]; below flips above when the bottom row would pass the −range line
///   (INFERRED). When the other side does not fit either, the preferred side stays (UNVERIFIED).
#[must_use]
pub fn place(
    node_x: f32,
    node_y: f32,
    w: f32,
    h: f32,
    field_cap_rows: f32,
    limits: Limits,
) -> Placement {
    let centred = (node_x - (w - 1.0) / 2.0).round();
    let max_x0 = limits.clamp_right() - (w - 1.0);
    let x0 = centred.min(max_x0).max(limits.clamp_left());
    let pointer = (x0 == centred).then(|| node_x.round());

    let above_top = (node_y - k::NODE_GAP).round() - (h - 1.0);
    let below_top = (node_y + k::NODE_GAP).round();
    let fits_above = above_top >= limits.flip_top();
    let fits_below = below_top + h - 1.0 <= limits.bottom_y;
    let side = if node_y <= limits.zero_db_y {
        if fits_above || !fits_below {
            Side::Above
        } else {
            Side::Below
        }
    } else if fits_below || !fits_above {
        Side::Below
    } else {
        Side::Above
    };
    let top = match side {
        Side::Above => above_top,
        Side::Below => below_top,
    };
    Placement {
        x0,
        top,
        w,
        h,
        side,
        pointer,
        field_cap_rows,
    }
}

/// The place of a box held at the press ("While things
/// move"): `now` (the rule's place for the box as it is) at `held`'s left edge, top row and side
/// — the place it had at the press — with `now`'s width and height, its left edge moved only as
/// far as [`Limits::clamp_right`] needs for a box that grew (and never left of
/// [`Limits::clamp_left`]); its pointer `held`'s while its left edge has not moved.
#[must_use]
pub fn held(now: &Placement, held: &Placement, limits: Limits) -> Placement {
    let x0 = held
        .x0
        .min(limits.clamp_right() - (now.w - 1.0))
        .max(limits.clamp_left());
    Placement {
        x0,
        top: held.top,
        side: held.side,
        pointer: held.pointer.filter(|_| x0 == held.x0),
        ..*now
    }
}
