//! Test-only: the measured Q factors of the wheel and the Ctrl drag,
//! written out as literals so that no test takes its expected value from the constant it checks
//! ([`literals_are_the_harness_readbacks`] pins them to the harness readbacks' 6 decimals).

/// One plain wheel notch up over a band: Q × 1600^−0.004 (one notch up:
/// 0.970920, 8 of 8; Q = 0.025·1600^raw, raw −0.004).
pub const NOTCH_UP: f64 = 0.970_920_162_863_568_5;

/// One plain wheel notch down over a band, or up during a held dot drag: Q × 1600^0.004
/// (measured: 1.029951).
pub const NOTCH_DOWN: f64 = 1.029_950_801_568_138_7;

/// A Ctrl dot drag, per px up: Q × 1600^−0.005 (20 px → 0.478176).
pub const CTRL_PX_UP: f64 = 0.963_783_307_354_823_5;

/// Whether `got` is `want` to 1e-9 relative: the exact factors after float arithmetic.
#[must_use]
pub fn exact(got: f64, want: f64) -> bool {
    (got / want - 1.0).abs() <= 1e-9
}

/// The literals above are 1600^∓0.004 and 1600^−0.005 and print as the harness readbacks.
#[test]
fn literals_are_the_harness_readbacks() {
    assert!(exact(NOTCH_UP, 1600f64.powf(-0.004)) && (NOTCH_UP - 0.970_920).abs() < 1e-6);
    assert!(exact(NOTCH_DOWN, 1600f64.powf(0.004)) && (NOTCH_DOWN - 1.029_951).abs() < 1e-6);
    assert!(exact(CTRL_PX_UP, 1600f64.powf(-0.005)));
    assert!((CTRL_PX_UP.powi(20) - 0.478_176).abs() < 1e-6);
}
