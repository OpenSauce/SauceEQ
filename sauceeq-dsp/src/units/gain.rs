//! Gain range, linear skew.

/// Lowest band gain in dB.
// "Between -30 and +30 dB".
pub const GAIN_MIN: f64 = -30.0;

/// Highest band gain in dB.
// "Between -30 and +30 dB".
pub const GAIN_MAX: f64 = 30.0;

/// Maps a knob position (0 = [`GAIN_MIN`], 1 = [`GAIN_MAX`]) to dB, linearly,
/// so 0.5 is 0 dB. No clamping.
// The gain knob is linear.
pub fn normalized_to_db(normalized: f64) -> f64 {
    GAIN_MIN + (GAIN_MAX - GAIN_MIN) * normalized
}

/// Inverse of [`normalized_to_db`]. No clamping.
pub fn db_to_normalized(db: f64) -> f64 {
    (db - GAIN_MIN) / (GAIN_MAX - GAIN_MIN)
}

/// Clamps a gain to [`GAIN_MIN`]..=[`GAIN_MAX`]. NaN input returns
/// `fallback` as given, **unvalidated** (pass an in-range value).
pub fn clamp_db(db: f64, fallback: f64) -> f64 {
    if db.is_nan() {
        fallback
    } else {
        db.clamp(GAIN_MIN, GAIN_MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Gain linear: 50 % = 0 dB, 75 % = +15 dB.
    #[test]
    fn gain_linear() {
        assert_eq!(normalized_to_db(0.5), 0.0);
        assert_eq!(normalized_to_db(0.75), 15.0);
        assert_eq!(normalized_to_db(0.0), -30.0);
        assert_eq!(normalized_to_db(1.0), 30.0);
        assert_eq!(db_to_normalized(15.0), 0.75);
    }

    // ±30 dB clamp.
    #[test]
    fn clamp_rules() {
        assert_eq!(clamp_db(-31.0, 0.0), -30.0);
        assert_eq!(clamp_db(31.0, 0.0), 30.0);
        assert_eq!(clamp_db(f64::NAN, 0.0), 0.0);
    }
}
