//! The knob's one constants table (constants in one
//! table, each with what it is next to it).
//!
//! Every rate not disclosed yet is a `*_PLACEHOLDER` constant tied
//! to its open question and
//! its capture-checklist entry.
//! Calibration to measured values edits only this file.
//! `interaction.rs` contains no numeric literal of its own: it reads
//! everything through [`KnobConstants`].

/// Pixels of slow vertical drag that move a knob from 0 to 1 (normalised).
// UNVERIFIED placeholder (the drag speed is unmeasured), checklist
// E31 `knob-speed` (100 px drag on the gain knob at ~50, ~200, ~1000 px/s).
pub const DRAG_PX_FULL_RANGE_PLACEHOLDER: f64 = 200.0;

/// Speed curve of a knob drag: multiplier applied to the per-pixel rate as a
/// function of drag speed in px/s ("slow = precise").
///
/// Identity (1.0 at every speed) until the drag speed is measured: the mechanism is in
/// place (every move passes its speed through here) but no speed effect is
/// invented. Non-finite or negative input returns 1.0 as well.
// UNVERIFIED placeholder curve (the drag speed is unmeasured),
// checklist E31.
#[must_use]
pub fn speed_gain(px_per_s: f64) -> f64 {
    let _ = px_per_s;
    1.0
}

/// Multiplier applied to drag and wheel deltas while Shift is held.
// (the manual: "Shift fine-tunes both drag and wheel") — ratio
// UNVERIFIED placeholder (the fine ratio is unmeasured), checklist E29 `drag-rates`.
pub const FINE_RATIO_PLACEHOLDER: f64 = 0.1;

/// Normalised change per mouse-wheel notch (one `ScrollDelta::Lines` unit).
// (the manual: the wheel adjusts every knob) — step UNVERIFIED
// placeholder (the wheel step is unmeasured), checklist E30 `wheel-steps`.
pub const WHEEL_NOTCH_PLACEHOLDER: f64 = 0.01;

/// Logical pixels of smooth (touchpad, `ScrollDelta::Pixels`) scrolling that
/// count as one wheel notch.
// UNVERIFIED placeholder (touchpad handling is not
// documented; same open question).
pub const WHEEL_PX_PER_NOTCH_PLACEHOLDER: f64 = 20.0;

/// Longest interval between two presses that still counts as a double-click:
/// the shared [`crate::widgets::pairing::DOUBLE_CLICK_MS`], time only.
// (the manual: a double-click opens text entry) — the display's
// pairing window (the limit lies between
// ≈ 0.41 and ≈ 0.48 s press to press, 450 INFERRED); the window on a knob
// or value field is UNVERIFIED (not measured separately). No distance rule
// here: a distance limit on its controls is UNVERIFIED.
pub const DOUBLE_CLICK_MS: f64 = crate::widgets::pairing::DOUBLE_CLICK_MS;

/// Lowest normalised knob position.
// (Values clamp at the ends of the range; definitional).
pub const NORMALISED_MIN: f64 = 0.0;

/// Highest normalised knob position.
pub const NORMALISED_MAX: f64 = 1.0;

/// Angle of the knob's minimum (normalised 0), in degrees clockwise from
/// 12 o'clock. Negative = left of 12 o'clock.
// The drawn sweep is SauceEQ's look: `--ang-dial-start` −140°.
// The value-to-position law is the
// function's and does not live here (`sauceeq_dsp::units`).
pub const SWEEP_START_DEG: f64 = -140.0;

/// Angle of the knob's maximum (normalised 1), degrees clockwise from 12 o'clock.
// `--ang-dial-start` + `--ang-dial-sweep` = −140° + 280°.
pub const SWEEP_END_DEG: f64 = 140.0;

/// The knob's tunable rates as one value, so tests and owners can pass a
/// table and calibration changes one place. [`KnobConstants::default`] is the
/// table above.
///
/// Not `PartialEq`: it holds a function pointer, and fn-pointer equality is
/// unreliable (rustc `unpredictable_function_pointer_comparisons`).
#[derive(Debug, Clone, Copy)]
pub struct KnobConstants {
    /// See [`DRAG_PX_FULL_RANGE_PLACEHOLDER`].
    pub drag_px_full_range: f64,
    /// See [`speed_gain`].
    pub speed_gain: fn(f64) -> f64,
    /// See [`FINE_RATIO_PLACEHOLDER`].
    pub fine_ratio: f64,
    /// See [`WHEEL_NOTCH_PLACEHOLDER`].
    pub wheel_notch: f64,
    /// See [`WHEEL_PX_PER_NOTCH_PLACEHOLDER`].
    pub wheel_px_per_notch: f64,
    /// See [`DOUBLE_CLICK_MS`].
    pub double_click_ms: f64,
}

impl Default for KnobConstants {
    fn default() -> Self {
        Self {
            drag_px_full_range: DRAG_PX_FULL_RANGE_PLACEHOLDER,
            speed_gain,
            fine_ratio: FINE_RATIO_PLACEHOLDER,
            wheel_notch: WHEEL_NOTCH_PLACEHOLDER,
            wheel_px_per_notch: WHEEL_PX_PER_NOTCH_PLACEHOLDER,
            double_click_ms: DOUBLE_CLICK_MS,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_gain_is_identity_until_measured() {
        for v in [0.0, 50.0, 200.0, 1000.0, f64::INFINITY, f64::NAN, -1.0] {
            assert_eq!(speed_gain(v), 1.0, "speed {v}");
        }
    }

    #[test]
    fn sweep_is_symmetric_about_twelve_o_clock() {
        assert_eq!(SWEEP_START_DEG, -SWEEP_END_DEG);
        assert_eq!(SWEEP_END_DEG - SWEEP_START_DEG, 280.0);
    }

    #[test]
    fn default_table_is_the_named_constants() {
        let c = KnobConstants::default();
        assert_eq!(c.drag_px_full_range, DRAG_PX_FULL_RANGE_PLACEHOLDER);
        assert_eq!(c.fine_ratio, FINE_RATIO_PLACEHOLDER);
        assert_eq!(c.wheel_notch, WHEEL_NOTCH_PLACEHOLDER);
        assert_eq!(c.wheel_px_per_notch, WHEEL_PX_PER_NOTCH_PLACEHOLDER);
        assert_eq!(c.double_click_ms, DOUBLE_CLICK_MS);
    }
}
