//! `SauceApp`: the application root the plugin window and the render harness
//! both drive.
//!
//! It owns the UI's [`EqState`] and the [`ParamBackend`] it talks to the host
//! through. The render harness builds it on a [`MockBackend`](crate::backend::MockBackend)
//! and renders [`SauceApp::view`], so a scene proves what the plugin shows; the smoke tests
//! (`smoke_tests.rs`) drive it through iced's `UserInterface` with real mouse events.
//!
//! Spike generation: alongside the real state the app can carry
//! a **throwaway** [`Spike`] (the synthetic 24-band scene, the canvas caches
//! and the frame metrics; [`SauceApp::with_spike_scene`]). The plugin editor
//! turns it on, the scene library never does, so every scene draws the real
//! display ([`graph::view`]). What the spike fixes for good is the **redraw policy**
//! every later drawing task follows:
//!
//! - `Message::Tick` comes from `iced::window::frames()` (one per frame the
//!   shell actually drew). While something animates (the analyzer here), the
//!   app subscribes to it, advances the animation and clears only the layers
//!   that changed; that redraw produces the next tick. When nothing animates the
//!   subscription is dropped and an idle window does not redraw at all.
//!   `IcedNiceSettings::always_redraw` stays `false`.
//! - Every state change clears exactly the caches it affects (see
//!   [`SauceApp::update`]); nothing else is ever regenerated. Regeneration
//!   itself is coalesced to one per frame by the shell (`graph/widget` docs).
//! - Metrics are logged to stderr once per second (`sauceeq-s2 …` lines) from
//!   the canvas `draw`, i.e. only while frames are drawn: an idle window logs
//!   nothing at all, and the headless harness never draws twice, so it stays
//!   silent.
//!
//! The live analyzer follows that policy; its wake path is documented in `sauceeq-plugin`'s `editor.rs`.

use std::fmt;
use std::sync::Arc;
use std::time::Instant;

use iced::widget::Stack;
use iced::{Element, Length, Size, Subscription, window};
use sauceeq_dsp::band::BandId;

use crate::analyzer_view::{AnalyzerView, BoxedSource, resolution_of};
use crate::backend::ab::{through_host, with_ui_of};
use crate::backend::{
    AbSlots, BandParam, DisplayRange, EqSnapshot, OutputParam, ParamBackend, ParamId, ParamValue,
    PendingSwitch, PresetNamePort, SetOutcome,
};
use crate::bar::BarState;
use crate::entry;
use crate::graph;
use crate::graph::draw::analyzer::Spectra;
use crate::graph::interaction::Action;
use crate::graph::interaction::constants::WHEEL_UNDO_GROUP_MS;
use crate::graph::widget::{self, GraphEvent, Layers, Metrics, SpikeScene};
use crate::menus::context::{self, ContextMenu};
use crate::menus::range::{self, RangeMenu};
use crate::menus::{self, MenuKind, Menus};
use crate::model::apply::apply_changes_through;
use crate::model::undo::{Change, SavePin, UndoEntry, UndoStack, WheelSource};
use crate::model::{EqState, apply_snapshot_through, slots_equal};
use crate::panel;
use crate::param_display;
use crate::preset::{
    self, Preset, PresetError, STORED_FREQ_Q_REL, STORED_GAIN_ABS, stored_slope_same,
};
use crate::regions::Regions;

/// Spike-only measurement switch: `SAUCEEQ_SPIKE_FILLS=selected` fills only the
/// selected band instead of every band (the
/// worst case the spec's scene asks for). Removed with the model task.
const ENV_FILLS: &str = "SAUCEEQ_SPIKE_FILLS";

/// Spike-only: `SAUCEEQ_SPIKE_LOG=<path>` appends every metrics line to that
/// file as well as stderr, for hosts that swallow a plugin's stderr (Qtractor's
/// "capture standard output" option). Removed with the model task.
const ENV_LOG: &str = "SAUCEEQ_SPIKE_LOG";

/// Spike-only: `SAUCEEQ_SPIKE_ANALYZER=0` stops the analyzer placeholder, so
/// nothing animates, the frames subscription is not installed and the window
/// must not redraw on its own (idle check: no `sauceeq-s2` line is written
/// until an input event draws a frame, whose `interval max` is the idle gap).
const ENV_ANALYZER: &str = "SAUCEEQ_SPIKE_ANALYZER";

/// The write a save hands to its worker thread: [`preset::Store::save_under`] (tests put a
/// write of their own in its place, `SauceApp::set_preset_writer`).
pub(crate) type PresetWriter =
    Arc<dyn Fn(&preset::Store, &str, &Preset) -> Result<String, PresetError> + Send + Sync>;

/// The name a save writes, resolved when its write starts ([`SaveQueue::resolve`]).
#[derive(Debug, Clone, PartialEq, Eq)]
enum SaveName {
    /// The save field's Enter: the name typed.
    Typed(String),
    /// The bar's `Save`: the loaded preset's name as the bar shows it when the write starts —
    /// the name an earlier save of the same load wrote under, if one did, else this, the name
    /// shown at the click.
    Loaded(String),
}

/// A save taken on the click: the click's state, the history position of that state
/// ([`UndoStack::pin`]), the load generation the click saw ([`Saves::generation`]), and what
/// its write needs (the store, the write).
struct SaveJob {
    id: u64,
    name: SaveName,
    preset: Preset,
    pin: SavePin,
    generation: u64,
    store: Option<preset::Store>,
    writer: PresetWriter,
}

/// A save's write that has returned: the name it wrote under (resolved at its start) and its
/// result, with what the app applies it with.
struct SaveDone {
    id: u64,
    typed: bool,
    name: String,
    pin: SavePin,
    generation: u64,
    written: Result<String, PresetError>,
}

impl SaveDone {
    fn of(job: SaveJob, name: String, written: Result<String, PresetError>) -> Self {
        SaveDone {
            id: job.id,
            typed: matches!(job.name, SaveName::Typed(_)),
            name,
            pin: job.pin,
            generation: job.generation,
            written,
        }
    }
}

/// The editor has closed (`Drop for Saves`): the worker applies what only the session has.
struct Detached {
    /// The load generation at the close: later writes of the same load still name the session.
    generation: u64,
    /// The session's name as the saves left it; a name changed by anyone else since (a session
    /// restored, another editor) is left alone.
    host_name: Option<String>,
}

impl Detached {
    /// A write returned after the close: a successful one of the closing load sets the
    /// session's name, unless something else changed that name since; a failure goes to stderr.
    fn apply(&mut self, done: SaveDone, port: &dyn PresetNamePort) {
        match done.written {
            Ok(written) => {
                if done.generation == self.generation && port.preset_name() == self.host_name {
                    port.set_preset_name(Some(&written));
                    self.host_name = Some(written);
                }
            }
            Err(e) => eprintln!("sauceeq: preset \"{}\" not saved: {e}", done.name),
        }
    }
}

/// What the app and the save worker share ([`SaveQueue`]).
#[derive(Default)]
struct SaveShared {
    /// Saves not yet started, in click order.
    queue: std::collections::VecDeque<SaveJob>,
    /// A worker thread is running the queue.
    running: bool,
    /// Writes returned, not yet applied by the app, in click order.
    done: std::collections::VecDeque<SaveDone>,
    /// The name the last successful write wrote under, and its job's load generation.
    chain: Option<(u64, String)>,
    /// Set once the editor has closed.
    detached: Option<Detached>,
}

/// The save queue: the worker's as much as the window's, so the writes outlive the editor
/// ([`Saves`]).
#[derive(Default)]
struct SaveQueue {
    shared: std::sync::Mutex<SaveShared>,
    /// Signalled with each write returned (`SauceApp::settle_saves` waits on it).
    returned: std::sync::Condvar,
}

impl SaveQueue {
    fn lock(&self) -> std::sync::MutexGuard<'_, SaveShared> {
        self.shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The name `job` writes, now that every earlier write has returned: a typed name as typed;
    /// a `Save`'s, the name the last earlier write of the same load wrote under (a `Save as` it
    /// queued behind), else the name shown at its click — never a name loaded since the click.
    fn resolve(shared: &SaveShared, job: &SaveJob) -> String {
        match &job.name {
            SaveName::Typed(name) => name.clone(),
            SaveName::Loaded(shown) => match &shared.chain {
                Some((generation, written)) if *generation == job.generation => written.clone(),
                _ => shown.clone(),
            },
        }
    }

    /// The worker: runs the queued writes one at a time in click order until the queue is
    /// empty. Each result goes to the app, or, once the editor has closed, is applied here
    /// ([`Detached::apply`]) through the instance's name handle (never the window's backend). A
    /// write that panics is a failed write; a name handle that panics loses that result's name
    /// (stderr once) and the queue runs on.
    fn run(&self, port: &dyn PresetNamePort) {
        loop {
            let (job, name) = {
                let mut shared = self.lock();
                let Some(job) = shared.queue.pop_front() else {
                    shared.running = false;
                    return;
                };
                let name = Self::resolve(&shared, &job);
                (job, name)
            };
            let written = match &job.store {
                Some(store) => {
                    let write = || (job.writer)(store, &name, &job.preset);
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(write)).unwrap_or_else(
                        |_| {
                            Err(PresetError::Io(
                                std::io::ErrorKind::Other,
                                "the save's write ended without writing".to_owned(),
                            ))
                        },
                    )
                }
                None => Err(PresetError::Io(
                    std::io::ErrorKind::NotFound,
                    "no preset folder".to_owned(),
                )),
            };
            let mut shared = self.lock();
            if let Ok(written) = &written {
                shared.chain = Some((job.generation, written.clone()));
            }
            let done = SaveDone::of(job, name, written);
            match shared.detached.as_mut() {
                Some(detached) => {
                    let name = done.name.clone();
                    let apply = || detached.apply(done, port);
                    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(apply)).is_err() {
                        eprintln!("sauceeq: preset \"{name}\" saved; the session's name not set");
                    }
                }
                None => {
                    shared.done.push_back(done);
                    self.returned.notify_all();
                }
            }
        }
    }
}

/// The preset saves off the UI thread (so a save does not stutter the display): one write at a time on a worker thread
/// (the store's write syncs the file to disk, which can take hundreds of ms on a busy disk), the
/// later saves queued behind it in click order, so no two writes of one name ever run at once
/// and the last click's state is the one left in the file. The queue is shared with the worker:
/// writes queued or in flight when the editor closes still run, in order, and set the session's
/// name ([`Detached`]); the close never waits for them.
struct Saves {
    queue: Arc<SaveQueue>,
    /// The instance's preset name ([`ParamBackend::preset_name_port`]), the one thing of the
    /// host's the worker may touch: never the window's backend, whose close-time work (`Drop`)
    /// runs on the UI thread when the editor closes, a write in flight or not.
    port: Arc<dyn PresetNamePort>,
    writer: PresetWriter,
    /// Saves queued and not yet applied.
    pending: usize,
    next_id: u64,
    /// The load generation: changed by every path that changes the loaded preset other than a
    /// save's own result (a load, ‹ ›, an Undo / Redo or A/B rollback that brings back a name, a
    /// restored session, the editor's opening). A save's result names the bar and the session,
    /// and marks the history, only in the generation its click saw.
    generation: u64,
    /// The name each save not yet applied writes, in click order, resolved as
    /// [`SaveQueue::resolve`] will ([`Self::may_write`]).
    writing: Vec<Writing>,
    /// The longest a waiting [`Self::take`] waits for one write ([`SAVE_WAIT`]; shorter in the
    /// tests of a write that never returns in time).
    wait: std::time::Duration,
}

/// A save not yet applied and the name it writes ([`Saves::writing`]).
struct Writing {
    id: u64,
    generation: u64,
    /// A `Save` ([`SaveName::Loaded`]): its name follows an earlier write of its generation.
    loaded: bool,
    name: String,
}

impl Saves {
    fn new(backend: &dyn ParamBackend) -> Self {
        Saves {
            queue: Arc::default(),
            port: backend.preset_name_port(),
            writer: Arc::new(|store, name, preset| store.save_under(name, preset)),
            pending: 0,
            next_id: 0,
            generation: 0,
            writing: Vec::new(),
            wait: SAVE_WAIT,
        }
    }

    /// Whether a save not yet applied writes the preset `name` (equal ignoring case,
    /// [`preset::store::same_preset`]).
    fn may_write(&self, name: &str) -> bool {
        (self.writing.iter()).any(|w| preset::store::same_preset(&w.name, name))
    }

    /// Whether a save is queued or its result not yet applied (the frame ticks then look for
    /// its result).
    fn busy(&self) -> bool {
        self.pending > 0
    }

    /// Queues a save of `preset` as `name` and starts the worker if none runs; returns its id.
    /// A worker that cannot start fails every queued write.
    fn push(
        &mut self,
        name: SaveName,
        preset: Preset,
        pin: SavePin,
        store: Option<&preset::Store>,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.pending += 1;
        let (SaveName::Typed(written) | SaveName::Loaded(written)) = &name;
        self.writing.push(Writing {
            id,
            generation: self.generation,
            loaded: matches!(name, SaveName::Loaded(_)),
            name: written.clone(),
        });
        let mut shared = self.queue.lock();
        shared.queue.push_back(SaveJob {
            id,
            name,
            preset,
            pin,
            generation: self.generation,
            store: store.cloned(),
            writer: Arc::clone(&self.writer),
        });
        if !shared.running {
            let (queue, port) = (Arc::clone(&self.queue), Arc::clone(&self.port));
            let spawned = std::thread::Builder::new()
                .name("sauceeq-preset-save".to_owned())
                .spawn(move || queue.run(port.as_ref()));
            shared.running = spawned.is_ok();
            if spawned.is_err() {
                while let Some(job) = shared.queue.pop_front() {
                    let name = SaveQueue::resolve(&shared, &job);
                    let failed = Err(PresetError::Io(
                        std::io::ErrorKind::Other,
                        "the save's thread did not start".to_owned(),
                    ));
                    shared.done.push_back(SaveDone::of(job, name, failed));
                }
            }
        }
        id
    }

    /// The oldest returned write, if any (`wait`: waits for one, at most [`Self::wait`]).
    fn take(&mut self, wait: bool) -> Option<SaveDone> {
        if self.pending == 0 {
            return None;
        }
        let shared = self.queue.lock();
        let mut shared = if wait {
            let returned = &self.queue.returned;
            let waited = returned.wait_timeout_while(shared, self.wait, |s| s.done.is_empty());
            waited.unwrap_or_else(std::sync::PoisonError::into_inner).0
        } else {
            shared
        };
        let done = shared.done.pop_front()?;
        drop(shared);
        self.pending -= 1;
        self.writing.retain(|w| w.id != done.id);
        if let Ok(written) = &done.written {
            // The later `Save`s of its generation write under this name (`SaveQueue::resolve`).
            let later = self.writing.iter_mut();
            for w in later.filter(|w| w.loaded && w.generation == done.generation) {
                w.name.clone_from(written);
            }
        }
        Some(done)
    }
}

impl Drop for Saves {
    /// The editor closes: the writes queued or in flight carry on without it (no wait). Those
    /// already returned and not yet applied, and every later one, set the session's name as
    /// they would have ([`Detached::apply`]); what only the window has (the bar, the history's
    /// mark, the messages) goes with it.
    fn drop(&mut self) {
        let mut shared = self.queue.lock();
        let mut detached = Detached {
            generation: self.generation,
            host_name: self.port.preset_name(),
        };
        while let Some(done) = shared.done.pop_front() {
            detached.apply(done, self.port.as_ref());
        }
        shared.detached = Some(detached);
    }
}

/// The longest [`SauceApp::settle_saves`] waits for one write (the tests and scene steps).
const SAVE_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// What a `Save` did ([`SauceApp::save_preset`]) and what its write did when it returned
/// ([`SauceApp::poll_saves`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Saved {
    /// Written under this name (the file's spelling, [`preset::Store::save_under`]).
    Written(String),
    /// Nothing done: no saved preset is loaded (`Flat`) or a save refuses its name; the save
    /// field opens instead.
    ToField,
    /// The click's state and name handed to the save worker, or queued behind the write in
    /// flight ([`Saves`]); the write's result is applied when it returns.
    Queued,
    /// The write failed; nothing changed. `reported`: the error went to stderr (it is not the
    /// last one a save met).
    Failed {
        /// The error was written to stderr.
        reported: bool,
    },
}

/// What `Set as default` did ([`SauceApp::set_default_preset`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Defaulted {
    /// The marker now names the loaded preset.
    Set,
    /// `Flat` loaded: the marker is removed (none was there: nothing written).
    Cleared,
    /// The loaded preset already is the default: nothing written (no toggle).
    Unchanged,
    /// The name is dimmed: nothing done (the row is greyed, P-36).
    Dimmed,
    /// The loaded preset's file is gone or does not read: nothing done (the row is greyed, P-35
    /// rev. 1: the default is a file, and there is none to point at).
    NoFile,
    /// The write failed; nothing changed. `reported`: the error went to stderr (it is not the
    /// last one a Set as default met).
    Failed {
        /// The error was written to stderr.
        reported: bool,
    },
}

/// What the delete act did ([`SauceApp::delete_preset`]): what the confirm's wiring reads to
/// decide what it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub(crate) enum Deleted {
    /// A save still wrote after the wait (review B3): nothing touched; the act sets no message
    /// (the confirm's wiring shows the delete-failed message).
    Busy,
    /// The name is no longer the loaded one (or is `Flat`): nothing done.
    NotLoaded,
    /// The file removed, or already gone (`gone_before`: no failure, E-12 / F-4).
    Done {
        /// The file was gone before the act.
        gone_before: bool,
    },
    /// The file not removed (the delete-failed message shown, stderr once); nothing else changed.
    Failed,
}

/// Messages produced by the UI.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// The host may have changed parameters: re-read the snapshot if the
    /// backend's generation moved. Not wired to a subscription yet.
    HostChanged,
    /// A frame was presented; drives animation (analyzer ballistics later).
    Tick(Instant),
    /// Something happened on the display.
    Graph(GraphEvent),
    /// Pointer input on the display (`graph::Display`), with the display's size: `update`
    /// has no canvas bounds to build the `Layout` from.
    Interaction {
        event: graph::interaction::InputEvent,
        size: Size,
    },
    /// A panel knob's action (`panel::widget`), with the window size: `update` turns it into
    /// band changes with `panel::handle`.
    Panel {
        knob: panel::KnobId,
        action: crate::knob::KnobAction,
        size: Size,
    },
    /// A click on a panel button (`panel::buttons`), with the window size; the shape button and
    /// the slope text open and close their menus (`crate::menus`). On ⏻ it ends the gesture its
    /// press opened ([`Message::PanelPress`]).
    PanelButton {
        button: panel::PanelButton,
        size: Size,
    },
    /// A left press on a panel button that acts on its press (⏻: `panel::buttons::BypassHold`),
    /// with the window size.
    PanelPress {
        button: panel::PanelButton,
        size: Size,
    },
    /// A press of such a button ended off it (released elsewhere, the pointer left the window, a
    /// new press elsewhere): its change is taken back with no undo state.
    PanelCancel { button: panel::PanelButton },
    /// The pointer left the Dynamic switch's cell or the window while the block is held at the
    /// switch's press (`EqState::block_hold`): the block takes its width and place.
    PanelSwitchLeft,
    /// A wheel turn on the panel's slope text: its notches (up positive), Shift
    /// (`panel::widget::slope_wheel`) and its time, whole ms on the panel's own clock.
    PanelSlopeWheel { notches: f32, fine: bool, t_ms: u64 },
    /// A pointer input on a dynamics value well (`panel::dynamics::wells::Press`), with the window
    /// size: `panel::gesture::well`, or its typed field opened.
    PanelWell {
        well: panel::dynamics::wells::Well,
        input: panel::dynamics::wells::Input,
        size: Size,
    },
    /// The open dynamics well field's layer (`entry::dynamics`).
    DynEntry(entry::dynamics::Event),
    /// The open menu's layer: a row chosen or a press outside (`crate::menus`).
    Menu(menus::Event),
    /// The window was resized to this logical size (the editor persists it;
    /// the resize→draw latency is timed from the event in `graph/widget`).
    Resized(Size),
    /// A click on the lit Undo arrow (`bar`): back one undo state.
    Undo,
    /// A click on the lit Redo arrow (`bar`): forward one undo state.
    Redo,
    /// A click on ‹ (`bar`): load the previous preset of the list.
    PreviousPreset,
    /// A click on › (`bar`): load the next preset of the list.
    NextPreset,
    /// A click on `Save` (`bar`): the live state saved over the loaded preset, no undo state
    /// ([`SauceApp::save_preset`]); with `Flat` loaded, or a name a save refuses,
    /// [`Message::OpenSaveField`] instead.
    SavePreset,
    /// Opens the save field (Save as, or `Save` with no saved preset loaded) after everything
    /// open is closed ([`SauceApp::open_save_field`]).
    OpenSaveField,
    /// The save field's text, its Enter, Escape and click-away (`crate::entry::save`).
    SaveField(entry::save::Event),
    /// A click on "A/B" (`bar`): the other slot becomes live, one undo state
    /// ([`SauceApp::switch_slot`]).
    SwitchSlot,
    /// A click on the lit "Copy" (`bar`): the live slot is copied into the other one, no undo
    /// state ([`SauceApp::copy_slot`]).
    CopySlot,
    /// A click on the analyzer or the output value (`crate::hoverpanel`): it opens or closes that
    /// value's panel (a click only, never the hover).
    HoverPanel(crate::hoverpanel::Event),
    /// The pointer moved into another zone of the window (the window's root saw it,
    /// `graph::fades::watch`): the idle form's trigger (`graph::fades::Zone`).
    PointerZone(graph::fades::Zone),
    /// A drawer control's input (`crate::hoverpanel::controls`): a press, its moves, its release
    /// or its cancel, a wheel turn — handled by the control's drawer
    /// (`analyzer_panel`, `output_panel`).
    Drawer(crate::hoverpanel::Input),
    /// A shortcut pressed with no layer above the display taking the key (`crate::keys`);
    /// nothing while a layer owns the keyboard (`SauceApp::keyboard_taken`).
    Key(crate::keys::KeyCommand),
    /// An arrow key's press or release on the display, or the end of a hold (a mouse press, the
    /// focus loss): the selected bands' nudge (`crate::keys`, [`SauceApp::on_arrow`]).
    Arrow(crate::keys::ArrowEvent),
    /// Choose the display range, one undo state (none for the current range).
    DisplayRange(DisplayRange),
    /// The range drop-down's layer: open, a press outside or Escape, a row chosen
    /// (`crate::menus::range`; a row is [`Message::DisplayRange`]'s change).
    RangeMenu(range::Event),
    /// The analyzer drawer's choice lists' layer: a press outside or Escape, a row chosen
    /// (`crate::menus::analyzer`; handled in `app::analyzer_panel`).
    AnalyzerList(crate::menus::analyzer::Event),
    /// The parameter display's layer: the pointer on the box, a click on ⏻ or ✕, 🎧 held
    /// (`crate::param_display::input`).
    ParamDisplay(param_display::Event),
    /// The bottom strip's output controls (`bar`): a click on Bypass, the output-gain drag.
    Output(crate::bar::OutputEvent),
    /// The right-click menu's layer: a row chosen, or Escape / a press outside / focus loss
    /// (`crate::menus::context`; it opens on the display's `Action::ContextMenu`).
    ContextMenu(context::Event),
    /// The typed-entry layer (`crate::entry::layer`): the open field's text, its Enter, Escape,
    /// Tab and click-away.
    Entry(entry::Event),
    /// The typed-entry layer hosting an output gain or Depth field (`crate::entry::output`):
    /// its text, Enter, Escape, Tab and click-away.
    OutputEntry(entry::output::Event),
    /// A click on the top bar's light / dark button (`bar`): the window's colour mode becomes the
    /// other one, through [`SauceApp::set_mode`] alone.
    /// It carries no mode: the click flips whatever the app shows.
    FlipMode,
    /// A left press on the top bar's Help item (`bar`): the Help menu opens
    /// (`crate::menus::help`; its rows are [`Message::ContextMenu`]'s).
    OpenHelp,
    /// A left press on the resize grip (`bar`), or the `?` menu's `Window size` row: the window
    /// size list opens (`crate::menus::window_size`; its rows are
    /// [`Message::ContextMenu`]'s).
    OpenWindowSize(menus::window_size::Opener),
    /// A left press on the preset name (`bar`): the preset list opens on the listing read from
    /// disk now (`crate::menus::presets`; its rows are [`Message::ContextMenu`]'s).
    OpenPresets,
    /// A press or a key the window took while a failure message outside the save field showed
    /// (`bar::message::Layer`, which takes neither): the message goes;
    /// the press or key goes on to its own act.
    DismissFailure,
    /// The about view's layer (`crate::about`): Escape, focus loss or a press closed it, or a
    /// click on its link opens the project's page and closes it.
    About(crate::about::Event),
    /// The delete confirm's layer (`bar::confirm`): `Cancel` or `Delete` chosen in an opening.
    Confirm(crate::bar::confirm::Chosen),
}

/// Where undo states are recorded:
/// every parameter change made through the UI goes through [`UndoGate::apply`] or
/// [`UndoGate::change`]. A gesture is the span between the `BeginGesture` that opens parameters
/// and the `EndGesture` that leaves none open, however many messages it takes (a dot drag, a knob
/// turn), with the parameters an `ExtendGesture` of its owner adds (the wheel's Q during a dot
/// drag); a batch with no open gesture (a creation, a delete) is a gesture of its own.
/// Its undo state holds the parameters its batches changed, each from its value before the gesture's first
/// change to it to its value after the last: pushed at the first change, extended by the
/// later ones, dropped if the gesture ends with every parameter back at its start value. A
/// gesture that changes nothing pushes nothing (a click that only selects). Host changes never
/// come here, so no state holds them.
///
/// The open gesture belongs to the [`Owner`] whose non-empty `BeginGesture` opened it. A gesture
/// whose release was lost stays open until the gate closes it (`end_edit` for
/// every parameter it holds): when a non-empty `BeginGesture` or a one-shot change comes from
/// another owner (also when they share parameters) or from its own owner touching none of its
/// parameters, and before Undo / Redo. A continuing `SetBand` or an `EndGesture` is taken only
/// from the open gesture's owner; from any other source, or with nothing open, it is dropped, so
/// a closed gesture's owner sends nothing more.
///
/// Wheel notches on one target up to [`WHEEL_UNDO_GROUP_MS`] apart share one undo state
/// ([`UndoGate::apply_from`]): the host still sees each notch
/// as its own begin / set / end, only the history groups them. The open burst lives in the undo
/// stack ([`crate::model::undo::WheelGroup`]), which ends it on a push, a retraction, Undo, Redo
/// and a preset mark; the gate ends it on every other non-empty `BeginGesture`, and decides
/// whether a notch joins it. A burst whose notches bring every parameter back keeps its state,
/// with no net change: a joined notch skips the drop of a gesture back at its start
/// ([`UndoGate::finish`]).
#[derive(Debug, Default)]
struct UndoGate {
    /// Parameters an open gesture holds, across batches (`apply`'s rule: Begin adds, End
    /// removes every copy).
    open: Vec<ParamId>,
    /// The source that began the open gesture; `None` with nothing open.
    owner: Option<Owner>,
    /// Whether the open gesture already pushed its undo state (the newest one).
    pushed: bool,
    /// The open gesture when it is a self-contained wheel notch ([`UndoGate::apply_from`]):
    /// what [`UndoGate::record`] joins to the open burst and [`UndoGate::finish`] opens or
    /// refreshes it with.
    notch: Option<OpenNotch>,
}

/// A wheel event the gate carries out ([`UndoGate::apply_from`]): its wheel and its time, whole ms
/// on that wheel's clock (the display's `t_ms`, the box's `Event::Wheel::t_ms`, the panel's
/// `Message::PanelSlopeWheel::t_ms`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Notch {
    source: WheelSource,
    t_ms: u64,
}

/// A self-contained wheel notch whose gesture is open: its [`Notch`], the parameters its
/// `BeginGesture` named, and whether its change joined the open burst's state.
#[derive(Debug)]
struct OpenNotch {
    notch: Notch,
    params: Vec<ParamId>,
    joined: bool,
}

impl OpenNotch {
    /// Whether this notch's change joins `undo`'s open burst: the burst's state is the
    /// newest one, the notch comes from the same wheel, begins the burst's parameters or some of
    /// them, and follows the burst's last notch by at most [`WHEEL_UNDO_GROUP_MS`] (a time before
    /// it, a clock that started again, does not).
    // The gap between neighbours decides: <= 525 ms joins. "The same target" is the same
    // wheel and the same set of parameters begun, in any order; with several bands selected a
    // notch on another band of the selection begins the same set and joins; a notch beginning a
    // subset joins (the slope wheels begin only the slopes that change, so a band at its end drops
    // out mid-burst), one beginning another parameter (another band or field, Ctrl's gain, a
    // cut's slope) starts a new state; Shift on the same parameters joins. Under Proportional Q a
    // Bell's plain (Q) and Ctrl (gain) notches both begin [Gain, Q], so within the gap they join
    // one state.
    fn joins(&self, undo: &UndoStack) -> bool {
        let Some(group) = undo.wheel_group() else {
            return false;
        };
        let near = (self.notch.t_ms.checked_sub(group.last_ms))
            .is_some_and(|dt| dt <= WHEEL_UNDO_GROUP_MS);
        group.source == self.notch.source
            && group.at == undo.past.len()
            && self.params.iter().all(|p| group.params.contains(p))
            && near
    }
}

/// The source of a batch [`UndoGate`] carries out: the display's pointer (`graph::interaction`),
/// a panel knob (`panel::handle`, `panel::close_if_hidden`), a one-shot change (a panel
/// button, a menu row, the display range), or a held ⏻ press (`panel::buttons::BypassHold`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owner {
    Display,
    Panel,
    OneShot,
    /// A held press — ⏻, or the analyzer drawer's Freeze — its own owner, so any other source's
    /// change closes the hold first and never joins its undo state; a cancel can then always
    /// retract that state ([`UndoGate::revert`]).
    Hold,
    /// The bottom strip's output-gain drag (`bar::output::GainDrag`, [`SauceApp::on_bar_output`]).
    Bar,
    /// A value drag on the parameter box (`param_display::edit`, [`SauceApp::on_param_display`]).
    ParamDisplay,
    /// The output drawer's Depth slider (`app::output_panel`; never [`Owner::Bar`]).
    OutputPanel,
    /// The slope menu's drag on its current row (`menus::Event::Drag` … `DragEnd`): a gesture
    /// held across batches, its own owner so no one-shot change joins or continues it.
    Menu,
    /// A held arrow key ([`SauceApp::on_arrow`]): its gesture stays open across the repeats.
    Keys,
}

impl UndoGate {
    /// Carries out `actions` from `owner` with [`graph::interaction::apply`], one gesture at a
    /// time: the batch is cut after each `EndGesture` that leaves nothing open, so a press that
    /// ends a lost drag and then creates a band records two states, and before an action that
    /// closes a stale gesture. Cutting there keeps `apply`'s rules: nothing it opened in the batch
    /// is open at the cut. An `EndGesture` or a continuing `SetBand` from another source than the
    /// open gesture's owner is dropped.
    fn apply(
        &mut self,
        owner: Owner,
        actions: &[Action],
        eq: &mut EqState,
        backend: &dyn ParamBackend,
    ) {
        self.apply_from(owner, None, actions, eq, backend);
    }

    /// [`UndoGate::apply`] of a batch that `notch`, a wheel event, made (`None`: no wheel event).
    /// A notch whose batch is one self-contained gesture ([`lone_gesture`]) with nothing open
    /// after any stale close is a notch the history groups: its change joins the open
    /// burst's state ([`OpenNotch::joins`]: `extend_last` instead of `push`), and once its
    /// gesture ends with its state kept it opens a burst (or, joined, moves the burst's last
    /// notch to its time). Every other non-empty `BeginGesture` ends the burst. What the host is
    /// sent is the same either way.
    // Whatever else begins a
    // gesture between two notches ends the burst, also one that pushes nothing (a click on a panel
    // knob begins at once; a click on a dot begins nothing — its drag begins at the threshold — so
    // it ends nothing, as selection-only actions); a notch inside a held drag (`ExtendGesture`,
    // `SetBand`) stays in the drag's state and neither joins nor opens a burst; a notch that
    // changes nothing (at a clamp, the dot still sends begin / set / end) is no neighbour: it
    // neither joins, nor restarts, nor ends the burst.
    fn apply_from(
        &mut self,
        owner: Owner,
        notch: Option<Notch>,
        actions: &[Action],
        eq: &mut EqState,
        backend: &dyn ParamBackend,
    ) {
        let mut notch = notch.filter(|_| lone_gesture(actions));
        let mut chunk: Vec<Action> = Vec::new();
        for action in actions {
            if starts(action, eq).is_some_and(|touched| self.stale_for(owner, &touched)) {
                self.flush(&mut chunk, eq, backend);
                self.close(eq, backend);
            }
            match action {
                Action::BeginGesture(ids) => {
                    if !ids.is_empty() {
                        // The batch's one `BeginGesture` (`lone_gesture`): the notch's own if it
                        // opens a gesture of its own.
                        match notch.take() {
                            Some(notch) if self.open.is_empty() => {
                                let (params, joined) = (ids.clone(), false);
                                self.notch = Some(OpenNotch {
                                    notch,
                                    params,
                                    joined,
                                });
                            }
                            _ => eq.undo.end_wheel_group(),
                        }
                        self.owner = Some(owner);
                    }
                    // The slope menu's current-row drag is the one drag that moves a Slope
                    // today (the box's value drag does not yet, `param_display::edit`; once it
                    // does it reports here too): the plug-in rate-limits it while live (#40).
                    if matches!(owner, Owner::ParamDisplay | Owner::Menu) {
                        for p in ids {
                            if let ParamId::Band(band, BandParam::Slope) = *p {
                                backend.slope_drag_began(band);
                            }
                        }
                    }
                    self.open.extend(ids);
                    chunk.push(action.clone());
                }
                // A continuing batch naming the slopes of the menu's drag
                // (`Action::ContinueGesture`): taken only from the open gesture's owner and for
                // parameters it holds; otherwise dropped, so its `SetBand`s write only what a
                // continuing set may.
                Action::ContinueGesture(ids)
                    if self.owner != Some(owner) || !ids.iter().all(|p| self.open.contains(p)) => {}
                // The wheel's Q joins the open dot drag's gesture. Not a new gesture
                // (`starts` gives none, so no stale close): its parameters are held until the
                // gesture's `EndGesture` and its changes join the gesture's one undo state. Taken
                // only from the open gesture's owner, so a closed gesture's owner begins nothing.
                Action::ExtendGesture(_) if self.owner != Some(owner) => {}
                Action::ExtendGesture(ids) => {
                    self.open.extend(ids);
                    chunk.push(action.clone());
                }
                Action::EndGesture(_) if self.owner != Some(owner) => {}
                Action::EndGesture(ids) => {
                    let ids: Vec<ParamId> = ids
                        .iter()
                        .copied()
                        .filter(|p| self.open.contains(p))
                        .collect();
                    if ids.is_empty() {
                        continue;
                    }
                    self.open.retain(|p| !ids.contains(p));
                    chunk.push(Action::EndGesture(ids));
                    if self.open.is_empty() {
                        self.flush(&mut chunk, eq, backend);
                    }
                }
                Action::SetBand(band, _) | Action::SetDynamics(band, _)
                    if !self.continues(owner, &chunk, *band) => {}
                _ => chunk.push(action.clone()),
            }
        }
        self.flush(&mut chunk, eq, backend);
        // A self-contained notch's gesture ended in the batch (`finish` took it); nothing of it
        // outlives the batch.
        self.notch = None;
    }

    /// Whether a `SetBand` of `band` from `owner` after `chunk` belongs to the open gesture: it
    /// is `owner`'s, and `chunk` begins it or it holds a parameter of `band`.
    fn continues(&self, owner: Owner, chunk: &[Action], band: BandId) -> bool {
        let held = |p: &ParamId| matches!(p, ParamId::Band(b, _) if *b == band);
        self.owner == Some(owner)
            && (chunk.iter().any(|a| matches!(a, Action::BeginGesture(_)))
                || self.open.iter().any(held))
    }

    /// Whether the open gesture is stale for a new gesture or one-shot from `owner` touching
    /// `touched`: it holds parameters, `touched` names some, and it belongs to another source or
    /// holds none of them.
    // A display wheel notch while a knob turn is held is another
    // owner's gesture: it ends the turn, and the knob's later Sets do nothing.
    fn stale_for(&self, owner: Owner, touched: &[ParamId]) -> bool {
        !self.open.is_empty()
            && !touched.is_empty()
            && (self.owner != Some(owner) || !touched.iter().any(|p| self.open.contains(p)))
    }

    /// Carries out `chunk` (emptied) and records what it changed.
    fn flush(&mut self, chunk: &mut Vec<Action>, eq: &mut EqState, backend: &dyn ParamBackend) {
        if chunk.is_empty() {
            return;
        }
        let before = eq.snapshot.clone();
        graph::interaction::apply(chunk, eq, backend);
        chunk.clear();
        self.record(eq, &before);
    }

    /// Records what moved `eq` from `before` in the open gesture's state: pushed at the
    /// gesture's first change, extended by the later ones (a host change between them is in
    /// neither snapshot pair, so it is not recorded). A wheel notch that joins the open burst
    /// ([`OpenNotch::joins`]) extends the burst's state instead of pushing. With nothing open the
    /// gesture is over ([`UndoGate::finish`]); returns whether it ended here with its state kept.
    fn record(&mut self, eq: &mut EqState, before: &EqSnapshot) -> bool {
        if self.pushed {
            eq.undo.extend_last(before, &eq.snapshot);
        } else {
            let entry = UndoEntry::between(before, &eq.snapshot);
            if !entry.changes.is_empty() {
                match self.notch.as_mut() {
                    Some(n) if n.joins(&eq.undo) => {
                        n.joined = true;
                        eq.undo.extend_last(before, &eq.snapshot);
                    }
                    _ => eq.undo.push(entry),
                }
                self.pushed = true;
            }
        }
        if self.pushed {
            eq.undo.past.last_mut().into_iter().for_each(solo_stays_off);
        }
        self.open.is_empty() && self.finish(eq)
    }

    /// Ends the gesture: its state is dropped if every parameter is back at its start value, and
    /// it has no owner any more. A held ⏻ press ([`Owner::Hold`]) that ends — on a release on ⏻
    /// too — with every parameter at its value before the press (the host put it back) leaves
    /// what a cancel leaves ([`UndoGate::revert`]): no state, the redo history and "Copy" as
    /// before the press.
    ///
    /// A self-contained wheel notch's end ([`UndoGate::apply_from`]) whose state is kept opens a
    /// burst on it, or, joined, moves the burst's last notch to its time. A joined notch never
    /// reaches the drop (`discard_last_if_noop`): one that brought every parameter back leaves
    /// the burst's state holding no net change, and the burst open.
    // A gesture that ends exactly where it started drops its state, but the redo history its
    // first change cleared stays cleared and "Copy" stays lit. A joined wheel notch is the
    // exception: a burst whose notches cancel bit for bit keeps its state (its Undo changes no
    // value and the host sees nothing). The same when the burst follows anything other than the
    // pointer's travel, as a burst starts at its first notch.
    // Returns whether the gesture's state is kept (`false` when it pushed none).
    fn finish(&mut self, eq: &mut EqState) -> bool {
        let mut kept = false;
        if self.pushed {
            let back = |e: &UndoEntry| e.is_back_in(&eq.snapshot);
            let joined = self.notch.as_ref().is_some_and(|n| n.joined);
            if self.owner == Some(Owner::Hold) && eq.undo.past.last().is_some_and(back) {
                // The hold's own owner: the newest state is its push alone.
                eq.undo.retract_last();
            } else {
                kept = joined || !eq.undo.discard_last_if_noop();
            }
        }
        if let Some(n) = self.notch.take().filter(|_| kept) {
            if n.joined {
                eq.undo.refresh_wheel_group(n.notch.t_ms);
            } else {
                eq.undo
                    .open_wheel_group(n.notch.source, &n.params, n.notch.t_ms);
            }
        }
        self.pushed = false;
        self.owner = None;
        kept
    }

    /// Takes back the held ⏻ press's open gesture ([`Owner::Hold`], a press ending off the
    /// button): each parameter of `back` it holds is set to its value inside the
    /// gesture, except on a band no longer used (deleted by the host meanwhile: it stays
    /// `used = false`, `enabled = false`), then the gesture ends and its undo
    /// state is retracted with no trace (the redo history and "Copy" as before it,
    /// `UndoStack::retract_last`), also when the host already put the value back. The hold's own
    /// owner guarantees that state is the press's alone. Nothing when the hold holds no open
    /// gesture (another source has closed it).
    fn revert(
        &mut self,
        back: &[(ParamId, ParamValue)],
        eq: &mut EqState,
        backend: &dyn ParamBackend,
    ) {
        if self.owner != Some(Owner::Hold) || self.open.is_empty() {
            return;
        }
        let live = |p: &ParamId| !matches!(p, ParamId::Band(b, _) if !eq.is_used(*b));
        let back: Vec<_> = (back.iter().copied())
            .filter(|(p, _)| self.open.contains(p) && live(p))
            .collect();
        for (p, v) in back {
            if !eq.snapshot.get(p).same_as(v) && eq.snapshot.set(p, v) {
                backend.set(p, v);
            }
        }
        for p in self.open.drain(..) {
            backend.end_edit(p);
        }
        if self.pushed {
            eq.undo.retract_last();
        }
        (self.pushed, self.owner) = (false, None);
    }

    /// Closes the open gesture: `end_edit` for every parameter it holds, its state finished and
    /// its owner reset.
    fn close(&mut self, eq: &mut EqState, backend: &dyn ParamBackend) {
        for p in self.open.drain(..) {
            backend.end_edit(p);
        }
        self.finish(eq);
    }

    /// A one-shot change (`change` edits the snapshot) as its own gesture: replayed through
    /// the backend, bracketed, with one undo state if anything changed. An open gesture is closed
    /// first by the owner rule ([`UndoGate::stale_for`]). Returns whether it left an undo state
    /// of its own (the newest one).
    fn change(
        &mut self,
        eq: &mut EqState,
        backend: &dyn ParamBackend,
        change: impl FnOnce(&mut EqState),
    ) -> bool {
        let before = eq.snapshot.clone();
        change(eq);
        let touched = before.diff(&eq.snapshot);
        if touched.is_empty() {
            return false;
        }
        if self.stale_for(Owner::OneShot, &touched) {
            self.close(eq, backend);
        }
        apply_snapshot_through(backend, &before, &eq.snapshot);
        self.record(eq, &before)
    }

    /// A change (`change` edits the snapshot) made inside `owner`'s open gesture: replayed
    /// through the backend, bracketed, and recorded in that gesture's own undo state (pushed now
    /// if the gesture has none yet), so one Undo takes it back with the gesture (a dot drag's
    /// release keeping the range it expanded to). With no gesture of `owner` open (another
    /// source closed it) it is a one-shot ([`UndoGate::change`]).
    fn change_within(
        &mut self,
        owner: Owner,
        eq: &mut EqState,
        backend: &dyn ParamBackend,
        change: impl FnOnce(&mut EqState),
    ) {
        if self.owner != Some(owner) || self.open.is_empty() {
            self.change(eq, backend, change);
            return;
        }
        let before = eq.snapshot.clone();
        change(eq);
        if before.diff(&eq.snapshot).is_empty() {
            return;
        }
        apply_snapshot_through(backend, &before, &eq.snapshot);
        // The gesture is open, so `record` extends or pushes its state and does not finish it.
        self.record(eq, &before);
    }

    /// Undo (`redo` false) or redo: any open gesture is closed first, then the state's
    /// parameters are sent to the host as one bracketed gesture, those already at their target
    /// left out. A preset load's state also sets the backend's (the session's) name: the one
    /// from before the load on Undo, the loaded one on Redo ([`UndoEntry::name`]); that name is
    /// returned for the bar (`None`: no load's state stepped; `Some(None)`: no name).
    fn step(
        &mut self,
        eq: &mut EqState,
        backend: &dyn ParamBackend,
        redo: bool,
    ) -> Option<Option<String>> {
        self.close(eq, backend);
        let sent = if redo {
            eq.step_forward()
        } else {
            eq.step_back()
        }?;
        apply_changes_through(backend, &sent);
        let stepped = if redo {
            eq.undo.past.last()
        } else {
            eq.undo.future.last()
        };
        let change = stepped.and_then(|e| e.name.as_ref())?;
        let name = if redo {
            Some(change.after.clone())
        } else {
            change.before.clone()
        };
        backend.set_preset_name(name.as_deref());
        Some(name)
    }
}

/// The A/B pair a new editor starts with: the backend's, unless the
/// previous editor closed while a slot transition's host writes were still unconfirmed — the
/// pair was stored as after it, with a record of the letter it left and the content it entered
/// ([`PendingSwitch`]). The host's live values then say what became of it, read only in the
/// parameters the transition wrote ([`left_switch_seen`]: the host parameters in which the left
/// slot and the entered content differ, with [`slots_equal`]'s tolerances for the host's
/// round-off):
/// - **some hold the left slot's value, none the entered value**: it never landed. The
///   letter goes back, the entered content becomes the other slot, and the left slot's UI state
///   (display range, analyzer, piano, metering) is written back live, outside the host; the host
///   parameters stay as the host holds them (the left slot plus any edit or automation).
/// - **none holds the left slot's value** (some hold the entered value: the host applied the
///   writes after the close; or every one holds neither: rewritten since), **or a mix of both**:
///   the pair as stored — the letter it shows, the host's values live
///   under it, the left slot the other one. In a mix the entered slot's own values for what the
///   host kept are held nowhere, as after a [`SetOutcome::Mixed`] in an open editor.
/// - **the two slots hold the same host values** (no parameter differs): the first branch when
///   the host holds the left slot's values, the pair as stored otherwise; nothing is lost either
///   way.
///
/// Either way the record is dropped and nothing is sent to the host.
// A SauceEQ safety rule for a host that drops its writes. A parameter the two slots share says
// nothing — an edit or host automation on it no longer hides a switch that never landed (it lost
// B before: a GAIN or Q turn on top of a dropped switch). "All neither" keeps the pair as
// stored: when an edit on top rewrote every parameter the slots differ in, the host's values
// are the left slot with the edit and equally the entered slot with the edit — the edit was made
// under the entered letter, so that letter over the host's values with the left slot kept loses
// nothing, while reading it as never landed put the edit on the left slot and lost its values.
// A mix keeps the stored letter as the open editor does on Mixed: the
// host's values are what plays, and naming them by the slot the user last chose is the least
// surprise. Not done, for the record: storing the pair only after Applied (loses A when the host
// applies after the close); writing to the host from the editor's Drop (can panic in nice-plug,
// `clap/context.rs:563`).
fn resolve_left_switch(backend: &dyn ParamBackend) -> AbSlots {
    let pair = backend.ab_slots();
    let Some(record) = backend.pending_switch() else {
        return pair;
    };
    backend.set_pending_switch(None);
    if pair.active != record.left.other() {
        return pair;
    }
    let live = backend.read_all();
    let never_landed = match left_switch_seen(&live, &pair.other, &record.entered) {
        LeftSwitch::NeverLanded => true,
        LeftSwitch::Landed | LeftSwitch::Mixed => false,
        LeftSwitch::Tie => slots_equal(&live, &with_ui_of(&pair.other, &live)),
    };
    if !never_landed {
        return pair;
    }
    let left_ui: Vec<(ParamId, ParamValue)> = (live.diff(&pair.other).into_iter())
        .filter(|&p| !through_host(p) && !matches!(p, ParamId::Band(_, BandParam::Solo)))
        .map(|p| (p, pair.other.get(p)))
        .collect();
    apply_changes_through(backend, &left_ui);
    let back = AbSlots {
        active: record.left,
        other: record.entered,
    };
    backend.set_ab_slots(&back);
    back
}

/// What the host's live values say about a slot transition left pending ([`resolve_left_switch`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeftSwitch {
    /// The left slot and the entered content hold the same host values: the transition wrote
    /// nothing that tells.
    Tie,
    /// Some hold the left slot's value, none the entered value.
    NeverLanded,
    /// None holds the left slot's value: some hold the entered value, or every one holds neither
    /// (rewritten since). The pair as stored.
    Landed,
    /// Some hold the left slot's value, some the entered value.
    Mixed,
}

/// Reads `live` in the host parameters in which `left` (the slot live before the transition) and
/// `entered` differ ([`host_value_same`]), each holding `left`'s value, `entered`'s, or neither;
/// a value within the tolerance of both counts as `left`'s (the branch that loses nothing).
fn left_switch_seen(live: &EqSnapshot, left: &EqSnapshot, entered: &EqSnapshot) -> LeftSwitch {
    let (mut wrote, mut holds_left, mut holds_entered) = (false, false, false);
    for p in ParamId::all().into_iter().filter(|&p| through_host(p)) {
        if host_value_same(p, left, entered) {
            continue;
        }
        wrote = true;
        if host_value_same(p, live, left) {
            holds_left = true;
        } else if host_value_same(p, live, entered) {
            holds_entered = true;
        }
    }
    match (wrote, holds_left, holds_entered) {
        (false, ..) => LeftSwitch::Tie,
        (true, true, false) => LeftSwitch::NeverLanded,
        (true, false, _) => LeftSwitch::Landed,
        (true, true, true) => LeftSwitch::Mixed,
    }
}

/// Whether `a` and `b` hold the same value of the host parameter `p` as [`slots_equal`] compares
/// it: a band's frequency and Q within [`STORED_FREQ_Q_REL`] (relative), its gain, the output
/// gain and Depth within [`STORED_GAIN_ABS`], its slope by [`stored_slope_same`], everything else
/// exactly; a band unused in both
/// compares only on being unused (so every one of its parameters but `Used` is the same). Two
/// slots are [`slots_equal`] in their host parameters exactly when this holds for every one (a
/// test pins the agreement).
fn host_value_same(p: ParamId, a: &EqSnapshot, b: &EqSnapshot) -> bool {
    let rel = |x: f64, y: f64| x == y || (x - y).abs() <= STORED_FREQ_Q_REL * x.abs().max(y.abs());
    let abs = |x: f64, y: f64| x == y || (x - y).abs() <= STORED_GAIN_ABS;
    let unused = |s: &EqSnapshot, band: BandId| !s.bands[band.index()].used;
    let within = |near: &dyn Fn(f64, f64) -> bool| match (a.get(p), b.get(p)) {
        (ParamValue::Float(x), ParamValue::Float(y)) => near(x, y),
        (x, y) => x == y,
    };
    match p {
        ParamId::Band(band, param)
            if param != BandParam::Used && unused(a, band) && unused(b, band) =>
        {
            true
        }
        ParamId::Band(
            _,
            BandParam::Freq | BandParam::Q | BandParam::DetLow | BandParam::DetHigh,
        ) => within(&rel),
        ParamId::Band(
            _,
            BandParam::Gain
            | BandParam::Range
            | BandParam::Threshold
            | BandParam::Attack
            | BandParam::Release,
        )
        | ParamId::Output(OutputParam::Gain | OutputParam::GainScale) => within(&abs),
        ParamId::Band(_, BandParam::Slope) => match (a.get(p), b.get(p)) {
            (ParamValue::Slope(x), ParamValue::Slope(y)) => stored_slope_same(x, y),
            (x, y) => x == y,
        },
        _ => a.get(p) == b.get(p),
    }
}

/// How many ordinary entries sit above the newest switch entry of the undo history (`redo`
/// false) or the redo history (`redo` true); `None` when that history holds no switch
/// (`SauceApp::roll_back_unapplied_switch`).
fn entries_above_switch(undo: &UndoStack, redo: bool) -> Option<usize> {
    let side = if redo { &undo.future } else { &undo.past };
    side.iter().rev().position(UndoEntry::is_switch)
}

/// Solo is a momentary audition, not an edit ([`SauceApp`]'s 🎧 writes it outside the
/// gate): an undo state that recorded it (a delete clears it, `EqState::delete_bands`) keeps it
/// off both ways, so Undo of a delete brings the band back with Solo off and Redo leaves it off.
// Solo is a hold, never a history entry.
fn solo_stays_off(entry: &mut UndoEntry) {
    let off = ParamValue::Bool(false);
    let solo = |c: &Change| matches!(c.param, ParamId::Band(_, BandParam::Solo));
    for c in entry.changes.iter_mut().filter(|c| solo(c)) {
        (c.before, c.after) = (off, off);
    }
}

/// Whether `actions` is one self-contained gesture, as a wheel notch's batch is when the history
/// can group it: a non-empty `BeginGesture`, `SetBand`s, and an
/// `EndGesture` of the same parameters, with nothing else but hover updates. A notch inside a held
/// dot drag (`ExtendGesture`, `SetBand`: `graph::interaction::wheel::on_drag`) is not.
fn lone_gesture(actions: &[Action]) -> bool {
    let hover = |a: &&Action| matches!(a, Action::SetHover(_) | Action::RefreshHover { .. });
    let mut rest = actions.iter().filter(|a| !hover(a));
    let Some(Action::BeginGesture(begun)) = rest.next() else {
        return false;
    };
    let same = |ids: &[ParamId]| {
        ids.iter().all(|p| begun.contains(p)) && begun.iter().all(|p| ids.contains(p))
    };
    !begun.is_empty()
        && loop {
            match rest.next() {
                Some(Action::SetBand(..) | Action::SetDynamics(..)) => {}
                Some(Action::EndGesture(ids)) => break same(ids) && rest.next().is_none(),
                _ => break false,
            }
        }
}

/// The parameters `action` touches if it starts a gesture or is a one-shot change (a creation in
/// the slot `eq` would give it, a delete), `None` if it continues a gesture (an `ExtendGesture`
/// too) or changes no parameter.
fn starts(action: &Action, eq: &EqState) -> Option<Vec<ParamId>> {
    let of = |b: BandId, ps: &[BandParam]| -> Vec<ParamId> {
        ps.iter().map(|&p| ParamId::Band(b, p)).collect()
    };
    match action {
        Action::BeginGesture(ids) => Some(ids.clone()),
        Action::CreateBand { .. } => eq.next_free_band().map(|b| of(b, &BandParam::ALL)),
        // `EqState::delete_bands` clears these three.
        Action::DeleteBands(bands) => {
            let gone = [BandParam::Used, BandParam::Enabled, BandParam::Solo];
            Some(bands.iter().flat_map(|&b| of(b, &gone)).collect())
        }
        _ => None,
    }
}

/// Spike-only state: the synthetic scene, its caches and the
/// frame metrics. Removed when `graph/layout`, `graph/interaction` and the
/// real curve math replace the stand-ins.
#[derive(Debug)]
pub struct Spike {
    scene: SpikeScene,
    layers: Layers,
    metrics: Metrics,
    /// Whether the analyzer placeholder runs (unless `SAUCEEQ_SPIKE_ANALYZER=0`).
    pub(crate) analyzer_running: bool,
}

impl Spike {
    /// Creates the app with the synthetic 24-band scene and a running analyzer.
    #[must_use]
    pub fn new() -> Self {
        let mut scene = SpikeScene::synthetic_24();
        scene.fill_unselected = std::env::var(ENV_FILLS)
            .ok()
            .is_none_or(|v| v != "selected");
        let layers = Layers::new(scene.bands.len());
        let metrics = Metrics::new();
        if let Some(log) = std::env::var_os(ENV_LOG).and_then(|path| {
            std::fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(path)
                .ok()
        }) {
            metrics.set_log(log);
        }
        Self {
            scene,
            layers,
            metrics,
            analyzer_running: std::env::var(ENV_ANALYZER)
                .ok()
                .is_none_or(|v| v.trim() != "0"),
        }
    }
}

impl Default for Spike {
    fn default() -> Self {
        Self::new()
    }
}

/// Application root.
pub struct SauceApp {
    backend: Arc<dyn ParamBackend>,
    state: EqState,
    /// Backend generation the state was last synchronised at.
    generation: u64,
    /// Throwaway spike scene (module docs); `None` for scenes and the harness.
    pub(crate) spike: Option<Spike>,
    /// The display's interaction state machine.
    pub(crate) interaction: graph::interaction::Interaction,
    /// The band panel's open knob gesture.
    pub(crate) panel: panel::Gesture,
    /// ⏻ held: the gesture its press opened.
    bypass: panel::buttons::BypassHold,
    /// The analyzer drawer's Freeze held: its press machine (`analyzer_panel`).
    freeze: analyzer_panel::FreezeHold,
    /// The analyzer drawer's open choice list (`crate::menus::analyzer`).
    analyzer_list: crate::menus::analyzer::AnalyzerList,
    /// The open shape / slope menu.
    menus: Menus,
    /// The display-range drop-down; one menu at a time with [`Menus`].
    range_menu: RangeMenu,
    /// The right-click band / background menu; one menu at a time.
    context: ContextMenu,
    /// The Help menu's open submenu as the right-click layer last published it
    /// (`context::Event::Submenu`): the opening's serial and the parent row. Never read as truth:
    /// only through [`Self::size_list_open`], which holds it to the current opening.
    help_sub: Option<(u64, usize)>,
    /// The copied bands: a private store unless [`SauceApp::with_clipboard`].
    pub(crate) clipboard: crate::clipboard::BandClipboard,
    /// The EQ parameter display's visibility and fade.
    param_display: param_display::Visibility,
    /// The band its 🎧 solos while held.
    solo: Option<BandId>,
    /// The held 🎧's sweep (issue #37, `param_display::sweep`): ended with the solo.
    solo_sweep: Option<param_display::sweep::Sweep>,
    /// The parameter box's open value drag.
    box_edit: param_display::edit::Edit,
    /// The open typed-entry field.
    entry: Option<entry::Open>,
    /// The open output gain or Depth field (`entry::output`; never open beside [`Self::entry`] or
    /// the save field: opening it closes a value field, and an open field takes every press).
    output_entry: Option<entry::output::Open>,
    /// The open field of a dynamics value well (`entry::dynamics`; opening it closes a value
    /// field and an output field).
    dyn_entry: Option<entry::dynamics::Open>,
    /// The open preset save field (never open beside [`Self::entry`]: opening it closes that
    /// field, and while it is open its layer takes every press, so no value field opens).
    save_field: Option<entry::save::Open>,
    /// The save whose write the open save field's Enter started ([`Saves::push`]'s id): while
    /// it runs the field stays open and takes no event; its result closes the field or shows
    /// the field's message.
    save_field_job: Option<u64>,
    /// Where parameter changes push their undo states.
    undo: UndoGate,
    /// The live spectra over the plugin's sample sources (module docs); `None` without them.
    analyzer: Option<AnalyzerView<BoxedSource>>,
    /// Whether the analyzer drives the frame loop right now.
    analyzer_active: bool,
    /// Ticks that changed the spectra; the display clears its analyzer layer when it moves.
    pub(crate) analyzer_frame: u64,
    /// Instant of the previous analyzer tick in the running loop.
    last_tick: Option<Instant>,
    /// The arrow keys' hold: one gesture and one undo state per held arrow (issue #29).
    arrows: crate::keys::ArrowHold,
    /// The output meter and its clip warning.
    meter: crate::meter::Meter,
    /// Whether the meter drives the frame loop right now: metering on, a bar or hold mark above
    /// its floor.
    meter_active: bool,
    /// Each band's live dynamics values as the backend last reported them
    /// (`ParamBackend::dynamics_live`), read again on every frame tick: what the band controls'
    /// live line and the plot's moving pieces show.
    dyn_live: [Option<crate::backend::DynamicsLive>; sauceeq_dsp::band::MAX_BANDS],
    /// The band controls' live numbers: [`Self::dyn_live`] taken on a 100 ms clock.
    dyn_numbers: crate::panel::dynamics::live::NumberClock,
    /// Whether the host gives SauceEQ a sidechain input (`ParamBackend::sidechain_present`), read
    /// again on every frame tick beside [`Self::dyn_live`]: the band controls' notice.
    sidechain_present: bool,
    /// When the shown band's block last widened or narrowed: `Some(None)` until the next frame
    /// tick, then that tick's instant, cleared on the first tick
    /// [`panel::dynamics::SETTLE_MS`] later. While set, the panel takes a press on its block and
    /// does nothing (its controls just moved under the pointer).
    block_moved: Option<Option<Instant>>,
    /// The meter's own clock: the previous tick of its running loop (not the analyzer's);
    /// `None` when the loop stops, so its first tick advances by 0.
    meter_tick: Option<Instant>,
    /// The stored `metering` flag at the last take (off takes nothing; the
    /// first take after it is on again is discarded).
    metering_seen: bool,
    /// The window's logical size as last reported (`Resized`, `Interaction`, `Panel`,
    /// `PanelButton`); the default window (`window::PRODUCT_WINDOW`) until then. The analyzer's canvas bottom depends
    /// on its height.
    window: Size,
    /// The preset files: none unless [`SauceApp::with_presets`], so the
    /// default constructor never reads or writes a file (only the built-in entry exists then).
    pub(crate) presets: Option<preset::Store>,
    /// The loaded preset's name as the bar shows it ([`preset::BUILT_IN`] while none is loaded);
    /// the backend keeps it across editor opens and in the session.
    preset_label: Arc<str>,
    /// The listing the preset list shows: read from disk at its last opening (P-7, never
    /// reused by a later opening), what its rows and their `Command::Preset` indexes read.
    preset_list: Vec<preset::store::Entry>,
    /// The default the marker named at the preset list's last opening
    /// (`preset::Store::default_name`, read with [`Self::preset_list`]): its row carries the
    /// `Default` tag while it is listed readable (`menus::presets::tagged_row`).
    preset_default: Option<String>,
    /// The last error a write of the default marker met — `Set as default`, a rename's or a
    /// delete's marker that did not follow (written to stderr once, not again while it repeats;
    /// cleared by one that writes).
    default_error: Option<PresetError>,
    /// The last error a rename's file act met (`Gone` / `Failed`; stderr once, not again while
    /// it repeats; cleared by a rename that is done).
    rename_error: Option<preset::store::RenameError>,
    /// The last error a delete's file act met (stderr once, not again while it repeats; cleared
    /// by a delete that is done).
    delete_error: Option<PresetError>,
    /// Every line written to stderr through [`Self::report_once`], for the tests.
    #[cfg(test)]
    pub(crate) reported: Vec<String>,
    /// The last store error a ‹ › step met (written to stderr once, not again while it repeats).
    pub(crate) preset_error: Option<PresetError>,
    /// The last error a save met (written to stderr once, not again while it repeats; cleared by
    /// a save that writes).
    save_error: Option<PresetError>,
    /// The saves whose writes run off the UI thread ([`Self::write_preset`],
    /// [`Self::poll_saves`]).
    saves: Saves,
    /// The failure message under the preset name for an act outside the save field — a failed
    /// load, `Save` or `Set as default`: set by the failed act, removed
    /// by one that succeeds and by the next press or key ([`Message::DismissFailure`]). The save
    /// field's message is the field's (`entry::save::Open::failure`).
    failure: Option<crate::bar::message::Failure>,
    /// The newest slot transition the user made whose host writes are not yet known to be taken
    /// ([`Self::roll_back_unapplied_switch`]).
    sent_switch: Option<SentSwitch>,
    /// The bottom strip's hover panels: closed at construction, so a
    /// reopened editor keeps nothing sticky.
    pub(crate) hover: crate::hoverpanel::Hover,
    /// The clock the dots' and the fills' fades run on (`graph::fades`): observed after every
    /// update ([`Self::observe_fades`]), advanced by the frame ticks, drawn through
    /// `graph::view_held`.
    pub(crate) fades: graph::fades::Clock,
    /// The band controls' hold and fades (`panel::fade`): observed after every update, advanced
    /// by the frame ticks, drawn through [`Self::panel_fade`] and the panel's model in `view`.
    pub(crate) block_fade: panel::fade::BlockFade,
    /// The pointer's zone for the idle form, written by the window's root at every pointer event
    /// (`graph::fades::watch`) and by [`Message::PointerZone`].
    zone: graph::fades::watch::ZoneCell,
    /// The output drawer's held Depth press (`app::output_panel`).
    output_panel: output_panel::OutputPanel,
    /// The kept UI settings' holder, the colour mode its first field, the spectrum's colour style
    /// (`graph::Display::analyzer_style`) its second:
    /// one of this app's own at the defaults (dark) unless [`SauceApp::with_mode`] (one of its own
    /// in that mode) or [`SauceApp::with_kept`] (the plug-in editor: the process's, shared by
    /// every window). Its mode is read by the first statement of [`SauceApp::view`], its style
    /// by the graph's and the `?` menu's view; [`SauceApp::set_mode`] and the analyzer colours
    /// list's choice ([`SauceApp::take_analyzer_colours_choice`]) are the points that change it. Not in the session, a preset, a
    /// slot or the undo history.
    kept: crate::settings::KeptHolder,
    /// Device pixels per logical pixel the window is rasterised at: 1 unless
    /// [`SauceApp::with_scale`] or [`SauceApp::set_scale`] (the plug-in editor: the window's
    /// system scale times its zoom; the render harness: the scene's scale). Read by the bar's
    /// exact-coverage blocks ([`crate::bar::Surface`]) and the plot's grid, near tint and 0 dB
    /// line, drawn on whole device pixels (`graph::view_held`).
    scale: f32,
    /// The layout the app is built on: [`Regions::PRODUCT`] from
    /// [`SauceApp::new`], [`Regions::REFERENCE`] from [`SauceApp::reference`]. Every layout it
    /// builds and every layer it shows reads it; it never changes.
    regions: &'static Regions,
    /// The about view while it shows (`crate::about`): opened by the Help menu's
    /// `About SauceEQ`, closed by Escape, focus loss or any press. Not a host parameter, not
    /// undoable, not saved: a new instance opens without it.
    about: Option<crate::about::Shown>,
    /// The delete confirm while it shows (`bar::confirm`): opened by the preset list's `Delete`
    /// on the loaded name, closed by its choice, by anything that closes the lists and whenever
    /// the loaded name changes (review N7). No undo state, no host parameter.
    delete_confirm: Option<crate::bar::confirm::Asked>,
    /// The last opening's [`crate::bar::confirm::Asked::serial`].
    confirm_serial: u64,
    /// What opens the about view's link ([`crate::about::SystemOpener`] unless
    /// [`SauceApp::with_opener`]: tests record, scenes open nothing).
    opener: Arc<dyn crate::about::UrlOpener>,
}

/// The window closing drops the app ([`SauceApp::close_editor`]): every drag still open is ended,
/// so the host gets the end of each change and the drag counts as one undo step.
// In the plug-in the drop runs on the window thread while the host's thread joins it
// (`gui_destroy` / `removed`); a panic there is resumed on the host's thread. The one known
// source is a host destroying the instance with its editor still open (the wrapper's context is
// gone and its setter unwraps it): the gestures are then lost with the instance anyway, so the
// panic is caught, and nothing is sent while the thread already unwinds.
impl Drop for SauceApp {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        let close = std::panic::AssertUnwindSafe(|| self.close_editor());
        let _ = std::panic::catch_unwind(close);
    }
}

/// A slot transition (A/B, an Undo / Redo of a switch) whose bracketed set the host may still
/// drop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SentSwitch {
    /// The backend's serial of the transition's set ([`ParamBackend::newest_set`]).
    set: u64,
    /// Taking the transition back is a Redo (it was an Undo of a switch, which is now the newest
    /// redo state), not an Undo (A/B or a Redo of a switch: the newest undo state).
    back_is_redo: bool,
}

impl fmt::Debug for SauceApp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SauceApp")
            .field("state", &self.state)
            .field("generation", &self.generation)
            .field("spike", &self.spike)
            .field("analyzer", &self.analyzer)
            .field("analyzer_active", &self.analyzer_active)
            .finish_non_exhaustive()
    }
}

impl SauceApp {
    /// Builds the app on `backend`, mirroring its current snapshot, on the product layout
    /// ([`Regions::PRODUCT`]): what the plug-in shows.
    #[must_use]
    pub fn new(backend: Arc<dyn ParamBackend>) -> Self {
        Self::with_regions(backend, &Regions::PRODUCT)
    }

    /// The app on `backend` on `regions`: the one constructor [`Self::new`] and the tests' second
    /// layout (`regions::second_layout`, test-only) build through.
    #[must_use]
    pub(crate) fn with_regions(backend: Arc<dyn ParamBackend>, regions: &'static Regions) -> Self {
        crate::theme::load_fonts();
        let generation = backend.generation();
        // Before the live slot is read: a switch left pending may bring back the left UI state.
        let pair = resolve_left_switch(backend.as_ref());
        let mut state = EqState::new(backend.read_all());
        // The pair outlives the editor. Assigned here and nowhere else:
        // `HostChanged` never re-reads it (switch states in the history assume the letter only
        // `EqState::slot_transition` changes; a re-read would have to clear the history first).
        state.ab = pair;
        state.switches = backend.display_switches();
        // Proportional Q is the instance's (off in a new one): a reopened editor shows it as left.
        state.gain_q = backend.gain_q();
        let metering_seen = state.snapshot.output.metering;
        let mut app = Self {
            backend: Arc::clone(&backend),
            state,
            generation,
            spike: None,
            interaction: graph::interaction::Interaction::default(),
            panel: panel::Gesture::default(),
            bypass: panel::buttons::BypassHold::default(),
            freeze: analyzer_panel::FreezeHold::default(),
            analyzer_list: crate::menus::analyzer::AnalyzerList::default(),
            menus: Menus::default(),
            range_menu: RangeMenu::default(),
            context: ContextMenu::default(),
            help_sub: None,
            clipboard: crate::clipboard::BandClipboard::private(),
            param_display: param_display::Visibility::default(),
            solo: None,
            solo_sweep: None,
            box_edit: param_display::edit::Edit::default(),
            entry: None,
            output_entry: None,
            dyn_entry: None,
            save_field: None,
            save_field_job: None,
            undo: UndoGate::default(),
            analyzer: None,
            analyzer_active: false,
            analyzer_frame: 0,
            last_tick: None,
            arrows: crate::keys::ArrowHold::default(),
            meter: crate::meter::Meter::default(),
            meter_active: false,
            dyn_live: [None; sauceeq_dsp::band::MAX_BANDS],
            dyn_numbers: crate::panel::dynamics::live::NumberClock::default(),
            sidechain_present: backend.sidechain_present(),
            block_moved: None,
            meter_tick: None,
            metering_seen,
            window: Size::new(
                crate::window::PRODUCT_WINDOW.0,
                crate::window::PRODUCT_WINDOW.1,
            ),
            presets: None,
            preset_label: Arc::from(preset::BUILT_IN),
            preset_list: Vec::new(),
            preset_default: None,
            default_error: None,
            rename_error: None,
            delete_error: None,
            #[cfg(test)]
            reported: Vec::new(),
            preset_error: None,
            save_error: None,
            saves: Saves::new(backend.as_ref()),
            failure: None,
            sent_switch: None,
            hover: crate::hoverpanel::Hover::default(),
            fades: graph::fades::Clock::default(),
            block_fade: panel::fade::BlockFade::default(),
            zone: graph::fades::watch::ZoneCell::default(),
            output_panel: output_panel::OutputPanel::default(),
            kept: crate::settings::KeptHolder::private(crate::settings::Kept::DEFAULT),
            scale: 1.0,
            regions,
            about: None,
            delete_confirm: None,
            confirm_serial: 0,
            opener: Arc::new(crate::about::SystemOpener),
        };
        app.adopt_preset();
        // One take now, so peaks waiting in the slot show and its next
        // block wakes the UI (the tap wakes it only on a slot going from 0); none while off.
        app.feed_meter(None);
        app
    }

    /// The app on `clipboard` (the plug-in editor: the process-wide one, so its instances share
    /// copies; `crate::clipboard`).
    #[must_use]
    pub fn with_clipboard(mut self, clipboard: crate::clipboard::BandClipboard) -> Self {
        self.clipboard = clipboard;
        self
    }

    /// The app opening the about view's link through `opener` (tests: a recorder; scenes:
    /// [`crate::about::NoOpener`]).
    #[must_use]
    pub fn with_opener(mut self, opener: Arc<dyn crate::about::UrlOpener>) -> Self {
        self.opener = opener;
        self
    }

    /// The app drawing the spectrum in `style` (a scene's settings), on a holder of its own that
    /// keeps nothing, its mode kept.
    #[must_use]
    pub fn with_analyzer_style(mut self, style: graph::draw::analyzer::AnalyzerStyle) -> Self {
        let values = crate::settings::Kept {
            analyzer_colours: style,
            ..self.kept.values()
        };
        self.kept = crate::settings::KeptHolder::private(values);
        self
    }

    /// The colour style the app's windows draw the spectrum in now (its holder's).
    #[must_use]
    pub fn analyzer_style(&self) -> graph::draw::analyzer::AnalyzerStyle {
        self.kept.analyzer_colours()
    }

    /// The about view while it shows (`crate::about`).
    #[must_use]
    pub fn about(&self) -> Option<crate::about::Shown> {
        self.about
    }

    /// The app in colour mode `mode` (the render harness's mode parameter), on a
    /// holder of its own that keeps nothing, its analyzer colour style kept.
    #[must_use]
    pub fn with_mode(mut self, mode: crate::theme::Mode) -> Self {
        let values = crate::settings::Kept {
            mode,
            ..self.kept.values()
        };
        self.kept = crate::settings::KeptHolder::private(values);
        self
    }

    /// The app on the kept UI settings' `holder`, opened ([`crate::settings::KeptHolder::open`]:
    /// the kept values, read on the calling thread) — the plug-in editor's, on
    /// [`crate::settings::KeptHolder::process`] (dark with none kept).
    #[must_use]
    pub fn with_kept(mut self, holder: crate::settings::KeptHolder) -> Self {
        holder.open();
        self.kept = holder;
        self
    }

    /// The colour mode the app's windows apply now (its holder's).
    #[must_use]
    pub fn mode(&self) -> crate::theme::Mode {
        self.kept.mode()
    }

    /// The one point that changes the colour mode (the mode button calls it): the holder takes
    /// `mode`, every window on it is woken, the settings file is
    /// written. A failed write is dropped: the windows stay in `mode`, the file keeps its older
    /// value. No backend call, no undo state, no session or preset field.
    pub fn set_mode(&mut self, mode: crate::theme::Mode) {
        let _ = self.kept.set_mode(mode);
    }

    /// The app rasterised at `scale` device pixels per logical pixel ([`Self::set_scale`]).
    #[must_use]
    pub fn with_scale(mut self, scale: f32) -> Self {
        self.set_scale(scale);
        self
    }

    /// Records the device pixels per logical pixel the window is rasterised at (the plug-in
    /// editor, on every update: the system scale can change while the window is open). A value
    /// that is not finite and positive is ignored.
    pub fn set_scale(&mut self, scale: f32) {
        if scale.is_finite() && scale > 0.0 {
            self.scale = scale;
        }
    }

    /// The app on the preset store `store` (the plug-in editor: `preset::Store::user()`; every
    /// test and scene: a store under a directory of its own). The loaded preset's name is checked
    /// against it again ([`Self::adopt_preset`]): one file read, on the calling (UI) thread.
    #[must_use]
    pub fn with_presets(mut self, store: preset::Store) -> Self {
        self.presets = Some(store);
        self.adopt_preset();
        self
    }

    /// The app with a live analyzer over `pre` / `post` (mono samples at `sample_rate`);
    /// see [`SauceApp::set_analyzer_sources`].
    #[must_use]
    pub fn with_analyzer_sources(
        mut self,
        pre: BoxedSource,
        post: BoxedSource,
        sample_rate: f32,
    ) -> Self {
        self.set_analyzer_sources(pre, post, sample_rate);
        self
    }

    /// (Re)builds the analyzer over fresh sources — the plugin created new rings on
    /// `activate` — at the snapshot's resolution and range, and probes them at once so a ring
    /// that filled before the window opened starts the frame loop. Allocates (UI thread).
    pub fn set_analyzer_sources(&mut self, pre: BoxedSource, post: BoxedSource, sample_rate: f32) {
        let resolution = resolution_of(self.state.snapshot.analyzer.resolution);
        self.analyzer = Some(AnalyzerView::new(
            pre,
            post,
            resolution,
            sample_rate,
            self.regions,
        ));
        self.analyzer_active = false;
        self.analyzer_frame += 1;
        self.wake_analyzer();
    }

    /// The layout the app is built on ([`Self::new`]: the product; the tests' `Self::reference`:
    /// [`Regions::REFERENCE`]).
    #[must_use]
    pub fn regions(&self) -> &'static Regions {
        self.regions
    }

    /// The live analyzer, if the app has sources.
    #[must_use]
    pub fn analyzer(&self) -> Option<&AnalyzerView<BoxedSource>> {
        self.analyzer.as_ref()
    }

    /// Gives the view the snapshot's resolution and what the display draws down to: the gray
    /// dB of the canvas bottom at the snapshot's analyzer range in the current window and
    /// the tilt. New limits re-judge the bins, so a wider range can wake a stopped loop (90 →
    /// 120 shows bins down to −138 dB); a new resolution restarts the spectra from silence.
    fn sync_analyzer_settings(&mut self) {
        let settings = &self.state.snapshot.analyzer;
        let (window, range) = (self.window, self.state.drawn_range());
        let layout = graph::layout::Layout::new(window, self.regions, range, self.state.view);
        let bottom = layout
            .with_analyzer_range(settings.range)
            .analyzer_bottom_db() as f32;
        let tilt = settings.tilt_db_per_oct as f32;
        let resolution = resolution_of(settings.resolution);
        // Speed sets only the release τ.
        let release_tau = crate::analyzer_view::release_tau_of(settings.speed);
        let Some(view) = self.analyzer.as_mut() else {
            return;
        };
        if view.resolution() != resolution {
            view.set_resolution(resolution);
            self.analyzer_frame += 1;
        }
        if view.release_tau_s() != release_tau {
            view.set_release_tau(release_tau);
        }
        if view.bottom_db() != bottom || view.tilt_db_per_oct() != tilt {
            if view.tilt_db_per_oct() != tilt {
                // The drawn levels move: the analyzer layer redraws.
                self.analyzer_frame += 1;
            }
            view.set_draw_limits(bottom, tilt);
            if !self.analyzer_active && !view.idle() {
                self.analyzer_active = true;
                self.last_tick = None;
            }
        }
        // Freeze (the spectrum stops falling); clearing it resumes the release, so a stopped loop restarts.
        if view.set_freeze(settings.freeze) && !self.analyzer_active && !view.idle() {
            self.analyzer_active = true;
            self.last_tick = None;
        }
    }

    /// Host wake path (`editor.rs` docs): with the loop stopped, drains the sources once; a
    /// sample at or above the range floor, or a bin above it, starts the frame loop. Zeros and
    /// sub-floor samples start nothing. A running loop drains on its own ticks.
    fn wake_analyzer(&mut self) {
        self.sync_analyzer_settings();
        if self.analyzer_active {
            return;
        }
        let Some(view) = self.analyzer.as_mut() else {
            return;
        };
        if view.tick(0.0) {
            self.analyzer_frame += 1;
        }
        if !view.idle() {
            self.analyzer_active = true;
            self.last_tick = None;
        }
    }

    /// One frame of the analyzer loop at `now`: drains, advances the ballistics by the time
    /// since the previous tick, and stops the loop once idle.
    fn tick_analyzer(&mut self, now: Instant) {
        if !self.analyzer_active {
            return;
        }
        let Some(view) = self.analyzer.as_mut() else {
            return;
        };
        let dt = self
            .last_tick
            .map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f32());
        self.last_tick = Some(now);
        if view.tick(dt) {
            self.analyzer_frame += 1;
        }
        if view.idle() {
            self.analyzer_active = false;
            self.last_tick = None;
        }
    }

    /// The layout the output meter's floor and rows are read in: the window, the drawn range and
    /// view, the snapshot's analyzer range (the gray scale the meter shares).
    fn meter_layout(&self) -> graph::layout::Layout {
        let (window, range) = (self.window, self.state.drawn_range());
        graph::layout::Layout::new(window, self.regions, range, self.state.view)
            .with_analyzer_range(self.state.snapshot.analyzer.range)
    }

    /// Takes the output peaks and feeds them to the meter against the floor of the current window
    /// and analyzer range (recomputed at every feed); starts the meter's
    /// frame loop if it now moves, its clock from `now` (a tick's instant) or from its first
    /// tick. With metering off nothing is taken (a take would wake the UI
    /// again: take → notify → host poll at the poll rate), the bars and holds drop and the loop
    /// stops; the first take once it is on again is discarded (the maximum since it went off).
    /// The readout keeps the floor the regions give it (`Regions::readout_floor_db`): the bars'
    /// floor, or [`Regions::REFERENCE`]'s tracks' where the product's are shorter.
    fn feed_meter(&mut self, now: Option<Instant>) {
        let on = self.state.snapshot.output.metering;
        let was_on = std::mem::replace(&mut self.metering_seen, on);
        if !on {
            self.meter.silence();
            self.stop_meter();
            return;
        }
        let peaks = self.backend.take_output_peaks();
        if !was_on {
            return;
        }
        let floor = crate::meter::floor_db(&self.meter_layout());
        let readout_floor = self.regions.readout_floor_db(
            self.window,
            self.state.drawn_range(),
            self.state.view,
            self.state.snapshot.analyzer.range,
        );
        self.meter
            .feed_with_readout_floor(peaks, floor, readout_floor);
        if !self.meter_active && self.meter.active() {
            self.meter_active = true;
            self.meter_tick = now;
        }
    }

    /// One frame of the meter at `now`: a running meter advances by the time since its previous
    /// tick (a stall by its whole gap), then takes and feeds (the stall's merged maximum); the
    /// loop stops once nothing is above the floor.
    fn tick_meter(&mut self, now: Instant) {
        if self.meter_active {
            let dt = self
                .meter_tick
                .map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f32());
            self.meter_tick = Some(now);
            let floor = crate::meter::floor_db(&self.meter_layout());
            self.meter.advance(dt, floor);
        }
        self.feed_meter(Some(now));
        if !self.meter.active() {
            self.stop_meter();
        }
    }

    fn stop_meter(&mut self) {
        self.meter_active = false;
        self.meter_tick = None;
    }

    /// After every update: when the snapshot's `metering` differs from the
    /// flag of the last take — it changed on the UI side (an A/B switch; later the output panel's
    /// control), where no host wake follows — the take path runs once at once: switched on, it
    /// takes and discards the maximum since it went off, so the slot is empty and the tap's next
    /// block wakes the UI (left non-zero, the slot never would: in Bypass no analyzer wake
    /// comes either); switched off, the bars and holds drop and the loop stops.
    fn follow_metering(&mut self) {
        if self.state.snapshot.output.metering != self.metering_seen {
            self.feed_meter(None);
        }
    }

    /// The press on the readout: the readout back to "-INF" and its warning off
    /// ([`crate::meter::Meter::reset`]; no clip mark is latched), then a
    /// take and feed in the same update, so under signal the current peak shows at
    /// once (no "-INF" frame). No undo state, no host call, no
    /// generation bump. With metering off it does nothing.
    fn reset_meter(&mut self) {
        if !self.state.snapshot.output.metering {
            return;
        }
        self.meter.reset();
        self.feed_meter(None);
    }

    /// What the display draws of the meter this frame (`graph::Display::meter`): one track on a
    /// mono instance, the backend's channel count read each frame so a
    /// re-activation shows on the next one.
    pub(crate) fn meter_draw(&self) -> crate::meter::MeterDraw {
        let on = self.state.snapshot.output.metering;
        crate::meter::MeterDraw::of(&self.meter, on, &self.meter_layout())
            .with_channels(self.backend.output_channels())
    }

    /// The output meter (tests).
    #[must_use]
    pub fn meter(&self) -> &crate::meter::Meter {
        &self.meter
    }

    /// The spectra the display draws this frame (the snapshot's Pre / Post switches).
    pub(crate) fn spectra(&self) -> Option<Spectra<'_>> {
        let view = self.analyzer.as_ref()?;
        let settings = &self.state.snapshot.analyzer;
        Some(Spectra {
            pre: settings.pre.then(|| view.pre_bins()),
            post: settings.post.then(|| view.post_bins()),
            sample_rate: view.sample_rate(),
            tilt_db_per_oct: settings.tilt_db_per_oct as f32,
            frame: self.analyzer_frame,
        })
    }

    /// Adds the throwaway spike scene: the display then draws
    /// the synthetic 24 bands and the moving analyzer placeholder instead of
    /// the placeholder, and the frame metrics are reported.
    #[must_use]
    pub fn with_spike_scene(mut self) -> Self {
        self.spike = Some(Spike::new());
        self
    }

    /// The UI state.
    #[must_use]
    pub fn state(&self) -> &EqState {
        &self.state
    }

    /// The UI state, mutably. Parameter changes made here do not reach the
    /// host; push them with [`crate::model::apply_snapshot_through`]. Used by
    /// the scene library to set selection and hover.
    pub fn state_mut(&mut self) -> &mut EqState {
        &mut self.state
    }

    /// The Proportional Q well's click (on any shape: the dimmed well toggles too): the switch
    /// flips and the instance records it ([`ParamBackend::set_gain_q`]). No host parameter, no
    /// gesture, no undo state, no generation; an open gesture keeps the coupling its press read.
    fn toggle_gain_q(&mut self) {
        self.state.gain_q = !self.state.gain_q;
        self.backend.set_gain_q(self.state.gain_q);
    }

    /// The backend.
    #[must_use]
    pub fn backend(&self) -> &dyn ParamBackend {
        self.backend.as_ref()
    }

    /// The spike scene, if enabled (tests and the harness).
    #[must_use]
    pub fn spike_scene(&self) -> Option<&SpikeScene> {
        self.spike.as_ref().map(|s| &s.scene)
    }

    /// Whether a per-frame tick is needed: the spike's placeholder, the live analyzer, the
    /// output meter, the parameter display's fade, the dots' and fills' fades
    /// (`graph::fades`), or a preset save's write in flight (each
    /// tick looks for its result, [`Self::poll_saves`]).
    #[must_use]
    pub fn animating(&self) -> bool {
        self.saves.busy()
            || self.spike.as_ref().is_some_and(|s| s.analyzer_running)
            || self.analyzer_active
            || self.meter_active
            || self.param_display.animating()
            || self.hover.animating()
            || self.fades.animating()
            || self.block_fade.animating()
            || self.menus.animating()
            || self.arrows.pending()
            || self.dynamics_can_move()
            || self.block_moved.is_some()
    }

    /// The shown band, the width its block is placed by and its left edge (if it fits), if a
    /// block is shown.
    fn block_now(&self) -> Option<(BandId, f32, Option<f32>)> {
        let m = panel::Model::of(&self.state)?;
        let regions = self.regions();
        let left = panel::widget::origin(&m, self.window, regions).map(|o| o.x);
        Some((m.band, panel::dynamics::place_width(&m, regions), left))
    }

    /// After the Dynamic switch's press, the block held at its place when the press
    /// switched the shown band (`shown`: it and its switch before) and moved the block's left
    /// edge from `before`; otherwise no hold.
    fn hold_block(&mut self, shown: Option<(BandId, bool)>, before: Option<Option<f32>>) {
        self.state.block_hold = None;
        let Some((band, was_on)) = shown else {
            return;
        };
        let switched = self.state.snapshot.dynamics[band.index()].on != was_on;
        if switched && self.block_now().map(|(_, _, left)| left) != before {
            let hold = crate::model::state::BlockHold { band, was_on };
            self.state.block_hold = Some(hold);
        }
    }

    /// Ends the block's hold once the shown band's switch is back where it was before the press
    /// (the second press, Undo, the host) or the shown band changed.
    fn refresh_block_hold(&mut self) {
        let Some(hold) = self.state.block_hold else {
            return;
        };
        let shown = panel::Model::of(&self.state).map(|m| m.band);
        let on = self.state.snapshot.dynamics[hold.band.index()].on;
        if shown != Some(hold.band) || on == hold.was_on {
            self.state.block_hold = None;
        }
    }

    /// The settle after the block widened or narrowed, moved on by the frame tick at `now`.
    fn settle_block(&mut self, now: Instant) {
        let settle = std::time::Duration::from_millis(panel::dynamics::SETTLE_MS);
        self.block_moved = match self.block_moved {
            Some(None) => Some(Some(now)),
            Some(Some(t)) if now.saturating_duration_since(t) >= settle => None,
            other => other,
        };
    }

    /// Whether a band can move by itself: a used, enabled band on a gain shape is dynamic, so
    /// frames run to read its live values.
    fn dynamics_can_move(&self) -> bool {
        let eq = &self.state;
        eq.used_bands().into_iter().any(|b| {
            let p = eq.snapshot.band(b).params;
            let moved = self.dyn_live[b.index()].is_some_and(|l| l.move_db != 0.0);
            p.enabled && p.shape.has_gain() && (eq.snapshot.dynamics[b.index()].on || moved)
        })
    }

    /// Band `band`'s live dynamics values as last read on a frame tick (`None`: none reported).
    #[must_use]
    pub fn dyn_live(&self, band: BandId) -> Option<crate::backend::DynamicsLive> {
        self.dyn_live[band.index()]
    }

    /// Band `band`'s live numbers: its live values at the last tick of the 100 ms clock.
    #[must_use]
    pub fn dyn_numbers(&self, band: BandId) -> Option<crate::backend::DynamicsLive> {
        self.dyn_numbers.shown(band)
    }

    /// Whether the host gave a sidechain input as last read on a frame tick.
    #[must_use]
    pub fn sidechain_present(&self) -> bool {
        self.sidechain_present
    }

    /// Handles a message, clearing only the layers the change touches. Parameter changes made
    /// through the UI record one undo state per gesture (`UndoGate`; wheel notches up to 525 ms
    /// apart on one target share one); `HostChanged` never does. Afterwards the meter
    /// follows a `metering` flag the message changed ([`Self::follow_metering`]).
    pub fn update(&mut self, message: Message) {
        let block = self.block_now();
        let input = self.fade_input(&message);
        // A double-click's second press on the display (the band controls' arrival).
        let double = matches!(
            message,
            Message::Interaction {
                event: graph::interaction::InputEvent::Press {
                    button: graph::interaction::Button::Left,
                    clicks: 2..,
                    ..
                },
                ..
            }
        );
        self.handle(message);
        self.observe_fades(input);
        self.block_fade.observe(&self.state, input, double);
        // The shown band's block widened or narrowed (its Dynamic switch by the switch, the band
        // menu, Undo or Redo, or its hold ended) and its left edge moved: it settles before it
        // takes a press. A width change at the same left does not.
        if let (Some((band, was, was_left)), Some((now_band, now, left))) =
            (block, self.block_now())
            && band == now_band
            && was != now
            && was_left != left
        {
            self.block_moved = Some(None);
        }
        self.follow_metering();
    }

    /// What `message` is to the fade clock (`graph::fades::Input`), read before it is handled:
    /// the display's pointer events with the interaction machine's mode before them, the
    /// pointer on a hover box (a pointer event in the window).
    fn fade_input(&self, message: &Message) -> graph::fades::Input {
        match message {
            Message::Interaction { event, .. } => {
                graph::fades::Input::of(*event, &self.interaction.mode)
            }
            Message::ParamDisplay(_) => graph::fades::Input::Pointer,
            Message::PointerZone(zone) => graph::fades::Input::Zone(*zone),
            _ => graph::fades::Input::Other,
        }
    }

    /// After an update: the fade clock observes the selection, the band whose hover fill would
    /// show, the bands that exist, the range list and what the update was (`input`).
    pub(crate) fn observe_fades(&mut self, input: graph::fades::Input) {
        let range_open = self.range_menu.is_open();
        let observed = graph::fades::Observed {
            covered: self.display_covered(),
            zone: self.zone.get(),
            ..graph::fades::Observed::of(&self.state, range_open, input)
        };
        self.fades.observe(observed);
    }

    /// Whether a menu, a list or a dialog is open over the display (a right-click menu, the
    /// preset or Help list, the range list, the shape / slope menu, a drawer's list, the delete
    /// confirm, About): the idle form counts the pointer as on the display while one is.
    pub(crate) fn display_covered(&self) -> bool {
        self.context.is_open()
            || self.range_menu.is_open()
            || self.menus.open().is_some()
            || self.analyzer_list_shown()
            || self.delete_confirm.is_some()
            || self.about.is_some()
    }

    /// Whether the analyzer drawer's choice list shows: held open on a live drawer (appearing or
    /// shown), as the drawer draws it.
    fn analyzer_list_shown(&self) -> bool {
        use crate::hoverpanel::{Phase, Which};
        let phase = self.hover.panels().phase(Which::Analyzer);
        let live = matches!(phase, Phase::Appearing | Phase::Shown);
        self.analyzer_list.shown(live).is_some()
    }

    /// [`Self::update`] without the meter's follow-up.
    fn handle(&mut self, message: Message) {
        match message {
            Message::HostChanged => {
                // Before the re-read, while the live slot still holds what the switch entered.
                self.roll_back_unapplied_switch();
                let generation = self.backend.generation();
                if generation != self.generation {
                    self.generation = generation;
                    self.state.apply_host_snapshot(self.backend.read_all());
                    // A restored session may hold other Help-menu switches.
                    self.state.switches = self.backend.display_switches();
                    // A session restored with the window open may name another preset.
                    let name = self.backend.preset_name();
                    if *name.as_deref().unwrap_or(preset::BUILT_IN) != *self.preset_label {
                        self.adopt_preset();
                    }
                }
                // The audio thread's notification arrives as the same poll event.
                self.wake_analyzer();
                // Also the output meter's (its tap wakes the UI with the first block that carries
                // signal after a take, also in Bypass and with the analyzer off).
                self.feed_meter(None);
            }
            Message::Tick(now) => {
                // Only subscribed while animating; the frame metrics are
                // recorded and reported by the canvas program's `draw`.
                if let Some(spike) = self.spike.as_mut()
                    && spike.analyzer_running
                {
                    spike.scene.advance_analyzer();
                    spike.layers.analyzer.clear();
                }
                self.tick_analyzer(now);
                self.tick_meter(now);
                self.param_display.tick(now);
                self.hover.tick(now);
                self.fades.tick(now);
                self.block_fade.tick(now);
                self.settle_block(now);
                for (i, live) in self.dyn_live.iter_mut().enumerate() {
                    let band = BandId::try_from(i).ok();
                    *live = band.and_then(|b| self.backend.dynamics_live(b));
                }
                self.dyn_numbers.frame(now, &self.dyn_live);
                self.sidechain_present = self.backend.sidechain_present();
                self.poll_saves();
                // An arrow's release no repeat followed within the pair window ends its hold.
                if self.arrows.due(now) {
                    self.end_arrow_hold();
                }
            }
            Message::Graph(GraphEvent::Press { band }) => {
                let Some(spike) = self.spike.as_mut() else {
                    return;
                };
                if spike.scene.selected != Some(band) {
                    spike.scene.selected = Some(band);
                    // The band moves from its layer-3 cache (simply not drawn
                    // any more) to layer 5; nothing else is regenerated.
                    spike.layers.selected.clear();
                }
            }
            // Dot drags are `graph::interaction`.
            Message::Graph(GraphEvent::Drag { .. } | GraphEvent::Release) => {}
            Message::Interaction { event, size } => {
                self.window = size;
                self.keep_expanded_range_on_release(event);
                // The chosen range, not the drawn one: a dot drag keeps the px per dB it started
                // with while the display expands (+18.16 dB for 336 px at 12 dB).
                let range = self.state.snapshot.display_range;
                // The frequency view the scale's drag set: hit tests, creation,
                // hover and drags all read the axis drawn.
                let layout = graph::layout::Layout::new(size, self.regions, range, self.state.view);
                let actions =
                    graph::interaction::handle(&mut self.interaction, &self.state, &layout, event);
                let kept =
                    (self.context.is_open() || self.menus.beside_box()).then_some(self.state.hover);
                // The display's wheel notches up to 525 ms apart on one target are one
                // undo state, on the event's own clock.
                let notch = match event {
                    graph::interaction::InputEvent::Scroll { t_ms, .. } => Some(Notch {
                        source: WheelSource::Display,
                        t_ms,
                    }),
                    _ => None,
                };
                self.undo.apply_from(
                    Owner::Display,
                    notch,
                    &actions,
                    &mut self.state,
                    self.backend.as_ref(),
                );
                // The hover beneath an open right-click menu stays (the band's parameter box
                // stays visible), also through a release or a leave that reaches the display. The
                // right press opens the menu, one menu at a time. The same under the slope menu
                // the box opened, whose moves pass on (`crate::menus` rule 3): its box does not
                // fade under it, wherever the pointer is.
                if let Some(hover) = kept {
                    self.state.hover = hover;
                }
                if let Some((target, at)) = context::opening(&actions) {
                    self.range_menu.close();
                    self.menus.close();
                    self.context.open(target, at);
                }
                // The readout's press.
                if actions.contains(&Action::ResetMeter) {
                    self.reset_meter();
                }
                // A double-click on a dot: the band's frequency field on its box.
                let typed = actions.iter().find_map(|a| match a {
                    Action::TypeFrequency(band) => Some(*band),
                    _ => None,
                });
                if let Some(band) = typed {
                    use crate::widgets::entry_logic::FieldId;
                    self.open_entry(entry::Place::Box, band, FieldId::Frequency);
                }
                // No hover beneath the open range drop-down. What
                // still reaches the display while it is open (the release of a button held from
                // before it opened, `menus::range`; the pointer leaving) ends that press there,
                // and the hover waits for the first move after the menu closes.
                if self.range_menu.is_open() || self.delete_confirm.is_some() {
                    self.state.hover = None;
                }
            }
            // A double-click on a knob's value text opens its typed entry.
            Message::Panel {
                knob,
                action: crate::knob::KnobAction::RequestTextEntry,
                size,
            } => {
                self.window = size;
                if let Some(band) = panel::shown_band(&self.state) {
                    self.open_entry(entry::Place::Panel, band, entry::field_of(knob));
                }
            }
            Message::Panel { knob, action, size } => {
                self.window = size;
                let range = self.state.snapshot.display_range;
                let layout = graph::layout::Layout::new(size, self.regions, range, self.state.view);
                let actions = panel::handle(&mut self.panel, &self.state, &layout, knob, action);
                self.undo.apply(
                    Owner::Panel,
                    &actions,
                    &mut self.state,
                    self.backend.as_ref(),
                );
            }
            Message::PanelButton { button, size } => {
                self.window = size;
                let menu = match button {
                    panel::PanelButton::Shape => Some(MenuKind::Shape),
                    panel::PanelButton::Slope => Some(MenuKind::Slope),
                    _ => None,
                };
                if let Some(kind) = menu {
                    self.range_menu.close();
                    self.context.close();
                    self.menus.toggle(&self.state, kind);
                } else if button == panel::PanelButton::ProportionalQ {
                    self.toggle_gain_q();
                } else {
                    // ⏻'s release on it ends its press's gesture: one undo state (the
                    // dynamics section's switches acted on their press: their click is nothing).
                    let (owner, actions) = if button == panel::PanelButton::Bypass {
                        (Owner::Hold, self.bypass.release())
                    } else {
                        (
                            Owner::OneShot,
                            panel::buttons::on_click(&self.state, button),
                        )
                    };
                    let backend = self.backend.as_ref();
                    self.undo.apply(owner, &actions, &mut self.state, backend);
                }
            }
            // ⏻ shows its change while held; a press still held (its release
            // lost) is taken back first, and a held Freeze is taken back first too (C13). Any
            // other press acting on its press is a new left press elsewhere: it takes them back
            // too before it acts.
            Message::PanelPress { button, size } => {
                self.window = size;
                self.cancel_freeze();
                self.cancel_bypass(false);
                if button == panel::PanelButton::Bypass {
                    let actions = self.bypass.press(&self.state);
                    self.undo.apply(
                        Owner::Hold,
                        &actions,
                        &mut self.state,
                        self.backend.as_ref(),
                    );
                } else {
                    // The dynamics section's switches act on their press, one undo state each.
                    // The Dynamic switch's press holds the block when it would move it.
                    let dynamic = button == panel::PanelButton::Dynamic;
                    let shown = panel::Model::of(&self.state).map(|m| (m.band, m.dynamics.on));
                    let before = self.block_now().map(|(_, _, left)| left);
                    let actions = panel::buttons::on_press(&self.state, button);
                    let backend = self.backend.as_ref();
                    self.undo
                        .apply(Owner::OneShot, &actions, &mut self.state, backend);
                    if dynamic {
                        self.hold_block(shown, before);
                    }
                }
            }
            // A drag is one gesture across its messages, a wheel turn or a reset one of its own
            // (no wheel burst, as the band knobs'); a double-click on the value opens its field.
            Message::PanelWell { well, input, size } => {
                self.window = size;
                if input == panel::dynamics::wells::Input::Entry {
                    if let Some(open) = entry::dynamics::open(&self.state, well) {
                        (self.entry, self.output_entry) = (None, None);
                        self.dyn_entry = Some(open);
                    }
                } else {
                    let actions = panel::gesture::well(&mut self.panel, &self.state, well, input);
                    let backend = self.backend.as_ref();
                    self.undo
                        .apply(Owner::Panel, &actions, &mut self.state, backend);
                }
            }
            Message::DynEntry(event) => self.on_dyn_entry(event),
            Message::PanelCancel { button } => {
                if button == panel::PanelButton::Bypass {
                    self.cancel_bypass(false);
                }
            }
            Message::PanelSwitchLeft => self.state.block_hold = None,
            // One host gesture per wheel event; its notches up to 525 ms apart on the same
            // slopes are one undo state, on the panel's own clock (as the box's and the dot's).
            Message::PanelSlopeWheel {
                notches,
                fine,
                t_ms,
            } => {
                // Any slope menu open, the panel's own or the one the parameter box opened, keeps
                // the slope: the wheel does nothing then, and the same with either (as
                // `slope_wheel`'s rule).
                let menu = self.menus.kind();
                let actions = panel::widget::slope_wheel(&self.state, menu, notches, fine);
                let notch = Some(Notch {
                    source: WheelSource::Panel,
                    t_ms,
                });
                let (eq, backend) = (&mut self.state, self.backend.as_ref());
                (self.undo).apply_from(Owner::OneShot, notch, &actions, eq, backend);
            }
            // A chosen row is one gesture, so one undo state (none for the current row).
            // The slope menu's drag is one gesture of its own owner across its messages.
            Message::Menu(event) => {
                let owner = match event {
                    menus::Event::Drag(_) | menus::Event::DragEnd | menus::Event::DragCancel => {
                        Owner::Menu
                    }
                    _ => Owner::OneShot,
                };
                let actions = self.menus.on_event(&self.state, event);
                (self.undo).apply(owner, &actions, &mut self.state, self.backend.as_ref());
            }
            Message::Resized(size) => {
                // Caches re-run by themselves when the bounds change. The
                // resize→draw timing starts in `graph/widget` on the window
                // event itself; this message arrives up to a poll tick later.
                // The analyzer's canvas bottom follows (`sync_analyzer_settings` below). A new
                // size ends the block's hold at the Dynamic switch.
                if size != self.window {
                    self.state.block_hold = None;
                }
                self.window = size;
            }
            // Undo / Redo with the range drop-down open close it first. A gesture
            // left open by a lost release is closed before the step: the
            // display's press ends as on a leave and the knob's turn is dropped, so the next
            // move writes nothing back over the undone values. A held ⏻ press is taken back as
            // on a release off ⏻, so the step acts on the history before the press and the later
            // release does nothing.
            Message::Undo | Message::Redo => self.step_history(message == Message::Redo),
            Message::PreviousPreset | Message::NextPreset => {
                self.step_preset(message == Message::NextPreset);
            }
            Message::SavePreset => {
                if self.save_preset() == Saved::ToField {
                    self.handle(Message::OpenSaveField);
                }
            }
            Message::OpenSaveField => self.open_save_field(),
            Message::SaveField(event) => self.on_save_field(&event),
            Message::SwitchSlot => self.switch_slot(),
            Message::CopySlot => self.copy_slot(),
            Message::HoverPanel(event) => self.hover.update(event),
            // The fade clock reads it (`Self::fade_input`); kept for a selection made later.
            Message::PointerZone(zone) => self.zone.set(zone),
            // C2: a press whose release was lost is cancelled before the new one acts.
            Message::Drawer(input) => {
                use crate::hoverpanel::{Input, Which};
                let lost = match input {
                    Input::Press { lost, .. } => lost.map(|control| Input::Cancel { control }),
                    _ => None,
                };
                for input in lost.into_iter().chain([input]) {
                    match input.control().drawer() {
                        Which::Analyzer => self.on_analyzer_panel(input),
                        Which::Output => self.on_output_panel(input),
                    }
                }
            }
            Message::AnalyzerList(event) => self.on_analyzer_list(event),
            Message::Key(command) => self.on_key(command),
            Message::Arrow(event) => self.on_arrow(event),
            Message::DisplayRange(range) => self.set_display_range(range),
            // One menu at a time: opening the drop-down closes the shape / slope menu, and clears a
            // hover the display still showed (no hover beneath it while it is
            // open). A row of a drop-down already closed (a stale message) does nothing. The wheel
            // over the closed button steps the range, one undo state per notch.
            Message::RangeMenu(event) => match event {
                range::Event::Open => {
                    self.menus.close();
                    self.context.close();
                    self.range_menu.open();
                    self.state.hover = None;
                }
                range::Event::Dismiss => self.range_menu.close(),
                range::Event::Choose(r) if self.range_menu.is_open() => {
                    self.range_menu.close();
                    self.set_display_range(r);
                }
                range::Event::Choose(_) => {}
                // Past the ends a notch changes nothing, so no more notches than rows are stepped.
                range::Event::Step(notches) => {
                    let rows = DisplayRange::ALL.len();
                    for _ in (0..notches.unsigned_abs()).take(rows) {
                        let from = self.state.snapshot.display_range;
                        self.set_display_range(range::wheel_step(from, notches > 0));
                    }
                }
            },
            Message::ParamDisplay(event) => self.on_param_display(event),
            Message::Output(event) => self.on_bar_output(event),
            // The Help menu's submenu opened or closed (a hover fact, rule 3): its own route
            // — only `help_sub`, for the current opening; no backend
            // call, no undo gate, no menu opened or closed, none of the tail below.
            Message::ContextMenu(context::Event::Submenu(serial, parent)) => {
                if self.context.current().is_some_and(|o| o.serial == serial) {
                    self.help_sub = parent.map(|row| (serial, row));
                }
                return;
            }
            // A chosen row is one gesture, so one undo state (none for the current shape / slope,
            // Select all, or nothing to change), as `Message::Menu`'s.
            Message::ContextMenu(event) => {
                self.toggle_chosen_switch(event);
                self.take_window_choice(event);
                self.take_preset_choice(event);
                self.take_about_choice(event);
                self.take_analyzer_colours_choice(event);
                let actions = self.context.on_event(&self.state, &self.clipboard, event);
                let backend = self.backend.as_ref();
                self.undo
                    .apply(Owner::OneShot, &actions, &mut self.state, backend);
            }
            Message::Entry(event) => self.on_entry(event),
            Message::OutputEntry(event) => self.on_output_entry(event),
            // The mode and nothing else: no backend call, no undo state,
            // no overlay closed — set_mode is the one point that changes the mode.
            Message::FlipMode => self.set_mode(match self.mode() {
                crate::theme::Mode::Dark => crate::theme::Mode::Light,
                crate::theme::Mode::Light => crate::theme::Mode::Dark,
            }),
            // One menu at a time: the Help menu takes the right-click menu's
            // place (`menus::help`) and closes the range drop-down and the shape / slope menu. A
            // press on Help with it open opens it again, as the range button does.
            // A solo still held (its release lost) ends first, as for the box's ⌄ and slope menu.
            // Not `end_open_presses`: it drops a knob turn without closing
            // its host gesture, which only a following undo step or command closes.
            // On the product its `Window size ▸` row's lists are asked here, once per opening
            // (`window_size::Lists::ask`; the size rows greyed from the
            // first frame they show): the X query is paid by every `?` opening.
            Message::OpenHelp => {
                self.set_solo(None);
                self.range_menu.close();
                self.menus.close();
                let lists = menus::help::has_window_size(self.regions)
                    .then(|| menus::window_size::Lists::ask(self.backend.as_ref()));
                self.context
                    .open(context::Target::Help(lists), iced::Point::ORIGIN);
            }
            // As `OpenHelp`: one menu at a time, a held solo ended first. The window's model and
            // the monitor are asked here, once per opening (`window_size::Lists::ask`). The grip
            // is the one opener (`Opener::Grip`).
            Message::OpenWindowSize(_) => {
                self.set_solo(None);
                self.range_menu.close();
                self.menus.close();
                let lists = menus::window_size::Lists::ask(self.backend.as_ref());
                let target = context::Target::WindowSize(lists);
                self.context.open(target, iced::Point::ORIGIN);
            }
            Message::OpenPresets => self.open_presets(),
            Message::DismissFailure => self.failure = None,
            Message::About(event) => {
                if event == crate::about::Event::OpenLink && self.about.is_some() {
                    self.opener.open(crate::about::URL);
                }
                self.about = None;
            }
            Message::Confirm(chosen) => self.take_confirm_choice(chosen),
        }
        // A knob gesture left open by a panel that hid mid-turn is closed, and so is a menu whose
        // panel hid or moved to another band. A held ⏻ press is taken back once the panel no
        // longer shows its band (hidden, or moved by a right press on another dot).
        let end = panel::close_if_hidden(&mut self.panel, &self.state);
        self.undo
            .apply(Owner::Panel, &end, &mut self.state, self.backend.as_ref());
        self.cancel_bypass(true);
        self.menus.close_if_stale(&self.state);
        self.context.close_if_stale(&self.state);
        // An analyzer list whose drawer is no longer live is closed, not only hidden.
        self.close_hidden_analyzer_list();
        // An open field whose band went or is no longer shown closes untouched (`entry::stale`).
        let stale = |o: &entry::Open| entry::stale(&self.state, o, self.window, self.regions);
        if self.entry.as_ref().is_some_and(stale) {
            self.entry = None;
        }
        let (eq, window, regions) = (&self.state, self.window, self.regions);
        let dyn_stale = |o: &entry::dynamics::Open| entry::dynamics::stale(eq, o, window, regions);
        if self.dyn_entry.as_ref().is_some_and(dyn_stale) {
            self.dyn_entry = None;
        }
        // An output field closes untouched once it has no place, or its drawer is no longer open.
        if self
            .output_entry
            .as_ref()
            .is_some_and(|o| self.output_entry_stale(o))
        {
            self.output_entry = None;
        }
        // The save field closes untouched where the layout has no preset name to put it on.
        if entry::save::rect(self.regions, self.window).is_none() {
            self.save_field = None;
            self.delete_confirm = None;
        }
        // The confirm closes whenever the loaded name changes (review N7): a host restore naming
        // another preset (answers 5), a save in flight landing under another spelling, a load.
        if (self.delete_confirm.as_ref()).is_some_and(|asked| *asked.name != *self.preset_label) {
            self.delete_confirm = None;
        }
        // The parameter display follows the hover any message may have changed.
        let used = |b| self.state.snapshot.band(b).used;
        let hovered = param_display::hovered_band(&self.state);
        // A typed field open on a box holds that box (`entry::Place::Box`).
        let held = (self.entry.as_ref()).filter(|o| o.place() == entry::Place::Box);
        self.param_display.pin(held.map(entry::Open::band));
        // A press held on the box, its value drag or 🎧, keeps its band hovered for the box,
        // also outside the window, so the hold and the fade start at the release (issue #34);
        // unlike the field's pin it does not outlast the parameter box switched off.
        let pressed = self.box_edit.band().or(self.solo).filter(|&b| used(b));
        self.param_display.observe(pressed.or(hovered), used);
        self.refresh_drawn_range();
        self.refresh_block_hold();
        // Any message may have changed the analyzer range or resolution.
        self.sync_analyzer_settings();
    }

    /// A row of the open Help menu chosen by `event` (`menus::help`): its switch toggled, kept in
    /// the state and written through the backend (saved with the session). No host parameter, no
    /// gesture, no undo state; the gates read the state from the next frame on
    /// (`refresh_drawn_range` at the end of this message). An event of another menu or of an
    /// opening already closed does nothing.
    fn toggle_chosen_switch(&mut self, event: context::Event) {
        let open = self.context.current();
        let help = open.filter(|o| matches!(o.target, context::Target::Help(_)));
        if let (Some(open), context::Event::Choose(serial, context::Command::Switch(switch))) =
            (help, event)
            && serial == open.serial
        {
            let switches = self.state.switches;
            self.state.switches = switches.with(switch, !switches.get(switch));
            self.backend.set_display_switches(self.state.switches);
        }
    }

    /// A row of the open window size list chosen by `event` (`menus::window_size`):
    /// a size → `choose_size` (the scaling kept), a step → `choose_step`. The window follows
    /// through its own `Resized`; no host parameter, no gesture, no undo state. A greyed row
    /// publishes no choice (the layer's rule 2). The same from the grip's list and from the `?`
    /// menu's. An event of another menu or of an opening already closed does
    /// nothing.
    fn take_window_choice(&mut self, event: context::Event) {
        let open = self.context.current();
        let lists = open.filter(|o| {
            matches!(
                o.target,
                context::Target::WindowSize(_) | context::Target::Help(_)
            )
        });
        let (Some(open), context::Event::Choose(serial, command)) = (lists, event) else {
            return;
        };
        if serial != open.serial {
            return;
        }
        match command {
            context::Command::WindowSize(size) => {
                let _state = self.backend.choose_size(size);
            }
            context::Command::Scaling(scaling) => {
                let _taken = self.backend.choose_step(scaling);
            }
            _ => {}
        }
    }

    /// The Help menu's `About SauceEQ` chosen by `event`: the about view opens at once, measured
    /// now ([`crate::about::Shown::measure`]); every menu closes (the Help menu by its layer's
    /// choice), an open analyzer or output panel stays (the view lies above them). An event of
    /// another menu or of an opening already closed does nothing.
    fn take_about_choice(&mut self, event: context::Event) {
        let open = self.context.current();
        let help = open.filter(|o| matches!(o.target, context::Target::Help(_)));
        if let (Some(open), context::Event::Choose(serial, context::Command::About)) = (help, event)
            && serial == open.serial
        {
            self.range_menu.close();
            self.menus.close();
            self.about = Some(crate::about::Shown::measure());
        }
    }

    /// The `?` menu's analyzer colours list's row chosen by `event`: the holder takes its style,
    /// every window on the holder is woken (each draws its next frame wholly in the style), and
    /// the settings file is written; the menu closes by its layer's choice. A failed write is
    /// dropped: the windows keep the style, the file its older value. No backend call, no host
    /// parameter, no undo state, no session or preset field. An event of another menu or of an
    /// opening already closed does nothing.
    fn take_analyzer_colours_choice(&mut self, event: context::Event) {
        let open = self.context.current();
        let help = open.filter(|o| matches!(o.target, context::Target::Help(_)));
        if let (
            Some(open),
            context::Event::Choose(serial, context::Command::AnalyzerColours(style)),
        ) = (help, event)
            && serial == open.serial
        {
            let _ = self.kept.set_analyzer_colours(style);
        }
    }

    /// The preset list opens (P-1, P-7; `menus::presets`), as `?`'s menu does: one menu at a
    /// time (the range drop-down and the shape / slope menu close, the right-click layer's other
    /// menus give way), a held solo ended first; its listing read from disk now, on this (the UI)
    /// thread, never kept from an earlier opening (without a store only the built-in preset
    /// exists). The default the marker names is read with it (L-10's tag, P-37). A layout
    /// without the list ([`menus::presets::has_list`]) opens nothing. An open list opens again
    /// (a press on the name while it is open: closed and reopened, P-9).
    fn open_presets(&mut self) {
        if !menus::presets::has_list(self.regions) {
            return;
        }
        let (entries, default) = match &self.presets {
            Some(store) => (store.list().entries, store.default_name()),
            None => (Vec::new(), None),
        };
        self.open_presets_on(entries, default);
    }

    /// [`Self::open_presets`] on the listing `entries` (the store's order: P-3) and the marker's
    /// `default`, read by the caller.
    pub(crate) fn open_presets_on(
        &mut self,
        entries: Vec<preset::store::Entry>,
        default: Option<String>,
    ) {
        self.set_solo(None);
        self.range_menu.close();
        self.menus.close();
        self.preset_list = entries;
        self.preset_default = default;
        self.context
            .open(context::Target::Presets, iced::Point::ORIGIN);
    }

    /// A row of the open preset list chosen by `event` (P-12 – P-17, P-20, P-22): a preset row
    /// loads that entry of the listing read at the opening through the load path ‹ › take
    /// ([`Self::load_named`]: everything open closes, open presses end, any gesture is closed,
    /// then one bracketed host gesture and one undo state, or the name only for the preset the
    /// state already is; nothing while the host is behind; a file gone or broken since the
    /// opening changes nothing and goes to stderr once); `Save` is the bar's `Save`
    /// ([`Message::SavePreset`]), `Save as` the save field on the loaded name
    /// ([`Message::OpenSaveField`]), `Set as default` the marker ([`Self::set_default_preset`]).
    /// The list closes either way (the layer's choice; the load path's `close_for_command` too).
    /// A greyed row publishes no choice (the layer's rule 2). An event of another menu or of an
    /// opening already closed does nothing.
    fn take_preset_choice(&mut self, event: context::Event) {
        let open = self.context.current();
        let list = open.filter(|o| o.target == context::Target::Presets);
        let (Some(open), context::Event::Choose(serial, command)) = (list, event) else {
            return;
        };
        if serial != open.serial {
            return;
        }
        match command {
            context::Command::Preset(index) => {
                let entry = menus::presets::entry_of(&self.preset_list, index);
                let name = entry
                    .map_or(preset::BUILT_IN, |e| e.name.as_str())
                    .to_owned();
                self.load_named(&name);
            }
            context::Command::SavePreset => self.handle(Message::SavePreset),
            context::Command::SaveAs => self.handle(Message::OpenSaveField),
            context::Command::SetDefault => {
                self.set_default_preset();
            }
            context::Command::RenamePreset => self.open_rename_field(),
            context::Command::DeletePreset => self.open_delete_confirm(),
            _ => {}
        }
    }

    /// What the preset list shows ([`menus::presets::Listed`]): the listing and default read at
    /// its last opening, the loaded name and whether it is dimmed.
    #[must_use]
    pub(crate) fn listed(&self) -> menus::presets::Listed<'_> {
        menus::presets::Listed {
            entries: &self.preset_list,
            loaded: &self.preset_label,
            dimmed: self.state.undo.differs_from_preset(),
            default: self.preset_default.as_deref(),
        }
    }

    /// `Set as default` (P-35 – P-37, review C9): the loaded preset becomes the one new
    /// instances start from — the marker written to name it (through a temporary file renamed
    /// over it, `preset::Store::set_default`); with `Flat` loaded the marker is removed; on the
    /// preset the marker already names (its file there) nothing is written (no toggle). While
    /// the name is dimmed nothing is done (P-36: the row is greyed; what is heard is not the
    /// file), nor while the loaded preset's file is gone or does not read (P-35 rev. 1: the row
    /// greyed as [`menus::presets::can_set_default`] over the listing read at the opening; here
    /// the file is read again, so one gone since the opening writes nothing). No undo state, no parameter change, no host call; allowed while the host is
    /// behind. A failed write changes nothing (the marker as it was) and goes to stderr once,
    /// not again while the same error repeats.
    // A failed write shows the failure message's text 15 under the name ([`Self::failure`]); one
    // that writes removes it.
    pub(crate) fn set_default_preset(&mut self) -> Defaulted {
        if self.state.undo.differs_from_preset() {
            return Defaulted::Dimmed;
        }
        let label = Arc::clone(&self.preset_label);
        let flat = *label == *preset::BUILT_IN;
        let written = match &self.presets {
            Some(store) if flat => store.set_default(None).map(|()| Defaulted::Cleared),
            Some(store) if store.load(&label).is_err() => return Defaulted::NoFile,
            Some(store) if store.default_name().as_deref() == Some(&*label) => {
                Ok(Defaulted::Unchanged)
            }
            Some(store) => store.set_default(Some(&label)).map(|()| Defaulted::Set),
            None => Err(PresetError::Io(
                std::io::ErrorKind::NotFound,
                "no preset folder".to_owned(),
            )),
        };
        match written {
            Ok(done) => {
                self.default_error = None;
                self.failure = None;
                done
            }
            Err(e) => {
                let line = format!("sauceeq: preset \"{label}\" not set as default: {e}");
                let reported = self.report_once(|app| &mut app.default_error, e, line);
                self.failure = Some(crate::bar::message::Failure::DefaultFailed);
                Defaulted::Failed { reported }
            }
        }
    }

    /// The listing the preset list shows (read at its last opening).
    #[cfg(test)]
    #[must_use]
    pub fn preset_list(&self) -> &[preset::store::Entry] {
        &self.preset_list
    }

    /// Undo (`redo` false) or Redo, as the bar's arrows: everything open closed first
    /// ([`Self::close_for_command`]), then one history step; then the A/B pair stored, as the
    /// step may have been a switch's (the step does not say). A step that is a switch's
    /// does nothing while the host is behind ([`Self::host_behind`]); an ordinary edit's is not
    /// held back (it rewrites no slot). Whether the step is a switch's is decided again after the
    /// closing path: a held ⏻'s state on top of a switch is taken back there, leaving the switch
    /// the step.
    fn step_history(&mut self, redo: bool) {
        let next_is_switch = |state: &EqState| {
            let undo = &state.undo;
            let next = if redo {
                undo.future.last()
            } else {
                undo.past.last()
            };
            next.is_some_and(UndoEntry::is_switch)
        };
        if next_is_switch(&self.state) && self.host_behind() {
            return;
        }
        self.close_for_command();
        let switch = next_is_switch(&self.state);
        if switch && self.host_behind() {
            return;
        }
        let before = self.backend.newest_set();
        if let Some(name) = self.undo.step(&mut self.state, self.backend.as_ref(), redo) {
            self.show_preset_name(name.as_deref());
        }
        self.backend.set_ab_slots(&self.state.ab);
        if switch {
            self.remember_switch(before, !redo);
        }
    }

    /// The one closing path before a command that rewrites the state: an Undo / Redo step (a
    /// switch's too), A/B, Copy and a preset load. The range drop-down, the right-click and
    /// Help menus, the shape / slope menu, the typed field and the save field close; every press
    /// left open ends ([`Self::end_open_presses`]); then any gesture still open is closed
    /// (`end_edit` for each of its parameters: a lost release of the bar's output-gain drag too,
    /// whose later values [`Self::on_bar_output`] then drops). So the old
    /// gesture's end comes before the command's first write, and its owner sends nothing after.
    // Undo / Redo close the right-click menu too. The shape /
    // slope menu and a typed field cannot be open when the bar's arrows or a key reach a step
    // (the menu's layer takes the press, the field's click-away swallows it, `keyboard_taken`).
    fn close_for_command(&mut self) {
        self.range_menu.close();
        self.context.close();
        self.menus.close();
        self.entry = None;
        self.output_entry = None;
        self.dyn_entry = None;
        self.save_field = None;
        self.delete_confirm = None;
        self.end_open_presses();
        self.undo.close(&mut self.state, self.backend.as_ref());
    }

    /// The editor's close (also [`Drop`]): a held arrow's hold ends through its own owner
    /// ([`Self::end_arrow_hold`]), then every press left open ends as before a command
    /// ([`Self::end_open_presses`]: the display's drag as on a leave, the knob's turn dropped, a
    /// held ⏻ taken back as on a release off it, a held 🎧 ended, the box's value drag closed),
    /// then the open gesture is closed ([`UndoGate::close`]: one `end_edit` for each parameter it
    /// holds, whoever owns it — the bar's output gain, the output drawer's knob and Depth, the
    /// slope menu's row drag — and its undo state kept, or dropped when every value came back).
    /// Nothing open: nothing is sent. Idempotent: a second call sends nothing. Menus, fields and
    /// the other window-only state go with the window and are left as they are.
    pub fn close_editor(&mut self) {
        self.end_arrow_hold();
        self.end_open_presses();
        self.undo.close(&mut self.state, self.backend.as_ref());
    }

    /// A/B: everything open closed ([`Self::close_for_command`]: a held 🎧 is ended
    /// first, as the switch carries the live Solo into the entered slot and never sends it), then
    /// the switch ([`EqState::switch_slot`]: one undo state, the other slot live, nothing
    /// selected or hovered), its differing parameters sent as one bracketed set of gestures, and
    /// the pair stored in the backend.
    // A switch is one undo state, Redo cleared, the slots keep their contents; every host value
    // follows the entered slot, so the host is told, one gesture per parameter as a preset load
    // or an Undo.
    fn switch_slot(&mut self) {
        if self.host_behind() {
            return;
        }
        self.close_for_command();
        let before = self.backend.newest_set();
        let sent = self.state.switch_slot();
        apply_changes_through(self.backend.as_ref(), &sent);
        self.backend.set_ab_slots(&self.state.ab);
        self.remember_switch(before, false);
    }

    /// Keeps the slot transition just made for [`Self::roll_back_unapplied_switch`]: its set (the
    /// backend's newest, if it moved from `before`; a transition between equal slots sends
    /// nothing and is not kept) and the direction that takes it back. Replaces any transition
    /// kept before. The backend keeps its record beside the pair just stored: the letter it left
    /// and the content it entered, for the next editor
    /// ([`resolve_left_switch`]) if this one closes before the outcome is known; none when not
    /// kept.
    fn remember_switch(&mut self, before: u64, back_is_redo: bool) {
        let set = self.backend.newest_set();
        self.sent_switch = (set != before).then_some(SentSwitch { set, back_is_redo });
        let record = self.sent_switch.map(|_| PendingSwitch {
            left: self.state.ab.active.other(),
            entered: AbSlots::slot_of(&self.state.snapshot),
        });
        self.backend.set_pending_switch(record.as_ref());
    }

    /// Takes back a slot transition the host never applied. Once the kept transition's set is no
    /// longer pending it is
    /// forgotten and its pending-switch record cleared; if the host took none of its writes
    /// ([`SetOutcome::Ignored`]), the transition is taken back locally as Undo / Redo steps would
    /// take it: everything open closed once ([`Self::close_for_command`]), then every ordinary
    /// entry above the switch in its history (the undo history, or the redo history after an
    /// Undo of a switch) stepped back, newest first, and then the switch itself, each step
    /// through `UndoGate::step` (the switch's through `EqState::slot_transition`) with its
    /// parameters sent as one bracketed set; then the pair stored. Called on `HostChanged` before
    /// the re-read, while the live slot still holds what the transition entered and the edits on
    /// it: afterwards the left slot's content is live under its letter, the entered slot's
    /// content (without the edits) is the other slot, and the switch and then the edits are in
    /// the other history, so Redo (Undo) replays them in the order made.
    ///
    /// The switch is found by its kind: the newest switch entry of its history is the kept one,
    /// as every later transition replaces the kept one ([`Self::remember_switch`]) and nothing
    /// else adds a switch entry or takes the kept one out but the limit (it would take 100 edits
    /// on top within the outcome's ≈ 150 – 300 ms) or, after an Undo of a switch, a new edit,
    /// which clears the redo history: no rollback then. A Copy or a new preset load cannot be
    /// made on top of it: until the poll that resolves the set Ignored at least one of its
    /// writes awaits the host, so [`Self::host_behind`] refuses both (and every other
    /// transition) up to that poll, whose `HostChanged` runs this first. A load's state can
    /// still sit above it in the redo history: load, switch, Undo of the switch, Undo of the
    /// load (a load's step is not held back). The rollback then redoes the load and the switch,
    /// and the bar shows the name the last load step brought back (the newest on Redo, the
    /// oldest on Undo).
    ///
    /// The closing path runs with no user input, as for any command that rewrites the state:
    /// an open menu or range drop-down closes, a typed field closes and its typed text is lost, a
    /// held 🎧 or knob press ends (its later moves and release send nothing; a knob turned so far
    /// is an entry above the switch), and a held ⏻ is taken back (its state leaves the history),
    /// all before the rollback's first write. When the switch is gone from its history nothing
    /// closes and nothing is rolled back (a held knob keeps sending). In a real host a held ⏻'s
    /// take-back makes its own writes, so they are pending at once: Ctrl+Z while ⏻ is held on top of a switch never undoes the switch — the first press
    /// takes the hold back and its switch step is refused ([`Self::step_history`]), a second
    /// press, once the host has caught up, undoes the switch (a SauceEQ rule, consistent with the
    /// guard).
    ///
    /// No rollback when only some writes timed out (host automation overriding a parameter of
    /// the set: the live slot keeps the host's value for it). The rollback's own sets are never
    /// kept, so at most one rollback follows each transition the user made: it cannot loop.
    // A SauceEQ safety rule for a host that drops its writes: an edit on top is stepped back
    // with the switch, not left to lose B.
    fn roll_back_unapplied_switch(&mut self) {
        let Some(sent) = self.sent_switch else {
            return;
        };
        let outcome = self.backend.set_outcome(sent.set);
        if outcome == SetOutcome::Pending {
            return;
        }
        self.sent_switch = None;
        self.backend.set_pending_switch(None);
        if outcome != SetOutcome::Ignored {
            return;
        }
        // The switch is looked for before anything closes: with
        // none left there is nothing to roll back, and a held press or an open field stays as it
        // is. Its depth is counted after the closing path, which can take a held ⏻'s entry out
        // but never adds or removes a switch entry.
        if entries_above_switch(&self.state.undo, sent.back_is_redo).is_none() {
            return;
        }
        self.close_for_command();
        let Some(above) = entries_above_switch(&self.state.undo, sent.back_is_redo) else {
            return;
        };
        let backend = self.backend.as_ref();
        let mut named = None;
        for _ in 0..=above {
            named = (self.undo.step(&mut self.state, backend, sent.back_is_redo)).or(named);
        }
        if let Some(name) = named {
            self.show_preset_name(name.as_deref());
        }
        self.backend.set_ab_slots(&self.state.ab);
    }

    /// Copy: everything open closed ([`Self::close_for_command`]), then the live slot
    /// copied into the other one ([`EqState::copy_slot`]: Copy goes dim, no undo state, Redo
    /// kept) and the pair stored in the backend. No parameter changes: no host call.
    // "Copy dim; Redo still bright". The closing path before it, as for a switch (with one
    // pointer only a lost release needs it).
    fn copy_slot(&mut self) {
        if self.host_behind() {
            return;
        }
        self.close_for_command();
        self.state.copy_slot();
        self.backend.set_ab_slots(&self.state.ab);
    }

    /// Whether the host has not yet taken every write the UI sent
    /// ([`ParamBackend::writes_pending`]), so a command that rewrites a slot — A/B, an Undo / Redo
    /// of a switch, Copy, a preset load — does nothing: no press ends, no menu closes, nothing is
    /// sent or recorded, and the bar shows what it showed. With a
    /// host that processes or flushes the writes this lasts until its next echo; a user meets it
    /// only with a host that does neither. Copy sends nothing, but it would overwrite the slot a
    /// switch the host may still drop has just left, the only copy of that slot's content, which
    /// the rollback ([`Self::roll_back_unapplied_switch`]) brings back.
    // A SauceEQ safety rule for a host that drops its writes. It
    // caps the host's queue at one switch's set (≤ 519 events of the CLAP wrapper's 2048) and
    // never stacks a slot transition on values the host may still drop.
    fn host_behind(&self) -> bool {
        self.backend.writes_pending()
    }

    /// Ends what a press left open before a step or a key command: the display's press as on a
    /// leave, the knob's turn dropped (its next move writes nothing), a held ⏻ taken back as on a
    /// release off it (a held Freeze as on its cancel), a held 🎧 ended as on its release, so
    /// its host gesture is closed before the command's own and the later release sends nothing.
    /// None of them changes the selection.
    fn end_open_presses(&mut self) {
        self.end_presses(true);
    }

    /// [`Self::end_open_presses`], with a held ⏻ and Freeze taken back (`take_back`) or only dropped: its
    /// release then sends nothing, its gesture stays open for the caller's `UndoGate::close`,
    /// which ends it and keeps the values the host holds (a restored session's).
    fn end_presses(&mut self, take_back: bool) {
        let end = graph::interaction::end_lost(&mut self.interaction);
        self.undo
            .apply(Owner::Display, &end, &mut self.state, self.backend.as_ref());
        self.panel = panel::Gesture::default();
        if take_back {
            self.cancel_bypass(false);
            self.cancel_freeze();
        } else {
            self.bypass = panel::buttons::BypassHold::default();
            self.freeze = analyzer_panel::FreezeHold::default();
        }
        self.set_solo(None);
        self.close_box_edit();
    }

    /// Whether a layer owns the keyboard, so the shortcuts do nothing and that layer's own keys
    /// work: the range drop-down, a shape / slope menu, a right-click menu, an analyzer drawer's
    /// choice list, a typed-entry field, the save field, About or the delete confirm
    /// open. The display
    /// delivers every shortcut those layers let through (they take only the keys they use), so
    /// this is the one gate.
    #[must_use]
    pub(crate) fn keyboard_taken(&self) -> bool {
        self.range_menu.is_open()
            || self.menus.kind().is_some()
            || self.context.is_open()
            || self.entry.is_some()
            || self.output_entry.is_some()
            || self.dyn_entry.is_some()
            || self.save_field.is_some()
            || self.about.is_some()
            || self.delete_confirm.is_some()
            || self.analyzer_list.setting().is_some()
    }

    /// Whether a mouse press is held on a control (issue #34): the display's machine not idle
    /// (a dot or curve drag, a lasso, a held press), the box's value drag, a panel knob turn, a
    /// held ⏻, Freeze or 🎧, or any gesture open in the undo gate (the bars' output drags, the
    /// drawer's knobs, the menu's row drag). An arrow hold is ended before a shortcut reads it.
    #[must_use]
    fn press_held(&self) -> bool {
        self.interaction.mode != graph::interaction::Mode::Idle
            || self.box_edit.is_open()
            || self.panel != panel::Gesture::default()
            || self.bypass.is_held()
            || self.freeze != analyzer_panel::FreezeHold::default()
            || self.solo.is_some()
            || !self.undo.open.is_empty()
    }

    /// A shortcut, each the button it mirrors: Undo / Redo the
    /// arrows (nothing where the arrow is dim); Delete the panel's ✕, one undo state, after the
    /// presses left open end (nothing with nothing selected); Select All the lasso's selection
    /// of every band in band order, no parameter and no undo state (nothing with no band, or
    /// while a press is held anywhere, [`Self::press_held`]: a drag keeps its selection); Copy
    /// and Paste the right-click menus', Copy on the selected bands — during a held press that
    /// has changed values, those from before the press (the settled values, issue #34; a band
    /// the press created is not there yet), the press left as it is.
    fn on_key(&mut self, command: crate::keys::KeyCommand) {
        use crate::keys::KeyCommand;
        if self.keyboard_taken() {
            return;
        }
        // Another key's shortcut ends an arrow hold first (its gesture closed, its state kept).
        self.end_arrow_hold();
        let actions = match command {
            KeyCommand::Undo | KeyCommand::Redo => {
                let (undo, redo) = (&self.state.undo, command == KeyCommand::Redo);
                if (redo && undo.can_redo()) || (!redo && undo.can_undo()) {
                    self.step_history(redo);
                }
                return;
            }
            // The presses ended move no band and change no selection: ✕'s actions stay the same.
            KeyCommand::Delete => {
                let actions = panel::buttons::delete(&self.state);
                if actions.is_empty() {
                    return;
                }
                self.end_open_presses();
                actions
            }
            KeyCommand::SelectAll => {
                let bands = self.state.used_bands();
                if bands.is_empty() || self.press_held() {
                    return;
                }
                vec![Action::SetSelection(bands)]
            }
            // The menus' Copy on the selected bands: no parameter, no undo state;
            // with nothing selected the clipboard is kept. An open gesture that pushed its undo
            // state (the newest) is read with that state undone, on a copy of the state.
            KeyCommand::Copy => {
                let settled = (!self.undo.open.is_empty() && self.undo.pushed)
                    .then(|| self.state.undo.past.last())
                    .flatten()
                    .map(|entry| {
                        let mut eq = self.state.clone();
                        entry.restore(&mut eq.snapshot, false);
                        eq
                    });
                let bands = context::actions::selected(settled.as_ref().unwrap_or(&self.state));
                if !bands.is_empty() {
                    self.clipboard.set(bands);
                }
                return;
            }
            // The menus' Paste, after the presses left open end, as Delete.
            KeyCommand::Paste => {
                let actions = context::actions::paste(&self.state, &self.clipboard.bands());
                if actions.is_empty() {
                    return;
                }
                self.end_open_presses();
                actions
            }
        };
        let backend = self.backend.as_ref();
        self.undo
            .apply(Owner::OneShot, &actions, &mut self.state, backend);
    }

    /// An arrow key (issue #29): Up / Down step the gain of every selected band that has one by
    /// 1 dB (Shift 0.1 dB), Left / Right the frequency of every selected band by a semitone (Shift
    /// 10 cents), each clamped at its range. A fresh press ends any hold and begins one on the
    /// bands it moves — one host gesture on their parameter, held open across the repeats, one undo
    /// state; with Proportional Q on, a gain hold moves each Bell's Q by the GAIN knob's law, from
    /// the hold's first press ([`crate::keys::ArrowHold::couple`]) — if no layer owns the keyboard ([`Self::keyboard_taken`]: a menu or a field keeps
    /// its own arrows), no press is held on the display and no other source's gesture is open;
    /// with nothing it would move, nothing. A repeat of the held arrow steps again inside the
    /// gesture (Shift read at each step). A release is held back ([`crate::keys::ArrowHold`]) and
    /// ends the hold on the first tick past the pair window; a mouse press or the focus loss
    /// (`End`) or another shortcut ends it at once.
    fn on_arrow(&mut self, event: crate::keys::ArrowEvent) {
        use crate::keys::{ArrowEvent, HoldStep};
        let (nudge, repeat) = match event {
            ArrowEvent::Release { arrow, at } => return self.arrows.release(arrow, at),
            ArrowEvent::End => return self.end_arrow_hold(),
            ArrowEvent::Press { nudge, repeat, .. } => (nudge, repeat),
        };
        match self.arrows.press(nudge.arrow, repeat) {
            HoldStep::Ignore => {}
            HoldStep::Continue if self.keyboard_taken() => self.end_arrow_hold(),
            HoldStep::Continue => self.arrow_step(nudge, false),
            HoldStep::Start => {
                self.end_arrow_hold();
                let idle = self.interaction.mode == graph::interaction::Mode::Idle;
                let foreign = !self.undo.open.is_empty() && self.undo.owner != Some(Owner::Keys);
                if self.keyboard_taken() || !idle || foreign {
                    return;
                }
                let eq = &self.state;
                let start: Vec<(BandId, sauceeq_dsp::band::BandParams)> =
                    (eq.used_bands().into_iter())
                        .filter(|&b| eq.selection.contains(b))
                        .map(|b| (b, eq.snapshot.band(b).params))
                        .filter(|&(_, p)| nudge.step(p).is_some())
                        .collect();
                if start.is_empty() {
                    return;
                }
                self.arrows.begin(nudge.arrow, &start, eq.gain_q);
                self.arrow_step(nudge, true);
            }
        }
    }

    /// One step of the held arrow on its bands still used, through the gate as [`Owner::Keys`]:
    /// the gesture begun on the first (`begin`), continued after.
    fn arrow_step(&mut self, nudge: crate::keys::Nudge, begin: bool) {
        let eq = &self.state;
        let mut actions = Vec::with_capacity(self.arrows.bands().len() + 1);
        if begin {
            actions.push(Action::BeginGesture(self.arrows.params()));
        }
        for &b in self.arrows.bands().iter().filter(|&&b| eq.is_used(b)) {
            if let Some(to) = nudge.step(eq.snapshot.band(b).params) {
                actions.push(Action::SetBand(b, self.arrows.couple(b, to)));
            }
        }
        let backend = self.backend.as_ref();
        self.undo
            .apply(Owner::Keys, &actions, &mut self.state, backend);
    }

    /// Ends the arrow hold, if any: its gesture's `EndGesture` (nothing if another source has
    /// closed it meanwhile), its undo state kept, dropped if every value is back.
    fn end_arrow_hold(&mut self) {
        let params = self.arrows.end();
        if params.is_empty() {
            return;
        }
        let backend = self.backend.as_ref();
        let end = [Action::EndGesture(params)];
        self.undo.apply(Owner::Keys, &end, &mut self.state, backend);
    }

    /// Sets [`EqState::expanded_range`] from the interaction as any message left it: while a dot
    /// drag is held, the first range from the chosen one upward that the
    /// dragged nodes stay within 1.1 × of ([`graph::geometry::drag_range`], evaluated on every move
    /// so the chosen range returns the moment they are back within it); otherwise, after the release or
    /// any other end of the drag, none (a release while expanded has made the expanded range the
    /// chosen one first, [`Self::keep_expanded_range_on_release`]). Nothing else expands the
    /// range: typed or knob-set values, the wheel, Undo / Redo or a host change with no drag held.
    /// With the Help menu's auto range off nothing expands it at all.
    fn refresh_drawn_range(&mut self) {
        let chosen = self.state.snapshot.display_range;
        // Auto-expand range off → the expansion rule is not
        // applied, the chosen range stays. The one gate: no expanded range, so
        // a release keeps none either (`keep_expanded_range_on_release`). Switched off
        // during a held expanded drag, the chosen range returns at once (this runs after every
        // message); the drag keeps its px per dB and its ±30 dB clamp (the interaction never
        // reads the drawn range).
        let auto = self.state.switches.auto_range;
        let drawn = match &self.interaction.mode {
            graph::interaction::Mode::DragNode(drag) if auto => {
                let snapshot = &self.state.snapshot;
                let slots = drag.start.iter().map(|&(band, _)| snapshot.band(band));
                let dragged = slots.filter(|s| s.used).map(|s| s.params);
                graph::geometry::drag_range(chosen, dragged)
            }
            _ => chosen,
        };
        self.state.expanded_range = (drawn != chosen).then_some(drawn);
    }

    /// A dot drag released while the
    /// drawn range is expanded keeps it, and the chosen range becomes it (the drop-down checks
    /// it). One Undo takes back the gain and the range together, so the range is set
    /// inside the drag's still open gesture, before `event` ends it: one undo state, the host's
    /// value bracketed once. Done before the machine runs, so the release's hover is judged at the
    /// range the display then draws. A node already back inside has dropped the expansion
    /// and nothing changes.
    // A dot drag's left release counts inside or outside the window, and also with no pointer
    // position: the display sends that release as a `Leave` (`graph::Display`), the only `Leave` a
    // held dot drag gets (the pointer leaving the window with the button held is a `LeaveHeld`, and the drag
    // goes on). Only a real release keeps the range; a drag ended otherwise (a lost
    // release ended by the next press, Undo / Redo during the drag, its band deleted by the host)
    // draws the chosen range again, as the expansion is dropped when the drag leaves the machine.
    // The same at every range; Redo brings the dropped values and the expanded range again, from
    // the same state.
    fn keep_expanded_range_on_release(&mut self, event: graph::interaction::InputEvent) {
        use graph::interaction::{Button, InputEvent};
        let release = matches!(
            event,
            InputEvent::Release {
                button: Button::Left,
                ..
            } | InputEvent::Leave
        );
        // Set only while a dot drag is held (`refresh_drawn_range` after every message).
        let Some(expanded) = self.state.expanded_range.filter(|_| release) else {
            return;
        };
        let backend = self.backend.as_ref();
        self.undo
            .change_within(Owner::Display, &mut self.state, backend, |eq| {
                eq.snapshot.display_range = expanded;
            });
    }

    /// Takes back a held ⏻ press (`only_if_band_not_shown`: only once the panel no longer shows
    /// the band it showed at the press): every changed `Enabled` of a band still used back, the
    /// gesture ended, no undo state ([`UndoGate::revert`]).
    fn cancel_bypass(&mut self, only_if_band_not_shown: bool) {
        let back = if only_if_band_not_shown {
            self.bypass.cancel_if_band_not_shown(&self.state)
        } else {
            self.bypass.cancel()
        };
        if let Some(back) = back {
            let backend = self.backend.as_ref();
            self.undo.revert(&back, &mut self.state, backend);
        }
    }

    /// The display range `range` as one undo state, none when it is the current one.
    fn set_display_range(&mut self, range: DisplayRange) {
        let backend = self.backend.as_ref();
        self.undo.change(&mut self.state, backend, |eq| {
            eq.snapshot.display_range = range;
        });
    }

    /// The parameter display's events. All but a solo's end and a
    /// drag's end come with the pointer on the box of a band that exists, or with a value drag of
    /// that band held: that band stays hovered, with no creation preview, so the box stays at
    /// full opacity (not while the range drop-down is open). ⏻ toggles that
    /// band's bypass and ✕ deletes it, one undo state each; the deleted band leaves the selection
    /// like any deleted band, and its box goes with it. A value drag is one gesture through the
    /// gate ([`Owner::ParamDisplay`]), begun at its first change, one undo state, ended on its
    /// release; a wheel notch on a value one gesture per event, notches up to 525 ms apart on one
    /// value one undo state ([`UndoGate::apply_from`]). ⌄'s press
    /// ([`param_display::Event::Menu`]) opens the band's menu, with the selection a right press on
    /// its dot gives, closing any other menu first; a right press on the box
    /// opens nothing (only [`param_display::Event::Over`]). A click on the slope
    /// value or ⇕ ([`param_display::Event::SlopeMenu`]) opens the band's slope menu beside the
    /// box, closing any other menu first, and changing nothing.
    /// Every box event but a drag step ends a value drag still open (its release lost), and so
    /// does a step for a band no longer used; a double-click on a value (typed entry)
    /// opens that value's typed field on the box (`entry::Place::Box`). A move while 🎧 is held
    /// sweeps the soloed band (`param_display::sweep`, issue #37): one gesture through the gate
    /// ([`Owner::ParamDisplay`]), begun at its first change, one undo state, ended with the solo
    /// ([`Self::set_solo`]); a move for a solo no longer held does nothing, one for a band no
    /// longer used ends the solo.
    fn on_param_display(&mut self, event: param_display::Event) {
        use param_display::Event as E;
        if !matches!(event, E::Drag { .. }) {
            self.close_box_edit();
        }
        let band = match event {
            E::SoloRelease => return self.set_solo(None),
            E::DragEnd => return,
            E::Over(b) | E::Bypass(b) | E::Delete(b) | E::SoloPress(b) => b,
            E::Drag { band, .. } | E::Wheel { band, .. } | E::Entry { band, .. } => band,
            E::SoloMove { band, .. } => band,
            E::Menu { band, .. } | E::SlopeMenu { band, .. } | E::Picker { band, .. } => band,
        };
        if !self.state.is_used(band) {
            if matches!(event, E::SoloMove { .. }) {
                self.set_solo(None);
            }
            return self.close_box_edit();
        }
        // A drag step leaves the hover as it is: its press set it, and the held press keeps the
        // box (`box_edit`, `refresh`), so a step that comes after a leave, outside the window,
        // does not bring the hover back and the box fades after the release (issue #34). So
        // does a solo sweep's move.
        let step = matches!(event, E::Drag { .. } | E::SoloMove { .. });
        if !self.range_menu.is_open() && !step {
            self.state.hover = Some(crate::model::Hover::band(band));
        }
        let params = self.state.snapshot.band(band).params;
        // As the panel's knobs: the window and the chosen range (the travel cancels out).
        let (window, range) = (self.window, self.state.snapshot.display_range);
        let (regions, view) = (self.regions, self.state.view);
        let layout = move || graph::layout::Layout::new(window, regions, range, view);
        let (owner, actions) = match event {
            E::Bypass(_) => (Owner::OneShot, param_display::input::bypass(&params, band)),
            // The box's band, not the selection; no "select another band" (that is the panel's
            // ✕).
            E::Delete(_) => (Owner::OneShot, vec![Action::DeleteBands(vec![band])]),
            E::SoloPress(_) => return self.set_solo(Some(band)),
            // ⌄ opens the band menu on the
            // press, and that press selects the box's band (B2, B1 dropped), by a right press on
            // the dot's rule (`band_menu`). (A right press on the box opens nothing: it is only
            // `Over`, `param_display::input`.) One menu at a time; a solo still held (its release
            // lost) ends first, as for 🎧; the band stays hovered, so its box stays under the menu
            // (the hover kept there, `Message::Interaction`).
            E::Menu { at, .. } => {
                self.set_solo(None);
                self.range_menu.close();
                self.menus.close();
                self.state.hover = Some(crate::model::Hover::band(band));
                let pos = graph::geometry::Point::new(f64::from(at.x), f64::from(at.y));
                let actions = graph::interaction::band_menu(&self.state, band, pos);
                let backend = self.backend.as_ref();
                self.undo
                    .apply(Owner::OneShot, &actions, &mut self.state, backend);
                if let Some((target, at)) = context::opening(&actions) {
                    self.context.open(target, at);
                }
                return;
            }
            // A click on
            // the box's slope value or ⇕ opens the band's slope menu beside the box, its current
            // row marked, also with a multi-selection; opening it changes nothing (no host call,
            // no undo state, the selection as it is). A row is `Message::Menu` (`menus::choose`).
            // One menu at a time; a solo still held (its release lost) ends first, as for ⌄.
            // Where it opens is the layout's (beside the box on [`Regions::REFERENCE`], one of
            // three places on the product; `param_display::slope_menu_anchor`).
            // The box as the layer placed it: in the canvas's size, which a resize changes before
            // `Message::Resized` reaches `self.window`.
            E::SlopeMenu { at, size, .. } => {
                self.set_solo(None);
                self.range_menu.close();
                self.context.close();
                let shown = self.param_display();
                let regions = self.regions;
                let anchor =
                    param_display::slope_menu_anchor(regions, shown.as_ref(), size, band, at);
                if let Some(anchor) = anchor {
                    self.menus.open_from_box(&self.state, band, anchor);
                }
                return;
            }
            // A click on the box's shape button opens its shape picker above or below the box
            // (`param_display::picker`), a menu of the menus' layer: one menu at a time, a solo
            // still held ends first, as for ⇕; opening it changes nothing. A cell is
            // `Message::Menu` (`menus::choose`: one gesture, one undo state). The box as the
            // layer placed it, in the canvas's size.
            E::Picker { size, .. } => {
                self.set_solo(None);
                self.range_menu.close();
                self.context.close();
                let shown = self.param_display();
                let from = param_display::picker_from(self.regions, shown.as_ref(), size, band);
                if let Some(from) = from {
                    self.menus.open_picker(&self.state, band, from);
                }
                return;
            }
            E::Drag {
                field,
                delta,
                start,
                ..
            } => {
                let (e, eq) = (&mut self.box_edit, &self.state);
                let actions =
                    param_display::edit::drag(e, eq, &layout(), (band, field), delta, start);
                (Owner::ParamDisplay, actions)
            }
            // The box's wheel notches up to 525 ms apart on one value are one undo state,
            // on the box's own clock; each is still one host gesture.
            E::Wheel {
                field,
                notches,
                fine,
                t_ms,
                ..
            } => {
                let at = (band, field);
                let actions = param_display::edit::wheel(&self.state, &layout(), at, notches, fine);
                let notch = Some(Notch {
                    source: WheelSource::Box,
                    t_ms,
                });
                let (eq, backend) = (&mut self.state, self.backend.as_ref());
                return (self.undo).apply_from(Owner::OneShot, notch, &actions, eq, backend);
            }
            // A double-click on a value opens that value's typed field on the box.
            E::Entry { field, .. } => {
                use crate::widgets::entry_logic::FieldId;
                let field = match field {
                    param_display::layout::Field::Freq => FieldId::Frequency,
                    param_display::layout::Field::Gain => FieldId::Gain,
                    param_display::layout::Field::Q => FieldId::Q,
                    param_display::layout::Field::Slope => FieldId::Slope,
                };
                return self.open_entry(entry::Place::Box, band, field);
            }
            // The held 🎧's sweep; a move after Undo, Delete or a menu ended the solo does
            // nothing until the next press.
            E::SoloMove {
                from,
                from_ms,
                at,
                t_ms,
                fine,
                ctrl,
                ..
            } => {
                use param_display::sweep::{Move, Sweep};
                if self.solo != Some(band) {
                    return;
                }
                let pt = |p: iced::Point| graph::geometry::Point::new(p.x.into(), p.y.into());
                let press = (pt(from), from_ms);
                let sweep = match &mut self.solo_sweep {
                    Some(s) if s.band() == band && s.press() == press => s,
                    slot => slot.insert(Sweep::new(band, press)),
                };
                let at = pt(at);
                let m = Move {
                    at,
                    t_ms,
                    fine,
                    ctrl,
                };
                (
                    Owner::ParamDisplay,
                    sweep.on_move(&self.state, &layout(), m),
                )
            }
            E::Over(_) | E::SoloRelease | E::DragEnd => return,
        };
        let backend = self.backend.as_ref();
        self.undo.apply(owner, &actions, &mut self.state, backend);
    }

    /// Ends the parameter box's open value drag, if any: its host gesture closed (begun only at
    /// its first change), so the held press's later moves and release send nothing.
    fn close_box_edit(&mut self) {
        let end = param_display::edit::close(&mut self.box_edit);
        let backend = self.backend.as_ref();
        self.undo
            .apply(Owner::ParamDisplay, &end, &mut self.state, backend);
    }

    /// 🎧 held: a solo still held ends first — its sweep's gesture ended through the gate first
    /// (issue #37: one undo state if it changed anything), then `Solo` back to false, its host
    /// gesture ended — then `band`'s `Solo` is set true inside a host gesture opened on it, which its end
    /// closes. Neither records an undo state, and the undo gate never sees them.
    // Momentary solo while held: a momentary audition is not an edit, so no undo state.
    fn set_solo(&mut self, band: Option<BandId>) {
        if let Some(sweep) = self.solo_sweep.take() {
            let (end, backend) = (sweep.end(), self.backend.as_ref());
            (self.undo).apply(Owner::ParamDisplay, &end, &mut self.state, backend);
        }
        let id = |b| ParamId::Band(b, BandParam::Solo);
        let backend = self.backend.as_ref();
        if let Some(b) = self.solo.take() {
            let off = ParamValue::Bool(false);
            self.state.snapshot.set(id(b), off);
            backend.set(id(b), off);
            backend.end_edit(id(b));
        }
        if let Some(b) = band.filter(|&b| self.state.is_used(b)) {
            let on = ParamValue::Bool(true);
            backend.begin_edit(id(b));
            self.state.snapshot.set(id(b), on);
            backend.set(id(b), on);
            self.solo = Some(b);
        }
    }

    /// The parameter display's box as drawn now (band, values, opacity), if any.
    #[must_use]
    pub fn param_display(&self) -> Option<param_display::Model> {
        param_display::model(&self.state, self.regions, &self.param_display)
    }

    /// Renders the window: the graph, the range drop-down's and the right-click menu's shields
    /// ([`range::Shield`]: they draw nothing), the band panel ([`crate::panel`], drawn while a
    /// band is selected), the top and bottom strips, with the parameter display
    /// ([`crate::param_display`]) at its layout's place among them (`HoverBox::layer`: over the
    /// graph on [`Regions::REFERENCE`], over the band panel on the product), the hover panels' layer ([`crate::hoverpanel::layer`]), the range drop-down's
    /// layer ([`crate::menus::range`]), the right-click menu's
    /// ([`crate::menus::context`]), the open shape / slope menu ([`crate::menus`]) and the
    /// typed-entry field on top ([`crate::entry::layer`]), all filling the window
    /// ([`crate::bar`]). Without the spike
    /// the graph is [`graph::view`] of the live state (bands, selection, range), which every
    /// scene renders.
    #[must_use]
    pub fn view(&self) -> Element<'_, Message> {
        // The mode first, so every colour read while this tree is built or drawn
        // on this (the window's) thread comes from its palette (`theme::palette`).
        crate::theme::use_mode(self.kept.mode());
        let regions = self.regions;
        let graph = match &self.spike {
            Some(spike) => widget::view(&spike.scene, &spike.layers, &spike.metrics, regions),
            None => {
                let held = graph::draw::held(&self.interaction.mode);
                let menu_open = self.context.is_open() || self.range_menu.is_open();
                let meter = (
                    self.meter_draw(),
                    held,
                    menu_open,
                    self.scale,
                    self.range_menu.is_open(),
                    self.interaction.drawing_out(),
                );
                let shown = (
                    self.size_list_open(),
                    self.kept.analyzer_colours(),
                    self.dyn_live,
                    self.interaction.dyn_pointer(),
                );
                let hover_now = graph::fades::hover_now(&self.state);
                let shown_box = self
                    .param_display()
                    .filter(|m| m.alpha > 0.0)
                    .map(|m| m.band);
                let faded = (self.fades.fades(), self.fades.fills(hover_now), shown_box);
                graph::view_held(&self.state, regions, self.spectra(), meter, shown, faded)
            }
        };
        let name = Arc::clone(&self.preset_label);
        let (state, output, look) = (self.bar_state(), self.bar_output(), self.bar_look());
        let surface = self.bar_surface();
        let bars = crate::bar::view(state, output, name, regions, look, surface);
        // Both shields take a press on a box under them, over a dot too; a box over them keeps
        // their rule itself (the menus' cells, below).
        let shown_box = self.param_display();
        // Its control shows open only for a menu it opened (not the box's slope menu). The block
        // is drawn at the band controls' fade value, a leaving one drawn only (`panel::fade`).
        let menu = self.menus.panel_kind();
        let live_block = self.block_fade.live(&self.state);
        let menu = menu.filter(|_| live_block);
        let shown = (self.block_fade.model(&self.state)).map(|m| panel::Model { menu, ..m });
        let live = shown.map(|m| crate::panel::dynamics::live::Live {
            bars: self.dyn_live(m.band),
            numbers: self.dyn_numbers(m.band),
            no_sidechain: !self.sidechain_present,
        });
        let panel = panel::Panel::new(shown, regions)
            .faded(self.panel_fade())
            .drawn_only(!live_block)
            .settling(self.block_moved.is_some())
            .live(live.unwrap_or_default())
            .into();
        // The drop-down shows and checks the chosen range; the closed button's text is the
        // graph's, at the drawn range. It cannot be open during a dot drag: the press
        // that would start one closes it. Its shield sits below the panel and the bars, so of a
        // press that closed the menu it sees only what reaches the display.
        let (range, shield, range_passed) =
            range::view(self.range_menu, &self.state, regions, shown_box);
        let menus = menus::view(&self.state, regions, &self.menus);
        // The right-click menu above the drop-down; its shield beside the drop-down's. A right
        // press during the display's own left press goes on to it (its machine opens nothing then).
        let display_held = self.interaction.mode != graph::interaction::Mode::Idle;
        let (context, context_shield, context_passed) = context::view(
            self.context,
            &self.state,
            regions,
            &self.clipboard,
            display_held,
            self.listed(),
            shown_box,
            self.kept.analyzer_colours(),
        );
        // The analyzer drawer's choice list just above the drawers; its shield among the menus'.
        let (analyzer_list, analyzer_shield, list_passed) =
            analyzer_panel::list_view(self, shown_box);
        // A box over the band controls lies above the menus' shields and below the three menu
        // layers, and keeps the shields' rule for a press on it on the cells they read: set by
        // the layers for each press before it reaches the box.
        let cells = Some((range_passed, context_passed, list_passed));
        let param_display = param_display::view(
            &self.state,
            regions,
            &self.param_display,
            cells,
            param_display::box_open(shown_box.as_ref(), self.context, &self.menus),
        );
        // The typed-entry layer above every other one (`crate::entry::layer`): the save field
        // while it is open (no value field is then), else a value field or nothing.
        let entry = match (&self.save_field, &self.output_entry, &self.dyn_entry) {
            (Some(open), _, _) => entry::save::view(regions, open),
            (None, Some(open), _) => entry::output::view(regions, open),
            (None, None, Some(open)) => entry::dynamics::view(&self.state, regions, open),
            (None, None, None) => entry::layer::view(&self.state, regions, self.entry.as_ref()),
        };
        // The hover panels above the bars, below the lists, menus and the entry field.
        let hover = crate::hoverpanel::layer::view(
            &self.hover,
            regions,
            analyzer_panel::look(self),
            output_panel::look(self),
        );
        let message = crate::bar::message::view(self.message_layer());
        // The delete confirm (L19, directly above the menus), always in the stack (review N6).
        let confirm = crate::bar::confirm::view(self.confirm_layer());
        // The about view (L22) above every other layer, the help hint included; its
        // shield beside the menus' two, under the band controls (`crate::about`).
        let (about, about_passed) =
            crate::about::view(self.about, &self.state, regions, shown_box, self.scale);
        // The help hint (L21): above the typed field, under the about view; it takes nothing.
        let hint = hints::view(self);
        // The value tooltip (L20): above the typed field, under the hint; it takes nothing.
        let value_tip = value_tip::view(self);
        let about_shield = menus::help::about_shield(&self.state, regions, shown_box, about_passed);
        // The draw order, bottom first: … the bars, the open panel (the
        // drawers), the lists and menus (L19), the delete confirm (L19, above them: it takes
        // every input while it shows), the failure message (L19b), the typed field, the
        // value tooltip (L20), the help hint (L21), then the about view (L22).
        let mut layers = vec![
            graph,
            shield,
            context_shield,
            panel,
            bars,
            hover,
            analyzer_list,
            range,
            context,
            menus,
            confirm,
            message,
            entry,
            value_tip,
            hint,
            about,
        ];
        layers.insert(
            param_display::stack_index(regions.hover_box.layer),
            param_display,
        );
        // Just above the menus' two shields: under the band controls, which follow them.
        let shields_end = match regions.hover_box.layer {
            crate::regions::BoxLayer::UnderBandControls => 4,
            crate::regions::BoxLayer::OverBandControls => 3,
        };
        layers.insert(shields_end, about_shield);
        layers.insert(shields_end, analyzer_shield);
        // The root keeps the modifiers the shell last reported, for widgets created while a key
        // is held (issue #38), and the pointer's zone for the idle form: both see each event
        // before any layer.
        let layers = Stack::with_children(layers)
            .width(Length::Fill)
            .height(Length::Fill);
        // Published only while the idle form can change: a band selected, nothing open over the
        // display (a menu closing takes the zone the cell holds then).
        let wake = !self.state.selection.is_empty() && !self.display_covered();
        let zone = self.zone.clone();
        let watched =
            graph::fades::watch::Watch::new(layers, regions, zone, wake, Message::PointerZone);
        crate::keys::HeldWatch::new(watched).into()
    }

    /// The failure message's layer (`bar::message`, L19b): the save field's message while it is
    /// open, else the app's (a failed load, `Save` or `Set as default`, gone at the next press or
    /// key); the shown drawers; the open preset list (its greyed rows' reasons).
    pub(crate) fn message_layer(&self) -> crate::bar::message::Layer<'_> {
        use crate::bar::message::{Layer, Named};
        use crate::hoverpanel::Which;
        let named = match &self.save_field {
            Some(open) => open.failure().map(|failure| Named {
                failure,
                goes_on_input: false,
            }),
            None => self.failure.map(|failure| Named {
                failure,
                goes_on_input: true,
            }),
        };
        let panels = self.hover.panels();
        let drawers = [Which::Analyzer, Which::Output].map(|w| panels.shown(w).is_some());
        let list = self.context.current().map(|open| (open, self.listed()));
        Layer::new(self.regions, named, drawers, list)
    }

    /// The delete confirm's layer (`bar::confirm`): the confirm asked, the shown drawers.
    pub(crate) fn confirm_layer(&self) -> crate::bar::confirm::Layer<'_> {
        use crate::hoverpanel::Which;
        let panels = self.hover.panels();
        let drawers = [Which::Analyzer, Which::Output].map(|w| panels.shown(w).is_some());
        crate::bar::confirm::Layer::new(self.regions, self.delete_confirm.as_ref(), drawers)
    }

    /// The failure message under the preset name for an act outside the save field.
    #[must_use]
    pub fn failure(&self) -> Option<crate::bar::message::Failure> {
        self.failure
    }

    /// The band controls' fade value the block is drawn at (`panel::fade::BlockFade::value`): 1
    /// while a band is shown but while a creating double-click's block arrives, a deselected
    /// block's while it holds and fades out, 0 with no block.
    #[must_use]
    pub fn panel_fade(&self) -> f32 {
        self.block_fade.value(&self.state)
    }

    /// The open shape / slope menu.
    #[must_use]
    pub fn menus(&self) -> &Menus {
        &self.menus
    }

    /// The open typed-entry field.
    #[must_use]
    pub fn entry(&self) -> Option<&entry::Open> {
        self.entry.as_ref()
    }

    /// The open field of a dynamics value well.
    #[must_use]
    pub fn dyn_entry(&self) -> Option<&entry::dynamics::Open> {
        self.dyn_entry.as_ref()
    }

    /// A dynamics value well's field (`entry::dynamics`): its commit applied first through
    /// `panel::gesture::well_typed` as [`Owner::Panel`] (one undo state, balanced host begin /
    /// end), then the field closes, stays (invalid text, selected again) or Tab opens the next.
    fn on_dyn_entry(&mut self, event: entry::dynamics::Event) {
        use entry::dynamics as d;
        let Some(open) = self.dyn_entry.as_mut() else {
            return;
        };
        let handled = match event {
            d::Event::Input(text) => return open.set_text(text),
            d::Event::Field(event) => d::handle(open, &self.state, &event),
            d::Event::Away => d::away(open, &self.state),
        };
        if let Some((well, value)) = handled.apply {
            let actions = panel::gesture::well_typed(&mut self.panel, &self.state, well, value);
            let backend = self.backend.as_ref();
            self.undo
                .apply(Owner::Panel, &actions, &mut self.state, backend);
        }
        let keep = match handled.then {
            entry::Then::Stay => true,
            entry::Then::Close => false,
            entry::Then::Tab(dir) => {
                (self.dyn_entry.as_mut()).is_some_and(|open| d::tab(open, &self.state, dir))
            }
        };
        if !keep {
            self.dyn_entry = None;
        }
    }

    /// Opens the typed-entry field `field` of `band` at `place` (the panel's knobs, the parameter
    /// box or the dot), on its opening text, selected. Nothing where
    /// `entry::open` refuses (a band not used or not shown there, a locked knob); a field
    /// already open is replaced (a press anywhere else has closed it first).
    fn open_entry(
        &mut self,
        place: entry::Place,
        band: BandId,
        field: crate::widgets::entry_logic::FieldId,
    ) {
        if let Some(open) = entry::open(&self.state, place, band, field) {
            self.entry = Some(open);
        }
    }

    /// The open field's events (`entry::handle`): text kept as typed, nothing applied; a commit
    /// applied first, one undo state with balanced host begin / end — FREQ / GAIN / Q through
    /// `panel::gesture::typed` as [`Owner::Panel`], the slope through `menus::choose` as
    /// [`Owner::OneShot`] — then the field closes, stays (invalid text, selected again) or Tab
    /// opens the next one from the band's values after the commit (`entry::tab`).
    fn on_entry(&mut self, event: entry::Event) {
        let Some(open) = self.entry.as_mut() else {
            return;
        };
        let handled = match event {
            entry::Event::Input(text) => return open.set_text(text),
            entry::Event::Field(event) => entry::handle(open, &self.state, &event),
            entry::Event::Away => entry::away(open, &self.state),
        };
        let (band, place) = (open.band(), open.place());
        let (owner, actions) = match handled.apply {
            Some(entry::Apply::Knob(knob, value)) => {
                let (window, range) = (self.window, self.state.snapshot.display_range);
                let layout =
                    graph::layout::Layout::new(window, self.regions, range, self.state.view);
                let (g, eq) = (&mut self.panel, &self.state);
                let actions = match place {
                    entry::Place::Panel => panel::gesture::typed(g, eq, &layout, knob, value),
                    // The box's band, with the selection when it is selected.
                    entry::Place::Box => {
                        let bands = entry::bands(eq, place, band);
                        panel::gesture::typed_on(g, eq, &layout, knob, value, &bands)
                    }
                };
                (Owner::Panel, actions)
            }
            Some(entry::Apply::Slope(slope)) => {
                let item = menus::Item::Slope(slope);
                (Owner::OneShot, menus::choose(&self.state, band, item))
            }
            None => (Owner::OneShot, Vec::new()),
        };
        let backend = self.backend.as_ref();
        self.undo.apply(owner, &actions, &mut self.state, backend);
        let keep = match handled.then {
            entry::Then::Stay => true,
            entry::Then::Close => false,
            entry::Then::Tab(direction) => self
                .entry
                .as_mut()
                .is_some_and(|open| entry::tab(open, &self.state, direction)),
        };
        if !keep {
            self.entry = None;
        }
    }

    /// The display-range drop-down.
    #[must_use]
    pub fn range_menu(&self) -> RangeMenu {
        self.range_menu
    }

    /// The right-click band / background menu.
    #[must_use]
    pub fn context_menu(&self) -> ContextMenu {
        self.context
    }

    /// Whether the window size list is open: what the display's dots read
    /// (`graph::Display::size_list`, every dot drawn as if not selected).
    /// The list the grip opens (`Target::WindowSize`), and the `?` menu's `Window size ▸` submenu:
    /// the layer's last `Submenu` event for this same Help opening
    /// names as its parent the row that is `Window size ▸` among the rows the layer was handed
    /// for it (`items::rows_for`, as `context::view` builds them). A closed, replaced or reopened
    /// menu has another serial (or none), so a stale event never counts; [`Regions::REFERENCE`]'s
    /// `?` has no such row.
    #[must_use]
    pub fn size_list_open(&self) -> bool {
        let Some(open) = self.context.current() else {
            return false;
        };
        match open.target {
            context::Target::WindowSize(_) => true,
            context::Target::Help(Some(lists)) => self.help_sub.is_some_and(|(serial, row)| {
                serial == open.serial
                    && menus::help::has_window_size(self.regions)
                    && context::items::rows_for(
                        &self.state,
                        open.target,
                        &[],
                        self.analyzer_style(),
                    )
                    .get(row)
                        == Some(&menus::window_size::help_row(&lists))
            }),
            _ => false,
        }
    }

    /// What the bars show of the undo history and the A/B slots.
    #[must_use]
    pub fn bar_state(&self) -> BarState {
        let undo = &self.state.undo;
        BarState {
            can_undo: undo.can_undo(),
            can_redo: undo.can_redo(),
            copy_lit: self.state.copy_lit(),
            active_slot: self.state.ab.active,
            differs_from_preset: undo.differs_from_preset(),
            help_open: self
                .context
                .current()
                .is_some_and(|o| matches!(o.target, context::Target::Help(_))),
        }
    }

    /// What the bar shows open and on: the panel open from its opening
    /// click to its closing click (`sticky`, not the fade's `shown`, one at a time) and the
    /// analyzer's freeze.
    #[must_use]
    pub fn bar_look(&self) -> crate::bar::BarLook {
        use crate::hoverpanel::Which;
        let panels = self.hover.panels();
        let mut panel = [Which::Analyzer, Which::Output].into_iter();
        crate::bar::BarLook {
            panel: panel.find(|&w| panels.sticky(w)),
            freeze: self.state.snapshot.analyzer.freeze,
            sources: crate::bar::Sources::of(&self.state.snapshot.analyzer),
            // The layers that consume a press outside them.
            covered: self.menus.open().is_some()
                || self.entry.is_some()
                || self.output_entry.is_some()
                || self.dyn_entry.is_some()
                || self.save_field.is_some()
                || self.delete_confirm.is_some(),
            // `Save as`'s field and the button's only: `Save` at rest beside Rename's (E-3).
            save_open: self
                .save_field
                .as_ref()
                .is_some_and(|f| *f.purpose() == entry::save::Purpose::SaveAs),
            presets_open: self
                .context
                .current()
                .is_some_and(|o| o.target == context::Target::Presets),
            // The grip's own list only, never the `?` path's size list (`Target::Help`), and
            // never keyed on the opener.
            grip_open: self
                .context
                .current()
                .is_some_and(|o| matches!(o.target, context::Target::WindowSize(_))),
            plate: self.readout_plate_over_grip(),
        }
    }

    /// The hover readout's plate as the display draws it (`graph::draw::readout::place` at the
    /// window and the drawn range) while it reaches the grip's rectangle, else `None`
    /// (the bars leave it out of the grip; `None` elsewhere keeps the
    /// bars' cache through every other pointer move).
    fn readout_plate_over_grip(&self) -> Option<iced::Rectangle> {
        // `Frequency readout` off: no plate, no cut in the grip.
        let on = self.state.switches.readout;
        let x = self.state.hover.and_then(|h| h.readout_x).filter(|_| on)?;
        let (window, range) = (self.window, self.state.drawn_range());
        let layout = graph::layout::Layout::new(window, self.regions, range, self.state.view);
        let (_, _, plate) = graph::draw::readout::place(&layout, x)?;
        let grip = crate::menus::window_size::grip(self.regions, window)?;
        plate.intersects(&grip).then_some(plate)
    }

    /// The window the bar is drawn in: the app's colour mode and scale.
    #[must_use]
    pub fn bar_surface(&self) -> crate::bar::Surface {
        crate::bar::Surface {
            mode: self.kept.mode(),
            scale: self.scale,
        }
    }

    /// The loaded preset's name as the bar shows it ([`preset::BUILT_IN`] while none is loaded).
    #[must_use]
    pub fn preset_label(&self) -> &str {
        &self.preset_label
    }

    /// Takes the loaded preset's name from the backend (it outlives the editor and is saved with
    /// the session) and decides whether the state is that preset's: a
    /// named preset only if it still loads and the state holds it ([`Preset::is_in`]), the
    /// built-in one if the state is the empty EQ. With no name the state the editor opened on
    /// counts as the preset's, as before presets existed (the bar draws as it did). The history
    /// position is marked accordingly ([`crate::model::UndoStack::mark_preset`]), after every
    /// press left open ends and any gesture still open is closed (a session restored while a
    /// knob is held), so the mark never lands on an open gesture's state. A held ⏻ is ended,
    /// not taken back: nothing is written, the restored values stay (its state is kept, or
    /// dropped when the restore put the values back). Every mark the history keeps is
    /// forgotten ([`crate::model::UndoStack::forget_marks`]): Undo or Redo of a load made before
    /// the restore shows its name dimmed. A new load generation ([`Self::show_preset_name`]): a
    /// save still in flight no longer names the bar or the session.
    pub(crate) fn adopt_preset(&mut self) {
        self.end_presses(false);
        self.undo.close(&mut self.state, self.backend.as_ref());
        let name = self.backend.preset_name();
        self.show_preset_name(name.as_deref());
        // The tone from the file as a save in flight leaves it (`load_named`); in the new
        // generation, so that save names nothing.
        if name
            .as_deref()
            .is_some_and(|name| self.saves.may_write(name))
        {
            self.settle_saves();
        }
        // A restore naming another preset closes Rename's field, nothing written (the host's state wins).
        if let Some(entry::save::Purpose::Rename { old }) =
            self.save_field.as_ref().map(entry::save::Open::purpose)
            && name.as_deref() != Some(old.as_str())
        {
            self.save_field = None;
        }
        let here = name.is_none_or(|name| {
            (self.stored_preset(&name)).is_ok_and(|p| p.is_in(&self.state.snapshot))
        });
        self.state.undo.mark_preset(here);
        self.state.undo.forget_marks();
    }

    /// The preset `name` from the store; without a store only the built-in one exists.
    fn stored_preset(&self, name: &str) -> Result<Preset, PresetError> {
        match &self.presets {
            Some(store) => store.load(name),
            None if name == preset::BUILT_IN => Ok(Preset::default()),
            None => Err(PresetError::NotFound),
        }
    }

    /// ‹ (`forward` false) or ›: loads the previous / next preset of the store's list relative
    /// to the loaded name, wrapping at the ends ([`Self::load_named`]). A greyed entry (a file
    /// that does not read) is skipped (P-8): stepping never lands on one; a loaded name that is
    /// now greyed steps from its place in the list. With a name no longer listed › loads the
    /// first entry and ‹ the last. The list reads every preset file, on this (the UI) thread.
    fn step_preset(&mut self, forward: bool) {
        let entries = match &self.presets {
            Some(store) => store.list().entries,
            None => Vec::new(),
        };
        let name = menus::presets::step_target(&entries, &self.preset_label, forward).to_owned();
        self.load_named(&name);
    }

    /// Loads the preset `name` from the store ([`Self::load_preset`]). A store error (the file
    /// gone or broken since the list read it) changes nothing and is written to stderr, as the
    /// crate's other diagnostics (`analyzer_view`, `graph::widget`), once: not again while the
    /// same error repeats.
    pub(crate) fn load_named(&mut self, name: &str) {
        // A load rewrites the live slot: nothing while the host is behind (`host_behind`).
        if self.host_behind() {
            return;
        }
        // A load of the preset a save still writes reads the file as that save leaves it (as
        // when saves ran on the click): the saved state, its name at the normal tone over what
        // the file holds. Only such a load, clicked during that write, waits for it.
        if self.saves.may_write(name) {
            self.settle_saves();
        }
        match self.stored_preset(name) {
            Ok(loaded) => {
                self.preset_error = None;
                self.failure = None;
                self.load_preset(name, &loaded);
            }
            Err(e) => {
                if self.preset_error.as_ref() != Some(&e) {
                    eprintln!("sauceeq: preset \"{name}\" not loaded: {e}");
                }
                self.preset_error = Some(e);
                self.failure = Some(crate::bar::message::Failure::LoadFailed);
            }
        }
    }

    /// [`Self::load_preset`] of `loaded` as `name`, a preset not read from the store: the scenes'
    /// way to show a loaded preset without files.
    pub(crate) fn load_preset_as(&mut self, name: &str, loaded: &Preset) {
        self.load_preset(name, loaded);
    }

    /// Loads `loaded` as `name`: the open menus and typed field close,
    /// every press left open ends as before a key command ([`Self::end_open_presses`]: a held 🎧
    /// ended, the display's press ended as on a leave, a held ⏻ taken back) and any gesture
    /// still open is closed — also when the preset already is the state, so the mark never lands
    /// on an open gesture's state; then, if the state (after that closing) is not the preset's,
    /// [`Preset::apply`] through [`UndoGate::change`]: one bracketed host gesture over every
    /// changed parameter and one undo state, which carries the name change
    /// ([`crate::model::UndoStack::mark_load`]: Undo brings back the name and its tone from
    /// before, Redo the loaded name); then nothing is selected or hovered, so the panel hides. A
    /// preset the state already holds changes nothing and records no state. Either way the name
    /// becomes the loaded one and the position the preset's.
    // A load writes the live slot only (the other one and the letter stay), and the name is one
    // for both slots.
    fn load_preset(&mut self, name: &str, loaded: &Preset) {
        self.close_for_command();
        let before = self.backend.preset_name();
        let mut recorded = false;
        if !loaded.is_in(&self.state.snapshot) {
            let backend = self.backend.as_ref();
            recorded = self.undo.change(&mut self.state, backend, |eq| {
                loaded.apply(&mut eq.snapshot);
            });
            self.state.clear_selection();
            self.state.hover = None;
        }
        if recorded {
            self.state.undo.mark_load(before, name);
        } else {
            self.state.undo.mark_preset(true);
        }
        self.backend.set_preset_name(Some(name));
        self.show_preset_name(Some(name));
    }

    /// `Save`: the live slot's state written over the loaded preset
    /// ([`preset::Store::save_under`]), also when its file is gone (written again under that
    /// name) and with no question. First every open gesture and press is closed
    /// ([`Self::close_for_command`]), so the state written and marked is never an open gesture's.
    /// On the write: the position is marked as the preset's with the name the store wrote under
    /// ([`UndoStack::mark_saved`]: a name equal ignoring case is the file's spelling, never the
    /// loaded string), the bar shows that name at the normal tone and the backend's (the
    /// session's) name becomes it. No undo state, no parameter change, no host call. Allowed while
    /// the host is behind ([`Self::host_behind`]): it reads the UI's snapshot and sends nothing.
    ///
    /// `Flat` loaded, or a loaded name [`preset::store::valid_name`] refuses (a hand-made file's,
    /// listed under the wider rule) → [`Saved::ToField`], nothing done (the caller opens the save
    /// field). A failed write changes nothing — mark, name and tone stay — and goes to
    /// stderr once, not again while the same error repeats ([`Saved::Failed`]).
    ///
    /// The write runs off the UI thread ([`Self::write_preset`]): this returns
    /// [`Saved::Queued`], and the mark, the name or the failure's message follow when the write
    /// returns ([`Self::poll_saves`]). The name is taken when the write starts, not at the
    /// click: behind a `Save as` still in flight, the name it wrote (as the bar would show it);
    /// never a name loaded since the click (then the name shown at the click).
    pub(crate) fn save_preset(&mut self) -> Saved {
        let label = Arc::clone(&self.preset_label);
        let Ok(name) = preset::store::valid_name(&label) else {
            return Saved::ToField;
        };
        self.write_preset(SaveName::Loaded(name.to_owned()));
        Saved::Queued
    }

    /// The one write path of `Save` and the save field: everything open closed
    /// ([`Self::close_for_command`], the save field too), then the live slot's state taken and
    /// that state's history position pinned ([`UndoStack::pin`]), and the write handed to the
    /// save worker ([`Saves`]: behind any write still in flight), so the UI thread never waits on
    /// the disk. Its result is applied when it returns ([`Self::apply_saved`]). Returns the
    /// save's id.
    fn write_preset(&mut self, name: SaveName) -> u64 {
        self.close_for_command();
        let preset = Preset::of(&self.state.snapshot);
        let pin = self.state.undo.pin();
        self.saves.push(name, preset, pin, self.presets.as_ref())
    }

    /// Applies the result of every save write that has returned, oldest first
    /// ([`Self::apply_saved`]); the frame ticks call it while a save is pending. Returns what
    /// each write did.
    pub(crate) fn poll_saves(&mut self) -> Vec<Saved> {
        self.drain_saves(false)
    }

    /// Waits for every queued save's write and applies each result in click order
    /// ([`Self::poll_saves`], waiting at most [`SAVE_WAIT`] for each): the tests and the scene
    /// steps, which have no frame ticks.
    pub(crate) fn settle_saves(&mut self) -> Vec<Saved> {
        self.drain_saves(true)
    }

    fn drain_saves(&mut self, wait: bool) -> Vec<Saved> {
        let mut done = Vec::new();
        // Each turn applies one write or ends; a write is queued only by a click.
        while let Some(returned) = self.saves.take(wait) {
            done.push(self.apply_saved(returned));
        }
        done
    }

    /// A save's write returned. Its click's load generation still current ([`Saves`]: no load,
    /// ‹ ›, name-bringing Undo / Redo or restored session since): written, the state at the
    /// click is marked as the preset's under the name the store wrote under
    /// ([`UndoStack::mark_saved_at`] on the click's pin, so a change made during the write leaves
    /// the name dimmed), the bar shows that name and the backend's (the session's) name becomes
    /// it; the bar's failure message goes. In another generation the file is written and nothing
    /// else changes (no mark, the loaded name and the session's name kept). The save field whose
    /// Enter started the write closes on a written one. Failed: nothing changes — mark, name and
    /// tone stay — the error goes to stderr once, not again while it repeats, and its message
    /// shows in the save field whose Enter started it, still open, its text wholly selected;
    /// else under the name (not beside another save field, nor after a load since the click).
    fn apply_saved(&mut self, done: SaveDone) -> Saved {
        let current = done.generation == self.saves.generation;
        let field = self.save_field_job == Some(done.id);
        if field {
            self.save_field_job = None;
        }
        let field = field && self.save_field.is_some();
        match done.written {
            Ok(written) => {
                self.save_error = None;
                if current {
                    self.state.undo.mark_saved_at(&written, done.pin);
                    self.backend.set_preset_name(Some(&written));
                    // Not `show_preset_name`: a save's own result keeps the load generation.
                    self.preset_label = Arc::from(written.as_str());
                    if !done.typed {
                        self.failure = None;
                    }
                } else {
                    self.state.undo.unpin(done.pin);
                }
                if field {
                    self.save_field = None;
                }
                Saved::Written(written)
            }
            Err(e) => {
                self.state.undo.unpin(done.pin);
                let reported = self.save_error.as_ref() != Some(&e);
                if reported {
                    eprintln!("sauceeq: preset \"{}\" not saved: {e}", done.name);
                }
                self.save_error = Some(e);
                let failed = crate::bar::message::Failure::SaveFailed;
                match self.save_field.as_mut() {
                    // The field's message (L-5 – L-7 (a)): text 10 under the field, still
                    // open, its text wholly selected.
                    Some(open) if field => {
                        open.reselect();
                        open.fail(failed);
                    }
                    // Outside the field the message is the app's (L-5 – L-7 (b)): text 10
                    // under the name — never beside a save field opened since the click. The
                    // delete confirm, which shares its place, closes as by `Cancel` (nothing
                    // deleted): the failure is read, the question goes.
                    None if current => {
                        self.failure = Some(failed);
                        self.delete_confirm = None;
                    }
                    _ => {}
                }
                Saved::Failed { reported }
            }
        }
    }

    /// Puts `writer` in place of [`preset::Store::save_under`] as the save worker's write.
    #[cfg(test)]
    pub(crate) fn set_preset_writer(&mut self, writer: PresetWriter) {
        self.saves.writer = writer;
    }

    /// Puts `wait` in place of [`SAVE_WAIT`] as the longest [`Self::settle_saves`] waits for one
    /// write (a test whose write is held past it).
    #[cfg(test)]
    pub(crate) fn set_save_wait(&mut self, wait: std::time::Duration) {
        self.saves.wait = wait;
    }

    /// Puts `port` in place of the backend's [`ParamBackend::preset_name_port`] as the save
    /// worker's name handle (before a save is queued).
    #[cfg(test)]
    pub(crate) fn set_preset_name_port(&mut self, port: Arc<dyn PresetNamePort>) {
        self.saves.port = port;
    }

    /// Opens the save field (P-22, P-23): first everything open closes and every press or
    /// gesture left open ends ([`Self::close_for_command`], as `Save` does before it writes);
    /// then the field opens in the preset name's rectangle on the loaded preset's name, wholly
    /// selected, or empty with the caret at the start while `Flat` is loaded. A field already
    /// open opens again from the start.
    fn open_save_field(&mut self) {
        self.close_for_command();
        // A message outside the field never shows beside it (its press or key removed it already).
        self.failure = None;
        let flat = *self.preset_label == *preset::BUILT_IN;
        let loaded = (!flat).then_some(&*self.preset_label);
        self.save_field = Some(entry::save::Open::new(loaded));
        self.save_field_job = None;
    }

    /// The save field's events (`entry::save::handle`): typing kept, Escape and a click-away
    /// close it with nothing written; Enter on a name the save takes writes through
    /// [`Self::write_preset`] (the one path `Save` uses: no undo state, no host call, allowed
    /// while the host is behind) and keeps the field open, its text wholly selected, taking no
    /// event until the write returns ([`Self::apply_saved`]: closed on a written one, its
    /// message shown on a failed one); a refused name keeps it open with the typed text wholly
    /// selected, nothing written or marked (P-25, P-30).
    fn on_save_field(&mut self, event: &entry::save::Event) {
        if self.save_field_job.is_some() {
            return;
        }
        let Some(open) = self.save_field.as_mut() else {
            return;
        };
        match entry::save::handle(open, event) {
            entry::save::Then::Stay => {}
            entry::save::Then::Close => self.save_field = None,
            entry::save::Then::Rename(name) => self.rename_preset(&name),
            entry::save::Then::Save(name) => {
                // `write_preset` closes everything open, this field too: it stays open (the
                // same field, its text selected again) while its write runs.
                let field = self.save_field.take().map(|mut field| {
                    field.reselect();
                    field
                });
                let id = self.write_preset(SaveName::Typed(name));
                self.save_field = field;
                self.save_field_job = Some(id);
            }
        }
    }

    /// The list's `Rename` (slice E-3, approach §2.4): as [`Self::open_save_field`] — everything
    /// open closed, the message outside the field gone, a pending field write forgotten (review
    /// N5) — then the field opens on the loaded preset's name wholly selected, to rename it
    /// ([`entry::save::Open::rename`]). Only with a saved preset loaded (the row is greyed
    /// otherwise, E-2); with `Flat` loaded nothing opens.
    fn open_rename_field(&mut self) {
        if *self.preset_label == *preset::BUILT_IN {
            return;
        }
        self.close_for_command();
        self.failure = None;
        self.save_field = Some(entry::save::Open::rename(&self.preset_label));
        self.save_field_job = None;
    }

    /// The list's `Delete` (slice E-8, E-9, approach §2.5 "State"): with a saved preset loaded
    /// (the row is greyed otherwise, E-2; with `Flat` loaded nothing opens), everything open
    /// closes ([`Self::close_for_command`]: the list, the save and value fields), the message
    /// goes, and no hover stays beneath (the display's hover, the parameter box at once, R-1);
    /// then the confirm opens on the loaded name.
    fn open_delete_confirm(&mut self) {
        let no_name = entry::save::rect(self.regions, self.window).is_none();
        if *self.preset_label == *preset::BUILT_IN || no_name {
            return;
        }
        self.close_for_command();
        self.failure = None;
        self.state.hover = None;
        self.param_display = param_display::Visibility::default();
        self.confirm_serial += 1;
        self.delete_confirm = Some(crate::bar::confirm::Asked {
            serial: self.confirm_serial,
            name: Arc::clone(&self.preset_label),
        });
    }

    /// The confirm's choice `chosen` (E-9): the confirm closes either way; on `Delete` the act
    /// on the asked name ([`Self::delete_preset`]). What shows after (decided with the task):
    /// done → no message (E-12, F-4); failed → the act's delete-failed message; a save still
    /// writing → the delete-failed message (review B3, as Rename shows its own); the name no
    /// longer loaded → nothing. A choice of another opening, or after a close, does nothing.
    fn take_confirm_choice(&mut self, chosen: crate::bar::confirm::Chosen) {
        let Some(asked) = self.delete_confirm.take_if(|a| a.serial == chosen.serial) else {
            return;
        };
        if chosen.choice != crate::bar::confirm::Button::Delete {
            return;
        }
        match self.delete_preset(&asked.name) {
            Deleted::Busy => self.failure = Some(crate::bar::message::Failure::DeleteFailed),
            Deleted::Done { gone_before: _ } | Deleted::Failed | Deleted::NotLoaded => {}
        }
    }

    /// The delete confirm while it shows.
    #[must_use]
    pub fn delete_confirm(&self) -> Option<&crate::bar::confirm::Asked> {
        self.delete_confirm.as_ref()
    }

    /// Rename's Enter on the accepted name `new` (approach §2.2, slice E-3 – E-5), on the UI
    /// thread as [`Self::set_default_preset`]; allowed while the host is behind (no host call):
    /// 1. Every save clicked earlier lands first ([`Self::settle_saves`]); one still writing
    ///    after the wait touches nothing: the field stays open with the rename-failed message (review B3).
    /// 2. Then, as a settled save can change the loaded name: the field's name no longer the
    ///    loaded one → the field closes, nothing done.
    /// 3. `new` equal to it letter for letter (after the trim) → the field closes, nothing
    ///    written, no message (E-3; a case-only change is a rename).
    /// 4. [`preset::Store::rename`]: done → the field closes, the bar and the session name the
    ///    new name, a new load generation (so a later `Save` never writes the old name through
    ///    the saves' chain), every name the history keeps follows
    ///    ([`crate::model::UndoStack::renamed`]: no undo state, no parameter, A / B untouched),
    ///    the bar's message goes — or shows the marker-not-moved message where the default marker did not follow
    ///    (stderr once). Refused or failed → the field stays open, its text wholly
    ///    selected, with the case's text (E-4, stderr once for a gone file or a failure).
    ///
    /// Not covered (review §A row 14): a save worker of an editor closed and reopened still
    /// writes under the old name, as this window's queue does not hold it: it re-creates the old
    /// name with that save's state (no loss).
    fn rename_preset(&mut self, new: &str) {
        use crate::bar::message::Failure;
        let Some(entry::save::Purpose::Rename { old }) =
            self.save_field.as_ref().map(|f| f.purpose().clone())
        else {
            return;
        };
        self.settle_saves();
        if self.saves.busy() {
            self.refuse_rename(Failure::RenameFailed);
            return;
        }
        if *self.preset_label != *old || new == old {
            self.save_field = None;
            return;
        }
        let renamed = match &self.presets {
            Some(store) => store.rename(&old, new),
            None => Err(preset::store::RenameError::Failed(PresetError::Io(
                std::io::ErrorKind::NotFound,
                "no preset folder".to_owned(),
            ))),
        };
        match renamed {
            Ok(renamed) => {
                self.save_field = None;
                self.saves.generation += 1;
                self.preset_label = Arc::from(renamed.name.as_str());
                self.backend.set_preset_name(Some(&renamed.name));
                self.state.undo.renamed(&old, &renamed.name);
                self.failure = None;
                self.rename_error = None;
                let line = format!("sauceeq: preset \"{}\" not set as default", renamed.name);
                if self.marker_followed(renamed.default, line) {
                    self.failure = Some(Failure::DefaultFailed);
                }
            }
            Err(e) => {
                use preset::store::RenameError;
                let why = match &e {
                    RenameError::Gone => Some("its file is gone".to_owned()),
                    RenameError::Failed(e) => Some(e.to_string()),
                    RenameError::Refused(_) | RenameError::Clash => None,
                };
                let failure = Failure::rename_error(&e);
                if let Some(why) = why {
                    let line = format!("sauceeq: preset \"{old}\" not renamed to \"{new}\": {why}");
                    self.report_once(|app| &mut app.rename_error, e, line);
                }
                self.refuse_rename(failure);
            }
        }
    }

    /// What became of the default marker after a done rename or delete (`follow`): where it
    /// could not be rewritten or removed (`NotMoved`), `line` and the error go to stderr once
    /// (sharing `Set as default`'s last error) and `true` is returned; a marker that moved
    /// clears that error (it wrote).
    fn marker_followed(&mut self, follow: preset::store::Follow, line: String) -> bool {
        match follow {
            preset::store::Follow::NotMoved(e) => {
                let line = format!("{line}: {e}");
                self.report_once(|app| &mut app.default_error, e, line);
                true
            }
            preset::store::Follow::Moved => {
                self.default_error = None;
                false
            }
            preset::store::Follow::NotDefault => false,
        }
    }

    /// Stderr once: `line` is written unless the error slot `last` picks already holds `error`
    /// (the same failure repeating); `error` is kept there either way. Whether it was written.
    fn report_once<E: PartialEq>(
        &mut self,
        last: impl Fn(&mut Self) -> &mut Option<E>,
        error: E,
        line: String,
    ) -> bool {
        let slot = last(self);
        let fresh = slot.as_ref() != Some(&error);
        *slot = Some(error);
        if fresh {
            eprintln!("{line}");
            #[cfg(test)]
            self.reported.push(line);
        }
        fresh
    }

    /// Delete's act on the preset `name` (approach §2.2 "Delete", slice E-12; the confirm that
    /// calls it is PE-5b's), on the UI thread as [`Self::set_default_preset`]; allowed while the
    /// host is behind (no host call):
    /// 1. Every save clicked earlier lands first ([`Self::settle_saves`]); one still writing
    ///    after the wait touches nothing ([`Deleted::Busy`], review B3; what is shown is the
    ///    confirm's wiring's).
    /// 2. Then, as a settled save can change the loaded name: `name` not the loaded one letter
    ///    for letter (or `Flat`) → nothing ([`Deleted::NotLoaded`]).
    /// 3. [`preset::Store::remove`] of that one file: done, or the file already gone →
    ///    [`Self::preset_deleted`]. Failed → the delete-failed message under the name, stderr once, nothing else
    ///    changes.
    pub(crate) fn delete_preset(&mut self, name: &str) -> Deleted {
        self.settle_saves();
        if self.saves.busy() {
            return Deleted::Busy;
        }
        if *self.preset_label != *name || name == preset::BUILT_IN {
            return Deleted::NotLoaded;
        }
        let removed = match &self.presets {
            Some(store) => store.remove(name),
            None => Err(PresetError::Io(
                std::io::ErrorKind::NotFound,
                "no preset folder".to_owned(),
            )),
        };
        match removed {
            Ok(removed) => {
                self.preset_deleted(name, removed.default);
                Deleted::Done {
                    gone_before: removed.gone_before,
                }
            }
            Err(e) => {
                let line = format!("sauceeq: preset \"{name}\" not deleted: {e}");
                self.report_once(|app| &mut app.delete_error, e, line);
                self.failure = Some(crate::bar::message::Failure::DeleteFailed);
                Deleted::Failed
            }
        }
    }

    /// A done delete of the loaded preset `name` (its file removed or already gone), the marker
    /// as `default` left it: no state the history holds is the file any more
    /// ([`crate::model::UndoStack::deleted`]: the name dims, no undo state), the bar's message
    /// goes; the label and the session name keep their text (a `Save` writes the file back,
    /// P-21). A marker not removed goes to stderr once, no message (answers 4). Also the scenes'
    /// way to show a done delete without a store.
    pub(crate) fn preset_deleted(&mut self, name: &str, default: preset::store::Follow) {
        self.state.undo.deleted(name);
        self.failure = None;
        self.delete_error = None;
        let line = format!("sauceeq: preset \"{name}\" deleted; the default marker not removed");
        self.marker_followed(default, line);
    }

    /// Rename's field refuses its Enter with `failure` (E-4): it stays open, its text wholly
    /// selected again, the message under it until the text changes or it closes. Also the
    /// scenes' way to show a refusal the store would give (a clash) without a store.
    pub(crate) fn refuse_rename(&mut self, failure: crate::bar::message::Failure) {
        if let Some(open) = self.save_field.as_mut() {
            open.reselect();
            open.fail(failure);
        }
    }

    /// The open save field.
    #[must_use]
    pub fn save_field(&self) -> Option<&entry::save::Open> {
        self.save_field.as_ref()
    }

    /// Shows `name` on the bar ([`preset::BUILT_IN`] for none) as a change of the loaded preset
    /// (a load, an Undo / Redo bringing a name back): a new load generation ([`Saves`]), so a
    /// save still in flight no longer names the bar or the session. Setting the backend's name
    /// is the caller's.
    fn show_preset_name(&mut self, name: Option<&str>) {
        self.saves.generation += 1;
        self.preset_label = Arc::from(name.unwrap_or(preset::BUILT_IN));
    }

    /// What the bars show of the output section: the snapshot's, so a host
    /// change shows at the next snapshot.
    #[must_use]
    pub fn bar_output(&self) -> crate::bar::Output {
        crate::bar::Output::of(&self.state.snapshot.output)
    }

    /// The bottom strip's output controls. Bypass toggles as one host gesture
    /// outside the undo gate, so no undo state; a drag of the output gain or of Depth ("100%",
    /// the same [`crate::bar::output::GainDrag`], review C22) is one gesture through the gate
    /// ([`Owner::Bar`]) on the parameter it names: begun at the threshold, a value per move, one
    /// undo state, ended on the release. A value after another source closed the gesture (Undo,
    /// a display gesture), or of a parameter the open bar gesture does not hold, is dropped, as
    /// is the drag's later end.
    fn on_bar_output(&mut self, event: crate::bar::OutputEvent) {
        use crate::backend::OutputParam;
        use crate::bar::output::Step;
        if let crate::bar::OutputEvent::Field(dragged) = event {
            let field = match dragged {
                crate::bar::output::Dragged::Gain => entry::output::OutputField::Gain,
                crate::bar::output::Dragged::Depth => entry::output::OutputField::Depth,
            };
            return self.open_output_entry_from_bar(field, std::time::Instant::now());
        }
        let backend = self.backend.as_ref();
        let Some((dragged, step)) = event.drag() else {
            // `OutputEvent::ToggleBypass`, the one event that is no drag.
            let id = ParamId::Output(OutputParam::Bypass);
            let on = ParamValue::Bool(!self.state.snapshot.output.bypass);
            backend.begin_edit(id);
            self.state.snapshot.set(id, on);
            backend.set(id, on);
            return backend.end_edit(id);
        };
        let id = ParamId::Output(dragged.param());
        let value = match step {
            Step::Start(value) => {
                let begin = [Action::BeginGesture(vec![id])];
                self.undo
                    .apply(Owner::Bar, &begin, &mut self.state, backend);
                value
            }
            Step::To(value) => value,
            Step::End => {
                let end = [Action::EndGesture(vec![id])];
                return self.undo.apply(Owner::Bar, &end, &mut self.state, backend);
            }
            // Ctrl+press → its reset value (0 dB, 100 %): a whole drag in one event through the
            // same gate (begin, the value, end: one undo state), after the end of a bar drag of
            // either parameter whose release was lost (dropped when none is open); nothing at
            // all when already there.
            Step::Reset => {
                let held = [OutputParam::Gain, OutputParam::GainScale].map(ParamId::Output);
                let end = [Action::EndGesture(held.to_vec())];
                self.undo.apply(Owner::Bar, &end, &mut self.state, backend);
                let to = dragged.reset();
                let there = self.state.snapshot.get(id).same_as(ParamValue::Float(to));
                if !there {
                    self.on_bar_output(dragged.event(Step::Start(to)));
                    self.on_bar_output(dragged.event(Step::End));
                }
                return;
            }
        };
        let v = ParamValue::Float(value);
        let open = self.undo.owner == Some(Owner::Bar) && self.undo.open.contains(&id);
        if !open || self.state.snapshot.get(id).same_as(v) {
            return;
        }
        let before = self.state.snapshot.clone();
        if self.state.snapshot.set(id, v) {
            backend.set(id, v);
            self.undo.record(&mut self.state, &before);
        }
    }

    /// Frame ticks while animating (none otherwise: an idle window does not
    /// redraw), plus window resizes.
    pub fn subscription(&self) -> Subscription<Message> {
        let resized = window::resize_events().map(|(_, size)| Message::Resized(size));
        let mut all = vec![resized];
        if self.animating() {
            all.push(window::frames().map(Message::Tick));
        }
        // While an arrow is held, every event, captured ones too: a mouse press anywhere or the
        // focus loss ends the hold (`keys::ends_hold`).
        if self.arrows.active() {
            all.push(iced::event::listen_with(arrow_hold_end));
        }
        Subscription::batch(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{BandParam, MockBackend, ParamId};
    use sauceeq_dsp::band::BandId;

    /// The kept expanded range's mechanism on the gate: [`UndoGate::change_within`] joins
    /// its owner's open gesture. The range is sent at once, bracketed, while the gesture stays
    /// open, and recorded in the gesture's own state: one Undo takes back the gain and the range.
    /// A gesture that has pushed no state yet gets one from the range, kept at its end (not
    /// dropped as unchanged). With another owner's gesture open it is a one-shot of its own,
    /// closing that gesture first.
    #[test]
    fn change_within_records_in_the_owners_open_gesture() {
        use crate::backend::{Call, DisplayRange, EqSnapshot};
        let b = BandId::new(0).expect("id");
        let (gain, range) = (ParamId::Band(b, BandParam::Gain), ParamId::DisplayRange);
        let mut snapshot = EqSnapshot {
            display_range: DisplayRange::Db12,
            ..EqSnapshot::default()
        };
        snapshot.bands[0].used = true;
        let to_30 = |eq: &mut EqState| eq.snapshot.display_range = DisplayRange::Db30;
        let set_gain = |eq: &EqState, db: f64| {
            let mut p = eq.snapshot.band(b).params;
            p.gain_db = db;
            Action::SetBand(b, p)
        };
        let on_range = |mock: &MockBackend| -> Vec<Call> {
            let calls = mock.calls().into_iter();
            calls
                .filter(
                    |c| matches!(c, Call::Begin(p) | Call::Set(p, _) | Call::End(p) if *p == range),
                )
                .collect()
        };
        let end = [Action::EndGesture(vec![gain])];

        // A gesture that has changed the gain.
        let mock = MockBackend::new(snapshot.clone());
        let (mut eq, mut gate) = (EqState::new(mock.read_all()), UndoGate::default());
        let begin = [Action::BeginGesture(vec![gain]), set_gain(&eq, 5.0)];
        gate.apply(Owner::Display, &begin, &mut eq, &mock);
        gate.change_within(Owner::Display, &mut eq, &mock, to_30);
        assert_eq!(
            on_range(&mock).len(),
            3,
            "Begin / Set / End: {:?}",
            mock.calls()
        );
        assert!(
            !mock.calls().contains(&Call::End(gain)),
            "the gesture is open"
        );
        assert_eq!(mock.snapshot().display_range, DisplayRange::Db30);
        gate.apply(Owner::Display, &end, &mut eq, &mock);
        assert_eq!(eq.undo.past.len(), 1, "one state");
        eq.step_back().expect("a state");
        let p = &eq.snapshot;
        assert_eq!(
            (p.band(b).params.gain_db, p.display_range),
            (0.0, DisplayRange::Db12)
        );
        mock.assert_bracketed();

        // A gesture that has changed nothing yet.
        let mock = MockBackend::new(snapshot.clone());
        let (mut eq, mut gate) = (EqState::new(mock.read_all()), UndoGate::default());
        let begin = [Action::BeginGesture(vec![gain])];
        gate.apply(Owner::Display, &begin, &mut eq, &mock);
        gate.change_within(Owner::Display, &mut eq, &mock, to_30);
        gate.apply(Owner::Display, &end, &mut eq, &mock);
        assert_eq!(eq.undo.past.len(), 1, "the range's state, kept");
        mock.assert_bracketed();

        // Another owner's gesture open: closed first, then a one-shot state.
        let mock = MockBackend::new(snapshot);
        let (mut eq, mut gate) = (EqState::new(mock.read_all()), UndoGate::default());
        let begin = [Action::BeginGesture(vec![gain]), set_gain(&eq, 5.0)];
        gate.apply(Owner::Panel, &begin, &mut eq, &mock);
        gate.change_within(Owner::Display, &mut eq, &mock, to_30);
        assert!(mock.calls().contains(&Call::End(gain)), "the knob's closed");
        assert_eq!(
            (eq.undo.past.len(), gate.owner),
            (2, None),
            "a state of its own"
        );
        mock.assert_bracketed();
    }

    /// The guard on [`Action::ContinueGesture`]: a later batch may name only parameters its
    /// owner's open gesture holds. One naming a slope the gesture never began (it holds the
    /// frequency) writes no slope — its `SetBand` falls back to the continuing fields — and one
    /// from another owner writes nothing of the menu drag's held slope.
    #[test]
    fn continue_gesture_names_only_what_the_open_gesture_holds() {
        use crate::backend::{Call, EqSnapshot};
        use sauceeq_dsp::band::Slope;
        let b = BandId::new(0).expect("id");
        let (freq, slope) = (
            ParamId::Band(b, BandParam::Freq),
            ParamId::Band(b, BandParam::Slope),
        );
        let mut snapshot = EqSnapshot::default();
        snapshot.bands[0].used = true;
        let steeper = |eq: &EqState| {
            let mut p = eq.snapshot.band(b).params;
            p.slope = Slope::DbPerOct(24.0);
            Action::SetBand(b, p)
        };
        let slope_sets = |mock: &MockBackend| {
            (mock.calls().into_iter())
                .filter(|c| matches!(c, Call::Set(p, _) if *p == slope))
                .count()
        };
        // The open gesture holds the frequency only.
        let mock = MockBackend::new(snapshot.clone());
        let (mut eq, mut gate) = (EqState::new(mock.read_all()), UndoGate::default());
        let before = eq.snapshot.band(b).params.slope;
        gate.apply(
            Owner::Menu,
            &[Action::BeginGesture(vec![freq])],
            &mut eq,
            &mock,
        );
        let batch = [Action::ContinueGesture(vec![slope]), steeper(&eq)];
        gate.apply(Owner::Menu, &batch, &mut eq, &mock);
        assert_eq!(slope_sets(&mock), 0, "no slope set: {:?}", mock.calls());
        assert_eq!(
            eq.snapshot.band(b).params.slope,
            before,
            "the slope unchanged"
        );
        // The menu's drag holds the slope; the display's batch naming it writes nothing.
        let mock = MockBackend::new(snapshot);
        let (mut eq, mut gate) = (EqState::new(mock.read_all()), UndoGate::default());
        gate.apply(
            Owner::Menu,
            &[Action::BeginGesture(vec![slope])],
            &mut eq,
            &mock,
        );
        let batch = [Action::ContinueGesture(vec![slope]), steeper(&eq)];
        gate.apply(Owner::Display, &batch, &mut eq, &mock);
        assert_eq!(slope_sets(&mock), 0, "another owner: {:?}", mock.calls());
        assert_eq!(eq.snapshot.band(b).params.slope, before);
        // The owner's own batch writes it.
        gate.apply(Owner::Menu, &batch, &mut eq, &mock);
        assert_eq!(slope_sets(&mock), 1, "the drag's own batch");
    }

    /// #40: a gesture the box's value drag or the slope menu's current-row drag begins on a
    /// Slope tells the backend a slope drag began, once, for that band; one from any other source
    /// (a wheel notch, a pick, typed entry, the display, a knob) or on another field does not.
    #[test]
    fn only_a_drag_on_a_slope_reports_a_slope_drag() {
        use crate::backend::EqSnapshot;
        let (b0, b1) = (BandId::new(0).expect("id"), BandId::new(1).expect("id"));
        let id = |b, p| ParamId::Band(b, p);
        let mut snapshot = EqSnapshot::default();
        snapshot.bands[0].used = true;
        snapshot.bands[1].used = true;
        for owner in [Owner::OneShot, Owner::Display, Owner::Panel, Owner::Bar] {
            let mock = MockBackend::new(snapshot.clone());
            let (mut eq, mut gate) = (EqState::new(mock.read_all()), UndoGate::default());
            let begin = [Action::BeginGesture(vec![id(b0, BandParam::Slope)])];
            gate.apply(owner, &begin, &mut eq, &mock);
            assert_eq!(mock.slope_drags(), [], "{owner:?}");
        }
        let mock = MockBackend::new(snapshot);
        let (mut eq, mut gate) = (EqState::new(mock.read_all()), UndoGate::default());
        let freq = [Action::BeginGesture(vec![id(b0, BandParam::Freq)])];
        gate.apply(Owner::ParamDisplay, &freq, &mut eq, &mock);
        let end = [Action::EndGesture(vec![id(b0, BandParam::Freq)])];
        gate.apply(Owner::ParamDisplay, &end, &mut eq, &mock);
        assert_eq!(mock.slope_drags(), [], "a frequency drag");
        let slopes = vec![id(b0, BandParam::Slope), id(b1, BandParam::Slope)];
        gate.apply(
            Owner::ParamDisplay,
            &[Action::BeginGesture(slopes.clone())],
            &mut eq,
            &mock,
        );
        assert_eq!(mock.slope_drags(), [b0, b1], "the box's drag");
        gate.apply(
            Owner::ParamDisplay,
            &[Action::EndGesture(slopes)],
            &mut eq,
            &mock,
        );
        let row = [Action::BeginGesture(vec![id(b1, BandParam::Slope)])];
        gate.apply(Owner::Menu, &row, &mut eq, &mock);
        assert_eq!(mock.slope_drags(), [b0, b1, b1], "the menu's row drag");
    }
}

mod analyzer_panel;
mod hints;
mod output_panel;
mod value_tip;

#[cfg(test)]
mod hint_tests;
#[cfg(test)]
mod value_tip_tests;

#[cfg(test)]
mod analyzer_colours_tests;
#[cfg(test)]
pub(crate) mod mode_tests;

#[cfg(test)]
mod meter_tests;

#[cfg(test)]
pub(crate) mod ab_confirm_tests;

#[cfg(test)]
mod preset_tests;

#[cfg(test)]
mod close_tests;

#[cfg(test)]
mod arrow_tests;

/// The arrow hold's subscription ([`SauceApp::subscription`]): an event that ends the hold at
/// once ([`crate::keys::ends_hold`]), whatever its status, as [`Message::Arrow`]'s `End`.
fn arrow_hold_end(
    event: iced::Event,
    _status: iced::event::Status,
    _window: window::Id,
) -> Option<Message> {
    crate::keys::ends_hold(&event).then_some(Message::Arrow(crate::keys::ArrowEvent::End))
}

/// Headless render of the spike scene through the harness primitives (feature
/// `render`): proves the layered program draws under tiny-skia exactly as the
/// `default-empty` scene does. Writes the PNG to `$SAUCEEQ_SPIKE_OUT` when set.
#[cfg(all(test, feature = "render"))]
mod render_tests {
    use std::sync::Arc;
    use std::time::Instant;

    use iced::advanced::clipboard;
    use iced::advanced::renderer::{Headless, Style};
    use iced::theme::Base;
    use iced::{Event, Font, Pixels, Renderer, Size, Theme, mouse, window};
    use iced_test::runtime::UserInterface;
    use iced_test::runtime::user_interface::Cache;

    use super::SauceApp;
    use crate::backend::MockBackend;

    #[test]
    fn spike_scene_renders_headless_with_tiny_skia() {
        let mut app = SauceApp::new(Arc::new(MockBackend::default())).with_spike_scene();
        let size = Size::new(1200.0, 720.0);
        app.update(super::Message::Resized(size));
        let mut renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
            Font::with_name("Fira Sans"),
            Pixels(16.0),
            Some("tiny-skia"),
        ))
        .expect("headless tiny-skia renderer");
        let theme = Theme::Dark;
        let base = theme.base();
        let cursor = mouse::Cursor::Unavailable;

        let mut ui = UserInterface::build(app.view(), size, Cache::default(), &mut renderer);
        let mut messages = Vec::new();
        let _ = ui.update(
            &[Event::Window(
                window::Event::RedrawRequested(Instant::now()),
            )],
            cursor,
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        ui.draw(
            &mut renderer,
            &theme,
            &Style {
                text_color: base.text_color,
            },
            cursor,
        );
        let rgba = renderer.screenshot(Size::new(1200, 720), 1.0, base.background_color);
        assert_eq!(rgba.len(), 1200 * 720 * 4);

        let distinct: std::collections::HashSet<&[u8; 4]> =
            rgba.as_chunks::<4>().0.iter().collect();
        assert!(
            distinct.len() > 256,
            "only {} distinct colours",
            distinct.len()
        );

        if let Ok(path) = std::env::var("SAUCEEQ_SPIKE_OUT") {
            let image = crate::scenes::render::Rendered {
                width: 1200,
                height: 720,
                rgba,
            };
            let png = crate::scenes::render::encode_png(&image).expect("png");
            crate::scenes::render::write_png(std::path::Path::new(&path), &png).expect("write");
        }
    }
}
