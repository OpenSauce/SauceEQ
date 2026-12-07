//! The bottom strip's output controls: what they
//! show ([`Output`], the two texts) and the press-and-drag of either text ([`GainDrag`], the output
//! gain or Depth: [`Dragged`]) and its Ctrl+press reset ([`Step::Reset`]), pure and tested.
//! Rates not measured yet are named constants tagged INFERRED.

use crate::backend::params::{GAIN_SCALE_MAX, GAIN_SCALE_MIN, OUTPUT_GAIN_MAX_DB};
use crate::backend::{OutputParam, OutputState};
use crate::knob::constants::FINE_RATIO_PLACEHOLDER;
use crate::widgets::constants::DRAG_THRESHOLD_PX_PLACEHOLDER;

/// Output gain change per pixel of vertical drag on the output-gain text, dB (up = louder).
// INFERRED: unmeasured
pub const OUTPUT_DRAG_DB_PER_PX: f64 = 0.1;
/// The drag's rate multiplier while Shift is held: the knob's fine ratio, read from its table.
// INFERRED: unmeasured
pub const OUTPUT_DRAG_FINE_RATIO: f64 = FINE_RATIO_PLACEHOLDER;
/// Vertical travel from the press before the press becomes a drag, px: the value field's
/// threshold (`widgets::drag_value`), read from its table. Below it nothing happens.
// INFERRED: unmeasured
pub const OUTPUT_DRAG_THRESHOLD_PX: f64 = DRAG_THRESHOLD_PX_PLACEHOLDER;
/// At or below this the output gain is −∞ (the host parameter's −100 dB floor, which
/// the plug-in maps to −∞; the row is UNVERIFIED).
pub const OUTPUT_GAIN_FLOOR_DB: f64 = -100.0;
/// What Ctrl+click on the output-gain text resets the output gain to, dB.
// User hands-on 2026-11-13: "Gain output also resets to 0".
pub const OUTPUT_GAIN_RESET_DB: f64 = 0.0;

/// Depth change per pixel of vertical drag on "100%" (up = more): 1 %.
// Our own rule: the bar's "100%" text drags Depth.
pub const OUTPUT_DRAG_SCALE_PER_PX: f64 = 0.01;
/// What Ctrl+press on "100%" resets Depth to (100 %).
// Our own rule: Ctrl+click resets Depth to 100 %, as Ctrl+click resets a knob.
pub const GAIN_SCALE_RESET: f64 = 1.0;

const _: () = assert!(OUTPUT_GAIN_RESET_DB == 0.0);
const _: () = assert!(OUTPUT_DRAG_SCALE_PER_PX == 0.01 && GAIN_SCALE_RESET == 1.0);

/// What the bars show of the output section: Bypass, the two output texts and the three modes
/// the output button's slots show.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Output {
    /// Global bypass on: the Bypass icon at [`Tone::Active`](super::layout::Tone).
    pub bypass: bool,
    /// Output gain, dB (`f64::NEG_INFINITY` = −∞).
    pub gain_db: f64,
    /// Depth factor (1.0 = 100 %).
    pub gain_scale: f64,
    /// Phase invert on: the first slot's tag.
    pub phase_invert: bool,
    /// Auto Gain on: the second slot's tag.
    pub auto_gain: bool,
    /// The output meter shown: the third slot's tag.
    pub metering: bool,
}

impl Output {
    /// What `output` shows.
    #[must_use]
    pub const fn of(output: &OutputState) -> Self {
        Self {
            bypass: output.bypass,
            gain_db: output.gain_db,
            gain_scale: output.gain_scale,
            phase_invert: output.phase_invert,
            auto_gain: output.auto_gain,
            metering: output.metering,
        }
    }
}

impl Default for Output {
    /// A fresh instance's output section ("100%", "0.0 dB", Bypass off, the modes as
    /// [`OutputState::default`] has them: metering on, provisionally).
    fn default() -> Self {
        Self::of(&OutputState::default())
    }
}

/// What the output controls ask of the app (`Message::Output`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OutputEvent {
    /// A click on the Bypass icon: global bypass toggled, one host gesture.
    ToggleBypass,
    /// The output gain's [`Step::Start`] (dB).
    DragStart(f64),
    /// The output gain's [`Step::To`] (dB).
    DragTo(f64),
    /// The output gain's [`Step::End`].
    DragEnd,
    /// The output gain's [`Step::Reset`] (to [`OUTPUT_GAIN_RESET_DB`]).
    Reset,
    /// A step of the drag on "100%" or its reset (to [`GAIN_SCALE_RESET`]). The output gain's
    /// steps keep their own variants above, so one message names the parameter either way
    /// ([`Dragged::event`], [`OutputEvent::drag`]).
    Depth(Step),
    /// The second press of a double-click on "100%" or the output-gain text, where the layout
    /// gives that number a typed field in the output drawer (`entry::output`): the drawer opens
    /// with that field open (the bar has no field of its own).
    Field(Dragged),
}

impl OutputEvent {
    /// The parameter and step of a drag event; `None` for [`OutputEvent::ToggleBypass`] and
    /// [`OutputEvent::Field`].
    #[must_use]
    pub const fn drag(self) -> Option<(Dragged, Step)> {
        match self {
            Self::ToggleBypass | Self::Field(_) => None,
            Self::DragStart(v) => Some((Dragged::Gain, Step::Start(v))),
            Self::DragTo(v) => Some((Dragged::Gain, Step::To(v))),
            Self::DragEnd => Some((Dragged::Gain, Step::End)),
            Self::Reset => Some((Dragged::Gain, Step::Reset)),
            Self::Depth(step) => Some((Dragged::Depth, step)),
        }
    }
}

/// One step of a bar drag ([`GainDrag`]) or its reset.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// The press passed the threshold: the host gesture opens, then this value.
    Start(f64),
    /// The drag moved: this value inside the open gesture.
    To(f64),
    /// The drag ended (its release, wherever it lands, or a new press after a lost release).
    End,
    /// A left press with Ctrl held on the text: the parameter back to its reset value
    /// ([`Dragged::reset`]) as one host gesture, nothing when it is there already; a bar drag
    /// whose release was lost (of either parameter) is ended first. The press starts no drag.
    // INFERRED: on the press, as the panel knobs' reset (`knob::interaction`); press
    // against release is unmeasured.
    Reset,
}

/// The parameter a bar drag moves: the output gain (its text, dB) or Depth ("100%", a factor).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dragged {
    /// The output gain, dB.
    Gain,
    /// Depth (1.0 = 100 %).
    Depth,
}

impl Dragged {
    /// The host parameter.
    #[must_use]
    pub const fn param(self) -> OutputParam {
        match self {
            Self::Gain => OutputParam::Gain,
            Self::Depth => OutputParam::GainScale,
        }
    }

    /// What Ctrl+press on its text resets it to.
    #[must_use]
    pub const fn reset(self) -> f64 {
        match self {
            Self::Gain => OUTPUT_GAIN_RESET_DB,
            Self::Depth => GAIN_SCALE_RESET,
        }
    }

    /// The message of `step` on this parameter.
    #[must_use]
    pub const fn event(self, step: Step) -> OutputEvent {
        match (self, step) {
            (Self::Depth, step) => OutputEvent::Depth(step),
            (Self::Gain, Step::Start(v)) => OutputEvent::DragStart(v),
            (Self::Gain, Step::To(v)) => OutputEvent::DragTo(v),
            (Self::Gain, Step::End) => OutputEvent::DragEnd,
            (Self::Gain, Step::Reset) => OutputEvent::Reset,
        }
    }

    /// The change per pixel of vertical drag, up = more.
    const fn per_px(self) -> f64 {
        match self {
            Self::Gain => OUTPUT_DRAG_DB_PER_PX,
            Self::Depth => OUTPUT_DRAG_SCALE_PER_PX,
        }
    }

    /// `v` in the parameter's range: [`clamp_gain`], or Depth's
    /// [`GAIN_SCALE_MIN`] … [`GAIN_SCALE_MAX`].
    #[must_use]
    pub fn clamp(self, v: f64) -> f64 {
        match self {
            Self::Gain => clamp_gain(v),
            Self::Depth => v.clamp(GAIN_SCALE_MIN, GAIN_SCALE_MAX),
        }
    }

    /// Where a drag pressed at `v` counts from: −∞ as the gain's floor.
    fn origin(self, v: f64) -> f64 {
        match self {
            Self::Gain => v.max(OUTPUT_GAIN_FLOOR_DB),
            Self::Depth => v,
        }
    }
}

/// "100%": the Depth × 100, rounded to an integer.
#[must_use]
pub fn gain_scale_text(scale: f64) -> String {
    format!("{}%", (scale * 100.0).round())
}

/// "0.0 dB": the output gain, signed on non-zero values, with one decimal while its magnitude
/// is below 10 dB ("+3.0 dB", "-9.7 dB") and as an integer from 10 dB ("-10 dB", "+36 dB");
/// "-INF dB" at −∞ (at or below [`OUTPUT_GAIN_FLOOR_DB`]). The bar and the output knob's
/// value line share it.
#[must_use]
pub fn output_gain_text(db: f64) -> String {
    if db <= OUTPUT_GAIN_FLOOR_DB {
        return "-INF dB".to_owned();
    }
    if db.abs() >= 10.0 {
        return format!("{:+} dB", db.round());
    }
    let tenths = (db * 10.0).round();
    if tenths == 0.0 {
        "0.0 dB".to_owned()
    } else {
        format!("{:+.1} dB", tenths / 10.0)
    }
}

/// `db` in the output gain's range: at most [`OUTPUT_GAIN_MAX_DB`], −∞ at or below the floor.
#[must_use]
pub fn clamp_gain(db: f64) -> f64 {
    if db <= OUTPUT_GAIN_FLOOR_DB {
        f64::NEG_INFINITY
    } else {
        db.min(OUTPUT_GAIN_MAX_DB)
    }
}

/// A left press on the output-gain text or "100%" and the drag it becomes, on its parameter
/// ([`Dragged`]: its rate per pixel and range; one rule for both, review C22). Once the vertical
/// travel from the press reaches [`OUTPUT_DRAG_THRESHOLD_PX`] the value follows the pointer by
/// its whole displacement from the press point, as the dot drag does, clamped
/// only in what is sent, so a drag past an end comes back once the pointer does. A Shift change
/// re-bases at the previous pointer row (the travel up to there at the old rate) and the move's
/// own travel applies at the new rate, as the dot drag.
// INFERRED: unmeasured — the threshold counted in the travel, the vertical-only
// threshold, −∞ at the press counted as the floor, and the overshoot past an end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GainDrag {
    /// The parameter it moves.
    dragged: Dragged,
    /// Pointer row at the press.
    press_y: f32,
    /// Whether the threshold was passed: the host gesture is open.
    started: bool,
    /// The row the value is measured from: the press, or the last Shift re-base.
    origin_y: f32,
    /// The unclamped value at `origin_y`.
    origin: f64,
    /// Shift held (fine rate) as of the last move.
    fine: bool,
    /// Pointer row of the last move.
    last_y: f32,
}

impl GainDrag {
    /// A press at row `y` on the text of `dragged`, its value `value`.
    #[must_use]
    pub fn press(dragged: Dragged, y: f32, value: f64) -> Self {
        Self {
            dragged,
            press_y: y,
            started: false,
            origin_y: y,
            origin: dragged.origin(value),
            fine: false,
            last_y: y,
        }
    }

    /// The parameter it moves.
    #[must_use]
    pub const fn dragged(&self) -> Dragged {
        self.dragged
    }

    /// Whether the press became a drag (its host gesture is open).
    #[must_use]
    pub const fn started(&self) -> bool {
        self.started
    }

    /// The unclamped value with the pointer at row `y`.
    fn at(&self, y: f32) -> f64 {
        let per_px = self.dragged.per_px();
        let rate = if self.fine {
            per_px * OUTPUT_DRAG_FINE_RATIO
        } else {
            per_px
        };
        self.origin + f64::from(self.origin_y - y) * rate
    }

    /// The pointer moved to row `y` with Shift held or not: the drag's start or its next value,
    /// nothing below the threshold.
    pub fn moved(&mut self, y: f32, fine: bool) -> Option<OutputEvent> {
        if !self.started {
            if f64::from((y - self.press_y).abs()) < OUTPUT_DRAG_THRESHOLD_PX {
                return None;
            }
            (self.started, self.fine, self.last_y) = (true, fine, y);
            let start = Step::Start(self.dragged.clamp(self.at(y)));
            return Some(self.dragged.event(start));
        }
        if fine != self.fine {
            (self.origin, self.origin_y) = (self.at(self.last_y), self.last_y);
            self.fine = fine;
        }
        self.last_y = y;
        let to = Step::To(self.dragged.clamp(self.at(y)));
        Some(self.dragged.event(to))
    }
}
