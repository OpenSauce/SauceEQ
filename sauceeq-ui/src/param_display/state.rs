//! When the box shows and how opaque it is. A pure machine: the hovered
//! band ([`Visibility::observe`], after every app update) and frame times ([`Visibility::tick`])
//! in, `Option<(BandId, α)>` out ([`Visibility::shown`]).
//!
//! - While a band is hovered its box shows at α 1, at once (the entry timing is out of scope);
//!   a selection alone shows nothing.
//! - When the hover ends the box stays on that band (following its values) at full strength for
//!   [`HOLD_MS`](super::constants::HOLD_MS), then fades linearly to 0 over
//!   [`FADE_OUT_MS`](super::constants::FADE_OUT_MS), both counted from the first frame after the
//!   leave. Hovering another band replaces it at once; hovering the same band again, during the
//!   hold or the fade, restores the hovered state; a deleted band's box goes at once.
//! - [`Visibility::animating`] holds through the hold and the fade, so the app keeps frames
//!   ticking.
//! - While a typed field is open on the box ([`Visibility::pin`]) the box shows its band at full
//!   strength whatever is hovered; when the field closes the box goes on as after a leave at
//!   that moment (the hold, then the fade), or at once to a band hovered then.

use std::time::{Duration, Instant};

use sauceeq_dsp::band::BandId;

use super::constants as k;

/// How long the box stays at full strength after the leave.
const HOLD: Duration = Duration::from_millis(k::HOLD_MS);
/// The fade's length, after the hold.
const FADE_OUT: Duration = Duration::from_millis(k::FADE_OUT_MS);

/// Where the shown box is in its life.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    /// Its band is hovered: α 1.
    Hovered,
    /// The hover ended; the hold starts at the next frame (α 1 until then).
    Left,
    /// Leaving since `start` (the first frame after the leave): held at α 1 for [`HOLD`], then
    /// fading; `alpha` as of the last frame.
    Leaving { start: Instant, alpha: f32 },
}

/// The box's opacity `t` after the first frame after the leave: 1 through the hold, then linear
/// down to 0 over the fade; `None` once it is gone.
fn alpha_after(t: Duration) -> Option<f32> {
    let fading = t.saturating_sub(HOLD);
    (fading < FADE_OUT).then(|| 1.0 - fading.as_secs_f32() / FADE_OUT.as_secs_f32())
}

/// The box's visibility.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Visibility {
    shown: Option<(BandId, Phase)>,
    /// The band whose box a typed field holds ([`Visibility::pin`]).
    pinned: Option<BandId>,
}

impl Visibility {
    /// The box held by a typed field open on it (`entry::Place::Box`), `None` once no field is:
    /// set before [`Visibility::observe`] after every update. While held, the held band is the
    /// one hovered for the box.
    pub fn pin(&mut self, band: Option<BandId>) {
        self.pinned = band;
    }

    /// The band a typed field holds the box on ([`Visibility::pin`]).
    #[must_use]
    pub fn pinned(&self) -> Option<BandId> {
        self.pinned
    }

    /// After an update: `hover` is the hovered band now, `used` tells whether a band exists.
    pub fn observe(&mut self, hover: Option<BandId>, used: impl Fn(BandId) -> bool) {
        let hover = self.pinned.filter(|&b| used(b)).or(hover);
        self.shown = match (hover, self.shown) {
            (Some(band), _) => Some((band, Phase::Hovered)),
            (None, Some((band, _))) if !used(band) => None,
            (None, Some((band, Phase::Hovered))) => Some((band, Phase::Left)),
            (None, shown) => shown,
        };
    }

    /// A frame at `now`: starts a pending hold, advances the hold and the fade, ends at α 0.
    pub fn tick(&mut self, now: Instant) {
        let Some((band, phase)) = self.shown else {
            return;
        };
        self.shown = match phase {
            Phase::Hovered => return,
            Phase::Left => Some((
                band,
                Phase::Leaving {
                    start: now,
                    alpha: 1.0,
                },
            )),
            Phase::Leaving { start, .. } => alpha_after(now.saturating_duration_since(start))
                .map(|alpha| (band, Phase::Leaving { start, alpha })),
        };
    }

    /// The box to draw and its opacity, given the band hovered now (a hover the app set without
    /// an update, e.g. a scene's override, shows at once too).
    #[must_use]
    pub fn shown(&self, hover: Option<BandId>) -> Option<(BandId, f32)> {
        if let Some(band) = self.pinned.or(hover) {
            return Some((band, 1.0));
        }
        self.shown.map(|(band, phase)| match phase {
            Phase::Hovered | Phase::Left => (band, 1.0),
            Phase::Leaving { alpha, .. } => (band, alpha),
        })
    }

    /// Whether a hold or a fade is pending or running (frames must tick).
    #[must_use]
    pub fn animating(&self) -> bool {
        matches!(self.shown, Some((_, Phase::Left | Phase::Leaving { .. })))
    }
}

/// The box's fade by event sequences. The numbers
/// are VERIFIED on clips: full strength
/// 1.05–1.08 s after the leave (1.065 s, the middle), then linear over ≈ 0.20 s, so α 0.5 at
/// 1.165 s and gone at 1.265 s.
#[cfg(test)]
mod tests {
    use super::*;

    fn b(i: u8) -> BandId {
        BandId::new(i).expect("band id")
    }

    const ALL: fn(BandId) -> bool = |_| true;

    fn ms(t0: Instant, ms: u64) -> Instant {
        t0 + Duration::from_millis(ms)
    }

    fn alpha(v: &Visibility) -> Option<(BandId, f32)> {
        v.shown(None)
    }

    #[test]
    fn enter_leave_fade_and_gone() {
        let t0 = Instant::now();
        let mut v = Visibility::default();
        assert_eq!((alpha(&v), v.animating()), (None, false), "nothing hovered");
        v.observe(Some(b(0)), ALL);
        assert_eq!((alpha(&v), v.animating()), (Some((b(0), 1.0)), false));
        v.observe(None, ALL);
        assert_eq!(alpha(&v), Some((b(0), 1.0)), "still full until a frame");
        assert!(v.animating(), "the leave starts the frames");
        v.tick(t0);
        assert_eq!(
            alpha(&v),
            Some((b(0), 1.0)),
            "the hold starts at the first frame"
        );
        for t in [300, 1000, 1065] {
            v.tick(ms(t0, t));
            assert_eq!(alpha(&v), Some((b(0), 1.0)), "{t} ms: held at full");
            assert!(v.animating(), "{t} ms: the hold keeps the frames");
        }
        v.tick(ms(t0, 1165));
        let (band, a) = alpha(&v).expect("fading");
        assert_eq!(band, b(0));
        assert!((a - 0.5).abs() < 1e-3, "1165 ms: α {a}");
        v.observe(None, ALL);
        assert!(
            (alpha(&v).expect("fading").1 - 0.5).abs() < 1e-3,
            "updates keep the fade"
        );
        v.tick(ms(t0, 1264));
        assert!(alpha(&v).is_some_and(|(_, a)| a > 0.0 && a < 0.01));
        v.tick(ms(t0, 1265));
        assert_eq!((alpha(&v), v.animating()), (None, false), "1265 ms: gone");
    }

    #[test]
    fn switch_band_and_re_enter() {
        let t0 = Instant::now();
        let mut v = Visibility::default();
        v.observe(Some(b(0)), ALL);
        v.observe(None, ALL);
        v.tick(t0);
        v.tick(ms(t0, 300));
        v.observe(Some(b(1)), ALL);
        assert_eq!(
            alpha(&v),
            Some((b(1), 1.0)),
            "another band replaces it at once"
        );
        assert!(!v.animating());
        // Back on the same band during the hold, then during the fade: hovered again, α 1.
        for (back, then) in [(900, 1.0), (1200, 0.325)] {
            v.observe(None, ALL);
            v.tick(ms(t0, 400));
            v.tick(ms(t0, 400 + back));
            let a = alpha(&v).expect("leaving").1;
            assert!((a - then).abs() < 1e-3, "{back} ms: α {a}");
            v.observe(Some(b(1)), ALL);
            assert_eq!(
                alpha(&v),
                Some((b(1), 1.0)),
                "{back} ms: the same band again"
            );
            assert!(!v.animating());
            v.tick(ms(t0, 5000));
            assert_eq!(
                alpha(&v),
                Some((b(1), 1.0)),
                "{back} ms: stays while hovered"
            );
        }
    }

    #[test]
    fn deleted_band_goes_at_once() {
        let t0 = Instant::now();
        let mut v = Visibility::default();
        v.observe(Some(b(2)), ALL);
        v.observe(None, ALL);
        v.tick(t0);
        v.observe(None, |band| band != b(2));
        assert_eq!((alpha(&v), v.animating()), (None, false));
        // Deleted while hovered (the model clears the hover with it).
        v.observe(Some(b(3)), ALL);
        v.observe(None, |band| band != b(3));
        assert_eq!(alpha(&v), None);
    }

    /// A selection alone shows nothing; a hover set without an update shows at α 1.
    #[test]
    fn only_the_hovered_band() {
        let v = Visibility::default();
        assert_eq!(v.shown(None), None);
        assert_eq!(v.shown(Some(b(4))), Some((b(4), 1.0)));
    }

    /// A typed field open on band 0's box holds it at full strength whatever is hovered (band 1
    /// or nothing, 2 s on); once it closes, the box holds 1065 ms and fades out by 1265 ms from
    /// the first frame after, as after a leave at that moment.
    #[test]
    fn a_pinned_box_stays_then_holds_and_fades() {
        let t0 = Instant::now();
        let mut v = Visibility::default();
        v.pin(Some(b(0)));
        v.observe(Some(b(1)), ALL);
        assert_eq!(v.shown(Some(b(1))), Some((b(0), 1.0)), "another hover");
        v.observe(None, ALL);
        for t in [0, 1265, 2000] {
            v.tick(ms(t0, t));
            assert_eq!(alpha(&v), Some((b(0), 1.0)), "{t} ms: held by the field");
        }
        assert!(!v.animating(), "no frames while held");
        v.pin(None);
        v.observe(None, ALL);
        assert!(v.animating(), "the close starts the hold");
        let t1 = ms(t0, 3000);
        v.tick(t1);
        v.tick(ms(t1, 1065));
        assert_eq!(alpha(&v), Some((b(0), 1.0)), "1065 ms: held");
        v.tick(ms(t1, 1165));
        assert!((alpha(&v).expect("fading").1 - 0.5).abs() < 1e-3, "1165 ms");
        v.tick(ms(t1, 1265));
        assert_eq!(alpha(&v), None, "1265 ms: gone");
        // Closed with another band hovered: that band's box at once.
        v.pin(Some(b(0)));
        v.observe(None, ALL);
        v.pin(None);
        v.observe(Some(b(2)), ALL);
        assert_eq!(alpha(&v), Some((b(2), 1.0)));
    }
}
