//! The clock the dots' and the fills' fades run on (the design's timing). A pure machine,
//! as [`crate::param_display::state::Visibility`]: what the app shows after every update
//! ([`Clock::observe`]) and frame times ([`Clock::tick`]) in, the drawn values out — the dots'
//! [`Fades`] ([`Clock::fades`]) and the fills' [`Fills`] ([`Clock::fills`]). It reads no clock
//! of its own: every time counts from the **first frame after** its trigger.
//!
//! - **The deselect sequence** (after a deselecting click): a selection made empty by a left click's release on
//!   the background, or by a left press on the summed curve once that press is released
//!   ([`Input`]). The mark and the selected fill of every band that was selected stay full for
//!   [`DESELECT_HOLD_MS`], then fade to 0 over [`DESELECT_FADE_MS`] (the dot keeps its selected
//!   body until then and takes its rest form in that frame); the summed-curve fill is 0 until
//!   [`SUM_DELAY_MS`], then rises to 1 over [`SUM_FADE_MS`]. Every other way a selection goes is
//!   at once; a new selection during the sequence ends it at once.
//! - **The hover fill**: when [`super::draw::hover_fill_band`] starts naming a band its
//!   fill is 0 for [`HOVER_DELAY_MS`], then rises over [`HOVER_FADE_IN_MS`]; when it stops, the
//!   fill is held at its strength for [`HOVER_HOLD_MS`], then falls to 0 over
//!   [`HOVER_FADE_OUT_MS`]. Back on the same band: full at once; another band: the old one goes
//!   at once. A deleted band's fill, and any with the range list open, goes at once. While a
//!   hover fill shows (above 0) the summed fill is not drawn; when it has cleared the summed fill
//!   is drawn at once at the strength it has then.
//! - **The idle form** (pointer away): after the pointer left the display with no button held
//!   ([`Input::Leave`]) the selected dots wait [`IDLE_DELAY_MS`], then go idle over
//!   [`IDLE_FADE_MS`]; any pointer event in the window takes them back at once.
//!
//! Every fade is linear (the design's rule until measured otherwise). [`Clock::animating`] holds from a trigger until its last
//! fade ends, through the waits before a fade; at rest, in the idle form and with the summed fill
//! full it is false.

use std::time::{Duration, Instant};

use super::draw::hover_fill_of;
use super::draw::nodes::Fades;
use super::interaction::{BackgroundClick, Button, InputEvent, Mode};
use crate::model::EqState;

/// The mark and the selected fill stay full this long after the first frame after a deselecting
/// release, ms. Ours: the middle of the measured ≈ 65 – 83 ms ("mark and band fill start
/// fading after a deselecting release").
pub const DESELECT_HOLD_MS: u64 = 74;
/// Then they fade out linearly over this long, ms (measured ≈ 0.23 s): gone at 304 ms.
pub const DESELECT_FADE_MS: u64 = 230;
/// The summed-curve fill stays at 0 this long after the deselecting release, ms (measured
/// ≈ 0.3 s: "the summed-curve fill starts fading in").
pub const SUM_DELAY_MS: u64 = 300;
/// Then it rises linearly to full over this long, ms. Ours: the measurement says only that it is still
/// rising 2.3 s after the release ("> 2 s, end open"), so full at 2.5 s.
pub const SUM_FADE_MS: u64 = 2200;
/// A band's hover fill stays at 0 this long after the first frame after the pointer reached it,
/// ms (measured: "first frame ≈ 50 ms after the pointer reaches the dot").
pub const HOVER_DELAY_MS: u64 = 50;
/// Then it rises linearly to full over this long, ms (measured ≈ 0.40 s).
pub const HOVER_FADE_IN_MS: u64 = 400;
/// After the pointer leaves the band its hover fill is held at its strength this long, ms: the
/// rest of the measured ≈ 2.5 s after [`HOVER_FADE_OUT_MS`] (2500 − 390; "the hold is the rest,
/// about 2.1 s").
pub const HOVER_HOLD_MS: u64 = 2110;
/// Then it falls linearly to 0 over this long, ms, gone 2.5 s after the leave. Ours: the middle
/// of the measured ≈ 0.38 – 0.40 s.
pub const HOVER_FADE_OUT_MS: u64 = 390;
/// The selected dots wait this long after the pointer left the display before going idle, ms
/// (measured ≈ 2.05 s).
pub const IDLE_DELAY_MS: u64 = 2050;
/// Then they fade from the selected to the idle form over this long, ms. Ours: the design says
/// "more than 1.4 s" (its length open).
pub const IDLE_FADE_MS: u64 = 1500;

const _: () = assert!(
    DESELECT_HOLD_MS == 74
        && DESELECT_FADE_MS == 230
        && SUM_DELAY_MS == 300
        && SUM_FADE_MS == 2200
        && HOVER_DELAY_MS == 50
        && HOVER_FADE_IN_MS == 400
        && HOVER_HOLD_MS + HOVER_FADE_OUT_MS == 2500
        && HOVER_FADE_OUT_MS == 390
        && IDLE_DELAY_MS == 2050
        && IDLE_FADE_MS == 1500
);

const fn ms(v: u64) -> Duration {
    Duration::from_millis(v)
}

/// 0 until `delay`, then linear up to 1 over `fade`, 1 after (`t` from the first frame).
fn rise(t: Duration, delay: Duration, fade: Duration) -> f32 {
    let into = t.saturating_sub(delay);
    (into.as_secs_f32() / fade.as_secs_f32()).min(1.0)
}

/// What the update the app observes was, as far as the fades go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Input {
    /// No pointer event (a key, a host change, a frame, a menu row …).
    #[default]
    Other,
    /// A pointer event in the window that is none of the below: a move, a wheel notch, a right
    /// or middle press or release, the pointer on a hover box.
    Pointer,
    /// A left press on the display.
    LeftPress,
    /// A left release on the display; `deselect` when it ended a background press that deselects
    /// ([`BackgroundClick::Deselect`]): the click the deselect sequence starts from.
    LeftRelease {
        /// The release is the deselecting background click's.
        deselect: bool,
    },
    /// The pointer left the display with no button held, or the held left button was released
    /// with no position ([`InputEvent::Leave`]).
    Leave,
    /// The pointer left the window with the left button held ([`InputEvent::LeaveHeld`]).
    LeaveHeld,
}

impl Input {
    /// The display's `event`, with the interaction machine's `mode` before it.
    #[must_use]
    pub fn of(event: InputEvent, mode: &Mode) -> Self {
        match event {
            InputEvent::Press {
                button: Button::Left,
                ..
            } => Input::LeftPress,
            InputEvent::Release {
                button: Button::Left,
                ..
            } => Input::LeftRelease {
                deselect: matches!(
                    mode,
                    Mode::BackgroundPress {
                        click: BackgroundClick::Deselect,
                        ..
                    }
                ),
            },
            InputEvent::Leave => Input::Leave,
            InputEvent::LeaveHeld => Input::LeaveHeld,
            InputEvent::Move { .. }
            | InputEvent::Press { .. }
            | InputEvent::Release { .. }
            | InputEvent::Scroll { .. } => Input::Pointer,
        }
    }

    /// Whether the pointer is in the window by this input (every pointer event but a leave).
    fn inside(self) -> bool {
        !matches!(self, Input::Other | Input::Leave)
    }
}

/// What the app shows after an update ([`Clock::observe`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Observed {
    /// The selected bands, bit `i` band index `i`.
    pub selected: u32,
    /// The bands that exist, bit `i` band index `i`.
    pub used: u32,
    /// The band whose hover fill would show at once ([`super::draw::hover_fill_band`]).
    pub hover: Option<usize>,
    /// Whether the range list is open (no hover fill while it is).
    pub range_open: bool,
    /// What the update was.
    pub input: Input,
}

impl Observed {
    /// What `eq` shows, with the range list open or not (`range_open`), after an update that was
    /// `input`.
    #[must_use]
    pub fn of(eq: &EqState, range_open: bool, input: Input) -> Self {
        let selected = selected(eq);
        let slots = eq.snapshot.bands.iter().enumerate();
        let used = slots.fold(0u32, |m, (i, s)| if s.used { m | 1 << i } else { m });
        Self {
            selected,
            used,
            hover: hover_fill_of(selected, eq.hover),
            range_open,
            input,
        }
    }
}

/// The selected bands of `eq`, bit `i` band index `i`.
fn selected(eq: &EqState) -> u32 {
    (eq.selection.bands().iter()).fold(0u32, |m, b| m | 1 << b.index())
}

/// The band whose hover fill `eq` shows at once ([`hover_fill_of`]): what [`Clock::fills`]
/// shows at full strength when the clock has not observed it (a hover set without an update).
#[must_use]
pub fn hover_now(eq: &EqState) -> Option<usize> {
    hover_fill_of(selected(eq), eq.hover)
}

/// Where a timed fade is: waiting for its first frame, or running since `start` (that frame),
/// `t` after it as of the last frame.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Timed {
    /// The trigger came; the time starts at the next frame.
    Pending,
    /// Running since `start`, at `t` as of the last frame.
    Running { start: Instant, t: Duration },
}

impl Timed {
    /// The time since the first frame, as of the last one (0 until it).
    fn t(self) -> Duration {
        match self {
            Timed::Pending => Duration::ZERO,
            Timed::Running { t, .. } => t,
        }
    }

    /// A frame at `now`.
    fn tick(&mut self, now: Instant) {
        *self = match *self {
            Timed::Pending => Timed::Running {
                start: now,
                t: Duration::ZERO,
            },
            Timed::Running { start, .. } => Timed::Running {
                start,
                t: now.saturating_duration_since(start),
            },
        };
    }
}

/// A deselect sequence: the bands whose mark and fill leave.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Deselect {
    /// The bands that were selected (bit `i` band index `i`).
    leaving: u32,
    /// `None` while the left press that cleared the selection (on the summed curve) is held: the
    /// sequence starts at its release; else the sequence's time.
    time: Option<Timed>,
}

impl Deselect {
    fn t(&self) -> Duration {
        self.time.map_or(Duration::ZERO, Timed::t)
    }

    /// The leaving mark's and selected fill's strength.
    fn mark(&self) -> f32 {
        1.0 - rise(self.t(), ms(DESELECT_HOLD_MS), ms(DESELECT_FADE_MS))
    }

    /// The summed fill's strength.
    fn sum(&self) -> f32 {
        rise(self.t(), ms(SUM_DELAY_MS), ms(SUM_FADE_MS))
    }

    /// Whether the summed fill has reached full: the sequence is over.
    fn done(&self) -> bool {
        self.t() >= ms(SUM_DELAY_MS + SUM_FADE_MS)
    }
}

/// Where the shown hover fill is in its life.
#[derive(Debug, Clone, Copy, PartialEq)]
enum HoverPhase {
    /// Its band is pointed at, arriving.
    Arriving(Timed),
    /// Its band is pointed at, at full strength.
    Full,
    /// The pointer left it at strength `from`; held, then fading.
    Leaving { from: f32, time: Timed },
}

impl HoverPhase {
    /// Its strength as of the last frame.
    fn alpha(self) -> f32 {
        match self {
            HoverPhase::Arriving(time) => rise(time.t(), ms(HOVER_DELAY_MS), ms(HOVER_FADE_IN_MS)),
            HoverPhase::Full => 1.0,
            HoverPhase::Leaving { from, time } => {
                from * (1.0 - rise(time.t(), ms(HOVER_HOLD_MS), ms(HOVER_FADE_OUT_MS)))
            }
        }
    }
}

/// The pointer-away state of the selected dots.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Idle {
    /// The pointer is in the window (or has not left it): the selected form.
    #[default]
    In,
    /// Away since the trigger: waiting, then fading to the idle form.
    Away(Timed),
}

impl Idle {
    fn value(self) -> f32 {
        match self {
            Idle::In => 0.0,
            Idle::Away(time) => rise(time.t(), ms(IDLE_DELAY_MS), ms(IDLE_FADE_MS)),
        }
    }
}

/// The fills' fade values a [`super::Display`] carries beside its [`Fades`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fills {
    /// The hover fill drawn.
    pub hover: HoverFill,
    /// The summed-curve fill's strength, 0 … 1 (drawn only while nothing is selected and no
    /// hover fill shows).
    pub sum: f32,
}

impl Default for Fills {
    /// No fade: the hovered band's fill at once at full strength, the summed fill full —
    /// [`super::display_of`]'s, for the scenes built from a state.
    fn default() -> Self {
        Self {
            hover: HoverFill::AtOnce,
            sum: 1.0,
        }
    }
}

/// Which hover fill is drawn, at what strength.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HoverFill {
    /// The band [`super::draw::hover_fill_band`] names now, at full strength (no timer).
    AtOnce,
    /// The clock's: the band index and its strength above 0, or none.
    Shown(Option<(usize, f32)>),
}

/// The fades' clock.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Clock {
    /// The selection as last observed.
    selected: u32,
    /// The deselect sequence running, if any.
    deselect: Option<Deselect>,
    /// The hover fill shown (band index) and its phase.
    hover: Option<(usize, HoverPhase)>,
    /// The pointer-away state.
    idle: Idle,
}

impl Clock {
    /// After an update: what it shows now (`o`).
    pub fn observe(&mut self, o: Observed) {
        self.observe_selection(o);
        self.observe_hover(o);
        self.idle = match (o.input, self.idle) {
            (Input::Leave, Idle::In) => Idle::Away(Timed::Pending),
            (input, _) if input.inside() => Idle::In,
            (_, idle) => idle,
        };
    }

    fn observe_selection(&mut self, o: Observed) {
        let was = std::mem::replace(&mut self.selected, o.selected);
        if o.selected != 0 {
            // A selection shows at once, and ends a sequence at once.
            self.deselect = None;
        } else if was != 0 {
            self.deselect = match o.input {
                Input::LeftRelease { deselect: true } => Some(Deselect {
                    leaving: was,
                    time: Some(Timed::Pending),
                }),
                // The click on the summed curve clears on its press; its sequence starts at the
                // release.
                Input::LeftPress => Some(Deselect {
                    leaving: was,
                    time: None,
                }),
                _ => None,
            };
        } else if let Some(d) = self.deselect.as_mut()
            && d.time.is_none()
            && matches!(
                o.input,
                Input::LeftRelease { .. } | Input::Leave | Input::LeftPress
            )
        {
            // The held press ended (released, or its release lost: a leave or the next press).
            d.time = Some(Timed::Pending);
        }
        if let Some(d) = self.deselect.as_mut() {
            // A deleted band's mark and fill go at once.
            d.leaving &= o.used;
        }
    }

    fn observe_hover(&mut self, o: Observed) {
        let used = |b: usize| o.used & (1 << b) != 0;
        let now = o.hover.filter(|&b| used(b));
        self.hover = match (now, self.hover) {
            // Never shown with the range list open; it goes at once.
            _ if o.range_open => None,
            (Some(b), Some((was, phase))) if b == was => match phase {
                HoverPhase::Leaving { .. } => Some((b, HoverPhase::Full)),
                phase => Some((b, phase)),
            },
            (Some(b), _) => Some((b, HoverPhase::Arriving(Timed::Pending))),
            (None, Some((b, _))) if !used(b) => None,
            (None, Some((b, phase @ (HoverPhase::Arriving(_) | HoverPhase::Full)))) => {
                let from = phase.alpha();
                (from > 0.0).then_some((
                    b,
                    HoverPhase::Leaving {
                        from,
                        time: Timed::Pending,
                    },
                ))
            }
            (None, shown) => shown,
        };
    }

    /// A frame at `now`: starts what is pending and advances every fade, ending each at its end.
    pub fn tick(&mut self, now: Instant) {
        if let Some(d) = self.deselect.as_mut() {
            if let Some(time) = d.time.as_mut() {
                time.tick(now);
            }
            if d.done() {
                self.deselect = None;
            }
        }
        if let Some((b, phase)) = self.hover.as_mut() {
            match phase {
                HoverPhase::Arriving(time) | HoverPhase::Leaving { time, .. } => time.tick(now),
                HoverPhase::Full => {}
            }
            let alpha = phase.alpha();
            self.hover = match *phase {
                HoverPhase::Arriving(_) if alpha >= 1.0 => Some((*b, HoverPhase::Full)),
                HoverPhase::Leaving { .. } if alpha <= 0.0 => None,
                phase => Some((*b, phase)),
            };
        }
        let idle = self.idle.value();
        if let Idle::Away(time) = &mut self.idle
            && idle < 1.0
        {
            time.tick(now);
        }
    }

    /// Ends every fill fade and the deselect sequence at their ends, and the pointer-away wait
    /// with the selected form (the scenes' settle: a capture taken later, the pointer back).
    pub fn settle(&mut self) {
        self.deselect = None;
        self.hover = self.hover.and_then(|(b, phase)| match phase {
            HoverPhase::Leaving { .. } => None,
            _ => Some((b, HoverPhase::Full)),
        });
        self.idle = Idle::In;
    }

    /// The dots' fade values.
    #[must_use]
    pub fn fades(&self) -> Fades {
        let leaving = self.deselect.map(|d| (d.leaving, d.mark()));
        let (leaving, mark) = match leaving {
            Some((bits, mark)) if bits != 0 && mark > 0.0 => (bits, mark),
            _ => (0, 0.0),
        };
        Fades {
            leaving,
            mark,
            idle: self.idle.value(),
        }
    }

    /// The fills' fade values, given the band whose hover fill would show now (`hover_now`,
    /// [`hover_now`]). A hover the clock has not observed — one the app's state took without an
    /// update, e.g. a scene's override — is drawn at once: another band's fill at full strength,
    /// no band's none.
    #[must_use]
    pub fn fills(&self, hover_now: Option<usize>) -> Fills {
        let hover = match (hover_now, self.hover) {
            (Some(b), Some((was, phase))) if b == was => Some((b, phase.alpha())),
            (Some(b), _) => Some((b, 1.0)),
            (None, Some((b, phase @ HoverPhase::Leaving { .. }))) => Some((b, phase.alpha())),
            (None, _) => None,
        };
        let hover = hover.filter(|&(_, a)| a > 0.0);
        Fills {
            hover: HoverFill::Shown(hover),
            sum: self.deselect.map_or(1.0, |d| d.sum()),
        }
    }

    /// Whether a fade or a wait before one is pending or running (frames must tick).
    #[must_use]
    pub fn animating(&self) -> bool {
        let deselect = self.deselect.is_some_and(|d| d.time.is_some());
        let hover = matches!(
            self.hover,
            Some((_, HoverPhase::Arriving(_) | HoverPhase::Leaving { .. }))
        );
        let idle =
            matches!(self.idle, Idle::Away(_)) && self.idle.value() < 1.0 && self.selected != 0;
        deselect || hover || idle
    }
}

#[cfg(test)]
#[path = "fades_tests.rs"]
mod tests;
