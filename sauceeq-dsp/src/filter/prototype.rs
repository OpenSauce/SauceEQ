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

use super::{Cache, MAX_SECTIONS, Unsupported};

/// The gain shapes between the steps (a child module: it builds sections as this one does).
#[path = "between.rs"]
mod between;
use crate::band::{BandParams, SLOPE_STEP_TOLERANCE, Shape, Slope};
use std::f64::consts::{FRAC_1_SQRT_2, LOG10_2, PI, SQRT_2};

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
    /// The 12 dB/oct Band Pass's one section: the five-condition rule
    /// with an exact zero at DC (`digital::band_pass`). Steeper
    /// Band Passes keep `Matched`.
    BandPass,
    /// A brickwall cut's sections: bilinear prewarped at f0 clamped to
    /// `brickwall::F_DESIGN_MAX`·fs under either design (`filter::digitise`).
    Brickwall,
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

/// The real order of a slope, 6 dB/oct per order (0…16), snapped to the 6 dB/oct step within
/// [`SLOPE_STEP_TOLERANCE`] (1e-4 dB/oct, ≈ 1.67e-5 of an order: the slope text's own "on a
/// step" window), so a step a few `f32` ulps off is exactly an integer and runs the step's
/// design, bit for bit; `None` below 0 or above 96 dB/oct (after the snap).
// Fitted on curve-lc-80-slope{6..96}: Butterworth of order
// slope/6, −3.01 dB at f0. 30 dB/oct (order 5):
// curve-lc-80-slope30, curve-lc-8k-30-q1; UNVERIFIED for shelves.
pub fn order_for_slope(db_per_oct: f32) -> Option<f64> {
    let n = f64::from(db_per_oct) / 6.0;
    let r = n.round();
    let n = if (n - r).abs() < SLOPE_STEP_TOLERANCE / 6.0 {
        r
    } else {
        n
    };
    (0.0..=16.0).contains(&n).then_some(n)
}

/// The in-between position eased inside each step of `step` orders: `⌊n⌋ + s(t)` in steps,
/// `s(t) = 3t² − 2t³` (`s(0) = 0`, `s(½) = ½`, `s(1) = 1`, flat at both ends). A step and a
/// midpoint are unchanged; the design approaches every step quadratically, not linearly (no
/// cliff in the stop band just below a step). The cuts' steps are 1 (6 dB/oct), Notch and Band
/// Pass ½ (6 dB/oct of N = slope/12).
pub fn eased_order(n: f64, step: f64) -> f64 {
    let u = n / step;
    let k = u.floor();
    let t = u - k;
    (k + t * t * (3.0 - 2.0 * t)) * step
}

/// The cut's Q factor on its first root pair at the real order `n` (eased): `1 + (Q − 1)(n − 1)`
/// between 6 and 12 dB/oct, `Q` from 12 (the integer orders' rule), 1 at and below 6 (no Q).
pub fn cut_q_factor(q: f64, n: f64) -> f64 {
    if n <= 1.0 {
        1.0
    } else if n < 2.0 {
        1.0 + (q - 1.0) * (n - 1.0)
    } else {
        q
    }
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

/// Even Tilt: the pole of step `k` in Hz.
pub(super) fn flat_tilt_pole(k: usize) -> f64 {
    FLAT_TILT_ANCHOR_HZ * (FLAT_TILT_PERIOD_OCT * k as f64).exp2()
}

/// Band Pass 6 dB/oct (N = ½, `band_pass_ladder`): the ladder's steps `K`, each one LP pole and
/// one LP zero. MEASURED ("the Band Pass 6 ladder's anchor and end"):
/// `curve-bp-3k-q4-slope6` decays to DC −45.0000 dB with one tail pole at 1.46484 Hz, the K 6
/// ladder's slowest (f0·Qₐ/2^12.5); K 4 / 5 / 7 miss it by 8.0 / 1.5 / 7.7e-2 dB, K 6 by
/// 2.1e-2 dB at f0; `curve-bp-100-q1-slope6` K 6 2.5e-5 dB (K 5 3.5e-3, K 7 6.5e-4). A
/// K 8 ladder (one render could not test it) is ruled out.
pub const BP6_STEPS: usize = 6;
const _: () = assert!(BP6_STEPS == 6 && BP6_STEPS <= MAX_SECTIONS);
/// Band Pass 6: octaves between the ladder's poles (LP, `r = 2^2.5`). MEASURED (the odd-slope
/// fit for Band Pass 6: free fit r 5.6523 = 2.4988 oct on `curve-bp-1k-q1-slope6`, then fixed at
/// 2.5 with 9.4e-4 dB; the local slope ripples with a 2.5-octave period, minima 5.7 / 32 Hz).
pub const BP6_PERIOD_OCT: f64 = 2.5;
const _: () = assert!(BP6_PERIOD_OCT > 2.49 && BP6_PERIOD_OCT < 2.51);
/// Band Pass 6: each zero sits `δ` periods above its pole, `δ = 3/(20·log10 2)`: one period falls
/// exactly 3.000 dB per octave (each step −7.5 dB). MEASURED (the odd-slope fit: free fit δ 0.4983;
/// δ = ½ misses the render by 6.3e-2 dB at 10 Hz, this δ by 9.3e-5 dB up to f0).
pub const BP6_ZERO_OFFSET: f64 = 3.0 / (20.0 * LOG10_2);
const _: () = assert!(BP6_ZERO_OFFSET > 0.4982 && BP6_ZERO_OFFSET < 0.4984);
/// Band Pass 6: the LP poles `2^(BP6_PERIOD_OCT·k)`, `k = 0 … BP6_STEPS − 1`, exact (the first
/// at the LP corner, p₀ = 1: in the odd-slope fit the 3 kHz Q 4 tail pole scales with f0 and Qₐ, a
/// Hz anchor would put it at 125 / 22.1 / 3.9 Hz). `ladder_table` checks it.
const BP6_POLES: [f64; BP6_STEPS] = [
    1.0,
    4.0 * SQRT_2,
    32.0,
    128.0 * SQRT_2,
    1024.0,
    4096.0 * SQRT_2,
];
/// Band Pass 6: every step's gain at DC and above its zero, `pₖ/zₖ = 2^(−BP6_PERIOD_OCT·δ)` =
/// `10^(−3/8)` (−7.5 dB). `ladder_table` checks it against `BP6_ZERO_OFFSET`.
const BP6_STEP_GAIN: f64 = 0.421_696_503_428_582_2;
const _: () = assert!(BP6_STEP_GAIN > 0.421_696 && BP6_STEP_GAIN < 0.421_697);

/// The prototype order of `band`'s slope (6 dB/oct per order; 0 for Even Tilt, which has no
/// slope), or why it has no design. These are the only ways [`sections`] fails, so a band's
/// [`Unsupported`] status depends on its shape and slope alone. Every shape designs at every
/// slope from 0 to 96 dB/oct, the Bell from 12 (between two steps the gain shapes interpolate the
/// two steps' designs, `between`).
pub fn slope_order(band: &BandParams) -> Result<f64, Unsupported> {
    let slope_err = || match band.slope {
        Slope::Brickwall => Unsupported::Brickwall,
        Slope::DbPerOct(s) => Unsupported::Slope(s),
    };
    if band.shape == Shape::FlatTilt {
        return Ok(0.0);
    }
    let n = match band.slope {
        Slope::DbPerOct(s) => order_for_slope(s).ok_or_else(slope_err)?,
        // The elliptic brickwall, a cut only (`super::brickwall`).
        Slope::Brickwall if matches!(band.shape, Shape::LowCut | Shape::HighCut) => {
            return Ok(super::brickwall::ORDER as f64);
        }
        Slope::Brickwall => return Err(slope_err()),
    };
    match band.shape {
        // A Bell needs order 2 (12 dB/oct) at least (`sections`).
        Shape::Bell if n < 2.0 => Err(slope_err()),
        _ => Ok(n),
    }
}

/// The band's analog sections. Gain is ignored by shapes without gain.
pub fn sections(band: &BandParams) -> Result<Prototype, Unsupported> {
    sections_cached(band, &mut Cache::new())
}

/// [`sections`], reading the pure calls it repeats (stage Qs, root-pair
/// angles, Even Tilt poles) from `cache`: the same result for any cache.
pub(super) fn sections_cached(
    band: &BandParams,
    cache: &mut Cache,
) -> Result<Prototype, Unsupported> {
    let order = slope_order(band)?;
    let mut p = Prototype {
        len: 0,
        s: [Analog::UNITY; MAX_SECTIONS],
    };
    let gain_shape = matches!(
        band.shape,
        Shape::Bell | Shape::LowShelf | Shape::HighShelf | Shape::TiltShelf | Shape::AllPass
    );
    // The gain shapes between two steps: the two steps' designs interpolated at the eased
    // position (`between`); a step runs its own design below, bit for bit.
    let order = if gain_shape {
        eased_order(order, 1.0)
    } else {
        order
    };
    if gain_shape && order.fract() != 0.0 {
        between::sections(&mut p, band, order, cache);
        return Ok(p);
    }
    // Integral for every shape but the cuts, Notch and Band Pass (`slope_order`, above).
    let n = order as usize;
    match band.shape {
        Shape::Bell => {
            // Slope S → an Orfanidis Butterworth
            // equaliser of order N = S/12 (`bell`); fitted at 24, 48 and
            // 96, 36 and 72 INFERRED from the family. A half-integer N (18,
            // 30 dB/oct) is the same construction at the fractional order
            // (`half_order_bell`). A slope between two steps interpolates
            // their designs (`between`).
            let qa = bell_section_q(band.q);
            if n == 2 {
                // One section with its own digital rule
                bell(&mut p, 1, band.gain_db, qa, cache);
                p.s[0].kind = Kind::Bell;
            } else if n.is_multiple_of(2) {
                // n/2 biquads: 96 dB/oct is MAX_SECTIONS.
                bell(&mut p, n / 2, band.gain_db, qa, cache);
            } else {
                // Two biquads per root pair plus one for a first-order
                // root: 18 → 2, 30 → 3, …, 90 → 8 (`half_order_sections`).
                half_order_bell(&mut p, n, band.gain_db, qa, cache);
            }
        }
        Shape::LowCut | Shape::HighCut => {
            let high = band.shape == Shape::LowCut;
            if band.slope == Slope::Brickwall {
                // Its fixed table, before `n` (12) could reach the Butterworth loop.
                super::brickwall::sections(high)
                    .into_iter()
                    .for_each(|a| p.push(a));
                return Ok(p);
            }
            // Between two steps: rule (e) from 6 dB/oct, the ladder below (`cut_between`); a
            // step runs the Butterworth below, bit for bit.
            let order = eased_order(order, 1.0);
            if order.fract() != 0.0 {
                cut_between(&mut p, order, band.q, high, cache);
                return Ok(p);
            }
            let n = order as usize;
            for k in 0..n / 2 {
                // Fitted on curve-lc-80-24-q{0.5,2,5}: Q
                // scales the highest-Q stage only; ≤ 0.0012 dB; other orders
                // UNVERIFIED)
                let q = cache.butterworth_q(n, k) * if k == 0 { band.q } else { 1.0 };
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
            shelf(&mut p, n, band.gain_db, band.q, high, cache);
        }
        Shape::TiltShelf => {
            // Fitted on curve-tilt-1k-{plus,minus}6-q1:
            // the order-2 Butterworth high shelf of gain 2·G, scaled by −G,
            // ≤ 0.0005 dB analog; free-fit section Q 0.70711 at Q 1).
            // UNVERIFIED: Q ≠ 1 (the shelf rule is assumed), slopes ≠ 12.
            shelf(&mut p, n, 2.0 * band.gain_db, band.q, true, cache);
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
            // 0 dB/oct is flat, as for the cuts (curve-lc-80-slope0). The odd
            // list entries (`slope_order`): Notch 6 is the
            // 12 dB/oct Notch bit for bit ("index
            // clamps": curve-notch-1k-q1-slope6 / -q4-slope6 from the
            // impulse), 18 and 30 the half orders (`half_order_band`), Band Pass 6 the ladder
            // (`band_pass_ladder`).
            // Between two steps (the LP order N = slope/12, eased in steps of ½): the ladder
            // below N = 1 (`band_ladder_between`), rule (e) above (`half_order_band`). A Notch
            // below 12 dB/oct runs the 12.
            let notch = band.shape == Shape::Notch;
            let lp = eased_order(order / 2.0, 0.5);
            let lp = if notch { lp.max(1.0) } else { lp };
            let bw = 1.0 / band_q(band.q);
            if lp == 0.5 {
                band_pass_ladder(&mut p, bw);
                return Ok(p);
            }
            if lp > 0.0 && lp < 1.0 {
                band_ladder_between(&mut p, lp, bw);
                return Ok(p);
            }
            if lp.fract() != 0.0 {
                half_order_band(&mut p, lp, bw, notch, cache);
                return Ok(p);
            }
            let n = 2 * lp as usize;
            band_transform(n / 2, bw, 1.0, cache, |den| {
                p.push(if notch {
                    // Zeros at ±j (f0), unity at DC.
                    let w2 = den[2];
                    Analog {
                        num: [w2, 0.0, w2],
                        den,
                        kind: Kind::Notch,
                    }
                } else {
                    // Unity at f0. The 12 dB/oct section is re-tagged
                    // `Kind::BandPass` (the rule in `digital::band_pass`);
                    // steeper ones stay (B): matched at DC (an exact zero),
                    // f0 and Nyquist.
                    Analog::new([0.0, bw, 0.0], den)
                });
            });
            if !notch && n == 2 {
                // The 12 dB/oct Band Pass's one section
                // takes the 12 dB/oct rule.
                p.s[0].kind = Kind::BandPass;
            }
        }
        Shape::AllPass => {
            // curve-allpass-1k-q{1,4}: 0.000 dB everywhere;
            // phase: the source impulses start 0.83100557 / 0.95489279 =
            // the bilinear all-pass's b0 with section Q = Q/√2, and cross
            // −180° at f0 exactly. Order slope/6 with
            // the cuts' Butterworth stage Qs (Q on the highest-Q stage) is
            // UNVERIFIED beyond 12 dB/oct.
            for k in 0..n / 2 {
                let q = cache.butterworth_q(n, k) * if k == 0 { band.q } else { 1.0 };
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
        Shape::FlatTilt => flat_tilt(&mut p, band.freq_hz, band.gain_db, cache),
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
fn shelf(p: &mut Prototype, n: usize, gain_db: f64, q: f64, high: bool, cache: &mut Cache) {
    let g = 10f64.powf(gain_db / 20.0);
    let rz = g.powf(0.5 / n.max(1) as f64);
    let rp = 1.0 / rz;
    for k in 0..n / 2 {
        let q = cache.butterworth_q(n, k) * if k == 0 { cache.shelf_q_factor(q) } else { 1.0 };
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
fn band_transform(n: usize, bw: f64, r: f64, cache: &mut Cache, mut push: impl FnMut([f64; 3])) {
    for k in 0..n.div_ceil(2) {
        if 2 * k + 1 == n {
            push([1.0, bw * r, 1.0]);
            continue;
        }
        let theta = PI * (2 * k + n + 1) as f64 / (2 * n) as f64;
        band_pair(cache.sin_cos(k, theta), bw, r, &mut push);
    }
}

/// The two sections `[1, d1, d2]` that `s_lp = (s² + 1)/(bw·s)` makes of
/// the low-pass root pair at radius `r` and angle `theta` (from the
/// positive real axis, in the left half plane): the roots of
/// `s² − bw·p·s + 1` for `p = r·e^{jθ}`, each with its conjugate (the `+`
/// branch, then the `−` branch). `(pi, pr)` = `theta.sin_cos()`.
fn band_pair((pi, pr): (f64, f64), bw: f64, r: f64, push: &mut impl FnMut([f64; 3])) {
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

/// Notch (`notch`) or Band Pass at a real LP order `N > 1` off the integers (`2N` the slope in
/// 6 dB/oct steps: 18 and 30 dB/oct are N = 1.5 / 2.5; between the steps eased), LP prototype
/// (e) through the band transform:
/// - poles: the pairs `−e^{±jθk}`, `θk = π/2 + π·(2k + 1)/(2N)` from the positive real axis
///   (150° at 18, 126° at 30), for every `2k + 1 < N`, and a real pole at −1 when `⌈N⌉` is odd
///   (30), all on `|p| = 1`;
/// - one real zero `−z0` with `|H(j)|² = ½`: `1/z0² = |D(j)|²/2 − 1`, `|D(j)|² = ∏ 4·cos²θk`
///   (× 2 for the real pole) — `z0 = √2` at 18, `φ` at 30; `H(0) = 1`.
///
/// Band Pass (`p = Qₐ(s + 1/s)`): `[0, bw, 0]` over each section, `[1/z0, bw, 1/z0]` over the
/// zero's; unity at f0. Notch (`p = 1/(Qₐ(s + 1/s))`): `[1, 0, 1]` over each section (zeros at
/// f0, `Kind::Notch`), `[1, bw/z0, 1]` over the zero's (`Kind::Matched`); every numerator scaled
/// by its section's `den[2]` (unity at DC per section, as the integer orders' notch sections).
/// The zero takes the newborn slot's section, never chosen by comparing radii at run time (the
/// pairing cannot flip with Q or f0): the real pole's for `N ∈ (2j, 2j + 1)` (30 dB/oct), else
/// the last pair's first pushed (`band_pair`'s `+` branch, the root inside `|s| = 1` for every
/// `bw > 0`; 18 dB/oct). At its birth (`z0 → 1`) that section is the identity where `bw < 2`.
/// Measured with the zero on the first pair (Notch 3k 30 0.0717 dB, 0.1723 / 0.1138 the other
/// two placements; Band Pass within 0.002 dB); 30's zero moved to the real pole so the design
/// is continuous above 24 dB/oct.
// The rule found on curve-notch-1k-q4-slope30 2.4e-4 dB and six
// Notch / Band Pass 18 / 30 renders up to f0; the digital realisation above f0 is not found.
fn half_order_band(p: &mut Prototype, lp: f64, bw: f64, notch: bool, cache: &mut Cache) {
    let (pairs, real) = e_sections(lp);
    let m = 2.0 * lp;
    let mut d_sq = if real { 2.0 } else { 1.0 };
    let mut angles = [(0.0, 0.0); MAX_SECTIONS / 2];
    for (k, slot) in angles.iter_mut().enumerate().take(pairs) {
        let theta = 0.5 * PI + PI * (2 * k + 1) as f64 / m;
        *slot = cache.sin_cos(k, theta);
        d_sq *= 4.0 * slot.1 * slot.1;
    }
    // Clamped at 0: at a step (never reached here) the zero is at infinity.
    let inv_z0 = (0.5 * d_sq - 1.0).max(0.0).sqrt();
    let section = |zero: bool, den: [f64; 3]| {
        let (num, kind) = match (notch, zero) {
            (true, true) => ([1.0, bw * inv_z0, 1.0], Kind::Matched),
            (true, false) => ([1.0, 0.0, 1.0], Kind::Notch),
            (false, true) => ([inv_z0, bw, inv_z0], Kind::Matched),
            (false, false) => ([0.0, bw, 0.0], Kind::Matched),
        };
        let num = if notch { num.map(|c| c * den[2]) } else { num };
        Analog { num, den, kind }
    };
    for (k, &sin_cos) in angles.iter().enumerate().take(pairs) {
        // The newborn pair (the last, when there is no real pole) carries the zero on its first
        // pushed section.
        let mut zero = !real && k + 1 == pairs;
        band_pair(sin_cos, bw, 1.0, &mut |den| {
            p.push(section(zero, den));
            zero = false;
        });
    }
    if real {
        p.push(section(true, [1.0, bw, 1.0]));
    }
}

/// Rule (e)'s LP sections at the real order `n ≥ 1`: `(pairs, real)` — a root pair for every
/// `2k + 1 < n`, and a real root when `⌈n⌉` is odd.
fn e_sections(n: f64) -> (usize, bool) {
    let pairs = (0..MAX_SECTIONS)
        .take_while(|&k| ((2 * k + 1) as f64) < n)
        .count();
    (pairs, n.ceil() as usize % 2 == 1)
}

/// Low Cut (`high`) or High Cut at a real order `n` between two steps (eased, `n` not an
/// integer), from the LP prototype:
/// - `n > 1`, rule (e): the pairs `−e^{±jφk}`, `φk = (π/2)(1 − (2k + 1)/n)` from the negative
///   real axis, for every `2k + 1 < n`, a real pole at −1 when `⌈n⌉` is odd, and one real zero
///   `−z0` with `|H(j)|² = ½` at Q 1: `1/z0² = |D(j)|²/2 − 1`, `|D(j)|² = ∏ 4·cos²φk` (× 2 for
///   the real pole), from the Q 1 poles. At an integer `n` this is the Butterworth exactly. The
///   first pair's Q is multiplied by [`cut_q_factor`]; while `n < 2` (the first pair is the
///   newborn one) the zero moves with it, to `−c·z0`. The zero sits in the newborn slot's
///   section: the real pole for `n ∈ (2j, 2j + 1)`, the last pair for `n ∈ (2j + 1, 2j + 2)`;
///   at its birth that section is `(1 + s/z0)/(1 + s)` with `z0 → 1`, the identity. Sections in
///   the integer orders' order: pairs by `k`, then the real pole.
/// - `n < 1`, the ladder (`cut_ladder`).
fn cut_between(p: &mut Prototype, n: f64, q: f64, high: bool, cache: &mut Cache) {
    if n < 1.0 {
        cut_ladder(p, n, high);
        return;
    }
    let (pairs, real) = e_sections(n);
    let mut d_sq = if real { 2.0 } else { 1.0 };
    let mut damping = [0.0; MAX_SECTIONS];
    for (k, slot) in damping.iter_mut().enumerate().take(pairs) {
        let phi = 0.5 * PI * (1.0 - (2 * k + 1) as f64 / n);
        let cos = cache.sin_cos(k, phi).1;
        *slot = 2.0 * cos;
        d_sq *= 4.0 * cos * cos;
    }
    let c = cut_q_factor(q, n);
    let inv_z0 = (0.5 * d_sq - 1.0).max(0.0).sqrt();
    let a = if n < 2.0 { inv_z0 / c } else { inv_z0 };
    for (k, &d1) in damping.iter().enumerate().take(pairs) {
        let d1 = if k == 0 { d1 / c } else { d1 };
        let zero = !real && k + 1 == pairs;
        let num = match (high, zero) {
            (true, false) => [1.0, 0.0, 0.0],
            (true, true) => [1.0, a, 0.0],
            (false, false) => [0.0, 0.0, 1.0],
            (false, true) => [0.0, a, 1.0],
        };
        p.push(Analog::new(num, [1.0, d1, 1.0]));
    }
    if real {
        let num = if high { [0.0, 1.0, a] } else { [0.0, a, 1.0] };
        p.push(Analog::new(num, [0.0, 1.0, 1.0]));
    }
}

/// The cut ladder's steps (`cut_ladder`).
pub const CUT_LADDER_STEPS: usize = 4;
const _: () = assert!(CUT_LADDER_STEPS == 4 && CUT_LADDER_STEPS <= MAX_SECTIONS);

/// The ladders' zero offset at the real order `n ∈ [0, 1]` in periods: `δ(n) = n − a·n(1 − n)`,
/// `a = (½ − δ₆)/¼` so `δ(0) = 0` (every zero on its pole: flat), `δ(½) = δ₆` =
/// [`BP6_ZERO_OFFSET`] (Band Pass 6) and `δ(1) = 1` (zero `k` on pole `k + 1`).
pub fn ladder_offset(n: f64) -> f64 {
    let a = (0.5 - BP6_ZERO_OFFSET) / 0.25;
    n - a * n * (1.0 - n)
}

/// Low Cut (`high`) or High Cut below 6 dB/oct (`n ∈ (0, 1)`, eased): the LP ladder
/// `H(s) = ∏ₖ (1 + s/zₖ)/(1 + s/pₖ)`, `pₖ = 2^(BP6_PERIOD_OCT·k)` from f0 up,
/// `zₖ = pₖ·2^(BP6_PERIOD_OCT·δ)` ([`ladder_offset`]), [`CUT_LADDER_STEPS`] first-order
/// sections, the last zero × `1/(1 − n)` (at `n → 1` it leaves for infinity and the ladder ends
/// as the 6 dB/oct cut). No Q.
fn cut_ladder(p: &mut Prototype, n: f64, high: bool) {
    let ratio = (BP6_PERIOD_OCT * ladder_offset(n)).exp2();
    for k in 0..CUT_LADDER_STEPS {
        let pole = (BP6_PERIOD_OCT * k as f64).exp2();
        let end = if k + 1 == CUT_LADDER_STEPS {
            1.0 - n
        } else {
            1.0
        };
        let (inv_p, inv_z) = (1.0 / pole, end / (pole * ratio));
        p.push(if high {
            Analog::new([0.0, 1.0, inv_z], [0.0, 1.0, inv_p])
        } else {
            Analog::new([0.0, inv_z, 1.0], [0.0, inv_p, 1.0])
        });
    }
}

/// Band Pass below 12 dB/oct off the 6 (`lp ∈ (0, 1)`, `lp ≠ ½`, eased): `band_pass_ladder`'s
/// sections with the offset [`ladder_offset`]`(lp)` (step gain `2^(−BP6_PERIOD_OCT·δ)`) and, above
/// ½, the last zero × `1/(1 − t)`, `t = (lp − ½)/½`: at `lp → 1` it leaves for infinity and the
/// ladder ends as the 12 dB/oct Band Pass `1/(1 + P)`.
fn band_ladder_between(p: &mut Prototype, lp: f64, bw: f64) {
    let gain = (-BP6_PERIOD_OCT * ladder_offset(lp)).exp2();
    let end = if lp > 0.5 {
        1.0 - (lp - 0.5) / 0.5
    } else {
        1.0
    };
    for (k, pole) in BP6_POLES.into_iter().enumerate() {
        let g = if k + 1 == BP6_STEPS { gain * end } else { gain };
        let d1 = pole * bw;
        p.push(Analog::new([g, d1, g], [1.0, d1, 1.0]));
    }
}

/// Band Pass 6 dB/oct (N = ½): an LP ladder ("N < 1: the ladder")
/// `H(P) = ∏ₖ (1 + P/zₖ)/(1 + P/pₖ)`, `pₖ` = [`BP6_POLES`], `zₖ = pₖ·2^(BP6_PERIOD_OCT·δ)`, through
/// the band transform `P = Qₐ(s + 1/s)`: per step the section
/// `(pₖ/zₖ)·(s² + zₖ·bw·s + 1)/(s² + pₖ·bw·s + 1)` = `[g, pₖ·bw, g] / [1, pₖ·bw, 1]`,
/// `g` = [`BP6_STEP_GAIN`], `bw = 1/Qₐ`. Unity at f0 (P = 0), `g^K` = −45 dB at DC and ∞, skirts of
/// 3 dB/oct; `BP6_STEPS` sections at every f0 and Q (a glide never changes the count). Every
/// section is (B) (`Kind::Matched`), as the steeper Band Passes': the digital realisation is
/// not found (≤ 6e-5 dB up to f0, then +1.3 dB at fs/2 at
/// 9 dB/oct). INFERRED: the realisation and the cascade order (k ascending).
// The ladder found on curve-bp-1k-q1-slope6 9.4e-4 dB, ≤ f0 9.3e-5;
// curve-bp-3k-q4-slope6 and curve-bp-100-q1-slope6 fix the anchor and K.
fn band_pass_ladder(p: &mut Prototype, bw: f64) {
    for pole in BP6_POLES {
        let d1 = pole * bw;
        p.push(Analog::new(
            [BP6_STEP_GAIN, d1, BP6_STEP_GAIN],
            [1.0, d1, 1.0],
        ));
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
fn bell(p: &mut Prototype, n: usize, gain_db: f64, qa: f64, cache: &mut Cache) {
    let b = 10f64.powf(gain_db / (40.0 * n as f64));
    let bw = 1.0 / qa;
    let mut zeros = [[0.0; 3]; MAX_SECTIONS];
    let mut count = 0;
    band_transform(n, bw, b, cache, |num| {
        if let Some(slot) = zeros.get_mut(count) {
            *slot = num;
        }
        count += 1;
    });
    let mut k = 0;
    band_transform(n, bw, 1.0 / b, cache, |den| {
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
fn half_order_bell(p: &mut Prototype, n: usize, gain_db: f64, qa: f64, cache: &mut Cache) {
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
    // Every pair's zeros and poles take `radius(e_pair)`: once per call.
    let pair_radius = radius(e_pair);
    for k in 0..pairs {
        let theta = if n == 3 {
            (-half_order_18_damping(gain_db)).acos()
        } else {
            0.5 * PI + PI * (2 * k + 1) as f64 / n as f64
        };
        let sin_cos = cache.sin_cos(k, theta);
        let mut zeros = [[0.0; 3]; 2];
        let mut count = 0;
        band_pair(sin_cos, bw, pair_radius, &mut |num| {
            if let Some(slot) = zeros.get_mut(count) {
                *slot = num;
            }
            count += 1;
        });
        let mut j = 0;
        band_pair(sin_cos, bw, 1.0 / pair_radius, &mut |den| {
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
fn flat_tilt(p: &mut Prototype, f0: f64, gain_db: f64, cache: &mut Cache) {
    if gain_db == 0.0 {
        return;
    }
    let width = gain_db.abs() / 12.0;
    // Every step's zero sits `width` octaves below its pole: one `exp2` per
    // call.
    let zero_ratio = (-width).exp2();
    for k in 0..FLAT_TILT_STEPS {
        let pole = cache.flat_tilt_pole(k);
        let zero = pole * zero_ratio;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shelf_exponent_is_ln32_over_ln1600() {
        assert!((SHELF_Q_EXPONENT - 32f64.ln() / 1600f64.ln()).abs() < 1e-15);
        // Measured free-fit section Qs (curve-ls-200-plus6-q0.5 / -q2)
        // within 0.1 %.
        for (q, fitted) in [(0.5, 0.51066), (2.0, 0.97925)] {
            let rule = shelf_q_factor(q) * butterworth_q(2, 0);
            assert!((rule / fitted - 1.0).abs() < 1e-3, "{q}: {rule}");
        }
    }

    #[test]
    fn butterworth_qs() {
        // Standard tables: order 4 = 1.3066, 0.5412; order 3 = 1.0.
        assert!((butterworth_q(4, 0) - 1.306_563).abs() < 1e-6);
        assert!((butterworth_q(4, 1) - 0.541_196).abs() < 1e-6);
        assert!((butterworth_q(3, 0) - 1.0).abs() < 1e-12);
        assert!((butterworth_q(2, 0) - FRAC_1_SQRT_2).abs() < 1e-12);
    }

    #[test]
    fn slope_orders() {
        assert_eq!(order_for_slope(6.0), Some(1.0));
        assert_eq!(order_for_slope(96.0), Some(16.0));
        assert_eq!(order_for_slope(0.0), Some(0.0));
        assert_eq!(order_for_slope(30.0), Some(5.0));
        // A real order between the steps; snapped to the step within 1e-4 dB/oct (the slope
        // text's window, SLOPE_STEP_TOLERANCE).
        assert_eq!(order_for_slope(7.7), Some(f64::from(7.7f32) / 6.0));
        assert_eq!(order_for_slope(12.000_004), Some(2.0));
        assert_eq!(order_for_slope(12.000_05), Some(2.0));
        assert_eq!(order_for_slope(11.999_95), Some(2.0));
        assert_eq!(order_for_slope(12.001), Some(f64::from(12.001f32) / 6.0));
        assert_eq!(order_for_slope(-0.1), None);
        assert_eq!(order_for_slope(96.001), None);
        // One f32 ulp above 96 is the step, not out of range.
        assert_eq!(
            order_for_slope(f32::from_bits(96f32.to_bits() + 1)),
            Some(16.0)
        );
    }

    // A slope one f32 ulp off 72 or 96 dB/oct (host index noise: one ulp of 96 is 7.6e-6 dB/oct)
    // designs bit for bit as the step, on every shape that has the step and both designs — what
    // the slope text shows as the step is what plays.
    #[test]
    fn a_step_one_ulp_off_designs_as_the_step() {
        use crate::filter::{Design, design};
        let shapes = [
            Shape::Bell,
            Shape::LowShelf,
            Shape::LowCut,
            Shape::HighShelf,
            Shape::HighCut,
            Shape::Notch,
            Shape::BandPass,
            Shape::TiltShelf,
            Shape::AllPass,
        ];
        for step in [72f32, 96f32] {
            let off = [
                f32::from_bits(step.to_bits() - 1),
                f32::from_bits(step.to_bits() + 1),
            ];
            for shape in shapes {
                let at = |s: f32| BandParams {
                    slope: Slope::DbPerOct(s),
                    gain_db: 6.0,
                    q: 2.0,
                    ..BandParams::default_for(shape)
                };
                for s in off {
                    assert_ne!(s, step);
                    for d in Design::ALL {
                        for fs in [44_100.0, 96_000.0] {
                            assert_eq!(
                                design(&at(s), d, fs),
                                design(&at(step), d, fs),
                                "{shape:?} {s} {d:?} {fs}"
                            );
                        }
                    }
                }
            }
        }
    }

    // The ease: steps and midpoints unchanged, flat at both ends of a step (literals: s(¼) =
    // 0.15625, s(¾) = 0.84375).
    #[test]
    fn eased_order_steps_and_midpoints() {
        for (n, step, want) in [
            (2.0, 1.0, 2.0),
            (2.5, 1.0, 2.5),
            (2.25, 1.0, 2.15625),
            (2.75, 1.0, 2.84375),
            (1.25, 0.5, 1.25),
            (1.125, 0.5, 1.078125),
            (0.0, 0.5, 0.0),
        ] {
            assert_eq!(eased_order(n, step), want, "{n} in steps of {step}");
        }
        // Quadratic approach: 1e-4 below a step lands 3e-8 below it.
        assert!((eased_order(2.0 - 1e-4, 1.0) - (2.0 - 3e-8)).abs() < 1e-11);
    }

    fn analog_db(shape: Shape, slope: f32, db: f64, q: f64, x: f64) -> f64 {
        let band = BandParams {
            shape,
            slope: Slope::DbPerOct(slope),
            freq_hz: 1000.0,
            gain_db: db,
            q,
            enabled: true,
        };
        let p = sections(&band).unwrap();
        p.as_slice()
            .iter()
            .map(|a| 10.0 * a.magnitude_sq(x).log10())
            .sum()
    }

    // The analog prototypes against overlay rows where the
    // digital design adds nothing (≤ 0.001 dB there). Literals are the
    // overlay values: curve-notch-3k-q1 and -q1-slope24 at 1000.0 Hz (x =
    // 1/3), curve-bp-1k-q1 at 100.0 Hz, curve-tilt-1k-plus6-q1 at 749.9 Hz
    // (x = 10^(−0.125)).
    #[test]
    fn analog_matches_overlay_rows() {
        use Shape::{BandPass, Notch, TiltShelf};
        let cases = [
            (Notch, 12.0, 0.0, 1.0 / 3.0, -1.076),
            (Notch, 24.0, 0.0, 1.0 / 3.0, -0.331),
            (BandPass, 12.0, 0.0, 0.1, -16.990),
            (TiltShelf, 12.0, 6.0, 10f64.powf(-0.125), -2.793),
            (TiltShelf, 12.0, 6.0, 10f64.powf(0.125), 2.793),
        ];
        for (shape, slope, db, x, want) in cases {
            let got = analog_db(shape, slope, db, 1.0, x);
            assert!((got - want).abs() < 1e-3, "{shape:?} {slope} {x}: {got}");
        }
        // The band transform keeps the order: n sections, peak 0 dB at f0.
        for n in [1, 2, 3, 4, 8] {
            let mut count = 0;
            band_transform(n, 2f64.sqrt(), 1.0, &mut Cache::new(), |_| count += 1);
            assert_eq!(count, n);
        }
        assert!(analog_db(BandPass, 96.0, 0.0, 0.3, 1.0).abs() < 1e-9);
    }

    // The step layout is the free fit to curve-flattilt-1k-plus6
    // (period 2.5004 oct, width 0.4986 oct at +6 dB, lowest pole 9.96 Hz):
    // mean slope +6/5 dB/oct through 0 dB at f0, and ±30 dB telescopes to a
    // single 6 dB/oct step.
    #[test]
    fn flat_tilt_layout() {
        assert!((FLAT_TILT_PERIOD_OCT - 2.5004).abs() < 0.01);
        assert!((FLAT_TILT_ANCHOR_HZ - 9.96).abs() < 0.1);
        let at = |db: f64, hz: f64| analog_db(Shape::FlatTilt, 12.0, db, 1.0, hz / 1000.0);
        // Over two whole periods (5 octaves; the ripple cancels but for the
        // run's ends, 0.019 dB): 6 dB at +6.
        let span = at(6.0, 1000.0 * 32f64.sqrt()) - at(6.0, 1000.0 / 32f64.sqrt());
        assert!((span - 6.0).abs() < 0.03, "{span}");
        assert!(at(6.0, 1000.0).abs() < 0.04, "{}", at(6.0, 1000.0));
        // At +30 dB each zero lands on the previous pole: one step from
        // 1.7678 Hz to 57 926 Hz, (1 + s/z)/(1 + s/p).
        let step =
            |f: f64| 10.0 * ((1.0 + (f / 1.7678).powi(2)) / (1.0 + (f / 57_926.0).powi(2))).log10();
        for (lo, hi) in [(20.0, 40.0), (1000.0, 2000.0), (8000.0, 16_000.0)] {
            let got = at(30.0, hi) - at(30.0, lo);
            let want = step(hi) - step(lo);
            assert!((got - want).abs() < 1e-4, "{lo}: {got} vs {want}");
        }
    }

    fn band_at(shape: Shape, slope: f32, hz: f64, q: f64) -> BandParams {
        BandParams {
            shape,
            slope: Slope::DbPerOct(slope),
            freq_hz: hz,
            gain_db: 0.0,
            q,
            enabled: true,
        }
    }

    // Exactly which Notch / Band Pass slopes design: every slope from 0 to 96 dB/oct, the odd
    // LP orders 42…90 and the fractions included (Band Pass 6 the ladder); above 96 and below 0
    // they are refused. The gain shapes design at every slope too (Bell from 12: below, a step or
    // not, it is refused).
    #[test]
    fn which_odd_slopes_design() {
        let mut slopes: Vec<f32> = (0..=16u8).map(|n| 6.0 * f32::from(n)).collect();
        slopes.extend([0.5, 7.7, 11.9, 15.0, 30.25, 42.0, 89.9, 95.9]);
        for slope in slopes {
            for shape in [Shape::Notch, Shape::BandPass] {
                let got = slope_order(&band_at(shape, slope, 1000.0, 1.0));
                assert_eq!(got, Ok(f64::from(slope) / 6.0), "{shape:?} {slope}");
            }
            for shape in [
                Shape::Bell,
                Shape::LowShelf,
                Shape::HighShelf,
                Shape::TiltShelf,
                Shape::AllPass,
            ] {
                let got = slope_order(&band_at(shape, slope, 1000.0, 1.0));
                let refused = shape == Shape::Bell && slope < 12.0;
                assert_eq!(got.is_err(), refused, "{shape:?} {slope}: {got:?}");
                if refused {
                    assert_eq!(got, Err(Unsupported::Slope(slope)));
                }
            }
        }
        for slope in [-0.5, 96.5, 100.0] {
            for shape in [Shape::Notch, Shape::BandPass, Shape::LowCut] {
                let got = slope_order(&band_at(shape, slope, 1000.0, 1.0));
                assert_eq!(got, Err(Unsupported::Slope(slope)), "{shape:?} {slope}");
            }
        }
    }

    /// The analog checks' tolerance: 1e-12, and 1e-11 at the Q range's ends, where `band_pair`'s
    /// root formula (shared with every integer order) cancels: measured ≤ 6e-12 at Q 40, ≤ 4e-13
    /// at Q 0.025, ≤ 1.1e-13 for Q 0.1 – 10.
    fn tolerance(q: f64) -> f64 {
        if (0.1..=10.0).contains(&q) {
            1e-12
        } else {
            1e-11
        }
    }

    /// Roots of `c0·s² + c1·s + c2` (`c0 ≠ 0`) as `(re, im)`.
    fn roots(c: [f64; 3]) -> [(f64, f64); 2] {
        let (b, c) = (c[1] / c[0], c[2] / c[0]);
        let disc = b * b - 4.0 * c;
        if disc >= 0.0 {
            let r = disc.sqrt();
            [(0.5 * (-b + r), 0.0), (0.5 * (-b - r), 0.0)]
        } else {
            let i = 0.5 * (-disc).sqrt();
            [(-0.5 * b, i), (-0.5 * b, -i)]
        }
    }

    /// `s + 1/s`.
    fn plus_inverse((re, im): (f64, f64)) -> (f64, f64) {
        let m = re * re + im * im;
        (re + re / m, im - im / m)
    }

    // "N ≥ 1, any slope: (e) with ⌈N⌉ poles": every
    // denominator root of Notch / Band Pass 18 and 30, mapped back through the band transform
    // (Band Pass p = Qₐ(s + 1/s), Notch p = 1/(Qₐ(s + 1/s))), lands on |p| = 1 at ±150° (18),
    // ±126° or −1 (30), within 1e-12 (`tolerance`); the zero section's two zeros land on −√2 (18) / −φ (30)
    // (z0² = 1/(|D(j)|²/2 − 1)), and only the newborn slot's section carries it: the pair's
    // first section at 18, the real pole's (the last) at 30, where the zero moved to the
    // newborn real pole.
    #[test]
    fn half_order_roots_map_to_the_lp_prototype() {
        let deg = PI / 180.0;
        for (slope, angles, z0, zi) in [
            (18.0, &[150.0][..], std::f64::consts::SQRT_2, 0),
            (30.0, &[126.0, 180.0][..], 1.618_033_988_749_895, 2),
        ] {
            for shape in [Shape::Notch, Shape::BandPass] {
                for q in [0.025, 0.1, 0.3, 0.707, 1.0, 4.0, 10.0, 40.0] {
                    let qa = q / 2f64.sqrt();
                    let tol = tolerance(q);
                    let to_p = |s: (f64, f64)| {
                        let (re, im) = plus_inverse(s);
                        let (re, im) = (qa * re, qa * im);
                        if shape == Shape::Notch {
                            let m = re * re + im * im;
                            (re / m, -im / m)
                        } else {
                            (re, im)
                        }
                    };
                    let p = sections(&band_at(shape, slope, 1000.0, q)).unwrap();
                    let secs = p.as_slice();
                    assert_eq!(secs.len(), if slope == 18.0 { 2 } else { 3 });
                    for a in secs {
                        for s in roots(a.den) {
                            let (re, im) = to_p(s);
                            assert!((re.hypot(im) - 1.0).abs() < tol, "{shape:?} {slope} Q {q}");
                            let at = im.atan2(re).abs();
                            assert!(
                                angles.iter().any(|&t| (at - t * deg).abs() < tol),
                                "{shape:?} {slope} Q {q}: {} deg",
                                at / deg
                            );
                        }
                    }
                    for (i, a) in secs.iter().enumerate() {
                        let plain = if shape == Shape::Notch {
                            a.num[1] == 0.0 && a.num[0] == a.num[2]
                        } else {
                            a.num[0] == 0.0 && a.num[2] == 0.0
                        };
                        assert_eq!(plain, i != zi, "{shape:?} {slope} Q {q}: section {i}");
                    }
                    for s in roots(secs[zi].num) {
                        let (re, im) = to_p(s);
                        assert!(
                            (re + z0).abs() < tol && im.abs() < tol,
                            "{shape:?} {slope} Q {q}: zero at {re} {im}"
                        );
                    }
                    // The zero section is the pair's lower root (inside |s| = 1) at every Q:
                    // the pairing cannot flip with Q (review condition 4).
                    assert!(secs[0].den[2] < 1.0 && secs[1].den[2] > 1.0, "Q {q}");
                }
            }
        }
    }

    // The levels (e) fixes. |H|² = ½ where the transform maps to |p| = 1 on the
    // imaginary axis (x − 1/x = ±1/Qₐ); Band Pass unity at f0, Notch unity at DC and an exact
    // null at f0. Measured literals (the renders where the digital side adds
    // ≤ 0.0015 dB): Band Pass 1 kHz Q 1 18 dB/oct at 10 Hz −39.998, 500 Hz −3.363 dB; Notch
    // 3 kHz Q 1 18 dB/oct at 1 kHz −0.765, 1.5 kHz −2.683 dB.
    #[test]
    fn half_order_levels() {
        for slope in [18.0, 30.0] {
            for q in [0.025, 0.3, 1.0, 4.0, 40.0] {
                let tol = tolerance(q);
                let inv_qa = 2f64.sqrt() / q;
                let edge = 0.5 * (inv_qa + (inv_qa * inv_qa + 4.0).sqrt());
                for shape in [Shape::Notch, Shape::BandPass] {
                    let p = sections(&band_at(shape, slope, 1000.0, q)).unwrap();
                    let sq = |x: f64| -> f64 {
                        p.as_slice().iter().map(|a| a.magnitude_sq(x)).product()
                    };
                    for x in [edge, 1.0 / edge] {
                        assert!(
                            (sq(x) - 0.5).abs() < tol,
                            "{shape:?} {slope} Q {q}: {}",
                            sq(x)
                        );
                    }
                    if shape == Shape::Notch {
                        assert!((sq(0.0) - 1.0).abs() < 1e-12, "DC {}", sq(0.0));
                        assert_eq!(sq(1.0), 0.0);
                    } else {
                        assert!((sq(1.0) - 1.0).abs() < 1e-12, "f0 {}", sq(1.0));
                    }
                }
            }
        }
        let db = |shape: Shape, hz: f64, f: f64| {
            let p = sections(&band_at(shape, 18.0, hz, 1.0)).unwrap();
            p.as_slice()
                .iter()
                .map(|a| 10.0 * a.magnitude_sq(f / hz).log10())
                .sum::<f64>()
        };
        for (shape, hz, f, want) in [
            (Shape::BandPass, 1000.0, 10.0, -39.998),
            (Shape::BandPass, 1000.0, 500.0, -3.363),
            (Shape::Notch, 3000.0, 1000.0, -0.765),
            (Shape::Notch, 3000.0, 1500.0, -2.683),
        ] {
            let got = db(shape, hz, f);
            assert!(
                (got - want).abs() < 0.003,
                "{shape:?} {hz} at {f} Hz: {got}"
            );
        }
    }

    // Notch index 1 runs the 12 dB/oct Notch bit
    // for bit, Q 1 and Q 4: Notch 6's prototype and digital design are Notch 12's, bit for bit,
    // over f0 × Q × rate and both designs.
    #[test]
    fn notch_6_is_notch_12_bit_for_bit() {
        use crate::filter::{Design, design};
        let mut count = 0;
        for k in 0..=24 {
            let hz = (10.0 * 2f64.powf(f64::from(k) / 2.0)).min(30_000.0);
            for q in [0.025, 0.3, 1.0, 4.0, 40.0] {
                let (six, twelve) = (
                    band_at(Shape::Notch, 6.0, hz, q),
                    band_at(Shape::Notch, 12.0, hz, q),
                );
                let (a, b) = (sections(&six).unwrap(), sections(&twelve).unwrap());
                assert_eq!(format!("{:?}", a.as_slice()), format!("{:?}", b.as_slice()));
                for fs in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
                    for d in Design::ALL {
                        let (x, y) = (
                            design(&six, d, fs).unwrap(),
                            design(&twelve, d, fs).unwrap(),
                        );
                        let bits = |s: &crate::filter::Biquad| {
                            [s.b0, s.b1, s.b2, s.a1, s.a2].map(f64::to_bits)
                        };
                        assert!(
                            x.as_slice()
                                .iter()
                                .map(bits)
                                .eq(y.as_slice().iter().map(bits)),
                            "{hz} Q {q} @ {fs}"
                        );
                        count += 1;
                    }
                }
            }
        }
        assert_eq!(count, 25 * 5 * 4 * 2);
    }

    // "N < 1: the ladder": the table is 2^(2.5k) and
    // 2^(2.5(k + δ)), δ = 3/(20·log10 2) (the fit's 0.4983), each step −7.5 dB; every Band
    // Pass 6 section is `[g, pₖ·bw, g] / [1, pₖ·bw, 1]` with its zero at zₖ through Qₐ = Q/√2, six
    // sections at every Q and f0, all (B).
    #[test]
    fn ladder_table() {
        let delta = BP6_ZERO_OFFSET;
        assert!((delta - 0.4983).abs() < 1e-4, "{delta}");
        assert!((BP6_STEP_GAIN / (-2.5 * delta).exp2() - 1.0).abs() < 1e-15);
        assert!((20.0 * BP6_STEP_GAIN.log10() + 7.5).abs() < 1e-12);
        for (k, pole) in BP6_POLES.iter().enumerate() {
            assert!((pole / (2.5 * k as f64).exp2() - 1.0).abs() < 1e-15, "{k}");
        }
        for q in [0.025, 0.3, 0.707, 1.0, 4.0, 40.0] {
            let bw = 2f64.sqrt() / q;
            for hz in [10.0, 1000.0, 30_000.0] {
                let p = sections(&band_at(Shape::BandPass, 6.0, hz, q)).unwrap();
                assert_eq!(p.as_slice().len(), 6, "Q {q}");
                for (k, a) in p.as_slice().iter().enumerate() {
                    let pole = (2.5 * k as f64).exp2();
                    let zero = (2.5 * (k as f64 + delta)).exp2();
                    assert_eq!(a.kind, Kind::Matched);
                    assert_eq!((a.den[0], a.den[2]), (1.0, 1.0));
                    assert!((a.den[1] / (pole * bw) - 1.0).abs() < 1e-14, "{k} Q {q}");
                    assert_eq!(a.num[0], a.num[2]);
                    assert!((a.num[0] / (pole / zero) - 1.0).abs() < 1e-14, "{k} Q {q}");
                    assert!(
                        (a.num[1] / (a.num[0] * zero * bw) - 1.0).abs() < 1e-14,
                        "{k} Q {q}"
                    );
                }
            }
        }
    }

    // The levels the ladder fixes, against measured literals. Unity at f0 at every Q;
    // DC −45.0000 dB and the slowest pole at 1.46484 Hz (`curve-bp-3k-q4-slope6`:
    // the K 6 ladder anchored at the LP corner; K 8 would put it at 0.0458 Hz, a 125 Hz
    // anchor elsewhere); Band Pass 1 kHz Q 1 at 10 Hz −20.370, 500 Hz −2.609, 2 kHz −2.610 dB
    // (the digital side adds ≤ 9.4e-4 dB there).
    #[test]
    fn ladder_levels() {
        let db = |hz: f64, q: f64, f: f64| {
            let p = sections(&band_at(Shape::BandPass, 6.0, hz, q)).unwrap();
            p.as_slice()
                .iter()
                .map(|a| 10.0 * a.magnitude_sq(f / hz).log10())
                .sum::<f64>()
        };
        for q in [0.025, 0.3, 1.0, 4.0, 40.0] {
            assert!(db(1000.0, q, 1000.0).abs() < 1e-12, "Q {q}");
            assert!((db(1000.0, q, 1e-9) + 45.0).abs() < 1e-4, "Q {q}");
        }
        assert!((db(3000.0, 4.0, 1e-9) + 45.0).abs() < 1e-4);
        let p = sections(&band_at(Shape::BandPass, 6.0, 3000.0, 4.0)).unwrap();
        let slowest = p
            .as_slice()
            .iter()
            .flat_map(|a| roots(a.den))
            .map(|(re, im)| 3000.0 * re.hypot(im))
            .fold(f64::INFINITY, f64::min);
        assert!((slowest - 1.46484).abs() < 1e-5, "{slowest} Hz");
        for (f, want) in [(10.0, -20.370), (500.0, -2.609), (2000.0, -2.610)] {
            let got = db(1000.0, 1.0, f);
            assert!((got - want).abs() < 0.003, "{f} Hz: {got}");
        }
    }

    // Only the 12 dB/oct Band Pass's one section takes the 12 dB/oct rule
    // (`Kind::BandPass`, the section `(s/Qₐ)/(s² + s/Qₐ + 1)`, Qₐ = Q/√2); every steeper Band
    // Pass keeps `Kind::Matched` on every section, and the Notch keeps `Kind::Notch`.
    #[test]
    fn only_band_pass_12_takes_the_rule() {
        let band = |shape: Shape, slope: f32, q: f64| BandParams {
            shape,
            slope: Slope::DbPerOct(slope),
            freq_hz: 1000.0,
            gain_db: 0.0,
            q,
            enabled: true,
        };
        for q in [0.025, 1.0, 40.0] {
            let p = sections(&band(Shape::BandPass, 12.0, q)).unwrap();
            let [a] = p.as_slice() else {
                panic!("Q {q}: one section")
            };
            assert_eq!(a.kind, Kind::BandPass);
            let bw = 2f64.sqrt() / q;
            assert!((a.num[1] / bw - 1.0).abs() < 1e-15 && a.num[0] == 0.0 && a.num[2] == 0.0);
            assert_eq!((a.den[0], a.den[2]), (1.0, 1.0));
            assert!((a.den[1] / bw - 1.0).abs() < 1e-15, "{a:?}");
            for slope in [24.0, 36.0, 48.0, 60.0, 72.0, 84.0, 96.0] {
                let p = sections(&band(Shape::BandPass, slope, q)).unwrap();
                assert!(
                    p.as_slice().iter().all(|a| a.kind == Kind::Matched),
                    "{slope}"
                );
            }
            for slope in [12.0, 24.0] {
                let p = sections(&band(Shape::Notch, slope, q)).unwrap();
                assert!(
                    p.as_slice().iter().all(|a| a.kind == Kind::Notch),
                    "{slope}"
                );
            }
        }
    }
}
