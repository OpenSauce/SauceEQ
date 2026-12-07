//! The Auto threshold: a level estimate that rises with the material at once and falls on
//! power with [`DESCENT_TAU_S`], and the threshold `max(E − |R| − 0.15, −40 − |R|)` it gives.

use super::detector::LEVEL_FLOOR_DB;
use crate::band::Dynamics;

/// τ of the estimate's descent, on power, in seconds.
pub const DESCENT_TAU_S: f64 = 2.36;
/// How far below `estimate − |R|` the threshold sits, in dB (a steady tone sits just past the
/// clip, at the full range).
pub const MARGIN_DB: f64 = 0.15;
/// The threshold never goes below this level minus |R|, in dBFS.
pub const FLOOR_DBFS: f64 = -40.0;

const _: () = assert!(DESCENT_TAU_S == 2.36 && MARGIN_DB == 0.15 && FLOOR_DBFS == -40.0);

/// One dynamic band's Auto threshold, stepped once per control chunk with the detector's held
/// level. Fresh or reset, the estimate sits at [`LEVEL_FLOOR_DB`], so the threshold is at its
/// floor until a chunk with signal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoThreshold {
    /// The estimate E in dBFS (never below [`LEVEL_FLOOR_DB`]).
    e_db: f64,
    /// E as power.
    p_e: f64,
    /// |R| of the last step (0 fresh).
    range_abs: f64,
    /// The descent pole `exp(−dt/τ)` and the bits of the `dt_s` it was made for.
    c: f64,
    dt_bits: u64,
    cached: bool,
}

impl Default for AutoThreshold {
    fn default() -> AutoThreshold {
        AutoThreshold::new()
    }
}

/// `10^(db/10)`.
fn power(db: f64) -> f64 {
    10f64.powf(0.1 * db)
}

impl AutoThreshold {
    /// The estimate at its floor.
    pub fn new() -> AutoThreshold {
        AutoThreshold {
            e_db: LEVEL_FLOOR_DB,
            p_e: power(LEVEL_FLOOR_DB),
            range_abs: 0.0,
            c: 0.0,
            dt_bits: 0,
            cached: false,
        }
    }

    /// One chunk: update the estimate from the held level `level_db` (dBFS) over `dt_s`
    /// seconds and return the threshold for range `range_db`. A level above the estimate is
    /// taken at once; below it the estimate's power falls towards the level's. A non-finite
    /// level leaves the estimate unchanged; a non-finite range reads as 0. The level is held to
    /// ±200 dB.
    pub fn step(&mut self, level_db: f64, range_db: f64, dt_s: f64) -> f64 {
        self.range_abs = if range_db.is_finite() {
            range_db.abs()
        } else {
            0.0
        };
        if level_db.is_finite() {
            // Held to ±200 dB so the power stays normal and finite.
            let level = level_db.clamp(LEVEL_FLOOR_DB, -LEVEL_FLOOR_DB);
            if level > self.e_db {
                self.e_db = level;
                self.p_e = power(level);
            } else {
                if !self.cached || dt_s.to_bits() != self.dt_bits {
                    let c = (-dt_s / DESCENT_TAU_S).exp();
                    self.c = if c.is_nan() { 0.0 } else { c.clamp(0.0, 1.0) };
                    self.dt_bits = dt_s.to_bits();
                    self.cached = true;
                }
                let p_l = power(level);
                self.p_e = p_l + (self.p_e - p_l) * self.c;
                self.e_db = (10.0 * self.p_e.log10()).max(LEVEL_FLOOR_DB);
            }
        }
        self.threshold_db()
    }

    /// The threshold in dBFS for the last step's range: `max(E − |R| − 0.15, −40 − |R|)`,
    /// not held to the manual threshold's range.
    pub fn threshold_db(&self) -> f64 {
        (self.e_db - self.range_abs - MARGIN_DB).max(FLOOR_DBFS - self.range_abs)
    }

    /// Back to the floor.
    pub fn reset(&mut self) {
        *self = AutoThreshold::new();
    }
}

/// The threshold a band runs at: the Auto threshold while `d.auto` is on (the manual one is
/// ignored), else the manual `d.threshold_db`. Step the [`AutoThreshold`] with the chunk's level
/// first, then read this, so the threshold has no chunk of lag (an instant rise).
pub fn effective_threshold_db(d: &Dynamics, auto: &AutoThreshold) -> f64 {
    if d.auto {
        auto.threshold_db()
    } else {
        d.threshold_db
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 16.0 / 48_000.0;

    #[test]
    fn rise_is_instant() {
        let mut a = AutoThreshold::new();
        for _ in 0..3000 {
            a.step(-40.0, 24.0, DT);
        }
        let t = a.step(-20.0, 24.0, DT);
        assert!((t - (-20.0 - 24.0 - 0.15)).abs() <= 1e-12, "{t}");
    }

    #[test]
    fn floor_follows_the_range_and_fresh_sits_on_it() {
        for (r, floor) in [(12.0, -52.0), (24.0, -64.0), (30.0, -70.0), (-24.0, -64.0)] {
            let mut a = AutoThreshold::new();
            assert_eq!(a.step(LEVEL_FLOOR_DB, r, DT), floor);
            a.step(-10.0, r, DT);
            a.reset();
            assert_eq!(a, AutoThreshold::new());
            assert_eq!(a.step(-90.0, r, DT), floor);
        }
        assert_eq!(AutoThreshold::new().threshold_db(), FLOOR_DBFS);
    }

    #[test]
    fn non_finite_inputs_stay_finite() {
        let bad = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -1.0, 1e300];
        for &l in &bad {
            for &r in &bad {
                for &dt in &bad {
                    let mut a = AutoThreshold::new();
                    a.step(-20.0, 12.0, DT);
                    assert!(a.step(l, r, dt).is_finite(), "{l} {r} {dt}");
                    assert!(a.step(-30.0, 12.0, DT).is_finite());
                }
            }
        }
    }

    #[test]
    fn effective_threshold_picks_auto_or_manual() {
        let mut a = AutoThreshold::new();
        a.step(-20.0, 12.0, DT);
        let manual = Dynamics {
            auto: false,
            threshold_db: -33.0,
            ..Dynamics::DEFAULT
        };
        assert_eq!(effective_threshold_db(&manual, &a), -33.0);
        let auto = Dynamics {
            auto: true,
            ..manual
        };
        assert_eq!(effective_threshold_db(&auto, &a), a.threshold_db());
    }
}
