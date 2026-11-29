//! The frequency scale's drag: a left
//! press on the label strip ([`Target::FreqScale`](super::Target::FreqScale)) holds a
//! [`ScaleDrag`]; each move steps its start rule ([`on_move`]) and sets the view of the pan and
//! zoom travels it holds; the release (or a lost one) ends it, the view staying. A double-click's
//! second press on the strip returns the full view ([`reset`]). The view is UI state
//! (`EqState::view`): no parameter, no host call, no undo state, no selection change.
//!
//! - Zoom: ×2 px per decade per 100 px up, the whole travel counted (VERIFIED, measured:
//!   100 one-pixel steps give ×2.00000; no dead zone, so no drag threshold either), about the
//!   anchor [`Layout::zoom_anchor_x`] picks at the press (VERIFIED; the snap distance, 20 px
//!   inside the measured [19.79, 20.21), and the largest zoom, ×5.775373 = two octaves,
//!   measured as well).
//! - Pan: the pan travel moves the zoomed view by the same pointer px, the grabbed frequency
//!   following the pointer at the current zoom, never past 10 Hz – 30 kHz (measured). The full
//!   view does not pan.
//! - Which of the two a move drives: the start rule F4 ([`ScaleDrag::follow`]; fitted to the
//!   pan traces). A decaying sum of the pointer's steps, D_k = s_k + (1 − a)·D_(k−1), decides at the
//!   first move with |D_x| + |D_y| ≥ T (the *base*): a pan if |D_x| ≥ |D_y|, else a zoom. Before
//!   the base the zoom follows the travel from the press; a pan counts from the base move's x and
//!   keeps the zoom of the move before it; after the base the larger |D| component switches the
//!   mode, the new leg counting from the switching move.
//!
//! **The batching limit (review condition 8).** Moves delivered in one frame reach the rule as
//! one merged step: the display gives every event of an iced batch the batch's one cursor (the
//! held-move arm of `graph/mod.rs` reads `cursor`, not the event's position), so k moves of a
//! frame arrive as one step to the last position and k − 1 zero steps, which the rule skips. The
//! rule matches the measured per-event steps only at ≤ 1 move per frame (the traces moved every 30 ms,
//! slower than a frame; a real mouse at 125 – 1000 Hz is not). The fix:
//! each event's own position, the overlay masking kept.

use super::Action;
use crate::graph::geometry::Point;
use crate::graph::layout::{FreqView, Layout};
use crate::model::EqState;

/// a: the share of D a move lets go (D_k = s_k + (1 − a)·D_(k−1)).
// Fitted, not measured: F4 with the leg rule fits every pan, diagonal and two-leg trace for a in
// [0.0945, 0.1085]; 0.1 is inside the band the fit brackets at T 5.06
// (a 0.0942 breaks the two-leg pan, a 0.1054 the four-step back pan; the zoom tests
// pin it). One by one, a and T would be settled by the
// first moves (4, −1) / (−1, −2, −3) / (2, 3, 3), then 1 px to +100.
pub const SCALE_FOLLOW_A: f64 = 0.1;

/// T: the |D_x| + |D_y| (pointer px) at which the drag's mode is decided (≥).
// Fitted, not measured: at a = 0.1 the results file's band is 5.000 < T ≤
// 5.118 ("Facts" :70; :476-477: T > 5 is `pan2-first5`'s 5 px first move, which does not
// decide); 5.06 is its middle. Settled one by one by approach §7 row 1, as a.
pub const SCALE_DECIDE_PX: f64 = 5.06;

// The pins cite the results file's region ("Facts" :70-71; :476-482); the rows bracket them
// tighter (approach §1, review Q1).
const _: () = assert!(SCALE_FOLLOW_A >= 0.0945 && SCALE_FOLLOW_A <= 0.1085);
const _: () = assert!(SCALE_DECIDE_PX > 5.0 && SCALE_DECIDE_PX <= 5.118);

/// Which travel the moves drive ([`ScaleDrag::follow`]).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Leg {
    /// Before the base: the zoom follows the up travel from the press.
    Undecided,
    /// The pan is `held` plus the travel right of `from_x`.
    Pan { from_x: f64, held: f64 },
    /// The zoom is `held` plus the travel up from `from_y`.
    Zoom { from_y: f64, held: f64 },
}

/// A held scale drag: its press point, the layout of the view at the press (both travels are
/// measured on it, as [`Layout::zoom_by_drag`] requires), the drawn x whose frequency the zoom
/// keeps in place, and the start rule's state: the last position, the decaying sum D (x right,
/// y up), the leg and the two travels (pan px right, zoom px up). All of it lives here, so every
/// end of the drag (release, lost release, `Leave`) drops it with the mode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScaleDrag {
    origin: Point,
    start: Layout,
    anchor_x: f64,
    last: Point,
    sum: (f64, f64),
    leg: Leg,
    pub(crate) pan: f64,
    pub(crate) zoom: f64,
}

/// The scale drag a left press at `pos` on the strip of `layout` starts: no travel, D = 0, the
/// mode undecided.
#[must_use]
pub fn start(layout: &Layout, pos: Point) -> ScaleDrag {
    ScaleDrag {
        origin: pos,
        start: *layout,
        anchor_x: layout.zoom_anchor_x(pos.x),
        last: pos,
        sum: (0.0, 0.0),
        leg: Leg::Undecided,
        pan: 0.0,
        zoom: 0.0,
    }
}

impl ScaleDrag {
    /// One move to `pos` through the start rule F4 with share `a` and threshold `t`
    /// ([`SCALE_FOLLOW_A`], [`SCALE_DECIDE_PX`]); `false` (and nothing changed) for a move to the
    /// last position. D and `t` are in `InputEvent` pos units: logical px, the pointer's px at
    /// scale 1.
    // VERIFIED by 29 pan traces (the zoom tests
    // pin them): the per-event decaying sum
    // and its base; a pan from the base move's x keeping the previous move's zoom; a tie at the
    // base pans (`pan2-diag100` decides at (3, 3)); the zoom live from the press, a zoom decision
    // losing nothing (h7a) and the net zoom clamped (`pan2-max-back`); per
    // event, not per time (`pan2-slow1` / `-slow2`); after the base the larger |D| switches the
    // leg, counted from the switching move (the two `pan2-leg-*` traces only); a tie after the
    // base keeps a pan (`pan2-diag100`, 97 bit-exact ties). INFERRED, each with the trace of
    // approach §7 that would settle it:
    // - a zero step is skipped (review condition 3; forced by the batching above): +1, +2, +3,
    //   then 10 moves at +3 (§7 "zero steps");
    // - a reversal after the base counts net from the base: 100 right, then 50 left (§7
    //   "reversal");
    // - three legs: right 100, up 50, right 50 (§7 "three legs");
    // - other diagonals: 100 × 75, 50 right × 100 up, 100 × 60 (§7 "diagonals");
    // - one big jump decides by its own step: (30 right, 100 up) in one move (§7 "one-event jump");
    // - past an end and back, the net travel is kept: 800 right, then 100 left (§7 "past an end");
    // - other views, window sizes and scale factors (D in logical px): the 1 px pan in the ×4 view
    //   about 5 kHz, zoom-then-pan from the full view, the 1 px pan at another size (§7 "other
    //   views", "other window sizes");
    // - the base's mode read from D, not from the position (identical on all 29), and a tie after
    //   the base keeping a zoom: no trace of §7 separates them.
    pub(crate) fn follow(&mut self, pos: Point, (a, t): (f64, f64)) -> bool {
        if pos == self.last {
            return false;
        }
        let step = (pos.x - self.last.x, self.last.y - pos.y);
        self.last = pos;
        self.sum = (
            step.0 + (1.0 - a) * self.sum.0,
            step.1 + (1.0 - a) * self.sum.1,
        );
        let (dx, dy) = (self.sum.0.abs(), self.sum.1.abs());
        match self.leg {
            // The base: its mode's travel (a pan's is 0, the zoom keeping the previous move's);
            // no switch test.
            Leg::Undecided if dx + dy >= t => {
                if dx >= dy {
                    self.leg = Leg::Pan {
                        from_x: pos.x,
                        held: 0.0,
                    };
                } else {
                    let from_y = self.origin.y;
                    self.leg = Leg::Zoom { from_y, held: 0.0 };
                    self.zoom = from_y - pos.y;
                }
            }
            Leg::Undecided => self.zoom = self.origin.y - pos.y,
            // A switch changes no travel at its own move.
            Leg::Pan { .. } if dy > dx => {
                let held = self.zoom;
                self.leg = Leg::Zoom {
                    from_y: pos.y,
                    held,
                };
            }
            Leg::Pan { from_x, held } => self.pan = held + pos.x - from_x,
            Leg::Zoom { .. } if dx > dy => {
                let held = self.pan;
                self.leg = Leg::Pan {
                    from_x: pos.x,
                    held,
                };
            }
            Leg::Zoom { from_y, held } => self.zoom = held + from_y - pos.y,
        }
        true
    }

    /// The view of the travels held: the view at the press zoomed by the zoom travel about the
    /// anchor, then panned in that zoomed view by the pan travel. No zoom travel keeps the
    /// press's span exactly. Zoom-then-pan equals the measured pan-then-zoom about the panned anchor
    /// but at the ends (`pan2-leg-r100-u50`: 1 kHz at x 757.237 = 664.237 + 93).
    fn view(&self) -> FreqView {
        let zoomed = if self.zoom == 0.0 {
            self.start.view()
        } else {
            self.start.zoom_by_drag(self.anchor_x, -self.zoom)
        };
        self.start.with_view(zoomed).pan_by_drag(self.pan)
    }
}

/// A move of the held drag `d` to `pos`, `eq` showing the current view: one step of the start
/// rule, then [`Action::SetView`] when the view changes. A move to the last position sends
/// nothing.
#[must_use]
pub fn on_move(d: &mut ScaleDrag, eq: &EqState, pos: Point) -> Vec<Action> {
    if !d.follow(pos, (SCALE_FOLLOW_A, SCALE_DECIDE_PX)) {
        return Vec::new();
    }
    let view = d.view();
    if view == eq.view {
        Vec::new()
    } else {
        vec![Action::SetView(view)]
    }
}

/// The second press of a double-click on the strip (the manual: "double-click
/// the scale to reset the zoom"): the full view, if `eq` is not showing it.
// INFERRED: paired by the display's double-click rule (`widgets::pairing`); the
// first press of the pair started a drag of no travel, which changed nothing.
#[must_use]
pub fn reset(eq: &EqState) -> Vec<Action> {
    if eq.view.is_full() {
        Vec::new()
    } else {
        vec![Action::SetView(FreqView::full())]
    }
}
