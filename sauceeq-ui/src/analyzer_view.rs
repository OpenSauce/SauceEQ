//! Spectrum state for the analyzer.
//!
//! Owns one [`SpectrumAnalyzer`] per spectrum (pre, post) and the two sample
//! sources the audio thread fills. Once per UI frame [`AnalyzerView::tick`]
//! drains both sources, pushes the samples into the analyzers and polls them
//! with the frame's `dt`, so the ballistics advance in UI time while the FFT
//! consumes audio time. Nothing here draws; the display reads `pre_bins` /
//! `post_bins` and maps them to the display (`graph::draw::analyzer`).
//! The spike also records how long each tick took
//! (`last_tick_micros`, `take_budget_report`) for the FFT budget measurement.
//!
//! Ballistics: the estimator runs 30 analysis steps per second of audio, a
//! rise-only power one-pole and the exponential-in-dB release (`sauceeq_dsp::analyzer` module
//! docs). The view gives both analyzers the release τ of the snapshot's Speed
//! ([`release_tau_of`], [`AnalyzerView::set_release_tau`]) and puts their silence floor at
//! [`SILENCE_DB`] on the drawn scale: −104 dB minus the tilt at each bin, so digital silence
//! reads −104 dB at every frequency once tilted, as the measured release targets do (free
//! fits −103.9 / −104.1 / −104.0 dB at 100 Hz / 1 kHz / 10 kHz, tilt 4.5). A
//! global bypass reaches the view only as missing samples (the plug-in stops both taps and
//! notifies once, `sauceeq-plugin` `audio.rs` `set_bypass`); the estimator's no-input hold turns
//! that into a two-stage fade.
//!
//! Freeze ([`AnalyzerView::set_freeze`], the snapshot's `freeze`): both estimators suspend their
//! release (`sauceeq_dsp::analyzer` module docs, "Freeze"), so the spectrum stops falling at once
//! and holds its maximum; the attack is unchanged. A frozen view in silence lets the frame loop
//! stop with its bins still drawn — they cannot move until audio arrives (which wakes it as
//! always) or Freeze is cleared (which resumes the release, so the caller restarts the loop).
//!
//! Idle policy: [`AnalyzerView::idle`]; the wake path is documented in `sauceeq-plugin`'s `editor.rs`.
//! "Drawn" is the display's rule: a bin is drawn when its level
//! plus the tilt at its frequency is above the gray dB of the canvas bottom
//! ([`AnalyzerView::set_draw_limits`]), so nothing still on screen is left frozen when the loop
//! stops and nothing that would show is skipped.
//!
//! The ring type is injected through [`SampleSource`] rather than named here:
//! this crate has no `rtrb` dependency (the UI stays
//! generic; the plugin crate implements the trait over its `rtrb::Consumer`).
//! That keeps the view testable with a `Vec`-backed source and keeps the
//! audio→UI transport decision in the plugin.

use std::time::{Duration, Instant};

use sauceeq_dsp::analyzer::{
    DB_FLOOR, DEFAULT_RELEASE_TAU_S, Resolution, SILENCE_DB, SpectrumAnalyzer,
};

use crate::backend::params::ANALYZER_TILT_DEFAULT;
use crate::backend::{AnalyzerResolution, AnalyzerSpeed};
use crate::graph::draw::analyzer::tilt_offset_db;
use crate::graph::layout::{DisplayRange, FreqView, Layout};
use crate::regions::Regions;

/// Seconds without an audible sample (one that could be drawn, [`AnalyzerView::set_draw_limits`])
/// after which a fully released spectrum stops the frame loop. **INFERRED**:
/// only the redraw policy depends on it, nothing visible; capture
/// session 3 Part F may revise it.
pub const IDLE_TIMEOUT_S: f32 = 1.0;

/// The estimator's resolution for a backend setting.
#[must_use]
pub const fn resolution_of(resolution: AnalyzerResolution) -> Resolution {
    match resolution {
        AnalyzerResolution::Low => Resolution::Low,
        AnalyzerResolution::Medium => Resolution::Medium,
        AnalyzerResolution::High => Resolution::High,
        AnalyzerResolution::Maximum => Resolution::Maximum,
    }
}

/// The release time constant in seconds for a Speed entry — the one place the entries map to
/// τ. Speed sets only the release (the list and the default Medium:
/// capture session 5 stills §5 l.218): Very Slow 3.47 s (±1 %), Medium 0.869 s (±2 %) and
/// Very Fast ≈ 0.22 s (0.213 – 0.225) VERIFIED (clips §2); Slow 1.74 s and Fast 0.43 s
/// INFERRED (a factor 2 per entry, clips §5 l.244-245).
#[must_use]
pub const fn release_tau_of(speed: AnalyzerSpeed) -> f32 {
    match speed {
        AnalyzerSpeed::VerySlow => 3.47,
        AnalyzerSpeed::Slow => 1.74,
        AnalyzerSpeed::Medium => DEFAULT_RELEASE_TAU_S,
        AnalyzerSpeed::Fast => 0.43,
        AnalyzerSpeed::VeryFast => 0.22,
    }
}

/// A single-consumer queue of mono samples filled by the audio thread.
pub trait SampleSource {
    /// Samples currently queued. Must not block; the count only grows until the next drain
    /// (the producer keeps pushing).
    fn queued(&self) -> usize;

    /// Hands at most `max` of the queued samples to `sink`, oldest first, possibly in several
    /// slices, and returns how many were handed over; the rest stay queued. Must not block; an
    /// empty queue (or `max` 0) returns 0 without calling `sink`.
    fn drain_at_most(&mut self, max: usize, sink: &mut dyn FnMut(&[f32])) -> usize;

    /// Hands every sample currently queued to `sink` ([`Self::drain_at_most`] without a limit).
    fn drain(&mut self, sink: &mut dyn FnMut(&[f32])) -> usize {
        self.drain_at_most(usize::MAX, sink)
    }
}

/// A type-erased source the app owns; `Send` because the plugin's iced program must be.
pub type BoxedSource = Box<dyn SampleSource + Send>;

impl<S: SampleSource + ?Sized> SampleSource for Box<S> {
    fn queued(&self) -> usize {
        (**self).queued()
    }

    fn drain_at_most(&mut self, max: usize, sink: &mut dyn FnMut(&[f32])) -> usize {
        (**self).drain_at_most(max, sink)
    }
}

/// A one-shot queue: everything in the `Vec` is handed over on the next drain (the scenes'
/// fixed signal; tests). `clear` keeps the capacity, so refilling does not reallocate.
impl SampleSource for Vec<f32> {
    fn queued(&self) -> usize {
        self.len()
    }

    fn drain_at_most(&mut self, max: usize, sink: &mut dyn FnMut(&[f32])) -> usize {
        let n = self.len().min(max);
        if n == 0 {
            return 0;
        }
        sink(&self[..n]);
        // Moves the rest to the front in place; no allocation.
        Vec::drain(self, ..n);
        n
    }
}

/// A [`Vec`] queue whose handle can be cloned and fed after the app took it (tests only).
#[cfg(test)]
#[derive(Debug, Clone, Default)]
pub struct SharedSource(std::sync::Arc<std::sync::Mutex<Vec<f32>>>);

#[cfg(test)]
impl SharedSource {
    /// An empty source.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues `samples` for the next drain.
    pub fn push(&self, samples: &[f32]) {
        if let Ok(mut queue) = self.0.lock() {
            queue.extend_from_slice(samples);
        }
    }
}

#[cfg(test)]
impl SampleSource for SharedSource {
    fn queued(&self) -> usize {
        self.0.lock().map_or(0, |queue| queue.len())
    }

    fn drain_at_most(&mut self, max: usize, sink: &mut dyn FnMut(&[f32])) -> usize {
        self.0
            .lock()
            .map_or(0, |mut queue| queue.drain_at_most(max, sink))
    }
}

/// `len` samples of deterministic pink-ish noise (Paul Kellett's economy
/// filter over an LCG seeded with `seed`), about −20 dBFS RMS: a load-test and
/// scene signal, not a calibrated noise source.
#[must_use]
pub fn pink_noise(seed: u32, len: usize) -> Vec<f32> {
    let mut state = seed;
    let mut b = [0.0f32; 3];
    (0..len)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let white = (state >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0;
            b[0] = 0.997_65 * b[0] + white * 0.099_046_0;
            b[1] = 0.963_00 * b[1] + white * 0.296_511_6;
            b[2] = 0.570_00 * b[2] + white * 1.052_652_7;
            (b[0] + b[1] + b[2] + white * 0.184_8) * 0.11
        })
        .collect()
}

/// Tick timing over one reporting window (see
/// [`AnalyzerView::take_budget_report`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TickBudget {
    /// Ticks in the window.
    pub ticks: u32,
    /// Mean tick duration in microseconds.
    pub avg_micros: f64,
    /// Longest tick in the window in microseconds.
    pub max_micros: u64,
    /// Wall-clock length of the window.
    pub window: Duration,
}

/// Pre/post spectrum state driven by the UI frame clock.
pub struct AnalyzerView<S> {
    pub(crate) pre_source: S,
    pub(crate) post_source: S,
    pub(crate) pre: SpectrumAnalyzer,
    pub(crate) post: SpectrumAnalyzer,
    sample_rate: f32,
    /// Release time constant both analyzers use, seconds.
    release_tau_s: f32,
    /// Gray dB of the canvas bottom, where the display stops drawing.
    bottom_db: f32,
    /// Spectrum tilt in dB per octave about 1 kHz.
    tilt_db_per_oct: f32,
    /// Per bin, the level it must exceed to be drawn: `bottom_db` − the tilt at its frequency
    /// (+∞ for DC, which the display never draws). Rebuilt with the limits and the resolution.
    draw_above: Vec<f32>,
    /// Samples below this amplitude do not count as arriving (a
    /// stopped transport pushes zeros forever): 10^((max(bottom, [`SILENCE_DB`]) − tilt at
    /// Nyquist) / 20), the lowest level a sine could be drawn at (nothing under the −104 dB
    /// silence floor is drawn, whatever the range).
    audio_amplitude: f32,
    /// Whether a bin of either spectrum is drawn.
    visible: bool,
    /// Freeze is on in both estimators; a new resolution keeps it.
    frozen: bool,
    /// Seconds since a source last delivered a sample at or above `audio_amplitude`
    /// (saturates).
    silent_for: f32,
    last_tick_micros: u64,
    drained_pre: u64,
    drained_post: u64,
    window_start: Instant,
    window_ticks: u32,
    window_sum_micros: u64,
    window_max_micros: u64,
}

impl<S> std::fmt::Debug for AnalyzerView<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnalyzerView")
            .field("resolution", &self.pre.resolution())
            .field("sample_rate", &self.sample_rate)
            .field("last_tick_micros", &self.last_tick_micros)
            .field("drained_pre", &self.drained_pre)
            .field("drained_post", &self.drained_post)
            .finish_non_exhaustive()
    }
}

impl<S: SampleSource> AnalyzerView<S> {
    /// Builds both analyzers at `resolution` for audio at `sample_rate`, with the draw limits
    /// of a fresh instance in the default window on the caller's `regions` (the app's; 90 dB
    /// range, 4.5 dB/oct). Allocates (UI thread, construction only).
    #[must_use]
    pub fn new(
        pre_source: S,
        post_source: S,
        resolution: Resolution,
        sample_rate: f32,
        regions: &'static Regions,
    ) -> Self {
        let (w, h) = crate::window::PRODUCT_WINDOW;
        let layout = Layout::new(
            iced::Size::new(w, h),
            regions,
            DisplayRange::default(),
            FreqView::full(),
        );
        let mut view = Self {
            pre_source,
            post_source,
            pre: SpectrumAnalyzer::new(resolution, sample_rate),
            post: SpectrumAnalyzer::new(resolution, sample_rate),
            sample_rate,
            release_tau_s: DEFAULT_RELEASE_TAU_S,
            bottom_db: layout.analyzer_bottom_db() as f32,
            tilt_db_per_oct: ANALYZER_TILT_DEFAULT as f32,
            draw_above: Vec::new(),
            audio_amplitude: 0.0,
            visible: false,
            frozen: false,
            silent_for: IDLE_TIMEOUT_S,
            last_tick_micros: 0,
            drained_pre: 0,
            drained_post: 0,
            window_start: Instant::now(),
            window_ticks: 0,
            window_sum_micros: 0,
            window_max_micros: 0,
        };
        view.rebuild_limits();
        view
    }

    /// Recomputes the per-bin draw levels, the analyzers' silence floors (−104 dB on the drawn
    /// scale: [`SILENCE_DB`] minus the tilt at each bin; DC, never drawn, keeps [`SILENCE_DB`])
    /// and the audio amplitude from the limits, the resolution and the sample rate, and
    /// re-judges the bins. Allocates when the bin count grows (UI thread, settings changes only).
    fn rebuild_limits(&mut self) {
        let (bottom, tilt) = (self.bottom_db, self.tilt_db_per_oct);
        let bins = self.pre.bins_db().len();
        self.draw_above.clear();
        self.draw_above.push(f32::INFINITY);
        for i in 1..bins {
            let hz = f64::from(self.pre.bin_frequency_hz(i));
            self.draw_above.push(bottom - tilt_offset_db(tilt, hz));
        }
        let floor = |hz: f32| {
            if hz > 0.0 {
                SILENCE_DB - tilt_offset_db(tilt, f64::from(hz))
            } else {
                SILENCE_DB
            }
        };
        self.pre.set_silence_floor(floor);
        self.post.set_silence_floor(floor);
        let nyquist = f64::from(self.sample_rate) / 2.0;
        // Nothing under the silence floor is drawn, so a canvas bottom
        // under it (Range 120: −138.3 dB) does not lower the threshold further.
        let lowest_db = bottom.max(SILENCE_DB) - tilt_offset_db(tilt, nyquist);
        self.audio_amplitude = 10f32.powf(lowest_db / 20.0);
        self.visible = self.drawn();
    }

    /// Drains both sources, feeds the analyzers and advances the ballistics by
    /// `dt` seconds. Returns `true` when the display should redraw: a spectrum
    /// changed while drawn, or its last drawn bins fell below the canvas bottom.
    /// Changes nobody sees (zeros, a release under the bottom) return `false`. Does not
    /// allocate.
    ///
    /// Both analyzers take the **same number** of samples per tick, the count both sources hold
    /// when the tick starts; the rest waits for the next tick. The audio thread keeps pushing
    /// while the pre side is drained and analysed, so draining each source to empty would hand
    /// the post analyzer a block the pre analyzer only gets a tick later: its analysis steps would
    /// land one tick apart and two identical signals would draw different spectra (an added or
    /// cut fill with a flat EQ, issue #4). With equal counts, identical samples give
    /// bit-identical bins.
    pub fn tick(&mut self, dt: f32) -> bool {
        let started = Instant::now();

        let mut peak = 0.0f32;
        let both = self.pre_source.queued().min(self.post_source.queued());
        let pre = &mut self.pre;
        let drained_pre = self.pre_source.drain_at_most(both, &mut |samples| {
            peak = samples.iter().fold(peak, |m, x| m.max(x.abs()));
            pre.push(samples);
        });
        let post = &mut self.post;
        let drained_post = self.post_source.drain_at_most(both, &mut |samples| {
            peak = samples.iter().fold(peak, |m, x| m.max(x.abs()));
            post.push(samples);
        });
        self.drained_pre += drained_pre as u64;
        self.drained_post += drained_post as u64;
        self.silent_for = if peak >= self.audio_amplitude {
            0.0
        } else {
            (self.silent_for + dt.max(0.0)).min(f32::MAX)
        };

        let pre_changed = self.pre.poll(dt).is_some();
        let post_changed = self.post.poll(dt).is_some();
        let was_visible = self.visible;
        if pre_changed || post_changed {
            self.visible = self.drawn();
        }

        let micros = started.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
        self.last_tick_micros = micros;
        self.window_ticks = self.window_ticks.saturating_add(1);
        self.window_sum_micros = self.window_sum_micros.saturating_add(micros);
        self.window_max_micros = self.window_max_micros.max(micros);

        (pre_changed || post_changed) && (was_visible || self.visible)
    }

    /// Whether a bin of either spectrum is drawn: above its draw level and above `DB_FLOOR`
    /// (a bin resting on its silence floor, or never fed; the display never draws it, see
    /// `Columns::tilt`).
    #[must_use]
    pub fn drawn(&self) -> bool {
        let drawn = |bins: &[f32]| {
            (bins.iter().zip(&self.draw_above)).any(|(&b, &above)| b > above && b > DB_FLOOR)
        };
        drawn(self.pre.bins_db()) || drawn(self.post.bins_db())
    }

    /// Whether the frame loop can stop (an idle window does not redraw): no audible
    /// sample arrived for [`IDLE_TIMEOUT_S`] and no bin of either spectrum is drawn — or the
    /// view is frozen, when drawn bins are held and cannot change without audio.
    #[must_use]
    pub fn idle(&self) -> bool {
        self.silent_for >= IDLE_TIMEOUT_S && (!self.visible || self.frozen)
    }

    /// Whether Freeze is on.
    #[must_use]
    pub fn frozen(&self) -> bool {
        self.frozen
    }

    /// Turns Freeze on or off in both estimators (the spectrum stops falling and holds
    /// its maximum, at once; the attack is unchanged). Returns whether the state changed: a
    /// cleared Freeze resumes the release, so a caller whose loop stopped on a frozen view
    /// restarts it when [`Self::idle`] says so. Changes no drawn bin; does not allocate.
    pub fn set_freeze(&mut self, on: bool) -> bool {
        let changed = on != self.frozen;
        self.pre.set_freeze(on);
        self.post.set_freeze(on);
        self.frozen = on;
        changed
    }

    /// Gray dB of the canvas bottom the bins are judged against.
    #[must_use]
    pub fn bottom_db(&self) -> f32 {
        self.bottom_db
    }

    /// Tilt in dB per octave the bins are judged with.
    #[must_use]
    pub fn tilt_db_per_oct(&self) -> f32 {
        self.tilt_db_per_oct
    }

    /// Sets what the display draws down to — the gray dB of the canvas bottom
    /// (`Layout::analyzer_bottom_db`) and the tilt — and re-judges the bins. A lower
    /// bottom can show bins again (90 → 120 dB range). Allocates (UI thread).
    pub fn set_draw_limits(&mut self, bottom_db: f32, tilt_db_per_oct: f32) {
        self.bottom_db = bottom_db;
        self.tilt_db_per_oct = tilt_db_per_oct;
        self.rebuild_limits();
    }

    /// Seconds since a source last delivered an audible sample.
    #[must_use]
    pub fn silent_for(&self) -> f32 {
        self.silent_for
    }

    /// Latest pre-EQ bins in dBFS (`Resolution::bin_count` long).
    #[must_use]
    pub fn pre_bins(&self) -> &[f32] {
        self.pre.bins_db()
    }

    /// Latest post-EQ bins in dBFS.
    #[must_use]
    pub fn post_bins(&self) -> &[f32] {
        self.post.bins_db()
    }

    /// Centre frequency of bin `index` in Hz (same for pre and post).
    #[must_use]
    pub fn bin_frequency_hz(&self, index: usize) -> f32 {
        self.pre.bin_frequency_hz(index)
    }

    /// Current resolution.
    #[must_use]
    pub fn resolution(&self) -> Resolution {
        self.pre.resolution()
    }

    /// Rebuilds both analyzers at a new resolution (the displayed spectrum
    /// restarts from silence). Freeze stays as it is: frozen, the new spectra rise from silence
    /// with the attack and hold their new maximum (ours, INFERRED: the reference's Resolution change
    /// while frozen is unobserved). Allocates; UI thread only.
    pub fn set_resolution(&mut self, resolution: Resolution) {
        if resolution != self.pre.resolution() {
            self.pre = SpectrumAnalyzer::new(resolution, self.sample_rate);
            self.post = SpectrumAnalyzer::new(resolution, self.sample_rate);
            self.pre.set_release_tau(self.release_tau_s);
            self.post.set_release_tau(self.release_tau_s);
            self.pre.set_freeze(self.frozen);
            self.post.set_freeze(self.frozen);
            self.rebuild_limits();
        }
    }

    /// The release time constant both analyzers use, in seconds.
    #[must_use]
    pub fn release_tau_s(&self) -> f32 {
        self.release_tau_s
    }

    /// Sets the release time constant of both analyzers (the snapshot's Speed through
    /// [`release_tau_of`]); a new resolution keeps it. Does not allocate.
    pub fn set_release_tau(&mut self, tau_s: f32) {
        self.pre.set_release_tau(tau_s);
        self.post.set_release_tau(tau_s);
        self.release_tau_s = self.pre.release_tau_s();
    }

    /// Sample rate the bins are derived from.
    #[must_use]
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Duration of the most recent `tick` in microseconds.
    #[must_use]
    pub fn last_tick_micros(&self) -> u64 {
        self.last_tick_micros
    }

    /// Samples drained so far from (pre, post).
    #[must_use]
    pub fn drained_samples(&self) -> (u64, u64) {
        (self.drained_pre, self.drained_post)
    }

    /// Frames the (pre, post) analyzers have computed so far.
    #[must_use]
    pub fn frames_computed(&self) -> (u64, u64) {
        (self.pre.frames_computed(), self.post.frames_computed())
    }

    /// Once `every` has elapsed since the last report, returns the tick
    /// statistics of that window and starts a new one. Debug readout for
    /// the budget measurement; nothing in the product reads it.
    pub fn take_budget_report(&mut self, every: Duration) -> Option<TickBudget> {
        let window = self.window_start.elapsed();
        if window < every || self.window_ticks == 0 {
            return None;
        }
        let report = TickBudget {
            ticks: self.window_ticks,
            avg_micros: self.window_sum_micros as f64 / f64::from(self.window_ticks),
            max_micros: self.window_max_micros,
            window,
        };
        self.window_start = Instant::now();
        self.window_ticks = 0;
        self.window_sum_micros = 0;
        self.window_max_micros = 0;
        Some(report)
    }
}

#[cfg(test)]
mod fill_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// Five Speed entries in menu order, default
    /// Medium (measured), and their release τ: Very Slow 3.47 s,
    /// Medium 0.869 s, Very Fast 0.22 s VERIFIED (clips §2); Slow 1.74 s, Fast 0.43 s INFERRED
    /// (clips §5 l.244-245).
    #[test]
    fn five_speeds_and_their_release_tau() {
        use AnalyzerSpeed::{Fast, Medium, Slow, VeryFast, VerySlow};
        assert_eq!(AnalyzerSpeed::ALL, [VerySlow, Slow, Medium, Fast, VeryFast]);
        assert_eq!(AnalyzerSpeed::default(), Medium);
        let taus: Vec<f32> = AnalyzerSpeed::ALL
            .iter()
            .map(|&s| release_tau_of(s))
            .collect();
        assert_eq!(taus, [3.47, 1.74, 0.869, 0.43, 0.22]);
        assert_eq!(release_tau_of(AnalyzerSpeed::default()), 0.869);
    }

    /// A view at High over shared sources that has drawn 1 s of pink noise (≈ −20 dBFS RMS).
    fn view_with_noise() -> (AnalyzerView<SharedSource>, [SharedSource; 2]) {
        let sources = [SharedSource::new(), SharedSource::new()];
        let mut view = AnalyzerView::new(
            sources[0].clone(),
            sources[1].clone(),
            Resolution::High,
            48_000.0,
            &Regions::PRODUCT,
        );
        let noise = pink_noise(7, 48_000);
        for source in &sources {
            source.push(&noise);
        }
        assert!(view.tick(0.0), "the noise draws");
        assert!(view.drawn() && !view.idle());
        (view, sources)
    }

    /// Ticks `seconds` of 1/64 s frames without input; returns how many asked for a redraw.
    fn tick_silence(view: &mut AnalyzerView<SharedSource>, seconds: f32) -> usize {
        let frames = (seconds * 64.0) as usize;
        (0..frames).filter(|_| view.tick(1.0 / 64.0)).count()
    }

    /// Freeze's hold and the idle rule: frozen in silence the drawn spectrum holds bit for bit, so the
    /// loop may stop once [`IDLE_TIMEOUT_S`] passes without audio, bins still drawn; the same
    /// view unfrozen is still releasing (drawn, not idle). Clearing Freeze reports a change,
    /// leaves the view not idle (the release runs again) and it then falls to rest and goes idle.
    #[test]
    fn a_frozen_silent_view_goes_idle() {
        let (mut view, _sources) = view_with_noise();
        let (mut free, _free_sources) = view_with_noise();
        assert!(view.set_freeze(true), "off → on is a change");
        assert!(!view.set_freeze(true), "on → on is none");
        assert!(view.frozen() && view.pre.frozen() && view.post.frozen());
        let held = (view.pre_bins().to_vec(), view.post_bins().to_vec());
        assert!(!view.idle(), "audio arrived just now");
        assert_eq!(tick_silence(&mut view, 1.5), 0, "frozen: nothing to redraw");
        assert_eq!((view.pre_bins().to_vec(), view.post_bins().to_vec()), held);
        assert!(
            view.drawn() && view.idle(),
            "held on screen, the loop may stop"
        );
        let _ = tick_silence(&mut free, 1.5);
        assert!(free.drawn() && !free.idle(), "unfrozen: still falling");
        assert!(view.set_freeze(false), "on → off is a change");
        assert!(!view.idle(), "the release runs again");
        assert!(tick_silence(&mut view, 0.5) > 0, "falling");
        assert!(view.pre_bins() != held.0.as_slice());
        let _ = tick_silence(&mut view, 14.0);
        assert!(!view.drawn() && view.idle(), "at rest");
    }

    /// A frozen, idle view wakes on new audio as an unfrozen one does: an audible sample makes
    /// it not idle, and a louder tone rises above the held spectrum.
    #[test]
    fn a_frozen_view_wakes_on_new_audio() {
        let (mut view, sources) = view_with_noise();
        let _ = view.set_freeze(true);
        let _ = tick_silence(&mut view, 1.5);
        assert!(view.idle());
        let hz = 1_000.0f64;
        let tone: Vec<f32> = (0..4_800)
            .map(|i| (0.5 * (std::f64::consts::TAU * hz * f64::from(i) / 48_000.0).sin()) as f32)
            .collect();
        let width = f64::from(view.pre.resolution().bin_width_hz(48_000.0));
        let bin = (hz / width).round() as usize;
        let before = view.post_bins()[bin];
        for source in &sources {
            source.push(&tone);
        }
        let _ = view.tick(0.0);
        assert!(!view.idle(), "woken by audio");
        assert!(
            view.post_bins()[bin] > before,
            "the tone rises above the held level"
        );
    }

    /// A Resolution change while frozen restarts both spectra from silence, as it does unfrozen
    /// (`set_resolution`), and keeps Freeze: the new spectra rise with new audio and hold it.
    #[test]
    fn a_resolution_change_while_frozen_restarts_from_silence_and_stays_frozen() {
        let (mut view, sources) = view_with_noise();
        let _ = view.set_freeze(true);
        view.set_resolution(Resolution::Medium);
        assert!(view.frozen() && view.pre.frozen() && view.post.frozen());
        assert!(!view.drawn(), "restarted from silence");
        assert!(view.pre_bins().iter().all(|&b| b == DB_FLOOR));
        let noise = pink_noise(9, 24_000);
        for source in &sources {
            source.push(&noise);
        }
        assert!(view.tick(0.0) && view.drawn(), "the new spectra rise");
        let held = view.pre_bins().to_vec();
        assert_eq!(tick_silence(&mut view, 1.5), 0);
        assert_eq!(view.pre_bins(), held.as_slice(), "and hold");
        assert!(view.idle());
    }

    /// An app over shared sources whose snapshot has Freeze on, that drew 1 s of pink noise
    /// and then ticked 2 s of silence; with its clock's start and the backend.
    fn frozen_app_at_rest() -> (crate::app::SauceApp, crate::backend::MockBackend, Instant) {
        use crate::app::{Message, SauceApp};
        use crate::backend::{EqSnapshot, MockBackend};
        use std::sync::Arc;
        let mut snapshot = EqSnapshot::default();
        snapshot.analyzer.freeze = true;
        let mock = MockBackend::new(snapshot);
        let (pre, post) = (SharedSource::new(), SharedSource::new());
        let mut app = SauceApp::new(Arc::new(mock.clone())).with_analyzer_sources(
            Box::new(pre.clone()),
            Box::new(post.clone()),
            48_000.0,
        );
        let noise = pink_noise(5, 48_000);
        for source in [&pre, &post] {
            source.push(&noise);
        }
        app.update(Message::HostChanged);
        let t0 = Instant::now();
        let at = |s: f32| t0 + Duration::from_secs_f32(s);
        app.update(Message::Tick(at(0.0)));
        let view = app.analyzer().expect("sources");
        assert!(view.frozen() && view.drawn() && app.animating());
        let held = view.pre_bins().to_vec();
        for k in 1..=40u16 {
            app.update(Message::Tick(at(f32::from(k) / 20.0)));
        }
        let view = app.analyzer().expect("sources");
        assert!(!app.animating(), "frozen and silent: the loop stopped");
        assert!(view.drawn() && view.pre_bins() == held.as_slice(), "held");
        (app, mock, t0)
    }

    /// C11: the snapshot's Freeze reaches the view through `sync_analyzer_settings`; a frozen,
    /// silent app stops its frame loop with the spectrum drawn ([`frozen_app_at_rest`]), and a
    /// host clearing Freeze restarts it so the release runs to rest.
    #[test]
    fn the_snapshots_freeze_reaches_the_view_and_clearing_it_wakes_the_loop() {
        use crate::app::Message;
        use crate::backend::{AnalyzerParam, ParamId, ParamValue};
        let (mut app, mock, t0) = frozen_app_at_rest();
        let at = |s: f32| t0 + Duration::from_secs_f32(s);
        assert!(mock.host_set(
            ParamId::Analyzer(AnalyzerParam::Freeze),
            ParamValue::Bool(false)
        ));
        app.update(Message::HostChanged);
        assert!(!app.analyzer().expect("sources").frozen());
        assert!(app.animating(), "cleared: the loop runs the release");
        app.update(Message::Tick(at(3.0)));
        app.update(Message::Tick(at(20.0)));
        assert!(!app.animating(), "at rest");
        assert!(!app.analyzer().expect("sources").drawn());
    }

    /// The same clearing made on the UI side (the state written, as a control's write leaves it)
    /// restarts the stopped loop at the end of any message — here a frame tick, which does not
    /// run the host wake path.
    #[test]
    fn a_ui_side_freeze_clear_wakes_the_stopped_loop() {
        use crate::app::Message;
        let (mut app, _mock, t0) = frozen_app_at_rest();
        app.state_mut().snapshot.analyzer.freeze = false;
        app.update(Message::Tick(t0 + Duration::from_secs(3)));
        assert!(!app.analyzer().expect("sources").frozen());
        assert!(app.animating(), "cleared: the loop runs the release");
    }

    #[test]
    fn shared_source_feeds_through_a_clone_and_a_box() {
        let source = SharedSource::new();
        let handle = source.clone();
        let mut boxed: Box<dyn SampleSource> = Box::new(source);
        assert_eq!(boxed.drain(&mut |_| panic!("empty")), 0);
        handle.push(&[1.0, 2.0]);
        handle.push(&[3.0]);
        let mut got = Vec::new();
        assert_eq!(boxed.drain(&mut |s| got.extend_from_slice(s)), 3);
        assert_eq!(got, [1.0, 2.0, 3.0]);
        assert_eq!(boxed.drain(&mut |_| panic!("drained")), 0);
    }
}
