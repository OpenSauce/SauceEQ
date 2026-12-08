//! The preset file: versioned, human-readable JSON, one file per
//! preset. File structs of their own, converted to and from [`Preset`]; no derive on the
//! snapshot types.
//!
//! ```json
//! {
//!   "format": 1,
//!   "bands": [
//!     { "band": 1, "shape": "bell", "slope": 12.0, "freq_hz": 1000.0, "gain_db": 0.0,
//!       "q": 1.0, "enabled": true }
//!   ],
//!   "output": { "gain_db": 0.0, "gain_scale": 1.0, "auto_gain": false, "phase_invert": false }
//! }
//! ```
//!
//! `bands` lists the used slots by band number (1–24); a slope is dB/oct or `"brickwall"`, the
//! output gain dB or `"-inf"`. A dynamic band (or one whose dynamics are off but changed) also
//! holds a `"dynamics"` object — `on`, `auto`, `range_db`, `threshold_dbfs`, `attack_pct`,
//! `release_pct`, `free`, `low_hz`, `high_hz`, `sidechain` — written only when they are not all
//! the defaults, so a static band's text is the one SauceEQ 0.1 … 0.5 wrote; those versions read
//! the file and ignore the section, and 0.6 ignores `sidechain` (still format 1). Reading: an
//! unknown field is ignored, a missing one takes its default (a missing slope the shape's
//! default slope, a missing `dynamics` every dynamics
//! default: the band static), every value is clamped ([`Preset::clamped`]); a band entry whose
//! number is outside 1–24, or repeats an earlier one, is dropped. A `format` above 1, text that
//! does not parse or a value of the wrong type is an error ([`PresetError`]).

use sauceeq_dsp::band::{BandId, BandParams, Shape, Slope};
use serde::{Deserialize, Serialize};

use super::{Preset, PresetError, stored_dynamics_same};
use crate::backend::params::BandDynamics;

/// The format this version writes and reads.
pub const FORMAT: u64 = 1;

/// Only the version, read first so a newer file is told apart from a broken one.
#[derive(Deserialize)]
struct Header {
    #[serde(default = "format_one")]
    format: u64,
}

const fn format_one() -> u64 {
    FORMAT
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct FileV1 {
    format: u64,
    bands: Vec<BandV1>,
    output: OutputV1,
}

impl Default for FileV1 {
    fn default() -> Self {
        FileV1 {
            format: FORMAT,
            bands: Vec::new(),
            output: OutputV1::default(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct BandV1 {
    /// Band number, 1–24 (`BandId::index` + 1); 0 (missing) drops the entry.
    band: i64,
    shape: ShapeV1,
    #[serde(skip_serializing_if = "Option::is_none")]
    slope: Option<SlopeV1>,
    freq_hz: f64,
    gain_db: f64,
    q: f64,
    enabled: bool,
    /// The band's dynamics; absent for a static band at the defaults.
    #[serde(skip_serializing_if = "Option::is_none")]
    dynamics: Option<DynamicsV1>,
}

/// A band's dynamics; a missing key takes its default.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct DynamicsV1 {
    on: bool,
    auto: bool,
    range_db: f64,
    threshold_dbfs: f64,
    attack_pct: f64,
    release_pct: f64,
    free: bool,
    low_hz: f64,
    high_hz: f64,
    /// The detector hears the sidechain; absent (a 0.6 file) is off.
    sidechain: bool,
}

impl Default for DynamicsV1 {
    fn default() -> Self {
        DynamicsV1::from(BandDynamics::default())
    }
}

impl From<BandDynamics> for DynamicsV1 {
    fn from(d: BandDynamics) -> Self {
        DynamicsV1 {
            on: d.on,
            auto: d.auto,
            range_db: d.range_db,
            threshold_dbfs: d.threshold_db,
            attack_pct: d.attack_pct,
            release_pct: d.release_pct,
            free: d.free,
            low_hz: d.low_hz,
            high_hz: d.high_hz,
            sidechain: d.sidechain,
        }
    }
}

impl From<DynamicsV1> for BandDynamics {
    fn from(d: DynamicsV1) -> Self {
        BandDynamics {
            on: d.on,
            auto: d.auto,
            range_db: d.range_db,
            threshold_db: d.threshold_dbfs,
            attack_pct: d.attack_pct,
            release_pct: d.release_pct,
            free: d.free,
            low_hz: d.low_hz,
            high_hz: d.high_hz,
            sidechain: d.sidechain,
        }
    }
}

impl Default for BandV1 {
    fn default() -> Self {
        let p = BandParams::default();
        BandV1 {
            band: 0,
            shape: ShapeV1::from(p.shape),
            slope: None,
            freq_hz: p.freq_hz,
            gain_db: p.gain_db,
            q: p.q,
            enabled: p.enabled,
            dynamics: None,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct OutputV1 {
    gain_db: GainV1,
    gain_scale: f64,
    auto_gain: bool,
    phase_invert: bool,
}

impl Default for OutputV1 {
    fn default() -> Self {
        let p = Preset::default();
        OutputV1 {
            gain_db: GainV1::from(p.gain_db),
            gain_scale: p.gain_scale,
            auto_gain: p.auto_gain,
            phase_invert: p.phase_invert,
        }
    }
}

/// A shape as a word.
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ShapeV1 {
    Bell,
    LowShelf,
    LowCut,
    HighShelf,
    HighCut,
    Notch,
    BandPass,
    TiltShelf,
    FlatTilt,
    AllPass,
}

impl From<Shape> for ShapeV1 {
    fn from(s: Shape) -> Self {
        match s {
            Shape::Bell => ShapeV1::Bell,
            Shape::LowShelf => ShapeV1::LowShelf,
            Shape::LowCut => ShapeV1::LowCut,
            Shape::HighShelf => ShapeV1::HighShelf,
            Shape::HighCut => ShapeV1::HighCut,
            Shape::Notch => ShapeV1::Notch,
            Shape::BandPass => ShapeV1::BandPass,
            Shape::TiltShelf => ShapeV1::TiltShelf,
            Shape::FlatTilt => ShapeV1::FlatTilt,
            Shape::AllPass => ShapeV1::AllPass,
        }
    }
}

impl From<ShapeV1> for Shape {
    fn from(s: ShapeV1) -> Self {
        match s {
            ShapeV1::Bell => Shape::Bell,
            ShapeV1::LowShelf => Shape::LowShelf,
            ShapeV1::LowCut => Shape::LowCut,
            ShapeV1::HighShelf => Shape::HighShelf,
            ShapeV1::HighCut => Shape::HighCut,
            ShapeV1::Notch => Shape::Notch,
            ShapeV1::BandPass => Shape::BandPass,
            ShapeV1::TiltShelf => Shape::TiltShelf,
            ShapeV1::FlatTilt => Shape::FlatTilt,
            ShapeV1::AllPass => Shape::AllPass,
        }
    }
}

/// The word a slope may be instead of a number.
#[derive(Clone, Copy, Serialize, Deserialize)]
enum SlopeWord {
    #[serde(rename = "brickwall")]
    Brickwall,
}

/// dB/oct, or `"brickwall"`.
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(untagged)]
enum SlopeV1 {
    DbPerOct(f32),
    Word(SlopeWord),
}

/// The word the output gain may be instead of a number.
#[derive(Clone, Copy, Serialize, Deserialize)]
enum GainWord {
    #[serde(rename = "-inf")]
    MinusInfinity,
}

/// dB, or `"-inf"`.
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(untagged)]
enum GainV1 {
    Db(f64),
    Word(GainWord),
}

impl From<f64> for GainV1 {
    fn from(db: f64) -> Self {
        if db == f64::NEG_INFINITY {
            GainV1::Word(GainWord::MinusInfinity)
        } else {
            GainV1::Db(db)
        }
    }
}

/// The text of `preset`'s file: pretty-printed format-1 JSON with a final newline.
#[must_use]
pub fn write(preset: &Preset) -> String {
    // The section only off the defaults: a static band's text stays 0.1 … 0.5's, also after a
    // host round trip moved a value within its storage precision.
    let dynamics = |d: &BandDynamics| {
        (!stored_dynamics_same(d, &BandDynamics::default())).then(|| DynamicsV1::from(*d))
    };
    let bands = (0u8..)
        .zip(preset.bands.iter().zip(&preset.dynamics))
        .filter_map(|(i, (p, d))| p.map(|p| (i, p, d)))
        .map(|(i, p, d)| BandV1 {
            band: i64::from(i) + 1,
            shape: ShapeV1::from(p.shape),
            slope: Some(match p.slope {
                Slope::DbPerOct(s) => SlopeV1::DbPerOct(s),
                Slope::Brickwall => SlopeV1::Word(SlopeWord::Brickwall),
            }),
            freq_hz: p.freq_hz,
            gain_db: p.gain_db,
            q: p.q,
            enabled: p.enabled,
            dynamics: dynamics(d),
        })
        .collect();
    let file = FileV1 {
        format: FORMAT,
        bands,
        output: OutputV1 {
            gain_db: GainV1::from(preset.gain_db),
            gain_scale: preset.gain_scale,
            auto_gain: preset.auto_gain,
            phase_invert: preset.phase_invert,
        },
    };
    // Plain data with finite numbers (−∞ is the word): serialisation cannot fail; an empty
    // string would read back as an error, never as a wrong preset.
    let mut text = serde_json::to_string_pretty(&file).unwrap_or_default();
    text.push('\n');
    text
}

/// The preset in `text` (module docs for the reading rules).
///
/// # Errors
/// [`PresetError::Format`] for a `format` above 1, [`PresetError::Parse`] for anything that is
/// not a format-1 preset.
pub fn read(text: &str) -> Result<Preset, PresetError> {
    let parse = |e: serde_json::Error| PresetError::Parse(e.to_string());
    let header: Header = serde_json::from_str(text).map_err(parse)?;
    if header.format != FORMAT {
        return Err(PresetError::Format(header.format));
    }
    let file: FileV1 = serde_json::from_str(text).map_err(parse)?;
    let mut preset = Preset::default();
    for band in file.bands {
        let index = u8::try_from(band.band).ok().and_then(|n| n.checked_sub(1));
        let Some(id) = index.and_then(BandId::new) else {
            continue;
        };
        let slot = &mut preset.bands[id.index()];
        if slot.is_some() {
            continue;
        }
        let shape = Shape::from(band.shape);
        let slope = match band.slope {
            None => BandParams::default_for(shape).slope,
            Some(SlopeV1::DbPerOct(s)) => Slope::DbPerOct(s),
            Some(SlopeV1::Word(SlopeWord::Brickwall)) => Slope::Brickwall,
        };
        *slot = Some(BandParams {
            shape,
            slope,
            freq_hz: band.freq_hz,
            gain_db: band.gain_db,
            q: band.q,
            enabled: band.enabled,
        });
        // No section: every dynamics default (a preset band is the whole band, so it is static).
        let dynamics = band.dynamics.unwrap_or_default();
        preset.dynamics[id.index()] = BandDynamics::from(dynamics);
    }
    let output = &file.output;
    preset.gain_db = match output.gain_db {
        GainV1::Db(db) => db,
        GainV1::Word(GainWord::MinusInfinity) => f64::NEG_INFINITY,
    };
    preset.gain_scale = output.gain_scale;
    preset.auto_gain = output.auto_gain;
    preset.phase_invert = output.phase_invert;
    Ok(preset.clamped())
}
