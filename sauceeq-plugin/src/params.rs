//! Host-visible parameters: 24 band
//! slots × {Exists, Active, Frequency, Gain, Q, Shape, Slope, Dynamic, Auto Threshold, Range,
//! Threshold, Attack, Release, Detector Free, Detector Low, Detector High}, Output gain,
//! Bypass, Depth, Phase invert and Auto gain, with these host
//! value semantics:
//!
//! - The names are SauceEQ's.
//! - Plain values, ranges and index orders:
//!   Frequency is log2(Hz), Q is a 0…1 log position, Shape is a menu index,
//!   Slope a continuous index over the slope list (`sauceeq_dsp::band::slope_index`:
//!   0, 6, 12 … 96 dB/oct at 0 … 9, linear between them; 9.5 … 10 is Brickwall). Host
//!   automation is therefore linear in log-frequency and log-Q. The dynamics: Range dB,
//!   Threshold dBFS, Attack / Release per cent, the Free detector's corners log2(Hz).
//! - Display strings and typed-entry parsing come from `sauceeq_dsp::units`,
//!   so the host shows exactly the UI's strings and parses text like the UI
//!   (numbers clamp to the range, impossible tokens reject).
//! - Band params have no smoothers: coefficient transitions belong to the EQ
//!   processor. Nor has `output_gain`: `SauceEq::run` ramps it.
//! - [`SauceEqParams::band`] / [`SauceEqParams::band_used`] / [`SauceEqParams::dynamics`]
//!   are the snapshot API for the audio path and the UI backend: pure and allocation-free.
//!
//! Ids are stable (hosts key saved state on them): the derive suffixes the
//! per-band ids with the 1-based slot, `band_freq_1` … `band_freq_24`; the
//! names are built per slot because the derive only prefixes the *group*.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32};
use std::sync::{Arc, Mutex};

use nice_plug::prelude::*;
use sauceeq_dsp::band::{
    BandParams, DEFAULT_FREQ_HZ, DEFAULT_GAIN_DB, Dynamics, MAX_BANDS, SLOPE_INDEX_MAX, Shape,
    Slope, slope_from_index, slope_index,
};
use sauceeq_dsp::dynamics::{
    AUTO_DEFAULT, CORNER_HIGH_DEFAULT_HZ, CORNER_LOW_DEFAULT_HZ, CORNER_MAX_HZ, CORNER_MIN_HZ,
    RANGE_DEFAULT_DB, RANGE_MAX_DB, RANGE_MIN_DB, THRESHOLD_DEFAULT_DBFS, THRESHOLD_MAX_DBFS,
    THRESHOLD_MIN_DBFS, TIME_DEFAULT_PCT, TIME_MAX_PCT, TIME_MIN_PCT,
};
use sauceeq_dsp::units::{format, freq, gain, parse, q};
use sauceeq_ui::backend::AbKept;
use sauceeq_ui::backend::params::{GAIN_SCALE_MAX, GAIN_SCALE_MIN};

/// Sentinel used for "−∞ dB" on the output gain (nice-plug's convention,
/// `util::MINUS_INFINITY_DB`). Values at or below it display and parse as `-inf`.
pub(crate) const OUTPUT_GAIN_MIN_DB: f32 = util::MINUS_INFINITY_DB;
/// Output gain upper bound (−∞ … +36 dB).
pub(crate) const OUTPUT_GAIN_MAX_DB: f32 = 36.0;

// `SauceEqParams::slope_drags` holds a bit per band slot.
const _: () = assert!(MAX_BANDS <= 32);

/// Stable id of [`SauceEqParams::gain_scale`] (the `#[id]` attribute takes a
/// literal; `id_list_is_exact_unique_and_stable` ties the two).
#[cfg(test)]
pub(crate) const GAIN_SCALE_ID: &str = "gain_scale";
/// Stable id of [`SauceEqParams::phase_invert`].
#[cfg(test)]
pub(crate) const PHASE_INVERT_ID: &str = "phase_invert";
/// Stable id of [`SauceEqParams::auto_gain`].
#[cfg(test)]
pub(crate) const AUTO_GAIN_ID: &str = "auto_gain";

/// Depth default: host value 1.0 = 100 % (a
/// fresh output button reads "100%").
pub(crate) const GAIN_SCALE_DEFAULT: f32 = 1.0;
/// Phase invert default: off.
pub(crate) const PHASE_INVERT_DEFAULT: bool = false;
/// Auto gain default: off.
pub(crate) const AUTO_GAIN_DEFAULT: bool = false;
const _: () = assert!(GAIN_SCALE_DEFAULT == 1.0 && !PHASE_INVERT_DEFAULT && !AUTO_GAIN_DEFAULT);

/// Highest host Shape index (10 shapes, `Shape::ALL` order = the shape menu's order).
const SHAPE_INDEX_MAX: i32 = 9;
/// Default host Slope index: 12 dB/oct.
const DEFAULT_SLOPE_INDEX: f32 = 2.0;
/// Default host Shape index: Bell.
const DEFAULT_SHAPE_INDEX: i32 = 0;

const _: () = assert!(SHAPE_INDEX_MAX as usize + 1 == Shape::ALL.len());
const _: () = assert!(SLOPE_INDEX_MAX == 10.0 && DEFAULT_SLOPE_INDEX == 2.0);

/// Host-visible parameters.
#[derive(Params)]
pub struct SauceEqParams {
    /// The 24 band slots. Ids `band_<param>_<n>`, groups "Band n".
    #[nested(array, group = "Band")]
    pub bands: [BandParamSet; MAX_BANDS],

    /// Output gain in dB. Range −∞ … +36 dB, default 0 dB.
    /// Stored in dB with `OUTPUT_GAIN_MIN_DB` standing in for −∞; the knob
    /// taper the UI shows is a UI concern (`sauceeq_ui`), not the host range.
    /// The id `output_gain` is stable (saved states key on it).
    #[id = "output_gain"]
    pub output_gain: FloatParam,

    /// Global bypass, the host's bypass switch.
    #[id = "bypass"]
    pub bypass: BoolParam,

    /// Depth: every gain band's dB gain × this factor before it reaches
    /// the EQ (`BandParams::with_gain_scale`). Linear
    /// `GAIN_SCALE_MIN` … `GAIN_SCALE_MAX` of `sauceeq_ui` (0 … 2, UNVERIFIED
    /// there), default 1.0 = 100 %. No smoother: the EQ glides the scaled
    /// gains itself (`EqProcessor::set_band`).
    #[id = "gain_scale"]
    pub gain_scale: FloatParam,

    /// Phase invert: the processed output negated in `SauceEq::run`, at once
    /// from the block that carries the change. No
    /// smoother.
    #[id = "phase_invert"]
    pub phase_invert: BoolParam,

    /// Auto gain: `SauceEq::run` reads
    /// it and applies the dsp law's make-up gain (`EqProcessor::auto_gain_target`)
    /// through a 10 ms ramp.
    #[id = "auto_gain"]
    pub auto_gain: BoolParam,

    /// UI state that is not a host parameter (metering, analyzer settings,
    /// display range, piano display), saved with the project. Keys and encoding belong to `crate::backend`
    /// Missing keys read as defaults.
    #[persist = "ui"]
    pub ui_state: Mutex<BTreeMap<String, f64>>,

    /// The name of the preset the instance is on: saved with the
    /// session under the key "preset" (`null` when none). A session saved before it has no such
    /// key and loads into a new instance as none. Read and written by the editor only
    /// (`crate::backend`, UI thread); nothing in `process` touches it.
    #[persist = "preset"]
    pub preset_name: Mutex<Option<String>>,

    /// The soloed band: 0 = none, n = band slot n (1-based).
    /// Neither a host parameter nor saved: no attribute,
    /// so the derive skips it and a project never reloads with a solo stuck
    /// on. Written by the editor (`crate::backend`), read once per block by
    /// the audio thread.
    pub solo: AtomicU8,

    /// The bands with a slope drag live, bit `i` for band slot `i` (#40): set by the editor
    /// when a drag gesture begins on a band's Slope, cleared at that gesture's end and when the
    /// editor closes (`crate::backend`); read once per block by the audio thread, which hands
    /// it to the processor (`EqProcessor::set_slope_drag`). Neither a host parameter nor saved.
    /// Two editors on one band share its bit: either one's end clears it for both (an early
    /// end, never a stuck bit).
    pub slope_drags: AtomicU32,

    /// The A/B pair: the
    /// live slot's letter and the other slot's content, with the record of a switch whose host
    /// writes were still unconfirmed. Kept by the instance, so it
    /// survives the editor closing; no attribute, so the derive skips it and it is not saved with
    /// the session: a reload, like a new instance, starts with A live and B at the defaults (and
    /// no record), and a host state load writes only the host parameters (the live slot). Read
    /// and written by the editor only (`crate::backend`, UI thread); nothing in `process` touches
    /// it.
    // INFERRED: the state chunk is the same with B at defaults, B used, B = A and B live.
    pub ab: Mutex<AbKept>,

    /// The Gain-Q switch: one setting for the
    /// instance, off when it is created (the fresh start's value). Neither a host parameter nor
    /// saved: no attribute, so the derive skips it — the switch changes no host parameter and
    /// not the state chunk — and a host state load leaves it as
    /// it was. The instance keeps it across editor closes. Read and written by the editor only
    /// (`crate::backend`, UI thread); nothing in `process` touches it (Gain-Q has no effect on
    /// the sound, only on what a gesture writes).
    pub gain_q: AtomicBool,
}

/// One band slot's host parameters, in the per-band index order.
#[derive(Params)]
pub struct BandParamSet {
    /// "Band n Exists": whether the slot holds a band. Default off.
    #[id = "band_used"]
    pub used: BoolParam,
    /// "Band n Active": the band's bypass light. Default on.
    #[id = "band_enabled"]
    pub enabled: BoolParam,
    /// "Band n Frequency": log2(Hz), linear over log2(10) … log2(30000).
    #[id = "band_freq"]
    pub freq: FloatParam,
    /// "Band n Gain": dB, −30 … +30.
    #[id = "band_gain"]
    pub gain: FloatParam,
    /// "Band n Q": v ∈ 0…1, Q = 0.025 · 1600^v (`units::q::normalized_to_q`).
    #[id = "band_q"]
    pub q: FloatParam,
    /// "Band n Shape": index into `Shape::ALL` (the shape menu's order).
    #[id = "band_shape"]
    pub shape: IntParam,
    /// "Band n Slope": the continuous slope index 0 … 10 ([`slope_from_index`]: 0, 6, 12, 18,
    /// 24, 30, 36, 48, 72, 96 dB/oct at the whole indices, index 4 = 24 VERIFIED by SET5;
    /// linear between them; 9 … 9.5 is 96, from 9.5 Brickwall). Shape-independent: the band's
    /// shape clamps it in [`SauceEqParams::band`] (Brickwall on a Low or High Cut, 96 dB/oct
    /// elsewhere). Brickwall is the top (normalised 1.0), so a lane at 0.95 … 1.0 asks for it;
    /// 0.1 – 0.3 saved this id as an integer, which `filter_state` rewrites to the same index.
    #[id = "band_slope"]
    pub slope: FloatParam,
    /// "Band n Dynamic": whether the band is dynamic. Default off. Turning it off writes
    /// nothing else: the eight settings below stay and come back with it.
    #[id = "band_dyn"]
    pub dynamic: BoolParam,
    /// "Band n Auto Threshold": the threshold follows the signal. Default on
    /// (`dynamics::AUTO_DEFAULT`).
    #[id = "band_auto"]
    pub auto: BoolParam,
    /// "Band n Range": dB, linear −30 … +30, default −6.
    #[id = "band_range"]
    pub range: FloatParam,
    /// "Band n Threshold": dBFS, linear −80 … 0, default −30.
    #[id = "band_threshold"]
    pub threshold: FloatParam,
    /// "Band n Attack": per cent, linear 0 … 100, default 50.
    #[id = "band_attack"]
    pub attack: FloatParam,
    /// "Band n Release": per cent, linear 0 … 100, default 50.
    #[id = "band_release"]
    pub release: FloatParam,
    /// "Band n Detector Free": the detector uses the corners below instead of following the
    /// band. Default off.
    #[id = "band_det_free"]
    pub det_free: BoolParam,
    /// "Band n Detector Low": the Free detector's low corner, log2(Hz), linear over
    /// log2(10) … log2(20000), default log2(100).
    #[id = "band_det_low"]
    pub det_low: FloatParam,
    /// "Band n Detector High": the Free detector's high corner, log2(Hz), same range,
    /// default log2(10000).
    #[id = "band_det_high"]
    pub det_high: FloatParam,
    /// "Band n Sidechain": the band's detector hears the plug-in's sidechain input instead of
    /// its main input. Default off (a 0.6 session loads with every band on the input).
    #[id = "band_sidechain"]
    pub sidechain: BoolParam,
}

impl SauceEqParams {
    /// Band slot `i` (0-based) as clamped plain values: unsmoothed host
    /// values converted to Hz / dB / Q / `Shape` / `Slope`, then
    /// [`BandParams::clamp`] (so a slope index illegal for the shape lands on
    /// the shape's nearest legal slope). Pure and allocation-free; called per
    /// block. An index ≥ [`MAX_BANDS`] returns the default band instead of
    /// panicking (audio-thread safety).
    #[must_use]
    pub fn band(&self, i: usize) -> BandParams {
        self.bands
            .get(i)
            .map_or_else(BandParams::default, BandParamSet::snapshot)
    }

    /// Whether band slot `i` (0-based) holds a band. `false` for an index
    /// ≥ [`MAX_BANDS`]. Pure and allocation-free.
    #[must_use]
    pub fn band_used(&self, i: usize) -> bool {
        self.bands.get(i).is_some_and(|b| b.used.value())
    }

    /// Band slot `i`'s (0-based) dynamics as clamped values: `None` when its Dynamic switch is
    /// off or `i` ≥ [`MAX_BANDS`]; else range, threshold, Auto, attack, release and, with
    /// Detector Free on, the corners in Hz, through [`Dynamics::clamp`]. Pure and
    /// allocation-free; called per block.
    #[must_use]
    pub fn dynamics(&self, i: usize) -> Option<Dynamics> {
        self.bands.get(i).and_then(BandParamSet::dynamics)
    }

    /// Whether band slot `i`'s (0-based) detector hears the sidechain ("Band n Sidechain"),
    /// whatever its Dynamic switch. `false` for an index ≥ [`MAX_BANDS`]. Pure and
    /// allocation-free; called per block.
    #[must_use]
    pub fn sidechain(&self, i: usize) -> bool {
        self.bands.get(i).is_some_and(|b| b.sidechain.value())
    }
}

impl BandParamSet {
    /// Band slot `number` (1-based, as in the host names "Band 1 …").
    fn new(number: usize) -> Self {
        let name = |what: &str| format!("Band {number} {what}");
        Self {
            used: BoolParam::new(name("Exists"), false),
            enabled: BoolParam::new(name("Active"), true),
            freq: FloatParam::new(
                name("Frequency"),
                hz_to_log2(DEFAULT_FREQ_HZ),
                FloatRange::Linear {
                    min: hz_to_log2(freq::FREQ_MIN),
                    max: hz_to_log2(freq::FREQ_MAX),
                },
            )
            .with_value_to_string(Arc::new(|v| format::format_frequency(log2_to_hz(v))))
            .with_string_to_value(Arc::new(|text| {
                parse::parse_frequency(text)
                    .map(|hz| hz_to_log2(freq::clamp_hz(hz, DEFAULT_FREQ_HZ)))
            })),
            gain: FloatParam::new(
                name("Gain"),
                DEFAULT_GAIN_DB as f32,
                FloatRange::Linear {
                    min: gain::GAIN_MIN as f32,
                    max: gain::GAIN_MAX as f32,
                },
            )
            .with_value_to_string(Arc::new(|db| format::format_gain(f64::from(db))))
            .with_string_to_value(Arc::new(|text| {
                parse::parse_gain(text).map(|db| gain::clamp_db(db, DEFAULT_GAIN_DB) as f32)
            })),
            q: FloatParam::new(
                name("Q"),
                q::q_to_normalized(q::Q_DEFAULT) as f32,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_value_to_string(Arc::new(|v| format::format_q(norm_to_q(v))))
            .with_string_to_value(Arc::new(|text| {
                parse::parse_q(text)
                    .map(|value| q::q_to_normalized(q::clamp_q(value, q::Q_DEFAULT)) as f32)
            })),
            shape: IntParam::new(
                name("Shape"),
                DEFAULT_SHAPE_INDEX,
                IntRange::Linear {
                    min: 0,
                    max: SHAPE_INDEX_MAX,
                },
            )
            .with_value_to_string(Arc::new(|i| shape_from_index(i).name().to_owned()))
            .with_string_to_value(Arc::new(shape_index_from_name)),
            slope: FloatParam::new(
                name("Slope"),
                DEFAULT_SLOPE_INDEX,
                FloatRange::Linear {
                    min: 0.0,
                    max: SLOPE_INDEX_MAX as f32,
                },
            )
            .with_value_to_string(Arc::new(|v| format::format_slope(host_slope(v))))
            .with_string_to_value(Arc::new(|text| {
                parse::parse_slope(text).map(typed_slope_index)
            })),
            dynamic: BoolParam::new(name("Dynamic"), false),
            auto: BoolParam::new(name("Auto Threshold"), AUTO_DEFAULT),
            range: linear_param(
                name("Range"),
                (RANGE_MIN_DB, RANGE_MAX_DB, RANGE_DEFAULT_DB),
                format::format_range,
                parse::parse_range,
            ),
            threshold: linear_param(
                name("Threshold"),
                (
                    THRESHOLD_MIN_DBFS,
                    THRESHOLD_MAX_DBFS,
                    THRESHOLD_DEFAULT_DBFS,
                ),
                format::format_threshold,
                parse::parse_threshold,
            ),
            attack: linear_param(
                name("Attack"),
                (TIME_MIN_PCT, TIME_MAX_PCT, TIME_DEFAULT_PCT),
                format::format_time_percent,
                parse::parse_time_percent,
            ),
            release: linear_param(
                name("Release"),
                (TIME_MIN_PCT, TIME_MAX_PCT, TIME_DEFAULT_PCT),
                format::format_time_percent,
                parse::parse_time_percent,
            ),
            det_free: BoolParam::new(name("Detector Free"), false),
            det_low: corner_param(name("Detector Low"), CORNER_LOW_DEFAULT_HZ),
            det_high: corner_param(name("Detector High"), CORNER_HIGH_DEFAULT_HZ),
            sidechain: BoolParam::new(name("Sidechain"), false),
        }
    }

    /// This slot's dynamics (`None` with Dynamic off), clamped.
    fn dynamics(&self) -> Option<Dynamics> {
        self.dynamic.value().then(|| {
            Dynamics {
                range_db: f64::from(self.range.value()),
                threshold_db: f64::from(self.threshold.value()),
                auto: self.auto.value(),
                attack_pct: f64::from(self.attack.value()),
                release_pct: f64::from(self.release.value()),
                free: self.det_free.value().then(|| {
                    (
                        log2_to_corner_hz(self.det_low.value(), CORNER_LOW_DEFAULT_HZ),
                        log2_to_corner_hz(self.det_high.value(), CORNER_HIGH_DEFAULT_HZ),
                    )
                }),
            }
            .clamp()
        })
    }

    /// This slot's unsmoothed values as clamped [`BandParams`].
    fn snapshot(&self) -> BandParams {
        band_from_plain(
            self.shape.value(),
            self.slope.value(),
            self.freq.value(),
            self.gain.value(),
            self.q.value(),
            self.enabled.value(),
        )
    }
}

/// `v` into `min ..= max`; NaN gives `fallback`.
fn within(v: f64, min: f64, max: f64, fallback: f64) -> f64 {
    if v.is_nan() {
        fallback
    } else {
        v.clamp(min, max)
    }
}

/// A linear float parameter over `(min, max, default)` whose plain value is the unit's own
/// number (dB, dBFS, %): text through `to_text`, typed text through `from_text`, a parsed
/// number clamped into the range (NaN → the default), impossible text → `None`.
fn linear_param(
    name: String,
    (min, max, default): (f64, f64, f64),
    to_text: fn(f64) -> String,
    from_text: fn(&str) -> Option<f64>,
) -> FloatParam {
    FloatParam::new(
        name,
        default as f32,
        FloatRange::Linear {
            min: min as f32,
            max: max as f32,
        },
    )
    .with_value_to_string(Arc::new(move |v| to_text(f64::from(v))))
    .with_string_to_value(Arc::new(move |text| {
        typed_plain(from_text, text, (min, max, default))
    }))
}

/// Typed text → a linear parameter's plain value: `from_text`'s number clamped into
/// `min ..= max` (NaN → `default`); impossible text → `None`.
fn typed_plain(
    from_text: fn(&str) -> Option<f64>,
    text: &str,
    (min, max, default): (f64, f64, f64),
) -> Option<f32> {
    from_text(text).map(|v| within(v, min, max, default) as f32)
}

/// A Free detector corner parameter: log2(Hz) linear over log2(10) … log2(20000); its text is
/// the decoded Hz through `format_corner`, typed text through `parse_corner`, clamped into
/// the corner range (NaN → the default).
fn corner_param(name: String, default_hz: f64) -> FloatParam {
    FloatParam::new(
        name,
        hz_to_log2(default_hz),
        FloatRange::Linear {
            min: hz_to_log2(CORNER_MIN_HZ),
            max: hz_to_log2(CORNER_MAX_HZ),
        },
    )
    .with_value_to_string(Arc::new(move |v| {
        format::format_corner(log2_to_corner_hz(v, default_hz))
    }))
    .with_string_to_value(Arc::new(move |text| {
        parse::parse_corner(text)
            .map(|hz| hz_to_log2(within(hz, CORNER_MIN_HZ, CORNER_MAX_HZ, default_hz)))
    }))
}

/// Host plain values → clamped [`BandParams`]. Pure, allocation-free.
fn band_from_plain(
    shape: i32,
    slope: f32,
    freq_log2: f32,
    gain_db: f32,
    q_norm: f32,
    enabled: bool,
) -> BandParams {
    BandParams {
        shape: shape_from_index(shape),
        slope: slope_from_index(f64::from(slope)),
        freq_hz: log2_to_hz(freq_log2),
        gain_db: f64::from(gain_db),
        q: q::normalized_to_q(f64::from(q_norm)),
        enabled,
    }
    .clamp()
}

/// Hz → host Frequency plain value (log2 Hz).
fn hz_to_log2(hz: f64) -> f32 {
    hz.log2() as f32
}

/// Significant digits the decoded frequency is rounded to.
/// The host stores log2 Hz as f32, so 2^v carries up to 3.3e-7 relative
/// noise (1 kHz reads 999.99985 Hz). Six digits is coarser than that noise
/// everywhere in 10 Hz … 30 kHz (half a step ≥ 5e-6 relative), so 1 kHz and
/// every typed value of ≤ 6 digits come back exact, and finer than the
/// 5-digit display (`format_frequency`), so no shown value changes.
const FREQ_SIGNIFICANT_DIGITS: i32 = 6;

/// Host Frequency plain value → Hz: rounded to
/// [`FREQ_SIGNIFICANT_DIGITS`], then clamped to the band range. Display and
/// [`SauceEqParams::band`] both use it, so the host string is the UI's
/// string of the value `band()` returns. Allocation-free.
fn log2_to_hz(v: f32) -> f64 {
    freq::clamp_hz(round_decoded_hz(v), DEFAULT_FREQ_HZ)
}

/// Host log2(Hz) plain value → Hz rounded to [`FREQ_SIGNIFICANT_DIGITS`], not clamped
/// (non-finite and non-positive values pass through). [`log2_to_hz`] and
/// [`log2_to_corner_hz`] share it.
fn round_decoded_hz(v: f32) -> f64 {
    let hz = f64::from(v).exp2();
    if hz.is_finite() && hz > 0.0 {
        // `exponent` is 0…5 inside the clamp ranges, so `scale` is an exact
        // power of ten and the division is correctly rounded.
        let exponent = hz.log10().floor() as i32;
        let scale = 10f64.powi(FREQ_SIGNIFICANT_DIGITS - 1 - exponent);
        (hz * scale).round() / scale
    } else {
        hz
    }
}

/// Host Detector Low / High plain value (log2 Hz) → Hz: rounded as the band frequency is,
/// then clamped to the corner range (NaN → `fallback`). Allocation-free.
fn log2_to_corner_hz(v: f32, fallback: f64) -> f64 {
    within(round_decoded_hz(v), CORNER_MIN_HZ, CORNER_MAX_HZ, fallback)
}

/// Host Q plain value (0…1) → Q, clamped.
fn norm_to_q(v: f32) -> f64 {
    q::clamp_q(q::normalized_to_q(f64::from(v)), q::Q_DEFAULT)
}

/// Host Shape index → shape; out-of-range indices clamp to the ends.
fn shape_from_index(i: i32) -> Shape {
    let i = usize::try_from(i.clamp(0, SHAPE_INDEX_MAX)).unwrap_or(0);
    Shape::ALL[i]
}

/// Shape name (as shown in the menu, any case) → host Shape index.
fn shape_index_from_name(text: &str) -> Option<i32> {
    let text = text.trim();
    Shape::ALL
        .iter()
        .position(|s| s.name().eq_ignore_ascii_case(text))
        .and_then(|i| i32::try_from(i).ok())
}

/// Host Slope index → slope as a cut (the widest slope range) takes it ([`slope_from_index`]:
/// out of range clamps; from 9.5 Brickwall, read back as "Brickwall"); the band's own shape
/// then clamps it (96 dB/oct on a non-cut).
fn host_slope(index: f32) -> Slope {
    Shape::LowCut.clamp_slope(slope_from_index(f64::from(index)))
}

/// Typed slope → host Slope index, as a cut takes it: Brickwall → 10, a dB/oct value → its
/// own index ([`slope_index`]; "7.75" → 1.2916666, read back "7.8 dB/oct"), out-of-range
/// numbers clamp to 0 / 96 like the UI's.
fn typed_slope_index(slope: Slope) -> f32 {
    slope_index(Shape::LowCut.clamp_slope(slope)) as f32
}

impl Default for SauceEqParams {
    fn default() -> Self {
        Self {
            bands: std::array::from_fn(|i| BandParamSet::new(i + 1)),
            output_gain: FloatParam::new(
                "Output gain",
                0.0,
                FloatRange::Linear {
                    min: OUTPUT_GAIN_MIN_DB,
                    max: OUTPUT_GAIN_MAX_DB,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(Arc::new(|db| {
                if db <= OUTPUT_GAIN_MIN_DB {
                    String::from("-inf")
                } else {
                    format!("{db:.1}")
                }
            }))
            .with_string_to_value(Arc::new(|text| {
                // Strip an optional, case-insensitive "dB" unit suffix.
                let text = text.trim();
                let text = ["dB", "db", "DB", "Db"]
                    .iter()
                    .find_map(|unit| text.strip_suffix(unit))
                    .unwrap_or(text)
                    .trim();
                if text.eq_ignore_ascii_case("-inf") || text == "-∞" {
                    Some(OUTPUT_GAIN_MIN_DB)
                } else {
                    text.parse().ok()
                }
            })),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
            gain_scale: FloatParam::new(
                "Depth",
                GAIN_SCALE_DEFAULT,
                FloatRange::Linear {
                    min: GAIN_SCALE_MIN as f32,
                    max: GAIN_SCALE_MAX as f32,
                },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),
            phase_invert: BoolParam::new("Phase invert", PHASE_INVERT_DEFAULT),
            auto_gain: BoolParam::new("Auto gain", AUTO_GAIN_DEFAULT),
            ui_state: Mutex::new(BTreeMap::new()),
            preset_name: Mutex::new(None),
            solo: AtomicU8::new(0),
            slope_drags: AtomicU32::new(0),
            ab: Mutex::new(AbKept::default()),
            gain_q: AtomicBool::new(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::f64::consts::LOG2_10;

    use sauceeq_dsp::units::format::{format_frequency, format_gain, format_q, format_slope};

    use super::*;

    /// Per-band ids in the per-band order (Used, Enabled, Frequency,
    /// Gain, Q, Shape, Slope, then the nine dynamics and Sidechain), before the derive's `_<n>`
    /// suffix (`band_freq_1`).
    const BAND_IDS: [&str; 17] = [
        "band_used",
        "band_enabled",
        "band_freq",
        "band_gain",
        "band_q",
        "band_shape",
        "band_slope",
        "band_dyn",
        "band_auto",
        "band_range",
        "band_threshold",
        "band_attack",
        "band_release",
        "band_det_free",
        "band_det_low",
        "band_det_high",
        "band_sidechain",
    ];

    const fn db(s: f32) -> Slope {
        Slope::DbPerOct(s)
    }

    fn display<P: Param>(p: &P, plain: P::Plain) -> String {
        p.normalized_value_to_string(p.preview_normalized(plain), true)
    }

    fn parse<P: Param>(p: &P, text: &str) -> Option<P::Plain> {
        p.string_to_normalized_value(text)
            .map(|n| p.preview_plain(n))
    }

    fn assert_close(actual: f64, expected: f64, tol: f64, what: &str) {
        assert!(
            (actual - expected).abs() <= tol,
            "{what}: {actual} vs {expected} (tol {tol})"
        );
    }

    /// `parse(display(x)) ≈ x` within `tol`, and the parsed value displays
    /// the same string (the host text is a fixed point).
    /// A parsed host Slope index, within the f32 noise of nice-plug's plain ↔ normalised trip.
    fn assert_index(parsed: Option<f32>, want: f32) {
        let got = parsed.unwrap_or_else(|| panic!("no index, want {want}"));
        assert!((got - want).abs() < 1e-5, "index {got}, want {want}");
    }

    fn assert_float_round_trip(p: &FloatParam, values: &[f32], tol: f64) {
        for &x in values {
            let text = display(p, x);
            let back = parse(p, &text).unwrap_or_else(|| panic!("{} parses {text:?}", p.name()));
            assert_close(f64::from(back), f64::from(x), tol, p.name());
            assert_eq!(display(p, back), text, "{} {x}", p.name());
        }
    }

    // Spec: 24 × 17 band ids + output_gain + bypass + gain_scale +
    // phase_invert + auto_gain, unique, exact
    // strings; per-band ids carry the 1-based slot suffix, groups are "Band n".
    #[test]
    fn id_list_is_exact_unique_and_stable() {
        let params = SauceEqParams::default();
        let map = params.param_map();
        let ids: Vec<&str> = map.iter().map(|(id, _, _)| id.as_str()).collect();
        let mut expected: Vec<String> = (1..=24)
            .flat_map(|n| BAND_IDS.iter().map(move |base| format!("{base}_{n}")))
            .collect();
        for id in [
            "output_gain",
            "bypass",
            "gain_scale",
            "phase_invert",
            "auto_gain",
        ] {
            expected.push(id.to_owned());
        }
        assert_eq!(ids, expected);
        assert_eq!(ids.len(), 413);
        assert_eq!(ids.iter().collect::<HashSet<_>>().len(), 413, "ids unique");
        assert_eq!(
            ids[408..413],
            [
                "output_gain",
                "bypass",
                "gain_scale",
                "phase_invert",
                "auto_gain"
            ]
        );
        assert_eq!(ids[406], "band_det_high_24");
        assert_eq!(ids[407], "band_sidechain_24");
        // Sidechain follows Detector High in every band's block of 17.
        for n in 0..24 {
            assert_eq!(ids[n * 17 + 15], format!("band_det_high_{}", n + 1));
            assert_eq!(ids[n * 17 + 16], format!("band_sidechain_{}", n + 1));
        }
        // The id constants `SauceEq::filter_state` fills are the attributes'.
        assert_eq!(
            [ids[410], ids[411], ids[412]],
            [GAIN_SCALE_ID, PHASE_INVERT_ID, AUTO_GAIN_ID]
        );
        for id in [
            "band_used_1",
            "band_freq_1",
            "band_q_12",
            "band_freq_24",
            "band_slope_24",
            "output_gain",
            "bypass",
        ] {
            assert!(ids.contains(&id), "{id}");
        }
        let group = |id: &str| {
            map.iter()
                .find(|(i, _, _)| i == id)
                .map(|(_, _, g)| g.clone())
        };
        assert_eq!(group("band_freq_1").as_deref(), Some("Band 1"));
        assert_eq!(group("band_slope_24").as_deref(), Some("Band 24"));
        assert_eq!(group("output_gain").as_deref(), Some(""));
    }

    // The host names, character for character; ids, ranges and
    // formatters are untouched. The Shape value of index 8 shows "Even Tilt".
    #[test]
    fn host_parameter_names() {
        let params = SauceEqParams::default();
        // Exact names joined with "|", one literal per checked band.
        let cases = [
            (
                0,
                "Band 1 Exists|Band 1 Active|Band 1 Frequency|Band 1 Gain|Band 1 Q|Band 1 Shape|Band 1 Slope|Band 1 Dynamic|Band 1 Auto Threshold|Band 1 Range|Band 1 Threshold|Band 1 Attack|Band 1 Release|Band 1 Detector Free|Band 1 Detector Low|Band 1 Detector High|Band 1 Sidechain",
            ),
            (
                11,
                "Band 12 Exists|Band 12 Active|Band 12 Frequency|Band 12 Gain|Band 12 Q|Band 12 Shape|Band 12 Slope|Band 12 Dynamic|Band 12 Auto Threshold|Band 12 Range|Band 12 Threshold|Band 12 Attack|Band 12 Release|Band 12 Detector Free|Band 12 Detector Low|Band 12 Detector High|Band 12 Sidechain",
            ),
            (
                23,
                "Band 24 Exists|Band 24 Active|Band 24 Frequency|Band 24 Gain|Band 24 Q|Band 24 Shape|Band 24 Slope|Band 24 Dynamic|Band 24 Auto Threshold|Band 24 Range|Band 24 Threshold|Band 24 Attack|Band 24 Release|Band 24 Detector Free|Band 24 Detector Low|Band 24 Detector High|Band 24 Sidechain",
            ),
        ];
        for (i, names) in cases {
            let b = &params.bands[i];
            let actual = [
                b.used.name(),
                b.enabled.name(),
                b.freq.name(),
                b.gain.name(),
                b.q.name(),
                b.shape.name(),
                b.slope.name(),
                b.dynamic.name(),
                b.auto.name(),
                b.range.name(),
                b.threshold.name(),
                b.attack.name(),
                b.release.name(),
                b.det_free.name(),
                b.det_low.name(),
                b.det_high.name(),
                b.sidechain.name(),
            ];
            assert_eq!(actual.join("|"), names);
        }
        assert_eq!(params.bypass.name(), "Bypass");
        assert!(params.bypass.flags().contains(ParamFlags::BYPASS));
        assert_eq!(params.output_gain.name(), "Output gain");
        assert_eq!(params.gain_scale.name(), "Depth");
        assert_eq!(params.phase_invert.name(), "Phase invert");
        assert_eq!(params.auto_gain.name(), "Auto gain");
        let shape = &params.bands[0].shape;
        assert_eq!(display(shape, 8), "Even Tilt");
    }

    // Depth is linear 0 … 2 (sauceeq_ui's
    // GAIN_SCALE_MIN / MAX, SauceEQ's values, frozen in the 1.0 state
    // listing), default 1.0 = "100 %" (host value 1.0 = 100 %), shown and typed as a
    // percentage; no smoother (the EQ glides). Phase Invert and Auto Gain
    // default off.
    #[test]
    fn gain_scale_range_default_and_text() {
        let params = SauceEqParams::default();
        let p = &params.gain_scale;
        assert!(matches!(p.range(), FloatRange::Linear { .. }));
        assert_eq!(p.preview_plain(0.0), 0.0);
        assert_eq!(p.preview_plain(1.0), 2.0);
        assert_eq!(p.preview_plain(0.5), 1.0);
        assert_eq!(p.default_plain_value(), 1.0);
        assert_eq!(p.value(), 1.0);
        assert_eq!(display(p, 1.0), "100 %");
        assert_eq!(display(p, 0.5), "50 %");
        assert_eq!(display(p, 2.0), "200 %");
        for text in ["50", "50%", "50 %"] {
            assert_eq!(parse(p, text), Some(0.5), "{text:?}");
        }
        assert_eq!(parse(p, "100 %"), Some(1.0));
        assert_eq!(parse(p, "loud"), None);
        assert!(matches!(p.smoothed.style, SmoothingStyle::None));
        assert!(!params.phase_invert.value());
        assert!(!params.auto_gain.value());
        assert!(!params.phase_invert.default_plain_value());
        assert!(!params.auto_gain.default_plain_value());
    }

    // Table: Frequency = log2(Hz), linear over 3.32193 … 14.87267;
    // 1 kHz = 9.96578, 20 Hz = 4.32193 (VERIFIED). "50%" →
    // 547.72 Hz (geometric midpoint).
    #[test]
    fn frequency_plain_is_log2_hz() {
        let params = SauceEqParams::default();
        let f = &params.bands[0].freq;
        assert!(matches!(f.range(), FloatRange::Linear { .. }));
        assert_close(
            f64::from(f.preview_plain(0.0)),
            LOG2_10,
            1e-5,
            "min = log2(10) = 3.32193",
        );
        assert_close(f64::from(f.preview_plain(1.0)), 14.87267, 1e-5, "max");
        assert_close(f64::from(f.default_plain_value()), 9.96578, 1e-5, "1 kHz");
        let typed_20 = parse(f, "20 Hz").expect("20 Hz");
        assert_close(f64::from(typed_20), 4.32193, 1e-5, "20 Hz");
        let typed_1k = parse(f, "1k").expect("1k");
        assert_close(f64::from(typed_1k), 9.96578, 1e-5, "1k");
        assert_eq!(display(f, 9.96578), format_frequency(1000.0));
        assert_close(log2_to_hz(f.preview_plain(0.5)), 547.72, 0.01, "50 %");
        assert_eq!(
            f.normalized_value_to_string(0.5, true),
            format_frequency(547.72)
        );
        let typed_half = f.string_to_normalized_value("50%").expect("50%");
        assert_close(f64::from(typed_half), 0.5, 1e-6, "typed 50%");
        // Numbers clamp to 10 Hz … 30 kHz, impossible tokens reject (units::parse rule).
        assert_eq!(f.string_to_normalized_value("50k"), Some(1.0));
        assert_eq!(f.string_to_normalized_value("5"), Some(0.0));
        assert_eq!(f.string_to_normalized_value("loud"), None);
    }

    // Table: Gain plain dB, −30 … +30, default 0.
    #[test]
    fn gain_plain_is_db() {
        let params = SauceEqParams::default();
        let g = &params.bands[0].gain;
        assert!(matches!(g.range(), FloatRange::Linear { .. }));
        assert_eq!(g.preview_plain(0.0), -30.0);
        assert_eq!(g.preview_plain(1.0), 30.0);
        assert_eq!(g.default_plain_value(), 0.0);
        assert_eq!(display(g, -30.0), format_gain(-30.0));
        assert_eq!(display(g, 30.0), format_gain(30.0));
        assert_eq!(g.string_to_normalized_value("40 dB"), Some(1.0));
        assert_eq!(g.string_to_normalized_value("loud"), None);
    }

    // Table: Q plain v ∈ 0…1, q = 0.025·1600^v, v 0.5 = Q 1; ends 0.025 / 40
    // SET5: Q 2.5 at v 0.6242.
    #[test]
    fn q_plain_is_log_position() {
        let params = SauceEqParams::default();
        let p = &params.bands[0].q;
        assert!(matches!(p.range(), FloatRange::Linear { .. }));
        assert_eq!(p.preview_plain(0.0), 0.0);
        assert_eq!(p.preview_plain(1.0), 1.0);
        assert_eq!(p.default_plain_value(), 0.5);
        assert_eq!(band_from_plain(0, 2.0, 9.96578, 0.0, 0.5, true).q, 1.0);
        assert_close(norm_to_q(0.0), 0.025, 1e-12, "Q min");
        assert_close(norm_to_q(1.0), 40.0, 1e-9, "Q max");
        assert_close(norm_to_q(0.6242), 2.5, 1e-3, "SET5 Q 2.5");
        assert_eq!(p.normalized_value_to_string(0.5, true), format_q(1.0));
        assert_eq!(display(p, 0.0), format_q(0.025));
        assert_eq!(display(p, 1.0), format_q(40.0));
        assert_eq!(p.string_to_normalized_value("Q: 100"), Some(1.0));
        assert_eq!(p.string_to_normalized_value("0.001"), Some(0.0));
        assert_eq!(p.string_to_normalized_value("wide"), None);
    }

    // Spec: string_to_value(value_to_string(x)) ≈ x at 5 values incl. the ends.
    // Tolerances = the display precision: frequency 5 significant digits
    // (≤ 5e-5 relative Hz ≈ 7.2e-5 in log2), gain 0.01 dB, Q 3 decimals
    // (≤ 3.2e-3 relative at Q 0.158 ≈ 4.3e-4 in v).
    #[test]
    fn display_round_trips_at_five_values() {
        let params = SauceEqParams::default();
        let b = &params.bands[0];
        // 10 Hz, 20 Hz, 547.72 Hz, 1 kHz, 30 kHz.
        let freq = [
            std::f32::consts::LOG2_10,
            4.321928,
            9.097301,
            9.965784,
            14.872675,
        ];
        assert_float_round_trip(&b.freq, &freq, 1e-4);
        assert_float_round_trip(&b.gain, &[-30.0, -12.5, 0.0, 2.48, 30.0], 0.0051);
        assert_float_round_trip(&b.q, &[0.0, 0.25, 0.5, 0.6242, 1.0], 5e-4);
        for i in 0..=9 {
            assert_eq!(parse(&b.shape, &display(&b.shape, i)), Some(i), "shape {i}");
        }
        // Slope: every whole index and in-between values, the index within 1e-5 (the text
        // keeps one decimal, so an in-between index comes back within 0.05 dB/oct of it).
        assert_float_round_trip(
            &b.slope,
            &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0],
            1e-5,
        );
        assert_float_round_trip(&b.slope, &[0.5, 1.5, 4.25, 7.5, 8.75], 1e-5);
        // The last value reads "Brickwall" and parses back to 10.
        assert_eq!(display(&b.slope, 10.0), "Brickwall");
        assert_eq!(
            parse(&b.slope, &display(&b.slope, 10.0)),
            Some(10.0),
            "slope 10"
        );
        for on in [false, true] {
            assert_eq!(parse(&b.used, &display(&b.used, on)), Some(on));
            assert_eq!(parse(&b.enabled, &display(&b.enabled, on)), Some(on));
        }
    }

    // Bell, 1 kHz, 0 dB, Q 1, 12 dB/oct, enabled;
    // every slot unused; Bypass off. Exact: the 6-significant-digit rounding
    // in `log2_to_hz` turns the f32 log2(1000) (999.99985 Hz) back into 1000.
    #[test]
    fn defaults_are_bell_1khz_unused() {
        let expected = BandParams {
            shape: Shape::Bell,
            slope: db(12.0),
            freq_hz: 1000.0,
            gain_db: 0.0,
            q: 1.0,
            enabled: true,
        };
        assert_eq!(expected, BandParams::default_for(Shape::Bell));
        let params = SauceEqParams::default();
        for i in 0..24 {
            assert_eq!(params.band(i), expected, "band {i}");
            assert!(!params.band_used(i), "band {i} used");
        }
        assert_eq!(params.band(24), BandParams::default());
        assert!(!params.band_used(24));
        assert!(!params.bypass.value());
        assert_eq!(params.output_gain.default_plain_value(), 0.0);
    }

    // Rev 2: typed frequencies come back exactly through `band()` (6
    // significant digits). The param is rebuilt with the typed value as its
    // default because nice-plug's setters are `unsafe`; `band()` then reads
    // it like any host value. 12345.6 and 547.723 need all 6 digits; 10 Hz
    // and 30 kHz are the range ends.
    #[test]
    fn typed_frequency_round_trips_exactly_through_band() {
        let cases = [
            ("1234.5", 1234.5),
            ("12345.6", 12_345.6),
            ("547.723", 547.723),
            ("20", 20.0),
            ("10", 10.0),
            ("30k", 30_000.0),
        ];
        for (text, hz) in cases {
            let mut params = SauceEqParams::default();
            let typed = parse(&params.bands[3].freq, text).expect(text);
            let range = params.bands[3].freq.range();
            params.bands[3].freq = FloatParam::new("typed", typed, range);
            assert_eq!(params.band(3).freq_hz, hz, "{text:?}");
        }
    }

    // Table: Shape index in menu order 0 Bell … 9 All Pass.
    #[test]
    fn shape_index_table_is_menu_order() {
        let table = [
            ("Bell", Shape::Bell),
            ("Low Shelf", Shape::LowShelf),
            ("Low Cut", Shape::LowCut),
            ("High Shelf", Shape::HighShelf),
            ("High Cut", Shape::HighCut),
            ("Notch", Shape::Notch),
            ("Band Pass", Shape::BandPass),
            ("Tilt Shelf", Shape::TiltShelf),
            ("Even Tilt", Shape::FlatTilt),
            ("All Pass", Shape::AllPass),
        ];
        let params = SauceEqParams::default();
        let p = &params.bands[0].shape;
        assert_eq!(p.preview_plain(0.0), 0);
        assert_eq!(p.preview_plain(1.0), 9);
        assert_eq!(p.default_plain_value(), 0);
        for (i, (name, shape)) in (0..).zip(table) {
            assert_eq!(display(p, i), name);
            assert_eq!(parse(p, name), Some(i));
            assert_eq!(parse(p, &name.to_lowercase()), Some(i));
            assert_eq!(
                band_from_plain(i, 2.0, 9.96578, 0.0, 0.5, true).shape,
                shape
            );
        }
        assert_eq!(parse(p, "Shelf"), None);
        assert_eq!(shape_from_index(-1), Shape::Bell);
        assert_eq!(shape_from_index(42), Shape::AllPass);
    }

    // Table: Slope index 0 → 0, 1 → 6, 2 → 12, 3 → 18, 4 → 24, 5 → 30, 6 → 36, 7 → 48,
    // 8 → 72, 9 → 96; 10 → Brickwall. The host Slope is continuous: no step count, and the
    // index between two entries is the in-between slope (approach §4.1).
    #[test]
    fn slope_index_table() {
        let db_table = [0.0, 6.0, 12.0, 18.0, 24.0, 30.0, 36.0, 48.0, 72.0, 96.0];
        let params = SauceEqParams::default();
        let p = &params.bands[0].slope;
        assert_eq!(p.preview_plain(0.0), 0.0);
        assert_eq!(p.preview_plain(1.0), 10.0);
        assert_eq!(p.default_plain_value(), 2.0);
        assert_eq!(p.step_count(), None, "continuous");
        assert!(matches!(p.smoothed.style, SmoothingStyle::None));
        for (i, slope) in (0..).zip(db_table.map(db)) {
            let index = i as f32;
            // Low Cut (shape 2) allows every entry, so nothing is clamped.
            assert_eq!(
                band_from_plain(2, index, 9.96578, 0.0, 0.5, true).slope,
                slope
            );
            assert_eq!(display(p, index), format_slope(slope));
            assert_index(parse(p, &format_slope(slope)), index);
            // The host's normalised i/10 (what a lane or a saved value holds) reads the step.
            let n = i as f32 / 10.0;
            assert_eq!(p.normalized_value_to_string(n, true), format_slope(slope));
        }
        let last = band_from_plain(2, 10.0, 9.96578, 0.0, 0.5, true).slope;
        assert_eq!(last, Slope::Brickwall);
        assert_eq!(display(p, 10.0), "Brickwall");
        // In between: 7.5 → 60 dB/oct, 1.5 → 9, 0.5 → 3 (Low Cut, nothing clamped).
        for (index, want) in [(7.5, 60.0), (1.5, 9.0), (0.5, 3.0), (4.25, 25.5)] {
            let band = band_from_plain(2, index, 9.96578, 0.0, 0.5, true);
            assert_eq!(band.slope, db(want), "index {index}");
        }
        assert_eq!(display(p, 7.5), "60.0 dB/oct");
        assert_eq!(display(p, 1.5), "9.0 dB/oct");
        // 9 ≤ index < 9.5 is 96 dB/oct; from 9.5 Brickwall (the old nearest-step rule).
        assert_eq!(
            band_from_plain(2, 9.49, 9.96578, 0.0, 0.5, true).slope,
            db(96.0)
        );
        assert_eq!(
            band_from_plain(2, 9.5, 9.96578, 0.0, 0.5, true).slope,
            Slope::Brickwall
        );
        assert_eq!(display(p, 9.49), "96 dB/oct");
        assert_eq!(display(p, 9.5), "Brickwall");
        // Typed slopes go to their own index; numbers clamp to 0 / 96.
        let typed = parse(p, "7.75").expect("7.75");
        assert!((typed - 1.291_666_6).abs() < 1e-5, "{typed}");
        assert_eq!(display(p, typed), "7.8 dB/oct");
        let Slope::DbPerOct(back) = band_from_plain(2, typed, 9.96578, 0.0, 0.5, true).slope else {
            panic!("a dB/oct value");
        };
        assert!((back - 7.75).abs() < 1e-5, "{back}");
        assert_index(parse(p, "7,75"), typed);
        assert_index(parse(p, "9"), 1.5);
        assert_index(parse(p, "42 dB/oct"), 6.5);
        assert_index(parse(p, "100"), 9.0);
        assert_index(parse(p, "-3"), 0.0);
        assert_index(parse(p, "brickwall"), 10.0);
        assert_eq!(parse(p, "steep"), None);
    }

    // The host's last slope value on a Low Cut or High Cut, from the host, from a saved state
    // (the stored index goes through the same conversion) or typed into the host's field:
    // Brickwall, read back as "Brickwall"; on a Bell or an All Pass 96 dB/oct; the range keeps
    // Brickwall at the top (normalised 1.0); its last half step 9.5 … 10 is Brickwall.
    #[test]
    fn last_slope_value_is_brickwall_on_a_cut() {
        let params = SauceEqParams::default();
        let p = &params.bands[0].slope;
        assert_eq!((p.preview_plain(0.0), p.preview_plain(1.0)), (0.0, 10.0));
        for (shape, name) in [(2, "Low Cut"), (4, "High Cut")] {
            for index in [10.0, 9.75, 9.5] {
                let band = band_from_plain(shape, index, 9.96578, 0.0, 0.5, true);
                assert_eq!(band.slope, Slope::Brickwall, "{name} {index}");
            }
            let band = band_from_plain(shape, 9.49, 9.96578, 0.0, 0.5, true);
            assert_eq!(band.slope, db(96.0), "{name} 9.49");
            let typed = parse(p, "Brickwall").expect("a value");
            assert_eq!(typed, 10.0);
            let band = band_from_plain(shape, typed, 9.96578, 0.0, 0.5, true);
            assert_eq!(band.slope, Slope::Brickwall, "{name}: typed");
        }
        for (shape, name) in [(0, "Bell"), (9, "All Pass")] {
            let band = band_from_plain(shape, 10.0, 9.96578, 0.0, 0.5, true);
            assert_eq!(band.slope, db(96.0), "{name}");
        }
        assert_eq!(display(p, 10.0), "Brickwall");
        assert_eq!(p.normalized_value_to_string(0.95, true), "Brickwall");
        assert_eq!(p.normalized_value_to_string(0.94, true), "96 dB/oct");
    }

    // Spec: an index invalid for the shape lands on the shape's nearest legal
    // slope (Shape::clamp_slope; the shape's minimums).
    #[test]
    fn slope_index_illegal_for_shape_snaps_to_legal_slope() {
        let slope =
            |shape: i32, index: f32| band_from_plain(shape, index, 9.96578, 0.0, 0.5, true).slope;
        assert_eq!(slope(0, 10.0), db(96.0), "Brickwall on Bell");
        assert_eq!(slope(0, 0.0), db(12.0), "0 dB/oct on Bell");
        assert_eq!(slope(0, 1.0), db(12.0), "6 dB/oct on Bell");
        assert_eq!(slope(0, 1.5), db(12.0), "9 dB/oct on Bell");
        assert_eq!(slope(5, 1.0), db(12.0), "6 dB/oct on Notch");
        assert_eq!(slope(1, 0.0), db(6.0), "0 dB/oct on Low Shelf");
        assert_eq!(slope(1, 0.5), db(6.0), "3 dB/oct on Low Shelf");
        assert_eq!(slope(9, 10.0), db(96.0), "Brickwall on All Pass");
        assert_eq!(slope(4, 10.0), Slope::Brickwall, "Brickwall on High Cut");
        assert_eq!(slope(2, 10.0), Slope::Brickwall, "Brickwall on Low Cut");
        assert_eq!(slope(6, 0.0), db(0.0), "0 dB/oct on Band Pass");
        assert_eq!(slope(6, 0.5), db(3.0), "3 dB/oct on Band Pass");
        assert_eq!(host_slope(-1.0), db(0.0));
        assert_eq!(host_slope(11.0), Slope::Brickwall);
        assert_eq!(host_slope(f32::NAN), db(0.0));
    }

    #[test]
    fn plain_conversion_and_hostile_input() {
        let band = band_from_plain(3, 4.0, 4.321928, 2.48, 0.6242, false);
        assert_eq!(band.shape, Shape::HighShelf);
        assert_eq!(band.slope, db(24.0));
        assert_close(band.freq_hz, 20.0, 1e-4, "20 Hz");
        assert_close(band.gain_db, 2.48, 1e-6, "gain");
        assert_close(band.q, 2.5, 1e-3, "Q");
        assert!(!band.enabled);
        let nan = band_from_plain(0, 2.0, f32::NAN, f32::NAN, f32::NAN, true);
        assert_eq!(nan, BandParams::default_for(Shape::Bell));
        let wide = band_from_plain(0, 2.0, 20.0, 99.0, 2.0, true);
        assert_eq!((wide.freq_hz, wide.gain_db, wide.q), (30_000.0, 30.0, 40.0));
    }

    // Spec: no smoothers on band params; nor on output_gain
    // (`SauceEq::run`'s own 150 ms ramp, linear in
    // amplitude, replaces the 50 ms linear-in-dB host smoother).
    #[test]
    fn band_params_have_no_smoothers() {
        let params = SauceEqParams::default();
        for b in &params.bands {
            assert!(matches!(b.freq.smoothed.style, SmoothingStyle::None));
            assert!(matches!(b.gain.smoothed.style, SmoothingStyle::None));
            assert!(matches!(b.q.smoothed.style, SmoothingStyle::None));
            assert!(matches!(b.shape.smoothed.style, SmoothingStyle::None));
            assert!(matches!(b.slope.smoothed.style, SmoothingStyle::None));
            for p in [
                &b.range,
                &b.threshold,
                &b.attack,
                &b.release,
                &b.det_low,
                &b.det_high,
            ] {
                assert!(
                    matches!(p.smoothed.style, SmoothingStyle::None),
                    "{}",
                    p.name()
                );
            }
        }
        assert!(matches!(
            params.output_gain.smoothed.style,
            SmoothingStyle::None
        ));
    }

    #[test]
    fn output_gain_default_is_zero_db_and_range_is_out_008() {
        let params = SauceEqParams::default();
        assert_eq!(params.output_gain.default_plain_value(), 0.0);
        assert_eq!(
            params.output_gain.preview_plain(1.0),
            OUTPUT_GAIN_MAX_DB,
            "upper bound +36 dB"
        );
        assert_eq!(
            params.output_gain.normalized_value_to_string(0.0, false),
            "-inf",
            "normalized 0 displays as -inf"
        );
    }

    #[test]
    fn output_gain_formats_and_parses_minus_infinity() {
        let params = SauceEqParams::default();
        let min_normalized = params.output_gain.preview_normalized(OUTPUT_GAIN_MIN_DB);
        assert_eq!(
            params
                .output_gain
                .normalized_value_to_string(min_normalized, true),
            "-inf dB"
        );
        let parsed = params
            .output_gain
            .string_to_normalized_value("-inf")
            .expect("parse -inf");
        assert_eq!(parsed, 0.0);
        for text in ["36 dB", "36dB", "36 DB", "36 db", "36"] {
            let parsed = params
                .output_gain
                .string_to_normalized_value(text)
                .unwrap_or_else(|| panic!("parse {text:?}"));
            assert_eq!(parsed, 1.0, "{text:?}");
        }
    }

    // The Gain-Q switch is off when the instance is
    // created and is neither a host parameter nor a saved field: with it on, the host parameter
    // list is still the 24 × 17 + 5 ids `id_list_is_exact_unique_and_stable` pins, and the saved
    // fields are still the two attributes' ("preset", "ui") with the values of a new instance.
    #[test]
    fn gain_q_is_off_and_neither_a_host_parameter_nor_saved() {
        use std::sync::atomic::Ordering;
        let params = SauceEqParams::default();
        assert!(!params.gain_q.load(Ordering::Relaxed), "off when created");
        params.gain_q.store(true, Ordering::Relaxed);
        assert_eq!(params.param_map().len(), 24 * 17 + 5);
        let fields = params.serialize_fields();
        let keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        assert_eq!(keys, ["preset", "ui"]);
        assert_eq!(fields, SauceEqParams::default().serialize_fields());
    }

    /// A float parameter's linear range ends, plain default and normalised default.
    fn assert_linear(p: &FloatParam, (min, max): (f64, f64), default: f64, norm: f64) {
        let FloatRange::Linear { min: lo, max: hi } = p.range() else {
            panic!("{} is not linear", p.name());
        };
        assert_close(f64::from(lo), min, 1e-6, p.name());
        assert_close(f64::from(hi), max, 1e-6, p.name());
        assert_close(f64::from(p.default_plain_value()), default, 1e-6, p.name());
        assert_close(f64::from(p.value()), default, 1e-6, p.name());
        let n = p.preview_normalized(p.default_plain_value());
        assert_close(f64::from(n), norm, 1e-6, p.name());
    }

    // The nine dynamics parameters of every band: kinds, range ends and defaults (plain and
    // normalised). Dynamic off, Auto on, Free off; Range −30 … +30 dB at −6;
    // Threshold −80 … 0 dBFS at −30; Attack / Release 0 … 100 % at 50; corners log2 Hz over
    // log2 10 … log2 20000 at log2 100 / log2 10000.
    #[test]
    fn dynamics_params_kinds_ranges_and_defaults() {
        let params = SauceEqParams::default();
        for b in &params.bands {
            for (p, on) in [
                (&b.dynamic, false),
                (&b.auto, true),
                (&b.det_free, false),
                (&b.sidechain, false),
            ] {
                assert_eq!(p.default_plain_value(), on, "{}", p.name());
                assert_eq!(p.value(), on, "{}", p.name());
                let n = p.preview_normalized(p.default_plain_value());
                assert_eq!(n, if on { 1.0 } else { 0.0 }, "{}", p.name());
            }
            assert_linear(&b.range, (-30.0, 30.0), -6.0, 0.4);
            assert_linear(&b.threshold, (-80.0, 0.0), -30.0, 0.625);
            assert_linear(&b.attack, (0.0, 100.0), 50.0, 0.5);
            assert_linear(&b.release, (0.0, 100.0), 50.0, 0.5);
            let corners = (LOG2_10, 14.287_712);
            assert_linear(&b.det_low, corners, 6.643_856, 0.302_936);
            assert_linear(&b.det_high, corners, 13.287_712, 0.908_807);
        }
    }

    // Host text: the dynamics units of `sauceeq_dsp::units` (Range as a gain, Threshold in
    // dBFS, Attack / Release in per cent, corners as the decoded Hz); typed numbers
    // clamp to the range, impossible text rejects.
    #[test]
    fn dynamics_params_text_round_trips_and_clamps() {
        let params = SauceEqParams::default();
        let b = &params.bands[4];
        assert_float_round_trip(&b.range, &[-30.0, -6.0, 0.0, 9.0, 30.0], 0.005);
        assert_eq!(display(&b.range, -6.0), "-6.00 dB");
        assert_eq!(display(&b.range, 9.0), "+9.00 dB");
        assert_float_round_trip(&b.threshold, &[-80.0, -50.0, -30.0, -12.3, 0.0], 0.05);
        assert_eq!(display(&b.threshold, -30.0), "-30.0 dBFS");
        for p in [&b.attack, &b.release] {
            assert_float_round_trip(p, &[0.0, 12.5, 50.0, 100.0], 0.05);
            assert_eq!(display(p, 50.0), "50%");
            assert_eq!(display(p, 12.5), "12.5%");
        }
        for p in [&b.det_low, &b.det_high] {
            for hz in [10.0_f64, 100.0, 447.2, 10_000.0, 20_000.0] {
                let v = hz.log2() as f32;
                assert_float_round_trip(p, &[v], 1e-4);
                assert_eq!(display(p, v), format::format_corner(hz), "{hz} Hz");
            }
        }
        let close = |got: Option<f32>, want: f64, what: &str| {
            let got = got.unwrap_or_else(|| panic!("{what} parses"));
            assert_close(f64::from(got), want, 1e-5, what);
        };
        close(parse(&b.range, "40"), 30.0, "Range 40");
        close(parse(&b.threshold, "-90"), -80.0, "Threshold -90");
        close(parse(&b.threshold, "50%"), -40.0, "Threshold 50%");
        close(parse(&b.attack, "150"), 100.0, "Attack 150");
        close(parse(&b.det_low, "5"), LOG2_10, "Low 5 Hz");
        // The clamp itself (nice-plug's own normalising clamps too, so the host path alone
        // would not show a missing one).
        let range = (RANGE_MIN_DB, RANGE_MAX_DB, RANGE_DEFAULT_DB);
        assert_eq!(typed_plain(parse::parse_range, "40", range), Some(30.0));
        assert_eq!(typed_plain(parse::parse_range, "-45", range), Some(-30.0));
        assert_eq!(typed_plain(parse::parse_range, "abc", range), None);
        let threshold = (
            THRESHOLD_MIN_DBFS,
            THRESHOLD_MAX_DBFS,
            THRESHOLD_DEFAULT_DBFS,
        );
        assert_eq!(
            typed_plain(parse::parse_threshold, "-90", threshold),
            Some(-80.0)
        );
        let time = (TIME_MIN_PCT, TIME_MAX_PCT, TIME_DEFAULT_PCT);
        assert_eq!(
            typed_plain(parse::parse_time_percent, "150", time),
            Some(100.0)
        );
        for p in [
            &b.range,
            &b.threshold,
            &b.attack,
            &b.release,
            &b.det_low,
            &b.det_high,
        ] {
            assert_eq!(parse(p, "abc"), None, "{}", p.name());
        }
    }

    // `dynamics(i)`: `None` with Dynamic off; on, the eight settings exactly (the corners
    // decoded with the 6-digit rounding); turning Dynamic off writes nothing else, so on again
    // gives the same values. The params are rebuilt with the values as defaults (nice-plug's
    // setters are `unsafe`); `dynamics()` reads them like any host value.
    #[test]
    fn dynamics_snapshot_off_on_off_on() {
        fn float(p: &FloatParam, v: f32) -> FloatParam {
            FloatParam::new("set", v, p.range())
        }
        let mut params = SauceEqParams::default();
        let b = &mut params.bands[2];
        b.range = float(&b.range, 9.0);
        b.threshold = float(&b.threshold, -50.0);
        b.auto = BoolParam::new("set", false);
        b.det_free = BoolParam::new("set", true);
        b.det_low = float(&b.det_low, 300f64.log2() as f32);
        b.det_high = float(&b.det_high, 3000f64.log2() as f32);
        assert_eq!(params.dynamics(2), None, "Dynamic off");
        let want = Dynamics {
            range_db: 9.0,
            threshold_db: -50.0,
            auto: false,
            attack_pct: 50.0,
            release_pct: 50.0,
            free: Some((300.0, 3000.0)),
        };
        for _ in 0..2 {
            params.bands[2].dynamic = BoolParam::new("set", true);
            assert_eq!(params.dynamics(2), Some(want));
            params.bands[2].dynamic = BoolParam::new("set", false);
            assert_eq!(params.dynamics(2), None, "off again");
        }
        params.bands[2].det_free = BoolParam::new("set", false);
        params.bands[2].dynamic = BoolParam::new("set", true);
        assert_eq!(params.dynamics(2).map(|d| d.free), Some(None), "Free off");
        assert_eq!(params.dynamics(MAX_BANDS), None);
        let fresh = SauceEqParams::default();
        assert!((0..MAX_BANDS).all(|i| fresh.dynamics(i).is_none()));
    }

    // `sidechain(i)`: off for every fresh slot and out of range; the slot's own switch,
    // independent of Dynamic.
    #[test]
    fn sidechain_reads_the_slot_switch() {
        let mut params = SauceEqParams::default();
        assert!((0..=MAX_BANDS).all(|i| !params.sidechain(i)));
        params.bands[5].sidechain = BoolParam::new("set", true);
        assert!(params.sidechain(5));
        assert_eq!(params.dynamics(5), None, "Dynamic stays off");
        assert!(!params.sidechain(4) && !params.sidechain(6));
    }

    // The corner decode shares the band frequency's rounding and clamps to 10 … 20000 Hz;
    // `log2_to_hz` is unchanged (10 … 30000 Hz).
    #[test]
    fn corner_decode_rounds_and_clamps() {
        assert_eq!(log2_to_corner_hz(1000f64.log2() as f32, 100.0), 1000.0);
        assert_eq!(log2_to_corner_hz(447.2f64.log2() as f32, 100.0), 447.2);
        assert_eq!(log2_to_corner_hz(15.0, 100.0), 20_000.0);
        assert_eq!(log2_to_corner_hz(2.0, 100.0), 10.0);
        assert_eq!(log2_to_corner_hz(f32::NAN, 100.0), 100.0);
        assert_eq!(log2_to_hz(15.0), 30_000.0);
        assert_eq!(log2_to_hz(1000f64.log2() as f32), 1000.0);
    }
}
