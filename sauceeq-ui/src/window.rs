//! The window's size and scaling (the
//! scaling rules): pure functions and plain data — no widget, no file or
//! X11 access. The plug-in (part B) feeds in the system scale, the host's sizes and the saved
//! values and applies what comes out; the menu (part D) shows [`scaling_rows`].
//!
//! - **Steps** are absolute: [`Step::ALL`], 100 … 300 %. Effective scale = step ÷ 100,
//!   the zoom handed to the window = step ÷ the system scale, physical size = UI size × step ÷
//!   100. The row equal to the system scale is the monitor's default; a system scale off the list
//!   is a ninth row of its own; no saved choice is the monitor's default (zoom 1: today's build).
//!   The system scale can change after the window opens (review condition 3): the state keeps the
//!   [`SystemScale`] it was last clamped at as an input ([`WindowState::system`], set only by
//!   [`resolve`], [`WindowState::rescaled`] and construction) and computes the zoom from the choice
//!   and that scale on every call, never storing it. The outputs take no scale of their own, so
//!   none can be asked for at a scale the size was not clamped for (the code review's M2).
//! - **Sizes** are UI units, per side at least [`MIN_UI_SIZE`] and at most [`CEILING_PX`] ÷ the
//!   effective scale; where the two cross (an effective scale above 8192 ÷ 920 ≈ 8.904, reached
//!   only by the monitor's default) the ceiling wins. Every size that enters is clamped; a choice
//!   past the ceiling is refused.
//! - **Saved forms:** three session keys ([`WindowState::session_values`],
//!   [`Saved::from_session`]) and the new-instance defaults ([`WindowFile`], one entry per system
//!   scale). Precedence, per field: session > the file's entry for the system
//!   scale > [`DEFAULT_UI_SIZE`] at the monitor's default ([`resolve`]). Reading never
//!   fails — a missing, corrupt, non-finite, negative or absurd value is missing — and nothing
//!   written is ever non-finite (review condition 5: one NaN in the session's `ui` map loses all
//!   saved UI state).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::chrome::constants::{MIN_WINDOW_WIDTH, REFERENCE_WINDOW};

/// The smallest window in UI units. The width is the design spec's smallest window
/// — below W 920 the bar's preset group has
/// no place (it shrinks to its smallest, 85, at exactly 920), and it is wider than the
/// narrowest bottom strip the geometry supports ([`MIN_WINDOW_WIDTH`], 588). The height (the
/// approach note §1 "Minimum") is tall enough for the band panel (≥ 180.5) and a 116 px dB span
/// on the plot (384 − 268). Provisional: a scene renders at this size. The measured
/// minimum is unknown.
pub const MIN_UI_SIZE: UiSize = UiSize {
    width: 920.0,
    height: 384.0,
};
const _: () = assert!(MIN_UI_SIZE.width >= MIN_WINDOW_WIDTH as f64);

/// SauceEQ's own default window in UI units, 1312 × 668 ("Long"): the size an instance
/// opens at with no saved size. The reference window ([`REFERENCE_WINDOW`], 1187 × 712) stays a
/// size the window takes — a session saved there opens there.
pub const PRODUCT_WINDOW: (f32, f32) = (1312.0, 668.0);
const _: () = assert!(PRODUCT_WINDOW.0 == 1312.0 && PRODUCT_WINDOW.1 == 668.0);
const _: () = assert!(REFERENCE_WINDOW.0 == 1187.0 && REFERENCE_WINDOW.1 == 712.0);

/// No saved size: the product window ([`PRODUCT_WINDOW`]).
pub const DEFAULT_UI_SIZE: UiSize = UiSize {
    width: PRODUCT_WINDOW.0 as f64,
    height: PRODUCT_WINDOW.1 as f64,
};

/// The largest side in physical px (review condition 1): iced_wgpu asks wgpu for its default
/// limits, 8192 px per texture side; a larger surface fails wgpu's size check and its default
/// error handler panics the window thread.
pub const CEILING_PX: f64 = 8192.0;

/// The range a system scale is clamped to, Xft.dpi 24 … 1536: wider than any real display, so
/// the scale the model clamps at is the one the window gets (the code review's M1 — a narrower
/// clamp let a real 4.5 open 2048 UI units × 4.5 = 9216 px, past the ceiling). The floor keeps
/// step ÷ system finite (1 ÷ 5e-324 is ∞); the cap keeps its percent and the file's keys in
/// `u16`. Unknown (non-finite, zero, negative) is 1.0, the note's last resort (§2).
pub const SYSTEM_SCALE_MIN: f64 = 0.25;
/// See [`SYSTEM_SCALE_MIN`].
pub const SYSTEM_SCALE_MAX: f64 = 16.0;
// No assert ties the system range to the minimum any more: above an effective scale of ≈ 8.904
// (8192 ÷ 920) the minimum crosses the ceiling and `with_size` lets the ceiling win; `resolve`
// clamps the default like any size. The steps stay clear of the crossing: the minimum and the
// default fit under the ceiling at the largest step (920 × 3 = 2760, 1312 × 3 = 3936), so a
// step's size is never under the minimum.
const LARGEST_STEP: f64 = Step::ALL[Step::ALL.len() - 1].0 as f64 / 100.0;
const _: () = assert!(MIN_UI_SIZE.width * LARGEST_STEP <= CEILING_PX);
const _: () = assert!(MIN_UI_SIZE.height * LARGEST_STEP <= CEILING_PX);
const _: () = assert!(DEFAULT_UI_SIZE.width * LARGEST_STEP <= CEILING_PX);
const _: () = assert!(DEFAULT_UI_SIZE.height * LARGEST_STEP <= CEILING_PX);
const _: () = assert!(DEFAULT_UI_SIZE.width >= MIN_UI_SIZE.width);
const _: () = assert!(DEFAULT_UI_SIZE.height >= MIN_UI_SIZE.height);
// The height's minimum stays under the ceiling at every system scale (384 × 16 = 6144).
const _: () = assert!(MIN_UI_SIZE.height * SYSTEM_SCALE_MAX <= CEILING_PX);
// `SystemScale::percent`'s cast is in range at both ends (25 … 1600).
const _: () = assert!(SYSTEM_SCALE_MIN * 100.0 >= 1.0);
const _: () = assert!(SYSTEM_SCALE_MAX * 100.0 <= u16::MAX as f64);
// The largest side the model allows (8192 ÷ 0.25 = 32 768) is a size, not corruption: a saved
// size always reads back.
const _: () = assert!(CEILING_PX / SYSTEM_SCALE_MIN <= ABSURD_SIDE);

/// A saved or reported side above this is corruption, not a size (no display is a million px
/// wide): it reads as missing. Below it, a side past the ceiling is clamped.
const ABSURD_SIDE: f64 = 1.0e6;

/// The session keys (`ui` map, `sauceeq-plugin/src/params.rs`): UI width, UI height, scaling.
pub const KEY_WIDTH: &str = "window_w";
/// See [`KEY_WIDTH`].
pub const KEY_HEIGHT: &str = "window_h";
/// See [`KEY_WIDTH`]: the step in percent, or 0 for the monitor's default.
pub const KEY_SCALING: &str = "window_scaling";
/// `window_scaling`'s value for the monitor's default (a missing key falls to the file).
const MONITOR_DEFAULT_VALUE: f64 = 0.0;

/// The settings file's word for the monitor's default.
const MONITOR_DEFAULT_WORD: &str = "monitor_default";
/// The system scales the file keys a scaling by, in percent.
const SYSTEM_PERCENTS: std::ops::RangeInclusive<u16> =
    (SYSTEM_SCALE_MIN * 100.0) as u16..=(SYSTEM_SCALE_MAX * 100.0) as u16;

/// A size in UI units (logical px at zoom 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiSize {
    pub width: f64,
    pub height: f64,
}

/// A size in physical px: a monitor's usable area, a host's window size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicalSize {
    pub width: f64,
    pub height: f64,
}

/// One absolute scaling step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Step(u16);

impl Step {
    /// The manual's list.
    pub const ALL: [Step; 8] = [
        Step(100),
        Step(125),
        Step(150),
        Step(175),
        Step(200),
        Step(225),
        Step(250),
        Step(300),
    ];

    /// The step of `percent`, if it is on the list.
    #[must_use]
    pub fn from_percent(percent: u16) -> Option<Step> {
        Step::ALL.into_iter().find(|s| s.0 == percent)
    }

    #[must_use]
    pub const fn percent(self) -> u16 {
        self.0
    }

    /// Physical px per UI unit: step ÷ 100 (every step is a multiple of ¼, exact in binary).
    #[must_use]
    pub fn scale(self) -> f64 {
        f64::from(self.0) / 100.0
    }
}

/// The user's choice: a step, or the monitor's default (no saved choice).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Scaling {
    #[default]
    MonitorDefault,
    Step(Step),
}

impl Scaling {
    /// Physical px per UI unit: the step's, or the system's for the monitor's default. Private
    /// (the B1 review): callers ask [`WindowState`], which holds the scale the size was clamped at.
    #[must_use]
    fn effective_scale(self, system: SystemScale) -> f64 {
        match self {
            Scaling::MonitorDefault => system.0,
            Scaling::Step(s) => s.scale(),
        }
    }

    /// The zoom on top of the system scale: step ÷ system, 1 for the monitor's default.
    #[must_use]
    fn zoom(self, system: SystemScale) -> f64 {
        match self {
            Scaling::MonitorDefault => 1.0,
            Scaling::Step(s) => s.scale() / system.0,
        }
    }

    /// The percent its row shows.
    #[must_use]
    fn percent(self, system: SystemScale) -> u16 {
        match self {
            Scaling::MonitorDefault => system.percent(),
            Scaling::Step(s) => s.0,
        }
    }
}

/// The system's scale (Xft.dpi ÷ 96, else the host's, else 1.0 — the note's §2), sanitised:
/// unknown → 1.0, else clamped to [`SYSTEM_SCALE_MIN`] … [`SYSTEM_SCALE_MAX`]. Part B hands
/// baseview the sanitised value ([`WindowState::system`]), never the raw one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SystemScale(f64);

impl SystemScale {
    #[must_use]
    pub fn new(raw: f64) -> Self {
        if raw.is_finite() && raw > 0.0 {
            SystemScale(raw.clamp(SYSTEM_SCALE_MIN, SYSTEM_SCALE_MAX))
        } else {
            SystemScale(1.0)
        }
    }

    #[must_use]
    pub fn get(self) -> f64 {
        self.0
    }

    /// In whole percent (25 … 1600): what its row shows and what the file keys a scaling by.
    #[must_use]
    pub fn percent(self) -> u16 {
        // In range by construction: 25.0 … 1600.0 after rounding (asserted at the range).
        (self.0 * 100.0).round() as u16
    }
}

/// The model: the window's size in UI units, the scaling choice and the system scale the size
/// was last clamped at. The size is always finite, above zero and at most [`CEILING_PX`] ÷ the
/// effective scale at that system scale, and at least [`MIN_UI_SIZE`] where the ceiling allows
/// it; the zoom and the physical size are computed, never stored. The system scale is the
/// machine's: it is never saved ([`WindowState::session_values`], [`WindowFile::record`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowState {
    size: UiSize,
    scaling: Scaling,
    system: SystemScale,
}

impl Default for WindowState {
    /// 1312 × 668 at the monitor's default, at system scale 1.0 (the note's last resort).
    fn default() -> Self {
        WindowState {
            size: DEFAULT_UI_SIZE,
            scaling: Scaling::MonitorDefault,
            system: SystemScale(1.0),
        }
    }
}

impl WindowState {
    #[must_use]
    pub fn size(&self) -> UiSize {
        self.size
    }

    #[must_use]
    pub fn scaling(&self) -> Scaling {
        self.scaling
    }

    /// The sanitised system scale the size was last clamped at (set by [`resolve`],
    /// [`WindowState::rescaled`] and construction only). **Part B hands baseview this value** —
    /// not the raw Xft.dpi ÷ 96 or host factor it came from — so the window's physical size is
    /// the one the model clamped under [`CEILING_PX`].
    #[must_use]
    pub fn system(&self) -> SystemScale {
        self.system
    }

    /// Physical px per UI unit at [`WindowState::system`].
    #[must_use]
    pub fn effective_scale(&self) -> f64 {
        self.scaling.effective_scale(self.system)
    }

    /// The zoom on top of [`WindowState::system`], computed on every call.
    #[must_use]
    pub fn zoom(&self) -> f64 {
        self.scaling.zoom(self.system)
    }

    /// UI size × the effective scale at [`WindowState::system`], unrounded (part B pins the
    /// rounding): finite, above zero and at most [`CEILING_PX`] per side.
    #[must_use]
    pub fn physical_size(&self) -> PhysicalSize {
        let s = self.effective_scale();
        PhysicalSize {
            width: self.size.width * s,
            height: self.size.height * s,
        }
    }

    /// A new size in UI units (the window's own `Resized`), clamped; a side that is not a size
    /// keeps the side it had.
    #[must_use]
    pub fn resized(self, size: UiSize) -> Self {
        let size = UiSize {
            width: valid_side(size.width).unwrap_or(self.size.width),
            height: valid_side(size.height).unwrap_or(self.size.height),
        };
        self.with_size(size, self.system)
    }

    /// A new size in physical px (the host's `set_size`), ÷ the effective scale, clamped; a side
    /// that is not a size keeps the side it had.
    #[must_use]
    pub fn resized_physical(self, size: PhysicalSize) -> Self {
        let s = self.effective_scale();
        let size = UiSize {
            width: valid_side(size.width).map_or(self.size.width, |w| w / s),
            height: valid_side(size.height).map_or(self.size.height, |h| h / s),
        };
        self.with_size(size, self.system)
    }

    /// The same UI size at `scaling`; `None` (refused) when the physical size would pass the
    /// ceiling on either side. A side the ceiling had held under the minimum (the monitor's
    /// default above an effective scale of ≈ 8.904) is raised to it: every step fits the minimum.
    #[must_use]
    pub fn with_scaling(self, scaling: Scaling) -> Option<Self> {
        fits_at(self.size, scaling.effective_scale(self.system), None)
            .then(|| WindowState { scaling, ..self }.with_size(self.size, self.system))
    }

    /// The system scale changed (or is first known): kept, and the size clamped again for the
    /// new effective scale (only the monitor's default moves with it).
    #[must_use]
    pub fn rescaled(self, system: SystemScale) -> Self {
        self.with_size(self.size, system)
    }

    /// The three session keys and their values, all finite.
    #[must_use]
    pub fn session_values(&self) -> [(&'static str, f64); 3] {
        // The size is finite by construction; checked once more because a NaN here would cost
        // every saved UI value (review condition 5).
        let finite = |v: f64, default: f64| if v.is_finite() { v } else { default };
        let scaling = match self.scaling {
            Scaling::MonitorDefault => MONITOR_DEFAULT_VALUE,
            Scaling::Step(s) => f64::from(s.0),
        };
        [
            (KEY_WIDTH, finite(self.size.width, DEFAULT_UI_SIZE.width)),
            (KEY_HEIGHT, finite(self.size.height, DEFAULT_UI_SIZE.height)),
            (KEY_SCALING, scaling),
        ]
    }

    /// `size` (finite) clamped for this choice at `system`, which the state keeps. The ceiling
    /// wins over the minimum, so `f64::clamp` never sees a maximum under its minimum.
    fn with_size(self, size: UiSize, system: SystemScale) -> Self {
        let max = max_side(self.scaling.effective_scale(system));
        WindowState {
            size: UiSize {
                width: size.width.clamp(MIN_UI_SIZE.width.min(max), max),
                height: size.height.clamp(MIN_UI_SIZE.height.min(max), max),
            },
            system,
            ..self
        }
    }
}

/// `Some(v)` when `v` can be a side: finite, above zero, not absurd.
fn valid_side(v: f64) -> Option<f64> {
    (v.is_finite() && v > 0.0 && v <= ABSURD_SIDE).then_some(v)
}

/// The largest UI side whose product with `scale` stays at or under the ceiling.
fn max_side(scale: f64) -> f64 {
    let mut side = CEILING_PX / scale;
    // The quotient is rounded to nearest; a few steps down put the product under.
    for _ in 0..4 {
        if side * scale <= CEILING_PX {
            break;
        }
        side = side.next_down();
    }
    side
}

/// One row of the scaling list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScalingRow {
    /// What the row shows.
    pub percent: u16,
    /// What choosing it sets: the marked row sets the monitor's default.
    pub scaling: Scaling,
    /// The row equal to the system scale (tagged "System").
    pub monitor_default: bool,
    /// The row of the current choice.
    pub checked: bool,
    /// Not greyed ([`fits`]).
    pub enabled: bool,
}

/// The scaling list for `state` (at [`WindowState::system`]) on `monitor` (its usable size in
/// physical px, if known): the eight steps in order, with the system scale as a ninth row in its
/// place when it is not on the list.
pub fn scaling_rows(
    state: &WindowState,
    monitor: Option<PhysicalSize>,
) -> impl Iterator<Item = ScalingRow> + use<> {
    let (size, system) = (state.size, state.system);
    let marked = system.percent();
    let checked = state.scaling.percent(system);
    let row = move |percent: u16| {
        let scaling = match Step::from_percent(percent) {
            Some(s) if percent != marked => Scaling::Step(s),
            _ => Scaling::MonitorDefault,
        };
        ScalingRow {
            percent,
            scaling,
            monitor_default: percent == marked,
            checked: percent == checked,
            enabled: fits_at(size, scaling.effective_scale(system), monitor),
        }
    };
    let off_list = Step::from_percent(marked).is_none().then_some(marked);
    let below = Step::ALL.into_iter().filter(move |s| s.0 <= marked);
    let above = Step::ALL.into_iter().filter(move |s| s.0 > marked);
    below
        .map(Step::percent)
        .chain(off_list)
        .chain(above.map(Step::percent))
        .map(row)
}

/// Whether `step` is offered for a window of `ui_size`: its physical size must stay
/// under the ceiling and, when the monitor's usable size is known, on it on both sides. A UI size
/// that is not a size (zero, negative, non-finite, absurd) never fits; an unusable monitor size
/// counts as unknown.
///
/// This is a plain fit. The measured list greys Medium at 225 % (2137 × 1282) on a 2560 × 1440
/// monitor, which a plain fit offers, and offers 200 % (1899 × 1139): its rule is UNVERIFIED (the note's
/// §8), so the plain fit is what is built.
#[must_use]
pub fn fits(ui_size: UiSize, step: Step, monitor: Option<PhysicalSize>) -> bool {
    fits_at(ui_size, step.scale(), monitor)
}

fn fits_at(ui_size: UiSize, scale: f64, monitor: Option<PhysicalSize>) -> bool {
    if valid_side(ui_size.width).is_none() || valid_side(ui_size.height).is_none() {
        return false;
    }
    let (w, h) = (ui_size.width * scale, ui_size.height * scale);
    let usable = |m: &PhysicalSize| {
        m.width.is_finite() && m.height.is_finite() && m.width > 0.0 && m.height > 0.0
    };
    let under_ceiling = w <= CEILING_PX && h <= CEILING_PX;
    under_ceiling
        && monitor
            .filter(usable)
            .is_none_or(|m| w <= m.width && h <= m.height)
}

/// Saved values from one source, each already checked: `None` = missing, corrupt or absurd.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Saved {
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub scaling: Option<Scaling>,
}

impl Saved {
    /// The session's three keys through `lookup` (the `ui` map's `get`).
    #[must_use]
    pub fn from_session(lookup: impl Fn(&str) -> Option<f64>) -> Saved {
        let scaling = |v: f64| {
            if v == MONITOR_DEFAULT_VALUE {
                Some(Scaling::MonitorDefault)
            } else {
                step_from_value(v).map(Scaling::Step)
            }
        };
        Saved {
            width: lookup(KEY_WIDTH).and_then(valid_side),
            height: lookup(KEY_HEIGHT).and_then(valid_side),
            scaling: lookup(KEY_SCALING).and_then(scaling),
        }
    }
}

/// The step whose percent is exactly `v`.
fn step_from_value(v: f64) -> Option<Step> {
    Step::ALL.into_iter().find(|s| f64::from(s.0) == v)
}

/// The window to open with: each field from the session, else the file, else the default
/// (1312 × 668, monitor's default); the size clamped for the scaling at `system`, which the state
/// keeps ([`WindowState::system`]).
#[must_use]
pub fn resolve(session: Saved, file: Saved, system: SystemScale) -> WindowState {
    let pick = |a: Option<f64>, b: Option<f64>, default: f64| {
        a.and_then(valid_side)
            .or_else(|| b.and_then(valid_side))
            .unwrap_or(default)
    };
    let size = UiSize {
        width: pick(session.width, file.width, DEFAULT_UI_SIZE.width),
        height: pick(session.height, file.height, DEFAULT_UI_SIZE.height),
    };
    let scaling = session.scaling.or(file.scaling).unwrap_or_default();
    WindowState {
        size,
        scaling,
        system,
    }
    .with_size(size, system)
}

/// The new-instance defaults: for each system scale, in whole percent,
/// the last UI size and scaling the user set at it. A new instance opening at a system scale
/// with no entry gets the default (1312 × 668 at the monitor's default); one opening at 1.0 and
/// one at 2.0 each get their own. Kept as the `window` field of the settings file
/// ([`crate::settings`]), which the plug-in reads at an open and writes on a choice and on close:
///
/// ```json
/// "window": {
///   "100": { "width": 1400.0, "height": 800.0, "scaling": 150 },
///   "200": { "width": 1187.0, "height": 712.0, "scaling": "monitor_default" }
/// }
/// ```
///
/// Reading never fails ([`WindowFile::from_value`]): a value that is not an object is an empty
/// file; a key that is not a system percent (25 … 1600), an entry that is not an object, a
/// field of the wrong type, a size that is not a size and a scaling that is not a step percent or
/// `"monitor_default"` are missing; an unknown field is ignored.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct WindowFile {
    entries: BTreeMap<u16, Saved>,
}

/// An entry's field names.
const FIELD_WIDTH: &str = "width";
/// See [`FIELD_WIDTH`].
const FIELD_HEIGHT: &str = "height";
/// See [`FIELD_WIDTH`].
const FIELD_SCALING: &str = "scaling";

impl WindowFile {
    /// The defaults in `value` (the settings file's `window` field; the reading rules are on
    /// [`WindowFile`]).
    #[must_use]
    pub fn from_value(value: &Value) -> WindowFile {
        let side = |v: Option<&Value>| v.and_then(Value::as_f64).and_then(valid_side);
        let scaling = |v: Option<&Value>| match v? {
            Value::String(word) if word == MONITOR_DEFAULT_WORD => Some(Scaling::MonitorDefault),
            Value::Number(n) => n.as_f64().and_then(step_from_value).map(Scaling::Step),
            _ => None,
        };
        let entries = value.as_object().into_iter().flatten();
        WindowFile {
            entries: entries
                .filter_map(|(key, entry)| {
                    let system = key.parse().ok().filter(|p| SYSTEM_PERCENTS.contains(p))?;
                    let entry = entry.as_object()?;
                    let saved = Saved {
                        width: side(entry.get(FIELD_WIDTH)),
                        height: side(entry.get(FIELD_HEIGHT)),
                        scaling: scaling(entry.get(FIELD_SCALING)),
                    };
                    (saved != Saved::default()).then_some((system, saved))
                })
                .collect(),
        }
    }

    /// The defaults as the settings file's `window` field: every number finite, a missing field
    /// left out.
    #[must_use]
    pub fn to_value(&self) -> Value {
        let finite = |v: Option<f64>| v.filter(|v| v.is_finite()).map(Value::from);
        let entries = self.entries.iter().map(|(&system, saved)| {
            let scaling = saved.scaling.map(|s| match s {
                Scaling::MonitorDefault => Value::from(MONITOR_DEFAULT_WORD),
                Scaling::Step(step) => Value::from(step.0),
            });
            let fields = [
                (FIELD_WIDTH, finite(saved.width)),
                (FIELD_HEIGHT, finite(saved.height)),
                (FIELD_SCALING, scaling),
            ];
            let entry = fields
                .into_iter()
                .filter_map(|(name, v)| Some((name.to_owned(), v?)))
                .collect();
            (system.to_string(), Value::Object(entry))
        });
        Value::Object(entries.collect())
    }

    /// Records `state` as the default for its system scale (the key only: the scale itself is
    /// never saved), replacing that scale's entry and no other.
    pub fn record(&mut self, state: &WindowState) {
        let saved = Saved {
            width: valid_side(state.size.width),
            height: valid_side(state.size.height),
            scaling: Some(state.scaling),
        };
        self.entries.insert(state.system.percent(), saved);
    }

    /// What the file holds for a window opening at `system`: its own entry, else nothing.
    #[must_use]
    pub fn saved(&self, system: SystemScale) -> Saved {
        self.entries
            .get(&system.percent())
            .copied()
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
