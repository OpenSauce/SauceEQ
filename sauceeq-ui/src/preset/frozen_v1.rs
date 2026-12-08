//! Frozen from v0.4.0 (f5eff8a) `preset/file.rs`; never edit.
//!
//! The preset reader SauceEQ 0.1 … 0.5 ship, kept as it was so a test can prove that those
//! versions still open a file this version writes (they ignore the `dynamics` section). The
//! file structs below are verbatim copies of f5eff8a's `preset/file.rs` lines 28–198; [`read`]
//! is that file's header check and `from_str` (its `read`, lines 241–247). Only [`bands`], at the
//! end, is not part of the copy: the test's view of what the frozen reader read.

use sauceeq_dsp::band::{BandParams, Shape};
use serde::{Deserialize, Serialize};

use super::Preset;

// ---- verbatim from f5eff8a `preset/file.rs` lines 28–198 ----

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

// ---- end of the verbatim copy ----

/// What f5eff8a's `read` does before it builds a preset (its lines 241–247): the header check,
/// then the whole text into its file structs. `Err` with the reason where it refuses.
fn read(text: &str) -> Result<FileV1, String> {
    let parse = |e: serde_json::Error| e.to_string();
    let header: Header = serde_json::from_str(text).map_err(parse)?;
    if header.format != FORMAT {
        return Err(format!("format {}", header.format));
    }
    serde_json::from_str(text).map_err(parse)
}

/// Not part of the frozen copy: one band entry as the frozen reader read it — band number,
/// shape, frequency Hz, gain dB, Q.
pub(super) type ReadBand = (i64, Shape, f64, f64, f64);

/// Not part of the frozen copy: the bands the frozen [`read`] read from `text` ([`ReadBand`]),
/// in file order; `Err` where it refuses.
pub(super) fn bands(text: &str) -> Result<Vec<ReadBand>, String> {
    let file = read(text)?;
    let band = |b: &BandV1| (b.band, Shape::from(b.shape), b.freq_hz, b.gain_db, b.q);
    Ok(file.bands.iter().map(band).collect())
}
