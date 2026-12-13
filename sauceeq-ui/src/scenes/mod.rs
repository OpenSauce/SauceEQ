//! The scene library: every committed
//! render under `sauceeq-ui/scenes/` as code. A [`Scene`] is a reproducible app
//! state plus the window it is shown in; the render harness (module
//! `render`, only built with feature `render`) rasterises it to `sauceeq-ui/scenes/<id>/sauceeq.png`.
//!
//! A scene never has a view function of its own: [`Scene::app`] builds a
//! [`SauceApp`] on a [`MockBackend`] holding the scene's [`EqSnapshot`], and
//! the harness renders [`SauceApp::view`], so a render shows exactly what the
//! plugin window would; the band scenes too. The exception is a
//! widget scene whose widget is not in the app yet: it carries a [`Demo`] element
//! the harness renders instead.

pub mod bar_states;
pub mod box_field;
pub mod box_picker;
pub mod box_states;
#[cfg(all(test, feature = "render"))]
mod bypass_tests;
pub mod catch_up;
pub mod edge_dots;
pub mod entry_states;
pub mod knob_states;
pub mod overlay_states;
pub mod panel_dyn;
#[cfg(all(test, feature = "render"))]
mod panel_dyn_tests;
#[cfg(all(test, feature = "render"))]
mod preset_tag_tests;
#[cfg(feature = "render")]
pub mod render;
pub mod scale;
#[cfg(all(test, feature = "render"))]
mod solo_tests;

use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::{Element, Point, Size, Vector};
use sauceeq_dsp::band::{BandId, BandParams, MAX_BANDS, Shape, Slope};
use sauceeq_dsp::process::EqProcessor;

use crate::analyzer_view::pink_noise;
use crate::app::SauceApp;
use crate::backend::{BandSlot, DisplayRange, EqSnapshot, MockBackend};
use crate::model::Hover;
use crate::regions::Regions;

/// Logical window size of the reference window: 1187×712 content px at 100 % scaling, the
/// size of every measured window (1200×720 was wrong).
pub const REFERENCE_SIZE: Size = Size::new(1187.0, 712.0);

/// Logical window size of the product's default window ([`crate::window::PRODUCT_WINDOW`],
/// 1312 × 668, slice A2P-02): every product scene renders at it. The measured fixtures below stay
/// points at [`REFERENCE_SIZE`]; [`on_default_plot`] and the members' rectangles re-state them here.
pub const PRODUCT_SIZE: Size = Size::new(
    crate::window::PRODUCT_WINDOW.0,
    crate::window::PRODUCT_WINDOW.1,
);
const _: () = assert!(PRODUCT_SIZE.width == 1312.0 && PRODUCT_SIZE.height == 668.0);

/// UI state of a scene beyond the window: what the user has done to the instance.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SceneState {
    /// Mouse position in logical px, if inside the window (`None` = mouse
    /// outside the plug-in window, the scene-README default).
    pub cursor: Option<Point>,
    /// Parameter values the scene's [`MockBackend`] starts with.
    pub snapshot: EqSnapshot,
    /// The live dynamics values the scene's [`MockBackend`] reports for these bands, read by
    /// the settle's frame ticks (the band controls' live line and bars); empty: none.
    pub live: Vec<(BandId, crate::backend::DynamicsLive)>,
    /// Bands to select, as a set: the first is selected with
    /// [`EqState::select_only`](crate::model::EqState::select_only) (it
    /// becomes the anchor), the rest are added. Every entry must be a used
    /// band and appear once ([`Scene::check`]). Placeholder until scenes with
    /// selections exist.
    pub selection: Vec<BandId>,
    /// Hover override. `None`: [`Scene::app`] derives the hover from
    /// [`SceneState::cursor`] through the interaction machine, as a pointer move
    /// there would.
    pub hover: Option<Hover>,
    /// What the analyzer's sources carry.
    pub analyzer: AnalyzerFeed,
    /// What the output meter is fed, after everything else settled.
    pub meter: MeterFeed,
    /// User actions replayed through the app after the selection, so the undo history is the
    /// one they make; the mouse then leaves unless [`SceneState::cursor`]
    /// puts it back.
    pub steps: Vec<Step>,
    /// The monitor's usable size the scene's [`MockBackend`] reports (the size
    /// lists grey by it); `None`: unknown, as in a fresh mock.
    pub monitor: Option<crate::window::PhysicalSize>,
    /// A left press held at this window point when the frame is drawn (
    /// `ld-button-pressed`): the harness sends it to the widget tree after the pointer's move and
    /// before the redraw, so the bars show their pressed step; the app's state is not touched (the
    /// press publishes nothing). It must be [`SceneState::cursor`] ([`Scene::check`]); `None`
    /// (every other scene): the harness sends what it always sent.
    pub held_press: Option<Point>,
    /// The window's model the scene's [`MockBackend`] plays (task WINDOW-SIZE-IN-HELP B1:
    /// `scaling-list-open-system-110`'s system scale of 1.1); `None`: a fresh mock's.
    pub window: Option<crate::window::WindowState>,
    /// Pointer moves the harness sends the widget tree, in order, before its move to
    /// [`SceneState::cursor`] (task WINDOW-SIZE-IN-HELP B2: `help-scaling-list-open` rests on
    /// `Window size` first, so the size list holding `Scaling` is open). The app is not given them
    /// (the open menu captures moves). Empty (every other scene): the harness sends what it
    /// always sent.
    pub moves: Vec<Point>,
    /// The spectrum's colour style the scene's app draws in (its settings); Two-tone, the
    /// default, in every scene but the style scenes ([`analyzer_style`]).
    pub analyzer_style: crate::graph::draw::analyzer::AnalyzerStyle,
    /// The moves (dB) the scene's [`MockBackend`] reports for these bands, read by the frame
    /// ticks of the settle; empty (every scene but the dynamic ones): nothing reported.
    pub dyn_moves: Vec<(BandId, f64)>,
    /// The scene's [`MockBackend`] plays a host that gives no sidechain input; `false` (every
    /// scene but the no-sidechain ones): a sidechain is present.
    pub no_sidechain: bool,
    /// A fade caught mid-way (the `fade-*` scenes): played through the app last, after the
    /// pointer's move to [`SceneState::cursor`], its frames on synthetic instants. `None` (every
    /// other scene): the dots' and fills' fades drawn at rest (`graph::fades::Clock::settle`).
    pub fade: Option<Fade>,
    /// A drawer caught mid-fade (`fade-*-panel-mid`): a click on its button, then one frame this
    /// many 60 fps frames later; played after the settle (whose frames would run the fade out).
    pub drawer: Option<(crate::hoverpanel::Which, f64)>,
}

/// A user action a scene replays, as the widgets publish it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// A left double-click at this window point.
    DoubleClick(Point),
    /// A click on the lit Undo arrow.
    Undo,
    /// A click on a panel button (the shape button and the slope text open their menus).
    PanelButton(crate::panel::PanelButton),
    /// A left press on the range button: the range drop-down opens (`crate::menus::range`).
    RangeButton,
    /// A left press at `from` moved to `to` in [`HELD_DRAG_STEPS`] equal steps (the capture
    /// driver's `moverel`, 8 ms apart) and **held**: the last step, after which the pointer stays
    /// in the window (a lasso in progress).
    HeldDrag { from: Point, to: Point },
    /// A left press at `from` moved to `to` in [`HELD_DRAG_STEPS`] equal steps, then released
    /// there (a drag on the frequency scale).
    Drag { from: Point, to: Point },
    /// A left press on the top bar's "Help": the Help menu opens.
    HelpButton,
    /// The Help menu opened and this switch's row clicked: the switch flips, the menu closes.
    HelpSwitch(crate::backend::DisplaySwitch),
    /// The Help menu opened and its `About SauceEQ` row clicked: the about view shows, the menu
    /// closed (`crate::about`).
    About,
    /// A right press and release at this window point: on the display it opens the band or
    /// background menu there (`crate::menus::context`).
    RightClick(Point),
    /// A left press on the resize grip: the window size list opens.
    GripPress,
    /// A click on the bar's `Save`: with `Flat` loaded the save field opens.
    SaveButton,
    /// With the save field open, this text typed over its text, then Enter (a refused name or,
    /// without a store, a failed write: the field stays open with its failure message).
    SaveFieldEnter(&'static str),
    /// The open preset list's `Rename` chosen: Rename's field opens on the loaded name (E-3).
    ChooseRename,
    /// The open preset list's `Delete` chosen: the list closes and the delete confirm asks about
    /// the loaded name under it (E-8).
    ChooseDelete,
    /// With Rename's field open, this text typed over its text and its Enter refused with this
    /// failure, as the act refuses it (`SauceApp::refuse_rename`; the scenes have no store to
    /// clash with).
    RenameRefused(&'static str, crate::bar::message::Failure),
    /// The open preset list closed (as choosing its row closes it), then the delete act on the
    /// loaded name (`SauceApp::delete_preset`): without a store its file cannot be removed, so
    /// it fails (the delete-failed message).
    Delete,
    /// The open preset list closed, the loaded preset's delete ended as the act ends a done one
    /// (`SauceApp::preset_deleted`; the scenes have no file to remove), then the list opened
    /// again on `files` with the marker naming `default`.
    Deleted {
        /// The files listed after the delete, by name and whether each reads.
        files: &'static [(&'static str, bool)],
        /// The preset the marker names.
        default: Option<&'static str>,
    },
    /// The open preset list's row naming listing entry `n` (1-based: `Command::Preset(n)`)
    /// chosen: without a store its file is gone, so the load fails (P-17).
    ChoosePreset(usize),
    /// The loaded preset's name dimmed: the state no longer the preset's file (an edit made
    /// after the load, as far as the name's tone goes).
    NameDimmed,
    /// A left press on the preset name with these files listed, each by name and whether it
    /// reads (no store: the listing is given, `SauceApp::open_presets_on`): the preset list opens.
    PresetList(&'static [(&'static str, bool)]),
    /// [`Step::PresetList`] with this many readable presets `Preset 001`, `Preset 002`, ….
    PresetListOf(usize),
    /// The preset `loaded` loaded (the state is its preset: the name at the normal tone), then
    /// [`Step::PresetList`] on `files` with the marker naming `default`.
    PresetListLoaded {
        /// The listed files, by name and whether each reads.
        files: &'static [(&'static str, bool)],
        /// The loaded preset's name.
        loaded: &'static str,
        /// The preset the marker names, if any (`preset::Store::default_name`).
        default: Option<&'static str>,
    },
    /// A click on the bar's output value: the output drawer opens, its fade run out.
    OutputPanel,
    /// A click on the top bar's analyzer button: the analyzer drawer opens; the settle runs its
    /// fade out to α 1 (`analyzer-panel-open`).
    AnalyzerPanel,
    /// A left press on this setting's value in the open analyzer drawer: its choice list opens
    /// (`crate::menus::analyzer`; `analyzer-list-open`).
    AnalyzerList(crate::hoverpanel::controls::Setting),
    /// A double-click on this value of this band's box, the band hovered: the value's typed
    /// field opens on the box, its whole text selected (`box-field-open`).
    BoxEntry(BandId, crate::param_display::layout::Field),
    /// A click on the shape button of this band's box, the band hovered: its shape picker opens
    /// (`crate::param_display::picker`; `box-picker-open`).
    BoxPicker(BandId),
}

/// A fade a scene catches mid-way ([`SceneState::fade`]): the trigger through the app, then two
/// frames, at `t0` and `t0` + `ms` (the clock counts from the first frame after the trigger).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fade {
    /// A left click (press and release) on the display at `at`: a deselecting background click.
    Click { at: Point, ms: u64 },
    /// No trigger of its own: the pointer's move to [`SceneState::cursor`] (a dot: its hover
    /// fill arrives).
    Frames { ms: u64 },
    /// The pointer leaves the display (the pointer-away wait, then the idle form).
    Leave { ms: u64 },
}

/// Plays `fade` into `app` (a window of `size`): its trigger, then frames at `t0` and `t0` + its
/// `ms`.
fn play_fade(app: &mut SauceApp, fade: Fade, size: Size) {
    use crate::app::Message;
    use crate::graph::interaction::{Button, InputEvent, Modifiers};
    let send = |app: &mut SauceApp, event| app.update(Message::Interaction { event, size });
    let (button, mods) = (Button::Left, Modifiers::default());
    let ms = match fade {
        Fade::Click { at, ms } => {
            let pos = crate::graph::geometry::Point::new(f64::from(at.x), f64::from(at.y));
            let (clicks, t_ms) = (1, 0);
            let press = InputEvent::Press {
                button,
                pos,
                mods,
                clicks,
                t_ms,
            };
            send(app, press);
            send(app, InputEvent::Release { button, pos, mods });
            ms
        }
        Fade::Frames { ms } => ms,
        Fade::Leave { ms } => {
            // The pointer leaves the window: away (the band controls' layer), then the display's
            // leave.
            app.update(Message::PointerZone(crate::graph::fades::Zone::Away));
            send(app, InputEvent::Leave);
            ms
        }
    };
    let t0 = Instant::now();
    for now in [t0, t0 + Duration::from_millis(ms)] {
        app.update(Message::Tick(now));
    }
}

/// Moves a [`Step::HeldDrag`] makes: `scripts/pointer.sh moverel` over 600 ms at 8 ms per step
/// (the driver's held drag).
pub const HELD_DRAG_STEPS: u16 = 75;

/// Synthetic audio injected into a scene's analyzer sources, so a render shows the spectra
/// deterministically (the FFT of a fixed signal; no clock is involved).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AnalyzerFeed {
    /// No sources: nothing is drawn and nothing animates.
    #[default]
    None,
    /// [`PINK_SECONDS`] of [`pink_noise`] at [`PINK_SAMPLE_RATE`] into the pre source and the
    /// same noise through an `EqProcessor` set to the scene's bands into the post source.
    Pink,
}

/// Output-meter peaks played through a scene's [`MockBackend`], on synthetic
/// instants (`t0` and `t0` + [`METER_FEED_GAP`]), so the render does not depend on the wall clock:
/// the app's meter keeps its own clock and [`Scene::settle`] ran before the feed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MeterFeed {
    /// Nothing: the idle meter ("-INF", empty tracks).
    #[default]
    None,
    /// L −6 dBFS at `t0` and again at `t0` + [`METER_FEED_GAP`]; R +0.5 dBFS at `t0`, then
    /// silence; drawn at `t0` + [`METER_FEED_GAP`]: L's bar and hold at −6, R's bar fallen to
    /// −19.5 dB, R's hold at +0.5 in its over state, the readout "+0.5" in its warning state.
    Falling,
    /// A mono instance (the backend reports one channel; the plug-in
    /// fills both slots from it): +0.5 dBFS at `t0`, −6 dBFS at `t0` + [`METER_FEED_GAP`]; drawn
    /// then on the one track: the bar at −6 dB, the hold mark at +0.5 in its over state, the
    /// readout "+0.5" in its warning state.
    Mono,
}

/// The time between a [`MeterFeed`]'s two ticks.
pub const METER_FEED_GAP: Duration = Duration::from_millis(500);

/// Plays [`MeterFeed::Falling`] into `app` over `backend` (the mock `app` runs on): the peaks of
/// the first block, the host wake that takes them, the meter's first tick at `t0`, the second
/// block's peaks, the tick at `t0` + [`METER_FEED_GAP`].
fn feed_meter(app: &mut SauceApp, backend: &MockBackend) {
    use crate::app::Message;
    let amp = |db: f32| 10f32.powf(db / 20.0);
    // Only the base of the two instants; the meter advances by their difference.
    let t0 = Instant::now();
    backend.push_output_peaks([amp(-6.0), amp(0.5)]);
    app.update(Message::HostChanged);
    app.update(Message::Tick(t0));
    backend.push_output_peaks([amp(-6.0), 0.0]);
    app.update(Message::Tick(t0 + METER_FEED_GAP));
}

/// Plays [`MeterFeed::Mono`] into `app` over `backend`, as [`feed_meter`] does, with the one
/// channel's peak in both slots (the plug-in's mono publish).
fn feed_meter_mono(app: &mut SauceApp, backend: &MockBackend) {
    use crate::app::Message;
    let amp = |db: f32| 10f32.powf(db / 20.0);
    let t0 = Instant::now();
    backend.push_output_peaks([amp(0.5); 2]);
    app.update(Message::HostChanged);
    app.update(Message::Tick(t0));
    backend.push_output_peaks([amp(-6.0); 2]);
    app.update(Message::Tick(t0 + METER_FEED_GAP));
}

/// Length of the [`AnalyzerFeed::Pink`] signal in seconds.
pub const PINK_SECONDS: f32 = 1.0;
/// Sample rate of the [`AnalyzerFeed::Pink`] signal.
pub const PINK_SAMPLE_RATE: f32 = 48_000.0;
/// Seed of the [`AnalyzerFeed::Pink`] generator.
pub const PINK_SEED: u32 = 7;

/// Feeds `app` the [`AnalyzerFeed::Pink`] signal: pre = the noise, post = the noise through the
/// bands of `snapshot`, processed in 64-sample passes as the plugin does. One probe tick
/// (inside `with_analyzer_sources`) computes every frame and max-holds them into the bins.
fn feed_pink(app: SauceApp, snapshot: &EqSnapshot) -> SauceApp {
    let pre = pink_noise(PINK_SEED, (PINK_SECONDS * PINK_SAMPLE_RATE) as usize);
    let mut post = pre.clone();
    let mut eq = EqProcessor::new(f64::from(PINK_SAMPLE_RATE), 1);
    for (i, slot) in snapshot.bands.iter().enumerate().take(MAX_BANDS) {
        eq.set_band(i, slot.used.then_some(slot.params));
    }
    // At rest on the bands from the first sample: no fade-in of the new bands.
    eq.reset();
    for chunk in post.chunks_mut(64) {
        eq.process(&mut [chunk]);
    }
    app.with_analyzer_sources(Box::new(pre), Box::new(post), PINK_SAMPLE_RATE)
}

/// One comparison scene.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    /// Directory name under `sauceeq-ui/scenes/`; never reused.
    pub id: &'static str,
    /// Logical window size.
    pub size: Size,
    /// Scale factor (physical px per logical px).
    pub scale: f32,
    /// UI state.
    pub state: SceneState,
    /// Optional demo element rendered instead of [`SauceApp::view`], for
    /// widget scenes whose widget is not in the app yet (e.g. `overlay-states`).
    pub demo: Option<Demo>,
    /// The layout the scene's app is built on ([`Scene::app`]): [`Regions::PRODUCT`] for every
    /// scene (a scene is the product's look).
    pub regions: &'static Regions,
}

/// Demo elements a widget [`Scene`] can host instead of [`SauceApp::view`]. An enum,
/// not a fn pointer, so `Scene` keeps `derive(PartialEq)` without
/// `unpredictable_function_pointer_comparisons` (the same design as the
/// report's proposal, so the two branches merge by adding variants).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Demo {
    /// [`overlay_states::widgets_demo`].
    OverlayStates,
    /// [`knob_states::widgets_demo`].
    KnobStates,
    /// [`entry_states::entry_demo`].
    EntryStates,
    /// [`bar_states::widgets_demo`].
    BarStates,
    /// [`bar_states::ld_button_pointed_at_demo`].
    LdButtonPointedAt,
    /// [`box_states::widgets_demo`].
    BoxStates,
}

impl Demo {
    /// The demo's element; its messages are discarded (`()`).
    #[must_use]
    pub fn element(self) -> Element<'static, ()> {
        match self {
            Self::OverlayStates => overlay_states::widgets_demo(),
            Self::KnobStates => knob_states::widgets_demo().map(|_| ()),
            Self::EntryStates => entry_states::entry_demo().map(|_| ()),
            Self::BarStates => bar_states::widgets_demo(),
            Self::LdButtonPointedAt => bar_states::ld_button_pointed_at_demo(),
            Self::BoxStates => box_states::widgets_demo(),
        }
    }
}

impl Scene {
    /// Validates the scene definition: every band in
    /// [`SceneState::selection`] is used in the snapshot and listed once.
    /// The render harness refuses a scene that fails this.
    pub fn check(&self) -> Result<(), String> {
        let selection = &self.state.selection;
        for (i, &band) in selection.iter().enumerate() {
            if !self.state.snapshot.band(band).used {
                return Err(format!(
                    "scene `{}`: selected band {} is not used",
                    self.id,
                    band.index() + 1
                ));
            }
            if selection[..i].contains(&band) {
                return Err(format!(
                    "scene `{}`: band {} is selected twice",
                    self.id,
                    band.index() + 1
                ));
            }
        }
        // A pointer step hovers a band (the one it creates or hits), whose parameter display
        // then fades; the frames that run the fade out would advance an analyzer feed too.
        let pointer = |s: &Step| {
            matches!(
                s,
                Step::DoubleClick(_)
                    | Step::HeldDrag { .. }
                    | Step::Drag { .. }
                    | Step::RightClick(_)
            )
        };
        if self.state.analyzer != AnalyzerFeed::None && self.state.steps.iter().any(pointer) {
            return Err(format!(
                "scene `{}`: pointer steps with an analyzer feed cannot be settled",
                self.id
            ));
        }
        // A held press is the pointer's: pressed where the pointer is.
        if let Some(at) = self.state.held_press
            && self.state.cursor != Some(at)
        {
            return Err(format!(
                "scene `{}`: a press held at {at:?} with the pointer at {:?}",
                self.id, self.state.cursor
            ));
        }
        Ok(())
    }

    /// Builds the application root for this scene: a [`MockBackend`] holding
    /// [`SceneState::snapshot`], a [`SauceApp`] on top of it, then the
    /// scene's selection (as a set) and hover. Render it with
    /// [`SauceApp::view`]; the element borrows the app, which is why the
    /// scene hands out the app and not an element.
    ///
    /// Debug builds panic if [`Scene::check`] fails; release builds apply
    /// the selection as a set, ignoring duplicates and unused bands.
    #[must_use]
    pub fn app(&self) -> SauceApp {
        debug_assert_eq!(self.check(), Ok(()), "invalid scene definition");
        let backend = MockBackend::new(self.state.snapshot.clone());
        backend.set_monitor_size(self.state.monitor);
        backend.set_sidechain_present(!self.state.no_sidechain);
        for &(band, live) in &self.state.live {
            backend.set_dynamics_live(band, Some(live));
        }
        if let Some(window) = self.state.window {
            backend.set_window_state(window);
        }
        // No scene opens the about view's link; were one to, it would open nothing (the mock
        // backend starts no browser).
        let mut app = SauceApp::with_regions(Arc::new(backend.clone()), self.regions)
            .with_opener(Arc::new(crate::about::NoOpener))
            .with_analyzer_style(self.state.analyzer_style);
        // The window the scene renders at, as the editor tells a new app (its meter and analyzer
        // bottom follow the window's height).
        app.update(crate::app::Message::Resized(self.size));
        if self.state.analyzer == AnalyzerFeed::Pink {
            app = feed_pink(app, &self.state.snapshot);
        }
        let state = app.state_mut();
        let mut bands = self.state.selection.iter().copied();
        if let Some(first) = bands.next() {
            state.select_only(first);
        }
        for band in bands {
            if !state.selection.contains(band) {
                // Adds (never removes): `band` is not selected yet.
                state.toggle_select(band);
            }
        }
        self.replay_steps(&mut app);
        for &(band, move_db) in &self.state.dyn_moves {
            let live = crate::backend::DynamicsLive {
                move_db,
                level_dbfs: -18.0,
                threshold_dbfs: -30.0,
            };
            backend.set_dynamics_live(band, Some(live));
        }
        if !self.state.dyn_moves.is_empty() {
            // The frame ticks read the reported moves.
            crate::param_display::run_out_fade(&mut app);
        }
        self.settle(&mut app);
        // After the settle: its ticks run on the wall clock (`param_display::run_out_fade`) and
        // would move a running meter.
        match self.state.meter {
            MeterFeed::None => {}
            MeterFeed::Falling => feed_meter(&mut app, &backend),
            MeterFeed::Mono => {
                backend.set_output_channels(1);
                feed_meter_mono(&mut app, &backend);
            }
        }
        let state = app.state_mut();
        match (self.state.hover, self.state.cursor) {
            (Some(hover), _) => state.hover = Some(hover),
            // An open menu (the range drop-down, the shape or slope menu, the right-click layer's
            // menus anywhere: its rule 4) takes the pointer from the display beneath it.
            (None, Some(p))
                if app.range_menu().takes_cursor(self.size, p)
                    || app
                        .menus()
                        .takes_cursor(app.state(), self.size, self.regions, p)
                    || app.context_menu().is_open() => {}
            (None, Some(p)) => {
                let pos = crate::graph::geometry::Point::new(f64::from(p.x), f64::from(p.y));
                let mods = crate::graph::interaction::Modifiers::default();
                let t_ms = 0;
                let event = crate::graph::interaction::InputEvent::Move { pos, mods, t_ms };
                app.update(crate::app::Message::Interaction {
                    event,
                    size: self.size,
                });
            }
            (None, None) => {}
        }
        match self.state.fade {
            // The hover the pointer made (or the override) drawn at rest.
            None => {
                app.observe_fades(crate::graph::fades::Input::Other);
                app.fades.settle();
                app.block_fade.settle();
            }
            Some(fade) => play_fade(&mut app, fade, self.size),
        }
        if let Some((which, frames)) = self.state.drawer {
            use crate::hoverpanel::Event;
            let at = Instant::now();
            use crate::app::Message;
            use crate::hoverpanel::constants::FRAMES_PER_SECOND;
            app.update(Message::HoverPanel(Event::Click { which, at }));
            let at = at + Duration::from_secs_f64(frames / FRAMES_PER_SECOND);
            app.update(Message::HoverPanel(Event::Tick { at }));
        }
        app
    }

    /// Lets what the steps started run out, as a capture taken later shows it: the parameter
    /// display's fade after the pointer left a band. A scene with an analyzer
    /// feed has no pointer steps ([`Scene::check`]), so nothing of its steps fades and its
    /// analyzer loop is left alone. The shape and slope menus' fade needs no
    /// run here: it is the menu layer's, from the press that opened the menu, and the harness
    /// builds the scene's interface fresh with the menu already open — drawn settled
    /// (`menus::Fade`), whatever instant its redraw carries.
    fn settle(&self, app: &mut SauceApp) {
        // The dots' and fills' fades at rest, the pointer-away wait not run (`graph::fades`); the
        // band controls' hold and fades ended (`panel::fade`).
        app.fades.settle();
        app.block_fade.settle();
        if self.state.analyzer == AnalyzerFeed::None && app.animating() {
            crate::param_display::run_out_fade(app);
        }
    }

    /// Replays [`SceneState::steps`] through `app`, then the pointer leaves the display (not
    /// after a [`Step::HeldDrag`], whose button is still down).
    fn replay_steps(&self, app: &mut SauceApp) {
        use crate::app::Message;
        use crate::graph::interaction::{Button, InputEvent, Modifiers};
        if self.state.steps.is_empty() {
            return;
        }
        let size = self.size;
        let (button, mods) = (Button::Left, Modifiers::default());
        // Every scripted event at one instant: a dot drag keeps the full travel (the drag's time
        // rule, `graph::interaction::drag::travel_from`).
        let t_ms = 0;
        let at = |p: Point| crate::graph::geometry::Point::new(f64::from(p.x), f64::from(p.y));
        // A press at `from`, then the moves to `to` in `HELD_DRAG_STEPS` equal whole-px steps.
        let drag = |app: &mut SauceApp, from: Point, to: Point| {
            let (pos, clicks) = (at(from), 1);
            let press = InputEvent::Press {
                button,
                pos,
                mods,
                clicks,
                t_ms,
            };
            app.update(Message::Interaction { event: press, size });
            for i in 1..=HELD_DRAG_STEPS {
                let t = f32::from(i) / f32::from(HELD_DRAG_STEPS);
                let x = (from.x + (to.x - from.x) * t).round();
                let y = (from.y + (to.y - from.y) * t).round();
                let event = InputEvent::Move {
                    pos: at(Point::new(x, y)),
                    mods,
                    t_ms,
                };
                app.update(Message::Interaction { event, size });
            }
        };
        for &step in &self.state.steps {
            let events = match step {
                Step::HeldDrag { from, to } => {
                    drag(app, from, to);
                    return;
                }
                Step::Drag { from, to } => {
                    drag(app, from, to);
                    let pos = at(to);
                    let event = InputEvent::Release { button, pos, mods };
                    app.update(Message::Interaction { event, size });
                    continue;
                }
                Step::DoubleClick(p) => {
                    let pos = crate::graph::geometry::Point::new(f64::from(p.x), f64::from(p.y));
                    [1, 2].map(|clicks| {
                        let press = InputEvent::Press {
                            button,
                            pos,
                            mods,
                            clicks,
                            t_ms,
                        };
                        [press, InputEvent::Release { button, pos, mods }]
                    })
                }
                Step::Undo => {
                    app.update(Message::Undo);
                    continue;
                }
                Step::PanelButton(button) => {
                    app.update(Message::PanelButton { button, size });
                    continue;
                }
                Step::RangeButton => {
                    let open = crate::menus::range::Event::Open;
                    app.update(Message::RangeMenu(open));
                    continue;
                }
                Step::HelpButton => {
                    app.update(Message::OpenHelp);
                    continue;
                }
                Step::AnalyzerPanel => {
                    use crate::hoverpanel::{Event, Which};
                    let at = std::time::Instant::now();
                    let click = Event::Click {
                        which: Which::Analyzer,
                        at,
                    };
                    app.update(Message::HoverPanel(click));
                    continue;
                }
                Step::AnalyzerList(setting) => {
                    use crate::hoverpanel::{Control, Input};
                    let press = Input::Press {
                        control: Control::Setting(setting),
                        lost: None,
                        at: std::time::Instant::now(),
                        pos: Point::ORIGIN,
                        mods: iced::keyboard::Modifiers::empty(),
                    };
                    app.update(Message::Drawer(press));
                    continue;
                }
                Step::GripPress => {
                    let grip = crate::menus::window_size::Opener::Grip;
                    app.update(Message::OpenWindowSize(grip));
                    continue;
                }
                Step::SaveButton => {
                    app.update(Message::SavePreset);
                    app.settle_saves();
                    continue;
                }
                Step::SaveFieldEnter(text) => {
                    use crate::entry::save::{Event, SaveField};
                    use crate::widgets::entry_logic::EntryEvent;
                    app.update(Message::SaveField(Event::Input(text.to_owned())));
                    let enter = EntryEvent::Commit(SaveField, text.to_owned());
                    app.update(Message::SaveField(Event::Field(enter)));
                    // The write runs off the UI thread; the scene shows its result.
                    app.settle_saves();
                    continue;
                }
                Step::ChooseRename => {
                    use crate::menus::context::{Command, Event};
                    if let Some(open) = app.context_menu().current() {
                        let choose = Event::Choose(open.serial, Command::RenamePreset);
                        app.update(Message::ContextMenu(choose));
                    }
                    continue;
                }
                Step::ChooseDelete => {
                    use crate::menus::context::{Command, Event};
                    if let Some(open) = app.context_menu().current() {
                        let choose = Event::Choose(open.serial, Command::DeletePreset);
                        app.update(Message::ContextMenu(choose));
                    }
                    continue;
                }
                Step::RenameRefused(text, failure) => {
                    use crate::entry::save::Event;
                    app.update(Message::SaveField(Event::Input(text.to_owned())));
                    app.refuse_rename(failure);
                    continue;
                }
                Step::Delete | Step::Deleted { .. } => {
                    use crate::menus::context::Event;
                    let open = app.context_menu().current().expect("the list open");
                    app.update(Message::ContextMenu(Event::Dismiss(open.serial)));
                    let name = app.preset_label().to_owned();
                    let Step::Deleted { files, default } = step else {
                        // Without a store the act fails: the scene shows its message.
                        let _failed = app.delete_preset(&name);
                        continue;
                    };
                    app.preset_deleted(&name, crate::preset::store::Follow::NotDefault);
                    let entry = |&(name, reads): &(&str, bool)| crate::preset::store::Entry {
                        name: name.to_owned(),
                        unreadable: (!reads).then_some(crate::preset::PresetError::Format(2)),
                    };
                    let default = default.map(str::to_owned);
                    app.open_presets_on(files.iter().map(entry).collect(), default);
                    continue;
                }
                Step::ChoosePreset(n) => {
                    use crate::menus::context::{Command, Event};
                    if let Some(open) = app.context_menu().current() {
                        let choose = Event::Choose(open.serial, Command::Preset(n));
                        app.update(Message::ContextMenu(choose));
                    }
                    continue;
                }
                Step::NameDimmed => {
                    app.state_mut().undo.mark_preset(false);
                    continue;
                }
                Step::PresetList(files) => {
                    let entry = |&(name, reads): &(&str, bool)| crate::preset::store::Entry {
                        name: name.to_owned(),
                        unreadable: (!reads).then_some(crate::preset::PresetError::Format(2)),
                    };
                    app.open_presets_on(files.iter().map(entry).collect(), None);
                    continue;
                }
                Step::PresetListLoaded {
                    files,
                    loaded,
                    default,
                } => {
                    let entry = |&(name, reads): &(&str, bool)| crate::preset::store::Entry {
                        name: name.to_owned(),
                        unreadable: (!reads).then_some(crate::preset::PresetError::Format(2)),
                    };
                    let state = crate::preset::Preset::of(&app.state().snapshot);
                    app.load_preset_as(loaded, &state);
                    let default = default.map(str::to_owned);
                    app.open_presets_on(files.iter().map(entry).collect(), default);
                    continue;
                }
                Step::PresetListOf(n) => {
                    let entry = |i: usize| crate::preset::store::Entry {
                        name: format!("Preset {i:03}"),
                        unreadable: None,
                    };
                    app.open_presets_on((1..=n).map(entry).collect(), None);
                    continue;
                }
                Step::HelpSwitch(switch) => {
                    use crate::menus::context::{Command, Event};
                    app.update(Message::OpenHelp);
                    if let Some(open) = app.context_menu().current() {
                        let choose = Event::Choose(open.serial, Command::Switch(switch));
                        app.update(Message::ContextMenu(choose));
                    }
                    continue;
                }
                Step::About => {
                    use crate::menus::context::{Command, Event};
                    app.update(Message::OpenHelp);
                    if let Some(open) = app.context_menu().current() {
                        let choose = Event::Choose(open.serial, Command::About);
                        app.update(Message::ContextMenu(choose));
                    }
                    continue;
                }
                Step::RightClick(p) => {
                    let (button, pos, clicks) = (Button::Right, at(p), 1);
                    let press = InputEvent::Press {
                        button,
                        pos,
                        mods,
                        clicks,
                        t_ms,
                    };
                    for event in [press, InputEvent::Release { button, pos, mods }] {
                        app.update(Message::Interaction { event, size });
                    }
                    continue;
                }
                Step::BoxEntry(band, field) => {
                    app.state_mut().hover = Some(Hover::band(band));
                    let event = crate::param_display::Event::Entry { band, field };
                    app.update(Message::ParamDisplay(event));
                    continue;
                }
                Step::BoxPicker(band) => {
                    app.state_mut().hover = Some(Hover::band(band));
                    let event = crate::param_display::Event::Picker { band, size };
                    app.update(Message::ParamDisplay(event));
                    continue;
                }
                Step::OutputPanel => {
                    use crate::hoverpanel::{Event, Which};
                    let at = Instant::now();
                    let which = Which::Output;
                    app.update(Message::HoverPanel(Event::Click { which, at }));
                    let at = at + Duration::from_secs(1);
                    app.update(Message::HoverPanel(Event::Tick { at }));
                    continue;
                }
            };
            for event in events.into_iter().flatten() {
                app.update(Message::Interaction { event, size });
            }
        }
        let event = InputEvent::Leave;
        app.update(Message::Interaction { event, size });
    }
}

/// `default-empty`: fresh instance, default preset, the default window (1312 × 668) at 100 %, mouse outside.
#[must_use]
pub fn default_empty() -> Scene {
    Scene {
        id: "default-empty",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state: SceneState::default(),
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// `range-<n>db-empty`: fresh instance at display range `range`, mouse outside,
/// rendered through the app.
#[must_use]
pub fn range_empty(range: DisplayRange) -> Scene {
    let id = match range {
        DisplayRange::Db3 => "range-3db-empty",
        DisplayRange::Db6 => "range-6db-empty",
        DisplayRange::Db12 => "range-12db-empty",
        DisplayRange::Db30 => "range-30db-empty",
    };
    let mut state = SceneState::default();
    state.snapshot.display_range = range;
    Scene {
        id,
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// A used band slot.
fn band(shape: Shape, slope: f32, freq_hz: f64, gain_db: f64, q: f64) -> BandSlot {
    let params = BandParams {
        shape,
        slope: Slope::DbPerOct(slope),
        freq_hz,
        gain_db,
        q,
        enabled: true,
    };
    let solo = false;
    BandSlot {
        used: true,
        params,
        solo,
    }
}

/// `SET5` (scenes README) at display range `range`: B1 Low Cut 40 Hz 24 dB/oct, B2 Bell
/// 120 Hz +3 dB Q1, B3 Bell 800 Hz −4 dB Q2.5, B4 Bell 3 kHz +2 dB Q1, B5 High Shelf 10 kHz
/// +2 dB Q1.
#[must_use]
pub fn set5_snapshot(range: DisplayRange) -> EqSnapshot {
    let mut snapshot = EqSnapshot {
        display_range: range,
        ..EqSnapshot::default()
    };
    snapshot.bands[..5].copy_from_slice(&[
        band(Shape::LowCut, 24.0, 40.0, 0.0, 1.0),
        band(Shape::Bell, 12.0, 120.0, 3.0, 1.0),
        band(Shape::Bell, 12.0, 800.0, -4.0, 2.5),
        band(Shape::Bell, 12.0, 3000.0, 2.0, 1.0),
        band(Shape::HighShelf, 12.0, 10_000.0, 2.0, 1.0),
    ]);
    snapshot
}

/// The band at 0-based `index`.
fn band_id(index: u8) -> BandId {
    BandId::new(index).unwrap_or_else(|| unreachable!("index {index} < 24"))
}

/// `range-<n>db`: SET5 at display range `range`, B1 selected (as in every measured `range-<n>db`
/// capture), mouse outside, rendered through the app.
#[must_use]
pub fn set5_range(range: DisplayRange) -> Scene {
    let id = match range {
        DisplayRange::Db3 => "range-3db",
        DisplayRange::Db6 => "range-6db",
        DisplayRange::Db12 => "range-12db",
        DisplayRange::Db30 => "range-30db",
    };
    let state = SceneState {
        snapshot: set5_snapshot(range),
        selection: vec![band_id(0)],
        ..SceneState::default()
    };
    Scene {
        id,
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// Where `bell-1k-plus6-selected`'s pointer rests: 60 px below `BELL1`'s dot, at the reference
/// window.
pub const BELL1_SELECTED_AT: Point = Point::new(664.0, 225.0);

/// `bell-1k-plus6-selected` / `-deselected`: `BELL1` (B1 Bell 1 kHz +6 dB Q1), selected with
/// the pointer 60 px below its dot (664, 225), or deselected with the mouse outside; rendered
/// through the app.
#[must_use]
pub fn bell1(selected: bool) -> Scene {
    let snapshot = bell1_snapshot();
    let (id, selection, cursor) = if selected {
        let at = on_default_plot(&Regions::PRODUCT, BELL1_SELECTED_AT, snapshot.display_range);
        ("bell-1k-plus6-selected", vec![band_id(0)], Some(at))
    } else {
        ("bell-1k-plus6-deselected", Vec::new(), None)
    };
    let state = SceneState {
        cursor,
        snapshot,
        selection,
        ..SceneState::default()
    };
    Scene {
        id,
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// `BELL1`: B1 Bell 1 kHz +6 dB Q1 (scenes README).
fn bell1_snapshot() -> EqSnapshot {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[0] = band(Shape::Bell, 12.0, 1000.0, 6.0, 1.0);
    snapshot
}

/// The pointer of the measured `hover-preview-dashed`: 5 kHz, −6.11 dB.
pub const HOVER_PREVIEW_AT: Point = Point::new(891.0, 389.0);

/// A hover scene: `snapshot` with `selection`, the pointer at `cursor`, rendered through the
/// app (the hover comes from the cursor, [`Scene::app`]).
fn hover_scene(
    id: &'static str,
    snapshot: EqSnapshot,
    selection: Vec<BandId>,
    cursor: Point,
) -> Scene {
    let state = SceneState {
        cursor: Some(cursor),
        snapshot,
        selection,
        ..SceneState::default()
    };
    Scene {
        id,
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// `hover-preview` (empty display) and `hover-preview-dashed` (`BELL1` selected), pointer at
/// [`HOVER_PREVIEW_AT`]: the creation preview, solid and dashed.
#[must_use]
pub fn hover_preview(dashed: bool) -> Scene {
    if dashed {
        let selection = vec![band_id(0)];
        hover_scene(
            "hover-preview-dashed",
            bell1_snapshot(),
            selection,
            on_default_plot(&Regions::PRODUCT, HOVER_PREVIEW_AT, fresh_range()),
        )
    } else {
        let empty = EqSnapshot::default();
        let at = on_default_plot(&Regions::PRODUCT, HOVER_PREVIEW_AT, fresh_range());
        hover_scene("hover-preview", empty, Vec::new(), at)
    }
}

/// The pointer of `hover-preview-1k-plus6`: 1 kHz, +6 dB on the empty display, at the reference
/// window.
pub const HOVER_PREVIEW_1K_PLUS6_AT: Point = Point::new(663.0, 165.0);

/// `hover-preview-1k-plus6`: empty display, pointer at 1 kHz / +6 dB (663, 165), as the trial
/// capture.
#[must_use]
pub fn hover_preview_1k_plus6() -> Scene {
    let at = on_default_plot(&Regions::PRODUCT, HOVER_PREVIEW_1K_PLUS6_AT, fresh_range());
    hover_scene(
        "hover-preview-1k-plus6",
        EqSnapshot::default(),
        Vec::new(),
        at,
    )
}

/// The pointer of `hover-preview-far-left`: on the overall curve in column 30, at the reference
/// window.
pub const HOVER_PREVIEW_FAR_LEFT_AT: Point = Point::new(30.0, 276.0);

/// `hover-preview-far-left`: empty display, pointer on the overall curve at x 30 (30, 276): the
/// ghost node.
#[must_use]
pub fn hover_preview_far_left() -> Scene {
    let at = on_default_plot(&Regions::PRODUCT, HOVER_PREVIEW_FAR_LEFT_AT, fresh_range());
    hover_scene(
        "hover-preview-far-left",
        EqSnapshot::default(),
        Vec::new(),
        at,
    )
}

/// The pointer of `bell-1k-hover`: on `BELL1`'s dot, at the reference window.
pub const BELL1_HOVER_AT: Point = Point::new(664.0, 165.0);

/// `bell-1k-hover`: `BELL1` deselected, pointer on its dot (664, 165).
#[must_use]
pub fn bell1_hover() -> Scene {
    let at = on_default_plot(&Regions::PRODUCT, BELL1_HOVER_AT, fresh_range());
    hover_scene("bell-1k-hover", bell1_snapshot(), Vec::new(), at)
}

/// Where `fade-deselect-mid` clicks: the background well below `BELL1`'s curve and more than
/// the hover disc's 100 px from its dot, at the reference window.
pub const FADE_DESELECT_AT: Point = Point::new(250.0, 520.0);

/// The ms after the deselecting click's first frame `fade-deselect-mid` is drawn at: the mark
/// and the selected fill half way through their fade (`graph::fades`).
pub const FADE_DESELECT_MS: u64 = 189;
/// The ms after the pointer reached the dot `fade-hover-fill-mid` is drawn at: the hover fill
/// half way in.
pub const FADE_HOVER_FILL_MS: u64 = 250;
/// The ms after the pointer left the display `fade-idle-mid` is drawn at: half way to the idle
/// form.
pub const FADE_IDLE_MS: u64 = 2800;
/// The ms after the deselecting click's first frame `fade-block-hold` is drawn at: the band
/// controls held, full (`panel::fade`).
pub const FADE_BLOCK_HOLD_MS: u64 = 300;
/// The ms after the deselecting click's first frame `fade-block-mid` is drawn at: the band
/// controls half way through their fade out.
pub const FADE_BLOCK_MID_MS: u64 = 615;

/// `fade-deselect-mid`, `fade-hover-fill-mid`, `fade-idle-mid`: `BELL1` caught half way through
/// its deselect (selected, then a background click at [`FADE_DESELECT_AT`]), its hover fill's
/// arrival (the pointer on its dot, unselected) and its selected dot's pointer-away fade;
/// `fade-block-hold`, `fade-block-mid`: the same click's band controls held
/// ([`FADE_BLOCK_HOLD_MS`]) and half way out ([`FADE_BLOCK_MID_MS`]).
#[must_use]
pub fn fade_scenes() -> [Scene; 5] {
    let range = bell1_snapshot().display_range;
    let click = on_default_plot(&Regions::PRODUCT, FADE_DESELECT_AT, range);
    let dot = on_default_plot(&Regions::PRODUCT, BELL1_HOVER_AT, fresh_range());
    let scene = |id, selection: Vec<BandId>, cursor, fade| Scene {
        id,
        size: PRODUCT_SIZE,
        scale: 1.0,
        state: SceneState {
            cursor,
            snapshot: bell1_snapshot(),
            selection,
            fade: Some(fade),
            ..SceneState::default()
        },
        demo: None,
        regions: &Regions::PRODUCT,
    };
    let (ms, at) = (FADE_DESELECT_MS, click);
    [
        scene(
            "fade-deselect-mid",
            vec![band_id(0)],
            Some(click),
            Fade::Click { at, ms },
        ),
        scene(
            "fade-hover-fill-mid",
            Vec::new(),
            Some(dot),
            Fade::Frames {
                ms: FADE_HOVER_FILL_MS,
            },
        ),
        scene(
            "fade-idle-mid",
            vec![band_id(0)],
            None,
            Fade::Leave { ms: FADE_IDLE_MS },
        ),
        scene(
            "fade-block-hold",
            vec![band_id(0)],
            Some(click),
            Fade::Click {
                at,
                ms: FADE_BLOCK_HOLD_MS,
            },
        ),
        scene(
            "fade-block-mid",
            vec![band_id(0)],
            Some(click),
            Fade::Click {
                at,
                ms: FADE_BLOCK_MID_MS,
            },
        ),
    ]
}

/// The deselecting background click of [`fade_ink_scenes`]' blocks (a fixture on the 1187 × 712
/// plot, [`on_default_plot`]): high on the right, clear of every band's curve and fill.
pub const FADE_INK_CLICK_AT: Point = Point::new(1000.0, 100.0);
/// The ms after the deselecting click's first frame `fade-block-curve-quarter` is drawn at: the
/// band controls a quarter in (t 0.25).
pub const FADE_BLOCK_QUARTER_MS: u64 = 665;
/// The 60 fps frames after the opening click the `fade-*-panel-mid` drawers are drawn at: α 0.5
/// (the analyzer's α rises 1/11 a frame, the output's 1/10: `hoverpanel::machine`).
pub const DRAWER_MID_FRAMES: (f64, f64) = (5.5, 5.0);

/// The mid-fade scenes of the ink on the pads (each also drawn light, `catch_up::LIGHT_IDS`):
/// - `fade-block-dyn-mid`: `panel-dyn-moving`'s dynamic Bell (band 2: Auto on, Input and Band
///   chosen, the switch engaged) deselected by a background click, at [`FADE_BLOCK_MID_MS`];
/// - `fade-block-multi-mid`: `BELL1` and a Bell at 4 kHz, −4 dB, Q 1.5 both selected (the
///   several-bands mark), deselected, at [`FADE_BLOCK_MID_MS`];
/// - `fade-block-curve-mid`, `fade-block-curve-quarter`: `BELL1` and a Low Shelf at 700 Hz,
///   −20 dB, Q 0.7, band 1 selected: the summed curve runs through the number; deselected, at
///   t 0.5 and t 0.25 ([`FADE_BLOCK_QUARTER_MS`]): where a bright curve crosses solid ink;
/// - `fade-analyzer-panel-mid`: `analyzer-panel-open` (Pre and Post on) at α 0.5;
/// - `fade-output-panel-mid`: the output drawer, gain +36 dB, Phase invert and Auto gain on
///   (`output-panel-gain-max`, `output-panel-toggles-on`), Depth 150 % (the slider's head on its
///   fill), at α 0.5.
#[must_use]
pub fn fade_ink_scenes() -> Vec<Scene> {
    use crate::hoverpanel::Which;
    let block = |id, mut scene: Scene, ms| {
        let range = scene.state.snapshot.display_range;
        let at = on_default_plot(&Regions::PRODUCT, FADE_INK_CLICK_AT, range);
        scene.id = id;
        scene.state.cursor = Some(at);
        scene.state.fade = Some(Fade::Click { at, ms });
        scene
    };
    let with = |second: BandSlot, selection: Vec<BandId>| {
        let mut snapshot = bell1_snapshot();
        snapshot.bands[1] = second;
        Scene {
            id: "",
            size: PRODUCT_SIZE,
            scale: 1.0,
            state: SceneState {
                snapshot,
                selection,
                ..SceneState::default()
            },
            demo: None,
            regions: &Regions::PRODUCT,
        }
    };
    let multi = with(
        band(Shape::Bell, 12.0, 4000.0, -4.0, 1.5),
        vec![band_id(0), band_id(1)],
    );
    let curve = || {
        with(
            band(Shape::LowShelf, 12.0, 700.0, -20.0, 0.7),
            vec![band_id(0)],
        )
    };
    let drawer = |id, mut scene: Scene, which, frames| {
        scene.id = id;
        scene.state.steps.clear();
        scene.state.drawer = Some((which, frames));
        scene
    };
    let mut output = catch_up::output_panel_toggles_on();
    output.state.snapshot.output.gain_db = crate::backend::params::OUTPUT_GAIN_MAX_DB;
    output.state.snapshot.output.gain_scale = 1.5;
    let (analyzer_frames, output_frames) = DRAWER_MID_FRAMES;
    let mid = FADE_BLOCK_MID_MS;
    vec![
        block(
            "fade-block-dyn-mid",
            panel_dyn::scene("panel-dyn-moving"),
            mid,
        ),
        block("fade-block-multi-mid", multi, mid),
        block("fade-block-curve-mid", curve(), mid),
        block("fade-block-curve-quarter", curve(), FADE_BLOCK_QUARTER_MS),
        drawer(
            "fade-analyzer-panel-mid",
            analyzer_panel_open(),
            Which::Analyzer,
            analyzer_frames,
        ),
        drawer(
            "fade-output-panel-mid",
            output,
            Which::Output,
            output_frames,
        ),
    ]
}

/// A display fixture `p` (a point measured on a plot at the 1187 × 712 window) on
/// `regions`' plot: `p` moved down by the plot's top row, 0 in both layouts today. The fixture
/// constants stay the measured window points (`tests/layout_literals.rs` pins four of them).
#[must_use]
pub fn on_plot(regions: &Regions, p: Point) -> Point {
    Point::new(p.x, p.y + regions.plot_top as f32)
}

/// A display fixture `p` (a point measured on a plot at the 1187 × 712 window, as [`on_plot`]
/// takes it) re-stated on `regions`' plot in a `window` window through the layout: the frequency
/// the pointer map reads at its column and the display dB at its row (at `range`), found again on
/// the `window` layout. The point keeps its frequency and level, so a scene at
/// [`PRODUCT_SIZE`] shows the state its fixture shows at [`REFERENCE_SIZE`] (in a
/// [`REFERENCE_SIZE`] window it is [`on_plot`]'s point).
#[must_use]
pub fn on_plot_in(regions: &'static Regions, p: Point, range: DisplayRange, window: Size) -> Point {
    use crate::graph::layout::{FreqView, Layout};
    let at = on_plot(regions, p);
    let full = FreqView::full();
    let from = Layout::new(REFERENCE_SIZE, regions, range, full);
    let to = Layout::new(window, regions, range, full);
    let hz = from.freq_of_pointer(f64::from(at.x));
    let db = from.db_of_y(f64::from(at.y));
    Point::new(to.pointer_x_of_freq(hz) as f32, to.y_of_db(db) as f32)
}

/// [`on_plot_in`] in the product's default window ([`PRODUCT_SIZE`]).
#[must_use]
pub fn on_default_plot(regions: &'static Regions, p: Point, range: DisplayRange) -> Point {
    on_plot_in(regions, p, range, PRODUCT_SIZE)
}

/// The display range of a fresh instance (the range the fixtures without a snapshot of their own
/// are re-stated at).
fn fresh_range() -> DisplayRange {
    EqSnapshot::default().display_range
}

/// The pixel under `slot`'s node centre in a `size` window on `regions` (where a capture's
/// pointer rests "on the dot").
fn on_dot_in(slot: &BandSlot, range: DisplayRange, regions: &'static Regions, size: Size) -> Point {
    use crate::graph::{geometry, layout};
    let full = layout::FreqView::full();
    let window = layout::Layout::new(size, regions, range, full);
    let p = geometry::node_pos(&slot.params, &window);
    Point::new(p.x.round() as f32, p.y.round() as f32)
}

/// `hp-48db-80hz`: B1 Low Cut 80 Hz 48 dB/oct Q1, selected, pointer
/// on the dot: the cut box "80.000 Hz / Q: 1.000 / 48 dB/oct" above the node
/// (as measured).
#[must_use]
pub fn hp_48db_80hz() -> Scene {
    hp_48db_80hz_in(PRODUCT_SIZE)
}

/// [`hp_48db_80hz`] in a `window` window, the pointer on the dot there (its token test reads
/// points at [`REFERENCE_SIZE`]).
#[must_use]
pub fn hp_48db_80hz_in(window: Size) -> Scene {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[0] = band(Shape::LowCut, 48.0, 80.0, 0.0, 1.0);
    let range = snapshot.display_range;
    let at = on_dot_in(&snapshot.bands[0], range, &Regions::PRODUCT, window);
    Scene {
        size: window,
        ..hover_scene("hp-48db-80hz", snapshot, vec![band_id(0)], at)
    }
}

/// `paramdisplay-below`: `SET5` at 12 dB with B2 and B4
/// selected, pointer on B3's dot (800 Hz −4 dB): B3's box below the node, its tint on top
/// (as measured).
#[must_use]
pub fn paramdisplay_below() -> Scene {
    paramdisplay_below_in(PRODUCT_SIZE)
}

/// [`paramdisplay_below`] in a `window` window, the pointer on B3's dot there (its fill test reads
/// points at [`REFERENCE_SIZE`]).
#[must_use]
pub fn paramdisplay_below_in(window: Size) -> Scene {
    let snapshot = set5_snapshot(DisplayRange::Db12);
    let b3 = &snapshot.bands[2];
    let at = on_dot_in(b3, DisplayRange::Db12, &Regions::PRODUCT, window);
    let selection = vec![band_id(1), band_id(3)];
    Scene {
        size: window,
        ..hover_scene("paramdisplay-below", snapshot, selection, at)
    }
}

/// Where the measured 25 kHz double-click pressed: 25 kHz (x 664.2 + 324.1·log10(25), the
/// INDEX row's formula) on the 0 dB row.
pub const CREATE_25K_MID: Point = Point::new(1117.0, 277.0);

/// `paramdisplay-clamped-right`: a fresh instance, a High Cut created
/// by a double-click at [`CREATE_25K_MID`] (selected, panel up), the pointer still on its dot:
/// the box clamped to its last column W − 61 (1251), no pointer.
#[must_use]
pub fn paramdisplay_clamped_right() -> Scene {
    let at = on_default_plot(&Regions::PRODUCT, CREATE_25K_MID, fresh_range());
    let state = SceneState {
        cursor: Some(at),
        steps: vec![Step::DoubleClick(at)],
        ..SceneState::default()
    };
    Scene {
        id: "paramdisplay-clamped-right",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// Q of the `cut-raised-q` Low Cut: a plain 60 px drag up from Q 1 at the 12 dB range (the
/// measured `create-drag-25k`), which puts its node 3.24 dB above 0 dB, over its curve.
pub const CUT_RAISED_Q: f64 = 1.49;

/// `cut-raised-q`: B1 Low Cut 100 Hz 12 dB/oct Q 1.49, selected, mouse outside; rendered
/// through the app. Its node sits above 0 dB and its stem runs down to its curve.
#[must_use]
pub fn cut_raised_q() -> Scene {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[0] = band(Shape::LowCut, 12.0, 100.0, 0.0, CUT_RAISED_Q);
    let state = SceneState {
        snapshot,
        selection: vec![band_id(0)],
        ..SceneState::default()
    };
    Scene {
        id: "cut-raised-q",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// A single-band scene (scenes README "Single bands, one per shape"): `slot` as B1, selected,
/// at the default 12 dB range, mouse outside; rendered through the app.
fn single_band(id: &'static str, slot: BandSlot) -> Scene {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[0] = slot;
    let state = SceneState {
        snapshot,
        selection: vec![band_id(0)],
        ..SceneState::default()
    };
    Scene {
        id,
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// The shape scenes, each B1 selected:
/// `notch-3k` Notch 3 kHz Q1, `bandpass-1k` Band Pass 1 kHz Q1, `tiltshelf-1k-plus3` Tilt Shelf
/// 1 kHz +3 dB Q1, `flattilt-1k-plus3` Even Tilt 1 kHz +3 dB, `allpass-1k` All Pass 1 kHz Q1,
/// all 12 dB/oct as their measured panels show (the Even Tilt's greyed).
#[must_use]
pub fn shape_scenes() -> [Scene; 5] {
    [
        ("notch-3k", Shape::Notch, 3000.0, 0.0),
        ("bandpass-1k", Shape::BandPass, 1000.0, 0.0),
        ("tiltshelf-1k-plus3", Shape::TiltShelf, 1000.0, 3.0),
        ("flattilt-1k-plus3", Shape::FlatTilt, 1000.0, 3.0),
        ("allpass-1k", Shape::AllPass, 1000.0, 0.0),
    ]
    .map(|(id, shape, freq, gain)| single_band(id, band(shape, 12.0, freq, gain, 1.0)))
}

/// `panel-bell-1k`: `BELL1` (B1 Bell 1 kHz +6 dB Q1) selected, mouse outside: the band panel
/// under the node (the same panel a 0 dB Bell shows).
#[must_use]
pub fn panel_bell_1k() -> Scene {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[0] = band(Shape::Bell, 12.0, 1000.0, 6.0, 1.0);
    let state = SceneState {
        snapshot,
        selection: vec![band_id(0)],
        ..SceneState::default()
    };
    Scene {
        id: "panel-bell-1k",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// `panel-link-on`: [`panel_bell_1k`] with Proportional Q switched on by a click on its link
/// well: the well drawn engaged.
#[must_use]
pub fn panel_link_on() -> Scene {
    let mut scene = panel_bell_1k();
    let link = crate::panel::PanelButton::ProportionalQ;
    scene.id = "panel-link-on";
    scene.state.steps = vec![Step::PanelButton(link)];
    scene
}

/// `band-bypassed`: `SET5` at the default 12 dB range with B2 bypassed (Alt+clicked) and
/// selected, mouse outside; rendered through the app.
#[must_use]
pub fn band_bypassed() -> Scene {
    let mut snapshot = set5_snapshot(DisplayRange::Db12);
    snapshot.bands[1].params.enabled = false;
    let state = SceneState {
        snapshot,
        selection: vec![band_id(1)],
        ..SceneState::default()
    };
    Scene {
        id: "band-bypassed",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// `band-bypassed-1k` and `band-bypass-restored`: the
/// measured state — one Bell
/// 1 kHz 0 dB Q1 12 dB/oct, selected (panel at P 444), Alt+clicked once (bypassed) or twice
/// (restored), mouse outside.
#[must_use]
pub fn bypass_pair() -> [Scene; 2] {
    let on = single_band(
        "band-bypass-restored",
        band(Shape::Bell, 12.0, 1000.0, 0.0, 1.0),
    );
    let mut off = on.clone();
    off.id = "band-bypassed-1k";
    off.state.snapshot.bands[0].params.enabled = false;
    [off, on]
}

/// `hp-12db-100hz-bypassed` (the "selected, bypassed" state):
/// B1 Low Cut 100 Hz 12 dB/oct at the default Q, selected and bypassed, at
/// the default 12 dB range, mouse outside. A bypassed band's curve is drawn at 0 dB, so a bell,
/// shelf or notch has no area left; a cut keeps its area down to the plot's bottom, which the
/// selected-and-bypassed fill (`FILL_BYPASSED`) covers.
#[must_use]
pub fn hp_12db_100hz_bypassed() -> Scene {
    let mut slot = band(
        Shape::LowCut,
        12.0,
        100.0,
        0.0,
        sauceeq_dsp::units::q::Q_DEFAULT,
    );
    slot.params.enabled = false;
    single_band("hp-12db-100hz-bypassed", slot)
}

/// `panel-multi-two`: `SET5` at the 12 dB range, B2 120 Hz clicked then B4 3 kHz Ctrl+clicked,
/// mouse outside: the multi-selection panel ("#", accent colour, B2's values).
#[must_use]
pub fn panel_multi_two() -> Scene {
    let state = SceneState {
        snapshot: set5_snapshot(DisplayRange::Db12),
        selection: vec![band_id(1), band_id(3)],
        ..SceneState::default()
    };
    Scene {
        id: "panel-multi-two",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// `analyzer-pink`: `SET5` at the 12 dB range, nothing selected, mouse outside, with
/// [`AnalyzerFeed::Pink`] in the analyzer (fresh-instance Pre + Post on, 90 dB range): the pre
/// area and the post line of the EQ'd noise under the curves.
/// It is a SauceEQ-only check: the measured `analyzer-pre-post` is real pink
/// noise with the tilt/ballistics this scene does not have.
#[must_use]
pub fn analyzer_pink() -> Scene {
    let state = SceneState {
        snapshot: set5_snapshot(DisplayRange::Db12),
        analyzer: AnalyzerFeed::Pink,
        ..SceneState::default()
    };
    Scene {
        id: "analyzer-pink",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// The three source forms of the spectrum, each
/// as its folder's `README.md` gives it: `SET5`, the [`AnalyzerFeed::Pink`] feed, the source on
/// `pre` / `post`, the default range; dark, Two-tone. `analyzer-pre-post` holds
/// [`analyzer_pink`]'s state (the fresh instance's Pre + Post) under the form's own name.
#[must_use]
pub fn analyzer_form(pre: bool, post: bool) -> Scene {
    let mut scene = analyzer_pink();
    scene.state.snapshot.analyzer.pre = pre;
    scene.state.snapshot.analyzer.post = post;
    scene.id = match (pre, post) {
        (true, false) => "analyzer-pre-only",
        (false, true) => "analyzer-post-only",
        _ => "analyzer-pre-post",
    };
    scene
}

/// `analyzer-style-two-tone`, `-prism`, `-heat`: [`analyzer_form`]'s Pre+Post scene with the
/// spectrum's colour style set in the scene's settings; dark. Grey, the default, is
/// `analyzer-pre-post`.
#[must_use]
pub fn analyzer_style(style: crate::graph::draw::analyzer::AnalyzerStyle) -> Scene {
    use crate::graph::draw::analyzer::AnalyzerStyle;
    let mut scene = analyzer_form(true, true);
    scene.state.analyzer_style = style;
    scene.id = match style {
        AnalyzerStyle::TwoTone => "analyzer-style-two-tone",
        AnalyzerStyle::Prism => "analyzer-style-prism",
        AnalyzerStyle::Heat => "analyzer-style-heat",
        AnalyzerStyle::Grey => "analyzer-pre-post",
    };
    scene
}

/// Where the undo scenes double-click: the 1 kHz column on the 0 dB line, on the overall curve
/// (as measured).
pub const CREATE_1K_MID: Point = Point::new(664.0, 277.0);

/// `bar-undo-available` and, with `undone`, `bar-redo-available`: a fresh
/// instance, a Bell created by a double-click at [`CREATE_1K_MID`] (selected, its panel up),
/// mouse outside: Undo and "Copy" lit, Redo dim, the preset name dimmed
/// (as measured). Undone, one Undo click back to the start: Undo dim, Redo
/// and "Copy" lit, the name normal, the display empty.
#[must_use]
pub fn bar_undo(undone: bool) -> Scene {
    let at = on_default_plot(&Regions::PRODUCT, CREATE_1K_MID, fresh_range());
    let mut steps = vec![Step::DoubleClick(at)];
    let id = if undone {
        steps.push(Step::Undo);
        "bar-redo-available"
    } else {
        "bar-undo-available"
    };
    let state = SceneState {
        steps,
        ..SceneState::default()
    };
    Scene {
        id,
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// The point of the measured single click that created the Low Cut B2.
pub const SINGLE_CLICK_AT: Point = Point::new(487.0, 628.0);

/// `create-single-click-unselected`: B1 Bell
/// 1 kHz 0 dB Q1 and B2, the band a single click at [`SINGLE_CLICK_AT`] creates (Low Cut
/// 846.21 Hz Q1 12 dB/oct, as measured), nothing selected, the mouse
/// outside (the capture's pointer is still on B2's curve): no ring, no panel, the warm fill. B2
/// comes from the creation code at the 1187 × 712 window, where the click was measured, so the
/// scene is the state the click leaves (the smoke test of a single click checks the same through
/// the app there); at the default window the same click — the same frequency and level,
/// [`on_default_plot`] — creates the same band, which an `f32` pointer would round in its
/// seventh digit.
#[must_use]
pub fn create_single_click_unselected() -> Scene {
    use crate::graph::{geometry, interaction::create, layout};
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[0] = band(Shape::Bell, 12.0, 1000.0, 0.0, 1.0);
    let view = layout::FreqView::full();
    let regions = &Regions::PRODUCT;
    let window = layout::Layout::new(REFERENCE_SIZE, regions, snapshot.display_range, view);
    let click = on_plot(regions, SINGLE_CLICK_AT);
    let (x, y) = (click.x, click.y);
    let at = geometry::Point::new(f64::from(x), f64::from(y));
    let params = create::on_background(&window, at);
    let solo = false;
    snapshot.bands[1] = BandSlot {
        used: true,
        params,
        solo,
    };
    let state = SceneState {
        snapshot,
        ..SceneState::default()
    };
    Scene {
        id: "create-single-click-unselected",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// The press point and the held pointer of the measured lasso drag (border
/// x 591 / 860, y 89 / 353; the driver's held drag, 600 Hz +10 dB → 4 kHz −4 dB).
pub const LASSO_FROM: Point = Point::new(592.0, 90.0);
/// See [`LASSO_FROM`].
pub const LASSO_TO: Point = Point::new(859.0, 352.0);

/// `lasso-two-bands-held`: B1 Bell 1 kHz 0 dB Q1 and B2
/// Bell 3 kHz +6 dB Q1 (the measured set), nothing selected, then a background press at
/// [`LASSO_FROM`] dragged to [`LASSO_TO`] and held: the
/// rectangle drawn, both dots inside selected live, the panel for B2 (the band that entered last),
/// no band at the press point. The pointer stays at [`LASSO_TO`].
#[must_use]
pub fn lasso_two_bands_held() -> Scene {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[0] = band(Shape::Bell, 12.0, 1000.0, 0.0, 1.0);
    snapshot.bands[1] = band(Shape::Bell, 12.0, 3000.0, 6.0, 1.0);
    let range = snapshot.display_range;
    let [from, to] = [LASSO_FROM, LASSO_TO].map(|p| on_default_plot(&Regions::PRODUCT, p, range));
    let state = SceneState {
        cursor: Some(to),
        snapshot,
        steps: vec![Step::HeldDrag { from, to }],
        ..SceneState::default()
    };
    Scene {
        id: "lasso-two-bands-held",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// A menu scene: B1 `shape` at 1 kHz 0 dB Q1 12 dB/oct, selected (its panel at
/// P 444, as in the trial captures), `button` clicked, mouse outside.
fn menu_scene(id: &'static str, shape: Shape, button: crate::panel::PanelButton) -> Scene {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[0] = band(shape, 12.0, 1000.0, 0.0, 1.0);
    let state = SceneState {
        snapshot,
        selection: vec![band_id(0)],
        steps: vec![Step::PanelButton(button)],
        ..SceneState::default()
    };
    Scene {
        id,
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// `shape-menu-open`, `slope-menu-open-bell` and `slope-menu-open-lowcut`:
/// the shape menu of a fresh Bell at 1 kHz,
/// the slope menu of that Bell
/// and of a Low Cut at 1 kHz, each with 12 dB/oct current.
#[must_use]
pub fn menu_scenes() -> [Scene; 3] {
    use crate::panel::PanelButton::{Shape as ShapeButton, Slope as SlopeText};
    [
        menu_scene("shape-menu-open", Shape::Bell, ShapeButton),
        menu_scene("slope-menu-open-bell", Shape::Bell, SlopeText),
        menu_scene("slope-menu-open-lowcut", Shape::LowCut, SlopeText),
    ]
}

/// The pointer on the "12 dB/oct" row of the 1 kHz Low Cut's slope menu `scene` has open (the
/// menu's row of 12 dB/oct, two rows above its last), in the column of the driver's slope-text
/// clicks: 45 columns into the menu's outline and 9 rows into the row's interior, from the menu's
/// own place on the scene's layout (today's (487, 560): the outline
/// from x 442, the row's interior from y 551 at P 444, top border row 555).
#[must_use]
pub fn slope_row_12_at(scene: &Scene) -> Point {
    let app = scene.app();
    let m = crate::menus::Model::of(app.state(), scene.regions, app.menus()).expect("menu open");
    let place = m.place(scene.size).expect("the panel fits");
    let twelve = crate::menus::Item::Slope(Slope::DbPerOct(12.0));
    let row = (m.rows.iter().position(|r| r.item == twelve)).expect("a 12 dB/oct row");
    let (x, y) = (
        place.frame.outline.0 + 45.0,
        place.frame.row(row).dy.0 + 9.0,
    );
    place.origin + iced::Vector::new(x, y)
}

/// `slope-menu-hover-12`: a measured state — a cut band's slope menu
/// with 18 dB/oct current and the pointer on the "12 dB/oct" row, button up. Here B1 Low Cut
/// 1 kHz Q1 18 dB/oct, selected, slope text clicked, pointer at [`slope_row_12_at`]; no slope
/// tooltip.
#[must_use]
pub fn slope_menu_hover_12() -> Scene {
    use crate::panel::PanelButton::Slope as SlopeText;
    let mut scene = menu_scene("slope-menu-hover-12", Shape::LowCut, SlopeText);
    scene.state.snapshot.bands[0] = band(Shape::LowCut, 18.0, 1000.0, 0.0, 1.0);
    scene.state.cursor = Some(slope_row_12_at(&scene));
    scene
}

/// `slope-menu-open-fractional`: the slope menu of a Low Cut at 1 kHz at 21.7 dB/oct, a slope
/// between two rows (as a drag's release, a wheel nudge or a typed `21.7` leaves it): no row
/// current, every row its own text, the tab at rest between the 18 and the 24 rows, 3.7 / 6 of
/// the pitch above the 18 row's centre; mouse outside.
#[must_use]
pub fn slope_menu_open_fractional() -> Scene {
    use crate::panel::PanelButton::Slope as SlopeText;
    let mut scene = menu_scene("slope-menu-open-fractional", Shape::LowCut, SlopeText);
    scene.state.snapshot.bands[0] = band(Shape::LowCut, 21.7, 1000.0, 0.0, 1.0);
    scene
}

/// The range button's centre the capture driver clicked (LM §2: `lib.sh` `range()`, (1119, 54)).
pub const RANGE_BUTTON_AT: Point = Point::new(1119.0, 54.0);
/// The "6 dB" row's point of capture session 3's Q1 (LM §12: (1125, 94)).
pub const RANGE_ROW_6DB_AT: Point = Point::new(1125.0, 94.0);
/// [`RANGE_BUTTON_AT`] into the range button from its top-left corner: the button then stood at
/// (1097, 69) in the 1187 × 712 window and the point at (1119, 54 + 25 plot rows).
pub const RANGE_BUTTON_IN: Vector = Vector::new(22.0, 10.0);
/// [`RANGE_ROW_6DB_AT`] into the "6 dB" row's item rect from its top-left corner: the row then
/// stood at (1062, 109) in the 1187 × 712 window and the point at (1125, 94 + 25 plot rows).
pub const RANGE_ROW_6DB_IN: Vector = Vector::new(63.0, 10.0);

/// [`RANGE_BUTTON_AT`] in a `window` window: [`RANGE_BUTTON_IN`] into the range button.
#[must_use]
pub fn range_button_at(window: Size) -> Point {
    crate::menus::range::button(window, &Regions::PRODUCT).position() + RANGE_BUTTON_IN
}

/// [`RANGE_ROW_6DB_AT`] in a `window` window: [`RANGE_ROW_6DB_IN`] into the open range list's
/// "6 dB" row (`menus::range::Place`).
#[must_use]
pub fn range_row_6db_at(window: Size) -> Point {
    let place = crate::menus::range::Place::new(window, &Regions::PRODUCT);
    let six = DisplayRange::ALL
        .iter()
        .position(|&r| r == DisplayRange::Db6);
    let row = six.and_then(|i| place.rows().nth(i));
    row.map_or(Point::ORIGIN, |r| r.position() + RANGE_ROW_6DB_IN)
}

/// `range-dropdown-open-empty` and `range-dropdown-hover-6db`:
/// a fresh instance at 12 dB with the range drop-down open, the pointer on the
/// button or on the "6 dB" row (not captured yet).
#[must_use]
pub fn range_dropdown_scenes() -> [Scene; 2] {
    let scene = |id, cursor| Scene {
        id,
        size: PRODUCT_SIZE,
        scale: 1.0,
        state: SceneState {
            cursor: Some(cursor),
            steps: vec![Step::RangeButton],
            ..SceneState::default()
        },
        demo: None,
        regions: &Regions::PRODUCT,
    };
    [
        scene("range-dropdown-open-empty", range_button_at(PRODUCT_SIZE)),
        scene("range-dropdown-hover-6db", range_row_6db_at(PRODUCT_SIZE)),
    ]
}

/// `solo-bell-1k`: [`solo_bell_1k_snapshot`] with B1's Solo
/// on, B1 selected, the default 12 dB range and window, mouse outside. The
/// solo picture's look is SauceEQ's own, kept as a regression image.
#[must_use]
pub fn solo_bell_1k() -> Scene {
    let state = SceneState {
        snapshot: solo_bell_1k_snapshot(true),
        selection: vec![band_id(0)],
        ..SceneState::default()
    };
    Scene {
        id: "solo-bell-1k",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// `solo-bell-1k`'s bands: B1 Bell 1 kHz +6 dB Q1 with Solo `solo`, B2 Bell 200 Hz −4 dB Q1 and
/// B3 High Shelf 8 kHz +3 dB Q1 not soloed, 12 dB/oct, at the default range.
#[must_use]
pub fn solo_bell_1k_snapshot(solo: bool) -> EqSnapshot {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[..3].copy_from_slice(&[
        BandSlot {
            solo,
            ..band(Shape::Bell, 12.0, 1000.0, 6.0, 1.0)
        },
        band(Shape::Bell, 12.0, 200.0, -4.0, 1.0),
        band(Shape::HighShelf, 12.0, 8000.0, 3.0, 1.0),
    ]);
    snapshot
}

/// `bypassed-set5`: the bands of `curve-set5` ([`set5_snapshot`]) at
/// the default range, nothing selected, mouse outside, with the plug-in **bypassed**: the display
/// dimmed. How dark is SauceEQ's own look, kept as a regression image.
#[must_use]
pub fn bypassed_set5() -> Scene {
    let mut snapshot = set5_snapshot(EqSnapshot::default().display_range);
    snapshot.output.bypass = true;
    let state = SceneState {
        snapshot,
        ..SceneState::default()
    };
    Scene {
        id: "bypassed-set5",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// Where `zoom-1k-150`'s drag presses the frequency scale: the label strip's row at x 664 (the
/// measured press; a pointer trace pressed the strip at y 678).
pub const ZOOM_1K_PRESS: Point = Point::new(664.0, 678.0);

/// `zoom-1k-150`: B1 Bell 1 kHz +6 dB Q1 (`BELL1`), nothing
/// selected, the default window after a drag on the frequency scale pressed at
/// [`ZOOM_1K_PRESS`], 150 px up and released, mouse outside: ×2.83 about the 1 kHz line (the press
/// is 0.24 px from it); at 1187 × 712, 1 kHz at x 664.4, labels `300 400 500 600 700 800 900 1k 2k`
/// (as measured). The look is SauceEQ's own; the function is the label set and
/// the 1 kHz column, asserted in `zoom_1k_150_labels_and_the_1k_column`.
#[must_use]
pub fn zoom_1k_150() -> Scene {
    zoom_1k_150_in(PRODUCT_SIZE)
}

/// [`ZOOM_1K_PRESS`] in a `window` window: its frequency (the pointer map, [`on_plot_in`]) on
/// the label strip's row as far below the strip's top as at the 1187 × 712 window.
#[must_use]
pub fn zoom_1k_press_in(window: Size) -> Point {
    use crate::graph::layout::{FreqView, Layout};
    let regions = &Regions::PRODUCT;
    let (range, full) = (fresh_range(), FreqView::full());
    let strip_top = |size| Layout::new(size, regions, range, full).label_strip().y;
    let below = on_plot(regions, ZOOM_1K_PRESS).y - strip_top(REFERENCE_SIZE);
    let x = on_plot_in(regions, ZOOM_1K_PRESS, range, window).x;
    Point::new(x, strip_top(window) + below)
}

/// [`zoom_1k_150`] in a `window` window (its test reads the measured view at
/// [`REFERENCE_SIZE`]).
#[must_use]
pub fn zoom_1k_150_in(window: Size) -> Scene {
    let from = zoom_1k_press_in(window);
    let to = Point::new(from.x, from.y - 150.0);
    let state = SceneState {
        snapshot: bell1_snapshot(),
        steps: vec![Step::Drag { from, to }],
        ..SceneState::default()
    };
    Scene {
        id: "zoom-1k-150",
        size: window,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// Where `help-menu-open`'s pointer pressed "Help": this far into the "Help" item's box from its
/// top-left corner (the fixture is stated through the product's bar: the
/// point the scene has always used, (1169, 12) at the default window).
pub const HELP_IN_ITEM: Vector = Vector::new(9.0, 5.0);

/// The point `offset` into the box of `regions`' bar item showing `content`, in a `window` window
/// (the item found by content).
#[must_use]
pub fn in_item(
    regions: &Regions,
    content: crate::bar::layout::Content,
    offset: Vector,
    window: Size,
) -> Point {
    let item = regions.bar.items.iter().find(|i| i.content == content);
    let item = item.expect("a bar item showing this content");
    item.rect(window).position() + offset
}

/// `help-menu-open`: a fresh instance, the
/// creation previews switched off through the Help menu, then the menu opened again by a press on
/// "Help", the pointer still there: its four wells, eight rows (`Hints`; the four switches with the
/// previews' row unchecked; `Window size ▸` and `Analyzer colours ▸`; `About SauceEQ`), the item
/// drawn pressed. The look is SauceEQ's own; it is
/// not compared.
#[must_use]
pub fn help_menu_open() -> Scene {
    use crate::backend::DisplaySwitch;
    let state = SceneState {
        cursor: Some(in_item(
            &Regions::PRODUCT,
            crate::bar::layout::HELP,
            HELP_IN_ITEM,
            PRODUCT_SIZE,
        )),
        steps: vec![Step::HelpSwitch(DisplaySwitch::Previews), Step::HelpButton],
        ..SceneState::default()
    };
    Scene {
        id: "help-menu-open",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// Where `context-menu-greyed`'s right press opened the background menu: plot ground below the
/// curve, clear of every dot.
pub const GREYED_MENU_AT: Point = Point::new(300.0, 420.0);

/// [`GREYED_MENU_AT`] (a window point at 1187 × 712, 395 rows into the plot) on the product's
/// default window: its frequency and level re-found there ([`on_default_plot`]).
#[must_use]
pub fn greyed_menu_at() -> Point {
    let regions = &Regions::PRODUCT;
    let on_reference_plot = GREYED_MENU_AT - Vector::new(0.0, regions.plot_top as f32);
    on_default_plot(regions, on_reference_plot, fresh_range())
}

/// `context-menu-greyed` (item 0): B1 Bell
/// 1 kHz +6 dB Q1 unselected, a right press on the plot ground: the background menu open with its
/// rows enabled and "Paste" greyed (nothing copied), the pointer at the press.
#[must_use]
pub fn context_menu_greyed() -> Scene {
    let state = SceneState {
        cursor: Some(greyed_menu_at()),
        snapshot: bell1_snapshot(),
        steps: vec![Step::RightClick(greyed_menu_at())],
        ..SceneState::default()
    };
    Scene {
        id: "context-menu-greyed",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// The size list's own sample screen: 2560 × 1440 usable, so the steps past 200 % are greyed at
/// 1187 × 712 (the list tests play it at that window).
pub const LIST_MONITOR: crate::window::PhysicalSize = crate::window::PhysicalSize {
    width: 2560.0,
    height: 1440.0,
};

/// The monitor the size list scenes play at the product's default window: 2880 × 1800 usable, so
/// at 1312 × 668 the scaling list shows the state [`LIST_MONITOR`] gives at 1187 × 712 — 200 %
/// fits (2624 × 1336), the steps past it are greyed (225 %: 2952 > 2880). On [`LIST_MONITOR`]
/// 200 % would grey as well (2624 > 2560).
pub const DEFAULT_LIST_MONITOR: crate::window::PhysicalSize = crate::window::PhysicalSize {
    width: 2880.0,
    height: 1800.0,
};

/// The centre of the product's grip at the product's default window (`menus::window_size::grip`).
#[must_use]
pub fn grip_centre() -> Point {
    let grip = crate::menus::window_size::grip(&Regions::PRODUCT, PRODUCT_SIZE);
    grip.map_or(Point::ORIGIN, |g| g.center())
}

/// The centre of the size list's `Scaling` row as the grip opens it in a fresh instance on
/// [`LIST_MONITOR`] at the default window (the right-click layer's measure and place).
#[must_use]
pub fn scaling_row_centre() -> Point {
    use crate::menus::context::{Laid, Place};
    use crate::menus::window_size::{self, Lists};
    let lists = Lists {
        state: crate::window::WindowState::default(),
        monitor: Some(DEFAULT_LIST_MONITOR),
    };
    let rows = window_size::rows(&lists);
    let regions = &Regions::PRODUCT;
    let laid = Laid::on(&rows, regions);
    let outer = window_size::place(laid.size(), regions, PRODUCT_SIZE);
    let row = rows.iter().position(|r| r.submenu().is_some());
    let rects = Place::around(outer, &laid, None, PRODUCT_SIZE).rows(&laid);
    row.and_then(|i| rects.get(i))
        .map_or(Point::ORIGIN, |r| r.center())
}

/// `size-list-open`: a fresh instance, a press on the resize
/// grip, the pointer still there: the size list open above the grip, `1312 × 668` checked, in the
/// list form.
#[must_use]
pub fn size_list_open() -> Scene {
    let state = SceneState {
        cursor: Some(grip_centre()),
        steps: vec![Step::GripPress],
        monitor: Some(DEFAULT_LIST_MONITOR),
        ..SceneState::default()
    };
    Scene {
        id: "size-list-open",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// `scaling-list-open`: as `size-list-open`, the pointer on
/// its `Scaling` row: the scaling list open to its left, upward, its last row level with
/// `Scaling`, `100%` tagged `System` and checked, 225 %, 250 % and 300 %
/// greyed on [`DEFAULT_LIST_MONITOR`].
#[must_use]
pub fn scaling_list_open() -> Scene {
    let state = SceneState {
        cursor: Some(scaling_row_centre()),
        steps: vec![Step::GripPress],
        monitor: Some(DEFAULT_LIST_MONITOR),
        ..SceneState::default()
    };
    Scene {
        id: "scaling-list-open",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// `scaling-list-open-system-110` (task WINDOW-SIZE-IN-HELP B1; A-16): as
/// `scaling-list-open` at a system scale of 1.1, none of the eight steps: a ninth row `110%`, in
/// its order, tagged `System` and checked; the list 201 high, its last row still level with
/// `Scaling`.
#[must_use]
pub fn scaling_list_open_system_110() -> Scene {
    let window = crate::window::WindowState::default();
    let mut scene = scaling_list_open();
    scene.id = "scaling-list-open-system-110";
    scene.state.window = Some(window.rescaled(crate::window::SystemScale::new(1.1)));
    scene
}

/// The centres of the `?` menu's `Window size` row, of its size list's `Scaling` row (the size
/// list open from that row) and of the scaling list's first step (beside `Scaling`, continuing
/// left, its first row level with it), as the right-click layer measures and places them for a
/// fresh instance on [`DEFAULT_LIST_MONITOR`] at the default window on the product (task
/// WINDOW-SIZE-IN-HELP B2).
#[must_use]
pub fn help_path_centres() -> [Point; 3] {
    help_path_centres_at(PRODUCT_SIZE)
}

/// [`help_path_centres`] in a `window` window (the state renders at 920 × 384).
#[must_use]
pub fn help_path_centres_at(window: Size) -> [Point; 3] {
    let [w, s, list] = help_path_rows_at(window);
    let lists = crate::menus::window_size::Lists {
        state: crate::window::WindowState::default(),
        monitor: Some(DEFAULT_LIST_MONITOR),
    };
    let steps = crate::menus::window_size::scaling_list(&lists);
    let regions = &Regions::PRODUCT;
    let width = crate::menus::context::Laid::on(&steps, regions)
        .size()
        .width;
    // Left of the size list (A8: the side its parent box opened toward), `submenu_gap` off.
    let step_x = list.x - regions.lists.form().submenu_gap - width / 2.0;
    [w.center(), s.center(), Point::new(step_x, s.center_y())]
}

/// The `?` menu's `Window size` row, the size list's `Scaling` row and the size list's rect, as
/// placed in a `window` window ([`help_path_centres_at`]).
fn help_path_rows_at(window: Size) -> [iced::Rectangle; 3] {
    use crate::menus::context::{Laid, Place};
    use crate::menus::{help, window_size};
    let lists = window_size::Lists {
        state: crate::window::WindowState::default(),
        monitor: Some(DEFAULT_LIST_MONITOR),
    };
    let rows = help::rows(crate::backend::DisplaySwitches::default(), Some(&lists));
    let regions = &Regions::PRODUCT;
    let laid = Laid::on(&rows, regions);
    let outer = help::place(laid.size(), regions, window);
    let parent =
        |rows: &[crate::menus::context::Row]| rows.iter().position(|r| r.submenu().is_some());
    let none = iced::Rectangle::default();
    let (Some(w), Some(s)) = (parent(&rows), parent(&window_size::rows(&lists))) else {
        return [none; 3];
    };
    let place = Place::around(outer, &laid, Some(w), window);
    let at = |rects: Vec<iced::Rectangle>, i: usize| rects.get(i).copied().unwrap_or(none);
    let list = place.sub.map_or(none, |(_, r)| r);
    [at(place.rows(&laid), w), at(place.sub_rows(&laid), s), list]
}

/// `help-size-list-open` (task WINDOW-SIZE-IN-HELP B2): a fresh
/// instance on [`DEFAULT_LIST_MONITOR`], the `?` menu opened and the pointer resting on its `Window size`
/// row: the size list open beside `?` to its left, its first row level with `Window size`, `?`
/// still open under it with `Window size` in the open look, `1312 × 668` checked.
#[must_use]
pub fn help_size_list_open() -> Scene {
    let state = SceneState {
        cursor: Some(help_path_centres()[0]),
        steps: vec![Step::HelpButton],
        monitor: Some(DEFAULT_LIST_MONITOR),
        ..SceneState::default()
    };
    Scene {
        id: "help-size-list-open",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// `help-scaling-list-open` (task WINDOW-SIZE-IN-HELP B2): as
/// `help-size-list-open`, the pointer then moved onto the size list's `Scaling` row and on into
/// the scaling list, resting on its first step: the scaling list the third box, continuing left,
/// its first row level with `Scaling` (never upward); `Window size` and `Scaling` both in the open
/// look; `100%` tagged `System` and checked; 225 %, 250 % and 300 % greyed.
#[must_use]
pub fn help_scaling_list_open() -> Scene {
    let [window_size, scaling, step] = help_path_centres();
    let mut scene = help_size_list_open();
    scene.id = "help-scaling-list-open";
    scene.state.moves = vec![window_size, scaling];
    scene.state.cursor = Some(step);
    scene
}

/// The `?` menu's `Analyzer colours` row and its list's row of `style`, as the right-click
/// layer lays out and places them for a fresh instance (Two-tone checked) in a `window` window on
/// the product, the list open from that row.
#[must_use]
pub fn help_colours_rows_at(
    window: Size,
    style: crate::graph::draw::analyzer::AnalyzerStyle,
) -> [iced::Rectangle; 2] {
    use crate::menus::context::{Laid, Place};
    use crate::menus::help;
    let lists = crate::menus::window_size::Lists {
        state: crate::window::WindowState::default(),
        monitor: Some(DEFAULT_LIST_MONITOR),
    };
    let rows = help::rows(crate::backend::DisplaySwitches::default(), Some(&lists));
    let regions = &Regions::PRODUCT;
    let laid = Laid::on(&rows, regions);
    let outer = help::place(laid.size(), regions, window);
    let none = iced::Rectangle::default();
    let label = |r: &crate::menus::context::Row| r.label() == Some(help::ANALYZER_COLOURS);
    let Some(row) = rows.iter().position(label) else {
        return [none; 2];
    };
    let place = Place::around(outer, &laid, Some(row), window);
    let at = |rects: Vec<iced::Rectangle>, i: usize| rects.get(i).copied().unwrap_or(none);
    let index = crate::graph::draw::analyzer::AnalyzerStyle::ALL
        .iter()
        .position(|&s| s == style)
        .unwrap_or(0);
    [at(place.rows(&laid), row), at(place.sub_rows(&laid), index)]
}

/// `help-analyzer-colours-open`: a fresh instance, the `?` menu opened, the pointer moved onto
/// its `Analyzer colours` row (the list opens beside the menu to its left, its first row level
/// with the row) and on into the list, resting on `Prism`; `Two-tone` checked; dark.
#[must_use]
pub fn help_analyzer_colours_open() -> Scene {
    use crate::graph::draw::analyzer::AnalyzerStyle;
    let [row, prism] = help_colours_rows_at(PRODUCT_SIZE, AnalyzerStyle::Prism);
    let state = SceneState {
        cursor: Some(prism.center()),
        moves: vec![row.center()],
        steps: vec![Step::HelpButton],
        monitor: Some(DEFAULT_LIST_MONITOR),
        ..SceneState::default()
    };
    Scene {
        id: "help-analyzer-colours-open",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// `output-panel-open`: a fresh instance with the output gain at −12 dB, the
/// output drawer opened by a click on the bar's output value, mouse outside: the knob (its arc
/// from 0 dB at the top to −12 dB, travel 1/3), `Output gain` and `-12 dB` beside it, the
/// Depth slider at 100 %, Phase invert and Auto gain off, Meter on (the output drawer's design).
#[must_use]
pub fn output_panel_open() -> Scene {
    let mut snapshot = SceneState::default().snapshot;
    snapshot.output.gain_db = -12.0;
    let state = SceneState {
        snapshot,
        steps: vec![Step::OutputPanel],
        ..SceneState::default()
    };
    Scene {
        id: "output-panel-open",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// `analyzer-panel-open`: a fresh instance, the analyzer drawer opened by a click on its button
/// and at rest (α 1), the mouse outside: Pre and Post on, Freeze off, and the four setting rows
/// with their fresh values `90 dB`, `High`, `Medium`, `4.5 dB/oct` (the analyzer drawer's design);
/// dark.
#[must_use]
pub fn analyzer_panel_open() -> Scene {
    let state = SceneState {
        steps: vec![Step::AnalyzerPanel],
        ..SceneState::default()
    };
    Scene {
        id: "analyzer-panel-open",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// `analyzer-list-open`: `analyzer-panel-open` with a press on Range's value: its choice list
/// open under the value — `60 dB`, `90 dB` (checked), `120 dB` —, the value in its list-open
/// fill; the mouse outside; dark.
#[must_use]
pub fn analyzer_list_open() -> Scene {
    use crate::hoverpanel::controls::Setting;
    let state = SceneState {
        steps: vec![Step::AnalyzerPanel, Step::AnalyzerList(Setting::Range)],
        ..SceneState::default()
    };
    Scene {
        id: "analyzer-list-open",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// The smallest window (`window::MIN_UI_SIZE`), logical px.
pub const SMALLEST_SIZE: Size = Size::new(920.0, 384.0);

const _: () = assert!(
    SMALLEST_SIZE.width as f64 == crate::window::MIN_UI_SIZE.width
        && SMALLEST_SIZE.height as f64 == crate::window::MIN_UI_SIZE.height
);

/// `default-empty-920x384`: the fresh instance at the smallest window
/// (920 × 384), mouse outside.
#[must_use]
pub fn default_empty_smallest() -> Scene {
    Scene {
        id: "default-empty-920x384",
        size: SMALLEST_SIZE,
        ..default_empty()
    }
}

/// `range-12db-920x384`: `range-12db` (SET5, B1 Bell 40 Hz selected, range 12) in the
/// smallest window 920 × 384: B1's band controls at the left clamp x 64 (64 … 504 × 227 … 352),
/// the analyzer labels `-60` … `-90` beside them uncovered.
#[must_use]
pub fn range_12db_smallest() -> Scene {
    Scene {
        id: "range-12db-920x384",
        size: SMALLEST_SIZE,
        ..set5_range(DisplayRange::Db12)
    }
}

/// `about-view`: SET5 (range 12 dB, nothing selected), the Help menu's `About SauceEQ` chosen,
/// mouse outside: the about view centred over the plot (x 513 … 799, y 293 … 399),
/// band 3's dot under it.
#[must_use]
pub fn about_view() -> Scene {
    let state = SceneState {
        snapshot: set5_snapshot(DisplayRange::Db12),
        steps: vec![Step::About],
        ..SceneState::default()
    };
    Scene {
        id: "about-view",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// `about-view-small`: `about-view` at the smallest window (920 × 384) with band 3 selected: the
/// view (x 317 … 603, y 151 … 257) over its band controls' top rows.
#[must_use]
pub fn about_view_small() -> Scene {
    let base = about_view();
    Scene {
        id: "about-view-small",
        size: SMALLEST_SIZE,
        state: SceneState {
            selection: vec![band_id(2)],
            ..base.state
        },
        ..base
    }
}

/// `default-empty-150`: the fresh instance at 1312 × 668 rasterised at
/// 150 %, mouse outside.
#[must_use]
pub fn default_empty_150() -> Scene {
    Scene {
        id: "default-empty-150",
        scale: 1.5,
        ..default_empty()
    }
}

/// `analyzer-pre-post-200`: [`analyzer_form`]'s Pre + Post scene rasterised at 200 %: the
/// spectrum's lines and area tops with one vertex per device column.
#[must_use]
pub fn analyzer_pre_post_200() -> Scene {
    Scene {
        id: "analyzer-pre-post-200",
        scale: 2.0,
        ..analyzer_form(true, true)
    }
}

/// Every registered scene, in README order.
#[must_use]
pub fn all() -> Vec<Scene> {
    let [notch, bandpass, tilt_shelf, flat_tilt, all_pass] = shape_scenes();
    let [shape_menu, slope_menu_bell, slope_menu_lowcut] = menu_scenes();
    let [range_open, range_hover] = range_dropdown_scenes();
    let [bypassed_1k, bypass_restored] = bypass_pair();
    vec![
        default_empty(),
        range_empty(DisplayRange::Db3),
        range_empty(DisplayRange::Db6),
        range_empty(DisplayRange::Db12),
        range_empty(DisplayRange::Db30),
        set5_range(DisplayRange::Db3),
        set5_range(DisplayRange::Db6),
        set5_range(DisplayRange::Db12),
        set5_range(DisplayRange::Db30),
        bell1(true),
        bell1(false),
        cut_raised_q(),
        notch,
        bandpass,
        tilt_shelf,
        flat_tilt,
        all_pass,
        hover_preview(false),
        hover_preview(true),
        hover_preview_1k_plus6(),
        hover_preview_far_left(),
        bell1_hover(),
        panel_bell_1k(),
        panel_link_on(),
        band_bypassed(),
        bypassed_1k,
        bypass_restored,
        hp_12db_100hz_bypassed(),
        panel_multi_two(),
        // The band controls of a dynamic band (`panel-dyn-*`).
        panel_dyn::scene("panel-dyn-moving"),
        panel_dyn::scene("panel-dyn-rest"),
        panel_dyn::scene("panel-dyn-over"),
        panel_dyn::scene("panel-dyn-knee"),
        panel_dyn::scene("panel-dyn-under"),
        panel_dyn::scene("panel-dyn-boost"),
        panel_dyn::scene("panel-dyn-zero"),
        panel_dyn::scene("panel-dyn-free"),
        panel_dyn::scene("panel-dyn-crossed"),
        panel_dyn::scene("panel-dyn-low-corner"),
        panel_dyn::scene("panel-dyn-gainless"),
        panel_dyn::scene("panel-dyn-bypassed"),
        panel_dyn::scene("panel-dyn-several"),
        panel_dyn::scene("panel-dyn-low-shelf"),
        panel_dyn::scene("panel-dyn-high-shelf"),
        panel_dyn::scene("panel-dyn-tilt-shelf"),
        panel_dyn::scene("panel-dyn-even-tilt"),
        panel_dyn::scene("panel-dyn-global-bypass"),
        panel_dyn::scene("panel-dyn-depth-0"),
        panel_dyn::scene("panel-dyn-off"),
        panel_dyn::scene("panel-dyn-920x384"),
        panel_dyn::scene("panel-dyn-150"),
        panel_dyn::scene("panel-dyn-band-menu"),
        panel_dyn::scene("panel-dyn-source-sidechain"),
        panel_dyn::scene("panel-dyn-no-sidechain"),
        panel_dyn::scene("panel-dyn-several-no-sidechain"),
        panel_dyn::scene("panel-dyn-source-pointed"),
        panel_dyn::scene("panel-dyn-no-sidechain-920x384"),
        panel_dyn::scene("panel-dyn-no-sidechain-150"),
        analyzer_pink(),
        analyzer_form(true, false),
        analyzer_form(false, true),
        analyzer_form(true, true),
        analyzer_style(crate::graph::draw::analyzer::AnalyzerStyle::TwoTone),
        analyzer_style(crate::graph::draw::analyzer::AnalyzerStyle::Prism),
        analyzer_style(crate::graph::draw::analyzer::AnalyzerStyle::Heat),
        bar_undo(false),
        bar_undo(true),
        overlay_states::overlay_states(),
        knob_states::knob_states(),
        entry_states::entry_states(),
        create_single_click_unselected(),
        shape_menu,
        slope_menu_bell,
        slope_menu_lowcut,
        slope_menu_hover_12(),
        slope_menu_open_fractional(),
        lasso_two_bands_held(),
        range_open,
        range_hover,
        hp_48db_80hz(),
        paramdisplay_below(),
        paramdisplay_clamped_right(),
        solo_bell_1k(),
        bypassed_set5(),
        zoom_1k_150(),
        help_menu_open(),
        output_meter_falling(),
        output_meter_mono(),
        context_menu_greyed(),
        bar_states::bar_states(),
        size_list_open(),
        scaling_list_open(),
        scaling_list_open_system_110(),
        help_size_list_open(),
        help_scaling_list_open(),
        help_analyzer_colours_open(),
        default_empty_smallest(),
        default_empty_150(),
        analyzer_pre_post_200(),
        range_12db_smallest(),
        edge_dots::edge_dots(false),
        edge_dots::edge_dots(true),
        ld_button_pressed(),
        bar_states::ld_button_pointed_at(),
        box_states::box_states(),
        box_picker::box_picker_open(),
        box_field::box_field_open(),
        preset_save_field_open(),
        preset_list_open(),
        preset_list_open_none_saved(),
        preset_list_columns(),
        preset_list_default_tag(),
        preset_list_flat_default(),
        preset_list_tag_cut(),
        preset_save_refused(),
        preset_save_failed(),
        preset_load_failed(),
        preset_list_greyed_reason(),
        preset_rename_field(),
        preset_rename_refused(),
        preset_after_delete(),
        preset_delete_failed(),
        preset_delete_confirm(),
        preset_list_edit_rows(),
        preset_list_edit_greyed(),
        about_view(),
        about_view_small(),
        output_panel_open(),
        analyzer_panel_open(),
        analyzer_list_open(),
    ]
    .into_iter()
    .chain(dyn_scenes())
    .chain(fade_scenes())
    .chain(fade_ink_scenes())
    .chain(catch_up::scenes())
    .chain(scale::scenes())
    .collect()
}

/// A dynamic band on the product's plot at display 12: `bands` as `(index, slot, range dB)`,
/// each dynamic, the first selected (shown), with the backend reporting `moves`.
fn dyn_scene(
    id: &'static str,
    bands: &[(u8, BandSlot, f64)],
    moves: &[(u8, f64)],
    edit: impl FnOnce(&mut SceneState),
) -> Scene {
    let mut snapshot = EqSnapshot::default();
    for &(i, slot, range_db) in bands {
        snapshot.bands[usize::from(i)] = slot;
        snapshot.dynamics[usize::from(i)].on = true;
        snapshot.dynamics[usize::from(i)].range_db = range_db;
    }
    let mut state = SceneState {
        snapshot,
        selection: bands.first().map(|b| band_id(b.0)).into_iter().collect(),
        dyn_moves: moves.iter().map(|&(i, m)| (band_id(i), m)).collect(),
        ..SceneState::default()
    };
    edit(&mut state);
    Scene {
        id,
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// The dynamic band's scenes (`dyn-*`): band 2 a Bell at 1 kHz unless named otherwise.
///
/// - `dyn-rest`: +6 dB, range −9, nothing reported: span, its dashed far edge, the handle on its
///   true row, the bead parked hollow 14 px under the node.
/// - `dyn-move`: the same moved −6 dB: the curve and its fill at 0 dB over the static reference,
///   the summed curve with it, the bead filled at the moved place.
/// - `dyn-pin-box`: −1 dB, range −3: the handle's place lies on the hover box's rows (box
///   below), pinned 82 px under the node with its notch up.
/// - `dyn-pin-block`: −6 dB, range −20: pinned 8 px over the band controls' block, notch down.
/// - `dyn-pin-edge`: display 3, +2 dB, range +20: pinned at the plot's top + 7, notch up.
/// - `dyn-free`: `dyn-move` with a Free detector 300 Hz … 3 kHz: the region and its dashed
///   corner lines under the fills, the `[` and `]` tabs.
/// - `dyn-free-zoomed`: `dyn-free` with corners 100 Hz / 10 kHz in a view zoomed on 1 kHz
///   (a 150 px strip drag): both tabs pinned 7 px in with an outward chevron, the region to the
///   edges.
/// - `dyn-several`: band 2 shown and moving, band 4 (5 kHz +4 dB) moving and not selected, band 1
///   (120 Hz) bypassed — its bead dimmed and parked — and band 3 a Notch (no gain: nothing).
/// - `dyn-solo`: `dyn-several` with band 4 soloed: the others dim, band 4 keeps its pieces.
/// - `dyn-global-bypass`: `dyn-several` with the plug-in bypassed: everything dims, every curve
///   static, every bead parked.
/// - `dyn-depth-0`: `dyn-move` at Depth 0: curves flat, no span or handle, the bead parked.
/// - `dyn-tail`: `dyn-move` with Dynamic switched off while the move releases: the moved curve
///   and the filled bead, no span or handle.
/// - `dyn-range-used`: `dyn-move` with the move at the whole range (−9): the curve on the span's
///   far edge, the bead on it.
/// - `dyn-bead-parked`: `dyn-move` with a move of −0.5 (8 px): the bead filled but parked 14 px
///   under the node.
/// - `dyn-free-crossed`: `dyn-free` with the corners crossed (3 kHz low, 300 Hz high): `]` left
///   of `[` (it reads `][`), the region between the two columns.
/// - `dyn-bypassed`: `dyn-move` with band 2 bypassed and shown: curve static, no span or handle,
///   the bead dimmed and parked.
/// - `dyn-handle-pointed`: `dyn-rest` with the pointer on the handle: its ring.
/// - `dyn-handle-dragged`: `dyn-rest` with the handle pressed and dragged 30 px down, held: ring
///   and pill filled, the range 30 px further.
/// - `dyn-tab-pointed`: `dyn-rest` with a Free detector 300 Hz … 3 kHz and the pointer on the low
///   tab: its ring.
/// - `dyn-tab-dragged`: the same with the low tab pressed and dragged 30 px left, held: ring and
///   tab filled, the low corner 30 px lower.
#[must_use]
pub fn dyn_scenes() -> Vec<Scene> {
    let bell = |gain_db: f64| band(Shape::Bell, 12.0, 1000.0, gain_db, 1.0);
    let b2 = |gain_db: f64, range_db: f64| [(1u8, bell(gain_db), range_db)];
    let free = |lo: f64, hi: f64| {
        move |s: &mut SceneState| {
            let d = &mut s.snapshot.dynamics[1];
            (d.free, d.low_hz, d.high_hz) = (true, lo, hi);
        }
    };
    let mut bypassed = band(Shape::Bell, 12.0, 120.0, 4.0, 1.0);
    bypassed.params.enabled = false;
    let several = [
        (1u8, bell(6.0), -9.0),
        (3, band(Shape::Bell, 12.0, 5000.0, 4.0, 1.4), -8.0),
        (0, bypassed, -6.0),
        (2, band(Shape::Notch, 12.0, 300.0, 0.0, 4.0), -6.0),
    ];
    let several_moves = [(1u8, -6.0), (3, -5.0), (0, -4.0)];
    vec![
        dyn_scene("dyn-rest", &b2(6.0, -9.0), &[], |_| {}),
        dyn_scene("dyn-move", &b2(6.0, -9.0), &[(1, -6.0)], |_| {}),
        dyn_scene("dyn-pin-box", &b2(-1.0, -3.0), &[], |_| {}),
        dyn_scene("dyn-pin-block", &b2(-6.0, -20.0), &[], |_| {}),
        dyn_scene("dyn-pin-edge", &b2(2.0, 20.0), &[], |s| {
            s.snapshot.display_range = DisplayRange::Db3;
        }),
        dyn_scene(
            "dyn-free",
            &b2(6.0, -9.0),
            &[(1, -6.0)],
            free(300.0, 3000.0),
        ),
        dyn_scene("dyn-free-zoomed", &b2(6.0, -9.0), &[(1, -6.0)], |s| {
            free(100.0, 10_000.0)(s);
            let from = zoom_1k_press_in(PRODUCT_SIZE);
            let to = Point::new(from.x, from.y - 150.0);
            s.steps = vec![Step::Drag { from, to }];
        }),
        dyn_scene("dyn-several", &several, &several_moves, |_| {}),
        dyn_scene("dyn-solo", &several, &several_moves, |s| {
            s.snapshot.bands[3].solo = true;
        }),
        dyn_scene("dyn-global-bypass", &several, &several_moves, |s| {
            s.snapshot.output.bypass = true;
        }),
        dyn_scene("dyn-depth-0", &b2(6.0, -9.0), &[(1, -6.0)], |s| {
            s.snapshot.output.gain_scale = 0.0;
        }),
        dyn_scene("dyn-tail", &b2(6.0, -9.0), &[(1, -4.0)], |s| {
            s.snapshot.dynamics[1].on = false;
        }),
        dyn_scene("dyn-range-used", &b2(6.0, -9.0), &[(1, -9.0)], |_| {}),
        dyn_scene("dyn-bead-parked", &b2(6.0, -9.0), &[(1, -0.5)], |_| {}),
        dyn_scene(
            "dyn-free-crossed",
            &b2(6.0, -9.0),
            &[(1, -6.0)],
            free(3000.0, 300.0),
        ),
        dyn_scene("dyn-bypassed", &b2(6.0, -9.0), &[(1, -6.0)], |s| {
            s.snapshot.bands[1].params.enabled = false;
        }),
        dyn_scene("dyn-handle-pointed", &b2(6.0, -9.0), &[], |s| {
            s.cursor = Some(dyn_piece_at(s, None));
        }),
        dyn_scene("dyn-handle-dragged", &b2(6.0, -9.0), &[], |s| {
            let from = dyn_piece_at(s, None);
            let to = Point::new(from.x, from.y + 30.0);
            (s.cursor, s.steps) = (Some(to), vec![Step::HeldDrag { from, to }]);
        }),
        dyn_scene("dyn-tab-pointed", &b2(6.0, -9.0), &[], |s| {
            free(300.0, 3000.0)(s);
            s.cursor = Some(dyn_piece_at(s, Some(true)));
        }),
        dyn_scene("dyn-tab-dragged", &b2(6.0, -9.0), &[], |s| {
            free(300.0, 3000.0)(s);
            let from = dyn_piece_at(s, Some(true));
            let to = Point::new(from.x - 30.0, from.y);
            (s.cursor, s.steps) = (Some(to), vec![Step::HeldDrag { from, to }]);
        }),
    ]
}

/// The pointer on the centre of the scene's shown band's range handle (`tab` `None`) or of its
/// low (`Some(true)`) or high Free tab, in the product window: the places the display draws and
/// presses from (`graph::dynamics`), on the scene's snapshot and selection.
fn dyn_piece_at(s: &SceneState, tab: Option<bool>) -> Point {
    use crate::graph::dynamics as places;
    use crate::graph::layout::{FreqView, Layout};
    let mut eq = crate::model::EqState::new(s.snapshot.clone());
    if let Some(&band) = s.selection.first() {
        eq.select_only(band);
    }
    let range = s.snapshot.display_range;
    let layout = Layout::new(PRODUCT_SIZE, &Regions::PRODUCT, range, FreqView::full());
    let bands = crate::graph::placed_bands(&eq);
    // The places are canvas coordinates (a pixel's centre at index + 0.5).
    let centre = match tab {
        None => places::handle(&layout, &bands, places::block(&layout, &bands)).map(|h| h.at),
        Some(low) => places::detector(&layout, &bands).map(|d| {
            let t = d.tabs[usize::from(!low)];
            let row =
                layout.plot_top() + crate::graph::interaction::constants::TAB_GRAB_CENTRE_BELOW_TOP;
            Point::new(t.x, row as f32 + 0.5)
        }),
    };
    let c = centre.expect("a dynamic piece to point at");
    Point::new(c.x - 0.5, c.y - 0.5)
}

/// The files `preset-list-open` lists: three that read, one long name cut in its row (P-4), and
/// one of a newer format, greyed in its place (P-8).
pub const PRESET_LIST_FILES: [(&str, bool); 5] = [
    ("Bright vocal", true),
    ("Drum bus", true),
    ("Mastering chain for the long evening session", true),
    ("Newer format", false),
    ("Warm bass", true),
];

/// A scene of the preset list opened on `steps`' listing, the mouse outside.
fn preset_list_scene(id: &'static str, step: Step) -> Scene {
    let state = SceneState {
        steps: vec![step],
        ..SceneState::default()
    };
    Scene {
        id,
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// Scene `preset-list-open`: a fresh instance (`Flat` loaded and checked), the preset list opened
/// on [`PRESET_LIST_FILES`]: three wells, the long name cut, `Newer format` greyed, the five
/// actions `Save`, `Save as`, `Set as default`, `Rename` and `Delete` (the last two greyed: `Flat`
/// loaded); `Flat` tagged `Default` (no marker); the name drawn open.
/// No failure message is drawn (PR-7).
#[must_use]
pub fn preset_list_open() -> Scene {
    preset_list_scene("preset-list-open", Step::PresetList(&PRESET_LIST_FILES))
}

/// Scene `preset-list-open-none-saved`: the list with no saved preset: `Flat` (tagged) and the
/// five actions (`Rename` and `Delete` greyed), two wells (180 × 146 at 488, 23 in the product
/// window 1312 × 668).
#[must_use]
pub fn preset_list_open_none_saved() -> Scene {
    preset_list_scene("preset-list-open-none-saved", Step::PresetList(&[]))
}

/// Scene `preset-list-columns`: 61 saved presets in the product window 1312 × 668: 24 in the first
/// column with the actions, 29 in a further column right of it (x 670), the last eight in a third
/// (x 852) (P-5; four action rows).
#[must_use]
pub fn preset_list_columns() -> Scene {
    preset_list_scene("preset-list-columns", Step::PresetListOf(61))
}

/// The files the `Default` tag's scenes list: eight presets,
/// `Mastering 2027` greyed in its place.
pub const PRESET_TAG_FILES: [(&str, bool); 8] = [
    ("Acoustic guitar", true),
    ("Bass DI tighten", true),
    ("Drum bus", true),
    ("Kick low end", true),
    ("Lead vocal air", true),
    ("Mastering 2027", false),
    ("Mix bus gentle", true),
    ("Snare crack", true),
];

/// The files `preset-list-tag-cut` lists (board `g2-tag-cut`): two long names, one of them the
/// default.
pub const PRESET_TAG_CUT_FILES: [(&str, bool); 4] = [
    ("Acoustic guitar", true),
    ("Lead vocal air and breath", true),
    ("Mix bus gentle", true),
    ("Room mics wide and dark", true),
];

/// The centre of row `row` of the preset list's first column over `files` in the product window
/// (`menus::presets::anchor`, the product's list form): where a scene points at that row.
fn preset_row_centre(files: &[(&str, bool)], row: usize) -> Point {
    use crate::menus::context::Row;
    use crate::widgets::menu::{MenuActionId, MenuItem, item_rects_on};
    let regions = &Regions::PRODUCT;
    let (at, width) = crate::menus::presets::anchor(regions, PRODUCT_SIZE).expect("the name");
    let entries: Vec<_> = (files.iter())
        .map(|&(name, reads)| crate::preset::store::Entry {
            name: name.to_owned(),
            unreadable: (!reads).then_some(crate::preset::PresetError::Format(2)),
        })
        .collect();
    let rows = crate::menus::presets::rows(&entries, "", false);
    let items: Vec<MenuItem> = (rows.iter())
        .map(|r| match r {
            Row::Separator => MenuItem::Separator,
            _ => MenuItem::action("", MenuActionId(0)),
        })
        .collect();
    let form = regions.lists.form();
    let outer = iced::Rectangle::new(at, Size::new(width, PRODUCT_SIZE.height));
    let rect = item_rects_on(form, outer, &items)
        .nth(row)
        .expect("the row");
    rect.center()
}

/// Scene `preset-list-default-tag` (board `g2-default-tag`, L-10): `Drum bus` loaded (checked),
/// the marker naming `Lead vocal air`, whose row carries the `Default` tag; `Mastering 2027`
/// greyed. The mouse outside.
#[must_use]
pub fn preset_list_default_tag() -> Scene {
    let step = Step::PresetListLoaded {
        files: &PRESET_TAG_FILES,
        loaded: "Drum bus",
        default: Some("Lead vocal air"),
    };
    preset_list_scene("preset-list-default-tag", step)
}

/// Scene `preset-list-flat-default` (board `g2-flat-default`, L-10, P-37): `Drum bus` loaded,
/// no marker, so `Flat` carries the `Default` tag; the pointer on the loaded preset's row.
#[must_use]
pub fn preset_list_flat_default() -> Scene {
    let step = Step::PresetListLoaded {
        files: &PRESET_TAG_FILES,
        loaded: "Drum bus",
        default: None,
    };
    let mut scene = preset_list_scene("preset-list-flat-default", step);
    // `Drum bus`: the third saved preset, row 2 + 2.
    scene.state.cursor = Some(preset_row_centre(&PRESET_TAG_FILES, 4));
    scene
}

/// Scene `preset-list-tag-cut` (board `g2-tag-cut`, L-10): `Mix bus gentle` loaded, the marker
/// naming `Lead vocal air and breath`: its tagged row cut at w − 89 (91 at 180), the untagged
/// `Room mics wide and dark` at w − 46 (134). The mouse outside.
#[must_use]
pub fn preset_list_tag_cut() -> Scene {
    let step = Step::PresetListLoaded {
        files: &PRESET_TAG_CUT_FILES,
        loaded: "Mix bus gentle",
        default: Some("Lead vocal air and breath"),
    };
    preset_list_scene("preset-list-tag-cut", step)
}

/// Scene `preset-save-field-open`: `Flat` loaded, a click on the bar's `Save`, so the save field
/// is open over the preset name, empty, the caret at its start, `Preset name` after it (L-11),
/// and `Save` drawn open. The mouse outside.
#[must_use]
pub fn preset_save_field_open() -> Scene {
    let state = SceneState {
        steps: vec![Step::SaveButton],
        ..SceneState::default()
    };
    Scene {
        id: "preset-save-field-open",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// A scene of the product window at 100 % replaying `steps`, the mouse outside.
fn preset_scene(id: &'static str, steps: Vec<Step>) -> Scene {
    let state = SceneState {
        steps,
        ..SceneState::default()
    };
    Scene {
        id,
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// Scene `preset-save-refused` (a refused name): `Flat`
/// loaded, the save field opened by the bar's `Save`, `Drums / room` typed and Enter refused: the
/// field open with its text wholly selected (P-25) and the failure message's text 4 under it at
/// (488, 26).
#[must_use]
pub fn preset_save_refused() -> Scene {
    let steps = vec![Step::SaveButton, Step::SaveFieldEnter("Drums / room")];
    preset_scene("preset-save-refused", steps)
}

/// Scene `preset-save-failed` (board `g1-save-failed`, L-5): the save field on `Vocal bus`,
/// Enter, and the write failing (no preset folder): the field open, its text selected (P-30),
/// text 10 under it.
#[must_use]
pub fn preset_save_failed() -> Scene {
    let steps = vec![Step::SaveButton, Step::SaveFieldEnter("Vocal bus")];
    preset_scene("preset-save-failed", steps)
}

/// Scene `preset-load-failed` (board `g1-load-failed`, L-6): `Drum bus` loaded and its name
/// dimmed, the preset list opened and `Kick low end` picked, whose file is gone: the list closed,
/// nothing changed (P-17), text 11 under the name.
#[must_use]
pub fn preset_load_failed() -> Scene {
    let list = Step::PresetListLoaded {
        files: &PRESET_TAG_FILES,
        loaded: "Drum bus",
        default: Some("Lead vocal air"),
    };
    // `Kick low end`: the fourth listed preset.
    let steps = vec![list, Step::NameDimmed, Step::ChoosePreset(4)];
    preset_scene("preset-load-failed", steps)
}

/// Scene `preset-list-greyed-reason` (board `g1-greyed-reason`, L-3, L-7): `Drum bus` loaded,
/// the marker naming `Lead vocal air`, the pointer on the greyed `Mastering 2027`: text 12 beside
/// the list at (672, 161).
#[must_use]
pub fn preset_list_greyed_reason() -> Scene {
    let step = Step::PresetListLoaded {
        files: &PRESET_TAG_FILES,
        loaded: "Drum bus",
        default: Some("Lead vocal air"),
    };
    let mut scene = preset_scene("preset-list-greyed-reason", vec![step]);
    // `Mastering 2027`: the sixth saved preset, row 5 + 2.
    scene.state.cursor = Some(preset_row_centre(&PRESET_TAG_FILES, 7));
    scene
}

/// Scene `preset-rename-field` (board `e2-rename-field`, E-3): `Drum bus` loaded, the preset
/// list's `Rename` chosen: the field over the name holds `Drum bus` wholly selected, no caret;
/// `Save` at rest. The mouse outside.
#[must_use]
pub fn preset_rename_field() -> Scene {
    let list = Step::PresetListLoaded {
        files: &PRESET_TAG_FILES,
        loaded: "Drum bus",
        default: Some("Lead vocal air"),
    };
    preset_scene("preset-rename-field", vec![list, Step::ChooseRename])
}

/// Scene `preset-rename-refused` (board `e2-rename-refused`, E-4): [`preset_rename_field`], then
/// `kick low end` typed and Enter refused — `Kick low end` exists: the field open with
/// `kick low end` wholly selected, the name-taken message under it at (488, 26).
#[must_use]
pub fn preset_rename_refused() -> Scene {
    let list = Step::PresetListLoaded {
        files: &PRESET_TAG_FILES,
        loaded: "Drum bus",
        default: Some("Lead vocal air"),
    };
    let clash = crate::bar::message::Failure::RenameClash;
    let refused = Step::RenameRefused("kick low end", clash);
    preset_scene(
        "preset-rename-refused",
        vec![list, Step::ChooseRename, refused],
    )
}

/// [`PRESET_TAG_FILES`] without `Drum bus`: what the list reads after its delete.
pub const PRESET_AFTER_DELETE_FILES: [(&str, bool); 7] = [
    ("Acoustic guitar", true),
    ("Bass DI tighten", true),
    ("Kick low end", true),
    ("Lead vocal air", true),
    ("Mastering 2027", false),
    ("Mix bus gentle", true),
    ("Snare crack", true),
];

/// Scene `preset-after-delete` (board `e3-after-delete`, E-12): `Drum bus` loaded, the marker
/// naming `Lead vocal air`, `Drum bus` deleted, the list opened again: the name `Drum bus` in
/// the modified tone, no `Drum bus` row, no row checked, `Set as default`, `Rename` and `Delete`
/// greyed, `Save` and `Save as` not. The mouse outside.
#[must_use]
pub fn preset_after_delete() -> Scene {
    let list = Step::PresetListLoaded {
        files: &PRESET_TAG_FILES,
        loaded: "Drum bus",
        default: Some("Lead vocal air"),
    };
    let deleted = Step::Deleted {
        files: &PRESET_AFTER_DELETE_FILES,
        default: Some("Lead vocal air"),
    };
    preset_scene("preset-after-delete", vec![list, deleted])
}

/// Scene `preset-delete-failed` (board `e4-delete-failed`, E-11): `Drum bus` loaded, its delete
/// failing (no preset folder): the list closed, the name as it was, the delete-failed message under it at
/// (488, 26).
#[must_use]
pub fn preset_delete_failed() -> Scene {
    let list = Step::PresetListLoaded {
        files: &PRESET_TAG_FILES,
        loaded: "Drum bus",
        default: Some("Lead vocal air"),
    };
    preset_scene("preset-delete-failed", vec![list, Step::Delete])
}

/// Scene `preset-delete-confirm` (board `e3-confirm`, E-6 – E-8): `Drum bus` loaded, the preset
/// list's `Delete` chosen: the list closed, the block asking `Delete the preset “Drum bus”?`
/// under the name at (488, 26), `Cancel` engaged, neither button pointed at. The mouse outside.
#[must_use]
pub fn preset_delete_confirm() -> Scene {
    let list = Step::PresetListLoaded {
        files: &PRESET_TAG_FILES,
        loaded: "Drum bus",
        default: Some("Lead vocal air"),
    };
    preset_scene("preset-delete-confirm", vec![list, Step::ChooseDelete])
}

/// The preset list's row index of `Delete` over [`PRESET_TAG_FILES`]: `Flat`, a separator, the
/// eight saved presets, a separator, `Save`, `Save as`, `Set as default`, `Rename`, `Delete`.
const TAG_FILES_DELETE_ROW: usize = 2 + PRESET_TAG_FILES.len() + 1 + 4;

/// Scene `preset-list-edit-rows` (board `e1-rows`, E-1): `Drum bus` loaded, the marker naming
/// `Lead vocal air`, the list open with `Rename` and `Delete` enabled, the pointer on `Delete`
/// (pointed at).
#[must_use]
pub fn preset_list_edit_rows() -> Scene {
    let step = Step::PresetListLoaded {
        files: &PRESET_TAG_FILES,
        loaded: "Drum bus",
        default: Some("Lead vocal air"),
    };
    let mut scene = preset_list_scene("preset-list-edit-rows", step);
    scene.state.cursor = Some(preset_row_centre(&PRESET_TAG_FILES, TAG_FILES_DELETE_ROW));
    scene
}

/// Scene `preset-list-edit-greyed` (board `e1-rows-greyed`, E-2): `Flat` loaded (checked), the
/// marker naming `Lead vocal air`, the list open with `Rename` and `Delete` greyed, the pointer
/// on the greyed `Rename` (no fill).
#[must_use]
pub fn preset_list_edit_greyed() -> Scene {
    let step = Step::PresetListLoaded {
        files: &PRESET_TAG_FILES,
        loaded: crate::preset::BUILT_IN,
        default: Some("Lead vocal air"),
    };
    let mut scene = preset_list_scene("preset-list-edit-greyed", step);
    let rename = TAG_FILES_DELETE_ROW - 1;
    scene.state.cursor = Some(preset_row_centre(&PRESET_TAG_FILES, rename));
    scene
}

/// Where `ld-button-pressed` holds its press: the light / dark button's centre column, row 12
/// (rev-ld "Scenes": "a left press held at (108, 12)").
pub const LD_BUTTON_PRESS: Point = Point::new(108.0, 12.0);
/// [`LD_BUTTON_PRESS`] into the light / dark item's block (24 × 19 at x 96, y 3 at every width,
/// left-anchored): its centre column, row 12.
pub const LD_IN_BLOCK: Vector = Vector::new(12.0, 9.0);

/// [`LD_BUTTON_PRESS`] in the product's default window, through the bar's layout.
#[must_use]
pub fn ld_button_press() -> Point {
    use crate::bar::layout::{Content, Icon};
    let ld = Content::Icon(Icon::LightDark);
    let item = Regions::PRODUCT.bar.items.iter().find(|i| i.content == ld);
    let block = item.map(|i| i.block_rect(PRODUCT_SIZE));
    block.map_or(Point::ORIGIN, |b| b.position() + LD_IN_BLOCK)
}

/// `ld-button-pressed` (rev-ld "Scenes"): a fresh instance, dark,
/// a left press held on the light / dark button at (108, 12): its block filled `chip_press`, the
/// sun over it in `ink_2`.
#[must_use]
pub fn ld_button_pressed() -> Scene {
    let state = SceneState {
        cursor: Some(ld_button_press()),
        held_press: Some(ld_button_press()),
        ..SceneState::default()
    };
    Scene {
        id: "ld-button-pressed",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// `output-meter-falling`: the empty display, mouse outside, with
/// [`MeterFeed::Falling`]: L's bar and hold mark at −6 dB, R's bar fallen to −19.5 dB under its
/// hold mark at +0.5 dB in its over state, L's not, the readout "+0.5" in its warning state.
/// A regression image (the look is SauceEQ's own).
#[must_use]
pub fn output_meter_falling() -> Scene {
    let state = SceneState {
        meter: MeterFeed::Falling,
        ..SceneState::default()
    };
    Scene {
        id: "output-meter-falling",
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// `output-meter-mono`: `output-meter-falling`'s empty display on a mono
/// instance, with [`MeterFeed::Mono`]: one track (x 10 … 18, the level side) in the stereo groove, its
/// bar at −6 dB, its hold mark at +0.5 dB in its over state, the readout "+0.5" in its warning
/// state; one used band (B1 Bell 1 kHz 0 dB Q1), so the flat 0 dB curves cross the meter's rows
/// and the mono mask shows (no curve column through the one track). A
/// regression image (the look is SauceEQ's own).
#[must_use]
pub fn output_meter_mono() -> Scene {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[0] = band(Shape::Bell, 12.0, 1000.0, 0.0, 1.0);
    let state = SceneState {
        snapshot,
        meter: MeterFeed::Mono,
        ..SceneState::default()
    };
    Scene {
        id: "output-meter-mono",
        // The product's default window (a fresh instance), not a reference read.
        size: Size::new(
            crate::window::DEFAULT_UI_SIZE.width as f32,
            crate::window::DEFAULT_UI_SIZE.height as f32,
        ),
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// Looks a scene up by id.
#[must_use]
pub fn by_id(id: &str) -> Option<Scene> {
    all().into_iter().find(|s| s.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regions::Regions;

    /// The ink fade scenes catch their fades where their ids say: the blocks at t 0.5 (615 ms
    /// after the deselecting click's first frame) and 0.25 (665 ms), the drawers at α 0.5.
    #[test]
    fn fade_ink_scenes_catch_the_fades_mid_way() {
        use crate::hoverpanel::Which;
        let want = [
            ("fade-block-dyn-mid", None, 0.5),
            ("fade-block-multi-mid", None, 0.5),
            ("fade-block-curve-mid", None, 0.5),
            ("fade-block-curve-quarter", None, 0.25),
            ("fade-analyzer-panel-mid", Some(Which::Analyzer), 0.5),
            ("fade-output-panel-mid", Some(Which::Output), 0.5),
        ];
        let scenes = fade_ink_scenes();
        assert_eq!(scenes.len(), want.len());
        for (scene, (id, drawer, value)) in scenes.iter().zip(want) {
            assert_eq!(scene.id, id);
            let app = scene.app();
            let got = match drawer {
                None => app.panel_fade(),
                Some(which) => app.hover.panels().shown(which).unwrap_or(0.0),
            };
            assert!((got - value).abs() < 1e-4, "{id}: {got}, want {value}");
            if drawer.is_some() {
                assert_eq!(app.panel_fade(), 0.0, "{id}: no band controls");
            } else {
                assert!(app.state().selection.bands().is_empty(), "{id}: deselected");
            }
        }
    }

    /// `size-list-open` has the size list open from the grip, where its rule puts
    /// it — right edge W − 4 = 1308, bottom H − 24 = 644 (2 px above the product's 21 × 22 grip
    /// zone, 1291 … 1312 × 646 … 668 at the default window, slice A2P-02's places) — with the
    /// pointer on the grip; the monitor reaches the lists.
    #[test]
    fn size_list_open_has_the_list_above_the_grip() {
        use crate::menus::context::{Laid, Target};
        use crate::menus::window_size;
        let s = size_list_open();
        let grip = window_size::grip(s.regions, s.size).expect("a grip");
        assert_eq!(
            (grip.x, grip.y, grip.width, grip.height),
            (1291.0, 646.0, 21.0, 22.0)
        );
        let app = s.app();
        let Some(Target::WindowSize(lists)) = app.context_menu().current().map(|o| o.target) else {
            panic!("the size list is open");
        };
        assert_eq!(lists.monitor, Some(DEFAULT_LIST_MONITOR));
        let laid = Laid::on(&window_size::rows(&lists), s.regions);
        let r = window_size::place(laid.size(), s.regions, s.size);
        assert_eq!((r.x + r.width, r.y + r.height), (1308.0, 644.0));
        assert!(window_size::on_grip(s.regions, s.size, grip_centre()));
        assert_eq!(by_id(s.id).as_ref(), Some(&s));
    }

    /// `scaling-list-open`'s pointer is on the size list's `Scaling` row; the
    /// two window scenes are the fresh instance at 920 × 384 and at 150 %.
    #[test]
    fn the_window_scenes_are_registered_as_described() {
        let s = scaling_list_open();
        assert_eq!(s.state.cursor, Some(scaling_row_centre()));
        assert_ne!(scaling_row_centre(), Point::ORIGIN);
        assert_eq!(by_id(s.id).as_ref(), Some(&s));
        let ninth = scaling_list_open_system_110();
        assert_eq!(ninth.state.cursor, Some(scaling_row_centre()));
        assert_eq!(by_id(ninth.id).as_ref(), Some(&ninth));
        let system = ninth.state.window.map(|w| w.system());
        assert_eq!(system, Some(crate::window::SystemScale::new(1.1)));
        let small = default_empty_smallest();
        assert_eq!((small.size, small.scale), (Size::new(920.0, 384.0), 1.0));
        let big = default_empty_150();
        assert_eq!((big.size, big.scale), (PRODUCT_SIZE, 1.5));
        for s in [small, big] {
            assert_eq!(s.state, SceneState::default());
            assert_eq!(by_id(s.id).as_ref(), Some(&s));
        }
    }

    /// Item 0: `context-menu-greyed` has the background menu open, the
    /// clipboard empty: "Paste" greyed (cannot be chosen), "Select all" enabled.
    #[test]
    fn context_menu_greyed_has_the_background_menu_with_paste_greyed() {
        use crate::menus::context::{Row, Target, items};
        let app = context_menu_greyed().app();
        let open = app.context_menu().current().map(|o| o.target);
        assert_eq!(open, Some(Target::Background));
        let rows = items::rows(app.state(), Target::Background);
        let enabled = |label: &str| {
            let row = rows.iter().find(|r| r.label() == Some(label));
            row.map(|r| matches!(r, Row::Action { enabled: true, .. }))
        };
        assert_eq!(enabled("Paste"), Some(false), "greyed");
        assert_eq!(enabled("Select all"), Some(true));
    }

    /// `help-menu-open` has the Help menu open, the previews off and the
    /// other four switches on, saved through the scene's backend; the pointer's move went nowhere.
    #[test]
    fn help_menu_open_has_the_menu_open_with_the_previews_off() {
        use crate::backend::{DisplaySwitch, DisplaySwitches};
        use crate::menus::context::Target;
        let scene = help_menu_open();
        // The `?` item is right-anchored: the press (1169, 12) at 1187 × 712 is W − 18; at the
        // default window it stands at (1294, 12), the same point of the item.
        let at = |window| {
            in_item(
                scene.regions,
                crate::bar::layout::HELP,
                HELP_IN_ITEM,
                window,
            )
        };
        assert_eq!(at(REFERENCE_SIZE), Point::new(1169.0, 12.0));
        assert_eq!(scene.state.cursor, Some(Point::new(1294.0, 12.0)));
        let app = scene.app();
        let open = app.context_menu().current().map(|o| o.target);
        assert!(matches!(open, Some(Target::Help(Some(_)))), "{open:?}");
        assert!(app.bar_state().help_open);
        let off = DisplaySwitches::default().with(DisplaySwitch::Previews, false);
        assert_eq!(app.state().switches, off);
        assert_eq!(app.backend().display_switches(), off);
        assert_eq!(app.state().hover, None);
    }

    /// Task WINDOW-SIZE-IN-HELP B2: the two `?` path scenes open `?` with the monitor's lists;
    /// `help-size-list-open` rests on `Window size` (row 7 of `?`, y 154 … 174 at x W − 194 …
    /// W − 4: centre (1213, 164.5) at the default window); `help-scaling-list-open` moves there
    /// first, then onto the size list's `Scaling` (y 246 … 266 under the four sizes, at x W − 328 …
    /// W − 196: centre (1050, 256.5)), and rests on the scaling list's first step (x W − 470 …
    /// W − 330: centre (912, 256.5)). Slice A2P-02's places at 1312: `?` 1118 … 1308, the size
    /// list 984 … 1116, the scaling list 842 … 982.
    /// `help-analyzer-colours-open` at 1312 × 668: the `?` menu 1118 … 1308, its `Analyzer
    /// colours` row y 175 … 195 (centre (1213, 185.5)), where the pointer moves first; the list
    /// beside it to its left at x W − 328 … W − 196 = 984 … 1116, its rows level from y 175, the
    /// pointer resting on `Prism` (y 217 … 237: centre (1050, 227.5)); the `?` menu open with its
    /// lists, the spectrum in Two-tone (the list's check).
    #[test]
    fn the_analyzer_colours_scene_is_registered_as_described() {
        use crate::graph::draw::analyzer::AnalyzerStyle;
        use crate::menus::context::Target;
        let scene = help_analyzer_colours_open();
        let [row, prism] = help_colours_rows_at(PRODUCT_SIZE, AnalyzerStyle::Prism);
        assert_eq!(row.center(), Point::new(1213.0, 185.5));
        assert_eq!(prism.center(), Point::new(1050.0, 227.5));
        assert_eq!(scene.state.moves, [row.center()]);
        assert_eq!(scene.state.cursor, Some(prism.center()));
        let app = scene.app();
        let open = app.context_menu().current().map(|o| o.target);
        assert!(matches!(open, Some(Target::Help(Some(_)))), "{open:?}");
        assert_eq!(app.analyzer_style(), AnalyzerStyle::Grey);
        assert_eq!(by_id(scene.id).as_ref(), Some(&scene));
    }

    #[test]
    fn the_help_path_scenes_are_registered_as_described() {
        use crate::menus::context::Target;
        let size = help_size_list_open();
        let scaling = help_scaling_list_open();
        let [window_size, on_scaling, step] = help_path_centres();
        assert_eq!(window_size, Point::new(1213.0, 164.5));
        assert_eq!(on_scaling, Point::new(1050.0, 256.5));
        assert_eq!(step, Point::new(912.0, 256.5));
        assert_eq!(
            (size.state.cursor, &size.state.moves[..]),
            (Some(window_size), &[][..])
        );
        assert_eq!(scaling.state.cursor, Some(step));
        assert_eq!(scaling.state.moves, [window_size, on_scaling]);
        for s in [size, scaling] {
            let app = s.app();
            let open = app.context_menu().current().map(|o| o.target);
            let Some(Target::Help(Some(lists))) = open else {
                panic!("{}: `?` open with its lists: {open:?}", s.id);
            };
            assert_eq!(lists.monitor, Some(DEFAULT_LIST_MONITOR));
            assert!(app.bar_state().help_open);
            assert_eq!(by_id(s.id).as_ref(), Some(&s));
        }
    }

    #[test]
    fn ids_are_unique_and_resolvable() {
        let scenes = all();
        let mut ids: Vec<&str> = scenes.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), scenes.len());
        for s in &scenes {
            assert_eq!(by_id(s.id).as_ref(), Some(s));
        }
        assert_eq!(by_id("bogus-id"), None);
    }

    /// `lasso-two-bands-held` replays the capture's gesture through the app and
    /// leaves it held: the rectangle from (592, 90) to (859, 352), no third band, B1 and B2
    /// selected with the panel on B2, no undo state. The
    /// corners are the capture's plot points (its plot starts at the window's (0, 0)): on the
    /// 1187 × 712 window's plot they are those points 25 rows down; in the scene's window, the
    /// same frequencies and levels ([`on_default_plot`]), and the rectangle spans them.
    #[test]
    fn lasso_two_bands_held_is_the_held_gesture() {
        use crate::graph::layout::{FreqView, Layout};
        let scene = lasso_two_bands_held();
        let app = scene.app();
        let state = app.state();
        let range = state.snapshot.display_range;
        let plot = Layout::new(REFERENCE_SIZE, scene.regions, range, FreqView::full()).plot();
        let (left, top) = (plot.x, plot.y);
        let corners = [LASSO_FROM, LASSO_TO];
        let reference = corners.map(|p| on_plot_in(scene.regions, p, range, REFERENCE_SIZE));
        let measured = [
            Point::new(left + 592.0, top + 90.0),
            Point::new(left + 859.0, top + 352.0),
        ];
        assert_eq!(reference, measured, "the capture's corners at 1187 × 712");
        let [from, to] = corners.map(|p| on_default_plot(scene.regions, p, range));
        assert_eq!(scene.state.cursor, Some(to));
        let rect = crate::model::state::LassoRect {
            x0: f64::from(from.x),
            y0: f64::from(from.y),
            x1: f64::from(to.x),
            y1: f64::from(to.y),
        };
        assert_eq!(state.lasso, Some(rect));
        assert_eq!(state.used_bands(), [band_id(0), band_id(1)]);
        assert_eq!(state.selection.bands(), &[band_id(0), band_id(1)]);
        let shown = crate::panel::Model::of(state).map(|m| (m.band, m.shown.freq_hz));
        assert_eq!(shown, Some((band_id(1), 3000.0)));
        assert!(!state.undo.can_undo());
    }

    /// Both range scenes open the drop-down on a fresh 12 dB instance with no
    /// undo state; the pointer on the "6 dB" row gives the display no hover (the layer takes it).
    #[test]
    fn range_dropdown_scenes_open_the_menu() {
        for s in range_dropdown_scenes() {
            let app = s.app();
            assert!(app.range_menu().is_open(), "{}", s.id);
            assert_eq!(app.state().snapshot, EqSnapshot::default());
            assert!(!app.state().undo.can_undo());
            assert_eq!(app.state().hover, None, "{}", s.id);
            assert_eq!(by_id(s.id).as_ref(), Some(&s));
        }
    }

    /// `slope-menu-hover-12` opens a Low Cut's slope menu at
    /// 18 dB/oct (row 7 of 11 current) and the menu's row rects put its pointer
    /// ([`slope_row_12_at`]) on the "12 dB/oct" row (row 8, two rows above the last; on the
    /// product's slope menu since the list form); the display beneath gets no hover there
    /// (the layer takes the pointer), with no undo state.
    #[test]
    fn slope_menu_hover_12_points_at_the_12_row_of_an_18_menu() {
        use crate::menus::{Item, MenuKind, Model, Spot};
        let s = slope_menu_hover_12();
        let app = s.app();
        assert_eq!(app.menus().kind(), Some(MenuKind::Slope));
        let m = Model::of(app.state(), &Regions::PRODUCT, app.menus()).expect("menu open");
        let place = m.place(s.size).expect("the panel fits");
        let at = s.state.cursor.expect("a pointer");
        assert_eq!(place.spot(at), Spot::Row(8));
        let interior = place.frame.row(8).dy;
        let ys = (place.origin.y + interior.0, place.origin.y + interior.1);
        // Row 8 of 11 lies two 21 px rows and the 6 px pad (block 4 + well 2) above the menu
        // block's last row (68 … 48 rows above it: rows from block y 6, no
        // line between them), which stands on the slope menu anchor's bottom row below the
        // band controls' top; their top is H − 157 and the anchor's bottom
        // is block y 3 (the rows through the layout).
        let top = crate::panel::buttons::top_row_on(s.size.height, &Regions::PRODUCT);
        let bottom = top + Regions::PRODUCT.panel_slope_menu.bottom;
        assert_eq!(ys, (bottom - 68.0, bottom - 48.0));
        assert_eq!(m.rows[8].item, Item::Slope(Slope::DbPerOct(12.0)));
        let current: Vec<Item> = m
            .rows
            .iter()
            .filter(|r| r.current)
            .map(|r| r.item)
            .collect();
        assert_eq!(current, [Item::Slope(Slope::DbPerOct(18.0))]);
        assert!(m.rows[7].current);
        assert_eq!(app.state().hover, None, "the menu takes the pointer");
        assert!(!app.state().undo.can_undo());
        assert_eq!(by_id(s.id).as_ref(), Some(&s));
    }

    #[test]
    fn default_empty_is_the_default_window_at_100_percent() {
        let s = default_empty();
        // 1312 × 668 @ 100 % (slice A2P-02: the product's default window).
        assert_eq!(s.size, Size::new(1312.0, 668.0));
        assert_eq!(s.scale, 1.0);
        assert_eq!(s.state.cursor, None);
        assert_eq!(s.state.snapshot, EqSnapshot::default());
        assert!(s.state.selection.is_empty());
        assert_eq!(s.state.hover, None);
    }

    #[test]
    fn range_scenes_carry_their_range() {
        // A fresh instance per range.
        let ids = [
            "range-3db-empty",
            "range-6db-empty",
            "range-12db-empty",
            "range-30db-empty",
        ];
        for (&range, id) in DisplayRange::ALL.iter().zip(ids) {
            let s = range_empty(range);
            assert_eq!((s.id, s.size, s.scale), (id, PRODUCT_SIZE, 1.0));
            assert_eq!(s.state.snapshot.display_range, range);
            assert_eq!(s.demo, None, "rendered through the app");
            assert_eq!(by_id(id).as_ref(), Some(&s));
        }
    }

    #[test]
    fn band_scenes_render_through_the_app() {
        // A band scene shows exactly what `SauceApp::view` draws.
        let set5 = DisplayRange::ALL.iter().map(|&r| set5_range(r));
        let bells = [
            bell1(true),
            bell1(false),
            cut_raised_q(),
            panel_bell_1k(),
            band_bypassed(),
            panel_multi_two(),
        ];
        for s in set5.chain(bells).chain(shape_scenes()).chain(bypass_pair()) {
            assert_eq!(s.demo, None, "{} renders through the app", s.id);
        }
    }

    /// The bypass pair is the measured state (bypassed and
    /// restored): one Bell 1 kHz 0 dB Q1 12 dB/oct, selected, mouse outside,
    /// at the default range; bypassed in the first, enabled in the second, nothing else apart.
    #[test]
    fn bypass_pair_is_the_trial_state() {
        let [off, on] = bypass_pair();
        assert_eq!(
            (off.id, on.id),
            ("band-bypassed-1k", "band-bypass-restored")
        );
        let b1 = on.state.snapshot.bands[0].params;
        assert_eq!(
            (b1.shape, b1.freq_hz, b1.gain_db, b1.q, b1.slope),
            (Shape::Bell, 1000.0, 0.0, 1.0, Slope::DbPerOct(12.0))
        );
        assert!(b1.enabled && !off.state.snapshot.bands[0].params.enabled);
        assert_eq!(on.state.snapshot.bands.iter().filter(|b| b.used).count(), 1);
        assert_eq!(on.state.snapshot.display_range, DisplayRange::Db12);
        assert_eq!(
            (on.state.selection.as_slice(), on.state.cursor),
            (&[band_id(0)][..], None)
        );
        let mut restored = off.clone();
        restored.id = on.id;
        restored.state.snapshot.bands[0].params.enabled = true;
        assert_eq!(restored, on);
    }

    /// The shape scenes hold their README state — B1 only, selected, the
    /// default 12 dB range, mouse outside.
    #[test]
    fn shape_scenes_match_their_readme_state() {
        let want = [
            ("notch-3k", Shape::Notch, 3000.0, 0.0),
            ("bandpass-1k", Shape::BandPass, 1000.0, 0.0),
            ("tiltshelf-1k-plus3", Shape::TiltShelf, 1000.0, 3.0),
            ("flattilt-1k-plus3", Shape::FlatTilt, 1000.0, 3.0),
            ("allpass-1k", Shape::AllPass, 1000.0, 0.0),
        ];
        for (s, (id, shape, freq_hz, gain_db)) in shape_scenes().iter().zip(want) {
            let b1 = s.state.snapshot.bands[0].params;
            assert_eq!(s.id, id);
            assert_eq!(
                (b1.shape, b1.freq_hz, b1.gain_db, b1.q),
                (shape, freq_hz, gain_db, 1.0)
            );
            assert_eq!(b1.slope, Slope::DbPerOct(12.0), "{id}");
            assert_eq!(s.state.snapshot.bands.iter().filter(|b| b.used).count(), 1);
            assert_eq!(s.state.snapshot.display_range, DisplayRange::Db12);
            assert_eq!(
                (s.state.selection.as_slice(), s.state.cursor),
                (&[band_id(0)][..], None)
            );
            assert_eq!(by_id(id).as_ref(), Some(s));
        }
    }

    /// The pink scene's post spectrum is the noise through SET5: B1 Low Cut 40 Hz 24 dB/oct puts
    /// post well below pre in the 23.4 Hz bin (the Hann leakage of the louder bins above softens
    /// the 18 dB the cut has there) and leaves them about equal at 1 kHz.
    #[test]
    fn analyzer_pink_post_carries_the_low_cut() {
        let app = analyzer_pink().app();
        let view = app.analyzer().expect("sources");
        let hz = |i: usize| view.bin_frequency_hz(i);
        let at = |bins: &[f32], f: f32| {
            let i = (0..bins.len()).min_by_key(|&i| (hz(i) - f).abs() as u32);
            bins[i.expect("bins")]
        };
        assert!(at(view.pre_bins(), 20.0) - at(view.post_bins(), 20.0) > 8.0);
        assert!((at(view.pre_bins(), 1000.0) - at(view.post_bins(), 1000.0)).abs() < 3.0);
    }

    #[test]
    fn app_mirrors_scene_state() {
        let mut scene = default_empty();
        let band = BandId::new(2).expect("id");
        scene.state.snapshot.band_mut(band).used = true;
        scene.state.selection = vec![band];
        scene.state.hover = Some(Hover::band(band));
        let app = scene.app();
        assert_eq!(app.state().snapshot, scene.state.snapshot);
        assert_eq!(app.state().selection.bands(), &[band]);
        assert_eq!(app.state().hover, Some(Hover::band(band)));
        assert_eq!(app.backend().read_all(), scene.state.snapshot);
    }

    // The undo scenes: the steps leave the history the spec names (create-dbl-1k-mid:
    // a 1 kHz 0 dB Bell, selected; create-click-25k: undone to the empty start), mouse outside.
    #[test]
    fn bar_undo_scenes_replay_their_history() {
        use crate::bar::BarState;
        let created = bar_undo(false).app();
        let state = created.state();
        let band = BandId::new(0).expect("id");
        assert_eq!(state.used_bands(), [band]);
        let p = state.snapshot.band(band).params;
        assert_eq!((p.shape, p.gain_db), (Shape::Bell, 0.0));
        assert!((p.freq_hz - 1000.0).abs() < 10.0, "{p:?}");
        assert_eq!(state.selection.bands(), &[band]);
        assert_eq!(state.hover, None, "mouse outside");
        let flags = |undo, redo, name| BarState {
            can_undo: undo,
            can_redo: redo,
            copy_lit: true,
            active_slot: crate::backend::SlotLetter::A,
            differs_from_preset: name,
            help_open: false,
        };
        assert_eq!(created.bar_state(), flags(true, false, true));
        assert_eq!(created.backend().read_all(), state.snapshot);

        let undone = bar_undo(true).app();
        assert_eq!(undone.state().snapshot, EqSnapshot::default());
        assert!(undone.state().selection.is_empty());
        assert_eq!(undone.bar_state(), flags(false, true, false));
        assert_eq!(undone.backend().read_all(), EqSnapshot::default());
    }

    fn scene_with_used(bands: &[u8]) -> Scene {
        let mut scene = default_empty();
        for &i in bands {
            let band = BandId::new(i).expect("id");
            scene.state.snapshot.band_mut(band).used = true;
        }
        scene
    }

    #[test]
    fn selection_is_applied_as_a_set() {
        let ids: Vec<BandId> = [4, 1, 7].iter().filter_map(|&i| BandId::new(i)).collect();
        let mut scene = scene_with_used(&[1, 4, 7]);
        scene.state.selection = ids.clone();
        assert_eq!(scene.check(), Ok(()));
        let app = scene.app();
        assert_eq!(app.state().selection.bands(), &[ids[1], ids[0], ids[2]]);
        assert_eq!(app.state().selection.anchor(), Some(ids[2]));
    }

    #[test]
    fn check_rejects_duplicate_and_unused_bands() {
        let one = BandId::new(1).expect("id");
        let five = BandId::new(5).expect("id");
        let mut scene = scene_with_used(&[1]);
        scene.state.selection = vec![one, one];
        let err = scene.check().expect_err("duplicate");
        assert!(err.contains("band 2 is selected twice"), "{err}");
        scene.state.selection = vec![one, five];
        let err = scene.check().expect_err("unused");
        assert!(err.contains("band 6 is not used"), "{err}");
    }

    /// The parameter display's fade after a pointer step cannot be run out
    /// without advancing an analyzer feed, so the two are refused together.
    #[test]
    fn check_rejects_pointer_steps_with_an_analyzer_feed() {
        let mut scene = analyzer_pink();
        scene.state.steps = vec![Step::Undo];
        assert_eq!(scene.check(), Ok(()));
        scene.state.steps = vec![Step::DoubleClick(Point::new(664.0, 331.0))];
        let err = scene.check().expect_err("pointer step");
        assert!(err.contains("cannot be settled"), "{err}");
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "invalid scene definition")]
    fn app_panics_on_duplicate_in_debug() {
        let one = BandId::new(1).expect("id");
        let mut scene = scene_with_used(&[1]);
        scene.state.selection = vec![one, one];
        let _ = scene.app();
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "invalid scene definition")]
    fn app_panics_on_unused_band_in_debug() {
        let mut scene = scene_with_used(&[]);
        scene.state.selection = vec![BandId::new(3).expect("id")];
        let _ = scene.app();
    }

    // The measured zoom: the strip pressed at x 664 and
    // dragged 150 px up shows 1 kHz at column 664 (664.42–664.46), the labels `300 400 500 600
    // 700 800 900 1k 2k`, and ×2.83 (916.9 px per decade). The scene's app holds that view: the
    // drag replayed through `SauceApp::update`, the pointer gone, nothing selected, no host call.
    #[test]
    fn zoom_1k_150_labels_and_the_1k_column() {
        use crate::graph::layout::Layout;
        // The measured view at the 1187 × 712 window, where it was read; the scene renders the
        // same drag at the default window.
        let scene = zoom_1k_150_in(REFERENCE_SIZE);
        let app = scene.app();
        let state = app.state();
        let layout = Layout::new(
            scene.size,
            &Regions::PRODUCT,
            state.snapshot.display_range,
            state.view,
        );
        let texts: Vec<_> = layout.freq_labels().map(|l| l.text).collect();
        let want = ["300", "400", "500", "600", "700", "800", "900", "1k", "2k"];
        assert_eq!(texts, want);
        let one_k = layout.x_of_freq(1000.0);
        assert!((664.42..=664.46).contains(&one_k), "1 kHz at x {one_k}");
        assert!((layout.px_per_decade() - 916.9).abs() < 0.5);
        assert!(state.selection.is_empty() && state.hover.is_none());
        assert_eq!(state.snapshot, scene.state.snapshot, "no parameter changed");
        assert!(state.undo.past.is_empty(), "no undo state");
        // The scene at the default window: the same ×2.83 about the 1 kHz line, whose column
        // stays the full view's 736.33 (slice A2P-02's map), within the press's 0.24 px.
        let product = zoom_1k_150().app();
        let s = product.state();
        let range = s.snapshot.display_range;
        let zoomed = Layout::new(PRODUCT_SIZE, &Regions::PRODUCT, range, s.view);
        let one_k = zoomed.x_of_freq(1000.0);
        assert!((736.0..=736.6).contains(&one_k), "1 kHz at x {one_k}");
        assert!(
            (s.view.zoom() - state.view.zoom()).abs() < 1e-3,
            "the same zoom"
        );
        assert!(s.selection.is_empty() && s.hover.is_none());
    }

    /// `output-meter-falling` is repeatable (two builds, the
    /// same draw key), its meter on the synthetic instants only. The rows at 712 px and 90 dB
    /// range (0 dB at row 54, 571 px per 90 dB): L −6 dB → 92.07 → row 92; R's bar −19.5 dB →
    /// 177.7 → row 178; R's hold +0.5 dB → 50.8 → the first inner row 51, in its over state; the
    /// readout "+0.5", in its warning state. The meter's loop still runs (R's bar falls on). The
    /// rows are counted from the plot's top (row 0 at the reference window), found on the
    /// scene's plot.
    #[test]
    fn output_meter_falling_is_repeatable() {
        use crate::graph::layout::{FreqView, Layout};
        use crate::meter::{MeterDraw, readout_text};
        // At the 1187 × 712 window, where the rows were read (the scene renders at the default
        // window).
        let scene = Scene {
            size: REFERENCE_SIZE,
            ..output_meter_falling()
        };
        let (a, b) = (scene.app(), scene.app());
        let key = a.meter_draw();
        assert_eq!(key, b.meter_draw(), "two builds, one key");
        let range = scene.state.snapshot.display_range;
        let plot = Layout::new(scene.size, scene.regions, range, FreqView::full()).plot();
        let row = |r: i32| Some(plot.y as i32 + r);
        assert_eq!(key.bars, [row(92), row(178)]);
        assert_eq!(key.holds, [row(92), row(51)]);
        assert_eq!(key.overs, [false, true], "R's over, 500 ms after it");
        assert!(key.warning());
        assert_eq!(readout_text(key.readout), "+0.5");
        assert!(!key.off && key != MeterDraw::default());
        let r = a.meter().channels()[1];
        assert!((r.bar_db - -19.5).abs() < 1e-3, "{}", r.bar_db);
        assert!(a.animating());
    }
}

/// Pixel tests on the band scenes.
#[cfg(all(test, feature = "render"))]
mod band_scene_tests {
    use super::*;
    use crate::graph::draw::nodes;
    use crate::graph::layout;
    use crate::scenes::render::{Rendered, render};

    fn px(img: &Rendered, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * img.width + x) * 4) as usize;
        [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]]
    }

    /// The layout `scene` renders on: its regions in its window at its range, full view.
    fn layout_of(scene: &Scene) -> layout::Layout {
        let range = scene.state.snapshot.display_range;
        layout::Layout::new(scene.size, scene.regions, range, layout::FreqView::full())
    }

    /// Pixel (`x`, `y`) counted from the top-left corner of `layout`'s plot: the sample points
    /// here were read at the reference window, whose plot starts at the window's (0, 0).
    fn plot_px(layout: &layout::Layout, (x, y): (u32, u32)) -> (u32, u32) {
        let plot = layout.plot();
        (plot.x as u32 + x, plot.y as u32 + y)
    }

    /// A bypassed band's dot is shown differently from the
    /// same dot enabled. In `band-bypassed` B2 (selected) is bypassed in the scene's model;
    /// rendered again with B2 enabled, at least 20 of the 49 pixels within 4 px of B2's centre
    /// (`nodes::centre` on the scene's layout; today (366, 221)) differ. Radius 4 is the dot's
    /// own body in both frames (today's disc is opaque to radius 5.5), so neither the summed
    /// curve, which moves when B2 is bypassed, nor B2's fill reaches these pixels. The disc
    /// colour rule keeps its own test (`nodes::tests::bypassed_disc_colour`).
    #[test]
    fn bypassed_node_pixels() {
        let bypassed = band_bypassed();
        let b2 = bypassed.state.snapshot.bands[1];
        assert!(
            b2.used && !b2.params.enabled,
            "B2 bypassed in the scene's model"
        );
        assert_eq!(bypassed.state.selection, vec![band_id(1)], "B2 selected");
        let mut enabled = band_bypassed();
        enabled.state.snapshot.bands[1].params.enabled = true;
        let off = render(&bypassed).expect("render");
        let on = render(&enabled).expect("render");
        let c = nodes::centre(&b2.params, &layout_of(&bypassed));
        let (cx, cy) = (c.x.floor() as i32, c.y.floor() as i32);
        let body = (-4..=4i32)
            .flat_map(|dy| (-4..=4i32).map(move |dx| (dx, dy)))
            .filter(|(dx, dy)| dx * dx + dy * dy <= 16)
            .map(|(dx, dy)| ((cx + dx) as u32, (cy + dy) as u32));
        let differ = body
            .filter(|&(x, y)| px(&off, x, y) != px(&on, x, y))
            .count();
        assert!(
            differ >= 20,
            "B2's dot around ({cx}, {cy}): {differ} of 49 pixels differ bypassed / enabled"
        );
    }

    /// The "selected, bypassed" state,
    /// in `hp-12db-100hz-bypassed`: the bypassed Low Cut's curve lies at 0 dB and its area
    /// runs to the plot's bottom, one flat fill of B1's pop at the bypassed α. At (700, 460) —
    /// between the 1 kHz (664) and 2 kHz (762) columns and the −9 and −12 dB rows, away from the
    /// curve, the dot and the panel — every pixel of the 5 × 5 block is the pop at
    /// [`FILL_BYPASSED`](crate::theme::FILL_BYPASSED) over the ground (dark), and at the light
    /// palette's `fill_bypassed` over its ground (light), ± 1 per channel (the point a plot point,
    /// found on the scene's plot). The state's values
    /// (0.09 / 0.10) are pinned too, so a changed `FILL_BYPASSED` fails here, not only in
    /// `ds2_tests::tokens_idle_curve`.
    #[test]
    fn x4_selected_bypassed_cut_fill_is_pop_at_fill_bypassed() {
        use crate::scenes::render::{Backend, render_in};
        use crate::theme::{FILL_BYPASSED, LIGHT, Mode, Palette};

        // At the 1187 × 712 window, where the point (700, 460) and the ground's 712 rows were read
        // (the scene renders at the product's default window; the fill does not depend on it).
        let scene = Scene {
            size: REFERENCE_SIZE,
            ..hp_12db_100hz_bypassed()
        };
        let b1 = scene.state.snapshot.bands[0];
        assert_eq!(
            (
                b1.params.shape,
                b1.params.freq_hz,
                b1.params.slope,
                b1.params.q
            ),
            (Shape::LowCut, 100.0, Slope::DbPerOct(12.0), 1.0),
            "Low Cut 100 Hz 12 dB/oct, the default Q"
        );
        assert!(b1.used && !b1.params.enabled, "used and bypassed");
        assert_eq!(
            scene.state.snapshot.bands.iter().filter(|b| b.used).count(),
            1
        );
        assert_eq!(
            (
                scene.state.selection.as_slice(),
                scene.state.snapshot.display_range
            ),
            (&[band_id(0)][..], DisplayRange::Db12),
            "selected, 12 dB range"
        );
        // Table F, l. 281: `FILL_BYPASSED` 0.09 dark / 0.10 light.
        assert_eq!(
            [FILL_BYPASSED, LIGHT.fill_bypassed].map(f32::to_bits),
            [0.09_f32, 0.10].map(f32::to_bits),
            "table F's selected-and-bypassed α"
        );

        let (x, y) = plot_px(&layout_of(&scene), (700, 460));
        let expect = |p: &Palette, a: f32| {
            let (pop, ground) = (p.band_pop(0), p.display_bg_at(y as f32 / 712.0));
            [(pop.r, ground.r), (pop.g, ground.g), (pop.b, ground.b)]
                .map(|(f, g)| (g + a * (f - g)) * 255.0)
        };
        for (mode, palette, a) in [
            (Mode::Dark, &crate::theme::DARK, FILL_BYPASSED),
            (Mode::Light, &LIGHT, LIGHT.fill_bypassed),
        ] {
            let img = render_in(&scene, Backend::TinySkia, mode).expect("render");
            let want = expect(palette, a);
            for (dx, dy) in (0..5).flat_map(|i| (0..5).map(move |j| (i, j))) {
                let got = px(&img, x - 2 + dx, y - 2 + dy);
                let near = (0..3).all(|c| (f32::from(got[c]) - want[c]).abs() <= 1.0);
                assert!(
                    near,
                    "{mode:?} at ({}, {}): {got:?}, want {want:?}",
                    x - 2 + dx,
                    y - 2 + dy
                );
            }
        }
    }
}
