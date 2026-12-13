//! SauceEQ plugin: nice-plug params (fixed band array), audio processing,
//! nice-plug-iced editor glue, CLAP + VST3 + standalone.
//!
//! This is the only crate allowed to depend on `nice-plug`, `nice-plug-iced`
//! and `iced_baseview`. The UI is reached only through
//! `sauceeq_ui`'s backend trait; the audio thread follows §4 (no allocation,
//! locks, blocking, I/O or logging in `process`).
//!
//! Host parameters (24 band slots, Output Level, Bypass, Depth, Phase
//! Invert, Auto Gain) live in [`params`]. `process` hands changed bands,
//! scaled by Depth, to `sauceeq_dsp::process::EqProcessor`, runs it,
//! applies the Output Level ramp, the phase invert, Auto Gain's ramp (the
//! processor's law, rate-limited) and the Bypass
//! crossfade, with the analyzer taps before and after.
//! Latency is 0 (no look-ahead). The UI
//! talks to the parameters through `backend`.

use std::num::NonZeroU32;
use std::ops::Range;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, PoisonError};

use nice_plug::params::internals::ParamPtr;
use nice_plug::plugin::ParamValue;
use nice_plug::prelude::*;
use nice_plug_iced::iced::PollSubNotifier;
use sauceeq_ui::preset::{BUILT_IN, Preset, Store};

pub mod audio;
mod backend;
pub mod dynamics_live;
pub mod editor;
pub mod meter;
#[cfg(test)]
mod mono_tests;
pub mod params;
pub mod screen;
#[cfg(test)]
mod start_tests;
#[cfg(test)]
mod state_tests;
pub mod window_editor;

use window_editor::WindowModel;

use audio::{AnalyzerTaps, SharedAnalyzerConsumers};
use dynamics_live::{DynamicsSlots, DynamicsTap};
use meter::MeterTap;
pub use params::SauceEqParams;
use sauceeq_dsp::band::{BandParams, Dynamics, MAX_BANDS, SLOPE_INDEX_MAX};
use sauceeq_dsp::process::{EqProcessor, MAX_CHANNELS};

/// Global Bypass: a linear crossfade in amplitude between the processed path
/// and the dry input over N = round(fs · this) samples, both ways, from the
/// first sample of the block in which the host value changes (that sample
/// keeps the old weight).
// measured (every capture twice, bit-identical):
// N = 2205 / 2400 / 4800 at
// 44.1 / 48 / 96 kHz, u(0) = 0, exactly dry from j = N.
const BYPASS_FADE_S: f32 = 0.050;
const _: () = assert!(BYPASS_FADE_S > 0.0499 && BYPASS_FADE_S < 0.0501);

/// Output Level's ramp: a new level is reached linearly in amplitude over
/// M = N1 − d samples, N1 = round(fs · this) − 1 ([`output_ramp_len`]) and d
/// growing with the step's size ([`output_step_len`]).
// Measured: N1 = 6614 /
// 7199 / 14399 at 44.1 / 48 / 96 kHz, factor(0) = the old level, exactly the
// new one (0.0 for silence) from j = M.
const OUTPUT_RAMP_S: f32 = 0.150;
const _: () = assert!(OUTPUT_RAMP_S > 0.1499 && OUTPUT_RAMP_S < 0.1501);

/// Output Level's ramp shortening K, in seconds per unit of the step's size in
/// linear gain: d = floor(K · fs · x) ([`output_step_len`]), K the midpoint of
/// the two bounds the measured lengths leave.
// Measured: all 35 measured M come out at K, at LO and
// at HI. LO is the bracket's lower end rounded up (8.418e-6 itself gives 7194 for
// 0 → +24 dB, measured 7193); HI is its upper end rounded down (8.7231e-6
// gives 7173 for 0 → +36 dB, measured 7174). A capture that narrows the
// gives 7173 for 0 → +36 dB, l.816, measured 7174). A capture that narrows the
// bracket moves the one bound it bounds (LO if it reads the shorter M, HI if the
// longer) and adds its row to the measured lengths' test;
// K follows.
const OUTPUT_RAMP_SHORTEN_LO_S: f64 = 8.4182e-6;
const OUTPUT_RAMP_SHORTEN_HI_S: f64 = 8.7230e-6;
const OUTPUT_RAMP_SHORTEN_S: f64 = 0.5 * (OUTPUT_RAMP_SHORTEN_LO_S + OUTPUT_RAMP_SHORTEN_HI_S);
const _: () = assert!(
    8.418e-6 <= OUTPUT_RAMP_SHORTEN_LO_S
        && OUTPUT_RAMP_SHORTEN_LO_S < OUTPUT_RAMP_SHORTEN_HI_S
        && OUTPUT_RAMP_SHORTEN_HI_S <= 8.723e-6
);

/// Auto Gain's ramp: when its target changes, the applied gain moves
/// linearly in amplitude from its current value to the target over this
/// time (review condition C7).
// Measured on renders: switching on, switching off and a band disabled while on (B1) are each
// a linear-in-amplitude ramp of 480 samples = 10.000 ms at 48 kHz from the
// change (residuals −148.7, −146.3, −145.7 dB).
const AUTO_GAIN_FADE_S: f32 = 0.010;
const _: () = assert!(AUTO_GAIN_FADE_S > 0.0099 && AUTO_GAIN_FADE_S < 0.0101);

/// Auto Gain's rate limit X (review condition C5): after an evaluation of
/// the law, the next one waits at least R = max([`AUTO_GAIN_HOLD_MIN`],
/// round(fs·X)) samples (254 at 48 kHz). The first band change after a
/// quiet period is evaluated at once.
// INFERRED (C5): how often the law is evaluated is unmeasured (a first
// proposal was 32 samples, after a 32-sample grid of
// parameter events). X is a cost bound — C5 caps it at 5.3 ms; the b2a
// measurements need R ≥ 129 at 48 kHz for a debug average ≤ 80 µs in the 10 s
// stress test.
const AUTO_GAIN_HOLD_S: f32 = 0.0053;
const _: () = assert!(AUTO_GAIN_HOLD_S > 0.0052 && AUTO_GAIN_HOLD_S <= 0.0053);
/// The rate limit's floor in samples (C5: R ≥ 32 at any rate).
const AUTO_GAIN_HOLD_MIN: u32 = 32;
const _: () = assert!(AUTO_GAIN_HOLD_MIN == 32);

/// Frames per pass of the audio loop. Bounds the dry copy the Bypass
/// crossfade keeps, so no buffer depends on the host's block size.
const PASS: usize = 64;

/// Sample rate before the first `activate`.
const DEFAULT_SAMPLE_RATE: f32 = 48_000.0;

/// The port names of a layout with the sidechain input: the aux port is "Sidechain" (hosts show
/// it); every other name the wrapper generates.
const SIDECHAIN_NAMES: PortNames = PortNames {
    aux_inputs: &["Sidechain"],
    ..PortNames::const_default()
};

/// The plugin. Holds the parameters shared with the host wrapper and the editor.
pub struct SauceEq {
    params: Arc<SauceEqParams>,
    /// The window's size, scaling and parent, kept for the instance lifetime and
    /// shared with every editor open (`editor::window_model`).
    window: Arc<WindowModel>,
    /// Flag the wrapper (host→UI parameter changes) and, later, the audio
    /// thread (meters, analyzer) set to make the UI poll and redraw; see
    /// `editor` module docs.
    notifier: PollSubNotifier,
    /// Producer side of the analyzer rings; `None` until `activate`.
    analyzer_taps: Option<AnalyzerTaps>,
    /// Consumer side, filled in `activate` and taken once by the editor
    /// (`audio::take_consumers`). Never touched from `process`.
    analyzer_consumers: SharedAnalyzerConsumers,
    /// The output meter's peak tap: its slots are made here once and never
    /// replaced, so an editor's clone survives `activate`; `reset` / `activate` leave them alone.
    meter: MeterTap,
    /// The dynamic bands' live values (`dynamics_live`): slots made here once and never
    /// replaced, as the meter's.
    dynamics: DynamicsTap,
    /// The EQ. Rebuilt in `activate`; it smooths and fades band
    /// changes itself, so band params have no host smoother.
    processor: EqProcessor,
    /// Last value handed to `processor.set_band` per slot (`None` = unused).
    /// A new processor has every slot unused, so all-`None` matches it.
    sent: [Option<BandParams>; MAX_BANDS],
    /// Last value handed to `processor.set_dynamics` per slot (`None` = static). A new
    /// processor has every slot static, so all-`None` matches it.
    sent_dyn: [Option<Dynamics>; MAX_BANDS],
    /// Last value handed to `processor.set_dynamic_source` per slot (`false` = the input). A
    /// new processor has every source on the input, so all-`false` matches it.
    sent_src: [bool; MAX_BANDS],
    /// Last `SauceEqParams::solo` value handed to `processor.set_solo`
    /// (0 = none, as a new processor). The processor keeps the request and
    /// re-evaluates it when the band changes, so sending only changes is
    /// enough.
    sent_solo: u8,
    /// Last `SauceEqParams::slope_drags` handed to `processor.set_slope_drag` (0 = none live,
    /// as a new processor).
    sent_drags: u32,
    /// Bypass crossfade position: the processed path's weight × `fade_len`
    /// for the next sample, from 0 (dry) to `fade_len` (processed).
    wet: u32,
    /// `BYPASS_FADE_S` in samples at the current rate.
    fade_len: u32,
    /// Output Level's applied factor.
    output: OutputRamp,
    /// Auto Gain's ramp, last target and rate limit.
    auto_gain: AutoGain,
    /// Dry input of the current pass while the crossfade runs.
    dry: [[f32; PASS]; MAX_CHANNELS],
}

impl SauceEq {
    /// The slot the editor takes the analyzer ring consumers from.
    #[must_use]
    pub fn analyzer_consumers(&self) -> &SharedAnalyzerConsumers {
        &self.analyzer_consumers
    }

    /// The soloed band, `SauceEqParams::solo` (0 = none, n = band n).
    /// `Plugin::params` returns `Arc<dyn Params>`, which hides the field.
    #[must_use]
    pub fn solo(&self) -> &AtomicU8 {
        &self.params.solo
    }

    /// The slots each block publishes every band's live dynamics values in (the editor's
    /// backend reads them; [`DynamicsSlots::read`]).
    #[must_use]
    pub fn dynamics_live(&self) -> Arc<DynamicsSlots> {
        self.dynamics.shared()
    }

    /// The engine's filter re-designs so far ([`EqProcessor::redesigns`]; a new processor at
    /// `activate` starts from 0). For the real-time test's per-block count.
    #[must_use]
    pub fn redesigns(&self) -> u64 {
        self.processor.redesigns()
    }
}

impl Default for SauceEq {
    /// The host's way in (the wrapper's `new`, on the host's main thread): a new instance from
    /// the user's default preset, if one is set and loads ([`SauceEq::starting_from`]).
    fn default() -> Self {
        Self::starting_from(Store::user().as_ref())
    }
}

impl SauceEq {
    /// A new instance. Every parameter starts at its default (the empty EQ) with no preset name;
    /// then, if `store` names a default preset other than the built-in one and that preset
    /// loads, its sound parameters are set and its name taken — before anything is derived from
    /// the parameters and before any host reads one. A default whose file is missing or does not
    /// read leaves the empty EQ and no name, as no default does. The A/B pair is not touched: A
    /// is the live state, B the empty EQ. Reads the marker and one preset file on the calling
    /// thread (the host's main thread at construction); `None` reads nothing, as every test
    /// does.
    #[must_use]
    pub fn starting_from(store: Option<&Store>) -> Self {
        let mut params = SauceEqParams::default();
        if let Some((name, preset)) = store.and_then(default_preset) {
            backend::start_from(&params, &preset);
            *params
                .preset_name
                .get_mut()
                .unwrap_or_else(PoisonError::into_inner) = Some(name);
        }
        let notifier = PollSubNotifier::new();
        let params = Arc::new(params);
        // Settled at the starting output level: the parameter's default (0 dB, unity) unless a
        // default preset set it.
        let output = OutputRamp::at_rate(
            output_gain_factor(params.output_gain.value()),
            DEFAULT_SAMPLE_RATE,
        );
        Self {
            params,
            window: editor::window_model(),
            meter: MeterTap::new(notifier.clone()),
            dynamics: DynamicsTap::new(notifier.clone()),
            notifier,
            analyzer_taps: None,
            analyzer_consumers: SharedAnalyzerConsumers::default(),
            processor: EqProcessor::new(f64::from(DEFAULT_SAMPLE_RATE), MAX_CHANNELS),
            sent: [None; MAX_BANDS],
            sent_dyn: [None; MAX_BANDS],
            sent_src: [false; MAX_BANDS],
            sent_solo: 0,
            sent_drags: 0,
            wet: ramp_len(BYPASS_FADE_S, DEFAULT_SAMPLE_RATE),
            fade_len: ramp_len(BYPASS_FADE_S, DEFAULT_SAMPLE_RATE),
            output,
            // A new processor has no band: unity, settled, whatever the switch. With Auto Gain
            // on (a default preset's), the wrapper's `reset` after `activate` evaluates the
            // synced bands and settles the ramp there.
            auto_gain: AutoGain::new(DEFAULT_SAMPLE_RATE),
            dry: [[0.0; PASS]; MAX_CHANNELS],
        }
    }
}

/// The default preset of `store` and its name: `None` with no marker, a marker naming the
/// built-in entry or a missing file, or a file that does not read (said on stderr).
fn default_preset(store: &Store) -> Option<(String, Preset)> {
    let name = store.default_name()?;
    if name == BUILT_IN {
        return None;
    }
    match store.load(&name) {
        Ok(preset) => Some((name, preset)),
        Err(error) => {
            eprintln!(
                "SauceEQ: the default preset {name:?} did not load ({error:?}); starting from {BUILT_IN}"
            );
            None
        }
    }
}

/// The persisted field holding the preset name (`SauceEqParams::preset_name`).
const PRESET_FIELD: &str = "preset";
/// That field's text for no name.
const NO_PRESET: &str = "null";

/// The value nice-plug's state serializer writes for the parameter behind `ptr` (nice-plug 0.4.2
/// `wrapper/state.rs:48-74`): a float, an integer or a switch as its plain value, an enum as its
/// stable id, else its index.
///
/// # Safety
/// `ptr` must point to a live parameter.
unsafe fn serialized_value(ptr: ParamPtr) -> ParamValue {
    // SAFETY: the caller's contract.
    unsafe {
        match ptr {
            ParamPtr::FloatParam(p) => ParamValue::F32((*p).unmodulated_plain_value()),
            ParamPtr::IntParam(p) => ParamValue::I32((*p).unmodulated_plain_value()),
            ParamPtr::BoolParam(p) => ParamValue::Bool((*p).unmodulated_plain_value()),
            ParamPtr::EnumParam(p) => match (*p).unmodulated_plain_id() {
                Some(id) => ParamValue::String(id.to_owned()),
                None => ParamValue::I32((*p).unmodulated_plain_value()),
            },
        }
    }
}

/// Whether `id` is a band's Slope, `band_slope_<n>` (`<n>` a decimal slot number).
fn is_band_slope_id(id: &str) -> bool {
    id.strip_prefix("band_slope_")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether nice-plug's restore sets a parameter serialized as `default` from `stored`: the same
/// variant, or for an enum its index as well as its id (`wrapper/state.rs:160-170`).
fn same_kind(stored: &ParamValue, default: &ParamValue) -> bool {
    use ParamValue::{Bool, F32, I32, String};
    matches!(
        (stored, default),
        (F32(_), F32(_)) | (I32(_), I32(_)) | (Bool(_), Bool(_)) | (String(_) | I32(_), String(_))
    )
}

/// R, Auto Gain's rate limit in samples at `sample_rate`:
/// max([`AUTO_GAIN_HOLD_MIN`], round(fs·[`AUTO_GAIN_HOLD_S`])).
fn auto_gain_hold_len(sample_rate: f32) -> u32 {
    ramp_len(AUTO_GAIN_HOLD_S, sample_rate).max(AUTO_GAIN_HOLD_MIN)
}

/// Auto Gain on the plug-in's side (review conditions C4,
/// C5, C7): the applied gain's ramp, the law's last value and the rate limit
/// on calls to `EqProcessor::auto_gain_target`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct AutoGain {
    /// The applied gain: ramps to 1 while the switch is off, to `last`
    /// while it is on.
    ramp: AutoGainRamp,
    /// The law's value from the last `auto_gain_target` call (linear; 1 for
    /// a new processor). Kept here, so reading it never needs a call (the
    /// call evaluates).
    last: f64,
    /// Samples before the next evaluation may run; counted down in every
    /// branch of `SauceEq::run`, whatever the switch.
    hold: u32,
    /// R: [`auto_gain_hold_len`] at the current rate.
    hold_len: u32,
}

impl AutoGain {
    /// At rest at 1 (switch off or no band), rate limit quiet, lengths for
    /// `sample_rate`.
    fn new(sample_rate: f32) -> Self {
        Self {
            ramp: AutoGainRamp::settled(1.0, ramp_len(AUTO_GAIN_FADE_S, sample_rate)),
            last: 1.0,
            hold: 0,
            hold_len: auto_gain_hold_len(sample_rate),
        }
    }

    /// The target for the coming pass. Off: 1, and `processor` is not
    /// called (its band marks pile up and cost nothing, C4). On: the law's
    /// last value, after one `auto_gain_target` call if a band changed since
    /// the last call and the rate limit has run out — so the first change
    /// after a quiet period (and switching on, unless the switch went off
    /// less than R samples after an evaluation) is evaluated at once, the
    /// next at least R samples later (C5). Call at the start of every pass,
    /// after `sync_bands`. Allocation and lock free; the evaluation is
    /// bounded (`EqProcessor::auto_gain_target`).
    fn tick(&mut self, processor: &mut EqProcessor, on: bool) {
        if !on {
            self.ramp.retarget(1.0);
            return;
        }
        if self.hold == 0 && processor.auto_gain_pending() {
            self.evaluate(processor);
        }
        self.ramp.retarget(self.last);
    }

    /// One evaluation; the rate limit starts from it.
    fn evaluate(&mut self, processor: &mut EqProcessor) {
        self.hold = self.hold_len;
        self.last = processor.auto_gain_target();
    }

    /// `samples` have passed (the rate limit's clock).
    fn count_down(&mut self, samples: u32) {
        self.hold = self.hold.saturating_sub(samples);
    }

    /// `reset`: at rest at the target — the law evaluated now if the switch
    /// is on and a band changed (C7) — with the rate limit running on.
    fn settle(&mut self, processor: &mut EqProcessor, on: bool) {
        let target = if on {
            if processor.auto_gain_pending() {
                self.evaluate(processor);
            }
            self.last
        } else {
            1.0
        };
        self.ramp = AutoGainRamp::settled(target, self.ramp.len);
    }
}

/// Auto Gain's applied gain over time (review condition C7
/// with the onset fix): linear in amplitude from `from` to `to` over
/// `len` samples, driven by the integer counter `pos` = k, the offset of the
/// next sample from the retarget. Sample k = 0 … `len` gets
/// from + (to − from)·k/len: the sample at which the target changes (k = 0)
/// keeps the old value, k = 1 carries 1/len of the step, k = `len` and after
/// exactly `to`. Measured on renders: the change at
/// sample 40960 leaves 40960 unchanged, 40961 at 1/480, 41440 at the target.
#[derive(Clone, Copy, Debug, PartialEq)]
struct AutoGainRamp {
    from: f64,
    to: f64,
    pos: u32,
    /// [`AUTO_GAIN_FADE_S`] in samples at the current rate, at least 1.
    len: u32,
}

impl AutoGainRamp {
    /// Resting at `gain`.
    fn settled(gain: f64, len: u32) -> Self {
        Self {
            from: gain,
            to: gain,
            pos: len,
            len,
        }
    }

    fn is_settled(&self) -> bool {
        self.pos >= self.len
    }

    /// The gain at the current position.
    fn value(&self) -> f64 {
        if self.pos >= self.len {
            self.to
        } else {
            self.from + (self.to - self.from) * (f64::from(self.pos) / f64::from(self.len))
        }
    }

    /// The gain at the current position, as the per-sample factor's third
    /// term (exactly 1.0 when resting at 1).
    fn factor(&self) -> f32 {
        self.value() as f32
    }

    /// A new target restarts a full ramp from the current value (INFERRED,
    /// the behaviour on a change during a running
    /// ramp is unmeasured); the current target changes nothing. A non-finite
    /// target is ignored (the law never returns one, C1).
    fn retarget(&mut self, to: f64) {
        if to != self.to && to.is_finite() {
            self.from = self.value();
            self.to = to;
            self.pos = 0;
        }
    }

    /// `samples` ramp steps (saturating at the end).
    fn advance(&mut self, samples: u32) {
        self.pos = step_toward(self.pos, self.len, samples);
    }
}

/// `seconds` in samples at `sample_rate`, at least 1 (a length of 0 would
/// make the ramps divide 0 by 0).
fn ramp_len(seconds: f32, sample_rate: f32) -> u32 {
    ((seconds * sample_rate).round() as u32).max(1)
}

/// M, Output Level's ramp in samples at `sample_rate`:
/// round(fs · [`OUTPUT_RAMP_S`]) − 1, at least 1.
fn output_ramp_len(sample_rate: f32) -> u32 {
    ramp_len(OUTPUT_RAMP_S, sample_rate)
        .saturating_sub(1)
        .max(1)
}

/// M, the length in samples of an Output Level ramp whose step is `x` in
/// linear gain: N1 − floor(`per_unit` · x), at least 1, with `n1` =
/// [`output_ramp_len`] and `per_unit` = [`OUTPUT_RAMP_SHORTEN_S`] · fs (rule
/// (A)). The floor is a saturating `as u32` of a product that
/// is never negative (truncation equals floor there; NaN gives 0). No division.
fn output_step_len(n1: u32, per_unit: f64, x: f64) -> u32 {
    n1.saturating_sub((per_unit * x) as u32).max(1)
}

/// Output Level's applied factor over time, on
/// [`AutoGainRamp`]'s pattern: linear in amplitude from `from` to `to`
/// ([`output_gain_factor`] values) over `len` = M samples, driven by the
/// integer counter `pos` = k, the offset of the next sample from the
/// retarget. Sample k = 0 … M gets from + (to − from)·k/M: the sample at which
/// the target changes (k = 0) keeps the old factor, k = M and after exactly
/// `to` (so exactly 0.0 at the parameter's minimum). M follows the step's size
/// ([`output_step_len`]), set when the target changes. Plain fields; one
/// multiply-add and a division per sample while it moves.
#[derive(Clone, Copy, Debug, PartialEq)]
struct OutputRamp {
    from: f64,
    to: f64,
    pos: u32,
    /// M of the current ramp, [`output_step_len`], at least 1.
    len: u32,
    /// N1, [`output_ramp_len`] at the current rate, at least 1.
    n1: u32,
    /// [`OUTPUT_RAMP_SHORTEN_S`] · fs: samples of shortening per unit of step.
    per_unit: f64,
}

impl OutputRamp {
    /// Resting at `factor`, with N1 = `n1` and `per_unit` samples of
    /// shortening per unit of step (the unit tests' 8-sample ramps use 0).
    fn new(factor: f32, n1: u32, per_unit: f64) -> Self {
        let factor = f64::from(factor);
        Self {
            from: factor,
            to: factor,
            pos: n1,
            len: n1,
            n1,
            per_unit,
        }
    }

    /// Resting at `factor`, with N1 and the shortening of `sample_rate`.
    fn at_rate(factor: f32, sample_rate: f32) -> Self {
        Self::new(
            factor,
            output_ramp_len(sample_rate),
            OUTPUT_RAMP_SHORTEN_S * f64::from(sample_rate),
        )
    }

    /// Comes to rest at `factor` at once (`from` = `to` = `factor`, `pos` =
    /// `len`), keeping the rate's N1 and shortening: `reset`, and Bypass ending
    /// from fully dry (group 5).
    fn settle(&mut self, factor: f32) {
        let factor = f64::from(factor);
        self.from = factor;
        self.to = factor;
        self.pos = self.len;
    }

    fn is_settled(&self) -> bool {
        self.pos >= self.len
    }

    /// The factor at the current position, exactly `to` once settled.
    fn value(&self) -> f64 {
        if self.pos >= self.len {
            self.to
        } else {
            self.from + (self.to - self.from) * (f64::from(self.pos) / f64::from(self.len))
        }
    }

    /// [`Self::value`] as the per-sample factor's first term: settled, the
    /// [`output_gain_factor`] value bit for bit (an `f32` round-trips through
    /// `f64`).
    fn factor(&self) -> f32 {
        self.value() as f32
    }

    /// A new target restarts a ramp from the current factor over M =
    /// [`output_step_len`] of the step x = |to − factor reached|; the current
    /// target changes nothing. Measured on renders: an Output Level target arriving
    /// mid-ramp restarts the ramp from the amplitude reached, linear in
    /// amplitude, from the first sample of the block holding it;
    /// M = N1 − d with d growing with x.
    ///
    /// INFERRED (review condition 4): on a target that arrives
    /// mid-ramp, x is taken from the value reached (as the ramp's `from` is,
    /// and as the band glides are timed). The one restart measured
    /// has d = 0 under every reading; 0 → +12 → 0 dB at 96 kHz would decide it.
    fn retarget(&mut self, to: f32) {
        let to = f64::from(to);
        if to != self.to {
            let reached = self.value();
            self.len = output_step_len(self.n1, self.per_unit, (to - reached).abs());
            self.from = reached;
            self.to = to;
            self.pos = 0;
        }
    }

    /// `samples` ramp steps (saturating at the end).
    fn advance(&mut self, samples: u32) {
        self.pos = step_toward(self.pos, self.len, samples);
    }
}

/// `pos` moved `by` steps toward `target`, never past it (saturating).
fn step_toward(pos: u32, target: u32, by: u32) -> u32 {
    if pos < target {
        pos.saturating_add(by).min(target)
    } else {
        pos.saturating_sub(by).max(target)
    }
}

/// Output gain dB → linear factor. the range minimum
/// ([`params::OUTPUT_GAIN_MIN_DB`]) and below is −∞: exactly 0.0.
fn output_gain_factor(db: f32) -> f32 {
    if db <= params::OUTPUT_GAIN_MIN_DB {
        0.0
    } else {
        util::db_to_gain(db)
    }
}

/// `range` of the first [`MAX_CHANNELS`] channels, in the shape
/// `EqProcessor::process` takes, and how many there are. Further channels
/// are not touched (the layouts are stereo and mono: one or two channels).
fn pass_slices<'a>(
    channels: &'a mut [&mut [f32]],
    range: Range<usize>,
) -> ([&'a mut [f32]; MAX_CHANNELS], usize) {
    let mut slices: [&'a mut [f32]; MAX_CHANNELS] = Default::default();
    let mut count = 0;
    for (slot, channel) in slices.iter_mut().zip(channels.iter_mut()) {
        if let Some(part) = channel.get_mut(range.clone()) {
            *slot = part;
            count += 1;
        }
    }
    (slices, count)
}

/// `range` of the first [`MAX_CHANNELS`] key channels, borrowed on the stack (no allocation):
/// each clipped to its own length (the processor reads samples past a key channel's end as
/// silence), so a short channel keeps its place in the count.
fn key_slices<'a, C: AsRef<[f32]>>(
    key: &'a [C],
    range: Range<usize>,
) -> ([&'a [f32]; MAX_CHANNELS], usize) {
    let mut slices: [&'a [f32]; MAX_CHANNELS] = [&[]; MAX_CHANNELS];
    let mut count = 0;
    for (slot, channel) in slices.iter_mut().zip(key) {
        let channel = channel.as_ref();
        let end = range.end.min(channel.len());
        *slot = channel.get(range.start.min(end)..end).unwrap_or_default();
        count += 1;
    }
    (slices, count)
}

impl SauceEq {
    /// Hands every band whose host values or Depth changed since the
    /// last call to the processor: unsmoothed snapshots, each through
    /// `BandParams::with_gain_scale`, compared scaled with
    /// `sent`, so a scale change re-sends exactly the gain bands; the
    /// processor glides and fades (no second smoother). Allocation-free
    /// (atomic loads, a multiply per band and `set_band`).
    fn sync_bands(&mut self) {
        // The slope drags live (#40) first: a drag's values then glide rate-limited.
        let drags = self.params.slope_drags.load(Ordering::Relaxed);
        if drags != self.sent_drags {
            for i in 0..MAX_BANDS {
                if (drags ^ self.sent_drags) >> i & 1 == 1 {
                    self.processor.set_slope_drag(i, drags >> i & 1 == 1);
                }
            }
            self.sent_drags = drags;
        }
        let scale = f64::from(self.params.gain_scale.value());
        // The range cannot produce a non-finite value; 100 % if it ever did.
        let scale = if scale.is_finite() { scale } else { 1.0 };
        for (i, sent) in self.sent.iter_mut().enumerate() {
            let band = self
                .params
                .band_used(i)
                .then(|| self.params.band(i).with_gain_scale(scale));
            if band != *sent {
                self.processor.set_band(i, band);
                *sent = band;
            }
        }
    }

    /// Hands every slot's dynamics that changed since the last call to the processor, and
    /// Depth every block: a used slot's `SauceEqParams::dynamics` (`None` with Dynamic off), an
    /// unused slot's `None` whatever its switch (it stays static), compared with `sent_dyn`;
    /// `set_dynamic_depth` gets `gain_scale` with the static scale's fallback (1.0 if it were
    /// ever non-finite). Each slot's detector source goes to `set_dynamic_source` when it
    /// changes, compared with `sent_src`: a used slot's "Band n Sidechain", an unused slot's
    /// `false`. Call with `sync_bands`. Allocation-free (atomic loads, compares and the
    /// processor's setters).
    fn sync_dynamics(&mut self) {
        let scale = f64::from(self.params.gain_scale.value());
        let scale = if scale.is_finite() { scale } else { 1.0 };
        self.processor.set_dynamic_depth(scale);
        for (i, sent) in self.sent_dyn.iter_mut().enumerate() {
            let dynamics = self
                .params
                .band_used(i)
                .then(|| self.params.dynamics(i))
                .flatten();
            if dynamics != *sent {
                self.processor.set_dynamics(i, dynamics);
                *sent = dynamics;
            }
        }
        for (i, sent) in self.sent_src.iter_mut().enumerate() {
            let sidechain = self.params.band_used(i) && self.params.sidechain(i);
            if sidechain != *sent {
                self.processor.set_dynamic_source(i, sidechain);
                *sent = sidechain;
            }
        }
    }

    /// Publishes every band's live dynamics values for the editor, after the block's last
    /// pass: the processor's `dynamic_state` (a band that releases stays `Some` until its move
    /// is 0, as the engine reports it), or `None` for every band in settled Bypass, where the
    /// processor does not run. Allocation-free.
    fn publish_dynamics(&self, bypass: bool) {
        if bypass && self.wet == 0 {
            self.dynamics.publish(|_| None);
        } else {
            self.dynamics.publish(|i| self.processor.dynamic_state(i));
        }
    }

    /// The Output Level ramp's target for the current `output_gain` value
    /// (the host's, unsmoothed): one relaxed atomic load and
    /// [`output_gain_factor`].
    fn output_target(&self) -> f32 {
        output_gain_factor(self.params.output_gain.value())
    }

    /// Hands the soloed band to the processor if it changed since the last
    /// call: one relaxed atomic load, allocation-free. Call after
    /// `sync_bands`.
    fn sync_solo(&mut self) {
        let solo = self.params.solo.load(Ordering::Relaxed);
        if solo != self.sent_solo {
            self.processor.set_solo(usize::from(solo).checked_sub(1));
            self.sent_solo = solo;
        }
    }

    /// Bypass crossfade, EQ, Output Level, phase invert and Auto Gain over
    /// `channels`, in place, in passes of [`PASS`] frames. Output Level, phase
    /// invert and Auto Gain belong to the processed path: INFERRED, the
    /// Bypass bypasses the whole plug-in. Every ramp is read before it steps,
    /// so the first sample of the call that brings a new value keeps the old
    /// one (k = 0), as the measured renders show: the Bypass crossfade
    /// ([`BYPASS_FADE_S`]) mixes sample k = 0 … N with the
    /// processed path's weight `wet`/N; Output Level ramps as [`OutputRamp`]
    /// to the parameter's unsmoothed value, taken once per
    /// call, and when Bypass ends from fully dry the processed path returns
    /// already at that value (the ramp settled, as the EQ restarts from rest:
    /// the measured group 5); Auto Gain's gain ramps as [`AutoGainRamp`] to the target of
    /// [`AutoGain::tick`], taken at the start of every pass. The polarity is
    /// the target's from the first sample of the call, with no ramp (the toggle is instant),
    /// so the inverted output is
    /// the bit-exact negation throughout. No allocation, lock or panic path;
    /// every per-sample step is O(1).
    ///
    /// `key` (the sidechain over the same frames as `channels`) goes to the processor pass by
    /// pass over the same range: within the crossfade the processed path hears it as it hears
    /// the input; settled Bypass does not read it.
    fn run(
        &mut self,
        channels: &mut [&mut [f32]],
        key: Option<&[&[f32]]>,
        bypass: bool,
        invert: bool,
        auto_gain: bool,
    ) {
        let target = if bypass { 0 } else { self.fade_len };
        let polarity: f32 = if invert { -1.0 } else { 1.0 };
        // Output Level's target, once per call (nice-plug splits blocks at
        // parameter changes), before the re-enable rule below and the
        // settled-bypass return. One relaxed atomic load and a `powf` per call.
        let level = self.output_target();
        self.output.retarget(level);
        if !bypass && self.wet == 0 {
            // Re-enable rule: the EQ did not run while bypassed, so it
            // restarts from rest (zero state, bands settled) under the fade-in,
            // and the Output Level returns at its target, with no ramp left
            // (the measured group 5). A change in this same call is retargeted above and
            // settled here (INFERRED: unmeasured).
            self.processor.reset();
            self.output.settle(level);
        }
        let frames = channels.iter().map(|c| c.len()).min().unwrap_or(0);
        let mut from = 0;
        while from < frames {
            // Auto Gain's target, also in settled bypass (C4: the law keeps
            // up with the bands; INFERRED, bypass with Auto Gain is
            // unmeasured).
            self.auto_gain.tick(&mut self.processor, auto_gain);
            if bypass && self.wet == 0 {
                // Settled bypass: the dry input passes untouched (bit-exact),
                // the EQ is idle and the Auto Gain ramp and the rate limit keep
                // time (the fade-in from dry covers whatever they did). The
                // Output Level ramp's advance here cannot be observed: the
                // only way out is a call with Bypass off at `wet == 0`, which
                // settles it (`reset` and `initialize` settle it too).
                let left = u32::try_from(frames - from).unwrap_or(u32::MAX);
                self.output.advance(left);
                self.auto_gain.ramp.advance(left);
                self.auto_gain.count_down(left);
                return;
            }
            let to = frames.min(from + PASS);
            let fading = self.wet != target;
            let (mut slices, count) = pass_slices(channels, from..to);
            let pass = slices.get_mut(..count).unwrap_or_default();
            if fading {
                for (dry, channel) in self.dry.iter_mut().zip(pass.iter()) {
                    for (d, x) in dry.iter_mut().zip(channel.iter()) {
                        *d = *x;
                    }
                }
            }
            let (pass_key, keys) = key.map_or(([&[][..]; MAX_CHANNELS], 0), |key| {
                key_slices(key, from..to)
            });
            let pass_key = key.map(|_| pass_key.get(..keys).unwrap_or_default());
            self.processor.process_with_key(pass, pass_key);
            // One factor per sample: Output Level × polarity × Auto Gain.
            // Constant for the pass when neither ramp moves (the usual case);
            // Auto Gain resting at 1 multiplies by exactly 1.0, so the output
            // is then the two-factor product bit for bit (C2).
            let steady = (self.output.is_settled() && self.auto_gain.ramp.is_settled())
                .then(|| self.output.factor() * polarity * self.auto_gain.ramp.factor());
            for j in 0..to - from {
                let factor = steady.unwrap_or_else(|| {
                    // Both ramps are read before they step: the sample at
                    // which a new target arrives keeps the old value (k = 0).
                    let output = self.output.factor();
                    self.output.advance(1);
                    let auto_gain = self.auto_gain.ramp.factor();
                    self.auto_gain.ramp.advance(1);
                    output * polarity * auto_gain
                });
                // The crossfade weight of this sample is read before `wet`
                // steps toward the target (u(0) = 0, so the sample at
                // which Bypass changes keeps the old weight, and the end
                // weight is reached at j = N).
                let wet = self.wet;
                match self.wet.cmp(&target) {
                    std::cmp::Ordering::Less => self.wet += 1,
                    std::cmp::Ordering::Greater => self.wet -= 1,
                    std::cmp::Ordering::Equal => {}
                }
                let w = wet as f32 / self.fade_len as f32;
                for (channel, dry) in pass.iter_mut().zip(self.dry.iter()) {
                    let (Some(y), Some(&d)) = (channel.get_mut(j), dry.get(j)) else {
                        continue;
                    };
                    let processed = *y * factor;
                    *y = match wet {
                        0 => d,
                        wet if wet == self.fade_len => processed,
                        _ => d + w * (processed - d),
                    };
                }
            }
            let done = u32::try_from(to - from).unwrap_or(u32::MAX);
            self.auto_gain.count_down(done);
            from = to;
        }
    }
}

impl Plugin for SauceEq {
    const NAME: &'static str = "SauceEQ";
    const VENDOR: &'static str = "OpenSauce";
    const URL: &'static str = "https://github.com/OpenSauce";
    const EMAIL: &'static str = "opensauce@users.noreply.github.com";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    /// 0: stereo in → stereo out with a 2-channel "Sidechain" input; 1: mono in → mono out with a
    /// 1-channel one; 2 and 3: the same main widths without a sidechain (the product's "stereo
    /// and mono", the band detectors' external key). Stereo stays first: hosts take the first
    /// layout as the default, and Ardour caches that layout's bus width at load and masks every
    /// later request with it, so a mono-first list would turn a stereo track's request into
    /// mono. Indices 0 and 1 keep the main widths they had before the sidechain (CLAP config
    /// ids are these indices, so saved sessions keep their layout).
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            aux_input_ports: &[new_nonzero_u32(2)],
            aux_output_ports: &[],
            names: SIDECHAIN_NAMES,
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            aux_input_ports: &[new_nonzero_u32(1)],
            aux_output_ports: &[],
            names: SIDECHAIN_NAMES,
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            aux_input_ports: &[],
            aux_output_ports: &[],
            names: PortNames::const_default(),
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            aux_input_ports: &[],
            aux_output_ports: &[],
            names: PortNames::const_default(),
        },
    ];

    const MIDI_INPUT: MidiConfig = MidiConfig::None;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::None;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type Editor = editor::SauceEditor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    /// A session the host restores keeps its own state, never a new instance's starting one:
    /// nice-plug sets only the ids present in the state and the persisted fields present, and
    /// leaves the rest at their current values (a default preset's, in a new instance; a stale
    /// one in a live instance). So every parameter id that is absent — a state saved by a
    /// version that lacked it — or holds a value of a kind nice-plug skips gets its parameter
    /// default, in the variant nice-plug's serializer writes for its kind; an absent preset name
    /// gets `null` (none). Stored values are kept. The defaults come from a pure
    /// `SauceEqParams::default()`: no file and no store is read, because nice-plug may call this
    /// from `process` for a state the editor sends (nice-plug 0.4.2 `wrapper/clap/wrapper.rs:2287-2289`,
    /// `:1645-1650`), inside its `permit_alloc`, where the persisted fields already allocate.
    ///
    /// Before that check, a Slope saved by 0.1 – 0.3 (an integer list index, `{"i32": 4}`) is
    /// rewritten to the same index as the continuous parameter's float: 0 … 9 → 0, 6 … 96
    /// dB/oct, 10 → Brickwall (96 on a shape without it), out of range clamped to 0 … 10.
    fn filter_state(state: &mut PluginState) {
        for (id, value) in &mut state.params {
            if let ParamValue::I32(index) = *value
                && is_band_slope_id(id)
            {
                *value = ParamValue::F32(index.clamp(0, SLOPE_INDEX_MAX as i32) as f32);
            }
        }
        let defaults = SauceEqParams::default();
        for (id, ptr, _group) in defaults.param_map() {
            // SAFETY: `ptr` points into `defaults`, which lives to the end of this function and
            // is neither moved nor written meanwhile.
            let default = unsafe { serialized_value(ptr) };
            let fits = state
                .params
                .get(&id)
                .is_some_and(|stored| same_kind(stored, &default));
            if !fits {
                state.params.insert(id, default);
            }
        }
        state
            .fields
            .entry(PRESET_FIELD.to_owned())
            .or_insert_with(|| NO_PRESET.to_owned());
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(
            Arc::clone(&self.window),
            self.params.clone(),
            self.notifier.clone(),
            self.analyzer_consumers.clone(),
            self.meter.shared(),
            self.dynamics.shared(),
        )
    }

    /// Creates the EQ and the analyzer rings for this sample rate / block
    /// size and publishes the consumers for the editor. The only place on
    /// the audio side that allocates.
    fn activate(
        &mut self,
        audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        let channels = audio_io_layout
            .main_input_channels
            .or(audio_io_layout.main_output_channels)
            .map_or(1, |c| c.get() as usize);
        let sample_rate = buffer_config.sample_rate;
        self.processor = EqProcessor::new(f64::from(sample_rate), channels.min(MAX_CHANNELS));
        // The editor's meter draws one track per channel; a change wakes
        // an open editor so its next frame has the new count.
        self.meter.set_channels(channels.min(MAX_CHANNELS));
        self.sent = [None; MAX_BANDS];
        // The new processor is static everywhere, every detector on the input: re-send every
        // dynamic slot, every source and Depth.
        self.sent_dyn = [None; MAX_BANDS];
        self.sent_src = [false; MAX_BANDS];
        // The editor's "has a sidechain": the layout's port, not a signal (`DynamicsSlots::sidechain`).
        self.dynamics
            .set_sidechain(!audio_io_layout.aux_input_ports.is_empty());
        self.sync_dynamics();
        self.sent_solo = 0;
        self.sent_drags = 0;
        self.fade_len = ramp_len(BYPASS_FADE_S, sample_rate);
        self.wet = if self.params.bypass.value() {
            0
        } else {
            self.fade_len
        };
        // A new rate re-derives N1 and the shortening; with no audio to ramp
        // from, the Output Level starts settled at its target (review
        // condition 10).
        self.output = OutputRamp::at_rate(self.output_target(), sample_rate);
        // The new processor has no band (T = 1); the wrapper's `reset` that
        // follows evaluates the synced bands if Auto Gain is on and settles
        // the ramp there (review condition C7; nice-plug
        // `clap/wrapper.rs:1852`). Lengths re-derived for the new rate.
        self.auto_gain = AutoGain::new(sample_rate);
        let (taps, consumers) = AnalyzerTaps::new(
            buffer_config.sample_rate,
            buffer_config.max_buffer_size,
            channels,
            self.notifier.clone(),
        );
        self.analyzer_taps = Some(taps);
        // `Err` is a poisoned mutex: the UI thread panicked inside
        // `audio::take_consumers`, whose critical section is a single
        // `Option::take`, so this cannot happen in practice. If it ever
        // does, the consumers are dropped here, the editor never receives
        // them and the analyzer stays blank; audio is unaffected (the taps
        // drop into abandoned rings, which is just a counted drop).
        if let Ok(mut slot) = self.analyzer_consumers.lock() {
            *slot = Some(consumers);
        }
        true
    }

    /// Brings the EQ to rest on the current bands (zero state, no fades),
    /// ends the Bypass fade, settles the Output Level ramp at its target
    /// (review conditions 10, 12) and Auto Gain at its target (the law
    /// evaluated now if the switch is on and a band changed, review condition
    /// C7) and clears the tap counters. May run on the audio thread: no
    /// allocation, no lock (the rings themselves belong to the consumer to
    /// empty); the evaluation is bounded.
    fn reset(&mut self) {
        let bypass = self.params.bypass.value();
        self.sync_bands();
        self.sync_dynamics();
        self.sync_solo();
        self.processor.reset();
        self.wet = if bypass { 0 } else { self.fade_len };
        self.output.settle(self.output_target());
        let auto_gain = self.params.auto_gain.value();
        self.auto_gain.settle(&mut self.processor, auto_gain);
        if let Some(taps) = &mut self.analyzer_taps {
            taps.set_bypass(bypass);
            taps.reset();
        }
    }

    /// The host stopped the audio: every band's live values become `None` at once (the editor
    /// stops drawing moves no block will update). Allocation-free; no lock.
    fn deactivate(&mut self) {
        self.dynamics.publish(|_| None);
    }

    /// Changed bands (scaled by Depth) and solo → EQ → output gain,
    /// phase invert and Auto Gain, the Bypass crossfade around them, pre and
    /// post analyzer taps on either side, then the output meter's peak tap ([`Self::process_channels`]).
    /// While a band is soloed the EQ plays
    /// its listen signal; INFERRED:
    /// output gain, phase invert and Auto Gain apply to it as to
    /// the EQ's output, Bypass still plays the dry input, and the post tap
    /// sees what is played. Parameters are read once per block: nice-plug
    /// splits blocks at parameter changes (`SAMPLE_ACCURATE_AUTOMATION`), and the sidechain with
    /// them: the wrapper fills the aux input over the same `block_start .. block_start + len` as
    /// the main buffer (`BufferManager::create_buffers`), zeros when the host passed none.
    /// The sidechain (the layout's aux input 0; `None` on a layout without one) is the key of
    /// every band whose Sidechain is on, borrowed on the stack ([`key_slices`]).
    /// Nothing here allocates, locks or logs.
    fn process(
        &mut self,
        buffer: &mut Buffer,
        aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let sidechain = aux.inputs.first();
        let (key, count) = sidechain.map_or(([&[][..]; MAX_CHANNELS], 0), |s| {
            key_slices(s.as_slice_immutable(), 0..buffer.samples())
        });
        let key = sidechain.map(|_| key.get(..count).unwrap_or_default());
        self.process_keyed(buffer.as_slice(), key);
        ProcessStatus::Normal
    }
}

impl SauceEq {
    /// `process` on the host block's `channels` (split out so the tests drive it without a
    /// `Buffer`): the parameters read once, the pre tap, `run`, the post tap, then the output
    /// meter's tap on what leaves the plug-in. The meter is not gated by Bypass (the analyzer
    /// taps are): settled Bypass meters the dry input (INFERRED). No sidechain.
    #[cfg(test)]
    fn process_channels(&mut self, channels: &mut [&mut [f32]]) {
        self.process_keyed(channels, None);
    }

    /// [`Self::process_channels`] with the sidechain `key` (`None`: the layout has none) for
    /// the bands whose detector hears it; `key` covers the same frames as `channels`.
    fn process_keyed(&mut self, channels: &mut [&mut [f32]], key: Option<&[&[f32]]>) {
        let bypass = self.params.bypass.value();
        let invert = self.params.phase_invert.value();
        let auto_gain = self.params.auto_gain.value();
        self.sync_bands();
        self.sync_dynamics();
        self.sync_solo();
        if let Some(taps) = &mut self.analyzer_taps {
            // global bypass disables the analyzer, from the
            // block it turns on (gated before the pre tap, not after the fade).
            taps.set_bypass(bypass);
            taps.push_pre(channels);
        }
        self.run(channels, key, bypass, invert, auto_gain);
        self.publish_dynamics(bypass);
        if let Some(taps) = &mut self.analyzer_taps {
            taps.push_post(channels);
        }
        // the block's sample peak per channel, after `run`.
        self.meter.publish(channels);
    }
}

impl ClapPlugin for SauceEq {
    const CLAP_ID: &'static str = "com.opensauce.sauceeq";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Parametric equalizer");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Mono,
        ClapFeature::Equalizer,
    ];
}

impl Vst3Plugin for SauceEq {
    /// 16 ASCII bytes. Never change: hosts
    /// key saved projects on it.
    const VST3_CLASS_ID: [u8; 16] = *b"SauceEqOpenSauce";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Eq];
}

nice_export_clap!(SauceEq);
nice_export_vst3!(SauceEq);

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::BTreeMap;

    use nice_plug::params::InternalParamMut;
    use nice_plug::plugin::ParamValue;
    use sauceeq_dsp::band::Shape;

    #[test]
    fn vst3_class_id_is_16_ascii_bytes() {
        assert!(SauceEq::VST3_CLASS_ID.is_ascii());
        assert_eq!(SauceEq::VST3_CLASS_ID.len(), 16);
    }

    /// A plugin over `SauceEqParams::default()` edited by `edit` (parameters
    /// rebuilt with the wanted value as their default: nice-plug's setters
    /// are `unsafe`).
    fn with_params(edit: impl FnOnce(&mut SauceEqParams)) -> SauceEq {
        let mut params = SauceEqParams::default();
        edit(&mut params);
        SauceEq {
            params: Arc::new(params),
            ..SauceEq::starting_from(None)
        }
    }

    // `sync_dynamics` hands the engine a used slot's dynamics and an unused slot's `None`, even
    // with its Dynamic switch on (an unused slot stays static): slot 1 used and
    // dynamic → the defaults (range −6, threshold −30, Auto, 50 % / 50 %); slot 2 dynamic but
    // unused → `None`; slot 3 used, static → `None`.
    #[test]
    fn sync_dynamics_sends_used_dynamic_slots_only() {
        let mut plugin = with_params(|p| {
            p.bands[0].used = BoolParam::new("u", true);
            p.bands[0].dynamic = BoolParam::new("d", true);
            p.bands[1].dynamic = BoolParam::new("d", true);
            p.bands[2].used = BoolParam::new("u", true);
        });
        plugin.sync_dynamics();
        let defaults = Dynamics {
            range_db: -6.0,
            threshold_db: -30.0,
            auto: true,
            attack_pct: 50.0,
            release_pct: 50.0,
            free: None,
        };
        assert_eq!(plugin.sent_dyn[0], Some(defaults));
        assert_eq!(plugin.sent_dyn[1], None, "unused: static");
        assert!(plugin.sent_dyn[2..].iter().all(Option::is_none));
    }

    // `sync_bands` hands the EQ each used band scaled by
    // Depth and keeps the scaled snapshot in `sent`: at 50 % the +6 dB
    // Bell goes as +3 dB, the Low Cut and the Notch (no gain) exactly as
    // stored (their 6 dB gain field untouched), unused slots stay `None`.
    #[test]
    fn sync_bands_sends_scaled_gain_bands_only() {
        let mut plugin = with_params(|p| {
            let gain_range = p.bands[0].gain.range();
            let shape_range = p.bands[0].shape.range();
            for (slot, shape) in [(0, 0), (1, 2), (2, 5)] {
                let band = &mut p.bands[slot];
                band.used = BoolParam::new("u", true);
                band.gain = FloatParam::new("g", 6.0, gain_range);
                band.shape = IntParam::new("s", shape, shape_range);
            }
            let range = p.gain_scale.range();
            p.gain_scale = FloatParam::new("scale", 0.5, range);
        });
        plugin.sync_bands();
        let stored = |i| plugin.params.band(i);
        assert_eq!(stored(0).shape, Shape::Bell);
        assert_eq!(
            plugin.sent[0],
            Some(BandParams {
                gain_db: 3.0,
                ..stored(0)
            })
        );
        assert_eq!(plugin.sent[1], Some(stored(1)));
        assert_eq!(stored(1).shape, Shape::LowCut);
        assert_eq!(stored(1).gain_db, 6.0);
        assert_eq!(plugin.sent[2], Some(stored(2)));
        assert_eq!(stored(2).shape, Shape::Notch);
        assert!(plugin.sent[3..].iter().all(Option::is_none));
    }

    // (measured
    // lengths) — Bypass N = 2205 / 2400 / 4800 and Output Level M = 6614 /
    // 7199 / 14399 samples at 44.1 / 48 / 96 kHz; ramp lengths at least 1
    // sample; a new instance rests processed at unity; the counter steps
    // saturate at the target. (The invert ramp's lines
    // went with the ramp.)
    #[test]
    fn ramp_lengths_and_steps() {
        assert_eq!(ramp_len(BYPASS_FADE_S, 44_100.0), 2205);
        assert_eq!(ramp_len(BYPASS_FADE_S, 48_000.0), 2400);
        assert_eq!(ramp_len(BYPASS_FADE_S, 96_000.0), 4800);
        assert_eq!(output_ramp_len(44_100.0), 6614);
        assert_eq!(output_ramp_len(48_000.0), 7199);
        assert_eq!(output_ramp_len(96_000.0), 14_399);
        assert_eq!(ramp_len(BYPASS_FADE_S, 0.0), 1);
        assert_eq!(ramp_len(BYPASS_FADE_S, f32::NAN), 1);
        assert_eq!(output_ramp_len(0.0), 1);
        assert_eq!(output_ramp_len(f32::NAN), 1);
        let fresh = SauceEq::starting_from(None);
        assert_eq!((fresh.wet, fresh.fade_len), (2400, 2400));
        assert_eq!(
            fresh.output,
            OutputRamp::new(1.0, 7199, OUTPUT_RAMP_SHORTEN_S * 48_000.0)
        );
        assert_eq!(fresh.output.factor(), 1.0);
        assert_eq!(step_toward(0, 480, 1), 1);
        assert_eq!(step_toward(479, 480, u32::MAX), 480);
        assert_eq!(step_toward(480, 0, 100), 380);
        assert_eq!(step_toward(5, 0, u32::MAX), 0);
        assert_eq!(step_toward(7, 7, 3), 7);
    }

    // (review condition 10) — the Output
    // Level ramp: linear in amplitude over M = 7199 (48 kHz, a step of x = 1:
    // d = 0), k = 0 keeps the old factor, k = 1 carries 1/M of the step,
    // k = M and after exactly the target — 0 dB → silence is exactly 0.0 from
    // k = M and not before; a new target mid-ramp restarts a ramp from the
    // current value (measured); the same target does not restart it.
    // The 8-sample ramps have no shortening (per_unit 0), so their M is 8.
    #[test]
    fn output_ramp_law() {
        let mut ramp = OutputRamp::at_rate(1.0, 48_000.0);
        assert!(ramp.is_settled());
        ramp.retarget(0.0);
        assert!(!ramp.is_settled());
        assert_eq!(ramp.factor(), 1.0, "k = 0 is the old factor");
        ramp.advance(1);
        assert_eq!(ramp.value(), 1.0 - 1.0 / 7199.0);
        ramp.advance(7197);
        assert_eq!(ramp.value(), 1.0 - 7198.0 / 7199.0);
        assert!(ramp.factor() > 0.0, "k = M − 1 still sounds");
        ramp.advance(1);
        assert!(ramp.is_settled());
        assert_eq!(ramp.factor().to_bits(), 0.0f32.to_bits(), "exactly 0.0");
        ramp.advance(u32::MAX);
        assert_eq!((ramp.pos, ramp.factor()), (7199, 0.0));

        // At k = 2 of 8 from 1 → 0.5 (0.875), a new target 2.0 runs a full 8
        // samples from 0.875; settled, the target's f32 comes back bit for bit.
        let mut ramp = OutputRamp::new(1.0, 8, 0.0);
        ramp.retarget(0.5);
        ramp.advance(2);
        assert_eq!(ramp.value(), 0.875);
        ramp.retarget(2.0);
        assert_eq!((ramp.from, ramp.to, ramp.pos), (0.875, 2.0, 0));
        ramp.advance(4);
        assert_eq!(ramp.value(), 0.875 + 1.125 * 0.5);
        ramp.retarget(2.0);
        assert_eq!(ramp.pos, 4, "the same target does not restart");
        ramp.advance(4);
        assert_eq!(ramp.factor(), 2.0);
        let minus_12 = output_gain_factor(-12.0);
        let mut ramp = OutputRamp::new(1.0, 8, 0.0);
        ramp.retarget(minus_12);
        ramp.advance(8);
        assert_eq!(ramp.factor().to_bits(), minus_12.to_bits());
    }

    // (review condition 4) — a target that arrives
    // mid-ramp: the new ramp's length is set by x = |new target − value
    // reached|. Measured: 0 → −12 dB at 96 kHz (14399),
    // then 0 dB 8192 samples later: the second leg takes 14399. INFERRED (x from
    // the value reached, the reading R-4's band glides follow, l.572-577; the
    // one restart measured has d = 0 under every reading): 0 → +12 dB at 96 kHz
    // (14397, l.827), then 0 dB 8192 samples later, from the value reached
    // (2.69625, the note §2) gives 14398; x from the previous target (+12 dB)
    // would give 14397 and from the first `from` (0 dB) 14399. That capture
    // decides it (on the capture list).
    #[test]
    fn ramp_restart_length_from_the_value_reached() {
        let mut ramp = OutputRamp::at_rate(1.0, 96_000.0);
        ramp.retarget(output_gain_factor(-12.0));
        assert_eq!(ramp.len, 14_399, "l.693");
        ramp.advance(8192);
        ramp.retarget(1.0);
        assert_eq!((ramp.pos, ramp.len), (0, 14_399), "l.694, measured");

        let mut ramp = OutputRamp::at_rate(1.0, 96_000.0);
        ramp.retarget(output_gain_factor(12.0));
        assert_eq!(ramp.len, 14_397, "l.827");
        ramp.advance(8192);
        let reached = ramp.value();
        assert!((reached - 2.696_25).abs() < 1e-5, "reached {reached}");
        ramp.retarget(1.0);
        assert_eq!(
            (ramp.pos, ramp.len),
            (0, 14_398),
            "INFERRED: x from the value reached"
        );
    }

    // (review condition 6) — `reset` settles the
    // Output Level ramp with `settle`, which keeps the rate's N1 and
    // shortening: reset in the middle of a shortened ramp (0 → +36 dB at
    // 48 kHz, 7174 samples, l.816), the ramp rests at its target and the next
    // step of x ≤ 1.99 takes N1 = 7199 again (l.688).
    #[test]
    fn ramp_reset_settles_and_keeps_the_rates_lengths() {
        let mut plugin = SauceEq::starting_from(None);
        let rate = plugin.output;
        plugin.output.retarget(output_gain_factor(36.0));
        assert_eq!(plugin.output.len, 7174, "l.816");
        plugin.output.advance(100);
        plugin.reset();
        assert!(plugin.output.is_settled());
        assert_eq!(plugin.output.factor(), 1.0, "at the parameter's 0 dB");
        assert_eq!(
            (plugin.output.n1, plugin.output.per_unit),
            (rate.n1, rate.per_unit)
        );
        plugin.output.retarget(output_gain_factor(-12.0));
        assert_eq!(plugin.output.len, 7199, "l.688");
    }

    // Auto Gain's
    // ramp: linear in amplitude, position k = 0 … N from a retarget (k = 0 the
    // sample at which it arrives) gives from + (to − from)·k/N, exactly `to`
    // at N (480 samples at 48 kHz, the measured 10.000 ms);
    // a new target restarts a full ramp from the current value (INFERRED);
    // the same target or a non-finite one changes nothing. Lengths 441 / 480
    // / 960 at 44.1 / 48 / 96 kHz; R (C5, X = 5.3 ms) 234 / 254 / 509, never
    // below 32.
    #[test]
    fn auto_gain_ramp_and_rate_limit_lengths() {
        assert_eq!(ramp_len(AUTO_GAIN_FADE_S, 44_100.0), 441);
        assert_eq!(ramp_len(AUTO_GAIN_FADE_S, 48_000.0), 480);
        assert_eq!(ramp_len(AUTO_GAIN_FADE_S, 96_000.0), 960);
        assert_eq!(auto_gain_hold_len(44_100.0), 234);
        assert_eq!(auto_gain_hold_len(48_000.0), 254);
        assert_eq!(auto_gain_hold_len(96_000.0), 509);
        assert_eq!(auto_gain_hold_len(4_000.0), 32);
        assert_eq!(auto_gain_hold_len(f32::NAN), 32);
        let fresh = AutoGain::new(48_000.0);
        assert_eq!(fresh.ramp, AutoGainRamp::settled(1.0, 480));
        assert_eq!((fresh.last, fresh.hold, fresh.hold_len), (1.0, 0, 254));
        assert_eq!(fresh.ramp.factor(), 1.0);

        let mut ramp = AutoGainRamp::settled(1.0, 480);
        ramp.retarget(0.5);
        assert!(!ramp.is_settled());
        assert_eq!(ramp.value(), 1.0, "k = 0 is the current value");
        ramp.advance(1);
        assert_eq!(ramp.value(), 1.0 - 0.5 / 480.0);
        ramp.advance(239);
        assert_eq!(ramp.value(), 0.75);
        ramp.advance(239);
        assert_eq!(ramp.value(), 1.0 - 0.5 * 479.0 / 480.0);
        assert!(!ramp.is_settled());
        ramp.advance(1);
        assert!(ramp.is_settled());
        assert_eq!(ramp.value(), 0.5);
        ramp.advance(u32::MAX);
        assert_eq!((ramp.pos, ramp.value()), (480, 0.5));

        // At k = 120 of 1 → 0.5 (0.875) a new target 2.0 runs a full 480
        // samples from 0.875.
        let mut ramp = AutoGainRamp::settled(1.0, 480);
        ramp.retarget(0.5);
        ramp.advance(120);
        assert_eq!(ramp.value(), 0.875);
        ramp.retarget(2.0);
        assert_eq!((ramp.from, ramp.to, ramp.pos), (0.875, 2.0, 0));
        ramp.advance(240);
        assert_eq!(ramp.value(), 0.875 + 1.125 * 0.5);
        ramp.retarget(2.0);
        assert_eq!(ramp.pos, 240, "the same target does not restart");
        ramp.retarget(f64::NAN);
        ramp.retarget(f64::INFINITY);
        assert_eq!((ramp.to, ramp.pos), (2.0, 240));
        ramp.advance(240);
        assert_eq!(ramp.value(), 2.0);
    }

    /// Default parameters with band 1 a used Bell (the default band: Bell
    /// 1 kHz) at `db` dB and Auto Gain `on`.
    fn bell_params(db: f32, on: bool) -> SauceEqParams {
        let mut p = SauceEqParams::default();
        let range = p.bands[0].gain.range();
        p.bands[0].used = BoolParam::new("u", true);
        p.bands[0].gain = FloatParam::new("g", db, range);
        p.auto_gain = BoolParam::new("a", on);
        p
    }

    /// A plugin at 48 kHz over `bell_params(db, on)`, reset.
    fn bell_plugin(db: f32, on: bool) -> SauceEq {
        let mut plugin = SauceEq {
            params: Arc::new(bell_params(db, on)),
            ..SauceEq::starting_from(None)
        };
        plugin.reset();
        plugin
    }

    /// The level (dB re the input, a 20 Hz sine at 0.5) in the 0.1 s from 0.4 s after the start
    /// of a 0.1 s host move of band 0's Slope index 9 → 1 (96 → 6 dB/oct) on a 30 Hz Low Cut at
    /// 48 kHz, through `process`'s order in host buffers of `buffer` samples, one value per
    /// buffer as a host delivers a GUI drag: with `drag` the editor's slope-drag bit is set with
    /// each value but the last, which lands one buffer after the release (the bit already
    /// clear); without it, never (automation).
    fn level_after_a_slope_move(drag: bool, buffer: usize) -> f64 {
        let mut plugin = with_params(|p| {
            let band = &mut p.bands[0];
            band.used = BoolParam::new("u", true);
            // Shape 2 is the Low Cut (`sync_bands_sends_scaled_gain_bands_only`).
            band.shape = IntParam::new("s", 2, band.shape.range());
            // The Frequency's plain value is log2 Hz.
            band.freq = FloatParam::new("f", 30f32.log2(), band.freq.range());
            band.slope = FloatParam::new("sl", 9.0, band.slope.range());
        });
        plugin.reset();
        let band = plugin.params.band(0);
        assert_eq!((band.shape, band.freq_hz), (Shape::LowCut, 30.0));
        let values = 4_800usize.div_ceil(buffer);
        let window = 19_200 + buffer..24_000 + buffer;
        let mut tail = Vec::new();
        for k in 0..30_000usize.div_ceil(buffer) {
            if (1..=values).contains(&k) {
                let index = 9.0 - 8.0 * k as f32 / values as f32;
                let live = drag && k < values;
                plugin
                    .params
                    .slope_drags
                    .store(u32::from(live), Ordering::Relaxed);
                // SAFETY: the pointer is into `plugin.params`, alive; nothing else holds it.
                unsafe {
                    plugin.params.bands[0]
                        .slope
                        ._internal_set_plain_value(index)
                };
            }
            let sine = |n: usize| {
                let t = (k * buffer + n) as f64 / 48_000.0;
                (0.5 * (std::f64::consts::TAU * 20.0 * t).sin()) as f32
            };
            let mut left: Vec<f32> = (0..buffer).map(sine).collect();
            let mut right = left.clone();
            plugin.sync_bands();
            plugin.sync_solo();
            plugin.run(
                &mut [&mut left[..], &mut right[..]],
                None,
                false,
                false,
                false,
            );
            for (n, v) in left.into_iter().enumerate() {
                if window.contains(&(k * buffer + n)) {
                    tail.push(v);
                }
            }
        }
        let rms =
            (tail.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / tail.len() as f64).sqrt();
        20.0 * (rms / (0.5 / 2f64.sqrt())).log10()
    }

    // #40 through the plug-in: with the editor's slope-drag bit set, the processor rate-limits the
    // slope (8 index/s per 100 Hz: at 30 Hz 2.4 index/s), so 0.4 – 0.5 s after the move starts
    // the Low Cut is still near 70 dB/oct and a 20 Hz sine stays far down; the same values as
    // automation have arrived at 6 dB/oct, where 20 Hz is about 5 dB down. One value per 64
    // samples, per 512, per 16 ms (768) and per 1024, the last landing after the release.
    #[test]
    fn a_slope_drag_through_the_plugin_is_rate_limited_and_automation_is_not() {
        for buffer in [64, 512, 768, 1024] {
            let dragged = level_after_a_slope_move(true, buffer);
            let automated = level_after_a_slope_move(false, buffer);
            eprintln!("a value per {buffer}: dragged {dragged:.1} dB, automated {automated:.1} dB");
            assert!(dragged < -35.0, "per {buffer}, dragged: {dragged:.1} dB");
            assert!(
                automated > -10.0,
                "per {buffer}, automated: {automated:.1} dB"
            );
        }
    }

    /// One host block of `len` samples of silence in `process`'s order:
    /// parameters read once, bands and solo synced, then `run`.
    fn block(plugin: &mut SauceEq, len: usize) {
        let (mut left, mut right) = (vec![0.0f32; len], vec![0.0f32; len]);
        let params = &plugin.params;
        let (bypass, invert, on) = (
            params.bypass.value(),
            params.phase_invert.value(),
            params.auto_gain.value(),
        );
        plugin.sync_bands();
        plugin.sync_solo();
        plugin.run(
            &mut [&mut left[..], &mut right[..]],
            None,
            bypass,
            invert,
            on,
        );
    }

    // review condition C5 — two band changes 10 samples
    // apart in split sub-blocks: the first is evaluated at once (the rate
    // limit was quiet), the second waits; the deferred evaluation lands at a
    // pass start at least R and at most R + 64 samples after the first
    // (R = 254 at 48 kHz: here at 266), and restarts the ramp from the current
    // value toward the new target.
    #[test]
    fn auto_gain_two_changes_10_samples_apart_in_split_sub_blocks() {
        let mut plugin = bell_plugin(12.0, true);
        let t12 = plugin.auto_gain.last;
        assert!(t12 < 1.0);
        assert_eq!(plugin.auto_gain.ramp, AutoGainRamp::settled(t12, 480));
        assert_eq!(plugin.auto_gain.hold, 254, "reset evaluated");
        block(&mut plugin, 512);
        assert_eq!(plugin.auto_gain.hold, 0, "quiet");

        plugin.params = Arc::new(bell_params(6.0, true));
        block(&mut plugin, 10);
        let t6 = plugin.auto_gain.last;
        assert!(t12 < t6 && t6 < 1.0);
        let ramp = plugin.auto_gain.ramp;
        assert_eq!((ramp.from, ramp.to, ramp.pos), (t12, t6, 10), "at once");
        assert_eq!(plugin.auto_gain.hold, 244);
        assert!(!plugin.processor.auto_gain_pending());

        plugin.params = Arc::new(bell_params(9.0, true));
        let mut at = 10;
        let before = loop {
            let before = plugin.auto_gain.ramp;
            block(&mut plugin, 64);
            if plugin.auto_gain.ramp.to != t6 {
                break before;
            }
            assert!(plugin.processor.auto_gain_pending(), "held at {at}");
            at += 64;
            assert!(at < 1000, "never landed");
        };
        assert!(
            (254..=254 + 64).contains(&at),
            "landed {at} after the first"
        );
        assert_eq!(at, 266);
        let t9 = plugin.auto_gain.last;
        assert!(t12 < t9 && t9 < t6);
        let ramp = plugin.auto_gain.ramp;
        assert_eq!(
            (ramp.from, ramp.to, ramp.pos),
            (before.value(), t9, 64),
            "a full ramp from the current value"
        );
        assert_eq!(plugin.auto_gain.hold, 254 - 64);
    }

    // review condition C4 — while the switch is off the law
    // is never evaluated: band changes pile up as marks and the target is 1.
    // Switching on evaluates them in that same block (the rate limit quiet).
    // The rate limit and the ramp count in every branch, settled Bypass
    // included, where the law is still evaluated (C4).
    #[test]
    fn auto_gain_off_never_evaluates_and_switching_on_does_at_once() {
        let mut plugin = bell_plugin(12.0, false);
        for db in [3.0, 6.0, 9.0, 12.0] {
            plugin.params = Arc::new(bell_params(db, false));
            block(&mut plugin, 64);
            assert!(plugin.processor.auto_gain_pending(), "marks pile up");
            assert_eq!(plugin.auto_gain.ramp, AutoGainRamp::settled(1.0, 480));
            assert_eq!((plugin.auto_gain.last, plugin.auto_gain.hold), (1.0, 0));
        }
        plugin.params = Arc::new(bell_params(12.0, true));
        block(&mut plugin, 64);
        assert!(!plugin.processor.auto_gain_pending());
        let t12 = plugin.auto_gain.last;
        assert!(t12 < 1.0);
        let ramp = plugin.auto_gain.ramp;
        assert_eq!((ramp.from, ramp.to, ramp.pos), (1.0, t12, 64));
        assert_eq!(plugin.auto_gain.hold, 254 - 64);

        // Settled Bypass (`wet` 0) with the band at +9 dB: held for three
        // blocks while both counters run, evaluated at the fourth.
        let mut bypassed = bell_params(9.0, true);
        bypassed.bypass = BoolParam::new("b", true);
        plugin.params = Arc::new(bypassed);
        plugin.wet = 0;
        for (hold, pos) in [(126, 128), (62, 192), (0, 256)] {
            block(&mut plugin, 64);
            assert_eq!(
                (plugin.auto_gain.hold, plugin.auto_gain.ramp.pos),
                (hold, pos)
            );
            assert_eq!(plugin.auto_gain.last, t12);
            assert!(plugin.processor.auto_gain_pending());
        }
        let before = plugin.auto_gain.ramp;
        block(&mut plugin, 64);
        assert!(!plugin.processor.auto_gain_pending());
        let t9 = plugin.auto_gain.last;
        assert!(t12 < t9 && t9 < 1.0);
        let ramp = plugin.auto_gain.ramp;
        assert_eq!((ramp.from, ramp.to, ramp.pos), (before.value(), t9, 64));
        assert_eq!(plugin.auto_gain.hold, 254 - 64);
    }

    // A 0.1 – 0.3 session stores each Slope as an integer list index, `"band_slope_<n>":
    // {"i32": i}`. Loaded now — the JSON, `filter_state`, the stored value as the host
    // parameter's plain value — the integer becomes the same float index: 4 is 24 dB/oct, 10
    // (what a session that asked for Brickwall holds; 0.2 / 0.3 played it as 96) is Brickwall on
    // a Low Cut and on a High Cut and 96 dB/oct on a Bell; 99 and −3 clamp to 10 and 0. Without
    // the rewrite the kind check would reset every one to 12 dB/oct.
    #[test]
    fn a_saved_integer_slope_loads_as_the_same_index() {
        use nice_plug::params::persist::deserialize_field;
        use nice_plug::prelude::{FloatParam, FloatRange, IntParam, IntRange};
        use sauceeq_dsp::band::Slope;
        let json = r#"{"version": "0.3.0", "params": {
            "band_used_1": {"bool": true}, "band_shape_1": {"i32": 2}, "band_slope_1": {"i32": 10},
            "band_used_2": {"bool": true}, "band_shape_2": {"i32": 4}, "band_slope_2": {"i32": 10},
            "band_used_3": {"bool": true}, "band_shape_3": {"i32": 0}, "band_slope_3": {"i32": 10},
            "band_used_4": {"bool": true}, "band_shape_4": {"i32": 0}, "band_slope_4": {"i32": 4},
            "band_used_5": {"bool": true}, "band_shape_5": {"i32": 2}, "band_slope_5": {"i32": 99},
            "band_used_6": {"bool": true}, "band_shape_6": {"i32": 6}, "band_slope_6": {"i32": -3},
            "band_used_7": {"bool": true}, "band_shape_7": {"i32": 2}, "band_slope_7": {"f32": 7.5}
        }, "fields": {}}"#;
        let mut state: PluginState = deserialize_field(json).expect("a state");
        <SauceEq as Plugin>::filter_state(&mut state);
        let mut params = SauceEqParams::default();
        let stored = [10.0, 10.0, 10.0, 4.0, 10.0, 0.0, 7.5];
        for (i, want) in stored.into_iter().enumerate() {
            let n = i + 1;
            let ParamValue::I32(shape) = state.params[&format!("band_shape_{n}")] else {
                panic!("band {n}: the shape stays an integer");
            };
            let ParamValue::F32(slope) = state.params[&format!("band_slope_{n}")] else {
                panic!("band {n}: the slope is a float");
            };
            assert_eq!(slope, want, "band {n}");
            let band = &mut params.bands[i];
            band.shape = IntParam::new("s", shape, IntRange::Linear { min: 0, max: 9 });
            let range = FloatRange::Linear {
                min: 0.0,
                max: 10.0,
            };
            band.slope = FloatParam::new("l", slope, range);
        }
        // An absent Slope gets the float default (index 2, 12 dB/oct). The rewrite touches the
        // Slope only: the shapes stay integers (the `let … else` above, bands 1 – 7).
        assert!(matches!(state.params["band_slope_8"], ParamValue::F32(v) if v == 2.0));
        let read = |i: usize| (params.band(i).shape, params.band(i).slope);
        assert_eq!(read(0), (Shape::LowCut, Slope::Brickwall));
        assert_eq!(read(1), (Shape::HighCut, Slope::Brickwall));
        assert_eq!(read(2), (Shape::Bell, Slope::DbPerOct(96.0)));
        assert_eq!(read(3), (Shape::Bell, Slope::DbPerOct(24.0)));
        assert_eq!(read(4), (Shape::LowCut, Slope::Brickwall));
        assert_eq!(read(5), (Shape::BandPass, Slope::DbPerOct(0.0)));
        assert_eq!(read(6), (Shape::LowCut, Slope::DbPerOct(60.0)));
    }

    #[test]
    fn band_slope_ids() {
        assert!(is_band_slope_id("band_slope_1") && is_band_slope_id("band_slope_24"));
        for id in [
            "band_slope",
            "band_slope_",
            "band_slope_x",
            "band_shape_1",
            "slope_1",
        ] {
            assert!(!is_band_slope_id(id), "{id}");
        }
    }

    fn state(params: &[(&str, ParamValue)]) -> PluginState {
        PluginState {
            version: String::new(),
            params: params
                .iter()
                .map(|(id, v)| ((*id).to_owned(), v.clone()))
                .collect(),
            fields: BTreeMap::new(),
        }
    }

    // An old-format state (no gain_scale / phase_invert / auto_gain, and no
    // other id but two) gains every absent id at its default — so loading it
    // into a live instance resets them — and stored values stay.
    #[test]
    fn filter_state_fills_absent_params_and_keeps_stored_values() {
        let mut old = state(&[
            ("bypass", ParamValue::Bool(true)),
            ("band_gain_1", ParamValue::F32(4.0)),
        ]);
        <SauceEq as Plugin>::filter_state(&mut old);
        assert_eq!(old.params.len(), 413);
        assert!(matches!(old.params["bypass"], ParamValue::Bool(true)));
        assert!(matches!(old.params["band_gain_2"], ParamValue::F32(v) if v == 0.0));
        assert!(matches!(old.params["gain_scale"], ParamValue::F32(v) if v == 1.0));
        assert!(matches!(
            old.params["phase_invert"],
            ParamValue::Bool(false)
        ));
        assert!(matches!(old.params["auto_gain"], ParamValue::Bool(false)));
        assert!(matches!(old.params["band_gain_1"], ParamValue::F32(v) if v == 4.0));
        // A 0.6 state has no Sidechain: every band's comes in off.
        for n in 1..=24 {
            assert!(
                matches!(
                    old.params[&format!("band_sidechain_{n}")],
                    ParamValue::Bool(false)
                ),
                "band_sidechain_{n}"
            );
        }

        let mut current = state(&[
            ("gain_scale", ParamValue::F32(0.5)),
            ("phase_invert", ParamValue::Bool(true)),
            ("auto_gain", ParamValue::Bool(true)),
        ]);
        <SauceEq as Plugin>::filter_state(&mut current);
        assert_eq!(current.params.len(), 413);
        assert!(matches!(current.params["gain_scale"], ParamValue::F32(v) if v == 0.5));
        assert!(matches!(
            current.params["phase_invert"],
            ParamValue::Bool(true)
        ));
        assert!(matches!(
            current.params["auto_gain"],
            ParamValue::Bool(true)
        ));
    }
}
