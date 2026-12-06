//! Auto Gain's law: the flat gain put after the EQ,
//! as a **target** in the linear domain. Every number below is measured; nothing is fitted
//! here:
//!
//! `T = clamp(Σ_i w_i / Σ_i w_i·|H(f_i)|, 10^−1.5, 10^+1.5)`, a sum over the [`POINTS`] points
//! `f_i = 20·1000^(i/512)`, with `w` linear in f between the [`W_NODES`] and `|H|` the composite
//! **analog** magnitude of the counted bands (`filter::analog_magnitude_sq`, the prototype the
//! digital design is built from). In dB, `20·log10 T = clamp(−20·log10(Σ w·|H| / Σ w), −30, +30)`.
//!
//! The interface is [`EqProcessor::set_band`](super::EqProcessor::set_band),
//! which only sets the band's dirty bit, and
//! [`EqProcessor::auto_gain_target`](super::EqProcessor::auto_gain_target), which evaluates the
//! dirty bands and nothing else; `EqProcessor::process` never calls it. Memory (C6): one heap block
//! of `(MAX_BANDS + 3) × 513` f64 allocated in `EqProcessor::new`, never again.
#![deny(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use super::{Band, Topology};
use crate::band::{MAX_BANDS, Shape};
use crate::filter;

/// Points of the law's sum, i = 0 … 512 (20 Hz and 20 kHz both included).
// The law's formula: "a SUM over the 513 points f_i = 20·1000^(i/512)" (proved
// by a Q 40 Bell on point 290 against one half way between, −0.0037690 dB measured).
pub const POINTS: usize = 513;
const _: () = assert!(POINTS == 513);

/// The lowest point of the sum, Hz (`f_0`).
// The law's formula.
pub const GRID_LO_HZ: f64 = 20.0;
const _: () = assert!(GRID_LO_HZ == 20.0);

/// The ratio of the highest point to the lowest (`f_512 = 20 kHz`).
// The law's formula.
pub const GRID_SPAN: f64 = 1000.0;
const _: () = assert!(GRID_SPAN == 1000.0);

/// The weight's nodes `(Hz, w)`: `w` is linear **in f** between them (the closed form, `law.py`
/// `W_NODES`; every value the round number the free fit returned, nothing fitted here).
// The law's closed form: (20 Hz, 0.035), (30, 0.2), (60, 0.85), (90, 1),
// (6250, 1), (18000, 0.4), (20000, 0); all 418 data to 3.75e-5 dB.
pub const W_NODES: [(f64, f64); 7] = [
    (20.0, 0.035),
    (30.0, 0.2),
    (60.0, 0.85),
    (90.0, 1.0),
    (6250.0, 1.0),
    (18_000.0, 0.4),
    (20_000.0, 0.0),
];
const _: () = assert!(
    W_NODES[0].0 == 20.0
        && W_NODES[0].1 == 0.035
        && W_NODES[1].0 == 30.0
        && W_NODES[1].1 == 0.2
        && W_NODES[2].0 == 60.0
        && W_NODES[2].1 == 0.85
        && W_NODES[3].0 == 90.0
        && W_NODES[3].1 == 1.0
        && W_NODES[4].0 == 6250.0
        && W_NODES[4].1 == 1.0
        && W_NODES[5].0 == 18_000.0
        && W_NODES[5].1 == 0.4
        && W_NODES[6].0 == 20_000.0
        && W_NODES[6].1 == 0.0
);

/// The offset's limit in dB: `offset = clamp(law, −LIMIT_DB, +LIMIT_DB)`.
// Every set whose law lies beyond ±30 dB reads
// +29.9999998 / −30.0000005 dB; rows at law +29.9496 / −29.9573 meet the law.
pub const LIMIT_DB: f64 = 30.0;
const _: () = assert!(LIMIT_DB == 30.0);

/// The largest target, `10^(LIMIT_DB/20)` = `10^1.5` (+30 dB).
pub const T_MAX: f64 = 31.622_776_601_683_793;
const _: () = assert!(T_MAX > 31.622_776_6 && T_MAX < 31.622_776_7);

/// The smallest target, `10^(−LIMIT_DB/20)` = `10^−1.5` (−30 dB).
pub const T_MIN: f64 = 0.031_622_776_601_683_79;
const _: () = assert!(T_MIN > 0.031_622_776_6 && T_MIN < 0.031_622_776_7 && T_MIN < T_MAX);

/// Every band's `|H|²` row, then these three rows.
const ROW_FREQ: usize = MAX_BANDS;
const ROW_W: usize = MAX_BANDS + 1;
const ROW_COMP: usize = MAX_BANDS + 2;
const ROWS: usize = MAX_BANDS + 3;
const _: () = assert!(ROW_FREQ + 1 == ROW_W && ROW_W + 1 == ROW_COMP && ROW_COMP + 1 == ROWS);
// The dirty and counted masks are one bit per band.
const _: () = assert!(MAX_BANDS <= u32::BITS as usize);

/// The law's state: the per-band rows, the dirty and counted masks, `Σ w` and the last target.
#[derive(Clone)]
pub(super) struct AutoGain {
    /// One heap block (C6): rows `0 … MAX_BANDS − 1` hold each band's `|H(f_i)|²` (valid where
    /// its `counted` bit is set), then the grid frequencies, the weights and the composite.
    rows: Box<[[f64; POINTS]]>,
    /// Bands changed since the last evaluation.
    dirty: u32,
    /// Bands whose row is part of the composite (used, enabled, designed, not an All Pass).
    counted: u32,
    /// `Σ w_i`, by [`weighted_sum`] over a composite of ones (C2: the same code and order as S).
    sum_w: f64,
    /// The last target.
    t: f64,
}

impl std::fmt::Debug for AutoGain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AutoGain")
            .field("dirty", &format_args!("{:#010x}", self.dirty))
            .field("counted", &format_args!("{:#010x}", self.counted))
            .field("sum_w", &self.sum_w)
            .field("t", &self.t)
            .finish_non_exhaustive()
    }
}

impl AutoGain {
    /// Every slot unused: `T = 1`. Allocates the one block (not on the audio thread).
    pub(super) fn new() -> AutoGain {
        // Built on the heap row by row: no stack temporary larger than one row (C6).
        let mut rows = vec![[1.0f64; POINTS]; ROWS].into_boxed_slice();
        let mut sum_w = 0.0;
        if let Some([freq, w, comp]) = rows.get_mut(ROW_FREQ..ROWS) {
            for (i, (f, w)) in freq.iter_mut().zip(w.iter_mut()).enumerate() {
                *f = grid_hz(i);
                *w = weight(*f);
            }
            sum_w = weighted_sum(w, comp);
        }
        AutoGain {
            rows,
            dirty: 0,
            counted: 0,
            sum_w,
            t: 1.0,
        }
    }

    /// Marks band `i` changed (out of range: ignored). The only work `set_band` does here.
    pub(super) fn mark(&mut self, i: usize) {
        if i < MAX_BANDS {
            self.dirty |= 1 << i;
        }
    }

    /// Whether the next [`target`](Self::target) evaluates.
    pub(super) fn pending(&self) -> bool {
        self.dirty != 0
    }

    /// The target for `bands`: the cached value when no band is dirty; else each dirty band's row
    /// (at most `MAX_BANDS × POINTS × MAX_SECTIONS` section terms), the composite of the counted
    /// rows (`MAX_BANDS × POINTS`) and the law. Allocation and lock free; every loop is bounded by
    /// the constants above.
    pub(super) fn target(&mut self, bands: &mut [Band; MAX_BANDS]) -> f64 {
        if self.dirty == 0 {
            return self.t;
        }
        let Some((band_rows, rest)) = self.rows.split_at_mut_checked(MAX_BANDS) else {
            return self.t;
        };
        let [freq, w, comp] = rest else {
            return self.t;
        };
        for (i, (row, band)) in band_rows.iter_mut().zip(bands.iter_mut()).enumerate() {
            let bit = 1u32 << i;
            if self.dirty & bit == 0 {
                continue;
            }
            // Counted: the band the processor holds as its target (after `set_band`'s clamp; a
            // held topology change counts as its target), used, enabled and designed — what
            // `Band::wanted` turns on. All Pass is |H| = 1 by construction; a band
            // without a design passes audio unchanged (drawn = heard), so it counts as 1 too.
            let counted = match (band.wanted(), band.target) {
                (Topology::On(..), Some(p)) if p.shape != Shape::AllPass => {
                    filter::analog_magnitude_sq(&p, freq, row, &mut band.cache).is_ok()
                }
                _ => false,
            };
            if counted {
                self.counted |= bit;
            } else {
                self.counted &= !bit;
            }
        }
        self.dirty = 0;
        if self.counted == 0 {
            // C2: no band contributes, exactly 1.
            self.t = 1.0;
            return self.t;
        }
        comp.fill(1.0);
        for (i, row) in band_rows.iter().enumerate() {
            if self.counted & (1u32 << i) != 0 {
                for (c, r) in comp.iter_mut().zip(row.iter()) {
                    *c *= *r;
                }
            }
        }
        self.t = law(self.sum_w, weighted_sum(w, comp), self.t);
        self.t
    }

    /// The composite row and the weights, for the tests.
    #[cfg(test)]
    pub(super) fn composite_and_weights(&self) -> Option<(&[f64; POINTS], &[f64; POINTS])> {
        match self.rows.get(ROW_W..ROWS) {
            Some([w, comp]) => Some((comp, w)),
            _ => None,
        }
    }

    /// `Σ w_i`.
    #[cfg(test)]
    pub(super) fn sum_w(&self) -> f64 {
        self.sum_w
    }
}

/// `f_i = 20·1000^(i/512)` Hz.
pub fn grid_hz(i: usize) -> f64 {
    GRID_LO_HZ * GRID_SPAN.powf(i as f64 / (POINTS - 1) as f64)
}

/// The weight at `f` Hz: linear in f between the [`W_NODES`], 0 outside them (the grid lies
/// inside: `f_0` and `f_512` are the first and last node).
pub fn weight(f: f64) -> f64 {
    let mut prev = W_NODES[0];
    if f < prev.0 {
        return 0.0;
    }
    for &(nf, nw) in W_NODES.iter().skip(1) {
        if f < nf {
            // As numpy `interp` (`law.py` `w_closed`): the segment's slope times the distance
            // from its left node, plus the left node's weight.
            return (nw - prev.1) / (nf - prev.0) * (f - prev.0) + prev.1;
        }
        prev = (nf, nw);
    }
    if f == prev.0 { prev.1 } else { 0.0 }
}

/// `Σ_i w_i·√c_i` in index order: one function for `S` and for `Σ w` (C2).
fn weighted_sum(w: &[f64; POINTS], comp: &[f64; POINTS]) -> f64 {
    w.iter().zip(comp.iter()).map(|(w, c)| w * c.sqrt()).sum()
}

/// `T` from `Σ w` and `S = Σ w·|H|` (C1): a NaN `S` keeps `previous`; a zero or subnormal `S`
/// (the composite underflowed) is the +30 dB limit; otherwise `Σ w / S` clamped to
/// [`T_MIN`] … [`T_MAX`] (an infinite `S` gives `T_MIN`).
fn law(sum_w: f64, s: f64, previous: f64) -> f64 {
    if s.is_nan() {
        previous
    } else if s < f64::MIN_POSITIVE {
        T_MAX
    } else {
        (sum_w / s).clamp(T_MIN, T_MAX)
    }
}

#[cfg(test)]
mod tests {
    // Tests may index and unwrap: a panic is a failed test, not an audio-path bug.
    #![allow(clippy::indexing_slicing, clippy::unwrap_used)]

    use super::super::EqProcessor;
    use super::*;
    use crate::band::{BandParams, Slope};

    fn band(shape: Shape, hz: f64, db: f64, slope: f32) -> BandParams {
        BandParams {
            shape,
            slope: Slope::DbPerOct(slope),
            freq_hz: hz,
            gain_db: db,
            q: 1.0,
            enabled: true,
        }
    }

    /// The law in dB before the limit, from the processor's last evaluation.
    fn law_db(p: &EqProcessor) -> f64 {
        let (comp, w) = p.auto_gain.composite_and_weights().unwrap();
        -20.0 * (weighted_sum(w, comp) / p.auto_gain.sum_w()).log10()
    }

    // The grid and the weights against `law.py` (`grid513`, `w_closed`; numpy, printed with
    // repr): the same points and the same interpolation.
    #[test]
    fn grid_and_weights_are_law_py_s() {
        let g = AutoGain::new();
        let (_, w) = g.composite_and_weights().unwrap();
        assert_eq!(grid_hz(0), 20.0);
        assert_eq!(grid_hz(512), 20_000.0);
        for (i, f, wi) in [
            (10, 22.888_838_015_946_46, 0.082_665_827_263_116_62),
            (50, 39.264_380_135_808_11, 0.400_728_236_275_842_4),
            (100, 77.084_577_372_462_12, 0.935_422_886_862_310_6),
            (290, 1_000.572_922_115_046_6, 1.0),
            (450, 8_664.604_534_717_597, 0.876_701_045_035_697_1),
            (500, 17_010.516_308_879_927, 0.450_526_826_780_599_4),
            (511, 19_731.977_913_062_037, 0.053_604_417_387_592_53),
        ] {
            assert!(
                (grid_hz(i) - f).abs() <= 1e-12 * f,
                "f_{i} = {}",
                grid_hz(i)
            );
            assert!((w[i] - wi).abs() <= 1e-12, "w_{i} = {}", w[i]);
        }
        assert_eq!((w[0], w[512]), (0.035, 0.0));
        // Σ w in index order (law.py's weights summed in order: 430.93061197659546).
        assert!(
            (g.sum_w() - 430.930_611_976_595_46).abs() < 1e-9,
            "{}",
            g.sum_w()
        );
    }

    // The weight between the nodes, from the law's seven nodes by hand.
    #[test]
    fn weight_is_linear_in_f_between_the_nodes() {
        for (f, w) in [
            (20.0, 0.035),
            (25.0, 0.1175),
            (30.0, 0.2),
            (45.0, 0.525),
            (75.0, 0.925),
            (90.0, 1.0),
            (1000.0, 1.0),
            (6250.0, 1.0),
            (12_125.0, 0.7),
            (18_000.0, 0.4),
            (19_000.0, 0.2),
            (20_000.0, 0.0),
            (19.99, 0.0),
            (20_000.01, 0.0),
        ] {
            assert!((weight(f) - w).abs() < 1e-15, "w({f}) = {}", weight(f));
        }
    }

    // C1: a NaN sum keeps the previous target; a zero or subnormal sum is +30 dB (the measured
    // limit), not "keep the last"; an infinite one is −30 dB.
    #[test]
    fn c1_guards() {
        let sum_w = 430.0;
        assert_eq!(law(sum_w, f64::NAN, 0.5), 0.5);
        assert_eq!(law(sum_w, 0.0, 0.5), T_MAX);
        assert_eq!(law(sum_w, f64::MIN_POSITIVE / 2.0, 0.5), T_MAX);
        assert_eq!(law(sum_w, 5e-324, 0.5), T_MAX);
        assert_eq!(law(sum_w, f64::INFINITY, 0.5), T_MIN);
        assert_eq!(law(sum_w, 1e-3, 0.5), T_MAX);
        assert_eq!(law(sum_w, 1e9, 0.5), T_MIN);
        assert_eq!(law(sum_w, sum_w, 0.5), 1.0);
        // The limit is ±30 dB in the gain ("offset = clamp(law, −30, +30)").
        assert!((20.0 * T_MAX.log10() - 30.0).abs() < 1e-12);
        assert!((20.0 * T_MIN.log10() + 30.0).abs() < 1e-12);
    }

    // C1: 12 High Cuts 96 dB/oct at 10 Hz and 12 Low Cuts 96 dB/oct at 30 kHz underflow the
    // composite to exactly 0 at all 513 points: +30 dB, and the EQ's audio stays finite.
    #[test]
    fn c1_composite_underflow_reads_the_limit() {
        let mut p = EqProcessor::new(48_000.0, 2);
        for i in 0..MAX_BANDS {
            let b = if i < 12 {
                band(Shape::HighCut, 10.0, 0.0, 96.0)
            } else {
                band(Shape::LowCut, 30_000.0, 0.0, 96.0)
            };
            p.set_band(i, Some(b));
        }
        assert_eq!(p.auto_gain_target(), T_MAX);
        let (comp, _) = p.auto_gain.composite_and_weights().unwrap();
        assert!(comp.iter().all(|&c| c == 0.0), "{comp:?}");
        let mut x: Vec<f32> = (0..4096).map(|n| (0.37 * n as f32).sin() * 0.5).collect();
        let mut y = x.clone();
        for (a, b) in x.chunks_mut(64).zip(y.chunks_mut(64)) {
            p.process(&mut [a, b]);
        }
        assert!(x.iter().chain(&y).all(|v| v.is_finite()));
    }

    // C1: the `rt_safety` / timing stress set (24 bands, mostly 96 dB/oct, ±3 dB) has a law of
    // +797.7 dB (the audio-thread review's number) and reads the +30 dB limit.
    #[test]
    fn c1_stress_set_reads_the_limit() {
        let mut p = EqProcessor::new(48_000.0, 2);
        for i in 0..MAX_BANDS {
            let n = i + 1;
            let boost = n % 2 == 0 || n == 1 || n == 21;
            p.set_band(
                i,
                Some(BandParams {
                    shape: Shape::ALL[i % 10],
                    slope: Slope::DbPerOct(if n == 13 || n == 21 { 30.0 } else { 96.0 }),
                    freq_hz: f64::from(30.0f32 * 1.3f32.powi(i as i32)),
                    gain_db: if boost { 3.0 } else { -3.0 },
                    q: 1.0,
                    enabled: true,
                }),
            );
        }
        assert_eq!(p.auto_gain_target(), T_MAX);
        let db = law_db(&p);
        assert!((db - 797.7).abs() < 0.05, "law {db} dB");
    }

    // C4's sentinels: values no evaluation of the bands below writes (|H|² = 0.25 at every point
    // of band 0's row; a target of 7.0).
    const ROW_SENTINEL: f64 = 0.25;
    const T_SENTINEL: f64 = 7.0;

    /// Two Bells evaluated, then band 0's row and the cached target replaced by the sentinels.
    fn planted() -> EqProcessor {
        let mut p = EqProcessor::new(48_000.0, 2);
        p.set_band(0, Some(band(Shape::Bell, 1000.0, 12.0, 12.0)));
        p.set_band(1, Some(band(Shape::Bell, 5000.0, -6.0, 12.0)));
        p.auto_gain_target();
        p.auto_gain.rows[0] = [ROW_SENTINEL; POINTS];
        p.auto_gain.t = T_SENTINEL;
        p
    }

    // C4: `set_band` only marks the band; it writes neither the band's row nor the target.
    #[test]
    fn c4_set_band_only_marks() {
        let mut p = planted();
        p.set_band(0, Some(band(Shape::Bell, 300.0, 6.0, 12.0)));
        assert!(p.auto_gain.rows[0].iter().all(|&r| r == ROW_SENTINEL));
        assert_eq!(p.auto_gain.t, T_SENTINEL);
        assert_eq!(p.auto_gain.dirty, 1);
    }

    // C4: only dirty bands are evaluated: with band 1 marked, band 0's planted row stays and is
    // the one the composite multiplies.
    #[test]
    fn c4_only_dirty_bands_are_evaluated() {
        let mut p = planted();
        p.set_band(1, Some(band(Shape::Bell, 300.0, 6.0, 12.0)));
        p.auto_gain_target();
        let g = &p.auto_gain;
        assert!(g.rows[0].iter().all(|&r| r == ROW_SENTINEL));
        let (comp, _) = g.composite_and_weights().unwrap();
        for (i, c) in comp.iter().enumerate() {
            assert_eq!(*c, ROW_SENTINEL * g.rows[1][i], "point {i}");
        }
    }

    // A brickwall cut's Auto Gain (`filter::analog_magnitude_sq` on its analog table, through
    // the law as `target` runs it) is finite and within 0.6 dB of the 96 dB/oct cut's at every f0,
    // Low and High Cut, 10 Hz … 30 kHz in 1/12 oct and at 50 Hz (the brickwall review's bound and
    // figures: High Cut 50 Hz 0.499 dB, ≤ 0.10 dB from 300 Hz to 3 kHz; the worst on this grid is
    // 0.562 dB, High Cut 44.9 Hz).
    #[test]
    fn brickwall_cut_auto_gain_is_near_the_96_cut() {
        let freq: [f64; POINTS] = std::array::from_fn(grid_hz);
        let w: [f64; POINTS] = std::array::from_fn(|i| weight(grid_hz(i)));
        let sum_w = weighted_sum(&w, &[1.0; POINTS]);
        let law_db = |b: &BandParams| {
            let mut row = [0.0; POINTS];
            filter::analog_magnitude_sq(b, &freq, &mut row, &mut filter::Cache::new()).unwrap();
            20.0 * law(sum_w, weighted_sum(&w, &row), 1.0).log10()
        };
        let mut f0s: Vec<f64> = (0..)
            .map(|k: i32| 10.0 * (f64::from(k) / 12.0).exp2())
            .take_while(|&f| f < 30_000.0)
            .collect();
        f0s.extend([50.0, 30_000.0]);
        let (mut worst, mut mid) = (0.0f64, 0.0f64);
        for shape in [Shape::LowCut, Shape::HighCut] {
            for &f0 in &f0s {
                let wall = BandParams {
                    slope: Slope::Brickwall,
                    ..band(shape, f0, 0.0, 96.0)
                };
                let (t_wall, t_96) = (law_db(&wall), law_db(&band(shape, f0, 0.0, 96.0)));
                let d = (t_wall - t_96).abs();
                assert!(
                    t_wall.is_finite() && d <= 0.6,
                    "{shape:?} {f0}: {t_wall} vs {t_96}"
                );
                worst = worst.max(d);
                if (300.0..=3000.0).contains(&f0) {
                    mid = mid.max(d);
                }
                if shape == Shape::HighCut && f0 == 50.0 {
                    assert!((d - 0.499).abs() < 1e-3, "High Cut 50 Hz: {d}");
                }
            }
        }
        assert!(mid <= 0.10 && worst > 0.5, "{mid} {worst}");
    }

    // C4: nothing dirty returns the cached target without evaluating.
    #[test]
    fn c4_nothing_dirty_returns_the_cached_target() {
        let mut p = planted();
        assert!(!p.auto_gain_pending());
        assert_eq!(p.auto_gain_target(), T_SENTINEL);
    }
}
