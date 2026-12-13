//! Q default and range (SauceEQ's own, frozen in the 1.0 state listing), logarithmic skew.

/// Q = 1 is the "default bandwidth".
pub const Q_DEFAULT: f64 = 1.0;

/// Lowest Q (the `_PROVISIONAL` name is historical).
// SauceEQ's value, frozen in the 1.0 state listing.
pub const Q_MIN_PROVISIONAL: f64 = 0.025;

/// Highest Q (the `_PROVISIONAL` name is historical).
// SauceEQ's value, frozen in the 1.0 state listing.
pub const Q_MAX_PROVISIONAL: f64 = 40.0;

/// Maps a knob position (0 = [`Q_MIN_PROVISIONAL`], 1 = [`Q_MAX_PROVISIONAL`])
/// to Q on a logarithmic scale. No clamping.
// The log skew is SauceEQ's value, frozen in the 1.0 state listing.
pub fn normalized_to_q(normalized: f64) -> f64 {
    Q_MIN_PROVISIONAL * (Q_MAX_PROVISIONAL / Q_MIN_PROVISIONAL).powf(normalized)
}

/// Inverse of [`normalized_to_q`]. No clamping.
pub fn q_to_normalized(q: f64) -> f64 {
    (q / Q_MIN_PROVISIONAL).ln() / (Q_MAX_PROVISIONAL / Q_MIN_PROVISIONAL).ln()
}

/// Clamps Q to the range. NaN input returns `fallback` as given,
/// **unvalidated** (pass an in-range value).
pub fn clamp_q(q: f64, fallback: f64) -> f64 {
    if q.is_nan() {
        fallback
    } else {
        q.clamp(Q_MIN_PROVISIONAL, Q_MAX_PROVISIONAL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Internal consistency only; the range itself is SauceEQ's own, pinned by the plug-in's
    // 1.0 state listing, not asserted against an outside value.
    #[test]
    fn q_skew_round_trips_and_is_log() {
        for &q in &[Q_MIN_PROVISIONAL, 0.5, Q_DEFAULT, 4.0, Q_MAX_PROVISIONAL] {
            assert!((normalized_to_q(q_to_normalized(q)) - q).abs() < 1e-9 * q);
        }
        let mid = normalized_to_q(0.5);
        assert!((mid - (Q_MIN_PROVISIONAL * Q_MAX_PROVISIONAL).sqrt()).abs() < 1e-12);
    }
}
