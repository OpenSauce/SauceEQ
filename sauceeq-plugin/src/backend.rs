//! `PluginBackend`: the UI's [`ParamBackend`] over the host parameters.
//!
//! - **UI → host.** Every [`ParamBackend::begin_edit`] / [`ParamBackend::set`]
//!   / [`ParamBackend::end_edit`] on a host parameter becomes
//!   `begin_set_parameter` / `set_parameter` / `end_set_parameter` on the
//!   editor's [`GuiContext`]. Plain values are converted to the host
//!   values: Hz → log2(Hz), Q → v (`units::q::q_to_normalized`),
//!   shape → menu index, slope → its continuous list index (`slope_index`),
//!   output −∞ → `OUTPUT_GAIN_MIN_DB`. The
//!   UI's raw value is written, never `SauceEqParams::band`'s rounded
//!   read-back. Depth, Phase Invert and Auto
//!   Gain are host parameters too: Depth's plain
//!   value is the factor itself (1.0 = 100 %).
//! - **Non-host UI state** (metering, analyzer settings, display range,
//!   piano, the Help menu's switches) lives in the `#[persist = "ui"]` map
//!   `SauceEqParams::ui_state`,
//!   so project reload restores it. Its edits never reach the host and need
//!   no gesture. Older projects may also hold "gain_scale",
//!   "auto_gain" and "phase_invert" there: those keys are ignored.
//! - **Solo** is neither: it lives in
//!   the unsaved atomic `SauceEqParams::solo`, one band at a time (the
//!   latest `true` wins; a `false` clears only the band it names). A
//!   backend dropped while its solo is on clears it, so an editor closed
//!   with the button held cannot leave the solo stuck. Old projects'
//!   `band_solo_<n>` keys are ignored.
//! - **The A/B pair** lives in the unsaved
//!   field `SauceEqParams::ab`: the live slot's letter and the other slot's
//!   content, written and read by the UI only. The instance keeps it across
//!   editor closes; a session save does not hold it, and a host state load
//!   (the live slot's parameters) leaves it alone. Nothing else writes it, so
//!   [`PluginBackend::poll_host`] does not watch it.
//! - **The Gain-Q switch** is kept
//!   the same way, in the unsaved atomic `SauceEqParams::gain_q`: off in a new
//!   instance, kept across editor closes, held by no session save and left
//!   alone by a host state load; the audio thread never reads it.
//! - **Host → UI.** nice-plug-iced 0.5 answers the wrapper's
//!   `param_value_changed` / `param_modulation_changed` / `state_changed` with
//!   `PollSubNotifier::notify()` and does not pass the id on
//!   (`nice-plug-iced-0.5.0/src/editor.rs:267-277`); iced_baseview turns the
//!   flag into an `iced::poll_events()` event. The audio thread raises the
//!   same flag for analyzer frames, so a poll event says only "something may
//!   have changed". The editor calls [`PluginBackend::poll_host`] on each one;
//!   it compares every host parameter with the last value it saw or wrote
//!   ([`HostWatch`]) and the UI map with its last copy, and bumps
//!   [`ParamBackend::generation`] only on a real difference.
//! - **Echoes.** CLAP applies a GUI edit at the end of the next process
//!   cycle (`nice-plug-0.4.2/src/wrapper/clap/context.rs:562`), VST3 through
//!   the host while processing, so right after a UI write the parameter
//!   still holds an older value. A re-read then would snap a dragged band
//!   back. A parameter inside an open gesture is therefore never reported,
//!   and after the UI's last write the watch waits up to [`CONFIRM_POLLS`]
//!   polls for the host to confirm it before reporting a different value.
//! - **Sets**. A begin while no gesture is open starts a
//!   bracketed set; each UI write that changes the value belongs to the
//!   newest set (one of the value already held proves nothing when echoed).
//!   [`HostWatch`] resolves each such write once — confirmed by the host's
//!   echo, or timed out (the host's own value adopted) — and reports a set's
//!   outcome over the writes still counted for it
//!   ([`ParamBackend::set_outcome`]), so the app can take back an A/B switch
//!   the host never applied. A write still unechoed under a gesture begun
//!   after its set (a knob pressed after a switch, held or since released)
//!   does not keep the set waiting once its other writes resolved
//!   ([`HostWatch::outcome`]). Until a write is resolved
//!   [`ParamBackend::writes_pending`] is true and the UI owns the parameter.
//!
//! - **The window**. The instance's [`WindowModel`] holds the size and scaling; the backend is its UI
//!   face ([`ParamBackend::window_state`], [`ParamBackend::choose_step`],
//!   [`ParamBackend::choose_size`], [`ParamBackend::monitor_size`]) and keeps two saved forms of
//!   it:
//!   - the **session keys** `window_w`, `window_h`, `window_scaling` in the `ui` map, written on
//!     the window thread whenever the state differs from what was last written
//!     ([`PluginBackend::window_changed`], called after every editor update, and on close),
//!     finite values only, and into the copy seen too, so they never bump the generation;
//!   - the **new-instance default** for the system scale (the settings file,
//!     `sauceeq_ui::settings`): written on a choice; for an edge drag, once the size or scaling
//!     has differed from the default last taken and stayed the same for [`DRAG_SETTLE`] (one
//!     write per drag, not one per frame), and on close when it changed after that.
//!     A write that fails is dropped: nothing is shown and
//!     the defaults stay in use.
//!
//!   A choice resizes the window (a size through the window's resize request, a step through the
//!   editor's zoom, which iced_baseview draws at once in the frame it has) and asks the host
//!   itself for the chosen physical size ([`WindowModel::ask_host`]: a host
//!   that embeds the window in a parent which redirects the window's own resize, Ardour's
//!   GtkSocket, never sees baseview's request). The host's answer comes back as a `Resized` at
//!   the new size, which the model takes as it comes. When none has brought the window to the
//!   requested size within the host's round trip ([`CHOICE_WAIT`]) after the choice, the window
//!   kept its size: the model takes that size at the chosen scaling.
//!
//! Runs on the UI thread only (never in `process`); the locks are
//! uncontended and the allocations (UI map keys) happen at construction and
//! on non-host edits.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::params::InternalParamMut;
use nice_plug::prelude::{BoolParam, FloatParam, IntParam, Param};
use nice_plug_iced::IcedNiceContext;
use sauceeq_dsp::band::{
    BandId, BandParams, MAX_BANDS, SLOPE_STEP_TOLERANCE, Shape, Slope, slope_from_index,
    slope_index,
};
use sauceeq_dsp::units::q;
use sauceeq_ui::backend::params::BandDynamics;
use sauceeq_ui::backend::{
    AbSlots, AnalyzerParam, BandParam, DisplaySwitch, DisplaySwitches, DynamicsLive, EqSnapshot,
    OutputParam, ParamBackend, ParamId, ParamValue, PendingSwitch, PresetNamePort, SetOutcome,
};
use sauceeq_ui::preset::Preset;
use sauceeq_ui::settings::SettingsFile;
use sauceeq_ui::window::{DEFAULT_UI_SIZE, PhysicalSize, Scaling, UiSize, WindowState};

use crate::dynamics_live::DynamicsSlots;
use crate::meter::MeterPeaks;
use crate::params::{OUTPUT_GAIN_MIN_DB, SauceEqParams};
use crate::window_editor::WindowModel;

/// How long a choice waits for the window to reach the requested size before the model takes
/// the size the window kept (module docs "The window"): the host's round trip — the window
/// thread wakes the host's main thread, which asks the host (VST3: posted to the host's run loop
/// before `resizeView`), whose answer resizes the window. SauceEQ's own value:
/// long enough that a busy host GUI loop
/// still answers inside it; nothing visible waits on it (iced_baseview draws the step at once),
/// it decides only which size a refusal records. Also how long an ask stays in flight for the
/// echo guard (`crate::window_editor`).
pub const CHOICE_WAIT: Duration = Duration::from_millis(250);
const _: () = assert!(CHOICE_WAIT.as_millis() == 250);
const _: () = assert!(CHOICE_WAIT.as_millis() <= 250);
const _: () = assert!(CHOICE_WAIT.as_nanos() < DRAG_SETTLE.as_nanos());

/// How long the window's size or scaling must stay the same, once it differs from the default
/// last taken (an edge drag), before it becomes the new-instance default with the window still
/// open (module docs "The window"). SauceEQ's own value:
/// long enough that a drag in progress writes nothing, short enough that a new instance
/// opened right after the drag gets its size.
pub const DRAG_SETTLE: Duration = Duration::from_millis(500);
const _: () = assert!(DRAG_SETTLE.as_millis() == 500);

/// How long the dynamic bands' published values may go without a new publication before
/// [`ParamBackend::dynamics_live`] reads every band as `None` (the host stopped calling
/// `process` without deactivating: nothing moves any more). SauceEQ's own value: longer than
/// the longest block a host sends (8192 frames at 22.05 kHz, 372 ms), short enough that a
/// stopped display clears at once to the eye.
pub const DYNAMICS_STALE: Duration = Duration::from_millis(500);
const _: () = assert!(DYNAMICS_STALE.as_millis() == 500);

/// The open window as the backend drives it: the editor's context, a fake in tests.
pub trait WindowPort: Send + Sync {
    /// The window's size now in physical px (its last `Resized`).
    fn physical(&self) -> PhysicalSize;
    /// Asks the window for `size` UI units at its zoom (it asks the host in turn).
    fn request_size(&self, size: UiSize);
}

impl WindowPort for IcedNiceContext {
    fn physical(&self) -> PhysicalSize {
        let size = self.window_size().physical;
        PhysicalSize {
            width: f64::from(size.width),
            height: f64::from(size.height),
        }
    }

    fn request_size(&self, size: UiSize) {
        // iced_baseview takes the size in UI units and multiplies it by the zoom
        // (`shell/window.rs` `drain_window_commands`).
        self.request_window_resize(LogicalSize::new(size.width as f32, size.height as f32));
    }
}

/// The monitor query (`crate::screen::usable_area`'s signature): the parent window's monitor's
/// usable size in physical px.
pub type MonitorQuery = fn(Option<u32>) -> Option<(u32, u32)>;

/// What the backend last did with the window's saved forms (module docs "The window").
#[derive(Debug, Default)]
struct WindowKept {
    /// The session keys last written to the `ui` map.
    keys: Option<[(&'static str, f64); 3]>,
    /// The state the new-instance default was last taken from, or the state at the open: a close
    /// records the default only when the size or scaling differs from it.
    recorded: Option<WindowState>,
    /// A choice still waiting for the window: the physical size asked for, and when.
    choice: Option<(PhysicalSize, Instant)>,
    /// A state that differs from `recorded` (an edge drag), and when it was first seen: it
    /// becomes the default once unchanged for [`DRAG_SETTLE`].
    drag: Option<(WindowState, Instant)>,
}

/// The size or scaling differs: what makes a state a new default (a system scale of its own
/// is another entry, not a change).
fn differs(a: &WindowState, b: &WindowState) -> bool {
    a.size() != b.size() || a.scaling() != b.scaling()
}

/// Two physical sizes are the same window: within half a px per side (the window has whole px,
/// the model's size does not).
fn same_px(a: PhysicalSize, b: PhysicalSize) -> bool {
    (a.width - b.width).abs() <= 0.5 && (a.height - b.height).abs() <= 0.5
}

/// Host parameters per band slot (Used, Enabled, Frequency, Gain, Q, Shape, Slope, then
/// Dynamic, Auto, Range, Threshold, Attack, Release, Detector Free, Low, High, Sidechain).
const BAND_HOST_PARAMS: usize = 17;
/// Watch slot of `output_gain`; band slot `i` param `k` is `i * 17 + k`.
const OUTPUT_GAIN_SLOT: usize = MAX_BANDS * BAND_HOST_PARAMS;
/// Watch slot of `bypass`.
const BYPASS_SLOT: usize = OUTPUT_GAIN_SLOT + 1;
/// Watch slot of `gain_scale`.
const GAIN_SCALE_SLOT: usize = BYPASS_SLOT + 1;
/// Watch slot of `phase_invert`.
const PHASE_INVERT_SLOT: usize = GAIN_SCALE_SLOT + 1;
/// Watch slot of `auto_gain`.
const AUTO_GAIN_SLOT: usize = PHASE_INVERT_SLOT + 1;
/// Number of watched host parameters (24 × 17 + output gain, bypass, gain
/// scale, phase invert, auto gain): every host parameter.
const HOST_PARAM_COUNT: usize = AUTO_GAIN_SLOT + 1;
const _: () = assert!(HOST_PARAM_COUNT == 413);

/// Polls (1/64 s each) an unconfirmed UI write waits for the host to apply
/// it before a different host value is reported: 125 ms covers a process
/// cycle at any buffer size a host uses. SauceEQ's own value; there is no
/// outside equivalent to measure.
const CONFIRM_POLLS: u8 = 8;
const _: () = assert!(CONFIRM_POLLS == 8);

/// What became of the UI's last write to a watched host parameter (module docs "Sets").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Write {
    /// The UI never wrote it.
    Unwritten,
    /// Neither confirmed nor timed out yet.
    Awaiting,
    /// The host's echo matched it.
    Confirmed,
    /// The echo timeout passed with another host value, which was adopted.
    TimedOut,
}

/// One watched host parameter.
#[derive(Clone, Copy, Debug)]
struct Watched {
    /// Normalised value last seen from the host or last written by the UI.
    seen: f32,
    /// A UI gesture is open on it.
    open: bool,
    /// Polls left to wait for the host to confirm the UI's last write.
    unconfirmed: u8,
    /// What became of the UI's last write that changed the value: [`Write::Awaiting`] from
    /// [`HostWatch::wrote`] until [`HostWatch::poll`] confirms it or adopts the host's value —
    /// one poll longer than `unconfirmed` counts (the poll after it reached 0 adopts). A write
    /// of the value already held changes nothing at the host, so it is not counted here: the
    /// host's "echo" of it would confirm a write it never applied.
    write: Write,
    /// The set the counted write belongs to (0: none).
    set: u64,
    /// A gesture of a newer set was begun on it while its write still awaited the host (a knob
    /// pressed after a switch): [`HostWatch::outcome`] treats that write as held, open or
    /// released, until a new write is counted.
    held: bool,
}

/// Host-change detector over the 413 host parameters' normalised values
/// (module docs "Host → UI", "Echoes"). Pure: the values come in as a
/// closure, so it is tested without a host.
#[derive(Debug)]
struct HostWatch {
    slots: [Watched; HOST_PARAM_COUNT],
    /// Serial of the newest bracketed set (0: none begun).
    newest: u64,
}

impl HostWatch {
    fn new(current: impl Fn(usize) -> f32) -> Self {
        Self {
            slots: std::array::from_fn(|i| Watched {
                seen: current(i),
                open: false,
                unconfirmed: 0,
                write: Write::Unwritten,
                set: 0,
                held: false,
            }),
            newest: 0,
        }
    }

    /// Opens a gesture, starting a new set if no gesture is open (module docs
    /// "Sets"). Returns `true` if one was already open on `slot` (its end was
    /// lost): that stale gesture is dropped and this one replaces it, so the
    /// next end closes the slot either way.
    fn begin(&mut self, slot: usize) -> bool {
        if slot < HOST_PARAM_COUNT && !self.slots.iter().any(|w| w.open) {
            self.newest += 1;
        }
        let newest = self.newest;
        self.slots.get_mut(slot).is_some_and(|w| {
            if w.write == Write::Awaiting && w.set < newest {
                w.held = true;
            }
            std::mem::replace(&mut w.open, true)
        })
    }

    /// The UI wrote `canonical`: the normalised value the host will hold once
    /// it applies the write (`preview_normalized(preview_plain(n))`,
    /// nice-plug-core `float.rs:230`), so the exact echo confirms it.
    /// A write that changes the value (or follows one still awaiting the
    /// host) is counted for the newest set ([`Watched::write`]).
    fn wrote(&mut self, slot: usize, canonical: f32) {
        if let Some(w) = self.slots.get_mut(slot) {
            if canonical.to_bits() != w.seen.to_bits() || w.write == Write::Awaiting {
                w.write = Write::Awaiting;
                w.set = self.newest;
                w.held = false;
            }
            w.seen = canonical;
            w.unconfirmed = CONFIRM_POLLS;
        }
    }

    fn end(&mut self, slot: usize) {
        if let Some(w) = self.slots.get_mut(slot) {
            w.open = false;
        }
    }

    /// The UI's own normalised value while the UI owns the slot (gesture
    /// open, or its last write neither confirmed nor timed out); `None`
    /// otherwise. So a re-read in the poll between `unconfirmed` reaching 0
    /// and the adoption still gives the UI's value, and a switch's outcome is
    /// known before the live slot can show the host's.
    fn owned(&self, slot: usize) -> Option<f32> {
        self.slots
            .get(slot)
            .filter(|w| w.open || w.unconfirmed > 0 || w.write == Write::Awaiting)
            .map(|w| w.seen)
    }

    /// `true` if the host changed any parameter behind the UI's back.
    fn poll(&mut self, current: impl Fn(usize) -> f32) -> bool {
        let mut changed = false;
        for (i, w) in self.slots.iter_mut().enumerate() {
            let now = current(i);
            if now.to_bits() == w.seen.to_bits() {
                w.unconfirmed = 0;
                if w.write == Write::Awaiting {
                    w.write = Write::Confirmed;
                }
            } else if w.open {
                // The UI owns it until the gesture ends.
            } else if w.unconfirmed > 0 {
                w.unconfirmed -= 1;
            } else {
                w.seen = now;
                if w.write == Write::Awaiting {
                    w.write = Write::TimedOut;
                }
                changed = true;
            }
        }
        changed
    }

    /// Whether any UI write is still waiting for the host (`unconfirmed`, or
    /// [`Write::Awaiting`] through the adopting poll): a write of the value
    /// already held too, as it is queued at the host all the same:
    /// [`ParamBackend::writes_pending`].
    fn pending(&self) -> bool {
        (self.slots.iter()).any(|w| w.unconfirmed > 0 || w.write == Write::Awaiting)
    }

    /// The outcome of set `set` over the slots whose last write belongs to
    /// it ([`ParamBackend::set_outcome`]). A write still unechoed under an
    /// open gesture (a knob pressed and held on a parameter of a switch's
    /// set: `poll` neither counts nor adopts it) holds the set only while
    /// none of its other writes has resolved: so the set resolves at the
    /// poll that adopts its other writes, before the re-read can put the
    /// host's values beside the held one in the live slot
    /// A set of that write alone waits
    /// for the gesture's end. The same holds after the gesture's release
    /// ([`Watched::held`]): its countdown, paused while open, is behind the
    /// others'.
    fn outcome(&self, set: u64) -> SetOutcome {
        let (mut confirmed, mut timed_out, mut held) = (false, false, false);
        for w in self.slots.iter().filter(|w| set != 0 && w.set == set) {
            match w.write {
                Write::Awaiting if w.open || w.held => held = true,
                _ if w.open => return SetOutcome::Pending,
                Write::Awaiting => return SetOutcome::Pending,
                Write::Confirmed => confirmed = true,
                Write::TimedOut => timed_out = true,
                Write::Unwritten => {}
            }
        }
        match (confirmed, timed_out) {
            (false, false) if held => SetOutcome::Pending,
            (true, false) => SetOutcome::Applied,
            (true, true) => SetOutcome::Mixed,
            (false, true) => SetOutcome::Ignored,
            (false, false) => SetOutcome::Superseded,
        }
    }
}

/// A host parameter, by type.
enum HostParam<'a> {
    Float(&'a FloatParam),
    Int(&'a IntParam),
    Bool(&'a BoolParam),
}

impl HostParam<'_> {
    fn normalized(&self) -> f32 {
        match self {
            HostParam::Float(p) => p.unmodulated_normalized_value(),
            HostParam::Int(p) => p.unmodulated_normalized_value(),
            HostParam::Bool(p) => p.unmodulated_normalized_value(),
        }
    }
}

/// A host plain value, by type.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Plain {
    Float(f32),
    Int(i32),
    Bool(bool),
}

/// Watch slot of `p`, or `None` for UI-only state.
fn host_slot(p: ParamId) -> Option<usize> {
    match p {
        ParamId::Band(b, bp) => {
            let k = match bp {
                BandParam::Used => 0,
                BandParam::Enabled => 1,
                BandParam::Freq => 2,
                BandParam::Gain => 3,
                BandParam::Q => 4,
                BandParam::Shape => 5,
                BandParam::Slope => 6,
                BandParam::Dynamic => 7,
                BandParam::Auto => 8,
                BandParam::Range => 9,
                BandParam::Threshold => 10,
                BandParam::Attack => 11,
                BandParam::Release => 12,
                BandParam::DetFree => 13,
                BandParam::DetLow => 14,
                BandParam::DetHigh => 15,
                BandParam::Sidechain => 16,
                BandParam::Solo => return None,
            };
            Some(b.index() * BAND_HOST_PARAMS + k)
        }
        ParamId::Output(OutputParam::Gain) => Some(OUTPUT_GAIN_SLOT),
        ParamId::Output(OutputParam::Bypass) => Some(BYPASS_SLOT),
        ParamId::Output(OutputParam::GainScale) => Some(GAIN_SCALE_SLOT),
        ParamId::Output(OutputParam::PhaseInvert) => Some(PHASE_INVERT_SLOT),
        ParamId::Output(OutputParam::AutoGain) => Some(AUTO_GAIN_SLOT),
        _ => None,
    }
}

/// The host parameter in watch slot `slot`.
fn host_param(params: &SauceEqParams, slot: usize) -> Option<HostParam<'_>> {
    match slot {
        OUTPUT_GAIN_SLOT => return Some(HostParam::Float(&params.output_gain)),
        BYPASS_SLOT => return Some(HostParam::Bool(&params.bypass)),
        GAIN_SCALE_SLOT => return Some(HostParam::Float(&params.gain_scale)),
        PHASE_INVERT_SLOT => return Some(HostParam::Bool(&params.phase_invert)),
        AUTO_GAIN_SLOT => return Some(HostParam::Bool(&params.auto_gain)),
        _ => {}
    }
    let band = params.bands.get(slot / BAND_HOST_PARAMS)?;
    Some(match slot % BAND_HOST_PARAMS {
        0 => HostParam::Bool(&band.used),
        1 => HostParam::Bool(&band.enabled),
        2 => HostParam::Float(&band.freq),
        3 => HostParam::Float(&band.gain),
        4 => HostParam::Float(&band.q),
        5 => HostParam::Int(&band.shape),
        6 => HostParam::Float(&band.slope),
        7 => HostParam::Bool(&band.dynamic),
        8 => HostParam::Bool(&band.auto),
        9 => HostParam::Float(&band.range),
        10 => HostParam::Float(&band.threshold),
        11 => HostParam::Float(&band.attack),
        12 => HostParam::Float(&band.release),
        13 => HostParam::Bool(&band.det_free),
        14 => HostParam::Float(&band.det_low),
        15 => HostParam::Float(&band.det_high),
        _ => HostParam::Bool(&band.sidechain),
    })
}

/// The UI's plain value for host parameter `p` → the host plain value.
/// `None` for a wrong type, a non-finite number (except output −∞) or a
/// non-positive frequency. Range clamping is the parameter's own.
fn host_plain(p: ParamId, v: ParamValue) -> Option<Plain> {
    let finite = |x: f64| x.is_finite().then_some(x);
    Some(match (p, v) {
        (
            ParamId::Band(
                _,
                BandParam::Used
                | BandParam::Enabled
                | BandParam::Dynamic
                | BandParam::Auto
                | BandParam::DetFree
                | BandParam::Sidechain,
            ),
            ParamValue::Bool(x),
        )
        | (
            ParamId::Output(OutputParam::Bypass | OutputParam::PhaseInvert | OutputParam::AutoGain),
            ParamValue::Bool(x),
        ) => Plain::Bool(x),
        (ParamId::Output(OutputParam::GainScale), ParamValue::Float(scale)) => {
            Plain::Float(finite(scale)? as f32)
        }
        (
            ParamId::Band(_, BandParam::Freq | BandParam::DetLow | BandParam::DetHigh),
            ParamValue::Float(hz),
        ) => Plain::Float(finite(hz).filter(|&hz| hz > 0.0)?.log2() as f32),
        (
            ParamId::Band(
                _,
                BandParam::Gain
                | BandParam::Range
                | BandParam::Threshold
                | BandParam::Attack
                | BandParam::Release,
            ),
            ParamValue::Float(x),
        ) => Plain::Float(finite(x)? as f32),
        (ParamId::Band(_, BandParam::Q), ParamValue::Float(value)) => {
            Plain::Float(q::q_to_normalized(finite(value).filter(|&q| q > 0.0)?) as f32)
        }
        (ParamId::Band(_, BandParam::Shape), ParamValue::Shape(s)) => Plain::Int(shape_index(s)),
        (ParamId::Band(_, BandParam::Slope), ParamValue::Slope(s)) => {
            Plain::Float(host_slope_index(s)?)
        }
        (ParamId::Output(OutputParam::Gain), ParamValue::Float(db)) => {
            if db == f64::NEG_INFINITY || db <= f64::from(OUTPUT_GAIN_MIN_DB) {
                Plain::Float(OUTPUT_GAIN_MIN_DB)
            } else {
                Plain::Float(finite(db)? as f32)
            }
        }
        _ => return None,
    })
}

/// Host Shape index of `s` (`Shape::ALL` = the shape menu's order).
fn shape_index(s: Shape) -> i32 {
    let i = Shape::ALL.iter().position(|&x| x == s).unwrap_or(0);
    i32::try_from(i).unwrap_or(0)
}

/// Host Slope index of `s` ([`slope_index`]): Brickwall → 10, a dB/oct value → its own,
/// possibly in-between, index (9 dB/oct → 1.5); out of 0 … 96 clamps. `None` for a
/// non-finite slope.
fn host_slope_index(s: Slope) -> Option<f32> {
    match s {
        Slope::DbPerOct(db) if !db.is_finite() => None,
        _ => Some(slope_index(s) as f32),
    }
}

/// The dB/oct grid a read-back slope returns to: 1e-3, finer than anything the UI writes on
/// purpose (typed values and presets as typed, the gestures' 1/20 index steps of 0.3 / 0.6 / 1.2).
const SLOPE_READ_GRID: f64 = 1e-3;
/// How far a read-back slope may lie from [`SLOPE_READ_GRID`] and still return to it, in dB/oct:
/// above the f32 index trip's noise (a few index ulps × 24 dB per index ≈ 2.3e-5), below half the
/// grid and below the step tolerance, so nothing changes how it is shown or designed.
const SLOPE_READ_SNAP: f64 = 5e-5;
const _: () =
    assert!(SLOPE_READ_SNAP < SLOPE_READ_GRID / 2.0 && SLOPE_READ_SNAP < SLOPE_STEP_TOLERANCE);

/// Host Slope index → the slope the UI reads: [`slope_from_index`], with a dB/oct value within
/// [`SLOPE_READ_SNAP`] of the 1e-3 grid returned to it. A slope the UI wrote (0.3, 3.3,
/// 60.3 … come back an f32 step off unsnapped) so reads back as written, and its exact comparisons (A/B slots, a
/// preset's own state, undo) see no change that did not happen.
fn read_back_slope(index: f32) -> Slope {
    match slope_from_index(f64::from(index)) {
        Slope::DbPerOct(d) => {
            let d = f64::from(d);
            let grid = (d / SLOPE_READ_GRID).round() * SLOPE_READ_GRID;
            let d = if (d - grid).abs() < SLOPE_READ_SNAP {
                grid
            } else {
                d
            };
            Slope::DbPerOct(d as f32)
        }
        brickwall => brickwall,
    }
}

/// Host Shape index → shape (out-of-range indices clamp to the ends).
fn shape_at(i: i32) -> Shape {
    let last = Shape::ALL.len() - 1;
    Shape::ALL[usize::try_from(i).unwrap_or(0).min(last)]
}

/// Stable key of a UI-only id in `SauceEqParams::ui_state`; `None` for host
/// parameters and for Solo (not saved, module docs). Saved projects key on
/// these strings.
pub(crate) fn ui_key(p: ParamId) -> Option<String> {
    let key = match p {
        ParamId::Band(..) => return None,
        ParamId::Output(op) => match op {
            OutputParam::Metering => "metering",
            OutputParam::Gain
            | OutputParam::Bypass
            | OutputParam::GainScale
            | OutputParam::AutoGain
            | OutputParam::PhaseInvert => return None,
        },
        ParamId::Analyzer(ap) => match ap {
            AnalyzerParam::Pre => "analyzer_pre",
            AnalyzerParam::Post => "analyzer_post",
            AnalyzerParam::Range => "analyzer_range",
            AnalyzerParam::Resolution => "analyzer_resolution",
            AnalyzerParam::Speed => "analyzer_speed",
            AnalyzerParam::Tilt => "analyzer_tilt",
            AnalyzerParam::Freeze => "analyzer_freeze",
        },
        ParamId::DisplayRange => "display_range",
        ParamId::PianoDisplay => "piano_display",
    };
    Some(key.to_owned())
}

/// Stable key of a Help-menu switch in `SauceEqParams::ui_state`: 1 on,
/// 0 off; a missing key reads as on.
pub(crate) const fn switch_key(s: DisplaySwitch) -> &'static str {
    match s {
        DisplaySwitch::AutoRange => "switch_auto_range",
        DisplaySwitch::Previews => "switch_previews",
        DisplaySwitch::ParamBox => "switch_param_box",
        DisplaySwitch::Hints => "switch_hints",
        DisplaySwitch::Readout => "switch_readout",
    }
}

/// A UI-only value as stored in the map: bools 0/1, indices as numbers,
/// floats as is (finite only; `EqSnapshot::set` has rejected the rest).
pub(crate) fn encode(v: ParamValue) -> Option<f64> {
    match v {
        ParamValue::Bool(x) => Some(if x { 1.0 } else { 0.0 }),
        ParamValue::Int(i) => Some(f64::from(i)),
        ParamValue::Float(x) => x.is_finite().then_some(x),
        ParamValue::Shape(_) | ParamValue::Slope(_) => None,
    }
}

/// A stored number back into the value type `template` has.
pub(crate) fn decode(template: ParamValue, x: f64) -> Option<ParamValue> {
    match template {
        ParamValue::Bool(_) => Some(ParamValue::Bool(x != 0.0)),
        ParamValue::Int(_) => Some(ParamValue::Int(x as i32)),
        ParamValue::Float(_) => Some(ParamValue::Float(x)),
        ParamValue::Shape(_) | ParamValue::Slope(_) => None,
    }
}

/// `param`'s unmodulated plain value, or the UI's own value while the UI
/// owns watch slot `slot` (gesture open or write unconfirmed): a re-read
/// triggered by another parameter must not snap the UI's edit back.
fn plain_of<P: Param>(watch: &HostWatch, slot: usize, param: &P) -> P::Plain {
    watch.owned(slot).map_or_else(
        || param.unmodulated_plain_value(),
        |n| param.preview_plain(n),
    )
}

/// The normalised value the host holds after applying a UI write of
/// `plain`: `set_parameter` sends `preview_normalized(plain)`, and the
/// wrapper stores `preview_normalized(preview_plain(n))` (nice-plug-core
/// `float.rs:230`), which differs by 1 ulp for some frequencies.
fn canonical<P: Param>(param: &P, plain: P::Plain) -> f32 {
    param.preview_normalized(param.preview_plain(param.preview_normalized(plain)))
}

/// Sets `params`' sound parameters to `preset`, for a new instance starting from the default
/// preset: every band slot and the output's gain, Depth, Phase Invert and Auto Gain take the
/// value a load from the editor would leave in the host ([`canonical`]: clamped to the range,
/// snapped to the step). Bypass and the UI-only state are not a preset's and stay. Only the
/// current values change: each parameter's default — what the host is told the default is —
/// stays the parameter's own, and no parameter has a change callback to fire. Runs at
/// construction, on the thread that builds the instance (the host's main thread), before the
/// wrapper exists; never on the audio thread.
pub(crate) fn start_from(params: &SauceEqParams, preset: &Preset) {
    let mut snapshot = EqSnapshot::default();
    preset.apply(&mut snapshot);
    for p in ParamId::all() {
        if p == ParamId::Output(OutputParam::Bypass) {
            continue;
        }
        let Some(param) = host_slot(p).and_then(|slot| host_param(params, slot)) else {
            continue;
        };
        match (param, host_plain(p, snapshot.get(p))) {
            (HostParam::Float(param), Some(Plain::Float(x))) => set_at_start(param, x),
            (HostParam::Int(param), Some(Plain::Int(i))) => set_at_start(param, i),
            (HostParam::Bool(param), Some(Plain::Bool(b))) => set_at_start(param, b),
            _ => {}
        }
    }
}

/// `param`'s current value set to `plain` as the host would store it ([`start_from`]).
fn set_at_start<P: InternalParamMut>(param: &P, plain: P::Plain) {
    let plain = param.preview_plain(param.preview_normalized(plain));
    // SAFETY: nice-plug reserves its setters for the wrapper because a value set behind the
    // host's back leaves the host out of step. Here no wrapper and no host exists yet: the
    // parameters are being built for an instance the host has not read a value from. The setter
    // stores atomics only; there is no smoother to keep in step (`initialize` / `reset` settle
    // everything derived from the values).
    let _changed = unsafe { param._internal_set_plain_value(plain) };
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // The guarded data are plain values, consistent after any panic.
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The plugin's [`ParamBackend`] (module docs).
pub struct PluginBackend {
    params: Arc<SauceEqParams>,
    gui: GuiContext,
    /// The editor window; `None` in tests unless a fake is given.
    window: Option<Box<dyn WindowPort>>,
    /// The instance's window model (one of its own until the editor gives the instance's).
    model: Arc<WindowModel>,
    /// The settings file the new-instance defaults go to; `None`: nothing is written (tests,
    /// no `$HOME`).
    settings: Option<SettingsFile>,
    /// [`ParamBackend::monitor_size`]'s query; none (unknown) until the editor gives the X11 one.
    monitor: MonitorQuery,
    /// The saved forms' bookkeeping (module docs "The window").
    window_kept: Mutex<WindowKept>,
    generation: AtomicU64,
    watch: Mutex<HostWatch>,
    /// Last copy of `params.ui_state` the UI saw or wrote.
    ui_seen: Mutex<BTreeMap<String, f64>>,
    /// Last `params.preset_name` the UI saw or wrote: a session restore
    /// that changes only the name still bumps the generation.
    preset_seen: Mutex<Option<String>>,
    /// Every UI-only id with its map key, built once.
    ui_keys: Vec<(ParamId, String)>,
    /// The `SauceEqParams::solo` value this backend wrote and has not
    /// released (0 = none); cleared from `solo` on drop if still there.
    solo_written: AtomicU8,
    /// The `SauceEqParams::slope_drags` bits this backend set (#40); cleared on drop.
    drags_written: AtomicU32,
    /// The output meter's peak slots; `None` in tests: no audio, zeros.
    meter: Option<Arc<MeterPeaks>>,
    /// The dynamic bands' live values; `None` in tests: no audio, every band `None`.
    dynamics: Option<Arc<DynamicsSlots>>,
    /// The slots' sequence number this backend last saw change, and when (the stale rule,
    /// [`DYNAMICS_STALE`]); UI thread only, so the lock is never contended.
    dynamics_seen: Mutex<Option<(u64, Instant)>>,
}

/// The instance's [`PresetNamePort`]: `params.preset_name` alone, never the window's backend, so
/// a preset save returning after the editor closed sets the session's name from the save
/// worker's thread while the backend's close-time work (`Drop for PluginBackend`) has already
/// run on the UI thread. The audio thread never takes `preset_name`. An editor open meanwhile
/// sees the write as a name changed behind it ([`PluginBackend::poll_host`]; its `preset_seen`
/// is not touched).
struct NamePort {
    params: Arc<SauceEqParams>,
}

impl PresetNamePort for NamePort {
    fn preset_name(&self) -> Option<String> {
        lock(&self.params.preset_name).clone()
    }

    fn set_preset_name(&self, name: Option<&str>) {
        *lock(&self.params.preset_name) = name.map(str::to_owned);
    }
}

impl PluginBackend {
    /// Solo of band `band` (0-based) on or off (module docs "Solo"). The
    /// atomics carry no other data, so `Relaxed` is enough.
    fn set_solo(&self, band: usize, on: bool) {
        let Ok(value) = u8::try_from(band + 1) else {
            return;
        };
        if on {
            self.params.solo.store(value, Ordering::Relaxed);
            self.solo_written.store(value, Ordering::Relaxed);
        } else {
            let release = |a: &AtomicU8| {
                let _ = a.compare_exchange(value, 0, Ordering::Relaxed, Ordering::Relaxed);
            };
            release(&self.params.solo);
            release(&self.solo_written);
        }
    }
}

impl Drop for PluginBackend {
    /// Clears a solo this backend set and still holds; leaves one another
    /// editor set. The window closes with the backend (module docs "The window"): its session
    /// keys are written a last time and, when the size or scaling changed since the open, the
    /// last choice or the last settled drag, the state becomes the new-instance default.
    fn drop(&mut self) {
        // `recorded` is set from the open on: a backend never given the instance's model (a
        // test's) leaves the window's saved forms alone.
        let recorded = lock(&self.window_kept).recorded;
        if let Some(recorded) = recorded {
            let state = self.model.state();
            self.write_session_keys(&state);
            if differs(&recorded, &state) {
                self.record_default(&state);
            }
        }
        // A slope drag whose end never came (the editor closed mid-drag) is over.
        let drags = self.drags_written.swap(0, Ordering::Relaxed);
        self.params.slope_drags.fetch_and(!drags, Ordering::Relaxed);
        let written = self.solo_written.load(Ordering::Relaxed);
        if written != 0 {
            let _ =
                self.params
                    .solo
                    .compare_exchange(written, 0, Ordering::Relaxed, Ordering::Relaxed);
        }
    }
}

impl PluginBackend {
    /// A backend over `params` writing through `gui`, generation 0.
    #[must_use]
    pub fn new(params: Arc<SauceEqParams>, gui: GuiContext) -> Self {
        let watch =
            HostWatch::new(|slot| host_param(&params, slot).map_or(0.0, |p| p.normalized()));
        let ui_seen = lock(&params.ui_state).clone();
        let preset_seen = lock(&params.preset_name).clone();
        let ui_keys = ParamId::all()
            .into_iter()
            .filter_map(|p| ui_key(p).map(|k| (p, k)))
            .collect();
        Self {
            params,
            gui,
            window: None,
            model: Arc::new(WindowModel::new(DEFAULT_UI_SIZE)),
            settings: None,
            monitor: |_| None,
            window_kept: Mutex::default(),
            generation: AtomicU64::new(0),
            watch: Mutex::new(watch),
            ui_seen: Mutex::new(ui_seen),
            preset_seen: Mutex::new(preset_seen),
            ui_keys,
            solo_written: AtomicU8::new(0),
            drags_written: AtomicU32::new(0),
            meter: None,
            dynamics: None,
            dynamics_seen: Mutex::new(None),
        }
    }

    /// Attaches the editor window (its size, resize requests).
    #[must_use]
    pub fn with_window(self, ctx: IcedNiceContext) -> Self {
        self.with_window_port(Box::new(ctx))
    }

    /// Attaches a window (the editor's context, or a test's fake).
    #[must_use]
    pub fn with_window_port(mut self, port: Box<dyn WindowPort>) -> Self {
        self.window = Some(port);
        self
    }

    /// Attaches the instance's window model and the settings file its new-instance defaults go to
    /// (module docs "The window"). The model's state now is the open's: a close records a default
    /// only when the size or scaling has changed from it.
    #[must_use]
    pub fn with_window_model(
        mut self,
        model: Arc<WindowModel>,
        settings: Option<SettingsFile>,
    ) -> Self {
        let opened = model.state();
        self.model = model;
        self.settings = settings;
        lock(&self.window_kept).recorded = Some(opened);
        self
    }

    /// The open has told the model its real system scale and size (`editor::window_opened`):
    /// that state, not the one [`Self::with_window_model`] saw, is what a close compares with, so
    /// a size the open itself changed is never recorded as a default.
    pub fn window_open_settled(&self) {
        let mut kept = lock(&self.window_kept);
        if kept.recorded.is_some() {
            kept.recorded = Some(self.model.state());
        }
    }

    /// Attaches the monitor query [`ParamBackend::monitor_size`] asks (`crate::screen`).
    #[must_use]
    pub fn with_monitor_query(mut self, query: MonitorQuery) -> Self {
        self.monitor = query;
        self
    }

    /// The window model changed or may have (the editor calls it after every update, on the
    /// window thread): a choice the window has not followed within [`CHOICE_WAIT`] is settled,
    /// the session keys are written if they differ from the last written, and a drag that has
    /// settled becomes the new-instance default ([`DRAG_SETTLE`]).
    pub fn window_changed(&self) {
        self.window_changed_at(Instant::now());
    }

    /// A window change still waits on the clock: a drag not yet settled ([`DRAG_SETTLE`]) or a
    /// choice the window has not followed yet ([`CHOICE_WAIT`]). While it is true the editor
    /// subscribes to frame ticks, so the settle runs with the host idle — no `process`, no input
    /// One update after the settle it is false again.
    pub fn settle_pending(&self) -> bool {
        let kept = lock(&self.window_kept);
        kept.drag.is_some() || (kept.choice.is_some() && self.window.is_some())
    }

    fn window_changed_at(&self, now: Instant) {
        self.settle_choice(now);
        let state = self.model.state();
        self.write_session_keys(&state);
        self.settle_drag(&state, now);
    }

    /// `state` (the model's now) differs from the default last taken and has stayed the same for
    /// [`DRAG_SETTLE`] since it was first seen: it becomes the default. Nothing while a choice
    /// still waits for the window ([`Self::settle_choice`] records what the window kept), and
    /// nothing for a backend never given the instance's model.
    fn settle_drag(&self, state: &WindowState, now: Instant) {
        {
            let mut kept = lock(&self.window_kept);
            let Some(recorded) = kept.recorded else {
                return;
            };
            if kept.choice.is_some() || !differs(&recorded, state) {
                kept.drag = None;
                return;
            }
            match kept.drag {
                Some((seen, since))
                    if !differs(&seen, state)
                        && now.saturating_duration_since(since) >= DRAG_SETTLE => {}
                Some((seen, _)) if !differs(&seen, state) => return,
                _ => {
                    kept.drag = Some((*state, now));
                    return;
                }
            }
        }
        self.record_default(state);
    }

    /// A choice older than [`CHOICE_WAIT`] whose size the window does not have: the window kept
    /// its size, which the model takes at the chosen scaling (module docs "The window").
    fn settle_choice(&self, now: Instant) {
        let Some(port) = &self.window else {
            return;
        };
        let asked = {
            let mut kept = lock(&self.window_kept);
            match kept.choice {
                Some((asked, at)) if now.saturating_duration_since(at) >= CHOICE_WAIT => {
                    kept.choice = None;
                    asked
                }
                _ => return,
            }
        };
        let actual = port.physical();
        if !same_px(actual, asked) {
            let state = self.model.window_kept(actual);
            self.write_session_keys(&state);
            self.record_default(&state);
        }
    }

    /// The three session keys of `state` into the `ui` map and the copy seen (`poll_host`'s lock
    /// order: the map, then the copy), when they differ from the last written. Finite values
    /// only (review condition 5: one NaN in the map loses every saved UI value); the state holds
    /// no other, so the check never skips a real size.
    fn write_session_keys(&self, state: &WindowState) {
        let values = state.session_values();
        if values.iter().any(|(_, v)| !v.is_finite()) {
            return;
        }
        let mut kept = lock(&self.window_kept);
        if kept.keys == Some(values) {
            return;
        }
        let (mut ui, mut seen) = (lock(&self.params.ui_state), lock(&self.ui_seen));
        for (key, v) in values {
            ui.insert(key.to_owned(), v);
            seen.insert(key.to_owned(), v);
        }
        kept.keys = Some(values);
    }

    /// `state` as the new-instance default for its system scale, in the settings file (a write
    /// error is dropped: nothing is shown, the defaults stay in use). Runs on the editor's UI
    /// thread, no lock of this backend held: `update` takes the settings file's write lock
    /// Shared with the kept mode's writes, so neither overwrites the other.
    fn record_default(&self, state: &WindowState) {
        if let Some(file) = &self.settings {
            let _ = file.update(|settings| settings.window.record(state));
        }
        let mut kept = lock(&self.window_kept);
        kept.recorded = Some(*state);
        kept.drag = None;
    }

    /// After a choice took `state`: the session keys, the default, the wait for the window, and
    /// the ask to the host for its physical size (only here, on a
    /// user's step or size choice; nothing when no window with a host route is open).
    fn chosen(&self, state: &WindowState) {
        self.write_session_keys(state);
        self.record_default(state);
        if self.window.is_some() {
            lock(&self.window_kept).choice = Some((state.physical_size(), Instant::now()));
        }
        self.model.ask_host(state);
    }

    /// Attaches the output meter's peak slots the audio thread fills.
    #[must_use]
    pub fn with_meter(mut self, meter: Arc<MeterPeaks>) -> Self {
        self.meter = Some(meter);
        self
    }

    /// Attaches the dynamic bands' live-value slots the audio thread fills.
    #[must_use]
    pub fn with_dynamics(mut self, dynamics: Arc<DynamicsSlots>) -> Self {
        self.dynamics = Some(dynamics);
        self
    }

    /// [`ParamBackend::dynamics_live`] at the UI clock's `now`: the published values, or `None`
    /// for every band once the slots' sequence number has stood still for [`DYNAMICS_STALE`]
    /// (counted from the first read that saw its current value). A new publication shows the
    /// values again at once.
    fn dynamics_live_at(&self, band: BandId, now: Instant) -> Option<DynamicsLive> {
        let slots = self.dynamics.as_ref()?;
        let seq = slots.sequence();
        {
            let mut seen = lock(&self.dynamics_seen);
            match *seen {
                Some((s, at)) if s == seq => {
                    if now.saturating_duration_since(at) >= DYNAMICS_STALE {
                        return None;
                    }
                }
                _ => *seen = Some((seq, now)),
            }
        }
        slots.read(band.index())
    }

    /// Called on every host poll event: bumps the generation if a host
    /// parameter or the persisted UI state changed behind the UI's back.
    /// Returns whether it did.
    pub fn poll_host(&self) -> bool {
        let params = &self.params;
        let mut changed =
            lock(&self.watch).poll(|slot| host_param(params, slot).map_or(0.0, |p| p.normalized()));
        let ui = lock(&params.ui_state);
        let mut seen = lock(&self.ui_seen);
        if *ui != *seen {
            seen.clone_from(&ui);
            changed = true;
        }
        let preset = lock(&params.preset_name);
        let mut preset_seen = lock(&self.preset_seen);
        if *preset != *preset_seen {
            preset_seen.clone_from(&preset);
            changed = true;
        }
        if changed {
            self.generation.fetch_add(1, Ordering::AcqRel);
        }
        changed
    }
}

impl ParamBackend for PluginBackend {
    fn read_all(&self) -> EqSnapshot {
        let params = &self.params;
        let mut snap = EqSnapshot::default();
        let solo = usize::from(params.solo.load(Ordering::Relaxed));
        let watch = lock(&self.watch);
        let slots = snap.bands.iter_mut().zip(snap.dynamics.iter_mut());
        for (i, ((slot, dynamics), set)) in slots.zip(&params.bands).enumerate() {
            let at = i * BAND_HOST_PARAMS;
            // Corners raw log2 → Hz, as the frequency (no 6-digit rounding).
            *dynamics = BandDynamics {
                on: plain_of(&watch, at + 7, &set.dynamic),
                auto: plain_of(&watch, at + 8, &set.auto),
                range_db: f64::from(plain_of(&watch, at + 9, &set.range)),
                threshold_db: f64::from(plain_of(&watch, at + 10, &set.threshold)),
                attack_pct: f64::from(plain_of(&watch, at + 11, &set.attack)),
                release_pct: f64::from(plain_of(&watch, at + 12, &set.release)),
                free: plain_of(&watch, at + 13, &set.det_free),
                low_hz: f64::from(plain_of(&watch, at + 14, &set.det_low)).exp2(),
                high_hz: f64::from(plain_of(&watch, at + 15, &set.det_high)).exp2(),
                sidechain: plain_of(&watch, at + 16, &set.sidechain),
            }
            .clamp();
            slot.solo = solo == i + 1;
            slot.used = plain_of(&watch, at, &set.used);
            // Raw log2 → Hz (no 6-digit rounding); clamp only to the range.
            slot.params = BandParams {
                enabled: plain_of(&watch, at + 1, &set.enabled),
                freq_hz: f64::from(plain_of(&watch, at + 2, &set.freq)).exp2(),
                gain_db: f64::from(plain_of(&watch, at + 3, &set.gain)),
                q: q::normalized_to_q(f64::from(plain_of(&watch, at + 4, &set.q))),
                shape: shape_at(plain_of(&watch, at + 5, &set.shape)),
                slope: read_back_slope(plain_of(&watch, at + 6, &set.slope)),
            }
            .clamp();
        }
        let gain = plain_of(&watch, OUTPUT_GAIN_SLOT, &params.output_gain);
        snap.output.gain_db = if gain <= OUTPUT_GAIN_MIN_DB {
            f64::NEG_INFINITY
        } else {
            f64::from(gain)
        };
        snap.output.bypass = plain_of(&watch, BYPASS_SLOT, &params.bypass);
        snap.output.gain_scale = f64::from(plain_of(&watch, GAIN_SCALE_SLOT, &params.gain_scale));
        snap.output.phase_invert = plain_of(&watch, PHASE_INVERT_SLOT, &params.phase_invert);
        snap.output.auto_gain = plain_of(&watch, AUTO_GAIN_SLOT, &params.auto_gain);
        drop(watch);
        let ui = lock(&params.ui_state);
        for (p, key) in &self.ui_keys {
            if let Some(v) = ui.get(key).and_then(|&x| decode(snap.get(*p), x)) {
                // Invalid stored values (bad index, NaN) are rejected: default stays.
                snap.set(*p, v);
            }
        }
        snap
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    fn begin_edit(&self, p: ParamId) {
        let Some(slot) = host_slot(p) else { return };
        let setter = self.gui.param_setter();
        match host_param(&self.params, slot) {
            Some(HostParam::Float(param)) => setter.begin_set_parameter(param),
            Some(HostParam::Int(param)) => setter.begin_set_parameter(param),
            Some(HostParam::Bool(param)) => setter.begin_set_parameter(param),
            None => return,
        }
        if lock(&self.watch).begin(slot) {
            nice_plug::nice_warn!("PluginBackend: begin_edit({p:?}) without end_edit; restarted");
        }
    }

    fn set(&self, p: ParamId, v: ParamValue) {
        if let ParamId::Band(b, BandParam::Solo) = p {
            if let ParamValue::Bool(on) = v {
                self.set_solo(b.index(), on);
            }
            return;
        }
        let Some(slot) = host_slot(p) else {
            let Some(key) = self.ui_keys.iter().find(|(id, _)| *id == p).map(|(_, k)| k) else {
                return;
            };
            // `EqSnapshot::set` is the type / index / finiteness check.
            if !EqSnapshot::default().set(p, v) {
                return;
            }
            if let Some(x) = encode(v) {
                lock(&self.params.ui_state).insert(key.clone(), x);
                lock(&self.ui_seen).insert(key.clone(), x);
            }
            return;
        };
        let Some(plain) = host_plain(p, v) else {
            return;
        };
        let setter = self.gui.param_setter();
        let canonical = match (host_param(&self.params, slot), plain) {
            (Some(HostParam::Float(param)), Plain::Float(x)) => {
                setter.set_parameter(param, x);
                canonical(param, x)
            }
            (Some(HostParam::Int(param)), Plain::Int(x)) => {
                setter.set_parameter(param, x);
                canonical(param, x)
            }
            (Some(HostParam::Bool(param)), Plain::Bool(x)) => {
                setter.set_parameter(param, x);
                canonical(param, x)
            }
            _ => return,
        };
        lock(&self.watch).wrote(slot, canonical);
    }

    fn end_edit(&self, p: ParamId) {
        if let ParamId::Band(b, BandParam::Slope) = p {
            let bit = !(1u32 << b.index());
            self.params.slope_drags.fetch_and(bit, Ordering::Relaxed);
            self.drags_written.fetch_and(bit, Ordering::Relaxed);
        }
        let Some(slot) = host_slot(p) else { return };
        let setter = self.gui.param_setter();
        match host_param(&self.params, slot) {
            Some(HostParam::Float(param)) => setter.end_set_parameter(param),
            Some(HostParam::Int(param)) => setter.end_set_parameter(param),
            Some(HostParam::Bool(param)) => setter.end_set_parameter(param),
            None => return,
        }
        lock(&self.watch).end(slot);
    }

    /// Sets the band's bit in `SauceEqParams::slope_drags` (relaxed: the bit carries no other
    /// data); the band's Slope `end_edit` or the backend's drop clears it.
    fn slope_drag_began(&self, band: BandId) {
        let bit = 1u32 << band.index();
        self.params.slope_drags.fetch_or(bit, Ordering::Relaxed);
        self.drags_written.fetch_or(bit, Ordering::Relaxed);
    }

    /// The audio thread's last published values for `band` (`DynamicsSlots::read`: the
    /// `Acquire` fence, then three relaxed loads); `None` without the slots, and `None` once no
    /// block has been published for [`DYNAMICS_STALE`] ([`PluginBackend::dynamics_live_at`]).
    fn dynamics_live(&self, band: BandId) -> Option<DynamicsLive> {
        self.dynamics_live_at(band, Instant::now())
    }

    /// Whether the last `activate`'s layout has a sidechain input (`DynamicsSlots::sidechain`);
    /// `false` without the slots. A host that passes no bus into the offered input (VST3 with
    /// fewer buses than the layout) still reads `true`: it plays as a silent sidechain.
    fn sidechain_present(&self) -> bool {
        self.dynamics.as_ref().is_some_and(|d| d.sidechain())
    }

    fn window_state(&self) -> WindowState {
        self.model.state()
    }

    /// The model takes the scaling at once; the editor applies its zoom after the update that
    /// made the choice (`crate::editor`), iced_baseview draws it and asks the window for the
    /// size, and the host is asked for it too ([`Self::chosen`]).
    fn choose_step(&self, scaling: Scaling) -> bool {
        let Some(state) = self.model.choose_scaling(scaling) else {
            return false;
        };
        self.chosen(&state);
        true
    }

    fn choose_size(&self, size: UiSize) -> WindowState {
        let state = self.model.choose_size(size);
        if let Some(port) = &self.window {
            port.request_size(state.size());
        }
        self.chosen(&state);
        state
    }

    fn monitor_size(&self) -> Option<PhysicalSize> {
        (self.monitor)(self.model.parent()).map(|(width, height)| PhysicalSize {
            width: f64::from(width),
            height: f64::from(height),
        })
    }

    fn preset_name(&self) -> Option<String> {
        lock(&self.params.preset_name).clone()
    }

    fn set_preset_name(&self, name: Option<&str>) {
        let name = name.map(str::to_owned);
        lock(&self.preset_seen).clone_from(&name);
        *lock(&self.params.preset_name) = name;
    }

    fn preset_name_port(&self) -> Arc<dyn PresetNamePort> {
        Arc::new(NamePort {
            params: Arc::clone(&self.params),
        })
    }

    fn display_switches(&self) -> DisplaySwitches {
        let ui = lock(&self.params.ui_state);
        DisplaySwitch::ALL
            .iter()
            .fold(DisplaySwitches::default(), |s, &w| {
                ui.get(switch_key(w)).map_or(s, |&x| s.with(w, x != 0.0))
            })
    }

    fn set_display_switches(&self, switches: DisplaySwitches) {
        // `poll_host`'s lock order: the map, then the copy seen.
        let (mut ui, mut seen) = (lock(&self.params.ui_state), lock(&self.ui_seen));
        for &w in DisplaySwitch::ALL {
            let x = if switches.get(w) { 1.0 } else { 0.0 };
            ui.insert(switch_key(w).to_owned(), x);
            seen.insert(switch_key(w).to_owned(), x);
        }
    }

    fn ab_slots(&self) -> AbSlots {
        lock(&self.params.ab).slots.clone()
    }

    fn set_ab_slots(&self, slots: &AbSlots) {
        lock(&self.params.ab).slots.clone_from(slots);
    }

    fn pending_switch(&self) -> Option<PendingSwitch> {
        lock(&self.params.ab).pending.clone()
    }

    fn set_pending_switch(&self, record: Option<&PendingSwitch>) {
        lock(&self.params.ab).pending = record.cloned();
    }

    /// True from a host parameter's UI write until [`PluginBackend::poll_host`] sees the host's
    /// echo of it or, `CONFIRM_POLLS` polls after its gesture ended, adopts the host's own value
    fn writes_pending(&self) -> bool {
        lock(&self.watch).pending()
    }

    fn newest_set(&self) -> u64 {
        lock(&self.watch).newest
    }

    /// Resolved by [`PluginBackend::poll_host`]: a set the host never applies
    /// is [`SetOutcome::Ignored`] at the poll that adopts its old values and
    /// bumps the generation, so the `HostChanged` that follows sees both.
    fn set_outcome(&self, set: u64) -> SetOutcome {
        lock(&self.watch).outcome(set)
    }

    /// The audio thread's slots, emptied (`MeterPeaks::take`: the `Acquire` fence, then the two
    /// swaps); zeros without them.
    fn take_output_peaks(&self) -> [f32; 2] {
        self.meter.as_ref().map_or([0.0; 2], |m| m.take())
    }

    /// The instance's channel count the last `activate` set (`MeterPeaks::channels`);
    /// 2 (stereo) without the slots.
    fn output_channels(&self) -> usize {
        self.meter.as_ref().map_or(2, |m| m.channels())
    }

    /// `SauceEqParams::gain_q`. `Relaxed`: one flag read and written by the UI thread alone,
    /// ordering nothing else.
    fn gain_q(&self) -> bool {
        self.params.gain_q.load(Ordering::Relaxed)
    }

    /// Writes `SauceEqParams::gain_q` only: no host call, no gesture, and nothing
    /// [`PluginBackend::poll_host`] watches, so no generation bump.
    fn set_gain_q(&self, on: bool) {
        self.params.gain_q.store(on, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use nice_plug::params::internals::ParamPtr;
    use nice_plug::prelude::{
        FloatRange, GuiContextInner, IntRange, Params, PluginApi, PluginState,
    };
    use sauceeq_dsp::band::BandId;
    use sauceeq_ui::backend::DisplayRange;
    use sauceeq_ui::knob::KnobAction;
    use sauceeq_ui::panel::KnobId;

    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Rec {
        Begin(ParamPtr),
        Set(ParamPtr, f32),
        End(ParamPtr),
    }

    /// Fake host GUI context: records every raw call.
    #[derive(Default)]
    struct Recorder {
        calls: Mutex<Vec<Rec>>,
    }

    impl GuiContextInner for Recorder {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Standalone
        }
        unsafe fn raw_begin_set_parameter(&self, param: ParamPtr) {
            lock(&self.calls).push(Rec::Begin(param));
        }
        unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, normalized: f32) {
            lock(&self.calls).push(Rec::Set(param, normalized));
        }
        unsafe fn raw_end_set_parameter(&self, param: ParamPtr) {
            lock(&self.calls).push(Rec::End(param));
        }
        fn get_state(&self) -> PluginState {
            PluginState {
                version: String::new(),
                params: BTreeMap::new(),
                fields: BTreeMap::new(),
            }
        }
        fn set_state(&self, _state: PluginState) {}
        fn request_restart(&self) {}
    }

    fn b(i: u8) -> BandId {
        BandId::new(i).expect("band id")
    }

    fn backend(params: SauceEqParams) -> (PluginBackend, Arc<Recorder>) {
        let rec = Arc::new(Recorder::default());
        let gui = GuiContext::new(rec.clone());
        (PluginBackend::new(Arc::new(params), gui), rec)
    }

    /// One full gesture on `p`; returns the recorded calls with host ids.
    fn gesture(p: ParamId, v: ParamValue) -> Vec<(&'static str, String, f32)> {
        let (be, rec) = backend(SauceEqParams::default());
        let ids: HashMap<ParamPtr, String> = be
            .params
            .param_map()
            .into_iter()
            .map(|(id, ptr, _)| (ptr, id))
            .collect();
        be.begin_edit(p);
        be.set(p, v);
        be.end_edit(p);
        let calls = lock(&rec.calls).clone();
        calls
            .into_iter()
            .map(|c| match c {
                Rec::Begin(ptr) => ("begin", ids[&ptr].clone(), f32::NAN),
                Rec::Set(ptr, n) => ("set", ids[&ptr].clone(), n),
                Rec::End(ptr) => ("end", ids[&ptr].clone(), f32::NAN),
            })
            .collect()
    }

    /// Asserts begin/set/end on `id` with the normalised value `n` (± 1e-6).
    fn assert_gesture(p: ParamId, v: ParamValue, id: &str, n: f32) {
        let calls = gesture(p, v);
        let shape: Vec<(&str, &str)> = calls.iter().map(|(k, i, _)| (*k, i.as_str())).collect();
        assert_eq!(shape, [("begin", id), ("set", id), ("end", id)], "{p:?}");
        assert!(
            (calls[1].2 - n).abs() <= 1e-6,
            "{p:?}: {} vs {n}",
            calls[1].2
        );
    }

    // Spec: set(BandFreq(1), 1234.5 Hz) → begin/set/end with the log2 plain
    // value. log2(1234.5) = 10.269711; normalised over log2(10) … log2(30000)
    // = ln(123.45)/ln(3000) = 0.6015008. BandId 1 is host slot 2.
    #[test]
    fn freq_gesture_writes_log2_hz() {
        let p = ParamId::Band(b(1), BandParam::Freq);
        assert_gesture(p, ParamValue::Float(1234.5), "band_freq_2", 0.601_500_8);
        let n = gesture(p, ParamValue::Float(1234.5))[1].2;
        let plain = SauceEqParams::default().bands[1].freq.preview_plain(n);
        assert!((plain - 10.269_711).abs() < 1e-5, "plain {plain}");
    }

    // Q 2.5 → v = ln(100)/ln(1600) = 0.6241964 (SET5: Q 2.5 at v 0.6242).
    // Shape Low Cut → index 2 → 2/9; Slope 24 → index 4 (SET5) → 0.4;
    // Brickwall → index 10 → 1.0; 9 dB/oct → its own index 1.5 → 0.15; 7.75 → 1.2916666 →
    // 0.12916666. Used → 1.0. Gain 2.48 dB → 32.48/60. Output −∞ → 0.
    #[test]
    fn q_shape_slope_used_gain_write_host_values() {
        use ParamValue::{Bool, Float};
        let band = |bp| ParamId::Band(b(0), bp);
        let slope = |s| ParamValue::Slope(s);
        let cases = [
            (band(BandParam::Q), Float(2.5), "band_q_1", 0.624_196_4),
            (
                band(BandParam::Shape),
                ParamValue::Shape(Shape::LowCut),
                "band_shape_1",
                0.222_222_2,
            ),
            (
                band(BandParam::Slope),
                slope(Slope::DbPerOct(24.0)),
                "band_slope_1",
                0.4,
            ),
            (
                band(BandParam::Slope),
                slope(Slope::Brickwall),
                "band_slope_1",
                1.0,
            ),
            (
                band(BandParam::Slope),
                slope(Slope::DbPerOct(9.0)),
                "band_slope_1",
                0.15,
            ),
            (
                band(BandParam::Slope),
                slope(Slope::DbPerOct(7.75)),
                "band_slope_1",
                0.129_166_67,
            ),
            (band(BandParam::Used), Bool(true), "band_used_1", 1.0),
            (
                band(BandParam::Gain),
                Float(2.48),
                "band_gain_1",
                0.541_333_3,
            ),
            (
                ParamId::Output(OutputParam::Gain),
                Float(f64::NEG_INFINITY),
                "output_gain",
                0.0,
            ),
            (
                ParamId::Output(OutputParam::Bypass),
                Bool(true),
                "bypass",
                1.0,
            ),
        ];
        for (p, v, id, n) in cases {
            assert_gesture(p, v, id, n);
        }
    }

    // Non-host ids never reach the host; bad values are dropped.
    #[test]
    fn ui_only_and_invalid_values_make_no_host_calls() {
        let solo = ParamId::Band(b(0), BandParam::Solo);
        assert!(gesture(solo, ParamValue::Bool(true)).is_empty());
        assert!(gesture(ParamId::PianoDisplay, ParamValue::Bool(true)).is_empty());
        let freq = ParamId::Band(b(0), BandParam::Freq);
        let calls = gesture(freq, ParamValue::Float(f64::NAN));
        assert_eq!(calls.len(), 2, "begin + end only: {calls:?}");
        assert_eq!(gesture(freq, ParamValue::Bool(true)).len(), 2);
    }

    // Spec: read_all round-trips a host-set state, every field exact, the
    // frequency raw: log2(1234.56789) as f32 = 10.269790649414062 → Hz
    // 1234.5680534376113 (band() would round it to 1234.57). The literal
    // 10.269_791 is the nearest f32, i.e. exactly that value.
    #[test]
    fn read_all_round_trips_host_state_raw() {
        let mut params = SauceEqParams::default();
        let band = &mut params.bands[3];
        band.used = BoolParam::new("u", true);
        band.enabled = BoolParam::new("e", false);
        let range = band.freq.range();
        band.freq = FloatParam::new("f", 10.269_791, range);
        let range = band.gain.range();
        band.gain = FloatParam::new("g", -7.25, range);
        band.q = FloatParam::new("q", 0.75, FloatRange::Linear { min: 0.0, max: 1.0 });
        let int = IntRange::Linear { min: 0, max: 10 };
        band.shape = IntParam::new("s", 3, int);
        let range = band.slope.range();
        band.slope = FloatParam::new("l", 7.0, range);
        let range = params.output_gain.range();
        params.output_gain = FloatParam::new("o", OUTPUT_GAIN_MIN_DB, range);
        params.bypass = BoolParam::new("b", true);
        let rounded = params.band(3).freq_hz;
        let (be, _) = backend(params);
        let snap = be.read_all();
        let slot = snap.bands[3];
        assert!(slot.used);
        assert!(!slot.params.enabled);
        assert_eq!(slot.params.freq_hz, 1_234.568_053_437_611_3);
        assert_eq!(rounded, 1_234.57, "band() rounds; read_all must not");
        assert_eq!(slot.params.gain_db, -7.25);
        // v 0.75 → Q = 0.025 · 1600^0.75 = 6.3245553.
        assert!(
            (slot.params.q - 6.324_555_3).abs() < 1e-6,
            "{}",
            slot.params.q
        );
        assert_eq!(slot.params.shape, Shape::HighShelf);
        assert_eq!(slot.params.slope, Slope::DbPerOct(48.0));
        assert_eq!(snap.output.gain_db, f64::NEG_INFINITY);
        assert!(snap.output.bypass);
        assert!(
            snap.bands
                .iter()
                .enumerate()
                .all(|(i, s)| s.used == (i == 3))
        );
    }

    // An in-between slope the UI writes (typed, from a preset, a gesture's 1/20 index step)
    // reads back exactly as written, though the host stores it as an f32 index (unsnapped, 0.3,
    // 3.3, 60.3 … come back an f32 step off). So the exact slope comparisons of the A/B slots (`slots_equal`),
    // a preset's own state (`Preset::is_in`) and the left-switch check see no change that did not
    // happen. Values off the 1e-3 grid read back within the f32 trip's noise.
    #[test]
    fn an_in_between_slope_reads_back_as_written() {
        use sauceeq_ui::model::ab::slots_equal;
        let template = SauceEqParams::default();
        let p = &template.bands[0].slope;
        let trip = |s: f32| {
            let index = host_slope_index(Slope::DbPerOct(s)).expect("finite");
            p.preview_plain(canonical(p, index))
        };
        let written = [
            7.75, 7.8, 15.0, 15.5, 25.125, 42.0, 60.3, 61.2, 90.001, 95.4, 3.3, 0.3, 0.001, 47.999,
        ];
        for s in written {
            assert_eq!(read_back_slope(trip(s)), Slope::DbPerOct(s), "{s}");
        }
        // Without the snap some of them come back an f32 step off (what the snap is for).
        let off: Vec<f32> = written
            .into_iter()
            .filter(|&s| slope_from_index(f64::from(trip(s))) != Slope::DbPerOct(s))
            .collect();
        assert_eq!(off, [60.3, 61.2, 90.001, 95.4, 3.3, 0.3, 0.001]);
        // Every gesture step of 1/20 index reads back as the slope the UI computed for it.
        for k in 0..=180 {
            let s = slope_from_index(f64::from(k) * sauceeq_dsp::band::SLOPE_FINE_STEP);
            let Slope::DbPerOct(d) = s else { continue };
            assert_eq!(read_back_slope(trip(d)), s, "step {k}");
        }
        // Off the grid: within 5e-5 dB/oct of what was written.
        for s in [7.7777f32, 33.333_33, 77.123_46] {
            let Slope::DbPerOct(back) = read_back_slope(trip(s)) else {
                panic!("{s}")
            };
            assert!(
                (f64::from(back) - f64::from(s)).abs() < 5e-5,
                "{s} → {back}"
            );
        }
        // Through the backend: a snapshot holding the written 7.75 equals the read-back one.
        let mut params = SauceEqParams::default();
        let band = &mut params.bands[0];
        band.used = BoolParam::new("u", true);
        let shape = band.shape.range();
        band.shape = IntParam::new("s", 2, shape);
        let range = band.slope.range();
        band.slope = FloatParam::new("l", trip(7.75), range);
        let (be, _) = backend(params);
        let read = be.read_all();
        let mut written = read.clone();
        written.bands[0].params.slope = Slope::DbPerOct(7.75);
        assert_eq!(read.bands[0].params.slope, Slope::DbPerOct(7.75));
        assert!(slots_equal(&written, &read) && slots_equal(&read, &written));
    }

    // The host Slope's top value (10, normalised 1.0) reads as Brickwall on a Low Cut and a
    // High Cut, and as 96 dB/oct on a Bell (the band's own clamp): a session or a lane that asked
    // for Brickwall gets it on a cut. The last half step (9.5) is Brickwall too; 9.49 is 96;
    // an in-between index reads its in-between slope (7.5 → 60 dB/oct).
    #[test]
    fn read_all_reads_the_top_slope_as_brickwall_on_a_cut() {
        let mut params = SauceEqParams::default();
        let int = IntRange::Linear { min: 0, max: 10 };
        let slopes = FloatRange::Linear {
            min: 0.0,
            max: 10.0,
        };
        let bands = [
            (2, 10.0),
            (4, 10.0),
            (0, 10.0),
            (2, 9.5),
            (4, 9.49),
            (2, 7.5),
        ];
        for (i, (shape, index)) in bands.into_iter().enumerate() {
            let band = &mut params.bands[i];
            band.used = BoolParam::new("u", true);
            band.shape = IntParam::new("s", shape, int);
            band.slope = FloatParam::new("l", index, slopes);
        }
        let (be, _) = backend(params);
        let snap = be.read_all();
        let read = |i: usize| (snap.bands[i].params.shape, snap.bands[i].params.slope);
        assert_eq!(read(0), (Shape::LowCut, Slope::Brickwall));
        assert_eq!(read(1), (Shape::HighCut, Slope::Brickwall));
        assert_eq!(read(2), (Shape::Bell, Slope::DbPerOct(96.0)));
        assert_eq!(read(3), (Shape::LowCut, Slope::Brickwall));
        assert_eq!(read(4), (Shape::HighCut, Slope::DbPerOct(96.0)));
        assert_eq!(read(5), (Shape::LowCut, Slope::DbPerOct(60.0)));
    }

    // Spec: the generation bumps on a simulated host change. A host state
    // load replaces the persisted UI map; the UI's own edits do not bump.
    #[test]
    fn generation_bumps_on_host_change_not_on_ui_edits() {
        let (be, _) = backend(SauceEqParams::default());
        assert!(!be.poll_host());
        be.begin_edit(ParamId::DisplayRange);
        be.set(ParamId::DisplayRange, ParamValue::Int(0));
        be.end_edit(ParamId::DisplayRange);
        assert!(!be.poll_host(), "own UI edit");
        assert_eq!(be.generation(), 0);
        let fields = BTreeMap::from([("ui".to_owned(), r#"{"display_range":3.0}"#.to_owned())]);
        be.params.deserialize_fields(&fields);
        assert!(be.poll_host(), "host state load");
        assert_eq!(be.generation(), 1);
        assert_eq!(be.read_all().display_range, DisplayRange::Db30);
        assert!(!be.poll_host());
        assert_eq!(be.generation(), 1);
    }

    // Host values: a real change reports once; an echo of the UI's write
    // never reports; values inside an open gesture never report; a write the
    // host never applies is corrected after CONFIRM_POLLS polls.
    #[test]
    fn host_watch_separates_host_changes_from_echoes() {
        let mut host = [0.5f32; HOST_PARAM_COUNT];
        let mut w = HostWatch::new(|i| host[i]);
        assert!(!w.poll(|i| host[i]));
        host[7] = 0.25;
        assert!(w.poll(|i| host[i]), "automation");
        assert!(!w.poll(|i| host[i]), "reported once");
        // Drag: the host applies intermediate values late.
        w.begin(2);
        w.wrote(2, 0.6);
        w.wrote(2, 0.7);
        host[2] = 0.6;
        assert!(!w.poll(|i| host[i]), "gesture open");
        w.end(2);
        for _ in 0..8 {
            assert!(!w.poll(|i| host[i]), "waiting for confirmation");
        }
        host[2] = 0.7;
        assert!(!w.poll(|i| host[i]), "echo confirmed");
        // A write the host drops: the host value wins after 8 polls.
        w.wrote(4, 0.9);
        for _ in 0..8 {
            assert!(!w.poll(|i| host[i]));
        }
        assert!(w.poll(|i| host[i]), "host value restored");
    }

    // A begin while no gesture is open starts a set, and a set's
    // outcome counts the slots whose last value-changing write belongs to it — Pending while one
    // awaits the host (through the adopting poll) or a gesture is open; Applied when every one
    // was echoed; Ignored when every one timed out; Mixed for some of each; Superseded when none
    // is counted (a later set rewrote them all, or the serial is unknown). A write of the value
    // already held is not counted: the host's "echo" of it proves nothing. The poll that adopts
    // the host's values reports the change and the outcome together.
    #[test]
    fn fix_ab_confirm_host_watch_reports_each_sets_outcome() {
        use SetOutcome::{Applied, Ignored, Mixed, Pending, Superseded};
        fn send(w: &mut HostWatch, writes: &[(usize, f32)]) {
            writes.iter().for_each(|&(s, _)| _ = w.begin(s));
            writes.iter().for_each(|&(s, v)| w.wrote(s, v));
            writes.iter().for_each(|&(s, _)| w.end(s));
        }
        let mut host = [0.5f32; HOST_PARAM_COUNT];
        let mut w = HostWatch::new(|i| host[i]);
        assert_eq!(
            (w.newest, w.outcome(0), w.outcome(1)),
            (0, Superseded, Superseded)
        );
        // Set 1, applied.
        send(&mut w, &[(0, 0.6), (1, 0.7)]);
        assert_eq!((w.newest, w.outcome(1), w.pending()), (1, Pending, true));
        (host[0], host[1]) = (0.6, 0.7);
        assert!(!w.poll(|i| host[i]));
        assert_eq!((w.outcome(1), w.pending()), (Applied, false));
        // Set 2, never applied: Pending through CONFIRM_POLLS polls, Ignored at the adopting one.
        send(&mut w, &[(0, 0.1), (1, 0.2)]);
        for _ in 0..CONFIRM_POLLS {
            assert!(!w.poll(|i| host[i]));
            assert_eq!((w.outcome(2), w.pending()), (Pending, true));
        }
        assert!(w.poll(|i| host[i]), "the host's values adopted");
        assert_eq!((w.outcome(2), w.pending()), (Ignored, false));
        // Set 3: slot 0 applied, slot 1 overridden by host automation.
        send(&mut w, &[(0, 0.3), (1, 0.4)]);
        (host[0], host[1]) = (0.3, 0.9);
        for _ in 0..=CONFIRM_POLLS {
            assert_eq!(w.outcome(3), Pending);
            let _ = w.poll(|i| host[i]);
        }
        assert_eq!(w.outcome(3), Mixed);
        // Set 4: slot 0 written with the value it holds (not counted), slot 2 never applied.
        send(&mut w, &[(0, 0.3), (2, 0.8)]);
        for _ in 0..=CONFIRM_POLLS {
            let _ = w.poll(|i| host[i]);
        }
        assert_eq!((w.outcome(4), w.outcome(3)), (Ignored, Mixed));
        // Set 5 rewrites set 4's only counted slot.
        send(&mut w, &[(2, 0.25)]);
        assert_eq!((w.outcome(4), w.outcome(5)), (Superseded, Pending));
        host[2] = 0.25;
        let _ = w.poll(|i| host[i]);
        assert_eq!((w.outcome(5), w.outcome(6)), (Applied, Superseded));
        // Set 6: echoed while its gesture is open; a begin while one is open joins it.
        assert!(!w.begin(3));
        w.wrote(3, 0.65);
        host[3] = 0.65;
        let _ = w.poll(|i| host[i]);
        assert_eq!((w.outcome(6), w.pending()), (Pending, false));
        let _ = w.begin(4);
        assert_eq!(w.newest, 6);
        w.end(3);
        w.end(4);
        assert_eq!(w.outcome(6), Applied);
    }

    // A gesture begun (no write) on a slot whose write is still
    // unechoed — a knob pressed and held after a switch — does not keep the set waiting once the
    // set's other writes resolve: the adopting poll reports the change and Ignored together. A set
    // whose only write is the held one stays Pending while it is held (no poll counts) and
    // resolves CONFIRM_POLLS + 1 polls after the release.
    #[test]
    fn fix_ab_confirm_rev1_a_held_write_waits_only_alone() {
        use SetOutcome::{Ignored, Pending};
        let host = [0.5_f32; HOST_PARAM_COUNT];
        let mut w = HostWatch::new(|i| host[i]);
        let send = |w: &mut HostWatch, writes: &[(usize, f32)]| {
            writes.iter().for_each(|&(s, _)| _ = w.begin(s));
            writes.iter().for_each(|&(s, v)| w.wrote(s, v));
            writes.iter().for_each(|&(s, _)| w.end(s));
        };
        send(&mut w, &[(0, 0.1), (1, 0.2)]);
        assert!(!w.begin(0), "the knob pressed");
        for _ in 0..CONFIRM_POLLS {
            assert!(!w.poll(|i| host[i]));
            assert_eq!(w.outcome(1), Pending);
        }
        assert!(w.poll(|i| host[i]), "slot 1 adopted");
        assert_eq!((w.outcome(1), w.owned(0)), (Ignored, Some(0.1)));
        w.end(0);
        // Set 3 (set 2 is the press): slot 2 alone, then held.
        send(&mut w, &[(2, 0.3)]);
        assert!(!w.begin(2));
        for _ in 0..3 * CONFIRM_POLLS {
            let _ = w.poll(|i| host[i]);
            assert_eq!(w.outcome(3), Pending, "held: nothing counts");
        }
        w.end(2);
        for _ in 0..CONFIRM_POLLS {
            let _ = w.poll(|i| host[i]);
            assert_eq!(w.outcome(3), Pending);
        }
        let _ = w.poll(|i| host[i]);
        assert_eq!(w.outcome(3), Ignored);
    }

    /// Plays the wrapper applying a host value (automation, or the echo of
    /// a queued UI write).
    fn host_apply(ptr: ParamPtr, normalized: f32) {
        // SAFETY: test-only stand-in for nice-plug's wrapper, the only
        // intended caller. `ptr` points into a `SauceEqParams` that the
        // backend's `Arc` keeps alive for the whole test, and the test is
        // single-threaded, so nothing reads the parameter concurrently.
        unsafe { ptr._internal_set_normalized_value(normalized) };
    }

    /// Applies every recorded UI write, as the wrapper does when it flushes.
    fn flush_echoes(rec: &Recorder) {
        for call in std::mem::take(&mut *lock(&rec.calls)) {
            if let Rec::Set(ptr, n) = call {
                host_apply(ptr, n);
            }
        }
    }

    // Rev 2 blocker 1 repro: begin + set band 1 freq 2000 Hz; the host moves
    // band 6 gain; poll_host → true; read_all must give 2000 Hz (was 999.9999),
    // while open, after a release without movement, and after the echo.
    #[test]
    fn rev2_other_param_change_does_not_snap_a_dragged_band_back() {
        let (be, rec) = backend(SauceEqParams::default());
        let freq = ParamId::Band(b(0), BandParam::Freq);
        let hz = |be: &PluginBackend| be.read_all().bands[0].params.freq_hz;
        be.begin_edit(freq);
        be.set(freq, ParamValue::Float(2000.0));
        host_apply(be.params.bands[5].gain.as_ptr(), 0.75);
        assert!(be.poll_host(), "band 6 gain moved");
        assert!((hz(&be) - 2000.0).abs() < 0.01, "open: {}", hz(&be));
        be.end_edit(freq);
        host_apply(be.params.bands[5].gain.as_ptr(), 0.25);
        assert!(be.poll_host(), "band 6 gain moved again");
        assert!((hz(&be) - 2000.0).abs() < 0.01, "unconfirmed: {}", hz(&be));
        assert_eq!(be.read_all().bands[5].params.gain_db, -15.0, "host value");
        flush_echoes(&rec);
        let generation = be.generation();
        for _ in 0..=CONFIRM_POLLS {
            assert!(!be.poll_host(), "echo");
        }
        assert_eq!(be.generation(), generation);
        assert!((hz(&be) - 2000.0).abs() < 0.01, "confirmed: {}", hz(&be));
    }

    // Rev 2 blocker 2: the watch stores the host-canonical value, so the
    // exact echo of each of 400 log-spaced writes (10 Hz … 30 kHz) confirms
    // it; 24 of them differed by 1 ulp before (first: 75.874 Hz).
    #[test]
    fn rev2_exact_echoes_of_400_frequency_writes_never_bump() {
        let (be, rec) = backend(SauceEqParams::default());
        let freq = ParamId::Band(b(2), BandParam::Freq);
        for i in 0..400 {
            let hz = 10.0 * 3000f64.powf(f64::from(i) / 399.0);
            be.begin_edit(freq);
            be.set(freq, ParamValue::Float(hz));
            be.end_edit(freq);
            flush_echoes(&rec);
            for _ in 0..=CONFIRM_POLLS {
                assert!(!be.poll_host(), "{hz} Hz echo bumped");
            }
        }
        assert_eq!(be.generation(), 0);
    }

    // Rev 2 minor: a repeated begin is reported (logged by the backend) and
    // one end closes the slot, so a lost end cannot mute it for good.
    #[test]
    fn rev2_end_closes_the_slot_after_a_repeated_begin() {
        let mut host = [0.5f32; HOST_PARAM_COUNT];
        let mut w = HostWatch::new(|i| host[i]);
        assert!(!w.begin(3));
        assert!(w.begin(3), "repeated begin reported");
        assert_eq!(w.owned(3), Some(0.5));
        w.end(3);
        assert_eq!(w.owned(3), None);
        host[3] = 0.1;
        assert!(w.poll(|i| host[i]), "closed slot reports host changes");
    }

    // Spec: the persist field serialises and deserialises the UI state —
    // what still lives there: Metering, the analyzer
    // settings, the display range and the piano display.
    #[test]
    fn ui_state_persists_through_the_ui_field() {
        let (be, _) = backend(SauceEqParams::default());
        let sets = [
            (
                ParamId::Output(OutputParam::Metering),
                ParamValue::Bool(false),
            ),
            (
                ParamId::Analyzer(AnalyzerParam::Post),
                ParamValue::Bool(false),
            ),
            (ParamId::Analyzer(AnalyzerParam::Speed), ParamValue::Int(0)),
            // Range 120 dB (index 2), the analyzer panel's Range row.
            (ParamId::Analyzer(AnalyzerParam::Range), ParamValue::Int(2)),
            (
                ParamId::Analyzer(AnalyzerParam::Freeze),
                ParamValue::Bool(true),
            ),
            (
                ParamId::Analyzer(AnalyzerParam::Tilt),
                ParamValue::Float(3.0),
            ),
            (
                ParamId::Analyzer(AnalyzerParam::Resolution),
                ParamValue::Int(3),
            ),
            (
                ParamId::Analyzer(AnalyzerParam::Pre),
                ParamValue::Bool(false),
            ),
            (ParamId::DisplayRange, ParamValue::Int(0)),
            (ParamId::PianoDisplay, ParamValue::Bool(true)),
        ];
        for (p, v) in sets {
            be.set(p, v);
        }
        // Rejected: out-of-range index, wrong type.
        be.set(ParamId::Analyzer(AnalyzerParam::Range), ParamValue::Int(7));
        be.set(ParamId::PianoDisplay, ParamValue::Float(1.0));
        let fields = be.params.serialize_fields();
        assert_eq!(fields.keys().collect::<Vec<_>>(), ["preset", "ui"]);
        let (restored, _) = backend(SauceEqParams::default());
        restored.params.deserialize_fields(&fields);
        let snap = restored.read_all();
        for (p, v) in sets {
            assert_eq!(snap.get(p), v, "{p:?}");
        }
        // The rejected index left the 120 dB set before it.
        assert_eq!(
            snap.analyzer.range,
            sauceeq_ui::backend::AnalyzerRange::Db120
        );
        assert_ne!(snap.analyzer.range, EqSnapshot::default().analyzer.range);
        assert_eq!(snap, be.read_all());
    }

    // The loaded preset's name is saved with the session under
    // "preset" and comes back with nice-plug's state save / restore (the pattern of
    // `generation_bumps_on_host_change_not_on_ui_edits`); a state saved before it (no "preset"
    // key) loads into a new instance with no name. The UI's own write never bumps the
    // generation; a restore that changes only the name does, once.
    #[test]
    fn the_preset_name_survives_state_save_and_restore() {
        let (be, rec) = backend(SauceEqParams::default());
        assert_eq!(be.preset_name(), None);
        assert_eq!(be.params.serialize_fields()["preset"], "null");
        be.set_preset_name(Some("Vocal: air"));
        assert!(!be.poll_host(), "own write");
        assert!(lock(&rec.calls).is_empty(), "no host parameter");
        let fields = be.params.serialize_fields();
        assert_eq!(fields["preset"], r#""Vocal: air""#);
        let (restored, _) = backend(SauceEqParams::default());
        restored.params.deserialize_fields(&fields);
        assert_eq!(restored.preset_name().as_deref(), Some("Vocal: air"));
        assert!(restored.poll_host(), "a restore that changes only the name");
        assert!(!restored.poll_host(), "reported once");
        let old = BTreeMap::from([("ui".to_owned(), r#"{"display_range":3.0}"#.to_owned())]);
        let (fresh, _) = backend(SauceEqParams::default());
        fresh.params.deserialize_fields(&old);
        assert_eq!(fresh.preset_name(), None, "an old state: no name");
        be.set_preset_name(None);
        assert_eq!(be.params.serialize_fields()["preset"], "null");
    }

    // The Help menu's switches are saved in "ui" and come back with the
    // session; a state saved before them (no keys) loads with all on. The UI's own write calls no
    // host parameter and bumps no generation; a restore that changes one does, once.
    #[test]
    fn the_display_switches_survive_state_save_and_restore() {
        let (be, rec) = backend(SauceEqParams::default());
        let on = DisplaySwitches::default();
        assert!(on.auto_range && on.previews && on.param_box && on.hints && on.readout);
        assert_eq!(be.display_switches(), on, "a new instance: all on");
        // `Hints` and `Frequency readout`: each off survives a save and restore under its key.
        for (w, key) in [
            (DisplaySwitch::Hints, "switch_hints"),
            (DisplaySwitch::Readout, "switch_readout"),
        ] {
            let (one, _) = backend(SauceEqParams::default());
            one.set_display_switches(on.with(w, false));
            let fields = one.params.serialize_fields();
            let (restored, _) = backend(SauceEqParams::default());
            restored.params.deserialize_fields(&fields);
            assert_eq!(restored.display_switches(), on.with(w, false), "{w:?}");
            let saved = lock(&restored.params.ui_state).get(key).copied();
            assert_eq!(saved, Some(0.0), "{key}");
        }
        let off = on.with(DisplaySwitch::ParamBox, false);
        be.set_display_switches(off);
        assert!(!be.poll_host(), "own write");
        assert!(lock(&rec.calls).is_empty(), "no host parameter");
        let fields = be.params.serialize_fields();
        let (restored, _) = backend(SauceEqParams::default());
        restored.params.deserialize_fields(&fields);
        assert_eq!(restored.display_switches(), off);
        let saved = lock(&restored.params.ui_state)
            .get("switch_param_box")
            .copied();
        assert_eq!(saved, Some(0.0));
        let old = BTreeMap::from([("ui".to_owned(), r#"{"display_range":3.0}"#.to_owned())]);
        let (fresh, _) = backend(SauceEqParams::default());
        fresh.params.deserialize_fields(&old);
        assert_eq!(fresh.display_switches(), on, "an old state: all on");
        assert!(fresh.poll_host(), "a restore");
        let one = BTreeMap::from([("ui".to_owned(), r#"{"switch_previews":0.0}"#.to_owned())]);
        fresh.params.deserialize_fields(&one);
        let previews_off = on.with(DisplaySwitch::Previews, false);
        assert_eq!(
            fresh.display_switches(),
            previews_off,
            "the other keys missing: on"
        );
        assert!(fresh.poll_host() && !fresh.poll_host(), "reported once");
    }

    const GAIN_SCALE: ParamId = ParamId::Output(OutputParam::GainScale);
    const PHASE_INVERT: ParamId = ParamId::Output(OutputParam::PhaseInvert);
    const AUTO_GAIN: ParamId = ParamId::Output(OutputParam::AutoGain);

    // A UI write of each of the three reaches its
    // host parameter inside begin / set / end. Depth is linear 0 … 2:
    // 150 % → 0.75, 50 % → 0.25, 300 % clamps to 1.0 (the parameter's own
    // range); the bools → 1.0. Nothing reaches the UI map.
    #[test]
    fn output_params_write_the_host_inside_a_gesture() {
        use ParamValue::{Bool, Float};
        let cases = [
            (GAIN_SCALE, Float(1.5), "gain_scale", 0.75),
            (GAIN_SCALE, Float(0.5), "gain_scale", 0.25),
            (GAIN_SCALE, Float(3.0), "gain_scale", 1.0),
            (PHASE_INVERT, Bool(true), "phase_invert", 1.0),
            (AUTO_GAIN, Bool(true), "auto_gain", 1.0),
        ];
        for (p, v, id, n) in cases {
            assert_gesture(p, v, id, n);
        }
        let calls = gesture(GAIN_SCALE, Float(f64::NAN));
        assert_eq!(calls.len(), 2, "NaN: begin + end only: {calls:?}");
        assert_eq!(gesture(PHASE_INVERT, Float(1.0)).len(), 2, "wrong type");
        let (be, _) = backend(SauceEqParams::default());
        be.set(GAIN_SCALE, Float(1.5));
        be.set(PHASE_INVERT, Bool(true));
        be.set(AUTO_GAIN, Bool(true));
        assert!(lock(&be.params.ui_state).is_empty(), "not UI-only any more");
        assert_eq!(be.params.serialize_fields()["ui"], "{}");
    }

    // Approval item 5: a host change (automation) of each of the three makes
    // `poll_host` true, bumps the generation once and reaches the snapshot
    // (`OutputState::gain_scale`, `phase_invert`, `auto_gain`).
    #[test]
    fn host_changes_of_output_params_reach_the_snapshot() {
        let (be, _) = backend(SauceEqParams::default());
        let output = |be: &PluginBackend| be.read_all().output;
        assert_eq!(output(&be).gain_scale, 1.0);
        assert!(!output(&be).phase_invert && !output(&be).auto_gain);
        let steps: [(ParamPtr, f32); 3] = [
            (be.params.gain_scale.as_ptr(), 0.25),
            (be.params.phase_invert.as_ptr(), 1.0),
            (be.params.auto_gain.as_ptr(), 1.0),
        ];
        for (i, (ptr, n)) in steps.into_iter().enumerate() {
            host_apply(ptr, n);
            assert!(be.poll_host(), "step {i}");
            assert_eq!(be.generation(), i as u64 + 1, "step {i}");
            assert!(!be.poll_host(), "reported once, step {i}");
        }
        let out = output(&be);
        assert_eq!(out.gain_scale, 0.5);
        assert!(out.phase_invert);
        assert!(out.auto_gain);
    }

    // Approval item 5: the UI's Depth write of 150 % and its exact echo
    // never bump the generation (the round trip through the 0 … 2 range).
    #[test]
    fn gain_scale_echo_never_bumps() {
        let (be, rec) = backend(SauceEqParams::default());
        be.begin_edit(GAIN_SCALE);
        be.set(GAIN_SCALE, ParamValue::Float(1.5));
        be.end_edit(GAIN_SCALE);
        flush_echoes(&rec);
        for _ in 0..=CONFIRM_POLLS {
            assert!(!be.poll_host(), "echo bumped");
        }
        assert_eq!(be.generation(), 0);
        assert_eq!(be.read_all().output.gain_scale, 1.5);
        assert_eq!(be.params.gain_scale.value(), 1.5);
    }

    // A project saved while the three were UI state holds the
    // three in its UI map; the load does not fail, the stale keys are
    // ignored (left in the map, read by nothing) and the three read their
    // defaults; Metering still comes from the map.
    #[test]
    fn old_project_output_keys_are_ignored() {
        let (be, _) = backend(SauceEqParams::default());
        let old = r#"{"gain_scale":0.5,"auto_gain":1.0,"phase_invert":1.0,"metering":0.0}"#;
        let fields = BTreeMap::from([("ui".to_owned(), old.to_owned())]);
        be.params.deserialize_fields(&fields);
        assert!(be.poll_host(), "the UI map changed");
        assert_eq!(lock(&be.params.ui_state).get("gain_scale"), Some(&0.5));
        let out = be.read_all().output;
        assert_eq!(out.gain_scale, 1.0);
        assert!(!out.phase_invert);
        assert!(!out.auto_gain);
        assert!(!out.metering, "Metering still lives in the map");
        assert_eq!(be.params.gain_scale.value(), 1.0);
        assert!(!be.params.phase_invert.value());
        assert!(!be.params.auto_gain.value());
    }

    /// The bands `read_all` shows soloed.
    fn soloed(be: &PluginBackend) -> Vec<usize> {
        let snap = be.read_all();
        (0..MAX_BANDS).filter(|&i| snap.bands[i].solo).collect()
    }

    fn solo(be: &PluginBackend, band: u8, on: bool) {
        be.set(
            ParamId::Band(b(band), BandParam::Solo),
            ParamValue::Bool(on),
        );
    }

    // Solo lives in `SauceEqParams::solo`
    // (n = band n), one band at a time: `read_all` shows it on that band
    // only, a second band's `true` replaces the first, a `false` from a band
    // that is not the soloed one changes nothing, a wrong value type is
    // ignored. Nothing reaches `ui_state` or the saved fields.
    #[test]
    fn solo_is_one_unsaved_band_at_a_time() {
        let (be, rec) = backend(SauceEqParams::default());
        solo(&be, 5, true);
        assert_eq!(be.params.solo.load(Ordering::Relaxed), 6);
        assert_eq!(soloed(&be), [5]);
        solo(&be, 2, true);
        assert_eq!(soloed(&be), [2], "the latest true wins");
        solo(&be, 5, false);
        assert_eq!(soloed(&be), [2], "false from another band");
        be.set(ParamId::Band(b(2), BandParam::Solo), ParamValue::Int(0));
        assert_eq!(soloed(&be), [2], "wrong type ignored");
        assert!(lock(&be.params.ui_state).is_empty(), "nothing in ui_state");
        assert!(be.params.serialize_fields()["ui"] == "{}", "nothing saved");
        assert!(lock(&rec.calls).is_empty(), "no host call");
        assert!(!be.poll_host(), "no UI-map change");
        solo(&be, 2, false);
        assert_eq!(soloed(&be), Vec::<usize>::new());
        assert_eq!(be.params.solo.load(Ordering::Relaxed), 0);
    }

    // Dropping a backend clears a solo it set and still holds (an editor
    // closed with the button held), and leaves one another backend set or
    // that it already released.
    #[test]
    fn dropping_the_backend_clears_only_its_own_solo() {
        let params = Arc::new(SauceEqParams::default());
        let open = |params: &Arc<SauceEqParams>| {
            PluginBackend::new(
                params.clone(),
                GuiContext::new(Arc::new(Recorder::default())),
            )
        };
        let first = open(&params);
        solo(&first, 7, true);
        drop(first);
        assert_eq!(params.solo.load(Ordering::Relaxed), 0, "own solo cleared");

        let (first, second) = (open(&params), open(&params));
        solo(&first, 3, true);
        solo(&second, 9, true);
        drop(first);
        assert_eq!(params.solo.load(Ordering::Relaxed), 10, "other's solo kept");
        solo(&second, 9, false);
        let third = open(&params);
        solo(&third, 9, true);
        drop(second);
        assert_eq!(
            params.solo.load(Ordering::Relaxed),
            10,
            "released, then reused"
        );
        drop(third);
        assert_eq!(params.solo.load(Ordering::Relaxed), 0);
    }

    // #40: a slope drag's begin sets the band's bit in `slope_drags`, the band's Slope end clears
    // it (another band's, or another field's end, does not), and an editor closed mid-drag
    // clears the bits it set and leaves another editor's.
    #[test]
    fn a_slope_drag_is_live_from_its_begin_to_its_end_or_the_close() {
        let params = Arc::new(SauceEqParams::default());
        let drags = || params.slope_drags.load(Ordering::Relaxed);
        let slope = |i| ParamId::Band(b(i), BandParam::Slope);
        let (first, rec) = open(&params);
        first.begin_edit(slope(3));
        first.slope_drag_began(b(3));
        assert_eq!(drags(), 1 << 3);
        first.end_edit(ParamId::Band(b(3), BandParam::Freq));
        first.end_edit(slope(4));
        assert_eq!(drags(), 1 << 3, "another field's or band's end");
        first.end_edit(slope(3));
        assert_eq!(drags(), 0, "the drag's end");
        assert_eq!(
            lock(&rec.calls).len(),
            4,
            "the begin and three ends: no call of its own"
        );
        let (second, _) = open(&params);
        first.slope_drag_began(b(0));
        second.slope_drag_began(b(23));
        assert_eq!(drags(), 1 | 1 << 23);
        drop(first);
        assert_eq!(drags(), 1 << 23, "the closed editor's drag only");
        drop(second);
        assert_eq!(drags(), 0);
    }

    // The preset save worker's name handle (the save off the UI thread) keeps only the instance's params:
    // the window's backend, dropped while a save is in flight, does its close-time work at once
    // (its held solo released); the port then sets the session's name, which the next editor's
    // backend starts from, and an editor open meanwhile sees as a name changed behind it.
    #[test]
    fn the_preset_name_port_outlives_the_window_backend() {
        let params = Arc::new(SauceEqParams::default());
        let open = |params: &Arc<SauceEqParams>| {
            PluginBackend::new(
                params.clone(),
                GuiContext::new(Arc::new(Recorder::default())),
            )
        };
        let window = open(&params);
        window.set_preset_name(Some("Low"));
        solo(&window, 4, true);
        let port = window.preset_name_port();
        let other = open(&params);
        drop(window);
        assert_eq!(
            params.solo.load(Ordering::Relaxed),
            0,
            "solo released at the close"
        );
        assert_eq!(port.preset_name().as_deref(), Some("Low"));
        port.set_preset_name(Some("Low 2"));
        assert_eq!(lock(&params.preset_name).as_deref(), Some("Low 2"));
        assert!(other.poll_host(), "an open editor sees the name change");
        assert_eq!(other.preset_name().as_deref(), Some("Low 2"));
        assert_eq!(
            open(&params).preset_name().as_deref(),
            Some("Low 2"),
            "the next editor"
        );
    }

    // A project saved before Solo left the UI map holds `band_solo_<n>`
    // keys: they are ignored, Solo reads off.
    #[test]
    fn old_project_solo_key_is_ignored() {
        let (be, _) = backend(SauceEqParams::default());
        let fields = BTreeMap::from([("ui".to_owned(), r#"{"band_solo_3":1.0}"#.to_owned())]);
        be.params.deserialize_fields(&fields);
        assert_eq!(lock(&be.params.ui_state).get("band_solo_3"), Some(&1.0));
        assert_eq!(soloed(&be), Vec::<usize>::new());
        assert_eq!(be.params.solo.load(Ordering::Relaxed), 0);
    }

    /// A pair the UI could hold: B live, A (the other slot) with B1 Bell 1 kHz +6 dB Q 1,
    /// Bypass on and range 6 (the members a slot holds).
    fn used_pair() -> AbSlots {
        use sauceeq_ui::backend::{DisplayRange, SlotLetter};
        let mut other = EqSnapshot::default();
        other.bands[0].used = true;
        other.bands[0].params = BandParams {
            shape: Shape::Bell,
            freq_hz: 1000.0,
            gain_db: 6.0,
            q: 1.0,
            enabled: true,
            ..BandParams::default()
        };
        other.output.bypass = true;
        other.display_range = DisplayRange::Db6;
        AbSlots {
            active: SlotLetter::B,
            other,
        }
    }

    fn open(params: &Arc<SauceEqParams>) -> (PluginBackend, Arc<Recorder>) {
        let rec = Arc::new(Recorder::default());
        let gui = GuiContext::new(rec.clone());
        (PluginBackend::new(params.clone(), gui), rec)
    }

    // The pair is kept by the instance — an editor closed and opened
    // again (a second backend on the same params) reads what the first wrote. The write calls no
    // host parameter and bumps no generation. A new instance starts with A live, B at defaults.
    #[test]
    fn the_ab_pair_survives_an_editor_close() {
        let params = Arc::new(SauceEqParams::default());
        let (first, rec) = open(&params);
        assert_eq!(first.ab_slots(), AbSlots::default(), "a new instance");
        first.set_ab_slots(&used_pair());
        assert!(lock(&rec.calls).is_empty(), "no host parameter");
        assert!(!first.poll_host(), "own write: no generation bump");
        drop(first);
        let (second, _) = open(&params);
        assert_eq!(second.ab_slots(), used_pair());
    }

    // The pair is not saved with the session — the saved fields are the same before and
    // after the write, and a reload (the fields restored into a new instance) gives A live and B
    // at defaults.
    #[test]
    fn the_ab_pair_is_not_in_the_saved_state() {
        let (be, _) = backend(SauceEqParams::default());
        let before = be.params.serialize_fields();
        be.set_ab_slots(&used_pair());
        let saved = be.params.serialize_fields();
        assert_eq!(saved, before, "nothing of the pair is saved");
        let (reloaded, _) = backend(SauceEqParams::default());
        reloaded.params.deserialize_fields(&saved);
        let pair = reloaded.ab_slots();
        assert_eq!(pair.active, sauceeq_ui::backend::SlotLetter::A);
        assert_eq!(pair.other, EqSnapshot::default());
    }

    // C1: a host state load into a live instance (the saved fields, and host parameter values)
    // writes the live slot only: the pair and its letter stay as they were.
    #[test]
    fn a_host_state_load_leaves_the_ab_pair_alone() {
        let (be, _) = backend(SauceEqParams::default());
        be.set_ab_slots(&used_pair());
        let fields = BTreeMap::from([
            ("ui".to_owned(), r#"{"display_range":3.0}"#.to_owned()),
            ("preset".to_owned(), r#""Vocal: air""#.to_owned()),
        ]);
        be.params.deserialize_fields(&fields);
        host_apply(be.params.bypass.as_ptr(), 1.0);
        host_apply(be.params.output_gain.as_ptr(), 0.25);
        assert!(be.poll_host(), "the load reaches the live slot");
        let live = be.read_all();
        assert_eq!(live.display_range, DisplayRange::Db30);
        assert!(live.output.bypass);
        assert_eq!(be.ab_slots(), used_pair(), "the pair untouched");
    }

    // The switch is kept by the instance —
    // off when it is created, and an editor closed and opened again (a second
    // backend on the same params) reads what the first wrote. The write calls no host parameter
    // and bumps no generation.
    #[test]
    fn the_gain_q_switch_survives_an_editor_close_unseen_by_the_host() {
        let params = Arc::new(SauceEqParams::default());
        let (first, rec) = open(&params);
        assert!(!first.gain_q(), "off in a new instance");
        first.set_gain_q(true);
        assert!(lock(&rec.calls).is_empty(), "no host parameter, no gesture");
        assert!(!first.poll_host(), "no generation bump");
        drop(first);
        let (second, _) = open(&params);
        assert!(second.gain_q());
        second.set_gain_q(false);
        assert!(!second.gain_q() && lock(&rec.calls).is_empty());
    }

    // A session save and reload keeps nothing of the switch
    // (it changes no host parameter and not the state chunk):
    // the saved fields are the same before and after the write, a reload (the fields
    // restored into a new instance) starts off, and a host state load into the live instance
    // leaves it on.
    #[test]
    fn the_gain_q_switch_is_not_in_the_saved_state() {
        let (be, _) = backend(SauceEqParams::default());
        let before = be.params.serialize_fields();
        be.set_gain_q(true);
        let saved = be.params.serialize_fields();
        assert_eq!(saved, before, "nothing of the switch is saved");
        let (reloaded, _) = backend(SauceEqParams::default());
        reloaded.params.deserialize_fields(&saved);
        assert!(!reloaded.gain_q(), "a reload starts off");
        let fields = BTreeMap::from([
            ("ui".to_owned(), r#"{"display_range":3.0}"#.to_owned()),
            ("preset".to_owned(), r#""Vocal: air""#.to_owned()),
        ]);
        be.params.deserialize_fields(&fields);
        host_apply(be.params.bypass.as_ptr(), 1.0);
        assert!(be.poll_host(), "the load reaches the live state");
        assert!(
            be.read_all().output.bypass && be.gain_q(),
            "the switch untouched"
        );
    }

    // The pending-switch record lives in the pair's unsaved field —
    // kept across an editor close (a second backend on the same params reads it), with no host
    // call and no generation bump, never in the saved fields, and a reload starts with none.
    #[test]
    fn fix_ab_close_p2_the_record_survives_a_close_and_is_never_saved() {
        use sauceeq_ui::backend::{PendingSwitch, SlotLetter};
        let params = Arc::new(SauceEqParams::default());
        let (first, rec) = open(&params);
        assert_eq!(first.pending_switch(), None, "a new instance");
        let saved = first.params.serialize_fields();
        let record = PendingSwitch {
            left: SlotLetter::A,
            entered: used_pair().other,
        };
        first.set_ab_slots(&used_pair());
        first.set_pending_switch(Some(&record));
        assert!(lock(&rec.calls).is_empty(), "no host parameter");
        assert!(!first.poll_host(), "own write: no generation bump");
        assert_eq!(first.params.serialize_fields(), saved, "nothing saved");
        drop(first);
        let (second, _) = open(&params);
        assert_eq!(second.pending_switch(), Some(record), "kept across a close");
        assert_eq!(second.ab_slots(), used_pair());
        let (reloaded, _) = backend(SauceEqParams::default());
        reloaded
            .params
            .deserialize_fields(&second.params.serialize_fields());
        assert_eq!(reloaded.pending_switch(), None, "a reload: none");
    }

    // The UI's split of a slot into host parameters and UI state
    // (`sauceeq_ui::backend::ab::through_host`, which the next editor's resolution compares by)
    // is the plug-in's own: exactly the ids with a host parameter.
    #[test]
    fn fix_ab_close_p2_through_host_is_the_plugins_host_parameters() {
        for p in ParamId::all() {
            let ui = sauceeq_ui::backend::ab::through_host(p);
            assert_eq!(ui, host_slot(p).is_some(), "{p:?}");
        }
    }

    // On the real backend: A → B, and the editor closes before the
    // outcome is known (the app and its backend dropped). The next editor (a second backend on the
    // same params): the host never applied the switch — letter A, A live exactly, B's content
    // exactly the other slot; or the host applied it after the close (the recorded writes
    // flushed) — letter B, B live (within the host's round-off), A the other slot. The record is
    // gone, and the reopen sends nothing to the host.
    #[test]
    fn fix_ab_close_p2_an_editor_closed_mid_switch_loses_nothing() {
        use sauceeq_ui::app::{Message, SauceApp};
        use sauceeq_ui::backend::SlotLetter;
        use sauceeq_ui::model::slots_equal;
        for applied in [false, true] {
            let AbRig {
                be,
                rec,
                a,
                b_slot,
                mut app,
            } = ab_rig();
            app.update(Message::SwitchSlot);
            assert!(be.writes_pending() && be.pending_switch().is_some());
            let params = be.params.clone();
            drop(app);
            drop(be);
            if applied {
                flush_echoes(&rec);
            }
            let (second, rec2) = open(&params);
            let second = Arc::new(second);
            let app = SauceApp::new(second.clone());
            let (stored, live) = (second.ab_slots(), app.state().snapshot.clone());
            assert_eq!(app.state().ab, stored, "applied {applied}");
            assert_eq!(second.pending_switch(), None, "applied {applied}: resolved");
            assert!(
                lock(&rec2.calls).is_empty(),
                "applied {applied}: nothing sent"
            );
            if applied {
                assert_eq!((stored.active, &stored.other), (SlotLetter::B, &a));
                assert!(slots_equal(&live, &b_slot), "B live: {live:?}");
            } else {
                assert_eq!((stored.active, &stored.other), (SlotLetter::A, &b_slot));
                assert_eq!(live, a, "A live");
            }
        }
    }

    // A → B, the host drops the
    // switch's writes (never flushed) but applies a turn of band 1's GAIN knob to 0.8 (+18 dB:
    // 48 / 60) or of its Q knob to 0.75 (Q = 0.025 · 1600^0.75 ≈ 6.3246; Q is a parameter the
    // switch did not write) made on top; the editor closes before the adopting poll. The next
    // editor: band 1's frequency (A's 1 kHz) holds the left slot's value and nothing holds B's,
    // so the switch never landed — letter A, A plus the turn live, B's content exactly the other
    // slot; the record gone, nothing sent. (The whole-slot comparison kept the letter B and lost
    // B.)
    #[test]
    fn fix_ab_close_r1_an_edit_on_top_of_a_dropped_switch_keeps_b() {
        use sauceeq_ui::app::{Message, SauceApp};
        use sauceeq_ui::backend::SlotLetter;
        use sauceeq_ui::model::slots_equal;
        for (turned, at) in [(KnobId::Gain, 0.8), (KnobId::Q, 0.75)] {
            let AbRig {
                be,
                rec,
                a,
                b_slot,
                mut app,
            } = ab_rig();
            app.update(Message::SwitchSlot);
            lock(&rec.calls).clear(); // the host drops the switch's writes
            knob(&mut app, turned, KnobAction::BeginEdit);
            knob(&mut app, turned, KnobAction::Set(at));
            knob(&mut app, turned, KnobAction::EndEdit);
            assert!(!lock(&rec.calls).is_empty(), "{turned:?}: the turn sent");
            flush_echoes(&rec); // ... and applies the turn
            assert!(
                be.pending_switch().is_some(),
                "{turned:?}: unknown at the close"
            );
            let params = be.params.clone();
            drop(app);
            drop(be);
            let (second, rec2) = open(&params);
            let second = Arc::new(second);
            let app = SauceApp::new(second.clone());
            let (stored, live) = (second.ab_slots(), app.state().snapshot.clone());
            let got = (stored.active, &stored.other);
            assert_eq!(got, (SlotLetter::A, &b_slot), "{turned:?}: A live, B kept");
            assert_eq!(app.state().ab, stored, "{turned:?}");
            let mut edited = a.clone();
            match turned {
                KnobId::Gain => edited.bands[0].params.gain_db = 18.0,
                _ => edited.bands[0].params.q = 6.324_555,
            }
            let close = |x: f64, y: f64| (x - y).abs() <= 1e-4 * y.abs();
            let (lp, ep) = (&live.bands[0].params, &edited.bands[0].params);
            assert!(
                close(lp.gain_db, ep.gain_db) && close(lp.q, ep.q),
                "{turned:?}: {lp:?}"
            );
            edited.bands[0].params = *lp;
            assert!(
                slots_equal(&live, &edited),
                "{turned:?}: A plus the turn: {live:?}"
            );
            assert_eq!(second.pending_switch(), None, "{turned:?}: resolved");
            assert!(lock(&rec2.calls).is_empty(), "{turned:?}: nothing sent");
        }
    }

    // Host automation on a parameter the switch did not write
    // (band 1's Q, 1 in both slots) between the close and the reopen. The switch never landed →
    // letter A, A with the automated Q live, B's content exactly the other slot; it landed after
    // the close (its writes flushed) → B as stored, B with the automated Q live, A exactly the
    // other slot. The record gone, nothing sent.
    #[test]
    fn fix_ab_close_r1_automation_on_a_parameter_the_switch_did_not_write() {
        use sauceeq_ui::app::{Message, SauceApp};
        use sauceeq_ui::backend::SlotLetter;
        use sauceeq_ui::model::slots_equal;
        for landed in [false, true] {
            let AbRig {
                be,
                rec,
                a,
                b_slot,
                mut app,
            } = ab_rig();
            app.update(Message::SwitchSlot);
            let params = be.params.clone();
            drop(app);
            drop(be);
            if landed {
                flush_echoes(&rec);
            }
            host_apply(params.bands[0].q.as_ptr(), 0.75);
            let (second, rec2) = open(&params);
            let second = Arc::new(second);
            let app = SauceApp::new(second.clone());
            let (stored, live) = (second.ab_slots(), app.state().snapshot.clone());
            let q = live.bands[0].params.q;
            assert!((q - 1.0).abs() > 0.5, "landed {landed}: automated Q {q}");
            let (letter, other, mut want) = if landed {
                (SlotLetter::B, &a, b_slot.clone())
            } else {
                (SlotLetter::A, &b_slot, a.clone())
            };
            let got = (stored.active, &stored.other);
            assert_eq!(got, (letter, other), "landed {landed}");
            assert_eq!(app.state().ab, stored, "landed {landed}");
            want.bands[0].params.q = q;
            assert!(slots_equal(&live, &want), "landed {landed}: {live:?}");
            assert_eq!(second.pending_switch(), None, "landed {landed}: resolved");
            assert!(
                lock(&rec2.calls).is_empty(),
                "landed {landed}: nothing sent"
            );
        }
    }

    /// The app on a plug-in backend whose host holds and has confirmed slot A (B1 Bell 1 kHz
    /// +6 dB), with slot B (B1 Bell 200 Hz −3 dB) the other slot.
    struct AbRig {
        be: Arc<PluginBackend>,
        rec: Arc<Recorder>,
        a: EqSnapshot,
        b_slot: EqSnapshot,
        app: sauceeq_ui::app::SauceApp,
    }

    fn ab_rig() -> AbRig {
        use sauceeq_ui::backend::{BandSlot, SlotLetter};
        let (be, rec) = backend(SauceEqParams::default());
        let be = Arc::new(be);
        // A: B1 Bell 1 kHz +6 dB, applied by the host and confirmed.
        let p = |bp| ParamId::Band(b(0), bp);
        for (id, v) in [
            (p(BandParam::Used), ParamValue::Bool(true)),
            (p(BandParam::Enabled), ParamValue::Bool(true)),
            (p(BandParam::Gain), ParamValue::Float(6.0)),
        ] {
            be.begin_edit(id);
            be.set(id, v);
            be.end_edit(id);
        }
        flush_echoes(&rec);
        assert!(!be.poll_host(), "A confirmed");
        let a = be.read_all();
        assert!(a.bands[0].used && a.bands[0].params.gain_db == 6.0);
        // B: B1 Bell 200 Hz −3 dB.
        let mut b_slot = EqSnapshot::default();
        let params = BandParams {
            freq_hz: 200.0,
            gain_db: -3.0,
            ..BandParams::default_for(Shape::Bell)
        };
        b_slot.bands[0] = BandSlot {
            used: true,
            params,
            solo: false,
        };
        let pair = AbSlots {
            active: SlotLetter::A,
            other: b_slot.clone(),
        };
        be.set_ab_slots(&pair);
        let app = sauceeq_ui::app::SauceApp::new(be.clone());
        AbRig {
            be,
            rec,
            a,
            b_slot,
            app,
        }
    }

    /// The recorded calls as (kind, host id, normalised value; NaN for begin and end).
    fn named_calls(be: &PluginBackend, rec: &Recorder) -> Vec<(&'static str, String, f32)> {
        let ids: HashMap<ParamPtr, String> = (be.params.param_map().into_iter())
            .map(|(id, ptr, _)| (ptr, id))
            .collect();
        (lock(&rec.calls).iter())
            .map(|c| match *c {
                Rec::Begin(ptr) => ("begin", ids[&ptr].clone(), f32::NAN),
                Rec::Set(ptr, n) => ("set", ids[&ptr].clone(), n),
                Rec::End(ptr) => ("end", ids[&ptr].clone(), f32::NAN),
            })
            .collect()
    }

    /// Asserts that `calls` are the rollback of the A → B switch, exactly: one bracketed set
    /// (every begin, then every set, then every end, in the switch's parameter order) of band 1's
    /// frequency (1000 Hz: ln 100 / ln 3000 = 0.5751881) and gain (+6 dB: 36 / 60 = 0.6), then for
    /// bands 2 – 24 their Enabled (on: 1.0) and frequency (1000 Hz) — A's values as the host holds
    /// them, which slot B, a default snapshot elsewhere, holds otherwise (its Enabled, and 1000 Hz
    /// exactly where the host reads back its f32 round-off), so the switch sent them too. Every
    /// band's Free detector corners follow its frequency for the same reason (100 Hz and 10 kHz
    /// read back through f32 log2): low 100 Hz = log2 10 / log2 2000 = 0.302936, high 10 kHz =
    /// log2 1000 / log2 2000 = 0.908807.
    #[track_caller]
    fn assert_rollback_calls(calls: &[(&'static str, String, f32)]) {
        const FREQ_1K: f32 = 0.575_188_1;
        const LOW_100: f32 = 0.302_936;
        const HIGH_10K: f32 = 0.908_807;
        let mut sent = vec![
            ("band_freq_1".to_owned(), FREQ_1K),
            ("band_gain_1".to_owned(), 0.6),
            ("band_det_low_1".to_owned(), LOW_100),
            ("band_det_high_1".to_owned(), HIGH_10K),
        ];
        for n in 2..=MAX_BANDS {
            sent.push((format!("band_enabled_{n}"), 1.0));
            sent.push((format!("band_freq_{n}"), FREQ_1K));
            sent.push((format!("band_det_low_{n}"), LOW_100));
            sent.push((format!("band_det_high_{n}"), HIGH_10K));
        }
        let expected: Vec<(&str, &str, f32)> = (["begin", "set", "end"].into_iter())
            .flat_map(|k| sent.iter().map(move |(id, v)| (k, id.as_str(), *v)))
            .collect();
        let shape = |c: &[(&'static str, &str, f32)]| -> Vec<(&'static str, String)> {
            c.iter().map(|(k, i, _)| (*k, (*i).to_owned())).collect()
        };
        let got: Vec<(&str, &str, f32)> = (calls.iter())
            .map(|(k, i, v)| (*k, i.as_str(), *v))
            .collect();
        assert_eq!(shape(&got), shape(&expected), "the rollback's calls");
        for ((_, id, v), (_, _, want)) in got.iter().zip(&expected).filter(|(c, _)| c.0 == "set") {
            assert!((v - want).abs() <= 1e-6, "{id}: {v} vs {want}");
        }
    }

    #[test]
    fn risk_ab_switch_never_applied_by_the_host_is_taken_back_and_loses_nothing() {
        use sauceeq_ui::app::{Message, SauceApp};
        use sauceeq_ui::backend::SlotLetter;
        let AbRig {
            be,
            rec,
            a,
            b_slot,
            mut app,
        } = ab_rig();
        let history = |app: &SauceApp| (app.state().undo.past.len(), app.state().undo.future.len());
        let freq = |s: &EqSnapshot| s.bands[0].params.freq_hz;
        for press in 0..2 {
            if press == 0 {
                app.update(Message::SwitchSlot);
            } else {
                app.update(Message::Redo); // the same switch, made again
            }
            assert!(
                (freq(&be.read_all()) - 200.0).abs() < 0.01,
                "press {press}: B, owned by the UI"
            );
            assert_eq!(
                (app.state().ab.active, history(&app)),
                (SlotLetter::B, (1, 0))
            );
            // The host never applies the switch's writes.
            lock(&rec.calls).clear();
            for _ in 0..CONFIRM_POLLS {
                assert!(!be.poll_host(), "waiting for the host");
                assert!(be.writes_pending());
                app.update(Message::HostChanged);
                for refused in [Message::SwitchSlot, Message::Undo, Message::CopySlot] {
                    app.update(refused);
                }
            }
            assert!(lock(&rec.calls).is_empty(), "nothing sent while pending");
            assert_eq!(
                (app.state().ab.active, &app.state().ab.other, history(&app)),
                (SlotLetter::B, &a, (1, 0)),
                "press {press}: refused while pending (Copy too)"
            );
            assert!(
                be.poll_host(),
                "the echo timeout: the host's old values win"
            );
            app.update(Message::HostChanged);
            let stored = be.ab_slots();
            assert_eq!(
                (stored.active, &stored.other),
                (SlotLetter::A, &b_slot),
                "press {press}: A live, B's content kept as the other slot"
            );
            assert_eq!(app.state().ab, stored);
            assert_eq!(app.state().snapshot, a, "A's content live");
            assert_eq!(history(&app), (0, 1), "the switch in Redo");
            assert_rollback_calls(&named_calls(&be, &rec));
            assert!(!be.poll_host(), "the host holds them");
            assert!(!be.writes_pending(), "the rollback's writes confirmed");
            for _ in 0..=CONFIRM_POLLS {
                assert!(!be.poll_host());
                app.update(Message::HostChanged);
            }
            assert_eq!(
                (app.state().ab.active, history(&app)),
                (SlotLetter::A, (0, 1)),
                "no further step: no loop"
            );
        }
    }

    /// A panel knob's action on band 1 (selected) at the reference window size.
    fn knob(app: &mut sauceeq_ui::app::SauceApp, knob: KnobId, action: KnobAction) {
        let size = nice_plug_iced::iced::Size::new(1200.0, 720.0);
        let message = sauceeq_ui::app::Message::Panel { knob, action, size };
        app.state_mut().select_only(b(0));
        app.update(message);
    }

    /// (undo depth, redo depth).
    fn history(app: &sauceeq_ui::app::SauceApp) -> (usize, usize) {
        let undo = &app.state().undo;
        (undo.past.len(), undo.future.len())
    }

    // A → B, the host ignores the switch,
    // and band 1's GAIN knob is pressed (a begin, no write) and held across the poll that adopts
    // the host's values. That poll resolves the switch's set as Ignored though the held gain's
    // write is unechoed, so its `HostChanged` takes the switch back before the re-read: A live with
    // A's content exactly, B's content exactly the other slot (before the fix the set waited for the
    // release while the re-read put A's 999.9998 Hz beside B's −3 dB, and that half-A slot was
    // stored as B). The rollback's closing path ends the press before the rollback's first begin;
    // the knob's later move and release send nothing.
    #[test]
    fn fix_ab_confirm_rev1_a_knob_held_across_the_adopting_poll_loses_nothing() {
        use sauceeq_ui::app::Message;
        use sauceeq_ui::backend::SlotLetter;
        let AbRig {
            be,
            rec,
            a,
            b_slot,
            mut app,
        } = ab_rig();
        app.update(Message::SwitchSlot);
        knob(&mut app, KnobId::Gain, KnobAction::BeginEdit);
        lock(&rec.calls).clear();
        for _ in 0..CONFIRM_POLLS {
            assert!(!be.poll_host(), "waiting for the host");
            app.update(Message::HostChanged);
        }
        assert_eq!(
            (app.state().ab.active, history(&app)),
            (SlotLetter::B, (1, 0))
        );
        assert!(
            be.poll_host(),
            "the host's values adopted, the held gain's excepted"
        );
        app.update(Message::HostChanged);
        let stored = be.ab_slots();
        assert_eq!(
            (stored.active, &stored.other),
            (SlotLetter::A, &b_slot),
            "B's content kept whole"
        );
        assert_eq!(app.state().ab, stored);
        assert_eq!(app.state().snapshot, a, "A's content live");
        assert_eq!(history(&app), (0, 1), "the switch in Redo");
        let calls = named_calls(&be, &rec);
        assert_eq!(
            (calls[0].0, calls[0].1.as_str()),
            ("end", "band_gain_1"),
            "the held press ended first"
        );
        assert_rollback_calls(&calls[1..]);
        lock(&rec.calls).clear();
        knob(&mut app, KnobId::Gain, KnobAction::Set(0.7));
        knob(&mut app, KnobId::Gain, KnobAction::EndEdit);
        assert!(
            lock(&rec.calls).is_empty(),
            "the dropped turn sends nothing"
        );
        assert_eq!((app.state().snapshot.clone(), history(&app)), (a, (0, 1)));
    }

    // A → B, the host ignores the switch;
    // `before` polls later band 1's GAIN knob is pressed, held `held` polls (`poll` does not count
    // its write down meanwhile) and released without a move, before the switch's adopting poll.
    // The gain's write, behind the others, still awaits the host there; it was held, so the set
    // resolves Ignored at that poll and its `HostChanged` takes the switch back before the re-read:
    // A live exactly, B's content exactly the other slot, and nothing more once the gain's own
    // countdown ends. (Before the fix the set read Pending there, the re-read put A's values
    // beside B's −3 dB, and the gain's later timeout stored that half-A slot as B.)
    #[test]
    fn fix_ab_confirm_rev2_a_knob_released_before_the_adopting_poll_loses_nothing() {
        use sauceeq_ui::app::Message;
        use sauceeq_ui::backend::SlotLetter;
        for (before, held) in [(2, 3), (2, 1), (0, CONFIRM_POLLS)] {
            let AbRig {
                be,
                rec,
                a,
                b_slot,
                mut app,
            } = ab_rig();
            let poll = |app: &mut sauceeq_ui::app::SauceApp, what: &str| {
                assert!(!be.poll_host(), "({before}, {held}) {what}: waiting");
                app.update(Message::HostChanged);
                let seen = (app.state().ab.active, history(app));
                assert_eq!(seen, (SlotLetter::B, (1, 0)), "({before}, {held}) {what}");
            };
            app.update(Message::SwitchSlot);
            (0..before).for_each(|_| poll(&mut app, "before the press"));
            knob(&mut app, KnobId::Gain, KnobAction::BeginEdit);
            (0..held).for_each(|_| poll(&mut app, "held"));
            knob(&mut app, KnobId::Gain, KnobAction::EndEdit);
            (before + held..CONFIRM_POLLS).for_each(|_| poll(&mut app, "released"));
            lock(&rec.calls).clear();
            assert!(be.poll_host(), "({before}, {held}): the others adopted");
            app.update(Message::HostChanged);
            let stored = be.ab_slots();
            let want = (SlotLetter::A, &b_slot, &a, (0, 1));
            let state = app.state();
            let got = (stored.active, &stored.other, &state.snapshot, history(&app));
            assert_eq!(
                got, want,
                "({before}, {held}): taken back, both slots whole"
            );
            assert_eq!(app.state().ab, stored);
            assert_rollback_calls(&named_calls(&be, &rec));
            for _ in 0..=CONFIRM_POLLS {
                assert!(!be.poll_host(), "({before}, {held}): the host holds A");
                app.update(Message::HostChanged);
            }
            assert_eq!((be.ab_slots(), history(&app)), (stored, (0, 1)), "no more");
        }
    }

    // A switch whose only differing parameter is the one held
    // (B is A with band 1 at 200 Hz). Its set has no other write to resolve, so it waits while the
    // FREQ knob is held, however many polls pass (the UI keeps B), and resolves CONFIRM_POLLS + 1
    // polls after the release (no move: nothing recorded); the switch is then taken back, both
    // slots intact. (Moving the held slot to the press's own set instead would leave the switch's
    // set empty, Superseded, and B's 200 Hz would be lost at the adopting poll.)
    #[test]
    fn fix_ab_confirm_rev1_a_switch_of_the_held_parameter_alone_waits_for_the_release() {
        use sauceeq_ui::app::{Message, SauceApp};
        use sauceeq_ui::backend::SlotLetter;
        let AbRig { be, rec, a, .. } = ab_rig();
        let mut b_slot = a.clone();
        b_slot.bands[0].params.freq_hz = 200.0;
        let pair = AbSlots {
            active: SlotLetter::A,
            other: b_slot.clone(),
        };
        be.set_ab_slots(&pair);
        let mut app = SauceApp::new(be.clone());
        app.update(Message::SwitchSlot);
        knob(&mut app, KnobId::Freq, KnobAction::BeginEdit);
        for _ in 0..3 * CONFIRM_POLLS {
            assert!(!be.poll_host(), "held: the UI owns it");
            app.update(Message::HostChanged);
        }
        let held = (SlotLetter::B, b_slot.clone(), a.clone(), (1, 0));
        let seen = |app: &SauceApp| {
            let state = app.state();
            let (ab, live) = (&state.ab, state.snapshot.clone());
            (ab.active, live, ab.other.clone(), history(app))
        };
        assert_eq!(seen(&app), held, "waiting while held");
        knob(&mut app, KnobId::Freq, KnobAction::EndEdit);
        assert_eq!(
            seen(&app),
            held,
            "released without a move: nothing recorded"
        );
        lock(&rec.calls).clear();
        for _ in 0..CONFIRM_POLLS {
            assert!(!be.poll_host());
            app.update(Message::HostChanged);
        }
        assert_eq!(seen(&app), held);
        assert!(be.poll_host(), "the host's 1 kHz adopted");
        app.update(Message::HostChanged);
        assert_eq!(seen(&app), (SlotLetter::A, a, b_slot, (0, 1)), "taken back");
        assert_eq!(be.ab_slots(), app.state().ab);
        let calls = named_calls(&be, &rec);
        let shape: Vec<(&str, &str)> = calls.iter().map(|(k, i, _)| (*k, i.as_str())).collect();
        let f = "band_freq_1";
        assert_eq!(shape, [("begin", f), ("set", f), ("end", f)]);
        assert!((calls[1].2 - 0.575_188_1).abs() <= 1e-6, "{}", calls[1].2);
    }

    // The rollback reads the switch's own set, not the newest.
    // A → B, the host ignores the switch; two polls later band 1's Q knob is turned and the turn
    // undone (two newer sets; the Undo restores the Q the host still holds, so its echo confirms
    // it: the newest set is Applied). At the switch's adopting poll its own set is Ignored: the
    // switch is taken back there, before the re-read, both slots intact, the Q turn staying in Redo
    // below it. Reading the newest set's outcome would forget the switch and lose B.
    #[test]
    fn fix_ab_confirm_rev1_the_rollback_reads_the_switchs_own_set() {
        use sauceeq_ui::app::Message;
        use sauceeq_ui::backend::SlotLetter;
        let AbRig {
            be,
            rec,
            a,
            b_slot,
            mut app,
        } = ab_rig();
        app.update(Message::SwitchSlot);
        let switch_set = be.newest_set();
        for _ in 0..2 {
            assert!(!be.poll_host());
            app.update(Message::HostChanged);
        }
        knob(&mut app, KnobId::Q, KnobAction::BeginEdit);
        knob(&mut app, KnobId::Q, KnobAction::Set(0.8));
        knob(&mut app, KnobId::Q, KnobAction::EndEdit);
        app.update(Message::Undo);
        assert_eq!(
            history(&app),
            (1, 1),
            "the Q turn undone, the switch on top"
        );
        let newest = be.newest_set();
        assert_eq!(newest, switch_set + 2, "the turn's set and the Undo's");
        lock(&rec.calls).clear();
        for _ in 2..CONFIRM_POLLS {
            assert!(!be.poll_host());
            app.update(Message::HostChanged);
        }
        assert!(be.poll_host(), "the switch's writes adopted");
        assert_eq!(
            (be.set_outcome(switch_set), be.set_outcome(newest)),
            (SetOutcome::Ignored, SetOutcome::Applied)
        );
        app.update(Message::HostChanged);
        let stored = be.ab_slots();
        assert_eq!((stored.active, &stored.other), (SlotLetter::A, &b_slot));
        assert_eq!(app.state().ab, stored);
        assert_eq!(app.state().snapshot, a, "A's content live");
        assert_eq!(
            history(&app),
            (0, 2),
            "the switch, then the Q turn, in Redo"
        );
        assert_rollback_calls(&named_calls(&be, &rec));
    }

    // Two knob-turn probes:
    // A → B, the host ignores the switch; two polls later band 1's GAIN knob is turned (its write
    // moves the gain to the turn's own set) and either held across the switch's adopting poll or
    // released before it. The switch's set resolves Ignored at that poll (its 47 other writes
    // timed out) and its `HostChanged` steps back the turn and then the switch, before the re-read:
    // A live exactly, B's content exactly the other slot, the switch and then the turn in Redo.
    // The calls: the held press's end (held only), the turn's Undo (band 1's gain back to B's
    // −3 dB: 27 / 60 = 0.45), then the switch's step (`assert_rollback_calls`). The held knob's
    // later move and release send nothing; once the host has confirmed A, Redo twice gives B with
    // the turn.
    #[test]
    fn fix_ab_close_p1_a_knob_turn_on_an_ignored_switch_loses_nothing() {
        use sauceeq_ui::app::Message;
        use sauceeq_ui::backend::SlotLetter;
        for held in [true, false] {
            let AbRig {
                be,
                rec,
                a,
                b_slot,
                mut app,
            } = ab_rig();
            app.update(Message::SwitchSlot);
            let switch_set = be.newest_set();
            for _ in 0..2 {
                assert!(!be.poll_host());
                app.update(Message::HostChanged);
            }
            knob(&mut app, KnobId::Gain, KnobAction::BeginEdit);
            knob(&mut app, KnobId::Gain, KnobAction::Set(0.8));
            if !held {
                knob(&mut app, KnobId::Gain, KnobAction::EndEdit);
            }
            let made = app.state().snapshot.clone();
            assert!(be.newest_set() > switch_set, "held {held}: the turn's set");
            for _ in 2..CONFIRM_POLLS {
                assert!(!be.poll_host(), "held {held}: waiting");
                app.update(Message::HostChanged);
                let seen = (app.state().ab.active, history(&app));
                assert_eq!(seen, (SlotLetter::B, (2, 0)), "held {held}");
            }
            lock(&rec.calls).clear();
            assert!(be.poll_host(), "held {held}: the switch's writes adopted");
            assert_eq!(be.set_outcome(switch_set), SetOutcome::Ignored);
            app.update(Message::HostChanged);
            let stored = be.ab_slots();
            let state = app.state();
            let got = (stored.active, &stored.other, &state.snapshot, history(&app));
            let want = (SlotLetter::A, &b_slot, &a, (0, 2));
            assert_eq!(got, want, "held {held}: taken back, both slots whole");
            assert_eq!(app.state().ab, stored);
            assert!(app.state().undo.future[1].is_switch(), "the switch next");
            let calls = named_calls(&be, &rec);
            let start = usize::from(held);
            if held {
                let first = (calls[0].0, calls[0].1.as_str());
                assert_eq!(first, ("end", "band_gain_1"), "the held press ended first");
            }
            let g = "band_gain_1";
            let turn_back: Vec<(&str, &str)> = (calls[start..start + 3].iter())
                .map(|(k, i, _)| (*k, i.as_str()))
                .collect();
            assert_eq!(turn_back, [("begin", g), ("set", g), ("end", g)]);
            let gain = calls[start + 1].2;
            assert!((gain - 0.45).abs() <= 1e-6, "B's −3 dB: {gain}");
            assert_rollback_calls(&calls[start + 3..]);
            lock(&rec.calls).clear();
            if held {
                knob(&mut app, KnobId::Gain, KnobAction::Set(0.3));
                knob(&mut app, KnobId::Gain, KnobAction::EndEdit);
                assert!(
                    lock(&rec.calls).is_empty(),
                    "the dropped turn sends nothing"
                );
            }
            assert!(!be.poll_host(), "held {held}: the host holds A");
            app.update(Message::HostChanged);
            assert!(!be.writes_pending(), "held {held}: A confirmed");
            app.update(Message::Redo);
            app.update(Message::Redo);
            let state = app.state();
            let redone = (state.ab.active, &state.snapshot, &state.ab.other);
            assert_eq!(redone, (SlotLetter::B, &made, &a), "held {held}: Redo all");
        }
    }

    // `writes_pending` is true from a host parameter's UI write —
    // the gesture still open too — until the host's echo confirms it, or until the poll that
    // adopts the host's own value: the (CONFIRM_POLLS + 1)th after the gesture ended (through
    // the CONFIRM_POLLS-th the write still waits, `host_watch_separates_host_changes_from_echoes`).
    // While the gesture is open the polls do not count. UI-only and Solo writes are no host
    // writes.
    #[test]
    fn fix_ab_confirm_writes_pending_until_confirmed_or_timed_out() {
        let (be, rec) = backend(SauceEqParams::default());
        let freq = ParamId::Band(b(0), BandParam::Freq);
        assert!(!be.writes_pending(), "nothing written");
        be.set(ParamId::PianoDisplay, ParamValue::Bool(true));
        be.set(ParamId::Band(b(0), BandParam::Solo), ParamValue::Bool(true));
        assert!(!be.writes_pending(), "no host parameter");
        be.begin_edit(freq);
        be.set(freq, ParamValue::Float(2000.0));
        assert!(be.writes_pending(), "right after the write");
        for _ in 0..3 * CONFIRM_POLLS {
            assert!(!be.poll_host());
        }
        assert!(be.writes_pending(), "gesture open: the polls do not count");
        be.end_edit(freq);
        flush_echoes(&rec);
        assert!(be.writes_pending(), "applied, not yet polled");
        assert!(!be.poll_host());
        assert!(!be.writes_pending(), "confirmed by the echo");
        // A write the host never applies.
        be.begin_edit(freq);
        be.set(freq, ParamValue::Float(500.0));
        be.end_edit(freq);
        lock(&rec.calls).clear();
        for poll in 1..=CONFIRM_POLLS {
            assert!(!be.poll_host());
            assert!(be.writes_pending(), "poll {poll}: still waiting");
            // A re-read (another parameter's host change) still gives the UI's value, the
            // CONFIRM_POLLS-th poll included: the outcome is known before the host's value shows.
            let hz = be.read_all().bands[0].params.freq_hz;
            assert!((hz - 500.0).abs() < 0.01, "poll {poll}: {hz}");
        }
        assert!(be.poll_host(), "the echo timeout adopts the host's value");
        assert!(!be.writes_pending(), "timed out");
        assert!((be.read_all().bands[0].params.freq_hz - 2000.0).abs() < 0.01);
    }

    // The editor closing with a panel knob turn held (issue #18): band 1 used, its Gain knob
    // pressed and turned, then the app dropped as the window's close drops it. The host side sees
    // the whole gesture on `band_gain_1` — begin, the turn's set, end — and nothing else.
    #[test]
    fn closing_the_editor_with_a_knob_held_ends_its_host_gesture() {
        let (be, rec) = backend(SauceEqParams::default());
        let be = Arc::new(be);
        let used = ParamId::Band(b(0), BandParam::Used);
        be.begin_edit(used);
        be.set(used, ParamValue::Bool(true));
        be.end_edit(used);
        flush_echoes(&rec);
        assert!(!be.poll_host(), "band 1 used, confirmed");
        let mut app = sauceeq_ui::app::SauceApp::new(be.clone());
        lock(&rec.calls).clear();
        knob(&mut app, KnobId::Gain, KnobAction::BeginEdit);
        knob(&mut app, KnobId::Gain, KnobAction::Set(0.8));
        let held = named_calls(&be, &rec);
        let shape = |calls: &[(&'static str, String, f32)]| -> Vec<(&'static str, String)> {
            calls.iter().map(|(k, id, _)| (*k, id.clone())).collect()
        };
        let gain = || "band_gain_1".to_owned();
        assert_eq!(shape(&held), [("begin", gain()), ("set", gain())], "held");
        drop(app);
        let calls = named_calls(&be, &rec);
        assert_eq!(
            shape(&calls),
            [("begin", gain()), ("set", gain()), ("end", gain())],
            "the drop ends the gesture"
        );
    }

    // The nine dynamics ids of band 1 write their host ids in begin/set/end with the host's
    // normalised value: switches 1 / 0; Range 9 dB → 39/60 = 0.65; Threshold −50 dBFS →
    // 30/80 = 0.375; Attack 10 % → 0.1; Release 90 % → 0.9; the corners as log2 Hz over
    // log2 10 … log2 20000: 300 Hz → log2 30 / log2 2000 = 0.447473, 3 kHz → log2 300 /
    // log2 2000 = 0.750409.
    #[test]
    fn dynamics_gestures_write_host_values() {
        use ParamValue::{Bool, Float};
        let band = |bp| ParamId::Band(b(0), bp);
        let cases = [
            (BandParam::Dynamic, Bool(true), "band_dyn_1", 1.0),
            (BandParam::Auto, Bool(false), "band_auto_1", 0.0),
            (BandParam::Range, Float(9.0), "band_range_1", 0.65),
            (
                BandParam::Threshold,
                Float(-50.0),
                "band_threshold_1",
                0.375,
            ),
            (BandParam::Attack, Float(10.0), "band_attack_1", 0.1),
            (BandParam::Release, Float(90.0), "band_release_1", 0.9),
            (BandParam::DetFree, Bool(true), "band_det_free_1", 1.0),
            (BandParam::DetLow, Float(300.0), "band_det_low_1", 0.447_473),
            (
                BandParam::DetHigh,
                Float(3000.0),
                "band_det_high_1",
                0.750_409,
            ),
            (BandParam::Sidechain, Bool(true), "band_sidechain_1", 1.0),
        ];
        for (bp, v, id, n) in cases {
            assert_gesture(band(bp), v, id, n);
        }
    }

    // `dynamics_live` returns exactly what the audio thread published: bands 3 and 24 their
    // three values, every other band `None`, a band published `None` again `None`; no host
    // call. Without the slots (tests, no audio) every band is `None`.
    #[test]
    fn dynamics_live_reads_the_published_values() {
        use crate::dynamics_live::DynamicsTap;
        use nice_plug_iced::iced::PollSubNotifier;
        use sauceeq_dsp::process::DynamicReadout;
        use sauceeq_ui::backend::DynamicsLive;
        let tap = DynamicsTap::new(PollSubNotifier::new());
        let (be, rec) = backend(SauceEqParams::default());
        assert_eq!(be.dynamics_live(b(2)), None, "no slots");
        let be = be.with_dynamics(tap.shared());
        let readout = |m, l, t| DynamicReadout {
            move_db: m,
            level_db: l,
            threshold_db: t,
        };
        tap.publish(|i| match i {
            2 => Some(readout(-4.5, -21.25, -30.0)),
            23 => Some(readout(2.0, -60.5, -47.75)),
            _ => None,
        });
        let live = |m, l, t| DynamicsLive {
            move_db: m,
            level_dbfs: l,
            threshold_dbfs: t,
        };
        assert_eq!(be.dynamics_live(b(2)), Some(live(-4.5, -21.25, -30.0)));
        assert_eq!(be.dynamics_live(b(23)), Some(live(2.0, -60.5, -47.75)));
        assert!(
            (0..24)
                .filter(|&i| i != 2 && i != 23)
                .all(|i| be.dynamics_live(b(i)).is_none())
        );
        tap.publish(|i| (i == 23).then(|| readout(1.0, -61.0, -47.75)));
        assert_eq!(be.dynamics_live(b(2)), None, "released to static");
        assert_eq!(be.dynamics_live(b(23)), Some(live(1.0, -61.0, -47.75)));
        assert!(lock(&rec.calls).is_empty(), "no host call");
    }

    // The stale rule on the UI's clock: blocks published every 400 ms (longer than the longest
    // host block) keep band 3's values; with no publication for 600 ms every band reads `None`
    // (499 ms still reads them, 500 ms does not); the next publication, even with unchanged
    // values, shows them again at once.
    #[test]
    fn dynamics_live_goes_none_when_publications_stop() {
        use crate::dynamics_live::DynamicsTap;
        use nice_plug_iced::iced::PollSubNotifier;
        use sauceeq_dsp::process::DynamicReadout;
        let tap = DynamicsTap::new(PollSubNotifier::new());
        let (be, _rec) = backend(SauceEqParams::default());
        let be = be.with_dynamics(tap.shared());
        let ms = Duration::from_millis;
        let block = || {
            tap.publish(|i| {
                (i == 2).then_some(DynamicReadout {
                    move_db: -4.5,
                    level_db: -21.25,
                    threshold_db: -30.0,
                })
            });
        };
        let t0 = Instant::now();
        block();
        assert!(be.dynamics_live_at(b(2), t0).is_some());
        for k in 1..=5 {
            block();
            assert!(
                be.dynamics_live_at(b(2), t0 + ms(400 * k)).is_some(),
                "block {k}"
            );
        }
        let last = t0 + ms(2000);
        assert!(be.dynamics_live_at(b(2), last + ms(499)).is_some());
        assert_eq!(be.dynamics_live_at(b(2), last + ms(500)), None);
        assert_eq!(be.dynamics_live_at(b(2), last + ms(600)), None);
        assert!((0..24).all(|i| be.dynamics_live_at(b(i), last + ms(600)).is_none()));
        block();
        assert_eq!(
            be.dynamics_live_at(b(2), last + ms(601)).map(|l| l.move_db),
            Some(-4.5),
            "a new block reports again"
        );
    }

    // A host change to band 24's Range (watch slot 23 · 17 + 9 = 400) is reported by
    // `poll_host` and read by `read_all`; normalised 0.75 is +15 dB.
    #[test]
    fn host_range_change_on_band_24_is_seen() {
        assert_eq!(host_slot(ParamId::Band(b(23), BandParam::Range)), Some(400));
        assert_eq!(host_slot(ParamId::Band(b(0), BandParam::DetHigh)), Some(15));
        assert_eq!(
            host_slot(ParamId::Band(b(0), BandParam::Sidechain)),
            Some(16)
        );
        assert_eq!(host_slot(ParamId::Band(b(1), BandParam::Used)), Some(17));
        let (be, _) = backend(SauceEqParams::default());
        assert!(!be.poll_host());
        host_apply(be.params.bands[23].range.as_ptr(), 0.75);
        assert!(be.poll_host(), "band 24 range moved");
        let snap = be.read_all();
        assert_eq!(snap.dynamics[23].range_db, 15.0);
        assert_eq!(snap.dynamics[22].range_db, -6.0);
    }

    // `read_all` reads every dynamics value the host holds; the corners come back raw from
    // log2 (no 6-digit rounding), within 1e-6 relative of the Hz written.
    #[test]
    fn read_all_reads_the_dynamics() {
        let mut params = SauceEqParams::default();
        let band = &mut params.bands[2];
        band.dynamic = BoolParam::new("d", true);
        band.auto = BoolParam::new("a", false);
        band.det_free = BoolParam::new("f", true);
        let float = |p: &FloatParam, v: f32| FloatParam::new("x", v, p.range());
        band.range = float(&band.range, 9.0);
        band.threshold = float(&band.threshold, -50.0);
        band.attack = float(&band.attack, 10.0);
        band.release = float(&band.release, 90.0);
        band.det_low = float(&band.det_low, 300f64.log2() as f32);
        band.det_high = float(&band.det_high, 3000f64.log2() as f32);
        band.sidechain = BoolParam::new("s", true);
        let (be, _) = backend(params);
        let snap = be.read_all();
        let d = snap.dynamics[2];
        assert!(d.on && !d.auto && d.free && d.sidechain);
        assert_eq!(
            snap.dynamics.iter().filter(|d| d.sidechain).count(),
            1,
            "band 3 only"
        );
        assert_eq!(
            (d.range_db, d.threshold_db, d.attack_pct, d.release_pct),
            (9.0, -50.0, 10.0, 90.0)
        );
        for (got, want) in [(d.low_hz, 300.0), (d.high_hz, 3000.0)] {
            assert!((got - want).abs() <= 1e-6 * want, "{got} vs {want}");
        }
        let fresh = backend(SauceEqParams::default()).0.read_all();
        let defaults = BandDynamics::default();
        assert!(
            fresh
                .dynamics
                .iter()
                .all(|d| sauceeq_ui::preset::stored_dynamics_same(d, &defaults)),
            "a fresh instance reads the defaults"
        );
    }

    // `sidechain_present` reads the slots' flag the plug-in sets at `activate`: `false` without
    // the slots and before any activation, then whatever the layout said, both ways.
    #[test]
    fn sidechain_present_follows_the_activated_layout() {
        use crate::dynamics_live::DynamicsTap;
        use nice_plug_iced::iced::PollSubNotifier;
        let tap = DynamicsTap::new(PollSubNotifier::new());
        let (be, rec) = backend(SauceEqParams::default());
        assert!(!be.sidechain_present(), "no slots");
        let be = be.with_dynamics(tap.shared());
        assert!(!be.sidechain_present(), "not activated");
        tap.set_sidechain(true);
        assert!(be.sidechain_present());
        tap.set_sidechain(false);
        assert!(!be.sidechain_present());
        assert!(lock(&rec.calls).is_empty(), "no host call");
    }

    const _: fn() = || {
        fn send_sync<T: Send + Sync + 'static>() {}
        send_sync::<PluginBackend>();
    };
}

/// The window's saved forms and choices.
#[cfg(test)]
mod window_tests;
