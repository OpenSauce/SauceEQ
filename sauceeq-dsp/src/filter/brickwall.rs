//! The brickwall low / high cut: a minimum-phase elliptic (Cauer) cut of order [`ORDER`],
//! passband ripple [`RIPPLE_DB`], stop-band floor −[`STOP_DB`] dB, in [`SECTIONS`] biquads.
//!
//! **The analog prototype** is a fixed table ([`TABLE`]: s normalised to f0; it depends on
//! neither f0, fs nor Q, so `band.q` is ignored). f0 is the **passband edge**, the ripple placed
//! upward: exactly 0 dB at f0 and in the far passband (DC for a High Cut, Nyquist for a Low Cut),
//! ripple peaks of +[`RIPPLE_DB`] between; the −3 dB point lies 0.0228 oct into the transition,
//! the stop band starts 0.1850 oct from f0. Each low-pass section is
//! `g·(s² + ωz²)/(s² + (ωp/Q)·s + ωp²)`, `g = ωp²/ωz²` (unity at DC); the high pass is `s → 1/s`
//! (each section's coefficient arrays reversed). The overall scale is exactly 1 (ripple upward:
//! `√(1 + εp²) · 1/√(1 + εp²)`), so no section is scaled. Cascade order: ascending Q (the resonant
//! sections get pre-filtered input; in f64 the order is documented, not tested).
//!
//! **The digital form** ([`digitise`]) is the bilinear transform prewarped at
//! `fd = min(f0, F_DESIGN_MAX·fs)` ([`prewarp`]): the digital filter is still exactly elliptic
//! (equiripple passband, the stop-band zeros exactly on the unit circle, the edge exactly at fd),
//! stable and minimum phase for every f0. Above fd the coefficients stop changing, so moving f0
//! across fd is continuous: a High Cut at f0 ≥ fd cuts only fd … fs/2; a Low Cut there passes only
//! that strip at 0 dB (the drawn analog curve shows it cut — accepted: 441 Hz wide at 44.1 kHz,
//! inaudible).
//!
//! What any brickwall costs, stated so nobody files it as a bug: no ringing before the edge
//! (minimum phase); after it, section 6's time constant 2Q/ω (0.36 s at a 30 Hz cut, 11 ms at
//! 1 kHz). The Low Cut passes DC at −89.97 dB (no zero at DC, unlike the Butterworth cuts). A Q
//! glide re-designs identical coefficients every chunk: harmless, not a case to special-case.
//!
//! Real-time: literals only (no elliptic functions at run time), one `tan` per design call
//! ([`prewarp`], held by `digital::Trig`), fixed size, no allocation.
#![deny(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use super::prototype::{Analog, Kind};
use super::{Biquad, MAX_SECTIONS};
use std::f64::consts::PI;

/// Elliptic order.
pub const ORDER: usize = 12;
/// Passband ripple, dB peak to peak (≈ 4× below the smallest level difference heard).
pub const RIPPLE_DB: f64 = 0.025;
/// Stop-band attenuation below the passband peak, dB.
pub const STOP_DB: f64 = 90.0;
/// Biquads per brickwall band.
pub const SECTIONS: usize = ORDER / 2;
const _: () = assert!(ORDER == 12 && SECTIONS == 6 && SECTIONS <= MAX_SECTIONS);
const _: () = assert!(RIPPLE_DB == 0.025 && STOP_DB == 90.0);

/// Highest prewarp frequency, as a fraction of `fs` (21 609 Hz at 44.1 kHz, 23 520 Hz at
/// 48 kHz, 47 040 Hz at 96 kHz). Not the shared `digital` clamp 0.45·fs, which would pin a
/// 20 kHz High Cut at 44.1 kHz to 19.85 kHz.
pub const F_DESIGN_MAX: f64 = 0.49;
const _: () = assert!(F_DESIGN_MAX == 0.49);

/// The low-pass prototype `(ωp, Q, ωz)` per section, ascending Q: elliptic N 12, 0.025 dB,
/// 90 dB (the approach note's table; `tests::table_is_the_elliptic_design` recomputes it to
/// 1e-12 with a port of the Landen-method design).
const TABLE: [(f64, f64, f64); SECTIONS] = [
    (
        0.437_983_469_109_489_4,
        0.566_972_981_135_716_9,
        6.258_078_199_726_538,
    ),
    (
        0.634_608_409_973_52,
        1.060_531_523_434_540_3,
        2.247_501_209_705_866,
    ),
    (
        0.814_527_532_138_491_3,
        2.136_432_988_036_438,
        1.534_518_026_473_544,
    ),
    (
        0.927_628_532_435_407_8,
        4.371_987_936_875_663,
        1.283_698_102_498_927,
    ),
    (
        0.987_750_791_708_776_6,
        9.658_817_624_003_381,
        1.180_174_776_722_352_5,
    ),
    (
        1.013_006_102_649_137_7,
        33.751_937_939_530_826,
        1.141_179_328_972_619,
    ),
];

/// The analog sections of a brickwall cut, in cascade order: a high pass (`high_pass`, the Low
/// Cut) or a low pass (the High Cut). `Kind::Brickwall` on every section.
pub(super) fn sections(high_pass: bool) -> [Analog; SECTIONS] {
    TABLE.map(|(wp, q, wz)| {
        let (wp2, g) = (wp * wp, (wp * wp) / (wz * wz));
        let (num, den) = ([g, 0.0, wp2], [1.0, wp / q, wp2]);
        let rev = |c: [f64; 3]| [c[2], c[1], c[0]];
        Analog {
            num: if high_pass { rev(num) } else { num },
            den: if high_pass { rev(den) } else { den },
            kind: Kind::Brickwall,
        }
    })
}

/// `K = 1/tan(π·fd/fs)`, `fd = min(f0, F_DESIGN_MAX·fs)`: the bilinear constant of every
/// brickwall section of one design call (computed once per call: `digital::Trig`).
pub(super) fn prewarp(f0: f64, fs: f64) -> f64 {
    1.0 / (PI * f0.min(F_DESIGN_MAX * fs) / fs).tan()
}

/// The bilinear transform `s = K·(1 − z⁻¹)/(1 + z⁻¹)` of one second-order brickwall section,
/// `k` from [`prewarp`].
pub(super) fn digitise(a: &Analog, k: f64) -> Biquad {
    let map = |c: [f64; 3]| {
        let (c2, c1) = (c[0] * k * k, c[1] * k);
        [c2 + c1 + c[2], 2.0 * (c[2] - c2), c2 - c1 + c[2]]
    };
    let ([n0, n1, n2], [d0, d1, d2]) = (map(a.num), map(a.den));
    Biquad {
        b0: n0 / d0,
        b1: n1 / d0,
        b2: n2 / d0,
        a1: d1 / d0,
        a2: d2 / d0,
    }
}

#[cfg(test)]
mod tests {
    // Tests may index and unwrap: a panic is a failed test, not an audio-path bug.
    #![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::panic)]

    use super::*;
    use crate::filter::digital;

    // ---- the test-only elliptic design (Orfanidis, "Lecture Notes on Elliptic Filter
    // Design", 2006: the Landen method), a port of the approach note's `ellip.py` ----

    /// Landen steps (`ellip.py` `M_LANDEN`).
    const M_LANDEN: usize = 7;

    /// The descending Landen moduli of `k`.
    fn landen(mut k: f64) -> [f64; M_LANDEN] {
        let mut v = [0.0; M_LANDEN];
        for x in &mut v {
            let kp = (1.0 - k * k).sqrt();
            let t = k / (1.0 + kp);
            k = t * t;
            *x = k;
        }
        v
    }

    /// `(1 + vₙ)·w / (1 + vₙ·w²)` from the last modulus to the first (`cde` / `sne`).
    fn ascend(mut w: f64, k: f64) -> f64 {
        for vn in landen(k).into_iter().rev() {
            w = (1.0 + vn) * w / (1.0 + vn * w * w);
        }
        w
    }

    /// `cd(u·K, k)` and `sn(u·K, k)` for real `u`.
    fn cde(u: f64, k: f64) -> f64 {
        ascend((u * PI / 2.0).cos(), k)
    }
    fn sne(u: f64, k: f64) -> f64 {
        ascend((u * PI / 2.0).sin(), k)
    }

    /// A complex number, with numpy's product and quotient (Smith's method, reciprocal scale).
    #[derive(Clone, Copy)]
    struct C(f64, f64);
    fn mul(a: C, b: C) -> C {
        C(a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
    }
    fn div(a: C, b: C) -> C {
        if b.0.abs() >= b.1.abs() {
            let (rat, scl) = (b.1 / b.0, 1.0 / (b.0 + b.1 * (b.1 / b.0)));
            C((a.0 + a.1 * rat) * scl, (a.1 - a.0 * rat) * scl)
        } else {
            let (rat, scl) = (b.0 / b.1, 1.0 / (b.1 + b.0 * (b.0 / b.1)));
            C((a.0 * rat + a.1) * scl, (a.1 * rat - a.0) * scl)
        }
    }

    /// `cd(z·K, k)` for complex `z`.
    fn cde_c(z: C, k: f64) -> C {
        let (x, y) = (z.0 * PI / 2.0, z.1 * PI / 2.0);
        let mut w = C(x.cos() * y.cosh(), -(x.sin() * y.sinh()));
        for vn in landen(k).into_iter().rev() {
            let num = C((1.0 + vn) * w.0, (1.0 + vn) * w.1);
            let vw = mul(C(vn * w.0, vn * w.1), w);
            w = div(num, C(1.0 + vw.0, vw.1));
        }
        w
    }

    /// `asne(j·y, k)` for real `y > 0` (`ellip.py` `asne` = 1 − `acde`): purely imaginary input
    /// keeps every Landen step imaginary, and `acos(j·y') = π/2 − j·asinh(y')`; the result is
    /// `(re, im)`.
    fn asne_imag(y: f64, k: f64) -> (f64, f64) {
        let mut v = [k; M_LANDEN + 1];
        v[1..].copy_from_slice(&landen(k));
        let mut y = y;
        for n in 1..v.len() {
            let v1 = v[n - 1];
            y = y / (1.0 + (1.0 + y * y * v1 * v1).sqrt()) * 2.0 / (1.0 + v[n]);
        }
        let (u_re, u_im) = (2.0 / PI * (PI / 2.0), 2.0 / PI * -y.asinh());
        // `acde`'s remainder (mod 4, mod 2·K'/K) is the identity here: |Re u| ≤ 1 < 2 and
        // |Im u| < K'/K (`ellipk`: K(k) = Π(1 + vₙ)·π/2).
        let big_k = |kk: f64| landen(kk).iter().map(|v| 1.0 + v).product::<f64>() * PI / 2.0;
        assert!(
            u_im.abs() < big_k((1.0 - k * k).sqrt()) / big_k(k),
            "{u_im}"
        );
        (1.0 - u_re, -u_im)
    }

    /// The modulus `k` of an order-`n` elliptic design with selectivity `k1` (`ellipdeg`).
    fn ellipdeg(n: usize, k1: f64) -> f64 {
        let k1p = (1.0 - k1 * k1).sqrt();
        let prod: f64 = (1..=n / 2)
            .map(|i| sne((2 * i - 1) as f64 / n as f64, k1p))
            .product();
        let kp = k1p.powf(n as f64) * prod.powf(4.0);
        (1.0 - kp * kp).sqrt()
    }

    /// The low-pass `(ωp, Q, ωz)` of an even-order elliptic design (passband edge 1 rad/s),
    /// ascending Q, with `k` and `εp` (`ellip_lp`, `lp_sections`, `table.py`).
    fn elliptic(n: usize, rp_db: f64, rs_db: f64) -> (Vec<(f64, f64, f64)>, f64, f64) {
        let ep = (10f64.powf(rp_db / 10.0) - 1.0).sqrt();
        let es = (10f64.powf(rs_db / 10.0) - 1.0).sqrt();
        let k1 = ep / es;
        let k = ellipdeg(n, k1);
        let (a, b) = asne_imag(1.0 / ep, k1);
        // v0 = −j·asne(j/εp, k1)/N.
        let v0 = C(b / n as f64, -a / n as f64);
        let mut out: Vec<(f64, f64, f64)> = (1..=n / 2)
            .map(|i| {
                let u = (2 * i - 1) as f64 / n as f64;
                let zeta = cde(u, k);
                let wz2 = (1.0 / (k * zeta)).powi(2);
                // pa = j·cd((u − j·v0)·K, k).
                let c = cde_c(C(u + v0.1, -v0.0), k);
                let (pr, pi) = (-c.1, c.0);
                let wp2 = pr.hypot(pi).powi(2);
                let g = wp2 / wz2;
                let wp = wp2.sqrt();
                (wp, wp / (-2.0 * pr), (g * wz2 / g).sqrt())
            })
            .collect();
        out.sort_by(|x, y| x.1.total_cmp(&y.1));
        (out, k, ep)
    }

    // §6 test 2: the table is the elliptic design of (12, 0.025 dB, 90 dB), to 1e-12; k and εp
    // as the approach note prints them. A changed table literal (Q 33.75 for section 6) or a
    // changed ripple fails here.
    #[test]
    fn table_is_the_elliptic_design() {
        let (secs, k, ep) = elliptic(ORDER, RIPPLE_DB, STOP_DB);
        let rel = |a: f64, b: f64| ((a - b) / b).abs();
        assert!(rel(k, 0.879_661_844_829_420_2) < 1e-12, "k {k}");
        assert!(rel(ep, 0.075_980_675_186_117_55) < 1e-12, "εp {ep}");
        assert_eq!(secs.len(), SECTIONS);
        for (i, (&(wp, q, wz), &(tp, tq, tz))) in secs.iter().zip(&TABLE).enumerate() {
            for (got, want) in [(wp, tp), (q, tq), (wz, tz)] {
                assert!(rel(got, want) < 1e-12, "section {i}: {got} vs {want}");
            }
        }
        // The design really depends on its inputs: εp 0.076 (ripple 0.02503 dB) moves the table.
        let (other, _, _) = elliptic(ORDER, 20.0 * (1.0 + 0.076f64 * 0.076).sqrt().log10(), 90.0);
        assert!(rel(other[5].1, TABLE[5].1) > 1e-6);
    }

    // The sections: six, `Kind::Brickwall`, unity in the far passband (the scale is exactly 1,
    // ripple upward), and the high pass the low pass's arrays reversed.
    #[test]
    fn sections_are_the_table() {
        let (lp, hp) = (sections(false), sections(true));
        for (l, h) in lp.iter().zip(&hp) {
            assert_eq!(l.kind, Kind::Brickwall);
            assert_eq!(h.kind, Kind::Brickwall);
            assert_eq!(l.num[1], 0.0);
            assert_eq!([h.num[2], h.num[1], h.num[0]], l.num);
            assert_eq!([h.den[2], h.den[1], h.den[0]], l.den);
            assert!((l.magnitude_sq(0.0) - 1.0).abs() < 1e-15);
            assert!((h.magnitude_sq(1e12) - 1.0).abs() < 1e-12);
        }
    }

    // Below the shared clamp (0.45·fs) the brickwall's bilinear map is `digital::bilinear`'s, bit
    // for bit; above it the brickwall prewarps up to F_DESIGN_MAX·fs, then stops.
    #[test]
    fn prewarp_is_bilinear_up_to_its_own_clamp() {
        let fs = 44_100.0;
        for a in sections(true).iter().chain(&sections(false)) {
            for f0 in [10.0, 1000.0, 19_000.0, 0.45 * fs] {
                assert_eq!(digitise(a, prewarp(f0, fs)), digital::bilinear(a, f0, fs));
            }
            assert_ne!(
                digitise(a, prewarp(21_000.0, fs)),
                digital::bilinear(a, 21_000.0, fs)
            );
        }
        assert_eq!(prewarp(30_000.0, fs), prewarp(0.49 * fs, fs));
    }
}
