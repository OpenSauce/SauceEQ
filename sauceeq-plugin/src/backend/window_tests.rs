//! The window's saved forms and choices through the backend. Every settings file lives in a
//! folder of its own under `std::env::temp_dir()`, removed at the end ([`TempFolder`]); no test
//! reads or writes the user's folder or sets an environment variable, and none opens a window or
//! an X connection (the window and the monitor query are fakes).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;

use nice_plug::editor::dpi::NativeSize;
use nice_plug::params::internals::ParamPtr;
use nice_plug::prelude::{GuiContextInner, Params, PluginApi, PluginState};
use sauceeq_ui::settings::Settings;
use sauceeq_ui::window::{Saved, Step, SystemScale};

use super::*;

/// A host that takes nothing (the window tests make no host-parameter calls).
struct NoHost;

impl GuiContextInner for NoHost {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Standalone
    }
    unsafe fn raw_begin_set_parameter(&self, _: ParamPtr) {}
    unsafe fn raw_set_parameter_normalized(&self, _: ParamPtr, _: f32) {}
    unsafe fn raw_end_set_parameter(&self, _: ParamPtr) {}
    fn get_state(&self) -> PluginState {
        PluginState {
            version: String::new(),
            params: BTreeMap::new(),
            fields: BTreeMap::new(),
        }
    }
    fn set_state(&self, _: PluginState) {}
    fn request_restart(&self) {}
}

/// A settings folder under the system temp dir, removed on drop.
struct TempFolder {
    root: PathBuf,
}

impl TempFolder {
    fn new(tag: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "sauceeq-window-test-{}-{tag}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        TempFolder { root }
    }

    fn file(&self) -> SettingsFile {
        SettingsFile::in_folder(self.root.join("sauceeq"))
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A window that follows a request (`follows`) or keeps its size, and records the requests.
struct FakeWindow {
    physical: Arc<Mutex<PhysicalSize>>,
    follows: bool,
    zoom: f64,
    requests: Arc<Mutex<Vec<UiSize>>>,
}

impl WindowPort for FakeWindow {
    fn physical(&self) -> PhysicalSize {
        *lock(&self.physical)
    }
    fn request_size(&self, size: UiSize) {
        lock(&self.requests).push(size);
        if self.follows {
            *lock(&self.physical) = PhysicalSize {
                width: size.width * self.zoom,
                height: size.height * self.zoom,
            };
        }
    }
}

fn ui(width: f64, height: f64) -> UiSize {
    UiSize { width, height }
}

fn px(width: f64, height: f64) -> PhysicalSize {
    PhysicalSize { width, height }
}

fn step(percent: u16) -> Scaling {
    Scaling::Step(Step::from_percent(percent).expect("a step on the list"))
}

fn sys(s: f64) -> SystemScale {
    SystemScale::new(s)
}

/// An instance's model, opened at system scale `s` with `size`.
fn model_at(s: f64, size: UiSize) -> Arc<WindowModel> {
    let model = Arc::new(WindowModel::new(size));
    model.window_opened(s);
    model
}

/// One open of the editor over `params` and `model`, writing defaults to `file`.
fn open(
    params: &Arc<SauceEqParams>,
    model: &Arc<WindowModel>,
    file: Option<SettingsFile>,
) -> PluginBackend {
    PluginBackend::new(Arc::clone(params), GuiContext::new(Arc::new(NoHost)))
        .with_window_model(Arc::clone(model), file)
}

/// The `ui` map's window keys.
fn keys(params: &SauceEqParams) -> Vec<(String, f64)> {
    lock(&params.ui_state)
        .iter()
        .filter(|(k, _)| k.starts_with("window_"))
        .map(|(k, &v)| (k.clone(), v))
        .collect()
}

/// A new instance's restore: no session keys, the defaults from `file` at system scale `s`.
fn new_instance(file: &SettingsFile, s: f64) -> WindowState {
    let model = WindowModel::new(DEFAULT_UI_SIZE);
    model.restore(Saved::default(), Some(s), |system| {
        file.read().window.saved(system)
    });
    model.state()
}

#[test]
fn a_backend_without_a_window_reports_the_default_and_no_monitor() {
    let params = Arc::new(SauceEqParams::default());
    let be = PluginBackend::new(params, GuiContext::new(Arc::new(NoHost)));
    let st = be.window_state();
    assert_eq!(st.size(), ui(1312.0, 668.0));
    assert_eq!(st.scaling(), Scaling::MonitorDefault);
    assert_eq!(be.monitor_size(), None, "no query given: unknown");
    // A choice without a window still takes (the model is the instance's), clamped.
    assert_eq!(be.choose_size(ui(400.0, 200.0)).size(), ui(920.0, 384.0));
}

#[test]
fn the_monitor_size_is_the_querys_answer() {
    let params = Arc::new(SauceEqParams::default());
    let be = PluginBackend::new(params, GuiContext::new(Arc::new(NoHost)))
        .with_monitor_query(|_| Some((2560, 1440)));
    assert_eq!(be.monitor_size(), Some(px(2560.0, 1440.0)));
}

/// Review condition 5: the keys are written on the window thread through the backend, finite
/// only, into the copy seen too (no generation bump), and the `ui` field still saves and loads.
#[test]
fn session_keys_are_written_finite_and_never_bump() {
    let params = Arc::new(SauceEqParams::default());
    let model = model_at(1.0, DEFAULT_UI_SIZE);
    let be = open(&params, &model, None);
    be.window_changed();
    assert_eq!(
        keys(&params),
        [
            ("window_h".to_owned(), 668.0),
            ("window_scaling".to_owned(), 0.0),
            ("window_w".to_owned(), 1312.0),
        ]
    );
    assert!(!be.poll_host(), "the backend's own keys are no host change");
    // An edge drag, then sizes that are not sizes: the model keeps its sides; nothing
    // non-finite reaches the map.
    model.window_resized(1.0, ui(1400.5, 800.25));
    be.window_changed();
    for bad in [f64::NAN, f64::INFINITY, -1.0, 0.0] {
        model.window_resized(1.0, ui(bad, bad));
        be.window_changed();
    }
    assert_eq!(
        keys(&params),
        [
            ("window_h".to_owned(), 800.25),
            ("window_scaling".to_owned(), 0.0),
            ("window_w".to_owned(), 1400.5),
        ]
    );
    assert!(lock(&params.ui_state).values().all(|v| v.is_finite()));
    assert!(!be.poll_host());
    // The `ui` field saves as JSON numbers (no `null`) and a new instance loads every key.
    let fields = params.serialize_fields();
    assert!(!fields["ui"].contains("null"), "{}", fields["ui"]);
    let restored = SauceEqParams::default();
    restored.deserialize_fields(&fields);
    assert_eq!(keys(&restored), keys(&params));
    let session = Saved::from_session(|k| lock(&restored.ui_state).get(k).copied());
    assert_eq!(
        session,
        Saved {
            width: Some(1400.5),
            height: Some(800.25),
            scaling: Some(Scaling::MonitorDefault),
        }
    );
}

/// A session saved before the window keys existed (its `ui` keys, no window keys; its two persist fields)
/// loads without a panic and opens at the defaults: the settings file's entry for the scale, else
/// 1187 × 712 at the monitor's default.
#[test]
fn a_session_saved_by_1a6449f9_loads() {
    let old_ui = r#"{"analyzer_freeze":0.0,"analyzer_post":1.0,"analyzer_pre":1.0,"analyzer_range":1.0,"analyzer_resolution":2.0,"analyzer_speed":2.0,"analyzer_tilt":4.5,"display_range":2.0,"metering":1.0,"piano_display":0.0,"switch_auto_range":1.0,"switch_param_box":1.0,"switch_previews":1.0}"#;
    let fields = BTreeMap::from([
        ("preset".to_owned(), "null".to_owned()),
        ("ui".to_owned(), old_ui.to_owned()),
    ]);
    let params = SauceEqParams::default();
    params.deserialize_fields(&fields);
    assert_eq!(lock(&params.ui_state).get("analyzer_tilt"), Some(&4.5));
    let session = Saved::from_session(|k| lock(&params.ui_state).get(k).copied());
    assert_eq!(session, Saved::default(), "no window keys");
    // No settings file: the default.
    let model = WindowModel::new(DEFAULT_UI_SIZE);
    assert!(model.needs_restore(&session));
    model.restore(session, None, |_| Saved::default());
    assert_eq!(model.state(), WindowState::default());
    assert!(!model.needs_restore(&session), "restored once");
    // A settings file with an entry for 1.0: that entry.
    let t = TempFolder::new("1a6449f9");
    let file = t.file();
    let chosen = WindowState::default()
        .resized(ui(1300.0, 700.0))
        .with_scaling(step(125))
        .expect("fits");
    file.update(|s| s.window.record(&chosen)).expect("written");
    let model = WindowModel::new(DEFAULT_UI_SIZE);
    model.restore(session, None, |system| file.read().window.saved(system));
    assert_eq!(model.state(), chosen);
}

/// The last size the user set — by the list or an edge drag —
/// opens the next new instance; a reloaded session opens at its own size.
#[test]
fn chosen_size_is_new_instance_default() {
    let t = TempFolder::new("chosen");
    let file = t.file();
    assert_eq!(
        new_instance(&file, 1.0),
        WindowState::default(),
        "nothing set yet"
    );
    // A size from the list: written at once.
    let params = Arc::new(SauceEqParams::default());
    let model = model_at(1.0, DEFAULT_UI_SIZE);
    let be = open(&params, &model, Some(file.clone()));
    be.choose_size(ui(1400.0, 800.0));
    let next = new_instance(&file, 1.0);
    assert_eq!(
        (next.size(), next.scaling()),
        (ui(1400.0, 800.0), Scaling::MonitorDefault)
    );
    // An edge drag: written once it has settled for 0.5 s, the window still
    // open; not before.
    model.window_resized(1.0, ui(1600.0, 900.0));
    let t0 = Instant::now();
    be.window_changed_at(t0);
    be.window_changed_at(t0 + Duration::from_millis(499));
    assert_eq!(
        new_instance(&file, 1.0).size(),
        ui(1400.0, 800.0),
        "not yet"
    );
    be.window_changed_at(t0 + Duration::from_millis(500));
    assert_eq!(
        new_instance(&file, 1.0).size(),
        ui(1600.0, 900.0),
        "settled, window open"
    );
    drop(be);
    assert_eq!(new_instance(&file, 1.0).size(), ui(1600.0, 900.0));
    // The session keeps its own size: a reload restores it, whatever the file says since.
    let session = Saved::from_session(|k| lock(&params.ui_state).get(k).copied());
    assert_eq!(session.width, Some(1600.0));
    let other = Arc::new(SauceEqParams::default());
    let other_model = model_at(1.0, DEFAULT_UI_SIZE);
    open(&other, &other_model, Some(file.clone())).choose_size(ui(1000.0, 500.0));
    assert_eq!(new_instance(&file, 1.0).size(), ui(1000.0, 500.0));
    let reloaded = WindowModel::new(DEFAULT_UI_SIZE);
    reloaded.restore(session, Some(1.0), |_| {
        panic!("a complete session never reads the defaults")
    });
    assert_eq!(reloaded.state().size(), ui(1600.0, 900.0));
    // A window opened and closed without a change leaves the default alone.
    let idle = model_at(1.0, ui(1234.0, 567.0));
    drop(open(
        &Arc::new(SauceEqParams::default()),
        &idle,
        Some(file.clone()),
    ));
    assert_eq!(new_instance(&file, 1.0).size(), ui(1000.0, 500.0));
}

/// One default per system scale value — a choice at 1.0 and another at
/// 2.0 are kept apart, and each new instance opens at its own scale's.
#[test]
fn one_default_per_system_scale() {
    let t = TempFolder::new("per-scale");
    let file = t.file();
    let params = Arc::new(SauceEqParams::default());
    let on1 = model_at(1.0, DEFAULT_UI_SIZE);
    let be1 = open(&params, &on1, Some(file.clone()));
    assert!(be1.choose_step(step(150)));
    be1.choose_size(ui(1300.0, 750.0));
    let on2 = model_at(2.0, DEFAULT_UI_SIZE);
    let be2 = open(&params, &on2, Some(file.clone()));
    be2.choose_size(ui(1000.0, 600.0));
    let at1 = new_instance(&file, 1.0);
    assert_eq!(
        (at1.size(), at1.scaling(), at1.system()),
        (ui(1300.0, 750.0), step(150), sys(1.0))
    );
    let at2 = new_instance(&file, 2.0);
    assert_eq!(
        (at2.size(), at2.scaling(), at2.system()),
        (ui(1000.0, 600.0), Scaling::MonitorDefault, sys(2.0))
    );
    // A scale with no choice yet: the default there.
    assert_eq!(
        new_instance(&file, 1.25),
        WindowState::default().rescaled(sys(1.25))
    );
    let on_disk = Settings::parse(&std::fs::read_to_string(file.path()).expect("written"));
    assert_eq!(on_disk.window.saved(sys(1.0)).scaling, Some(step(150)));
    assert_eq!(
        on_disk.window.saved(sys(2.0)).scaling,
        Some(Scaling::MonitorDefault)
    );
}

/// The B1 report's note (a): a restore reads the desktop's scale before sizing, so a saved size
/// that fit at 1.0 opens clamped under the ceiling when the scale has risen (4000 × 2 = 8000 at
/// 2.0 fits; 5000 × 2 would be 10 000 px: 4096 UI units).
#[test]
fn a_restored_size_is_clamped_at_the_scale_it_opens_at() {
    let session = Saved {
        width: Some(5000.0),
        height: Some(3000.0),
        scaling: Some(Scaling::MonitorDefault),
    };
    let model = WindowModel::new(DEFAULT_UI_SIZE);
    model.restore(session, Some(2.0), |_| Saved::default());
    let st = model.state();
    assert_eq!(st.system(), sys(2.0));
    assert_eq!(st.size(), ui(4096.0, 3000.0));
    assert_eq!(model.native_size(), NativeSize::new(8192, 6000));
    // The size asked for is kept: at 1.0 it comes back whole.
    model.window_opened(1.0);
    assert_eq!(model.state().size(), ui(5000.0, 3000.0));
}

/// A host that keeps its window after a step choice keeps the
/// physical size; the scaling applies and the UI size becomes the window's ÷ the new scale. A
/// window that follows is left alone; nothing settles before the host's round trip
/// ([`CHOICE_WAIT`]).
#[test]
fn a_step_the_host_ignores_keeps_the_physical_size() {
    let t = TempFolder::new("ignored");
    let params = Arc::new(SauceEqParams::default());
    let model = model_at(1.0, ui(1800.0, 1000.0));
    let requests = Arc::new(Mutex::new(Vec::new()));
    let window = FakeWindow {
        physical: Arc::new(Mutex::new(px(1800.0, 1000.0))),
        follows: false,
        zoom: 1.0,
        requests: Arc::clone(&requests),
    };
    let be = open(&params, &model, Some(t.file())).with_window_port(Box::new(window));
    let before = Instant::now();
    assert!(be.choose_step(step(150)));
    assert_eq!(
        model.state().size(),
        ui(1800.0, 1000.0),
        "asked: 2700 × 1500"
    );
    be.window_changed_at(Instant::now());
    assert_eq!(model.state().size(), ui(1800.0, 1000.0), "within the wait");
    // Just inside the wait (the host's round trip, 250 ms): still nothing.
    be.window_changed_at(before + Duration::from_millis(240));
    assert_eq!(model.state().size(), ui(1800.0, 1000.0), "within 240 ms");
    be.window_changed_at(Instant::now() + CHOICE_WAIT);
    let st = model.state();
    assert_eq!(
        (st.size(), st.scaling()),
        (ui(1200.0, 1000.0 / 1.5), step(150))
    );
    assert!(same_px(st.physical_size(), px(1800.0, 1000.0)));
    // The kept size is the session's and the new-instance default.
    let session = Saved::from_session(|k| lock(&params.ui_state).get(k).copied());
    assert_eq!(session.width, Some(1200.0));
    assert_eq!(new_instance(&t.file(), 1.0).size(), st.size());
    assert!(
        lock(&requests).is_empty(),
        "a step asks through the zoom, not a size"
    );
    // Settled once: a later update changes nothing.
    be.window_changed_at(Instant::now() + CHOICE_WAIT * 10);
    assert_eq!(model.state(), st);
}

#[test]
fn a_size_the_window_follows_stays_and_is_asked_for_clamped() {
    let params = Arc::new(SauceEqParams::default());
    let model = model_at(1.0, DEFAULT_UI_SIZE);
    let requests = Arc::new(Mutex::new(Vec::new()));
    let window = FakeWindow {
        physical: Arc::new(Mutex::new(px(1187.0, 712.0))),
        follows: true,
        zoom: 1.0,
        requests: Arc::clone(&requests),
    };
    let be = open(&params, &model, None).with_window_port(Box::new(window));
    let st = be.choose_size(ui(900.0, 2000.0));
    assert_eq!(st.size(), ui(920.0, 2000.0), "at least the minimum");
    assert_eq!(*lock(&requests), [ui(920.0, 2000.0)]);
    be.window_changed_at(Instant::now() + CHOICE_WAIT);
    assert_eq!(
        model.state(),
        st,
        "the window has the size: nothing settles"
    );
    // A step past the ceiling is refused and changes nothing: 2000 × 3 = 6000, 5000 × 2 = 10 000.
    let big = be.choose_size(ui(5000.0, 2000.0));
    assert!(!be.choose_step(step(200)));
    assert_eq!(model.state(), big);
}

/// A settings folder that cannot be
/// written (here: a file where the folder should be) leaves the choice in place, writes the
/// session keys, and shows or panics nothing.
#[test]
fn an_unwritable_settings_folder_changes_nothing_but_the_file() {
    let t = TempFolder::new("unwritable");
    std::fs::create_dir_all(&t.root).expect("root");
    std::fs::write(t.root.join("sauceeq"), b"not a folder").expect("a file in the way");
    let params = Arc::new(SauceEqParams::default());
    let model = model_at(1.0, DEFAULT_UI_SIZE);
    let be = open(&params, &model, Some(t.file()));
    assert_eq!(be.choose_size(ui(1400.0, 800.0)).size(), ui(1400.0, 800.0));
    assert!(be.choose_step(step(125)));
    drop(be);
    assert_eq!(model.state().scaling(), step(125));
    assert_eq!(lock(&params.ui_state).get("window_w"), Some(&1400.0));
    assert_eq!(t.file().read(), Settings::default());
}

/// An open that itself changes the model's
/// size (a re-clamp at the real system scale, a host framing the window) is not a user change —
/// the close compares with the state after the open settled and records no default.
#[test]
fn an_open_that_changes_the_size_records_no_default() {
    let t = TempFolder::new("open-size");
    let file = t.file();
    let params = Arc::new(SauceEqParams::default());
    open(&params, &model_at(1.0, DEFAULT_UI_SIZE), Some(file.clone()))
        .choose_size(ui(1000.0, 500.0));
    let model = model_at(1.0, DEFAULT_UI_SIZE);
    let be = open(&params, &model, Some(file.clone()));
    model.window_resized(1.0, ui(1234.0, 567.0));
    be.window_open_settled();
    drop(be);
    assert_eq!(
        new_instance(&file, 1.0).size(),
        ui(1000.0, 500.0),
        "the other instance's choice stays the default"
    );
    // Without the settle the same open would have recorded its size (the bug's shape).
    let model = model_at(1.0, DEFAULT_UI_SIZE);
    let be = open(&params, &model, Some(file.clone()));
    model.window_resized(1.0, ui(1234.0, 567.0));
    drop(be);
    assert_eq!(new_instance(&file, 1.0).size(), ui(1234.0, 567.0));
}

/// The settings file's writes since the last call: 1 if it was written (then removed, so the
/// next write shows), else 0.
fn writes(file: &SettingsFile) -> usize {
    let path = file.path();
    if path.exists() {
        std::fs::remove_file(&path).expect("removed");
        1
    } else {
        0
    }
}

/// An edge drag in many steps (one `Resized` per frame, 1/64 s apart)
/// writes the settings file once, 0.5 s after its last step; the clock restarts at every step;
/// a close after the settle writes nothing more; a change after the settle is written by the
/// close.
#[test]
fn a_settle_pending_holds_the_frames_until_one_update_after_the_settle() {
    // The editor subscribes to frame ticks while `settle_pending`, so a drag
    // settles with the host idle; the wake must stop again once it has.
    let t = TempFolder::new("drag-pending");
    let file = t.file();
    let params = Arc::new(SauceEqParams::default());
    let model = model_at(1.0, DEFAULT_UI_SIZE);
    let be = open(&params, &model, Some(file.clone()));
    be.window_open_settled();
    let t0 = Instant::now();
    be.window_changed_at(t0);
    assert!(!be.settle_pending(), "no change since the open: no wake");
    model.window_resized(1.0, ui(1400.0, 800.0));
    be.window_changed_at(t0);
    assert!(be.settle_pending(), "a drag step: the wake runs");
    be.window_changed_at(t0 + Duration::from_millis(499));
    assert!(be.settle_pending(), "not settled yet");
    be.window_changed_at(t0 + Duration::from_millis(500));
    assert_eq!(writes(&file), 1, "settled by a frame tick's update");
    assert!(!be.settle_pending(), "settled: the wake stops");
    be.window_changed_at(t0 + Duration::from_millis(516));
    assert!(!be.settle_pending(), "and stays stopped");
    assert_eq!(writes(&file), 0, "settled once");
}

#[test]
fn a_drag_in_many_steps_writes_the_file_once() {
    let t = TempFolder::new("drag-steps");
    let file = t.file();
    let params = Arc::new(SauceEqParams::default());
    let model = model_at(1.0, DEFAULT_UI_SIZE);
    let be = open(&params, &model, Some(file.clone()));
    be.window_open_settled();
    let t0 = Instant::now();
    let frame = Duration::from_micros(15_625);
    let mut last = t0;
    for i in 0..40_u32 {
        model.window_resized(
            1.0,
            ui(1187.0 + f64::from(i) * 10.0, 712.0 + f64::from(i) * 5.0),
        );
        last = t0 + frame * i;
        be.window_changed_at(last);
        assert_eq!(writes(&file), 0, "no write during the drag (step {i})");
    }
    // Idle updates (host polls) inside the interval: still nothing.
    be.window_changed_at(last + Duration::from_millis(250));
    be.window_changed_at(last + Duration::from_millis(499));
    assert_eq!(writes(&file), 0, "0.499 s after the last step");
    be.window_changed_at(last + Duration::from_millis(500));
    assert_eq!(
        new_instance(&file, 1.0).size(),
        ui(1577.0, 907.0),
        "the last step"
    );
    assert_eq!(writes(&file), 1, "settled: one write");
    be.window_changed_at(last + Duration::from_millis(1000));
    be.window_changed_at(last + Duration::from_secs(5));
    assert_eq!(writes(&file), 0, "settled once");
    // A second drag after the settle, closed before it settles: the close writes it.
    model.window_resized(1.0, ui(1500.0, 850.0));
    be.window_changed_at(last + Duration::from_secs(6));
    assert_eq!(writes(&file), 0, "not yet");
    drop(be);
    assert_eq!(new_instance(&file, 1.0).size(), ui(1500.0, 850.0));
    assert_eq!(writes(&file), 1, "the close records the unsettled change");
}

/// A host's resize while a list choice waits for the window
/// ([`CHOICE_WAIT`]) is recorded once — by the choice's settle, as the size the window kept —
/// and never again by the drag settle or the close.
#[test]
fn a_host_resize_during_a_choice_is_recorded_once() {
    let t = TempFolder::new("choice-resize");
    let file = t.file();
    let params = Arc::new(SauceEqParams::default());
    let model = model_at(1.0, DEFAULT_UI_SIZE);
    let physical = Arc::new(Mutex::new(px(1187.0, 712.0)));
    let window = FakeWindow {
        physical: Arc::clone(&physical),
        follows: false,
        zoom: 1.0,
        requests: Arc::new(Mutex::new(Vec::new())),
    };
    let be = open(&params, &model, Some(file.clone())).with_window_port(Box::new(window));
    // The choice stamps the clock itself. `before` is never later than that stamp and `t0` never
    // earlier, so the two steps below do not depend on how long this test takes to run.
    let before = Instant::now();
    be.choose_size(ui(1400.0, 800.0));
    let t0 = Instant::now();
    assert_eq!(new_instance(&file, 1.0).size(), ui(1400.0, 800.0));
    assert_eq!(writes(&file), 1, "the choice: written at once");
    // The host sizes the window to 1300 × 750 instead, within the tick.
    *lock(&physical) = px(1300.0, 750.0);
    model.window_resized(1.0, ui(1300.0, 750.0));
    be.window_changed_at(before);
    assert_eq!(writes(&file), 0, "within the tick: nothing");
    be.window_changed_at(t0 + CHOICE_WAIT);
    assert_eq!(model.state().size(), ui(1300.0, 750.0));
    assert_eq!(new_instance(&file, 1.0).size(), ui(1300.0, 750.0));
    assert_eq!(writes(&file), 1, "the size the window kept: written once");
    be.window_changed_at(t0 + CHOICE_WAIT + Duration::from_millis(500));
    be.window_changed_at(t0 + Duration::from_secs(5));
    drop(be);
    assert_eq!(writes(&file), 0, "not recorded twice");
}
