//! Dynamic bands: the level detector, the gain law, the gain smoother, its times and the Auto
//! threshold.
//!
//! A dynamic band moves its own gain by `g` dB, worked out once per control chunk
//! ([`crate::process::CHUNK`] samples):
//!
//! 1. [`detector::Detector`] filters the plug-in's input to the band's region
//!    ([`detector::DetectorFilter`]), links the channels (the louder one decides) and holds the
//!    peak over one period of the lowest frequency the filter passes;
//! 2. [`law::gain_db`] turns that level, the threshold and the range into a target move (1 : 1
//!    above the threshold up to the range, a soft knee below it, Depth on the finished move);
//! 3. [`GainSmoother::step`] follows the target with the attack / release times
//!    ([`time::smoother_times`]); in Auto the threshold is [`auto::AutoThreshold`]'s.
//!
//! Shapes that can be dynamic are the gain shapes ([`supports`]); the move adds to the band's
//! gain, so a tilt's move is a tilt. Other shapes keep the settings and ignore them.
//!
//! Real-time rules: everything a processor calls per sample or per chunk
//! ([`detector::Detector::process`], [`detector::Detector::level_db`],
//! [`detector::Detector::configure`], [`law::gain_db`], [`GainSmoother::step`],
//! [`time::smoother_times`], [`auto::AutoThreshold::step`], [`auto::effective_threshold_db`])
//! allocates nothing, takes no lock and has no panic path.
#![deny(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

pub mod auto;
pub mod detector;
pub mod law;
pub mod time;

use crate::band::Shape;

/// Lowest range in dB (a full cut). The range's sign picks cut (−) or boost (+).
pub const RANGE_MIN_DB: f64 = -30.0;
/// Highest range in dB (a full boost).
pub const RANGE_MAX_DB: f64 = 30.0;
/// Range a fresh dynamic band starts with, in dB.
pub const RANGE_DEFAULT_DB: f64 = -6.0;

/// Lowest manual threshold in dBFS.
pub const THRESHOLD_MIN_DBFS: f64 = -80.0;
/// Highest manual threshold in dBFS.
pub const THRESHOLD_MAX_DBFS: f64 = 0.0;
/// Manual threshold a fresh dynamic band starts with, in dBFS.
pub const THRESHOLD_DEFAULT_DBFS: f64 = -30.0;

/// Whether a fresh dynamic band follows the signal with the Auto threshold (on: a band made
/// dynamic starts with Auto on).
pub const AUTO_DEFAULT: bool = true;

/// Lowest attack / release setting in percent.
pub const TIME_MIN_PCT: f64 = 0.0;
/// Highest attack / release setting in percent.
pub const TIME_MAX_PCT: f64 = 100.0;
/// Attack and release a fresh dynamic band starts with, in percent.
pub const TIME_DEFAULT_PCT: f64 = 50.0;

/// Lowest Free detector corner in Hz.
pub const CORNER_MIN_HZ: f64 = 10.0;
/// Highest Free detector corner in Hz.
pub const CORNER_MAX_HZ: f64 = 20_000.0;
/// Free detector low corner a fresh band starts with, in Hz.
pub const CORNER_LOW_DEFAULT_HZ: f64 = 100.0;
/// Free detector high corner a fresh band starts with, in Hz.
pub const CORNER_HIGH_DEFAULT_HZ: f64 = 10_000.0;

/// Lowest Depth (a factor, 1.0 = 100 %) the percent units read and write.
pub const DEPTH_MIN: f64 = 0.0;
/// Highest Depth (2.0 = 200 %).
pub const DEPTH_MAX: f64 = 2.0;

/// Whether a band of `shape` can be dynamic: every shape with a gain (Bell, Low / High Shelf,
/// Tilt Shelf, Even Tilt). Other shapes keep their dynamics settings and ignore them.
pub const fn supports(shape: Shape) -> bool {
    shape.has_gain()
}

/// The Q that widens the knee ([`law::knee_db`]): the band's Q for a Bell or a tilt whose
/// detector follows the band, `None` (no widening) for the shelves, for any band on the Free
/// detector and for shapes that cannot be dynamic.
pub fn knee_widening_q(shape: Shape, q: f64, free: bool) -> Option<f64> {
    match shape {
        Shape::Bell | Shape::TiltShelf | Shape::FlatTilt if !free => Some(q),
        _ => None,
    }
}

/// The time constants one smoother step uses, in seconds. Filled by the caller from the
/// attack / release settings (and, for the attack, the band's frequency and Q); the smoother
/// never reads the settings itself.
///
/// - `attack_s`: the one-pole τ used while the move grows (|target| > |g|).
/// - `release_slow_s`, `release_fast_s`: the two one-poles in series used while the move
///   shrinks (|target| ≤ |g|): an inner stage follows the target with `release_fast_s`, the
///   output follows the inner stage with `release_slow_s`.
///
/// A τ of 0 (or below) means "reach the target in this step".
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmootherTimes {
    pub attack_s: f64,
    pub release_slow_s: f64,
    pub release_fast_s: f64,
}

impl SmootherTimes {
    /// Every τ 0: the smoother lands on the target each step.
    pub const INSTANT: SmootherTimes = SmootherTimes {
        attack_s: 0.0,
        release_slow_s: 0.0,
        release_fast_s: 0.0,
    };
}

/// Below this distance (dB) from its target the smoother lands on the target exactly, so a
/// released band returns to exactly 0.0.
pub const SNAP_DB: f64 = 1e-3;

/// The dynamic gain smoother: one per dynamic band, stepped once per control chunk.
///
/// A processor calls [`GainSmoother::step`] once per chunk with the law's target move
/// ([`law::gain_db`], in dB), the chunk's [`SmootherTimes`] and the chunk's duration `dt_s`
/// (`CHUNK / fs`), and applies the returned move. [`GainSmoother::reset`] clears every stage
/// (bypass, `reset()`, a sample-rate change, non-finite input, a band turned off).
///
/// - While the move grows (|target| > |g|) `g` follows the target with one pole (`attack_s`)
///   and the release's inner stage is set to `g`.
/// - While it shrinks (|target| ≤ |g|) two poles in series: the inner stage `s1` follows the
///   target (`release_fast_s`), `g` follows `s1` (`release_slow_s`).
/// - Within [`SNAP_DB`] of the target both land on it exactly.
///
/// Each pole is `exp(−dt/τ)`, so the times do not depend on the sample rate; the poles are
/// recomputed only when the times or `dt_s` change.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GainSmoother {
    /// The current move in dB (the release's outer stage).
    g_db: f64,
    /// The release's inner stage in dB.
    s1_db: f64,
    /// The bits of `(attack_s, release_slow_s, release_fast_s, dt_s)` the poles were made for.
    key: [u64; 4],
    /// Whether `key` and the poles are valid.
    cached: bool,
    /// Poles `exp(−dt/τ)` for the attack, the slow and the fast release stage.
    c_attack: f64,
    c_slow: f64,
    c_fast: f64,
}

/// The one-pole coefficient `exp(−dt/τ)`, 0 … 1; τ ≤ 0 or NaN (and a NaN result) give 0, i.e.
/// "land this step".
fn pole(dt_s: f64, tau_s: f64) -> f64 {
    if tau_s.is_nan() || tau_s <= 0.0 {
        return 0.0;
    }
    let c = (-dt_s / tau_s).exp();
    if c.is_nan() { 0.0 } else { c.clamp(0.0, 1.0) }
}

impl GainSmoother {
    /// A smoother at rest (move 0 dB).
    pub const fn new() -> GainSmoother {
        GainSmoother {
            g_db: 0.0,
            s1_db: 0.0,
            key: [0; 4],
            cached: false,
            c_attack: 0.0,
            c_slow: 0.0,
            c_fast: 0.0,
        }
    }

    /// One control step: follow `target_db` with `times` over `dt_s` seconds and return the
    /// new move in dB. A non-finite target is treated as 0 (no move), so the result is always
    /// finite.
    pub fn step(&mut self, target_db: f64, times: SmootherTimes, dt_s: f64) -> f64 {
        let target = if target_db.is_finite() {
            target_db
        } else {
            0.0
        };
        let key = [
            times.attack_s.to_bits(),
            times.release_slow_s.to_bits(),
            times.release_fast_s.to_bits(),
            dt_s.to_bits(),
        ];
        if !self.cached || key != self.key {
            self.c_attack = pole(dt_s, times.attack_s);
            self.c_slow = pole(dt_s, times.release_slow_s);
            self.c_fast = pole(dt_s, times.release_fast_s);
            self.key = key;
            self.cached = true;
        }
        if target.abs() > self.g_db.abs() {
            self.g_db = target + (self.g_db - target) * self.c_attack;
            self.s1_db = self.g_db;
        } else {
            self.s1_db = target + (self.s1_db - target) * self.c_fast;
            self.g_db = self.s1_db + (self.g_db - self.s1_db) * self.c_slow;
        }
        if (self.g_db - target).abs() < SNAP_DB {
            self.g_db = target;
            self.s1_db = target;
        }
        self.g_db
    }

    /// The current move in dB (what the last [`GainSmoother::step`] returned).
    pub const fn gain_db(&self) -> f64 {
        self.g_db
    }

    /// Back to rest: move 0 dB, every stage cleared.
    pub fn reset(&mut self) {
        *self = GainSmoother::new();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_shapes_are_the_gain_shapes() {
        let dynamic: Vec<Shape> = Shape::ALL.into_iter().filter(|&s| supports(s)).collect();
        assert_eq!(
            dynamic,
            [
                Shape::Bell,
                Shape::LowShelf,
                Shape::HighShelf,
                Shape::TiltShelf,
                Shape::FlatTilt
            ]
        );
    }

    #[test]
    fn knee_widens_for_bell_and_tilts_on_the_band_detector_only() {
        assert_eq!(knee_widening_q(Shape::Bell, 2.0, false), Some(2.0));
        assert_eq!(knee_widening_q(Shape::TiltShelf, 2.0, false), Some(2.0));
        assert_eq!(knee_widening_q(Shape::FlatTilt, 2.0, false), Some(2.0));
        assert_eq!(knee_widening_q(Shape::Bell, 2.0, true), None);
        assert_eq!(knee_widening_q(Shape::LowShelf, 2.0, false), None);
        assert_eq!(knee_widening_q(Shape::HighShelf, 2.0, false), None);
        assert_eq!(knee_widening_q(Shape::LowCut, 2.0, false), None);
    }

    #[test]
    fn instant_times_land_at_once_and_reset_clears() {
        let mut s = GainSmoother::new();
        assert_eq!(s.step(-7.5, SmootherTimes::INSTANT, 16.0 / 48_000.0), -7.5);
        assert_eq!(s.gain_db(), -7.5);
        assert_eq!(s.step(f64::NAN, SmootherTimes::INSTANT, 1e-3), 0.0);
        s.step(3.0, SmootherTimes::INSTANT, 1e-3);
        s.reset();
        assert_eq!(s.gain_db(), 0.0);
        assert_eq!(s, GainSmoother::default());
        assert_eq!(GainSmoother::new(), GainSmoother::default());
    }
}
