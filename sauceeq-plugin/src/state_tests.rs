//! The state contract: everything SauceEQ writes into a session, a preset file and the settings
//! file, listed once in `tests/fixtures/state-1.0.txt` and regenerated here from the code, and
//! sessions saved by 0.7.0 and 0.8.0 reloaded into this build.
//!
//! [`the_state_listing_matches_the_code`] builds the listing and compares it with the committed
//! file; a difference names every removed or changed line (breaking) and every added line
//! (additive). Regenerating on purpose: [`REGENERATE`] (the diff is then reviewed like any other
//! change). The reload tests read the fixtures `state-v0.7.0.json` and `state-v0.8.0.json`, each
//! written once by that version's own code for [`patch_v07_v08`] (`tests/fixtures/README.md`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use nice_plug::context::process::SendEventError;
use nice_plug::prelude::{Params, PluginState};
use sauceeq_dsp::band::{BandParams, Shape, Slope};
use sauceeq_ui::backend::params::BandDynamics;
use sauceeq_ui::backend::{
    AnalyzerParam, AnalyzerRange, AnalyzerResolution, AnalyzerSpeed, DisplayRange, DisplaySwitch,
    DisplaySwitches, EqSnapshot, OutputParam, ParamId, ParamValue as UiValue,
};
use sauceeq_ui::graph::draw::analyzer::AnalyzerStyle;
use sauceeq_ui::preset::{self, Preset, Store};
use sauceeq_ui::settings::{self, Settings, kept};
use sauceeq_ui::theme::Mode;
use sauceeq_ui::window::{
    KEY_HEIGHT, KEY_SCALING, KEY_WIDTH, Saved, Scaling, Step, SystemScale, WindowFile, resolve,
};
use serde_json::Value;

use super::*;
use crate::backend::{decode, encode, switch_key, ui_key};
use crate::start_tests::{restore, save_state};

/// The committed listing.
const LISTING: &str = include_str!("../tests/fixtures/state-1.0.txt");
/// The listing's path in the crate.
const LISTING_PATH: &str = "tests/fixtures/state-1.0.txt";
/// Set to `1` (outside CI) to write the listing instead of comparing with it.
const WRITE_VAR: &str = "SAUCEEQ_WRITE_STATE_LISTING";
/// The command that regenerates the listing, from the repository root.
const REGENERATE: &str =
    "SAUCEEQ_WRITE_STATE_LISTING=1 cargo test -p sauceeq-plugin --lib state_tests";
/// Host parameters: 24 band slots of 17, then the five output ones.
const HOST_IDS: usize = 24 * 17 + 5;
/// UI keys older sessions may hold, read by nothing (`backend.rs` module docs): never reused.
const IGNORED_UI_KEYS: [&str; 4] = ["gain_scale", "phase_invert", "auto_gain", "band_solo_<n>"];

/// The fixture patch (`PATCH_V07_V08`): every kind and every area of the state off its default.
/// Host values as plain values, set as a host does (`ptr.preview_normalized(plain)`):
/// band 1 used, Low Cut (2), 30 Hz, slope 10.0 (Brickwall); band 2 used, Bell (0), 120 Hz,
/// +3 dB, Q v 0.5, slope 2.0, Dynamic on, Auto off, Range −9, Threshold −42, Attack 20,
/// Release 80, Detector Free on, Low 200 Hz, High 4000 Hz, Sidechain on; band 3 used, Active
/// off, High Shelf (3), 8 kHz, −4.5 dB, Q v 0.6242, slope 4.25; band 7 used, Notch (5),
/// 2500 Hz, Q v 0.75; band 12 unused with 500 Hz +6 dB left in it; band 24 used, All Pass (9),
/// 15 kHz, Q v 0.4; output −2.5 dB, Depth 0.8, Phase invert on, Auto gain on, Bypass off.
/// UI ([`ui_patch`]): metering off, analyzer pre off, post off, range index 2, resolution 3,
/// speed 0, tilt 3.0, freeze on, display range 3, piano on; switches auto-range, previews and
/// param box off, and in 0.8 also hints and readout off. Window 1400 × 800 at 150 %. Preset
/// name "Fixture patch".
fn patch_v07_v08() -> [(&'static str, f32); 42] {
    [
        ("band_used_1", 1.0),
        ("band_shape_1", 2.0),
        ("band_freq_1", 30f32.log2()),
        ("band_slope_1", 10.0),
        ("band_used_2", 1.0),
        ("band_shape_2", 0.0),
        ("band_freq_2", 120f32.log2()),
        ("band_gain_2", 3.0),
        ("band_q_2", 0.5),
        ("band_slope_2", 2.0),
        ("band_dyn_2", 1.0),
        ("band_auto_2", 0.0),
        ("band_range_2", -9.0),
        ("band_threshold_2", -42.0),
        ("band_attack_2", 20.0),
        ("band_release_2", 80.0),
        ("band_det_free_2", 1.0),
        ("band_det_low_2", 200f32.log2()),
        ("band_det_high_2", 4000f32.log2()),
        ("band_sidechain_2", 1.0),
        ("band_used_3", 1.0),
        ("band_enabled_3", 0.0),
        ("band_shape_3", 3.0),
        ("band_freq_3", 8000f32.log2()),
        ("band_gain_3", -4.5),
        ("band_q_3", 0.6242),
        ("band_slope_3", 4.25),
        ("band_used_7", 1.0),
        ("band_shape_7", 5.0),
        ("band_freq_7", 2500f32.log2()),
        ("band_q_7", 0.75),
        ("band_freq_12", 500f32.log2()),
        ("band_gain_12", 6.0),
        ("band_used_24", 1.0),
        ("band_shape_24", 9.0),
        ("band_freq_24", 15000f32.log2()),
        ("band_q_24", 0.4),
        ("output_gain", -2.5),
        ("gain_scale", 0.8),
        ("phase_invert", 1.0),
        ("auto_gain", 1.0),
        ("bypass", 0.0),
    ]
}

/// The patch's UI values (`PATCH_V07_V08`), as the UI sets them.
fn ui_patch() -> [(ParamId, UiValue); 10] {
    [
        (ParamId::Output(OutputParam::Metering), UiValue::Bool(false)),
        (ParamId::Analyzer(AnalyzerParam::Pre), UiValue::Bool(false)),
        (ParamId::Analyzer(AnalyzerParam::Post), UiValue::Bool(false)),
        (ParamId::Analyzer(AnalyzerParam::Range), UiValue::Int(2)),
        (
            ParamId::Analyzer(AnalyzerParam::Resolution),
            UiValue::Int(3),
        ),
        (ParamId::Analyzer(AnalyzerParam::Speed), UiValue::Int(0)),
        (ParamId::Analyzer(AnalyzerParam::Tilt), UiValue::Float(3.0)),
        (
            ParamId::Analyzer(AnalyzerParam::Freeze),
            UiValue::Bool(true),
        ),
        (ParamId::DisplayRange, UiValue::Int(3)),
        (ParamId::PianoDisplay, UiValue::Bool(true)),
    ]
}

/// The patch's Help-menu switches: `with_new` also turns off the two 0.8 added.
fn switches_patch(with_new: bool) -> DisplaySwitches {
    let s = DisplaySwitches::default()
        .with(DisplaySwitch::AutoRange, false)
        .with(DisplaySwitch::Previews, false)
        .with(DisplaySwitch::ParamBox, false);
    if with_new {
        s.with(DisplaySwitch::Hints, false)
            .with(DisplaySwitch::Readout, false)
    } else {
        s
    }
}

/// `params`' host parameters by id.
fn ptrs(params: &SauceEqParams) -> HashMap<String, ParamPtr> {
    params
        .param_map()
        .into_iter()
        .map(|(id, ptr, _)| (id, ptr))
        .collect()
}

/// Sets `id` to `plain` as a host does (`Host::set`, `tests/output_params.rs`).
fn host_set(params: &SauceEqParams, id: &str, plain: f32) {
    let ptr = ptrs(params)[id];
    // SAFETY: `ptr` points into `params`, alive for this call; nothing else touches it.
    unsafe {
        ptr._internal_set_normalized_value(ptr.preview_normalized(plain));
    }
}

/// A float as the listing writes it: `{:?}`, so exact.
fn f(x: f32) -> String {
    format!("{x:?}")
}

// --- The listing -------------------------------------------------------------------------------

/// The listing, from the code.
fn listing() -> String {
    let mut out = String::new();
    header(&mut out);
    plugin_lines(&mut out);
    param_lines(&mut out);
    meaning_tables(&mut out);
    field_lines(&mut out);
    ui_lines(&mut out);
    ignored_and_migrated(&mut out);
    preset_lines(&mut out);
    settings_lines(&mut out);
    out
}

fn header(out: &mut String) {
    for line in [
        "# SauceEQ's saved state: every host parameter, every value a session stores, the preset",
        "# file and the settings file, as the code defines them.",
        "# A removed or changed line breaks saved sessions or automation lanes: only with the",
        "# user's word, a CHANGELOG line and, from 1.0, a migration in `filter_state`. An added",
        "# line is additive (older sessions get the default).",
        "# A new shape or a new listed slope is a new parameter in 1.x, never a wider range of",
        "# band_shape or band_slope (hosts store automation normalised).",
        "# Generated by `the_state_listing_matches_the_code`; never edited by hand. Regenerate:",
    ] {
        out.push_str(line);
        out.push('\n');
    }
    let _ = writeln!(out, "#   {REGENERATE}");
}

fn plugin_lines(out: &mut String) {
    let _ = writeln!(out, "plugin clap_id {}", SauceEq::CLAP_ID);
    let vst3 = std::str::from_utf8(&SauceEq::VST3_CLASS_ID).expect("ascii");
    let _ = writeln!(out, "plugin vst3_class_id {vst3}");
    let width = |n: Option<std::num::NonZeroU32>| n.map_or(0, std::num::NonZeroU32::get);
    for (i, l) in SauceEq::AUDIO_IO_LAYOUTS.iter().enumerate() {
        let aux: Vec<String> = l.aux_input_ports.iter().map(|n| n.to_string()).collect();
        let aux_out: Vec<String> = l.aux_output_ports.iter().map(|n| n.to_string()).collect();
        let _ = writeln!(
            out,
            "layout {i} main_in={} main_out={} aux_in=[{}] aux_out=[{}]",
            width(l.main_input_channels),
            width(l.main_output_channels),
            aux.join(","),
            aux_out.join(",")
        );
    }
}

fn param_lines(out: &mut String) {
    let params = SauceEq::starting_from(None).params;
    let mut n = 0;
    for (id, ptr, _) in params.param_map() {
        n += 1;
        // The law between the ends: hosts store automation normalised, so the plain value at
        // normalised ¼, ½ and ¾ and the default's normalised value are part of the contract.
        // SAFETY: `ptr` points into `params`, alive and unwritten meanwhile.
        let (lo, hi, default, steps, flags, law, norm_default) = unsafe {
            let default = ptr.default_plain_value();
            (
                ptr.preview_plain(0.0),
                ptr.preview_plain(1.0),
                default,
                ptr.step_count(),
                ptr.flags(),
                [0.25, 0.5, 0.75].map(|x| ptr.preview_plain(x)),
                ptr.preview_normalized(default),
            )
        };
        let steps = steps.map_or_else(|| "none".to_owned(), |s| s.to_string());
        let named = [
            (ParamFlags::BYPASS, " bypass"),
            (ParamFlags::NON_AUTOMATABLE, " non_automatable"),
            (ParamFlags::HIDDEN, " hidden"),
            (ParamFlags::HIDE_IN_GENERIC_UI, " hide_in_generic_ui"),
        ];
        let mut flag_words = String::new();
        let mut known = ParamFlags::empty();
        for (flag, word) in named {
            known |= flag;
            if flags.contains(flag) {
                flag_words.push_str(word);
            }
        }
        assert!(
            known.contains(flags),
            "{id}: a parameter flag the listing does not name"
        );
        let nd = f(norm_default);
        let line = match ptr {
            ParamPtr::BoolParam(_) => {
                format!(
                    "param {id} bool default={} norm_default={nd} steps={steps}{flag_words}",
                    default != 0.0
                )
            }
            ParamPtr::IntParam(_) => format!(
                "param {id} i32 min={} q1={} mid={} q3={} max={} default={} norm_default={nd} \
                 steps={steps}{flag_words}",
                lo as i32, law[0] as i32, law[1] as i32, law[2] as i32, hi as i32, default as i32
            ),
            ParamPtr::FloatParam(_) => format!(
                "param {id} f32 min={} q1={} mid={} q3={} max={} default={} norm_default={nd} \
                 steps={steps}{flag_words}",
                f(lo),
                f(law[0]),
                f(law[1]),
                f(law[2]),
                f(hi),
                f(default)
            ),
            ParamPtr::EnumParam(_) => panic!("{id}: SauceEQ has no enum parameter"),
        };
        out.push_str(&line);
        out.push('\n');
    }
    assert_eq!(n, HOST_IDS, "host parameters");
}

/// Host index → meaning, through the host read-back (`SauceEqParams::band`), and slot 1's float
/// ids decoded at min, default and max.
fn meaning_tables(out: &mut String) {
    for i in 0..=9 {
        let params = SauceEqParams::default();
        host_set(&params, "band_shape_1", i as f32);
        let _ = writeln!(out, "table band_shape {i} {:?}", params.band(0).shape);
    }
    let xs = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 9.5, 10.0];
    for x in xs {
        // Low Cut: the widest slope list (Brickwall included).
        let params = SauceEqParams::default();
        host_set(&params, "band_shape_1", 2.0);
        host_set(&params, "band_slope_1", x);
        let _ = writeln!(out, "table band_slope {} {:?}", f(x), params.band(0).slope);
    }
    let band = |p: &BandParams, id: &str| -> String {
        match id {
            "band_freq_1" => format!("{:?} Hz", p.freq_hz),
            "band_gain_1" => format!("{:?} dB", p.gain_db),
            "band_q_1" => format!("Q {:?}", p.q),
            "band_slope_1" => format!("{:?} (Low Cut)", p.slope),
            _ => unreachable!("{id}"),
        }
    };
    let ids = [
        "band_freq_1",
        "band_gain_1",
        "band_q_1",
        "band_slope_1",
        "band_range_1",
        "band_threshold_1",
        "band_attack_1",
        "band_release_1",
        "band_det_low_1",
        "band_det_high_1",
        "output_gain",
        "gain_scale",
    ];
    for id in ids {
        for (what, at) in [("min", 0), ("default", 1), ("max", 2)] {
            let params = SauceEqParams::default();
            let ptr = ptrs(&params)[id];
            // SAFETY: `ptr` points into `params`, alive and unwritten meanwhile.
            let plain = unsafe {
                [
                    ptr.preview_plain(0.0),
                    ptr.default_plain_value(),
                    ptr.preview_plain(1.0),
                ][at]
            };
            if id == "band_slope_1" {
                host_set(&params, "band_shape_1", 2.0);
            }
            if id.starts_with("band_") && !ids[..4].contains(&id) {
                host_set(&params, "band_dyn_1", 1.0);
                host_set(&params, "band_det_free_1", 1.0);
            }
            host_set(&params, id, plain);
            let value = match id {
                // Six significant digits: tells the minimum's exact 0 (`0e0`) from 1e-5
                // (`1.00000e-5`), and is not the last bit of the system's `powf` (Rust formats
                // floats itself; +36 dB is 63.095734…, far from a rounding edge).
                "output_gain" => {
                    format!(
                        "factor {:.5e}",
                        output_gain_factor(params.output_gain.value())
                    )
                }
                "gain_scale" => format!("factor {:?}", params.gain_scale.value()),
                _ if ids[..4].contains(&id) => band(&params.band(0), id),
                _ => {
                    let d = params.dynamics(0).expect("dynamic");
                    let (low, high) = d.free.expect("free");
                    match id {
                        "band_range_1" => format!("{:?} dB", d.range_db),
                        "band_threshold_1" => format!("{:?} dBFS", d.threshold_db),
                        "band_attack_1" => format!("{:?} %", d.attack_pct),
                        "band_release_1" => format!("{:?} %", d.release_pct),
                        "band_det_low_1" => format!("{low:?} Hz"),
                        _ => format!("{high:?} Hz"),
                    }
                }
            };
            let _ = writeln!(out, "decode {id} {what} {} -> {value}", f(plain));
        }
    }
}

fn field_lines(out: &mut String) {
    let params = SauceEq::starting_from(None).params;
    for (key, text) in params.serialize_fields() {
        let kind = match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(_)) => "json-object-of-numbers",
            Ok(Value::Null | Value::String(_)) => "json-string-or-null",
            other => panic!("field {key}: {other:?}"),
        };
        let _ = writeln!(out, "field {key} {kind}");
    }
}

/// The stored number's kind for a UI value.
fn ui_kind(v: UiValue) -> &'static str {
    match v {
        UiValue::Bool(_) => "bool01",
        UiValue::Int(_) => "index",
        UiValue::Float(_) => "f64",
        UiValue::Shape(_) | UiValue::Slope(_) => panic!("not a UI-only value"),
    }
}

/// Every key of the `ui` map with its default (a missing key reads as it), then the index tables.
fn ui_lines(out: &mut String) {
    let fresh = EqSnapshot::default();
    for p in ParamId::all() {
        let Some(key) = ui_key(p) else { continue };
        let v = fresh.get(p);
        let default = encode(v).expect("a stored kind");
        let _ = writeln!(out, "ui {key} {} default={default:?}", ui_kind(v));
    }
    let on = DisplaySwitches::default();
    for &w in DisplaySwitch::ALL {
        let default = if on.get(w) { 1.0 } else { 0.0 };
        let _ = writeln!(out, "ui {} bool01 default={default:?}", switch_key(w));
    }
    for key in [KEY_WIDTH, KEY_HEIGHT, KEY_SCALING] {
        let _ = writeln!(out, "ui {key} f64 default=missing->settings-file");
    }
    let key = |p: ParamId| ui_key(p).expect("a ui key");
    let range = key(ParamId::Analyzer(AnalyzerParam::Range));
    for &v in AnalyzerRange::ALL {
        let _ = writeln!(out, "table {range} {} {v:?}", v.index());
    }
    let resolution = key(ParamId::Analyzer(AnalyzerParam::Resolution));
    for &v in AnalyzerResolution::ALL {
        let _ = writeln!(out, "table {resolution} {} {v:?} {}", v.index(), v.points());
    }
    let speed = key(ParamId::Analyzer(AnalyzerParam::Speed));
    for &v in AnalyzerSpeed::ALL {
        let _ = writeln!(out, "table {speed} {} {v:?}", v.index());
    }
    let display = key(ParamId::DisplayRange);
    for &v in DisplayRange::ALL {
        let _ = writeln!(out, "table {display} {} {v:?} {:?}", v.index(), v.db());
    }
    let read = |x: f64| match Saved::from_session(|k| (k == KEY_SCALING).then_some(x)).scaling {
        Some(Scaling::Step(s)) => format!("step {}", s.percent()),
        Some(Scaling::MonitorDefault) => "monitor_default".to_owned(),
        None => "missing".to_owned(),
    };
    for s in Step::ALL {
        let p = s.percent();
        let _ = writeln!(out, "table {KEY_SCALING} {p} {}", read(f64::from(p)));
    }
    let _ = writeln!(out, "table {KEY_SCALING} 0 {}", read(0.0));
}

fn ignored_and_migrated(out: &mut String) {
    let mut live: Vec<String> = ParamId::all().into_iter().filter_map(ui_key).collect();
    live.extend(DisplaySwitch::ALL.iter().map(|&w| switch_key(w).to_owned()));
    live.extend([KEY_WIDTH, KEY_HEIGHT, KEY_SCALING].map(str::to_owned));
    for key in IGNORED_UI_KEYS {
        let prefix = key.trim_end_matches("<n>");
        assert!(
            live.iter()
                .all(|k| k != key && !(prefix != key && k.starts_with(prefix))),
            "{key} is reused"
        );
        let _ = writeln!(out, "ignored-ui-key {key}");
    }
    // A 0.1 – 0.3 session's integer slope index reads as the float index.
    let mut state = PluginState {
        version: String::new(),
        params: BTreeMap::from([("band_slope_1".to_owned(), ParamValue::I32(4))]),
        fields: BTreeMap::new(),
    };
    <SauceEq as Plugin>::filter_state(&mut state);
    assert!(
        matches!(state.params["band_slope_1"], ParamValue::F32(x) if x == 4.0),
        "migration"
    );
    let _ = writeln!(out, "migrated band_slope_<n> i32 -> f32");
}

/// Every key path of `value` with its JSON type; `wild` names the paths whose object keys are
/// data (shown as `<key>`), arrays are `[]`.
fn json_paths(value: &Value, path: &str, wild: &[&str], into: &mut BTreeSet<(String, String)>) {
    let kind = match value {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    };
    if !path.is_empty() {
        into.insert((path.to_owned(), kind.to_owned()));
    }
    let join = |k: &str| {
        if path.is_empty() {
            k.to_owned()
        } else {
            format!("{path}.{k}")
        }
    };
    match value {
        Value::Array(items) => {
            for v in items {
                json_paths(v, &format!("{path}[]"), wild, into);
            }
        }
        Value::Object(map) => {
            for (k, v) in map {
                let key = if wild.contains(&path) { "<key>" } else { k };
                json_paths(v, &join(key), wild, into);
            }
        }
        _ => {}
    }
}

/// A preset with every field off its default: a Brickwall Low Cut, a dynamic Bell with the
/// sidechain, the output at −∞ with Depth, Auto Gain and Phase Invert changed.
fn full_preset() -> Preset {
    let mut p = Preset::default();
    p.bands[0] = Some(BandParams {
        shape: Shape::LowCut,
        slope: Slope::Brickwall,
        freq_hz: 30.0,
        gain_db: 0.0,
        q: 1.0,
        enabled: true,
    });
    p.bands[1] = Some(BandParams {
        shape: Shape::Bell,
        slope: Slope::DbPerOct(12.0),
        freq_hz: 120.0,
        gain_db: 3.0,
        q: 2.0,
        enabled: false,
    });
    p.dynamics[1] = BandDynamics {
        on: true,
        auto: false,
        range_db: -9.0,
        threshold_db: -42.0,
        attack_pct: 20.0,
        release_pct: 80.0,
        free: true,
        low_hz: 200.0,
        high_hz: 4000.0,
        sidechain: true,
    };
    p.gain_db = f64::NEG_INFINITY;
    p.gain_scale = 0.8;
    p.auto_gain = true;
    p.phase_invert = true;
    p
}

fn parse(text: &str) -> Value {
    serde_json::from_str(text).expect("json")
}

/// `path` below `base`, joined with `/` on every system.
fn below(base: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(base).expect("below the base");
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    parts.join("/")
}

/// The files under `root`, relative, sorted.
fn files_under(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).expect("dir") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                let rel = path.strip_prefix(root).expect("under root");
                found.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    found.sort();
    found
}

fn preset_lines(out: &mut String) {
    let full = parse(&preset::file::write(&full_preset()));
    let mut paths = BTreeSet::new();
    json_paths(&full, "", &[], &mut paths);
    // Beside it, the output gain as a number (the default preset's 0 dB).
    let flat = parse(&preset::file::write(&Preset::default()));
    json_paths(&flat, "", &[], &mut paths);
    for (path, kind) in &paths {
        let _ = writeln!(out, "preset-file {path} {kind}");
    }
    // The format number's value: a reader takes only this one.
    let _ = writeln!(out, "preset-file-value format {}", full["format"]);
    for s in Shape::ALL {
        let mut p = Preset::default();
        p.bands[0] = Some(BandParams {
            shape: s,
            ..BandParams::default()
        });
        let word = parse(&preset::file::write(&p))["bands"][0]["shape"].clone();
        let _ = writeln!(
            out,
            "preset-word shape {s:?} {}",
            word.as_str().expect("word")
        );
    }
    let slope = full["bands"][0]["slope"].as_str().expect("word");
    let _ = writeln!(out, "preset-word slope Brickwall {slope}");
    let gain = full["output"]["gain_db"].as_str().expect("word");
    let _ = writeln!(out, "preset-word output.gain_db -inf {gain}");
    let base = std::env::temp_dir();
    let xdg = preset::store::user_dir(Some(base.as_os_str()), None).expect("dir");
    let _ = writeln!(
        out,
        "preset-store-dir $XDG_CONFIG_HOME/{}",
        below(&base, &xdg)
    );
    let home = preset::store::user_dir(None, Some(base.as_os_str())).expect("dir");
    let _ = writeln!(out, "preset-store-dir $HOME/{}", below(&base, &home));
    // On Windows `%APPDATA%` (when absolute) stands for `$XDG_CONFIG_HOME`.
    let other = base.join("xdg");
    let appdata = preset::store::config_base(Some(base.as_os_str()), Some(other.as_os_str()));
    let win = preset::store::user_dir(appdata, None).expect("dir");
    let _ = writeln!(
        out,
        "preset-store-dir windows %APPDATA%/{}",
        below(&base, &win)
    );
    // A store of its own under the system temp dir, removed at the end.
    let root: PathBuf = std::env::temp_dir().join(format!(
        "sauceeq-plugin-state-listing-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let store = Store::at(root.join("presets"));
    store.save("NAME", &full_preset()).expect("save");
    store.set_default(Some("NAME")).expect("default");
    let files = files_under(&root);
    std::fs::remove_dir_all(&root).expect("clean up");
    for file in files {
        let _ = writeln!(out, "preset-store {}", file.replace("NAME", "<name>"));
    }
    let _ = writeln!(out, "preset-builtin {}", preset::BUILT_IN);
}

/// `settings.rs`'s module doc example, with `window.rs`'s monitor-default entry beside it.
const SETTINGS_EXAMPLE: &str = r#"{
  "analyzer_colours": "prism",
  "format": 1,
  "mode": "light",
  "window": {
    "100": { "height": 800.0, "scaling": 150, "width": 1400.0 },
    "200": { "width": 1187.0, "height": 712.0, "scaling": "monitor_default" }
  }
}"#;

fn settings_lines(out: &mut String) {
    let _ = writeln!(out, "settings-file-name {}", settings::FILE_NAME);
    let base = std::env::temp_dir();
    let folder = settings::folder(Some(base.as_os_str()), None).expect("folder");
    let _ = writeln!(
        out,
        "settings-folder $XDG_CONFIG_HOME/{}",
        below(&base, &folder)
    );
    let other = base.join("xdg");
    let appdata = preset::store::config_base(Some(base.as_os_str()), Some(other.as_os_str()));
    let win = settings::folder(appdata, None).expect("folder");
    let _ = writeln!(
        out,
        "settings-folder windows %APPDATA%/{}",
        below(&base, &win)
    );
    let text = Settings::parse(SETTINGS_EXAMPLE).to_text();
    let value = parse(&text);
    let mut paths = BTreeSet::new();
    json_paths(&value, "", &["window"], &mut paths);
    for (path, kind) in &paths {
        let _ = writeln!(out, "settings-file {path} {kind}");
    }
    let _ = writeln!(out, "settings-file-value format {}", value["format"]);
    // `window.<key>`: the system scale in percent, rounded, clamped to its range.
    for raw in [1.0, 1.25, 1.5, 0.1, 100.0] {
        let state = resolve(Saved::default(), Saved::default(), SystemScale::new(raw));
        let mut file = WindowFile::default();
        file.record(&state);
        let keys: Vec<String> = match file.to_value() {
            Value::Object(m) => m.keys().cloned().collect(),
            other => panic!("window file: {other:?}"),
        };
        let _ = writeln!(
            out,
            "settings-key window.<key> system-scale {raw:?} -> {}",
            keys.join(",")
        );
    }
    // Not an `expect`: an example read as the defaults (a `format` other than its 1) shows as
    // a listing difference.
    let word = value["window"]["200"]["scaling"]
        .as_str()
        .unwrap_or("<missing>");
    let _ = writeln!(out, "settings-word window.<key>.scaling {word}");
    for mode in [Mode::Dark, Mode::Light] {
        let _ = writeln!(out, "settings-word mode {mode:?} {}", kept::mode_name(mode));
    }
    for style in AnalyzerStyle::ALL {
        let name = kept::analyzer_colours_name(style);
        let _ = writeln!(out, "settings-word analyzer_colours {style:?} {name}");
    }
}

#[test]
fn the_state_listing_matches_the_code() {
    let built = listing();
    if std::env::var(WRITE_VAR).as_deref() == Ok("1") {
        assert!(
            std::env::var_os("CI").is_none(),
            "{WRITE_VAR}=1 refused: CI is set (the listing is regenerated by hand, never in CI)"
        );
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(LISTING_PATH);
        std::fs::write(&path, &built).expect("write the listing");
        return;
    }
    // A checkout may turn the file's line ends into CR LF.
    let committed = LISTING.replace("\r\n", "\n");
    if built == committed {
        return;
    }
    let old: BTreeSet<&str> = committed.lines().collect();
    let new: BTreeSet<&str> = built.lines().collect();
    let mut report = String::new();
    for line in committed.lines().filter(|l| !new.contains(l)) {
        let _ = writeln!(report, "  breaking (removed or changed): {line}");
    }
    for line in built.lines().filter(|l| !old.contains(l)) {
        let _ = writeln!(report, "  additive (added): {line}");
    }
    if report.is_empty() {
        report.push_str("  the same lines in another order (an order is part of the contract)\n");
    }
    panic!(
        "the saved state differs from {LISTING_PATH}:\n{report}\
         If the change is meant, regenerate with `{REGENERATE}` and review the diff."
    );
}

// --- The reload tests ------------------------------------------------------------------------

struct Activate;

impl ActivateContext<SauceEq> for Activate {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Standalone
    }
    fn execute(&self, _task: ()) {}
    fn set_latency_samples(&self, _samples: u32) {}
    fn set_current_voice_capacity(&self, _capacity: u32) {}
}

struct Context(Transport);

impl ProcessContext<SauceEq> for Context {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Standalone
    }
    fn execute_background(&self, _task: ()) {}
    fn execute_gui(&self, _task: ()) {}
    fn transport(&self) -> &Transport {
        &self.0
    }
    fn next_event(&mut self) -> Option<PluginNoteEvent<SauceEq>> {
        None
    }
    fn try_send_event(
        &mut self,
        _event: PluginNoteEvent<SauceEq>,
    ) -> Result<(), (PluginNoteEvent<SauceEq>, SendEventError)> {
        Ok(())
    }
    fn set_latency_samples(&self, _samples: u32) {}
    fn request_restart(&self) {}
    fn set_current_voice_capacity(&self, _capacity: u32) {}
}

const FS: f32 = 48_000.0;
const BLOCK: usize = 64;

/// Deterministic noise in ±0.25.
fn noise(len: usize, seed: u32) -> Vec<f32> {
    let mut state = seed;
    (0..len)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((state >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * 0.25
        })
        .collect()
}

/// `plugin`'s output for 0.5 s of stereo seeded noise in blocks of 64 at 48 kHz, after the
/// smoothers are reset to the parameters (as nice-plug does after a state load) and an
/// activation.
fn sound_of(mut plugin: SauceEq) -> (Vec<u32>, Vec<u32>) {
    for ptr in ptrs(&plugin.params).into_values() {
        // SAFETY: `ptr` points into `plugin.params`, alive; nothing else touches it.
        unsafe { ptr._internal_update_smoother(FS, true) };
    }
    let layout = AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        aux_input_ports: &[],
        aux_output_ports: &[],
        names: PortNames::const_default(),
    };
    let config = BufferConfig {
        sample_rate: FS,
        min_buffer_size: None,
        max_buffer_size: BLOCK as u32,
        process_mode: ProcessMode::Realtime,
    };
    assert!(plugin.activate(&layout, &config, &mut Activate));
    plugin.reset();
    let mut context = Context(Transport::new(FS));
    let len = (FS / 2.0) as usize;
    let (mut left, mut right) = (noise(len, 7), noise(len, 11));
    let mut aux = AuxiliaryBuffers {
        inputs: &mut [],
        outputs: &mut [],
    };
    for (l, r) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)) {
        let n = l.len();
        let mut buffer = Buffer::default();
        // SAFETY: `l` and `r` are `n` samples long, outlive `buffer` and are reached only
        // through it until it drops — the contract nice-plug's wrappers uphold.
        unsafe { buffer.set_slices(n, |slices| *slices = vec![l, r]) };
        plugin.process(&mut buffer, &mut aux, &mut context);
    }
    let bits = |x: &[f32]| x.iter().map(|v| v.to_bits()).collect();
    (bits(&left), bits(&right))
}

/// The value's f32 bits, or the integer / bool as stored.
fn stored_bits(v: &ParamValue) -> (char, u32) {
    match v {
        ParamValue::F32(x) => ('f', x.to_bits()),
        ParamValue::I32(x) => ('i', *x as u32),
        ParamValue::Bool(x) => ('b', u32::from(*x)),
        other => panic!("unexpected stored kind {other:?}"),
    }
}

fn stored_f32(v: &ParamValue) -> f32 {
    match v {
        ParamValue::F32(x) => *x,
        ParamValue::I32(x) => *x as f32,
        ParamValue::Bool(x) => f32::from(u8::from(*x)),
        other => panic!("unexpected stored kind {other:?}"),
    }
}

/// The `ui` field's map.
fn ui_map(fields: &BTreeMap<String, String>) -> BTreeMap<String, f64> {
    serde_json::from_str(&fields["ui"]).expect("ui map")
}

/// A fixture saved by SauceEQ `version` reloads into this build as it was saved, is the patch,
/// and sounds as the patch set by a host does.
fn reloads_identically(fixture: &str, version: &str, new_switches: bool) {
    let parse_state =
        || -> PluginState { serde_json::from_str(fixture).expect("the fixture parses") };
    let state = parse_state();
    assert_eq!(state.version, version);
    let plugin = SauceEq::starting_from(None);
    let ids: Vec<String> = plugin
        .params
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    assert_eq!(ids.len(), HOST_IDS);
    assert_eq!(
        state.params.len(),
        HOST_IDS,
        "every id stored, no default fills one"
    );
    assert!(
        ids.iter().all(|id| state.params.contains_key(id)),
        "the same ids"
    );

    restore(&plugin, parse_state());
    let saved = save_state(&plugin);
    for id in &ids {
        assert_eq!(
            stored_bits(&saved.params[id]),
            stored_bits(&state.params[id]),
            "{id}"
        );
    }
    // The fixture is the patch: each patch id at its literal, every other id at its default.
    let patch: BTreeMap<&str, f32> = patch_v07_v08().into_iter().collect();
    let defaults = save_state(&SauceEq::starting_from(None));
    for id in &ids {
        let stored = stored_f32(&state.params[id]);
        if let Some(&want) = patch.get(id.as_str()) {
            assert!(
                (stored - want).abs() <= 1e-6,
                "{id}: {stored} vs the patch's {want}"
            );
        } else {
            assert_eq!(
                stored_bits(&state.params[id]),
                stored_bits(&defaults.params[id]),
                "{id}"
            );
        }
    }

    // The fields: the `ui` map's keys and f64 bits, the name.
    let fields = plugin.params.serialize_fields();
    let (got, want) = (ui_map(&fields), ui_map(&state.fields));
    let bits = |m: &BTreeMap<String, f64>| -> Vec<(String, u64)> {
        m.iter().map(|(k, v)| (k.clone(), v.to_bits())).collect()
    };
    assert_eq!(bits(&got), bits(&want), "ui map");
    assert_eq!(fields["preset"], state.fields["preset"]);
    assert_eq!(fields["preset"], "\"Fixture patch\"");
    assert_eq!(fields.len(), state.fields.len());
    // Each ui key decodes to the patch's value.
    let fresh = EqSnapshot::default();
    for (p, v) in ui_patch() {
        let key = ui_key(p).expect("ui key");
        let decoded = decode(fresh.get(p), got[&key]).expect("decodes");
        assert!(decoded.same_as(v), "{key}: {decoded:?} vs {v:?}");
    }
    let switches = DisplaySwitch::ALL
        .iter()
        .fold(DisplaySwitches::default(), |s, &w| {
            got.get(switch_key(w)).map_or(s, |&x| s.with(w, x != 0.0))
        });
    assert_eq!(switches, switches_patch(new_switches));
    assert_eq!(
        Saved::from_session(|k| got.get(k).copied()),
        Saved {
            width: Some(1400.0),
            height: Some(800.0),
            scaling: Step::from_percent(150).map(Scaling::Step),
        }
    );

    // Same sound: the reloaded instance and a fresh one given the patch as a host gives it.
    let given = SauceEq::starting_from(None);
    for (id, plain) in patch_v07_v08() {
        host_set(&given.params, id, plain);
    }
    let (a, b) = (sound_of(plugin), sound_of(given));
    assert!(a.0.iter().chain(&a.1).any(|&x| x != 0), "some output");
    assert!(a == b, "the reloaded session sounds as the patch");
}

#[test]
fn a_0_7_session_reloads_identically() {
    reloads_identically(
        include_str!("../tests/fixtures/state-v0.7.0.json"),
        "0.7.0",
        false,
    );
}

#[test]
fn a_0_8_session_reloads_identically() {
    reloads_identically(
        include_str!("../tests/fixtures/state-v0.8.0.json"),
        "0.8.0",
        true,
    );
}
