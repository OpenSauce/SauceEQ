//! `ParamBackend`: the only channel between the UI and the host, plus the [`MockBackend`] used by
//! interaction tests and the render harness.
//!
//! Every parameter change made by a gesture is bracketed by
//! [`ParamBackend::begin_edit`] / [`ParamBackend::end_edit`] once per gesture,
//! so host undo and automation recording see one gesture. The UI never sees
//! `nih_plug` / `nice_plug` and never handles string parameter ids.

pub mod ab;
pub mod mock;
pub mod params;

use std::sync::Arc;

use sauceeq_dsp::band::BandId;

use crate::window::{PhysicalSize, Scaling, UiSize, WindowState};

pub use ab::{AbKept, AbSlots, PendingSwitch, SlotLetter};
pub use mock::{Call, MockBackend};
pub use params::{
    AnalyzerParam, AnalyzerRange, AnalyzerResolution, AnalyzerSettings, AnalyzerSpeed, BandParam,
    BandSlot, DisplayRange, DisplaySwitch, DisplaySwitches, EqSnapshot, OutputParam, OutputState,
    ParamId, ParamValue,
};

/// The instance's preset name, kept with the saved session, and nothing else
/// ([`ParamBackend::preset_name_port`]): what a preset save that returns after the editor closed
/// may still touch. Any thread; the instance's, not the window's.
pub trait PresetNamePort: Send + Sync + 'static {
    /// The name of the preset the instance is on ([`ParamBackend::preset_name`]).
    fn preset_name(&self) -> Option<String>;
    /// Records the preset's name (`None`: none). No host parameter; an editor open on the
    /// instance sees it as a name changed behind its back.
    fn set_preset_name(&self, name: Option<&str>);
}

/// One dynamic band's live values, as the audio thread last published them
/// ([`ParamBackend::dynamics_live`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynamicsLive {
    /// How far the band's gain has moved from its static value now, in dB (0 at rest).
    pub move_db: f64,
    /// The detector's level now, in dBFS.
    pub level_dbfs: f64,
    /// The threshold in use now, in dBFS: the manual one, or Auto's.
    pub threshold_dbfs: f64,
}

/// The UI's view of the host.
///
/// Implemented by the plugin's `PluginBackend` (M7) and by [`MockBackend`].
/// All methods take `&self`: implementations use interior mutability so the
/// UI can hold the backend as `Arc<dyn ParamBackend>`.
pub trait ParamBackend: Send + Sync + 'static {
    /// Snapshot of every parameter the UI mirrors (bands, output, analyzer
    /// settings, display).
    fn read_all(&self) -> EqSnapshot;
    /// Monotonic counter bumped whenever the host changed a value behind the
    /// UI's back (automation, preset load, host undo).
    fn generation(&self) -> u64;
    /// Opens a gesture on `p`.
    fn begin_edit(&self, p: ParamId);
    /// Sets `p` to a plain value; the backend normalises.
    fn set(&self, p: ParamId, v: ParamValue);
    /// Closes the gesture on `p`.
    fn end_edit(&self, p: ParamId);
    /// The gesture just begun on `band`'s Slope is a drag (the slope menu's current-row drag,
    /// and the box's value drag once it moves a Slope; never a wheel notch, a pick or typed
    /// entry): the plug-in tells
    /// the audio thread, which rate-limits the slope while the drag is live (#40). Live until
    /// that Slope gesture's [`ParamBackend::end_edit`] or the editor closes. No host parameter,
    /// no undo state. Default: nothing.
    fn slope_drag_began(&self, band: BandId) {
        let _ = band;
    }
    /// `band`'s live dynamics values ([`DynamicsLive`]); `None` while the band is static, unused,
    /// or no audio has run it yet. UI thread; read each frame, no host parameter, no gesture, no
    /// generation bump. Default: `None` (a backend without live values).
    fn dynamics_live(&self, band: BandId) -> Option<DynamicsLive> {
        let _ = band;
        None
    }
    /// Whether the plug-in's active audio layout has a sidechain input (the host offered one at
    /// activation); `false` before any activation. A host that routes nothing into an offered
    /// sidechain still reads `true` (it plays silence). UI thread; no host parameter. Default:
    /// `false` (a backend without audio).
    fn sidechain_present(&self) -> bool {
        false
    }
    /// The window's size (UI units), scaling and system scale now (`crate::window`):
    /// the instance's model, which every resize, reopen and choice goes
    /// through.
    fn window_state(&self) -> WindowState;
    /// The user chose `scaling` (a row of the scaling list): the same UI size at it,
    /// the window resized to match. `false` (nothing changes) when the window would pass the
    /// 8192 px ceiling at it. A host that refuses or ignores the resize keeps its window: the
    /// scaling still applies and the UI size becomes the window's size ÷ the new scale (the
    /// approach note's §2). The choice becomes the new-instance default for this system
    /// scale. UI thread only; no host parameter, no gesture.
    fn choose_step(&self, scaling: Scaling) -> bool;
    /// The user chose a window size (a row of the size list), in UI units: the window resized to
    /// it, at least the minimum and at most the ceiling; returns the state that gives. As for
    /// [`ParamBackend::choose_step`], a host that keeps its window keeps the size, and the choice
    /// becomes the new-instance default for this system scale.
    fn choose_size(&self, size: UiSize) -> WindowState;
    /// The usable size (physical px) of the monitor the window is on, asked now; `None` when it
    /// is unknown (no display, an error, a test). Call it when a list opens, on the UI thread
    /// only, never per frame.
    fn monitor_size(&self) -> Option<PhysicalSize>;
    /// The name of the preset the instance is on, kept with the saved session;
    /// `None` when none was loaded (also a session saved before presets existed).
    fn preset_name(&self) -> Option<String>;
    /// Records the loaded preset's name (`None`: none). UI thread only; no host parameter.
    fn set_preset_name(&self, name: Option<&str>);
    /// A handle on the instance's preset name alone, for the preset save worker: any thread,
    /// lives as long as the instance, and never keeps this backend (the window's) alive.
    fn preset_name_port(&self) -> Arc<dyn PresetNamePort>;
    /// The Help menu's switches kept with the saved session; all on when a
    /// switch was never saved (a new instance, a session saved before they existed).
    fn display_switches(&self) -> DisplaySwitches;
    /// Records the switches. UI thread only; no host parameter, no gesture, no generation bump.
    fn set_display_switches(&self, switches: DisplaySwitches);
    /// The A/B pair the instance keeps: the live
    /// slot's letter and the other slot's content. A new instance, and a session reload, gives A
    /// live and B = `EqSnapshot::default()`; the pair survives the editor closing.
    fn ab_slots(&self) -> AbSlots;
    /// Records the A/B pair. UI thread only; no host parameter, no gesture, no generation bump,
    /// not saved with the session (C1). The live slot itself travels through
    /// [`ParamBackend::set`] as every edit does.
    fn set_ab_slots(&self, slots: &AbSlots);
    /// The record of a slot transition stored with the pair before its host writes were known to
    /// be taken ([`PendingSwitch`]): `None` unless the editor that made
    /// it closed before their outcome, and then the next editor resolves it (`SauceApp::new`).
    fn pending_switch(&self) -> Option<PendingSwitch>;
    /// Records (`Some`) or clears the record. Kept with the pair, in the same way: UI thread only,
    /// no host parameter, no gesture, no generation bump, not saved with the session (C1).
    fn set_pending_switch(&self, record: Option<&PendingSwitch>);
    /// Whether the host has not yet taken every write the UI sent:
    /// a host parameter's last UI write is neither echoed back by the host nor given up on (its
    /// host value adopted after the echo timeout). While it is true the app refuses a further A/B
    /// switch, an Undo / Redo of a switch, Copy and a preset load, so at most one switch's set of
    /// host events is queued and no slot transition rests on values the host may still drop.
    fn writes_pending(&self) -> bool;
    /// The serial of the newest bracketed set of host writes: a set
    /// begins with a [`ParamBackend::begin_edit`] on a host parameter while no gesture is open, so
    /// one `apply_changes_through` call is one set. 0 before the first; a call that sends nothing
    /// leaves it as it was.
    fn newest_set(&self) -> u64;
    /// What became of the set `set` ([`ParamBackend::newest_set`]'s serial), counting each host
    /// parameter whose last UI write belongs to it.
    fn set_outcome(&self, set: u64) -> SetOutcome;
    /// The output meter's linear sample peaks (L, R) of what left the plug-in since the last call,
    /// emptying them; `[0.0; 2]` without audio. Each is
    /// finite and ≥ 0. UI thread only; no host parameter, no gesture, no generation bump.
    fn take_output_peaks(&self) -> [f32; 2];
    /// The instance's main-output channel count, 1 (mono) or 2 (stereo), as its last
    /// activation set it (one meter track with one channel). A backend
    /// without channel information is stereo. UI thread; read each frame, so a re-activation
    /// shows on the next one.
    fn output_channels(&self) -> usize {
        2
    }
    /// The Gain-Q switch: one setting per
    /// instance, not per band and not a host parameter. Off in a new instance, the fresh start's
    /// value (measured: the gear unlit, a dot drag leaves Q); the instance keeps it across
    /// editor closes. Called from the UI thread only.
    fn gain_q(&self) -> bool;
    /// Records the Gain-Q switch. UI thread only; no host parameter, no gesture, no generation
    /// bump, not saved with the session — the gear's click is measured to change no host port
    /// and not the state chunk — and no undo
    /// state, as it is in no [`EqSnapshot`].
    fn set_gain_q(&self, on: bool);
}

/// What became of one bracketed set of host writes ([`ParamBackend::set_outcome`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetOutcome {
    /// A write of the set still awaits the host, or one of its gestures is still open.
    Pending,
    /// The host confirmed every write still counted for the set.
    Applied,
    /// Some writes confirmed, some timed out (the host's own value adopted): what host automation
    /// overriding one parameter of the set looks like.
    Mixed,
    /// Every write still counted for the set timed out: the host took none of it.
    Ignored,
    /// No write is counted for the set: it wrote nothing, later sets overwrote every write, or
    /// the serial is not one the backend gave.
    Superseded,
}
