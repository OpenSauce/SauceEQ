//! Constants of the drag-value field and the inline text entry.
//!
//! Rates shared with the knob are **not** here: the double-click interval,
//! the smooth-scroll notch size, the drag and wheel rates, the fine ratio and
//! the drag-speed curve are read from the [`KnobConstants`] the owner passes
//! to the drag-value field (default: the `knob::constants` table, read-only), so calibrating the
//! knob table calibrates both. The constants here are the value field's own.
//!
//! [`KnobConstants`]: crate::knob::KnobConstants

/// Vertical distance (logical px) the cursor must travel after a press on a
/// value before the press becomes a drag. Below it a press-release is a click
/// (no edit gesture, nothing sent to the host).
// Open question ("click-drag … to adjust"; drag feel
// an open question) — the threshold is not documented and has no capture
// item; UNVERIFIED placeholder. A value of 0 would start a gesture on every
// click, including both clicks of the double-click that opens text entry,
// and would leave no press+release for `DragOutput::Clicked`.
// The knob has no threshold yet.
pub const DRAG_THRESHOLD_PX_PLACEHOLDER: f64 = 3.0;

/// Whether the press that completes a double-click may also start a drag.
/// `false`: the second press opens text entry and the rest of that press is
/// ignored until release.
// UNVERIFIED SauceEQ choice (the behaviour
// for "double-click then drag" on a value is unknown).
pub const DOUBLE_CLICK_STARTS_DRAG: bool = false;

/// Whether Escape in an open text entry cancels (`true`: close, parameter
/// untouched) or applies the typed text like Enter (`false`).
// VERIFIED: Escape commits, on two key paths. One path
// (xdotool → Ardour → Wine) typed "555" + Escape → 555.00 Hz;
// A second path (evdev, ydotool) repeated it in the frequency and gain fields (escape-freq-555-after-esc.png
// → 555.00 Hz, escape-gain-6-after-esc.png → +6.00 dB), and showed a click outside the plug-in
// neither commits nor closes, so this is not a focus-loss commit.
pub const ESCAPE_CANCELS: bool = false;

/// Whether Tab / Shift+Tab applies the typed text before moving to the next
/// field (`true`) or moves without applying it (`false`).
// VERIFIED: FREQ "2000" then Tab moved the node to
// 2000.0 Hz at once and opened the gain field with "0.00 dB" selected;
// the order measured on a Low Cut. INFERRED: Tab
// on text that does not parse is unmeasured; it keeps the field open as Enter does
// ([`PARSE_FAILURE_KEEPS_OPEN`]).
pub const TAB_COMMITS: bool = true;

/// Whether clicking away from an open text entry commits the typed text
/// (`true`) or cancels it (`false`). The field closes either way.
// Closing VERIFIED: a click on the empty plot closes the field and
// is consumed (band still selected, none created).
// INFERRED: that the click commits rather than cancels — the capture cannot tell
// (run defect D5: the band was likely at 555 Hz already). From a clean 1 kHz Bell, type "555",
// click the empty plot and read the box to settle it.
pub const CLICK_AWAY_COMMITS: bool = true;

/// Whether an Enter (or Escape, or Tab) commit whose text does not parse
/// keeps the field open with the typed text selected again (`true`) or
/// closes it, keeping the previous value (`false`). A click-away commit that
/// does not parse always closes: the field has already lost focus.
// VERIFIED for Enter: "A4" in GAIN, "2x" in Q
// and "2x" in FREQ stay open with the text selected and the value unchanged
// (grammar-q-2x.png, grammar-freq-2x.png). INFERRED:
// Escape and Tab on such text are unmeasured; they follow Enter.
pub const PARSE_FAILURE_KEEPS_OPEN: bool = true;

/// Mouse cursor shown while hovering or dragging a value: `true` = vertical
/// resize arrows, `false` = the default arrow.
// UNVERIFIED placeholder: whether the cursor should change
// over a value is not documented and has no capture item.
pub const HOVER_SHOWS_RESIZE_CURSOR: bool = true;
