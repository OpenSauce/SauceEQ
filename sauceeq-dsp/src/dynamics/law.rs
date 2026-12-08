//! The gain law: how far a dynamic band moves for a given level.
//!
//! No ratio: above the threshold the move follows the level 1 : 1 until it has used the whole
//! range, then stops hard. Below the threshold a soft knee of width K (dB) eases the move in;
//! K widens with the range and, for a Bell or a tilt on the band's own detector, at low Q.
//!
//! With `over = level − threshold` and `K = knee_db(R, Q)`:
//!
//! - `m = 0` for `over ≤ −K/2`;
//! - `m = (over + K/2)² / (2K)` for `−K/2 < over < K/2`;
//! - `m = over` above;
//! - then `m = min(m, |R|)`, and the move is `g = Depth · sign(R) · m`.
//!
//! Depth scales the finished move; K follows R, never Depth × R. R = 0 or Depth 0 gives
//! exactly 0.0. Pure functions, no allocation, no panic path.

/// The knee never gets narrower than this, in dB (so for |R| ≤ 2 dB the knee runs straight into
/// the range's stop).
pub const KNEE_FLOOR_DB: f64 = 4.1;
/// The knee's width at R = 0 before the floor, in dB.
pub const KNEE_BASE_DB: f64 = 3.6;
/// How fast the knee widens with the range: dB of knee per dB² of range.
pub const KNEE_PER_DB2: f64 = 0.0465;

/// Low-Q widening `WIDEN_BASE + WIDEN_SCALE · Q^WIDEN_EXPONENT` (1 at Q 1, about 1.49 at Q 0.5,
/// about 0.92 at high Q).
pub const WIDEN_BASE: f64 = 0.915;
/// See [`WIDEN_BASE`].
pub const WIDEN_SCALE: f64 = 0.085;
/// See [`WIDEN_BASE`].
pub const WIDEN_EXPONENT: f64 = -2.77;
/// Below this Q the widening stays at its value here.
pub const WIDEN_MIN_Q: f64 = 0.5;

// The literals the law is written with; a changed constant must be a recorded change.
const _: () = assert!(
    KNEE_FLOOR_DB == 4.1
        && KNEE_BASE_DB == 3.6
        && KNEE_PER_DB2 == 0.0465
        && WIDEN_BASE == 0.915
        && WIDEN_SCALE == 0.085
        && WIDEN_EXPONENT == -2.77
        && WIDEN_MIN_Q == 0.5
);

/// The low-Q factor on the knee: `0.915 + 0.085 · max(Q, 0.5)^−2.77`. A NaN Q reads as 1
/// (factor 1).
pub fn widening(q: f64) -> f64 {
    let q = if q.is_nan() { 1.0 } else { q.max(WIDEN_MIN_Q) };
    WIDEN_BASE + WIDEN_SCALE * q.powf(WIDEN_EXPONENT)
}

/// The knee's width in dB for range `range_db`: `max(4.1, 3.6 + 0.0465·R²)`, times
/// [`widening`]`(q)` when `widen_q` is `Some(q)` (a Bell or a tilt on its own detector; see
/// [`super::knee_widening_q`]). Always ≥ 3.75 dB, so the knee never divides by zero.
pub fn knee_db(range_db: f64, widen_q: Option<f64>) -> f64 {
    let r = if range_db.is_finite() { range_db } else { 0.0 };
    let base = (KNEE_BASE_DB + KNEE_PER_DB2 * r * r).max(KNEE_FLOOR_DB);
    match widen_q {
        Some(q) => base * widening(q),
        None => base,
    }
}

/// The size of the move in dB (≥ 0, before its sign and Depth) for a level `over_db` above the
/// threshold, a range `range_db` and a knee `knee_db`. A NaN `over_db` gives 0.
pub fn move_db(over_db: f64, range_db: f64, knee_db: f64) -> f64 {
    let half = 0.5 * knee_db;
    let m = if over_db.is_nan() || over_db <= -half {
        0.0
    } else if over_db < half {
        let x = over_db + half;
        x * x / (2.0 * knee_db)
    } else {
        over_db
    };
    m.min(range_db.abs())
}

/// The target move in dB: `Depth · sign(R) · m(level − threshold)` with the knee
/// [`knee_db`]`(R, widen_q)` — K follows R, never Depth × R. `depth` is the global Depth as a
/// factor (1.0 = 100 %); `widen_q` is [`super::knee_widening_q`]'s. Exactly 0.0 when R = 0 or
/// Depth = 0, and 0.0 for a NaN level, range or Depth and an infinite range or Depth; a level
/// of −∞ (silence) is no move and +∞ reads as the full move.
pub fn gain_db(
    level_db: f64,
    threshold_db: f64,
    range_db: f64,
    depth: f64,
    widen_q: Option<f64>,
) -> f64 {
    if range_db == 0.0 || depth == 0.0 || !range_db.is_finite() || !depth.is_finite() {
        return 0.0;
    }
    let m = move_db(
        level_db - threshold_db,
        range_db,
        knee_db(range_db, widen_q),
    );
    if m == 0.0 || !m.is_finite() {
        return 0.0;
    }
    depth * m.copysign(range_db)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_range_and_zero_depth_are_exactly_no_move() {
        for over in [-100.0, -1.0, 0.0, 1.0, 100.0] {
            assert_eq!(
                gain_db(over, 0.0, 0.0, 1.0, Some(1.0)).to_bits(),
                0.0f64.to_bits()
            );
            assert_eq!(
                gain_db(over, 0.0, -12.0, 0.0, None).to_bits(),
                0.0f64.to_bits()
            );
        }
    }

    #[test]
    fn non_finite_inputs_give_no_move() {
        assert_eq!(gain_db(f64::NAN, -30.0, 12.0, 1.0, None), 0.0);
        assert_eq!(gain_db(f64::NEG_INFINITY, -30.0, 12.0, 1.0, None), 0.0);
        assert_eq!(gain_db(0.0, -30.0, f64::NAN, 1.0, None), 0.0);
        assert_eq!(gain_db(0.0, -30.0, 12.0, f64::INFINITY, None), 0.0);
        assert!(knee_db(f64::NAN, Some(f64::NAN)).is_finite());
    }
}
