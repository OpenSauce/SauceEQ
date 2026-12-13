//! A new instance and the default preset, and a host restore over an instance started from one.
//!
//! Every store here is a directory of its own under the system temp dir ([`TempStore`]), removed
//! at the end. No test reads the user's configuration: every construction passes `None` or a
//! `TempStore` (`no_test_reaches_the_users_store` scans the crate's sources for the other way).
//! The host's state save and restore are re-stated from nice-plug 0.4.2 (`wrapper/state.rs`
//! `serialize_object`, `deserialize_object`), which are crate-private.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;

use nice_plug::context::gui::{GuiContext, GuiContextInner};
use nice_plug::params::InternalParamMut;
use nice_plug::prelude::{Params, PluginApi};
use sauceeq_dsp::band::{BandParams, Shape};
use sauceeq_ui::backend::{AbSlots, EqSnapshot, ParamBackend};

use super::*;
use crate::backend::PluginBackend;

/// A fresh directory under the system temp dir holding a store at `<dir>/presets` (the marker
/// beside it), removed with everything in it on drop.
struct TempStore {
    root: PathBuf,
    store: Store,
}

impl TempStore {
    fn new(tag: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "sauceeq-plugin-start-test-{}-{tag}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let store = Store::at(root.join("presets"));
        TempStore { root, store }
    }

    /// Writes `text` as the preset file `<name>.json`.
    fn put(&self, name: &str, text: &str) {
        let dir = self.store.dir();
        std::fs::create_dir_all(dir).expect("presets dir");
        std::fs::write(dir.join(format!("{name}.json")), text).expect("write");
    }

    /// Saves `preset` as `name` and makes it the default.
    fn default_is(&self, name: &str, preset: &Preset) {
        self.store.save(name, preset).expect("save");
        self.store.set_default(Some(name)).expect("set default");
    }
}

impl Drop for TempStore {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A host that takes nothing: the backend is used here only to read the instance as the editor
/// does.
struct NoHost;

impl GuiContextInner for NoHost {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Standalone
    }
    unsafe fn raw_begin_set_parameter(&self, _param: ParamPtr) {}
    unsafe fn raw_set_parameter_normalized(&self, _param: ParamPtr, _normalized: f32) {}
    unsafe fn raw_end_set_parameter(&self, _param: ParamPtr) {}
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

/// What the editor reads from `plugin` when it opens.
fn snapshot(plugin: &SauceEq) -> EqSnapshot {
    PluginBackend::new(
        Arc::clone(&plugin.params),
        GuiContext::new(Arc::new(NoHost)),
    )
    .read_all()
}

fn name(plugin: &SauceEq) -> Option<String> {
    plugin.params.preset_name.lock().expect("name").clone()
}

/// The test's "Vocal": band 1 a Bell at 2 kHz, +6 dB, Q 2; band 3 a Low Cut at 80 Hz, switched
/// off; output −3 dB, Depth 50 %, Auto Gain and phase invert on.
fn vocal() -> Preset {
    let mut preset = Preset {
        gain_db: -3.0,
        gain_scale: 0.5,
        auto_gain: true,
        phase_invert: true,
        ..Preset::default()
    };
    preset.bands[0] = Some(BandParams {
        freq_hz: 2000.0,
        gain_db: 6.0,
        q: 2.0,
        ..BandParams::default_for(Shape::Bell)
    });
    preset.bands[2] = Some(BandParams {
        freq_hz: 80.0,
        enabled: false,
        ..BandParams::default_for(Shape::LowCut)
    });
    preset
}

/// The test's "Mix": band 5 a High Shelf at 8 kHz, +3 dB; output −1 dB, Depth 150 %.
fn mix() -> Preset {
    let mut preset = Preset {
        gain_db: -1.0,
        gain_scale: 1.5,
        ..Preset::default()
    };
    preset.bands[4] = Some(BandParams {
        freq_hz: 8000.0,
        gain_db: 3.0,
        ..BandParams::default_for(Shape::HighShelf)
    });
    preset
}

fn close(actual: f64, expected: f64, tol: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= tol,
        "{what}: {actual} vs {expected}"
    );
}

/// Every host parameter of `plugin` with its id, normalized value and normalized default.
fn values(plugin: &SauceEq) -> Vec<(String, f32, f32)> {
    plugin
        .params
        .param_map()
        .into_iter()
        .map(|(id, ptr, _)| {
            // SAFETY: `ptr` points into `plugin.params`, alive and unwritten meanwhile.
            let (now, default) = unsafe {
                (
                    ptr.unmodulated_normalized_value(),
                    ptr.default_normalized_value(),
                )
            };
            (id, now, default)
        })
        .collect()
}

/// The instance a host gets with no default: every parameter at its default, no name (saved as
/// `null`), A live and B the empty EQ.
fn assert_fresh(plugin: &SauceEq, case: &str) {
    for (id, now, default) in values(plugin) {
        assert_eq!(now, default, "{case}: {id}");
    }
    assert_eq!(name(plugin), None, "{case}: no name");
    assert_eq!(
        plugin.params.serialize_fields()["preset"],
        "null",
        "{case}: saved as no name"
    );
    let ab = plugin.params.ab.lock().expect("ab").clone();
    assert_eq!(ab.slots, AbSlots::default(), "{case}");
    assert!(ab.slots.other.bands.iter().all(|b| !b.used), "{case}: B");
}

/// The host's state save of `plugin` (nice-plug 0.4.2 `wrapper/state.rs:42-80`): every id with
/// its plain value in the variant of its kind, then the persisted fields.
pub(crate) fn save_state(plugin: &SauceEq) -> PluginState {
    let params = plugin
        .params
        .param_map()
        .into_iter()
        .map(|(id, ptr, _)| {
            // SAFETY: `ptr` points into `plugin.params`, alive and unwritten meanwhile.
            let value = unsafe {
                match ptr {
                    ParamPtr::FloatParam(p) => ParamValue::F32((*p).unmodulated_plain_value()),
                    ParamPtr::IntParam(p) => ParamValue::I32((*p).unmodulated_plain_value()),
                    ParamPtr::BoolParam(p) => ParamValue::Bool((*p).unmodulated_plain_value()),
                    ParamPtr::EnumParam(_) => panic!("{id}: SauceEQ has no enum parameter"),
                }
            };
            (id, value)
        })
        .collect();
    PluginState {
        version: String::new(),
        params,
        fields: plugin.params.serialize_fields(),
    }
}

/// The host's state restore into `plugin` (nice-plug 0.4.2 `wrapper/state.rs:132-200`):
/// `filter_state`, then each id present set from a value of its kind (any other skipped), then
/// the persisted fields present.
pub(crate) fn restore(plugin: &SauceEq, mut state: PluginState) {
    <SauceEq as Plugin>::filter_state(&mut state);
    let ptrs: HashMap<String, ParamPtr> = plugin
        .params
        .param_map()
        .into_iter()
        .map(|(id, ptr, _)| (id, ptr))
        .collect();
    for (id, value) in &state.params {
        let Some(&ptr) = ptrs.get(id) else { continue };
        // SAFETY: `ptr` points into `plugin.params`, alive; no other thread holds the instance.
        unsafe {
            match (ptr, value) {
                (ParamPtr::FloatParam(p), ParamValue::F32(v)) => {
                    (*p)._internal_set_plain_value(*v);
                }
                (ParamPtr::IntParam(p), ParamValue::I32(v)) => {
                    (*p)._internal_set_plain_value(*v);
                }
                (ParamPtr::BoolParam(p), ParamValue::Bool(v)) => {
                    (*p)._internal_set_plain_value(*v);
                }
                _ => {}
            }
        }
    }
    plugin.params.deserialize_fields(&state.fields);
}

/// Plain value of the host parameter `id` in `plugin`, as the state holds it.
fn plain(plugin: &SauceEq, id: &str) -> String {
    format!("{:?}", save_state(plugin).params[id])
}

// A test-built instance holds no store: built with `None` it is the empty EQ with no name, which
// is also what a host gets with no default set.
#[test]
fn a_store_less_instance_is_the_empty_eq_with_no_name() {
    let plugin = SauceEq::starting_from(None);
    assert_fresh(&plugin, "store-less");
    assert_eq!(plugin.output.factor(), 1.0);
}

// Every `.rs` file under `dir`, nested folders included.
fn rust_files(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("source dir") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

// No test in this crate constructs through the user's store: the host's constructor
// (`Default`, which opens the user's store) is called nowhere in the sources, and the only reads
// of the user's store are that constructor and the editor's window build, which no test reaches.
#[test]
fn no_test_reaches_the_users_store() {
    let host_constructor = concat!("SauceEq", "::default()");
    let host_constructor_as_trait = concat!("SauceEq", " as Default");
    let user_store = concat!("Store", "::user()");
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut users = Vec::new();
    let mut scanned = 0;
    for dir in ["src", "tests"] {
        let mut files = Vec::new();
        rust_files(&root.join(dir), &mut files);
        files.sort();
        for path in files {
            let text = std::fs::read_to_string(&path).expect("source");
            scanned += 1;
            assert!(
                !text.contains(host_constructor) && !text.contains(host_constructor_as_trait),
                "{} constructs through the user's store",
                path.display()
            );
            let file = path
                .file_name()
                .expect("name")
                .to_string_lossy()
                .into_owned();
            users.extend(std::iter::repeat_n(file, text.matches(user_store).count()));
        }
    }
    assert!(scanned >= 10, "{scanned} files");
    assert_eq!(users, ["editor.rs", "lib.rs"]);
}

// A new instance starts from the default preset: its sound parameters set before anything is
// derived from them, its name set, A/B with A live and B the empty EQ; the editor opening on it
// finds the preset in the state (so the name shows at the normal tone).
#[test]
fn a_new_instance_starts_from_the_default_preset() {
    let temp = TempStore::new("vocal");
    temp.default_is("Vocal", &vocal());
    let plugin = SauceEq::starting_from(Some(&temp.store));
    let params = &plugin.params;

    assert_eq!(name(&plugin).as_deref(), Some("Vocal"));
    assert_eq!(params.serialize_fields()["preset"], r#""Vocal""#);
    let used: Vec<usize> = (0..MAX_BANDS).filter(|&i| params.band_used(i)).collect();
    assert_eq!(used, [0, 2]);
    let bell = params.band(0);
    assert_eq!((bell.shape, bell.enabled), (Shape::Bell, true));
    close(bell.freq_hz, 2000.0, 2000.0 * 1e-5, "band 1 Hz");
    close(bell.gain_db, 6.0, 1e-4, "band 1 dB");
    close(bell.q, 2.0, 2.0 * 1e-5, "band 1 Q");
    let cut = params.band(2);
    assert_eq!((cut.shape, cut.enabled), (Shape::LowCut, false));
    close(cut.freq_hz, 80.0, 80.0 * 1e-5, "band 3 Hz");
    close(
        f64::from(params.output_gain.value()),
        -3.0,
        1e-4,
        "output dB",
    );
    close(f64::from(params.gain_scale.value()), 0.5, 1e-6, "Depth");
    assert!(params.auto_gain.value() && params.phase_invert.value());
    assert!(!params.bypass.value(), "Bypass is not a preset's");
    // The output ramp is derived after the values: settled at −3 dB = 0.70795.
    close(f64::from(plugin.output.factor()), 0.707_946, 1e-5, "ramp");

    let ab = params.ab.lock().expect("ab").clone();
    assert_eq!(ab.slots, AbSlots::default());
    assert!(ab.slots.other.bands.iter().all(|b| !b.used), "B empty");
    assert!(vocal().is_in(&snapshot(&plugin)), "the editor finds Vocal");
}

// Only the current values change: every default the host is told stays the parameter's own.
#[test]
fn the_host_is_told_the_parameter_defaults_not_the_presets() {
    let temp = TempStore::new("defaults");
    temp.default_is("Vocal", &vocal());
    let plugin = SauceEq::starting_from(Some(&temp.store));
    let fresh = SauceEq::starting_from(None);
    let defaults: Vec<(String, f32)> = values(&fresh)
        .into_iter()
        .map(|(id, _, default)| (id, default))
        .collect();
    let started: Vec<(String, f32)> = values(&plugin)
        .into_iter()
        .map(|(id, _, default)| (id, default))
        .collect();
    assert_eq!(started, defaults);
    let params = &plugin.params;
    assert_eq!(params.output_gain.default_plain_value(), 0.0);
    assert_eq!(params.gain_scale.default_plain_value(), 1.0);
    assert!(!params.auto_gain.default_plain_value());
    assert!(!params.phase_invert.default_plain_value());
    assert!(!params.bands[0].used.default_plain_value());
    assert_eq!(params.bands[0].gain.default_plain_value(), 0.0);
    assert!(
        values(&plugin)
            .iter()
            .any(|(_, now, default)| now != default),
        "the values did change"
    );
}

// The default is a reference to the file: a later save over it changes what new instances get;
// an instance already open is not touched.
#[test]
fn a_save_over_the_default_preset_changes_what_new_instances_get() {
    let temp = TempStore::new("resave");
    temp.default_is("Vocal", &vocal());
    let first = SauceEq::starting_from(Some(&temp.store));
    let louder = Preset {
        gain_db: 4.5,
        ..vocal()
    };
    temp.store.save("Vocal", &louder).expect("save over");
    let second = SauceEq::starting_from(Some(&temp.store));
    close(
        f64::from(second.params.output_gain.value()),
        4.5,
        1e-4,
        "new",
    );
    close(
        f64::from(first.params.output_gain.value()),
        -3.0,
        1e-4,
        "open",
    );
    assert_eq!(name(&second).as_deref(), Some("Vocal"));
}

// With no default — no marker, the marker naming the built-in entry, a missing file, or a file
// that does not read — a new instance is exactly a fresh one: the empty EQ and no name (`None`,
// saved as `null`; the bar shows the built-in entry's name for it).
#[test]
fn no_default_a_flat_default_or_a_broken_one_starts_empty_with_no_name() {
    let none = TempStore::new("none");
    none.store.save("Vocal", &vocal()).expect("save");
    assert_fresh(&SauceEq::starting_from(Some(&none.store)), "no marker");

    let flat = TempStore::new("flat");
    flat.store.save("Vocal", &vocal()).expect("save");
    flat.store.set_default(Some("Flat")).expect("marker");
    assert_fresh(
        &SauceEq::starting_from(Some(&flat.store)),
        "marker names Flat",
    );

    let gone = TempStore::new("gone");
    gone.store.set_default(Some("Gone")).expect("marker");
    assert_fresh(&SauceEq::starting_from(Some(&gone.store)), "missing file");

    for (case, text) in [
        ("not JSON", "{ not json"),
        (
            "a later format",
            r#"{ "format": 2, "bands": [], "output": {} }"#,
        ),
        (
            "an unknown shape",
            r#"{ "format": 1, "bands": [ { "band": 1, "shape": "wobble" } ] }"#,
        ),
    ] {
        let broken = TempStore::new("broken");
        broken.put("Broken", text);
        broken.store.set_default(Some("Broken")).expect("marker");
        assert_fresh(&SauceEq::starting_from(Some(&broken.store)), case);
    }
}

// A default preset from another version: unknown fields ignored, missing ones at their defaults,
// values clamped.
#[test]
fn a_default_preset_from_another_version_loads_with_defaults_and_clamped_values() {
    let temp = TempStore::new("old");
    temp.put(
        "Old",
        r#"{ "format": 1, "comment": "x",
            "bands": [ { "band": 2, "shape": "bell", "freq_hz": 500.0, "gain_db": 4.0,
                         "colour": "red" } ],
            "output": { "gain_scale": 5.0 } }"#,
    );
    temp.store.set_default(Some("Old")).expect("marker");
    let plugin = SauceEq::starting_from(Some(&temp.store));
    let params = &plugin.params;
    assert_eq!(name(&plugin).as_deref(), Some("Old"));
    let used: Vec<usize> = (0..MAX_BANDS).filter(|&i| params.band_used(i)).collect();
    assert_eq!(used, [1]);
    let band = params.band(1);
    assert_eq!((band.shape, band.enabled), (Shape::Bell, true));
    close(band.freq_hz, 500.0, 500.0 * 1e-5, "Hz");
    close(band.gain_db, 4.0, 1e-4, "dB");
    close(band.q, 1.0, 1e-5, "missing Q");
    close(
        f64::from(params.gain_scale.value()),
        2.0,
        1e-6,
        "Depth clamped",
    );
    close(
        f64::from(params.output_gain.value()),
        0.0,
        1e-6,
        "missing gain",
    );
    assert!(!params.auto_gain.value() && !params.phase_invert.value());
}

// A session the host restores into an instance started from a default keeps its own state and
// its own name.
#[test]
fn a_restored_session_keeps_its_own_state_and_name() {
    let a = TempStore::new("session-a");
    a.default_is("Mix", &mix());
    let saved = SauceEq::starting_from(Some(&a.store));
    let b = TempStore::new("session-b");
    b.default_is("Vocal", &vocal());
    let plugin = SauceEq::starting_from(Some(&b.store));
    restore(&plugin, save_state(&saved));
    let now: Vec<(String, f32)> = values(&plugin)
        .into_iter()
        .map(|(id, v, _)| (id, v))
        .collect();
    let want: Vec<(String, f32)> = values(&saved)
        .into_iter()
        .map(|(id, v, _)| (id, v))
        .collect();
    assert_eq!(now, want);
    assert_eq!(name(&plugin).as_deref(), Some("Mix"));
    assert!(!plugin.params.band_used(0), "Vocal's band 1 gone");
    assert!(mix().is_in(&snapshot(&plugin)));
}

// A session saved before presets existed (no "preset" field), restored into an instance started
// from a default or into a live one, has no name — not the default's, not a stale one.
#[test]
fn a_session_from_before_presets_restores_with_no_name() {
    let temp = TempStore::new("old-session");
    temp.default_is("Vocal", &vocal());
    let mut old = save_state(&SauceEq::starting_from(None));
    old.fields.remove("preset");
    let plugin = SauceEq::starting_from(Some(&temp.store));
    restore(&plugin, old);
    assert_fresh(&plugin, "old session into a new instance");
}

// The round trip through the wrapper's serializer: a session lacking some ids and the name,
// restored into an instance started from a default, has each absent id at its parameter default
// (never at the default preset's value) and no name; the stored ids keep their values.
#[test]
fn a_session_missing_ids_restores_them_at_their_parameter_defaults() {
    let a = TempStore::new("missing-a");
    a.default_is("Mix", &mix());
    let mut state = save_state(&SauceEq::starting_from(Some(&a.store)));
    for id in ["gain_scale", "output_gain", "band_used_1", "band_gain_1"] {
        assert!(state.params.remove(id).is_some(), "{id}");
    }
    state.fields.remove("preset");
    let b = TempStore::new("missing-b");
    b.default_is("Vocal", &vocal());
    let plugin = SauceEq::starting_from(Some(&b.store));
    restore(&plugin, state);

    assert_eq!(plain(&plugin, "gain_scale"), "F32(1.0)");
    assert_eq!(plain(&plugin, "output_gain"), "F32(0.0)");
    assert_eq!(plain(&plugin, "band_used_1"), "Bool(false)");
    assert_eq!(plain(&plugin, "band_gain_1"), "F32(0.0)");
    assert_eq!(name(&plugin), None);
    // Stored: Mix's band 5 and switches, not Vocal's.
    assert!(plugin.params.band_used(4));
    close(plugin.params.band(4).gain_db, 3.0, 1e-4, "band 5 dB");
    assert!(!plugin.params.auto_gain.value() && !plugin.params.phase_invert.value());
    assert!(!plugin.params.band_used(2), "Vocal's band 3");
}

// A value of a kind nice-plug's restore skips counts as absent: the parameter's default, not the
// default preset's value.
#[test]
fn a_wrongly_typed_value_restores_at_its_parameter_default() {
    let mut state = save_state(&SauceEq::starting_from(None));
    state
        .params
        .insert("band_gain_1".to_owned(), ParamValue::Bool(true));
    state
        .params
        .insert("auto_gain".to_owned(), ParamValue::F32(1.0));
    state
        .params
        .insert("band_shape_3".to_owned(), ParamValue::String("bell".into()));
    let temp = TempStore::new("wrong-kind");
    temp.default_is("Vocal", &vocal());
    let plugin = SauceEq::starting_from(Some(&temp.store));
    restore(&plugin, state);
    assert_eq!(plain(&plugin, "band_gain_1"), "F32(0.0)");
    assert_eq!(plain(&plugin, "auto_gain"), "Bool(false)");
    assert_eq!(plain(&plugin, "band_shape_3"), "I32(0)");
    assert_fresh(&plugin, "a default state with three wrong kinds");
}

// `filter_state` on an empty state writes every id in exactly the variant the wrapper's
// serializer writes for a fresh instance, and `null` for the name.
#[test]
fn filter_state_writes_the_serializers_variant_for_every_absent_id() {
    let mut state = PluginState {
        version: String::new(),
        params: BTreeMap::new(),
        fields: BTreeMap::new(),
    };
    <SauceEq as Plugin>::filter_state(&mut state);
    assert_eq!(state.params.len(), 24 * 17 + 5);
    let shown = |s: &PluginState| -> Vec<String> {
        s.params
            .iter()
            .map(|(id, v)| format!("{id}={v:?}"))
            .collect()
    };
    assert_eq!(
        shown(&state),
        shown(&save_state(&SauceEq::starting_from(None)))
    );
    assert_eq!(format!("{:?}", state.params["band_used_1"]), "Bool(false)");
    assert_eq!(format!("{:?}", state.params["band_shape_1"]), "I32(0)");
    assert_eq!(format!("{:?}", state.params["output_gain"]), "F32(0.0)");
    assert_eq!(format!("{:?}", state.params["bypass"]), "Bool(false)");
    match state.params["band_freq_1"] {
        ParamValue::F32(log2_hz) => close(f64::from(log2_hz), 1000f64.log2(), 1e-6, "1 kHz"),
        ref other => panic!("band_freq_1: {other:?}"),
    }
    assert_eq!(
        state.fields,
        BTreeMap::from([("preset".to_owned(), "null".to_owned())])
    );
}
