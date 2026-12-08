//! A dynamic band's attack and release times ([`smoother_times`]).
//!
//! - **Attack:** a table of τ over the setting and the frequency at Q 1
//!   ([`ATTACK_TAU_MS`]), bilinear on ln τ over (setting, ln f), calibrated so that through the
//!   band's own detector a −12 dB move reaches 90 % in the times the tests pin; times a Q
//!   factor `clamp(Q, 0.5, 8)^−p(a)` where the knee widens ([`super::knee_widening_q`]).
//! - **Release:** two poles in series ([`RELEASE_TAU_MS`]), the same for every frequency,
//!   Q and shape, log-linear in the setting between its nodes.
//!
//! In Auto both settings read [`AUTO_TIME_PCT`].
//!
//! [`t90_ms`] gives the times the editor shows: the step the tables are pinned on, run through
//! the band's own detector, law and smoother ([`step_run`]).

use std::f64::consts::PI;

use super::auto::{AutoThreshold, effective_threshold_db};
use super::detector::{Detector, DetectorFilter};
use super::law::gain_db;
use super::{
    GainSmoother, SmootherTimes, TIME_DEFAULT_PCT, TIME_MAX_PCT, TIME_MIN_PCT, knee_widening_q,
};
use crate::band::{Dynamics, Shape};
use crate::process::CHUNK;

/// The attack and release setting a band in Auto runs at, in percent (both controls ignored).
pub const AUTO_TIME_PCT: f64 = 50.0;

/// The attack table's setting nodes in percent.
pub const ATTACK_NODES_PCT: [f64; 5] = [0.0, 25.0, 50.0, 75.0, 100.0];
/// The attack table's frequency nodes in Hz; the frequency is clamped to the first … last.
pub const ATTACK_NODES_HZ: [f64; 6] = [30.0, 100.0, 300.0, 1_000.0, 3_000.0, 20_000.0];
/// Attack τ in ms at Q 1, one row per [`ATTACK_NODES_PCT`], one column per
/// [`ATTACK_NODES_HZ`]. The 100 Hz cells of the 25 % and 75 % rows are not calibrated: they are
/// the log-τ interpolation of their row's 30 Hz and 300 Hz cells.
pub const ATTACK_TAU_MS: [[f64; 6]; 5] = [
    [0.544, 0.918, 0.640, 1.141, 1.126, 0.30],
    [0.872, 0.815, 0.766, 1.141, 1.171, 0.332],
    [5.16, 6.55, 5.04, 3.37, 2.74, 1.39],
    [37.57, 26.96, 19.91, 12.97, 9.51, 5.86],
    [112.2, 98.2, 61.6, 38.9, 27.5, 17.9],
];
/// No attack τ below this (ms): the chunk grid (16 samples ≈ 0.33 ms) rules there.
pub const ATTACK_TAU_MIN_MS: f64 = 0.30;
/// The Low Shelf reads the attack table at this frequency, whatever its own.
pub const LOW_SHELF_TIMING_HZ: f64 = 1_000.0;
/// The Q factor's Q is clamped to this range.
pub const Q_FACTOR_MIN: f64 = 0.5;
/// See [`Q_FACTOR_MIN`].
pub const Q_FACTOR_MAX: f64 = 8.0;
/// The Q exponent `p(a)`: `(setting %, p)` nodes, linear between (0 below 25 %).
pub const Q_EXPONENT_NODES: [(f64, f64); 4] =
    [(0.0, 0.0), (25.0, 0.0), (50.0, 0.45), (100.0, 0.25)];

/// The release table's setting nodes in percent.
pub const RELEASE_NODES_PCT: [f64; 6] = [0.0, 25.0, 50.0, 75.0, 90.0, 100.0];
/// Release `(τ_slow, τ_fast)` in ms per [`RELEASE_NODES_PCT`].
pub const RELEASE_TAU_MS: [(f64, f64); 6] = [
    (111.3, 8.94),
    (149.1, 20.2),
    (241.6, 54.91),
    (373.8, 96.3),
    (524.1, 145.5),
    (617.0, 180.0),
];

#[allow(clippy::indexing_slicing)] // evaluated at compile time: an index out of range fails the build
const _: () = {
    let mut i = 0;
    while i < 5 {
        let mut j = 0;
        while j < 6 {
            assert!(ATTACK_TAU_MS[i][j] >= ATTACK_TAU_MIN_MS);
            j += 1;
        }
        i += 1;
    }
    assert!(AUTO_TIME_PCT == 50.0);
};

/// ln x for a positive, finite, normal `x`, evaluable in a constant (the tables' logarithms are
/// worked out at compile time so a call costs no `ln` per cell). Exact to a few ulp.
const fn ln_const(x: f64) -> f64 {
    let bits = x.to_bits();
    let mut e = ((bits >> 52) & 0x7ff) as i64 - 1023;
    let mut m = f64::from_bits((bits & 0x000f_ffff_ffff_ffff) | 0x3ff0_0000_0000_0000);
    if m > std::f64::consts::SQRT_2 {
        m /= 2.0;
        e += 1;
    }
    // ln m = 2·atanh(s), |s| ≤ 0.172: 16 terms are far below an ulp.
    let s = (m - 1.0) / (m + 1.0);
    let s2 = s * s;
    let mut term = s;
    let mut sum = 0.0;
    let mut k = 0;
    while k < 16 {
        sum += term / (2 * k + 1) as f64;
        term *= s2;
        k += 1;
    }
    2.0 * sum + e as f64 * std::f64::consts::LN_2
}

#[allow(clippy::indexing_slicing)] // evaluated at compile time: an index out of range fails the build
const LN_ATTACK_HZ: [f64; 6] = {
    let mut out = [0.0; 6];
    let mut j = 0;
    while j < 6 {
        out[j] = ln_const(ATTACK_NODES_HZ[j]);
        j += 1;
    }
    out
};

#[allow(clippy::indexing_slicing)] // evaluated at compile time: an index out of range fails the build
const LN_ATTACK_TAU_MS: [[f64; 6]; 5] = {
    let mut out = [[0.0; 6]; 5];
    let mut i = 0;
    while i < 5 {
        let mut j = 0;
        while j < 6 {
            out[i][j] = ln_const(ATTACK_TAU_MS[i][j]);
            j += 1;
        }
        i += 1;
    }
    out
};

#[allow(clippy::indexing_slicing)] // evaluated at compile time: an index out of range fails the build
const LN_RELEASE_TAU_MS: [(f64, f64); 6] = {
    let mut out = [(0.0, 0.0); 6];
    let mut i = 0;
    while i < 6 {
        out[i] = (ln_const(RELEASE_TAU_MS[i].0), ln_const(RELEASE_TAU_MS[i].1));
        i += 1;
    }
    out
};

/// The segment of the ascending `nodes` that holds `x` (clamped to the ends) and the weight
/// 0 … 1 inside it.
fn segment<const N: usize>(nodes: &[f64; N], x: f64) -> (usize, f64) {
    let mut i = 0;
    while i + 2 < N && nodes.get(i + 1).is_some_and(|&n| x > n) {
        i += 1;
    }
    let (lo, hi) = match (nodes.get(i), nodes.get(i + 1)) {
        (Some(&lo), Some(&hi)) => (lo, hi),
        _ => return (0, 0.0),
    };
    let w = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    (i, if w.is_nan() { 0.0 } else { w })
}

/// A setting in percent held to 0 … 100 (NaN reads the default).
fn setting(pct: f64) -> f64 {
    if pct.is_nan() {
        TIME_DEFAULT_PCT
    } else {
        pct.clamp(TIME_MIN_PCT, TIME_MAX_PCT)
    }
}

/// ln of the attack τ (ms) at Q 1 for setting `a` (%) and `ln f`.
fn ln_attack_tau_ms(a: f64, ln_f: f64) -> f64 {
    let (i, u) = segment(&ATTACK_NODES_PCT, a);
    let (j, v) = segment(&LN_ATTACK_HZ, ln_f);
    let cell = |i: usize, j: usize| {
        LN_ATTACK_TAU_MS
            .get(i)
            .and_then(|row| row.get(j))
            .copied()
            .unwrap_or(0.0)
    };
    let low = cell(i, j) + v * (cell(i, j + 1) - cell(i, j));
    let high = cell(i + 1, j) + v * (cell(i + 1, j + 1) - cell(i + 1, j));
    low + u * (high - low)
}

/// The Q exponent `p(a)` for setting `a` (%).
fn q_exponent(a: f64) -> f64 {
    let nodes = Q_EXPONENT_NODES.map(|(pct, _)| pct);
    let (i, w) = segment(&nodes, a);
    match (Q_EXPONENT_NODES.get(i), Q_EXPONENT_NODES.get(i + 1)) {
        (Some(&(_, lo)), Some(&(_, hi))) => lo + w * (hi - lo),
        _ => 0.0,
    }
}

/// The frequency (Hz) a band's attack reads the table at: the Free corners' geometric mean,
/// 1 kHz for a Low Shelf, else the band's frequency. Clamped to the table, NaN → 1 kHz.
fn timing_hz(d: &Dynamics, shape: Shape, freq_hz: f64) -> f64 {
    let f = match (d.free, shape) {
        (Some((low, high)), _) => (low * high).sqrt(),
        (None, Shape::LowShelf) => LOW_SHELF_TIMING_HZ,
        (None, _) => freq_hz,
    };
    let (first, last) = (ATTACK_NODES_HZ[0], ATTACK_NODES_HZ[5]);
    if f.is_nan() {
        LOW_SHELF_TIMING_HZ
    } else {
        f.clamp(first, last)
    }
}

/// The smoother times (seconds) of a dynamic band of `shape` at `freq_hz` / `q` with the
/// settings `d`: the attack from the table, the band's timing frequency and its Q factor; the
/// release from the setting alone. In Auto both settings read [`AUTO_TIME_PCT`].
pub fn smoother_times(d: &Dynamics, shape: Shape, freq_hz: f64, q: f64) -> SmootherTimes {
    let (a, r) = if d.auto {
        (AUTO_TIME_PCT, AUTO_TIME_PCT)
    } else {
        (setting(d.attack_pct), setting(d.release_pct))
    };

    let mut ln_tau = ln_attack_tau_ms(a, timing_hz(d, shape, freq_hz).ln());
    if let Some(q) = knee_widening_q(shape, q, d.free.is_some()) {
        let p = q_exponent(a);
        if p != 0.0 && !q.is_nan() {
            ln_tau -= p * q.clamp(Q_FACTOR_MIN, Q_FACTOR_MAX).ln();
        }
    }

    let (k, w) = segment(&RELEASE_NODES_PCT, r);
    let (slow, fast) = match (LN_RELEASE_TAU_MS.get(k), LN_RELEASE_TAU_MS.get(k + 1)) {
        (Some(&(s0, f0)), Some(&(s1, f1))) => (s0 + w * (s1 - s0), f0 + w * (f1 - f0)),
        _ => (0.0, 0.0),
    };

    SmootherTimes {
        attack_s: 1e-3 * ln_tau.exp(),
        release_slow_s: 1e-3 * slow.exp(),
        release_fast_s: 1e-3 * fast.exp(),
    }
}

// ---- t90: the step the times are pinned on ----------------------------------------------------

/// The step's rate, Hz.
pub const STEP_FS: f64 = 48_000.0;
/// The step's two sine peaks, dBFS: the band rests at the first, then the second, on a chunk
/// boundary.
pub const STEP_DBFS: (f64, f64) = (-50.0, -28.0);
/// The step's band: a −12 dB move ([`Dynamics::range_db`]) over a manual threshold of −42 dBFS.
pub const STEP_RANGE_DB: f64 = -12.0;
/// See [`STEP_RANGE_DB`].
pub const STEP_THRESHOLD_DBFS: f64 = -42.0;
/// How long the band rests at each level before the next, s.
pub const STEP_SETTLE_S: f64 = 0.5;
/// How long the attack and the release are followed, s.
pub const STEP_FOLLOW_S: (f64, f64) = (1.0, 2.5);
const _: () = assert!(STEP_FS == 48_000.0 && STEP_DBFS.0 == -50.0 && STEP_DBFS.1 == -28.0);
const _: () = assert!(STEP_RANGE_DB == -12.0 && STEP_THRESHOLD_DBFS == -42.0);
const _: () = assert!(STEP_SETTLE_S == 0.5 && STEP_FOLLOW_S.0 == 1.0 && STEP_FOLLOW_S.1 == 2.5);

/// What [`step_run`] records at every chunk end: the smoothed gain (dB), the detector's level
/// (dBFS) and the threshold in use (dBFS).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StepTrace {
    /// The smoother's output.
    pub g: Vec<f64>,
    /// The detector's level.
    pub level: Vec<f64>,
    /// The threshold in use.
    pub threshold: Vec<f64>,
}

/// Where `filter` listens: a free detector at its corners' geometric middle √(low · high), any
/// other at the band's `freq_hz`.
fn listen_hz(filter: DetectorFilter, freq_hz: f64) -> f64 {
    match filter {
        DetectorFilter::Free { low_hz, high_hz } => (low_hz * high_hz).sqrt(),
        _ => freq_hz,
    }
}

/// Runs `segments` of `(sine peak dBFS, chunks)` — a sine where the detector listens
/// ([`listen_hz`]: the band's `freq_hz`, or the free corners' middle), its phase continuous —
/// through a dynamic band's detector, Auto estimator, law and smoother at `fs`, chunk by chunk
/// (`times` overrides [`smoother_times`] when given). `None` for a shape that cannot be dynamic.
/// It allocates: for the editor and the tests, never the audio thread.
pub fn step_run(
    d: &Dynamics,
    (shape, freq_hz, q): (Shape, f64, f64),
    fs: f64,
    segments: &[(f64, usize)],
    times: Option<SmootherTimes>,
) -> Option<StepTrace> {
    let filter = DetectorFilter::for_band(shape, freq_hz, q, d.free)?;
    let tone_hz = listen_hz(filter, freq_hz);
    let mut det = Detector::new();
    det.configure(filter, fs);
    let mut auto = AutoThreshold::new();
    let mut smoother = GainSmoother::new();
    let times = times.unwrap_or_else(|| smoother_times(d, shape, freq_hz, q));
    let widen = knee_widening_q(shape, q, d.free.is_some());
    let dt = CHUNK as f64 / fs;
    let mut trace = StepTrace::default();
    let mut n = 0usize;
    let mut buf = [0.0f32; CHUNK];
    for &(db, chunks) in segments {
        let amp = 10f64.powf(db / 20.0);
        for _ in 0..chunks {
            for x in &mut buf {
                *x = (amp * (2.0 * PI * tone_hz * n as f64 / fs).sin()) as f32;
                n += 1;
            }
            det.process(&[&buf[..]], 0..CHUNK);
            if !det.flush() {
                det.reset();
            }
            let level = det.level_db();
            auto.step(level, d.range_db, dt);
            let threshold = effective_threshold_db(d, &auto);
            let target = gain_db(level, threshold, d.range_db, 1.0, widen);
            trace.g.push(smoother.step(target, times, dt));
            trace.level.push(level);
            trace.threshold.push(threshold);
        }
    }
    Some(trace)
}

/// Time in ms from the step at chunk `step` (the first chunk of the new level) to the first
/// chunk end where `g` crosses `level` (`down`: g ≤ level, else g ≥ level), interpolated
/// between chunk ends at `fs`; `None` if it never does.
pub fn first_crossing_ms(g: &[f64], step: usize, fs: f64, level: f64, down: bool) -> Option<f64> {
    let chunk_ms = 1000.0 * CHUNK as f64 / fs;
    let past = |v: f64| if down { v <= level } else { v >= level };
    let k = (step.max(1)..g.len()).find(|&k| g.get(k).is_some_and(|&v| past(v)))?;
    let (a, b) = (*g.get(k - 1)?, *g.get(k)?);
    let frac = if b == a { 1.0 } else { (level - a) / (b - a) };
    Some(chunk_ms * ((k - step) as f64 + frac))
}

/// Chunks in `secs` at [`STEP_FS`].
fn step_chunks(secs: f64) -> usize {
    (secs * STEP_FS / CHUNK as f64).ceil() as usize
}

/// The step's band: `d`'s attack, release and detector over [`STEP_RANGE_DB`] and
/// [`STEP_THRESHOLD_DBFS`], Auto off.
fn step_band(d: &Dynamics) -> Dynamics {
    Dynamics {
        range_db: STEP_RANGE_DB,
        threshold_db: STEP_THRESHOLD_DBFS,
        auto: false,
        ..*d
    }
}

/// The attack's t90 in ms: from the step up ([`STEP_DBFS`]) to 90 % of the −12 dB move, for a
/// band of `shape` at `freq_hz` / `q` with `d`'s settings (its range, threshold and Auto set
/// aside); infinite if it never gets there. `None` for a shape that cannot be dynamic.
pub fn attack_t90_ms(d: &Dynamics, shape: Shape, freq_hz: f64, q: f64) -> Option<f64> {
    let settle = step_chunks(STEP_SETTLE_S);
    let segments = [
        (STEP_DBFS.0, settle),
        (STEP_DBFS.1, step_chunks(STEP_FOLLOW_S.0)),
    ];
    let trace = step_run(&step_band(d), (shape, freq_hz, q), STEP_FS, &segments, None)?;
    let level = 0.9 * STEP_RANGE_DB;
    Some(first_crossing_ms(&trace.g, settle, STEP_FS, level, true).unwrap_or(f64::INFINITY))
}

/// The release's t50 and t90 in ms: the attack settled at the step's top, then back down
/// ([`STEP_DBFS`]): from there until the move is half and 90 % gone; infinite if it never
/// gets there. `None` for a shape that cannot be dynamic.
pub fn release_t50_t90_ms(d: &Dynamics, shape: Shape, freq_hz: f64, q: f64) -> Option<(f64, f64)> {
    let settle = step_chunks(STEP_SETTLE_S);
    let (low, high) = STEP_DBFS;
    let segments = [
        (low, settle),
        (high, settle),
        (low, step_chunks(STEP_FOLLOW_S.1)),
    ];
    let trace = step_run(&step_band(d), (shape, freq_hz, q), STEP_FS, &segments, None)?;
    let at = |divisor: f64| {
        let level = STEP_RANGE_DB / divisor;
        first_crossing_ms(&trace.g, 2 * settle, STEP_FS, level, false).unwrap_or(f64::INFINITY)
    };
    // Half the move left, then a tenth.
    Some((at(2.0), at(10.0)))
}

/// t90 in ms of a −12 dB move, attack then release, as the code computes it for a band of
/// `shape` at `freq_hz` / `q` with `d`'s attack, release and detector ([`attack_t90_ms`],
/// [`release_t50_t90_ms`]). A time is `None` when its move never reaches 90 %; the release is
/// also `None` when the attack never does (it would start from a partial move). `None` for a
/// shape that cannot be dynamic. Runs about 5 s of audio: call it once per change of its
/// inputs, never on the audio thread.
pub fn t90_ms(d: &Dynamics, shape: Shape, freq_hz: f64, q: f64) -> Option<T90> {
    let reached = |ms: f64| ms.is_finite().then_some(ms);
    let Some(attack) = reached(attack_t90_ms(d, shape, freq_hz, q)?) else {
        return Some((None, None));
    };
    let (_, release) = release_t50_t90_ms(d, shape, freq_hz, q)?;
    Some((Some(attack), reached(release)))
}

/// The attack's and the release's t90 in ms, each `None` when it is never reached.
pub type T90 = (Option<f64>, Option<f64>);

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // a test may panic
mod tests {
    use super::*;

    #[test]
    fn const_ln_matches_ln() {
        for x in [
            0.3,
            1.0,
            1.05,
            2.0,
            30.0,
            617.0,
            20_000.0,
            std::f64::consts::SQRT_2 * (1.0 - 1e-12),
            std::f64::consts::SQRT_2 * (1.0 + 1e-12),
        ] {
            let (a, b) = (ln_const(x), f64::ln(x));
            assert!(
                (a - b).abs() <= 4.0 * f64::EPSILON * b.abs().max(1.0),
                "{x}"
            );
        }
    }

    #[test]
    fn nodes_read_their_table_cells() {
        let d = Dynamics {
            auto: false,
            ..Dynamics::DEFAULT
        };
        for (i, &a) in ATTACK_NODES_PCT.iter().enumerate() {
            for (j, &f) in ATTACK_NODES_HZ.iter().enumerate() {
                let t = smoother_times(&Dynamics { attack_pct: a, ..d }, Shape::Bell, f, 1.0);
                let want = 1e-3 * ATTACK_TAU_MS[i][j];
                assert!((t.attack_s - want).abs() <= 1e-12 * want, "{a} % {f} Hz");
            }
        }
        for (k, &r) in RELEASE_NODES_PCT.iter().enumerate() {
            let t = smoother_times(
                &Dynamics {
                    release_pct: r,
                    ..d
                },
                Shape::Bell,
                1000.0,
                1.0,
            );
            let (slow, fast) = RELEASE_TAU_MS[k];
            assert!((t.release_slow_s - 1e-3 * slow).abs() <= 1e-15, "{r} %");
            assert!((t.release_fast_s - 1e-3 * fast).abs() <= 1e-15, "{r} %");
        }
    }

    #[test]
    fn q_exponent_follows_its_nodes() {
        for (a, p) in [
            (0.0, 0.0),
            (25.0, 0.0),
            (37.5, 0.225),
            (50.0, 0.45),
            (75.0, 0.35),
            (100.0, 0.25),
        ] {
            assert!((q_exponent(a) - p).abs() < 1e-12, "{a}");
        }
    }

    /// Between nodes τ is the geometric mean of its neighbours (log-τ, log-f interpolation);
    /// interpolating τ or f linearly fails these.
    #[test]
    fn off_node_times_are_geometric_means_of_their_neighbours() {
        let d = Dynamics {
            auto: false,
            ..Dynamics::DEFAULT
        };
        let attack_ms = |a: f64, f: f64| {
            let d = Dynamics { attack_pct: a, ..d };
            1e3 * smoother_times(&d, Shape::Bell, f, 1.0).attack_s
        };
        let close = |got: f64, want: f64, what: &str| {
            assert!((got - want).abs() <= 1e-9 * want, "{what}: {got} vs {want}");
        };
        // Between settings (50 / 75 %) at 1 kHz.
        close(
            attack_ms(62.5, 1_000.0),
            (3.37f64 * 12.97).sqrt(),
            "62.5 %, 1 kHz",
        );
        // Between frequencies (1 / 3 kHz) at 100 %.
        close(
            attack_ms(100.0, 3.0e6f64.sqrt()),
            (38.9f64 * 27.5).sqrt(),
            "100 %, √(1 k · 3 k)",
        );
        // Off both: 87.5 %, √(300 · 1 k).
        close(
            attack_ms(87.5, 3.0e5f64.sqrt()),
            (19.91f64 * 12.97 * 61.6 * 38.9).powf(0.25),
            "87.5 %, √(300 · 1 k)",
        );
        // Release between 0 and 25 %.
        let t = smoother_times(
            &Dynamics {
                release_pct: 12.5,
                ..d
            },
            Shape::Bell,
            1_000.0,
            1.0,
        );
        close(
            1e3 * t.release_slow_s,
            (111.3f64 * 149.1).sqrt(),
            "release slow 12.5 %",
        );
        close(
            1e3 * t.release_fast_s,
            (8.94f64 * 20.2).sqrt(),
            "release fast 12.5 %",
        );
    }
}
