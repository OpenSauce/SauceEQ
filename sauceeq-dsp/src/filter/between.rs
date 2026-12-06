//! Bell, Low / High Shelf, Tilt Shelf and All Pass between two 6 dB/oct steps: **slot
//! interpolation** of the two neighbouring designs (the steps' own designs are the nodes, run
//! bit for bit by [`super::sections_cached`]; this module only ever sees an order off the steps).
//!
//! A node's design is a list of **slots** in the domain it is built in (the Bell's low-pass
//! prototype before the band transform, the shelf's s-domain): a root pair (zeros at radius
//! `G^e`, poles at `G^−e`, both with damping ζ) or a real root (`−G^e` over `−G^−e`), with
//! `G = 10^(gain/20)`. Between node a (the lower step) and node b:
//! - a's pairs map to b's first pairs in order (k = 0 the highest Q);
//! - a's real root maps to b's real root, or, when b has none, merges with a pad root at −1 into
//!   b's next pair: `(P + G^e)(P + 1)` over `(P + G^−e)(P + 1)`, exponent `e/2`, damping
//!   `cosh(e·ln G/2)` (≥ 1), the same for zeros and poles;
//! - b's other slots are born at gain share 0 (zero = pole: the identity) with b's damping;
//! - every exponent and damping moves linearly in α, the eased position inside the step.
//!
//! The exponents always sum to ½ per root pair-equivalent, so the Bell's centre gain and the
//! shelf's plateau are exactly the gain at every α. Every quadratic keeps positive coefficients,
//! so the design is minimum phase. The section count is node b's (≤ [`MAX_SECTIONS`]).
//!
//! The All Pass interpolates its poles' `[a2, a1, 1]` linearly instead (a newborn first-order
//! section from `[0, 0, 1]`, a pair born from the real root as `(1 + s)(1 + 0·s)`), numerator
//! `den(−s)`: an exact all-pass at every α.
//!
//! Per re-design: one `exp` per slot, one `sqrt` per pair, the node dampings (`sin`), no root
//! finding, no iteration, no allocation (fixed arrays).
#![deny(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use super::{Analog, Cache, Kind, Prototype, band_pair, bell_section_q, half_order_18_damping};
use crate::band::{BandParams, Shape};
use crate::filter::MAX_SECTIONS;
use std::f64::consts::{LN_10, PI};

/// One root pair: gain exponent `e` (zeros at radius `G^e`, poles at `G^−e`) and damping ζ.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pair {
    e: f64,
    zeta: f64,
}

/// A design's slots: `len` pairs in cascade order, then the real root's exponent if it has one.
#[derive(Clone, Copy, Debug)]
struct Slots {
    pairs: [Pair; MAX_SECTIONS],
    len: usize,
    real: Option<f64>,
}

impl Slots {
    const EMPTY: Slots = Slots {
        pairs: [Pair { e: 0.0, zeta: 0.0 }; MAX_SECTIONS],
        len: 0,
        real: None,
    };

    fn push(&mut self, e: f64, zeta: f64) {
        if let Some(slot) = self.pairs.get_mut(self.len) {
            *slot = Pair { e, zeta };
            self.len += 1;
        }
    }

    fn pairs(&self) -> &[Pair] {
        self.pairs.get(..self.len).unwrap_or_default()
    }
}

/// `sin(π·(2k + 1)/d)`: the damping −cos θ of Butterworth pair `k` (`d` = 2·order).
fn butterworth_zeta(k: usize, d: usize) -> f64 {
    (PI * (2 * k + 1) as f64 / d as f64).sin()
}

/// The Bell of the step `m` (slope `6·m` dB/oct, 2 ≤ m ≤ 16) as low-pass prototype slots, as
/// `bell` / `half_order_bell` build it: an integer order `N = m/2` has its Butterworth pairs and
/// (odd N) real root at exponent `1/m`; a half order with a real root (30, 54, 78) the pairs at
/// `1/m` and the root at `1/(2m)`; one without (18, 42, 66, 90) the pairs at `1/(m + 1)`, 18's
/// damping fitted to the gain ([`half_order_18_damping`]).
fn bell_node(m: usize, gain_db: f64) -> Slots {
    let mut s = Slots::EMPTY;
    let inv_m = 1.0 / m as f64;
    let (pairs, real, e_pair) = match m % 4 {
        0 => (m / 4, None, inv_m),
        2 => (m / 4, Some(inv_m), inv_m),
        1 => (m / 4, Some(0.5 * inv_m), inv_m),
        _ => ((m + 1) / 4, None, 1.0 / (m + 1) as f64),
    };
    for k in 0..pairs {
        let zeta = if m == 3 {
            half_order_18_damping(gain_db)
        } else {
            butterworth_zeta(k, m)
        };
        s.push(e_pair, zeta);
    }
    s.real = real;
    s
}

/// The shelf of order `n` (slope `6·n` dB/oct) as s-domain slots, as `shelf` builds it: every
/// root at exponent `1/(2n)`, the pairs at the Butterworth dampings, the first one's divided by
/// `shelf_q` (the band's `shelf_q_factor`).
fn shelf_node(n: usize, shelf_q: f64) -> Slots {
    let mut s = Slots::EMPTY;
    let e = 0.5 / n.max(1) as f64;
    for k in 0..n / 2 {
        let zeta = butterworth_zeta(k, 2 * n);
        s.push(e, if k == 0 { zeta / shelf_q } else { zeta });
    }
    s.real = (n % 2 == 1).then_some(e);
    s
}

/// `(1 − α)·x + α·y`: exactly `x` at α = 0 and `y` at α = 1.
fn lerp(x: f64, y: f64, alpha: f64) -> f64 {
    (1.0 - alpha) * x + alpha * y
}

/// The slots between node `a` and node `b` at `alpha` (module docs); `ln_g` = ln G.
fn interpolate(a: &Slots, b: &Slots, alpha: f64, ln_g: f64) -> Slots {
    let mut out = Slots::EMPTY;
    let merge = a.real.filter(|_| b.real.is_none());
    for (k, to) in b.pairs().iter().enumerate() {
        let from = match a.pairs().get(k) {
            Some(&from) => from,
            None => match merge {
                Some(e) if k == a.len => Pair {
                    e: 0.5 * e,
                    zeta: (0.5 * e * ln_g).cosh(),
                },
                _ => Pair {
                    e: 0.0,
                    zeta: to.zeta,
                },
            },
        };
        out.push(lerp(from.e, to.e, alpha), lerp(from.zeta, to.zeta, alpha));
    }
    // A merge leaves b without a real root; a root born starts at gain share 0.
    out.real = b.real.map(|to| lerp(a.real.unwrap_or(0.0), to, alpha));
    out
}

/// The step below `order` and the eased position α in (0, 1) above it (`order` is the eased
/// real order, off the steps).
fn step_and_alpha(order: f64) -> (usize, f64) {
    let m = order.floor();
    (m as usize, order - m)
}

/// The in-between design of a Bell, shelf, Tilt Shelf or All Pass at the eased real `order`
/// (6 dB/oct per order, off the steps; a Bell's above 2) into `p`. Other shapes push nothing.
pub(super) fn sections(p: &mut Prototype, band: &BandParams, order: f64, cache: &mut Cache) {
    match band.shape {
        Shape::Bell => {
            let (m, alpha) = step_and_alpha(order);
            let ln_g = band.gain_db * LN_10 / 20.0;
            let (a, b) = (bell_node(m, band.gain_db), bell_node(m + 1, band.gain_db));
            let bw = 1.0 / bell_section_q(band.q);
            bell(p, &interpolate(&a, &b, alpha, ln_g), ln_g, bw);
        }
        Shape::LowShelf | Shape::HighShelf => {
            let high = band.shape == Shape::HighShelf;
            shelf(p, band.gain_db, band.q, order, high, Kind::Matched, cache);
        }
        Shape::TiltShelf => {
            // The high shelf of 2·G scaled by −G, the real root a tilt step (as the steps).
            // Below 6 dB/oct the shelf's span grows from 0 (the newborn root's exponent, α/2,
            // as the shelves' plateau): the scale follows it, so the tilt grows from today's
            // flat 0 dB/oct Tilt Shelf (the shelf of an empty cascade is not scaled).
            let (m, alpha) = step_and_alpha(order);
            let share = if m == 0 { alpha } else { 1.0 };
            shelf(
                p,
                2.0 * band.gain_db,
                band.q,
                order,
                true,
                Kind::TiltStep,
                cache,
            );
            p.scale_db(-band.gain_db * share);
        }
        Shape::AllPass => {
            let (m, alpha) = step_and_alpha(order);
            all_pass(p, m, band.q, alpha);
        }
        _ => {}
    }
}

/// The Bell's slots through the band transform `s_lp = (s² + 1)/(bw·s)`. A pair with ζ ≤ 1
/// gives `band_pair`'s two sections (zeros at `G^e`, poles at `G^−e`, paired section by
/// section). A merged pair with ζ > 1 has two real low-pass roots `−ρ·w`, `−ρ/w`
/// (`w = ζ + √(ζ² − 1)`, `ρ = G^e`), each a `[1, bw·r, 1]` section: the first section the zero
/// `ρ·w` over the pole `1/(ρ·w)` (a's real root as α → 0), the second `ρ/w` over `w/ρ` (the
/// pad's identity as α → 0); `w` is taken below 1 for a cut, so a cut is the boost inverted
/// section by section. At ζ = 1 both forms are the same two sections while `bw·ρ < 2`; above,
/// `band_pair` groups the four real band roots differently (the cascade is the same).
fn bell(p: &mut Prototype, slots: &Slots, ln_g: f64, bw: f64) {
    for pair in slots.pairs() {
        let rho = (pair.e * ln_g).exp();
        if pair.zeta <= 1.0 {
            let sin_cos = ((1.0 - pair.zeta * pair.zeta).max(0.0).sqrt(), -pair.zeta);
            let mut zeros = [[0.0; 3]; 2];
            let mut count = 0;
            band_pair(sin_cos, bw, rho, &mut |num| {
                if let Some(slot) = zeros.get_mut(count) {
                    *slot = num;
                }
                count += 1;
            });
            let mut j = 0;
            band_pair(sin_cos, bw, 1.0 / rho, &mut |den| {
                if let Some(num) = zeros.get(j) {
                    p.push(Analog::new(*num, den));
                }
                j += 1;
            });
        } else {
            let w = pair.zeta + (pair.zeta * pair.zeta - 1.0).sqrt();
            let w = if ln_g < 0.0 { 1.0 / w } else { w };
            let sec = |r: f64| [1.0, bw * r, 1.0];
            p.push(Analog::new(sec(rho * w), sec(1.0 / (rho * w))));
            p.push(Analog::new(sec(rho / w), sec(w / rho)));
        }
    }
    if let Some(e) = slots.real {
        let rho = (e * ln_g).exp();
        p.push(Analog::new([1.0, bw * rho, 1.0], [1.0, bw / rho, 1.0]));
    }
}

/// The low (or `high`, s → 1/s) shelf of `gain_db` at the eased real `order`: a pair `[1, 2ζρ, ρ²]` over `[1, 2ζ/ρ, 1/ρ²]` (a merged pair with ζ > 1 stays one
/// biquad), the real root `[0, 1, ρ]` over `[0, 1, 1/ρ]` taking `real_kind`.
fn shelf(
    p: &mut Prototype,
    gain_db: f64,
    q: f64,
    order: f64,
    high: bool,
    real_kind: Kind,
    cache: &mut Cache,
) {
    let (m, alpha) = step_and_alpha(order);
    let ln_g = gain_db * LN_10 / 20.0;
    let shelf_q = cache.shelf_q_factor(q);
    let slots = interpolate(
        &shelf_node(m, shelf_q),
        &shelf_node(m + 1, shelf_q),
        alpha,
        ln_g,
    );
    for pair in slots.pairs() {
        let sec = |r: f64| {
            let (c1, c2) = (2.0 * pair.zeta * r, r * r);
            if high { [c2, c1, 1.0] } else { [1.0, c1, c2] }
        };
        let rho = (pair.e * ln_g).exp();
        p.push(Analog::new(sec(rho), sec(1.0 / rho)));
    }
    if let Some(e) = slots.real {
        let sec = |r: f64| if high { [0.0, r, 1.0] } else { [0.0, 1.0, r] };
        let rho = (e * ln_g).exp();
        p.push(Analog {
            num: sec(rho),
            den: sec(1.0 / rho),
            kind: real_kind,
        });
    }
}

/// The All Pass between the orders `m` and `m + 1` at `alpha`: each pole section `[a2, a1, 1]`
/// interpolated linearly from node a's (pairs `[1, 1/q_k, 1]`, the real root `[0, 1, 1]`, a
/// newborn section `[0, 0, 1]`) to node b's, numerator `[a2, −a1, 1]`, `Kind::AllPass`.
fn all_pass(p: &mut Prototype, m: usize, q: f64, alpha: f64) {
    // Pole a1 of pair k of the order-n All Pass: 1/q_k, Q on the highest-Q pair.
    let a1 = |n: usize, k: usize| 2.0 * butterworth_zeta(k, 2 * n) / if k == 0 { q } else { 1.0 };
    let n = m + 1;
    let mut push = |from: [f64; 2], to: [f64; 2]| {
        let (a2, a1) = (lerp(from[0], to[0], alpha), lerp(from[1], to[1], alpha));
        p.push(Analog {
            num: [a2, -a1, 1.0],
            den: [a2, a1, 1.0],
            kind: Kind::AllPass,
        });
    };
    for k in 0..n / 2 {
        let from = if k < m / 2 {
            [1.0, a1(m, k)]
        } else if m % 2 == 1 {
            // a's real root, merged into b's next pair.
            [0.0, 1.0]
        } else {
            [0.0, 0.0]
        };
        push(from, [1.0, a1(n, k)]);
    }
    if n % 2 == 1 {
        // b's real root: a has none (orders alternate), so it is born.
        push([0.0, 0.0], [0.0, 1.0]);
    }
}
