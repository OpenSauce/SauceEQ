//! Gain-Q's two laws: with Gain-Q on, a Bell band's Q change
//! moves its gain ([`gain_after_q`]) and its gain change moves its Q ([`q_after_gain`]). Pure f64
//! functions; nothing calls them until G3 (the coupled gestures).
//!
//! - **Source.** The Gain-Q phi fit, sections 0 – 1 and 4.1, fitted on the
//!   measured gestures (278 Q → gain rows, 42 gain → Q rows, both repeats); the test
//!   vectors are the fit script's sections 1 and 3.
//! - **Units.** Both laws work on the Q parameter's normalised value [`h`] (`Q = 0.025 · 1600^h`:
//!   Q 1 is h 0.5, Q 40 is h 1), the host value the plug-in stores, not on Q itself.
//! - **The press.** Each law takes the values the band had when the gesture began (`g0_db`,
//!   `q0`) and the value the gesture drives, and returns the coupled value. Within one press every
//!   step is evaluated from the press, never from the previous step ("a drag's
//!   points and its release share (G0, Q0)").
//! - **Clamps.** The driving value is clamped to its
//!   range first (gain ±30 dB, Q 0.025 … 40), then the law runs, then the coupled value is
//!   clamped to its range. The caller passes the driving value after its own clamp; the law clamps
//!   it again, which changes nothing then.
//! - **Zero travel (condition 2).** A driving value equal to its press value returns the press's
//!   coupled value bit for bit, so a move that leaves Q (or the gain) where it was sets nothing new.

use sauceeq_dsp::units::gain::{GAIN_MAX, GAIN_MIN};
use sauceeq_dsp::units::q::{Q_MAX_PROVISIONAL, Q_MIN_PROVISIONAL};

/// The lowest Q, h 0 (`Q = Q_MIN · Q_RATIO^h`).
// The Q host value's lowest Q.
pub const Q_MIN: f64 = 0.025;

/// The Q range's ratio: the highest Q, h 1, is `Q_MIN · Q_RATIO` = 40.
// The Q host value's range.
pub const Q_RATIO: f64 = 1600.0;

/// The highest Q, h 1.
pub const Q_MAX: f64 = Q_MIN * Q_RATIO;

/// The gain range's half width in dB: the gain clamp (±30 dB) and the gain → Q law's |G / 30|.
// MEASURED (h1 = h0 + (|G1 / 30|^1.3 − |G0 / 30|^1.3) / 8).
pub const GAIN_LIMIT_DB: f64 = 30.0;

/// The gain → Q law's exponent on |G / 30|.
// MEASURED (all 42 rows to 0.49 float32 steps of h).
pub const GAIN_EXPONENT: f64 = 1.3;

/// The gain → Q law's divisor: from 0 dB to ±30 dB, h moves by 1 / 8.
// MEASURED.
pub const GAIN_DIVISOR: f64 = 8.0;

/// The Q knob's grid: the Q → gain law takes its press reference at `round(h0 · GRID) / GRID`.
// MEASURED by its effect (typed Q 0.5 / 2 / 4 miss by up to
// 10.09 read-back steps unsnapped, ≤ 0.57 snapped). INFERRED: the knob takes its own grid value
// at the press and computes Φ(h0) from it; the gain → Q side does not snap (§1.9).
pub const GRID: f64 = 36000.0;

/// Φ's floor: Φ(h) for h below [`H_F`].
// MEASURED (m 0.9242661794026693 from +6 dB at Q 1, 36
// rows) and FIT (free fit −0.317000172). INFERRED: the round value is the code's.
pub const F: f64 = -0.317;

/// The exponential's rate per unit h: `Φ = F · exp(−BETA · (h − H_E))` from [`H_X`] up.
// FIT (§1.6: free fit 9.100007486). INFERRED: the round
// value is the code's (§1.6).
pub const BETA: f64 = 9.1;

/// The exponential's anchor: where it equals the floor.
// FIT (free fit 0.469999948). INFERRED: the round value is
// the code's.
pub const H_E: f64 = 0.47;

/// The floor's end and the parabola's vertex (Q 0.307143).
// FIT (§1.6: free fit 0.339998595; bracketed by rows at
// h 0.334583 and 0.343361). INFERRED: the round value is the code's (§1.6).
pub const H_F: f64 = 0.34;

/// The join: the parabola below, the exponential from here up (Q 0.901867).
// INFERRED: the join J1, inside the gap no row covers (h 0.460556 … 0.491167,
// Q 0.7475 … 0.9369), where K (below) makes the two pieces meet (trace D1).
pub const H_X: f64 = 0.486;

/// The parabola's coefficient, `−F · (1 − exp(−BETA · (H_X − H_E))) / (H_X − H_F)²`: the two
/// pieces meet at [`H_X`]. A literal because `exp` is not `const`; a test checks the formula.
// FIT (§1.6: the bit-exact read-back count peaks at K 2.01503,
// 275 / 278; the round K 2.015 gives 268). INFERRED: K is set by a meeting at H_X (§1.6) (trace D1).
pub const K: f64 = 2.0150314775634666;

// The law keeps its own literals; if SauceEQ's ranges move, the build breaks instead of the law.
const _: () = assert!(Q_MIN == Q_MIN_PROVISIONAL);
const _: () = assert!(Q_MAX == Q_MAX_PROVISIONAL);
const _: () = assert!(GAIN_LIMIT_DB == GAIN_MAX);
const _: () = assert!(-GAIN_LIMIT_DB == GAIN_MIN);
// The pieces in order, and the INFERRED join inside the gap no row covers.
const _: () = assert!(H_F < H_E && H_E < H_X);
const _: () = assert!(H_X > 0.460556 && H_X < 0.491167);

/// The Q parameter's normalised value: `h = ln(q / 0.025) / ln 1600` (Q 1 → 0.5, Q 40 → 1). No
/// clamping.
pub fn h(q: f64) -> f64 {
    (q / Q_MIN).ln() / Q_RATIO.ln()
}

/// The inverse of [`h`]: `Q = 0.025 · 1600^h`. No clamping.
pub fn q_of_h(h: f64) -> f64 {
    Q_MIN * Q_RATIO.powf(h)
}

/// `h` on the Q knob's grid of 1/36000 of its range, as the Q → gain law takes its press
/// reference ([`GRID`]).
pub fn snap(h: f64) -> f64 {
    (h * GRID).round() / GRID
}

/// Φ, the Q → gain law's shape in h: the floor up to [`H_F`], a parabola with its vertex on the
/// floor up to [`H_X`], an exponential from there.
pub fn phi(h: f64) -> f64 {
    if h >= H_X {
        F * (-BETA * (h - H_E)).exp()
    } else {
        let d = (h - H_F).max(0.0);
        F + K * d * d
    }
}

/// The gain in dB after a Q change within one press (Q → gain):
/// `g0 · (1 + Φ(h) − Φ(snap h0))`, clamped to ±30 dB.
///
/// `g0_db`, `q0`: the band's gain and Q at the press. `q`: the Q the gesture drives, clamped to
/// 0.025 … 40 first. `q` equal to `q0` returns `g0_db` bit for bit; a NaN `q` returns `g0_db`.
// The fit's 29 vectors to 4e-6 dB. INFERRED: the clamps of `q`
// (a dot drag past +30 dB) and of the result; zero travel
// for a press Q off the 1/36000 grid.
pub fn gain_after_q(g0_db: f64, q0: f64, q: f64) -> f64 {
    if q.is_nan() {
        return g0_db;
    }
    let q = q.clamp(Q_MIN, Q_MAX);
    if q == q0 {
        return g0_db;
    }
    let g = g0_db * (1.0 + phi(h(q)) - phi(snap(h(q0))));
    g.clamp(-GAIN_LIMIT_DB, GAIN_LIMIT_DB)
}

/// The Q after a gain change within one press (gain → Q):
/// `h = h0 + (|g / 30|^1.3 − |g0 / 30|^1.3) / 8`, h0 not snapped, the Q clamped to 0.025 … 40.
///
/// `g0_db`, `q0`: the band's gain and Q at the press. `gain_db`: the gain the gesture drives,
/// clamped to ±30 dB first. `gain_db` equal to `g0_db` returns `q0` bit for bit; a NaN `gain_db`
/// returns `q0`.
// The fit's 42 rows to one float32 step of h. INFERRED: the clamps of
// `gain_db` (a dot drag past +30 dB) and of the result.
pub fn q_after_gain(g0_db: f64, q0: f64, gain_db: f64) -> f64 {
    if gain_db.is_nan() {
        return q0;
    }
    let g = gain_db.clamp(-GAIN_LIMIT_DB, GAIN_LIMIT_DB);
    if g == g0_db {
        return q0;
    }
    let travel = (g / GAIN_LIMIT_DB).abs().powf(GAIN_EXPONENT)
        - (g0_db / GAIN_LIMIT_DB).abs().powf(GAIN_EXPONENT);
    q_of_h(h(q0) + travel / GAIN_DIVISOR).clamp(Q_MIN, Q_MAX)
}

#[cfg(test)]
#[path = "gain_q_tests.rs"]
mod gain_q_tests;
