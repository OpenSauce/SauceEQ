//! A dynamic band's state inside the processor: its settings, detector, gain smoother, the
//! move `g` and the move its sections are designed at.
//!
//! Once per chunk ([`BandDynamics::tick`]) the detector is configured from the gliding params,
//! flushed, read, and the law's target goes through the smoother. The band re-designs
//! whenever the glide moves or `g` differs from the designed move, at a designed move that
//! follows `g` under the onset bound ([`TAU_BOUND_R`]). The detector hears the plug-in's input
//! (or the key, for a band whose source is the sidechain), never the cascade.
//!
//! Real-time rules: everything here is inline `Copy` state; no allocation, lock or panic path.
#![deny(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use super::CHUNK;
use crate::band::Shape;
use crate::band::{BandParams, Dynamics};
use crate::dynamics::auto::{AutoThreshold, effective_threshold_db};
use crate::dynamics::detector::{Detector, DetectorFilter, LEVEL_FLOOR_DB};
use crate::dynamics::time::smoother_times;
use crate::dynamics::{GainSmoother, SmootherTimes, knee_widening_q, law};
use crate::units::gain::{GAIN_MAX, GAIN_MIN};
use std::ops::Range;

/// Fallback 1 (approach §2.9; on since #49, whose 24 moving bands overran the average time
/// limit): a tick skips a band's re-design while the glide is still, the move still moves, is
/// not 0.0 and is less than this from the designed move ([`BandDynamics::wants_design`]).
/// 0.0 never skips.
const SKIP_SMALL_MOVES_DB: f64 = 0.05;
/// Fallback 2 (on since #49, on top of fallback 1: its worst case still overran): a dynamic
/// band steps its detection, law and move on every `REDESIGN_STRIDE`-th chunk and ramps its
/// coefficients over `REDESIGN_STRIDE · CHUNK` samples. The glide still steps every chunk.
const REDESIGN_STRIDE: usize = 2;
/// A moving band's `Keep` re-designs ramp per sample; `false` exists for the zipper test's
/// stepped run only.
const INTERPOLATE: bool = true;
const _: () = assert!(SKIP_SMALL_MOVES_DB == 0.05 && REDESIGN_STRIDE == 2 && INTERPOLATE);
/// The onset bound: per re-design tick a moving band's designed move goes at most
/// `TAU_BOUND_R · dt / τp` dB towards `g`, `dt` the tick's time step in samples and `τp` the
/// slowest pole's time constant in samples ([`tau_step`]). A band that changes faster than its
/// own impulse response decays leaves its static twins behind: a low or steep design's state,
/// carried across a large step, overshoots them by up to 18 dB.
pub(super) const TAU_BOUND_R: f64 = 6.0;
const _: () = assert!(TAU_BOUND_R == 6.0);

/// The most a designed move may go in one re-design of time step `dt` samples, for a design
/// whose slowest pole's time constant is `tau` samples ([`TAU_BOUND_R`]).
pub(super) fn tau_step(tau: f64, dt: usize) -> f64 {
    TAU_BOUND_R * dt as f64 / tau
}

/// How a band's slowest pole moves with its move, learnt from its last bounded re-design: the
/// onset bound's step for the next one without designing to read the new design's `τp`.
///
/// The bound asks a step `s` to keep `s ≤ TAU_BOUND_R · dt / τp` for the slower of the active
/// design and the new one. With `τp(base + s) = τp(base) · e^(c·s)` (`c` = d ln τp / d move in
/// the step's direction, measured over the last step), `s = L / (1 + c·L)`, `L` the active
/// design's step, keeps it (`s·e^(c·s) ≤ L` for every `c ≥ 0`); moving towards faster poles
/// (`c ≤ 0`) the active design is the slower and `s = L`. What the new design's poles then
/// ask is checked once it is made: a step past it is owed and taken off the next steps
/// ([`PoleTrend::landed`]), with or without a trend.
///
/// What is guaranteed: every bounded tick leaves the debt `d' ≥ d + |move| − B` (`B` the
/// bound's own step for that tick, from the slower of its two designs; a tick that does not
/// move pays `B`), and a new debt is at most that tick's prediction error, less than one step
/// of the active design. Summed, the moves over any run of bounded ticks stay inside the
/// bound's steps over it plus the debt at its end: plus one step's error. A glide, a regroup,
/// an identity design or a stay at rest drops only the trend, never the debt; only a reset
/// or a band leaving dynamics ([`PoleTrend::NONE`]) clears it. A tick that does not reach
/// [`PoleTrend`] (within the skip, held behind a fade) pays nothing, which only keeps the
/// next steps smaller.
#[derive(Clone, Copy, Debug)]
pub(super) struct PoleTrend {
    /// The params (before the move) and the designed move the trend was measured to, its
    /// d ln τp / d move per dB: valid only while the band is still there.
    known: Option<(BandParams, f64, f64)>,
    /// dB the moves went past the bound so far (≥ 0).
    debt: f64,
}

impl PoleTrend {
    pub(super) const NONE: PoleTrend = PoleTrend {
        known: None,
        debt: 0.0,
    };

    /// The bounded step from the designed move `base` towards `g` for a band at `now` whose
    /// active design's slowest pole is `tau` samples, over `dt` samples, less the debt (0: the
    /// tick pays instead of moving); `None` when the trend does not know this design (the
    /// first bounded tick after rest or a reset, a glide, a regroup, an identity design): the
    /// caller designs to read the new design's `τp`, from [`PoleTrend::first_step`].
    pub(super) fn step(
        &self,
        now: &BandParams,
        base: f64,
        g: f64,
        tau: f64,
        dt: usize,
    ) -> Option<f64> {
        let (p, at, slope) = self.known?;
        if p != *now || at != base || tau <= 1.0 {
            return None;
        }
        let l = tau_step(tau, dt) - self.debt;
        if l <= 0.0 {
            return Some(0.0);
        }
        let c = if g > base { slope } else { -slope };
        Some(if c > 0.0 { l / (1.0 + c * l) } else { l })
    }

    /// A bounded re-design that kept its structure (a regroup's `τp` jumps, so it teaches no
    /// trend: [`PoleTrend::forget`]) landed: `from` = (the designed move before, the active
    /// design's `τp`), `to` = (the move it landed on, the new design's `τp`), over `dt` samples.
    /// Records the trend and the debt; every bounded landing comes here, a regroup's too (its
    /// caller then forgets the trend, keeping the debt). The debt is kept on an identity
    /// design as well: its step is the other design's, so what it owes is still exact, and
    /// writing it off would let a run of ticks pass the bound by more than one step's error.
    pub(super) fn landed(&mut self, now: &BandParams, from: (f64, f64), to: (f64, f64), dt: usize) {
        let ((base, tau_from), (m, tau_to)) = (from, to);
        let owed = self.debt + (m - base).abs() - tau_step(tau_from.max(tau_to), dt);
        self.debt = owed.max(0.0);
        let slope = (tau_to / tau_from).ln() / (m - base);
        self.known =
            (tau_from > 1.0 && tau_to > 1.0 && slope.is_finite()).then_some((*now, m, slope));
    }

    /// A bounded tick without a trend: the active design's step less the debt (≤ 0: the tick
    /// does not move and pays one step).
    pub(super) fn first_step(&self, tau: f64, dt: usize) -> f64 {
        tau_step(tau, dt) - self.debt
    }

    /// The debt in dB (≥ 0): what the moves went past the bound and the next steps still owe.
    #[cfg(test)]
    pub(super) fn owed(&self) -> f64 {
        self.debt
    }

    /// The trend dropped, the debt kept: the next bounded tick designs to read `τp` and still
    /// takes the debt off its step.
    pub(super) fn forget(&mut self) {
        self.known = None;
    }

    /// A bounded tick that did not move: the debt is paid by one step of `tau`.
    pub(super) fn idle(&mut self, tau: f64, dt: usize) {
        self.debt = (self.debt - tau_step(tau, dt)).max(0.0);
    }
}

/// `from` moved towards `to` by at most `step` dB: `to` itself (bit for bit) once within
/// reach, so a release ends on exactly 0.0.
pub(super) fn toward(from: f64, to: f64, step: f64) -> f64 {
    if (to - from).abs() <= step {
        to
    } else if to > from {
        from + step
    } else {
        from - step
    }
}

/// The fallback consts as one processor holds them (read at `new`; unit tests switch them).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Tuning {
    pub(super) skip_db: f64,
    pub(super) stride: usize,
    pub(super) interpolate: bool,
}

impl Tuning {
    pub(super) const DEFAULT: Tuning = Tuning {
        skip_db: SKIP_SMALL_MOVES_DB,
        stride: REDESIGN_STRIDE,
        interpolate: INTERPOLATE,
    };

    /// The stride, at least 1.
    pub(super) const fn stride(&self) -> usize {
        if self.stride == 0 { 1 } else { self.stride }
    }

    /// The coefficient ramp's length in samples, and the move's time step: one stride of
    /// chunks.
    pub(super) const fn ramp_len(&self) -> usize {
        self.stride() * CHUNK
    }
}

/// What one chunk tick hands every band's dynamics: the global Depth, the tuning, and whether
/// this chunk is on the stride (the move steps).
#[derive(Clone, Copy, Debug)]
pub(super) struct Pass {
    pub(super) depth: f64,
    pub(super) tuning: Tuning,
    pub(super) on_stride: bool,
}

/// What a dynamic band did at its last chunk tick ([`super::EqProcessor::dynamic_state`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynamicReadout {
    /// The designed move in dB as heard: the band's gain at the designed move, held to
    /// ±30 dB, less its static gain (the move itself away from the clamp). It trails `g` while
    /// the onset bound holds it.
    pub move_db: f64,
    /// The detector's level in dBFS ([`LEVEL_FLOOR_DB`] for silence or cleared state).
    pub level_db: f64,
    /// The threshold in use, in dBFS.
    pub threshold_db: f64,
}

/// One band's dynamics in the processor.
#[derive(Clone, Copy, Debug)]
pub(super) struct BandDynamics {
    /// The latest `set_dynamics` value, clamped; `None` = static.
    settings: Option<Dynamics>,
    /// The settings last in use: a release runs on them after `settings` went `None`.
    last: Dynamics,
    /// The detector reads the key, when one is given (default off).
    sidechain: bool,
    /// Active or releasing: the detector runs and the readout is shown.
    running: bool,
    detector: Detector,
    smoother: GainSmoother,
    /// The Auto threshold's estimator, stepped while Auto is on and dropped while it is off, so
    /// Auto switched on again starts fresh (`None` = fresh, at its floor: `AutoThreshold::new`
    /// is not `const`).
    auto: Option<AutoThreshold>,
    /// The smoother times and what they were computed for (settings, shape, gliding freq and
    /// Q, fs): recomputed only when one of those moves.
    times: SmootherTimes,
    times_for: Option<(Dynamics, Shape, f64, f64, f64)>,
    /// The move the band's active sections are designed at (0.0: the static design).
    pub(super) designed: f64,
    /// `designed` as heard, after the ±30 dB clamp: what the readout reports.
    heard: f64,
    /// The move before this stride tick's smoother step: a move equal to it holds still, so
    /// the skip lets it land ([`BandDynamics::wants_design`]).
    held_g: f64,
    /// The move's target at the last stride tick is 0.0 (a release): the skip is off, so the
    /// final approach to the static band designs every tick ([`BandDynamics::wants_design`]).
    releasing_to_0: bool,
    readout: DynamicReadout,
    /// The next re-design steps (no ramp): the guard zeroed the sections' state, so the band
    /// recovers like a reset one.
    step_next: bool,
}

impl BandDynamics {
    pub(super) const IDLE: BandDynamics = BandDynamics {
        settings: None,
        last: Dynamics::DEFAULT,
        sidechain: false,
        running: false,
        detector: Detector::new(),
        smoother: GainSmoother::new(),
        auto: None,
        times: SmootherTimes::INSTANT,
        times_for: None,
        designed: 0.0,
        heard: 0.0,
        held_g: 0.0,
        releasing_to_0: false,
        step_next: false,
        readout: DynamicReadout {
            move_db: 0.0,
            level_db: LEVEL_FLOOR_DB,
            threshold_db: 0.0,
        },
    };

    /// New settings (clamped). `None` releases a running move; with nothing left to release
    /// the band is static at once.
    pub(super) fn set(&mut self, d: Option<Dynamics>) {
        self.settings = d.map(Dynamics::clamp);
        if let Some(d) = self.settings {
            self.last = d;
        } else if self.g() == 0.0 && self.designed == 0.0 {
            self.discard();
        }
    }

    pub(super) fn set_sidechain(&mut self, on: bool) {
        self.sidechain = on;
    }

    pub(super) const fn uses_key(&self) -> bool {
        self.sidechain
    }

    /// The current move in dB.
    pub(super) const fn g(&self) -> f64 {
        self.smoother.gain_db()
    }

    /// The move or the designed move is not 0.0: the band ramps and the onset bound and the
    /// boundary-first regroup apply. At rest (both 0.0) it is the static band.
    pub(super) fn moving(&self) -> bool {
        self.g() != 0.0 || self.designed != 0.0
    }

    /// `p` at the effective gain of the move `m`: `p` itself while `m` is 0.0 (so a move back
    /// to 0 designs `p` bit for bit), else its gain plus `m`, held to ±30 dB. `p`'s gain is
    /// `set_band`'s, already clamped: a Depth-scaled gain past ±30 still hears its move.
    pub(super) fn effective_at(&self, p: &BandParams, m: f64) -> BandParams {
        if m == 0.0 || !p.shape.has_gain() {
            return *p;
        }
        BandParams {
            gain_db: (p.gain_db + m).clamp(GAIN_MIN, GAIN_MAX),
            ..*p
        }
    }

    /// The active sections are now designed at the move `m` on `p` (the params `effective_at`
    /// was given); the readout shows the move heard: `m` while `p`'s gain plus `m` is inside
    /// ±30 dB (bit for bit), else the clamped gain less `p`'s.
    pub(super) fn designed_to(&mut self, m: f64, p: &BandParams) {
        self.designed = m;
        let sum = p.gain_db + m;
        self.heard = if !p.shape.has_gain() || (GAIN_MIN..=GAIN_MAX).contains(&sum) {
            m
        } else {
            sum.clamp(GAIN_MIN, GAIN_MAX) - p.gain_db
        };
        self.readout.move_db = self.heard;
    }

    /// Band off, unused or a shape without gain: everything back to rest, no release (the
    /// topology crossfade covers the step). The detector is a fresh one (no filter), so the next
    /// tick configures it at the rate of that moment (a rate may have changed meanwhile).
    pub(super) fn discard(&mut self) {
        self.running = false;
        self.detector = Detector::new();
        self.smoother.reset();
        self.auto = None;
        self.designed = 0.0;
        self.heard = 0.0;
        self.held_g = 0.0;
        self.releasing_to_0 = false;
        self.step_next = false;
    }

    /// The guard: detector, smoother and Auto estimator cleared, the readout shows it.
    /// `designed` stays what the sections hold, so the next tick designs the band back to its
    /// static gain: at once if `step` (the sections' state was zeroed), else through the ramp
    /// and the onset bound (the sections still play).
    fn clear(&mut self, step: bool) {
        self.step_next = step;
        self.detector.reset();
        self.smoother.reset();
        self.auto = None;
        self.readout.move_db = 0.0;
        self.readout.level_db = LEVEL_FLOOR_DB;
        self.readout.threshold_db = self.threshold(&self.settings.unwrap_or(self.last));
    }

    /// The threshold in use: the Auto estimate (fresh: its floor) while Auto is on, else the
    /// manual one.
    fn threshold(&self, d: &Dynamics) -> f64 {
        match (&self.auto, d.auto) {
            (Some(auto), _) => effective_threshold_db(d, auto),
            (None, false) => d.threshold_db,
            (None, true) => {
                // A fresh estimate at its floor, read for `d`'s range (a step at the floor
                // level over no time leaves it there).
                let mut fresh = AutoThreshold::new();
                fresh.step(LEVEL_FLOOR_DB, d.range_db, 0.0);
                effective_threshold_db(d, &fresh)
            }
        }
    }

    /// `EqProcessor::reset` / a rate change: state cleared, the band designed static, and an
    /// active band's detector re-designed at `fs` (`configure` keeps state across a rate change
    /// and `DetectorFilter` holds no rate, so a filter compare would never notice).
    pub(super) fn reset(&mut self, capable: bool, p: &BandParams, fs: f64) {
        self.discard();
        let Some(d) = self.settings.filter(|_| capable) else {
            return;
        };
        if let Some(f) = DetectorFilter::for_band(p.shape, p.freq_hz, p.q, d.free) {
            self.detector.configure(f, fs);
        }
        self.running = true;
        self.readout = DynamicReadout {
            move_db: 0.0,
            level_db: LEVEL_FLOOR_DB,
            threshold_db: self.threshold(&d),
        };
    }

    /// The chunk step (A3): `capable` = the band is on with a gain shape, `now` the gliding
    /// params. Off the stride only a release's end is checked. `hold`: the band is fading in
    /// from Off, so the detector (and an Auto threshold) run but the move stays where it is
    /// (0.0: the band was discarded while off) and nothing new is designed until the fade
    /// ends. Afterwards the band re-designs if [`BandDynamics::wants_design`].
    pub(super) fn tick(
        &mut self,
        capable: bool,
        now: &BandParams,
        fs: f64,
        pass: &Pass,
        hold: bool,
    ) {
        if !capable {
            self.discard();
            return;
        }
        let releasing = self.settings.is_none();
        if !self.running {
            if releasing {
                return;
            }
            self.running = true;
        }
        if releasing && self.g() == 0.0 && self.designed == 0.0 {
            self.discard();
            return;
        }
        if !pass.on_stride {
            return;
        }
        let d = self.settings.unwrap_or(self.last);
        if let Some(f) = DetectorFilter::for_band(now.shape, now.freq_hz, now.q, d.free)
            && self.detector.filter() != Some(f)
        {
            self.detector.configure(f, fs);
        }
        let level = if self.detector.flush() {
            self.detector.level_db()
        } else {
            // The sections' state is not known here: a non-finite input has them non-finite
            // too, and their guard at the block end steps the band anyway.
            self.clear(true);
            LEVEL_FLOOR_DB
        };
        let dt = pass.tuning.ramp_len() as f64 / fs;
        if d.auto {
            self.auto
                .get_or_insert_with(AutoThreshold::new)
                .step(level, d.range_db, dt);
        } else {
            self.auto = None;
        }
        let threshold = self.threshold(&d);
        let target = if releasing {
            0.0
        } else {
            let widen = knee_widening_q(now.shape, now.q, d.free.is_some());
            law::gain_db(level, threshold, d.range_db, pass.depth, widen)
        };
        let key = (d, now.shape, now.freq_hz, now.q, fs);
        if self.times_for != Some(key) {
            self.times = smoother_times(&d, now.shape, now.freq_hz, now.q);
            self.times_for = Some(key);
        }
        self.held_g = self.g();
        self.releasing_to_0 = target == 0.0;
        if !hold {
            self.smoother.step(target, self.times, dt);
        }
        // The designed move, as heard, until this tick's re-design (if any) lands.
        self.readout = DynamicReadout {
            move_db: self.heard,
            level_db: level,
            threshold_db: threshold,
        };
    }

    /// Whether the move asks for a re-design: it differs from the designed move, unless the
    /// difference is below `skip_db` while the move still moves and is not 0.0. The difference
    /// is the designed move against the move, accumulated over the skipped ticks (never one
    /// tick's step), so a designed move that trails by `skip_db` or more re-designs each stride
    /// tick, however small the onset bound's step ([`TAU_BOUND_R`]). A move that holds still
    /// this tick, or is back at 0.0, always re-designs: every band lands on its move exactly,
    /// and a release ends exactly static. While the move's target is 0.0 (a release) nothing
    /// is skipped: the approach to the static band designs every tick, so its small steps do
    /// not land as rare 0.05 dB ones (`b2_the_skip_on_a_release_to_0` measures the zipper).
    pub(super) fn wants_design(&self, skip_db: f64) -> bool {
        let g = self.g();
        g != self.designed
            && (g == 0.0
                || g == self.held_g
                || self.releasing_to_0
                || (g - self.designed).abs() >= skip_db)
    }

    /// Whether the next re-design must step (the guard ran since the last tick); consumed by
    /// every tick, whether or not it re-designs.
    pub(super) fn take_step(&mut self) -> bool {
        std::mem::take(&mut self.step_next)
    }

    /// Feeds samples `range` of `src` (the input, or the key) to a running detector; a
    /// non-finite key sample reads as silence (a non-finite input trips the sections' guard).
    pub(super) fn detect<C: AsRef<[f32]>>(&mut self, src: &[C], range: Range<usize>) {
        match (self.running, self.sidechain) {
            (true, true) => self.detector.process_key(src, range),
            (true, false) => self.detector.process(src, range),
            (false, _) => {}
        }
    }

    /// Block end: the detector's denormals flushed; `false` if its state is non-finite.
    pub(super) fn flush(&mut self) -> bool {
        !self.running || self.detector.flush()
    }

    /// After a non-finite block: the guard's clear. `sections_lost`: the sections' state was
    /// zeroed, so the next re-design steps; else (the detector alone) the band releases from
    /// its move through the ramps.
    pub(super) fn guard(&mut self, sections_lost: bool) {
        if self.running {
            self.clear(sections_lost);
        } else {
            self.discard();
        }
    }

    pub(super) fn readout(&self) -> Option<DynamicReadout> {
        self.running.then_some(self.readout)
    }
}

/// #60 R1b: the block-end guard's two cases on a sidechain band held at −12 (Bell 1 kHz Q 1,
/// threshold −30, main tone −20 dBFS, key tone −10 dBFS, stereo, 512-sample blocks). The key
/// path reads a non-finite key as silence, so a detector-only fault is injected directly.
#[cfg(test)]
mod guard_tests {
    // Tests may index, unwrap and panic: a panic is a failed test, not an audio-path bug.
    #![allow(
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )]

    use super::super::{EqProcessor, Path};
    use crate::band::{BandParams, Dynamics, Shape, Slope};
    use std::f64::consts::PI;

    const FS: f64 = 48_000.0;
    const BLOCK: usize = 512;

    /// One block from sample `n` on; channel 0 out.
    fn block(p: &mut EqProcessor, n: &mut usize) -> Vec<f32> {
        let tone = |db: f64| -> Vec<f32> {
            let a = 10f64.powf(db / 20.0);
            (*n..*n + BLOCK)
                .map(|i| (a * (2.0 * PI * 1_000.0 * i as f64 / FS).sin()) as f32)
                .collect()
        };
        let (mut l, k) = (tone(-20.0), tone(-10.0));
        let mut r = l.clone();
        p.process_with_key(&mut [&mut l, &mut r], Some(&[&k, &k]));
        *n += BLOCK;
        l
    }

    /// 100 ms of blocks.
    fn run(p: &mut EqProcessor, n: &mut usize) -> Vec<f32> {
        (0..(FS * 0.1) as usize / BLOCK + 1)
            .flat_map(|_| block(p, n))
            .collect()
    }

    fn max_d2(x: &[f32]) -> f64 {
        x.windows(3)
            .map(|w| (f64::from(w[0]) - 2.0 * f64::from(w[1]) + f64::from(w[2])).abs())
            .fold(0.0, f64::max)
    }

    fn held() -> (EqProcessor, usize) {
        let mut p = EqProcessor::new(FS, 2);
        p.set_band(
            0,
            Some(BandParams {
                shape: Shape::Bell,
                slope: Slope::DbPerOct(12.0),
                freq_hz: 1_000.0,
                gain_db: 0.0,
                q: 1.0,
                enabled: true,
            }),
        );
        p.set_dynamics(
            0,
            Some(Dynamics {
                range_db: -12.0,
                threshold_db: -30.0,
                auto: false,
                attack_pct: 50.0,
                release_pct: 50.0,
                free: None,
            }),
        );
        p.set_dynamic_source(0, true);
        let mut n = 0;
        for _ in 0..FS as usize / BLOCK {
            block(&mut p, &mut n);
        }
        assert_eq!(p.dynamic_state(0).unwrap().move_db, -12.0);
        (p, n)
    }

    #[test]
    fn r1b_a_detector_fault_alone_keeps_the_sections_and_releases_through_the_ramps() {
        let (mut p, mut n) = held();
        let mut twin = p.clone();
        let band = &mut p.bands[0];
        band.dynamics.detector.process(&[[f32::NAN]], 0..1);
        let state = band.active.state;
        band.flush();
        assert_eq!(
            band.active.state, state,
            "the sections' audio state is kept"
        );
        assert!(!band.dynamics.step_next, "no step: the move ramps");
        assert_eq!(band.dynamics.readout.move_db, 0.0, "the dynamics cleared");
        let mut tn = n;
        let (out, finite) = (run(&mut p, &mut n), run(&mut twin, &mut tn));
        let (d2, finite_d2) = (max_d2(&out), max_d2(&finite));
        // The dip and the attack back through the ramps: 3.1 × the held run's (measured);
        // a step back to static (the guard with `step_next`) is 164 ×.
        assert!(d2 <= 4.0 * finite_d2, "|2nd diff| {d2} vs {finite_d2}");
    }

    #[test]
    fn r1b_non_finite_sections_still_zero_the_state_and_step() {
        for with_detector in [true, false] {
            let (mut p, _) = held();
            let band = &mut p.bands[0];
            if with_detector {
                band.dynamics.detector.process(&[[f32::NAN]], 0..1);
            }
            band.active.state[0][0][0] = f64::NAN;
            band.flush();
            assert_eq!(band.active.state, Path::OFF.state, "{with_detector}");
            assert!(band.dynamics.step_next, "{with_detector}");
            assert_eq!(band.dynamics.readout.move_db, 0.0, "{with_detector}");
        }
    }
}
