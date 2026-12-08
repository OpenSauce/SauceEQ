//! Parameter identities, values and the snapshot of everything the UI mirrors.
//! Plain data; no iced types.
//!
//! Every provisional value carries a comment saying so and,
//! where the value is not known yet, why it is provisional.

use sauceeq_dsp::band::{BandId, BandParams, Dynamics, MAX_BANDS, Shape, Slope};
use sauceeq_dsp::dynamics;

/// One per-band parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BandParam {
    /// The band exists (is shown). A deleted band is `Used = false` plus
    /// `Enabled = false`.
    Used,
    /// Band bypass (off = bypassed).
    Enabled,
    /// Filter shape.
    Shape,
    /// Filter slope.
    Slope,
    /// Frequency in Hz.
    Freq,
    /// Gain in dB.
    Gain,
    /// Q.
    Q,
    /// Solo.
    Solo,
    /// The band is dynamic ([`BandDynamics::on`]).
    Dynamic,
    /// The dynamic threshold follows the signal ([`BandDynamics::auto`]).
    Auto,
    /// Dynamic range in dB ([`BandDynamics::range_db`]).
    Range,
    /// Dynamic threshold in dBFS ([`BandDynamics::threshold_db`]).
    Threshold,
    /// Attack in per cent ([`BandDynamics::attack_pct`]).
    Attack,
    /// Release in per cent ([`BandDynamics::release_pct`]).
    Release,
    /// The detector uses the Free corners ([`BandDynamics::free`]).
    DetFree,
    /// The Free detector's low corner in Hz ([`BandDynamics::low_hz`]).
    DetLow,
    /// The Free detector's high corner in Hz ([`BandDynamics::high_hz`]).
    DetHigh,
    /// The detector hears the sidechain ([`BandDynamics::sidechain`]).
    Sidechain,
}

impl BandParam {
    /// Every band parameter, in emission order.
    pub const ALL: [BandParam; 18] = [
        BandParam::Used,
        BandParam::Enabled,
        BandParam::Shape,
        BandParam::Slope,
        BandParam::Freq,
        BandParam::Gain,
        BandParam::Q,
        BandParam::Solo,
        BandParam::Dynamic,
        BandParam::Auto,
        BandParam::Range,
        BandParam::Threshold,
        BandParam::Attack,
        BandParam::Release,
        BandParam::DetFree,
        BandParam::DetLow,
        BandParam::DetHigh,
        BandParam::Sidechain,
    ];
}

/// One output-section parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OutputParam {
    /// Output gain in dB (`f64::NEG_INFINITY` = −∞).
    Gain,
    /// Depth factor (1.0 = 100 %).
    GainScale,
    /// Auto Gain on/off.
    AutoGain,
    /// Phase invert on/off.
    PhaseInvert,
    /// Global bypass.
    Bypass,
    /// Output meter shown.
    Metering,
}

impl OutputParam {
    /// Every output parameter, in emission order.
    pub const ALL: [OutputParam; 6] = [
        OutputParam::Gain,
        OutputParam::GainScale,
        OutputParam::AutoGain,
        OutputParam::PhaseInvert,
        OutputParam::Bypass,
        OutputParam::Metering,
    ];
}

/// One analyzer setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnalyzerParam {
    /// Pre-EQ spectrum shown.
    Pre,
    /// Post-EQ spectrum shown.
    Post,
    /// [`AnalyzerRange`], as a [`ParamValue::Int`] index.
    Range,
    /// [`AnalyzerResolution`], as a [`ParamValue::Int`] index.
    Resolution,
    /// [`AnalyzerSpeed`], as a [`ParamValue::Int`] index.
    Speed,
    /// Tilt in dB/oct, as a [`ParamValue::Float`].
    Tilt,
    /// Freeze on/off.
    Freeze,
}

impl AnalyzerParam {
    /// Every analyzer parameter, in emission order.
    pub const ALL: [AnalyzerParam; 7] = [
        AnalyzerParam::Pre,
        AnalyzerParam::Post,
        AnalyzerParam::Range,
        AnalyzerParam::Resolution,
        AnalyzerParam::Speed,
        AnalyzerParam::Tilt,
        AnalyzerParam::Freeze,
    ];
}

/// Identity of every value the UI can change through the backend. The UI
/// never handles string ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParamId {
    /// A per-band parameter.
    Band(BandId, BandParam),
    /// An output-section parameter.
    Output(OutputParam),
    /// An analyzer setting.
    Analyzer(AnalyzerParam),
    /// [`DisplayRange`], as a [`ParamValue::Int`] index.
    DisplayRange,
    /// Piano display on/off, as a [`ParamValue::Bool`].
    PianoDisplay,
}

impl ParamId {
    /// Number of distinct ids.
    pub const COUNT: usize =
        MAX_BANDS * BandParam::ALL.len() + OutputParam::ALL.len() + AnalyzerParam::ALL.len() + 2;

    /// Every id in a fixed order: band slots 0..24 (each in
    /// [`BandParam::ALL`] order), then output, analyzer, display range,
    /// piano display.
    pub fn all() -> Vec<ParamId> {
        let mut ids = Vec::with_capacity(Self::COUNT);
        for band in (0..MAX_BANDS).filter_map(|i| BandId::try_from(i).ok()) {
            ids.extend(BandParam::ALL.iter().map(|&p| ParamId::Band(band, p)));
        }
        ids.extend(OutputParam::ALL.iter().map(|&p| ParamId::Output(p)));
        ids.extend(AnalyzerParam::ALL.iter().map(|&p| ParamId::Analyzer(p)));
        ids.push(ParamId::DisplayRange);
        ids.push(ParamId::PianoDisplay);
        ids
    }
}

/// A plain (not normalised) parameter value. Enumerations without their own
/// variant travel as [`ParamValue::Int`] holding their `index()`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParamValue {
    /// On/off.
    Bool(bool),
    /// Hz, dB, Q, scale factor or dB/oct.
    Float(f64),
    /// Filter shape.
    Shape(Shape),
    /// Filter slope.
    Slope(Slope),
    /// Index of an enumeration.
    Int(i32),
}

impl ParamValue {
    /// Identity comparison: like `==`, but floats (and dB/oct slopes) are
    /// compared by bit pattern, so it is reflexive for NaN. `0.0` and `-0.0`
    /// count as different (a harmless extra emission at worst).
    pub fn same_as(self, other: ParamValue) -> bool {
        match (self, other) {
            (ParamValue::Float(a), ParamValue::Float(b)) => a.to_bits() == b.to_bits(),
            (ParamValue::Slope(Slope::DbPerOct(a)), ParamValue::Slope(Slope::DbPerOct(b))) => {
                a.to_bits() == b.to_bits()
            }
            (a, b) => a == b,
        }
    }
}

/// Declares an index-addressable enum with `ALL`, `index()` and `from_index()`.
macro_rules! indexed_enum {
    ($(#[$m:meta])* $name:ident { $($(#[$vm:meta])* $v:ident),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
        pub enum $name { $($(#[$vm])* $v),+ }

        impl $name {
            /// Every value, in menu order.
            pub const ALL: &'static [$name] = &[$($name::$v),+];

            /// Position in [`Self::ALL`].
            pub fn index(self) -> i32 {
                // `ALL` lists every variant once, so `position` always finds it.
                Self::ALL.iter().position(|&v| v == self).map_or(0, |i| i as i32)
            }

            /// Value at `index` in [`Self::ALL`]; `None` out of range.
            pub fn from_index(index: i32) -> Option<Self> {
                usize::try_from(index).ok().and_then(|i| Self::ALL.get(i).copied())
            }
        }
    };
}

indexed_enum! {
    /// Display range of the EQ scale (the ± dB shown at the top of the
    /// yellow scale).
    // (drop-down offers +/−3, 6, 12, 30 dB)
    DisplayRange {
        /// ±3 dB.
        Db3,
        /// ±6 dB.
        Db6,
        /// ±12 dB.
        // INFERRED (12 dB on fresh instances, from the manual's images)
        #[default]
        Db12,
        /// ±30 dB.
        Db30,
    }
}

impl DisplayRange {
    /// Half-range in dB (the value shown on the button).
    pub const fn db(self) -> f64 {
        match self {
            DisplayRange::Db3 => 3.0,
            DisplayRange::Db6 => 6.0,
            DisplayRange::Db12 => 12.0,
            DisplayRange::Db30 => 30.0,
        }
    }
}

indexed_enum! {
    /// A switch of the top bar's Help menu (`crate::menus::help`). `ALL` is
    /// the declaration order (the backends' save and load walk it); the menu's row order is
    /// `menus::help::ORDER`.
    DisplaySwitch {
        /// The display range expands while a dot is dragged past it.
        #[default]
        AutoRange,
        /// The hover's creation previews: the preview curve and the ghost node.
        Previews,
        /// The floating parameter box.
        ParamBox,
        /// The help hints (`app::hints`): off, none shows anywhere.
        Hints,
        /// The frequency readout at the pointer (`graph::draw::readout`): off, none is drawn.
        Readout,
    }
}

/// The Help menu's switches: saved with the project through
/// [`ParamBackend::display_switches`](super::ParamBackend::display_switches), never host
/// parameters, never an undo state.
// Measured (`help-menu-open`): all
// checked in a fresh instance, so all on by default and in a session saved before they
// existed (`Hints` and `Frequency readout` too: on by default).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplaySwitches {
    /// [`DisplaySwitch::AutoRange`].
    pub auto_range: bool,
    /// [`DisplaySwitch::Previews`].
    pub previews: bool,
    /// [`DisplaySwitch::ParamBox`].
    pub param_box: bool,
    /// [`DisplaySwitch::Hints`].
    pub hints: bool,
    /// [`DisplaySwitch::Readout`].
    pub readout: bool,
}

impl Default for DisplaySwitches {
    fn default() -> Self {
        Self {
            auto_range: true,
            previews: true,
            param_box: true,
            hints: true,
            readout: true,
        }
    }
}

impl DisplaySwitches {
    /// Whether `switch` is on.
    #[must_use]
    pub const fn get(self, switch: DisplaySwitch) -> bool {
        match switch {
            DisplaySwitch::AutoRange => self.auto_range,
            DisplaySwitch::Previews => self.previews,
            DisplaySwitch::ParamBox => self.param_box,
            DisplaySwitch::Hints => self.hints,
            DisplaySwitch::Readout => self.readout,
        }
    }

    /// These switches with `switch` set to `on`.
    #[must_use]
    pub const fn with(self, switch: DisplaySwitch, on: bool) -> Self {
        let mut s = self;
        match switch {
            DisplaySwitch::AutoRange => s.auto_range = on,
            DisplaySwitch::Previews => s.previews = on,
            DisplaySwitch::ParamBox => s.param_box = on,
            DisplaySwitch::Hints => s.hints = on,
            DisplaySwitch::Readout => s.readout = on,
        }
        s
    }
}

indexed_enum! {
    /// Analyzer range.
    // (60 / 90 / 120 dB)
    AnalyzerRange {
        /// 60 dB.
        Db60,
        /// 90 dB.
        // (90 dB is the default, per the manual)
        #[default]
        Db90,
        /// 120 dB.
        Db120,
    }
}

indexed_enum! {
    /// Analyzer FFT resolution.
    // (Low 1024 / Medium 2048 / High 4096 / Maximum 8192 points)
    AnalyzerResolution {
        /// 1024 points.
        Low,
        /// 2048 points.
        Medium,
        /// 4096 points.
        // default High, measured: a fresh instance's analyzer panel shows
        // Resolution High (capture session 5, stills §5 l.217). Indices are unchanged (Low 0 …
        // Maximum 3), so a stored "analyzer_resolution" reads as before.
        #[default]
        High,
        /// 8192 points.
        Maximum,
    }
}

impl AnalyzerResolution {
    /// FFT size in points.
    pub const fn points(self) -> usize {
        match self {
            AnalyzerResolution::Low => 1024,
            AnalyzerResolution::Medium => 2048,
            AnalyzerResolution::High => 4096,
            AnalyzerResolution::Maximum => 8192,
        }
    }
}

indexed_enum! {
    /// Analyzer release speed: sets only the release time constant
    /// (`crate::analyzer_view::release_tau_of`).
    // the list Very Slow / Slow / Medium / Fast / Very Fast, default Medium,
    // measured (capture session 5, stills §5 l.218). Menu order = index 0 … 4, stored as the
    // "analyzer_speed" index; a value stored by an earlier three-entry build reads as the entry
    // at that index (unreleased, no migration).
    AnalyzerSpeed {
        /// Very slow release: τ 3.47 s, VERIFIED (clips §2).
        VerySlow,
        /// Slow release: τ 1.74 s, INFERRED (a factor 2 per entry, clips §5 l.244).
        Slow,
        /// Medium release: τ 0.869 s, VERIFIED (clips §1c, §2).
        // Medium is the default (stills §5 l.218).
        #[default]
        Medium,
        /// Fast release: τ 0.43 s, INFERRED (a factor 2 per entry, clips §5 l.245).
        Fast,
        /// Very fast release: τ ≈ 0.22 s (0.213 – 0.225), VERIFIED (clips §2).
        VeryFast,
    }
}

/// Analyzer tilt default in dB/oct (pivot 1 kHz).
// (default 4.5 dB/oct, per the manual)
pub const ANALYZER_TILT_DEFAULT: f64 = 4.5;

/// Analyzer settings.
#[derive(Clone, Debug, PartialEq)]
pub struct AnalyzerSettings {
    /// Pre-EQ spectrum shown.
    pub pre: bool,
    /// Post-EQ spectrum shown.
    pub post: bool,
    /// Range.
    pub range: AnalyzerRange,
    /// FFT resolution.
    pub resolution: AnalyzerResolution,
    /// Release speed.
    pub speed: AnalyzerSpeed,
    /// Tilt in dB/oct.
    pub tilt_db_per_oct: f64,
    /// Freeze.
    pub freeze: bool,
}

impl Default for AnalyzerSettings {
    fn default() -> Self {
        AnalyzerSettings {
            // INFERRED (both on: vid@1:00, img:eq-sketch)
            pre: true,
            post: true,
            range: AnalyzerRange::default(),
            resolution: AnalyzerResolution::default(),
            speed: AnalyzerSpeed::default(),
            tilt_db_per_oct: ANALYZER_TILT_DEFAULT,
            freeze: false,
        }
    }
}

/// Output gain maximum in dB; the minimum is −∞ (`f64::NEG_INFINITY`).
// (−∞ … +36 dB, per the manual)
pub const OUTPUT_GAIN_MAX_DB: f64 = 36.0;

/// Depth minimum (0 %).
// UNVERIFIED — range unknown; 0..=2 provisional
pub const GAIN_SCALE_MIN: f64 = 0.0;

/// Depth maximum (200 %).
// UNVERIFIED — range unknown; 0..=2 provisional
pub const GAIN_SCALE_MAX: f64 = 2.0;

/// Output section.
#[derive(Clone, Debug, PartialEq)]
pub struct OutputState {
    /// Output gain in dB, `f64::NEG_INFINITY ..= OUTPUT_GAIN_MAX_DB`.
    pub gain_db: f64,
    /// Depth factor, `GAIN_SCALE_MIN ..= GAIN_SCALE_MAX` (1.0 = 100 %).
    pub gain_scale: f64,
    /// Auto Gain.
    pub auto_gain: bool,
    /// Phase invert.
    pub phase_invert: bool,
    /// Global bypass.
    pub bypass: bool,
    /// Output meter shown.
    pub metering: bool,
}

impl Default for OutputState {
    fn default() -> Self {
        OutputState {
            // (a fresh output button reads "100%  0.0 dB")
            gain_db: 0.0,
            // (100 %); UNVERIFIED for the range
            gain_scale: 1.0,
            auto_gain: false,
            phase_invert: false,
            bypass: false,
            // UNVERIFIED (C22) — default metering state unknown; on is provisional
            metering: true,
        }
    }
}

/// One of the 24 band slots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandSlot {
    /// The band exists. Unused slots are never shown.
    pub used: bool,
    /// Parameters (kept while unused, ignored).
    pub params: BandParams,
    /// Solo.
    pub solo: bool,
}

impl Default for BandSlot {
    /// An unused slot: default Bell parameters, disabled, not soloed
    /// (a deleted band is `enabled = false` +
    /// `used = false`).
    fn default() -> Self {
        BandSlot {
            used: false,
            params: BandParams {
                enabled: false,
                ..BandParams::default()
            },
            solo: false,
        }
    }
}

/// One band slot's dynamics settings as the host stores them: the switch, then the eight
/// settings, which stay as they are while the switch is off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandDynamics {
    /// The band is dynamic.
    pub on: bool,
    /// The threshold follows the signal instead of `threshold_db`.
    pub auto: bool,
    /// Range in dB, −30 … +30 (negative cuts).
    pub range_db: f64,
    /// Manual threshold in dBFS, −80 … 0.
    pub threshold_db: f64,
    /// Attack in per cent, 0 … 100.
    pub attack_pct: f64,
    /// Release in per cent, 0 … 100.
    pub release_pct: f64,
    /// The detector uses `low_hz` … `high_hz` instead of following the band.
    pub free: bool,
    /// The Free detector's low corner in Hz, 10 … 20000.
    pub low_hz: f64,
    /// The Free detector's high corner in Hz, 10 … 20000.
    pub high_hz: f64,
    /// The detector hears the plug-in's sidechain input instead of its main input.
    pub sidechain: bool,
}

impl Default for BandDynamics {
    /// The host defaults: static, Auto on, range −6 dB, threshold −30 dBFS, attack and
    /// release 50 %, the detector following the band with corners 100 Hz / 10 kHz, on the
    /// main input.
    fn default() -> Self {
        BandDynamics {
            on: false,
            auto: dynamics::AUTO_DEFAULT,
            range_db: dynamics::RANGE_DEFAULT_DB,
            threshold_db: dynamics::THRESHOLD_DEFAULT_DBFS,
            attack_pct: dynamics::TIME_DEFAULT_PCT,
            release_pct: dynamics::TIME_DEFAULT_PCT,
            free: false,
            low_hz: dynamics::CORNER_LOW_DEFAULT_HZ,
            high_hz: dynamics::CORNER_HIGH_DEFAULT_HZ,
            sidechain: false,
        }
    }
}

impl BandDynamics {
    /// Every number brought into its range; NaN becomes the default.
    #[must_use]
    pub fn clamp(self) -> BandDynamics {
        let d = BandDynamics::default();
        let within = |v: f64, min: f64, max: f64, fallback: f64| {
            if v.is_nan() {
                fallback
            } else {
                v.clamp(min, max)
            }
        };
        let time = |v| {
            within(
                v,
                dynamics::TIME_MIN_PCT,
                dynamics::TIME_MAX_PCT,
                d.attack_pct,
            )
        };
        let corner = |v, fallback| {
            within(
                v,
                dynamics::CORNER_MIN_HZ,
                dynamics::CORNER_MAX_HZ,
                fallback,
            )
        };
        BandDynamics {
            range_db: within(
                self.range_db,
                dynamics::RANGE_MIN_DB,
                dynamics::RANGE_MAX_DB,
                d.range_db,
            ),
            threshold_db: within(
                self.threshold_db,
                dynamics::THRESHOLD_MIN_DBFS,
                dynamics::THRESHOLD_MAX_DBFS,
                d.threshold_db,
            ),
            attack_pct: time(self.attack_pct),
            release_pct: time(self.release_pct),
            low_hz: corner(self.low_hz, d.low_hz),
            high_hz: corner(self.high_hz, d.high_hz),
            ..self
        }
    }

    /// The settings the EQ runs with: `None` while the band is static; else the eight,
    /// `free` carrying the corners only with Free on, clamped ([`Dynamics::clamp`]).
    #[must_use]
    pub fn to_dsp(self) -> Option<Dynamics> {
        self.on.then(|| {
            Dynamics {
                range_db: self.range_db,
                threshold_db: self.threshold_db,
                auto: self.auto,
                attack_pct: self.attack_pct,
                release_pct: self.release_pct,
                free: self.free.then_some((self.low_hz, self.high_hz)),
            }
            .clamp()
        })
    }
}

/// Snapshot of every parameter the UI mirrors.
#[derive(Clone, Debug, PartialEq)]
pub struct EqSnapshot {
    /// The 24 band slots, indexed by [`BandId::index`].
    pub bands: [BandSlot; MAX_BANDS],
    /// Each band slot's dynamics, indexed like `bands` (kept while the slot is unused).
    pub dynamics: [BandDynamics; MAX_BANDS],
    /// Output section.
    pub output: OutputState,
    /// Analyzer settings.
    pub analyzer: AnalyzerSettings,
    /// EQ display range.
    pub display_range: DisplayRange,
    /// Piano display shown.
    pub piano: bool,
}

impl Default for EqSnapshot {
    /// A fresh instance: no bands, default output, analyzer and display.
    fn default() -> Self {
        EqSnapshot {
            bands: [BandSlot::default(); MAX_BANDS],
            dynamics: [BandDynamics::default(); MAX_BANDS],
            output: OutputState::default(),
            analyzer: AnalyzerSettings::default(),
            display_range: DisplayRange::default(),
            // UNVERIFIED — fresh-instance piano display state not
            // captured; off is provisional (the manual shows the label strip)
            piano: false,
        }
    }
}

impl EqSnapshot {
    /// The slot of `band`.
    pub fn band(&self, band: BandId) -> &BandSlot {
        &self.bands[band.index()]
    }

    /// The slot of `band`, mutably.
    pub fn band_mut(&mut self, band: BandId) -> &mut BandSlot {
        &mut self.bands[band.index()]
    }

    /// The current value of `p`.
    pub fn get(&self, p: ParamId) -> ParamValue {
        match p {
            ParamId::Band(b, bp) => {
                let slot = self.band(b);
                let d = &self.dynamics[b.index()];
                match bp {
                    BandParam::Used => ParamValue::Bool(slot.used),
                    BandParam::Enabled => ParamValue::Bool(slot.params.enabled),
                    BandParam::Shape => ParamValue::Shape(slot.params.shape),
                    BandParam::Slope => ParamValue::Slope(slot.params.slope),
                    BandParam::Freq => ParamValue::Float(slot.params.freq_hz),
                    BandParam::Gain => ParamValue::Float(slot.params.gain_db),
                    BandParam::Q => ParamValue::Float(slot.params.q),
                    BandParam::Solo => ParamValue::Bool(slot.solo),
                    BandParam::Dynamic => ParamValue::Bool(d.on),
                    BandParam::Auto => ParamValue::Bool(d.auto),
                    BandParam::Range => ParamValue::Float(d.range_db),
                    BandParam::Threshold => ParamValue::Float(d.threshold_db),
                    BandParam::Attack => ParamValue::Float(d.attack_pct),
                    BandParam::Release => ParamValue::Float(d.release_pct),
                    BandParam::DetFree => ParamValue::Bool(d.free),
                    BandParam::DetLow => ParamValue::Float(d.low_hz),
                    BandParam::DetHigh => ParamValue::Float(d.high_hz),
                    BandParam::Sidechain => ParamValue::Bool(d.sidechain),
                }
            }
            ParamId::Output(op) => {
                let o = &self.output;
                match op {
                    OutputParam::Gain => ParamValue::Float(o.gain_db),
                    OutputParam::GainScale => ParamValue::Float(o.gain_scale),
                    OutputParam::AutoGain => ParamValue::Bool(o.auto_gain),
                    OutputParam::PhaseInvert => ParamValue::Bool(o.phase_invert),
                    OutputParam::Bypass => ParamValue::Bool(o.bypass),
                    OutputParam::Metering => ParamValue::Bool(o.metering),
                }
            }
            ParamId::Analyzer(ap) => {
                let a = &self.analyzer;
                match ap {
                    AnalyzerParam::Pre => ParamValue::Bool(a.pre),
                    AnalyzerParam::Post => ParamValue::Bool(a.post),
                    AnalyzerParam::Range => ParamValue::Int(a.range.index()),
                    AnalyzerParam::Resolution => ParamValue::Int(a.resolution.index()),
                    AnalyzerParam::Speed => ParamValue::Int(a.speed.index()),
                    AnalyzerParam::Tilt => ParamValue::Float(a.tilt_db_per_oct),
                    AnalyzerParam::Freeze => ParamValue::Bool(a.freeze),
                }
            }
            ParamId::DisplayRange => ParamValue::Int(self.display_range.index()),
            ParamId::PianoDisplay => ParamValue::Bool(self.piano),
        }
    }

    /// Stores `v` into `p`. Returns `false` (and changes nothing) when the
    /// value has the wrong type for `p`, is an out-of-range enum index, or is
    /// a non-finite number (NaN, ±∞; the one exception is `f64::NEG_INFINITY`
    /// for [`OutputParam::Gain`], which is −∞ dB). Finite
    /// numbers are stored as given: range policy belongs to the caller (the
    /// plugin backend clamps through `sauceeq_dsp::units`).
    ///
    /// Rejecting NaN keeps every snapshot reachable through `set` reflexive
    /// under `==`, so [`EqSnapshot::diff`] converges.
    pub fn set(&mut self, p: ParamId, v: ParamValue) -> bool {
        use ParamValue as V;
        let number_ok = match v {
            V::Float(x) => {
                x.is_finite() || (p == ParamId::Output(OutputParam::Gain) && x == f64::NEG_INFINITY)
            }
            V::Slope(Slope::DbPerOct(s)) => s.is_finite(),
            V::Bool(_) | V::Shape(_) | V::Slope(Slope::Brickwall) | V::Int(_) => true,
        };
        if !number_ok {
            return false;
        }
        match p {
            ParamId::Band(b, bp) => {
                let slot = &mut self.bands[b.index()];
                let d = &mut self.dynamics[b.index()];
                match (bp, v) {
                    (BandParam::Used, V::Bool(x)) => slot.used = x,
                    (BandParam::Enabled, V::Bool(x)) => slot.params.enabled = x,
                    (BandParam::Shape, V::Shape(x)) => slot.params.shape = x,
                    (BandParam::Slope, V::Slope(x)) => slot.params.slope = x,
                    (BandParam::Freq, V::Float(x)) => slot.params.freq_hz = x,
                    (BandParam::Gain, V::Float(x)) => slot.params.gain_db = x,
                    (BandParam::Q, V::Float(x)) => slot.params.q = x,
                    (BandParam::Solo, V::Bool(x)) => slot.solo = x,
                    (BandParam::Dynamic, V::Bool(x)) => d.on = x,
                    (BandParam::Auto, V::Bool(x)) => d.auto = x,
                    (BandParam::Range, V::Float(x)) => d.range_db = x,
                    (BandParam::Threshold, V::Float(x)) => d.threshold_db = x,
                    (BandParam::Attack, V::Float(x)) => d.attack_pct = x,
                    (BandParam::Release, V::Float(x)) => d.release_pct = x,
                    (BandParam::DetFree, V::Bool(x)) => d.free = x,
                    (BandParam::DetLow, V::Float(x)) => d.low_hz = x,
                    (BandParam::DetHigh, V::Float(x)) => d.high_hz = x,
                    (BandParam::Sidechain, V::Bool(x)) => d.sidechain = x,
                    _ => return false,
                }
            }
            ParamId::Output(op) => {
                let o = &mut self.output;
                match (op, v) {
                    (OutputParam::Gain, V::Float(x)) => o.gain_db = x,
                    (OutputParam::GainScale, V::Float(x)) => o.gain_scale = x,
                    (OutputParam::AutoGain, V::Bool(x)) => o.auto_gain = x,
                    (OutputParam::PhaseInvert, V::Bool(x)) => o.phase_invert = x,
                    (OutputParam::Bypass, V::Bool(x)) => o.bypass = x,
                    (OutputParam::Metering, V::Bool(x)) => o.metering = x,
                    _ => return false,
                }
            }
            ParamId::Analyzer(ap) => {
                let a = &mut self.analyzer;
                match (ap, v) {
                    (AnalyzerParam::Pre, V::Bool(x)) => a.pre = x,
                    (AnalyzerParam::Post, V::Bool(x)) => a.post = x,
                    (AnalyzerParam::Range, V::Int(i)) => match AnalyzerRange::from_index(i) {
                        Some(x) => a.range = x,
                        None => return false,
                    },
                    (AnalyzerParam::Resolution, V::Int(i)) => {
                        match AnalyzerResolution::from_index(i) {
                            Some(x) => a.resolution = x,
                            None => return false,
                        }
                    }
                    (AnalyzerParam::Speed, V::Int(i)) => match AnalyzerSpeed::from_index(i) {
                        Some(x) => a.speed = x,
                        None => return false,
                    },
                    (AnalyzerParam::Tilt, V::Float(x)) => a.tilt_db_per_oct = x,
                    (AnalyzerParam::Freeze, V::Bool(x)) => a.freeze = x,
                    _ => return false,
                }
            }
            ParamId::DisplayRange => match v {
                V::Int(i) => match DisplayRange::from_index(i) {
                    Some(x) => self.display_range = x,
                    None => return false,
                },
                _ => return false,
            },
            ParamId::PianoDisplay => match v {
                V::Bool(x) => self.piano = x,
                _ => return false,
            },
        }
        true
    }

    /// Every id whose value differs between `self` and `other`, in
    /// [`ParamId::all`] order. Values are compared with
    /// [`ParamValue::same_as`] (floats by bit pattern), so a NaN written into
    /// a field directly still compares equal to itself and never makes
    /// `apply_snapshot_through` re-emit forever.
    pub fn diff(&self, other: &EqSnapshot) -> Vec<ParamId> {
        ParamId::all()
            .into_iter()
            .filter(|&p| !self.get(p).same_as(other.get(p)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(i: u8) -> BandId {
        BandId::new(i).expect("band id")
    }

    #[test]
    fn all_ids_are_unique_and_counted() {
        let ids = ParamId::all();
        // 24 bands × 18 + 6 output + 7 analyzer + display range + piano.
        assert_eq!(ParamId::COUNT, 447);
        assert_eq!(ids.len(), ParamId::COUNT);
        let set: std::collections::HashSet<_> = ids.iter().collect();
        assert_eq!(set.len(), ids.len());
        assert_eq!(ids.first(), Some(&ParamId::Band(b(0), BandParam::Used)));
        assert_eq!(ids[17], ParamId::Band(b(0), BandParam::Sidechain));
        assert_eq!(ids[18], ParamId::Band(b(1), BandParam::Used));
        assert_eq!(ids[7], ParamId::Band(b(0), BandParam::Solo));
        assert_eq!(ids[430], ParamId::Band(b(23), BandParam::DetHigh));
        assert_eq!(ids[431], ParamId::Band(b(23), BandParam::Sidechain));
        assert_eq!(ids[421], ParamId::Band(b(23), BandParam::Solo));
        assert_eq!(ids[432], ParamId::Output(OutputParam::Gain));
        assert_eq!(ids[438], ParamId::Analyzer(AnalyzerParam::Pre));
        assert_eq!(ids[445], ParamId::DisplayRange);
        assert_eq!(ids.last(), Some(&ParamId::PianoDisplay));
    }

    #[test]
    fn set_rejects_non_finite_numbers() {
        let mut s = EqSnapshot::default();
        let freq = ParamId::Band(b(0), BandParam::Freq);
        let slope = ParamId::Band(b(0), BandParam::Slope);
        let out_gain = ParamId::Output(OutputParam::Gain);
        let tilt = ParamId::Analyzer(AnalyzerParam::Tilt);
        for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(!s.set(freq, ParamValue::Float(x)), "freq {x}");
            assert!(!s.set(tilt, ParamValue::Float(x)), "tilt {x}");
            assert!(
                !s.set(
                    ParamId::Output(OutputParam::GainScale),
                    ParamValue::Float(x)
                ),
                "depth {x}"
            );
        }
        for x in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                !s.set(slope, ParamValue::Slope(Slope::DbPerOct(x))),
                "slope {x}"
            );
        }
        assert!(!s.set(out_gain, ParamValue::Float(f64::NAN)));
        assert!(!s.set(out_gain, ParamValue::Float(f64::INFINITY)));
        assert_eq!(s, EqSnapshot::default(), "rejected values change nothing");
        // Output gain −∞ is legal.
        assert!(s.set(out_gain, ParamValue::Float(f64::NEG_INFINITY)));
        assert_eq!(s.output.gain_db, f64::NEG_INFINITY);
        assert!(s.set(slope, ParamValue::Slope(Slope::Brickwall)));
        assert_eq!(
            s,
            s.clone(),
            "every snapshot reachable through set is reflexive"
        );
    }

    #[test]
    fn diff_compares_floats_by_bits() {
        // NaN written directly into a field (bypassing `set`).
        let mut a = EqSnapshot::default();
        a.band_mut(b(0)).params.q = f64::NAN;
        a.band_mut(b(1)).params.slope = Slope::DbPerOct(f32::NAN);
        let c = a.clone();
        assert!(a.diff(&c).is_empty(), "NaN equals itself in diff");
        assert!(ParamValue::Float(f64::NAN).same_as(ParamValue::Float(f64::NAN)));
        assert!(!ParamValue::Float(1.0).same_as(ParamValue::Float(2.0)));
        assert!(!ParamValue::Float(1.0).same_as(ParamValue::Int(1)));
        assert!(ParamValue::Slope(Slope::Brickwall).same_as(ParamValue::Slope(Slope::Brickwall)));
        // NaN versus a number is still a difference.
        let d = EqSnapshot::default();
        assert_eq!(
            a.diff(&d),
            vec![
                ParamId::Band(b(0), BandParam::Q),
                ParamId::Band(b(1), BandParam::Slope)
            ]
        );
    }

    #[test]
    fn get_set_round_trip_for_every_id() {
        let mut s = EqSnapshot::default();
        for p in ParamId::all() {
            let v = s.get(p);
            assert!(s.set(p, v), "{p:?} rejects its own value");
            assert_eq!(s.get(p), v);
        }
        assert_eq!(s, EqSnapshot::default());
    }

    #[test]
    fn set_rejects_wrong_type_and_bad_index() {
        let mut s = EqSnapshot::default();
        assert!(!s.set(ParamId::Band(b(0), BandParam::Freq), ParamValue::Bool(true)));
        assert!(!s.set(ParamId::DisplayRange, ParamValue::Int(4)));
        assert!(!s.set(ParamId::DisplayRange, ParamValue::Int(-1)));
        assert!(!s.set(ParamId::DisplayRange, ParamValue::Bool(true)));
        for (p, len) in [
            (AnalyzerParam::Range, 3),
            (AnalyzerParam::Resolution, 4),
            (AnalyzerParam::Speed, 5),
        ] {
            let id = ParamId::Analyzer(p);
            assert!(!s.set(id, ParamValue::Int(len)), "{p:?} index {len}");
            assert!(!s.set(id, ParamValue::Int(-1)), "{p:?} index -1");
            assert!(!s.set(id, ParamValue::Int(i32::MIN)), "{p:?} index MIN");
            assert!(!s.set(id, ParamValue::Float(0.0)), "{p:?} wrong type");
        }
        assert_eq!(s, EqSnapshot::default());
        assert!(s.set(
            ParamId::Analyzer(AnalyzerParam::Resolution),
            ParamValue::Int(3)
        ));
        assert_eq!(s.analyzer.resolution, AnalyzerResolution::Maximum);
        assert!(s.set(ParamId::Analyzer(AnalyzerParam::Speed), ParamValue::Int(0)));
        assert_eq!(s.analyzer.speed, AnalyzerSpeed::VerySlow);
        s = EqSnapshot::default();
        assert!(s.set(ParamId::DisplayRange, ParamValue::Int(3)));
        assert_eq!(s.display_range, DisplayRange::Db30);
    }

    #[test]
    fn defaults_follow_the_reference() {
        let s = EqSnapshot::default();
        assert!(
            s.bands
                .iter()
                .all(|slot| !slot.used && !slot.params.enabled)
        );
        assert_eq!(s.display_range, DisplayRange::Db12); // INFERRED
        assert_eq!(s.analyzer.range, AnalyzerRange::Db90);
        assert_eq!(s.analyzer.tilt_db_per_oct, 4.5);
        assert!(s.analyzer.pre && s.analyzer.post); // INFERRED
        assert_eq!(s.output.gain_db, 0.0); // "0.0 dB"
        assert_eq!(s.output.gain_scale, 1.0); // "100%"
        assert_eq!(DisplayRange::Db3.db(), 3.0);
        assert_eq!(AnalyzerResolution::Maximum.points(), 8192);
        assert_eq!(
            DisplayRange::from_index(DisplayRange::Db6.index()),
            Some(DisplayRange::Db6)
        );
    }

    /// A fresh instance analyses at Resolution High
    /// (measured); the indices are unchanged, so a stored index 1 is
    /// still Medium.
    #[test]
    fn default_analyzer_resolution_is_high() {
        assert_eq!(AnalyzerResolution::default(), AnalyzerResolution::High);
        assert_eq!(
            EqSnapshot::default().analyzer.resolution,
            AnalyzerResolution::High
        );
        assert_eq!(AnalyzerResolution::default().points(), 4096);
        assert_eq!(
            AnalyzerResolution::ALL,
            [
                AnalyzerResolution::Low,
                AnalyzerResolution::Medium,
                AnalyzerResolution::High,
                AnalyzerResolution::Maximum,
            ]
        );
        assert_eq!(
            AnalyzerResolution::from_index(1),
            Some(AnalyzerResolution::Medium)
        );
        assert_eq!(AnalyzerResolution::High.index(), 2);
    }

    /// The stored Speed is the index into the five-entry
    /// list (key "analyzer_speed", no migration): each entry survives `index` →
    /// `from_index` and a snapshot `set`; index 5 and −1 are rejected and the value stays.
    #[test]
    fn stored_speed_index_round_trips_without_migration() {
        let entries = [
            (AnalyzerSpeed::VerySlow, 0),
            (AnalyzerSpeed::Slow, 1),
            (AnalyzerSpeed::Medium, 2),
            (AnalyzerSpeed::Fast, 3),
            (AnalyzerSpeed::VeryFast, 4),
        ];
        let id = ParamId::Analyzer(AnalyzerParam::Speed);
        for (speed, index) in entries {
            assert_eq!(speed.index(), index, "{speed:?}");
            assert_eq!(AnalyzerSpeed::from_index(speed.index()), Some(speed));
            let mut s = EqSnapshot::default();
            assert!(s.set(id, ParamValue::Int(index)), "{speed:?}");
            assert_eq!(s.analyzer.speed, speed);
            assert!(s.get(id).same_as(ParamValue::Int(index)));
        }
        for bad in [5, -1] {
            assert_eq!(AnalyzerSpeed::from_index(bad), None, "index {bad}");
            let mut s = EqSnapshot::default();
            assert!(!s.set(id, ParamValue::Int(bad)), "index {bad}");
            assert_eq!(s.analyzer.speed, AnalyzerSpeed::Medium, "the default stays");
        }
    }

    #[test]
    fn output_gain_negative_infinity_compares_equal() {
        let mut a = EqSnapshot::default();
        a.output.gain_db = f64::NEG_INFINITY;
        let b = a.clone();
        assert_eq!(a, b);
        assert!(a.diff(&b).is_empty());
    }

    #[test]
    fn diff_lists_changed_ids_in_order() {
        let a = EqSnapshot::default();
        let mut c = a.clone();
        c.piano = true;
        c.band_mut(b(3)).params.gain_db = 4.0;
        assert_eq!(
            a.diff(&c),
            vec![ParamId::Band(b(3), BandParam::Gain), ParamId::PianoDisplay]
        );
    }

    /// The nine dynamics ids and Sidechain of band 3 with a non-default value each.
    const DYN_WRITES: [(BandParam, ParamValue); 10] = [
        (BandParam::Dynamic, ParamValue::Bool(true)),
        (BandParam::Auto, ParamValue::Bool(false)),
        (BandParam::Range, ParamValue::Float(9.0)),
        (BandParam::Threshold, ParamValue::Float(-50.0)),
        (BandParam::Attack, ParamValue::Float(10.0)),
        (BandParam::Release, ParamValue::Float(90.0)),
        (BandParam::DetFree, ParamValue::Bool(true)),
        (BandParam::DetLow, ParamValue::Float(300.0)),
        (BandParam::DetHigh, ParamValue::Float(3000.0)),
        (BandParam::Sidechain, ParamValue::Bool(true)),
    ];

    // Each dynamics id stores into its own field of band 3's `dynamics` entry and reads back;
    // nothing else changes (the slot and every other band stay).
    #[test]
    fn dynamics_ids_get_and_set_their_fields() {
        let mut s = EqSnapshot::default();
        for (bp, v) in DYN_WRITES {
            let p = ParamId::Band(b(3), bp);
            assert!(s.set(p, v), "{bp:?}");
            assert_eq!(s.get(p), v, "{bp:?}");
        }
        let want = BandDynamics {
            on: true,
            auto: false,
            range_db: 9.0,
            threshold_db: -50.0,
            attack_pct: 10.0,
            release_pct: 90.0,
            free: true,
            low_hz: 300.0,
            high_hz: 3000.0,
            sidechain: true,
        };
        assert_eq!(s.dynamics[3], want);
        let mut rest = s.clone();
        rest.dynamics[3] = BandDynamics::default();
        assert_eq!(rest, EqSnapshot::default());
        let changed: Vec<ParamId> = EqSnapshot::default().diff(&s);
        let named: Vec<ParamId> = DYN_WRITES
            .iter()
            .map(|&(bp, _)| ParamId::Band(b(3), bp))
            .collect();
        assert_eq!(changed, named);
    }

    // `set` rejects NaN / ±∞ for the six dynamics numbers and a Float for a switch (and a
    // Bool for a number), changing nothing.
    #[test]
    fn dynamics_set_rejects_non_finite_and_wrong_types() {
        let mut s = EqSnapshot::default();
        let floats = [
            BandParam::Range,
            BandParam::Threshold,
            BandParam::Attack,
            BandParam::Release,
            BandParam::DetLow,
            BandParam::DetHigh,
        ];
        for bp in floats {
            let p = ParamId::Band(b(0), bp);
            for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                assert!(!s.set(p, ParamValue::Float(x)), "{bp:?} {x}");
            }
            assert!(!s.set(p, ParamValue::Bool(true)), "{bp:?} Bool");
        }
        for bp in [
            BandParam::Dynamic,
            BandParam::Auto,
            BandParam::DetFree,
            BandParam::Sidechain,
        ] {
            let p = ParamId::Band(b(0), bp);
            assert!(!s.set(p, ParamValue::Float(1.0)), "{bp:?} Float");
            assert!(!s.set(p, ParamValue::Int(1)), "{bp:?} Int");
        }
        assert_eq!(s, EqSnapshot::default());
    }

    // The host defaults (Auto on), literally.
    #[test]
    fn band_dynamics_default_literals() {
        let d = BandDynamics::default();
        assert_eq!(
            d,
            BandDynamics {
                on: false,
                auto: true,
                range_db: -6.0,
                threshold_db: -30.0,
                attack_pct: 50.0,
                release_pct: 50.0,
                free: false,
                low_hz: 100.0,
                high_hz: 10_000.0,
                sidechain: false,
            }
        );
        assert!(
            EqSnapshot::default()
                .dynamics
                .iter()
                .all(|&x| x == BandDynamics::default())
        );
    }

    // `to_dsp`: `None` while off; on, the settings with `free` carrying the corners only with
    // Free on.
    #[test]
    fn band_dynamics_to_dsp() {
        let off = BandDynamics {
            free: true,
            range_db: 9.0,
            ..BandDynamics::default()
        };
        assert_eq!(off.to_dsp(), None);
        let on = BandDynamics { on: true, ..off };
        assert_eq!(
            on.to_dsp(),
            Some(Dynamics {
                range_db: 9.0,
                threshold_db: -30.0,
                auto: true,
                attack_pct: 50.0,
                release_pct: 50.0,
                free: Some((100.0, 10_000.0)),
            })
        );
        let follow = BandDynamics { free: false, ..on };
        assert_eq!(follow.to_dsp().map(|d| d.free), Some(None));
        let wild = BandDynamics {
            on: true,
            range_db: 99.0,
            ..BandDynamics::default()
        };
        assert_eq!(wild.to_dsp().map(|d| d.range_db), Some(30.0));
    }

    // `clamp`: every number into its range, NaN to the default; switches untouched.
    #[test]
    fn band_dynamics_clamp() {
        let wild = BandDynamics {
            on: true,
            auto: false,
            range_db: -40.0,
            threshold_db: 5.0,
            attack_pct: -1.0,
            release_pct: 150.0,
            free: true,
            low_hz: 5.0,
            high_hz: 30_000.0,
            sidechain: true,
        };
        assert_eq!(
            wild.clamp(),
            BandDynamics {
                on: true,
                auto: false,
                range_db: -30.0,
                threshold_db: 0.0,
                attack_pct: 0.0,
                release_pct: 100.0,
                free: true,
                low_hz: 10.0,
                high_hz: 20_000.0,
                sidechain: true,
            }
        );
        let nan = BandDynamics {
            range_db: f64::NAN,
            threshold_db: f64::NAN,
            attack_pct: f64::NAN,
            release_pct: f64::NAN,
            low_hz: f64::NAN,
            high_hz: f64::NAN,
            ..BandDynamics::default()
        };
        assert_eq!(nan.clamp(), BandDynamics::default());
        let up = BandDynamics {
            range_db: 31.0,
            threshold_db: -81.0,
            ..BandDynamics::default()
        }
        .clamp();
        assert_eq!((up.range_db, up.threshold_db), (30.0, -80.0));
    }
}
