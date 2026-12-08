//! nice-plug `Editor` that embeds the iced UI through `nice-plug-iced` over
//! `iced_baseview`.
//!
//! Opens [`SauceApp`] over the plugin's [`PluginBackend`]. With `SAUCEEQ_SPIKE=1` the spike scene (24
//! synthetic bands + analyzer placeholder, 1 Hz metrics) is shown instead of
//! the normal app. The redraw policy the spike established applies to both:
//!
//! - **Frames.** iced_baseview 0.6.0 (vendored and patched in
//!   `vendor/iced_baseview`) has no vsync-driven frame
//!   callback of its own: it never calls `baseview::WindowContext::request_redraw`,
//!   so with X Present baseview calls `draw()` only after platform damage
//!   (first map, show, resize, expose); without Present its fallback frame timer
//!   calls `draw()` every 15 ms. The other `RuntimeEvent::Draw` source is the
//!   **poll timer** (`IcedNiceSettings::poll_interval`, `shell/window.rs:
//!   on_timer → update_runtime(true)`). A `Draw` renders only when a redraw is
//!   pending: iced requested one (`RedrawRequest::NextFrame`, an event, or a
//!   message) or baseview reported damage. The damage case is the vendored patch
//!   (`vendor/iced_baseview/PATCHES.md` #1, `WindowHandler::damage` →
//!   `RuntimeEvent::Damage` → `redraw_requested`): upstream 0.6.0 ignored damage,
//!   so its single initial frame could be presented before the window was mapped
//!   and the window stayed black until the first click. `draw()` alone never
//!   forces a frame, so the 15 ms fallback timer does not repaint an idle
//!   window. The app therefore subscribes to `iced::window::frames()`
//!   (one `RedrawRequested` broadcast per frame actually drawn) while it animates:
//!   draw → `Tick` → `update` invalidates the analyzer layer → next draw. The loop
//!   stops by itself when the subscription is dropped; `always_redraw` stays
//!   `false` so an idle window costs nothing. The poll interval bounds the frame
//!   rate: `POLL_HZ` below (64 Hz by default, overridable for the spike
//!   measurements with `SAUCEEQ_SPIKE_POLL_HZ`).
//! - **Antialiasing.** `.antialiasing(true)` turns on wgpu MSAA ×4 for canvas
//!   geometry; tiny-skia always antialiases.
//! - **Resize**. The window is resizable by the host on
//!   both axes; the size, the minimum and the ceiling are the
//!   [`crate::window_editor`] wrapper's, over the instance's [`WindowModel`].
//!   Each open builds a fresh nice-plug-iced editor ([`IcedOpener`]) at the
//!   model's size and zoom. The window reports its system scale when it opens
//!   and on every `Message::Resized`; the app is handed the size the model
//!   clamped (at least the minimum), also once at open, and lays out at least
//!   that large ([`AtLeast`]). `SAUCEEQ_SPIKE_WINDOW=WxH` (spike only) picks
//!   the model's first size for the 1920×1080 measurement.
//!
//! Ownership: each open builds an [`IcedEditor`] and spawns it; the wrapper
//! keeps the resulting `SpawnedEditor { handle, window }`
//! until the host destroys the GUI, at which point it drops both. The
//! `window` is a `baseview::Window`; on X11 its `WindowThreadHandle::drop`
//! (`baseview-0.4.2/src/platform/x11/window_thread.rs`) stops the event loop
//! and joins the window thread, so the window closes on drop without any
//! `Send` wrapper or explicit `close_window()` on our side.
//! `IcedEditorHandle::drop` (`nice-plug-iced-0.5.0/src/editor.rs`) only
//! clears the `IcedEditorState::open` flag.
//!
//! **Analyzer wake path**. The audio thread never talks to
//! the window directly: `audio::AnalyzerTaps::push_pre` fills the rings and
//! calls `notifier.notify()` every `NOTIFY_EVERY_SAMPLES` pushed samples (and
//! once when the global bypass turns on). That flag is the same one the host
//! parameter path sets, so it surfaces as the poll event below and becomes
//! `Message::HostChanged`. On every such message [`PluginApp::update`] first
//! asks its [`AnalyzerHandover`] for fresh consumers: `Some` means the plugin
//! (re)activated and created fresh rings, which replace the app's sources
//! (`SauceApp::set_analyzer_sources`); then `SauceApp` drains the sources once
//! and, if a sample at or above the range floor arrived or a bin is still
//! above it, subscribes to `window::frames()` and ticks the spectra each frame
//! (`iced_baseview` draws on the poll timer, so the frame rate is `POLL_HZ`).
//! When no such sample arrived for `IDLE_TIMEOUT_S` and both spectra have
//! released below the range floor the subscription is dropped and the window
//! is idle again; zeros (a stopped transport) keep notifying but wake nothing.
//! A ring that filled while no window was open still wakes the first poll of a
//! new window because the flag is sticky (`audio` module docs).
//!
//! The consumers are only **lent** to a window: the app drains them through
//! [`LeasedSource`]s, and when the window closes (its `PluginApp` drops) the
//! [`AnalyzerLease`] puts them back into the plugin's slot unless a newer
//! `activate` already filled it, so a reopened editor takes them again.
//!
//! Host→UI: the wrapper calls `EditorHandle::param_value_changed` /
//! `state_changed` / `param_modulation_changed` on the GUI thread, and
//! nice-plug-iced's `IcedEditorHandle` answers each with
//! `PollSubNotifier::notify()`. iced_baseview polls that flag on its poll
//! timer and, when set, broadcasts the event behind `iced::poll_events()`
//! (the sentinel is `Window::Moved(Point::ORIGIN)`; `window::frames()` does
//! not see it); the app's subscription turns it into a message and re-reads the
//! parameters. The audio thread can call `notify()` too (meters, analyzer
//! frames). Each poll event becomes `Message::HostChanged`; `PluginApp::update`
//! first lets [`PluginBackend::poll_host`] bump the generation if a host value
//! really changed, then `SauceApp` re-reads when the generation moved.
//!
//! **Kept settings**. One [`KeptHolder`] per host process
//! ([`KeptHolder::process`], beside [`BandClipboard::process`]; the light / dark mode its first
//! field) is handed to every app; each window applies its mode in its own `view`. The open reads
//! the kept values from the user's settings file on the window's (the editor's UI) thread, never
//! the audio thread. Each window registers its [`PollSubNotifier`] on the holder
//! ([`KeptHolder::on_change`]); a flip in any
//! window sets every registered flag, so an idle window's next poll tick becomes
//! `Message::HostChanged`, an update, a rebuilt view in the new mode and a draw — the same path a
//! host parameter change takes. Windows of other processes follow at their next open.
//!
//! UI→host: [`PluginBackend`] holds `IcedNiceContext::nice_context` and wraps
//! every gesture in `begin_set_parameter` / `set_parameter` /
//! `end_set_parameter`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use nice_plug::editor::dpi::LogicalSize;
use nice_plug_iced::iced::{
    Element, PollSubNotifier, Size, Subscription, Task, Theme, poll_events, window,
};
use nice_plug_iced::{
    IcedEditor, IcedEditorState, IcedNiceContext, IcedNiceSettings, PersistentState, application,
    create_iced_editor,
};
use sauceeq_ui::analyzer_view::SampleSource;
use sauceeq_ui::app::{Message, SauceApp};
use sauceeq_ui::clipboard::BandClipboard;
use sauceeq_ui::preset::Store;
use sauceeq_ui::settings::{KeptHolder, KeptWake, SettingsFile};
use sauceeq_ui::window::{MIN_UI_SIZE, Saved, SystemScale, UiSize, WindowState};

use crate::SauceEqParams;
use crate::audio::{AnalyzerConsumers, SharedAnalyzerConsumers, take_consumers};
use crate::backend::PluginBackend;
use crate::dynamics_live::DynamicsSlots;
use crate::meter::MeterPeaks;
use crate::window_editor::{
    AtLeast, Open, Opener, RESIZE_HINT, WindowEditor, WindowModel, same_scale, xft_scale,
};

/// Initial logical window size: SauceEQ's own default, 1312 × 668 content px at 100 % ("Long",
/// the UI's `PRODUCT_WINDOW`). The proportional layout keeps its law at every size; the
/// reference window 1187 × 712 stays a size the window takes.
pub const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1312.0, 668.0);

/// Smallest window the spike's size override accepts: the size model's minimum ([`MIN_UI_SIZE`],
/// 920 × 384), so there is one minimum.
const MIN_WINDOW_SIZE: LogicalSize<f32> =
    LogicalSize::new(MIN_UI_SIZE.width as f32, MIN_UI_SIZE.height as f32);

/// Poll-timer rate, which is also the frame-rate ceiling (module docs).
/// iced_baseview's default; kept explicit because it is a redraw-policy decision.
const POLL_HZ: f64 = 64.0;

/// `SAUCEEQ_SPIKE=1` turns the spike on: the window shows the
/// synthetic 24-band scene with the analyzer placeholder, logs metrics at 1 Hz
/// and honours the `SAUCEEQ_SPIKE_*` knobs below. Unset or any other value:
/// the normal [`SauceApp`] and none of the knobs are read.
const ENV_SPIKE: &str = "SAUCEEQ_SPIKE";

/// Spike-only environment overrides (read only with `SAUCEEQ_SPIKE=1`; removed
/// later): `SAUCEEQ_SPIKE_WINDOW=WxH` initial logical
/// size, `SAUCEEQ_SPIKE_POLL_HZ=n` poll-timer rate.
const ENV_WINDOW: &str = "SAUCEEQ_SPIKE_WINDOW";
const ENV_POLL_HZ: &str = "SAUCEEQ_SPIKE_POLL_HZ";

/// Whether the spike is switched on (`SAUCEEQ_SPIKE=1`).
fn spike_enabled() -> bool {
    std::env::var(ENV_SPIKE).is_ok_and(|v| v.trim() == "1")
}

/// Parses `WxH` (logical px, each ≥ [`MIN_WINDOW_SIZE`]); `None` for anything else.
fn parse_window_size(value: &str) -> Option<LogicalSize<f32>> {
    let (w, h) = value.split_once('x')?;
    let (w, h): (f32, f32) = (w.trim().parse().ok()?, h.trim().parse().ok()?);
    (w.is_finite() && h.is_finite() && w >= MIN_WINDOW_SIZE.width && h >= MIN_WINDOW_SIZE.height)
        .then_some(LogicalSize::new(w, h))
}

/// The spike's window-size override, if the spike is on and the value is valid.
fn spike_window_size() -> Option<LogicalSize<f32>> {
    if !spike_enabled() {
        return None;
    }
    parse_window_size(&std::env::var(ENV_WINDOW).ok()?)
}

/// Poll interval from the spike override (spike on only) or [`POLL_HZ`].
fn poll_interval() -> Duration {
    let hz = if spike_enabled() {
        std::env::var(ENV_POLL_HZ)
            .ok()
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|hz| (1.0..=1000.0).contains(hz))
    } else {
        None
    };
    Duration::from_secs_f64(1.0 / hz.unwrap_or(POLL_HZ))
}

/// The window model the plugin keeps for the whole instance lifetime (size, scaling, the system
/// scale last seen, the host's parent window), shared with every open.
#[must_use]
pub fn window_model() -> Arc<WindowModel> {
    let size = spike_window_size().unwrap_or(WINDOW_SIZE);
    Arc::new(WindowModel::new(UiSize {
        width: f64::from(size.width),
        height: f64::from(size.height),
    }))
}

/// The plug-in's editor: the wrapper over a fresh nice-plug-iced editor per open.
pub type SauceEditor = WindowEditor<IcedOpener>;

/// Builds the nice-plug editor. `Plugin::editor` is called **once per plugin
/// instance** at init by the CLAP/VST3/standalone wrappers; the window itself is
/// created on every `spawn` (each GUI open), each time from a fresh nice-plug-iced editor
/// ([`IcedOpener`]). `model` lives for the instance's lifetime and survives close/reopen;
/// `SauceApp` does not.
/// `consumers` is the slot `activate` publishes the analyzer ring consumers in
/// (module docs "Analyzer wake path"); `meter` the output meter's peak slots and `dynamics`
/// the dynamic bands' live values, which every window's backend takes from.
#[must_use]
pub fn create(
    model: Arc<WindowModel>,
    params: Arc<SauceEqParams>,
    notifier: PollSubNotifier,
    consumers: SharedAnalyzerConsumers,
    meter: Arc<MeterPeaks>,
    dynamics: Arc<DynamicsSlots>,
) -> Option<SauceEditor> {
    let opener = IcedOpener {
        params,
        notifier,
        consumers,
        meter,
        dynamics,
    };
    WindowEditor::new(opener, model)
}

/// The settings of every open: identical but for the size and zoom, which the state carries
/// (review condition 4; the poll interval stays). Resizable with no minimum handed to baseview:
/// the wrapper holds it ([`RESIZE_HINT`], review condition 2).
fn settings() -> IcedNiceSettings {
    IcedNiceSettings::new()
        .with_tile("SauceEQ")
        .with_resize_hint(RESIZE_HINT)
        .with_always_redraw(false)
        .with_poll_interval(poll_interval())
        .with_ignore_non_modifier_keys(false)
}

/// Builds one nice-plug-iced editor per open, at the model's size and zoom.
pub struct IcedOpener {
    params: Arc<SauceEqParams>,
    notifier: PollSubNotifier,
    consumers: SharedAnalyzerConsumers,
    meter: Arc<MeterPeaks>,
    dynamics: Arc<DynamicsSlots>,
}

impl Opener for IcedOpener {
    type Editor = IcedEditor;

    fn open(&self, open: Open) -> Option<IcedEditor> {
        let Open { size, zoom, model } = open;
        let size = LogicalSize::new(size.width as f32, size.height as f32);
        // The state's zoom is the one the app's `scale_factor` returns at open (review
        // condition 4: a mismatch gives the wrong UI size with no resize).
        let state = IcedEditorState::from_size(size, zoom as f32);
        let consumers = Arc::clone(&self.consumers);
        let meter = Arc::clone(&self.meter);
        let dynamics = Arc::clone(&self.dynamics);
        let notifier = self.notifier.clone();
        create_iced_editor(
            state,
            Arc::clone(&self.params),
            self.notifier.clone(),
            settings(),
            move |persistent_state, ctx| {
                let consumers = Arc::clone(&consumers);
                let meter = Arc::clone(&meter);
                let dynamics = Arc::clone(&dynamics);
                let model = Arc::clone(&model);
                let notifier = notifier.clone();
                Ok(application(
                    persistent_state,
                    ctx,
                    move |params, ctx| {
                        let live = Live {
                            meter: &meter,
                            dynamics: &dynamics,
                        };
                        PluginApp::new(params, ctx, &consumers, live, &model, &notifier)
                    },
                    PluginApp::update,
                    PluginApp::view,
                )
                .antialiasing(true)
                .subscription(PluginApp::subscription)
                .theme(PluginApp::theme)
                .scale_factor(PluginApp::zoom)
                .run())
            },
        )
    }

    fn desktop_scale(&self) -> Option<f64> {
        xft_scale()
    }

    /// The `ui` map's window keys; missing keys are missing (a session
    /// saved before them, a new instance).
    fn session(&self) -> Option<Saved> {
        let ui = self
            .params
            .ui_state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Some(Saved::from_session(|key| ui.get(key).copied()))
    }

    /// The user's settings file (safe read: a regular file only, size-capped), its entry for
    /// `system`; none without `$XDG_CONFIG_HOME` and `$HOME`.
    fn defaults(&self, system: SystemScale) -> Saved {
        SettingsFile::user().map_or_else(Saved::default, |file| file.read().window.saved(system))
    }

    /// Ardour or a sister build (Mixbus, LiveTrax), by this process's executable
    /// (`is_floor_host_exe`), read once.
    fn floor_host(&self) -> bool {
        floor_host_process()
    }
}

/// Whether this process is Ardour or a sister build: the file name of `/proc/self/exe` (links
/// resolved), read once. Linux only; elsewhere no.
#[cfg(target_os = "linux")]
fn floor_host_process() -> bool {
    static FLOOR_HOST: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FLOOR_HOST.get_or_init(|| {
        std::fs::read_link("/proc/self/exe")
            .ok()
            .and_then(|exe| exe.file_name().map(|n| n.to_string_lossy().into_owned()))
            .is_some_and(|name| is_floor_host_exe(&name))
    })
}

#[cfg(not(target_os = "linux"))]
fn floor_host_process() -> bool {
    false
}

/// Whether `name` (an executable's file name) is one of Ardour's GUI builds: `ardour`,
/// `mixbus`, `mixbusvbm` or `livetrax` (any case), then `-` and a version starting with a
/// digit (`tools/linux_packaging/build:34,73,80,92`, `gtk2_ardour/wscript:649`). The headless
/// `hardour`, the scanners and other tools do not match. The `-` and the digit are deliberate,
/// narrower than a plain prefix: they keep `ardour9-lua` and the `ardour-*` helpers out.
#[cfg(any(test, target_os = "linux"))]
fn is_floor_host_exe(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["ardour", "mixbus", "mixbusvbm", "livetrax"]
        .iter()
        .any(|exe| {
            name.strip_prefix(exe)
                .and_then(|rest| rest.strip_prefix('-'))
                .is_some_and(|version| version.starts_with(|c: char| c.is_ascii_digit()))
        })
}

/// Device pixels per logical pixel the window is rasterised at. iced_baseview's shared window
/// size already holds the system scale times the zoom (`vendor/iced_baseview/src/shell/mod.rs`,
/// `total_scale` at creation and `total_scale_factor` on `Resized`), as its viewport does; the
/// zoom is not multiplied in again. The bar draws its exact-coverage blocks per device pixel of
/// it.
fn device_scale(ctx: &IcedNiceContext) -> f32 {
    ctx.window_size().scale_factor as f32
}

/// The system scale baseview uses: the shared window size's scale ÷ the zoom it holds.
fn system_scale(ctx: &IcedNiceContext, zoom: f32) -> f64 {
    ctx.window_size().scale_factor / f64::from(zoom)
}

/// The size the app is handed: the model's, clamped (at least the minimum).
fn app_size(state: WindowState) -> Size {
    let size = state.size();
    Size::new(size.width as f32, size.height as f32)
}

/// A window size as the model takes it.
fn ui_size(size: Size) -> UiSize {
    UiSize {
        width: f64::from(size.width),
        height: f64::from(size.height),
    }
}

/// The zoom to switch to when the model's differs from the one the window draws at (`current`);
/// `None` when they are the same within float noise (the B1 review's item 8).
fn zoom_change(current: f32, state: WindowState) -> Option<f32> {
    let zoom = state.zoom() as f32;
    (!same_scale(f64::from(zoom), f64::from(current))).then_some(zoom)
}

/// What an open tells the model: the system scale the window was
/// made at, then the size it opened at (an open sends no `Resized` of its own).
/// Returns the state the app lays out at and the zoom to switch to when the model's zoom,
/// now at the window's real system scale, is not the one the window was `built` with (the
/// wrapper chose it before the window existed): the model's, the later, wins.
fn window_opened(
    model: &WindowModel,
    system: f64,
    size: UiSize,
    built: f32,
) -> (WindowState, Option<f32>) {
    model.window_opened(system);
    let opened = model.window_resized(system, size);
    (opened, zoom_change(built, opened))
}

/// iced program state: the shared [`SauceApp`] plus what the plugin side
/// needs to reach the host.
struct PluginApp {
    /// Parameters, held while the window is open; nice-plug-iced returns
    /// them to its shared slot on drop for the next open.
    _params: PersistentState<Arc<SauceEqParams>>,
    /// Host context: window size / zoom for the WIN rows.
    ctx: IcedNiceContext,
    /// The instance's window model: told the system scale and every size.
    model: Arc<WindowModel>,
    /// The zoom on top of the system scale, the app's `scale_factor`: the one the window was
    /// built with, then the model's (the first update after an open that changed it, the B1
    /// review's condition 2; and when a new system scale changes it, review condition 3).
    zoom: f32,
    /// The backend `app` runs over; `poll_host` on every poll event.
    backend: Arc<PluginBackend>,
    /// The analyzer ring consumers this window borrows (module docs).
    analyzer: AnalyzerHandover,
    /// This window's wake on the process's kept-settings holder (module docs "Kept settings"):
    /// removed when the window closes.
    _kept_wake: KeptWake,
    app: SauceApp,
}

/// The slots the audio thread publishes into, for one window's backend.
struct Live<'a> {
    meter: &'a Arc<MeterPeaks>,
    dynamics: &'a Arc<DynamicsSlots>,
}

impl PluginApp {
    fn new(
        params: PersistentState<Arc<SauceEqParams>>,
        ctx: IcedNiceContext,
        consumers: &SharedAnalyzerConsumers,
        live: Live<'_>,
        model: &Arc<WindowModel>,
        notifier: &PollSubNotifier,
    ) -> (Self, Task<Message>) {
        let backend = Arc::new(
            PluginBackend::new(Arc::clone(&params), ctx.nice_context.clone())
                .with_window(ctx.clone())
                .with_window_model(Arc::clone(model), SettingsFile::user())
                .with_monitor_query(crate::screen::usable_area)
                .with_meter(Arc::clone(live.meter))
                .with_dynamics(Arc::clone(live.dynamics)),
        );
        // The build runs on the window thread before `spawn` returns (review condition 3).
        let zoom = ctx.user_scale_factor();
        let system = system_scale(&ctx, zoom);
        let logical = ctx.window_size().logical;
        let size = UiSize {
            width: logical.width,
            height: logical.height,
        };
        let (opened, change) = window_opened(model, system, size, zoom);
        backend.window_open_settled();
        backend.window_changed();
        // The process's kept-settings holder beside its clipboard, opened here
        // (the kept values read from the settings file on this, the editor's UI, thread); a flip
        // in any window of the process wakes this one through its poll notifier (module docs
        // "Kept settings").
        let kept = KeptHolder::process();
        let wake = notifier.clone();
        let kept_wake = kept.on_change(move || wake.notify());
        let mut app = SauceApp::new(backend.clone())
            .with_clipboard(BandClipboard::process())
            .with_kept(kept)
            .with_scale(device_scale(&ctx));
        // The user's preset files: read here and on a ‹ › click, on this (the
        // editor's UI) thread only. Without `$XDG_CONFIG_HOME` and `$HOME` only the built-in
        // entry exists.
        if let Some(store) = Store::user() {
            app = app.with_presets(store);
        }
        if spike_enabled() {
            app = app.with_spike_scene();
        }
        let mut this = Self {
            _params: params,
            ctx,
            model: Arc::clone(model),
            zoom,
            backend,
            analyzer: AnalyzerHandover::new(Arc::clone(consumers)),
            _kept_wake: kept_wake,
            app,
        };
        this.take_analyzer_sources();
        this.app.update(Message::Resized(app_size(opened)));
        // A zoom that changed at open is applied by the first update, through the `Resized` path
        // below: iced_baseview reads `zoom` once while it builds the window's state, right after
        // this returns. For a change it sees later (`synchronize`) it asks for a resize at the
        // same UI size × the new zoom, and redraws at once at the window's current pixel size
        // with a `Resized` of the logical size that gives (vendor PATCHES.md #2). Setting it here
        // would skip the resize request: the window would keep its pixel size, at the new zoom.
        let task = match change {
            Some(_) => Task::done(Message::Resized(app_size(opened))),
            None => Task::none(),
        };
        (this, task)
    }

    /// The zoom iced_baseview draws at (`application(..).scale_factor`).
    fn zoom(&self) -> f32 {
        self.zoom
    }

    /// Hands any fresh ring consumers to the app (module docs "Analyzer wake path").
    fn take_analyzer_sources(&mut self) {
        if let Some((pre, post, sample_rate)) = self.analyzer.poll() {
            self.app
                .set_analyzer_sources(Box::new(pre), Box::new(post), sample_rate);
        }
    }

    fn update(&mut self, message: Message) {
        // The window's scale can change while it is open (a move to another screen, a zoom):
        // read on every update, so the next view draws at it (a resize follows such a change).
        self.app.set_scale(device_scale(&self.ctx));
        let message = match message {
            // The model keeps the size for the next open and clamps it: the app lays out at the
            // clamped size (at least the minimum; the frame clips the rest, the note's §2).
            Message::Resized(size) => {
                let system = system_scale(&self.ctx, self.zoom);
                let state = self.model.window_resized(system, ui_size(size));
                if let Some(zoom) = zoom_change(self.zoom, state) {
                    // A new system scale under a chosen step: iced_baseview resizes at the same
                    // UI size × the new zoom, so the step's physical size is kept.
                    self.zoom = zoom;
                    self.ctx.set_user_scale_factor(zoom);
                }
                Message::Resized(app_size(state))
            }
            // Bump the generation first if the host really changed a value, and pick up
            // rings a (re)activation created before the app drains them.
            Message::HostChanged => {
                let _ = self.backend.poll_host();
                self.take_analyzer_sources();
                Message::HostChanged
            }
            message => message,
        };
        self.app.update(message);
        // The session keys follow the model, and a step chosen through the backend
        // in this update gets its zoom — iced_baseview resizes the window at the same UI size ×
        // the new zoom, as for a new system scale above.
        self.backend.window_changed();
        if let Some(zoom) = zoom_change(self.zoom, self.model.state()) {
            self.zoom = zoom;
            self.ctx.set_user_scale_factor(zoom);
        }
    }

    /// The UI's `iced::Element` is returned as is: `iced` (crates.io) and
    /// `iced_baseview` 0.6 share `iced_core` / `iced_renderer` 0.14, so the
    /// element and renderer types are the same type, not a conversion.
    fn view(&self) -> Element<'_, Message> {
        AtLeast::new(self.app.view()).into()
    }

    /// Same unification for subscriptions (`iced_futures` 0.14), plus the
    /// host poll events (module docs "Host→UI"), plus frame ticks while a window
    /// change waits to settle: with the host idle nothing else would run the
    /// update that records it (`PluginBackend::settle_pending`).
    fn subscription(&self) -> Subscription<Message> {
        let settle = if self.backend.settle_pending() {
            window::frames().map(Message::Tick)
        } else {
            Subscription::none()
        };
        Subscription::batch([
            self.app.subscription(),
            poll_events().map(|()| Message::HostChanged),
            settle,
        ])
    }

    fn theme(&self) -> Theme {
        Theme::Dark
    }
}

/// The ring consumers an open window borrows from the plugin's slot (module docs "Analyzer
/// wake path"): taken by [`AnalyzerLease::take`], drained through two [`LeasedSource`]s, and
/// put back into the slot when the lease drops, unless a newer `activate` refilled it.
struct AnalyzerLease {
    slot: SharedAnalyzerConsumers,
    held: SharedAnalyzerConsumers,
}

impl AnalyzerLease {
    /// Takes the consumers out of `slot`, if any: the lease, the (pre, post) sources and the
    /// rings' sample rate.
    fn take(slot: &SharedAnalyzerConsumers) -> Option<(Self, LeasedSource, LeasedSource, f32)> {
        let consumers = take_consumers(slot)?;
        let sample_rate = consumers.sample_rate;
        let held = Arc::new(Mutex::new(Some(consumers)));
        let source = |post| LeasedSource {
            held: Arc::clone(&held),
            post,
        };
        let (pre, post) = (source(false), source(true));
        let slot = Arc::clone(slot);
        Some((Self { slot, held }, pre, post, sample_rate))
    }

    /// Drops the consumers without returning them: a newer activation replaced them.
    fn abandon(self) {
        let _ = self.held.lock().map(|mut held| held.take());
    }
}

impl Drop for AnalyzerLease {
    fn drop(&mut self) {
        let Some(consumers) = self.held.lock().ok().and_then(|mut held| held.take()) else {
            return;
        };
        if let Ok(mut slot) = self.slot.lock()
            && slot.is_none()
        {
            *slot = Some(consumers);
        }
    }
}

/// One ring of an [`AnalyzerLease`] as the app's sample source. UI thread only: the mutex is
/// shared with the lease, never with the audio thread.
struct LeasedSource {
    held: SharedAnalyzerConsumers,
    post: bool,
}

impl SampleSource for LeasedSource {
    fn queued(&self) -> usize {
        let Ok(held) = self.held.lock() else {
            return 0;
        };
        match held.as_ref() {
            Some(AnalyzerConsumers { post, .. }) if self.post => post.queued(),
            Some(AnalyzerConsumers { pre, .. }) => pre.queued(),
            None => 0,
        }
    }

    fn drain_at_most(&mut self, max: usize, sink: &mut dyn FnMut(&[f32])) -> usize {
        let Ok(mut held) = self.held.lock() else {
            return 0;
        };
        match held.as_mut() {
            Some(AnalyzerConsumers { post, .. }) if self.post => post.drain_at_most(max, sink),
            Some(AnalyzerConsumers { pre, .. }) => pre.drain_at_most(max, sink),
            None => 0,
        }
    }
}

/// The plugin's consumer slot and the lease of the open window.
struct AnalyzerHandover {
    slot: SharedAnalyzerConsumers,
    lease: Option<AnalyzerLease>,
}

impl AnalyzerHandover {
    fn new(slot: SharedAnalyzerConsumers) -> Self {
        Self { slot, lease: None }
    }

    /// Fresh consumers in the slot (first open, reopen, or a re-activation): the (pre, post)
    /// sources and their sample rate; a previous lease is abandoned. `None`: nothing new.
    fn poll(&mut self) -> Option<(LeasedSource, LeasedSource, f32)> {
        let (lease, pre, post, sample_rate) = AnalyzerLease::take(&self.slot)?;
        if let Some(old) = self.lease.replace(lease) {
            old.abandon();
        }
        Some((pre, post, sample_rate))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::AnalyzerTaps;
    use nice_plug_iced::iced::PollSubNotifier;

    /// A fresh activation's taps, published in `slot` the way `Plugin::activate` does.
    fn activate(slot: &SharedAnalyzerConsumers, sample_rate: f32) -> AnalyzerTaps {
        let (taps, consumers) = AnalyzerTaps::new(sample_rate, 512, 2, PollSubNotifier::new());
        *slot.lock().expect("slot") = Some(consumers);
        taps
    }

    /// Pushes `n` samples of `value` into both rings of `taps`.
    fn push(taps: &mut AnalyzerTaps, value: f32, n: usize) {
        let mut buf = vec![value; n];
        taps.push_pre(&[&mut buf[..]]);
        taps.push_post(&[&mut buf[..]]);
    }

    fn drained(source: &mut LeasedSource) -> Vec<f32> {
        let mut got = Vec::new();
        source.drain(&mut |s| got.extend_from_slice(s));
        got
    }

    /// B1: take → close the window → take again yields the same rings, so a
    /// reopened editor is not blank until the host re-activates.
    #[test]
    fn a_closed_window_returns_the_consumers_for_the_next_open() {
        let slot = SharedAnalyzerConsumers::default();
        let mut taps = activate(&slot, 48_000.0);
        let mut first = AnalyzerHandover::new(Arc::clone(&slot));
        let (mut pre, mut post, rate) = first.poll().expect("first open takes them");
        assert_eq!(rate, 48_000.0);
        assert!(slot.lock().expect("slot").is_none(), "taken");
        assert!(first.poll().is_none(), "nothing new on the next poll");
        push(&mut taps, 0.5, 4);
        assert_eq!(drained(&mut pre), vec![0.5; 4]);
        assert_eq!(drained(&mut post), vec![0.5; 4]);

        drop(first); // the window closes; the app's sources may outlive the lease
        assert_eq!(
            drained(&mut pre),
            Vec::<f32>::new(),
            "the lease took them back"
        );
        assert!(slot.lock().expect("slot").is_some(), "returned to the slot");

        push(&mut taps, 0.25, 3);
        let mut second = AnalyzerHandover::new(Arc::clone(&slot));
        let (mut pre, _, rate) = second.poll().expect("the reopened window takes them");
        assert_eq!(rate, 48_000.0);
        assert_eq!(drained(&mut pre), vec![0.25; 3], "same rings, still fed");
    }

    /// An `activate` while the window is open replaces the sources at the next poll and the old
    /// rings are not returned; an `activate` after the last poll wins over the returned lease.
    #[test]
    fn a_newer_activation_wins_over_the_lease() {
        let slot = SharedAnalyzerConsumers::default();
        let _old_taps = activate(&slot, 48_000.0);
        let mut window = AnalyzerHandover::new(Arc::clone(&slot));
        let (mut old_pre, _, _) = window.poll().expect("open");

        let mut taps = activate(&slot, 44_100.0);
        let (mut pre, _, rate) = window.poll().expect("re-activation");
        assert_eq!(rate, 44_100.0);
        assert!(
            slot.lock().expect("slot").is_none(),
            "old rings abandoned, not returned"
        );
        push(&mut taps, 1.0, 2);
        assert_eq!(drained(&mut pre), vec![1.0; 2]);
        assert_eq!(drained(&mut old_pre), Vec::<f32>::new());

        let mut newest = activate(&slot, 96_000.0);
        drop(window);
        let mut reopened = AnalyzerHandover::new(Arc::clone(&slot));
        let (mut pre, _, rate) = reopened.poll().expect("reopen");
        assert_eq!(rate, 96_000.0, "the activation after the lease wins");
        push(&mut newest, 0.5, 1);
        assert_eq!(drained(&mut pre), vec![0.5]);
    }

    /// Review C5: Ardour's GUI builds are `${EXENAME}-<version>`, EXENAME `ardour` | `mixbus` |
    /// `mixbusvbm` | `LiveTrax` (`tools/linux_packaging/build:34,73,80,92`; the source build
    /// `ardour-<version>`, `gtk2_ardour/wscript:649`), matched without case. The headless
    /// `hardour`, the scanners and helpers Ardour installs beside it
    /// (`/usr/lib/ardour9/`: `ardour-vst3-scanner`, `ardour-vst-scanner`, `ardour-avahi`, …),
    /// its session tools (`ardour9-lua`) and other hosts are not.
    #[test]
    fn ardour_is_known_by_the_executable_name() {
        for name in [
            "ardour-9.10.0",
            "ardour-8.12",
            "Ardour-9.10.0",
            "mixbus-11.0.1",
            "mixbusvbm-11.0.1",
            "LiveTrax-1.2",
            "livetrax-1.2",
        ] {
            assert!(is_floor_host_exe(name), "{name}");
        }
        for name in [
            "hardour-9.10.0",
            "ardour-vst3-scanner",
            "ardour-vst-scanner",
            "ardour-au-scanner",
            "ardour-avahi",
            "ardour-exec-wrapper",
            "ardour-request-device",
            "ardour9-lua",
            "ardour9-new_empty_session",
            "ardour-",
            "ardour",
            "reaper",
            "bitwig-studio",
            "qtractor",
            "carla",
        ] {
            assert!(!is_floor_host_exe(name), "{name}");
        }
    }

    #[test]
    fn default_poll_interval_is_64_hz() {
        // Only valid when the override is unset in the test environment.
        if std::env::var_os(ENV_POLL_HZ).is_none() {
            assert_eq!(poll_interval(), Duration::from_secs_f64(1.0 / 64.0));
        }
    }

    #[test]
    fn default_window_is_the_product_size() {
        if std::env::var_os(ENV_WINDOW).is_none() || !spike_enabled() {
            let size = window_model().state().size();
            assert_eq!((size.width, size.height), (1312.0, 668.0));
        }
    }

    #[test]
    fn window_size_override_parses_wxh_within_limits() {
        let ok = |s: &str| parse_window_size(s).map(|l| (l.width, l.height));
        assert_eq!(ok("1920x1080"), Some((1920.0, 1080.0)));
        assert_eq!(ok(" 1200 x 720 "), Some((1200.0, 720.0)));
        // The minimum is the size model's, 920 × 384 (sauceeq-ui `MIN_UI_SIZE`).
        assert_eq!(ok("920x384"), Some((920.0, 384.0)), "minimum is allowed");
        assert_eq!(ok("919x720"), None, "below the minimum width");
        assert_eq!(ok("1200x383"), None, "below the minimum height");
        assert_eq!(ok("1200"), None);
        assert_eq!(ok("1200X720"), None, "lower-case x only");
        assert_eq!(ok("axb"), None);
        assert_eq!(ok("infx720"), None);
        assert_eq!(ok(""), None);
    }

    /// Every open's settings carry the wrapper's hint: resizable, no aspect lock and no minimum
    /// handed to baseview (review condition 2), and the poll interval unchanged.
    #[test]
    fn every_open_is_resizable_with_no_framework_minimum() {
        let settings = settings();
        assert_eq!(settings.resize_hint, RESIZE_HINT);
        assert!(settings.resize_hint.can_resize);
        assert_eq!(settings.poll_interval, poll_interval());
    }

    /// Lays `root` out at `window` and draws it once with the headless renderer.
    fn lay_out_and_draw(root: Element<'_, Message>, window: Size) {
        use nice_plug_iced::iced::Renderer;
        use nice_plug_iced::iced::advanced::{mouse, renderer};
        use nice_plug_iced::iced::runtime::user_interface::{Cache, UserInterface};
        use nice_plug_iced::iced::{Color, Pixels};
        let mut renderer = nice_plug_iced::iced::futures::executor::block_on(
            <Renderer as renderer::Headless>::new(
                sauceeq_ui::theme::FONT,
                Pixels(16.0),
                Some("tiny-skia"),
            ),
        )
        .expect("headless renderer");
        let mut ui = UserInterface::build(root, window, Cache::default(), &mut renderer);
        let style = renderer::Style {
            text_color: Color::WHITE,
        };
        ui.draw(
            &mut renderer,
            &Theme::Dark,
            &style,
            mouse::Cursor::Unavailable,
        );
    }

    /// The approach note §2 and §4 row B1: a window reported at 400 × 200 (a host frame below the
    /// minimum, which Ardour's VST3 path can give) hands the app the model's 920 × 384; the app
    /// laid out in a 400 × 200 window through [`AtLeast`] and drawn does not panic. The app also
    /// survives the raw 400 × 200 should one reach it.
    #[test]
    fn resized_400_by_200_does_not_panic_and_lays_out_at_the_minimum() {
        use sauceeq_ui::backend::MockBackend;
        let model = window_model();
        let state = model.window_resized(1.0, ui_size(Size::new(400.0, 200.0)));
        assert_eq!(app_size(state), Size::new(920.0, 384.0));
        let small = Size::new(400.0, 200.0);
        for size in [app_size(state), small] {
            let mut app = SauceApp::new(Arc::new(MockBackend::default()));
            app.update(Message::Resized(size));
            lay_out_and_draw(AtLeast::new(app.view()).into(), small);
            lay_out_and_draw(app.view(), small);
        }
    }

    /// The B1 review's condition 2: the zoom a window was built with (the wrapper's, chosen
    /// before the window existed) is reconciled with the model's once the window reports its real
    /// system scale; the model's wins. A step of 150 % built at system 1.0 is zoom 1.5; the window
    /// opens at system 2.0, so the zoom becomes 1.5 ÷ 2.0 = 0.75 (the step's 1780.5 × 1068 px
    /// kept). Same system: no change.
    #[test]
    fn the_zoom_at_open_is_the_models() {
        use sauceeq_ui::window::{Saved, Scaling, Step};
        let step = Step::from_percent(150).expect("on the list");
        let model = WindowModel::from_saved(Saved {
            width: Some(1187.0),
            height: Some(712.0),
            scaling: Some(Scaling::Step(step)),
        });
        let built = model.state().zoom() as f32;
        assert_eq!(built, 1.5);
        let size = UiSize {
            width: 1187.0,
            height: 712.0,
        };
        let (opened, change) = window_opened(&model, 2.0, size, built);
        assert_eq!(change, Some(0.75));
        assert_eq!(opened.physical_size().width, 1780.5);
        assert_eq!(app_size(opened), Size::new(1187.0, 712.0));

        let model = window_model();
        let (_, change) = window_opened(&model, 1.0, size, 1.0);
        assert_eq!(change, None);
    }
}
