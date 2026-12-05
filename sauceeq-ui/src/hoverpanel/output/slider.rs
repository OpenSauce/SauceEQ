//! The Depth slider's law (the slider's design, Depth's measured effect; part P4a), pure and
//! tested: where the head lies on the travel for a value, the horizontal drag ([`DepthDrag`]), the wheel
//! ([`wheel`]) and the Ctrl+click value ([`DEPTH_RESET`]).
//!
//! The reference measurement covers only the Depth's effect (the host value multiplies each gain
//! band's dB gain). The range, the drag law and the wheel are answer 4's defaults, kept as built by the
//! orchestrator's calls on `LC-H-PANELS2` (call 2): the reference's
//! drag is speed-dependent and much slower than its pointer (no law fits) and is not taken —
//! each rule below that is ours is tagged "our own rule".

use crate::backend::params::{GAIN_SCALE_MAX, GAIN_SCALE_MIN};
use crate::knob::constants::{
    FINE_RATIO_PLACEHOLDER, WHEEL_NOTCH_PLACEHOLDER, WHEEL_PX_PER_NOTCH_PLACEHOLDER,
};
use crate::widgets::constants::DRAG_THRESHOLD_PX_PLACEHOLDER;
use iced::mouse::ScrollDelta;

/// The travel's length, px: the groove, from its left end to its right end (the design: x 10 …
/// 111 inside the well). The head runs over the whole of it.
pub const DEPTH_TRAVEL_PX: f64 = 101.0;
/// What Ctrl+click on the slider sets the Depth to: 100 % (Ctrl+click resets a knob; the
/// user's hands-on note: Depth resets).
pub const DEPTH_RESET: f64 = 1.0;
/// Depth change per pixel of horizontal drag (right = more): the whole range over the travel,
/// so the head follows the pointer.
// Our own rule (answer 4, call 2): relative drag, linear 0 – 200 % over the 101 px groove.
pub const DEPTH_PER_PX: f64 = (GAIN_SCALE_MAX - GAIN_SCALE_MIN) / DEPTH_TRAVEL_PX;
/// The drag's rate multiplier while Shift is held: the knob's fine ratio, read from its table.
// Our own rule (answer 4, call 2): "Shift × the knob's fine ratio".
pub const DEPTH_FINE_RATIO: f64 = FINE_RATIO_PLACEHOLDER;
/// Horizontal travel from the press before the press becomes a drag, px: the value field's
/// threshold (`widgets::drag_value`), as the bar's output drag. Below it nothing happens, so a
/// click on the groove without a drag changes nothing.
// Our own rule (call 2; the review's C17: a groove click without drag does nothing).
pub const DEPTH_DRAG_THRESHOLD_PX: f64 = DRAG_THRESHOLD_PX_PLACEHOLDER;
/// Depth change per wheel notch: the knobs' normalised notch over the Depth's range.
// Our own rule (call 2): the band knobs' wheel rule (`knob::interaction`).
pub const DEPTH_PER_NOTCH: f64 = (GAIN_SCALE_MAX - GAIN_SCALE_MIN) * WHEEL_NOTCH_PLACEHOLDER;

const _: () = assert!(DEPTH_TRAVEL_PX == 101.0 && DEPTH_RESET == 1.0);
const _: () = assert!(GAIN_SCALE_MIN == 0.0 && GAIN_SCALE_MAX == 2.0);
const _: () = assert!(DEPTH_FINE_RATIO == 0.1 && DEPTH_DRAG_THRESHOLD_PX == 3.0);
const _: () = assert!(WHEEL_NOTCH_PLACEHOLDER == 0.01 && WHEEL_PX_PER_NOTCH_PLACEHOLDER == 20.0);

/// `scale` in the Depth's range.
#[must_use]
pub fn clamp(scale: f64) -> f64 {
    scale.clamp(GAIN_SCALE_MIN, GAIN_SCALE_MAX)
}

/// Where the head lies for `scale`, as a share of the travel from its left end (0) to its right
/// end (1): 100 % at the middle (100 % is the default), 0 % and 200 % at the ends.
// Our own rule (answer 4, call 2): linear, clamped 0 – 200 % (the value then multiplies each gain band's dB gain).
#[must_use]
pub fn travel_share(scale: f64) -> f64 {
    (clamp(scale) - GAIN_SCALE_MIN) / (GAIN_SCALE_MAX - GAIN_SCALE_MIN)
}

/// A step of a [`DepthDrag`]: the move that passed the threshold (the host gesture begins), or
/// a later move. Each carries the value, in the Depth's range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DepthStep {
    Start(f64),
    To(f64),
}

/// A left press on the slider and the drag it becomes. Once the horizontal travel from the
/// press reaches [`DEPTH_DRAG_THRESHOLD_PX`] the value follows the pointer by its whole
/// displacement from the press (the threshold counted in the travel), clamped only in what is
/// sent, so a drag past an end comes back once the pointer does. A Shift change re-bases at the
/// previous pointer column (the travel up to there at the old rate) and the move's own travel
/// applies at the new rate — the bar's output drag (`bar::output::GainDrag`) on the other axis.
// Our own rule (answer 4, call 2): relative, not a jump of the head to the pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DepthDrag {
    /// Pointer column at the press.
    press_x: f32,
    /// Whether the threshold was passed: the host gesture is open.
    started: bool,
    /// The column the value is measured from: the press, or the last Shift re-base.
    origin_x: f32,
    /// The unclamped value at `origin_x`.
    origin: f64,
    /// Shift held (fine rate) as of the last move.
    fine: bool,
    /// Pointer column of the last move.
    last_x: f32,
}

impl DepthDrag {
    /// A press at column `x` with the Depth at `scale`.
    #[must_use]
    pub fn press(x: f32, scale: f64) -> Self {
        Self {
            press_x: x,
            started: false,
            origin_x: x,
            origin: clamp(scale),
            fine: false,
            last_x: x,
        }
    }

    /// Whether the press became a drag (its host gesture is open).
    #[must_use]
    pub const fn started(&self) -> bool {
        self.started
    }

    /// The unclamped value with the pointer at column `x`.
    fn at(&self, x: f32) -> f64 {
        let rate = if self.fine {
            DEPTH_PER_PX * DEPTH_FINE_RATIO
        } else {
            DEPTH_PER_PX
        };
        self.origin + f64::from(x - self.origin_x) * rate
    }

    /// The pointer moved to column `x` with Shift held or not: the drag's start or its next
    /// value, nothing below the threshold.
    pub fn moved(&mut self, x: f32, fine: bool) -> Option<DepthStep> {
        if !self.started {
            if f64::from((x - self.press_x).abs()) < DEPTH_DRAG_THRESHOLD_PX {
                return None;
            }
            (self.started, self.fine, self.last_x) = (true, fine, x);
            return Some(DepthStep::Start(clamp(self.at(x))));
        }
        if fine != self.fine {
            (self.origin, self.origin_x) = (self.at(self.last_x), self.last_x);
            self.fine = fine;
        }
        self.last_x = x;
        Some(DepthStep::To(clamp(self.at(x))))
    }
}

/// A wheel turn of `delta` over the slider with the Depth at `scale` and Shift held or not: the
/// new value, `None` when it does not move (at an end, or a horizontal turn). Up = more; a
/// touchpad's pixels count as notches by the knobs' table.
// Our own rule (call 2): the band knobs' wheel (`knob::interaction`: notch, fine,
// smooth scrolling).
#[must_use]
pub fn wheel(scale: f64, delta: ScrollDelta, fine: bool) -> Option<f64> {
    let notches = match delta {
        ScrollDelta::Lines { y, .. } => f64::from(y),
        ScrollDelta::Pixels { y, .. } => f64::from(y) / WHEEL_PX_PER_NOTCH_PLACEHOLDER,
    };
    let rate = if fine { DEPTH_FINE_RATIO } else { 1.0 };
    let next = clamp(scale + notches * DEPTH_PER_NOTCH * rate);
    (next != clamp(scale)).then_some(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f64 = 1e-12;

    fn lines(y: f32) -> ScrollDelta {
        ScrollDelta::Lines { x: 0.0, y }
    }

    /// The slider's design: 100 % at the travel's middle; 0 % and 200 % at its ends; linear
    /// between (answer 4's default): 50 % a quarter in, 150 % three quarters in.
    #[test]
    fn the_head_lies_at_the_value_on_a_linear_travel() {
        for (scale, share) in [(0.0, 0.0), (0.5, 0.25), (1.0, 0.5), (1.5, 0.75), (2.0, 1.0)] {
            assert!((travel_share(scale) - share).abs() < EPS, "{scale}");
        }
        assert_eq!(travel_share(-1.0), 0.0, "clamped below");
        assert_eq!(travel_share(3.0), 1.0, "clamped above");
    }

    /// Answer 4's rate: 200 % over 101 px, so 101 px right from 0 % reaches 200 % and 50.5 px
    /// right from 100 % reaches 200 %; the threshold (3 px) counted in the travel.
    #[test]
    fn a_drag_moves_the_whole_range_over_the_groove() {
        let mut d = DepthDrag::press(500.0, 0.0);
        assert_eq!(d.moved(502.9, false), None, "under the threshold");
        assert!(!d.started());
        let Some(DepthStep::Start(v)) = d.moved(503.0, false) else {
            panic!("start")
        };
        assert!((v - 3.0 * 2.0 / 101.0).abs() < EPS, "{v}");
        assert!(d.started());
        let Some(DepthStep::To(v)) = d.moved(601.0, false) else {
            panic!("to")
        };
        assert!((v - 2.0).abs() < 1e-6, "101 px right of 0 %: {v}");
        let mut d = DepthDrag::press(500.0, 1.0);
        assert!(d.moved(510.1, false).is_some());
        let Some(DepthStep::To(v)) = d.moved(449.5, false) else {
            panic!("to")
        };
        assert!(v.abs() < EPS, "50.5 px left of 100 %: {v}");
    }

    /// The threshold is horizontal only: a vertical move starts nothing.
    #[test]
    fn a_vertical_move_or_a_click_changes_nothing() {
        let mut d = DepthDrag::press(500.0, 1.0);
        assert_eq!(d.moved(500.0, false), None);
        assert_eq!(d.moved(502.0, true), None);
        assert!(!d.started(), "a click on the groove without a drag");
    }

    /// Past an end the sent value stays clamped and comes back with the pointer.
    #[test]
    fn a_drag_past_an_end_comes_back_with_the_pointer() {
        let mut d = DepthDrag::press(500.0, 1.0);
        assert_eq!(d.moved(700.0, false), Some(DepthStep::Start(2.0)));
        assert_eq!(d.moved(560.6, false), Some(DepthStep::To(2.0)));
        let Some(DepthStep::To(v)) = d.moved(550.5, false) else {
            panic!("to")
        };
        assert!((v - 2.0).abs() < 1e-6, "{v}");
        let Some(DepthStep::To(v)) = d.moved(540.4, false) else {
            panic!("to")
        };
        assert!((v - 1.8).abs() < 1e-6, "10.1 px back: {v}");
    }

    /// Shift: the knob's fine ratio 0.1 from the column it was pressed at, the travel before it
    /// at the full rate.
    #[test]
    fn shift_fine_rebases_at_the_last_column() {
        let mut d = DepthDrag::press(500.0, 1.0);
        let _ = d.moved(510.1, false);
        let Some(DepthStep::To(v)) = d.moved(520.2, true) else {
            panic!("to")
        };
        // 10.1 px at 2/101 per px = +0.2, then 10.1 px at a tenth of it = +0.02.
        assert!((v - 1.22).abs() < 1e-6, "{v}");
        let Some(DepthStep::To(v)) = d.moved(530.3, false) else {
            panic!("to")
        };
        assert!((v - 1.42).abs() < 1e-6, "{v}");
    }

    /// A notch moves 2 % (the knobs' 1 % of the range), Shift 0.2 %; 20 touchpad px are a notch;
    /// nothing at an end or for a horizontal turn.
    #[test]
    fn the_wheel_steps_by_the_knobs_notch() {
        let up = wheel(1.0, lines(1.0), false).expect("up");
        assert!((up - 1.02).abs() < EPS, "{up}");
        let down = wheel(1.0, lines(-1.0), true).expect("down");
        assert!((down - 0.998).abs() < EPS, "{down}");
        let px = wheel(1.0, ScrollDelta::Pixels { x: 0.0, y: 20.0 }, false).expect("px");
        assert!((px - 1.02).abs() < EPS, "{px}");
        assert_eq!(wheel(2.0, lines(1.0), false), None, "at the top");
        assert_eq!(wheel(0.0, lines(-3.0), false), None, "at the bottom");
        assert_eq!(wheel(1.99, lines(1.0), false), Some(2.0), "clamped");
        let sideways = ScrollDelta::Lines { x: 1.0, y: 0.0 };
        assert_eq!(wheel(1.0, sideways, false), None);
    }
}
