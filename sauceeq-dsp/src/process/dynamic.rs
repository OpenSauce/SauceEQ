//! A dynamic band's state inside the processor: its settings, detector, gain smoother, the
//! move `g` and the move its sections are designed at.
//!
//! Once per chunk ([`BandDynamics::tick`]) the detector is configured from the gliding params,
//! flushed, read, and the law's target goes through the smoother. The band designs at
//! [`BandDynamics::effective`] gain whenever the glide moves or `g` differs from the designed
//! move. The detector hears the plug-in's input (or the key, for a band whose source is the
//! sidechain), never the cascade.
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

/// Fallback 1 (approach §2.9; #49 may set 0.05): a tick skips a band's re-design while the
/// glide is still, the move is not 0.0 and it moved less than this since its last design.
/// 0.0 never skips.
const SKIP_SMALL_MOVES_DB: f64 = 0.0;
/// Fallback 2 (#49 may set 2): a dynamic band steps its detection, law and move on every
/// `REDESIGN_STRIDE`-th chunk and ramps its coefficients over `REDESIGN_STRIDE · CHUNK`
/// samples. The glide still steps every chunk.
const REDESIGN_STRIDE: usize = 1;
/// A moving band's `Keep` re-designs ramp per sample; `false` exists for the zipper test's
/// stepped run only.
const INTERPOLATE: bool = true;
const _: () = assert!(SKIP_SMALL_MOVES_DB == 0.0 && REDESIGN_STRIDE == 1 && INTERPOLATE);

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
    /// The move `g` in dB (added to the band's gain).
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
    /// The Auto threshold's estimator, stepped only while Auto is on (`None` = fresh, at its
    /// floor: `AutoThreshold::new` is not `const`).
    auto: Option<AutoThreshold>,
    /// The smoother times and what they were computed for (settings, shape, gliding freq and
    /// Q, fs): recomputed only when one of those moves.
    times: SmootherTimes,
    times_for: Option<(Dynamics, Shape, f64, f64, f64)>,
    /// The move the band's active sections are designed at (0.0: the static design).
    pub(super) designed: f64,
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

    /// `p` at the effective gain: `p` itself while the move is 0.0 (so a move back to 0
    /// designs `p` bit for bit), else its gain plus the move, held to ±30 dB. `p`'s gain is
    /// `set_band`'s, already clamped: a Depth-scaled gain past ±30 still hears its move.
    pub(super) fn effective(&self, p: &BandParams) -> BandParams {
        let g = self.g();
        if g == 0.0 || !p.shape.has_gain() {
            return *p;
        }
        BandParams {
            gain_db: (p.gain_db + g).clamp(GAIN_MIN, GAIN_MAX),
            ..*p
        }
    }

    /// Band off, unused or a shape without gain: everything back to rest, no release (the
    /// topology crossfade covers the step).
    pub(super) fn discard(&mut self) {
        self.running = false;
        self.detector.reset();
        self.smoother.reset();
        self.auto = None;
        self.designed = 0.0;
        self.step_next = false;
    }

    /// The guard: detector, smoother and Auto estimator cleared, the readout shows it.
    /// `designed` stays what the sections hold, so the next tick designs the band back to its
    /// static gain.
    fn clear(&mut self) {
        self.step_next = true;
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
            self.clear();
            LEVEL_FLOOR_DB
        };
        let dt = pass.tuning.ramp_len() as f64 / fs;
        if d.auto {
            self.auto
                .get_or_insert_with(AutoThreshold::new)
                .step(level, d.range_db, dt);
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
        let g = if hold {
            self.g()
        } else {
            self.smoother.step(target, self.times, dt)
        };
        self.readout = DynamicReadout {
            move_db: g,
            level_db: level,
            threshold_db: threshold,
        };
    }

    /// Whether the move asks for a re-design: it differs from the designed move, unless the
    /// difference is below `skip_db` and the move is not 0.0 (a move back to 0.0 always
    /// re-designs, so the band ends exactly static).
    pub(super) fn wants_design(&self, skip_db: f64) -> bool {
        let g = self.g();
        g != self.designed && (g == 0.0 || (g - self.designed).abs() >= skip_db)
    }

    /// Whether the next re-design must step (the guard ran since the last tick); consumed by
    /// every tick, whether or not it re-designs.
    pub(super) fn take_step(&mut self) -> bool {
        std::mem::take(&mut self.step_next)
    }

    /// Feeds samples `range` of `src` (the input, or the key) to a running detector.
    pub(super) fn detect<C: AsRef<[f32]>>(&mut self, src: &[C], range: Range<usize>) {
        if self.running {
            self.detector.process(src, range);
        }
    }

    /// Block end: the detector's denormals flushed; `false` if its state is non-finite.
    pub(super) fn flush(&mut self) -> bool {
        !self.running || self.detector.flush()
    }

    /// After a non-finite block: the guard's clear.
    pub(super) fn guard(&mut self) {
        if self.running {
            self.clear();
        } else {
            self.discard();
        }
    }

    pub(super) fn readout(&self) -> Option<DynamicReadout> {
        self.running.then_some(self.readout)
    }
}
