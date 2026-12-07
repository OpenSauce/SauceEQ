//! Where a dynamic band's pieces sit on the plot: the range handle with its pins, the beads, the
//! Free detector's corner columns and their tabs. Pure, in canvas coordinates (a pixel's centre
//! at `index + 0.5`, as the dots are drawn): the drawing (`draw::dynamics`) and the press areas
//! read the same places.
//!
//! None of it follows a moving curve's press zones: the places come from the bands' static values
//! and the reported move alone.

use iced::{Point, Rectangle};
use sauceeq_dsp::band::BandParams;

use super::draw::Bands;
use super::draw::nodes;
use super::geometry::node_db;
use super::layout::{Layout, PIXEL_CENTRE};
use crate::chrome::geometry::snap_line;
use crate::param_display::constants::BOX_H;
use crate::param_display::placement::{self, Limits, Side};

/// A bead's distance from its node's centre while parked, px.
pub const BEAD_PARK_PX: f64 = 14.0;
/// The handle's least distance from its node's centre (centre to centre), px.
pub const HANDLE_MIN_PX: f64 = 24.0;
/// The handle's grab half-extents, px: x ± 12, y ± 7 (a 24 × 14 rectangle on the pill).
pub const HANDLE_GRAB_HALF: (f64, f64) = (12.0, 7.0);
/// The hover box's near outline row from the node's centre, px (its far row is this + its
/// height, [`BOX_H`]): the rows a handle on the box's side stays clear of.
pub const BOX_NEAR_PX: f64 = 20.0;
/// How far past a cover a pinned handle sits, px (`--sz-dyn-pin-gap`): its centre 8 px past the
/// hover box's far row, or 8 px over the band controls' block.
pub const PIN_GAP_PX: f64 = 8.0;
/// The handle's centre is never above the plot's top + this, px …
pub const HANDLE_TOP_PX: f64 = 7.0;
/// … nor below the window's bottom − this, px.
pub const HANDLE_BOTTOM_PX: f64 = 18.0;
/// The Free region and its corner lines end this far above the window's bottom, px (above the
/// label strip).
pub const DET_BOTTOM_PX: f64 = 14.0;
/// The corner lines and the tabs start this far under the plot's top, px.
pub const DET_TOP_PX: f64 = 4.0;
/// A tab whose corner lies outside the view sits with its centre this far in from that edge, px.
pub const TAB_PIN_PX: f64 = 7.0;

const _: () = assert!(BEAD_PARK_PX == 14.0 && HANDLE_MIN_PX == 24.0 && PIN_GAP_PX == 8.0);
const _: () = assert!(HANDLE_GRAB_HALF.0 == 12.0 && HANDLE_GRAB_HALF.1 == 7.0);
const _: () = assert!(BOX_NEAR_PX == 20.0 && BOX_H == 54.0);
const _: () = assert!(HANDLE_TOP_PX == 7.0 && HANDLE_BOTTOM_PX == 18.0 && TAB_PIN_PX == 7.0);
const _: () = assert!(DET_BOTTOM_PX == 14.0 && DET_TOP_PX == 4.0);

/// Which way a pinned handle's notch points: toward its true place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notch {
    /// The true place is above.
    Up,
    /// The true place is below.
    Down,
}

/// The range handle's place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Handle {
    /// The band it sets.
    pub band: usize,
    /// The pill's centre.
    pub at: Point,
    /// Its true place's row (the pill's centre unless pinned).
    pub true_y: f32,
    /// The notch of a pinned handle.
    pub notch: Option<Notch>,
}

/// A bead's place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bead {
    /// The band it rides on.
    pub band: usize,
    /// Its centre.
    pub at: Point,
    /// Moving (filled) or at rest (hollow).
    pub moving: bool,
}

/// Which edge of the view a tab is pinned to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    /// The view's left edge.
    Left,
    /// The view's right edge.
    Right,
}

/// A Free corner's tab.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tab {
    /// The low corner (`[`) or the high one (`]`).
    pub low: bool,
    /// Its centre column.
    pub x: f32,
    /// The edge it is pinned to while its corner lies outside the view.
    pub pinned: Option<Edge>,
}

/// The Free detector's picture for the shown band.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Detector {
    /// The band it belongs to.
    pub band: usize,
    /// The region's columns, left and right, within the plot.
    pub region: (f32, f32),
    /// Each corner's column while it lies inside the view (its dashed line).
    pub lines: [Option<f32>; 2],
    /// The low corner's tab, then the high one's.
    pub tabs: [Tab; 2],
}

/// The canvas row of `db` (its pixel's centre).
fn row(layout: &Layout, db: f64) -> f64 {
    f64::from(snap_line((layout.y_of_db(db) + PIXEL_CENTRE) as f32))
}

/// `params` with gain `gain_db`.
fn at_gain(params: &BandParams, gain_db: f64) -> BandParams {
    BandParams { gain_db, ..*params }
}

/// The shown band whose span and handle show: dynamic, enabled, on a gain shape.
#[must_use]
pub fn shown_dynamic(bands: &Bands) -> Option<usize> {
    let i = bands.shown?;
    let slot = &bands.slots[i];
    let p = &slot.params;
    (slot.used && p.enabled && p.shape.has_gain() && bands.dynamics[i].on).then_some(i)
}

/// The side of its node the hover box takes for a node at canvas `node` (the box's own side rule, whether
/// or not the box is shown).
fn box_side(layout: &Layout, node: Point) -> Side {
    let range = layout.db_of_y(layout.db_top());
    let limits = Limits {
        plot_top: layout.plot_top() as f32,
        plot_left: layout.plot_left() as f32,
        plot_right: layout.plot_right() as f32,
        zero_db_y: layout.y_of_db(0.0) as f32,
        bottom_y: layout.y_of_db(-range) as f32,
    };
    let (x, y) = (node.x - PIXEL_CENTRE as f32, node.y - PIXEL_CENTRE as f32);
    placement::place(x, y, 1.0, BOX_H, 0.0, limits).side
}

/// The band controls' block as the graph sees it: its rectangle in a window of `layout`'s size.
#[must_use]
pub fn block(layout: &Layout, bands: &Bands) -> Option<Rectangle> {
    let m = &bands.panel.as_ref()?.0;
    let (size, regions) = (layout.window(), layout.regions());
    let o = crate::panel::widget::origin(m, size, regions)?;
    let w = crate::panel::dynamics::block_width(m, regions);
    let h = crate::chrome::constants::BLOCK_SIZE.1;
    Some(Rectangle::new(o, iced::Size::new(w, h)))
}

/// The shown band's range handle, if drawn: on its node's column where its node would be at
/// (static + range) × Depth, at least [`HANDLE_MIN_PX`] from the node (on the range's side,
/// below for range ≤ 0), pinned clear of the hover box's side, over `block` and inside the plot's
/// rows. Not drawn at Depth 0, nor where no free place is left on the column (the pinned place
/// nearer the node than [`HANDLE_MIN_PX`]).
#[must_use]
pub fn handle(layout: &Layout, bands: &Bands, block: Option<Rectangle>) -> Option<Handle> {
    let band = shown_dynamic(bands)?;
    if bands.gain_scale == 0.0 {
        return None;
    }
    let p = &bands.slots[band].params;
    let range = bands.dynamics[band].range_db;
    let node = nodes::centre(p, layout);
    let (x, yn) = (f64::from(node.x), f64::from(node.y));
    let side = if range <= 0.0 { 1.0 } else { -1.0 };
    // Clamped to the gain range, as the span's far edge is.
    let reach = at_gain(p, (p.gain_db + range) * bands.gain_scale).clamp();
    let mut y = row(layout, node_db(&reach));
    if (y - yn).abs() < HANDLE_MIN_PX {
        y = yn + side * HANDLE_MIN_PX;
    }
    let true_y = y;
    // The hover box's side: centre rows 13 … 81 from the node put the grab on the box's rows.
    let box_dir = match box_side(layout, node) {
        Side::Above => -1.0,
        Side::Below => 1.0,
    };
    let (gh, far) = (HANDLE_GRAB_HALF.1, BOX_NEAR_PX + f64::from(BOX_H));
    let d = (y - yn) * box_dir;
    if (BOX_NEAR_PX - gh..=far + gh).contains(&d) {
        y = yn + box_dir * (far + PIN_GAP_PX);
    }
    let mut over_block = false;
    if let Some(b) = block {
        let (l, r) = (f64::from(b.x), f64::from(b.x + b.width));
        let top = f64::from(b.y);
        if x + HANDLE_GRAB_HALF.0 >= l && x - HANDLE_GRAB_HALF.0 <= r && y + gh >= top {
            y = top - PIN_GAP_PX;
            over_block = true;
        }
    }
    let h = f64::from(layout.window().height);
    // Never `f64::clamp`: on a window shorter than the two margins it would panic.
    y = y
        .max(layout.plot_top() + HANDLE_TOP_PX)
        .min(h - HANDLE_BOTTOM_PX);
    if (y - yn).abs() < HANDLE_MIN_PX {
        return None;
    }
    let notch = if over_block || true_y > y + 0.5 {
        Some(Notch::Down)
    } else if true_y < y - 0.5 {
        Some(Notch::Up)
    } else {
        None
    };
    Some(Handle {
        band,
        at: Point::new(x as f32, y as f32),
        true_y: true_y as f32,
        notch,
    })
}

/// Band `index`'s bead, if it carries one: a used band on a gain shape that is dynamic or still
/// reports a move (the release after Dynamic went off). Moving: at its node's place for the
/// drawn gain ([`Bands::moving`]), parked while that is nearer than [`BEAD_PARK_PX`]; at rest
/// parked [`BEAD_PARK_PX`] from the node's centre on the range's side (below for range ≤ 0).
#[must_use]
pub fn bead(layout: &Layout, bands: &Bands, index: usize) -> Option<Bead> {
    let slot = &bands.slots[index];
    let p = &slot.params;
    let m = bands.live_move(index);
    if !slot.used || !p.shape.has_gain() || !(bands.dynamics[index].on || m != 0.0) {
        return None;
    }
    let node = nodes::centre(p, layout);
    let yn = f64::from(node.y);
    let side = if bands.dynamics[index].range_db <= 0.0 {
        1.0
    } else {
        -1.0
    };
    let parked = yn + side * BEAD_PARK_PX;
    let moving = m != 0.0;
    let y = if moving {
        let ye = row(layout, node_db(&bands.moving(index, p)));
        if (ye - yn).abs() < BEAD_PARK_PX {
            parked
        } else {
            ye
        }
    } else {
        parked
    };
    Some(Bead {
        band: index,
        at: Point::new(node.x, y as f32),
        moving,
    })
}

/// The shown band's Free detector, if shown: dynamic, Free, enabled, on a gain shape. The region
/// runs between the corners' columns, to the view's edge for a corner outside it, whose tab is
/// then pinned [`TAB_PIN_PX`] in from that edge.
#[must_use]
pub fn detector(layout: &Layout, bands: &Bands) -> Option<Detector> {
    let band = shown_dynamic(bands)?;
    let dynamics = &bands.dynamics[band];
    if !dynamics.free {
        return None;
    }
    let (left, right) = (layout.plot_left(), layout.plot_right());
    let column = |hz: f64| f64::from(snap_line((layout.x_of_freq(hz) + PIXEL_CENTRE) as f32));
    let corner = |hz: f64, low: bool| {
        let x = column(hz);
        let (x, pinned) = if x < left {
            (left + TAB_PIN_PX, Some(Edge::Left))
        } else if x > right {
            (right - TAB_PIN_PX, Some(Edge::Right))
        } else {
            (x, None)
        };
        let line = pinned.is_none().then_some(x as f32);
        let edge = match pinned {
            Some(Edge::Left) => left,
            Some(Edge::Right) => right,
            None => x,
        };
        (
            Tab {
                low,
                x: x as f32,
                pinned,
            },
            line,
            edge,
        )
    };
    let (lo, lo_line, a) = corner(dynamics.low_hz, true);
    let (hi, hi_line, b) = corner(dynamics.high_hz, false);
    Some(Detector {
        band,
        region: (a.min(b) as f32, a.max(b) as f32),
        lines: [lo_line, hi_line],
        tabs: [lo, hi],
    })
}
