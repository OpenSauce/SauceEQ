//! The lasso. A first left press on the empty
//! background that moves 5 px on one axis ([`past_threshold`](super::drag::past_threshold)),
//! with at least one band and neither Ctrl nor Shift held, draws a rectangle from the press point
//! to the pointer (both clamped to the plot) and selects, live, exactly the bands whose dot centre
//! lies inside it. It creates nothing and records no undo state (selection is not undoable).
//!
//! - **Source.** A lasso mid-drag over two bands (B1 and B2 ringed while held) and after it
//!   (both stay selected); a rectangle over
//!   B2's curve but not its dot leaves B2 unselected.
//! - **Dot only.** A band counts when its dot centre ([`geometry::node_pos`], what a click hits)
//!   is inside the rectangle, edges included; a curve or fill crossing it does not. Bypassed bands
//!   count like the others: a click selects them too (`hit::dot_at` takes every used band).
//! - **Order.** The bands are kept in the order their dots entered the rectangle (several in one
//!   move: ascending band number), and the selection's click order is that order reversed, so the
//!   panel shows the band that entered **last**: in `lasso-mid-drag-2bands` the driver's straight
//!   600 ms path puts B1's dot inside at 71 % of the path and
//!   B2's at 85 %, and the panel shows B2 (FREQ arc to +64.6° ≈ 2.9 kHz, GAIN arc right of 0 dB).
//!   The active band and the range anchor are that band too.
//! - **Earlier selection.** Replaced from the moment the lasso starts.

use sauceeq_dsp::band::BandId;

use super::Action;
use crate::graph::geometry::{self, Point};
use crate::graph::layout::Layout;
use crate::model::EqState;
use crate::model::state::LassoRect;

/// A lasso in progress.
#[derive(Clone, Debug, PartialEq)]
pub struct Lasso {
    /// The press point, clamped to the plot.
    pub origin: Point,
    /// The rectangle last set on the state.
    pub rect: LassoRect,
    /// The bands inside, oldest entry first (ties: ascending band number).
    pub entered: Vec<BandId>,
}

/// Whether a background press with `mods` that passed the threshold draws a lasso: at least one
/// band exists (with none the gesture is EQ Sketch, extended and not built, so it does nothing)
/// and no Ctrl or Shift (their add / toggle lassos are not built: such a drag does nothing).
#[must_use]
pub fn allowed(eq: &EqState, mods: super::Modifiers) -> bool {
    !mods.ctrl && !mods.shift && !eq.used_bands().is_empty()
}

/// The press at `origin` passed the threshold at `pos`: the lasso and its first actions (the
/// rectangle, and the selection replaced by the dots inside).
// INFERRED: the lasso replaces an earlier selection from its start (with
// a prior selection UNVERIFIED).
#[must_use]
pub fn start(eq: &EqState, layout: &Layout, origin: Point, pos: Point) -> (Lasso, Vec<Action>) {
    let origin = clamp(layout, origin);
    let rect = rect(origin, clamp(layout, pos));
    let entered = inside(eq, layout, &rect);
    let mut actions = vec![Action::SetLasso(Some(rect))];
    let clicked = clicked(&entered);
    if eq.selection.clicked() != clicked.as_slice() {
        actions.push(Action::SetSelection(clicked));
    }
    let lasso = Lasso {
        origin,
        rect,
        entered,
    };
    (lasso, actions)
}

/// A move during the lasso: the rectangle follows the pointer, the selection the dots inside.
/// Only what changed is sent, so a move that changes neither sends nothing.
pub fn on_move(l: &mut Lasso, eq: &EqState, layout: &Layout, pos: Point) -> Vec<Action> {
    let mut actions = Vec::new();
    let rect = rect(l.origin, clamp(layout, pos));
    if rect != l.rect {
        l.rect = rect;
        actions.push(Action::SetLasso(Some(rect)));
    }
    let now = inside(eq, layout, &rect);
    let mut entered = l.entered.clone();
    entered.retain(|b| now.contains(b));
    entered.extend(now.iter().filter(|&b| !l.entered.contains(b)));
    if entered != l.entered {
        l.entered = entered;
        actions.push(Action::SetSelection(clicked(&l.entered)));
    }
    actions
}

/// The lasso ends (release, Leave, or a press after a lost release): the rectangle goes, the
/// selection stays as it is.
#[must_use]
pub fn end() -> Vec<Action> {
    vec![Action::SetLasso(None)]
}

/// The used bands whose dot centre is inside `rect`, ascending.
#[must_use]
pub fn inside(eq: &EqState, layout: &Layout, rect: &LassoRect) -> Vec<BandId> {
    let dot = |b: BandId| geometry::node_pos(&eq.snapshot.band(b).params, layout);
    eq.used_bands()
        .into_iter()
        .filter(|&b| {
            let c = dot(b);
            rect.contains(c.x, c.y)
        })
        .collect()
}

/// The selection's click order for `entered`: the last band to enter first (the shown band).
fn clicked(entered: &[BandId]) -> Vec<BandId> {
    entered.iter().rev().copied().collect()
}

fn rect(from: Point, to: Point) -> LassoRect {
    LassoRect {
        x0: from.x,
        y0: from.y,
        x1: to.x,
        y1: to.y,
    }
}

/// `p` clamped to the plot's pixels (pixel-index coordinates). The last column and row are kept
/// at or past the first, so the bounds stay ordered (`f64::clamp` panics otherwise) on any
/// `Regions` at any window: a plot with no row or column left clamps to its first one
/// (a degenerate layout). Where the bounds are ordered nothing changes.
pub(crate) fn clamp(layout: &Layout, p: Point) -> Point {
    let (left, top) = (layout.plot_left(), layout.plot_top());
    let right = (layout.plot_right() - 1.0).max(left);
    let bottom = (layout.plot_bottom() - 1.0).max(top);
    Point::new(p.x.clamp(left, right), p.y.clamp(top, bottom))
}
