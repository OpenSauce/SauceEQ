//! When the help hint shows: the rest on a control, and what ends it.
//!
//! - The pointer resting on a control for [`REST_MS`] shows that control's hint. A move that
//!   stays on the same control keeps the wait; a move onto another control starts it again; a
//!   move onto no control ends it.
//! - A press hides the hint at once and nothing waits while the button is held; its release
//!   starts the wait again on the control under the pointer then.
//! - The pointer leaving the window hides the hint at once.
//! - One hint at a time: the machine names at most one control.
//!
//! **One clock, the frames'** (as the bar's highlights stamp theirs): a wait starts unstamped
//! and takes the instant of the next frame ([`Rest::frame`]), the frame the move asks for; it is
//! due [`REST_MS`] after that. Pure: the tests drive it with made-up instants.

use std::time::{Duration, Instant};

use super::words::Hint;

/// How long the pointer rests on a control before its hint shows, ms.
pub const REST_MS: u64 = 1500;
const _: () = assert!(REST_MS == 1500);

/// The wait on the control under the pointer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Wait {
    /// Nothing waits.
    #[default]
    None,
    /// A wait started; the next frame stamps it.
    Unstamped,
    /// A wait started at this frame.
    Since(Instant),
}

/// What the machine needs from the shell next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Nothing.
    Nothing,
    /// The next frame (to stamp a wait, or to draw a change).
    Frame,
    /// A frame at this instant: the wait is due.
    FrameAt(Instant),
}

/// The rest machine (module text).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rest {
    /// The control under the pointer, if it has a hint.
    on: Option<Hint>,
    /// The wait on [`Rest::on`].
    wait: Wait,
    /// A button is held: nothing waits or shows until its release.
    held: bool,
    /// The hint of [`Rest::on`] is shown.
    shown: bool,
}

impl Rest {
    /// The pointer moved onto `on` (the control under it, if it has a hint).
    pub fn moved(&mut self, on: Option<Hint>) {
        if self.held {
            self.on = on;
        } else if on != self.on {
            self.wait_on(on);
        }
    }

    /// A button was pressed: the hint goes at once, and nothing waits while it is held.
    pub fn pressed(&mut self) {
        self.held = true;
        self.shown = false;
        self.wait = Wait::None;
    }

    /// The held button was released with the pointer on `on`: the wait starts again.
    pub fn released(&mut self, on: Option<Hint>) {
        self.held = false;
        self.wait_on(on);
    }

    /// The pointer left the window: the hint goes, nothing waits.
    pub fn left(&mut self) {
        *self = Self {
            held: self.held,
            ..Self::default()
        };
    }

    /// A frame at `now`: it stamps a wait just started, and shows the hint once the wait has
    /// lasted [`REST_MS`].
    pub fn frame(&mut self, now: Instant) {
        match self.wait {
            Wait::Unstamped => self.wait = Wait::Since(now),
            Wait::Since(t) if now.saturating_duration_since(t) >= rest() => {
                self.shown = true;
                self.wait = Wait::None;
            }
            Wait::Since(_) | Wait::None => {}
        }
    }

    /// Whether a wait runs (frames must come until it ends).
    #[must_use]
    pub fn waiting(&self) -> bool {
        self.wait != Wait::None
    }

    /// The frame the wait needs next: the next one to stamp it, then the one it is due at.
    #[must_use]
    pub fn next(&self) -> Next {
        match self.wait {
            Wait::None => Next::Nothing,
            Wait::Unstamped => Next::Frame,
            Wait::Since(t) => Next::FrameAt(t + rest()),
        }
    }

    /// The hint shown, if any.
    #[must_use]
    pub fn shown(&self) -> Option<Hint> {
        self.on.filter(|_| self.shown)
    }

    /// The wait starts on `on` (none on no control), the hint shown so far gone.
    fn wait_on(&mut self, on: Option<Hint>) {
        self.on = on;
        self.shown = false;
        self.wait = if on.is_some() {
            Wait::Unstamped
        } else {
            Wait::None
        };
    }
}

/// [`REST_MS`] as a duration.
fn rest() -> Duration {
    Duration::from_millis(REST_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t0: Instant, ms: u64) -> Instant {
        t0 + Duration::from_millis(ms)
    }

    #[test]
    fn rest_shows_at_1500_ms_not_at_1400() {
        let t0 = Instant::now();
        let mut r = Rest::default();
        r.moved(Some(Hint::W110));
        assert_eq!(r.next(), Next::Frame, "the next frame stamps the wait");
        r.frame(t0);
        assert_eq!(r.next(), Next::FrameAt(at(t0, 1500)));
        r.frame(at(t0, 1400));
        assert_eq!(r.shown(), None);
        r.frame(at(t0, 1500));
        assert_eq!(r.shown(), Some(Hint::W110));
        assert_eq!(r.next(), Next::Nothing, "no frames once shown");
    }

    #[test]
    fn a_move_on_the_same_control_keeps_the_wait_another_restarts_it() {
        let t0 = Instant::now();
        let mut r = Rest::default();
        r.moved(Some(Hint::W110));
        r.frame(t0);
        r.moved(Some(Hint::W110));
        r.frame(at(t0, 1000));
        r.frame(at(t0, 1500));
        assert_eq!(
            r.shown(),
            Some(Hint::W110),
            "the wait runs from the first frame"
        );
        r.moved(Some(Hint::W111));
        assert_eq!(r.shown(), None, "gone at once on the next control");
        r.frame(at(t0, 1600));
        r.frame(at(t0, 3000));
        assert_eq!(r.shown(), None);
        r.frame(at(t0, 3100));
        assert_eq!(r.shown(), Some(Hint::W111));
        r.moved(None);
        assert_eq!((r.shown(), r.waiting()), (None, false), "off every control");
    }

    #[test]
    fn press_and_leave_end_it_at_once() {
        let t0 = Instant::now();
        let mut r = Rest::default();
        r.moved(Some(Hint::W117));
        r.frame(t0);
        r.frame(at(t0, 1500));
        r.pressed();
        assert_eq!(r.shown(), None);
        assert!(!r.waiting(), "nothing waits while held");
        r.moved(Some(Hint::W117));
        r.frame(at(t0, 5000));
        assert_eq!(r.shown(), None);
        r.released(Some(Hint::W117));
        r.frame(at(t0, 5000));
        r.frame(at(t0, 6400));
        assert_eq!(r.shown(), None);
        r.frame(at(t0, 6500));
        assert_eq!(
            r.shown(),
            Some(Hint::W117),
            "the release starts the wait again"
        );
        r.left();
        assert_eq!((r.shown(), r.waiting()), (None, false));
    }
}
