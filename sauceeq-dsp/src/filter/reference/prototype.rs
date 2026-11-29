//! FROZEN COPY, test only: `sauceeq-dsp/src/filter/prototype.rs` lines 1-554 at
//! commit 24c0fbd, verbatim below the `// ---- frozen` line except one mechanical edit:
//! line 19 `use super::{MAX_SECTIONS, Unsupported};` is replaced by
//! `use crate::filter::{MAX_SECTIONS, Unsupported};`, which rustfmt sorts below line 20 (live
//! items left unchanged). Comments below the frozen line are reworded; the code is verbatim.
//! Pinned by `tests`: never deleted or re-frozen — a task that changes
//! designs on purpose names its (shape, slope) pairs in `tests::EXCLUDED` instead.
// Not every item of the verbatim copy is called by the tests.
#![allow(dead_code)]
// The deny list of `process/mod.rs` comes from `reference/mod.rs` but for `indexing_slicing`:
// the source at 24c0fbd indexes and was not under the list.
#![allow(clippy::indexing_slicing)]
// ---- frozen: sauceeq-dsp/src/filter/prototype.rs:1-554 @ 24c0fbd ----
//! The band parameters' semantics as analog prototypes, fitted to zero-latency
//! curve renders.
//!
//! Each section is `H(s) = (n0·s² + n1·s + n2) / (d0·s² + d1·s + d2)` with
//! `s` normalised to the band frequency (`s = jf/f0`); a first-order section
//! has `n0 = d0 = 0`.
//!
//! Coverage of the fits (everything outside is UNVERIFIED): 48 kHz only;
//! bells 120 Hz–3 kHz, Q 0.5–10, ±12/+6/+3/+2/−4 dB;
//! shelves 200 Hz–10 kHz, Q 0.5–2 at 12 dB/oct, slopes 6/12/24, gains +6
//! and +2 dB only; cuts at 40/80 Hz (Low) and 8 kHz (High), slopes
//! 6/12/18/24/36/48/72/96, Q ≠ 1 only at 24 dB/oct.
//! Then: Notch at 3 kHz, Q 1/10, 12/24 dB/oct; Band Pass at 1 kHz,
//! Q 1/4, 12 dB/oct; Tilt Shelf ±6 dB at 1 kHz, Q 1, 12 dB/oct; Even Tilt
//! +6 dB at 1 kHz; All Pass at 1 kHz, Q 1/4, 12 dB/oct (phase from the
//! source impulses). Later batches: Bell slopes 18–96 at 1–10 kHz,
//! Low Cuts at 2–10 kHz incl. 6/18/30 dB/oct and Q 0.3–2.

use crate::band::{BandParams, Shape, Slope};
use crate::filter::{MAX_SECTIONS, Unsupported};
use std::f64::consts::{FRAC_1_SQRT_2, PI};

/// Shelf Q remap exponent: section Q = `Q^SHELF_Q_EXPONENT / √2`. Fitted,
/// not derived: q0.5 and q2 give 0.46957 and 0.46975 independently
/// (0.4696–0.4698); `ln 32 / ln 1600` = 0.469755 lies inside that range
/// (within the q2 fit's rounding) and reads as "the shelf Q spans 32:1
/// over the normalised Q range where the bell's spans 1600:1".
/// UNVERIFIED for shelf Q outside 0.5–2 and for slopes other than 12.
// Fitted on curve-ls-200-plus6-q0.5 / -q2: free-fit section
// Q 0.51066 / 0.97925, this rule 0.51059 / 0.97925.
pub const SHELF_Q_EXPONENT: f64 = 0.469_754_561_772_769;
// Pinned to the fitted value (shelf_exponent_is_ln32_over_ln1600 checks the
// measured section Qs).
const _: () = assert!(SHELF_Q_EXPONENT > 0.4697 && SHELF_Q_EXPONENT < 0.4698);

/// Which digital form [`Design::Matched`](super::Design::Matched) gives a
/// section. `Bilinear` ignores it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// DC/f0/Nyquist zero solve; high-pass sections in the `c·[1, −2, 1]` form.
    Matched,
    /// Zeros exactly on the unit circle at the analog zero frequency; poles
    /// matched at DC, the lower −3 dB edge and Nyquist.
    Notch,
    /// Bilinear transform prewarped at f0 (an exact digital all-pass).
    AllPass,
    /// First order, magnitude matched at DC, at its own centre and at
    /// Nyquist (free pole).
    TiltStep,
    /// The 12 dB/oct Bell's one section: the five-condition rule
    /// (`digital::bell`).
    Bell,
}

/// Analog section, coefficients `[s², s, 1]` with `s` normalised to f0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Analog {
    pub num: [f64; 3],
    pub den: [f64; 3],
    pub kind: Kind,
}

impl Analog {
    const UNITY: Analog = Analog {
        num: [0.0, 0.0, 1.0],
        den: [0.0, 0.0, 1.0],
        kind: Kind::Matched,
    };

    const fn new(num: [f64; 3], den: [f64; 3]) -> Analog {
        Analog {
            num,
            den,
            kind: Kind::Matched,
        }
    }

    /// `|H(jx)|²` at `x = f / f0`.
    pub fn magnitude_sq(&self, x: f64) -> f64 {
        let x2 = x * x;
        let (nr, ni) = (self.num[2] - self.num[0] * x2, self.num[1] * x);
        let (dr, di) = (self.den[2] - self.den[0] * x2, self.den[1] * x);
        (nr * nr + ni * ni) / (dr * dr + di * di)
    }
}

/// A band's analog sections, stored inline.
#[derive(Clone, Copy, Debug)]
pub struct Prototype {
    len: usize,
    s: [Analog; MAX_SECTIONS],
}

impl Prototype {
    /// The sections in cascade order.
    pub fn as_slice(&self) -> &[Analog] {
        &self.s[..self.len]
    }

    fn push(&mut self, a: Analog) {
        if let Some(slot) = self.s.get_mut(self.len) {
            *slot = a;
            self.len += 1;
        }
    }

    /// Multiplies the cascade by `10^(db/20)` (folded into the first
    /// section's numerator; no-op on an empty cascade).
    fn scale_db(&mut self, db: f64) {
        if self.len > 0 {
            let k = 10f64.powf(db / 20.0);
            self.s[0].num.iter_mut().for_each(|c| *c *= k);
        }
    }
}

/// Bell: the band's Q → the analog section Q of `(s² + s·A/Qₐ + 1)/(s² + s/(A·Qₐ) + 1)`,
/// `A = 10^(gain/40)`. Gain-independent bandwidth between the half-gain (dB)
/// points; Q 1 spans 1.90 octaves there.
// Fitted on curve-bell-1k-plus12-q{0.5,1,4,10},
// -plus6-q1, -minus12-q1: free-fit Qₐ·√2 = 0.504, 1.003, 4.002, 10.001.
pub fn bell_section_q(q: f64) -> f64 {
    q * FRAC_1_SQRT_2
}

/// Shelf (any order ≥ 2): the Q of the highest-Q Butterworth section is
/// multiplied by this.
// Fitted at 12 dB/oct only; for 18…96 dB/oct shelves the
// rule is UNVERIFIED (no overlay with Q ≠ 1 at another slope).
pub fn shelf_q_factor(q: f64) -> f64 {
    q.powf(SHELF_Q_EXPONENT)
}

/// Cut order for a slope: 6 dB/oct per order, `None` for a slope that is
/// not a multiple of 6 (fractional slopes are outside S5).
// Fitted on curve-lc-80-slope{6..96}: Butterworth of order
// slope/6, −3.01 dB at f0. 30 dB/oct (order 5):
// curve-lc-80-slope30, curve-lc-8k-30-q1; UNVERIFIED for shelves.
pub fn order_for_slope(db_per_oct: f32) -> Option<usize> {
    let n = f64::from(db_per_oct) / 6.0;
    let r = n.round();
    ((n - r).abs() < 1e-6 && (0.0..=16.0).contains(&r)).then_some(r as usize)
}

/// Q of Butterworth section `k` (0 = highest Q) of an order-`n` filter.
pub fn butterworth_q(n: usize, k: usize) -> f64 {
    1.0 / (2.0 * (PI * (2 * k + 1) as f64 / (2 * n) as f64).sin())
}

/// Notch and Band Pass: the band's Q → the Q of the band transform
/// `s → Qₐ·(s² + 1)/s` applied to a Butterworth low-pass (bandwidth `1/Qₐ`),
/// the same factor as the Bell's.
// Fitted on curve-notch-3k-q{1,10}, -q1-slope24:
// free-fit Qₐ·√2 = 0.9987, 9.9993, 0.9997 below 12 kHz; curve-bp-1k-q{1,4}:
// low skirt −36.990 / −49.030 dB at 10 Hz = 20·log10(0.01/Qₐ) with Qₐ = 1/√2,
// 4/√2.
pub fn band_q(q: f64) -> f64 {
    q * FRAC_1_SQRT_2
}

/// Even Tilt: one first-order step every this many octaves.
// Fitted on curve-flattilt-1k-plus6: free-fit period
// 2.5004 oct, step width 0.4986 oct at +6 dB, lowest pole 9.96 Hz;
// UNVERIFIED for other gains and frequencies.
pub const FLAT_TILT_PERIOD_OCT: f64 = 2.5;
const _: () = assert!(FLAT_TILT_PERIOD_OCT > 2.49 && FLAT_TILT_PERIOD_OCT < 2.51);
/// Even Tilt: pole of the lowest step in Hz (the lowest band frequency).
pub const FLAT_TILT_ANCHOR_HZ: f64 = 10.0;
const _: () = assert!(FLAT_TILT_ANCHOR_HZ > 9.9 && FLAT_TILT_ANCHOR_HZ < 10.1);
/// Even Tilt: steps; the run ends with the first pole above 30 kHz (57.9 kHz).
pub const FLAT_TILT_STEPS: usize = 6;
const _: () = assert!(FLAT_TILT_STEPS <= MAX_SECTIONS);

/// The band's analog sections. Gain is ignored by shapes without gain.
pub fn sections(band: &BandParams) -> Result<Prototype, Unsupported> {
    let mut p = Prototype {
        len: 0,
        s: [Analog::UNITY; MAX_SECTIONS],
    };
    let slope_err = || match band.slope {
        Slope::Brickwall => Unsupported::Brickwall,
        Slope::DbPerOct(s) => Unsupported::Slope(s),
    };
    let order = || match band.slope {
        Slope::DbPerOct(s) => order_for_slope(s).ok_or_else(slope_err),
        Slope::Brickwall => Err(slope_err()),
    };
    match band.shape {
        Shape::Bell => {
            // Slope S → an Orfanidis Butterworth
            // equaliser of order N = S/12 (`bell`); fitted at 24, 48 and
            // 96, 36 and 72 INFERRED from the family. A half-integer N (18,
            // 30 dB/oct) is the same construction at the fractional order
            // (`half_order_bell`). A slope that is
            // not a multiple of 6 has no design.
            let n = order()?;
            if n < 2 {
                return Err(slope_err());
            }
            let qa = bell_section_q(band.q);
            if n == 2 {
                // One section with its own digital rule
                bell(&mut p, 1, band.gain_db, qa);
                p.s[0].kind = Kind::Bell;
            } else if n % 2 == 0 {
                // n/2 biquads: 96 dB/oct is MAX_SECTIONS.
                bell(&mut p, n / 2, band.gain_db, qa);
            } else {
                // Two biquads per root pair plus one for a first-order
                // root: 18 → 2, 30 → 3, …, 90 → 8 (`half_order_sections`).
                half_order_bell(&mut p, n, band.gain_db, qa);
            }
        }
        Shape::LowCut | Shape::HighCut => {
            let n = order()?;
            let high = band.shape == Shape::LowCut;
            for k in 0..n / 2 {
                // Fitted on curve-lc-80-24-q{0.5,2,5}: Q
                // scales the highest-Q stage only; ≤ 0.0012 dB; other orders
                // UNVERIFIED)
                let q = butterworth_q(n, k) * if k == 0 { band.q } else { 1.0 };
                let num = if high {
                    [1.0, 0.0, 0.0]
                } else {
                    [0.0, 0.0, 1.0]
                };
                p.push(Analog::new(num, [1.0, 1.0 / q, 1.0]));
            }
            if n % 2 == 1 {
                let num = if high {
                    [0.0, 1.0, 0.0]
                } else {
                    [0.0, 0.0, 1.0]
                };
                p.push(Analog::new(num, [0.0, 1.0, 1.0]));
            }
        }
        Shape::LowShelf | Shape::HighShelf => {
            let high = band.shape == Shape::HighShelf;
            shelf(&mut p, order()?, band.gain_db, band.q, high);
        }
        Shape::TiltShelf => {
            // Fitted on curve-tilt-1k-{plus,minus}6-q1:
            // the order-2 Butterworth high shelf of gain 2·G, scaled by −G,
            // ≤ 0.0005 dB analog; free-fit section Q 0.70711 at Q 1).
            // UNVERIFIED: Q ≠ 1 (the shelf rule is assumed), slopes ≠ 12.
            let n = order()?;
            shelf(&mut p, n, 2.0 * band.gain_db, band.q, true);
            if n % 2 == 1 {
                // The first-order section is a tilt step like Even Tilt's:
                // the exact-pole form misses its own analog by 0.32 dB at
                // 32 Hz for a 6 dB/oct −30 dB tilt at 254 Hz / 44.1 kHz.
                p.s[p.len - 1].kind = Kind::TiltStep;
            }
            p.scale_db(-band.gain_db);
        }
        Shape::Notch | Shape::BandPass => {
            // Butterworth low-pass of order
            // slope/12 through the band transform: Notch 12 and 24 dB/oct
            // fitted (curve-notch-3k-q1, -q1-slope24), Band Pass 12 only.
            // 0 dB/oct is flat, as for the cuts (curve-lc-80-slope0). An odd
            // multiple of 6 would need a fractional order.
            let n = order()?;
            if n % 2 == 1 {
                return Err(slope_err());
            }
            let notch = band.shape == Shape::Notch;
            let bw = 1.0 / band_q(band.q);
            band_transform(n / 2, bw, 1.0, |den| {
                p.push(if notch {
                    // Zeros at ±j (f0), unity at DC.
                    let w2 = den[2];
                    Analog {
                        num: [w2, 0.0, w2],
                        den,
                        kind: Kind::Notch,
                    }
                } else {
                    // Unity at f0. (B) matches it at DC (an exact zero), f0
                    // and Nyquist.
                    Analog::new([0.0, bw, 0.0], den)
                });
            });
        }
        Shape::AllPass => {
            // curve-allpass-1k-q{1,4}: 0.000 dB everywhere;
            // phase: the source impulses start 0.83100557 / 0.95489279 =
            // the bilinear all-pass's b0 with section Q = Q/√2, and cross
            // −180° at f0 exactly. Order slope/6 with
            // the cuts' Butterworth stage Qs (Q on the highest-Q stage) is
            // UNVERIFIED beyond 12 dB/oct.
            let n = order()?;
            for k in 0..n / 2 {
                let q = butterworth_q(n, k) * if k == 0 { band.q } else { 1.0 };
                p.push(Analog {
                    num: [1.0, -1.0 / q, 1.0],
                    den: [1.0, 1.0 / q, 1.0],
                    kind: Kind::AllPass,
                });
            }
            if n % 2 == 1 {
                p.push(Analog {
                    num: [0.0, -1.0, 1.0],
                    den: [0.0, 1.0, 1.0],
                    kind: Kind::AllPass,
                });
            }
        }
        Shape::FlatTilt => flat_tilt(&mut p, band.freq_hz, band.gain_db),
    }
    Ok(p)
}

/// Butterworth shelf of order `n` (low, or `high` = s → 1/s), half the gain
/// (dB) at f0, Q on the highest-Q section.
// Fitted on curve-ls-200-plus6-slope{6,12,24}: Butterworth
// shelf of order slope/6, half the gain (dB) at f0: |H|² = (x^2n + G)/(x^2n +
// 1/G) for the low shelf). UNVERIFIED: gains other than +6 (and SET5's +2)
// incl. every cut, odd orders above 1 (18, 30, 42… dB/oct), f0 outside
// 200 Hz–10 kHz.
fn shelf(p: &mut Prototype, n: usize, gain_db: f64, q: f64, high: bool) {
    let g = 10f64.powf(gain_db / 20.0);
    let rz = g.powf(0.5 / n.max(1) as f64);
    let rp = 1.0 / rz;
    for k in 0..n / 2 {
        let q = butterworth_q(n, k) * if k == 0 { shelf_q_factor(q) } else { 1.0 };
        let sec = |r: f64| {
            if high {
                [r * r, r / q, 1.0]
            } else {
                [1.0, r / q, r * r]
            }
        };
        p.push(Analog::new(sec(rz), sec(rp)));
    }
    if n % 2 == 1 {
        let sec = |r: f64| if high { [0.0, r, 1.0] } else { [0.0, 1.0, r] };
        p.push(Analog::new(sec(rz), sec(rp)));
    }
}

/// Roots of the order-`n` Butterworth polynomial scaled to radius `r`
/// through `s_lp = (s² + 1)/(bw·s)`: `n` sections `[1, d1, d2]` (each root
/// of `s² − bw·p·s + 1` with its conjugate, for every low-pass root `p` in
/// the upper half plane, plus `s² + bw·r·s + 1` for the real root of an odd
/// order). Radius 1 gives the Butterworth low-pass poles; the Bell's zeros
/// and poles use `b` and `1/b` (`bell`). The sections come in a fixed order
/// (per `k`: the `+` branch, then the `−` branch), so two calls with
/// different radii pair section by section.
fn band_transform(n: usize, bw: f64, r: f64, mut push: impl FnMut([f64; 3])) {
    for k in 0..n.div_ceil(2) {
        if 2 * k + 1 == n {
            push([1.0, bw * r, 1.0]);
            continue;
        }
        band_pair(
            PI * (2 * k + n + 1) as f64 / (2 * n) as f64,
            bw,
            r,
            &mut push,
        );
    }
}

/// The two sections `[1, d1, d2]` that `s_lp = (s² + 1)/(bw·s)` makes of
/// the low-pass root pair at radius `r` and angle `theta` (from the
/// positive real axis, in the left half plane): the roots of
/// `s² − bw·p·s + 1` for `p = r·e^{jθ}`, each with its conjugate (the `+`
/// branch, then the `−` branch).
fn band_pair(theta: f64, bw: f64, r: f64, push: &mut impl FnMut([f64; 3])) {
    let (pi, pr) = theta.sin_cos();
    // c = bw·p; roots (c ± √(c² − 4))/2.
    let (cr, ci) = (bw * r * pr, bw * r * pi);
    let (ar, ai) = (cr * cr - ci * ci - 4.0, 2.0 * cr * ci);
    let m = ar.hypot(ai);
    let (sr, si) = (
        ((m + ar) / 2.0).sqrt(),
        ((m - ar) / 2.0).sqrt().copysign(ai),
    );
    for (x, y) in [
        ((cr + sr) / 2.0, (ci + si) / 2.0),
        ((cr - sr) / 2.0, (ci - si) / 2.0),
    ] {
        push([1.0, -2.0 * x, x * x + y * y]);
    }
}

/// Bell of order `n` (slope `12·n`): S. Orfanidis, "High-Order Digital
/// Parametric Equalizer Design" (JAES 2005), Butterworth case, with the
/// bandwidth `1/qa` taken at the half-gain (dB) level, `|H|² =
/// (G² + G·u^{2n})/(1 + G·u^{2n})`, `u = qa·(x − 1/x)`, `G` the amplitude
/// gain. The low-pass prototype's zeros sit at radius `b = G^{1/2n}` and
/// its poles at `1/b` on Butterworth angles; the band transform turns each
/// into `n` sections, paired side by side. `n = 1` is the 12 dB/oct bell
/// `(s² + s·A/qa + 1)/(s² + s/(A·qa) + 1)`, `A = √G`.
// Fitted on curve-bell-1k-plus12-slope{24,48,96}: analog
// ≤ 0.012 dB at all 161 points with the 12 dB/oct bell's qa;
// curve-bell-1k-plus12-slope36 reads 0.020 dB. UNVERIFIED:
// Q ≠ 1 and gains other than +12 at slopes ≠ 12, order 6 (72 dB/oct: no
// render). The analog prototype holds at every f0 (the renders' section count and,
// at 1 kHz, its roots); the digital realisation does not: at f0 ≥ 3 kHz
// the renders' roots leave the impulse-invariant images and their peak falls below
// the gain (24 dB/oct at 5 kHz: 11.90 dB). Nine batch-3/4 renders at 24–96
// dB/oct, 3–10 kHz miss by 0.11–4.86 dB (KNOWN_OUT in
// the reference curve tests); matching each section at its own centre
// improves but does not reach them.
fn bell(p: &mut Prototype, n: usize, gain_db: f64, qa: f64) {
    let b = 10f64.powf(gain_db / (40.0 * n as f64));
    let bw = 1.0 / qa;
    let mut zeros = [[0.0; 3]; MAX_SECTIONS];
    let mut count = 0;
    band_transform(n, bw, b, |num| {
        if let Some(slot) = zeros.get_mut(count) {
            *slot = num;
        }
        count += 1;
    });
    let mut k = 0;
    band_transform(n, bw, 1.0 / b, |den| {
        if let Some(num) = zeros.get(k) {
            p.push(Analog::new(*num, den));
        }
        k += 1;
    });
}

/// Root pairs and first-order roots of the bell at the half-integer order
/// `N = n/2` (`n` odd, slope `6·n`): the pairs sit at the Butterworth
/// angles of `N`, `θ_k = π/2 + π·(2k + 1)/(2N)`, for every `2k + 1 < N`
/// (18 and 30 dB/oct: one pair, at 150° and 126°). Returns `(pairs, real)`.
fn half_order_sections(n: usize) -> (usize, bool) {
    let pairs = n.saturating_sub(2) / 4 + 1;
    (pairs, 4 * pairs < n)
}

/// 18 dB/oct Bell: damping `−cos θ` of its one root pair at `gain_db`
/// (either sign; a cut is the inverted boost): `2^(−1/4) + k·gain²`, at most 1
/// (two coincident real roots). FITTED: `k` from the +6 dB render alone
/// (147.888°); the 0 dB value `2^(−1/4)` = 0.840896 (147.24°, the geometric
/// mean of the dampings 1/√2 of the 24 dB/oct pair and 1 of two 12 dB/oct
/// first-order roots) is INFERRED from the +3 / +6 dB extrapolation
/// (0.840805), so +3 and +6 dB are the fitted renders. Held out: ±12, +18,
/// +24, +30 dB and Q 4
/// (`bell_slopes`).
// curve-bell-1k-plus{3,6,12,18,24,30}-slope18,
// -minus12-slope18, -plus12-q4-slope18.
pub fn half_order_18_damping(gain_db: f64) -> f64 {
    (HALF_18_DAMPING_0DB + HALF_18_DAMPING_PER_DB2 * gain_db * gain_db).min(1.0)
}
/// See [`half_order_18_damping`].
pub const HALF_18_DAMPING_0DB: f64 = 0.840_896_415_253_714_5;
const _: () = assert!(HALF_18_DAMPING_0DB > 0.84089 && HALF_18_DAMPING_0DB < 0.84090);
/// See [`half_order_18_damping`]: (0.847061 − 2^(−1/4))/36, from the +6 dB
/// root angle 147.888° (`−cos θ` = 0.847061).
pub const HALF_18_DAMPING_PER_DB2: f64 = 1.7124e-4;
const _: () = assert!(HALF_18_DAMPING_PER_DB2 > 1.70e-4 && HALF_18_DAMPING_PER_DB2 < 1.73e-4);

/// Bell at the half-integer order `N = n/2` (18, 30 dB/oct).
/// The sections, read from the impulses of the 1 kHz
/// renders (where the digital design moves no root by more than 2e-4):
/// - 30 dB/oct (`N = 2.5`): the pair at 126° with radius `G^{1/2N}` (as an
///   integer order's roots) and a first-order root that carries the rest of
///   the gain, radius `G^{(1 − 2·pairs/N)/2}` = `G^{1/10}`: 3 biquads. The
///   free fit of the angle and both exponents to `curve-bell-1k-plus12-slope30`
///   gives 125.98°, 0.1999, 0.1001 (VERIFIED, 0.006 / 0.003 / 0.002 dB on
///   the three 30 dB/oct renders; an integer `N` is this rule exactly).
/// - 18 dB/oct (`N = 1.5`): that remainder would be negative (a cut inside
///   the boost) and the renders have no first-order root (two biquads, four poles in
///   the impulse); its single pair takes the whole gain, radius `G^{1/4}`
///   (measured 0.2497–0.2516 at +3…+30 dB), at an angle that moves with the
///   gain: 147.39 / 147.89 / 149.96 / 153.73 / 159.93 / ≈ 173.5° at +3 / +6 /
///   ±12 / +18 / +24 / +30 dB (Q 4 at +12: 149.95°). The pair's damping
///   `−cos θ` follows [`half_order_18_damping`].
///
/// The cascade it replaces (order ⌊N⌋ at 5/8 of the gain with order ⌈N⌉)
/// missed `curve-bell-1k-plus12-slope30` by 0.138 dB.
// curve-bell-1k-*-slope18 / -slope30, impulses of the
// 1 kHz renders. N ≥ 3.5 (42…90 dB/oct, not in
// the slope menu) INFERRED from the same rule.
fn half_order_bell(p: &mut Prototype, n: usize, gain_db: f64, qa: f64) {
    let (pairs, real) = half_order_sections(n);
    let big_n = 0.5 * n as f64;
    // Gain exponents of the pair and first-order radii (of G = 10^(gain/20)).
    let (e_pair, e_real) = if real {
        (1.0 / n as f64, 0.5 * (1.0 - 2.0 * pairs as f64 / big_n))
    } else {
        (0.25 / pairs as f64, 0.0)
    };
    let radius = |e: f64| 10f64.powf(gain_db * e / 20.0);
    let bw = 1.0 / qa;
    for k in 0..pairs {
        let theta = if n == 3 {
            (-half_order_18_damping(gain_db)).acos()
        } else {
            0.5 * PI + PI * (2 * k + 1) as f64 / n as f64
        };
        let mut zeros = [[0.0; 3]; 2];
        let mut count = 0;
        band_pair(theta, bw, radius(e_pair), &mut |num| {
            if let Some(slot) = zeros.get_mut(count) {
                *slot = num;
            }
            count += 1;
        });
        let mut j = 0;
        band_pair(theta, bw, 1.0 / radius(e_pair), &mut |den| {
            if let Some(num) = zeros.get(j) {
                p.push(Analog::new(*num, den));
            }
            j += 1;
        });
    }
    if real {
        let b = radius(e_real);
        p.push(Analog::new([1.0, bw * b, 1.0], [1.0, bw / b, 1.0]));
    }
}

/// Even Tilt (no slope, no Q): first-order steps with
/// poles at `FLAT_TILT_ANCHOR_HZ·2^(FLAT_TILT_PERIOD_OCT·k)` and zeros
/// `gain/12` octaves below, i.e. `gain/2` dB per step and a mean slope of
/// `gain/5` dB/oct; the line through the step centres crosses 0 dB at f0. A
/// cut is the boost inverted (zeros and poles swapped), as for the Tilt
/// Shelf (UNVERIFIED: no negative Even Tilt render).
// Fitted on curve-flattilt-1k-plus6: least-squares slope
// 1.2003 dB/oct, ripple ±0.035 dB with a 2.5-octave period.
fn flat_tilt(p: &mut Prototype, f0: f64, gain_db: f64) {
    if gain_db == 0.0 {
        return;
    }
    let width = gain_db.abs() / 12.0;
    for k in 0..FLAT_TILT_STEPS {
        let pole = FLAT_TILT_ANCHOR_HZ * (FLAT_TILT_PERIOD_OCT * k as f64).exp2();
        let zero = pole * (-width).exp2();
        let (num, den) = ([0.0, f0 / zero, 1.0], [0.0, f0 / pole, 1.0]);
        let (num, den) = if gain_db > 0.0 {
            (num, den)
        } else {
            (den, num)
        };
        p.push(Analog {
            num,
            den,
            kind: Kind::TiltStep,
        });
    }
    let first_centre = FLAT_TILT_ANCHOR_HZ * (-width / 2.0).exp2();
    let line = gain_db / 2.0 * ((f0 / first_centre).log2() / FLAT_TILT_PERIOD_OCT + 0.5);
    p.scale_db(-line);
}
