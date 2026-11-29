//! Frequency range and its logarithmic skew.

/// Lowest band frequency in Hz.
// "Between 10 Hz and 30 kHz".
pub const FREQ_MIN: f64 = 10.0;

/// Highest band frequency in Hz.
// "Between 10 Hz and 30 kHz".
pub const FREQ_MAX: f64 = 30_000.0;

/// Maps a knob position (0 = [`FREQ_MIN`], 1 = [`FREQ_MAX`]) to Hz on a
/// logarithmic scale, so 0.5 is the geometric midpoint √(10 · 30000) ≈ 547.7 Hz.
///
/// Positions outside 0..=1 extrapolate along the same curve; clamping is the
/// caller's job.
// The frequency knob is log-scaled; "50%" = geometric midpoint.
pub fn normalized_to_hz(normalized: f64) -> f64 {
    FREQ_MIN * (FREQ_MAX / FREQ_MIN).powf(normalized)
}

/// Inverse of [`normalized_to_hz`]. Non-positive input yields a non-finite
/// result; clamp first.
pub fn hz_to_normalized(hz: f64) -> f64 {
    (hz / FREQ_MIN).ln() / (FREQ_MAX / FREQ_MIN).ln()
}

/// Clamps a frequency to [`FREQ_MIN`]..=[`FREQ_MAX`]. NaN input returns
/// `fallback` as given, **unvalidated** (pass an in-range value).
pub fn clamp_hz(hz: f64, fallback: f64) -> f64 {
    if hz.is_nan() {
        fallback
    } else {
        hz.clamp(FREQ_MIN, FREQ_MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 50 % is the geometric midpoint √(10·30000).
    #[test]
    fn log_midpoint() {
        let mid = normalized_to_hz(0.5);
        assert!((mid - (10.0f64 * 30_000.0).sqrt()).abs() < 1e-9);
        assert!((mid - 547.7226).abs() < 1e-3);
    }

    // Endpoints map to 10 Hz and 30 kHz; clamp.
    #[test]
    fn range_endpoints() {
        assert!((normalized_to_hz(0.0) - 10.0).abs() < 1e-9);
        assert!((normalized_to_hz(1.0) - 30_000.0).abs() < 1e-6);
        assert_eq!(clamp_hz(5.0, 1000.0), 10.0);
        assert_eq!(clamp_hz(40_000.0, 1000.0), 30_000.0);
        assert_eq!(clamp_hz(f64::NAN, 1000.0), 1000.0);
    }

    #[test]
    fn log_skew_round_trips() {
        for &f in &[10.0, 20.0, 100.0, 547.72, 1000.0, 12_345.0, 30_000.0] {
            assert!((normalized_to_hz(hz_to_normalized(f)) - f).abs() < 1e-9 * f);
        }
    }
}
