//! Preset format and store tests. Every store test runs in a
//! directory of its own under `std::env::temp_dir()`, removed at the end ([`TempStore`]); none
//! touches `$HOME` or sets an environment variable.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use sauceeq_dsp::band::{BandParams, MAX_BANDS, Shape, Slope};

use super::store::{DEFAULT_MARKER, config_base, user_dir, valid_name};
use super::{BUILT_IN, Preset, PresetError, Store, file};

/// A fresh directory under the system temp dir holding a store at `<dir>/presets` (the marker
/// beside it), removed with everything in it on drop. Nothing is created until a save.
pub(crate) struct TempStore {
    root: PathBuf,
    pub(crate) store: Store,
}

impl TempStore {
    pub(crate) fn new(tag: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "sauceeq-preset-test-{}-{tag}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let store = Store::at(root.join("presets"));
        TempStore { root, store }
    }

    /// Writes `text` as the file `<dir>/<file>` (the directory created).
    pub(crate) fn put(&self, file: &str, text: &str) -> PathBuf {
        let dir = self.store.dir();
        std::fs::create_dir_all(dir).expect("presets dir");
        let path = dir.join(file);
        std::fs::write(&path, text).expect("write");
        path
    }
}

impl Drop for TempStore {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Every number of `p` by bit pattern, then the switches, slot by slot.
fn bits(p: &Preset) -> Vec<u64> {
    let mut out = Vec::new();
    for slot in &p.bands {
        match slot {
            None => out.push(u64::MAX),
            Some(b) => {
                let slope = match b.slope {
                    Slope::DbPerOct(s) => u64::from(s.to_bits()),
                    Slope::Brickwall => u64::MAX - 1,
                };
                out.extend([u64::from(b.shape.index()), slope, b.freq_hz.to_bits()]);
                out.extend([b.gain_db.to_bits(), b.q.to_bits(), u64::from(b.enabled)]);
            }
        }
    }
    out.extend([p.gain_db.to_bits(), p.gain_scale.to_bits()]);
    out.extend([u64::from(p.auto_gain), u64::from(p.phase_invert)]);
    out
}

/// All 24 slots used: every shape, each with a legal slope (Brickwall on the cuts, fractional
/// and end values elsewhere), extreme and awkward numbers.
fn full_preset() -> Preset {
    let freqs = [
        10.0,
        30_000.0,
        1_234.567_890_123_456_7,
        0.1 + 999.9,
        10.000_000_000_000_002,
    ];
    let gains = [-30.0, 30.0, -0.0, 1e-300, 0.1 + 0.2];
    let qs = [
        0.025,
        40.0,
        1.0 / 3.0,
        std::f64::consts::FRAC_1_SQRT_2,
        39.999_999_999_999_99,
    ];
    let bands = std::array::from_fn(|i| {
        let shape = Shape::ALL[i % Shape::ALL.len()];
        let slope = match i % 4 {
            0 if shape.allows_brickwall() => Slope::Brickwall,
            0 => Slope::DbPerOct(96.0),
            1 => Slope::DbPerOct(shape.min_slope()),
            2 => Slope::DbPerOct(shape.min_slope() + 7.7),
            _ => Slope::DbPerOct(95.99),
        };
        Some(BandParams {
            shape,
            slope,
            freq_hz: freqs[i % freqs.len()],
            gain_db: gains[i % gains.len()],
            q: qs[i % qs.len()],
            enabled: i % 3 != 0,
        })
    });
    Preset {
        bands,
        gain_db: f64::NEG_INFINITY,
        gain_scale: 1.234_567_890_123_4,
        auto_gain: true,
        phase_invert: true,
    }
}

#[test]
fn a_preset_round_trips_bit_for_bit_in_every_field() {
    let full = full_preset();
    assert!(full.bands.iter().all(Option::is_some), "24 slots used");
    assert!(
        full.bands
            .iter()
            .flatten()
            .any(|b| b.slope == Slope::Brickwall)
    );
    let shapes: Vec<Shape> = full.bands.iter().flatten().map(|b| b.shape).collect();
    assert!(Shape::ALL.iter().all(|s| shapes.contains(s)), "every shape");
    let read = file::read(&file::write(&full)).expect("reads back");
    assert_eq!(bits(&read), bits(&full));
    // Finite output ends and a few empty slots.
    let mut other = full.clone();
    (other.gain_db, other.gain_scale) = (36.0, 0.0);
    (other.auto_gain, other.phase_invert) = (false, false);
    other.bands[0] = None;
    other.bands[23] = None;
    let read = file::read(&file::write(&other)).expect("reads back");
    assert_eq!(bits(&read), bits(&other));
    let (mut low, high) = (other.clone(), 2.0);
    (low.gain_db, low.gain_scale) = (-99.999, high);
    assert_eq!(
        bits(&file::read(&file::write(&low)).expect("reads")),
        bits(&low)
    );
    assert_eq!(
        file::read(&file::write(&Preset::default())),
        Ok(Preset::default())
    );
}

/// The written text of one small preset, pinned: a format change is deliberate.
#[test]
fn the_written_text_is_pinned() {
    let mut p = Preset::default();
    p.bands[0] = Some(BandParams {
        freq_hz: 120.5,
        gain_db: -3.25,
        ..BandParams::default_for(Shape::Bell)
    });
    p.bands[2] = Some(BandParams {
        slope: Slope::Brickwall,
        enabled: false,
        ..BandParams::default_for(Shape::LowCut)
    });
    p.gain_db = f64::NEG_INFINITY;
    let want = r#"{
  "format": 1,
  "bands": [
    {
      "band": 1,
      "shape": "bell",
      "slope": 12.0,
      "freq_hz": 120.5,
      "gain_db": -3.25,
      "q": 1.0,
      "enabled": true
    },
    {
      "band": 3,
      "shape": "low_cut",
      "slope": "brickwall",
      "freq_hz": 1000.0,
      "gain_db": 0.0,
      "q": 1.0,
      "enabled": false
    }
  ],
  "output": {
    "gain_db": "-inf",
    "gain_scale": 1.0,
    "auto_gain": false,
    "phase_invert": false
  }
}
"#;
    assert_eq!(file::write(&p), want);
    assert_eq!(file::read(want), Ok(p));
}

#[test]
fn unknown_fields_are_ignored() {
    let text = r#"{ "format": 1, "comment": "made by hand", "future": [1, 2],
        "bands": [ { "band": 2, "shape": "high_shelf", "slope": 18, "freq_hz": 5000,
                     "gain_db": 2.5, "q": 0.5, "enabled": true, "dynamic": { "on": true } } ],
        "output": { "gain_db": -1.5, "gain_scale": 0.5, "auto_gain": true,
                    "phase_invert": false, "dither": "on" } }"#;
    let p = file::read(text).expect("reads");
    let band = p.bands[1].expect("band 2");
    assert_eq!(band.shape, Shape::HighShelf);
    assert_eq!(band.slope, Slope::DbPerOct(18.0));
    assert_eq!((band.freq_hz, band.gain_db, band.q), (5000.0, 2.5, 0.5));
    assert_eq!((p.gain_db, p.gain_scale, p.auto_gain), (-1.5, 0.5, true));
    assert_eq!(p.bands.iter().flatten().count(), 1);
}

#[test]
fn a_missing_field_takes_its_default() {
    // No format (1), no output (the defaults), a band with only its number and shape: the
    // shape's default slope (Low Cut 12, Band Pass 0), 1 kHz, 0 dB, Q 1, enabled.
    let text = r#"{ "bands": [ { "band": 4, "shape": "low_cut" }, { "band": 5, "shape": "band_pass" },
                                { "band": 6 } ] }"#;
    let p = file::read(text).expect("reads");
    assert_eq!(p.bands[3], Some(BandParams::default_for(Shape::LowCut)));
    assert_eq!(p.bands[4], Some(BandParams::default_for(Shape::BandPass)));
    assert_eq!(
        p.bands[5],
        Some(BandParams::default_for(Shape::Bell)),
        "no shape: Bell"
    );
    let defaults = Preset::default();
    let output = (p.gain_db, p.gain_scale, p.auto_gain, p.phase_invert);
    assert_eq!(output, (0.0, 1.0, false, false));
    assert_eq!(
        output,
        (defaults.gain_db, defaults.gain_scale, false, false)
    );
    assert_eq!(file::read("{}"), Ok(Preset::default()));
}

#[test]
fn out_of_range_numbers_are_clamped() {
    let text = r#"{ "format": 1, "bands": [
        { "band": 1, "shape": "bell", "slope": 3, "freq_hz": 1e6, "gain_db": -99, "q": 0 },
        { "band": 2, "shape": "bell", "slope": "brickwall", "freq_hz": 1, "gain_db": 99, "q": 1e9 },
        { "band": 3, "shape": "low_cut", "slope": 200, "freq_hz": -5 },
        { "band": 0, "shape": "notch" }, { "band": 25, "shape": "notch" },
        { "band": -3, "shape": "notch" }, { "band": 300, "shape": "notch" },
        { "band": 1, "shape": "notch" } ],
      "output": { "gain_db": 99, "gain_scale": 5 } }"#;
    let p = file::read(text).expect("reads");
    let b1 = p.bands[0].expect("band 1");
    assert_eq!(
        b1.shape,
        Shape::Bell,
        "a repeated band number keeps the first entry"
    );
    assert_eq!((b1.slope, b1.freq_hz), (Slope::DbPerOct(12.0), 30_000.0));
    assert_eq!((b1.gain_db, b1.q), (-30.0, 0.025));
    let b2 = p.bands[1].expect("band 2");
    assert_eq!(b2.slope, Slope::DbPerOct(96.0), "no Brickwall on a Bell");
    assert_eq!((b2.freq_hz, b2.gain_db, b2.q), (10.0, 30.0, 40.0));
    let b3 = p.bands[2].expect("band 3");
    assert_eq!((b3.slope, b3.freq_hz), (Slope::DbPerOct(96.0), 10.0));
    assert_eq!(
        p.bands.iter().flatten().count(),
        3,
        "numbers outside 1–24 dropped"
    );
    assert_eq!((p.gain_db, p.gain_scale), (36.0, 2.0));
    let low = file::read(r#"{ "output": { "gain_db": -100.5, "gain_scale": -1 } }"#);
    let low = low.expect("reads");
    assert_eq!((low.gain_db, low.gain_scale), (f64::NEG_INFINITY, 0.0));
}

#[test]
fn a_newer_format_or_broken_text_is_an_error_value() {
    let full = file::write(&full_preset());
    assert_eq!(
        file::read(r#"{ "format": 2, "bands": {} }"#),
        Err(PresetError::Format(2))
    );
    assert_eq!(file::read(r#"{"format":7}"#), Err(PresetError::Format(7)));
    let broken = [
        "",
        "   \n",
        &full[..full.len() / 2],
        "{ \"format\": 1, ",
        "[1, 2]",
        r#"{ "bands": [ { "band": 1, "freq_hz": "1k" } ] }"#,
        r#"{ "bands": [ { "band": 1, "shape": "wobble" } ] }"#,
        r#"{ "bands": [ { "band": 1, "slope": "-inf" } ] }"#,
        r#"{ "output": { "gain_db": "brickwall" } }"#,
        r#"{ "format": "one" }"#,
        r#"{ "format": -1 }"#,
    ];
    for text in broken {
        assert!(
            matches!(file::read(text), Err(PresetError::Parse(_))),
            "{text:?}: {:?}",
            file::read(text)
        );
    }
}

#[test]
fn list_puts_the_built_in_first_then_names_without_regard_to_case() {
    let t = TempStore::new("list");
    assert_eq!(
        t.store.list().names,
        [BUILT_IN],
        "no directory: the built-in alone"
    );
    assert!(!t.store.dir().exists(), "listing creates nothing");
    let p = Preset::default();
    for name in ["beta", "Alpha", "gamma", "alpha 2", "Zed", "zebra"] {
        t.store.save(name, &p).expect("save");
    }
    t.put("notes.txt", "not a preset");
    t.put(".hidden.json", &file::write(&p));
    std::fs::create_dir_all(t.store.dir().join("folder.json")).expect("dir");
    let listing = t.store.list();
    let want = [
        BUILT_IN, "Alpha", "alpha 2", "beta", "gamma", "zebra", "Zed",
    ];
    assert_eq!(listing.names, want);
    assert!(
        listing.skipped.iter().any(|(n, _)| n == "folder"),
        "{listing:?}"
    );
}

#[test]
fn save_list_load_overwrite_delete() {
    let t = TempStore::new("crud");
    let mut p = full_preset();
    t.store.save(" Bright Mix ", &p).expect("save");
    assert!(
        t.store.dir().join("Bright Mix.json").is_file(),
        "the trimmed name"
    );
    assert_eq!(t.store.list().names, [BUILT_IN, "Bright Mix"]);
    assert_eq!(bits(&t.store.load("Bright Mix").expect("load")), bits(&p));
    p.gain_db = -6.0;
    p.bands[5] = None;
    t.store.save("Bright Mix", &p).expect("overwrite");
    assert_eq!(bits(&t.store.load("Bright Mix").expect("load")), bits(&p));
    let leftovers = std::fs::read_dir(t.store.dir()).expect("dir").count();
    assert_eq!(leftovers, 1, "no temporary file left");
    assert_eq!(t.store.load(BUILT_IN), Ok(Preset::default()));
    assert_eq!(t.store.load("flat"), Ok(Preset::default()));
    t.store.delete("Bright Mix").expect("delete");
    assert_eq!(t.store.list().names, [BUILT_IN]);
    assert_eq!(t.store.load("Bright Mix"), Err(PresetError::NotFound));
    assert_eq!(t.store.delete("Bright Mix"), Err(PresetError::NotFound));
}

#[test]
fn invalid_names_and_the_built_in_are_refused() {
    let t = TempStore::new("names");
    let p = Preset::default();
    let long = "x".repeat(65);
    for name in [
        "",
        "   ",
        long.as_str(),
        "a/b",
        "a\\b",
        ".hidden",
        "a\u{7}b",
        "a\0b",
        "a\nb",
    ] {
        assert_eq!(
            t.store.save(name, &p),
            Err(PresetError::InvalidName),
            "{name:?}"
        );
        assert_eq!(
            t.store.load(name),
            Err(PresetError::InvalidName),
            "{name:?}"
        );
        assert_eq!(
            t.store.delete(name),
            Err(PresetError::InvalidName),
            "{name:?}"
        );
    }
    assert!(!t.store.dir().exists(), "nothing written");
    let max = "é".repeat(64);
    assert_eq!(
        valid_name(&max),
        Ok(max.as_str()),
        "64 characters, not bytes"
    );
    assert_eq!(valid_name("  Vocal: air  "), Ok("Vocal: air"));
    for name in [BUILT_IN, "fLAT"] {
        assert_eq!(t.store.save(name, &p), Err(PresetError::BuiltIn));
        assert_eq!(t.store.delete(name), Err(PresetError::BuiltIn));
    }
    t.store.save(&max, &p).expect("64 characters save");
}

#[test]
fn a_broken_file_beside_good_ones_is_skipped_reported_and_left_alone() {
    let t = TempStore::new("broken");
    let p = Preset::default();
    t.store.save("Good", &p).expect("save");
    t.store.save("Also good", &p).expect("save");
    let broken = t.put("Broken.json", "{ \"format\": 1, \"bands\": [");
    let newer = t.put("Newer.json", "{ \"format\": 2 }");
    let empty = t.put("Empty.json", "");
    t.put("flat.json", &file::write(&p));
    let listing = t.store.list();
    assert_eq!(listing.names, [BUILT_IN, "Also good", "Good"]);
    let skipped: Vec<&str> = listing.skipped.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(skipped, ["Broken", "Empty", "Newer", "flat"]);
    assert!(matches!(listing.skipped[0].1, PresetError::Parse(_)));
    assert_eq!(listing.skipped[2].1, PresetError::Format(2));
    assert_eq!(listing.skipped[3].1, PresetError::BuiltIn);
    assert!(matches!(t.store.load("Broken"), Err(PresetError::Parse(_))));
    let text = |p: &Path| std::fs::read_to_string(p).expect("still there");
    assert_eq!(text(&broken), "{ \"format\": 1, \"bands\": [");
    assert_eq!(
        (text(&newer).as_str(), text(&empty).as_str()),
        ("{ \"format\": 2 }", "")
    );
}

#[test]
fn the_default_marker_is_set_read_cleared_and_ignored_for_a_missing_preset() {
    let t = TempStore::new("default");
    assert_eq!(t.store.default_name(), None, "no marker");
    assert_eq!(
        t.store.set_default(None),
        Ok(()),
        "clearing nothing is fine"
    );
    t.store.save("Warm", &Preset::default()).expect("save");
    t.store.set_default(Some(" Warm ")).expect("set");
    let marker = t.store.dir().with_file_name(DEFAULT_MARKER);
    assert_eq!(
        marker.parent(),
        t.store.dir().parent(),
        "beside the presets directory"
    );
    assert_eq!(std::fs::read_to_string(&marker).expect("marker"), "Warm\n");
    assert_eq!(t.store.default_name().as_deref(), Some("Warm"));
    t.store.set_default(None).expect("clear");
    assert!(!marker.exists());
    assert_eq!(t.store.default_name(), None);
    t.store.set_default(Some("Warm")).expect("set");
    t.store.delete("Warm").expect("delete");
    assert_eq!(t.store.default_name(), None, "names a deleted preset");
    t.store.set_default(Some(BUILT_IN)).expect("built-in");
    assert_eq!(t.store.default_name().as_deref(), Some(BUILT_IN));
    assert_eq!(
        t.store.set_default(Some("a/b")),
        Err(PresetError::InvalidName)
    );
}

#[test]
fn the_user_directory_comes_from_xdg_config_home_else_home() {
    let os = |s: &'static str| Some(OsStr::new(s));
    let want = |p: &str| Some(PathBuf::from(p));
    // An absolute XDG_CONFIG_HOME on this platform (Windows needs a drive).
    let x = if cfg!(windows) {
        "C:/x/conf"
    } else {
        "/x/conf"
    };
    assert_eq!(
        user_dir(os(x), os("/home/u")),
        want(&format!("{x}/sauceeq/presets"))
    );
    assert_eq!(
        user_dir(None, os("/home/u")),
        want("/home/u/.config/sauceeq/presets")
    );
    assert_eq!(
        user_dir(os(""), os("/home/u")),
        want("/home/u/.config/sauceeq/presets")
    );
    assert_eq!(
        user_dir(os("relative/conf"), os("/home/u")),
        want("/home/u/.config/sauceeq/presets"),
        "a relative XDG_CONFIG_HOME is ignored"
    );
    assert_eq!(user_dir(os(x), None), want(&format!("{x}/sauceeq/presets")));
    assert_eq!(user_dir(None, None), None);
    assert_eq!(user_dir(None, os("")), None);
    // The marker sits beside the presets directory: `<config>/sauceeq/default-preset`.
    let store = Store::at(user_dir(None, os("/home/u")).expect("dir"));
    let marker = store.dir().with_file_name(DEFAULT_MARKER);
    assert_eq!(
        marker,
        PathBuf::from("/home/u/.config/sauceeq/default-preset")
    );
}

/// Windows: an absolute `%APPDATA%` stands where `$XDG_CONFIG_HOME` does, so a host started from
/// the desktop (no `HOME`) still has a folder; without it, the XDG rule.
#[test]
fn appdata_stands_for_xdg_config_home_when_it_is_absolute() {
    let os = |s: &'static str| Some(OsStr::new(s));
    let (a, x) = if cfg!(windows) {
        ("C:/Users/u/AppData/Roaming", "C:/x/conf")
    } else {
        ("/users/u/appdata", "/x/conf")
    };
    assert_eq!(config_base(os(a), os(x)), os(a));
    assert_eq!(config_base(os(a), None), os(a));
    assert_eq!(config_base(os("relative"), os(x)), os(x));
    assert_eq!(config_base(os(""), None), None);
    assert_eq!(config_base(None, os(x)), os(x));
    assert_eq!(
        user_dir(config_base(os(a), None), None),
        Some(PathBuf::from(format!("{a}/sauceeq/presets")))
    );
}

// The host stores frequency as log2 Hz, gain and Q in 32-bit floats: a value read back within
// that precision is still the preset's; a value one step further is not.
#[test]
fn is_in_compares_at_the_hosts_storage_precision() {
    let mut p = Preset::default();
    p.bands[2] = Some(BandParams {
        freq_hz: 1000.0,
        gain_db: 3.0,
        q: 2.5,
        ..BandParams::default()
    });
    p.gain_db = -6.0;
    let mut s = crate::backend::EqSnapshot::default();
    p.apply(&mut s);
    assert!(p.is_in(&s));
    // 1 kHz through f32 log2 (`sauceeq-plugin` backend: 999.99985 Hz), gain and Q through f32.
    let stored = |x: f64| f64::from(x as f32);
    let slot = &mut s.bands[2].params;
    slot.freq_hz = f64::from((1000.0f64.log2()) as f32).exp2();
    (slot.gain_db, slot.q) = (stored(3.0 + 1e-7), stored(2.5 * (1.0 + 4e-7)));
    s.output.gain_db = stored(-6.0 + 1e-6);
    assert!(p.is_in(&s), "within the stored precision");
    for change in [
        |s: &mut crate::backend::EqSnapshot| s.bands[2].params.freq_hz = 1000.02,
        |s: &mut crate::backend::EqSnapshot| s.bands[2].params.gain_db = 3.001,
        |s: &mut crate::backend::EqSnapshot| s.bands[2].params.q = 2.5001,
        |s: &mut crate::backend::EqSnapshot| s.bands[2].params.slope = Slope::DbPerOct(18.0),
        |s: &mut crate::backend::EqSnapshot| s.bands[2].params.enabled = false,
        |s: &mut crate::backend::EqSnapshot| s.bands[3].used = true,
        |s: &mut crate::backend::EqSnapshot| s.output.gain_db = -6.001,
        |s: &mut crate::backend::EqSnapshot| s.output.gain_scale = 0.999,
        |s: &mut crate::backend::EqSnapshot| s.output.phase_invert = true,
        |s: &mut crate::backend::EqSnapshot| s.output.auto_gain = true,
    ] {
        let mut changed = s.clone();
        change(&mut changed);
        assert!(!p.is_in(&changed), "{changed:?}");
    }
    // Not preset fields: Bypass, metering, the display, solo.
    let mut other = s.clone();
    other.output.bypass = true;
    other.output.metering = false;
    other.display_range = crate::backend::DisplayRange::Db30;
    other.piano = true;
    other.bands[2].solo = true;
    assert!(p.is_in(&other));
    assert_eq!(MAX_BANDS, p.bands.len());
}
