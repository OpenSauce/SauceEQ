//! The five-condition rule for a second-order section:
//! the free biquad whose `|H|² = N/D` equals the analog section's at DC and at
//! four more [`Condition`]s, factored minimum-phase. Only as far as the
//! 12 dB/oct Bell (`digital::bell`) and Band Pass need it: the
//! `DcValue` numerator ([`solve`]) and the `DcZero` one ([`solve_dc_zero`]),
//! the conditions `Value`, `Secant` and `NyquistFrom`.
//!
//! The system is linear in `|H|²`'s power form. With `φ1 = sin²(w/2)` and
//! `X = φ1/φ1(wb)` (the X basis at the basis point `f0·basis`, which keeps the
//! system as well scaled as the analog's at any f0), `N = T0·D + E` with
//! `E(0) = 0` (`DcValue`: the DC condition is built in and a near-0 dB section
//! loses no digits to `N − D`), `E = e1·X + e2·X²`, and `D = d0 + d1·X + d2·X²`
//! normalised at the basis point (`D(1) = 1`, so `d0 = 1 − d1 − d2`; the Bell
//! puts it at its f0 match point): a section whose `D(0)` tends to 0 sends
//! `d0` to 0, which [`factor_power`] refuses, instead of sending `d1`, `d2` to
//! infinity before the factorisation sees them (approach note §3).
//! Fixed size, no allocation, no data-dependent loop: it runs on the audio
//! thread (one call per section re-design).

use super::Biquad;
use super::digital::normalise;
use super::prototype::Analog;
use std::f64::consts::TAU;

/// One condition on the digital `|H|²`, at `x = f/f0`; `T(x)` is the analog
/// section's `|H(jx)|²`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Condition {
    /// `|H(f0·x)|² = T(x)`.
    Value(f64),
    /// `|H(f0·x)|² = T(x)` as well, written as the divided difference of this
    /// condition and the basis point's (which must be a `Value` among the
    /// conditions): equivalent to `Value(x)` while `x` differs from the basis,
    /// and well conditioned as `x` reaches it, where two `Value` rows would
    /// coincide and the system turn singular; there it becomes the tangency
    /// `d|H|²/dX = dT/dX` (the Bell's fb passing its fd).
    Secant(f64),
    /// `|H(fs/2)|² = T(x)`: the Nyquist gain is the analog's at `f0·x`.
    NyquistFrom(f64),
}

/// The biquad whose `|H|²` equals the analog section `a`'s at DC and at each of
/// `conditions` (f0 and fs in Hz; the X basis and `D(1) = 1` at `f0·basis`),
/// its numerator and denominator factored minimum-phase. `None` if the system
/// is singular, or if the result is not finite, its poles are not inside the
/// stability triangle or its zeros are not strictly inside the unit circle.
pub(super) fn solve(
    a: &Analog,
    f0: f64,
    fs: f64,
    basis: f64,
    conditions: [Condition; 4],
) -> Option<Biquad> {
    let Power { n, d, p0, .. } = power(a, f0, fs, basis, Numerator::DcValue, conditions)?;
    let p2 = p0 * p0;
    let num = factor_power(n[0], n[1] / p0, n[2] / p2)?;
    let v = with_denominator(num, d, p0)?;
    inside(v.b1 / v.b0, v.b2 / v.b0).then_some(v)
}

/// [`solve`] for a section whose DC condition is an exact zero at z = 1 (the
/// 12 dB/oct Band Pass):
/// `N(X) = X·(e1 + e2·X)` with no `T0·D` term, three `conditions` and
/// `|H(fs/2)|² = T(nyquist_from)`, factored as `k·(1 − z⁻¹)·(1 + r·z⁻¹)`
/// ([`factor_dc_zero`]), and `b2 = −(b0 + b1)` in the coefficients the filter
/// runs, so `b0 + b1 + b2 = 0` by construction. The denominator as
/// [`solve`]'s. `None` if the system is singular, the result is not finite,
/// its poles are not inside the stability triangle, `|r| ≥ 1` or `k` is not
/// positive.
pub(super) fn solve_dc_zero(
    a: &Analog,
    f0: f64,
    fs: f64,
    basis: f64,
    conditions: [Condition; 3],
    nyquist_from: f64,
) -> Option<Biquad> {
    let [c0, c1, c2] = conditions;
    let all = [c0, c1, c2, Condition::NyquistFrom(nyquist_from)];
    let p = power(a, f0, fs, basis, Numerator::DcZero, all)?;
    let num = factor_dc_zero(p.n[1] / p.p0, p.n_nyquist / (p.p0 * p.p0))?;
    let v = with_denominator(num, p.d, p.p0)?;
    let b2 = -(v.b0 + v.b1);
    b2.is_finite().then_some(Biquad { b2, ..v })
}

/// Inside the stability triangle: the roots of `z² + c1·z + c2` strictly
/// inside the unit circle.
fn inside(c1: f64, c2: f64) -> bool {
    c2.abs() < 1.0 && c1.abs() < 1.0 + c2
}

/// `num` over the denominator of `D` (power form in the X basis of `p0`)
/// factored minimum-phase, `a0` normalised to 1. `None` unless the result is
/// finite and its poles are inside the stability triangle.
fn with_denominator(num: [f64; 3], d: [f64; 3], p0: f64) -> Option<Biquad> {
    let p2 = p0 * p0;
    let den = factor_power(d[0], d[1] / p0, d[2] / p2)?;
    let v = normalise(num, den);
    let finite = [v.b0, v.b1, v.b2, v.a1, v.a2].iter().all(|c| c.is_finite());
    (finite && inside(v.a1, v.a2)).then_some(v)
}

/// How the digital `|H|²` meets DC.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Numerator {
    /// `N = T0·D + E` with `E(0) = 0`: `|H(0)|² = T0`, the analog's (the Bell).
    DcValue,
    /// `N = E`: an exact zero at DC (the Band Pass, whose analog is 0 there).
    DcZero,
}

/// `|H|² = N(X)/D(X)` before the factorisation: `N = n0 + n1·X + n2·X²`, `D`
/// likewise with `D(1) = 1`, in the X basis of `p0 = φ1` at the basis point;
/// `n_nyquist = p0²·N(1/p0)`, `N` at fs/2 (`DcZero`: solved for, not summed).
#[derive(Clone, Copy, Debug)]
struct Power {
    n: [f64; 3],
    d: [f64; 3],
    p0: f64,
    n_nyquist: f64,
}

/// The linear part of [`solve`] and [`solve_dc_zero`]: `N` and `D` from the
/// conditions.
fn power(
    a: &Analog,
    f0: f64,
    fs: f64,
    basis: f64,
    numerator: Numerator,
    conditions: [Condition; 4],
) -> Option<Power> {
    let w0 = TAU * f0 / fs;
    let p0 = (0.5 * w0 * basis).sin().powi(2);
    let t0 = match numerator {
        Numerator::DcValue => a.magnitude_sq(0.0),
        Numerator::DcZero => 0.0,
    };
    // Rows over (e1, e2, d0, d2), d1 = 1 − d0 − d2 (the middle coefficient,
    // which a Bell's wide sections make the largest: deriving an outer one
    // instead cancels ≈ 3.5 digits at Q 0.025), so D = X + d0·(1 − X) +
    // d2·(X² − X): E(X) = τ·D(X) with τ = T − T0, i.e.
    // e1·X + e2·X² − τ·d0·(1 − X) − τ·d2·(X² − X) = τ·X.
    let mut m = [[0.0; 5]; 4];
    for (row, condition) in m.iter_mut().zip(conditions) {
        *row = match condition {
            // Divided by X.
            Condition::Value(x) => {
                let big_x = (0.5 * w0 * x).sin().powi(2) / p0;
                let tau = excess(a, t0, x);
                [
                    1.0,
                    big_x,
                    -tau * (1.0 - big_x) / big_x,
                    -tau * (big_x - 1.0),
                    tau,
                ]
            }
            // `(G(X) − G(1))/(X − 1)` of this point's `Value` row `G` and the
            // basis point's (`[1, 1, 0, 0, τ(basis)]`): the d0 and d2 terms
            // carry `1 − X` exactly, and the right-hand side is the secant of
            // τ in X, cancellation-free as [`excess_secant`] (the secant in
            // u = x²) times the secant of u in X (`sin²A − sin²B =
            // sin(A + B)·sin(A − B)`, with `sin(h)/h` for the second factor).
            Condition::Secant(x) => {
                let big_x = (0.5 * w0 * x).sin().powi(2) / p0;
                let tau = excess(a, t0, x);
                let half = 0.5 * w0 * (x - basis);
                let sinc = if half == 0.0 { 1.0 } else { half.sin() / half };
                let u_per_x = (x + basis) * p0 / ((0.5 * w0 * (x + basis)).sin() * 0.5 * w0 * sinc);
                [
                    0.0,
                    1.0,
                    tau / big_x,
                    -tau,
                    excess_secant(a, t0, x, basis) * u_per_x,
                ]
            }
            // At Nyquist X = 1/p0; the row is multiplied by p0².
            Condition::NyquistFrom(x) => {
                let tau = excess(a, t0, x);
                [p0, 1.0, tau * p0 * (1.0 - p0), -tau * (1.0 - p0), tau * p0]
            }
        };
    }
    if numerator == Numerator::DcValue {
        let [e1, e2, d0, d2] = solve4(m)?;
        let d1 = 1.0 - d0 - d2;
        let n = [t0 * d0, t0 * d1 + e1, t0 * d2 + e2];
        let n_nyquist = n[0] * p0 * p0 + n[1] * p0 + n[2];
        return Some(Power {
            n,
            d: [d0, d1, d2],
            p0,
            n_nyquist,
        });
    }
    // `DcZero` (the last condition is the `NyquistFrom` row `[p0, 1, ν0, ν2 |
    // νr]`): the unknowns are (e1, ν, d0, d2) with `ν = p0²·N(1/p0) = e1·p0 +
    // e2`, and the Nyquist row, `ν = νr − ν0·d0 − ν2·d2`, is put into the other
    // rows for `e2 = ν − p0·e1`. At a low f0 the Nyquist value is ≈ 1e-7 of
    // the other terms; with ν its own unknown in a row no other row is
    // subtracted from (its e1 entry is 0, and it alone has a ν entry), it
    // keeps its digits (solved for `e2` instead, the C2 grid's fs/2 point
    // missed by up to 1.2e-5 relative at f0/fs ≤ 0.0067; now ≤ 4.4e-10).
    let [_, _, nu0, nu2, nur] = m[3];
    for row in m.iter_mut().take(3) {
        let k = row[1];
        *row = [
            row[0] - p0 * k,
            0.0,
            row[2] - k * nu0,
            row[3] - k * nu2,
            row[4] - k * nur,
        ];
    }
    m[3] = [0.0, 1.0, nu0, nu2, nur];
    let [e1, nu, d0, d2] = solve4(m)?;
    Some(Power {
        n: [0.0, e1, nu - p0 * e1],
        d: [d0, 1.0 - d0 - d2, d2],
        p0,
        n_nyquist: nu,
    })
}

/// `|H(jx)|² − t0` of a second-order section, without the cancellation of
/// its two terms (exact for a Bell section, whose difference is `(n1² −
/// d1²)·x²`). `t0` is the analog's `|H(0)|²` (`DcValue`) or 0 (`DcZero`).
fn excess(a: &Analog, t0: f64, x: f64) -> f64 {
    let [n0, n1, n2] = a.num;
    let [d0, d1, d2] = a.den;
    let x2 = x * x;
    let diff = (n1 * n1 - 2.0 * n0 * n2 - t0 * (d1 * d1 - 2.0 * d0 * d2)) * x2
        + (n0 * n0 - t0 * d0 * d0) * x2 * x2;
    diff / ((d2 - d0 * x2).powi(2) + d1 * d1 * x2)
}

/// `(τ(x1) − τ(x2))/(x1² − x2²)` of [`excess`]'s `τ = (α·u + β·u²)/Q(u)`
/// (`u = x²`, `Q = q0 + q1·u + q2·u²`) without the cancellation of the two
/// values: `(α·q0 + β·q0·(u + v) + (β·q1 − α·q2)·u·v)/(Q(u)·Q(v))`, which at
/// `x1 = x2` is τ's derivative in u. `t0` as for [`excess`].
fn excess_secant(a: &Analog, t0: f64, x1: f64, x2: f64) -> f64 {
    let [n0, n1, n2] = a.num;
    let [d0, d1, d2] = a.den;
    let alpha = n1 * n1 - 2.0 * n0 * n2 - t0 * (d1 * d1 - 2.0 * d0 * d2);
    let beta = n0 * n0 - t0 * d0 * d0;
    let (q0, q1, q2) = (d2 * d2, d1 * d1 - 2.0 * d0 * d2, d0 * d0);
    let (u, v) = (x1 * x1, x2 * x2);
    let q = |u: f64| q0 + q1 * u + q2 * u * u;
    (alpha * q0 + beta * q0 * (u + v) + (beta * q1 - alpha * q2) * u * v) / (q(u) * q(v))
}

/// Min-phase coefficients from `|P|² = c0 + c1·φ1 + c2·φ1²` (the power basis
/// of `digital::factor`'s φ form: `B0 = c0`, `B1 = c0 + c1 + c2`, `B2 = −c2/4`).
/// `w² + B2` is written as `(2·c0 + c1 + 2·√(c0·B1))/4`, which keeps its
/// digits when the roots sit near z = 1 (a low f0), where `w²` and `B2`
/// nearly cancel. `None` unless the roots are strictly inside the circle.
fn factor_power(c0: f64, c1: f64, c2: f64) -> Option<[f64; 3]> {
    let b1 = c0 + c1 + c2;
    if !(c0 > 0.0 && b1 > 0.0) {
        return None;
    }
    let (s0, s1) = (c0.sqrt(), b1.sqrt());
    let v = 0.25 * (2.0 * c0 + c1 + 2.0 * s0 * s1);
    if v.is_nan() || v <= 0.0 {
        return None;
    }
    let k0 = 0.5 * (0.5 * (s0 + s1) + v.sqrt());
    Some([k0, 0.5 * (s0 - s1), c2 / (16.0 * k0)])
}

/// Min-phase coefficients `k·[1, r − 1, −r]` = `k·(1 − z⁻¹)·(1 + r·z⁻¹)` of
/// `|P|² = c1·φ1 + c2·φ1²`, a numerator with an exact zero at DC, given its
/// slope `c1` at DC and its value `nyquist = c1 + c2` at fs/2: `|1 − z⁻¹|² =
/// 4·φ1` and `|1 + r·z⁻¹|² = (1 + r)² − 4·r·φ1`, so `c1 = 4·k²·(1 + r)²` and
/// `nyquist = 4·k²·(1 − r)²`. With `s1 = √c1`, `sn = √nyquist`:
/// `r = (s1 − sn)/(s1 + sn)` (the root inside the circle; the other is `1/r`),
/// `k = (s1 + sn)/4`, i.e. `[(s1 + sn)/4, −sn/2, −(s1 − sn)/4]`, without
/// cancellation.
/// `None` unless `c1 > 0` and `nyquist > 0` (then `|r| < 1` and `k > 0`), and
/// finite. Fixed cost, no loop.
fn factor_dc_zero(c1: f64, nyquist: f64) -> Option<[f64; 3]> {
    if !(c1 > 0.0 && nyquist > 0.0) {
        return None;
    }
    let (s1, sn) = (c1.sqrt(), nyquist.sqrt());
    let k = 0.25 * (s1 + sn);
    let v = [k, -0.5 * sn, -0.25 * (s1 - sn)];
    v.iter().all(|c| c.is_finite()).then_some(v)
}

/// Gaussian elimination with partial pivoting on a 4×4 system (augmented
/// column last); `None` if singular. Also `digital::first_order`'s solve.
pub(super) fn solve4(mut m: [[f64; 5]; 4]) -> Option<[f64; 4]> {
    for col in 0..4 {
        let piv = (col..4).max_by(|&i, &j| m[i][col].abs().total_cmp(&m[j][col].abs()))?;
        if m[piv][col].abs() < f64::MIN_POSITIVE {
            return None;
        }
        m.swap(col, piv);
        let pivot = m[col];
        for row in m.iter_mut().skip(col + 1) {
            let k = row[col] / pivot[col];
            for (r, p) in row.iter_mut().zip(pivot).skip(col) {
                *r -= k * p;
            }
        }
    }
    let mut x = [0.0; 4];
    for row in (0..4).rev() {
        let s: f64 = (row + 1..4).map(|c| m[row][c] * x[c]).sum();
        x[row] = (m[row][4] - s) / m[row][row];
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

#[cfg(test)]
mod tests {
    use super::Condition::{NyquistFrom, Secant, Value};
    use super::*;
    use crate::band::{BandParams, Shape, Slope};
    use crate::filter::prototype::{self, Kind};
    use std::f64::consts::PI;

    const DC_VALUE: Numerator = Numerator::DcValue;

    // Review C2 / approach note §3 (the rules' cos-basis scripts fail at a low
    // f0 at 192 kHz; the X basis is what keeps the system scaled): at 10 and
    // 20 Hz at 192 kHz the solve meets the Bell's five conditions (the points
    // as literals: fa / fb = 0.2 / 0.96 at Q ≤ 1.25, 0.75 / 0.9875 at Q 4,
    // 0.9 / 0.995 at Q ≥ 10; Nyquist from 0.45·fs) to a relative 1e-9 in
    // |H|² = N/D, Q 0.025–40, +1e-6…+30 dB (a cut is the boost's inverse), and
    // the factored biquad exists. The factored biquad's own |H|² at those
    // points is limited by its f64 coefficients (`tests/bell_rule.rs`).
    #[test]
    fn bell_conditions_hold_at_low_f0() {
        let fs = 192_000.0;
        let mut worst: f64 = 0.0;
        for f0 in [10.0, 20.0] {
            for (q, x1, x2) in [
                (0.025, 0.2, 0.96),
                (0.3, 0.2, 0.96),
                (1.0, 0.2, 0.96),
                (4.0, 0.75, 0.9875),
                (10.0, 0.9, 0.995),
                (40.0, 0.9, 0.995),
            ] {
                for gain_db in [1e-6, 0.5, 6.0, 12.0, 30.0] {
                    let band = BandParams {
                        shape: Shape::Bell,
                        slope: Slope::DbPerOct(12.0),
                        freq_hz: f0,
                        gain_db,
                        q,
                        enabled: true,
                    };
                    let a = prototype::sections(&band).unwrap().as_slice()[0];
                    let xn = 0.45 * fs / f0;
                    let conditions = [Value(x1), Value(x2), Value(1.0), NyquistFrom(xn)];
                    let Power { n, d, p0, .. } =
                        power(&a, f0, fs, 1.0, DC_VALUE, conditions).unwrap();
                    let poly = |p: [f64; 3], big_x: f64| p[0] + p[1] * big_x + p[2] * big_x * big_x;
                    let w0 = TAU * f0 / fs;
                    let mut pairs = vec![(poly(n, 0.0) / poly(d, 0.0), a.magnitude_sq(0.0))];
                    for x in [x1, x2, 1.0] {
                        let big_x = (0.5 * w0 * x).sin().powi(2) / p0;
                        pairs.push((poly(n, big_x) / poly(d, big_x), a.magnitude_sq(x)));
                    }
                    // At Nyquist X = 1/p0: N and D multiplied through by p0².
                    let at_nyquist = |p: [f64; 3]| p[0] * p0 * p0 + p[1] * p0 + p[2];
                    pairs.push((at_nyquist(n) / at_nyquist(d), a.magnitude_sq(xn)));
                    for (got, want) in pairs {
                        let err = (got / want - 1.0).abs();
                        worst = worst.max(err);
                        assert!(err < 1e-9, "{band:?}: {got} vs {want}");
                    }
                    assert!(solve(&a, f0, fs, 1.0, conditions).is_some(), "{band:?}");
                }
            }
        }
        eprintln!("rule at 10 / 20 Hz, 192 kHz: worst relative |H|² error {worst:e}");
    }

    /// The Bell 12's analog section at `f0`, `gain_db`, `q`.
    fn bell_section(f0: f64, gain_db: f64, q: f64) -> Analog {
        let band = BandParams {
            shape: Shape::Bell,
            slope: Slope::DbPerOct(12.0),
            freq_hz: f0,
            gain_db,
            q,
            enabled: true,
        };
        prototype::sections(&band).unwrap().as_slice()[0]
    }

    // 48 kHz, +12 dB, Q 1 (the renders' analog-equal points): with the X basis at
    // fd = 23520 Hz and fb as the secant to it, the solve meets DC, the three measured points
    // (as literals) and fs/2 (source fs/2) to a relative 1e-9 in |H|² = N/D, at 23.9 kHz (fa,
    // fb of f0), 24.5 and 28 kHz (of fs/2), boost and cut; and D(1) = 1 at the basis (to the
    // rounding of its terms).
    #[test]
    fn bell_points_at_and_above_nyquist() {
        let fs = 48_000.0;
        let mut worst: f64 = 0.0;
        for (f0, [fa, fb, fd]) in [
            (23_900.0, [4780.0, 22_944.0, 23_520.0]),
            (24_500.0, [4800.0, 23_040.0, 23_520.0]),
            (28_000.0, [4800.0, 23_040.0, 23_520.0]),
        ] {
            for gain_db in [12.0, -12.0] {
                let a = bell_section(f0, gain_db, 1.0);
                let conditions = [
                    Value(fa / f0),
                    Secant(fb / f0),
                    Value(fd / f0),
                    NyquistFrom(0.5 * fs / f0),
                ];
                let Power { n, d, p0, .. } =
                    power(&a, f0, fs, fd / f0, DC_VALUE, conditions).unwrap();
                assert!(
                    (d[0] + d[1] + d[2] - 1.0).abs()
                        <= 4.0 * f64::EPSILON * d.iter().map(|c| c.abs()).sum::<f64>(),
                    "{d:?}"
                );
                let poly = |p: [f64; 3], big_x: f64| p[0] + p[1] * big_x + p[2] * big_x * big_x;
                for f in [0.0, fa, fb, fd, 0.5 * fs] {
                    let big_x = (PI * f / fs).sin().powi(2) / p0;
                    let got = poly(n, big_x) / poly(d, big_x);
                    let err = (got / a.magnitude_sq(f / f0) - 1.0).abs();
                    worst = worst.max(err);
                    assert!(err < 1e-9, "{f0} {gain_db} dB, {f} Hz: {err:e}");
                }
                assert!(solve(&a, f0, fs, fd / f0, conditions).is_some());
            }
        }
        eprintln!("rule at 23.9 / 24.5 / 28 kHz: worst relative |H|² error {worst:e}");
    }

    // D is normalised at the basis point: D(1) = d0 + d1 + d2 = 1 to the rounding of its terms.
    #[test]
    fn d_is_one_at_the_basis() {
        let a = bell_section(1000.0, 12.0, 1.0);
        let c = [Value(0.2), Value(0.96), Value(1.0), NyquistFrom(21.6)];
        let d = power(&a, 1000.0, 48_000.0, 1.0, DC_VALUE, c).unwrap().d;
        assert!(
            (d[0] + d[1] + d[2] - 1.0).abs()
                <= 4.0 * f64::EPSILON * d.iter().map(|c| c.abs()).sum::<f64>(),
            "{d:?}"
        );
    }

    // `Secant` is `Value` where both are regular, and stays regular where fb reaches the basis:
    // at Q 1, 24.5 kHz / 48 kHz the two forms give the same N/D to 1e-12, and at fb = fd
    // exactly (Q 2.5 above fs/2: (1 − 0.4/20)·fs/2 = 0.49·fs) `Secant` solves.
    #[test]
    fn secant_is_value_and_regular_at_the_basis() {
        let (fs, f0) = (48_000.0, 24_500.0);
        let a = bell_section(f0, 12.0, 1.0);
        let (fb, fd) = (23_040.0 / f0, 23_520.0 / f0);
        let with = |c: Condition| {
            let conditions = [Value(4800.0 / f0), c, Value(fd), NyquistFrom(0.5 * fs / f0)];
            power(&a, f0, fs, fd, DC_VALUE, conditions).unwrap()
        };
        let (s, v) = (with(Secant(fb)), with(Value(fb)));
        for (x, y) in s.n.iter().chain(&s.d).zip(v.n.iter().chain(&v.d)) {
            assert!((x / y - 1.0).abs() < 1e-12, "{s:?} vs {v:?}");
        }
        let a = bell_section(f0, 12.0, 2.5);
        let conditions = [
            Value(0.9 * 0.5 * fs / f0),
            Secant(fd),
            Value(fd),
            NyquistFrom(0.5 * fs / f0),
        ];
        assert!(solve(&a, f0, fs, fd, conditions).is_some());
    }

    /// `N/D` of `p` at the frequency `f` (Hz): `X = sin²(π·f/fs)/p0`, and at
    /// fs/2 (`X = 1/p0`) both multiplied through by p0² (N's as solved).
    fn power_at(p: &Power, fs: f64, f: f64) -> f64 {
        let Power { n, d, p0, .. } = *p;
        if f == 0.5 * fs {
            return p.n_nyquist / (d[0] * p0 * p0 + d[1] * p0 + d[2]);
        }
        let big_x = (PI * f / fs).sin().powi(2) / p0;
        let poly = |c: [f64; 3]| c[0] + c[1] * big_x + c[2] * big_x * big_x;
        poly(n) / poly(d)
    }

    // The DC-zero factorisation is the inverse of its power form: from the slope `c1 =
    // 4·k²·(1 + r)²` at DC and the value `4·k²·(1 − r)²` at fs/2 of hand-picked (k, r) it returns
    // `k·[1, r − 1, −r]` (r of either sign, near 0 and near ±1), and refuses a numerator with no
    // real zero inside the circle.
    #[test]
    fn dc_zero_factor_round_trips() {
        for (k, r) in [
            (0.3, 0.164_637),
            (0.05, 0.591_233),
            (1.0, 0.0),
            (2.5, -0.4),
            (0.01, 0.999),
            (0.7, -0.999),
            (1e-6, 1e-9),
        ] {
            let sq = |v: f64| v * v;
            let (c1, nyquist) = (4.0 * k * k * sq(1.0 + r), 4.0 * k * k * sq(1.0 - r));
            let got = factor_dc_zero(c1, nyquist).unwrap();
            for (g, w) in got.iter().zip([k, k * (r - 1.0), -k * r]) {
                assert!((g - w).abs() <= 1e-12 * k, "{k} {r}: {got:?}");
            }
        }
        // c1 ≤ 0; |P(fs/2)|² ≤ 0 (no real zero inside: complex zeros on the circle); NaN, ∞.
        for (c1, nyquist) in [
            (0.0, 1.0),
            (-1.0, 0.5),
            (1.0, 0.0),
            (1.0, -1.0),
            (f64::NAN, 1.0),
            (f64::INFINITY, 1.0),
        ] {
            assert_eq!(factor_dc_zero(c1, nyquist), None, "{c1} {nyquist}");
        }
    }

    /// A hand-built band-pass section `bw·s/(s² + bw·s + 1)` (unity at f0, 0 at DC).
    fn band_pass_section(bw: f64) -> Analog {
        Analog {
            num: [0.0, bw, 0.0],
            den: [1.0, bw, 1.0],
            kind: Kind::Matched,
        }
    }

    // The Band Pass's conditions as literals:
    // rule): at 1 kHz Q 1, 48 kHz (bw = √2), 0.01·f0, fbp = 0.999·f0, f0 and fs/2 from fwb =
    // 20 400 Hz, `solve_dc_zero` meets them in N/D to a relative 1e-9; its biquad meets them to
    // 1e-9 too, has b0 + b1 + b2 = 0 exactly and its second zero real inside the circle; N has
    // no constant term even for a section that is not 0 at DC (`DcZero` sets it, not T0).
    #[test]
    fn dc_zero_meets_the_band_pass_conditions() {
        let (f0, fs) = (1000.0, 48_000.0);
        let three = [Value(0.01), Secant(0.999), Value(1.0)];
        let conditions = [three[0], three[1], three[2], NyquistFrom(20.4)];
        let a = band_pass_section(2f64.sqrt());
        let p = power(&a, f0, fs, 1.0, Numerator::DcZero, conditions).unwrap();
        assert_eq!(p.n[0], 0.0);
        let v = solve_dc_zero(&a, f0, fs, 1.0, three, 20.4).unwrap();
        assert_eq!(v.b0 + v.b1 + v.b2, 0.0, "{v:?}");
        let r = -v.b2 / v.b0;
        assert!(r.abs() < 1.0 && v.b0 > 0.0, "{v:?}");
        for (f, src) in [
            (10.0, 10.0),
            (999.0, 999.0),
            (1000.0, 1000.0),
            (24_000.0, 20_400.0),
        ] {
            let want = a.magnitude_sq(src / f0);
            let n_d = power_at(&p, fs, f);
            assert!((n_d / want - 1.0).abs() < 1e-9, "{f} Hz: {n_d} vs {want}");
            let got = v.magnitude_sq(TAU * f / fs);
            assert!((got / want - 1.0).abs() < 1e-9, "{f} Hz: {got} vs {want}");
        }
        assert!(v.magnitude_sq(0.0) == 0.0, "{v:?}");
        let mut off = band_pass_section(2f64.sqrt());
        off.num[2] = 0.1;
        let p = power(&off, f0, fs, 1.0, Numerator::DcZero, conditions).unwrap();
        assert_eq!(p.n[0], 0.0);
    }

    /// The four solved conditions of the 12 dB/oct Band Pass rule at `f0`, the band's Q `q`,
    /// `fs`, and its basis `fd/f0`, from the spec's formulas written out as literals:
    /// 0.01·f0; min(fbp, 0.995·0.49·fs) with fbp =
    /// (0.999 − (1 − min(Q, 1))²/2)·f0 (as the secant to fd); fd = min(f0, 0.49·fs); fs/2 from
    /// fwb = min(fs/2, max(0.425·fs, 1.25·f0)). The points in Hz come back too.
    fn band_pass_conditions(f0: f64, q: f64, fs: f64) -> ([Condition; 3], f64, [(f64, f64); 4]) {
        let fbp = (0.999 - 0.5 * (1.0 - q.min(1.0)).powi(2)) * f0;
        let third = fbp.min(0.995 * 0.49 * fs);
        let fd = f0.min(0.49 * fs);
        let fwb = (1.25 * f0).max(0.425 * fs).min(0.5 * fs);
        let conditions = [Value(0.01), Secant(third / f0), Value(fd / f0)];
        let points = [
            (0.01 * f0, 0.01 * f0),
            (third, third),
            (fd, fd),
            (0.5 * fs, fwb),
        ];
        (conditions, fd / f0, points)
    }

    /// The bridge of the spec (INFERRED there, the Bell's form): strictly between 0.499·fs and
    /// (0.509 + 0.048·max(0, 0.85 − Q))·fs, as fractions of fs.
    fn band_pass_bridge(q: f64) -> (f64, f64) {
        (0.499, 0.509 + 0.048 * (0.85 - q).max(0.0))
    }

    // Before any wiring: `solve_dc_zero` with
    // the five conditions returns `Some` at every f0 from 10 Hz to 0.70·fs (1/48 octave,
    // and each edge: 0.34·fs, 0.4·fs, point 3's min, 0.49·fs, fs/2, both bridge ends; ±1e-9),
    // Q 0.025 – 40 (the spec's 15 values, 25 log-spaced, 0.85 and 1 ± 1e-9), 44.1 – 192 kHz,
    // outside the bridge and at its two ends; finite, poles inside the triangle, |r| < 1,
    // b0 > 0 and b0 + b1 + b2 = 0 exactly; the four conditions hold in N/D to a relative
    // 1e-9 (10 and 20 Hz at 192 kHz included). Inside the bridge the rule is not used.
    #[test]
    fn band_pass_rule_is_realisable_outside_the_bridge() {
        let mut qs = vec![
            0.025, 0.05, 0.1, 0.2, 0.3, 0.5, 0.7, 0.85, 1.0, 1.5, 2.5, 5.0, 8.0, 10.0, 40.0,
        ];
        qs.extend((0..=24).map(|i| 0.025 * 1600f64.powf(f64::from(i) / 24.0)));
        for edge in [0.85, 1.0] {
            qs.extend([edge * (1.0 - 1e-9), edge * (1.0 + 1e-9)]);
        }
        let (mut solved, mut nones) = (0usize, Vec::new());
        let (mut worst, mut worst_biquad_nyquist) = ((0.0f64, 0.0, 0.0, 0.0, 0.0), 0.0f64);
        for fs in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0] {
            let mut grid = Vec::new();
            let mut f0 = 10.0;
            while f0 <= 0.70 * fs {
                grid.push(f0);
                f0 *= 2f64.powf(1.0 / 48.0);
            }
            grid.extend([20.0, 0.70 * fs]);
            for &q in &qs {
                let (from, to) = band_pass_bridge(q);
                let mut f0s = grid.clone();
                let third = 0.995 * 0.49 * fs / (0.999 - 0.5 * (1.0 - q.min(1.0)).powi(2));
                for edge in [
                    0.34 * fs,
                    0.4 * fs,
                    third,
                    0.49 * fs,
                    0.5 * fs,
                    from * fs,
                    to * fs,
                ] {
                    f0s.extend([edge * (1.0 - 1e-9), edge, edge * (1.0 + 1e-9)]);
                }
                for &f0 in &f0s {
                    let x = f0 / fs;
                    let used = if x > from && x < to {
                        vec![from * fs, to * fs]
                    } else {
                        vec![f0]
                    };
                    for at in used {
                        let a = band_pass_section(2f64.sqrt() / q);
                        let (three, basis, points) = band_pass_conditions(at, q, fs);
                        let nyq = points[3].1 / at;
                        let conditions = [three[0], three[1], three[2], NyquistFrom(nyq)];
                        let Some(v) = solve_dc_zero(&a, at, fs, basis, three, nyq) else {
                            nones.push((at, q, fs));
                            continue;
                        };
                        let finite = [v.b0, v.b1, v.b2, v.a1, v.a2].iter().all(|c| c.is_finite());
                        let r = -v.b2 / v.b0;
                        assert!(
                            finite && inside(v.a1, v.a2) && r.abs() < 1.0 && v.b0 > 0.0,
                            "{at} Hz Q {q} @ {fs}: {v:?}"
                        );
                        assert_eq!(v.b0 + v.b1 + v.b2, 0.0, "{at} Hz Q {q} @ {fs}: {v:?}");
                        let p = power(&a, at, fs, basis, Numerator::DcZero, conditions).unwrap();
                        for (f, src) in points {
                            let want = a.magnitude_sq(src / at);
                            let err = (power_at(&p, fs, f) / want - 1.0).abs();
                            if err > worst.0 {
                                worst = (err, at, q, fs, f);
                            }
                            assert!(err < 1e-9, "{at} Hz Q {q} @ {fs}, {f} Hz: {err:e}");
                        }
                        // The biquad's own |H|² at fs/2 (no cancellation in its evaluation
                        // there; below, the direct form's sums cancel as f0 falls).
                        let want = a.magnitude_sq(points[3].1 / at);
                        let err = (v.magnitude_sq(PI) / want - 1.0).abs();
                        worst_biquad_nyquist = worst_biquad_nyquist.max(err);
                        assert!(err < 1e-9, "{at} Hz Q {q} @ {fs}, biquad at fs/2: {err:e}");
                        solved += 1;
                    }
                }
            }
        }
        eprintln!(
            "C2 Band Pass 12 rule grid: {solved} solves; N/D meets the conditions to {:e} (at \
             {} Hz Q {} fs {}, the point at {} Hz), the biquad at fs/2 to \
             {worst_biquad_nyquist:e}; None at {} points: {nones:?}",
            worst.0,
            worst.1,
            worst.2,
            worst.3,
            worst.4,
            nones.len()
        );
        assert!(nones.is_empty(), "None at {nones:?}");
        assert!(solved > 100_000, "{solved}");
    }

    // Where this solve has no realisable answer near fs/2 (the spec's Python scan: 0.500122 –
    // 0.505783·fs at Q ≥ 0.85, widening below): at 48 kHz, f0/fs 0.495 – 0.56 in 1e-5 steps,
    // the `None`s form one band strictly inside the bridge at each Q.
    #[test]
    fn band_pass_rule_unrealisable_only_inside_the_bridge() {
        let fs = 48_000.0;
        for q in [
            0.025, 0.05, 0.1, 0.2, 0.3, 0.5, 0.7, 0.85, 1.0, 2.5, 10.0, 40.0,
        ] {
            let (from, to) = band_pass_bridge(q);
            let (mut lo, mut hi, mut count) = (f64::INFINITY, 0.0f64, 0);
            for i in 0..=6500 {
                let x = 0.495 + f64::from(i) * 1e-5;
                let f0 = x * fs;
                let a = band_pass_section(2f64.sqrt() / q);
                let (three, basis, points) = band_pass_conditions(f0, q, fs);
                if solve_dc_zero(&a, f0, fs, basis, three, points[3].1 / f0).is_none() {
                    (lo, hi, count) = (lo.min(x), hi.max(x), count + 1);
                }
            }
            eprintln!("Band Pass 12 rule, Q {q}: None from {lo:.5} to {hi:.5}·fs ({count} points)");
            let contiguous = ((hi - lo) / 1e-5).round() as usize + 1 == count;
            assert!(
                contiguous && lo > from && hi < to,
                "Q {q}: {lo} … {hi}, {count}"
            );
        }
    }
}
