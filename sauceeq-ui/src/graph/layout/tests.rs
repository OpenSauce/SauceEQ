//! Every expected value is a measured literal, never derived from the constant
//! under test.

use super::DisplayRange;
use super::constants::LOG10_30;

use DisplayRange::Db12;

pub(crate) fn close(what: &str, got: f64, want: f64, tol: f64) {
    let ok = (got - want).abs() <= tol;
    assert!(ok, "{what}: got {got}, want {want} ± {tol}");
}

#[test]
fn log10_30_is_log10_of_30() {
    close("LOG10_30", LOG10_30, 30f64.log10(), 1e-15);
}

#[test]
fn fresh_instance_is_12db() {
    assert_eq!(DisplayRange::default(), Db12);
}

// ---- The listing (condition A1) -----------------------------
