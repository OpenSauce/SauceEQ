//! Analog section → digital biquad: (A) bilinear, (B) magnitude-matched.

use super::Biquad;
use super::prototype::{Analog, Kind};
use super::rule::{
    self,
    Condition::{NyquistFrom, Secant, Value},
    solve4,
};
use std::f64::consts::{PI, SQRT_2, TAU};

/// Highest frequency, as a fraction of `fs`, used as a prewarp or match
/// point, and the anchor of the [`warped`] fallback. The overlays reach
/// 10 kHz at 48 kHz (0.21·fs); above that the clamp is INFERRED
const MAX_REF_FRACTION: f64 = 0.45;

/// High-f0 strategy (INFERRED until 44.1 kHz renders exist). A section's frequency
/// is the higher of its pole and zero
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

/// `structure_error_db` returns 0 without its `log10` when the magnitude
/// ratio is within this of 1: there the error is
/// at most 10·|log10(0.99)| = 0.0436 dB, below `FIT_BLEND_FROM_DB`, so the
/// section's `t_fit` is +0.0 either way. NaN and ±inf fail the check.
const FIT_SKIP_RATIO: f64 = 0.01;
const _: () = assert!(FIT_BLEND_FROM_DB > 0.044 && FIT_SKIP_RATIO == 0.01);

/// The terms of one design call that depend on its `f0` and `fs` alone:
/// computed once per call, each by the expression its users wrote, in their order, so a
/// section reads the same bits it used to compute itself. `w0` is also the left-to-right
/// prefix `TAU * f0 / fs` of `poles`' and `den_mag_sq`'s `wn`.
#[derive(Clone, Copy, Debug)]
pub struct Rate {
    pub f0: f64,
    pub fs: f64,
    /// `TAU * f0 / fs` (`matched`; the prefix of `wn`).
    w0: f64,
    /// `MAX_REF_FRACTION * fs` (`matched_second`'s `fm`, `structure_error_db`).
    ref_hz: f64,
    /// `f0.min(MAX_REF_FRACTION * fs)` (`matched_second`).
    fm: f64,
    /// `(PI * fm / fs).sin().powi(2)`, `1.0 - phi1`, `4.0 * phi0 * phi1` (`matched_second`).
    phi1: f64,
    phi0: f64,
    phi2: f64,
    /// `TAU * fm / fs`, `fm / f0`, `0.5 * fs / f0` (`matched_second`).
    wm: f64,
    xm: f64,
    x_nyquist: f64,
}

impl Rate {
    pub fn new(f0: f64, fs: f64) -> Rate {
        let ref_hz = MAX_REF_FRACTION * fs;
        let fm = f0.min(ref_hz);
        let phi1 = (PI * fm / fs).sin().powi(2);
        let phi0 = 1.0 - phi1;
        Rate {
            f0,
            fs,
            w0: TAU * f0 / fs,
            ref_hz,
            fm,
            phi1,
            phi0,
            phi2: 4.0 * phi0 * phi1,
            wm: TAU * fm / fs,
            xm: fm / f0,
            x_nyquist: 0.5 * fs / f0,
        }
    }
}

/// `Biquad::magnitude_sq`'s sines and cosines at the last `w` it saw, by `w`'s bits: the
/// sections of one design call that read their structure error at the same `w` (a shelf's,
/// whose zeros share one radius) compute them once.
#[derive(Clone, Copy, Debug, Default)]
pub struct Trig {
    /// `(w.to_bits(), w.sin_cos(), (2.0 * w).sin_cos())`.
    last: Option<(u64, SinCos, SinCos)>,
    /// The call's brickwall bilinear constant (`brickwall::prewarp`), once per design call.
    brickwall_k: Option<f64>,
}

type SinCos = (f64, f64);

impl Trig {
    /// `brickwall::prewarp(rate.f0, rate.fs)`, computed at the call's first brickwall section.
    pub(super) fn brickwall_k(&mut self, rate: &Rate) -> f64 {
        *self
            .brickwall_k
            .get_or_insert_with(|| super::brickwall::prewarp(rate.f0, rate.fs))
    }

    /// `v.magnitude_sq(w)`: its expressions, in its order, on the sines and cosines of `w` and
    /// `2.0 * w` (reused when `w` has the bits of the last call).
    fn magnitude_sq(&mut self, v: &Biquad, w: f64) -> f64 {
        let ((s1, c1), (s2, c2)) = match self.last {
            Some((bits, one, two)) if bits == w.to_bits() => (one, two),
            _ => {
                let (one, two) = (w.sin_cos(), (2.0 * w).sin_cos());
                self.last = Some((w.to_bits(), one, two));
                (one, two)
            }
        };
        let nr = v.b0 + v.b1 * c1 + v.b2 * c2;
        let ni = v.b1 * s1 + v.b2 * s2;
        let dr = 1.0 + v.a1 * c1 + v.a2 * c2;
        let di = v.a1 * s1 + v.a2 * s2;
        (nr * nr + ni * ni) / (dr * dr + di * di)
    }
}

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
/// `BLEND_FROM`); the result is stable and finite for every f0. `rate` holds
/// the call's `f0`, `fs` and their terms; `trig` carries sines between the
/// sections of one call.
pub fn matched(a: &Analog, rate: &Rate, trig: &mut Trig) -> Biquad {
    let (f0, fs) = (rate.f0, rate.fs);
    match a.kind {
        // Exact all-pass for every f0 (prewarp clamped at MAX_REF_FRACTION).
        Kind::AllPass => return bilinear(a, f0, fs),
        // Stable for every step position by construction (`tilt_step`).
        Kind::TiltStep => return tilt_step(a, f0, fs),
        // The 12 dB/oct rule, with its own handover to the fallback.
        Kind::Bell => return bell(a, f0, fs),
        Kind::BandPass => return band_pass(a, f0, fs),
        // Exactly elliptic for every f0 (its own prewarp clamp; `filter::digitise` routes it
        // before both designs).
        Kind::Brickwall => return super::brickwall::digitise(a, trig.brickwall_k(rate)),
        Kind::Matched | Kind::Notch => {}
    }
    let w0 = rate.w0;
    let first = a.den[0] == 0.0;
    // The high-pass family `[n0, n1, 0]` (n0 > 0: the in-between Low Cut's pair `[1, a, 0]`)
    // takes the high-pass solve with its second zero at `−n1/n0` (`high_pass_section`), so the
    // family is continuous into `[1, 0, 0]`, which keeps today's bits.
    let hp_family = !first && a.num[2] == 0.0 && a.num[0] > 0.0;
    // Section frequency as a fraction of Nyquist: the higher of its pole and
    // zero radii (geometric mean of the pair for a second-order section). A
    // second-order section's two roots are also the factors `wn` and
    // `structure_error_db` wrote identically (passed on).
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
        _ => matched_second(a, rate, pole, hp_family),
    };
    let t_zero = match (zero_decay_analog(a, w0), zero_decay_digital(&v)) {
        (Some(analog), Some(digital)) => {
            let rho = digital / analog;
            ((ZERO_BLEND_FROM - rho) / (ZERO_BLEND_FROM - ZERO_BLEND_TO)).clamp(0.0, 1.0)
        }
        _ => 0.0,
    };
    let t_fit = if matches!(a.kind, Kind::Matched) && !first {
        let err = structure_error_db(a, &v, rate, zero, trig);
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
    // DC null `b0 + b1 + b2 = 0` the same way, and so does the rest of the
    // high-pass family (`[n0, n1, 0]`, n0 > 0): `blend_forms`.
    blend_like_matched(t, &w, &v, a)
}

/// `t·w + (1 − t)·v`, coefficient by coefficient, keeping a high-pass's
/// `c·[1, −2, 1]` and a DC null (a first-order high-pass, the rest of the
/// high-pass family) exact.
fn blend(t: f64, w: &Biquad, v: &Biquad, high_pass: bool, dc_null: bool) -> Biquad {
    let mix = |x: f64, y: f64| t * x + (1.0 - t) * y;
    let b0 = mix(w.b0, v.b0);
    let (b1, b2) = if high_pass {
        (-2.0 * b0, b0)
    } else if dc_null {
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

/// `warped`'s anchor weight for the second-order high-pass family `[n0, n1, 0]` (n0 > 0): 0 at
/// the high-pass limit `[1, 0, 0]` (the DC-slope anchor, today's high-pass), rising with
/// `ν = (n1/n0)/√(d2/d0)` (the zero over the pole radius) as `3ν² − 2ν³` to 1 at the pole; 1
/// for every other section. No list entry has a second-order `[n0, n1, 0]` with n1 > 0, so the
/// fade can span ν 0 … 1: a narrow fade (ν 1e-3 … 1e-2) left a 10 dB per 0.02 dB/oct cliff at
/// 0.45·fs beside the even Low Cuts; without the fade the anchor jumps from 0 to f0/fs at the
/// step (1.46 dB at ν = 1e-9, f0 0.33·fs, Q 0.3: `tests::high_pass_family_limit_is_todays_section`).
fn anchor_weight(a: &Analog) -> f64 {
    if a.den[0] != 0.0 && a.num[2] == 0.0 && a.num[0] > 0.0 {
        let nu = a.num[1] / a.num[0] / (a.den[2] / a.den[0]).sqrt();
        let x = nu.clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    } else {
        1.0
    }
}

fn ratio(n: f64, d: f64) -> f64 {
    if n != 0.0 && d != 0.0 { n / d } else { 0.0 }
}

// The 12 dB/oct Bell.
// Its biquad, identified from the impulses of one-biquad Bell renders
// (1–21 kHz, Q 0.025–40, −30…+30 dB), is a free biquad whose |H|² equals the
// analog section's at five points: DC, fa = f0·(1 − s), fb = f0·(1 − s/20),
// f0, and at fs/2 the analog's value at fw = min(fs/2, max(0.45·fs, 1.2·f0)).
// `s = 1/Q` (the bandwidth over f0) clamped to [BELL_SPAN_MIN, BELL_SPAN_MAX],
// the same `s` for fa and fb. Reproduces every identified render's
// coefficients within 1e-5 (`tests/bell_rule.rs`). From f0 = 0.4·fs up
//  `s` grows to s′ (`BELL_RAMP_FROM`) and fb is capped
// (`BELL_THIRD_CAP`); near and above fs/2 the points are placed below fe and
// fd (`BELL_EDGE_MAX`, `BELL_PEAK_MAX`).

/// Upper clamp of `s` (fa = (1 − s)·f0 ≥ 0.2·f0). VERIFIED: Q 0.025 / 0.5 / 1
/// all put fa at 0.2000·f0 (fits 0.199999–0.200033 at 5–18 kHz).
const BELL_SPAN_MAX: f64 = 0.8;
const _: () = assert!(BELL_SPAN_MAX > 0.7999 && BELL_SPAN_MAX < 0.8001);
/// Lower clamp of `s` (fa ≤ 0.9·f0, fb ≤ 0.995·f0), for fa and fb alike.
/// VERIFIED on `curve-bell-15k-plus12-q40`: fa and fb fitted freely
/// give 0.8999954 / 0.9950063·f0; this law misses the render by 1.88e-5 dB
/// (z 188), a separate fb clamp at 0.99375·f0 by 4.16e-3 dB (z 41606). First
/// fitted on the 1 kHz Q 10 / Q 40 renders (fa 0.9014 / 0.9013).
const BELL_SPAN_MIN: f64 = 0.1;
const _: () = assert!(BELL_SPAN_MIN > 0.0999 && BELL_SPAN_MIN < 0.1001);
/// fb sits `(f0 − fa)/20` below f0. VERIFIED: 0.960001 (Q ≤ 1, 5–18 kHz),
/// 0.987485 (Q 4, 10 kHz), 0.9950063 (Q 40, 15 kHz, `curve-bell-15k-plus12-q40`).
const BELL_NEAR_DIVISOR: f64 = 20.0;
const _: () = assert!(BELL_NEAR_DIVISOR > 19.99 && BELL_NEAR_DIVISOR < 20.01);
/// fw's lower bound, as a fraction of fs. VERIFIED: the Nyquist gain is the
/// analog's at 21600.00 Hz in every 48 kHz render with 1.2·f0 ≤ 0.45·fs
/// (5–18 kHz), 19845.00 Hz at 44.1 kHz, 43200.0 Hz at 96 kHz (dsp-rules §5).
const BELL_NYQUIST_AT: f64 = 0.45;
const _: () = assert!(BELL_NYQUIST_AT > 0.4499 && BELL_NYQUIST_AT < 0.4501);
/// fw's f0 branch, as a multiple of f0 (above f0 = 0.375·fs, where it passes
/// `BELL_NYQUIST_AT`·fs: a kink, no jump). VERIFIED: 22800.00 Hz at
/// `curve-bell-19k-plus12-q10`, 24000 Hz (= fs/2) at `curve-bell-20k-plus12-q10`
/// Capped at fs/2: `curve-bell-21k-plus12-q1`
/// sources its Nyquist gain at 24000.00 Hz; fw = fs/2 misses it by 1.61e-6 dB,
/// 1.2·f0 = 25200 Hz by 0.416 dB.
const BELL_NYQUIST_RATIO: f64 = 1.2;
const _: () = assert!(BELL_NYQUIST_RATIO > 1.1999 && BELL_NYQUIST_RATIO < 1.2001);
/// fa and fb are placed below fe = min(f0, `BELL_EDGE_MAX`·fs), not below f0,
/// as a fraction of fs. VERIFIED (48 kHz, +12 dB, Q 1):
/// `curve-bell-24500-plus12-q1` and `curve-bell-28k-plus12-q1` equal the analog
/// at 4800 / 23040 Hz (0.2 / 0.96 of 24000 Hz), `curve-bell-23900-plus12-q1` at
/// 4780 / 22944 Hz (of f0 itself); the rule with fe = f0 uncapped is not
/// realisable at 24.5 kHz and misses 28 kHz by 2.56 dB. Other Q, gains and
/// rates INFERRED (the same formula).
const BELL_EDGE_MAX: f64 = 0.5;
const _: () = assert!(BELL_EDGE_MAX > 0.4999 && BELL_EDGE_MAX < 0.5001);
/// The f0 match point is fd = min(f0, `BELL_PEAK_MAX`·fs), as a fraction of
/// fs. VERIFIED (48 kHz, +12 dB, Q 1): `curve-bell-23900-plus12-q1`,
/// `-24500-` and `-28k-` equal the analog at 23520.0 / 23519.9 / 23520.0 Hz
/// (0.49·fs), and the 23.9 kHz render misses it at f0 by 8.47e-4 dB; at
/// 23.5 kHz (`curve-bell-23500-plus12-q0.3`, Q 0.3) the point is f0.
/// The five-point rule with fe and fd misses the six renders 22 – 28 kHz by
/// ≤ 2.4e-6 dB. Other Q, gains and rates INFERRED (the same formula).
const BELL_PEAK_MAX: f64 = 0.49;
const _: () = assert!(BELL_PEAK_MAX > 0.4899 && BELL_PEAK_MAX < 0.4901);
const _: () = assert!(BELL_PEAK_MAX < BELL_EDGE_MAX);
/// Where `s`'s ramp starts, as a fraction of fs: t = clamp((fe −
/// `BELL_RAMP_FROM`·fs)/(`BELL_RAMP_WIDTH`·fs), 0, 1) and s′ = clamp(1/Q +
/// `BELL_RAMP_SCALE`·t^`BELL_RAMP_POWER`, `BELL_SPAN_MIN`, `BELL_SPAN_MAX`),
/// the clamp after the sum. FITTED: the start and the power were chosen on 19k /
/// 20k / 23.8k / 24.5k (48 kHz), then predicted eight renders more within
/// noise (22k / 23k / 23.5k Q 10, 22k Q 5, 22k −12 dB; s′ 0.128947 / 0.198200
/// / 0.261009 / 0.228947 / 0.128947). At and below it t = 0 and the design is
/// the rule without the ramp bit for bit. In fs, not Hz: `curve-bell-20k-plus12-q10-44k`
/// (0.4535·fs) fits s′ 0.120503, the fs-scaled ramp 0.120504.
const BELL_RAMP_FROM: f64 = 0.4;
const _: () = assert!(BELL_RAMP_FROM > 0.3999 && BELL_RAMP_FROM < 0.4001);
/// The ramp's length, as a fraction of fs: t = 1 from fe = fs/2 on, the
/// `BELL_EDGE_MAX` cap (FITTED, as `BELL_RAMP_FROM`).
const BELL_RAMP_WIDTH: f64 = 0.1;
const _: () = assert!(BELL_RAMP_WIDTH > 0.0999 && BELL_RAMP_WIDTH < 0.1001);
const _: () = assert!(BELL_RAMP_FROM + BELL_RAMP_WIDTH > BELL_EDGE_MAX - 1e-12);
const _: () = assert!(BELL_RAMP_FROM + BELL_RAMP_WIDTH < BELL_EDGE_MAX + 1e-12);
/// s′ − 1/Q at t = 1. MEASURED: `curve-bell-24500-plus12-q40` fits
/// s′ 0.275001 (0.025 + 0.25; the clamp before the sum would give 0.35),
/// `curve-bell-24500-plus12-q2.5` 0.649999 and the 44.1 kHz
/// `curve-bell-23k-plus12-q2.5-44k` 0.650000 (0.4 + 0.25).
const BELL_RAMP_SCALE: f64 = 0.25;
const _: () = assert!(BELL_RAMP_SCALE > 0.2499 && BELL_RAMP_SCALE < 0.2501);
/// t's power in s′ (FITTED, as `BELL_RAMP_FROM`: the fit's form).
const BELL_RAMP_POWER: i32 = 4;
const _: () = assert!(BELL_RAMP_POWER == 4);
/// fb is at most this fraction of `BELL_PEAK_MAX`·fs: fb = min((1 −
/// s′/`BELL_NEAR_DIVISOR`)·fe, `BELL_THIRD_CAP`·`BELL_PEAK_MAX`·fs), the Band
/// Pass's capped third point (`BP_THIRD_CAP`). MEASURED:
/// `curve-bell-24500-plus12-q40` puts fb at 23 402.4 Hz (48 kHz), not at (1 −
/// s′/20)·fe = 23 670 Hz; `curve-bell-24500-plus12-q2.5` at 23 220 Hz, below
/// it. It binds only above 0.49·fs (below, (1 − s′/20)·f0 ≤ 0.995·0.49·fs), so
/// fb stays at most 0.995·fd everywhere.
const BELL_THIRD_CAP: f64 = 0.995;
const _: () = assert!(BELL_THIRD_CAP > 0.994_99 && BELL_THIRD_CAP < 0.995_01);

/// The bridge over the one place the rule has no solution, as fractions of fs
/// (INFERRED: no render lies inside it). Just above fs/2 the rule's |H|² is
/// not realisable for any gain, Q or rate: D(0) or D(fs/2) is negative from
/// f0 = 0.500194·fs up to 0.507370·fs (s′ = 0.8, Q ≤ 1.25), narrowing with
/// the s′ ramp and fb's cap to 0.500157 – 0.505922·fs
/// at Q 2.5, 0.500115 – 0.503361 at Q 10 and 0.500111 – 0.502776 at Q 40, the
/// same at every gain and rate (`bell_rule_band_with_no_solution_is_as_stated`;
/// the C2 grid finds none outside the bridge), and in the last ≈ 0.001·fs below
/// it the rule's response moves up to 40 × faster than the analog's.
/// Strictly between `BELL_BRIDGE_FROM` and `BELL_BRIDGE_TO` the
/// section is the coefficient blend of the rule designed at the two ends (the
/// band's own gain and Q), weighted by [`bell_bridge_weight`]: continuous, and
/// stable and minimum-phase by convexity. The ends keep the renders on the rule:
/// `curve-bell-23900-plus12-q1` (0.4979·fs) below, `curve-bell-24500-plus12-q1`
/// (0.5104·fs) above, and clear the region's widest upper edge.
const BELL_BRIDGE_FROM: f64 = 0.499;
const BELL_BRIDGE_TO: f64 = 0.509;
const _: () = assert!(BELL_BRIDGE_FROM > 23_900.0 / 48_000.0 && BELL_BRIDGE_FROM < 0.5);
const _: () = assert!(BELL_BRIDGE_TO > 0.5074 && BELL_BRIDGE_TO < 24_500.0 / 48_000.0);
const _: () = assert!(BELL_BRIDGE_FROM > 0.4989 && BELL_BRIDGE_FROM < 0.4991);
const _: () = assert!(BELL_BRIDGE_TO > 0.5089 && BELL_BRIDGE_TO < 0.5091);
/// The Q window in which the bridge's weight is eased ([`bell_bridge_weight`];
/// our own interpolation like the bridge: no render
/// lies inside it, the in-band design is not known). The ease starts at
/// Q = 1/`BELL_SPAN_MAX` (1.25), below which the bridge's ends carry s′ = 0.8
/// as the parent's did and the design stays the parent's bit for bit; it is
/// full from `BELL_EASE_Q_FULL` to `BELL_EASE_Q_HOLD` and gone from
/// `BELL_EASE_Q_TO` up, where the linear weight meets C6 and the design stays
/// this branch's (`curve-bell-24020-plus12-q10`, Q 10, a known miss of 0.3289
/// dB, would grow to 0.3676 dB eased). Chosen on C6 (`tests/bell_glide.rs`):
/// with the linear weight the glide bound fails from Q ≈ 1.4 to 2.7 at ±30 dB
/// (1.128 × at Q 1.77, stepped uniformly), and it is 0.978 × at Q 3.
const BELL_EASE_Q_FULL: f64 = 1.5;
const _: () = assert!(BELL_EASE_Q_FULL > 1.4999 && BELL_EASE_Q_FULL < 1.5001);
const _: () = assert!(1.0 / BELL_EASE_Q_FULL < BELL_SPAN_MAX);
/// See `BELL_EASE_Q_FULL`.
const BELL_EASE_Q_HOLD: f64 = 3.0;
const _: () = assert!(BELL_EASE_Q_HOLD > 2.9999 && BELL_EASE_Q_HOLD < 3.0001);
/// See `BELL_EASE_Q_FULL`; below the lowest-Q render in the bridge above Q 1.25
/// (`curve-bell-24020-plus12-q10`).
const BELL_EASE_Q_TO: f64 = 5.0;
const _: () = assert!(BELL_EASE_Q_TO > 4.9999 && BELL_EASE_Q_TO < 5.0001);
const _: () = assert!(BELL_EASE_Q_FULL < BELL_EASE_Q_HOLD && BELL_EASE_Q_HOLD < BELL_EASE_Q_TO);

/// The 12 dB/oct Bell section (`Kind::Bell`): [`bell_rule`] at every f0
/// outside the bridge (`BELL_BRIDGE_FROM`), the blend of its two ends inside
/// ([`bell_bridge_weight`]);
/// [`warped`] only if the rule has no realisable solution where it is used,
/// which the C2 grid (`bell_rule_holds_wherever_it_has_weight`) shows does not
/// happen.
fn bell(a: &Analog, f0: f64, fs: f64) -> Biquad {
    if a.num == a.den {
        return Biquad::IDENTITY;
    }
    let x = f0 / fs;
    if x > BELL_BRIDGE_FROM && x < BELL_BRIDGE_TO {
        let ends = (
            bell_rule(a, BELL_BRIDGE_FROM * fs, fs),
            bell_rule(a, BELL_BRIDGE_TO * fs, fs),
        );
        let (Some(lo), Some(hi)) = ends else {
            return warped(a, f0, fs);
        };
        let t = (x - BELL_BRIDGE_FROM) / (BELL_BRIDGE_TO - BELL_BRIDGE_FROM);
        let w = bell_bridge_weight(t, bell_inv_q(a));
        return blend(w, &hi, &lo, false, false);
    }
    bell_rule(a, f0, fs).unwrap_or_else(|| warped(a, f0, fs))
}

/// The band's 1/Q from its analog Bell section: n1·d1 = 1/qa² for `(s² +
/// s·A/qa + 1)/(s² + s/(A·qa) + 1)`, and Q = √2·qa.
fn bell_inv_q(a: &Analog) -> f64 {
    (0.5 * a.num[1] * a.den[1]).sqrt()
}

/// The weight of the bridge's upper end at t = (f0/fs −
/// `BELL_BRIDGE_FROM`)/(`BELL_BRIDGE_TO` − `BELL_BRIDGE_FROM`) in [0, 1], for
/// the band's 1/Q: `t + m·(e − t)` with the eased e = 1 − (1 − t)^1.5 (slope
/// 1.5 at the lower end, 0 at the upper) and m, linear in 1/Q, 0 up to Q 1.25
/// (1/Q = `BELL_SPAN_MAX`), 1 from `BELL_EASE_Q_FULL` to `BELL_EASE_Q_HOLD`, 0
/// again from `BELL_EASE_Q_TO`. The upper end's section moves fastest in the
/// blend (its poles sit nearest the circle), so a weight linear in f0/fs moved
/// the response there faster than the glide bound C6 allows; e spends less of
/// the bridge near that end. 0 at t = 0 and 1 at t = 1 for every m, so neither
/// end steps; m is continuous in Q. Where m = 0 the weight is t itself: up to
/// Q 1.25 the parent's bit for bit, from Q 5 this branch's linear weight.
fn bell_bridge_weight(t: f64, inv_q: f64) -> f64 {
    let rise = (BELL_SPAN_MAX - inv_q) / (BELL_SPAN_MAX - 1.0 / BELL_EASE_Q_FULL);
    let fall = (inv_q - 1.0 / BELL_EASE_Q_TO) / (1.0 / BELL_EASE_Q_HOLD - 1.0 / BELL_EASE_Q_TO);
    let m = rise.min(fall).clamp(0.0, 1.0);
    let u = (1.0 - t).max(0.0);
    t + m * ((1.0 - u * u.sqrt()) - t)
}

/// s′ of [`bell_rule`] for the band's 1/Q at fe (Hz): `clamp(inv_q +
/// BELL_RAMP_SCALE·t^BELL_RAMP_POWER, BELL_SPAN_MIN, BELL_SPAN_MAX)`, t =
/// `clamp((fe − BELL_RAMP_FROM·fs)/(BELL_RAMP_WIDTH·fs), 0, 1)`. At and below
/// fe = 0.4·fs, t = 0 and the sum is `inv_q` itself, so s′ is the parent's
/// `clamp(1/Q, 0.1, 0.8)` bit for bit.
fn bell_span(inv_q: f64, fe: f64, fs: f64) -> f64 {
    let t = ((fe - BELL_RAMP_FROM * fs) / (BELL_RAMP_WIDTH * fs)).clamp(0.0, 1.0);
    (inv_q + BELL_RAMP_SCALE * t.powi(BELL_RAMP_POWER)).clamp(BELL_SPAN_MIN, BELL_SPAN_MAX)
}

/// fb of [`bell_rule`] as a fraction of fe (Hz): `min(1 −
/// span/BELL_NEAR_DIVISOR, BELL_THIRD_CAP·BELL_PEAK_MAX·fs/fe)`. The cap binds
/// only above fe = 0.49·fs; below, the first term is returned unchanged.
fn bell_near(span: f64, fe: f64, fs: f64) -> f64 {
    (1.0 - span / BELL_NEAR_DIVISOR).min(BELL_THIRD_CAP * BELL_PEAK_MAX * fs / fe)
}

/// The Nyquist gain's source fw of [`bell_rule`], in Hz:
/// `min(fs/2, max(BELL_NYQUIST_AT·fs, BELL_NYQUIST_RATIO·f0))`.
fn bell_nyquist_from(f0: f64, fs: f64) -> f64 {
    (BELL_NYQUIST_RATIO * f0)
        .max(BELL_NYQUIST_AT * fs)
        .min(0.5 * fs)
}

/// The 12 dB/oct Bell rule (see the constants above), solved by
/// [`rule::solve`]: DC (built in), fa = (1 − s′)·fe, fb = min((1 − s′/20)·fe,
/// 0.995·0.49·fs) ([`bell_span`], [`bell_near`]), fd, and the Nyquist gain
/// read from the analog at [`bell_nyquist_from`] (the analog keeps the true
/// f0, also above fs/2). Up to fd = f0 (0.49·fs) the X basis is at f0 and
/// the system is the same as without the cap (bit for bit up to 0.4·fs, where s′ = s); above it
/// the basis is at fd and fb enters as the secant to fd. With the cap fb stays
/// at most 0.995·fd, so two `Value` rows would no longer coincide there
/// (the reason for the secant, fb passing fd, is gone); the secant
/// is the same condition, kept as the better-scaled row. `None` if a factor
/// is not strictly inside the circle.
fn bell_rule(a: &Analog, f0: f64, fs: f64) -> Option<Biquad> {
    let inv_q = bell_inv_q(a);
    let fe = f0.min(BELL_EDGE_MAX * fs);
    let span = bell_span(inv_q, fe, fs);
    let nyquist = NyquistFrom(bell_nyquist_from(f0, fs) / f0);
    let near = bell_near(span, fe, fs);
    if f0 <= BELL_PEAK_MAX * fs {
        // fe = fd = f0.
        let conditions = [Value(1.0 - span), Value(near), Value(1.0), nyquist];
        return rule::solve(a, f0, fs, 1.0, conditions);
    }
    // fe/f0 (1 up to fs/2) and fd/f0 (< 1).
    let edge = fe / f0;
    let peak = BELL_PEAK_MAX * fs / f0;
    let conditions = [
        Value((1.0 - span) * edge),
        Secant(near * edge),
        Value(peak),
        nyquist,
    ];
    rule::solve(a, f0, fs, peak, conditions)
}

// The 12 dB/oct Band Pass.
// Its biquad is the free biquad
// whose |H|² equals the analog section's T(x) = (x/Qₐ)²/((1 − x²)² + (x/Qₐ)²),
// always at the real f0 (also above fs/2), under five conditions: an exact
// zero at z = 1; T at `BP_LOW`·f0; T at min(fbp, `BP_THIRD_CAP`·`BP_PEAK_MAX`·fs)
// with fbp = (`BP_NEAR` − `BP_NEAR_SCALE`·(1 − min(Q, `BP_NEAR_Q_MAX`))^
// `BP_NEAR_EXPONENT`)·f0, Q the band's Q; T at fd = min(f0,
// `BP_PEAK_MAX`·fs); and at fs/2 the analog's value at fwb = min(fs/2,
// max(`BP_NYQUIST_AT`·fs, `BP_NYQUIST_RATIO`·f0)). Measured: all 25 Band Pass
// 12 renders (f0 1 – 28 kHz at 48 kHz, Q 0.025 – 8) within 9.55e-6 dB
// (`scripts/research/dsp_fit/rule.py`, worst `curve-bp-18k-q4`). INFERRED (the
// same formula): f0 below 1 kHz, Q above 8, Q < 1 with f0 above 0.49·fs, other
// sample rates (every rate equals 48 kHz at the same f0/fs, and every
// constant is a fraction of fs or of f0).

/// Point 2 of the Band Pass rule, as a fraction of f0. MEASURED: all 25
/// renders (dsp-rules §4 "Session 25"), e.g. `curve-bp-1k-q1` at 10 Hz.
const BP_LOW: f64 = 0.01;
const _: () = assert!(BP_LOW > 0.009_99 && BP_LOW < 0.010_01);
/// Point 3's fbp at Q ≥ 1, as a fraction of f0. MEASURED: 0.999·f0
/// on the Q ≥ 1 renders, e.g. `curve-bp-22k-q1` (fbp = 21 978 Hz).
const BP_NEAR: f64 = 0.999;
const _: () = assert!(BP_NEAR > 0.998_99 && BP_NEAR < 0.999_01);
/// fbp's Q at and above which it is `BP_NEAR`·f0: min(Q, 1). MEASURED: the
/// Q 1 / 2 / 4 / 8 renders use 0.999·f0, Q 0.7 / 0.5 / 0.3 / 0.1 / 0.025 the
/// law below (`curve-bp-10k-q0.1` 8.46e-7 dB).
const BP_NEAR_Q_MAX: f64 = 1.0;
const _: () = assert!(BP_NEAR_Q_MAX > 0.999_99 && BP_NEAR_Q_MAX < 1.000_01);
/// The ½ of fbp's Q < 1 term `(1 − Q)²/2`. FITTED on `curve-bp-10k-q0.5` /
/// `-q0.7`, MEASURED on `curve-bp-10k-q0.3`, `-q0.1` (8.46e-7 dB) and
/// `-q0.025` (1.06e-6 dB).
const BP_NEAR_SCALE: f64 = 0.5;
const _: () = assert!(BP_NEAR_SCALE > 0.499_99 && BP_NEAR_SCALE < 0.500_01);
/// The exponent 2 of fbp's Q < 1 term; as `BP_NEAR_SCALE`.
const BP_NEAR_EXPONENT: i32 = 2;
const _: () = assert!(BP_NEAR_EXPONENT == 2);
/// Point 3 is at most this fraction of `BP_PEAK_MAX`·fs. MEASURED (
/// Q 1): `curve-bp-23500-q1`, `-24500-q1` and `-28k-q1` put it at 23 402.4 Hz
/// (0.995·0.49·48 kHz), `curve-bp-22k-q1` at its fbp (21 978 Hz, below).
const BP_THIRD_CAP: f64 = 0.995;
const _: () = assert!(BP_THIRD_CAP > 0.994_99 && BP_THIRD_CAP < 0.995_01);
/// Point 4 is fd = min(f0, `BP_PEAK_MAX`·fs), as a fraction of fs. MEASURED:
/// `curve-bp-28k-q1` (fd = 23 520 Hz), `curve-bp-24500-q1`; at 23.5 kHz
/// (`curve-bp-23500-q1`) fd = f0.
const BP_PEAK_MAX: f64 = 0.49;
const _: () = assert!(BP_PEAK_MAX > 0.489_99 && BP_PEAK_MAX < 0.490_01);
/// fwb's lower bound, as a fraction of fs. MEASURED: 20 400 Hz at 48 kHz on
/// every render with 1.25·f0 ≤ 0.425·fs (1 – 15 kHz, e.g. `curve-bp-1k-q1`).
const BP_NYQUIST_AT: f64 = 0.425;
const _: () = assert!(BP_NYQUIST_AT > 0.424_99 && BP_NYQUIST_AT < 0.425_01);
/// fwb's f0 branch, as a multiple of f0 (a kink where it passes
/// `BP_NYQUIST_AT`·fs, f0 = 0.34·fs), capped at fs/2 (from f0 = 0.4·fs).
/// MEASURED: `curve-bp-16500-q1` (fwb = 20 625 Hz), `curve-bp-20k-q1`
/// (fwb = 24 000 Hz = fs/2).
const BP_NYQUIST_RATIO: f64 = 1.25;
const _: () = assert!(BP_NYQUIST_RATIO > 1.249_99 && BP_NYQUIST_RATIO < 1.250_01);

/// The bridge over the one place the rule has no solution (INFERRED, the
/// Bell's form; no render lies inside it), as fractions of fs: just above fs/2
/// the rule's |H|² is not realisable, 0.50013 – 0.50578·fs at Q ≥ 0.85 and
/// wider below (to 0.50185 – 0.54348·fs at Q 0.025; `filter::rule` tests;
/// the spec's Python scan: 0.500122 – 0.505783·fs). Strictly between
/// `BP_BRIDGE_FROM` and [`band_pass_bridge_to`] the section is the coefficient
/// blend of the rule designed at the two ends (the band's own Q), weighted by
/// the eased position in f0/fs (`BP_BRIDGE_EASE`): continuous in f0 and in Q, stable and minimum-phase by convexity,
/// the z = 1 zero exact. The ends keep `curve-bp-23500-q1` (0.4896·fs) below
/// and `curve-bp-24500-q1` (0.5104·fs, Q 1) above on the rule.
const BP_BRIDGE_FROM: f64 = 0.499;
const _: () = assert!(BP_BRIDGE_FROM > 0.498_99 && BP_BRIDGE_FROM < 0.499_01);
const _: () = assert!(BP_BRIDGE_FROM > 23_500.0 / 48_000.0 && BP_BRIDGE_FROM < 0.500_122);
/// The bridge's upper end at Q ≥ `BP_BRIDGE_WIDEN_BELOW_Q` (INFERRED).
const BP_BRIDGE_TO: f64 = 0.509;
const _: () = assert!(BP_BRIDGE_TO > 0.508_99 && BP_BRIDGE_TO < 0.509_01);
const _: () = assert!(BP_BRIDGE_TO > 0.505_783 && BP_BRIDGE_TO < 24_500.0 / 48_000.0);
/// How fast the upper end moves up as Q falls below
/// `BP_BRIDGE_WIDEN_BELOW_Q`, per unit of Q (INFERRED: clears the widening
/// region, 0.543486·fs at Q 0.025).
const BP_BRIDGE_WIDEN: f64 = 0.048;
const _: () = assert!(BP_BRIDGE_WIDEN > 0.047_99 && BP_BRIDGE_WIDEN < 0.048_01);
/// The Q below which the upper end widens (INFERRED: the region is the same
/// at every Q ≥ 0.85).
const BP_BRIDGE_WIDEN_BELOW_Q: f64 = 0.85;
const _: () = assert!(BP_BRIDGE_WIDEN_BELOW_Q > 0.849_99 && BP_BRIDGE_WIDEN_BELOW_Q < 0.850_01);
/// The blend weight is `t + BP_BRIDGE_EASE·t·(1 − t)` of the linear `t =
/// (x − from)/(to − from)` (an engineering choice, not a measured law):
/// still 0 and 1 at the ends, so the bridge meets the rule there, but its slope
/// is `1 − BP_BRIDGE_EASE` of the linear one at the upper end and `1 +
/// BP_BRIDGE_EASE` at the lower. With the linear weight a narrow Band Pass's
/// response near fs/2 moves faster than the analog's as f0 reaches the upper
/// end: at Q 40 a chunk read 1.07 of C6's bound (48 and 96 kHz), and the
/// rate's limit is ≈ 1.10 of twice the analog's (an upper end at 0.510·fs
/// instead still reads 1.057, so widening is not the cure). With 0.25 the rate
/// is at most 0.825 of it at the upper end (Q 40) and 0.891 at the lower
/// (Q 0.025), `tests/band_pass_glide.rs`.
const BP_BRIDGE_EASE: f64 = 0.25;
const _: () = assert!(BP_BRIDGE_EASE > 0.249_99 && BP_BRIDGE_EASE < 0.250_01);

/// The bridge's upper end at the band's Q `q`, as a fraction of fs:
/// `BP_BRIDGE_TO + BP_BRIDGE_WIDEN·max(0, BP_BRIDGE_WIDEN_BELOW_Q − q)`.
fn band_pass_bridge_to(q: f64) -> f64 {
    BP_BRIDGE_TO + BP_BRIDGE_WIDEN * (BP_BRIDGE_WIDEN_BELOW_Q - q).max(0.0)
}

/// The band's Q from its 12 dB/oct Band Pass section
/// `(s/Qₐ)/(s² + s/Qₐ + 1)`, `Qₐ = Q/√2` (`prototype::band_q`).
fn band_pass_q(a: &Analog) -> f64 {
    SQRT_2 / a.den[1]
}

/// The 12 dB/oct Band Pass section (`Kind::BandPass`): [`band_pass_rule`] at
/// every f0 outside the bridge (`BP_BRIDGE_FROM`), the blend of its two ends
/// inside; [`warped`] only if the rule has no realisable solution where it is
/// used, which the C2 grid (`band_pass_rule_holds_wherever_it_has_weight`)
/// shows does not happen.
fn band_pass(a: &Analog, f0: f64, fs: f64) -> Biquad {
    let x = f0 / fs;
    let to = band_pass_bridge_to(band_pass_q(a));
    if x > BP_BRIDGE_FROM && x < to {
        let ends = (
            band_pass_rule(a, BP_BRIDGE_FROM * fs, fs),
            band_pass_rule(a, to * fs, fs),
        );
        let (Some(lo), Some(hi)) = ends else {
            return warped(a, f0, fs);
        };
        let u = (x - BP_BRIDGE_FROM) / (to - BP_BRIDGE_FROM);
        let t = u + BP_BRIDGE_EASE * u * (1.0 - u);
        // Both ends vanish at z = 1: `blend` keeps that zero exact.
        return blend(t, &hi, &lo, false, true);
    }
    band_pass_rule(a, f0, fs).unwrap_or_else(|| warped(a, f0, fs))
}

/// The 12 dB/oct Band Pass rule (see the constants above), solved by
/// [`rule::solve_dc_zero`] with the X basis at fd: the exact zero at z = 1,
/// `BP_LOW`·f0, point 3 as the secant to fd (it is 0.999·f0 at Q ≥ 1, where
/// two value rows would nearly coincide), fd, and the fs/2 gain read from the
/// analog at fwb (the analog keeps the true f0, also above fs/2). `None` if
/// the rule is not realisable there.
fn band_pass_rule(a: &Analog, f0: f64, fs: f64) -> Option<Biquad> {
    let q = band_pass_q(a);
    let low_q = (BP_NEAR_Q_MAX - q.min(BP_NEAR_Q_MAX)).powi(BP_NEAR_EXPONENT);
    let fbp = (BP_NEAR - BP_NEAR_SCALE * low_q) * f0;
    let third = fbp.min(BP_THIRD_CAP * BP_PEAK_MAX * fs);
    let fd = f0.min(BP_PEAK_MAX * fs);
    let fwb = (BP_NYQUIST_RATIO * f0)
        .max(BP_NYQUIST_AT * fs)
        .min(0.5 * fs);
    let conditions = [Value(BP_LOW), Secant(third / f0), Value(fd / f0)];
    rule::solve_dc_zero(a, f0, fs, fd / f0, conditions, fwb / f0)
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
/// `pole` is `(a.den[2] / a.den[0]).sqrt()` (`matched`).
fn matched_second(a: &Analog, rate: &Rate, pole: f64, high_pass: bool) -> (Biquad, f64) {
    let (f0, fs, fm) = (rate.f0, rate.fs, rate.fm);
    if high_pass {
        // `high_pass` here is the whole high-pass family `[n0, n1, 0]` (`matched`).
        // The fallback also keeps the asymptote and the Nyquist value; it is
        // not reached for any Low Cut section (`tests::low_cut_high_pass_solve_holds`).
        return match high_pass_section(a, f0, fs, fm) {
            Some(v) => (v, 1.0),
            None => (warped(a, f0, fs), -1.0),
        };
    }
    // The natural frequency and damping `poles` and `den_mag_sq` both wrote
    // (`TAU * f0 / fs * (a.den[2] / a.den[0]).sqrt()`, `a.den[1] / (2.0 *
    // (a.den[0] * a.den[2]).sqrt())`), once for both.
    let wn = rate.w0 * pole;
    let zeta = a.den[1] / (2.0 * (a.den[0] * a.den[2]).sqrt());
    let (a1, a2) = poles(wn, zeta);
    // |D|² at DC, Nyquist and the match point from the pole factors: the φ
    // sum `A0·φ0 + A1·φ1 + A2·φ2` cancels O(16) terms to O(wn⁴) and loses
    // every digit for sections far below 10 Hz (wide high-order Band Pass).
    let factors = PoleFactors::new(wn, zeta);
    let (big_a0, big_a1) = (factors.den_mag_sq(0.0), factors.den_mag_sq(PI));
    let (phi1, phi0, phi2) = (rate.phi1, rate.phi0, rate.phi2);
    let den = factors.den_mag_sq(rate.wm);
    let target = a.magnitude_sq(rate.xm) * den;
    let b_0 = a.magnitude_sq(0.0) * big_a0;
    let b_1 = a.magnitude_sq(rate.x_nyquist) * big_a1;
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
/// detuned resonant sections by −3 % at fs/6.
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
    // With a second zero at `−ν`, `ν = n1/n0`, the numerator is
    // `c·(1 − z⁻¹)(1 − ρ·z⁻¹)/√ρ`, `ρ = e^(−ν·w0)` (the zero by `z = e^(sT)`, scaled to unity
    // far above it, as the analog `(s + ν)/s` is), so `|N|² = 4c²φ1((1 − ρ)²/ρ + 4φ1)`: every
    // change from the `[1, 0, 0]` section is O(ν²) above the zero (unscaled it is O(ν·w0)
    // everywhere: 1e-3 dB at 1e-4 from the 12 dB/oct step). `c` keeps the x⁴ asymptote. At
    // ν = 0 exactly today's expressions run (bit for bit); the limit ν → 0 is today's section
    // (`tests::high_pass_family_limit_is_todays_section`).
    let nu = a.num[1] / a.num[0];
    let rho = (-nu * w0).exp();
    let m = |p: f64, x: f64| {
        if nu == 0.0 {
            0.25 / p - 4.0 * k * k * p / (w0.powi(4) * a.magnitude_sq(x))
        } else {
            0.25 / p
                - k * k * ((1.0 - rho).powi(2) / rho + 4.0 * p) / (w0.powi(4) * a.magnitude_sq(x))
        }
    };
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
    let (c, b1, b2) = if nu == 0.0 {
        let c = k * s / (w0 * w0);
        (c, -2.0 * c, c)
    } else {
        let c = k * s / (w0 * w0 * rho.sqrt());
        (c, -(1.0 + rho) * c, rho * c)
    };
    (c.is_finite() && c > 0.0 && a2.abs() < 1.0).then_some(Biquad {
        b0: c,
        b1,
        b2,
        a1,
        a2,
    })
}

/// `poles` and `PoleFactors::new` switch to the closed form above this `ζ·wn`.
/// The cosh form overflows from
/// `ζ·wn` ≈ 710 (`0·inf` = NaN: the Band Pass 6 ladder's steps 4 – 5 reach `ζ·wn` 10⁵), and below
/// that its `a2 = e^(−2ζ·wn)` turns tiny-normal, then subnormal (from ≈ 354), on every sample
/// of the processor's `a2·y`. Above the switch the section is `a1 = −(e^(−wn/(ζ+d)) +
/// e^(−(ζ+d)·wn))`, `d = √(ζ² − 1)` (the cosh form written without overflow) and `a2 = 0`.
/// Bounds: above 142, the largest `ζ·wn` any design reaches outside Band Pass 6 (Bell 36,
/// Q 0.025, −30 dB: ζ 50.3, and (B) runs only while `wn < 0.9π`;
/// `tests::poles_switch_is_above_every_other_design`), so no other design changes a bit; at most
/// 230.26, where the cosh form's `a2` reaches 1e-200 (the C2 sweeps' bound on any coefficient);
/// 330 is the tiny-normal edge.
const POLES_CLOSED_FORM_FROM: f64 = 200.0;
const _: () = assert!(POLES_CLOSED_FORM_FROM > 142.0 && POLES_CLOSED_FORM_FROM < 230.25);

/// Impulse-invariant poles (`z = e^{sT}`) of a second-order section of
/// natural frequency `wn` (rad/sample) and damping `zeta`: `(a1, a2)`.
/// Above `POLES_CLOSED_FORM_FROM` the closed form, `a2 = 0`.
fn poles(wn: f64, zeta: f64) -> (f64, f64) {
    if zeta * wn > POLES_CLOSED_FORM_FROM {
        let s = zeta + (zeta * zeta - 1.0).sqrt();
        return (-((-wn / s).exp() + (-s * wn).exp()), 0.0);
    }
    let r = (-zeta * wn).exp();
    let a1 = if zeta <= 1.0 {
        -2.0 * r * ((1.0 - zeta * zeta).sqrt() * wn).cos()
    } else {
        -2.0 * r * ((zeta * zeta - 1.0).sqrt() * wn).cosh()
    };
    (a1, r * r)
}

/// The width of `notch`'s blend on the decay side, in units of
/// the analog poles' decay: the solve's weight falls from 1 at a decay of ½·analog (today's
/// rev 2 switch, so every design that took the solve keeps its bits) to 0 at (½ − W)·analog,
/// where [`warped`] takes over with its own bits. **INFERRED and provisional:** the
/// handover is unknown, and no render is matched by either side. At Notch 24 Q 4,
/// 19.4 / 20.2 kHz, `warped` is nearer the renders, so the
/// window takes the narrowest width that glides with ≥ 2× margin); the value is the narrowest
/// of 0.10, 0.15, 0.25 whose worst sub-step on the glides (`tests/odd_slope_glide.rs`, the jump
/// measure) stays ≤ 0.5 of its bound (measured: 0.333·B, Notch 72 f0 at 96 kHz), measured with
/// the a2 switch removed. Never tuned to the renders. Below ½ so that ρ → 0 (m → 0⁺) reaches
/// t = 1 before m = 0.
const NOTCH_DECAY_WIDTH: f64 = 0.10;
const _: () = assert!(NOTCH_DECAY_WIDTH > 0.0 && NOTCH_DECAY_WIDTH < 0.5);
const _: () = assert!(NOTCH_DECAY_WIDTH > 0.0999 && NOTCH_DECAY_WIDTH < 0.1001);

/// Which side of `notch`'s law a section takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NotchSide {
    /// m > 0, a2 > 0 and decay ≥ ½·analog (t = 0): the solve.
    Solve,
    /// m > 0 and a2 ≤ 0 (real poles of opposite sign): the solve. Before this law `ln` of a
    /// negative a2 was NaN and the section fell to `warped`.
    SolveNegativeA2,
    /// a2 > 0 and (½ − W)·analog < decay < ½·analog (0 < t < 1): the blend.
    Window,
    /// a2 > 0 and decay ≤ (½ − W)·analog (t = 1), or a non-finite input: `warped`.
    WarpedDecay,
    /// m ≤ 0 (or NaN): the solve has no stable factorisation; `warped`.
    WarpedMargin,
}

/// The solve's terms: `(A0, A1, A2)` of the φ form, the numerator's `b1`, the margin
/// m = (w² + A2)/w² and the analog poles' decay per sample.
struct NotchSolve {
    big: [f64; 3],
    b1: f64,
    margin: f64,
    analog: f64,
}

fn notch_solve(a: &Analog, f0: f64, fs: f64) -> NotchSolve {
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
    NotchSolve {
        big: [big_a0, big_a1, big_a2],
        b1: -2.0 * wz.cos(),
        margin: (w * w + big_a2) / (w * w),
        analog: TAU * f0 / fs * a.den[1] / (2.0 * a.den[0]),
    }
}

/// The solve's normalised pole radius² (its `a2`), `(1 − √m)/(1 + √m)`.
fn notch_a2(margin: f64) -> f64 {
    (1.0 - margin.sqrt()) / (1.0 + margin.sqrt())
}

/// `notch`'s law: the side and the weight `t` of [`warped`] (0 the solve, 1 `warped`). The
/// sign of a2 is decided before any `ln`, so `ln` sees only a2 ∈ (0, 1) and no NaN decides a
/// branch for finite inputs; the NaN test on `t` catches only non-finite inputs (NaN f0 or fs, which
/// give NaN coefficients on every path). Where t ≤ 0 the decision is today's
/// `decay >= 0.5 * analog` bit for bit (the subtraction is exact in sign, the divisor > 0).
fn notch_side(s: &NotchSolve) -> (NotchSide, f64) {
    if s.margin.is_nan() || s.margin <= 0.0 {
        return (NotchSide::WarpedMargin, 1.0);
    }
    let a2 = notch_a2(s.margin);
    if a2 <= 0.0 {
        return (NotchSide::SolveNegativeA2, 0.0);
    }
    let decay = -0.5 * a2.ln();
    let t = ((0.5 * s.analog - decay) / (NOTCH_DECAY_WIDTH * s.analog)).clamp(0.0, 1.0);
    if t.is_nan() || t >= 1.0 {
        return (NotchSide::WarpedDecay, 1.0);
    }
    if t <= 0.0 {
        return (NotchSide::Solve, 0.0);
    }
    (NotchSide::Window, t)
}

/// Notch: zeros exactly on the unit circle at the analog zero frequency
/// (`[1, −2·cos wz, 1]`, a true null at any Q); the denominator is solved in
/// the φ form so that |H| equals the analog at DC, at the section's lower
/// −3 dB edge `wn·(√(1 + 1/4q²) − 1/2q)` and at Nyquist (so the display's
/// fs/2 join to the analog holds, rev 2 item 2). The first version matched
/// the gain at DC with impulse-invariant poles (0.0018 dB on
/// curve-notch-3k-q1, but up to 4.9 dB off the analog at fs/2). Reached only
/// below `BLEND_TO` of Nyquist, so `wz < π`. The DC/f0/Nyquist zero solve
/// misses curve-notch-3k-q1 by 6.3 dB beside the null.
///
/// **The law (INFERRED, provisional; the top octave may
/// change on both sides):** the solve wherever it has a
/// stable factorisation (m > 0) unless its poles decay slower than half the
/// analog's (ρ = decay/analog < ½), with no hard switch:
/// - m ≤ 0: [`warped`] (exact at DC and Nyquist, null at f0).
/// - a2 ≤ 0 (m ≥ 1): the solve. Its poles are real, of opposite sign, and
///   stable (|a2| < 1, D(±1) = √A0, √A1 > 0); it is exact at DC, the edge
///   and Nyquist. The rev 2 decay rule never applied here (its metric, `ln`
///   of a negative, was NaN, which sent the section to `warped`: a jump of
///   up to 0.93 dB at a2 = 0 on the default slope). The renders
///   sit on the solve's side at 11 of 11 Notch 12 renders.
/// - a2 > 0: t = clamp((½·analog − decay)/(W·analog), 0, 1),
///   W = `NOTCH_DECAY_WIDTH`, and `t·warped + (1 − t)·solve` coefficient by
///   coefficient: the solve's bits at t = 0 (every ρ ≥ ½), `warped`'s at
///   t = 1 (ρ ≤ ½ − W). As a2 → 0⁺ the decay → ∞ and t = 0, so the law is
///   the solve on both sides of a2 = 0; as m → 0⁺, ρ → 0 and t = 1 before
///   m = 0 (W < ½).
///
/// What the window keeps (`notch_law_tests::row_notch_glide_window_is_convex`): the
/// stability triangle |a2| < 1, |a1| < 1 + a2 is convex, so every blend is
/// stable; monic quadratics with every root in |z| ≤ r form the scaled
/// triangle |a2| ≤ r², |a1| ≤ r + a2/r, also convex, so the blend's largest
/// pole radius is at most the larger of the two sides'; palindromic
/// numerators `[b0, b1, b0]` with |b1| ≤ 2·b0 are a convex cone, so the
/// zeros stay on the unit circle (both sides null at f0, so the null is
/// kept); both sides are exact at DC and at Nyquist with N(±1), D(±1) > 0,
/// so the blend is exact there too. What it loses: the lower −3 dB edge
/// match (only the solve has it).
fn notch(a: &Analog, f0: f64, fs: f64) -> Biquad {
    let s = notch_solve(a, f0, fs);
    let solve = || normalise([1.0, s.b1, 1.0], factor(s.big));
    match notch_side(&s) {
        (NotchSide::Solve | NotchSide::SolveNegativeA2, _) => solve(),
        // No stable factorisation, or poles too slow: the fallback, also
        // exact at DC and Nyquist, with its null at the anchor f0.
        (NotchSide::WarpedDecay | NotchSide::WarpedMargin, _) => warped(a, f0, fs),
        (NotchSide::Window, t) => blend(t, &warped(a, f0, fs), &solve(), false, false),
    }
}

/// |digital − analog| (dB) of section `v` at the analog section's zero
/// frequency, if it has one below `MAX_REF_FRACTION·fs` (else 0). (B)
/// matches DC, f0 and Nyquist only; a resonant shelf's dip sits at f0/r,
/// where it can miss by 10 dB (Tilt Shelf +18 dB, Q 10, 4 kHz: 9.7 dB at
/// 1.45 kHz) with a zero radius that looks right. `zero` is
/// `ratio(a.num[2], a.num[0]).sqrt()` (`matched`). 0 where the magnitude
/// ratio is within `FIT_SKIP_RATIO` of 1 (an error below `FIT_BLEND_FROM_DB`).
fn structure_error_db(a: &Analog, v: &Biquad, rate: &Rate, zero: f64, trig: &mut Trig) -> f64 {
    let (f0, fs) = (rate.f0, rate.fs);
    let f = f0 * zero;
    if f <= 0.0 || f >= rate.ref_hz {
        return 0.0;
    }
    let ratio = trig.magnitude_sq(v, TAU * f / fs) / a.magnitude_sq(f / f0);
    if (ratio - 1.0).abs() <= FIT_SKIP_RATIO {
        return 0.0;
    }
    (10.0 * ratio.log10()).abs()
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

/// The two pole factors `(1 − p)² + 4p·sin²((w ∓ θ)/2)` of a second-order
/// section's impulse-invariant poles (no cancellation when the poles sit
/// near z = 1), each as `(exp_m1(−σ)², 4·exp(−σ), θ)`: what depends on the
/// section alone, computed once per section for the three `w` it is read at
/// (`den_mag_sq` once computed it per `w`).
#[derive(Clone, Copy, Debug)]
struct PoleFactors {
    first: (f64, f64, f64),
    second: (f64, f64, f64),
}

impl PoleFactors {
    fn new(wn: f64, zeta: f64) -> PoleFactors {
        let factor = |sigma: f64, theta: f64| {
            let r = (-sigma).exp();
            ((-sigma).exp_m1().powi(2), 4.0 * r, theta)
        };
        if zeta <= 1.0 {
            let theta = wn * (1.0 - zeta * zeta).sqrt();
            // Both factors take the same σ = `zeta * wn`: its exp and
            // exp_m1² once.
            let (e, k, _) = factor(zeta * wn, theta);
            PoleFactors {
                first: (e, k, theta),
                second: (e, k, -theta),
            }
        } else {
            let d = (zeta * zeta - 1.0).sqrt();
            // Above the switch the slow pole's σ is `wn/(ζ + d)`, not the cancelling
            // `(ζ − d)·wn` (`POLES_CLOSED_FORM_FROM`; below it the bits stay).
            let slow = if zeta * wn > POLES_CLOSED_FORM_FROM {
                wn / (zeta + d)
            } else {
                (zeta - d) * wn
            };
            PoleFactors {
                first: factor(slow, 0.0),
                second: factor((zeta + d) * wn, 0.0),
            }
        }
    }

    /// `|D(e^{jw})|²`: the product of the two factors at `w`.
    fn den_mag_sq(&self, w: f64) -> f64 {
        let at = |(e, k, theta): (f64, f64, f64)| e + k * (0.5 * (w - theta)).sin().powi(2);
        at(self.first) * at(self.second)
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
        // Continuous into the high-pass anchor for the rest of the high-pass family
        // (`anchor_weight`; 1 for every other section, so `* 1.0` keeps their bits).
        (f0 / fs).min(MAX_REF_FRACTION) * anchor_weight(a)
    };
    let sa = (PI * r).sin().powi(2);
    let sinc = if r > 0.0 { (PI * r).sin() / r } else { PI };
    let d = (sinc * sinc * (f0 / fs).powi(2) - sa * inv_xn2) / (1.0 - sa);
    let c = inv_xn2 - d;
    through_map(a, c, d)
}

/// Section `a` through a frequency map shared by a whole cascade, `Ω² = φ1/(c·φ1 + d)`
/// ([`warped`]'s tail with `(c, d)` given): every section of a cascade through one map multiplies
/// out to the analog cascade at `Ω(f)` exactly, so the cascade's error is the map's alone. A
/// section with an analog DC null keeps it exactly: `[1, 0, 0]` through `hp`, the first-order
/// `[0, 1, 0]` through `factor`, and the rest of the high-pass family `[n0, n1, 0]` (n0 > 0, the
/// in-between Low Cut's pair) by `b2 = −(b0 + b1)` (the factorisation's null is exact only
/// algebraically). Factored by [`factor_poly`] (well conditioned near z = 1), so not `warped`'s
/// bits. `c·φ1 + d > 0` on `0..=1` is the caller's (`tangent_map`'s tests).
pub(super) fn warp_map(a: &Analog, c: f64, d: f64) -> Biquad {
    let first = a.den[0] == 0.0;
    let num = if a.num == [1.0, 0.0, 0.0] {
        // `q = [0, 0, 1]`: B1 = 1.
        hp(1.0)
    } else {
        factor_poly(phi_poly(a.num, c, d, first))
    };
    let mut s = normalise(num, factor_poly(phi_poly(a.den, c, d, first)));
    let (high_pass, dc_null) = blend_forms(a);
    if dc_null && !high_pass && !first {
        s.b2 = -(s.b0 + s.b1);
    }
    s
}

/// The shared `Tangent` map's `(c, d)` for the call's `rate`: exact at the anchor
/// `ua = π·min(f0/fs, MAX_REF_FRACTION)` with zero slope of `Ω/(f/f0)` there, `Ω` normalised to
/// f0 (`K = (π·f0/fs)²`): `c = K/ua²·(1 − tan ua/ua)`, `d = sin²ua·K·tan ua/ua³`. `Ω ≤ f/f0`
/// everywhere, `d > 0` and `c + d > 0` (checked by the tests, not proven). `sin²ua` is
/// `rate.phi1` (the same expression); one `tan` per call.
pub(super) fn tangent_map(rate: &Rate) -> (f64, f64) {
    let k = (PI * rate.f0 / rate.fs).powi(2);
    let ua = PI * rate.fm / rate.fs;
    let ta = ua.tan();
    let c = k / (ua * ua) * (1.0 - ta / ua);
    (c, rate.phi1 * k * ta / ua.powi(3))
}

/// `t·w + (1 − t)·v` coefficient by coefficient with [`matched`]'s forms for section `a`: a
/// `[1, 0, 0]` numerator keeps `c·[1, −2, 1]`, a first-order high-pass and the rest of the
/// high-pass family keep an exact DC null (`blend`).
fn blend_like_matched(t: f64, w: &Biquad, v: &Biquad, a: &Analog) -> Biquad {
    let (high_pass, dc_null) = blend_forms(a);
    blend(t, w, v, high_pass, dc_null)
}

/// Section `a`'s two digital designs `w` (weight `t`) and `v` blended in |H|²: the numerator's
/// `t·|Nw|² + (1 − t)·|Nv|²` and the denominator's alike ([`biquad_poly`], linear in `t`),
/// each factored min-phase ([`factor_poly`]). At every frequency the section's |H|² lies
/// between the two designs' (a weighted mediant), which a coefficient blend does not keep. A
/// `[1, 0, 0]` numerator keeps `c·[1, −2, 1]` (`hp`), a first-order high-pass and the rest of
/// the high-pass family an exact DC null.
pub(super) fn blend_power(t: f64, w: &Biquad, v: &Biquad, a: &Analog) -> Biquad {
    let mix = |x: [f64; 3], y: [f64; 3]| {
        [
            t * x[0] + (1.0 - t) * y[0],
            t * x[1] + (1.0 - t) * y[1],
            t * x[2] + (1.0 - t) * y[2],
        ]
    };
    let num = mix(biquad_poly(w.b0, w.b1, w.b2), biquad_poly(v.b0, v.b1, v.b2));
    let den = mix(biquad_poly(1.0, w.a1, w.a2), biquad_poly(1.0, v.a1, v.a2));
    let (high_pass, dc_null) = blend_forms(a);
    // A `c·[1, −2, 1]` numerator's polynomial is `[0, 0, 16·c²]`.
    let num = if high_pass {
        hp(num[2])
    } else {
        factor_poly(num)
    };
    let mut s = normalise(num, factor_poly(den));
    if dc_null {
        s.b2 = -(s.b0 + s.b1);
    }
    s
}

/// `|c0 + c1·z⁻¹ + c2·z⁻²|²` as `q0 + q1·φ1 + q2·φ1²` ([`factor_poly`]'s input), from
/// `s = c0 + c1 + c2` and `g = c0 − c2`: `q0 = s²`, `q1 = 4·g² − 4·s·(c0 + c2)`, `q2 = 16·c0·c2`.
/// Near z = 1 both `s` and `g` are small and formed by one rounding each, so `q1` carries no
/// cancellation of the coefficients' size.
fn biquad_poly(c0: f64, c1: f64, c2: f64) -> [f64; 3] {
    let (s, g) = (c0 + c1 + c2, c0 - c2);
    [s * s, 4.0 * g * g - 4.0 * s * (c0 + c2), 16.0 * c0 * c2]
}

/// `matched`'s blend forms for section `a`: `(high_pass, dc_null)` — a `[1, 0, 0]` numerator,
/// and a DC null kept by `b2 = −(b0 + b1)` (a first-order `[0, 1, 0]`, or a second-order
/// `[n0, n1, 0]` with n0 > 0 other than `[1, 0, 0]`).
fn blend_forms(a: &Analog) -> (bool, bool) {
    let high_pass = a.num == [1.0, 0.0, 0.0];
    let first = a.den[0] == 0.0;
    let hp_family = !first && a.num[2] == 0.0 && a.num[0] > 0.0;
    let dc_null = (first && a.num == [0.0, 1.0, 0.0]) || (hp_family && !high_pass);
    (high_pass, dc_null)
}

/// Section `a` through the frequency map `Ω² = φ1/(c·φ1 + d)` ([`warped`]'s tail, bit for bit):
/// `|H|²` is the analog's at `Ω(f)` exactly, factored min-phase (`factor`; `hp` for `[1, 0, 0]`).
fn through_map(a: &Analog, c: f64, d: f64) -> Biquad {
    let first = a.den[0] == 0.0;
    // In the φ basis (`factor`'s `(B0, B1, B2)`).
    let poly = |p: [f64; 3]| {
        let [q0, q1, q2] = phi_poly(p, c, d, first);
        if first {
            [q0, q0 + q1, 0.0]
        } else {
            [q0, q0 + q1 + q2, -0.25 * q2]
        }
    };
    let num_sq = poly(a.num);
    let num = if a.num == [1.0, 0.0, 0.0] {
        hp(num_sq[1])
    } else {
        factor(num_sq)
    };
    normalise(num, factor(poly(a.den)))
}

/// `|p(jΩ)|²·(c·φ1 + d)^order` as a polynomial `q0 + q1·φ1 + q2·φ1²` (`q2 = 0` for a
/// first-order section), Ω² = φ1/(c·φ1 + d).
fn phi_poly(p: [f64; 3], c: f64, d: f64, first: bool) -> [f64; 3] {
    if first {
        let (q0, q1) = (p[2] * p[2] * d, p[1] * p[1] + p[2] * p[2] * c);
        return [q0, q1, 0.0];
    }
    let (k2, k1, k0) = (p[0] * p[0], p[1] * p[1] - 2.0 * p[0] * p[2], p[2] * p[2]);
    [
        k0 * d * d,
        k1 * d + 2.0 * k0 * c * d,
        k2 + k1 * c + k0 * c * c,
    ]
}

/// Min-phase `[c0, c1, c2]` with `|c0 + c1·z⁻¹ + c2·z⁻²|² = q0 + q1·φ1 + q2·φ1²` ([`factor`]'s
/// solution, from the polynomial itself): `c0 + c1 + c2 = √q0`, `c0 − c1 + c2 = √(q0 + q1 + q2)`,
/// `c0·c2 = q2/16`, and `(c0 − c2)² = (2·q0 + q1 + 2·√q0·√(q0 + q1 + q2))/4` summed from the
/// polynomial's own terms. `factor` forms it as `w² + B2`, the difference of two numbers near ¼
/// for a section near z = 1 (a resonant pair at a low f0: −3.5e-4 dB at the peak of Low Cut 96,
/// Q 40, 10 Hz, 96 kHz); here only terms of the size of `q1` cancel. Clamped at 0 (zeros on the
/// circle) as `factor` clamps.
fn factor_poly([q0, q1, q2]: [f64; 3]) -> [f64; 3] {
    let (s0, s1) = (q0.max(0.0).sqrt(), (q0 + q1 + q2).max(0.0).sqrt());
    let w = 0.5 * (s0 + s1);
    let gap = (0.25 * (2.0 * q0 + q1 + 2.0 * s0 * s1)).max(0.0).sqrt();
    let c0 = 0.5 * (w + gap);
    [c0, 0.5 * (s0 - s1), q2 / (16.0 * c0)]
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

pub(super) fn normalise(b: [f64; 3], a: [f64; 3]) -> Biquad {
    Biquad {
        b0: b[0] / a[0],
        b1: b[1] / a[0],
        b2: b[2] / a[0],
        a1: a[1] / a[0],
        a2: a[2] / a[0],
    }
}

/// The side `notch`'s law gives one `Kind::Notch` section and its weight `t` of `warped`, by the
/// code path `notch` takes, with the law's continuous inputs
/// for the tests: the margin m, the solve's a2 (NaN where m ≤ 0) and ρ = decay / analog (NaN
/// where a2 ≤ 0), and `matched`'s `t_freq` for the section (1: `matched` returns `warped`
/// without reaching `notch`).
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub(super) struct NotchProbe {
    pub side: NotchSide,
    pub t: f64,
    pub margin: f64,
    pub a2: f64,
    pub rho: f64,
    pub t_freq: f64,
}

#[cfg(test)]
impl NotchSide {
    /// Where the law gives a design other than the earlier one (`warped` for every a2 ≤ 0
    /// and every 0 < t < 1, the solve elsewhere).
    pub(super) fn changed(self) -> bool {
        matches!(self, NotchSide::SolveNegativeA2 | NotchSide::Window)
    }
}

/// [`NotchProbe`] of the `Kind::Notch` section `a` at `f0`, `fs`.
#[cfg(test)]
pub(super) fn notch_probe(a: &Analog, f0: f64, fs: f64) -> NotchProbe {
    let s = notch_solve(a, f0, fs);
    let (side, t) = notch_side(&s);
    let a2 = if s.margin > 0.0 {
        notch_a2(s.margin)
    } else {
        f64::NAN
    };
    let rho = if a2 > 0.0 {
        -0.5 * a2.ln() / s.analog
    } else {
        f64::NAN
    };
    // `matched`'s `t_freq`, its expressions in its order.
    let pole = (a.den[2] / a.den[0]).sqrt();
    let zero = ratio(a.num[2], a.num[0]).sqrt();
    let wc = TAU * f0 / fs * pole.max(zero) / PI;
    let t_freq = ((wc - BLEND_FROM) / (BLEND_TO - BLEND_FROM)).clamp(0.0, 1.0);
    NotchProbe {
        side,
        t,
        margin: s.margin,
        a2,
        rho,
        t_freq,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::band::{BandParams, Shape, Slope};
    use crate::filter::prototype;

    // Inside the `log10` skip the error is below
    // the blend's start, so `t_fit` (as `matched` computes it from the error)
    // is +0.0 with or without the skip: at both bounds and ±1000 ulps around
    // them, every ratio the check lets through.
    #[test]
    fn fit_skip_keeps_t_fit_zero() {
        assert!(10.0 * (1.0 + FIT_SKIP_RATIO).log10().abs() < FIT_BLEND_FROM_DB);
        assert!(10.0 * (1.0 - FIT_SKIP_RATIO).log10().abs() < FIT_BLEND_FROM_DB);
        let t_fit = |err: f64| {
            ((err - FIT_BLEND_FROM_DB) / (FIT_BLEND_TO_DB - FIT_BLEND_FROM_DB)).clamp(0.0, 1.0)
        };
        // `structure_error_db`'s check.
        let skips = |ratio: f64| (ratio - 1.0).abs() <= FIT_SKIP_RATIO;
        let mut inside = 0;
        for bound in [1.0 - FIT_SKIP_RATIO, 1.0 + FIT_SKIP_RATIO] {
            for d in -1000i64..=1000 {
                let ratio = f64::from_bits(bound.to_bits().wrapping_add_signed(d));
                if skips(ratio) {
                    let old = t_fit((10.0 * ratio.log10()).abs());
                    assert_eq!(old.to_bits(), t_fit(0.0).to_bits(), "{ratio}");
                    assert_eq!(old.to_bits(), 0.0f64.to_bits(), "{ratio}");
                    inside += 1;
                }
            }
        }
        assert!(inside > 1500, "{inside}");
        for odd in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(!skips(odd), "{odd} takes the old path");
        }
    }

    // `process::bit_exact::bit_exact_extremes`
    // runs bands that reach `matched`'s blends, computed here as `matched`
    // computes them. A Tilt Shelf at +18 dB, Q 10, 4 kHz has a (B) section
    // whose structure error passes `FIT_BLEND_FROM_DB` (`t_fit` > 0, past the
    // `log10` skip) at both of that test's rates; at 44.1 kHz its bands put
    // sections inside the frequency blend and above 0.45·fs (`BLEND_TO`, the
    // fallback alone).
    #[test]
    fn bit_exact_extremes_reach_the_blends() {
        let band = |shape, slope, freq_hz, gain_db, q| BandParams {
            shape,
            slope: Slope::DbPerOct(slope),
            freq_hz,
            gain_db,
            q,
            enabled: true,
        };
        let tilt = band(Shape::TiltShelf, 12.0, 4000.0, 18.0, 10.0);
        for fs in [44_100.0, 48_000.0] {
            let rate = Rate::new(tilt.freq_hz, fs);
            let mut worst: f64 = 0.0;
            for a in prototype::sections(&tilt).unwrap().as_slice() {
                if a.kind != Kind::Matched || a.den[0] == 0.0 {
                    continue;
                }
                let pole = (a.den[2] / a.den[0]).sqrt();
                let zero = ratio(a.num[2], a.num[0]).sqrt();
                let (v, _) = matched_second(a, &rate, pole, a.num == [1.0, 0.0, 0.0]);
                let err = structure_error_db(a, &v, &rate, zero, &mut Trig::default());
                worst = worst.max(err);
            }
            assert!(worst > FIT_BLEND_FROM_DB, "{fs}: {worst} dB");
        }
        // `matched`'s section frequency, as a fraction of Nyquist.
        let wc = |a: &Analog, f0: f64, fs: f64| {
            let (pole, zero) = if a.den[0] == 0.0 {
                (a.den[2] / a.den[1], ratio(a.num[2], a.num[1]))
            } else {
                (
                    (a.den[2] / a.den[0]).sqrt(),
                    ratio(a.num[2], a.num[0]).sqrt(),
                )
            };
            TAU * f0 / fs * pole.max(zero) / PI
        };
        let (mut blended, mut above) = (0, 0);
        for b in [
            band(Shape::HighShelf, 96.0, 20_000.0, 6.0, 1.0),
            band(Shape::Bell, 96.0, 21_000.0, 9.0, 2.0),
            band(Shape::HighCut, 6.0, 15_000.0, 0.0, 1.0),
            band(Shape::TiltShelf, 30.0, 18_000.0, 12.0, 0.5),
        ] {
            for a in prototype::sections(&b).unwrap().as_slice() {
                if a.kind != Kind::Matched {
                    continue;
                }
                let w = wc(a, b.freq_hz, 44_100.0);
                blended += usize::from(w > BLEND_FROM && w < BLEND_TO);
                above += usize::from(w >= BLEND_TO);
            }
        }
        assert!(blended > 0 && above > 0, "{blended} blended, {above} above");
    }

    // `high_pass_section` has a stable solution for every high-pass section
    // `matched` sends it (f0 below `BLEND_TO`·fs/2): every fixed slope, band
    // Q 0.025–40, f0 10 Hz–0.45·fs in 1/12-octave steps, 44.1–192 kHz. So the
    // caller's fallback is never reached for a Low Cut.
    #[test]
    fn low_cut_high_pass_solve_holds() {
        let mut calls = 0;
        for fs in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            for slope in [12.0, 18.0, 24.0, 30.0, 36.0, 48.0, 72.0, 96.0] {
                for qi in 0..=24 {
                    let q = 0.025 * 1600f64.powf(f64::from(qi) / 24.0);
                    let mut f0 = 10.0;
                    while f0 < 0.5 * BLEND_TO * fs {
                        let band = BandParams {
                            shape: Shape::LowCut,
                            slope: Slope::DbPerOct(slope),
                            freq_hz: f0,
                            gain_db: 0.0,
                            q,
                            enabled: true,
                        };
                        let p = prototype::sections(&band).unwrap();
                        for a in p.as_slice().iter().filter(|a| a.num == [1.0, 0.0, 0.0]) {
                            let fm = f0.min(MAX_REF_FRACTION * fs);
                            let v = high_pass_section(a, f0, fs, fm)
                                .unwrap_or_else(|| panic!("{fs} {slope} Q {q} {f0}: {a:?}"));
                            let inside = v.a2.abs() < 1.0 && v.a1.abs() < 1.0 + v.a2;
                            assert!(inside, "{fs} {slope} Q {q} {f0}: {v:?}");
                            calls += 1;
                        }
                        f0 *= 2f64.powf(1.0 / 12.0);
                    }
                }
            }
        }
        assert!(calls > 100_000, "{calls}");
    }

    // The high-pass family's limit: a pair `[1, ν, 0]` with ν = 1e-9 realises within 1e-12 dB
    // of today's `[1, 0, 0]` section beyond the analog's own change `1 + ν²/x²` (the
    // conversion's change is O(ν²) above the zero), over Q 0.3 / 0.707 /
    // 4, f0 20 Hz … 0.45·fs, 44.1 / 48 / 96 kHz, 10 Hz … 0.4999·fs where today's section is
    // above −40 dB (measured 3e-15 dB); below that, within 1e-9 dB (measured 7.2e-11 dB, the
    // `warped` blend's deep stopband at 0.33·fs). Both keep the DC null, so
    // |N|² is read in its factored form `4φ·((b0 − b2)² + 4·b0·b2·φ)`: summing the coefficients
    // at `e^(−jw)` loses ε/w² of |N| near DC (5e-10 dB at 10 Hz of 44.1 kHz) for either
    // section, which is the evaluation, not the design.
    #[test]
    fn high_pass_family_limit_is_todays_section() {
        let dc_null_mag_sq = |b: &Biquad, w: f64| {
            assert!((b.b0 + b.b1 + b.b2).abs() <= 1e-14 * b.b0, "{b:?}");
            let phi = (0.5 * w).sin().powi(2);
            let num = 4.0 * phi * ((b.b0 - b.b2).powi(2) + 4.0 * b.b0 * b.b2 * phi);
            let den = Biquad {
                b0: 1.0,
                b1: 0.0,
                b2: 0.0,
                ..*b
            };
            num * den.magnitude_sq(w)
        };
        let (mut checked, mut worst, mut deep) = (0, 0.0f64, 0.0f64);
        for fs in [44_100.0, 48_000.0, 96_000.0] {
            for q in [0.3, std::f64::consts::FRAC_1_SQRT_2, 4.0] {
                let den = [1.0, 1.0 / q, 1.0];
                let mut f0 = 20.0;
                while f0 <= 0.45 * fs {
                    let rate = Rate::new(f0, fs);
                    let today = Analog {
                        num: [1.0, 0.0, 0.0],
                        den,
                        kind: Kind::Matched,
                    };
                    let near = Analog {
                        num: [1.0, 1e-9, 0.0],
                        ..today
                    };
                    let t = matched(&today, &rate, &mut Trig::default());
                    let n = matched(&near, &rate, &mut Trig::default());
                    let mut f = 10.0;
                    while f < 0.4999 * fs {
                        let w = TAU * f / fs;
                        let x = f / f0;
                        let analog = 10.0 * (1e-18 / (x * x)).ln_1p() / std::f64::consts::LN_10;
                        let d =
                            10.0 * (dc_null_mag_sq(&n, w) / dc_null_mag_sq(&t, w)).log10() - analog;
                        let level = 10.0 * dc_null_mag_sq(&t, w).log10();
                        if level > -40.0 {
                            assert!(d.abs() <= 1e-12, "{fs} Q {q} f0 {f0} at {f}: {d:e} dB");
                            worst = worst.max(d.abs());
                        } else {
                            deep = deep.max(d.abs());
                        }
                        checked += 1;
                        f *= 2f64.powf(1.0 / 24.0);
                    }
                    f0 *= 2f64.powf(0.5);
                }
            }
        }
        assert!(deep <= 1e-9, "{deep:e} dB below -40 dB");
        assert!(checked > 20_000, "{checked}, worst {worst:e} dB");
    }

    // `first_order` has a stable real solution for every first-order section
    // of a cut or shelf (the section depends on f0/fs and, for a shelf, the
    // gain only): f0 10 Hz–30 kHz in 1/24-octave steps (the last one 30 kHz;
    // above Nyquist too, although `matched` blends into the fallback from
    // 0.25·fs), shelf gains ±30 / ±12 / ±0.1 / ±1e-6 / 0 dB (0 dB
    // is the default shelf gain), 44.1–192 kHz. So the `matched_first`
    // fallback is never reached and no rule switches branch. Each solution
    // meets its five conditions: |H|² equal to the analog at DC, 0.045·fs,
    // 0.45·fs and Nyquist (1e-6 relative, 4e-6 dB: the deepest point, a 10 Hz
    // low-pass read at 0.45·fs of 192 kHz, is −78 dB), the high-pass's DC
    // null exact.
    #[test]
    fn first_order_solve_holds() {
        let mut calls = 0;
        let shelf_gains = [-30.0, -12.0, -0.1, -1e-6, 0.0, 1e-6, 0.1, 12.0, 30.0];
        for fs in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            for (shape, gains) in [
                (Shape::LowCut, &[0.0][..]),
                (Shape::HighCut, &[0.0][..]),
                (Shape::LowShelf, &shelf_gains[..]),
                (Shape::HighShelf, &shelf_gains[..]),
            ] {
                for &gain_db in gains {
                    for k in 0..=(24.0 * 3000f64.log2()).ceil() as i32 {
                        let f0 = (10.0 * 2f64.powf(f64::from(k) / 24.0)).min(30_000.0);
                        let band = BandParams {
                            shape,
                            slope: Slope::DbPerOct(6.0),
                            freq_hz: f0,
                            gain_db,
                            q: 1.0,
                            enabled: true,
                        };
                        let p = prototype::sections(&band).unwrap();
                        let [a] = p.as_slice() else {
                            panic!("{band:?}: one first-order section")
                        };
                        let v = first_order(a, f0, fs)
                            .unwrap_or_else(|| panic!("{band:?} @ {fs}: no solution"));
                        assert!(v.a2.abs() < 1.0 && v.a1.abs() < 1.0 + v.a2, "{v:?}");
                        for frac in [FIRST_ORDER_LOW, FIRST_ORDER_HIGH, 0.5] {
                            let (d, an) =
                                (v.magnitude_sq(TAU * frac), a.magnitude_sq(frac * fs / f0));
                            assert!(
                                (d / an - 1.0).abs() < 1e-6,
                                "{band:?} @ {fs}, {frac}: {d} vs {an}"
                            );
                        }
                        if a.num[2] == 0.0 {
                            assert_eq!(v.b0 + v.b1 + v.b2, 0.0, "{v:?}");
                        } else {
                            let dc = (v.b0 + v.b1 + v.b2) / (1.0 + v.a1 + v.a2);
                            let want = a.magnitude_sq(0.0).sqrt();
                            assert!((dc / want - 1.0).abs() < 1e-6, "{band:?} @ {fs}: DC {dc}");
                        }
                        calls += 1;
                    }
                }
            }
        }
        assert_eq!(calls, 4 * 20 * 279);
    }

    // An odd-order shelf through 0 dB. Its first-order section
    // stays on the solve (no fallback) and its pole pair moves continuously:
    // gain −1e-5 … +1e-5 dB in 1e-7 dB steps (0 dB itself is the identity),
    // 10 Hz…20 kHz, 44.1 / 192 kHz. Before the fix the pair jumped by up to
    // 0.59 between 2e-6 dB steps. Asserted: every step moves a1 and a2 by
    // less than 1e-6, and |H| stays within 1e-5 dB of the analog at 0.45·fs.
    #[test]
    fn first_order_is_continuous_through_0_db() {
        for fs in [44_100.0, 192_000.0] {
            for shape in [Shape::LowShelf, Shape::HighShelf] {
                for f0 in [10.0, 200.0, 5000.0, 20_000.0] {
                    let mut last: Option<Biquad> = None;
                    for k in -100..=100 {
                        if k == 0 {
                            last = None;
                            continue;
                        }
                        let band = BandParams {
                            shape,
                            slope: Slope::DbPerOct(6.0),
                            freq_hz: f0,
                            gain_db: 1e-7 * f64::from(k),
                            q: 1.0,
                            enabled: true,
                        };
                        let p = prototype::sections(&band).unwrap();
                        let a = p.as_slice()[0];
                        let v = first_order(&a, f0, fs).expect("no fallback near 0 dB");
                        let (d, an) = (v.magnitude_sq(TAU * 0.45), a.magnitude_sq(0.45 * fs / f0));
                        assert!((10.0 * (d / an).log10()).abs() < 1e-5, "{band:?} @ {fs}");
                        if let Some(prev) = last {
                            let step = (v.a1 - prev.a1).abs().max((v.a2 - prev.a2).abs());
                            assert!(step < 1e-6, "{band:?} @ {fs}: step {step}");
                        }
                        last = Some(v);
                    }
                }
            }
        }
    }

    // S′ of the 12 dB/oct Bell from fe = 0.4·fs up: each render's
    // fitted s′ (f0, Q moved ≤ 0.6 ppm), to 1.5 of its last
    // digit. 22 kHz at 48 kHz is 1/Q + 0.028947 at Q 10 and Q 5; 24.5 kHz Q 40
    // (fe = fs/2) is 0.275, the clamp after the sum (before it: 0.35); Q 1 at
    // fs/2 stays 0.8 (`curve-bell-24500-plus12-q1`: fa = 4800 Hz); at
    // 44.1 kHz the ramp is in fs (20 kHz: 0.120503; 23 kHz, fe = fs/2: 0.65).
    #[test]
    fn bell_span_ramps_from_0_4_fs() {
        // (render, fe in Hz, fs, Q, s′)
        let cases = [
            (
                "curve-bell-18k-plus12-q10",
                18_000.0,
                48_000.0,
                10.0,
                0.099_999,
            ),
            (
                "curve-bell-19k-plus12-q10",
                19_000.0,
                48_000.0,
                10.0,
                0.100_000,
            ),
            (
                "curve-bell-20k-plus12-q10",
                20_000.0,
                48_000.0,
                10.0,
                0.100_192,
            ),
            (
                "curve-bell-21k-plus12-q10",
                21_000.0,
                48_000.0,
                10.0,
                0.104_944,
            ),
            (
                "curve-bell-22k-plus12-q10",
                22_000.0,
                48_000.0,
                10.0,
                0.128_947,
            ),
            (
                "curve-bell-23k-plus12-q10",
                23_000.0,
                48_000.0,
                10.0,
                0.198_200,
            ),
            (
                "curve-bell-23500-plus12-q10",
                23_500.0,
                48_000.0,
                10.0,
                0.261_009,
            ),
            (
                "curve-bell-23800-plus12-q10",
                23_800.0,
                48_000.0,
                10.0,
                0.310_867,
            ),
            (
                "curve-bell-22k-plus12-q5",
                22_000.0,
                48_000.0,
                5.0,
                0.228_947,
            ),
            (
                "curve-bell-24500-plus12-q2.5",
                24_000.0,
                48_000.0,
                2.5,
                0.649_999,
            ),
            (
                "curve-bell-24500-plus12-q40",
                24_000.0,
                48_000.0,
                40.0,
                0.275_001,
            ),
            ("curve-bell-24500-plus12-q1", 24_000.0, 48_000.0, 1.0, 0.8),
            (
                "curve-bell-20k-plus12-q10-44k",
                20_000.0,
                44_100.0,
                10.0,
                0.120_503,
            ),
            (
                "curve-bell-23k-plus12-q2.5-44k",
                22_050.0,
                44_100.0,
                2.5,
                0.650_000,
            ),
        ];
        for (render, fe, fs, q, want) in cases {
            let got = bell_span(1.0 / q, fe, fs);
            assert!((got - want).abs() <= 1.5e-6, "{render}: s′ {got} vs {want}");
        }
        // 22 kHz: the same ramp term at Q 10 and Q 5.
        for q in [5.0, 10.0] {
            let ramp = bell_span(1.0 / q, 22_000.0, 48_000.0) - 1.0 / q;
            assert!((ramp - 0.028_947).abs() <= 1.5e-6, "Q {q}: {ramp}");
        }
    }

    // The Bell's fb is min((1 − s′/20)·fe, 0.995·0.49·fs)
    // At 24.5 kHz / 48 kHz (fe = fs/2) Q 40 puts it at the cap,
    // 23 402.4 Hz, not at (1 − 0.275/20)·24 000 = 23 670 Hz; Q 2.5 at
    // 0.9675·fe = 23 220 Hz, below the cap; Q 1 at 23 040 Hz and 23.9 kHz Q 1
    // at 22 944 Hz; 15 kHz Q 40 at 0.995·f0 (0.9950063).
    #[test]
    fn bell_third_point_is_capped() {
        // (f0, fs, Q, fb in Hz)
        let cases = [
            (24_500.0, 48_000.0, 40.0, 23_402.4),
            (24_500.0, 48_000.0, 2.5, 23_220.0),
            (24_500.0, 48_000.0, 1.0, 23_040.0),
            (23_900.0, 48_000.0, 1.0, 22_944.0),
            (15_000.0, 48_000.0, 40.0, 14_925.0),
        ];
        for (f0, fs, q, want) in cases {
            let fe = f64::min(f0, 0.5 * fs);
            let got = bell_near(bell_span(1.0 / q, fe, fs), fe, fs) * fe;
            assert!(
                (got / want - 1.0).abs() < 1e-9,
                "{f0} Q {q}: fb {got} vs {want}"
            );
        }
    }

    /// The earlier `bell_rule` (before the eased bridge weight), frozen
    /// with its constants written as literals: the reference the eased bridge is
    /// checked against.
    fn bell_rule_r2b(a: &Analog, f0: f64, fs: f64) -> Option<Biquad> {
        let inv_q = (0.5 * a.num[1] * a.den[1]).sqrt();
        let span = inv_q.clamp(0.1, 0.8);
        let nyquist = NyquistFrom((1.2 * f0).max(0.45 * fs).min(0.5 * fs) / f0);
        let near = 1.0 - span / 20.0;
        if f0 <= 0.49 * fs {
            let conditions = [Value(1.0 - span), Value(near), Value(1.0), nyquist];
            return rule::solve(a, f0, fs, 1.0, conditions);
        }
        let edge = f0.min(0.5 * fs) / f0;
        let peak = 0.49 * fs / f0;
        let conditions = [
            Value((1.0 - span) * edge),
            Secant(near * edge),
            Value(peak),
            nyquist,
        ];
        rule::solve(a, f0, fs, peak, conditions)
    }

    // Review C4: up to f0 = 0.4·fs (t = 0) `bell` designs every
    // section bit for bit as the parent commit did: f0 10 Hz – 0.4·fs in
    // 1/96-octave steps plus 0.4·fs·(1 − 1e-9) and 0.4·fs itself, Q 0.025 – 40
    // (25 log steps and 1.25 / 8 / 10), ±1e-6 … ±30 dB, 44.1 – 192 kHz. Above
    // the ramp's start it does not (22 kHz Q 10 at 48 kHz), so the frozen copy
    // is the parent's and the comparison not vacuous.
    #[test]
    fn bell_is_the_parents_bit_for_bit_up_to_0_4_fs() {
        let mut qs: Vec<f64> = (0..=24)
            .map(|qi| 0.025 * 1600f64.powf(f64::from(qi) / 24.0))
            .collect();
        qs.extend([1.25, 8.0, 10.0]);
        let gains = [1e-6, 0.1, 1.0, 3.0, 6.0, 12.0, 18.0, 24.0, 30.0];
        let section = |f0: f64, gain_db: f64, q: f64| {
            let band = BandParams {
                shape: Shape::Bell,
                slope: Slope::DbPerOct(12.0),
                freq_hz: f0,
                gain_db,
                q,
                enabled: true,
            };
            prototype::sections(&band).unwrap().as_slice()[0]
        };
        let bits = |v: &Biquad| [v.b0, v.b1, v.b2, v.a1, v.a2].map(f64::to_bits);
        let mut count = 0;
        for fs in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0] {
            let top = 0.4 * fs;
            let mut f0s = Vec::new();
            let mut f0 = 10.0;
            while f0 < top {
                f0s.push(f0);
                f0 *= 2f64.powf(1.0 / 96.0);
            }
            f0s.extend([top * (1.0 - 1e-9), top]);
            for &q in &qs {
                for gain_db in gains.iter().flat_map(|&g| [g, -g]) {
                    for &f0 in &f0s {
                        let a = section(f0, gain_db, q);
                        let parent = bell_rule_r2b(&a, f0, fs).unwrap();
                        let live = bell(&a, f0, fs);
                        assert_eq!(
                            bits(&live),
                            bits(&parent),
                            "{f0} Hz {gain_db} dB Q {q} @ {fs}"
                        );
                        count += 1;
                    }
                }
            }
        }
        let a = section(22_000.0, 12.0, 10.0);
        let (live, parent) = (
            bell(&a, 22_000.0, 48_000.0),
            bell_rule_r2b(&a, 22_000.0, 48_000.0),
        );
        assert_ne!(bits(&live), bits(&parent.unwrap()));
        eprintln!("C4 Bell 12: {count} designs up to 0.4·fs bit-identical to the parent's");
        assert!(count > 500_000, "{count}");
    }

    // Review C2: the 12 dB/oct Bell rule
    // is realisable wherever it has weight, at f0 outside the bridge and at the
    // bridge's two ends for every f0 inside it (`warped` is only `bell`'s
    // unreachable `None` arm): Q 0.025–40 (25 log steps, 1.25, 2.5, 8, 10, 40),
    // gain ±1e-6 … ±30 dB, f0 from 10 Hz to 0.7·fs in 1/48-octave steps plus
    // the edges, each · (1 ± 1e-9) and exact: fw's kink (0.375·fs), 1.2·f0 =
    // fs/2, the ramp's start (0.4·fs), fd's cap (0.49·fs), fe's cap (fs/2), the
    // bridge's ends, 0.7·fs, and per Q the f0 where s′ leaves or meets a clamp
    // and where (1 − s′/20)·fe meets the third point's cap (Q > 4.03), at
    // 44.1 / 48 / 88.2 / 96 / 176.4 / 192 kHz. Each solution, and `bell`'s
    // design itself, is finite, its poles are inside the stability triangle
    // and its numerator roots strictly inside the circle (`rule::solve`'s
    // acceptance, restated). From 0.4·fs up (where `Biquad::magnitude_sq`
    // keeps its digits) each solution's |H|² also meets the five points
    // written as literals (DC, (1 − s′)·fe, min((1 − s′/20)·fe, 0.995·0.49·fs),
    // fd; fs/2 from fw = min(fs/2, max(0.45·fs, 1.2·f0)); fe = min(f0, fs/2),
    // fd = min(f0, 0.49·fs), t = clamp((fe − 0.4·fs)/(0.1·fs), 0, 1), s′ =
    // clamp(1/Q + 0.25·t⁴, 0.1, 0.8)) to a relative 1e-7, so no coefficient
    // set is wild. A cut reaches the rule only as its boost
    // (`filter::design_cached` inverts it); the cut's own section
    // is on the grid too.
    #[test]
    fn bell_rule_holds_wherever_it_has_weight() {
        let (mut calls, mut checked, mut worst) = (0, 0, 0.0f64);
        let mut qs: Vec<f64> = (0..=24)
            .map(|qi| 0.025 * 1600f64.powf(f64::from(qi) / 24.0))
            .collect();
        qs.extend([1.25, 2.5, 8.0, 10.0, 40.0]);
        let gains = [1e-6, 0.1, 1.0, 3.0, 6.0, 12.0, 18.0, 24.0, 30.0];
        let inside = |v: &Biquad| {
            let finite = [v.b0, v.b1, v.b2, v.a1, v.a2].iter().all(|c| c.is_finite());
            let tri = |c1: f64, c2: f64| c2.abs() < 1.0 && c1.abs() < 1.0 + c2;
            finite && tri(v.a1, v.a2) && tri(v.b1 / v.b0, v.b2 / v.b0)
        };
        let span = |q: f64, fe: f64, fs: f64| {
            let t = ((fe - 0.4 * fs) / (0.1 * fs)).clamp(0.0, 1.0);
            (1.0 / q + 0.25 * t.powi(4)).clamp(0.1, 0.8)
        };
        let third =
            |q: f64, fe: f64, fs: f64| ((1.0 - span(q, fe, fs) / 20.0) * fe).min(0.995 * 0.49 * fs);
        for fs in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0] {
            let mut grid = Vec::new();
            let mut f0 = 10.0;
            while f0 <= 0.7 * fs {
                grid.push(f0);
                f0 *= 2f64.powf(1.0 / 48.0);
            }
            let (from, to) = (BELL_BRIDGE_FROM * fs, BELL_BRIDGE_TO * fs);
            let edges = [0.375, 1.0 / 2.4, 0.4, 0.49, 0.5, 0.7].map(|x| x * fs);
            for edge in edges.into_iter().chain([from, to]) {
                grid.extend([edge * (1.0 - 1e-9), edge, edge * (1.0 + 1e-9)]);
            }
            for &q in &qs {
                let mut f0s = grid.clone();
                // s′ meets a clamp where 1/Q + 0.25·t⁴ = 0.1 or 0.8.
                for c in [0.1, 0.8] {
                    let t4 = (c - 1.0 / q) / 0.25;
                    if t4 > 0.0 && t4 < 1.0 {
                        let at = (0.4 + 0.1 * t4.powf(0.25)) * fs;
                        f0s.extend([at * (1.0 - 1e-9), at, at * (1.0 + 1e-9)]);
                    }
                }
                // (1 − s′/20)·fe meets the cap between 0.49·fs and fs/2 (it rises with fe).
                let cap = 0.995 * 0.49 * fs;
                if (1.0 - span(q, 0.5 * fs, fs) / 20.0) * 0.5 * fs > cap {
                    let (mut lo, mut hi) = (0.49 * fs, 0.5 * fs);
                    for _ in 0..100 {
                        let mid = 0.5 * (lo + hi);
                        if (1.0 - span(q, mid, fs) / 20.0) * mid > cap {
                            hi = mid;
                        } else {
                            lo = mid;
                        }
                    }
                    f0s.extend([lo * (1.0 - 1e-9), lo, hi, hi * (1.0 + 1e-9)]);
                }
                for gain_db in gains.iter().flat_map(|&g| [g, -g]) {
                    for &f0 in &f0s {
                        let band = BandParams {
                            shape: Shape::Bell,
                            slope: Slope::DbPerOct(12.0),
                            freq_hz: f0,
                            gain_db,
                            q,
                            enabled: true,
                        };
                        let p = prototype::sections(&band).unwrap();
                        let a = p.as_slice()[0];
                        assert_eq!(a.kind, Kind::Bell);
                        let bridged = f0 / fs > BELL_BRIDGE_FROM && f0 / fs < BELL_BRIDGE_TO;
                        let used = if bridged { vec![from, to] } else { vec![f0] };
                        for at in used {
                            let v = bell_rule(&a, at, fs)
                                .unwrap_or_else(|| panic!("{band:?} @ {fs}: unrealisable at {at}"));
                            assert!(inside(&v), "{band:?} @ {fs}, rule at {at}: {v:?}");
                            if at < 0.4 * fs {
                                continue;
                            }
                            let (fe, fd) = (at.min(0.5 * fs), at.min(0.49 * fs));
                            let fw = (1.2 * at).max(0.45 * fs).min(0.5 * fs);
                            let fa = (1.0 - span(q, fe, fs)) * fe;
                            let fb = third(q, fe, fs);
                            let points = [(0.0, 0.0), (fa, fa), (fb, fb), (fd, fd), (0.5 * fs, fw)];
                            for (f, src) in points {
                                let got = v.magnitude_sq(TAU * f / fs);
                                let err = (got / a.magnitude_sq(src / at) - 1.0).abs();
                                worst = worst.max(err);
                                assert!(
                                    err < 1e-7,
                                    "{band:?} @ {fs}, rule at {at}, {f} Hz: {err:e}"
                                );
                            }
                            checked += 1;
                        }
                        let v = bell(&a, f0, fs);
                        assert!(inside(&v), "{band:?} @ {fs}: {v:?}");
                        calls += 1;
                    }
                }
            }
        }
        eprintln!(
            "C2 Bell 12 grid: {calls} designs; {checked} rule solutions from 0.4·fs up meet \
             the five points to {worst:e}"
        );
        assert!(
            calls > 1_000_000 && checked > 200_000,
            "{calls} / {checked}"
        );
    }

    /// The Bell 12's analog section for `f0`, `gain_db`, `q` (the boost or the cut itself).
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

    // For Q < 1.25 the
    // bridge is the earlier rule's bit for bit at every f0 inside it. There s′ = 0.8
    // at both ends and fb = 0.96·fe ≤ 0.48·fs stays below its cap, so the ends are
    // `bell_rule_r2b`'s, and the weight is the parent's, linear in f0/fs (written here with
    // the earlier literals); the eased weight (`bell_bridge_weight`) has no part below Q 1.25.
    // Q 0.025 – 1.2499 (16 log steps, 1, 1.2), ±1e-6 … ±30 dB, f0 0.4991 – 0.5089·fs in
    // 0.0001·fs steps and 1e-9 inside each end, 44.1 – 192 kHz. The known miss
    // (`curve-bell-24100-plus12-q1`, 0.502·fs, Q 1) relies on it. At Q 1.5 the design is not
    // the earlier rule's (the eased weight), so the comparison is not vacuous.
    #[test]
    fn bell_is_the_parents_in_the_bridge_below_q_1_25() {
        let mut qs: Vec<f64> = (0..16)
            .map(|qi| 0.025 * (1.2499f64 / 0.025).powf(f64::from(qi) / 15.0))
            .collect();
        qs.extend([1.0, 1.2]);
        let gains = [1e-6, 0.1, 1.0, 6.0, 12.0, 18.0, 24.0, 30.0];
        let bits = |v: &Biquad| [v.b0, v.b1, v.b2, v.a1, v.a2].map(f64::to_bits);
        let parent = |a: &Analog, f0: f64, fs: f64| {
            let lo = bell_rule_r2b(a, 0.499 * fs, fs).unwrap();
            let hi = bell_rule_r2b(a, 0.509 * fs, fs).unwrap();
            blend((f0 / fs - 0.499) / (0.509 - 0.499), &hi, &lo, false, false)
        };
        let mut count = 0;
        for fs in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0] {
            let mut f0s: Vec<f64> = (1..99)
                .map(|k| (0.499 + 1e-4 * f64::from(k)) * fs)
                .collect();
            f0s.extend([0.499 * fs * (1.0 + 1e-9), 0.509 * fs * (1.0 - 1e-9)]);
            for &q in &qs {
                for gain_db in gains.iter().flat_map(|&g| [g, -g]) {
                    for &f0 in &f0s {
                        assert!(f0 / fs > BELL_BRIDGE_FROM && f0 / fs < BELL_BRIDGE_TO);
                        let a = bell_section(f0, gain_db, q);
                        assert_eq!(
                            bits(&bell(&a, f0, fs)),
                            bits(&parent(&a, f0, fs)),
                            "{f0} Hz {gain_db} dB Q {q} @ {fs}"
                        );
                        count += 1;
                    }
                }
            }
        }
        let a = bell_section(24_100.0, 12.0, 1.5);
        assert_ne!(
            bits(&bell(&a, 24_100.0, 48_000.0)),
            bits(&parent(&a, 24_100.0, 48_000.0))
        );
        eprintln!("Bell 12 bridge below Q 1.25: {count} designs bit-identical to the parent's");
        assert!(count > 100_000, "{count}");
    }

    // No coefficient step at either bridge end. At
    // each end E (0.499·fs, 0.509·fs) the designs at E·(1 − δ), E and E·(1 + δ) for δ = 1e-9
    // differ by less than 1e-5 in every coefficient, by less than 1e-8 for δ = 1e-12, and the
    // largest difference shrinks at least a hundredfold from δ 1e-9 to 1e-12 (a step would
    // not shrink with δ): Q 0.025 – 40 (25 log steps, 1.25, 1.5, 1.77, 2, 2.5, 10, 40),
    // ±0.1 … ±30 dB, 44.1 – 192 kHz.
    #[test]
    fn bell_bridge_ends_have_no_coefficient_step() {
        let mut qs: Vec<f64> = (0..=24)
            .map(|qi| 0.025 * 1600f64.powf(f64::from(qi) / 24.0))
            .collect();
        qs.extend([1.25, 1.5, 1.77, 2.0, 2.5, 10.0, 40.0]);
        let gains: [f64; 7] = [0.1, 1.0, 6.0, 12.0, 18.0, 24.0, 30.0];
        let coeffs = |v: Biquad| [v.b0, v.b1, v.b2, v.a1, v.a2];
        let mut worst = [0.0f64; 2];
        for fs in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0] {
            for end in [BELL_BRIDGE_FROM * fs, BELL_BRIDGE_TO * fs] {
                for &q in &qs {
                    for gain_db in gains.iter().flat_map(|&g| [g, -g]) {
                        for (i, delta) in [1e-9, 1e-12].into_iter().enumerate() {
                            let at = |f0: f64| {
                                // The cut reaches `bell` as its boost, inverted.
                                let a = bell_section(f0, gain_db.abs(), q);
                                let v = bell(&a, f0, fs);
                                coeffs(if gain_db < 0.0 { v.inverse() } else { v })
                            };
                            let [below, on, above] =
                                [end * (1.0 - delta), end, end * (1.0 + delta)].map(at);
                            for (x, y) in [(below, on), (on, above)] {
                                let step = x
                                    .iter()
                                    .zip(y)
                                    .map(|(p, q)| (p - q).abs())
                                    .fold(0.0, f64::max);
                                worst[i] = worst[i].max(step);
                            }
                        }
                    }
                }
            }
        }
        eprintln!(
            "Bell 12 bridge ends: largest coefficient step {:e} (δ 1e-9), {:e} (δ 1e-12)",
            worst[0], worst[1]
        );
        // A step would stay as δ shrinks a thousandfold; a slope shrinks with it.
        assert!(worst[0] < 1e-5 && worst[1] < 1e-8, "{worst:?}");
        assert!(worst[1] < 1e-2 * worst[0], "{worst:?}");
    }

    // The band
    // just above fs/2 where `bell_rule` has no solution, scanned in 1e-6·fs steps from 0.4995
    // to 0.509·fs and each edge bisected to 1e-9·fs: the per-Q edges the comment states, at
    // 44.1 / 48 / 96 kHz and ±1 / ±12 / ±30 dB, to the comment's last digit.
    #[test]
    fn bell_rule_band_with_no_solution_is_as_stated() {
        let none = |q: f64, gain_db: f64, fs: f64, x: f64| {
            let a = bell_section(x * fs, gain_db.abs(), q);
            bell_rule(&a, x * fs, fs).is_none()
        };
        for fs in [44_100.0, 48_000.0, 96_000.0] {
            // (Q, the edges as `BELL_BRIDGE_FROM`'s comment states them)
            for (q, stated) in [
                (0.5, (0.500194, 0.507370)),
                (1.0, (0.500194, 0.507370)),
                (1.25, (0.500194, 0.507370)),
                (2.5, (0.500157, 0.505922)),
                (10.0, (0.500115, 0.503361)),
                (40.0, (0.500111, 0.502776)),
            ] {
                for gain_db in [1.0, 12.0, 30.0, -1.0, -12.0, -30.0] {
                    let (mut first, mut last) = (None, None);
                    let mut k = 0;
                    loop {
                        let x = 0.4995 + 1e-6 * f64::from(k);
                        if x > 0.509 {
                            break;
                        }
                        if none(q, gain_db, fs, x) {
                            first.get_or_insert(x);
                            last = Some(x);
                        } else if first.is_some() {
                            assert!(!none(q, gain_db, fs, x + 1e-6));
                        }
                        k += 1;
                    }
                    let (Some(first), Some(last)) = (first, last) else {
                        panic!("Q {q} {gain_db} dB @ {fs}: no unrealisable band");
                    };
                    // Bisect each edge: `lo` realisable, `hi` not (or the reverse above).
                    let edge = |mut ok: f64, mut bad: f64| {
                        for _ in 0..40 {
                            let mid = 0.5 * (ok + bad);
                            if none(q, gain_db, fs, mid) {
                                bad = mid;
                            } else {
                                ok = mid;
                            }
                        }
                        0.5 * (ok + bad)
                    };
                    let (from, to) = (edge(first - 1e-6, first), edge(last + 1e-6, last));
                    eprintln!("Q {q} {gain_db:+} dB @ {fs}: no solution {from:.7} – {to:.7}·fs");
                    assert!(
                        (from - stated.0).abs() <= 1e-6 && (to - stated.1).abs() <= 1e-6,
                        "Q {q} {gain_db} dB @ {fs}: {from} – {to}, stated {stated:?}"
                    );
                }
            }
        }
    }

    // Wherever `band_pass` uses `band_pass_rule` (f0
    // outside the bridge, and both bridge ends for an f0 inside it), it returns `Some`: f0 10 Hz
    // – 0.70·fs in 1/24 octave and each edge ± 1e-9 (0.34·fs, 0.4·fs, point 3's min, 0.49·fs,
    // fs/2, both bridge ends), Q 0.025 – 40 (15 values and 25 log-spaced), 44.1 – 192 kHz;
    // poles inside the triangle, the second zero real inside the circle, b0 + b1 + b2 = 0
    // exactly, and from 0.4·fs up (where the conditions move: fwb's cap, point 3's and fd's)
    // the biquad's |H|² meets the five points (as literals: 0.01·f0, min((0.999 − (1 −
    // min(Q, 1))²/2)·f0, 0.995·0.49·fs), min(f0, 0.49·fs), and fs/2 from min(fs/2,
    // max(0.425·fs, 1.25·f0))) to a relative 1e-7.
    #[test]
    fn band_pass_rule_holds_wherever_it_has_weight() {
        let (mut calls, mut checked, mut worst) = (0, 0, 0.0f64);
        let mut qs = vec![
            0.025, 0.05, 0.1, 0.2, 0.3, 0.5, 0.7, 0.85, 1.0, 1.5, 2.5, 5.0, 8.0, 10.0, 40.0,
        ];
        qs.extend((0..=24).map(|i| 0.025 * 1600f64.powf(f64::from(i) / 24.0)));
        for fs in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0] {
            let mut grid = Vec::new();
            let mut f0 = 10.0;
            while f0 <= 0.70 * fs {
                grid.push(f0);
                f0 *= 2f64.powf(1.0 / 24.0);
            }
            for &q in &qs {
                let (from, to) = (0.499, 0.509 + 0.048 * (0.85 - q).max(0.0));
                let near = 0.999 - 0.5 * (1.0 - q.min(1.0)).powi(2);
                let mut f0s = grid.clone();
                for edge in [0.34, 0.4, 0.995 * 0.49 / near, 0.49, 0.5, from, to] {
                    let e = edge * fs;
                    f0s.extend([e * (1.0 - 1e-9), e, e * (1.0 + 1e-9)]);
                }
                let band = BandParams {
                    shape: Shape::BandPass,
                    slope: Slope::DbPerOct(12.0),
                    freq_hz: 1000.0,
                    gain_db: 0.0,
                    q,
                    enabled: true,
                };
                let a = prototype::sections(&band).unwrap().as_slice()[0];
                assert_eq!(a.kind, Kind::BandPass);
                for &f0 in &f0s {
                    let x = f0 / fs;
                    let bridged = x > from && x < to;
                    let used = if bridged {
                        vec![from * fs, to * fs]
                    } else {
                        vec![f0]
                    };
                    for at in used {
                        let v = band_pass_rule(&a, at, fs)
                            .unwrap_or_else(|| panic!("Q {q} @ {fs}: unrealisable at {at}"));
                        let r = -v.b2 / v.b0;
                        let poles = v.a2.abs() < 1.0 && v.a1.abs() < 1.0 + v.a2;
                        assert!(poles && v.b0 > 0.0 && r.abs() < 1.0, "Q {q} @ {fs}, {at}");
                        assert_eq!(v.b0 + v.b1 + v.b2, 0.0, "Q {q} @ {fs}, {at}: {v:?}");
                        if at < 0.4 * fs {
                            continue;
                        }
                        let third = (near * at).min(0.995 * 0.49 * fs);
                        let fd = at.min(0.49 * fs);
                        let fwb = (1.25 * at).max(0.425 * fs).min(0.5 * fs);
                        let points = [
                            (0.01 * at, 0.01 * at),
                            (third, third),
                            (fd, fd),
                            (0.5 * fs, fwb),
                        ];
                        for (f, src) in points {
                            let got = v.magnitude_sq(TAU * f / fs);
                            let err = (got / a.magnitude_sq(src / at) - 1.0).abs();
                            worst = worst.max(err);
                            assert!(err < 1e-7, "Q {q} @ {fs}, rule at {at}, {f} Hz: {err:e}");
                        }
                        checked += 1;
                    }
                    let v = band_pass(&a, f0, fs);
                    let poles = v.a2.abs() < 1.0 && v.a1.abs() < 1.0 + v.a2;
                    assert!(
                        poles && (v.b2 / v.b0).abs() < 1.0,
                        "Q {q} @ {fs}, {f0}: {v:?}"
                    );
                    calls += 1;
                }
            }
        }
        eprintln!(
            "C2 Band Pass 12 wiring: {calls} designs; {checked} rule solutions from 0.4·fs up \
             meet the five points to {worst:e}"
        );
        assert!(calls > 50_000 && checked > 10_000, "{calls} / {checked}");
    }

    /// `|1 + a1·e^{−jw} + a2·e^{−2jw}|²`.
    fn den_sq(a1: f64, a2: f64, w: f64) -> f64 {
        let (re, im) = (
            1.0 + a1 * w.cos() + a2 * (2.0 * w).cos(),
            a1 * w.sin() + a2 * (2.0 * w).sin(),
        );
        re * re + im * im
    }

    // Above `POLES_CLOSED_FORM_FROM` the poles are
    // finite and stable with a2 = 0 exactly for ζ up to 10⁶ (the ladder's largest is 163 840:
    // step 5 at Q 0.025; the cosh form gives NaN from ζ·wn ≈ 710), wn 10⁻⁴ – 0.9π, and
    // `PoleFactors` reads the same |D|²; at the switch the closed form and the cosh form differ
    // by at most 1e-9 dB at any w (≤ 2e-10 dB measured).
    #[test]
    fn poles_closed_form_above_the_switch() {
        let (mut checked, mut worst_switch) = (0, 0.0f64);
        let ws = [1e-3, 0.01, 0.1, 0.5, 1.0, 2.0, 3.0, PI];
        for i in 0..=40 {
            let wn = 1e-4 * (0.9 * PI / 1e-4).powf(f64::from(i) / 40.0);
            // Just below and just above the switch: the two forms agree.
            let zeta = POLES_CLOSED_FORM_FROM / wn;
            if zeta > 1.0 {
                let (below, above) = (zeta * (1.0 - 1e-12), zeta * (1.0 + 1e-12));
                let r = (-below * wn).exp();
                let cosh = (-2.0 * r * ((below * below - 1.0).sqrt() * wn).cosh(), r * r);
                let (a1, a2) = poles(wn, above);
                assert_eq!(a2, 0.0);
                for &w in &ws {
                    let db = 10.0 * (den_sq(a1, a2, w) / den_sq(cosh.0, cosh.1, w)).log10();
                    worst_switch = worst_switch.max(db.abs());
                }
            }
            let from = (POLES_CLOSED_FORM_FROM * 1.000_001 / wn).max(1.000_001);
            for k in 0..=60 {
                let zeta = from * (1e6 / from).powf(f64::from(k) / 60.0);
                if zeta > 1e6 || zeta * wn <= POLES_CLOSED_FORM_FROM {
                    continue;
                }
                let (a1, a2) = poles(wn, zeta);
                assert!(a1.is_finite() && a2 == 0.0, "wn {wn} ζ {zeta}: {a1} {a2}");
                assert!(a1 < 0.0 && a1 > -1.0, "wn {wn} ζ {zeta}: {a1}");
                let f = PoleFactors::new(wn, zeta);
                for &w in &ws {
                    let (direct, factored) = (den_sq(a1, a2, w), f.den_mag_sq(w));
                    assert!(
                        factored.is_finite() && (factored / direct - 1.0).abs() < 1e-9,
                        "wn {wn} ζ {zeta} w {w}: {factored} vs {direct}"
                    );
                }
                checked += 1;
            }
        }
        eprintln!("poles: {checked} closed-form cases; at the switch {worst_switch:e} dB apart");
        assert!(checked > 2000, "{checked}");
        assert!(worst_switch < 1e-9, "{worst_switch:e}");
    }

    // No design reachable today changes bits: the
    // largest ζ·wn any design other than Band Pass 6 hands to `poles` stays below the switch.
    // `poles` runs only in `matched_second` (a `Kind::Matched` second-order section that is not
    // a high-pass) while the section's frequency `wn·max(pole, zero)/pole` is below `BLEND_TO`
    // of Nyquist, so ζ·wn < ζ·`BLEND_TO`·π·pole/max(pole, zero) at every f0 and rate; ζ is the
    // prototype's (f0-free). Every shape, slope 0 – 96, Q 0.025 – 40, gain −30 … +30 dB (the
    // product's clamps): the worst is Bell 36 at Q 0.025, −30 dB (ζ 50.3, 142.2).
    // The frozen pins (`reference/tests.rs`) check the same bit for bit on their grid.
    #[test]
    fn poles_switch_is_above_every_other_design() {
        let (mut worst, mut at) = (0.0f64, String::new());
        let mut qs: Vec<f64> = (0..=32)
            .map(|i| 0.025 * 1600f64.powf(f64::from(i) / 32.0))
            .collect();
        qs.extend([0.707, 1.0]);
        for shape in Shape::ALL {
            let gains: Vec<f64> = if shape.has_gain() {
                (-60..=60).map(|g| 0.5 * f64::from(g)).collect()
            } else {
                vec![0.0]
            };
            for n in 0..=16u8 {
                let slope = 6.0 * f32::from(n);
                if shape == Shape::BandPass && n == 1 {
                    continue;
                }
                for &q in &qs {
                    for &gain_db in &gains {
                        let band = BandParams {
                            shape,
                            slope: Slope::DbPerOct(slope),
                            freq_hz: 1000.0,
                            gain_db,
                            q,
                            enabled: true,
                        };
                        let Ok(p) = prototype::sections(&band) else {
                            continue;
                        };
                        for a in p.as_slice() {
                            let to_poles = a.kind == Kind::Matched
                                && a.den[0] != 0.0
                                && a.num != [1.0, 0.0, 0.0];
                            if !to_poles {
                                continue;
                            }
                            let pole = (a.den[2] / a.den[0]).sqrt();
                            let zero = ratio(a.num[2], a.num[0]).sqrt();
                            let zeta = a.den[1] / (2.0 * (a.den[0] * a.den[2]).sqrt());
                            let reach = zeta * BLEND_TO * PI * pole / pole.max(zero);
                            if reach > worst {
                                worst = reach;
                                at = format!("{shape:?} {slope} Q {q} {gain_db} dB: ζ {zeta}");
                            }
                        }
                    }
                }
            }
        }
        eprintln!("largest ζ·wn reaching `poles` outside Band Pass 6: {worst} ({at})");
        assert!(worst < POLES_CLOSED_FORM_FROM, "{worst} at {at}");
        assert!((worst - 142.2).abs() < 0.5, "{worst} at {at}");
    }
}

#[cfg(test)]
#[path = "notch_law_tests.rs"]
mod notch_law_tests;
