//! Freeze's press machine (#12; H-PANELS 8; a change is drawn at once): pure, on the instants it is given (the
//! review's C12 — tests drive it with chosen instants, never a sleep).
//!
//! - **The press** turns Freeze on at once (from on: no change; [`FreezeHold::press`];
//!   H-PANELS 8: on while down).
//! - **The release from off** decides by the time held alone ([`FreezeHold::release`]): up to
//!   [`FREEZE_HOLD_MS`] Freeze stays on (a click latches: one undo state); longer, it goes back
//!   off (click-and-hold is momentary: no undo state). H-PANELS 8 measured ≤ 0.50 s toggles and
//!   ≥ 0.52 s momentary.
//! - **Where the release lands does not count** — on Freeze, elsewhere on the drawer, off it
//!   ([`RELEASE_COUNTS_ANYWHERE`]). INFERRED (the review's C14): no trace releases Freeze off
//!   its well; ⏻'s release off its button cancels, Freeze's does not.
//! - **From on** ([`FROM_ON_ANY_RELEASE_TURNS_OFF`]): every release turns Freeze off, whatever
//!   its length (one undo state). Measured: `LC-H-PANELS2`, the measurement's fact 1; the
//!   orchestrator's call 1 on it.
//! - **A cancel** (a window leave, a new press while the release was lost — C1, C2) restores the
//!   value before the press ([`FreezeHold::cancel`]; from on: stays on).
//!
//! The app (`app::analyzer_panel`) carries the outcome through the undo gate: the press opens a
//! held gesture (`Owner::Hold`), a kept release ends it (from on: Freeze set off inside it
//! first), a taken-back release or a cancel retracts it with no trace.

use std::time::{Duration, Instant};

/// The longest press, ms, whose release keeps Freeze's flip (a click); a longer one is
/// momentary. H-PANELS 8: 0.50 s toggles, 0.52 s is momentary.
pub const FREEZE_HOLD_MS: u64 = 500;
const _: () = assert!(500 <= FREEZE_HOLD_MS && FREEZE_HOLD_MS < 520);

/// INFERRED (C14): Freeze's release counts by time wherever it lands (module text).
pub const RELEASE_COUNTS_ANYWHERE: bool = true;

/// On while pressed; from on the press changes nothing and every release turns it off, whatever
/// its length (LC-H-PANELS2, the measurement's fact 1; call 1).
pub const FROM_ON_ANY_RELEASE_TURNS_OFF: bool = true;

/// A held Freeze press: when it began and Freeze's value before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Held {
    at: Instant,
    was: bool,
}

/// What a release does with Freeze.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Released {
    /// From off, up to [`FREEZE_HOLD_MS`]: kept on (a click), one undo state.
    Latched,
    /// From off, longer: back to off (a hold), no undo state.
    Momentary,
    /// From on, any length: turned off, one undo state ([`FROM_ON_ANY_RELEASE_TURNS_OFF`]).
    Off,
}

/// Freeze's press machine (module text). Default: no press held.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FreezeHold {
    held: Option<Held>,
}

impl FreezeHold {
    /// Whether a press is held (a test helper).
    #[cfg(test)]
    fn is_held(&self) -> bool {
        self.held.is_some()
    }

    /// Pressed at `at` with Freeze at `now`: returns the value while pressed: on. A press still
    /// held must be cancelled first ([`FreezeHold::cancel`]); this one replaces it.
    pub fn press(&mut self, at: Instant, now: bool) -> bool {
        self.held = Some(Held { at, was: now });
        true
    }

    /// Released at `at` (wherever: [`RELEASE_COUNTS_ANYWHERE`]): from on, off at any length;
    /// from off, latched up to [`FREEZE_HOLD_MS`] after the press, momentary after it; a release
    /// stamped before its press counts as at once. `None` with no press held (cancelled
    /// meanwhile).
    pub fn release(&mut self, at: Instant) -> Option<Released> {
        let held = self.held.take()?;
        let limit = Duration::from_millis(FREEZE_HOLD_MS);
        Some(if held.was {
            Released::Off
        } else if at.saturating_duration_since(held.at) <= limit {
            Released::Latched
        } else {
            Released::Momentary
        })
    }

    /// The held press cancelled: returns the value to take Freeze back to (`None` with no press
    /// held).
    pub fn cancel(&mut self) -> Option<bool> {
        self.held.take().map(|h| h.was)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    // H-PANELS 8: a release at 0.50 s latches, at 0.52 s is momentary.
    #[test]
    fn h_panels_8_500_ms_latches_520_ms_is_momentary() {
        let t0 = Instant::now();
        let mut m = FreezeHold::default();
        assert!(m.press(t0, false), "the press turns it on");
        assert!(m.is_held());
        assert_eq!(m.release(ms(t0, 500)), Some(Released::Latched));
        assert!(!m.is_held());
        assert!(m.press(t0, false));
        assert_eq!(m.release(ms(t0, 520)), Some(Released::Momentary));
        assert!(m.press(t0, false));
        assert_eq!(m.release(ms(t0, 501)), Some(Released::Momentary));
        assert!(m.press(t0, false));
        assert_eq!(m.release(ms(t0, 0)), Some(Released::Latched));
    }

    // LC-H-PANELS2 facts 1, call 1: from on, the press keeps Freeze on and every release turns it
    // off, whatever its length.
    #[test]
    fn from_on_the_press_keeps_it_on_and_any_release_turns_it_off() {
        const _: () = assert!(FROM_ON_ANY_RELEASE_TURNS_OFF);
        let t0 = Instant::now();
        let mut m = FreezeHold::default();
        for n in [0, 100, 500, 520, 900] {
            assert!(m.press(t0, true), "{n}: on while pressed");
            assert_eq!(m.release(ms(t0, n)), Some(Released::Off), "{n} ms");
        }
    }

    #[test]
    fn a_cancel_takes_the_flip_back_and_ends_the_press() {
        let t0 = Instant::now();
        let mut m = FreezeHold::default();
        assert_eq!(m.cancel(), None, "nothing held");
        m.press(t0, false);
        assert_eq!(m.cancel(), Some(false));
        assert_eq!(m.release(ms(t0, 10)), None, "its release does nothing");
        // From on: the cancel leaves it on.
        m.press(t0, true);
        assert_eq!(m.cancel(), Some(true));
        assert_eq!(m.release(ms(t0, 10)), None);
    }

    #[test]
    fn a_release_stamped_before_its_press_latches() {
        let t0 = Instant::now() + Duration::from_secs(5);
        let mut m = FreezeHold::default();
        m.press(t0, false);
        let early = t0 - Duration::from_secs(1);
        assert_eq!(m.release(early), Some(Released::Latched));
    }
}
