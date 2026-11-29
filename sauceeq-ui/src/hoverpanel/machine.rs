//! The analyzer and output panels' machine:
//! one panel machine per [`Which`] and which panel a click holds open. A pure machine,
//! as `param_display/state.rs`: [`Event`]s with their `Instant` in; [`HoverPanels::shown`] and
//! [`HoverPanels::phase`] out.
//!
//! **A click opens, a click closes:** a panel opens by a click on its value and closes by a second
//! click; resting on a value opens nothing and leaving closes nothing (a user-approved
//! choice; the measured panels open on hover). The fade lengths
//! are the measured ones (`constants.rs`); fading on a click with them is
//! ours.
//!
//! Per panel, FADE_IN / FADE_OUT its own frame counts:
//! 1. **Closed + a click on its value** → a fade-in from α 0 starting at the click: nothing drawn
//!    on the click's own frame, α n / (FADE_IN + 1) on the n-th frame after it, α 1 from frame
//!    FADE_IN + 1 on; then open and at rest.
//! 2. **Open or fading in + a click on its value** → a fade-out from the current α starting at
//!    the click, 1 / (FADE_OUT + 1) per frame, then closed and at rest. At α 0 (a second click at
//!    the opening click's instant) it is closed at once: nothing drawn, nothing animates.
//! 3. **Fading out + a click on its value** → a fade-in again from the current α at the click.
//! 4. **A click on the other value** → the other panel follows rules 1 – 3; this one, if open or
//!    fading in, fades out from that same instant (rule 2); fading out or closed, it is left alone.
//! 5. **Nothing else changes a panel** — no pointer movement, resting or leaving, no menu or
//!    typed-entry field, no Escape, no click elsewhere: the machine sees clicks and frames only.
//! 6. Both start closed (an editor reopened keeps nothing open).
//! 7. [`HoverPanels::animating`] is true exactly while a panel fades in or out.
//! 8. **Instants** never run backwards: an event stamped earlier than the last counts at the last.
//!
//! `sticky` (opened by a click and not yet closed by one) holds exactly while a panel fades in or
//! is open; rule 4's "left alone" rests on that. **Phase** ([`Phase`]): each stage read for the
//! layer — Closed hidden, FadingIn appearing (hidden at α 0, the click's own frame), Open shown,
//! FadingOut disappearing.

use std::time::Instant;

use super::constants as k;

/// Which panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// The analyzer panel, on the analyzer label.
    Analyzer,
    /// The output panel, on the output value.
    Output,
}

/// An input, with the instant it happened.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// A left click on a panel's value (from the bars, `bar::on_mouse`).
    Click { which: Which, at: Instant },
    /// A frame.
    Tick { at: Instant },
}

impl Event {
    fn at(self) -> Instant {
        match self {
            Self::Click { at, .. } | Self::Tick { at } => at,
        }
    }
}

/// Times are compared on a grid of 1/`SNAP` frame (≈ 1.7 µs): 60 fps frame times, which
/// nanoseconds cannot represent, land on the frame counts exactly.
const SNAP: f64 = 10_000.0;
/// α this close to 0 or 1 is 0 or 1 (float error of a reversed fade; far below one `SNAP` step).
const ALPHA_EPS: f64 = 1e-9;

/// Frames from `a` to `b` (0 if `b` is earlier), on the [`SNAP`] grid.
fn frames(a: Instant, b: Instant) -> f64 {
    (b.saturating_duration_since(a).as_secs_f64() * k::FRAMES_PER_SECOND * SNAP).round() / SNAP
}

/// A panel's two fade lengths, in frames.
#[derive(Debug, Clone, Copy)]
struct Times {
    fade_in: f64,
    fade_out: f64,
}

fn times(which: Which) -> Times {
    match which {
        Which::Analyzer => Times {
            fade_in: f64::from(k::ANALYZER_FADE_IN_FRAMES),
            fade_out: f64::from(k::ANALYZER_FADE_OUT_FRAMES),
        },
        Which::Output => Times {
            fade_in: f64::from(k::OUTPUT_FADE_IN_FRAMES),
            fade_out: f64::from(k::OUTPUT_FADE_OUT_FRAMES),
        },
    }
}

/// What a panel is doing, for the layer ([`HoverPanels::phase`]): whether it is drawn and live.
/// Read from the machine's own stage at each call, one phase per stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Nothing drawn ([`HoverPanels::shown`] is `None`): closed, or a click's fade-in on the
    /// click's own frame (α 0; the next frame shows it).
    Hidden,
    /// Fading in, 0 < α < 1: opened by a click, or a fade-out reversed by one.
    Appearing,
    /// α 1 and at rest: open.
    Shown,
    /// Fading out (α > 0) after a click closed it (its own value's second click, or a click on
    /// the other value). It ends with that fade-out: run out ([`Phase::Hidden`]) or reversed by
    /// a click ([`Phase::Appearing`]).
    Disappearing,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Stage {
    /// Nothing drawn.
    Closed,
    /// α was `alpha` at `from` and rises one step per frame.
    FadingIn { from: Instant, alpha: f64 },
    /// α 1.
    Open,
    /// α was `alpha` at `from` and falls one step per frame.
    FadingOut { from: Instant, alpha: f64 },
}

/// One panel's machine.
#[derive(Debug, Clone, Copy)]
struct Panel {
    which: Which,
    stage: Stage,
    /// α as of the last event.
    alpha: f64,
    /// Opened by a click and not yet closed by one (fading in or open).
    sticky: bool,
}

impl Panel {
    fn new(which: Which) -> Self {
        Self {
            which,
            stage: Stage::Closed,
            alpha: 0.0,
            sticky: false,
        }
    }

    /// Ends a fade that has run its course by `now` and updates α.
    fn advance(&mut self, now: Instant) {
        let t = times(self.which);
        let rise = |from: Instant, alpha: f64| alpha + frames(from, now) / (t.fade_in + 1.0);
        let fall = |from: Instant, alpha: f64| alpha - frames(from, now) / (t.fade_out + 1.0);
        self.stage = match self.stage {
            Stage::FadingIn { from, alpha } if rise(from, alpha) >= 1.0 - ALPHA_EPS => Stage::Open,
            Stage::FadingOut { from, alpha } if fall(from, alpha) <= ALPHA_EPS => Stage::Closed,
            stage => stage,
        };
        self.alpha = match self.stage {
            Stage::Closed => 0.0,
            Stage::Open => 1.0,
            Stage::FadingIn { from, alpha } => rise(from, alpha).clamp(0.0, 1.0),
            Stage::FadingOut { from, alpha } => fall(from, alpha).clamp(0.0, 1.0),
        };
    }

    /// The click that opens it: a fade-in from the current α starting at the click (rules 1, 3).
    /// The `Open` and `FadingIn` arms cannot be reached (a panel open or fading in is sticky, so
    /// its click hides it) and are kept as they were.
    fn stick(&mut self, at: Instant) {
        self.sticky = true;
        self.stage = match self.stage {
            Stage::Open => Stage::Open,
            Stage::FadingIn { from, alpha } => Stage::FadingIn { from, alpha },
            Stage::Closed | Stage::FadingOut { .. } => Stage::FadingIn {
                from: at,
                alpha: self.alpha,
            },
        };
    }

    /// The click that closes it: a fade-out from the current α at once, or closed at α 0
    /// (rule 2).
    fn hide(&mut self, at: Instant) {
        self.sticky = false;
        self.stage = if self.alpha > ALPHA_EPS {
            Stage::FadingOut {
                from: at,
                alpha: self.alpha,
            }
        } else {
            Stage::Closed
        };
    }
}

/// Both panels' machines. Starts with both closed (the editor reopened: nothing open).
#[derive(Debug, Clone)]
pub struct HoverPanels {
    panels: [Panel; 2],
    /// The latest event's instant (an earlier one is taken as this).
    last: Option<Instant>,
}

impl Default for HoverPanels {
    fn default() -> Self {
        Self {
            panels: [Panel::new(Which::Analyzer), Panel::new(Which::Output)],
            last: None,
        }
    }
}

fn index(which: Which) -> usize {
    match which {
        Which::Analyzer => 0,
        Which::Output => 1,
    }
}

impl HoverPanels {
    /// Applies one event: time runs to its instant, then the event.
    pub fn update(&mut self, event: Event) {
        let at = self.last.map_or(event.at(), |last| last.max(event.at()));
        self.last = Some(at);
        for p in &mut self.panels {
            p.advance(at);
        }
        if let Event::Click { which, .. } = event {
            let (i, j) = (index(which), 1 - index(which));
            if self.panels[i].sticky {
                self.panels[i].hide(at);
            } else {
                if self.panels[j].sticky {
                    self.panels[j].hide(at);
                }
                self.panels[i].stick(at);
            }
        }
        for p in &mut self.panels {
            p.advance(at);
        }
    }

    /// A frame at `now` (the same as [`Event::Tick`]).
    pub fn tick(&mut self, now: Instant) {
        self.update(Event::Tick { at: now });
    }

    /// The panel's α as of the last event; `None` = nothing drawn.
    #[must_use]
    pub fn shown(&self, which: Which) -> Option<f32> {
        let alpha = self.panels[index(which)].alpha;
        (alpha > 0.0).then_some(alpha as f32)
    }

    /// The panel's phase as of the last event.
    #[must_use]
    pub fn phase(&self, which: Which) -> Phase {
        let p = &self.panels[index(which)];
        match p.stage {
            Stage::Closed => Phase::Hidden,
            // a click's fade-in on the click's own frame: α 0, nothing drawn yet
            Stage::FadingIn { .. } if p.alpha <= 0.0 => Phase::Hidden,
            Stage::FadingIn { .. } => Phase::Appearing,
            Stage::Open => Phase::Shown,
            Stage::FadingOut { .. } => Phase::Disappearing,
        }
    }

    /// Whether the panel was opened by a click and not yet closed by one (true from the opening
    /// click until the closing click).
    #[must_use]
    pub fn sticky(&self, which: Which) -> bool {
        self.panels[index(which)].sticky
    }

    /// Whether a panel fades in or out (frames must tick). Closed and open are at rest.
    #[must_use]
    pub fn animating(&self) -> bool {
        self.panels
            .iter()
            .any(|p| matches!(p.stage, Stage::FadingIn { .. } | Stage::FadingOut { .. }))
    }
}
