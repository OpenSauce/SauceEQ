//! The All Pass band's phase trace. Its magnitude is flat, so its
//! curve shows the phase instead: φ(f) mapped to the dB axis as `wrap(φ) · range / 180`, φ
//! folded to (−180°, 180°]. It falls from 0 dB to −range just below each −180° crossing (f0
//! for the 2nd-order section), jumps to +range there and returns to 0 dB; a 1 px line in the
//! crossing's column spans the jump ([`jump_line`]: the column and rows of the vertical the
//! band's one path draws there, `curves::stroked_line`). The overall curve stays the
//! magnitude.
//!
//! φ is the analog prototype's (`sauceeq_dsp::filter::prototype`, the curves' own source above
//! fs/2) at every column, **not** the digital filter's the audio runs: the display draws the analog
//! phase (measured: an All Pass at 1 kHz traces 0.00–0.09 px from the analog prediction
//! at x 950–1120 and 2.15 / 3.20 / 4.71 / 6.68 / 8.18 px off the bilinear one at x 950 / 1000 /
//! 1050 / 1090 / 1110). The digital section is the bilinear all-pass: its phase
//! reaches −360° at fs/2 and would also step back by ≈ 6.7° (≈ 8 px) where the curves switch
//! to the prototype, while the capture runs smoothly from 5 kHz to the meter. At the two
//! checked columns (x 655 / 670) the two phases agree to 0.01 dB.

use iced::{Point, Rectangle, Size};
use sauceeq_dsp::band::BandParams;
use sauceeq_dsp::filter::prototype::{self, Analog, Prototype};

use crate::chrome::geometry::snap_line;
use crate::graph::layout::{Layout, PIXEL_CENTRE};
use crate::theme;

/// Bisection steps locating a −180° crossing between two columns (to 2⁻⁴⁰ of their log span).
const CROSSING_STEPS: u32 = 40;

/// An All Pass band's trace.
#[derive(Debug, Clone, PartialEq)]
pub struct Trace {
    /// `(x, dB)` points, x ascending; each jump adds two points at its x: −range (the fall's
    /// end) then +range (the return's start).
    pub points: Vec<(f64, f64)>,
    /// Index in [`Trace::points`] of each jump's +range point.
    pub jumps: Vec<usize>,
}

/// `section`'s phase (radians) at `x = f / f0`: continuous for the all-pass sections, 0 at DC
/// down to −π (first order) or −2π (second order).
fn section_phase(section: &Analog, x: f64) -> f64 {
    let x2 = x * x;
    let (n, d) = (&section.num, &section.den);
    (n[1] * x).atan2(n[2] - n[0] * x2) - (d[1] * x).atan2(d[2] - d[0] * x2)
}

/// Continuous phase in degrees of `proto` (normalised to `f0`) at `f` Hz.
fn phase_deg(proto: &Prototype, f0: f64, f: f64) -> f64 {
    let x = f / f0;
    let rad: f64 = proto.as_slice().iter().map(|s| section_phase(s, x)).sum();
    rad.to_degrees()
}

/// `phi` (degrees) folded to (−180, 180].
#[must_use]
pub fn wrap_deg(phi: f64) -> f64 {
    let w = phi.rem_euclid(360.0);
    if w > 180.0 { w - 360.0 } else { w }
}

/// Number of −180° (mod 360) levels at or above `phi` passed on the way down from 0.
fn crossings(phi: f64) -> f64 {
    ((180.0 - phi) / 360.0).floor()
}

/// `band`'s trace at the columns `xs` of `layout` (dB = `wrap(φ) · range / 180`, φ continuous:
/// 0 at DC, −360° at high f for the 12 dB/oct section), the jumps placed at their exact
/// crossing frequency, from its shape parameters whether it is enabled or not (a bypassed one's
/// is drawn in the bypassed-band form, no fill: `curves::band_look`, `fills::selected_fill`;
/// as measured); `None` when the band is not designable (it draws flat).
#[must_use]
pub fn trace(band: &BandParams, layout: &Layout, xs: &[f64]) -> Option<Trace> {
    let proto = prototype::sections(band).ok()?;
    let range = layout.db_of_y(layout.db_top());
    let phase = |f: f64| phase_deg(&proto, band.freq_hz, f);
    let mut points = Vec::with_capacity(xs.len() + 4);
    let mut jumps = Vec::new();
    let mut last: Option<(f64, f64)> = None;
    for &x in xs {
        let f = layout.freq_of_x(x);
        let phi = phase(f);
        if let Some((f_prev, phi_prev)) = last {
            for m in crossings(phi_prev) as i64..crossings(phi) as i64 {
                let level = -180.0 - 360.0 * m as f64;
                let (mut lo, mut hi) = (f_prev.ln(), f.ln());
                for _ in 0..CROSSING_STEPS {
                    let mid = 0.5 * (lo + hi);
                    if phase(mid.exp()) > level {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let xc = layout.x_of_freq((0.5 * (lo + hi)).exp());
                points.push((xc, -range));
                jumps.push(points.len());
                points.push((xc, range));
            }
        }
        points.push((x, wrap_deg(phi) * range / 180.0));
        last = Some((f, phi));
    }
    Some(Trace { points, jumps })
}

/// The line at a jump at column `x` ([`theme::JUMP_LINE_PX`] wide): the snapped column
/// ([`snap_line`], as the nodes), rows +range to −range inclusive. The band's curve draws the
/// jump as the vertical of its one path, centred in this column (`curves::stroked_line`), at
/// the band's own width.
#[must_use]
pub fn jump_line(layout: &Layout, x: f64) -> Rectangle {
    let left = snap_line((x + PIXEL_CENTRE) as f32) - theme::JUMP_LINE_PX / 2.0;
    let top = layout.db_top().round();
    let bottom = layout.y_of_db(-layout.db_of_y(layout.db_top())).round();
    Rectangle::new(
        Point::new(left, top as f32),
        Size::new(theme::JUMP_LINE_PX, (bottom - top + 1.0) as f32),
    )
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn wrap_folds_to_the_half_open_turn() {
        for (phi, w) in [
            (0.0, 0.0),
            (-179.0, -179.0),
            (-180.0, 180.0),
            (-181.0, 179.0),
        ] {
            assert_eq!(wrap_deg(phi), w, "{phi}");
        }
        assert!((wrap_deg(-359.0) - 1.0).abs() < 1e-12);
        assert!((wrap_deg(-540.0) - 180.0).abs() < 1e-12);
    }
}
