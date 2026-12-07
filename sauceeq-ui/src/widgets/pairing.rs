//! Double-click pairing: the one rule the display, both menu layers, the knobs (the band panel's,
//! the output drawer's knob and Depth) and (time only) the value fields use to decide that a
//! press is the second of a double-click.
//!
//! A press is the second of a double-click when the press before it was of the same button, less
//! than [`DOUBLE_CLICK_MS`] earlier and at most [`DOUBLE_CLICK_MAX_PX`] away on each axis. A
//! paired press closes its pair: the next press starts a new one, so a third quick press is a
//! single click and a fourth pairs with it. [`Pairing`] is pure: the caller passes the press time
//! (the widgets `Instant::now()`), so the tests are exact and need no sleeping.
//!
//! The value fields (`widgets::drag_value`) read [`DOUBLE_CLICK_MS`] through `knob::constants`
//! and apply no distance rule. The knobs, whose double-click resets, use [`Pairing`] whole, and
//! a press that turned a knob starts no pair (our own rule).
//!
//! Both limits are the system defaults the measured build read: it takes them from the
//! system's double-click settings (with 300 ms / 8 px set in Wine the limits
//! moved to < 300 ms and < 4 px per axis). Reading the desktop's own setting is not done here.

use std::time::Instant;

use iced::{Point, mouse};

/// The time from a press to the next press of the same button below which they pair into a
/// double-click, in milliseconds, press to press (a gap of exactly this does not pair).
// VERIFIED (pointer traces):
// pairs at 380, 390, … 490 ms, none at 500, 510, 520 ms. It is the
// harness prefix's (and the user's Wine prefix's) `DoubleClickSpeed` 500, which Wine's user32
// compares as "less than". 250 / 350 ms pair, 550 ms does not.
pub const DOUBLE_CLICK_MS: f64 = 500.0;
// 490 ms pairs, 500 ms does not (strict `<`).
const _: () = assert!(DOUBLE_CLICK_MS > 490.0 && DOUBLE_CLICK_MS <= 500.0);

/// Farthest the second press may lie from the first on each axis (|dx| and |dy|), in logical
/// pixels, for the two to pair.
// VERIFIED (pointer traces, 0.1 s apart): pairs at (0, 0), (1, 0), (0, 1),
// (1, 1); none at (2, 0), (0, 2), (2, 1), (1, 2), (2, 2), (3, 0), (0, 3). Wine's rule for the
// prefix's `DoubleClickWidth` / `Height` 4: |d| < 4 / 2 on each axis, i.e. ≤ 1 at whole px.
// INFERRED between whole px (fractional logical positions at a non-100 % scale): ≤ 1 (Wine's
// "< 2" would also pair 1.5 px; only whole px were measured).
pub const DOUBLE_CLICK_MAX_PX: f32 = 1.0;
// 1 px pairs, 2 px does not.
const _: () = assert!(DOUBLE_CLICK_MAX_PX >= 1.0 && DOUBLE_CLICK_MAX_PX < 2.0);

/// One press: which button, where (any frame fixed between presses), when.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Press {
    button: mouse::Button,
    at: Point,
    time: Instant,
}

impl Press {
    /// Whether `next` is the second of a double-click whose first press is `self`.
    fn pairs_with(&self, next: &Press) -> bool {
        let soon = next
            .time
            .checked_duration_since(self.time)
            .is_some_and(|gap| gap.as_secs_f64() * 1000.0 < DOUBLE_CLICK_MS);
        let near = (next.at.x - self.at.x).abs() <= DOUBLE_CLICK_MAX_PX
            && (next.at.y - self.at.y).abs() <= DOUBLE_CLICK_MAX_PX;
        self.button == next.button && soon && near
    }
}

/// The press a next press may pair with: the last press that did not itself pair, if any.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Pairing {
    first: Option<Press>,
}

impl Pairing {
    /// Records a press of `button` at `at` at `time`, and returns whether it is the second of a
    /// double-click. A paired press starts no pair of its own.
    pub fn press(&mut self, button: mouse::Button, at: Point, time: Instant) -> bool {
        let press = Press { button, at, time };
        let paired = self.first.is_some_and(|first| first.pairs_with(&press));
        self.first = (!paired).then_some(press);
        paired
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const LEFT: mouse::Button = mouse::Button::Left;
    const AT: Point = Point::new(400.0, 300.0);

    /// Whether a second left press `gap_ms` after a first at [`AT`], offset by (`dx`, `dy`), pairs.
    fn second_pairs(gap_ms: u64, dx: f32, dy: f32) -> bool {
        let t0 = Instant::now();
        let mut pairing = Pairing::default();
        assert!(!pairing.press(LEFT, AT, t0), "a first press never pairs");
        let at = Point::new(AT.x + dx, AT.y + dy);
        pairing.press(LEFT, at, t0 + Duration::from_millis(gap_ms))
    }

    /// Pointer traces, press to press: pairs at 380,
    /// 390, … 490 ms, none at 500, 510, 520 ms; 250 / 350 ms pair and 550 ms does
    /// not.
    #[test]
    fn pairing_gaps_h1() {
        let pairs = [250, 350, 380, 390, 400, 450, 480, 490, 499];
        for gap_ms in pairs {
            assert!(second_pairs(gap_ms, 0.0, 0.0), "gap {gap_ms} ms pairs");
        }
        for gap_ms in [500, 510, 520, 550] {
            assert!(!second_pairs(gap_ms, 0.0, 0.0), "gap {gap_ms} ms");
        }
    }

    /// Pointer traces (0.1 s press to press): pairs at (0, 0), (1, 0), (0, 1), (1, 1);
    /// none at (2, 0), (3, 0), (0, 2), (0, 3), (2, 1), (1, 2), (2, 2). 3 and 5 px
    /// do not pair. The rule is per axis: (1, 1) lies 1.41 px away and pairs.
    #[test]
    fn pairing_distance_h1() {
        let near = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0), (-1.0, -1.0)];
        for (dx, dy) in near {
            assert!(second_pairs(100, dx, dy), "offset ({dx}, {dy}) pairs");
        }
        let far = [
            (2.0, 0.0),
            (3.0, 0.0),
            (0.0, 2.0),
            (0.0, 3.0),
            (2.0, 1.0),
            (1.0, 2.0),
            (2.0, 2.0),
            (-2.0, 0.0),
            (0.0, -2.0),
            (5.0, 0.0),
        ];
        for (dx, dy) in far {
            assert!(!second_pairs(100, dx, dy), "offset ({dx}, {dy})");
        }
    }

    /// A press of another button never pairs, and becomes the press the next one is checked
    /// against: left, right, left at once and on one spot are three single presses.
    #[test]
    fn a_different_button_does_not_pair() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut pairing = Pairing::default();
        assert!(!pairing.press(LEFT, AT, ms(0)));
        assert!(!pairing.press(mouse::Button::Right, AT, ms(100)));
        assert!(!pairing.press(LEFT, AT, ms(200)));
        assert!(
            pairing.press(LEFT, AT, ms(300)),
            "the next left press pairs"
        );
    }

    /// A quick triple: press 3 starts a new pair (single), press 4 pairs with it.
    #[test]
    fn a_third_quick_press_starts_a_new_pair() {
        let t0 = Instant::now();
        let mut pairing = Pairing::default();
        let got: Vec<bool> = (0..5)
            .map(|i| pairing.press(LEFT, AT, t0 + Duration::from_millis(100 * i)))
            .collect();
        assert_eq!(got, [false, true, false, true, false]);
    }

    /// A press timed before the last one (a clock going backwards) never pairs.
    #[test]
    fn an_earlier_time_does_not_pair() {
        let t0 = Instant::now() + Duration::from_secs(1);
        let mut pairing = Pairing::default();
        assert!(!pairing.press(LEFT, AT, t0));
        assert!(!pairing.press(LEFT, AT, t0 - Duration::from_millis(1)));
    }
}
