//! Preset format and store tests. Every store test runs in a
//! directory of its own under `std::env::temp_dir()`, removed at the end ([`TempStore`]); none
//! touches `$HOME` or sets an environment variable.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use sauceeq_dsp::band::{BandParams, MAX_BANDS, Shape, Slope};

use super::store::{DEFAULT_MARKER, config_base, temp_path, user_dir, valid_name};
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
        dynamics: [crate::backend::params::BandDynamics::default(); MAX_BANDS],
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
    // Brickwall on the cuts (slots 5 and 13) round-trips too.
    assert_eq!(
        full.bands
            .iter()
            .flatten()
            .filter(|b| b.slope == Slope::Brickwall)
            .count(),
        2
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
    // Read back, the Low Cut's Brickwall is Brickwall.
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
    assert_eq!(valid_name("  Vocal air  "), Ok("Vocal air"));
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

// The slope reads back through the host's f32 slope index: an in-between slope (61.2, 90.001)
// or one typed with 4 decimals (37.1234) can come back one f32 step off, and is still the
// preset's (the bar's name stays undimmed); a slope 0.01 dB/oct away, or Brickwall for 96, is not.
#[test]
fn a_slope_one_f32_step_off_is_still_the_presets() {
    for (shape, written) in [
        (Shape::Bell, 61.2f32),
        (Shape::Bell, 90.001),
        (Shape::LowCut, 37.1234),
        (Shape::LowCut, 96.0),
    ] {
        let mut p = Preset::default();
        p.bands[1] = Some(BandParams {
            shape,
            slope: Slope::DbPerOct(written),
            ..BandParams::default()
        });
        let mut s = crate::backend::EqSnapshot::default();
        p.apply(&mut s);
        assert!(p.is_in(&s), "{written}");
        for read in [written.next_up(), written.next_down()] {
            s.bands[1].params.slope = Slope::DbPerOct(read);
            assert!(p.is_in(&s), "{written} read back as {read}");
        }
        for changed in [
            Slope::DbPerOct(written - 0.01),
            Slope::DbPerOct(written + 0.01),
        ] {
            s.bands[1].params.slope = changed;
            assert!(!p.is_in(&s), "{written} changed to {changed:?}");
        }
    }
    let mut p = Preset::default();
    p.bands[0] = Some(BandParams {
        shape: Shape::LowCut,
        slope: Slope::Brickwall,
        ..BandParams::default()
    });
    let mut s = crate::backend::EqSnapshot::default();
    p.apply(&mut s);
    assert!(p.is_in(&s), "Brickwall");
    s.bands[0].params.slope = Slope::DbPerOct(96.0);
    assert!(!p.is_in(&s), "Brickwall is not 96 dB/oct");
}

// ---- The store's rules: the save name, unreadable files, the size cap, case, temp files, the
// marker.

/// The file names in `dir`, sorted.
fn file_names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .expect("dir")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

/// The name a save takes: 1–64 characters after trimming, at most 200 bytes of UTF-8, none of
/// `/ \ : * ? " < > |` or a control character, no leading `.`, no trailing `.` or space, not the
/// built-in in any case, not a Windows device name with or without an extension. A refused name
/// writes nothing.
#[test]
fn a_save_name_follows_one_portable_rule() {
    let t = TempStore::new("save-rule");
    let p = Preset::default();
    let at_64_chars = "a".repeat(64);
    let at_200_bytes = "😀".repeat(50);
    let at_64_chars_128_bytes = "é".repeat(64);
    for name in [
        "Vocal air",
        "a",
        "  padded  ",
        "a.b",
        "x.json",
        "Mix (2) [final] #3 & more",
        "CONSOLE",
        "COM10",
        "LPT0",
        "Console.CON",
        "Flat 2",
        at_64_chars.as_str(),
        at_200_bytes.as_str(),
        at_64_chars_128_bytes.as_str(),
    ] {
        assert_eq!(valid_name(name), Ok(name.trim()), "{name:?}");
    }
    let at_65_chars = "a".repeat(65);
    let at_204_bytes = "😀".repeat(51);
    let at_201_bytes = format!("{}a", "😀".repeat(50));
    for name in [
        "",
        "   ",
        at_65_chars.as_str(),
        at_204_bytes.as_str(),
        at_201_bytes.as_str(),
        "a/b",
        "a\\b",
        "a:b",
        "a*b",
        "a?b",
        "a\"b",
        "a<b",
        "a>b",
        "a|b",
        "a\0b",
        "a\u{7}b",
        "a\u{9b}b",
        ".hidden",
        "ends.",
        "ends...",
        "CON",
        "con",
        "Prn",
        "aux",
        "NUL",
        "nul.txt",
        "COM1",
        "com9",
        "LPT1",
        "lpt9.mix",
        "CON.tar.gz",
        "CON .txt",
    ] {
        assert_eq!(valid_name(name), Err(PresetError::InvalidName), "{name:?}");
        assert_eq!(
            t.store.save(name, &p),
            Err(PresetError::InvalidName),
            "{name:?}"
        );
    }
    for name in ["Flat", "flat", " FLAT ", "fLaT"] {
        assert_eq!(valid_name(name), Err(PresetError::BuiltIn), "{name:?}");
        assert_eq!(t.store.save(name, &p), Err(PresetError::BuiltIn));
    }
    assert!(!t.store.dir().exists(), "nothing written");
}

/// `:` is refused on every OS by the save rule and the listing rule alike (on Windows
/// `dir.join("C:x.json")` leaves the folder; `a:b` names an alternate data stream): a save gets
/// the refused-character message, a load, delete or default under it is no preset, and no file
/// is touched.
#[test]
fn a_colon_is_refused_by_the_save_rule_and_the_listing_rule() {
    use super::store::{NameRule, listed_name, name_rule};
    use crate::bar::message::Failure;

    let t = TempStore::new("colon");
    let p = Preset::default();
    for name in ["C:x", "a:b", ":", "Mix: vocals", " C: "] {
        assert_eq!(name_rule(name), Some(NameRule::ReservedChar), "{name:?}");
        assert_eq!(
            Failure::refused(name).text(),
            "Not saved. No / \\ : * ? \" < > | in a name.",
            "{name:?}"
        );
        assert_eq!(t.store.save(name, &p), Err(PresetError::InvalidName));
        assert_eq!(listed_name(name), Err(PresetError::InvalidName), "{name:?}");
        assert_eq!(
            t.store.load(name),
            Err(PresetError::InvalidName),
            "{name:?}"
        );
        assert_eq!(t.store.delete(name), Err(PresetError::InvalidName));
        assert_eq!(
            t.store.set_default(Some(name)),
            Err(PresetError::InvalidName)
        );
    }
    assert!(!t.store.dir().exists(), "nothing written");
}

/// A file named with `:` (which only a non-Windows file system holds) is not listed, and a
/// marker naming it gives no default.
#[cfg(unix)]
#[test]
fn a_file_named_with_a_colon_is_not_a_preset() {
    let t = TempStore::new("colon-file");
    let text = file::write(&Preset::default());
    t.put("Mix: vocals.json", &text);
    t.put("Vocals.json", &text);
    let marker = t.store.dir().with_file_name(DEFAULT_MARKER);
    std::fs::write(marker, "Mix: vocals\n").expect("marker");
    let listing = t.store.list();
    assert_eq!(listing.names, [BUILT_IN, "Vocals"]);
    assert_eq!(listing.entries.len(), 1, "{listing:?}");
    assert_eq!(t.store.default_name(), None);
}

/// The Windows device names with a superscript digit — `COM¹ COM² COM³ LPT¹ LPT² LPT³`, any case,
/// with or without an extension — get the device-name message, as `COM1` does; `COM⁴` and
/// `COM¹¹` are no device names.
#[test]
fn superscript_com_and_lpt_are_device_names() {
    use super::store::{NameRule, name_rule};
    use crate::bar::message::Failure;

    let t = TempStore::new("superscript");
    let p = Preset::default();
    for name in [
        "COM\u{b9}",
        "COM\u{b2}",
        "COM\u{b3}",
        "LPT\u{b9}",
        "LPT\u{b2}",
        "LPT\u{b3}",
        "com\u{b9}",
        "Lpt\u{b3}.mix",
        "COM\u{b2} .txt",
    ] {
        assert_eq!(name_rule(name), Some(NameRule::DeviceName), "{name:?}");
        assert_eq!(
            Failure::refused(name).text(),
            "Not saved. Windows keeps this name for itself.",
            "{name:?}"
        );
        assert_eq!(valid_name(name), Err(PresetError::InvalidName), "{name:?}");
        assert_eq!(t.store.save(name, &p), Err(PresetError::InvalidName));
    }
    assert!(!t.store.dir().exists(), "nothing written");
    for name in ["COM\u{2074}", "COM\u{b9}\u{b9}", "COM\u{b9}1", "CO\u{b9}"] {
        assert_eq!(name_rule(name), None, "{name:?}");
    }
}

/// A file a hand made under the older, wider rule is still a preset: it is listed, loads, and
/// can be the default. Only a name the older rule refuses (hidden, too long, with `:`) is not a
/// preset.
/// Unix only: Windows cannot hold the files this test makes.
#[cfg(unix)]
#[test]
fn listing_and_loading_keep_names_the_save_rule_refuses() {
    use super::store::listed_name;

    let t = TempStore::new("old-names");
    let p = Preset {
        gain_db: -4.5,
        ..Preset::default()
    };
    let text = file::write(&p);
    let stems = ["Mix* vocals", "CON", "what?", "ends.", "a|b"];
    for stem in stems {
        t.put(&format!("{stem}.json"), &text);
    }
    let too_long = "x".repeat(65);
    t.put(&format!("{too_long}.json"), &text);
    t.put(".hidden.json", &text);
    let listing = t.store.list();
    assert_eq!(
        listing.names,
        [BUILT_IN, "a|b", "CON", "ends.", "Mix* vocals", "what?"]
    );
    assert_eq!(listing.entries.len(), 5, "{listing:?}");
    for stem in stems {
        assert_eq!(t.store.load(stem), Ok(p.clone()), "{stem:?}");
        assert_eq!(listed_name(stem), Ok(stem));
    }
    t.store.set_default(Some("Mix* vocals")).expect("set");
    assert_eq!(t.store.default_name().as_deref(), Some("Mix* vocals"));
    assert_eq!(
        t.store.load(&too_long),
        Err(PresetError::InvalidName),
        "65 characters: not a preset"
    );
    assert_eq!(listed_name(".hidden"), Err(PresetError::InvalidName));
}

/// A `.json` file with a name the list takes that does not read stands in the list in its
/// place, greyed, with why; the readable names (what ‹ › step through) leave it out; reading
/// never changes it. Directories, hidden files and other extensions are not entries.
#[test]
fn an_unreadable_preset_is_listed_greyed_in_its_place_with_its_reason() {
    let t = TempStore::new("greyed");
    let p = Preset::default();
    for name in ["Alpha", "delta", "Golf"] {
        t.store.save(name, &p).expect("save");
    }
    let broken = t.put("Bravo.json", "{ \"format\": 1, \"bands\": [");
    let newer = t.put("charlie.json", "{ \"format\": 2 }");
    let shape = t.put(
        "Echo.json",
        r#"{ "bands": [ { "band": 1, "shape": "wobble" } ] }"#,
    );
    let binary = t.put("foxtrot.json", "");
    std::fs::write(&binary, [0xff, 0xfe, 0x00]).expect("bytes");
    t.put("flat.json", &file::write(&p));
    t.put("notes.txt", "{}");
    t.put(".Hidden.json", "{");
    std::fs::create_dir_all(t.store.dir().join("Folder.json")).expect("dir");
    let listing = t.store.list();
    assert_eq!(listing.names, [BUILT_IN, "Alpha", "delta", "Golf"]);
    let entries: Vec<(&str, bool)> = listing
        .entries
        .iter()
        .map(|e| (e.name.as_str(), e.is_greyed()))
        .collect();
    assert_eq!(
        entries,
        [
            ("Alpha", false),
            ("Bravo", true),
            ("charlie", true),
            ("delta", false),
            ("Echo", true),
            ("flat", true),
            ("foxtrot", true),
            ("Golf", false),
        ]
    );
    let reason = |name: &str| {
        listing
            .entries
            .iter()
            .find(|e| e.name == name)
            .and_then(|e| e.unreadable.clone())
    };
    assert!(matches!(reason("Bravo"), Some(PresetError::Parse(_))));
    assert_eq!(reason("charlie"), Some(PresetError::Format(2)));
    assert!(matches!(reason("Echo"), Some(PresetError::Parse(_))));
    assert!(matches!(reason("foxtrot"), Some(PresetError::Parse(_))));
    assert_eq!(reason("flat"), Some(PresetError::BuiltIn));
    assert_eq!(reason("Alpha"), None);
    let bytes = |p: &Path| std::fs::read(p).expect("still there");
    assert_eq!(bytes(&broken), b"{ \"format\": 1, \"bands\": [");
    assert_eq!(bytes(&newer), b"{ \"format\": 2 }");
    assert_eq!(
        bytes(&shape),
        br#"{ "bands": [ { "band": 1, "shape": "wobble" } ] }"#
    );
    assert_eq!(bytes(&binary), [0xff, 0xfe, 0x00]);
    assert!(
        listing.skipped.iter().any(|(n, _)| n == "Folder"),
        "{listing:?}"
    );
}

/// A preset file over 64 KiB (65 536 bytes) is not read — the list, a pick and the default all
/// go through the one load — and is listed greyed; one of exactly 65 536 bytes reads. The
/// marker is read only up to 1 KiB (1 024 bytes); a longer one names no default.
#[test]
fn a_file_over_the_size_cap_is_not_read_and_is_listed_greyed() {
    let t = TempStore::new("cap");
    let p = Preset {
        gain_db: 2.0,
        ..Preset::default()
    };
    let text = file::write(&p);
    let pad = |len: usize| format!("{text}{}", " ".repeat(len - text.len()));
    let at_cap = t.put("At cap.json", &pad(65_536));
    let over = t.put("Over cap.json", &pad(65_537));
    assert_eq!(t.store.load("At cap"), Ok(p.clone()));
    assert_eq!(t.store.load("Over cap"), Err(PresetError::TooLarge));
    let listing = t.store.list();
    assert_eq!(listing.names, [BUILT_IN, "At cap"]);
    let greyed: Vec<_> = listing
        .entries
        .iter()
        .filter(|e| e.is_greyed())
        .map(|e| (e.name.as_str(), e.unreadable.clone()))
        .collect();
    assert_eq!(greyed, [("Over cap", Some(PresetError::TooLarge))]);
    assert_eq!(std::fs::metadata(&over).expect("kept").len(), 65_537);
    assert_eq!(std::fs::metadata(&at_cap).expect("kept").len(), 65_536);
    // The marker.
    let marker = t.store.dir().with_file_name(DEFAULT_MARKER);
    let line = "At cap\n";
    let marker_of = |len: usize| format!("{line}{}", " ".repeat(len - line.len()));
    std::fs::write(&marker, marker_of(1_024)).expect("write");
    assert_eq!(t.store.default_name().as_deref(), Some("At cap"));
    std::fs::write(&marker, marker_of(1_025)).expect("write");
    assert_eq!(t.store.default_name(), None, "over 1 KiB: no default");
}

/// Names equal ignoring case are one preset: a save writes over the existing file under its
/// own spelling (an exact match first, else the first in list order), the save reports that
/// spelling, the list keeps one entry, and no save removes a file.
#[test]
fn a_save_onto_a_case_variant_writes_over_that_file_under_its_spelling() {
    let t = TempStore::new("case");
    let dir = t.store.dir().to_path_buf();
    let mut p = Preset {
        gain_db: -1.0,
        ..Preset::default()
    };
    assert_eq!(t.store.save_under("Vocal", &p), Ok("Vocal".to_owned()));
    p.gain_db = -2.0;
    assert_eq!(t.store.save_under(" vOCAL ", &p), Ok("Vocal".to_owned()));
    assert_eq!(file_names(&dir), ["Vocal.json"]);
    assert_eq!(t.store.load("Vocal"), Ok(p.clone()));
    assert_eq!(t.store.list().names, [BUILT_IN, "Vocal"]);
    p.gain_db = -3.0;
    t.store.save("VOCAL", &p).expect("save");
    assert_eq!(
        file_names(&dir),
        ["Vocal.json"],
        "save keeps the spelling too"
    );
    assert_eq!(t.store.load("Vocal"), Ok(p.clone()));
    // An unreadable file of that name is written over as well.
    t.put("Bass.json", "{ broken");
    assert_eq!(t.store.save_under("bass", &p), Ok("Bass".to_owned()));
    assert_eq!(t.store.load("Bass"), Ok(p.clone()));
    // Two spellings on disk (a case-sensitive file system only): an exact match wins, else the
    // first in list order (case-blind, then by bytes: "KEYS" before "Keys"); both files stay.
    t.put("Keys.json", "{ \"format\": 1 }");
    t.put("KEYS.json", "{ \"format\": 1 }");
    if file_names(&dir).len() == 4 {
        p.gain_db = -4.0;
        assert_eq!(t.store.save_under("keys", &p), Ok("KEYS".to_owned()));
        assert_eq!(t.store.load("KEYS"), Ok(p.clone()));
        assert_eq!(t.store.load("Keys"), Ok(Preset::default()));
        p.gain_db = -5.0;
        assert_eq!(t.store.save_under("Keys", &p), Ok("Keys".to_owned()));
        assert_eq!(t.store.load("Keys"), Ok(p.clone()));
        assert_eq!(
            file_names(&dir),
            ["Bass.json", "KEYS.json", "Keys.json", "Vocal.json"]
        );
    } else {
        // A case-blind file system (APFS's default, NTFS): the second write kept the first
        // file and its spelling, so there is one preset and a save keeps that spelling.
        assert_eq!(file_names(&dir), ["Bass.json", "Keys.json", "Vocal.json"]);
        p.gain_db = -4.0;
        assert_eq!(t.store.save_under("KEYS", &p), Ok("Keys".to_owned()));
        assert_eq!(t.store.load("Keys"), Ok(p.clone()));
        assert_eq!(t.store.list().names, [BUILT_IN, "Bass", "Keys", "Vocal"]);
    }
}

/// A save and the marker replace their file by renaming a temporary file over it: another name
/// for the old file (a hard link) still holds the old text, which an in-place rewrite would
/// have changed.
#[test]
fn a_save_and_the_marker_replace_their_file_by_rename() {
    let t = TempStore::new("rename");
    let mut p = Preset::default();
    t.store.save("Warm", &p).expect("save");
    let path = t.store.dir().join("Warm.json");
    let old_text = std::fs::read(&path).expect("read");
    let link = t.store.dir().with_file_name("warm-link");
    std::fs::hard_link(&path, &link).expect("link");
    p.gain_db = 5.0;
    t.store.save("Warm", &p).expect("save");
    assert_eq!(std::fs::read(&link).expect("link"), old_text);
    assert_eq!(t.store.load("Warm"), Ok(p));
    let marker = t.store.dir().with_file_name(DEFAULT_MARKER);
    t.store.set_default(Some("Warm")).expect("set");
    let marker_link = t.store.dir().with_file_name("marker-link");
    std::fs::hard_link(&marker, &marker_link).expect("link");
    t.store.set_default(Some(BUILT_IN)).expect("set");
    assert_eq!(std::fs::read_to_string(&marker_link).expect("l"), "Warm\n");
    assert_eq!(std::fs::read_to_string(&marker).expect("m"), "Flat\n");
}

/// A Set as default that cannot be written changes nothing: the old marker stays as it was and
/// no temporary file is left.
#[test]
fn a_failed_set_default_leaves_the_marker_as_it_was() {
    let t = TempStore::new("marker-fail");
    t.store.save("Warm", &Preset::default()).expect("save");
    t.store.save("Cold", &Preset::default()).expect("save");
    let marker = t.store.dir().with_file_name(DEFAULT_MARKER);
    let root = marker.parent().expect("root").to_path_buf();
    // The marker's place is taken by a folder: the rename fails.
    std::fs::create_dir_all(marker.join("inside")).expect("dir");
    assert!(matches!(
        t.store.set_default(Some("Warm")),
        Err(PresetError::Io(..))
    ));
    assert!(marker.join("inside").is_dir(), "the folder untouched");
    assert_eq!(
        file_names(&root),
        ["default-preset", "presets"],
        "no temp left"
    );
    std::fs::remove_dir_all(&marker).expect("rm");
    // A folder that cannot be written: the old marker keeps its text.
    t.store.set_default(Some("Warm")).expect("set");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |m: u32| std::fs::Permissions::from_mode(m);
        std::fs::set_permissions(&root, mode(0o555)).expect("read-only");
        let result = t.store.set_default(Some("Cold"));
        let after = std::fs::read_to_string(&marker).expect("marker");
        std::fs::set_permissions(&root, mode(0o755)).expect("writable");
        if result.is_ok() {
            eprintln!("read-only folder not enforced for this user: case skipped");
        } else {
            assert!(matches!(result, Err(PresetError::Io(..))), "{result:?}");
            assert_eq!(after, "Warm\n");
            assert_eq!(t.store.default_name().as_deref(), Some("Warm"));
            assert_eq!(file_names(&root), ["default-preset", "presets"]);
        }
    }
}

/// Two saves at once in one process never share a temporary file: its name carries the process
/// id and a per-process counter, so eight threads saving one name 25 times each all succeed and
/// leave one whole file and no temporary file.
#[test]
fn two_saves_at_once_in_one_process_never_share_a_temporary_file() {
    let dir = Path::new("some-dir");
    let (a, b) = (temp_path(dir, "Mix"), temp_path(dir, "Mix"));
    assert_ne!(a, b);
    let pid = std::process::id().to_string();
    for path in [&a, &b] {
        let name = path.file_name().and_then(OsStr::to_str).expect("name");
        assert!(
            name.starts_with(".Mix.") && name.ends_with(".tmp"),
            "{name}"
        );
        assert_eq!(name.split('.').nth(2), Some(pid.as_str()), "{name}");
        assert_eq!(path.parent(), Some(dir));
    }
    let t = TempStore::new("race");
    let store = &t.store;
    std::thread::scope(|s| {
        let handles: Vec<_> = (0..8u32)
            .map(|thread| {
                s.spawn(move || {
                    let mut p = Preset::default();
                    (0..25u32)
                        .map(|i| {
                            p.gain_db = f64::from(thread * 25 + i) / 10.0 - 30.0;
                            store.save("Shared", &p)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for h in handles {
            for result in h.join().expect("thread") {
                assert_eq!(result, Ok(()));
            }
        }
    });
    assert_eq!(file_names(store.dir()), ["Shared.json"]);
    assert!(store.load("Shared").is_ok());
}

/// A save never opens a temporary name that is already taken: a file another process left
/// there keeps its bytes, and a link there is not followed to the file it points at.
#[test]
fn a_save_skips_a_taken_temporary_name_and_never_writes_through_it() {
    let t = TempStore::new("taken-temp");
    let store = &t.store;
    let victim = t.put("Victim.json", "victim");
    let dir = store.dir().to_path_buf();
    // The counter is shared by every save in this process: take the names just after the next.
    let first = temp_path(&dir, "Planted");
    let name = first.file_name().and_then(OsStr::to_str).expect("name");
    let next: u64 = name
        .split('.')
        .nth(3)
        .and_then(|n| n.parse().ok())
        .expect("counter");
    let pid = std::process::id();
    let planted: Vec<PathBuf> = (1..=12u64)
        .map(|i| dir.join(format!(".Planted.{pid}.{}.tmp", next + i)))
        .collect();
    for (i, path) in planted.iter().enumerate() {
        #[cfg(unix)]
        if i % 2 == 1 {
            std::os::unix::fs::symlink(&victim, path).expect("link");
            continue;
        }
        let _ = i;
        std::fs::write(path, "planted").expect("plant");
    }
    let preset = Preset {
        gain_db: -3.0,
        ..Preset::default()
    };
    assert_eq!(store.save("Planted", &preset), Ok(()));
    assert_eq!(store.load("Planted").map(|p| p.gain_db), Ok(-3.0));
    assert_eq!(std::fs::read_to_string(&victim).expect("victim"), "victim");
    for path in &planted {
        let meta = std::fs::symlink_metadata(path).expect("still there");
        if meta.file_type().is_symlink() {
            assert_eq!(std::fs::read_link(path).expect("link"), victim);
        } else {
            assert_eq!(std::fs::read_to_string(path).expect("planted"), "planted");
        }
    }
}

/// A cut's `"brickwall"` (written by every version, read as 96 dB/oct by 0.2 / 0.3) loads as
/// Brickwall; on a Bell, a shape without one, as 96 dB/oct.
#[test]
fn brickwall_on_a_cut_loads_as_brickwall_and_on_a_bell_as_96() {
    let text = r#"{ "format": 1, "bands": [
        { "band": 1, "shape": "low_cut", "slope": "brickwall" },
        { "band": 2, "shape": "high_cut", "slope": "brickwall" },
        { "band": 3, "shape": "bell", "slope": "brickwall" }
    ] }"#;
    let p = file::read(text).expect("reads");
    let slopes: Vec<_> = p.bands.iter().take(3).map(|b| b.map(|b| b.slope)).collect();
    let want = [
        Some(Slope::Brickwall),
        Some(Slope::Brickwall),
        Some(Slope::DbPerOct(96.0)),
    ];
    assert_eq!(slopes, want);
    let t = TempStore::new("brickwall");
    t.put("Cut.json", text);
    let loaded = t.store.load("Cut").expect("loads");
    let slopes: Vec<_> = loaded
        .bands
        .iter()
        .take(3)
        .map(|b| b.map(|b| b.slope))
        .collect();
    assert_eq!(slopes, want);
}

/// No migration: a format other than 1, older or newer, is not read.
#[test]
fn a_format_other_than_one_is_never_migrated() {
    assert_eq!(
        file::read(r#"{ "format": 0 }"#),
        Err(PresetError::Format(0))
    );
    assert_eq!(
        file::read(r#"{ "format": 2 }"#),
        Err(PresetError::Format(2))
    );
    assert_eq!(file::read(r#"{ "format": 1 }"#), Ok(Preset::default()));
}

// ---- Rename and remove (the preset-edit work, part 1; approach §2.1, review B1, B2, N1 – N3).

mod file_acts {
    //! [`Store::rename`] and [`Store::remove`]: a user's preset file is never lost or written
    //! over. The move's two choices are tested as tables ([`link_step`], [`after_link`]); the
    //! races are driven through [`move_no_replace`] with the target made first.

    use std::cell::Cell;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime};

    use super::super::store::{
        AfterLink, DEFAULT_MARKER, Follow, Link, NameRule, Removed, RenameError, Renamed, Step,
        Target, after_link, link_step, marker_names, move_no_replace, move_no_replace_with,
    };
    use super::super::{Preset, PresetError, Store};
    use super::{TempStore, bits, file_names, full_preset};

    /// The bytes of `path`.
    fn bytes(path: &Path) -> Vec<u8> {
        std::fs::read(path).expect("read")
    }

    /// The mtime of `path`.
    fn mtime(path: &Path) -> SystemTime {
        std::fs::metadata(path)
            .and_then(|m| m.modified())
            .expect("mtime")
    }

    /// Sets the mtime of `path` to a fixed past instant, so a rewrite would show.
    fn age(path: &Path) {
        let past = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        std::fs::File::options()
            .write(true)
            .open(path)
            .and_then(|f| f.set_modified(past))
            .expect("set mtime");
    }

    fn marker(t: &TempStore) -> PathBuf {
        t.store.dir().with_file_name(DEFAULT_MARKER)
    }

    fn marker_text(t: &TempStore) -> Option<String> {
        std::fs::read_to_string(marker(t)).ok()
    }

    /// Whether the presets folder holds two names differing only in case (it is created).
    fn case_sensitive(t: &TempStore) -> bool {
        let probe = t.put("case-probe.txt", "probe");
        let sensitive = !t.store.dir().join("CASE-PROBE.txt").exists();
        std::fs::remove_file(probe).expect("rm probe");
        sensitive
    }

    fn renamed(name: &str, default: Follow) -> Result<Renamed, RenameError> {
        Ok(Renamed {
            name: name.to_owned(),
            default,
        })
    }

    #[cfg(unix)]
    fn set_mode(path: &Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        let perms = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(path, perms).expect("chmod");
    }

    /// [`Store::rename`] is the act under test throughout.
    fn rename(store: &Store, old: &str, new: &str) -> Result<Renamed, RenameError> {
        store.rename(old, new)
    }

    /// Bytes and mtime move with the file; the old name is gone; it loads as before.
    #[test]
    fn rename_moves_the_file_and_keeps_its_bytes() {
        let t = TempStore::new("rename-moves");
        t.store.save("Drum", &full_preset()).expect("save");
        let old = t.store.dir().join("Drum.json");
        age(&old);
        let (before, when) = (bytes(&old), mtime(&old));
        assert_eq!(
            rename(&t.store, "Drum", "Kick"),
            renamed("Kick", Follow::NotDefault)
        );
        let new = t.store.dir().join("Kick.json");
        assert_eq!(file_names(t.store.dir()), ["Kick.json"]);
        assert_eq!(bytes(&new), before);
        assert_eq!(mtime(&new), when);
        assert_eq!(
            t.store.load("Kick").map(|p| bits(&p)),
            Ok(bits(&full_preset()))
        );
        // The new name is trimmed.
        assert_eq!(
            rename(&t.store, "Kick", "  Snare "),
            renamed("Snare", Follow::NotDefault)
        );
        assert_eq!(file_names(t.store.dir()), ["Snare.json"]);
    }

    /// Another preset's name in any case is a clash: both files untouched, the marker too.
    #[test]
    fn rename_refuses_another_preset_ignoring_case() {
        let t = TempStore::new("rename-clash");
        let drum = t.put("Drum.json", "drum bytes");
        let kick = t.put("kick.json", "kick bytes");
        t.store.set_default(Some("Drum")).expect("default");
        for new in ["kick", "KICK", "Kick"] {
            assert_eq!(
                rename(&t.store, "Drum", new),
                Err(RenameError::Clash),
                "{new}"
            );
        }
        assert_eq!(file_names(t.store.dir()), ["Drum.json", "kick.json"]);
        assert_eq!(bytes(&drum), b"drum bytes");
        assert_eq!(bytes(&kick), b"kick bytes");
        assert_eq!(marker_text(&t).as_deref(), Some("Drum\n"));
        // A folder named like a preset clashes too.
        std::fs::create_dir(t.store.dir().join("Hat.json")).expect("dir");
        assert_eq!(rename(&t.store, "Drum", "hat"), Err(RenameError::Clash));
        assert_eq!(bytes(&drum), b"drum bytes");
    }

    /// A case-only change of its own name: one file, the new spelling, its bytes.
    #[test]
    fn rename_changes_only_the_case() {
        let t = TempStore::new("rename-case");
        let old = t.put("drum.json", "drum bytes");
        age(&old);
        let when = mtime(&old);
        assert_eq!(
            rename(&t.store, "drum", "Drum"),
            renamed("Drum", Follow::NotDefault)
        );
        assert_eq!(file_names(t.store.dir()), ["Drum.json"]);
        let new = t.store.dir().join("Drum.json");
        assert_eq!(bytes(&new), b"drum bytes");
        assert_eq!(mtime(&new), when);
    }

    /// A file no longer there (or no folder) is `Gone`; nothing is created.
    #[test]
    fn rename_of_a_gone_file_is_gone() {
        let t = TempStore::new("rename-gone");
        assert_eq!(rename(&t.store, "Drum", "Kick"), Err(RenameError::Gone));
        assert!(!t.store.dir().exists(), "no folder created");
        t.put("Snare.json", "snare");
        assert_eq!(rename(&t.store, "Drum", "Kick"), Err(RenameError::Gone));
        assert_eq!(file_names(t.store.dir()), ["Snare.json"]);
    }

    /// The same name letter for letter (after trimming): nothing touched, not the file, not the
    /// marker; the default still names it.
    #[test]
    fn rename_to_itself_touches_nothing() {
        let t = TempStore::new("rename-itself");
        let drum = t.put("Drum.json", "drum bytes");
        let kick = t.put("Kick.json", "kick bytes");
        t.store.set_default(Some("Drum")).expect("default");
        age(&drum);
        age(&marker(&t));
        let (file_when, marker_when) = (mtime(&drum), mtime(&marker(&t)));
        for same in ["Drum", " Drum  "] {
            assert_eq!(
                rename(&t.store, "Drum", same),
                renamed("Drum", Follow::Moved)
            );
        }
        assert_eq!(
            rename(&t.store, "Kick", "Kick"),
            renamed("Kick", Follow::NotDefault)
        );
        assert_eq!(file_names(t.store.dir()), ["Drum.json", "Kick.json"]);
        assert_eq!(bytes(&drum), b"drum bytes");
        assert_eq!(bytes(&kick), b"kick bytes");
        assert_eq!(mtime(&drum), file_when);
        assert_eq!(mtime(&marker(&t)), marker_when);
        assert_eq!(marker_text(&t).as_deref(), Some("Drum\n"));
    }

    /// A new name the save rule refuses reports its rule (one name per [`NameRule`]); nothing
    /// is touched.
    #[test]
    fn rename_refuses_a_bad_name() {
        let t = TempStore::new("rename-bad");
        let drum = t.put("Drum.json", "drum bytes");
        let (chars_65, bytes_204) = ("a".repeat(65), "😀".repeat(51));
        let cases = [
            ("   ", NameRule::Empty),
            (chars_65.as_str(), NameRule::TooManyChars),
            (bytes_204.as_str(), NameRule::TooManyBytes),
            ("a*b", NameRule::ReservedChar),
            ("a\u{1}b", NameRule::ControlChar),
            (".a", NameRule::LeadingDot),
            ("a.", NameRule::TrailingDot),
            ("FLAT", NameRule::Flat),
            ("con.txt", NameRule::DeviceName),
        ];
        for (new, rule) in cases {
            assert_eq!(
                rename(&t.store, "Drum", new),
                Err(RenameError::Refused(rule)),
                "{new:?}"
            );
        }
        assert_eq!(file_names(t.store.dir()), ["Drum.json"]);
        assert_eq!(bytes(&drum), b"drum bytes");
    }

    /// The built-in has no file: renaming it is refused in any case; a name the listing rule
    /// refuses fails too. Nothing is created.
    #[test]
    fn rename_of_flat_is_refused() {
        let t = TempStore::new("rename-flat");
        for old in ["Flat", "flat", " FLAT "] {
            assert_eq!(
                rename(&t.store, old, "Kick"),
                Err(RenameError::Failed(PresetError::BuiltIn)),
                "{old}"
            );
        }
        assert_eq!(
            rename(&t.store, "a/b", "Kick"),
            Err(RenameError::Failed(PresetError::InvalidName))
        );
        assert!(!t.store.dir().exists());
    }

    /// B2: a file made under the new name after the clash check is never replaced: the link
    /// fails, the move reports `Clash`, both files are byte-identical.
    #[test]
    fn rename_never_replaces_a_file_made_after_the_check() {
        let t = TempStore::new("move-race");
        let drum = t.put("drum.json", "drum bytes");
        let kick = t.put("kick.json", "made after the check");
        assert_eq!(move_no_replace(&drum, &kick), Err(RenameError::Clash));
        assert_eq!(bytes(&drum), b"drum bytes");
        assert_eq!(bytes(&kick), b"made after the check");
        assert_eq!(file_names(t.store.dir()), ["drum.json", "kick.json"]);
    }

    /// B2: on a case-sensitive folder, a case variant made after the check is another file:
    /// `Clash`, never the plain rename that would replace it.
    #[cfg(unix)]
    #[test]
    fn rename_never_replaces_a_case_variant_made_after_the_check() {
        let t = TempStore::new("move-case-race");
        if !case_sensitive(&t) {
            eprintln!("case-blind folder: case skipped");
            return;
        }
        let drum = t.put("drum.json", "drum bytes");
        let variant = t.put("Drum.json", "made after the check");
        assert_eq!(move_no_replace(&drum, &variant), Err(RenameError::Clash));
        assert_eq!(bytes(&drum), b"drum bytes");
        assert_eq!(bytes(&variant), b"made after the check");
        assert_eq!(file_names(t.store.dir()), ["Drum.json", "drum.json"]);
    }

    /// The link step's choice: every row of approach §2.1 step 4, B2's same-file condition on
    /// the case-only path, and N2's fallback row.
    #[test]
    fn link_step_table() {
        use Link::{AlreadyExists, Done, NotFound, Other as Unsupported};
        use Step::{Clash, Failed, Gone, Linked, Rename};
        use Target::{Missing, Other, SameFile, Unknown};
        for same in [false, true] {
            for target in [Missing, SameFile, Other, Unknown] {
                assert_eq!(link_step(Done, same, target), Linked);
                assert_eq!(link_step(NotFound, same, target), Gone);
            }
        }
        let rows = [
            // A case-blind file system seeing its own file: change the case in place.
            (AlreadyExists, true, SameFile, Rename),
            // B2: a case variant that is another file (or not provably `old`): never replaced.
            (AlreadyExists, true, Other, Clash),
            (AlreadyExists, true, Missing, Clash),
            (AlreadyExists, true, Unknown, Clash),
            // Another preset's name: a race lost after the clash check.
            (AlreadyExists, false, Other, Clash),
            (AlreadyExists, false, SameFile, Clash),
            (AlreadyExists, false, Missing, Clash),
            (AlreadyExists, false, Unknown, Clash),
            // No hard links: rename where nothing stands, or `old` itself (N2).
            (Unsupported, false, Missing, Rename),
            (Unsupported, true, Missing, Rename),
            (Unsupported, true, SameFile, Rename),
            (Unsupported, false, SameFile, Clash),
            (Unsupported, true, Other, Clash),
            (Unsupported, false, Other, Clash),
            (Unsupported, true, Unknown, Failed),
            (Unsupported, false, Unknown, Failed),
        ];
        for (link, same, target, step) in rows {
            assert_eq!(
                link_step(link, same, target),
                step,
                "{link:?} {same} {target:?}"
            );
        }
    }

    /// The step after a good link (B1): `NotFound` is moved; another error rolls back only
    /// while `old` is still there, else keeps `new`; `old` is looked up only on such an error.
    #[test]
    fn after_link_table() {
        let other = || Err(std::io::Error::other("remove failed"));
        let not_found = || Err(std::io::Error::from(std::io::ErrorKind::NotFound));
        let asked = Cell::new(0);
        let there = |v: bool| {
            let asked = &asked;
            move || {
                asked.set(asked.get() + 1);
                v
            }
        };
        assert_eq!(after_link(&Ok(()), there(true)), AfterLink::Moved);
        assert_eq!(after_link(&not_found(), there(true)), AfterLink::Moved);
        assert_eq!(after_link(&not_found(), there(false)), AfterLink::Moved);
        assert_eq!(asked.get(), 0, "old not looked up after a good remove");
        assert_eq!(after_link(&other(), there(true)), AfterLink::RollBack);
        assert_eq!(after_link(&other(), there(false)), AfterLink::KeepNew);
        assert_eq!(asked.get(), 2);
    }

    /// B1: the remove step reports an error although `old` is gone (a retried network remove):
    /// the rollback does not run, `new` keeps the only copy, the result is `Failed`.
    #[test]
    fn rename_rollback_never_removes_the_only_copy() {
        let t = TempStore::new("move-only-copy");
        let drum = t.put("drum.json", "drum bytes");
        let kick = t.store.dir().join("kick.json");
        let result = move_no_replace_with(&drum, &kick, |p| {
            std::fs::remove_file(p)?;
            Err(std::io::Error::other("retried remove"))
        });
        assert!(
            matches!(result, Err(RenameError::Failed(PresetError::Io(..)))),
            "{result:?}"
        );
        assert_eq!(bytes(&kick), b"drum bytes");
        assert_eq!(file_names(t.store.dir()), ["kick.json"]);
    }

    /// B1's plain rollback: the remove step fails and `old` is still there: `new` is removed
    /// again, `old` intact, the result is `Failed`.
    #[test]
    fn rename_rolls_back_while_the_old_name_stays() {
        let t = TempStore::new("move-rollback");
        let drum = t.put("drum.json", "drum bytes");
        let kick = t.store.dir().join("kick.json");
        let result = move_no_replace_with(&drum, &kick, |_| {
            Err(std::io::Error::other("remove failed"))
        });
        assert!(
            matches!(result, Err(RenameError::Failed(PresetError::Io(..)))),
            "{result:?}"
        );
        assert_eq!(bytes(&drum), b"drum bytes");
        assert_eq!(file_names(t.store.dir()), ["drum.json"]);
    }

    /// A move that fails touches neither the file nor the marker (the file first, the marker
    /// second): the presets folder read-only. Skipped where the mode is not enforced (root).
    #[cfg(unix)]
    #[test]
    fn rename_failure_keeps_the_file_and_the_marker() {
        let t = TempStore::new("rename-fail");
        let drum = t.put("Drum.json", "drum bytes");
        t.store.set_default(Some("Drum")).expect("default");
        set_mode(t.store.dir(), 0o555);
        let result = rename(&t.store, "Drum", "Kick");
        set_mode(t.store.dir(), 0o755);
        if result.is_ok() {
            eprintln!("read-only folder not enforced for this user: case skipped");
            return;
        }
        assert!(
            matches!(result, Err(RenameError::Failed(PresetError::Io(..)))),
            "{result:?}"
        );
        assert_eq!(file_names(t.store.dir()), ["Drum.json"]);
        assert_eq!(bytes(&drum), b"drum bytes");
        assert_eq!(marker_text(&t).as_deref(), Some("Drum\n"));
        assert_eq!(t.store.default_name().as_deref(), Some("Drum"));
    }

    /// The marker follows a rename of the default (N3): letter for letter always; in another
    /// case only where the file system resolved it to this file (the rule's function, and the
    /// real folder where it is case-blind); a Linux case-variant file keeps its marker.
    #[test]
    fn rename_moves_the_marker() {
        let t = TempStore::new("rename-marker");
        t.put("Drum.json", "drum bytes");
        t.store.set_default(Some("Drum")).expect("default");
        assert_eq!(
            rename(&t.store, "Drum", "Kick"),
            renamed("Kick", Follow::Moved)
        );
        assert_eq!(marker_text(&t).as_deref(), Some("Kick\n"));
        assert_eq!(t.store.default_name().as_deref(), Some("Kick"));

        let stems = |s: &[&str]| s.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(marker_names("Drum", "Drum", false, &[]), "exact, even gone");
        assert!(marker_names("drum", "Drum", true, &stems(&["Drum"])));
        assert!(!marker_names("drum", "Drum", false, &stems(&["Drum"])));
        assert!(!marker_names(
            "drum",
            "Drum",
            true,
            &stems(&["Drum", "drum"])
        ));
        assert!(!marker_names(
            "Snare",
            "Drum",
            true,
            &stems(&["Drum", "Snare"])
        ));

        let t = TempStore::new("rename-marker-case");
        if case_sensitive(&t) {
            let variant = t.put("drum.json", "variant bytes");
            t.put("Drum.json", "drum bytes");
            t.store.set_default(Some("drum")).expect("default");
            assert_eq!(
                rename(&t.store, "Drum", "Kick"),
                renamed("Kick", Follow::NotDefault)
            );
            assert_eq!(file_names(t.store.dir()), ["Kick.json", "drum.json"]);
            assert_eq!(bytes(&variant), b"variant bytes");
            assert_eq!(marker_text(&t).as_deref(), Some("drum\n"));
            assert_eq!(t.store.default_name().as_deref(), Some("drum"));
        } else {
            t.put("Drum.json", "drum bytes");
            t.store.set_default(Some("drum")).expect("default");
            assert_eq!(
                rename(&t.store, "Drum", "Kick"),
                renamed("Kick", Follow::Moved)
            );
            assert_eq!(marker_text(&t).as_deref(), Some("Kick\n"));
        }
    }

    /// N3: a marker naming no file (`drum`, the file `Drum.json` on a case-sensitive folder) is
    /// no default and is not rewritten by a rename of `Drum`.
    #[cfg(unix)]
    #[test]
    fn rename_leaves_a_marker_that_named_no_file() {
        let t = TempStore::new("rename-stale-marker");
        if !case_sensitive(&t) {
            eprintln!("case-blind folder: case skipped");
            return;
        }
        t.put("Drum.json", "drum bytes");
        t.store.set_default(Some("drum")).expect("default");
        assert_eq!(t.store.default_name(), None);
        assert_eq!(
            rename(&t.store, "Drum", "Kick"),
            renamed("Kick", Follow::NotDefault)
        );
        assert_eq!(marker_text(&t).as_deref(), Some("drum\n"));
        assert_eq!(t.store.default_name(), None);
    }

    /// The marker's folder read-only: the file moves, the marker cannot: `Ok` with `NotMoved`.
    /// Skipped where the mode is not enforced (root).
    #[cfg(unix)]
    #[test]
    fn rename_reports_a_marker_not_moved() {
        let t = TempStore::new("rename-marker-stuck");
        t.put("Drum.json", "drum bytes");
        t.store.set_default(Some("Drum")).expect("default");
        let root = marker(&t).parent().expect("root").to_path_buf();
        set_mode(&root, 0o555);
        let result = rename(&t.store, "Drum", "Kick");
        set_mode(&root, 0o755);
        if result == renamed("Kick", Follow::Moved) {
            eprintln!("read-only folder not enforced for this user: case skipped");
            return;
        }
        let not_moved = matches!(
            &result,
            Ok(Renamed { name, default: Follow::NotMoved(PresetError::Io(..)) }) if name == "Kick"
        );
        assert!(not_moved, "{result:?}");
        assert_eq!(file_names(t.store.dir()), ["Kick.json"]);
        assert_eq!(bytes(&t.store.dir().join("Kick.json")), b"drum bytes");
        assert_eq!(marker_text(&t).as_deref(), Some("Drum\n"));
        assert_eq!(t.store.default_name(), None);
    }

    /// A rename of a preset that is not the default writes no marker: another preset's marker
    /// keeps its text and mtime; without a marker none is made.
    #[test]
    fn rename_of_a_preset_that_is_not_the_default_writes_no_marker() {
        let t = TempStore::new("rename-no-marker");
        t.put("Drum.json", "drum bytes");
        t.put("Kick.json", "kick bytes");
        assert_eq!(
            rename(&t.store, "Drum", "Snare"),
            renamed("Snare", Follow::NotDefault)
        );
        assert!(!marker(&t).exists(), "no marker made");
        t.store.set_default(Some("Kick")).expect("default");
        age(&marker(&t));
        let when = mtime(&marker(&t));
        assert_eq!(
            rename(&t.store, "Snare", "Hat"),
            renamed("Hat", Follow::NotDefault)
        );
        assert_eq!(marker_text(&t).as_deref(), Some("Kick\n"));
        assert_eq!(mtime(&marker(&t)), when);
        assert_eq!(file_names(t.store.dir()), ["Hat.json", "Kick.json"]);
    }

    /// Remove deletes the file and, for the default, drops the marker.
    #[test]
    fn remove_deletes_and_drops_the_marker() {
        let t = TempStore::new("remove");
        t.store.save("Drum", &Preset::default()).expect("save");
        t.put("Kick.json", "kick bytes");
        t.store.set_default(Some("Drum")).expect("default");
        assert_eq!(
            t.store.remove("Drum"),
            Ok(Removed {
                gone_before: false,
                default: Follow::Moved
            })
        );
        assert_eq!(file_names(t.store.dir()), ["Kick.json"]);
        assert!(!marker(&t).exists());
        assert_eq!(t.store.default_name(), None);
    }

    /// A file already gone is no failure (F-4); a marker naming it is dropped all the same.
    #[test]
    fn remove_of_a_gone_file_is_no_failure() {
        let t = TempStore::new("remove-gone");
        let gone = Ok(Removed {
            gone_before: true,
            default: Follow::NotDefault,
        });
        assert_eq!(t.store.remove("Drum"), gone);
        t.put("Kick.json", "kick bytes");
        assert_eq!(t.store.remove("Drum"), gone);
        t.store.set_default(Some("Drum")).expect("default");
        assert_eq!(
            t.store.remove("Drum"),
            Ok(Removed {
                gone_before: true,
                default: Follow::Moved
            })
        );
        assert!(!marker(&t).exists());
        assert_eq!(file_names(t.store.dir()), ["Kick.json"]);
    }

    /// A remove that fails keeps the file and the marker (the presets folder read-only).
    /// Skipped where the mode is not enforced (root).
    #[cfg(unix)]
    #[test]
    fn remove_failure_keeps_the_file() {
        let t = TempStore::new("remove-fail");
        let drum = t.put("Drum.json", "drum bytes");
        t.store.set_default(Some("Drum")).expect("default");
        set_mode(t.store.dir(), 0o555);
        let result = t.store.remove("Drum");
        set_mode(t.store.dir(), 0o755);
        if result.is_ok() {
            eprintln!("read-only folder not enforced for this user: case skipped");
            return;
        }
        assert!(matches!(result, Err(PresetError::Io(..))), "{result:?}");
        assert_eq!(bytes(&drum), b"drum bytes");
        assert_eq!(marker_text(&t).as_deref(), Some("Drum\n"));
        assert_eq!(t.store.default_name().as_deref(), Some("Drum"));
    }

    /// Removing a preset that is not the default leaves the marker as it is.
    #[test]
    fn remove_leaves_another_presets_marker() {
        let t = TempStore::new("remove-other");
        t.put("Drum.json", "drum bytes");
        t.put("Kick.json", "kick bytes");
        t.store.set_default(Some("Kick")).expect("default");
        assert_eq!(
            t.store.remove("Drum"),
            Ok(Removed {
                gone_before: false,
                default: Follow::NotDefault
            })
        );
        assert_eq!(marker_text(&t).as_deref(), Some("Kick\n"));
        assert_eq!(t.store.default_name().as_deref(), Some("Kick"));
        assert_eq!(file_names(t.store.dir()), ["Kick.json"]);
    }

    /// The built-in has no file to remove, in any case; a name the listing rule refuses fails.
    #[test]
    fn remove_of_flat_is_refused() {
        let t = TempStore::new("remove-flat");
        t.put("Drum.json", "drum bytes");
        t.store.set_default(Some("Flat")).expect("default");
        for name in ["Flat", "flat"] {
            assert_eq!(t.store.remove(name), Err(PresetError::BuiltIn), "{name}");
        }
        assert_eq!(t.store.remove("a/b"), Err(PresetError::InvalidName));
        assert_eq!(marker_text(&t).as_deref(), Some("Flat\n"));
        assert_eq!(file_names(t.store.dir()), ["Drum.json"]);
    }
}

// A preset band at the dynamics defaults (a file without the section) and every unused slot load
// static at the defaults, also where a band was dynamic before.
#[test]
fn apply_resets_every_bands_dynamics() {
    use crate::backend::params::BandDynamics;
    let mut s = crate::backend::EqSnapshot::default();
    s.dynamics[2] = BandDynamics {
        on: true,
        auto: false,
        range_db: 9.0,
        free: true,
        ..BandDynamics::default()
    };
    s.dynamics[7].threshold_db = -50.0;
    let mut p = Preset::default();
    p.bands[2] = Some(BandParams::default());
    p.apply(&mut s);
    assert!(s.dynamics.iter().all(|&d| d == BandDynamics::default()));
    assert!(s.bands[2].used);
}

/// A preset holds each used band's dynamics: the file's optional `dynamics` section (still
/// format 1), what SauceEQ 0.1 … 0.5 read of it, and `Preset::{of, is_in}`.
pub(crate) mod dynamics_section {
    use sauceeq_dsp::band::{BandParams, Shape};

    use super::super::{Preset, file, frozen_v1};
    use super::full_preset;
    use crate::backend::EqSnapshot;
    use crate::backend::params::BandDynamics;

    /// Band 3's dynamics in [`dynamic_preset`]: on, Auto off, range +9 dB, threshold −50 dBFS,
    /// attack 10 %, release 90 %, Free on at 300 Hz … 3 kHz.
    pub(crate) fn band3_dynamics() -> BandDynamics {
        BandDynamics {
            on: true,
            auto: false,
            range_db: 9.0,
            threshold_db: -50.0,
            attack_pct: 10.0,
            release_pct: 90.0,
            free: true,
            low_hz: 300.0,
            high_hz: 3000.0,
            sidechain: false,
        }
    }

    /// Band 3 a Bell at 1 kHz, +4 dB, Q 2, dynamic ([`band3_dynamics`]); band 5 a High Shelf
    /// at 8 kHz, −2.5 dB, Q 0.7, static; the output at its defaults.
    pub(crate) fn dynamic_preset() -> Preset {
        let mut p = Preset::default();
        p.bands[2] = Some(BandParams {
            freq_hz: 1000.0,
            gain_db: 4.0,
            q: 2.0,
            ..BandParams::default_for(Shape::Bell)
        });
        p.dynamics[2] = band3_dynamics();
        p.bands[4] = Some(BandParams {
            freq_hz: 8000.0,
            gain_db: -2.5,
            q: 0.7,
            ..BandParams::default_for(Shape::HighShelf)
        });
        p
    }

    /// FNV-1a (64 bit) of `text`: a pin of a long text without holding it.
    fn fnv1a(text: &str) -> u64 {
        text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
    }

    /// The length and [`fnv1a`] of `file::write(&full_preset())` before presets held dynamics
    /// (measured on the 48a head, 527a199): a static preset's text is unchanged.
    const STATIC_TEXT: (usize, u64) = (4525, 0xc7be_dae3_7f81_f90e);

    // (1) A dynamic band and a static one: exactly equal after write → read; only band 3's
    // entry holds a section, with the nine keys.
    #[test]
    fn a_dynamic_band_round_trips_and_only_it_holds_the_section() {
        let p = dynamic_preset();
        let text = file::write(&p);
        assert_eq!(text.matches("\"dynamics\"").count(), 1, "{text}");
        let at = |key: &str| text.find(key).unwrap_or_else(|| panic!("{key} in {text}"));
        assert!(at("\"band\": 3") < at("\"dynamics\"") && at("\"dynamics\"") < at("\"band\": 5"));
        for key in [
            "\"on\": true",
            "\"auto\": false",
            "\"range_db\": 9.0",
            "\"threshold_dbfs\": -50.0",
            "\"attack_pct\": 10.0",
            "\"release_pct\": 90.0",
            "\"free\": true",
            "\"low_hz\": 300.0",
            "\"high_hz\": 3000.0",
        ] {
            at(key);
        }
        assert!(text.contains("\"format\": 1"), "still format 1");
        assert_eq!(file::read(&text), Ok(p));
    }

    // (2) Dynamic off keeps its values: band 5 off with range +12 dB holds a section too.
    #[test]
    fn a_band_with_dynamics_off_but_changed_round_trips() {
        let mut p = dynamic_preset();
        p.dynamics[4] = BandDynamics {
            range_db: 12.0,
            ..BandDynamics::default()
        };
        let text = file::write(&p);
        assert_eq!(text.matches("\"dynamics\"").count(), 2, "{text}");
        let read = file::read(&text).expect("reads");
        assert!(!read.dynamics[4].on);
        assert_eq!(read.dynamics[4].range_db, 12.0);
        assert_eq!(read, p);
    }

    // (3) A static preset's text is today's (pinned), also with dynamics a host round trip moved
    // within its storage precision; that text reads every band static at the defaults.
    #[test]
    fn a_static_presets_text_is_unchanged_and_reads_static() {
        let full = full_preset();
        let text = file::write(&full);
        assert_eq!((text.len(), fnv1a(&text)), STATIC_TEXT, "today's text");
        assert!(!text.contains("dynamics"));
        let mut nudged = full.clone();
        nudged.dynamics = [BandDynamics {
            threshold_db: -30.000_05,
            low_hz: 100.000_05,
            high_hz: 9_999.995,
            ..BandDynamics::default()
        }; 24];
        assert_eq!(file::write(&nudged), text, "within the storage precision");
        let read = file::read(&text).expect("reads");
        let defaults = BandDynamics {
            on: false,
            auto: true,
            range_db: -6.0,
            threshold_db: -30.0,
            attack_pct: 50.0,
            release_pct: 50.0,
            free: false,
            low_hz: 100.0,
            high_hz: 10_000.0,
            sidechain: false,
        };
        assert!(read.bands.iter().all(Option::is_some), "24 bands");
        assert_eq!(read.dynamics, [defaults; 24]);
    }

    /// A format-1 band entry of number `band` (Bell 1 kHz, 0 dB, Q 1) with `dynamics` after it.
    fn entry(band: u8, dynamics: &str) -> String {
        format!(
            r#"{{ "band": {band}, "shape": "bell", "freq_hz": 1000.0, "gain_db": 0.0, "q": 1.0, "enabled": true{dynamics} }}"#
        )
    }

    // (4) A section's missing keys take their defaults; its values are clamped.
    #[test]
    fn a_partial_section_takes_defaults_and_values_clamp() {
        let text = format!(
            r#"{{ "format": 1, "bands": [ {}, {}, {} ] }}"#,
            entry(3, r#", "dynamics": { "on": true }"#),
            entry(4, r#", "dynamics": { "range_db": 40.0, "low_hz": 5.0 }"#),
            entry(6, ""),
        );
        let read = file::read(&text).expect("reads");
        let defaults = BandDynamics {
            on: false,
            auto: true,
            range_db: -6.0,
            threshold_db: -30.0,
            attack_pct: 50.0,
            release_pct: 50.0,
            free: false,
            low_hz: 100.0,
            high_hz: 10_000.0,
            sidechain: false,
        };
        let on = BandDynamics {
            on: true,
            ..defaults
        };
        assert_eq!(read.dynamics[2], on, "only \"on\" given");
        let clamped = BandDynamics {
            range_db: 30.0,
            low_hz: 10.0,
            ..defaults
        };
        assert_eq!(read.dynamics[3], clamped, "range 40 → 30, low 5 Hz → 10 Hz");
        assert_eq!(read.dynamics[5], defaults, "no section: static");
    }

    // (5) The reader of SauceEQ 0.1 … 0.5 (frozen) opens a file with a section and reads the
    // bands as written; it refuses a format it does not know.
    #[test]
    fn the_frozen_reader_opens_a_file_with_dynamics() {
        let text = file::write(&dynamic_preset());
        let bands = frozen_v1::bands(&text).expect("0.1 … 0.5 open it");
        assert_eq!(
            bands,
            [
                (3, Shape::Bell, 1000.0, 4.0, 2.0),
                (5, Shape::HighShelf, 8000.0, -2.5, 0.7)
            ]
        );
        assert!(frozen_v1::bands(r#"{ "format": 2 }"#).is_err());
    }

    // (5b) Sidechain: band 3 keyed round trips exactly with `"sidechain": true` in its section
    // (still format 1); the frozen reader opens that file; a section without the key (a 0.6
    // file) reads Sidechain off; a band whose only change is Sidechain holds a section; a static
    // band at the defaults still writes none.
    #[test]
    fn the_sidechain_key_round_trips_and_defaults_off() {
        let mut p = dynamic_preset();
        p.dynamics[2].sidechain = true;
        let text = file::write(&p);
        assert!(text.contains("\"sidechain\": true"), "{text}");
        assert!(text.contains("\"format\": 1"), "still format 1");
        assert_eq!(
            text.matches("\"dynamics\"").count(),
            1,
            "band 5 static: none"
        );
        let read = file::read(&text).expect("reads");
        assert!(read.dynamics[2].sidechain);
        assert_eq!(read, p);
        assert_eq!(frozen_v1::bands(&text).map(|b| b.len()), Ok(2), "0.1 … 0.5");
        let old = format!(
            r#"{{ "format": 1, "bands": [ {} ] }}"#,
            entry(3, r#", "dynamics": { "on": true, "range_db": -12.0 }"#),
        );
        let read = file::read(&old).expect("reads");
        assert!(
            read.dynamics[2].on && !read.dynamics[2].sidechain,
            "0.6: off"
        );
        let mut keyed_only = dynamic_preset();
        keyed_only.dynamics[4].sidechain = true;
        let text = file::write(&keyed_only);
        assert_eq!(text.matches("\"dynamics\"").count(), 2, "{text}");
        assert_eq!(file::read(&text), Ok(keyed_only));
    }

    // (6) `is_in` compares each used band's dynamics within the host's storage precision (range:
    // 1e-4 dB), never an unused slot's; `of` takes a used slot's dynamics, the default for an
    // unused one.
    #[test]
    fn is_in_and_of_see_the_used_bands_dynamics() {
        let p = dynamic_preset();
        let mut s = EqSnapshot::default();
        s.dynamics[10] = band3_dynamics();
        p.apply(&mut s);
        assert_eq!(s.dynamics[2], band3_dynamics());
        assert!(p.is_in(&s));
        for (delta, holds) in [(2e-4, false), (0.5e-4, true)] {
            let mut moved = s.clone();
            moved.dynamics[2].range_db += delta;
            assert_eq!(p.is_in(&moved), holds, "range moved by {delta}");
        }
        let mut unused = s.clone();
        unused.dynamics[10].on = true;
        assert!(
            p.is_in(&unused),
            "an unused slot's dynamics are no preset's"
        );
        let of = Preset::of(&unused);
        assert_eq!(of.dynamics[2], band3_dynamics());
        assert_eq!(
            of.dynamics[10],
            BandDynamics::default(),
            "unused: the default"
        );
        assert_eq!(of, p);
    }
}
