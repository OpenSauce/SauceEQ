//! Coefficient design per shape with the band parameters' semantics.
//!
//! Two stages: [`prototype`] turns [`BandParams`] into analog second- and
//! first-order sections using the semantics fitted to zero-latency curve
//! renders (Q definition, slope → order, stage Q, shelf Q remap); [`Design`]
//! then maps each analog section to a digital biquad. The
//!  compares the designs against the
//! in-scope overlays (`tests/reference_curves.rs`). Everything is `f64`,
//! fixed-size and allocation free.

pub mod brickwall;
mod cache;
mod digital;
pub mod prototype;
/// The design path frozen at commit 24c0fbd, for the bit-exactness tests.
#[cfg(test)]
pub(crate) mod reference;
mod rule;

use crate::band::{BandParams, Shape};
pub(crate) use cache::Cache;
use prototype::{Analog, Kind};

/// Analog → digital mapping of each section.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Design {
    /// (A) Bilinear transform prewarped at the band frequency: the RBJ
    /// "Audio EQ Cookbook" construction. Cramps towards Nyquist.
    Bilinear,
    /// (B) Magnitude-matched biquads, a variant of M. Vicanek, "Matched
    /// Second Order Digital Filters" (2016): poles by impulse invariance,
    /// zeros so that |H| equals the analog prototype at DC, at the band
    /// frequency and at Nyquist. High-pass sections take the paper's
    /// `c·[1, −2, 1]` form and solve their own poles instead: the analog
    /// stopband asymptote, and |H| matched at f0 and at min(analog peak,
    /// fs/2). First-order cut and shelf sections are free biquads (two poles)
    /// matched at DC in value and curvature, at 0.045·fs, 0.45·fs
    /// and fs/2.
    /// Notch, All Pass and tilt-step sections take the forms named by
    /// [`prototype::Kind`]. Near and above Nyquist, and
    /// where the zero solve is ill-conditioned (zeros nearer the circle than
    /// the analog's, or a missed dip), a coefficient blend into a warped
    /// fallback that is stable for every f0 (INFERRED; `digital::matched`).
    Matched,
}

impl Design {
    /// Every candidate, in the order the S5 tables list them.
    pub const ALL: [Design; 2] = [Design::Bilinear, Design::Matched];

    /// Short label for tables.
    pub const fn name(self) -> &'static str {
        match self {
            Design::Bilinear => "bilinear",
            Design::Matched => "matched",
        }
    }
}

/// One second-order section, `a0` normalised to 1:
/// `H(z) = (b0 + b1·z⁻¹ + b2·z⁻²) / (1 + a1·z⁻¹ + a2·z⁻²)` (the denominator
/// signs are `+`). A first-order section has `b2 = a2 = 0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Biquad {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

impl Biquad {
    /// The pass-through section.
    pub const IDENTITY: Biquad = Biquad {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a1: 0.0,
        a2: 0.0,
    };

    /// `1/H(z)`: numerator and denominator swapped, renormalised. Stable for
    /// the minimum-phase sections both designs produce (zeros inside the
    /// unit circle).
    pub fn inverse(&self) -> Biquad {
        Biquad {
            b0: 1.0 / self.b0,
            b1: self.a1 / self.b0,
            b2: self.a2 / self.b0,
            a1: self.b1 / self.b0,
            a2: self.b2 / self.b0,
        }
    }

    /// `|H(e^{jw})|²` at the normalised angular frequency `w` (rad/sample).
    pub fn magnitude_sq(&self, w: f64) -> f64 {
        let (s1, c1) = w.sin_cos();
        let (s2, c2) = (2.0 * w).sin_cos();
        let nr = self.b0 + self.b1 * c1 + self.b2 * c2;
        let ni = self.b1 * s1 + self.b2 * s2;
        let dr = 1.0 + self.a1 * c1 + self.a2 * c2;
        let di = self.a1 * s1 + self.a2 * s2;
        (nr * nr + ni * ni) / (dr * dr + di * di)
    }
}

/// Most sections one band needs: 96 dB/oct is a 16th-order cut, 8 biquads.
pub const MAX_SECTIONS: usize = 8;

/// A band's cascade: up to [`MAX_SECTIONS`] biquads, stored inline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sections {
    len: usize,
    sections: [Biquad; MAX_SECTIONS],
}

impl Sections {
    /// No sections: unity response.
    pub const EMPTY: Sections = Sections {
        len: 0,
        sections: [Biquad::IDENTITY; MAX_SECTIONS],
    };

    /// The sections in cascade order.
    pub fn as_slice(&self) -> &[Biquad] {
        &self.sections[..self.len]
    }

    /// Cascade magnitude in dB at `f` Hz for sample rate `fs`.
    pub fn magnitude_db(&self, fs: f64, f: f64) -> f64 {
        let w = std::f64::consts::TAU * f / fs;
        self.as_slice()
            .iter()
            .map(|s| 10.0 * s.magnitude_sq(w).log10())
            .sum()
    }

    fn push(&mut self, s: Biquad) {
        // `prototype` never yields more than MAX_SECTIONS; a full cascade
        // drops the extra section instead of panicking.
        if let Some(slot) = self.sections.get_mut(self.len) {
            *slot = s;
            self.len += 1;
        }
    }
}

/// Why a band has no design yet (each goes to the task named).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unsupported {
    /// A Brickwall slope on a shape other than Low / High Cut (the brickwall is a cut only:
    /// [`brickwall`]).
    Brickwall,
    /// A slope below 0 or above 96 dB/oct, a Bell slope below 12, or a slope that is not a
    /// multiple of 6 dB/oct on a gain shape (Bell, the shelves, Tilt, All Pass). Low / High Cut,
    /// Notch and Band Pass design at every slope from 0 to 96 (Band Pass 6 the ladder;
    /// `prototype::slope_order`). Every Bell slope from 12 to 96 in steps of 6 has a design
    /// within [`MAX_SECTIONS`] (the half orders 42…90 included).
    Slope(f32),
}

/// The band's digital cascade under `design` at sample rate `fs`. Ignores
/// `enabled` (the response layer applies it).
pub fn design(band: &BandParams, design: Design, fs: f64) -> Result<Sections, Unsupported> {
    design_cached(band, design, fs, &mut Cache::new())
}

/// [`design`], reading the pure calls it repeats from `cache` (a band's own:
/// what depends on f0 and fs, stage Qs, root-pair angles, Even Tilt poles).
/// The same result for any cache.
pub(crate) fn design_cached(
    band: &BandParams,
    design: Design,
    fs: f64,
    cache: &mut Cache,
) -> Result<Sections, Unsupported> {
    let (built, invert) = boost_of(band);
    let proto = prototype::sections_cached(&built, cache)?;
    let mut out = Sections::EMPTY;
    // What depends on f0 and fs alone, once per call (from the band's cache
    // across calls); sines shared between sections.
    let rate = cache.rate(band.freq_hz, fs);
    let mut trig = digital::Trig::default();
    for a in proto.as_slice() {
        let s = digitise(a, design, &rate, &mut trig);
        out.push(if invert { s.inverse() } else { s });
    }
    Ok(out)
}

/// The band whose prototype is built, and whether the result is inverted: the cut-inversion rule
/// shared by the digital design ([`design_cached`]) and the analog magnitude
/// ([`analog_magnitude_sq`]), so the two cannot drift apart.
///
/// A Bell cut is the exact inverse of the boost:
/// curve-bell-1k-minus12-q1 = −(curve-bell-1k-plus12-q1) at all 161 points
/// (0.000 dB). Build the boost and invert it, so the digital design keeps
/// that symmetry. The same holds for
/// curve-tilt-1k-minus6-q1 = −(curve-tilt-1k-plus6-q1) (0.000 dB at all
/// 161 points); Even Tilt follows the Tilt Shelf (UNVERIFIED, no negative
/// render). Shelves: UNVERIFIED (curve-*-minus6-* not yet in scope).
fn boost_of(band: &BandParams) -> (BandParams, bool) {
    let invert = matches!(band.shape, Shape::Bell | Shape::TiltShelf | Shape::FlatTilt)
        && band.gain_db < 0.0;
    let mut built = *band;
    if invert {
        built.gain_db = -band.gain_db;
    }
    (built, invert)
}

/// The band's **analog** `|H(j·f/f0)|²` at each frequency of `freqs_hz`, into `out` (the shorter
/// of the two sets the length): the prototype's sections ([`prototype::sections_cached`], with the
/// band's own `cache`) multiplied out, with the cut-inversion rule of the digital design
/// ([`boost_of`]). `kind` (the digital rule) is ignored, as an analog law must. Ignores
/// `enabled`. The same errors as [`design`].
///
/// Each section's `|N|²` and `|D|²` is the sum of squares `(c2 − c0·u)² + c1²·u` with
/// `u = (f/f0)²`, so it is never negative; the numerator and denominator
/// products are kept apart, one division per point. Allocation free, bounded by
/// `freqs_hz.len() × MAX_SECTIONS` (Auto Gain's law runs it on the audio thread).
pub(crate) fn analog_magnitude_sq(
    band: &BandParams,
    freqs_hz: &[f64],
    out: &mut [f64],
    cache: &mut Cache,
) -> Result<(), Unsupported> {
    let (built, invert) = boost_of(band);
    let proto = prototype::sections_cached(&built, cache)?;
    // Per section: (n0, n1², n2, d0, d1², d2).
    let mut coeffs = [[0.0; 6]; MAX_SECTIONS];
    let sections = proto.as_slice();
    for (c, a) in coeffs.iter_mut().zip(sections) {
        let ([n0, n1, n2], [d0, d1, d2]) = (a.num, a.den);
        *c = [n0, n1 * n1, n2, d0, d1 * d1, d2];
    }
    let coeffs = coeffs.get(..sections.len()).unwrap_or_default();
    let inv_f0 = 1.0 / band.freq_hz;
    let len = out.len().min(freqs_hz.len());
    let (out, freqs_hz) = (
        out.get_mut(..len).unwrap_or_default(),
        freqs_hz.get(..len).unwrap_or_default(),
    );
    // Four independent points at a time, in scalars (their product chains overlap, also at
    // opt-level 1), then the rest one by one: the same arithmetic per point either way.
    let (out4, out1) = out.as_chunks_mut::<4>();
    let (f4, f1) = freqs_hz.as_chunks::<4>();
    for (o, f) in out4.iter_mut().zip(f4) {
        let [ua, ub, uc, ud] = f.map(|f| {
            let x = f * inv_f0;
            x * x
        });
        let (mut na, mut nb, mut nc, mut nd) = (1.0, 1.0, 1.0, 1.0);
        let (mut da, mut db, mut dc, mut dd) = (1.0, 1.0, 1.0, 1.0);
        for &[n0, n1s, n2, d0, d1s, d2] in coeffs {
            na *= section_sq(n0, n1s, n2, ua);
            nb *= section_sq(n0, n1s, n2, ub);
            nc *= section_sq(n0, n1s, n2, uc);
            nd *= section_sq(n0, n1s, n2, ud);
            da *= section_sq(d0, d1s, d2, ua);
            db *= section_sq(d0, d1s, d2, ub);
            dc *= section_sq(d0, d1s, d2, uc);
            dd *= section_sq(d0, d1s, d2, ud);
        }
        *o = [(na, da), (nb, db), (nc, dc), (nd, dd)].map(|(n, d)| ratio(n, d, invert));
    }
    for (o, &f) in out1.iter_mut().zip(f1) {
        let x = f * inv_f0;
        let u = x * x;
        let (mut n, mut d) = (1.0, 1.0);
        for &[n0, n1s, n2, d0, d1s, d2] in coeffs {
            n *= section_sq(n0, n1s, n2, u);
            d *= section_sq(d0, d1s, d2, u);
        }
        *o = ratio(n, d, invert);
    }
    Ok(())
}

/// `|c0·s² + c1·s + c2|²` at `s = j·√u`: `(c2 − c0·u)² + c1²·u`, never negative (`c1s` = c1²).
#[inline(always)]
fn section_sq(c0: f64, c1s: f64, c2: f64, u: f64) -> f64 {
    let r = c2 - c0 * u;
    r * r + c1s * u
}

/// `|H|²` from the numerator and denominator products; `1/|H|²` for an inverted band.
#[inline(always)]
fn ratio(num: f64, den: f64, invert: bool) -> f64 {
    if invert { den / num } else { num / den }
}

/// Why `design(band, …)` fails, at every rate and under both designs, if it does: from the
/// shape and slope alone ([`prototype::slope_order`]), without designing.
pub fn unsupported(band: &BandParams) -> Option<Unsupported> {
    prototype::slope_order(band).err()
}

fn digitise(a: &Analog, design: Design, rate: &digital::Rate, trig: &mut digital::Trig) -> Biquad {
    if a.kind == Kind::Brickwall {
        // The same bilinear map under both designs (not the shared 0.45·fs prewarp clamp).
        return brickwall::digitise(a, trig.brickwall_k(rate));
    }
    match design {
        Design::Bilinear => digital::bilinear(a, rate.f0, rate.fs),
        Design::Matched => digital::matched(a, rate, trig),
    }
}

#[cfg(test)]
mod sweep;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::band::Slope;

    fn band(shape: Shape, slope: f32, hz: f64, db: f64, q: f64) -> BandParams {
        BandParams {
            shape,
            slope: Slope::DbPerOct(slope),
            freq_hz: hz,
            gain_db: db,
            q,
            enabled: true,
        }
    }

    // Matched (B) reproduces the analog prototype exactly at its three match
    // points (DC, f0, Nyquist); bilinear (A) at DC and f0 only. Analog values
    // from the prototype definitions: bell peak = gain; shelf at f0 = gain/2;
    // Butterworth cut at f0 = 10·log10(1/2); Nyquist from `prototype`. The
    // 12 dB/oct Bell's Nyquist gain is the analog's at 0.45·fs (the rule's
    // fifth point).
    #[test]
    fn matched_hits_dc_f0_and_nyquist() {
        let fs = 48_000.0;
        let cases = [
            (band(Shape::Bell, 12.0, 5000.0, 12.0, 1.0), 0.0, 12.0, 0.45),
            (
                band(Shape::HighShelf, 12.0, 5000.0, 6.0, 1.0),
                0.0,
                3.0,
                0.5,
            ),
            (
                band(Shape::HighCut, 12.0, 8000.0, 0.0, 1.0),
                0.0,
                -3.010_299_956_6,
                0.5,
            ),
            (
                band(Shape::LowShelf, 24.0, 2000.0, -6.0, 1.0),
                -6.0,
                -3.0,
                0.5,
            ),
        ];
        for (b, at_dc, at_f0, nyquist_ref) in cases {
            let m = design(&b, Design::Matched, fs).unwrap();
            assert!(
                (m.magnitude_db(fs, b.freq_hz) - at_f0).abs() < 1e-9,
                "{b:?}"
            );
            assert!((m.magnitude_db(fs, 1e-3) - at_dc).abs() < 1e-6, "{b:?}");
            let x_nyq = nyquist_ref * fs / b.freq_hz;
            let analog_nyq: f64 = prototype::sections(&b)
                .unwrap()
                .as_slice()
                .iter()
                .map(|a| 10.0 * a.magnitude_sq(x_nyq).log10())
                .sum();
            assert!(
                (m.magnitude_db(fs, 0.5 * fs) - analog_nyq).abs() < 1e-9,
                "{b:?}"
            );
            let l = design(&b, Design::Bilinear, fs).unwrap();
            assert!(
                (l.magnitude_db(fs, b.freq_hz) - at_f0).abs() < 1e-9,
                "{b:?}"
            );
            assert!((l.magnitude_db(fs, 1e-3) - at_dc).abs() < 1e-6, "{b:?}");
        }
    }

    // The overlays give minus12 = −plus12 to 0.000 dB at all 161
    // points; both designs must keep that exactly.
    #[test]
    fn bell_cut_mirrors_boost() {
        let fs = 48_000.0;
        for d in Design::ALL {
            let up = design(&band(Shape::Bell, 12.0, 1000.0, 12.0, 0.5), d, fs).unwrap();
            let down = design(&band(Shape::Bell, 12.0, 1000.0, -12.0, 0.5), d, fs).unwrap();
            for f in [10.0, 500.0, 1000.0, 9000.0, 21_544.3] {
                let sum = up.magnitude_db(fs, f) + down.magnitude_db(fs, f);
                assert!(sum.abs() < 1e-9, "{d:?} {f}: {sum}");
            }
        }
    }

    #[test]
    fn unsupported_is_reported() {
        // Bell 15: a gain shape between the 6 dB/oct steps (the cuts, Notch and Band Pass
        // design there; the gain shapes do not yet).
        let mut b = band(Shape::Bell, 15.0, 1000.0, 6.0, 1.0);
        assert_eq!(
            design(&b, Design::Matched, 48e3),
            Err(Unsupported::Slope(15.0))
        );
        // Brickwall designs on the cuts only (Even Tilt has no slope: it ignores it).
        b.slope = Slope::Brickwall;
        for shape in Shape::ALL {
            b.shape = shape;
            let cut = matches!(shape, Shape::LowCut | Shape::HighCut);
            for d in Design::ALL {
                match design(&b, d, 48e3) {
                    Ok(s) if cut => assert_eq!(s.as_slice().len(), brickwall::SECTIONS),
                    Ok(_) if shape == Shape::FlatTilt => {}
                    Err(Unsupported::Brickwall) if !cut => {}
                    other => panic!("{shape:?} {d:?}: {other:?}"),
                }
            }
            assert_eq!(unsupported(&b).is_none(), cut || shape == Shape::FlatTilt);
        }
        // Between the steps a gain shape is refused; a cut designs.
        b.shape = Shape::LowShelf;
        b.slope = Slope::DbPerOct(30.5);
        assert_eq!(
            design(&b, Design::Matched, 48e3),
            Err(Unsupported::Slope(30.5))
        );
        b.shape = Shape::LowCut;
        assert_eq!(
            design(&b, Design::Matched, 48e3).map(|s| s.as_slice().len()),
            Ok(3)
        );
    }
}
