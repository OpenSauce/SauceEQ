//! The band controls' hold and fades: a pure machine on the fades'
//! clock (`graph::fades`' [`Timed`] and [`rise`]), observed after every update
//! ([`BlockFade::observe`]) and moved on by the frame ticks ([`BlockFade::tick`]); the app draws
//! the block it names ([`BlockFade::model`]) at its value ([`BlockFade::value`]).
//!
//! - **Leave after a deselecting click**: the trigger and t 0 are the dots' deselect
//!   sequence's (a left click's release on the background that empties the selection, or a left
//!   press on the summed curve that cleared it, from its release). The block holds unchanged
//!   until [`HOLD_MS`], then fades 1 → 0 over [`FADE_OUT_MS`]. It shows the last shown band's
//!   content read from the current state each frame ([`Kept`]); a band of it deleted: gone at
//!   once. Holding and fading out it is drawn only: it takes no press, wheel or pointer tint.
//! - **Arrive after a creating double-click**: the double-click's second press that made a band
//!   the only selection — the band its first click created (the click on an empty selection
//!   adds it unselected) or one the press created. Nothing drawn until [`ARRIVE_DELAY_MS`] after
//!   the first frame after that press, then 0 → 1 over [`FADE_IN_MS`]; live throughout.
//! - **Every other way** a selection comes or goes, and a new selection during a hold or a fade:
//!   at once. A right press off any band during the hold or the fade-out ends the block at once.
//!
//! Every fade is linear. The block's pads (its ground and edge, wells, tiles, chips, discs and
//! arcs) are drawn part by part at each part's own alpha × the value ([`drawn_at`], [`ink`]): there
//! is no group-opacity layer. The ink on a pad (numbers, glyphs, words, knob marks) is drawn solid
//! ([`solid`], [`solid_ink`]): inside it the pixel is what one layer fading over the plot ground
//! shows; over a line or curve crossing it the ink shows that ground until the fade ends.

use std::cell::Cell;
use std::time::{Duration, Instant};

use iced::Color;
use sauceeq_dsp::band::{BandId, MAX_BANDS};

use crate::chrome::draw::{alpha, mix};
use crate::graph::fades::{Input, Timed, rise};
use crate::model::EqState;

/// The block holds unchanged this long after the first frame after a deselecting release, ms.
/// Ours: the middle of the design's ≈ 0.50 – 0.53 s.
pub const HOLD_MS: u64 = 515;
/// Then it fades out linearly over this long, ms (the design: ≈ 0.20 s): gone at 715 ms.
pub const FADE_OUT_MS: u64 = 200;
/// After a creating double-click nothing is drawn until this long after the first frame after
/// its second press, ms (the design: ≈ 60 ms).
pub const ARRIVE_DELAY_MS: u64 = 60;
/// Then it fades in linearly over this long, ms (the design: ≈ 0.20 s): full at 260 ms.
pub const FADE_IN_MS: u64 = 200;

const _: () =
    assert!(HOLD_MS == 515 && FADE_OUT_MS == 200 && ARRIVE_DELAY_MS == 60 && FADE_IN_MS == 200);

const fn ms(v: u64) -> Duration {
    Duration::from_millis(v)
}

/// What a block shows: the shown band and the selected bands that exist, in selection order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kept {
    band: BandId,
    set: [Option<BandId>; MAX_BANDS],
}

impl Kept {
    /// What `eq`'s selection shows: its shown band and its used bands; `None` with no shown band.
    #[must_use]
    pub fn of(eq: &EqState) -> Option<Self> {
        let band = super::shown_band(eq)?;
        let mut set = [None; MAX_BANDS];
        let used = eq.selection.bands().iter().filter(|&&b| eq.is_used(b));
        for (slot, &b) in set.iter_mut().zip(used) {
            *slot = Some(b);
        }
        Some(Self { band, set })
    }

    /// The band the knobs show.
    #[must_use]
    pub fn band(&self) -> BandId {
        self.band
    }

    /// The selected bands, in selection order.
    pub fn bands(&self) -> impl Iterator<Item = BandId> + '_ {
        self.set.iter().map_while(|b| *b)
    }

    /// Whether the shown band and every band of the set still exist in `eq`.
    #[must_use]
    pub fn exists(&self, eq: &EqState) -> bool {
        eq.is_used(self.band) && self.bands().all(|b| eq.is_used(b))
    }

    /// Exactly one band.
    fn single(&self) -> Option<BandId> {
        (self.bands().count() == 1).then_some(self.band)
    }
}

/// The used bands of `eq`, bit `i` band index `i`.
fn used(eq: &EqState) -> u32 {
    let slots = eq.snapshot.bands.iter().enumerate();
    slots.fold(0, |m, (i, s)| if s.used { m | 1 << i } else { m })
}

/// Where the block is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Phase {
    /// It follows the selection at once.
    #[default]
    Rest,
    /// A creating double-click's block arriving.
    Arriving(Timed),
    /// The last shown block leaving: `None` while the press that cleared the selection is held
    /// (on the summed curve; it starts at its release), else its time.
    Leaving { kept: Kept, time: Option<Timed> },
}

/// The band controls' hold and fades.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BlockFade {
    phase: Phase,
    /// What the selection showed as last observed.
    shown: Option<Kept>,
    /// The bands that existed as last observed.
    used: u32,
    /// The bands the last left release created (a second press of a double-click selects one).
    click_created: u32,
}

impl BlockFade {
    /// After an update of `input` (`double`: a double-click's second press): `eq` as it is now.
    pub fn observe(&mut self, eq: &EqState, input: Input, double: bool) {
        let (now, used) = (Kept::of(eq), used(eq));
        let created = used & !std::mem::replace(&mut self.used, used);
        let was = std::mem::replace(&mut self.shown, now);
        let from_click = match input {
            Input::LeftPress => std::mem::take(&mut self.click_created),
            Input::LeftRelease { .. } => {
                self.click_created = created;
                0
            }
            _ => 0,
        };
        let creating = input == Input::LeftPress
            && double
            && was != now
            && now
                .and_then(|k| k.single())
                .is_some_and(|b| (created | from_click) & (1 << b.index()) != 0);
        self.phase = match (now, was) {
            (Some(_), _) if creating => Phase::Arriving(Timed::Pending),
            (Some(n), Some(w)) if n == w => self.phase,
            (Some(_), _) => Phase::Rest,
            (None, Some(kept)) => match input {
                Input::LeftRelease { deselect: true } => Phase::Leaving {
                    kept,
                    time: Some(Timed::Pending),
                },
                Input::LeftPress => Phase::Leaving { kept, time: None },
                _ => Phase::Rest,
            },
            (None, None) => match self.phase {
                // A right press off any band takes the leaving block at once, hold or fade.
                Phase::Leaving { .. } if input == Input::RightPress => Phase::Rest,
                // The held press ended (released, or its release lost: a leave or a new press).
                Phase::Leaving { kept, time: None }
                    if matches!(
                        input,
                        Input::LeftRelease { .. } | Input::Leave | Input::LeftPress
                    ) =>
                {
                    Phase::Leaving {
                        kept,
                        time: Some(Timed::Pending),
                    }
                }
                phase => phase,
            },
        };
        if let Phase::Leaving { kept, .. } = self.phase
            && !kept.exists(eq)
        {
            // A band of the leaving block deleted: gone at once.
            self.phase = Phase::Rest;
        }
    }

    /// A frame at `now`: starts what is pending, ends a fade at its end.
    pub fn tick(&mut self, now: Instant) {
        match &mut self.phase {
            Phase::Arriving(time) => time.tick(now),
            Phase::Leaving {
                time: Some(time), ..
            } => time.tick(now),
            Phase::Rest | Phase::Leaving { time: None, .. } => {}
        }
        let ended = match self.phase {
            Phase::Arriving(time) => arrival(time) >= 1.0,
            Phase::Leaving {
                time: Some(time), ..
            } => leave(Some(time)) <= 0.0,
            _ => false,
        };
        if ended {
            self.phase = Phase::Rest;
        }
    }

    /// Ends a fade or a hold at its end (the scenes' settle: a capture taken later).
    pub fn settle(&mut self) {
        self.phase = Phase::Rest;
    }

    /// Whether a fade, a hold or the wait before a fade runs (frames must tick).
    #[must_use]
    pub fn animating(&self) -> bool {
        matches!(
            self.phase,
            Phase::Arriving(_) | Phase::Leaving { time: Some(_), .. }
        )
    }

    /// The block `eq` shows now: its selection's (also one the machine has not observed), else
    /// the leaving block's content read from `eq`; `None`: no block.
    #[must_use]
    pub fn model(&self, eq: &EqState) -> Option<super::Model> {
        super::Model::of(eq).or_else(|| match self.phase {
            Phase::Leaving { kept, .. } => super::Model::kept(eq, &kept),
            _ => None,
        })
    }

    /// The fade value the block is drawn at, 0 … 1: 1 for a selection's block but while it
    /// arrives; a leaving block's, held then fading; 0 with no block.
    #[must_use]
    pub fn value(&self, eq: &EqState) -> f32 {
        match (Kept::of(eq).is_some(), self.phase) {
            (true, Phase::Arriving(time)) => arrival(time),
            (true, _) => 1.0,
            (false, Phase::Leaving { kept, time }) if kept.exists(eq) => leave(time),
            (false, _) => 0.0,
        }
    }

    /// Whether the block takes input: a selection's block does (arriving too); a leaving block
    /// is drawn only.
    #[must_use]
    pub fn live(&self, eq: &EqState) -> bool {
        Kept::of(eq).is_some()
    }
}

/// An arriving block's value at `time`.
fn arrival(time: Timed) -> f32 {
    rise(time.t(), ms(ARRIVE_DELAY_MS), ms(FADE_IN_MS))
}

/// A leaving block's value at `time` (`None`: its press still held, full).
fn leave(time: Option<Timed>) -> f32 {
    1.0 - time.map_or(0.0, |t| rise(t.t(), ms(HOLD_MS), ms(FADE_OUT_MS)))
}

thread_local! {
    /// The fade value the block's parts are drawn at on this thread ([`drawn_at`]).
    static DRAWN_AT: Cell<f32> = const { Cell::new(1.0) };
}

/// The block's parts drawn at a fade value on this thread while it lives ([`DrawnAt::set`]);
/// dropped (also while unwinding), it puts back the value before.
#[must_use]
pub struct DrawnAt(f32);

impl DrawnAt {
    /// Parts drawn at the fade value `k` from now until the guard drops.
    pub fn set(k: f32) -> Self {
        Self(DRAWN_AT.with(|d| d.replace(k)))
    }
}

impl Drop for DrawnAt {
    fn drop(&mut self) {
        DRAWN_AT.with(|d| d.set(self.0));
    }
}

/// Runs `f` (a draw of the block) with its parts drawn at the fade value `k` on this thread
/// ([`DrawnAt`]).
pub fn drawn_at<R>(k: f32, f: impl FnOnce() -> R) -> R {
    let _restore = DrawnAt::set(k);
    f()
}

/// The fade value in effect ([`drawn_at`]; 1 outside one).
#[must_use]
pub fn drawn() -> f32 {
    DRAWN_AT.with(Cell::get)
}

/// `c` as the block draws it at the fade value in effect: its own alpha × the value; unchanged
/// at 1 (the block exactly as unfaded).
#[must_use]
pub fn ink(c: Color) -> Color {
    faded(c, drawn())
}

/// The solid colour ink `ink` is drawn in, at α 1, so that inside it the pixel is what one layer
/// fading at `t` over the flat `ground` shows: `t` × `ink` over `under` over `ground` + (1 − `t`) ×
/// `ground` (source-over in sRGB values, as the renderers blend). `under`: the at-rest colours
/// under it inside the element, bottom first; they count only for an ink below α 1. `t` ≥ 1:
/// `ink` unchanged; `t` ≤ 0: transparent (nothing drawn, as the pads at α 0).
#[must_use]
pub fn solid(ink: Color, under: &[Color], ground: Color, t: f32) -> Color {
    if t >= 1.0 {
        return ink;
    }
    if t <= 0.0 {
        return alpha(ink, 0.0);
    }
    let over = |b: Color, c: Color| mix(b, alpha(c, 1.0), c.a);
    let base = alpha(ground, 1.0);
    let flat = under.iter().chain([&ink]).fold(base, |b, &c| over(b, c));
    mix(base, flat, t)
}

/// [`solid`] at the fade value in effect ([`drawn`]) over the plot ground: the band controls'
/// form of [`ink`] for ink on a pad.
#[must_use]
pub fn solid_ink(ink: Color, under: &[Color]) -> Color {
    solid_at(ink, under, drawn())
}

/// [`solid`] at `t` over the plot ground (`display_bg_mid`, flat in both modes: the ground the
/// block and the drawers fade over): the knobs' and the drawers' form.
#[must_use]
pub fn solid_at(ink: Color, under: &[Color], t: f32) -> Color {
    solid(ink, under, crate::theme::palette().display_bg_mid, t)
}

/// `c` at its own alpha × `k`; unchanged at `k` ≥ 1.
#[must_use]
pub fn faded(c: Color, k: f32) -> Color {
    if k >= 1.0 {
        c
    } else {
        Color {
            a: c.a * k.max(0.0),
            ..c
        }
    }
}

#[cfg(test)]
#[path = "fade_tests.rs"]
mod tests;
