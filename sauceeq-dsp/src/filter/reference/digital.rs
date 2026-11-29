//! FROZEN COPY, test only: `sauceeq-dsp/src/filter/digital.rs` lines 1-759 at
//! commit 24c0fbd, verbatim below the `// ---- frozen` line except one mechanical edit:
//! line 3 `use super::Biquad;` is replaced by `use crate::filter::Biquad;`, which rustfmt sorts
//! below line 4 (the live `Biquad`, whose code is unchanged). Comments below the frozen line
//! are reworded; the code is verbatim. `super::prototype` is the frozen prototype copy.
//! Pinned by `tests`: never deleted or re-frozen — a task that changes
//! designs on purpose names its (shape, slope) pairs in `tests::EXCLUDED` instead.
// Not every item of the verbatim copy is called by the tests.
#![allow(dead_code)]
// The deny list of `process/mod.rs` comes from `reference/mod.rs` but for `indexing_slicing`:
// the source at 24c0fbd indexes and was not under the list.
#![allow(clippy::indexing_slicing)]
// ---- frozen: sauceeq-dsp/src/filter/digital.rs:1-759 @ 24c0fbd ----
//! Analog section → digital biquad: (A) bilinear, (B) magnitude-matched.

use super::prototype::{Analog, Kind};
use crate::filter::Biquad;
use std::f64::consts::{PI, TAU};

/// Highest frequency, as a fraction of `fs`, used as a prewarp or match
/// point, and the anchor of the [`warped`] fallback. The overlays reach
/// 10 kHz at 48 kHz (0.21·fs); above that the clamp is INFERRED
const MAX_REF_FRACTION: f64 = 0.45;

/// High-f0 strategy (INFERRED until 44.1 kHz renders exist).
/// A section's frequency is the higher of its pole and zero
/// frequencies, as a fraction of Nyquist. Between these two fractions the
/// section is a linear coefficient blend of (B) and the [`warped`]
/// fallback; above the upper one it is the fallback alone. Every overlay
/// section sits below 0.45 of Nyquist, so the overlays stay pure (B).
const BLEND_FROM: f64 = 0.5;
const BLEND_TO: f64 = 0.9;
const _: () = assert!(BLEND_FROM > 0.45 && BLEND_FROM < BLEND_TO && BLEND_TO < 1.0);

/// (B)'s zero solve needs `w² + B2 ≥ 0` (a real numerator; margin
/// `(w² + B2)/w²`, 0 = zeros on the unit circle). Where the target is
/// unrealisable (margin < 0: shelves whose zeros sit near Nyquist, low-f0
/// high-Q low-pass) B2 is clamped to the circle and the section blends into
/// the fallback, reaching it at this negative margin. Continuous at margin
/// 0; realisable sections (margin ≥ 0, however small) stay pure (B).
const MARGIN_BLEND: f64 = 0.1;

/// Ill-conditioned zero solve. (B) can meet
/// its three match points with zeros far closer to the unit circle than the
/// analog section's (a ±60 dB Tilt Shelf section at Q 0.611: zero radius
/// 0.9999891, a −94 dB notch in a boost and a +94 dB pole in its inverted
/// cut). `ρ` = the digital zeros' decay `−ln r` over the analog zeros'
/// `σ·w0` (the slower of each); the section blends into the fallback as ρ
/// falls from `ZERO_BLEND_FROM` to `ZERO_BLEND_TO`. Overlay sections have ρ
/// 0.9916…1.0048.
const ZERO_BLEND_FROM: f64 = 0.95;
const ZERO_BLEND_TO: f64 = 0.8;
const _: () =
    assert!(ZERO_BLEND_TO > 0.0 && ZERO_BLEND_TO < ZERO_BLEND_FROM && ZERO_BLEND_FROM < 0.99);

/// A (B) section that misses its own analog by more than this at the
/// analog's zero frequency (`structure_error_db`) blends into the fallback,
/// fully at `FIT_BLEND_TO_DB` (a resonant shelf's dip, which (B) does not
/// match). Overlay sections stay below it (`reference_curves` unchanged).
const FIT_BLEND_FROM_DB: f64 = 0.05;
const FIT_BLEND_TO_DB: f64 = 0.3;

/// (A) Bilinear transform, `s = K·(1 − z⁻¹)/(1 + z⁻¹)`, `K = 1/tan(π·f0/fs)`
/// so the normalised `s = j` lands exactly on f0 (RBJ cookbook). Stable for
/// every f0: the prewarp point is clamped below Nyquist.
pub fn bilinear(a: &Analog, f0: f64, fs: f64) -> Biquad {
    let k = 1.0 / (PI * f0.min(MAX_REF_FRACTION * fs) / fs).tan();
    let first = a.den[0] == 0.0;
    let map = |c: [f64; 3]| {
        let (c2, c1) = (c[0] * k * k, c[1] * k);
        if first {
            // The common (1 + z⁻¹) is divided out: no pole on the unit circle.
            [c1 + c[2], c[2] - c1, 0.0]
        } else {
            [c2 + c1 + c[2], 2.0 * (c[2] - c2), c2 - c1 + c[2]]
        }
    };
    let (n, d) = (map(a.num), map(a.den));
    Biquad {
        b0: n[0] / d[0],
        b1: n[1] / d[0],
        b2: n[2] / d[0],
        a1: d[1] / d[0],
        a2: d[2] / d[0],
    }
}

/// (B) A variant of Vicanek 2016 ("Matched Second Order Digital Filters"):
/// poles by impulse invariance (`z = e^{sT}`) as in the paper, except in
/// high-pass sections (below); zeros from the paper's squared-magnitude form
/// `|H|² = (B0·φ0 + B1·φ1 + B2·φ2)/(A0·φ0 + A1·φ1 + A2·φ2)`,
/// `φ1 = sin²(w/2)`, `φ0 = 1 − φ1`, `φ2 = 4·φ0·φ1`, solved so that |H|
/// equals the analog section at DC, at f0 and at Nyquist (the paper's
/// peaking EQ matches DC, f0 and zero slope at f0 instead, and has no
/// shelf). High-pass sections use the paper's high-pass form
/// `b = c·[1, −2, 1]` (exact double zero at DC) and solve their own poles
/// (`high_pass_section`: the analog asymptote, and |H| matched at f0 and at
/// min(analog peak, fs/2)). First-order sections solve poles and zeros
/// together (`first_order`, two poles). Near and
/// above Nyquist the section blends into [`warped`] (INFERRED, see
/// `BLEND_FROM`); the result is stable and finite for every f0.
pub fn matched(a: &Analog, f0: f64, fs: f64) -> Biquad {
    match a.kind {
        // Exact all-pass for every f0 (prewarp clamped at MAX_REF_FRACTION).
        Kind::AllPass => return bilinear(a, f0, fs),
        // Stable for every step position by construction (`tilt_step`).
        Kind::TiltStep => return tilt_step(a, f0, fs),
        // The 12 dB/oct rule, with its own handover to the fallback.
        Kind::Bell => return bell(a, f0, fs),
        Kind::Matched | Kind::Notch => {}
    }
    let high_pass = a.num == [1.0, 0.0, 0.0];
    let w0 = TAU * f0 / fs;
    let first = a.den[0] == 0.0;
    // Section frequency as a fraction of Nyquist: the higher of its pole and
    // zero radii (geometric mean of the pair for a second-order section).
    let (pole, zero) = if first {
        (a.den[2] / a.den[1], ratio(a.num[2], a.num[1]))
    } else {
        (
            (a.den[2] / a.den[0]).sqrt(),
            ratio(a.num[2], a.num[0]).sqrt(),
        )
    };
    let wc = w0 * pole.max(zero) / PI;
    let t_freq = ((wc - BLEND_FROM) / (BLEND_TO - BLEND_FROM)).clamp(0.0, 1.0);
    if t_freq >= 1.0 {
        return warped(a, f0, fs);
    }
    let (v, margin) = match a.kind {
        _ if first => (
            first_order(a, f0, fs).unwrap_or_else(|| matched_first(a, f0, fs)),
            1.0,
        ),
        Kind::Notch => (notch(a, f0, fs), 1.0),
        _ => matched_second(a, f0, fs, high_pass),
    };
    let t_zero = match (zero_decay_analog(a, w0), zero_decay_digital(&v)) {
        (Some(analog), Some(digital)) => {
            let rho = digital / analog;
            ((ZERO_BLEND_FROM - rho) / (ZERO_BLEND_FROM - ZERO_BLEND_TO)).clamp(0.0, 1.0)
        }
        _ => 0.0,
    };
    let t_fit = if matches!(a.kind, Kind::Matched) && !first {
        let err = structure_error_db(a, &v, f0, fs);
        ((err - FIT_BLEND_FROM_DB) / (FIT_BLEND_TO_DB - FIT_BLEND_FROM_DB)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let t = t_freq
        .max((-margin / MARGIN_BLEND).clamp(0.0, 1.0))
        .max(t_zero)
        .max(t_fit);
    if t <= 0.0 {
        return v;
    }
    let w = warped(a, f0, fs);
    if t >= 1.0 {
        return w;
    }
    // Linear blend of the coefficients. Stable denominators form a convex
    // set (the stability triangle) and so do min-phase numerators with
    // b0 > 0, so the blend keeps both; `c·[1, −2, 1]` stays in that form.
    // A first-order high-pass (a two-pole biquad, `first_order`) keeps its
    // DC null `b0 + b1 + b2 = 0` the same way.
    blend(t, &w, &v, high_pass, first && a.num == [0.0, 1.0, 0.0])
}

/// `t·w + (1 − t)·v`, coefficient by coefficient, keeping a high-pass's
/// `c·[1, −2, 1]` and a first-order high-pass's DC null exact.
fn blend(t: f64, w: &Biquad, v: &Biquad, high_pass: bool, first_high_pass: bool) -> Biquad {
    let mix = |x: f64, y: f64| t * x + (1.0 - t) * y;
    let b0 = mix(w.b0, v.b0);
    let (b1, b2) = if high_pass {
        (-2.0 * b0, b0)
    } else if first_high_pass {
        // Both numerators vanish at z = 1; keep that null exact.
        let b1 = mix(w.b1, v.b1);
        (b1, -(b0 + b1))
    } else {
        (mix(w.b1, v.b1), mix(w.b2, v.b2))
    };
    Biquad {
        b0,
        b1,
        b2,
        a1: mix(w.a1, v.a1),
        a2: mix(w.a2, v.a2),
    }
}

fn ratio(n: f64, d: f64) -> f64 {
    if n != 0.0 && d != 0.0 { n / d } else { 0.0 }
}

// The 12 dB/oct Bell.
// Its biquad, identified from the impulses of all 17 one-biquad Bell
// renders (1–18 kHz, Q 0.025–40, −30…+30 dB), is a free biquad whose |H|²
// equals the analog section at DC, at f0·(1 − s), at f0·(1 − s'/20) and at
// f0, and whose Nyquist gain equals the analog's at 0.45·fs. `s = 1/Q` (the
// bandwidth over f0) clamped to [BELL_SPAN_MIN, BELL_SPAN_MAX], `s'` the same
// with BELL_NEAR_SPAN_MIN. Reproduces every render's coefficients within
// 2e-6 (`tests/bell_rule.rs`).

/// Upper clamp of the far point's offset `s` (x1 = 1 − s ≥ 0.2). VERIFIED:
/// Q 0.025 / 0.5 / 1 all put it at 0.2000·f0 (fits 0.199999–0.200033 at
/// 5–18 kHz).
const BELL_SPAN_MAX: f64 = 0.8;
const _: () = assert!(BELL_SPAN_MAX > 0.7999 && BELL_SPAN_MAX < 0.8001);
/// Lower clamp of `s` (x1 = 1 − s ≤ 0.9). FITTED on the two 1 kHz renders
/// with Q ≥ 10 (`-plus12-q10`, `-plus30-q40`: 0.9014 / 0.9013, against
/// 0.7508 for Q 4 whose 10 kHz render gives 0.75002 exactly).
const BELL_SPAN_MIN: f64 = 0.1;
const _: () = assert!(BELL_SPAN_MIN > 0.0999 && BELL_SPAN_MIN < 0.1001);
/// Lower clamp of `s'` (x2 = 1 − s'/20 ≤ 0.99375). FITTED on the same two
/// renders: with x1 = 0.9 the near point fits 0.99383 / 0.99372, where
/// `s/20` would give 0.995 (5–100 × worse residual).
const BELL_NEAR_SPAN_MIN: f64 = 0.125;
const _: () = assert!(BELL_NEAR_SPAN_MIN > 0.1249 && BELL_NEAR_SPAN_MIN < 0.1251);
/// The near point sits `s'/20` below f0. VERIFIED: 0.960001 (Q ≤ 1, 5–18 kHz)
/// and 0.987485 (Q 4, 10 kHz).
const BELL_NEAR_DIVISOR: f64 = 20.0;
const _: () = assert!(BELL_NEAR_DIVISOR > 19.99 && BELL_NEAR_DIVISOR < 20.01);
/// Nyquist gain = the analog's at this fraction of fs. VERIFIED: 0.450000·fs
/// on every render, 1–18 kHz.
const BELL_NYQUIST_AT: f64 = 0.45;
const _: () = assert!(BELL_NYQUIST_AT > 0.4499 && BELL_NYQUIST_AT < 0.4501);
/// Above the renders (INFERRED; the 18 kHz render is 0.375·fs), as fractions
/// of Nyquist: from `BELL_RAMP_FROM` to `BELL_RAMP_TO` the Nyquist reference
/// moves from `BELL_NYQUIST_AT` to fs/2 (the analog's own Nyquist gain; with
/// 0.45·fs the rule stops being realisable from 0.434·fs at high Q and
/// gain, with fs/2 it holds up to Nyquist), and from `BELL_FALLBACK_FROM` to
/// `BELL_FALLBACK_TO` the section blends into [`warped`] (the rule's match
/// points leave the band at Nyquist). Both changes are continuous in f0.
const BELL_RAMP_FROM: f64 = 0.76;
const BELL_RAMP_TO: f64 = 0.86;
const BELL_FALLBACK_FROM: f64 = 0.94;
const BELL_FALLBACK_TO: f64 = 0.99;
const _: () = assert!(BELL_RAMP_FROM >= 0.75 && BELL_RAMP_FROM < BELL_RAMP_TO);
const _: () = assert!(BELL_RAMP_TO < 0.868 && BELL_RAMP_TO < BELL_FALLBACK_FROM);
const _: () = assert!(BELL_FALLBACK_FROM < BELL_FALLBACK_TO && BELL_FALLBACK_TO < 1.0);

/// The 12 dB/oct Bell section (`Kind::Bell`): [`bell_rule`], with the
/// handover above the renders described at `BELL_RAMP_FROM`.
fn bell(a: &Analog, f0: f64, fs: f64) -> Biquad {
    if a.num == a.den {
        return Biquad::IDENTITY;
    }
    let wc = 2.0 * f0 / fs;
    let ramp = ((wc - BELL_RAMP_FROM) / (BELL_RAMP_TO - BELL_RAMP_FROM)).clamp(0.0, 1.0);
    let nyquist_at = BELL_NYQUIST_AT + ramp * (0.5 - BELL_NYQUIST_AT);
    let t = ((wc - BELL_FALLBACK_FROM) / (BELL_FALLBACK_TO - BELL_FALLBACK_FROM)).clamp(0.0, 1.0);
    let rule = if t < 1.0 {
        bell_rule(a, f0, fs, nyquist_at)
    } else {
        None
    };
    let Some(v) = rule else {
        return warped(a, f0, fs);
    };
    if t <= 0.0 {
        return v;
    }
    blend(t, &warped(a, f0, fs), &v, false, false)
}

/// The 12 dB/oct Bell rule (see the constants above). Solved in the
/// variable `X = φ1/φ1(w0)` (`φ1 = sin²(w/2)`), which keeps the system as
/// well scaled as the analog's at any f0, with `N = T0·D + E` so a near-0 dB
/// section loses no digits to `N − D`. `nyquist_at`: the Nyquist reference as
/// a fraction of fs. `None` if a factor is not strictly inside the circle.
fn bell_rule(a: &Analog, f0: f64, fs: f64, nyquist_at: f64) -> Option<Biquad> {
    let w0 = TAU * f0 / fs;
    let p0 = (0.5 * w0).sin().powi(2);
    // n1·d1 = 1/qa² for `(s² + s·A/qa + 1)/(s² + s/(A·qa) + 1)`; Q = √2·qa.
    let inv_q = (0.5 * a.num[1] * a.den[1]).sqrt();
    let span = inv_q.clamp(BELL_SPAN_MIN, BELL_SPAN_MAX);
    let near = inv_q.clamp(BELL_NEAR_SPAN_MIN, BELL_SPAN_MAX) / BELL_NEAR_DIVISOR;
    let t0 = a.magnitude_sq(0.0);
    // Rows over (e1, e2, d1, d2): E(X) = τ·D(X) at each point, divided by X;
    // D = 1 + d1·X + d2·X², E = e1·X + e2·X², τ = |H|² − T0.
    let mut m = [[0.0; 5]; 4];
    for (row, x) in m.iter_mut().zip([1.0 - span, 1.0 - near, 1.0]) {
        let big_x = (0.5 * w0 * x).sin().powi(2) / p0;
        let tau = excess(a, x);
        *row = [1.0, big_x, -tau, -tau * big_x, tau / big_x];
    }
    // At Nyquist X = 1/p0; the row is multiplied by p0².
    let tau = excess(a, nyquist_at * fs / f0);
    m[3] = [p0, 1.0, -tau * p0, -tau, tau * p0 * p0];
    let [e1, e2, d1, d2] = solve4(m)?;
    let p2 = p0 * p0;
    let num = factor_power(t0, (t0 * d1 + e1) / p0, (t0 * d2 + e2) / p2)?;
    let den = factor_power(1.0, d1 / p0, d2 / p2)?;
    let v = normalise(num, den);
    let inside = |c1: f64, c2: f64| c2.abs() < 1.0 && c1.abs() < 1.0 + c2;
    let finite = [v.b0, v.b1, v.b2, v.a1, v.a2].iter().all(|c| c.is_finite());
    (finite && inside(v.a1, v.a2) && inside(v.b1 / v.b0, v.b2 / v.b0)).then_some(v)
}

/// `|H(jx)|² − T0` of a second-order section, without the cancellation of
/// its two terms (exact for a Bell section, whose difference is `(n1² −
/// d1²)·x²`).
fn excess(a: &Analog, x: f64) -> f64 {
    let [n0, n1, n2] = a.num;
    let [d0, d1, d2] = a.den;
    let t0 = a.magnitude_sq(0.0);
    let x2 = x * x;
    let diff = (n1 * n1 - 2.0 * n0 * n2 - t0 * (d1 * d1 - 2.0 * d0 * d2)) * x2
        + (n0 * n0 - t0 * d0 * d0) * x2 * x2;
    diff / ((d2 - d0 * x2).powi(2) + d1 * d1 * x2)
}

/// Min-phase coefficients from `|P|² = c0 + c1·φ1 + c2·φ1²` (the power basis
/// of [`factor`]'s φ form: `B0 = c0`, `B1 = c0 + c1 + c2`, `B2 = −c2/4`).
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

/// Lower interior match point of a first-order section, as a fraction of fs.
/// FITTED: free fits of this point to the three renders give 0.0439 /
/// 0.0437 / 0.0444·fs (`curve-lc-8k-6-q1`, the first-order section of
/// `curve-lc-6k-18-q1`, `curve-hs-5k-plus6-slope6`); a tenth of
/// [`FIRST_ORDER_HIGH`] reproduces all of them and `curve-lc-80-slope6` /
/// `curve-ls-200-plus6-slope6` within 3e-5 dB of the raw impulse FFT
/// That fs, not a fixed Hz value, sets it is
/// INFERRED (every render is at 48 kHz).
// First-order cut and shelf sections.
const FIRST_ORDER_LOW: f64 = 0.045;
const _: () = assert!(FIRST_ORDER_LOW > 0.0437 && FIRST_ORDER_LOW < 0.0454);
/// Upper interior match point of a first-order section, as a fraction of fs.
/// VERIFIED: free fits give 0.450001 / 0.450002 / 0.450001·fs on the same
/// three renders.
const FIRST_ORDER_HIGH: f64 = 0.45;
const _: () = assert!(FIRST_ORDER_HIGH > 0.4499 && FIRST_ORDER_HIGH < 0.4501);

/// First-order analog section as a free biquad:
/// every first-order cut and shelf section is realised with two poles
/// (`curve-lc-8k-6-q1`: a real pole at 0.350194 plus a pole–zero pair at
/// −0.5960 / −0.5857 next to Nyquist). |H|² equals the analog section at DC
/// in value and in curvature (for a high-pass: the exact stopband
/// asymptote, so the DC zero is exact), at [`FIRST_ORDER_LOW`]·fs,
/// [`FIRST_ORDER_HIGH`]·fs and Nyquist. In the φ form (`|H|² = ΣBᵢφᵢ / ΣAᵢφᵢ`,
/// `A0 = 1`) that is `B0 = T0` and four linear equations, solved for
/// `(E1, E2, A1, A2)` with `Bᵢ = T0·Aᵢ + Eᵢ` and the targets as `T − T0`, so a
/// near-unity section (a shelf near 0 dB) keeps its digits and tends to a
/// limit (in `(B1, B2, A1, A2)` the solve was singular at 0 dB and
/// its pole pair jumped by up to 0.59 between 2e-6 dB steps). A unity
/// section is the identity. `None` where the solve has no stable real
/// factorisation (the caller keeps [`matched_first`]).
fn first_order(a: &Analog, f0: f64, fs: f64) -> Option<Biquad> {
    if a.num == a.den {
        return Some(Biquad::IDENTITY);
    }
    let [_, n1, n2] = a.num;
    let [_, d1, d2] = a.den;
    let w0 = TAU * f0 / fs;
    let t0 = (n2 * n2) / (d2 * d2);
    // T(x) − T0 = k·x²/(d2² + d1²·x²), k = (n1·d2 − n2·d1)(n1·d2 + n2·d1)/d2².
    let k = (n1 * d2 - n2 * d1) * (n1 * d2 + n2 * d1) / (d2 * d2);
    let excess = |w: f64| {
        let x2 = (w / w0).powi(2);
        k * x2 / (d2 * d2 + d1 * d1 * x2)
    };
    // T(w) ≈ T0 + T2·w² near DC.
    let t2 = k / (d2 * d2 * w0 * w0);
    // Rows over (E1, E2, A1, A2) with right-hand sides; B0 = T0, A0 = 1.
    // Curvature: N, D = B0 + (B1 − B0 + 4·B2)·φ1, A0 + (A1 − A0 + 4·A2)·φ1
    // to first order in φ1 = w²/4, so (B1 + 4·B2) − T0·(A1 + 4·A2) = E1 +
    // 4·E2 = 4·T2.
    let mut m = [[0.0; 5]; 4];
    m[0] = [1.0, 4.0, 0.0, 0.0, 4.0 * t2];
    for (row, frac) in m[1..3].iter_mut().zip([FIRST_ORDER_LOW, FIRST_ORDER_HIGH]) {
        let w = TAU * frac;
        let p1 = (0.5 * w).sin().powi(2);
        let (p0, tau) = (1.0 - p1, excess(w));
        let p2 = 4.0 * p0 * p1;
        *row = [p1, p2, -tau * p1, -tau * p2, p0 * tau];
    }
    m[3] = [1.0, 0.0, -excess(PI), 0.0, 0.0];
    let [e1, e2, big_a1, big_a2] = solve4(m)?;
    let (big_b1, big_b2) = (t0 * big_a1 + e1, t0 * big_a2 + e2);
    // A real factorisation of the denominator needs A1 > 0 and A2 ≥ −W².
    let w = 0.5 * (1.0 + big_a1.max(0.0).sqrt());
    if !(big_a1 > 0.0 && big_a2 >= -w * w) {
        return None;
    }
    let mut v = normalise(factor([t0, big_b1, big_b2]), factor([1.0, big_a1, big_a2]));
    if n2 == 0.0 {
        // High-pass: B0 = 0 exactly; keep the DC null exact after rounding.
        v.b2 = -(v.b0 + v.b1);
    }
    let stable = v.a2.abs() < 1.0 && v.a1.abs() < 1.0 + v.a2;
    let finite = [v.b0, v.b1, v.b2, v.a1, v.a2].iter().all(|c| c.is_finite());
    (stable && finite).then_some(v)
}

/// Gaussian elimination with partial pivoting on a 4×4 system (augmented
/// column last); `None` if singular.
fn solve4(mut m: [[f64; 5]; 4]) -> Option<[f64; 4]> {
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

/// First order: exact pole, numerator matched at DC and Nyquist (the
/// fallback of [`first_order`]).
fn matched_first(a: &Analog, f0: f64, fs: f64) -> Biquad {
    let p = (-TAU * f0 / fs * a.den[2] / a.den[1]).exp();
    let dc = a.magnitude_sq(0.0).sqrt() * (1.0 - p);
    let ny = a.magnitude_sq(0.5 * fs / f0).sqrt() * (1.0 + p);
    Biquad {
        b0: 0.5 * (dc + ny),
        b1: 0.5 * (dc - ny),
        b2: 0.0,
        a1: -p,
        a2: 0.0,
    }
}

/// Second order; also returns the zero solve's margin `(w² + B2)/w²`.
fn matched_second(a: &Analog, f0: f64, fs: f64, high_pass: bool) -> (Biquad, f64) {
    let fm = f0.min(MAX_REF_FRACTION * fs);
    if high_pass {
        // The fallback also keeps the asymptote and the Nyquist value; it is
        // not reached for any Low Cut section (`tests::low_cut_high_pass_solve_holds`).
        return match high_pass_section(a, f0, fs, fm) {
            Some(v) => (v, 1.0),
            None => (warped(a, f0, fs), -1.0),
        };
    }
    let (a1, a2) = poles(a, f0, fs);
    // |D|² at DC, Nyquist and the match point from the pole factors: the φ
    // sum `A0·φ0 + A1·φ1 + A2·φ2` cancels O(16) terms to O(wn⁴) and loses
    // every digit for sections far below 10 Hz (wide high-order Band Pass).
    let (big_a0, big_a1) = (den_mag_sq(a, f0, fs, 0.0), den_mag_sq(a, f0, fs, PI));
    let phi1 = (PI * fm / fs).sin().powi(2);
    let phi0 = 1.0 - phi1;
    let phi2 = 4.0 * phi0 * phi1;
    let den = den_mag_sq(a, f0, fs, TAU * fm / fs);
    let target = a.magnitude_sq(fm / f0) * den;
    let b_0 = a.magnitude_sq(0.0) * big_a0;
    let b_1 = a.magnitude_sq(0.5 * fs / f0) * big_a1;
    let b_2 = (target - b_0 * phi0 - b_1 * phi1) / phi2;
    let w = 0.5 * (b_0.sqrt() + b_1.sqrt());
    let margin = if w > 0.0 {
        (w * w + b_2) / (w * w)
    } else {
        -1.0
    };
    let [b0, b1, b2] = factor([b_0, b_1, b_2]);
    (Biquad { b0, b1, b2, a1, a2 }, margin)
}

/// Second-order high-pass `c·(1 − z⁻¹)²/(1 + a1·z⁻¹ + a2·z⁻²)`: the
/// analog section's stopband asymptote (`|H| → k·x²`, `k = n0/d2`, so
/// `c = k·S/w0²` with `S = 1 + a1 + a2`), and |H| equal to the analog at
/// `fm` and again at the analog peak `x² = 2·d2²/(2·d0·d2 − d1²)`, or at
/// Nyquist where the section has no peak (Q ≤ 1/√2) or it lies above
/// Nyquist. The three batch-2 Low Cut renders fit it (they equal the analog at
/// fs/2 for Q 0.707 and 0.3, and sits +0.634 dB above it for Q 2 @ 10 kHz,
/// where the peak is the second point). Matching at Nyquist regardless
/// (the first rev of this task) detuned resonant sections by −3 % at fs/6.
///
/// Closed form. With `T = 1 − a1 + a2`, `|D|² = S²·φ0 + T²·φ1 − 16·a2·φ0·φ1`
/// and `|N|² = 16·c²·φ1²`, so each match point is a linear equation in
/// `(S², T², −4·a2)`, `(1 − 4·m, −1, −4·φ0)` after dividing by `h²·φ1`, with
/// `m = 1/(4·φ1) − 4·k²·φ1/(w0⁴·h²)`. Two points fix the ratio
/// `S² : T² : −4·a2 = Δ : V : (m2 − m1)` (their cross product), `Δ = φ1(w2) −
/// φ1(w1)`, `V = Δ·(1 − 4·m1) + 4·φ0(w1)·(m1 − m2)`. `a2 = (S + T)/2 − 1`
/// with `S = μ·√Δ`, `T = μ·√V` is `(m1 − m2)·μ² − 2·(√Δ + √V)·μ + 4 = 0`;
/// the root `μ = 4/(√Δ + √V + √disc)` has `S, T > 0` and `|a2| < 1` (the other
/// has `a2 ≥ 1`), so the poles are stable whenever `V > 0` and `disc ≥ 0`.
/// `Δ` is a product of sines and `disc = B² − 4·(m1 − m2)` is written without
/// the cancellation of its two terms: for a sharp resonance at a low f0 the
/// two points sit close together and `a2` close to 1 (12 dB/oct at Q 40 and
/// 10 Hz, 192 kHz: still 2e-8 dB at f0). `None` (the caller's fallback) is
/// not reached for any Low Cut section (`tests::low_cut_high_pass_solve_holds`).
fn high_pass_section(a: &Analog, f0: f64, fs: f64, fm: f64) -> Option<Biquad> {
    let [d0, d1, d2] = a.den;
    let w0 = TAU * f0 / fs;
    let k = a.num[0] / d2;
    let rise = 2.0 * d0 * d2 - d1 * d1;
    let x_nyquist = 0.5 * fs / f0;
    let x2 = if rise > 0.0 {
        (2.0 * d2 * d2 / rise).sqrt().min(x_nyquist)
    } else {
        x_nyquist
    };
    let (w1, w2) = (TAU * fm / fs, w0 * x2);
    let phi = |w: f64| (0.5 * w).sin().powi(2);
    let (p1, p2) = (phi(w1), phi(w2));
    let m = |p: f64, x: f64| 0.25 / p - 4.0 * k * k * p / (w0.powi(4) * a.magnitude_sq(x));
    let m1 = m(p1, fm / f0);
    let dm = m1 - m(p2, x2);
    let delta = (0.5 * (w2 - w1)).sin() * (0.5 * (w2 + w1)).sin();
    let v = delta * (1.0 - 4.0 * m1) + 4.0 * (1.0 - p1) * dm;
    let disc = 2.0 * delta * (1.0 - 2.0 * m1) - 4.0 * p1 * dm + 2.0 * (delta * v).sqrt();
    if !(delta > 0.0 && v > 0.0 && disc >= 0.0) {
        return None;
    }
    let mu = 4.0 / (delta.sqrt() + v.sqrt() + disc.sqrt());
    let s = mu * delta.sqrt();
    let a2 = 0.25 * mu * mu * dm;
    let a1 = s - 1.0 - a2;
    let c = k * s / (w0 * w0);
    (c.is_finite() && c > 0.0 && a2.abs() < 1.0).then_some(Biquad {
        b0: c,
        b1: -2.0 * c,
        b2: c,
        a1,
        a2,
    })
}

/// Impulse-invariant poles (`z = e^{sT}`) of a second-order section: `(a1, a2)`.
fn poles(a: &Analog, f0: f64, fs: f64) -> (f64, f64) {
    let wn = TAU * f0 / fs * (a.den[2] / a.den[0]).sqrt();
    let zeta = a.den[1] / (2.0 * (a.den[0] * a.den[2]).sqrt());
    let r = (-zeta * wn).exp();
    let a1 = if zeta <= 1.0 {
        -2.0 * r * ((1.0 - zeta * zeta).sqrt() * wn).cos()
    } else {
        -2.0 * r * ((zeta * zeta - 1.0).sqrt() * wn).cosh()
    };
    (a1, r * r)
}

/// Notch: zeros exactly on the unit circle at the analog zero frequency
/// (`[1, −2·cos wz, 1]`, a true null at any Q); the denominator is solved in
/// the φ form so that |H| equals the analog at DC, at the section's lower
/// −3 dB edge `wn·(√(1 + 1/4q²) − 1/2q)` and at Nyquist (so the display's
/// fs/2 join to the analog holds, rev 2 item 2). Where that solve has no
/// stable factorisation, [`warped`] (exact at DC and Nyquist, null at f0).
/// The first version matched the gain at DC with impulse-invariant poles
/// (0.0018 dB on curve-notch-3k-q1, but up to 4.9 dB off the analog at fs/2).
/// Reached only below `BLEND_TO` of Nyquist, so `wz < π`.
/// The DC/f0/Nyquist zero solve misses curve-notch-3k-q1 by 6.3 dB beside
/// the null.
fn notch(a: &Analog, f0: f64, fs: f64) -> Biquad {
    let wz = TAU * f0 / fs * (a.num[2] / a.num[0]).sqrt();
    let phi_z = (0.5 * wz).sin().powi(2);
    // |1 − 2·cos wz·z⁻¹ + z⁻²|² = 16·(φz − φ1)².
    let n_sq = |phi1: f64| 16.0 * (phi_z - phi1).powi(2);
    let big_a0 = n_sq(0.0) / a.magnitude_sq(0.0);
    let big_a1 = n_sq(1.0) / a.magnitude_sq(0.5 * fs / f0);
    let wn = (a.den[2] / a.den[0]).sqrt();
    let q = wn * a.den[0] / a.den[1];
    let edge = f0 * wn * ((1.0 + 0.25 / (q * q)).sqrt() - 0.5 / q);
    let fm = edge.clamp(1e-4 * fs, MAX_REF_FRACTION * fs);
    let phi1 = (PI * fm / fs).sin().powi(2);
    let phi0 = 1.0 - phi1;
    let big_a2 = (n_sq(phi1) / a.magnitude_sq(fm / f0) - big_a0 * phi0 - big_a1 * phi1)
        / (4.0 * phi0 * phi1);
    let w = 0.5 * (big_a0.sqrt() + big_a1.sqrt());
    let b1 = -2.0 * wz.cos();
    let margin = (w * w + big_a2) / (w * w);
    if margin > 0.0 {
        // Pole radius² = (1 − √m)/(1 + √m): keep it unless it sits closer to
        // the circle than half the analog poles' decay (rev 2 blocker rule).
        let decay = -0.5 * ((1.0 - margin.sqrt()) / (1.0 + margin.sqrt())).ln();
        let analog = TAU * f0 / fs * a.den[1] / (2.0 * a.den[0]);
        if decay >= 0.5 * analog {
            let [d0, d1, d2] = factor([big_a0, big_a1, big_a2]);
            return normalise([1.0, b1, 1.0], [d0, d1, d2]);
        }
    }
    // No stable factorisation: the fallback, also exact at DC and Nyquist,
    // with its null at the anchor f0.
    warped(a, f0, fs)
}

/// |digital − analog| (dB) of section `v` at the analog section's zero
/// frequency, if it has one below `MAX_REF_FRACTION·fs` (else 0). (B)
/// matches DC, f0 and Nyquist only; a resonant shelf's dip sits at f0/r,
/// where it can miss by 10 dB (Tilt Shelf +18 dB, Q 10, 4 kHz: 9.7 dB at
/// 1.45 kHz) with a zero radius that looks right.
fn structure_error_db(a: &Analog, v: &Biquad, f0: f64, fs: f64) -> f64 {
    let f = f0 * ratio(a.num[2], a.num[0]).sqrt();
    if f <= 0.0 || f >= MAX_REF_FRACTION * fs {
        return 0.0;
    }
    (10.0 * (v.magnitude_sq(TAU * f / fs) / a.magnitude_sq(f / f0)).log10()).abs()
}

/// Decay per sample `σ·w0` of the analog section's slower zero (the one
/// nearest the jω axis); `None` without two finite zeros in the left half
/// plane (low-pass, high-pass, first-order and all-pass sections).
fn zero_decay_analog(a: &Analog, w0: f64) -> Option<f64> {
    let [n0, n1, n2] = a.num;
    if n0 <= 0.0 || n1 <= 0.0 || n2 <= 0.0 {
        return None;
    }
    let disc = n1 * n1 - 4.0 * n0 * n2;
    let sigma = if disc < 0.0 {
        n1 / (2.0 * n0)
    } else {
        // The slower real root, written without cancellation.
        2.0 * n2 / (n1 + disc.sqrt())
    };
    Some(sigma * w0)
}

/// Decay per sample `−ln r` of the digital section's zero nearest the unit
/// circle (≤ 0 on or outside it); `None` for a first-order or zero-free
/// numerator.
fn zero_decay_digital(b: &Biquad) -> Option<f64> {
    if b.b2 == 0.0 || b.b0 == 0.0 {
        return None;
    }
    let disc = b.b1 * b.b1 - 4.0 * b.b0 * b.b2;
    if disc < 0.0 {
        return Some(-0.5 * (b.b2 / b.b0).ln());
    }
    let r = (b.b1.abs() + disc.sqrt()) / (2.0 * b.b0.abs());
    Some(-r.ln())
}

/// `|D(e^{jw})|²` of the impulse-invariant poles of a second-order section,
/// from the pole factors `(1 − p)² + 4p·sin²((w ∓ θ)/2)` (no cancellation
/// when the poles sit near z = 1).
fn den_mag_sq(a: &Analog, f0: f64, fs: f64, w: f64) -> f64 {
    let wn = TAU * f0 / fs * (a.den[2] / a.den[0]).sqrt();
    let zeta = a.den[1] / (2.0 * (a.den[0] * a.den[2]).sqrt());
    let factor = |sigma: f64, theta: f64| {
        let r = (-sigma).exp();
        (-sigma).exp_m1().powi(2) + 4.0 * r * (0.5 * (w - theta)).sin().powi(2)
    };
    if zeta <= 1.0 {
        let theta = wn * (1.0 - zeta * zeta).sqrt();
        factor(zeta * wn, theta) * factor(zeta * wn, -theta)
    } else {
        let d = (zeta * zeta - 1.0).sqrt();
        factor((zeta - d) * wn, 0.0) * factor((zeta + d) * wn, 0.0)
    }
}

/// Even Tilt step: first order, |H| equal to the analog at DC, at the
/// step's centre `√(zero·pole)` (clamped to `MAX_REF_FRACTION·fs`) and at
/// Nyquist, with a free pole: `((1 − a1)/(1 + a1))² = φ0·(H0 − Hc)/(φ1·(Hc − HN))`.
/// The ratio is positive for every monotonic step, so the pole is real and
/// inside the unit circle wherever the step sits, above Nyquist included.
/// `matched_first`'s exact pole misses curve-flattilt-1k-plus6 by 0.28 dB
/// at 13 kHz.
fn tilt_step(a: &Analog, f0: f64, fs: f64) -> Biquad {
    let centre = f0 * (a.num[2] / a.num[1] * a.den[2] / a.den[1]).sqrt();
    let fc = centre.min(MAX_REF_FRACTION * fs);
    let h0 = a.magnitude_sq(0.0);
    let hc = a.magnitude_sq(fc / f0);
    let hn = a.magnitude_sq(0.5 * fs / f0);
    let phi1 = (PI * fc / fs).sin().powi(2);
    let t = ((1.0 - phi1) * (h0 - hc) / (phi1 * (hc - hn))).sqrt();
    if !(t.is_finite() && t > 0.0) {
        return matched_first(a, f0, fs);
    }
    let a1 = (1.0 - t) / (1.0 + t);
    let (s0, s1) = (h0.sqrt() * (1.0 + a1), hn.sqrt() * (1.0 - a1));
    Biquad {
        b0: 0.5 * (s0 + s1),
        b1: 0.5 * (s0 - s1),
        b2: 0.0,
        a1,
        a2: 0.0,
    }
}

/// Warped fallback (INFERRED): the analog magnitude through the frequency
/// map `Ω² = φ1/(c·φ1 + d)` (Ω normalised to f0), exact at DC and at
/// Nyquist, and either exact at the anchor `min(f0, MAX_REF_FRACTION·fs)`
/// (a bell, shelf or low-pass keeps its centre and level there) or, for
/// high-pass sections, exact in slope at DC (so the stopband keeps the
/// analog asymptote, rev2 B1). A degree-1 rational map in `φ1` keeps
/// `|H|²` a ratio of quadratics in `φ1`, both positive on `0..=1`, so a
/// min-phase real factorisation always exists: stable for every f0,
/// including above Nyquist.
pub fn warped(a: &Analog, f0: f64, fs: f64) -> Biquad {
    let inv_xn2 = (2.0 * f0 / fs).powi(2);
    let high_pass = a.num == [1.0, 0.0, 0.0] || (a.den[0] == 0.0 && a.num == [0.0, 1.0, 0.0]);
    // Anchor as a fraction r of fs; r = 0 is the DC-slope limit of
    // `sa·(f0/fa)²` = `(sin(π·r)/r)²·(f0/fs)²` → `π²·(f0/fs)²`.
    let r = if high_pass {
        0.0
    } else {
        (f0 / fs).min(MAX_REF_FRACTION)
    };
    let sa = (PI * r).sin().powi(2);
    let sinc = if r > 0.0 { (PI * r).sin() / r } else { PI };
    let d = (sinc * sinc * (f0 / fs).powi(2) - sa * inv_xn2) / (1.0 - sa);
    let c = inv_xn2 - d;
    let first = a.den[0] == 0.0;
    // |p(jΩ)|²·(c·φ1 + d)^order as a polynomial in φ1, in the φ basis.
    let poly = |p: [f64; 3]| {
        if first {
            let (q0, q1) = (p[2] * p[2] * d, p[1] * p[1] + p[2] * p[2] * c);
            return [q0, q0 + q1, 0.0];
        }
        let (k2, k1, k0) = (p[0] * p[0], p[1] * p[1] - 2.0 * p[0] * p[2], p[2] * p[2]);
        let (q0, q1, q2) = (
            k0 * d * d,
            k1 * d + 2.0 * k0 * c * d,
            k2 + k1 * c + k0 * c * c,
        );
        [q0, q0 + q1 + q2, -0.25 * q2]
    };
    let num_sq = poly(a.num);
    let num = if a.num == [1.0, 0.0, 0.0] {
        hp(num_sq[1])
    } else {
        factor(num_sq)
    };
    normalise(num, factor(poly(a.den)))
}

/// Min-phase coefficients from `(B0, B1, B2)` (the paper's factorisation).
/// An unrealisable `B2 < −w²` is clamped to `−w²` (zeros on the unit
/// circle), never outside it.
fn factor(v: [f64; 3]) -> [f64; 3] {
    let (s0, s1) = (v[0].max(0.0).sqrt(), v[1].max(0.0).sqrt());
    let w = 0.5 * (s0 + s1);
    let v2 = v[2].max(-w * w);
    let c0 = 0.5 * (w + (w * w + v2).sqrt());
    [c0, 0.5 * (s0 - s1), -v2 / (4.0 * c0)]
}

/// High-pass numerator `c·[1, −2, 1]` from `B1 = 16·c²`: an exact DC null.
fn hp(b1: f64) -> [f64; 3] {
    let c = 0.25 * b1.max(0.0).sqrt();
    [c, -2.0 * c, c]
}

fn normalise(b: [f64; 3], a: [f64; 3]) -> Biquad {
    Biquad {
        b0: b[0] / a[0],
        b1: b[1] / a[0],
        b2: b[2] / a[0],
        a1: a[1] / a[0],
        a2: a[2] / a[0],
    }
}
