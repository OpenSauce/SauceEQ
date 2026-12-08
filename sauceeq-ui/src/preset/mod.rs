//! Presets: SauceEQ's own.
//!
//! - [`Preset`]: what a preset holds — every slot's use, parameters and dynamics, the output
//!   gain, Depth, Auto Gain's switch and phase invert; not Bypass, metering, the analyzer,
//!   the display range, the piano switch, zoom, solo or the selection.
//! - [`file`]: the versioned JSON text of one preset, through file structs of its own.
//! - [`store`]: the directory of preset files ([`Store`]), the built-in [`BUILT_IN`] entry and
//!   the default marker.
//!
//! No iced type and no host call here: `SauceApp` loads a preset through its undo gate. Every
//! file call runs on the thread that calls the store — the editor's UI thread, never `process`.

pub mod file;
pub mod store;

#[cfg(test)]
mod frozen_v1;
#[cfg(test)]
pub(crate) mod tests;

use sauceeq_dsp::band::{BandParams, MAX_BANDS, SLOPE_STEP_TOLERANCE, Slope};

use crate::backend::params::{BandDynamics, GAIN_SCALE_MAX, GAIN_SCALE_MIN};
use crate::backend::{BandSlot, EqSnapshot, OutputState};
pub use store::{Entry, Listing, Store};

/// The built-in entry: the empty EQ, output at its defaults. First in every list, never a file,
/// never overwritten or deleted; the name the bar shows while no preset is loaded.
pub const BUILT_IN: &str = "Flat";

/// What a preset holds (module docs).
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    /// The 24 slots, indexed by `BandId::index`: the parameters of a used slot, `None` for an
    /// unused one (a load resets it to [`BandSlot::default`]).
    pub bands: [Option<BandParams>; MAX_BANDS],
    /// Each slot's dynamics, indexed as `bands`: meaningful for a used slot (a load writes them),
    /// [`BandDynamics::default`] for an unused one (a load resets it to that).
    pub dynamics: [BandDynamics; MAX_BANDS],
    /// Output gain in dB (`f64::NEG_INFINITY` = −∞).
    pub gain_db: f64,
    /// Depth factor (1.0 = 100 %).
    pub gain_scale: f64,
    /// Auto Gain's switch.
    pub auto_gain: bool,
    /// Phase invert.
    pub phase_invert: bool,
}

impl Default for Preset {
    /// [`BUILT_IN`]: no band, the output at [`OutputState::default`].
    fn default() -> Self {
        let output = OutputState::default();
        Preset {
            bands: [None; MAX_BANDS],
            dynamics: [BandDynamics::default(); MAX_BANDS],
            gain_db: output.gain_db,
            gain_scale: output.gain_scale,
            auto_gain: output.auto_gain,
            phase_invert: output.phase_invert,
        }
    }
}

/// How far a stored value may sit from a preset's and still be the preset's: the host keeps
/// frequency as log2 Hz, gain and Q in 32-bit floats (`sauceeq-plugin` backend), so a session
/// reopened after a load reads them back up to ≈ 5e-7 relative away. Far below any shown digit.
/// Frequency and Q: relative; gains and Depth: absolute (dB, factor).
pub const STORED_FREQ_Q_REL: f64 = 1e-5;
/// See [`STORED_FREQ_Q_REL`].
pub const STORED_GAIN_ABS: f64 = 1e-4;
const _: () = assert!(STORED_FREQ_Q_REL == 1e-5 && STORED_GAIN_ABS == 1e-4);

/// Whether two slopes are the same stored value: Brickwall only as Brickwall, dB/oct within
/// [`SLOPE_STEP_TOLERANCE`] (1e-4 dB/oct), so a slope read back one `f32` step off through the
/// host's slope index (61.2, 90.001, a value typed with 4 decimals) is still the one written,
/// while a change a gesture or typing makes (0.01 dB/oct and up) is not.
#[must_use]
pub fn stored_slope_same(a: Slope, b: Slope) -> bool {
    match (a, b) {
        (Slope::DbPerOct(x), Slope::DbPerOct(y)) => {
            x == y || (f64::from(x) - f64::from(y)).abs() <= SLOPE_STEP_TOLERANCE
        }
        (Slope::Brickwall, Slope::Brickwall) => true,
        _ => false,
    }
}

/// Whether two bands' dynamics are the same stored values: the three switches exactly, range,
/// threshold, attack and release within [`STORED_GAIN_ABS`], the Free corners within
/// [`STORED_FREQ_Q_REL`] (relative) — the host's f32 storage of each, as for the band's own.
#[must_use]
pub fn stored_dynamics_same(a: &BandDynamics, b: &BandDynamics) -> bool {
    let rel = |x: f64, y: f64| x == y || (x - y).abs() <= STORED_FREQ_Q_REL * x.abs().max(y.abs());
    let abs = |x: f64, y: f64| x == y || (x - y).abs() <= STORED_GAIN_ABS;
    // Exhaustive destructuring: a field added fails to compile here until compared.
    let BandDynamics {
        on,
        auto,
        range_db,
        threshold_db,
        attack_pct,
        release_pct,
        free,
        low_hz,
        high_hz,
        sidechain,
    } = *a;
    (on, auto, free, sidechain) == (b.on, b.auto, b.free, b.sidechain)
        && abs(range_db, b.range_db)
        && abs(threshold_db, b.threshold_db)
        && abs(attack_pct, b.attack_pct)
        && abs(release_pct, b.release_pct)
        && rel(low_hz, b.low_hz)
        && rel(high_hz, b.high_hz)
}

impl Preset {
    /// The preset fields of `snapshot`: used slots with their parameters and dynamics (an unused
    /// slot's dynamics the default), the output's four.
    #[must_use]
    pub fn of(snapshot: &EqSnapshot) -> Self {
        let output = &snapshot.output;
        Preset {
            bands: std::array::from_fn(|i| {
                let slot = &snapshot.bands[i];
                slot.used.then_some(slot.params)
            }),
            dynamics: std::array::from_fn(|i| {
                if snapshot.bands[i].used {
                    snapshot.dynamics[i]
                } else {
                    BandDynamics::default()
                }
            }),
            gain_db: output.gain_db,
            gain_scale: output.gain_scale,
            auto_gain: output.auto_gain,
            phase_invert: output.phase_invert,
        }
    }

    /// Every value in its range: band parameters through [`BandParams::clamp`], the output gain
    /// through `bar::output::clamp_gain`, Depth to its range (NaN: the default), dynamics through
    /// [`BandDynamics::clamp`]. A cut's Brickwall stays Brickwall; on any other shape it becomes
    /// 96 dB/oct (the band's clamp).
    #[must_use]
    pub fn clamped(mut self) -> Self {
        for params in self.bands.iter_mut().flatten() {
            *params = params.clamp();
        }
        for dynamics in &mut self.dynamics {
            *dynamics = dynamics.clamp();
        }
        self.gain_db = if self.gain_db.is_nan() {
            OutputState::default().gain_db
        } else {
            crate::bar::output::clamp_gain(self.gain_db)
        };
        self.gain_scale = if self.gain_scale.is_nan() {
            OutputState::default().gain_scale
        } else {
            self.gain_scale.clamp(GAIN_SCALE_MIN, GAIN_SCALE_MAX)
        };
        self
    }

    /// Writes the preset into `snapshot`: each used slot takes its parameters and dynamics, each
    /// unused one [`BandSlot::default`] and [`BandDynamics::default`] (static, even where a
    /// deleted dynamic band left its values), no slot soloed; the output's four. Bypass,
    /// metering, the analyzer, the display range and the piano switch stay.
    pub fn apply(&self, snapshot: &mut EqSnapshot) {
        let slots = snapshot.bands.iter_mut().zip(&mut snapshot.dynamics);
        for ((slot, dynamics), (params, stored)) in slots.zip(self.bands.iter().zip(&self.dynamics))
        {
            (*slot, *dynamics) = match params {
                Some(params) => (
                    BandSlot {
                        used: true,
                        params: *params,
                        solo: false,
                    },
                    *stored,
                ),
                None => (BandSlot::default(), BandDynamics::default()),
            };
        }
        let output = &mut snapshot.output;
        output.gain_db = self.gain_db;
        output.gain_scale = self.gain_scale;
        output.auto_gain = self.auto_gain;
        output.phase_invert = self.phase_invert;
    }

    /// Whether `snapshot` holds this preset: the same slots used with the same shape and
    /// switches, the same output switches, and every number within the host's storage precision
    /// ([`STORED_FREQ_Q_REL`], [`STORED_GAIN_ABS`], the slope [`stored_slope_same`]); each used
    /// slot's dynamics [`stored_dynamics_same`].
    #[must_use]
    pub fn is_in(&self, snapshot: &EqSnapshot) -> bool {
        let rel =
            |a: f64, b: f64| a == b || (a - b).abs() <= STORED_FREQ_Q_REL * a.abs().max(b.abs());
        let abs = |a: f64, b: f64| a == b || (a - b).abs() <= STORED_GAIN_ABS;
        let band = |a: &BandParams, b: &BandParams| {
            (a.shape, a.enabled) == (b.shape, b.enabled)
                && stored_slope_same(a.slope, b.slope)
                && rel(a.freq_hz, b.freq_hz)
                && rel(a.q, b.q)
                && abs(a.gain_db, b.gain_db)
        };
        let now = Preset::of(snapshot);
        let slots = self.bands.iter().zip(&now.bands);
        let dynamics = self.dynamics.iter().zip(&now.dynamics);
        let bands = slots.zip(dynamics).all(|(pair, (da, db))| match pair {
            (Some(a), Some(b)) => band(a, b) && stored_dynamics_same(da, db),
            (None, None) => true,
            _ => false,
        });
        bands
            && (self.auto_gain, self.phase_invert) == (now.auto_gain, now.phase_invert)
            && abs(self.gain_db, now.gain_db)
            && abs(self.gain_scale, now.gain_scale)
    }
}

/// Why a store call or a file read failed. Never a panic; a failed read leaves the file as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PresetError {
    /// The name breaks the rule of the call: [`store::valid_name`] for a save,
    /// [`store::listed_name`] for every other call.
    InvalidName,
    /// [`BUILT_IN`] cannot be saved over or deleted.
    BuiltIn,
    /// No preset file of that name.
    NotFound,
    /// The file's `format` is one this version does not know (greater than 1).
    Format(u64),
    /// The file is not a format-1 preset (not UTF-8 or not JSON, truncated, empty, a value of
    /// the wrong type, an unknown word).
    Parse(String),
    /// The file is larger than [`store::PRESET_MAX_BYTES`]; it is not read.
    TooLarge,
    /// A file-system call failed: its kind and message.
    Io(std::io::ErrorKind, String),
}

impl std::fmt::Display for PresetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PresetError::InvalidName => write!(f, "invalid preset name"),
            PresetError::BuiltIn => write!(f, "\"{BUILT_IN}\" is built in"),
            PresetError::NotFound => write!(f, "no such preset"),
            PresetError::Format(n) => write!(f, "preset format {n} is newer than this version"),
            PresetError::Parse(msg) => write!(f, "unreadable preset: {msg}"),
            PresetError::TooLarge => {
                let kib = store::PRESET_MAX_BYTES / 1024;
                write!(f, "preset file is over {kib} KiB")
            }
            PresetError::Io(_, msg) => write!(f, "preset file error: {msg}"),
        }
    }
}

impl From<std::io::Error> for PresetError {
    fn from(e: std::io::Error) -> Self {
        match e.kind() {
            std::io::ErrorKind::NotFound => PresetError::NotFound,
            kind => PresetError::Io(kind, e.to_string()),
        }
    }
}
