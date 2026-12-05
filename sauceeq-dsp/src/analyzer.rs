//! FFT spectrum estimation and ballistics for the analyzer.
//!
//! Pure, single-threaded, allocation-free after [`SpectrumAnalyzer::new`]: the UI thread owns
//! one of these per spectrum (pre, post), feeds it the raw samples drained from the audio→UI
//! ring and polls it once per frame. Three stages, each per bin:
//!
//! 1. **Analysis steps** (audio time). Every [`analysis_step_samples`] input samples — round(fs /
//!    30), 1600 at 48 kHz, at every resolution — the last `fft_size` samples are windowed and
//!    transformed (VERIFIED: ≈ 33 ms between updates with new data at all four
//!    resolutions, 29.4 – 31.1 /s). INFERRED: that the 33 ms is
//!    the analysis rate and not only a redraw rate. The
//!    step is a fixed time and the window a fixed sample count, so how consecutive windows meet
//!    depends on the rate — overlap (window − step) or gap (step − window, never analysed: a
//!    click that falls wholly in a gap is not shown), in samples, and the share of the input a
//!    gap leaves out:
//!
//!    | rate (step)     | Low 1024        | Medium 2048     | High 4096       | Maximum 8192 |
//!    |-----------------|-----------------|-----------------|-----------------|--------------|
//!    | 44.1 kHz (1470) | gap 446 (30 %)  | overlap 578     | overlap 2626    | overlap 6722 |
//!    | 48 kHz (1600)   | gap 576 (36 %)  | overlap 448     | overlap 2496    | overlap 6592 |
//!    | 96 kHz (3200)   | gap 2176 (68 %) | gap 1152 (36 %) | overlap 896     | overlap 4992 |
//!    | 192 kHz (6400)  | gap 5376 (84 %) | gap 4352 (68 %) | gap 2304 (36 %) | overlap 1792 |
//!
//!    UNVERIFIED: measured at 48 kHz only; whether the windows also leave gaps at 96 /
//!    192 kHz (or the window grows with the rate) is unknown.
//! 2. **Attack** (per step). A rising frame power X folds into a one-pole P ←
//!    P + (1 − e^(−Δ/τ_a))·(X − P), Δ the step, τ_a = N / (4·fs) (5.3 / 10.7 / 21.3 / 42.7 ms at
//!    48 kHz); a falling one is taken at once (P ← X). The analysis level F is P in dB, never
//!    below the bin's silence floor ([`SILENCE_DB`] by default). VERIFIED
//!    targets: within 0.1 dB 33 / 67 / 133 / 283 ms after the first drawn update, the
//!    gap shrinking 23× / 4.7× / 2.2× per update at Medium / High / Maximum, steady tones steady;
//!    after a burst the release starts as the window slides off the tone, only
//!    ≈ 0.12 s later at Maximum than at Low. INFERRED model: the one-pole on power,
//!    on rises only — a one-pole that also smoothed the fall would hold F
//!    up at 10·log10(e)/τ_a dB/s (204 dB/s at High, 102 at Maximum) and start the release
//!    0.07 – 0.36 s too late there (`release_after_a_burst_ends_follows_the_window`).
//! 3. **Release** (per poll, UI time). The displayed level L follows F upward at once and
//!    otherwise falls exponentially in dB toward it: L ← F + (L − F)·e^(−dt/τ), τ set by Speed
//!    ([`SpectrumAnalyzer::set_release_tau`], default [`DEFAULT_RELEASE_TAU_S`]), VERIFIED.
//!    L is the law: it advances on every
//!    poll, continuously, whatever the slicing of `dt`.
//!
//! **What is drawn** ([`SpectrumAnalyzer::bins_db`]) is L as of the last *refresh*, not L itself.
//! VERIFIED: new data is drawn ≈ every 33 ms at all four
//! resolutions, 29.4 – 31.1 /s, and the spectrum is unchanged between updates.
//! A poll that merges an analysis step refreshes the drawn
//! bins. Without a step, the first refresh comes [`REFRESH_WAIT_PERIODS`] periods (2 / 30 s) of
//! poll time after the last refresh, then one every period (1 / 30 s) of accumulated poll time,
//! the remainder carried, until a step arrives again — this carries the release after the input
//! stops. INFERRED (ours): the two-period wait, so a step arriving a little late causes no extra
//! redraw. A new silence floor ([`SpectrumAnalyzer::set_silence_floor`]) refreshes the drawn
//! bins at once and leaves the cadence's clock alone. Between refreshes `poll` returns `None`
//! and the drawn bins are bit-identical.
//!
//! **No input.** When no sample at all arrives for [`NO_INPUT_HOLD_S`] of poll time, the input
//! counts as silence: the history is zeroed and F drops to the floor, so the curve first settles
//! toward the last analysis frame and then releases to silence (
//! INFERRED mechanism). Digital silence that does arrive (a stopped transport pushing zeros) is
//! input: the steps go on, F falls with the window, and no hold applies.
//!
//! **Freeze** ([`SpectrumAnalyzer::set_freeze`]; the design: "stop falling"; measured: "stops falling
//! and holds its maximum"). While frozen the release is suspended and nothing else changes: the
//! attack (stage 2's one-pole, then L following F upward at once) runs as always, so a rise above
//! the held level takes the same updates it takes unfrozen, and a bin never falls. Setting it
//! takes the law back to what is drawn (the release since the last refresh was never shown), so
//! the drawn bins stop at once and a frozen analyzer without a rise reports nothing from `poll`.
//! Clearing it resumes the release from the held level at τ from the next poll.
//!
//! **Idle and the floor value.** After the release, a bin within [`REST_SNAP_DB`] above F snaps
//! onto it; `poll` returns `None` when no step is pending and no drawn bin changed at a no-step
//! refresh (or none was due). A bin resting on its silence floor reads [`DB_FLOOR`] (the
//! "nothing" value the display never draws), as does every bin before the first step.
//!
//! The window (Hann) and the absolute level stay placeholders.
//!
//! Denormal safety: the recursive state is P (flushed to 0 below
//! [`POWER_FLUSH`], −200 dB, far under every floor) and L (bounded below by the floor). Power
//! is offset by [`POWER_EPSILON`] before the logarithm, and a non-finite frame power (NaN or
//! infinite input samples) counts as silence, so bad input can never stick in the display.

use std::sync::Arc;

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};

/// Analyzer resolution: the FFT size in points.
///
/// Low 1024 / Medium 2048 / High 4096 / Maximum 8192 (INFERRED from the bin
/// grid, capture session 5 stills §4); a higher resolution means a longer window and therefore a
/// slower attack ([`Resolution::attack_tau_s`]), not a slower update. This type has no `Default`
/// impl: callers choose explicitly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Resolution {
    /// 1024 points.
    Low,
    /// 2048 points.
    Medium,
    /// 4096 points.
    High,
    /// 8192 points.
    Maximum,
}

impl Resolution {
    /// Every resolution, lowest first.
    pub const ALL: [Resolution; 4] = [
        Resolution::Low,
        Resolution::Medium,
        Resolution::High,
        Resolution::Maximum,
    ];

    /// FFT size in points.
    #[must_use]
    pub const fn fft_size(self) -> usize {
        match self {
            Resolution::Low => 1024,
            Resolution::Medium => 2048,
            Resolution::High => 4096,
            Resolution::Maximum => 8192,
        }
    }

    /// Number of magnitude bins a frame produces (DC … Nyquist inclusive).
    #[must_use]
    pub const fn bin_count(self) -> usize {
        self.fft_size() / 2 + 1
    }

    /// Half the window, `fft_size / 2` samples. **Not** the analysis cadence (that is
    /// [`analysis_step_samples`], the same at every resolution); kept as a chunk size for
    /// callers that feed the analyzer in pieces (the plug-in's notify interval, tests).
    #[must_use]
    pub const fn hop(self) -> usize {
        self.fft_size() / 2
    }

    /// The attack's time constant in seconds at `sample_rate`: τ_a = N / (4·fs).
    /// INFERRED model (module docs, stage 2).
    #[must_use]
    pub fn attack_tau_s(self, sample_rate: f32) -> f32 {
        self.fft_size() as f32 / (ATTACK_TAU_DIVISOR * sample_rate)
    }

    /// Width of one FFT bin in Hz at `sample_rate`.
    #[must_use]
    pub fn bin_width_hz(self, sample_rate: f32) -> f32 {
        sample_rate / self.fft_size() as f32
    }
}

/// Analysis steps per second of input (module docs, stage 1).
pub const ANALYSIS_STEPS_PER_S: f32 = 30.0;

/// τ_a = N / (`ATTACK_TAU_DIVISOR`·fs). INFERRED (module docs, stage 2).
pub const ATTACK_TAU_DIVISOR: f32 = 4.0;

/// The level digital silence reads, in dB on the drawn (tilted) scale: the release's target
/// when nothing is there. VERIFIED, free fits −103.2 … −104.3 dB.
/// [`SpectrumAnalyzer::set_silence_floor`] moves it per bin.
pub const SILENCE_DB: f32 = -104.0;

/// Release time constant at Speed Medium, seconds. VERIFIED 0.869 s ±2 %.
pub const DEFAULT_RELEASE_TAU_S: f32 = 0.869;

/// Seconds of poll time without any input sample after which the input counts as silence.
/// VERIFIED stage of ≈ 0.55 – 0.6 s after the last data;
/// INFERRED that it is a hold of the last analysis frame, and that it is a fixed time
/// (UNVERIFIED whether it scales with Resolution or Speed).
pub const NO_INPUT_HOLD_S: f32 = 0.57;

/// A bin this close (dB) above its release target snaps onto it: the idle rule.
pub const REST_SNAP_DB: f32 = 0.01;

/// Without a step, the drawn bins are first refreshed this many analysis periods
/// (1 / [`ANALYSIS_STEPS_PER_S`]) after the last refresh, then every period (module docs,
/// "What is drawn"). **INFERRED — ours, not measured:** waiting two periods instead of
/// one keeps a step that arrives a little late (UI or host jitter) from causing an extra redraw.
pub const REFRESH_WAIT_PERIODS: f32 = 2.0;

/// Float slack, in seconds, for the no-step refresh clock: an accumulated `dt` within this of a
/// period counts as the period, so 1/60 s polls refresh on every second poll despite rounding.
/// One microsecond, far under any frame time; what it borrows is carried, so nothing drifts.
const REFRESH_SLACK_S: f64 = 1e-6;

/// The "nothing" level: a bin resting on its silence floor, or never fed, reads this. The display
/// draws nothing at or below it.
pub const DB_FLOOR: f32 = -150.0;

/// Added to the bin power before the logarithm so a zero power yields a finite value (−300 dB,
/// under every floor) instead of `-inf`.
const POWER_EPSILON: f32 = 1e-30;

/// One-pole power below this (−200 dB) is flushed to zero, so silence never decays into
/// subnormals.
const POWER_FLUSH: f32 = 1e-20;

/// Samples between two analysis steps at `sample_rate`: round(fs / 30), at least 1 — 1600 at
/// 48 kHz, 1470 at 44.1 kHz, 3200 at 96 kHz. A rate that is not finite and
/// positive (0, negative, NaN, ±∞: no host gave one) gets the 48 kHz step, not one FFT per sample.
#[must_use]
pub fn analysis_step_samples(sample_rate: f32) -> usize {
    if !(sample_rate.is_finite() && sample_rate > 0.0) {
        return analysis_step_samples(FALLBACK_SAMPLE_RATE);
    }
    let step = (sample_rate / ANALYSIS_STEPS_PER_S).round();
    if step >= 1.0 { step as usize } else { 1 }
}

/// The rate [`analysis_step_samples`] assumes when it is given none that is finite and positive.
const FALLBACK_SAMPLE_RATE: f32 = 48_000.0;

/// Windowed, overlapped real-FFT spectrum with the analyzer's ballistics. See the module docs
/// for what is reference-backed.
pub struct SpectrumAnalyzer {
    resolution: Resolution,
    sample_rate: f32,
    fft: Arc<dyn RealToComplex<f32>>,
    /// Analysis window, `fft_size` long. Hann (placeholder).
    window: Vec<f32>,
    /// Multiplies the raw bin magnitude so a full-scale sine reads 0 dBFS (peak convention):
    /// `2 / Σ window` for bins 1 … N/2 − 1.
    gain_correction: f32,
    /// Correction for the two edge bins, DC (0) and Nyquist (N/2): a real signal has no mirrored
    /// negative-frequency line there, so the whole amplitude lands in the one bin and the factor
    /// is `1 / Σ window`.
    edge_gain_correction: f32,
    /// Circular history of the last `fft_size` input samples.
    history: Vec<f32>,
    /// Next write index into `history`.
    write_pos: usize,
    /// Samples between two analysis steps.
    step: usize,
    /// Samples pushed since the last step.
    since_step: usize,
    /// The attack's per-step weight, 1 − e^(−Δ/τ_a).
    attack_coeff: f32,
    /// Release time constant in seconds.
    release_tau_s: f32,
    fft_in: Vec<f32>,
    fft_out: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    /// One-pole power P per bin (linear, gain corrected).
    power: Vec<f32>,
    /// Analysis level F per bin: P in dB, never below `floor_db`.
    analysis_db: Vec<f32>,
    /// Max of F over the steps since the last poll, so a transient between two polls is kept.
    step_max_db: Vec<f32>,
    step_pending: bool,
    /// Silence floor per bin, dB ([`SILENCE_DB`] unless set).
    floor_db: Vec<f32>,
    /// Displayed level L per bin, never below `floor_db`: the law, advanced on every poll.
    level_db: Vec<f32>,
    /// The drawn bins: `level_db` as callers see it ([`DB_FLOOR`] where L rests on the floor),
    /// as of the last refresh (module docs, "What is drawn").
    bins_db: Vec<f32>,
    /// Poll time since the last refresh by a step, less the no-step periods already spent (the
    /// remainder carried).
    since_refresh_s: f64,
    /// The no-step cadence is running: the first no-step refresh (after
    /// [`REFRESH_WAIT_PERIODS`]) came and no step has arrived since.
    cadence_running: bool,
    /// A sample arrived since the last poll.
    input_since_poll: bool,
    /// Poll time since the last sample arrived.
    since_input_s: f32,
    /// The input was cleared after the hold and nothing arrived since.
    input_cleared: bool,
    /// Freeze is on: the release is suspended (module docs, "Freeze").
    frozen: bool,
    frames_computed: u64,
}

impl std::fmt::Debug for SpectrumAnalyzer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpectrumAnalyzer")
            .field("resolution", &self.resolution)
            .field("sample_rate", &self.sample_rate)
            .field("release_tau_s", &self.release_tau_s)
            .field("frames_computed", &self.frames_computed)
            .finish_non_exhaustive()
    }
}

impl SpectrumAnalyzer {
    /// Plans the FFT and preallocates every buffer, with the release at
    /// [`DEFAULT_RELEASE_TAU_S`] and every bin's silence floor at [`SILENCE_DB`]. This is the only
    /// place that allocates; no other method does.
    #[must_use]
    pub fn new(resolution: Resolution, sample_rate: f32) -> Self {
        let n = resolution.fft_size();
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(n);

        // Periodic Hann: w[i] = 0.5 (1 − cos 2πi/N). Σw = N/2 exactly, but the correction is
        // computed from the actual window so a different window later needs no other change.
        // Placeholder window.
        let window: Vec<f32> = (0..n)
            .map(|i| {
                let phase = std::f64::consts::TAU * i as f64 / n as f64;
                (0.5 * (1.0 - phase.cos())) as f32
            })
            .collect();
        let window_sum: f64 = window.iter().map(|&w| f64::from(w)).sum();
        // A real sine of peak amplitude A splits into two complex lines of A/2; the positive one
        // scaled by the window gives |X| = A Σw / 2, hence 2 / Σw. At DC and Nyquist both lines
        // coincide: |X| = A Σw, 1 / Σw.
        let gain_correction = (2.0 / window_sum) as f32;
        let edge_gain_correction = (1.0 / window_sum) as f32;

        let step = analysis_step_samples(sample_rate);
        // Δ / τ_a = (step / fs) / (N / (4 fs)) = 4 · step / N.
        let attack_coeff = 1.0 - (-(ATTACK_TAU_DIVISOR * step as f32) / n as f32).exp();

        let bins = resolution.bin_count();
        Self {
            resolution,
            sample_rate,
            fft_in: fft.make_input_vec(),
            fft_out: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
            window,
            gain_correction,
            edge_gain_correction,
            history: vec![0.0; n],
            write_pos: 0,
            step,
            since_step: 0,
            attack_coeff,
            release_tau_s: DEFAULT_RELEASE_TAU_S,
            power: vec![0.0; bins],
            analysis_db: vec![SILENCE_DB; bins],
            step_max_db: vec![SILENCE_DB; bins],
            step_pending: false,
            floor_db: vec![SILENCE_DB; bins],
            level_db: vec![SILENCE_DB; bins],
            bins_db: vec![DB_FLOOR; bins],
            since_refresh_s: 0.0,
            cadence_running: false,
            input_since_poll: false,
            since_input_s: 0.0,
            input_cleared: true,
            frozen: false,
            frames_computed: 0,
        }
    }

    /// The resolution this analyzer was built for.
    #[must_use]
    pub fn resolution(&self) -> Resolution {
        self.resolution
    }

    /// Sample rate the bin frequencies are derived from.
    #[must_use]
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Input samples between two analysis steps ([`analysis_step_samples`] at this rate).
    #[must_use]
    pub fn step_samples(&self) -> usize {
        self.step
    }

    /// Analysis steps computed since construction (one per [`Self::step_samples`] input samples).
    #[must_use]
    pub fn frames_computed(&self) -> u64 {
        self.frames_computed
    }

    /// Centre frequency of bin `index` in Hz.
    #[must_use]
    pub fn bin_frequency_hz(&self, index: usize) -> f32 {
        index as f32 * self.resolution.bin_width_hz(self.sample_rate)
    }

    /// The drawn bins (dBFS, `bin_count` long; [`DB_FLOOR`] where a bin rests on its silence
    /// floor) as of the last refresh, without advancing time. `poll` refreshes them at an
    /// analysis step or on the no-step cadence (module docs, "What is drawn"); between refreshes
    /// they do not change.
    #[must_use]
    pub fn bins_db(&self) -> &[f32] {
        &self.bins_db
    }

    /// The current analysis level F per bin (dB, never below the bin's silence floor): what the
    /// release falls toward.
    #[must_use]
    pub fn analysis_db(&self) -> &[f32] {
        &self.analysis_db
    }

    /// The release time constant in seconds.
    #[must_use]
    pub fn release_tau_s(&self) -> f32 {
        self.release_tau_s
    }

    /// Sets the release time constant in seconds (Speed sets only this). A
    /// value that is not finite and positive restores [`DEFAULT_RELEASE_TAU_S`]. The law uses it
    /// from the next poll and the drawn bins show it from their next refresh; it does not touch
    /// what is drawn now (it never did).
    pub fn set_release_tau(&mut self, tau_s: f32) {
        self.release_tau_s = if tau_s.is_finite() && tau_s > 0.0 {
            tau_s
        } else {
            DEFAULT_RELEASE_TAU_S
        };
    }

    /// Whether Freeze is on ([`Self::set_freeze`]).
    #[must_use]
    pub fn frozen(&self) -> bool {
        self.frozen
    }

    /// Turns Freeze on or off (module docs, "Freeze"). On: the release is suspended from now on
    /// and the law is taken back to the drawn bins, so what is shown is what is held; the attack
    /// is unchanged. Off: the release resumes from the held level at the current τ from the next
    /// poll. Setting the current state changes nothing. Does not allocate.
    pub fn set_freeze(&mut self, on: bool) {
        if on && !self.frozen {
            let drawn = self.bins_db.iter().zip(&self.floor_db);
            for (level, (&bin, &floor)) in self.level_db.iter_mut().zip(drawn) {
                // `shown` reads DB_FLOOR for a bin at rest on its floor. The law is never above
                // the drawn bins (a rise refreshes them in the same poll); `max` keeps it so.
                let drawn = if bin <= floor { floor } else { bin };
                *level = level.max(drawn);
            }
        }
        self.frozen = on;
    }

    /// Sets every bin's silence floor to `floor_at(bin centre in Hz)` dB (a non-finite result
    /// keeps [`SILENCE_DB`]). The display adds its tilt to the bins, so a caller that wants
    /// silence at [`SILENCE_DB`] on the drawn scale passes `SILENCE_DB − tilt(hz)`. A bin resting
    /// on its old floor rests on the new one, a bin whose analysis level is now above its
    /// displayed level rises to it at once, and no bin is left below its floor. The change shows
    /// at once: it counts as a refresh of every drawn bin from the law (module docs, "What is
    /// drawn"), and leaves the no-step refresh clock where it was. Does not allocate.
    pub fn set_silence_floor(&mut self, mut floor_at: impl FnMut(f32) -> f32) {
        for i in 0..self.floor_db.len() {
            let floor = floor_at(self.bin_frequency_hz(i));
            let floor = if floor.is_finite() { floor } else { SILENCE_DB };
            let old = self.floor_db[i];
            self.floor_db[i] = floor;
            let analysis = power_db(self.power[i]).max(floor);
            self.analysis_db[i] = analysis;
            self.step_max_db[i] = self.step_max_db[i].max(floor);
            // At rest on the old floor → at rest on the new one; an analysis level now above the
            // displayed one shows at once, as the next poll's attack would (the analysis level
            // is never under the floor, so neither is the bin).
            let level = &mut self.level_db[i];
            let kept = if *level <= old { floor } else { *level };
            *level = kept.max(analysis);
            self.bins_db[i] = shown(*level, floor);
        }
    }

    /// Correction applied to raw bin magnitudes (`2 / Σ window`) for the interior bins; DC and
    /// Nyquist use [`Self::edge_gain_correction`].
    #[must_use]
    pub fn gain_correction(&self) -> f32 {
        self.gain_correction
    }

    /// Correction applied to the DC and Nyquist bins (`1 / Σ window`).
    #[must_use]
    pub fn edge_gain_correction(&self) -> f32 {
        self.edge_gain_correction
    }

    /// Appends samples to the history and runs an analysis step every [`Self::step_samples`]
    /// samples. Steps between two `poll`s are max-held so a transient is never lost to a slow
    /// UI. Any non-empty push counts as input (zeros included). Never allocates.
    pub fn push(&mut self, mut samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        self.input_since_poll = true;
        self.input_cleared = false;
        let n = self.history.len();
        while !samples.is_empty() {
            let room_to_wrap = n - self.write_pos;
            let room_to_step = self.step - self.since_step;
            let take = samples.len().min(room_to_wrap).min(room_to_step);
            let (head, rest) = samples.split_at(take);
            self.history[self.write_pos..self.write_pos + take].copy_from_slice(head);
            self.write_pos = (self.write_pos + take) % n;
            self.since_step += take;
            if self.since_step == self.step {
                self.analyse();
                self.since_step = 0;
            }
            samples = rest;
        }
    }

    /// Makes the input count as silence from now on: the history is zeroed, the step clock
    /// restarts and every bin's analysis level drops to its silence floor, so the displayed
    /// levels release toward it. `poll` calls this after [`NO_INPUT_HOLD_S`] without input;
    /// samples arriving afterwards attack from silence, as in a fresh analyzer. No allocation.
    pub fn clear_input(&mut self) {
        self.history.fill(0.0);
        self.write_pos = 0;
        self.since_step = 0;
        self.power.fill(0.0);
        self.analysis_db.copy_from_slice(&self.floor_db);
        self.step_max_db.copy_from_slice(&self.floor_db);
        self.step_pending = false;
        self.input_cleared = true;
    }

    /// Advances the ballistics by `dt` seconds of UI time and merges the steps computed since
    /// the last poll (module docs, stage 3; a negative or NaN `dt` counts as 0). Applies the
    /// no-input rule first. Then refreshes the drawn bins if one is due (module docs, "What is
    /// drawn"): returns the bins after a refresh that merged a step or changed a drawn bin, and
    /// `None` otherwise — between refreshes, and at a no-step refresh when nothing moved (idle:
    /// every bin at its target) — so the caller knows when not to redraw.
    pub fn poll(&mut self, dt: f32) -> Option<&[f32]> {
        let dt = if dt > 0.0 { dt } else { 0.0 };
        let mut stepped = false;
        if self.input_since_poll {
            self.input_since_poll = false;
            self.since_input_s = 0.0;
            stepped |= self.advance(dt);
        } else if self.input_cleared {
            self.since_input_s += dt;
            stepped |= self.advance(dt);
        } else {
            // The hold may end inside this `dt`: release toward the held frame up to that
            // instant and toward silence after it, so the result does not depend on how the
            // caller slices time.
            let before = (NO_INPUT_HOLD_S - self.since_input_s).max(0.0);
            self.since_input_s += dt;
            if self.since_input_s >= NO_INPUT_HOLD_S {
                stepped |= self.advance(before.min(dt));
                self.clear_input();
                stepped |= self.advance(dt - before.min(dt));
            } else {
                stepped |= self.advance(dt);
            }
        }
        let shown = if stepped {
            self.since_refresh_s = 0.0;
            self.cadence_running = false;
            self.refresh();
            true
        } else if self.no_step_refresh_due(dt) {
            self.refresh()
        } else {
            false
        };
        shown.then_some(self.bins_db.as_slice())
    }

    /// The release over `dt` seconds with the pending steps merged (module docs, stage 3): moves
    /// the law (`level_db`) only, never the drawn bins. Returns whether a step was merged.
    fn advance(&mut self, dt: f32) -> bool {
        let keep = (-dt / self.release_tau_s).exp();
        let pending = self.step_pending;
        for i in 0..self.level_db.len() {
            let target = self.analysis_db[i];
            let peak = if pending { self.step_max_db[i] } else { target };
            let level = self.level_db[i];
            self.level_db[i] = if peak >= level {
                peak
            } else if self.frozen {
                // Freeze: the release is suspended; the rise above stays the attack's.
                level
            } else {
                let released = target + (level - target) * keep;
                if released - target < REST_SNAP_DB {
                    target
                } else {
                    released
                }
            };
        }
        self.step_pending = false;
        pending
    }

    /// Counts `dt` of a poll without a step on the no-step refresh clock and says whether the
    /// drawn bins are due: [`REFRESH_WAIT_PERIODS`] periods after the last refresh by a step,
    /// then every period. A poll spanning several periods refreshes once and spends every whole
    /// period it spans; the remainder is carried, never dropped.
    fn no_step_refresh_due(&mut self, dt: f32) -> bool {
        let period = 1.0 / f64::from(ANALYSIS_STEPS_PER_S);
        self.since_refresh_s += f64::from(dt);
        let first = if self.cadence_running {
            period
        } else {
            f64::from(REFRESH_WAIT_PERIODS) * period
        };
        if self.since_refresh_s + REFRESH_SLACK_S < first {
            return false;
        }
        self.cadence_running = true;
        let rest = self.since_refresh_s - first;
        let whole = ((rest + REFRESH_SLACK_S) / period).floor();
        self.since_refresh_s = rest - whole * period;
        true
    }

    /// Copies the law into the drawn bins (`shown(level_db)`); returns whether a drawn bin
    /// changed.
    fn refresh(&mut self) -> bool {
        let mut changed = false;
        let law = self.level_db.iter().zip(&self.floor_db);
        for (drawn, (&level, &floor)) in self.bins_db.iter_mut().zip(law) {
            let now = shown(level, floor);
            if now.to_bits() != drawn.to_bits() {
                *drawn = now;
                changed = true;
            }
        }
        changed
    }

    /// One analysis step: windows the history (oldest sample first), runs the FFT, folds each
    /// bin's power into the one-pole and updates F and its max-hold.
    fn analyse(&mut self) {
        let n = self.history.len();
        let (newer, older) = self.history.split_at(self.write_pos);
        let (in_older, in_newer) = self.fft_in.split_at_mut(n - self.write_pos);
        in_older.copy_from_slice(older);
        in_newer.copy_from_slice(newer);
        for (x, w) in self.fft_in.iter_mut().zip(&self.window) {
            *x *= *w;
        }
        // Only fails on length mismatches, which `new` rules out.
        if self
            .fft
            .process_with_scratch(&mut self.fft_in, &mut self.fft_out, &mut self.scratch)
            .is_err()
        {
            return;
        }
        let gain2 = self.gain_correction * self.gain_correction;
        let edge_gain2 = self.edge_gain_correction * self.edge_gain_correction;
        let last = self.fft_out.len() - 1;
        let a = self.attack_coeff;
        for (i, x) in self.fft_out.iter().enumerate() {
            let g2 = if i == 0 || i == last {
                edge_gain2
            } else {
                gain2
            };
            let frame = x.norm_sqr() * g2;
            // Non-finite input (NaN, ±inf) gives a non-finite power: it counts as silence, so
            // it can never reach the display, where `+inf` would never release.
            let frame = if frame.is_finite() { frame } else { 0.0 };
            // The one-pole smooths rises only; a falling frame is taken at once (module docs,
            // stage 2: the release after a tone's end starts with the window's slide).
            let p = &mut self.power[i];
            if frame < *p {
                *p = frame;
            } else {
                *p += a * (frame - *p);
            }
            if !p.is_finite() || *p < POWER_FLUSH {
                *p = 0.0;
            }
            let f = power_db(*p).max(self.floor_db[i]);
            self.analysis_db[i] = f;
            self.step_max_db[i] = if self.step_pending {
                self.step_max_db[i].max(f)
            } else {
                f
            };
        }
        self.step_pending = true;
        self.frames_computed += 1;
    }
}

/// Power to dB, finite for a zero power.
fn power_db(power: f32) -> f32 {
    10.0 * (power + POWER_EPSILON).log10()
}

/// What callers see for a level: [`DB_FLOOR`] when it rests on its floor.
fn shown(level: f32, floor: f32) -> f32 {
    if level <= floor { DB_FLOOR } else { level }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    /// Counts allocator calls (allocations **and** frees) on the calling
    /// thread so `push_and_poll_do_not_allocate` is unaffected by other tests
    /// running in parallel. A thread-local `Cell` with a const initialiser is
    /// a plain TLS slot: no allocation, no `Drop`. `realloc`/`alloc_zeroed`
    /// keep their defaults, which route through these two.
    struct CountingAlloc;

    thread_local! {
        static CALLS: Cell<usize> = const { Cell::new(0) };
    }

    unsafe impl GlobalAlloc for CountingAlloc {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let _ = CALLS.try_with(|c| c.set(c.get() + 1));
            // SAFETY: forwards the same layout to the system allocator.
            unsafe { System.alloc(layout) }
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            let _ = CALLS.try_with(|c| c.set(c.get() + 1));
            // SAFETY: `ptr` came from `System.alloc` with this layout.
            unsafe { System.dealloc(ptr, layout) }
        }
    }

    #[global_allocator]
    static GLOBAL: CountingAlloc = CountingAlloc;

    fn allocator_calls_on_this_thread() -> usize {
        CALLS.with(Cell::get)
    }

    const SAMPLE_RATE: f32 = 48_000.0;
    /// −12 dBFS, peak convention: 20·log10(peak amplitude) = −12.
    const SINE_DB: f32 = -12.0;
    /// Samples per UI frame in the real-time feeds below (1/60 s at 48 kHz), as the audit's
    /// probe fed them (§A).
    const CHUNK: usize = 800;
    const FRAME_S: f32 = 1.0 / 60.0;
    /// The "gone" level: under the display's floor at x 664, 90 dB range.
    const GONE_DB: f32 = -90.7;
    /// Medium bin 43 (1007.8125 Hz) at 48 kHz: a bin-centred tone reads its level exactly.
    const BIN: usize = 43;

    /// `len` samples of a sine at `db` dBFS peak, starting at sample `start` (phase-continuous
    /// across calls with consecutive `start`s).
    fn sine_from(freq_hz: f32, db: f32, start: usize, len: usize) -> Vec<f32> {
        let amplitude = 10f64.powf(f64::from(db) / 20.0);
        let w = std::f64::consts::TAU * f64::from(freq_hz) / f64::from(SAMPLE_RATE);
        (start..start + len)
            .map(|i| (amplitude * (w * i as f64).sin()) as f32)
            .collect()
    }

    fn sine(freq_hz: f32, db: f32, len: usize) -> Vec<f32> {
        sine_from(freq_hz, db, 0, len)
    }

    fn bin_hz(r: Resolution, bin: usize) -> f32 {
        bin as f32 * r.bin_width_hz(SAMPLE_RATE)
    }

    /// Bin 43 of Medium scaled to `r`: the same 1007.8 Hz at every resolution.
    fn bin_1008(r: Resolution) -> usize {
        BIN * r.fft_size() / 2048
    }

    fn peak_bin(bins: &[f32]) -> (usize, f32) {
        bins.iter()
            .copied()
            .enumerate()
            .fold((0, f32::NEG_INFINITY), |best, (i, v)| {
                if v > best.1 { (i, v) } else { best }
            })
    }

    /// Feeds `signal` as the UI does: [`CHUNK`] samples, then a poll of one frame, calling
    /// `each` after every poll.
    fn feed(a: &mut SpectrumAnalyzer, signal: &[f32], mut each: impl FnMut(&SpectrumAnalyzer)) {
        for chunk in signal.chunks(CHUNK) {
            a.push(chunk);
            let _ = a.poll(FRAME_S);
            each(a);
        }
    }

    /// [`feed`]s `signal` but polls its last chunk with a release long enough to drop every
    /// leftover of the onset onto the analysis level (L = F). The long poll follows a push, so
    /// the no-input hold does not start. Returns the settled bins.
    fn feed_and_settle<'a>(a: &'a mut SpectrumAnalyzer, signal: &[f32]) -> &'a [f32] {
        let split = signal.len() - signal.len().min(CHUNK);
        feed(a, &signal[..split], |_| {});
        a.push(&signal[split..]);
        let _ = a.poll(1.0e4);
        a.bins_db()
    }

    /// An analyzer that has played a bin-centred tone at `db` for one second and settled on it.
    fn settled_on_tone(r: Resolution, bin: usize, db: f32) -> SpectrumAnalyzer {
        let mut a = SpectrumAnalyzer::new(r, SAMPLE_RATE);
        let _ = feed_and_settle(&mut a, &sine(bin_hz(r, bin), db, SAMPLE_RATE as usize));
        a
    }

    /// The four sizes; `hop` stays half the window (a chunk size only).
    #[test]
    fn resolution_sizes() {
        let sizes: Vec<usize> = Resolution::ALL.iter().map(|r| r.fft_size()).collect();
        assert_eq!(sizes, [1024, 2048, 4096, 8192]);
        for r in Resolution::ALL {
            assert_eq!(r.bin_count(), r.fft_size() / 2 + 1);
            assert_eq!(r.hop(), r.fft_size() / 2);
        }
    }

    /// New data ≈ every 33 ms at all four resolutions (29.4 – 31.1
    /// updates/s): one step per round(fs / 30) samples, 30 per second of audio at
    /// every resolution and rate.
    #[test]
    fn one_analysis_step_per_30th_of_a_second_at_every_resolution() {
        assert_eq!(analysis_step_samples(48_000.0), 1600);
        assert_eq!(analysis_step_samples(44_100.0), 1470);
        assert_eq!(analysis_step_samples(96_000.0), 3200);
        assert_eq!(analysis_step_samples(192_000.0), 6400);
        // A rate that is not finite and positive gets the 48 kHz step, not
        // one FFT per sample; a tiny positive rate keeps at least one sample per step.
        for bad in [
            0.0f32,
            -0.0,
            -48_000.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            assert_eq!(analysis_step_samples(bad), 1600, "{bad}");
        }
        assert_eq!(analysis_step_samples(1.0), 1);
        let mut a = SpectrumAnalyzer::new(Resolution::Low, 0.0);
        a.push(&vec![0.0f32; 16_000]);
        assert_eq!(a.frames_computed(), 10, "0 Hz: one step per 1600 samples");
        for rate in [44_100.0f32, 48_000.0, 96_000.0] {
            let second = vec![0.0f32; rate as usize];
            for r in Resolution::ALL {
                let mut a = SpectrumAnalyzer::new(r, rate);
                a.push(&second);
                assert_eq!(a.frames_computed(), 30, "{r:?} at {rate} Hz");
            }
        }
    }

    /// Τ_a = N / (4·fs): 5.33 / 10.67 / 21.33 / 42.67 ms at 48 kHz.
    #[test]
    fn attack_tau_is_a_quarter_window() {
        let ms: Vec<f32> = Resolution::ALL
            .iter()
            .map(|r| r.attack_tau_s(SAMPLE_RATE) * 1000.0)
            .collect();
        for (got, want) in ms.iter().zip([5.333f32, 10.667, 21.333, 42.667]) {
            assert!((got - want).abs() < 0.001, "{ms:?}");
        }
    }

    /// First drawn update → within 0.1 dB of a −12 dBFS 1 kHz burst's final
    /// level: 33 / 67 / 133 / 283 ms at Low / Medium / High / Maximum, ± one 33 ms update.
    /// Fed as the probe did (800 samples per 1/60 s poll); "drawn" =
    /// above −90.7 dB. The interval depends on where the onset falls against the step grid (by
    /// up to one update), so it is compared at the measured phase: the onset offset whose
    /// first drawn update lies as far under the final level as the measured one did (−1.52 /
    /// −26.12 / −25.38 / −59.87 dB); the spread over all phases is printed.
    #[test]
    fn attack_first_drawn_to_within_0_1_db_per_resolution() {
        let targets_ms = [33.0f32, 67.0, 133.0, 283.0];
        let capture_first_db = [-1.52f32, -26.12, -25.38, -59.87];
        let chunk_ms = CHUNK as f32 / SAMPLE_RATE * 1000.0;
        // Measured, in polls of 1/60 s: 0 … 2, 2 … 4, 6 … 8 and 14 … 16.
        let spreads_ms = [
            (0.0, 2.0 * chunk_ms),
            (2.0 * chunk_ms, 4.0 * chunk_ms),
            (6.0 * chunk_ms, 8.0 * chunk_ms),
            (14.0 * chunk_ms, 16.0 * chunk_ms),
        ];
        let cases = Resolution::ALL
            .into_iter()
            .zip(targets_ms.into_iter().zip(capture_first_db).zip(spreads_ms));
        for (r, ((target, capture_first), spread_ms)) in cases {
            // (first drawn level under the final one, ms to within 0.1 dB) per onset offset.
            let runs: Vec<(f32, f32)> = (0..1600)
                .step_by(25)
                .map(|offset| {
                    let mut signal = vec![0.0f32; offset];
                    signal.extend(sine(1000.0, SINE_DB, 3 * SAMPLE_RATE as usize / 2));
                    let mut a = SpectrumAnalyzer::new(r, SAMPLE_RATE);
                    let k = (1000.0 / r.bin_width_hz(SAMPLE_RATE)).round() as usize;
                    let mut levels = Vec::new();
                    feed(&mut a, &signal, |a| levels.push(a.bins_db()[k]));
                    let steady = *levels.last().expect("polls");
                    let drawn = levels.iter().position(|&l| l > GONE_DB).expect("drawn");
                    let within = levels
                        .iter()
                        .position(|&l| (l - steady).abs() <= 0.1)
                        .expect("settles");
                    (levels[drawn] - steady, (within - drawn) as f32 * chunk_ms)
                })
                .collect();
            let &(first, ms) = runs
                .iter()
                .min_by(|x, y| {
                    (x.0 - capture_first)
                        .abs()
                        .total_cmp(&(y.0 - capture_first).abs())
                })
                .expect("runs");
            let (lo, hi) = runs
                .iter()
                .fold((f32::MAX, f32::MIN), |(lo, hi), &(_, ms)| {
                    (lo.min(ms), hi.max(ms))
                });
            eprintln!(
                "attack {r:?}: {ms:.0} ms at the capture's phase (first drawn {first:.2} dB \
                 vs {capture_first}); all phases {lo:.0} … {hi:.0} ms (target {target} ± 33)"
            );
            assert!((first - capture_first).abs() < 3.0, "{r:?}: phase {first}");
            assert!(
                (ms - target).abs() <= 33.4,
                "{r:?}: {ms} ms vs {target} ± 33"
            );
            // Over all 64 phases the interval spans one analysis step
            // (33.3 ms) and no more; measured: Low 0 … 33, Medium 33 … 67,
            // High 100 … 133, Maximum 233 … 267 ms. Maximum's earliest phases come 50 ms before
            // the measured 283 ms (17 ms past the ± 33 band): the law is not changed for it.
            let (want_lo, want_hi) = spread_ms;
            assert!(hi - lo <= 33.4, "{r:?}: spread {lo} … {hi} ms");
            assert!(
                (lo - want_lo).abs() < 1.0 && (hi - want_hi).abs() < 1.0,
                "{r:?}: all phases {lo} … {hi} ms vs {want_lo} … {want_hi}"
            );
        }
    }

    /// Once the window holds the tone, the gap to the final level shrinks by
    /// e^(Δ/τ_a) per update: 22.76 / 4.771 / 2.184 at Medium / High / Maximum (measured 21.2 – 26.5,
    /// 4.36 – 4.72, 2.09 – 2.30). Measured on the one-pole's power at a bin-centred
    /// tone (Low's 518× leaves nothing to measure after one step).
    #[test]
    fn attack_gap_shrinks_by_the_same_ratio_every_update() {
        for (r, want) in [
            (Resolution::Medium, 22.76f32),
            (Resolution::High, 4.771),
            (Resolution::Maximum, 2.184),
        ] {
            let k = bin_1008(r);
            let tone = sine(bin_hz(r, k), SINE_DB, 2 * SAMPLE_RATE as usize);
            let mut a = SpectrumAnalyzer::new(r, SAMPLE_RATE);
            let mut powers = Vec::new();
            for step in tone.chunks(a.step_samples()) {
                a.push(step);
                powers.push(a.power[k]);
            }
            let x = *powers.last().expect("steps");
            // `powers[i]` is step i + 1; step `full` is the first whose window is all tone.
            let full = r.fft_size().div_ceil(a.step_samples());
            let ratio = (x - powers[full - 1]) / (x - powers[full]);
            eprintln!("gap ratio per update {r:?}: {ratio:.3}");
            assert!(
                (ratio / want - 1.0).abs() < 0.005,
                "{r:?}: gap ratio {ratio} vs {want}"
            );
        }
    }

    /// A steady tone reads the same every update (0.00 dB from the final
    /// level; the old ballistics sawtoothed 0 / 1 / 2 / 5 dB p-p): < 0.1 dB p-p at the 1 kHz bin
    /// over the second half of 2 s of a −12 dBFS 1 kHz tone (not bin-centred).
    #[test]
    fn a_steady_tone_is_drawn_steady() {
        for r in Resolution::ALL {
            let mut a = SpectrumAnalyzer::new(r, SAMPLE_RATE);
            let k = (1000.0 / r.bin_width_hz(SAMPLE_RATE)).round() as usize;
            let mut levels = Vec::new();
            feed(
                &mut a,
                &sine(1000.0, SINE_DB, 2 * SAMPLE_RATE as usize),
                |a| {
                    levels.push(a.bins_db()[k]);
                },
            );
            let late = &levels[levels.len() / 2..];
            let (lo, hi) = late
                .iter()
                .fold((f32::MAX, f32::MIN), |(lo, hi), &l| (lo.min(l), hi.max(l)));
            eprintln!("steady tone {r:?}: {:.4} dB p-p at {hi:.2} dB", hi - lo);
            assert!(hi - lo < 0.1, "{r:?}: {} dB p-p", hi - lo);
        }
    }

    /// Speed does not change the attack: the rise of a burst is the
    /// same at τ 0.22 s and 3.47 s, poll for poll.
    #[test]
    fn the_attack_does_not_depend_on_the_release() {
        for r in Resolution::ALL {
            let k = (1000.0 / r.bin_width_hz(SAMPLE_RATE)).round() as usize;
            let rise = |tau: f32| {
                let mut a = SpectrumAnalyzer::new(r, SAMPLE_RATE);
                a.set_release_tau(tau);
                let mut levels = Vec::new();
                feed(
                    &mut a,
                    &sine(1000.0, SINE_DB, SAMPLE_RATE as usize / 2),
                    |a| {
                        levels.push(a.bins_db()[k]);
                    },
                );
                levels
            };
            assert_eq!(rise(0.22), rise(3.47), "{r:?}");
        }
    }

    /// Times (s) after which bin `k` of `a` is 20 dB and 40 dB under `l0` and under −90.7 dB,
    /// polled in 1 ms slices with no input.
    fn release_times(a: &mut SpectrumAnalyzer, k: usize, l0: f32, limit_s: f32) -> [f32; 3] {
        let thresholds = [l0 - 20.0, l0 - 40.0, GONE_DB];
        let mut times = [f32::NAN; 3];
        let mut ms = 0u32;
        while (ms as f32) < limit_s * 1000.0 && times[2].is_nan() {
            let _ = a.poll(0.001);
            ms += 1;
            let level = a.level_db[k];
            for (time, threshold) in times.iter_mut().zip(thresholds) {
                if time.is_nan() && level < threshold {
                    *time = ms as f32 / 1000.0;
                }
            }
        }
        times
    }

    /// Exponential in dB toward −104 dB, latency-free from
    /// −12.3 dB: 20 dB down, 40 dB down and under −90.7 dB after 214 / 498 / 1677 ms at τ 0.869
    /// (Medium), 854 / 1988 / 6697 ms at 3.47 (Very Slow), 54 / 126 / 425 ms at 0.22 (Very
    /// Fast), each ±2 %.
    #[test]
    fn release_into_silence_by_speed() {
        for (tau, want_ms) in [
            (0.869f32, [214.0f32, 498.0, 1677.0]),
            (3.47, [854.0, 1988.0, 6697.0]),
            (0.22, [54.0, 126.0, 425.0]),
        ] {
            let mut a = settled_on_tone(Resolution::Medium, BIN, -12.3);
            a.set_release_tau(tau);
            let l0 = a.bins_db()[BIN];
            assert!((l0 + 12.3).abs() < 0.05, "start {l0}");
            a.clear_input();
            let got = release_times(&mut a, BIN, -12.3, 10.0);
            eprintln!("release τ {tau}: {got:?} s (targets {want_ms:?} ms)");
            for (g, w) in got.iter().zip(want_ms) {
                assert!(
                    (g * 1000.0 / w - 1.0).abs() <= 0.02,
                    "τ {tau}: {got:?} s vs {want_ms:?} ms"
                );
            }
        }
    }

    /// Toward a continuing lower level the same law (F −6.49 from
    /// ≈ +5.7, τ 877 ms): a tone at +5.7 dBFS steps down to −6.49 dBFS, fed in real time; once
    /// the window holds only the lower tone, L − F = (L(t1) − F)·e^(−(t − t1)/τ).
    #[test]
    fn release_toward_a_continuing_lower_level() {
        let r = Resolution::Medium;
        let hz = bin_hz(r, BIN);
        let mut a = SpectrumAnalyzer::new(r, SAMPLE_RATE);
        let loud = SAMPLE_RATE as usize;
        let _ = feed_and_settle(&mut a, &sine(hz, 5.7, loud));
        assert!((a.bins_db()[BIN] - 5.7).abs() < 0.05);
        let mut track = Vec::new();
        let mut t = 0.0f32;
        feed(&mut a, &sine_from(hz, -6.49, loud, 3 * loud), |a| {
            t += FRAME_S;
            track.push((t, a.level_db[BIN], a.analysis_db[BIN]));
        });
        let (t1, l1, f) = *track.iter().find(|(t, ..)| *t >= 0.25).expect("0.25 s");
        assert!((f + 6.49).abs() < 0.05, "F {f}");
        let mut checked = 0;
        for &(t, l, f_now) in track.iter().filter(|(t, ..)| *t > t1) {
            assert!((f_now - f).abs() < 1e-3, "F moved: {f_now}");
            let law = f + (l1 - f) * (-(t - t1) / DEFAULT_RELEASE_TAU_S).exp();
            if law - f > REST_SNAP_DB {
                assert!((l - law).abs() < 2e-3, "t {t}: {l} vs {law}");
                checked += 1;
            }
        }
        assert!(checked > 60, "{checked} polls on the law");
    }

    /// The release does not depend on how `dt` is sliced: one 100 ms poll =
    /// six 16.7 ms polls within 1e-4 dB, in plain silence and across the end of the no-input
    /// hold.
    #[test]
    fn release_does_not_depend_on_dt_slicing() {
        let r = Resolution::Medium;
        let start = || settled_on_tone(r, BIN, -12.3);
        let (mut one, mut six) = (start(), start());
        one.clear_input();
        six.clear_input();
        let _ = one.poll(0.1);
        for _ in 0..6 {
            let _ = six.poll(0.1 / 6.0);
        }
        for (x, y) in one.level_db.iter().zip(&six.level_db) {
            assert!((x - y).abs() < 1e-4, "{x} vs {y}");
        }
        // Across the hold: 0.5 s, then 0.1 s in one or six slices (the hold ends at 0.57 s).
        let (mut one, mut six) = (start(), start());
        let _ = one.poll(0.5);
        let _ = six.poll(0.5);
        let _ = one.poll(0.1);
        for _ in 0..6 {
            let _ = six.poll(0.1 / 6.0);
        }
        assert!(
            one.level_db[BIN] < -12.4,
            "the release toward silence began"
        );
        for (x, y) in one.level_db.iter().zip(&six.level_db) {
            assert!((x - y).abs() < 1e-4, "across the hold: {x} vs {y}");
        }
    }

    /// No sample at all for 0.57 s: the analysis level stays the last frame
    /// (a settled tone does not move), then counts as silence and the level releases to −104 dB
    /// by the law. Samples arriving within the hold restart it.
    #[test]
    fn no_input_holds_the_last_frame_then_counts_as_silence() {
        let r = Resolution::Medium;
        let mut a = settled_on_tone(r, BIN, -12.3);
        let l0 = a.level_db[BIN];
        for _ in 0..33 {
            assert!(a.poll(FRAME_S).is_none(), "held: nothing moves");
        }
        assert_eq!(a.level_db[BIN], l0);
        // The settle poll (1e4 s) had input before it; 33 frames = 0.55 s since. The hold ends
        // 0.02 s into the next 0.1 s.
        let _ = a.poll(0.1);
        let after_hold = 0.1 - (NO_INPUT_HOLD_S - 33.0 * FRAME_S);
        let law = SILENCE_DB + (l0 - SILENCE_DB) * (-after_hold / DEFAULT_RELEASE_TAU_S).exp();
        assert!(
            (a.level_db[BIN] - law).abs() < 1e-3,
            "{} vs {law}",
            a.level_db[BIN]
        );
        assert_eq!(a.analysis_db[BIN], SILENCE_DB);

        // A push within the hold restarts it.
        let mut a = settled_on_tone(r, BIN, -12.3);
        let _ = a.poll(0.5);
        a.push(&sine_from(bin_hz(r, BIN), -12.3, SAMPLE_RATE as usize, 100));
        let _ = a.poll(FRAME_S);
        let _ = a.poll(0.5);
        assert!((a.analysis_db[BIN] + 12.3).abs() < 0.05, "still the tone");
    }

    /// The end of a −12 dBFS 1 kHz burst followed by zeros (input:
    /// a stopped transport; the hold never starts). Measured from the burst end, Speed Medium:
    /// first update ≥ 3 / ≥ 20 / ≥ 40 dB under the steady level and gone under
    /// −90.7 dB at Low 82 / 282 / 566 / 1749, Medium 127 / 310 / 610 / 1793, High 131 / 314 /
    /// 614 / 1797, Maximum 206 / 406 / 689 / 1889 ms — times that include a display
    /// latency (≤ 0.12 s with the slide-out). SauceEQ has none, so each of its
    /// times must lie 0 … 120 ms before those. (A one-pole that also smooths the fall lags
    /// 69 – 361 ms *behind* them at High and Maximum: the frame's fall must be taken at once.)
    #[test]
    fn release_after_a_burst_ends_follows_the_window() {
        let capture_ms = [
            [82.0f32, 282.0, 566.0, 1749.0],
            [127.0, 310.0, 610.0, 1793.0],
            [131.0, 314.0, 614.0, 1797.0],
            [206.0, 406.0, 689.0, 1889.0],
        ];
        for (r, capture) in Resolution::ALL.into_iter().zip(capture_ms) {
            let k = (1000.0 / r.bin_width_hz(SAMPLE_RATE)).round() as usize;
            let mut a = SpectrumAnalyzer::new(r, SAMPLE_RATE);
            feed(
                &mut a,
                &sine(1000.0, SINE_DB, 2 * SAMPLE_RATE as usize),
                |_| {},
            );
            // A test of the law, so it reads the law (`level_db`, what the
            // drawn bins showed on every poll before the refresh latch). The drawn crossings,
            // which now wait for the next refresh (a step, every second poll here), are printed.
            let steady = a.level_db[k];
            let thresholds = [steady - 3.0, steady - 20.0, steady - 40.0, GONE_DB];
            let mut t = 0.0f32;
            let mut got = [f32::NAN; 4];
            let mut drawn = [f32::NAN; 4];
            feed(&mut a, &vec![0.0; 3 * SAMPLE_RATE as usize], |a| {
                t += FRAME_S;
                assert!(!a.input_cleared, "zeros never trip the hold");
                for (time, threshold) in got.iter_mut().zip(thresholds) {
                    if time.is_nan() && a.level_db[k] < threshold {
                        *time = t * 1000.0;
                    }
                }
                for (time, threshold) in drawn.iter_mut().zip(thresholds) {
                    if time.is_nan() && a.bins_db()[k] < threshold {
                        *time = t * 1000.0;
                    }
                }
            });
            eprintln!(
                "burst end {r:?}: {got:.0?} ms, drawn {drawn:.0?} ms (measured with \
                 latency {capture:?})"
            );
            for (g, c) in got.iter().zip(capture) {
                assert!(
                    (0.0..=120.0).contains(&(c - g)),
                    "{r:?}: {got:?} vs {capture:?}"
                );
            }
            assert_eq!(a.analysis_db[k], SILENCE_DB, "{r:?}: silence reads −104");
        }
    }

    /// Deterministic pink-ish noise for the cadence tests: xorshift32 white noise through Paul
    /// Kellet's three-pole "economy" pink filter, scaled to ≈ −20 dBFS RMS.
    fn pink(seed: u32, len: usize) -> Vec<f32> {
        let mut state = seed.max(1);
        let (mut b0, mut b1, mut b2) = (0.0f32, 0.0f32, 0.0f32);
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let white = state as f32 / u32::MAX as f32 * 2.0 - 1.0;
                b0 = 0.997_65 * b0 + white * 0.099_046;
                b1 = 0.963 * b1 + white * 0.296_516_4;
                b2 = 0.57 * b2 + white * 1.052_691_3;
                (b0 + b1 + b2 + white * 0.1848) * 0.05
            })
            .collect()
    }

    /// Whether two drawn spectra are bit-identical.
    fn same_bits(x: &[f32], y: &[f32]) -> bool {
        x.len() == y.len() && x.iter().zip(y).all(|(a, b)| a.to_bits() == b.to_bits())
    }

    /// Asserts the drawn bins are `shown(level_db)` of this instant, bin for bin.
    #[track_caller]
    fn assert_drawn_is_the_law(a: &SpectrumAnalyzer) {
        for (i, &b) in a.bins_db().iter().enumerate() {
            let want = shown(a.level_db[i], a.floor_db[i]);
            assert_eq!(
                b.to_bits(),
                want.to_bits(),
                "bin {i}: drawn {b} vs law {want}"
            );
        }
    }

    /// New data is drawn ≈ every 33 ms and
    /// the spectrum is unchanged between updates.
    /// Steady pink fed as the UI does (800 samples per 1/60 s poll, 48 kHz),
    /// 140 polls after 0.6 s of lead: the drawn bins change, and `poll` returns `Some`, on
    /// exactly the polls that merged a step — 70 of 140 — and are bit-identical on the others.
    #[test]
    fn drawn_bins_change_only_at_analysis_steps() {
        let signal = pink(52, (0.6 * SAMPLE_RATE) as usize + 140 * CHUNK);
        let (lead, measured) = signal.split_at((0.6 * SAMPLE_RATE) as usize);
        for r in Resolution::ALL {
            let mut a = SpectrumAnalyzer::new(r, SAMPLE_RATE);
            feed(&mut a, lead, |_| {});
            let mut prev = a.bins_db().to_vec();
            let (mut steps, mut changes) = (0, 0);
            for chunk in measured.chunks(CHUNK) {
                let frames = a.frames_computed();
                a.push(chunk);
                let some = a.poll(FRAME_S).is_some();
                let stepped = a.frames_computed() > frames;
                let changed = !same_bits(&prev, a.bins_db());
                assert_eq!(some, stepped, "{r:?}: Some exactly at a step");
                assert_eq!(changed, stepped, "{r:?}: drawn change exactly at a step");
                steps += usize::from(stepped);
                changes += usize::from(changed);
                prev.copy_from_slice(a.bins_db());
            }
            assert_eq!((steps, changes), (70, 70), "{r:?}");
        }
    }

    /// With no step (the input cleared, the release
    /// running), the drawn bins are refreshed 2/30 s after the last refresh and then every 1/30 s
    /// (≈ 30 updates/s, 29.4 – 31.1): `Some` on 28 … 30 of 60 polls of
    /// 1/60 s; at each refresh the drawn value is `shown(level_db)` of that instant, and between
    /// refreshes the drawn bins are bit-identical.
    #[test]
    fn release_without_input_redraws_30_times_a_second() {
        let mut a = settled_on_tone(Resolution::Medium, BIN, -12.3);
        a.clear_input();
        let mut prev = a.bins_db().to_vec();
        let mut refreshes = 0;
        for poll in 0..60 {
            if a.poll(FRAME_S).is_some() {
                refreshes += 1;
                assert_drawn_is_the_law(&a);
            } else {
                assert!(
                    same_bits(&prev, a.bins_db()),
                    "poll {poll}: moved between refreshes"
                );
            }
            prev.copy_from_slice(a.bins_db());
        }
        // −104 + 91.7 · e^(−1 / 0.869) ≈ −75 dB: the release ran through all 60 polls.
        assert!(a.level_db[BIN] > GONE_DB, "still releasing after 1 s");
        assert!(
            (28..=30).contains(&refreshes),
            "{refreshes} refreshes in 1 s"
        );
    }

    /// The no-step refreshes stay on the 1/30 s grid:
    /// a poll that spans more than a period spends every whole period it spans and carries the
    /// rest. 15 polls of 0.05 s (22.5 periods; the first refresh comes after 2): 22 periods spent,
    /// half a period carried, none lost. Polls of 0.02 s for 1.2 s (36 periods): 34 or 35
    /// refreshes (2 + (n − 1) periods spent, ≤ 36 and > 35); dropping the remainder at each
    /// refresh would give 29.
    #[test]
    fn a_refresh_carries_the_remainder() {
        let period = 1.0 / f64::from(ANALYSIS_STEPS_PER_S);
        let mut a = settled_on_tone(Resolution::Medium, BIN, -12.3);
        a.clear_input();
        let somes = (0..15).filter(|_| a.poll(0.05).is_some()).count();
        assert_eq!(somes, 14, "the first poll waits, every later one refreshes");
        let carried = a.since_refresh_s;
        assert!(
            (-1e-5..period).contains(&carried),
            "carried {carried} s, not a remainder under a period"
        );
        let spent = (15.0 * f64::from(0.05f32) - carried) / period;
        assert!(
            (spent - spent.round()).abs() < 1e-3,
            "{spent} periods spent"
        );
        assert!(
            (22.0..=23.0).contains(&spent.round()),
            "{spent} periods spent"
        );

        let mut a = settled_on_tone(Resolution::Medium, BIN, -12.3);
        a.clear_input();
        let somes = (0..60).filter(|_| a.poll(0.02).is_some()).count();
        assert!((34..=35).contains(&somes), "{somes} refreshes in 1.2 s");
    }

    /// The idle rule: in silence every bin snaps onto its floor once within 0.01 dB, reads
    /// `DB_FLOOR`, and `poll` reports nothing more.
    #[test]
    fn released_bins_rest_on_the_floor_and_poll_goes_idle() {
        let mut a = settled_on_tone(Resolution::Low, 22, -12.0);
        a.clear_input();
        // The first no-step refresh comes 2/30 s after the settle's step,
        // on the fourth 1/60 s poll (before, every poll reported the release).
        let somes: Vec<bool> = (0..4).map(|_| a.poll(FRAME_S).is_some()).collect();
        assert_eq!(somes, [false, false, false, true], "releasing");
        // ln((−12 + 104) / 0.01) · 0.869 = 7.93 s; 4/60 + 7.8 = 7.87 s.
        let _ = a.poll(7.8);
        assert!(a.bins_db()[22] > DB_FLOOR, "not yet within 0.01 dB");
        let _ = a.poll(0.2);
        assert!(a.bins_db().iter().all(|&b| b == DB_FLOOR));
        assert!(a.poll(FRAME_S).is_none(), "idle");
    }

    /// The floor per bin (`set_silence_floor`): silence releases toward each bin's own floor; a
    /// bin resting on its floor stays at rest when the floor moves; no bin is left below it.
    #[test]
    fn silence_releases_toward_each_bins_own_floor() {
        let r = Resolution::Medium;
        let tilt = |hz: f32| 4.5 * (hz / 1000.0).log2();
        let mut a = settled_on_tone(r, BIN, -12.3);
        a.set_silence_floor(|hz| SILENCE_DB - tilt(hz));
        let floor = SILENCE_DB - tilt(bin_hz(r, BIN));
        a.clear_input();
        let l0 = a.level_db[BIN];
        let _ = a.poll(1.0);
        let law = floor + (l0 - floor) * (-1.0 / DEFAULT_RELEASE_TAU_S).exp();
        assert!((a.level_db[BIN] - law).abs() < 1e-3);
        let _ = a.poll(20.0);
        assert!(a.bins_db().iter().all(|&b| b == DB_FLOOR), "all at rest");
        assert!(a.poll(FRAME_S).is_none());
        // Tilt 4.5 → 0: the 100 Hz floor drops 15 dB; resting bins stay at rest (no release
        // from the old floor) and none is drawn.
        a.set_silence_floor(|_| SILENCE_DB);
        assert!(a.poll(FRAME_S).is_none(), "nothing moves");
        assert!(a.bins_db().iter().all(|&b| b == DB_FLOOR));
        assert!(a.level_db.iter().all(|&l| l == SILENCE_DB));
    }

    /// A floor that drops under a held analysis level shows the bin at once (no poll needed):
    /// a −115 dB tone on Medium bin 853 is under a −104 dB floor (reads `DB_FLOOR`) and reads
    /// −115 dB as soon as the floor moves to −130 dB.
    #[test]
    fn a_lower_floor_shows_a_held_level_at_once() {
        let mut a = settled_on_tone(Resolution::Medium, 853, -115.0);
        assert_eq!(a.bins_db()[853], DB_FLOOR, "under −104 dB");
        a.set_silence_floor(|_| -130.0);
        assert!(
            (a.bins_db()[853] + 115.0).abs() < 0.05,
            "{}",
            a.bins_db()[853]
        );
        a.set_silence_floor(|_| SILENCE_DB);
        assert_eq!(a.bins_db()[853], DB_FLOOR, "under −104 dB again");
    }

    /// A 1 kHz sine at −12 dBFS peaks within ±1 bin of 1 kHz at every resolution. Level: the
    /// window gain correction `2/Σw` makes a bin-centred sine read exactly its peak dBFS; 1 kHz
    /// is not bin-centred at 48 kHz for any of the four sizes, so the reading may be lower by at
    /// most the Hann scalloping loss (1.42 dB at half a bin) and never higher.
    #[test]
    fn sine_1khz_minus_12_dbfs_peaks_within_one_bin_at_each_resolution() {
        for r in Resolution::ALL {
            let mut a = SpectrumAnalyzer::new(r, SAMPLE_RATE);
            let bins = feed_and_settle(&mut a, &sine(1000.0, SINE_DB, SAMPLE_RATE as usize));
            let (bin, level) = peak_bin(bins);
            let expected_bin = (1000.0 / r.bin_width_hz(SAMPLE_RATE)).round() as usize;
            assert!(
                bin.abs_diff(expected_bin) <= 1,
                "{r:?}: peak bin {bin}, expected {expected_bin} ± 1"
            );
            assert!(
                (SINE_DB - 1.5..=SINE_DB + 0.1).contains(&level),
                "{r:?}: peak level {level} dBFS, expected {SINE_DB} (−1.42 scalloping … +0)"
            );
        }
    }

    /// With the sine placed on a bin centre the gain correction is exact.
    #[test]
    fn bin_centred_sine_reads_exact_level_after_window_correction() {
        for r in Resolution::ALL {
            let bw = r.bin_width_hz(SAMPLE_RATE);
            let k = (1000.0 / bw).round();
            let a = settled_on_tone(r, k as usize, SINE_DB);
            let (bin, level) = peak_bin(a.bins_db());
            assert_eq!(bin, k as usize, "{r:?}");
            assert!(
                (level - SINE_DB).abs() < 0.05,
                "{r:?}: {level} dBFS vs {SINE_DB} (gain correction {})",
                a.gain_correction()
            );
        }
    }

    #[test]
    fn poll_is_none_before_any_step_and_some_after() {
        let mut a = SpectrumAnalyzer::new(Resolution::Low, SAMPLE_RATE);
        assert!(a.poll(0.016).is_none());
        a.push(&vec![0.0; a.step_samples() - 1]);
        assert!(a.poll(0.016).is_none(), "one sample short of a step");
        a.push(&[0.0]);
        assert!(a.poll(0.016).is_some(), "the step completed");
        assert!(
            a.bins_db().iter().all(|&b| b == DB_FLOOR),
            "zeros read nothing"
        );
    }

    #[test]
    fn history_order_survives_partial_pushes() {
        // Same sine pushed in irregular pieces gives the same bins as one push.
        let r = Resolution::High;
        let audio = sine(1000.0, SINE_DB, 3 * r.fft_size());
        let mut whole = SpectrumAnalyzer::new(r, SAMPLE_RATE);
        whole.push(&audio);
        let whole_bins = whole.poll(0.0).expect("steps").to_vec();

        let mut pieces = SpectrumAnalyzer::new(r, SAMPLE_RATE);
        let mut rest = &audio[..];
        let mut size = 7;
        while !rest.is_empty() {
            let take = size.min(rest.len());
            pieces.push(&rest[..take]);
            rest = &rest[take..];
            size = size * 3 % 1000 + 1;
        }
        let piece_bins = pieces.poll(0.0).expect("steps");
        for (w, p) in whole_bins.iter().zip(piece_bins) {
            assert!((w - p).abs() < 1e-3, "{w} vs {p}");
        }
    }

    /// No allocation or free in `push`, `poll`, `clear_input`, `set_release_tau` or
    /// `set_silence_floor` after `new` (counting allocator above), the no-input hold included.
    /// The positive control shows the counter is live.
    #[test]
    fn push_and_poll_do_not_allocate() {
        let before = allocator_calls_on_this_thread();
        drop(Box::new(std::hint::black_box(1u8)));
        assert!(
            allocator_calls_on_this_thread() >= before + 2,
            "control: a Box and its free were not counted"
        );

        let r = Resolution::Maximum;
        let audio = sine(1000.0, SINE_DB, 4 * r.fft_size() + 123);
        let mut a = SpectrumAnalyzer::new(r, SAMPLE_RATE);
        let before = allocator_calls_on_this_thread();
        for chunk in audio.chunks(64) {
            a.push(chunk);
        }
        let _ = a.poll(0.016);
        let _ = a.poll(0.016);
        a.set_release_tau(0.22);
        a.set_silence_floor(|hz| SILENCE_DB - 4.5 * (hz / 1000.0).log2());
        a.push(&audio);
        let _ = a.poll(1.0);
        let _ = a.poll(1.0);
        a.clear_input();
        let _ = a.poll(30.0);
        let after = allocator_calls_on_this_thread();
        assert_eq!(after - before, 0, "the analyzer called the allocator");
    }

    /// DC and Nyquist carry the whole amplitude in one bin (`1/Σw`): a DC
    /// offset of −12 dBFS reads −12 dBFS in bin 0 and a Nyquist-rate
    /// alternation of the same amplitude reads −12 dBFS in bin N/2. With the
    /// interior correction (`2/Σw`) both would read +6 dB too high. (The
    /// neighbouring bin reads the same level, not less: the periodic Hann
    /// main lobe puts half the amplitude there and the interior correction
    /// doubles it. Two bins away the lobe is over.)
    #[test]
    fn dc_and_nyquist_bins_use_the_single_line_correction() {
        for r in Resolution::ALL {
            let len = SAMPLE_RATE as usize;
            let amplitude = 10f32.powf(SINE_DB / 20.0);

            // One second fed in real time, then a long poll releases the onset's splash onto
            // the settled analysis level.
            let mut dc = SpectrumAnalyzer::new(r, SAMPLE_RATE);
            let bins = feed_and_settle(&mut dc, &vec![amplitude; len]);
            assert!(
                (bins[0] - SINE_DB).abs() < 0.05,
                "{r:?}: DC bin {} dBFS vs {SINE_DB}",
                bins[0]
            );
            assert!(
                bins[2] < SINE_DB - 40.0,
                "{r:?}: bin 2 ({}) is outside the DC main lobe",
                bins[2]
            );

            let mut nyquist = SpectrumAnalyzer::new(r, SAMPLE_RATE);
            let alternating: Vec<f32> = (0..len)
                .map(|i| if i % 2 == 0 { amplitude } else { -amplitude })
                .collect();
            let bins = feed_and_settle(&mut nyquist, &alternating);
            let last = r.bin_count() - 1;
            assert!(
                (bins[last] - SINE_DB).abs() < 0.05,
                "{r:?}: Nyquist bin {} dBFS vs {SINE_DB}",
                bins[last]
            );
            assert!(
                bins[last - 2] < SINE_DB - 40.0,
                "{r:?}: bin N/2 − 2 ({}) is outside the Nyquist main lobe",
                bins[last - 2]
            );
            assert!(
                (dc.edge_gain_correction() * 2.0 - dc.gain_correction()).abs() < 1e-9,
                "edge correction is half the interior one"
            );
        }
    }

    /// Non-finite input samples (NaN, ±inf) count as silence in the steps that hold them: no bin
    /// is ever NaN or infinite, and once they have left the window a clean sine reads normally.
    #[test]
    fn non_finite_input_counts_as_silence_and_does_not_stick() {
        let r = Resolution::Low;
        let mut a = SpectrumAnalyzer::new(r, SAMPLE_RATE);
        let mut audio = sine(1000.0, SINE_DB, a.step_samples());
        audio[1000] = f32::INFINITY;
        audio[1100] = f32::NAN;
        audio[1200] = f32::NEG_INFINITY;
        a.push(&audio);
        let _ = a.poll(FRAME_S);
        assert!(
            a.bins_db().iter().all(|b| b.is_finite()),
            "every bin is finite"
        );
        assert!(
            a.bins_db().iter().all(|&b| b == DB_FLOOR),
            "a step containing NaN/inf reads as silence"
        );
        let clean = sine_from(1000.0, SINE_DB, audio.len(), SAMPLE_RATE as usize);
        feed(&mut a, &clean[..clean.len() / 2], |a| {
            assert!(a.bins_db().iter().all(|b| b.is_finite()));
        });
        let (bin, level) = peak_bin(feed_and_settle(&mut a, &clean[clean.len() / 2..]));
        let expected_bin = (1000.0 / r.bin_width_hz(SAMPLE_RATE)).round() as usize;
        assert!(bin.abs_diff(expected_bin) <= 1);
        assert!(level > SINE_DB - 1.5 && level <= SINE_DB + 0.1);
        a.clear_input();
        let _ = a.poll(30.0);
        assert!(a.poll(0.1).is_none(), "idle at the floor afterwards");
    }

    #[test]
    fn bin_frequency_is_index_times_bin_width() {
        let a = SpectrumAnalyzer::new(Resolution::Low, SAMPLE_RATE);
        assert_eq!(a.bin_frequency_hz(0), 0.0);
        assert!((a.bin_frequency_hz(512) - 24_000.0).abs() < 1e-3);
    }

    /// The law's constants against their sources: −104 dB silence, 0.869 s
    /// Medium τ, a 0.57 s hold (0.55 – 0.6), 30 steps/s (29.4 – 31.1
    /// updates/s), τ_a = N / 4, the 0.01 dB idle snap.
    #[test]
    fn the_law_constants_are_the_measured_ones() {
        assert_eq!(SILENCE_DB, -104.0);
        assert_eq!(DEFAULT_RELEASE_TAU_S, 0.869);
        assert_eq!(NO_INPUT_HOLD_S, 0.57);
        assert_eq!(ANALYSIS_STEPS_PER_S, 30.0);
        assert_eq!(ATTACK_TAU_DIVISOR, 4.0);
        assert_eq!(REST_SNAP_DB, 0.01);
    }

    /// Freeze ("stop falling"; measured: "holds its maximum"): set mid-release, between
    /// two refreshes, the drawn bins stop at once and stay bit-identical — through 10 s without
    /// input (`poll` reports nothing) and 5 s of pushed digital silence — while the same
    /// analyzer unfrozen falls to rest.
    #[test]
    fn freeze_holds_the_maximum_and_does_not_fall() {
        let run = |freeze: bool| {
            let mut a = settled_on_tone(Resolution::Low, 22, -12.0);
            a.clear_input();
            // 0.3 s of release, then one more frame: the law is a frame below the drawn bins.
            for _ in 0..19 {
                let _ = a.poll(FRAME_S);
            }
            let drawn = a.bins_db().to_vec();
            assert!(drawn[22] < -12.0 && drawn[22] > -60.0, "{}", drawn[22]);
            a.set_freeze(freeze);
            assert_eq!(a.frozen(), freeze);
            let reports: usize = (0..600).filter(|_| a.poll(FRAME_S).is_some()).count();
            (a, drawn, reports)
        };
        let (mut frozen, drawn, reports) = run(true);
        assert_eq!(reports, 0, "frozen without input: nothing to redraw");
        assert_eq!(frozen.bins_db(), drawn.as_slice(), "held at once");
        let zeros = vec![0.0f32; CHUNK];
        for _ in 0..(5 * SAMPLE_RATE as usize / CHUNK) {
            frozen.push(&zeros);
            let _ = frozen.poll(FRAME_S);
        }
        assert_eq!(frozen.bins_db(), drawn.as_slice(), "digital silence: held");
        let (unfrozen, _, _) = run(false);
        assert!(
            unfrozen.bins_db().iter().all(|&b| b == DB_FLOOR),
            "fell to rest"
        );
    }

    /// P3's law: while frozen the attack is unchanged. A frozen and an unfrozen analyzer fed the
    /// same signal draw bit-identical bins while it rises (the attack's one-pole, pinned by
    /// `attack_first_drawn_to_within_0_1_db_per_resolution`); after it ends the frozen one holds
    /// the highest level the unfrozen one drew; a louder tone then rises above the held level
    /// exactly as it does unfrozen — never a jump to max(held, frame).
    #[test]
    fn freeze_leaves_the_attack_unchanged() {
        let r = Resolution::Medium;
        let hz = bin_hz(r, BIN);
        let rate = SAMPLE_RATE as usize;
        let mut frozen = SpectrumAnalyzer::new(r, SAMPLE_RATE);
        let mut free = SpectrumAnalyzer::new(r, SAMPLE_RATE);
        frozen.set_freeze(true);
        let both = |frozen: &mut SpectrumAnalyzer, free: &mut SpectrumAnalyzer, s: &[f32]| {
            let mut pairs = Vec::new();
            for chunk in s.chunks(CHUNK) {
                for a in [&mut *frozen, &mut *free] {
                    a.push(chunk);
                    let _ = a.poll(FRAME_S);
                }
                pairs.push((frozen.bins_db()[BIN], free.bins_db()[BIN]));
            }
            pairs
        };
        let mut onset = vec![0.0f32; rate / 5];
        onset.extend(sine(hz, -12.0, rate / 2));
        // Frozen draws the highest level unfrozen has drawn: the same rise, and where a frame of
        // the steady tone comes out a hair lower, unfrozen follows it down and frozen does not.
        let mut peak = f32::NEG_INFINITY;
        for (i, (f, u)) in both(&mut frozen, &mut free, &onset).into_iter().enumerate() {
            peak = peak.max(u);
            assert_eq!(f.to_bits(), peak.to_bits(), "rise, poll {i}: {f} vs {u}");
        }
        let fall = both(&mut frozen, &mut free, &vec![0.0f32; rate]);
        peak = fall.iter().fold(peak, |m, p| m.max(p.1));
        let held = frozen.bins_db()[BIN];
        assert_eq!(
            held.to_bits(),
            peak.to_bits(),
            "holds the highest drawn level"
        );
        assert!((held - -12.0).abs() < 0.1, "held at the tone: {held}");
        assert!(fall.iter().all(|p| p.0 == held), "frozen: no fall");
        assert!(free.bins_db()[BIN] < held - 6.0, "unfrozen: falls");
        let louder = sine(hz, -6.0, rate / 2);
        let rise = both(&mut frozen, &mut free, &louder);
        // Frozen draws the highest of the held level and every level unfrozen drew since: the
        // same rise, and on a steady tone no tiny release after a frame a hair lower.
        let mut highest = held;
        for (i, &(f, u)) in rise.iter().enumerate() {
            highest = highest.max(u);
            assert_eq!(
                f.to_bits(),
                highest.to_bits(),
                "louder, poll {i}: {f} vs {u}"
            );
        }
        let (f, u) = rise[rise.len() - 1];
        assert!(
            (f - -6.0).abs() < 0.1 && (u - -6.0).abs() < 0.1,
            "at the louder tone: {f}, {u}"
        );
        let first_above = rise.iter().position(|p| p.1 > held).unwrap_or(rise.len());
        assert!(
            first_above > 0 && rise[first_above].0 == rise[first_above].1,
            "no jump"
        );
    }

    /// Clearing Freeze resumes the release from the held level at τ: after 2 s frozen without
    /// input (the input cleared at 0.57 s, the target −104 dB), 0.5 s unfrozen draws
    /// −104 + (L0 + 104)·e^(−0.5 / 0.869) (Freeze's release law and Medium's τ).
    #[test]
    fn freeze_off_resumes_the_release_from_the_held_level() {
        let mut a = settled_on_tone(Resolution::Low, 22, -12.0);
        a.set_freeze(true);
        assert!(a.poll(2.0).is_none(), "frozen: nothing moves");
        let l0 = a.bins_db()[22];
        assert!((l0 - -12.0).abs() < 0.1, "held: {l0}");
        a.set_freeze(false);
        assert!(a.poll(0.5).is_some(), "the release runs again");
        let want = -104.0 + (l0 + 104.0) * (-0.5f32 / 0.869).exp();
        let got = a.bins_db()[22];
        assert!((got - want).abs() < 1e-3, "{got} vs {want}");
    }

    /// The release τ setter takes any finite positive value and restores the default otherwise.
    #[test]
    fn release_tau_setter_validates() {
        let mut a = SpectrumAnalyzer::new(Resolution::Low, SAMPLE_RATE);
        assert_eq!(a.release_tau_s(), 0.869);
        a.set_release_tau(3.47);
        assert_eq!(a.release_tau_s(), 3.47);
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            a.set_release_tau(bad);
            assert_eq!(a.release_tau_s(), 0.869, "{bad}");
        }
    }
}
