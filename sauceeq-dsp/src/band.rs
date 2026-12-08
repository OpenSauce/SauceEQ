//! Band data: shape, slope, per-band parameters and band identity.
//! Plain `Copy` data plus the per-shape rules
//! of the band model. No DSP.

use crate::dynamics;
use crate::units::{freq, gain, q};

/// Maximum number of bands.
// "Up to 24 bands".
pub const MAX_BANDS: usize = 24;

/// Steepest numeric slope in dB/oct (Brickwall is beyond it).
// From 0 dB/oct to 96 dB/oct.
pub const SLOPE_MAX: f32 = 96.0;

/// Index of a band, `0..MAX_BANDS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BandId(u8);

impl BandId {
    /// `Some` for `0..MAX_BANDS`, `None` otherwise.
    pub const fn new(index: u8) -> Option<BandId> {
        if (index as usize) < MAX_BANDS {
            Some(BandId(index))
        } else {
            None
        }
    }

    /// The raw index.
    pub const fn get(self) -> u8 {
        self.0
    }

    /// The index as `usize` for slice access.
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// Error from `BandId::try_from(usize)`: the index was not below
/// [`MAX_BANDS`]. Carries the rejected index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BandIdOutOfRange(pub usize);

impl TryFrom<usize> for BandId {
    type Error = BandIdOutOfRange;

    fn try_from(index: usize) -> Result<Self, Self::Error> {
        u8::try_from(index)
            .ok()
            .and_then(BandId::new)
            .ok_or(BandIdOutOfRange(index))
    }
}

/// Filter shape, in the shape menu's order.
// Bell, Low Shelf, Low Cut,
// High Shelf, High Cut, Notch, Band Pass, Tilt Shelf, Even Tilt, All Pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Shape {
    Bell,
    LowShelf,
    LowCut,
    HighShelf,
    HighCut,
    Notch,
    BandPass,
    TiltShelf,
    FlatTilt,
    AllPass,
}

/// Direction for stepping through the fixed slope list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SlopeStep {
    /// Towards 96 dB/oct.
    Steeper,
    /// Towards the shape's minimum slope.
    Shallower,
}

/// Filter slope: any fractional dB/oct in 0..=96, or Brickwall (Low Cut and High Cut only:
/// [`Shape::allows_brickwall`]).
///
/// The derived `PartialEq` compares the raw `f32`, so it is not reflexive for
/// NaN and treats 6.0 and 6.04 as different. Equality is only meaningful for
/// values brought into range by [`Shape::clamp_slope`]; compare
/// [`Slope::quantised`] values when the question is "do these display / behave
/// the same".
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slope {
    /// Slope in dB per octave.
    DbPerOct(f32),
    /// Brickwall: the cuts' steepest setting, the elliptic cut of `filter::brickwall`; every
    /// other shape clamps it to 96 dB/oct ([`Shape::clamp_slope`]).
    Brickwall,
}

// Fixed slope lists, steepest first (the slope-menu order).
// Low Cut and High Cut list: Brickwall, 96, 72, 48, 36, 30, 24, 18, 12, 6, 0 dB/oct; other
// shapes = the same list without Brickwall, filtered by the shape's minimum.
const FIXED_CUT: [Slope; 11] = [
    Slope::Brickwall,
    Slope::DbPerOct(96.0),
    Slope::DbPerOct(72.0),
    Slope::DbPerOct(48.0),
    Slope::DbPerOct(36.0),
    Slope::DbPerOct(30.0),
    Slope::DbPerOct(24.0),
    Slope::DbPerOct(18.0),
    Slope::DbPerOct(12.0),
    Slope::DbPerOct(6.0),
    Slope::DbPerOct(0.0),
];
// Cut points into FIXED_CUT: 0 = Brickwall (dropped for every non-cut list), 1..=8 = 96…12
// dB/oct, 9 = 6 dB/oct, 10 = 0 dB/oct.
// Band Pass: min 0, [1..] (96…0).
const FIXED_MIN_0: &[Slope] = FIXED_CUT.split_at(1).1;
// Shelves, tilts, All Pass: min 6, [1..10] (96…6).
const FIXED_MIN_6: &[Slope] = FIXED_CUT.split_at(1).1.split_at(9).0;
// Bell, Notch: min 12, [1..9] (96…12).
const FIXED_MIN_12: &[Slope] = FIXED_CUT.split_at(1).1.split_at(8).0;

impl Shape {
    /// All ten shapes in the shape menu's order.
    pub const ALL: [Shape; 10] = [
        Shape::Bell,
        Shape::LowShelf,
        Shape::LowCut,
        Shape::HighShelf,
        Shape::HighCut,
        Shape::Notch,
        Shape::BandPass,
        Shape::TiltShelf,
        Shape::FlatTilt,
        Shape::AllPass,
    ];

    /// Shape at a position in [`Shape::ALL`].
    pub const fn from_index(index: u8) -> Option<Shape> {
        if (index as usize) < Shape::ALL.len() {
            Some(Shape::ALL[index as usize])
        } else {
            None
        }
    }

    /// Position in [`Shape::ALL`].
    pub const fn index(self) -> u8 {
        self as u8
    }

    /// Display name as listed in the shape menu.
    pub const fn name(self) -> &'static str {
        match self {
            Shape::Bell => "Bell",
            Shape::LowShelf => "Low Shelf",
            Shape::LowCut => "Low Cut",
            Shape::HighShelf => "High Shelf",
            Shape::HighCut => "High Cut",
            Shape::Notch => "Notch",
            Shape::BandPass => "Band Pass",
            Shape::TiltShelf => "Tilt Shelf",
            Shape::FlatTilt => "Even Tilt",
            Shape::AllPass => "All Pass",
        }
    }

    /// Minimum slope in dB/oct.
    // Bell and Notch 12; Low
    // Cut, High Cut, Band Pass 0; all others 6.
    pub const fn min_slope(self) -> f32 {
        match self {
            Shape::Bell | Shape::Notch => 12.0,
            Shape::LowCut | Shape::HighCut | Shape::BandPass => 0.0,
            Shape::LowShelf
            | Shape::HighShelf
            | Shape::TiltShelf
            | Shape::FlatTilt
            | Shape::AllPass => 6.0,
        }
    }

    /// Whether Brickwall is available: on Low Cut and High Cut only (the brickwall filter is a
    /// cut; every other shape holds 96 dB/oct instead, [`Shape::clamp_slope`]).
    pub const fn allows_brickwall(self) -> bool {
        matches!(self, Shape::LowCut | Shape::HighCut)
    }

    /// The fixed ("traditional") slope settings for wheel stepping and the
    /// slope menu, steepest first.
    // Low Cut list VERIFIED; others INFERRED.
    pub const fn fixed_slopes(self) -> &'static [Slope] {
        match self {
            Shape::LowCut | Shape::HighCut => &FIXED_CUT,
            Shape::BandPass => FIXED_MIN_0,
            Shape::Bell | Shape::Notch => FIXED_MIN_12,
            Shape::LowShelf
            | Shape::HighShelf
            | Shape::TiltShelf
            | Shape::FlatTilt
            | Shape::AllPass => FIXED_MIN_6,
        }
    }

    /// Whether the gain parameter applies to this shape.
    // Only Bell, the shelves and Flat
    // Tilt; cuts, notch, band pass have no gain; All Pass does not
    // change gain.
    pub const fn has_gain(self) -> bool {
        match self {
            Shape::Bell | Shape::LowShelf | Shape::HighShelf | Shape::FlatTilt => true,
            // UNVERIFIED — provisional: "the shelves" read as
            // including Tilt Shelf.
            Shape::TiltShelf => true,
            Shape::LowCut | Shape::HighCut | Shape::Notch | Shape::BandPass | Shape::AllPass => {
                false
            }
        }
    }

    /// Brings `slope` into this shape's legal range: dB/oct clamped to
    /// `min_slope()..=96`, Brickwall kept only where allowed ([`Shape::allows_brickwall`],
    /// else 96). NaN becomes the shape's minimum.
    pub fn clamp_slope(self, slope: Slope) -> Slope {
        match slope {
            Slope::Brickwall if self.allows_brickwall() => Slope::Brickwall,
            Slope::Brickwall => Slope::DbPerOct(SLOPE_MAX),
            Slope::DbPerOct(s) if s.is_nan() => Slope::DbPerOct(self.min_slope()),
            Slope::DbPerOct(s) => Slope::DbPerOct(s.clamp(self.min_slope(), SLOPE_MAX)),
        }
    }
}

impl Slope {
    /// The dB/oct value, `None` for Brickwall.
    pub const fn db_per_oct(self) -> Option<f32> {
        match self {
            Slope::DbPerOct(s) => Some(s),
            Slope::Brickwall => None,
        }
    }

    /// The slope at display precision; Brickwall unchanged. dB/oct in two stages: first to 3
    /// decimals (removes the noise of an `f32` host index: 7.7499995 → 7.750), then to 0.1, half
    /// away from zero (→ 7.8); −0.0 becomes 0.0. The single quantiser behind
    /// [`format_slope`](crate::units::format::format_slope), [`Slope::q_adjustable`] and
    /// [`Slope::next_fixed`], so the number shown and the behaviour never disagree. NaN stays
    /// NaN.
    pub fn quantised(self) -> Slope {
        match self {
            Slope::DbPerOct(s) => {
                let thousandths = (f64::from(s) * 1000.0).round() / 1000.0;
                Slope::DbPerOct(((thousandths * 10.0).round() / 10.0 + 0.0) as f32)
            }
            Slope::Brickwall => Slope::Brickwall,
        }
    }

    /// Whether the Q parameter can be adjusted at this slope on `shape`: false for every slope
    /// that quantises to 6 dB/oct ([`Slope::quantised`]: 5.95 ≤ s < 6.05 up to the rounding at
    /// the edges, shown "6 dB/oct" or "6.0 dB/oct"), and on a Low Cut or High Cut also below it
    /// (the cut's ladder below 6 dB/oct has no Q). Band Pass never locks Q: its bandwidth follows
    /// Q at every slope, the ladder at 6 included. True at Brickwall and at 0 dB/oct on other
    /// shapes (UNVERIFIED).
    // "The Q cannot be adjusted when a 6
    // dB/octave slope is used."
    // UNVERIFIED — assumption: the rule applies to every slope
    // displayed as 6 dB/oct (0.1 dB/oct quantiser); the rule for fractional
    // slopes near 6 is not known.
    pub fn q_adjustable(self, shape: Shape) -> bool {
        match self.quantised() {
            _ if shape == Shape::BandPass => true,
            Slope::DbPerOct(s) if matches!(shape, Shape::LowCut | Shape::HighCut) => s > 6.0,
            q => q != Slope::DbPerOct(6.0),
        }
    }

    /// Ordering key: dB/oct, Brickwall steepest of all. NaN sorts below
    /// every slope.
    fn steepness(self) -> f32 {
        match self {
            Slope::DbPerOct(s) if s.is_nan() => f32::NEG_INFINITY,
            Slope::DbPerOct(s) => s,
            Slope::Brickwall => f32::INFINITY,
        }
    }

    /// Next entry of `shape.fixed_slopes()` in direction `step`: the first
    /// list value strictly steeper/shallower than `self` *as displayed*
    /// ([`Slope::quantised`], the quantiser behind
    /// [`format_slope`](crate::units::format::format_slope)), so every step
    /// visibly changes the shown slope: 11.99 (shown "12.0") Steeper is 18,
    /// 95.96 (shown "96.0") Steeper is Brickwall on a cut, 96 elsewhere. A fractional slope
    /// snaps to the neighbouring fixed value. At either end of the list the
    /// end value is returned (no wrap-around).
    ///
    /// The result is always a member of `shape.fixed_slopes()`, so it is legal
    /// for `shape` even when `self` is not. `self` is **not** clamped first:
    /// a slope outside the shape's range steps to the first list value beyond
    /// it in the step direction (Bell at 3 dB/oct Steeper → 12, the list
    /// minimum; Brickwall on a Bell Shallower → 96, the first Bell value
    /// shallower than Brickwall). NaN sorts below every slope, so it steps to
    /// the shape's minimum in both directions.
    // The wheel changes the slope between the
    // traditional, fixed slope settings; end behaviour and out-of-range
    // input UNVERIFIED.
    pub fn next_fixed(self, shape: Shape, step: SlopeStep) -> Slope {
        let list = shape.fixed_slopes();
        let current = self.quantised().steepness();
        // `list` is steepest first; its values are exact tenths, so comparing
        // them against the quantised value is exact.
        match step {
            SlopeStep::Steeper => list
                .iter()
                .rev()
                .copied()
                .find(|s| s.steepness() > current)
                .or_else(|| list.first().copied()),
            SlopeStep::Shallower => list
                .iter()
                .copied()
                .find(|s| s.steepness() < current)
                .or_else(|| list.last().copied()),
        }
        // Every list is non-empty; the fallback only satisfies the type.
        .unwrap_or_else(|| shape.clamp_slope(self))
    }
}

/// Plain per-band parameters.
///
/// The derived `PartialEq` compares raw floats: it is not reflexive when a
/// field is NaN. Equality is only meaningful for values that went through
/// [`BandParams::clamp`], which guarantees finite fields.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandParams {
    pub shape: Shape,
    pub slope: Slope,
    /// Frequency in Hz, [`freq::FREQ_MIN`]..=[`freq::FREQ_MAX`].
    pub freq_hz: f64,
    /// Gain in dB, [`gain::GAIN_MIN`]..=[`gain::GAIN_MAX`]; ignored by shapes
    /// without gain ([`Shape::has_gain`]) but kept.
    pub gain_db: f64,
    /// Q (1 = default bandwidth).
    pub q: f64,
    pub enabled: bool,
}

/// Default band frequency in Hz.
// UNVERIFIED — provisional 1 kHz
pub const DEFAULT_FREQ_HZ: f64 = 1000.0;

/// Default band gain in dB.
// UNVERIFIED — provisional 0 dB
pub const DEFAULT_GAIN_DB: f64 = 0.0;

impl BandParams {
    /// A fresh band of `shape`: 1 kHz, 0 dB, Q 1, 12 dB/oct for Bell, Low/High
    /// Shelf, Low/High Cut and Notch, else the shape's minimum slope, enabled.
    // Q 1.000 and 12 dB/oct on every created
    // Bell, Low/High Shelf and Low/High Cut. UNVERIFIED: 1 kHz / 0 dB,
    // and the Notch (12), Band Pass (0), Tilt Shelf and All Pass (6) slopes.
    // Even Tilt has no slope; it keeps its minimum.
    pub fn default_for(shape: Shape) -> BandParams {
        let slope = match shape {
            Shape::Bell
            | Shape::LowShelf
            | Shape::HighShelf
            | Shape::LowCut
            | Shape::HighCut
            | Shape::Notch => Slope::DbPerOct(12.0),
            _ => Slope::DbPerOct(shape.min_slope()),
        };
        BandParams {
            shape,
            slope,
            freq_hz: DEFAULT_FREQ_HZ,
            gain_db: DEFAULT_GAIN_DB,
            q: q::Q_DEFAULT,
            enabled: true,
        }
    }

    /// Every field brought into its legal range (slope, frequency, gain,
    /// provisional Q range). NaNs become the defaults.
    pub fn clamp(self) -> BandParams {
        BandParams {
            shape: self.shape,
            slope: self.shape.clamp_slope(self.slope),
            freq_hz: freq::clamp_hz(self.freq_hz, DEFAULT_FREQ_HZ),
            gain_db: gain::clamp_db(self.gain_db, DEFAULT_GAIN_DB),
            q: q::clamp_q(self.q, q::Q_DEFAULT),
            enabled: self.enabled,
        }
    }

    /// The band under the global Depth `scale` (1.0 = 100 %): the dB gain
    /// × `scale` for every shape with a gain ([`Shape::has_gain`]), the band
    /// unchanged (bit-identical) for every other shape. Pure, allocation-free.
    /// Not clamped: the processor's `set_band` clamps to ±30 dB.
    // DB gain × scale VERIFIED for Bell and High Shelf (
    // at 50 %: dB ratio 0.500 ± 0.002 from 60 Hz to 21.5 kHz, High Shelf +2 →
    // +1 dB); Low Cut VERIFIED
    // untouched (10 Hz: −48.123 vs −48.144 dB).
    // INFERRED — Low Shelf, Tilt Shelf and Even Tilt are scaled
    // like Bell / High Shelf. UNVERIFIED: a scaled gain beyond ±30 dB.
    pub const fn with_gain_scale(self, scale: f64) -> BandParams {
        if self.shape.has_gain() {
            BandParams {
                gain_db: self.gain_db * scale,
                ..self
            }
        } else {
            self
        }
    }
}

impl Default for BandParams {
    fn default() -> Self {
        BandParams::default_for(Shape::Bell)
    }
}

/// A band's dynamics settings (used when the band is dynamic and its shape can be:
/// [`crate::dynamics::supports`]). Plain `Copy` data; the processor takes them beside the
/// band's [`BandParams`], which stay unchanged.
///
/// Like [`BandParams`], equality is only meaningful after [`Dynamics::clamp`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dynamics {
    /// Range in dB, [`dynamics::RANGE_MIN_DB`]..=[`dynamics::RANGE_MAX_DB`]: negative cuts,
    /// positive boosts; 0 moves nothing.
    pub range_db: f64,
    /// Manual threshold in dBFS,
    /// [`dynamics::THRESHOLD_MIN_DBFS`]..=[`dynamics::THRESHOLD_MAX_DBFS`]; ignored while
    /// `auto` is on.
    pub threshold_db: f64,
    /// The threshold follows the signal (Auto) instead of `threshold_db`.
    pub auto: bool,
    /// Attack setting in percent, [`dynamics::TIME_MIN_PCT`]..=[`dynamics::TIME_MAX_PCT`].
    pub attack_pct: f64,
    /// Release setting in percent, [`dynamics::TIME_MIN_PCT`]..=[`dynamics::TIME_MAX_PCT`].
    pub release_pct: f64,
    /// `Some((low, high))`: the Free detector with these corners in Hz, each
    /// [`dynamics::CORNER_MIN_HZ`]..=[`dynamics::CORNER_MAX_HZ`] (low ≥ high is allowed and
    /// runs as given); `None`: the detector follows the band.
    pub free: Option<(f64, f64)>,
}

impl Dynamics {
    /// A fresh dynamic band's settings: range −6 dB, threshold −30 dBFS, Auto on, attack and
    /// release 50 %, the detector following the band.
    pub const DEFAULT: Dynamics = Dynamics {
        range_db: dynamics::RANGE_DEFAULT_DB,
        threshold_db: dynamics::THRESHOLD_DEFAULT_DBFS,
        auto: dynamics::AUTO_DEFAULT,
        attack_pct: dynamics::TIME_DEFAULT_PCT,
        release_pct: dynamics::TIME_DEFAULT_PCT,
        free: None,
    };

    /// Every field brought into its range; NaNs become the defaults.
    pub fn clamp(self) -> Dynamics {
        fn within(v: f64, min: f64, max: f64, fallback: f64) -> f64 {
            if v.is_nan() {
                fallback
            } else {
                v.clamp(min, max)
            }
        }
        let corner = |v, fallback| {
            within(
                v,
                dynamics::CORNER_MIN_HZ,
                dynamics::CORNER_MAX_HZ,
                fallback,
            )
        };
        let time = |v| {
            within(
                v,
                dynamics::TIME_MIN_PCT,
                dynamics::TIME_MAX_PCT,
                dynamics::TIME_DEFAULT_PCT,
            )
        };
        Dynamics {
            range_db: within(
                self.range_db,
                dynamics::RANGE_MIN_DB,
                dynamics::RANGE_MAX_DB,
                dynamics::RANGE_DEFAULT_DB,
            ),
            threshold_db: within(
                self.threshold_db,
                dynamics::THRESHOLD_MIN_DBFS,
                dynamics::THRESHOLD_MAX_DBFS,
                dynamics::THRESHOLD_DEFAULT_DBFS,
            ),
            auto: self.auto,
            attack_pct: time(self.attack_pct),
            release_pct: time(self.release_pct),
            free: self.free.map(|(low, high)| {
                (
                    corner(low, dynamics::CORNER_LOW_DEFAULT_HZ),
                    corner(high, dynamics::CORNER_HIGH_DEFAULT_HZ),
                )
            }),
        }
    }
}

impl Default for Dynamics {
    fn default() -> Self {
        Dynamics::DEFAULT
    }
}

/// The host Slope index's list (dB/oct at the integer indices 0 … 9; index 10 is Brickwall).
/// Between two entries the index maps linearly: `i + (d − L[i]) / (L[i + 1] − L[i])`.
pub const SLOPE_INDEX_DB: [f64; 10] = [0.0, 6.0, 12.0, 18.0, 24.0, 30.0, 36.0, 48.0, 72.0, 96.0];
/// The top of the host Slope index (Brickwall).
pub const SLOPE_INDEX_MAX: f64 = 10.0;
/// From this index up the slope is Brickwall (the nearest-step rule an integer index applied,
/// so an old lane at 0.95 … 1.0 normalised still means Brickwall); 9 ≤ index < 9.5 is 96 dB/oct.
pub const SLOPE_INDEX_BRICKWALL: f64 = 9.5;
/// The fine slope step of the gestures (#21), in index units: 1/20 of a list step.
pub const SLOPE_FINE_STEP: f64 = 0.05;
const _: () = assert!(SLOPE_INDEX_BRICKWALL > 9.0 && SLOPE_INDEX_BRICKWALL < SLOPE_INDEX_MAX);

/// How near a 6 dB/oct step a slope is that step, in dB/oct: the slope text shows the step
/// ([`format_slope`](crate::units::format::format_slope)) and the filter designs it
/// ([`order_for_slope`](crate::filter::prototype::order_for_slope)), so "shown as a step" and
/// "designed as a step" agree on every path. It absorbs `f32` noise (an index or dB value a few
/// ulps off: one ulp of 96 is 7.6e-6), never a value a gesture or typing sets on purpose.
pub const SLOPE_STEP_TOLERANCE: f64 = 1e-4;
const _: () = assert!(SLOPE_STEP_TOLERANCE == 1e-4);

/// A slope → its host index (0 … 10, Brickwall = 10). dB/oct outside 0 … 96 clamps to the ends.
#[must_use]
pub fn slope_index(slope: Slope) -> f64 {
    let Slope::DbPerOct(db) = slope else {
        return SLOPE_INDEX_MAX;
    };
    let d = f64::from(db).clamp(0.0, 96.0);
    let mut i = 0;
    while i + 2 < SLOPE_INDEX_DB.len() && d >= SLOPE_INDEX_DB[i + 1] {
        i += 1;
    }
    let (lo, hi) = (SLOPE_INDEX_DB[i], SLOPE_INDEX_DB[i + 1]);
    i as f64 + (d - lo) / (hi - lo)
}

/// A host index → its slope: exact at every integer index; index ≥ 9.5 is Brickwall, 9 … 9.5
/// is 96 dB/oct; out of range clamps. The band's shape then clamps Brickwall
/// ([`Shape::clamp_slope`]).
#[must_use]
pub fn slope_from_index(index: f64) -> Slope {
    let v = if index.is_nan() {
        0.0
    } else {
        index.clamp(0.0, SLOPE_INDEX_MAX)
    };
    if v >= SLOPE_INDEX_BRICKWALL {
        return Slope::Brickwall;
    }
    if v >= 9.0 {
        return Slope::DbPerOct(96.0);
    }
    let i = v.floor() as usize;
    let (lo, hi) = (SLOPE_INDEX_DB[i], SLOPE_INDEX_DB[i + 1]);
    Slope::DbPerOct((lo + (v - i as f64) * (hi - lo)) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn db(s: f32) -> Slope {
        Slope::DbPerOct(s)
    }

    // Order.
    #[test]
    fn slope_index_round_trips_and_the_top_rule() {
        for (i, &db) in SLOPE_INDEX_DB.iter().enumerate() {
            assert_eq!(slope_index(Slope::DbPerOct(db as f32)), i as f64);
            assert_eq!(slope_from_index(i as f64), Slope::DbPerOct(db as f32));
        }
        assert_eq!(slope_index(Slope::Brickwall), 10.0);
        assert_eq!(slope_from_index(10.0), Slope::Brickwall);
        assert_eq!(slope_from_index(9.5), Slope::Brickwall);
        assert_eq!(slope_from_index(9.49), Slope::DbPerOct(96.0));
        assert!((slope_index(Slope::DbPerOct(7.75)) - 1.291_666_666).abs() < 1e-6);
        assert!((slope_index(Slope::DbPerOct(60.0)) - 7.5).abs() < 1e-12);
        let Slope::DbPerOct(d) = slope_from_index(1.291_666_6) else {
            panic!()
        };
        assert!((d - 7.75).abs() < 1e-5);
        assert_eq!(slope_from_index(-3.0), Slope::DbPerOct(0.0));
        assert_eq!(slope_from_index(f64::NAN), Slope::DbPerOct(0.0));
        assert_eq!(slope_index(Slope::DbPerOct(200.0)), 9.0);
    }

    #[test]
    fn order_and_names() {
        let names: Vec<&str> = Shape::ALL.iter().map(|s| s.name()).collect();
        assert_eq!(
            names,
            [
                "Bell",
                "Low Shelf",
                "Low Cut",
                "High Shelf",
                "High Cut",
                "Notch",
                "Band Pass",
                "Tilt Shelf",
                "Even Tilt",
                "All Pass"
            ]
        );
        for (i, s) in Shape::ALL.iter().enumerate() {
            assert_eq!(s.index() as usize, i);
            assert_eq!(Shape::from_index(i as u8), Some(*s));
        }
        assert_eq!(Shape::from_index(10), None);
    }

    // Minimum slopes.
    #[test]
    fn min_slopes() {
        let cases = [
            (Shape::Bell, 12.0),
            (Shape::LowShelf, 6.0),
            (Shape::LowCut, 0.0),
            (Shape::HighShelf, 6.0),
            (Shape::HighCut, 0.0),
            (Shape::Notch, 12.0),
            (Shape::BandPass, 0.0),
            (Shape::TiltShelf, 6.0),
            (Shape::FlatTilt, 6.0),
            (Shape::AllPass, 6.0),
        ];
        for (shape, min) in cases {
            assert_eq!(shape.min_slope(), min, "{shape:?}");
        }
    }

    // 0–96, fractional allowed, Brickwall on the cuts only.
    #[test]
    fn range_and_brickwall() {
        for shape in Shape::ALL {
            let cut = matches!(shape, Shape::LowCut | Shape::HighCut);
            assert_eq!(shape.allows_brickwall(), cut, "{shape:?}");
            assert_eq!(shape.clamp_slope(db(200.0)), db(96.0));
            assert_eq!(shape.clamp_slope(db(-5.0)), db(shape.min_slope()));
            // Fractional values pass through.
            assert_eq!(shape.clamp_slope(db(37.3)), db(37.3));
            let bw = shape.clamp_slope(Slope::Brickwall);
            let expected = if cut { Slope::Brickwall } else { db(96.0) };
            assert_eq!(bw, expected, "{shape:?}");
        }
        assert_eq!(Shape::LowCut.clamp_slope(db(3.5)), db(3.5));
    }

    // Fixed lists (Low Cut measured; others filtered
    // by the shape's minimum).
    #[test]
    fn fixed_slopes_per_shape() {
        let cut = [
            Slope::Brickwall,
            db(96.0),
            db(72.0),
            db(48.0),
            db(36.0),
            db(30.0),
            db(24.0),
            db(18.0),
            db(12.0),
            db(6.0),
            db(0.0),
        ];
        assert_eq!(Shape::LowCut.fixed_slopes(), &cut);
        assert_eq!(Shape::HighCut.fixed_slopes(), &cut);
        assert_eq!(Shape::BandPass.fixed_slopes(), &cut[1..]);
        assert_eq!(Shape::Bell.fixed_slopes(), &cut[1..9]);
        assert_eq!(Shape::Notch.fixed_slopes(), &cut[1..9]);
        for shape in [
            Shape::LowShelf,
            Shape::HighShelf,
            Shape::TiltShelf,
            Shape::FlatTilt,
            Shape::AllPass,
        ] {
            assert_eq!(shape.fixed_slopes(), &cut[1..10], "{shape:?}");
        }
        for shape in Shape::ALL {
            let list = shape.fixed_slopes();
            assert_eq!(*list.last().unwrap(), db(shape.min_slope()), "{shape:?}");
        }
    }

    // Wheel steps between fixed slopes.
    #[test]
    fn next_fixed_rules() {
        use SlopeStep::*;
        let lc = Shape::LowCut;
        assert_eq!(db(12.0).next_fixed(lc, Steeper), db(18.0));
        assert_eq!(db(12.0).next_fixed(lc, Shallower), db(6.0));
        assert_eq!(db(96.0).next_fixed(lc, Steeper), Slope::Brickwall);
        assert_eq!(Slope::Brickwall.next_fixed(lc, Steeper), Slope::Brickwall);
        assert_eq!(Slope::Brickwall.next_fixed(lc, Shallower), db(96.0));
        assert_eq!(db(0.0).next_fixed(lc, Shallower), db(0.0));
        // Fractional snaps to the neighbour in the step direction.
        assert_eq!(db(7.7).next_fixed(lc, Steeper), db(12.0));
        assert_eq!(db(7.7).next_fixed(lc, Shallower), db(6.0));
        // Bell: no Brickwall, floor 12.
        assert_eq!(db(96.0).next_fixed(Shape::Bell, Steeper), db(96.0));
        assert_eq!(db(12.0).next_fixed(Shape::Bell, Shallower), db(12.0));
        // Shelf floor 6.
        assert_eq!(db(12.0).next_fixed(Shape::LowShelf, Shallower), db(6.0));
        assert_eq!(db(6.0).next_fixed(Shape::LowShelf, Shallower), db(6.0));
    }

    // Gain shapes (Tilt Shelf provisional).
    #[test]
    fn has_gain_rules() {
        let cases = [
            (Shape::Bell, true),
            (Shape::LowShelf, true),
            (Shape::LowCut, false),
            (Shape::HighShelf, true),
            (Shape::HighCut, false),
            (Shape::Notch, false),
            (Shape::BandPass, false),
            (Shape::TiltShelf, true), // UNVERIFIED
            (Shape::FlatTilt, true),
            (Shape::AllPass, false),
        ];
        for (shape, has) in cases {
            assert_eq!(shape.has_gain(), has, "{shape:?}");
        }
    }

    // Q not adjustable at a 6 dB/oct slope;
    // SauceEQ reads "6 dB/oct" as every slope that quantises to 6 (UNVERIFIED). Brickwall and
    // 0 dB/oct keep Q on a Bell (UNVERIFIED). A cut below 6 dB/oct runs the ladder, which has
    // no Q: Q is locked there; Band Pass from 0 to 6 keeps it (review finding 9).
    #[test]
    fn q_adjustable_rules() {
        let bell = Shape::Bell;
        assert!(!db(6.0).q_adjustable(bell));
        assert!(db(12.0).q_adjustable(bell));
        assert!(db(0.0).q_adjustable(bell));
        assert!(db(6.5).q_adjustable(bell));
        assert!(Slope::Brickwall.q_adjustable(bell));
        // UNVERIFIED assumption: anything quantised to 6 disables Q; 6.05 shows
        // "6.1 dB/oct" and keeps it.
        assert!(!db(5.96).q_adjustable(bell));
        assert!(!db(6.04).q_adjustable(bell));
        assert!(db(5.94).q_adjustable(bell));
        assert!(db(6.05).q_adjustable(bell));
        assert_eq!(
            crate::units::format::format_slope(db(6.04)),
            "6.0 dB/oct",
            "display and q_adjustable share the quantiser"
        );
        for cut in [Shape::LowCut, Shape::HighCut] {
            for s in [0.0, 3.0, 5.94, 5.96, 6.0, 6.04] {
                assert!(!db(s).q_adjustable(cut), "{cut:?} {s}");
            }
            for s in [6.05, 7.5, 12.0, 96.0] {
                assert!(db(s).q_adjustable(cut), "{cut:?} {s}");
            }
            assert!(Slope::Brickwall.q_adjustable(cut));
        }
        // Band Pass never locks Q, the ladder at 6 included (its bandwidth follows Q).
        for s in [0.0, 3.0, 5.94, 5.96, 6.0, 6.04, 7.5, 96.0] {
            assert!(db(s).q_adjustable(Shape::BandPass), "Band Pass {s}");
        }
    }

    // Two-stage rounding (review finding 8): to 3 decimals, then to 1, half away from zero —
    // the f32 read-back of a typed 7.75 (7.7499995) quantises to 7.8, as the text shows it.
    #[test]
    fn quantised_rounds_to_tenths() {
        assert_eq!(db(7.74).quantised(), db(7.7));
        assert_eq!(db(7.76).quantised(), db(7.8));
        assert_eq!(db(7.749_999_5).quantised(), db(7.8));
        assert_eq!(db(7.75).quantised(), db(7.8));
        assert_eq!(db(7.7494).quantised(), db(7.7));
        assert_eq!(db(12.04).quantised(), db(12.0));
        assert_eq!(db(-0.01).quantised(), db(0.0));
        assert!(
            db(-0.01)
                .quantised()
                .db_per_oct()
                .unwrap()
                .is_sign_positive()
        );
        assert_eq!(Slope::Brickwall.quantised(), Slope::Brickwall);
        assert!(db(f32::NAN).quantised().db_per_oct().unwrap().is_nan());
    }

    // Review rev 3 (M1): next_fixed compares the *displayed* (quantised)
    // slope, so a wheel tick always changes the shown value. Before the fix
    // these returned the value already on screen.
    #[test]
    fn next_fixed_steps_from_displayed_value() {
        use SlopeStep::*;
        let lc = Shape::LowCut;
        // 11.99 shows "12.0": Steeper must give 18, not 12.
        assert_eq!(db(11.99).next_fixed(lc, Steeper), db(18.0));
        // 12.04 shows "12.0": Shallower must give 6, not 12.
        assert_eq!(db(12.04).next_fixed(lc, Shallower), db(6.0));
        // 6.04 shows "6.0": Shallower must give 0, not 6.
        assert_eq!(db(6.04).next_fixed(lc, Shallower), db(0.0));
        // 5.96 shows "6.0": Steeper must give 12, not 6.
        assert_eq!(db(5.96).next_fixed(lc, Steeper), db(12.0));
        // 95.96 shows "96.0": Steeper must give Brickwall, not 96.
        assert_eq!(db(95.96).next_fixed(lc, Steeper), Slope::Brickwall);
        // Every step changes the displayed string.
        for start in [11.99, 12.04, 6.04, 5.96, 95.96, 0.04, 47.96] {
            for step in [Steeper, Shallower] {
                let from = db(start);
                let to = from.next_fixed(lc, step);
                let at_end = matches!((step, from.quantised()), (Shallower, Slope::DbPerOct(0.0)));
                if !at_end {
                    assert_ne!(
                        crate::units::format::format_slope(from),
                        crate::units::format::format_slope(to),
                        "{start} {step:?}"
                    );
                }
            }
        }
    }

    // Out-of-range input: the result is always a list member (legal for the
    // shape), the first one beyond the current value in the step direction.
    // SauceEQ choice, UNVERIFIED: settled by the slope menu / wheel on
    // a Bell, wheel
    // past both list ends. The menu may never present an out-of-range slope at
    // all, in which case only the in-range rows matter.
    #[test]
    fn next_fixed_out_of_range_input() {
        use SlopeStep::*;
        let bell = Shape::Bell;
        // Brickwall is illegal on a Bell; the first Bell value shallower than
        // it is 96, and nothing is steeper, so both directions give 96.
        assert_eq!(Slope::Brickwall.next_fixed(bell, Shallower), db(96.0));
        assert_eq!(Slope::Brickwall.next_fixed(bell, Steeper), db(96.0));
        // Below the Bell minimum: Steeper lands on the list minimum 12 (the
        // next fixed value in the list), not 18.
        assert_eq!(db(3.0).next_fixed(bell, Steeper), db(12.0));
        assert_eq!(db(3.0).next_fixed(bell, Shallower), db(12.0));
        // NaN sorts below every slope: the shape minimum both ways.
        assert_eq!(db(f32::NAN).next_fixed(bell, Steeper), db(12.0));
        assert_eq!(db(f32::NAN).next_fixed(bell, Shallower), db(12.0));
        assert_eq!(
            db(500.0).next_fixed(Shape::LowCut, Steeper),
            Slope::Brickwall
        );
        assert_eq!(db(500.0).next_fixed(Shape::LowCut, Shallower), db(96.0));
        for shape in Shape::ALL {
            for s in [
                db(f32::NAN),
                db(-10.0),
                db(3.0),
                db(500.0),
                Slope::Brickwall,
            ] {
                for step in [Steeper, Shallower] {
                    let to = s.next_fixed(shape, step);
                    assert!(shape.fixed_slopes().contains(&to), "{shape:?} {s:?}");
                }
            }
        }
    }

    // Review rev 2: clamp() output is finite and reflexive under ==, for
    // hostile input (NaN, ±inf, out of range).
    #[test]
    fn clamp_output_is_finite_and_reflexive() {
        let hostile = [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e300,
            1e300,
            0.0,
        ];
        let slopes = [
            db(f32::NAN),
            db(f32::INFINITY),
            db(f32::NEG_INFINITY),
            db(-1.0),
            db(1e9),
            Slope::Brickwall,
        ];
        for shape in Shape::ALL {
            for &v in &hostile {
                for &slope in &slopes {
                    let p = BandParams {
                        shape,
                        slope,
                        freq_hz: v,
                        gain_db: v,
                        q: v,
                        enabled: true,
                    }
                    .clamp();
                    assert!(p.freq_hz.is_finite() && p.gain_db.is_finite() && p.q.is_finite());
                    assert!(p.slope.db_per_oct().is_none_or(f32::is_finite));
                    assert_eq!(p, p, "{p:?}");
                    assert_eq!(p, p.clamp(), "clamp is idempotent: {p:?}");
                }
            }
        }
    }

    // Clamp to model ranges.
    #[test]
    fn band_params_clamp() {
        let p = BandParams {
            shape: Shape::Bell,
            slope: Slope::Brickwall,
            freq_hz: 50_000.0,
            gain_db: -45.0,
            q: f64::NAN,
            enabled: false,
        }
        .clamp();
        assert_eq!(p.freq_hz, 30_000.0);
        assert_eq!(p.gain_db, -30.0);
        assert_eq!(p.q, 1.0);
        assert_eq!(p.slope, db(96.0));
        assert!(!p.enabled);
        let p = BandParams {
            freq_hz: 1.0,
            ..BandParams::default_for(Shape::LowCut)
        }
        .clamp();
        assert_eq!(p.freq_hz, 10.0);
    }

    // Q 1.000 and 12 dB/oct on every created Bell, Low/High
    // Shelf and Low/High Cut ("Every created band: slope 12 dB/oct").
    // Freq/gain and the Notch/Band Pass/Tilt/All Pass slopes stay
    // provisional.
    #[test]
    fn default_q_and_slope() {
        for shape in Shape::ALL {
            let p = BandParams::default_for(shape);
            assert_eq!(p.freq_hz, 1000.0);
            assert_eq!(p.gain_db, 0.0);
            assert_eq!(p.q, 1.0);
            assert!(p.enabled);
            assert_eq!(p, p.clamp());
        }
        use Shape::*;
        for (shape, slope) in [
            (Bell, 12.0),
            (LowShelf, 12.0),
            (HighShelf, 12.0),
            (LowCut, 12.0),
            (HighCut, 12.0),
            (Notch, 12.0),    // UNVERIFIED
            (BandPass, 0.0),  // UNVERIFIED
            (TiltShelf, 6.0), // UNVERIFIED
            (AllPass, 6.0),   // UNVERIFIED
        ] {
            assert_eq!(BandParams::default_for(shape).slope, db(slope), "{shape:?}");
        }
    }

    // Depth multiplies a gain band's dB gain. Literals:
    // Bell +3 dB at 50 % → +1.5; the render's own High Shelf +2 → +1 dB
    // (`curve-gainscale-50` against `curve-set5`); 0 % → 0 dB; 200 % → doubled.
    #[test]
    fn gain_scale_multiplies_the_db_gain() {
        let bell = BandParams {
            gain_db: 3.0,
            ..BandParams::default_for(Shape::Bell)
        };
        assert_eq!(bell.with_gain_scale(0.5).gain_db, 1.5);
        let shelf = BandParams {
            shape: Shape::HighShelf,
            freq_hz: 10_000.0,
            gain_db: 2.0,
            ..BandParams::default()
        };
        assert_eq!(shelf.with_gain_scale(0.5).gain_db, 1.0);
        let cut = BandParams {
            gain_db: -4.0,
            q: 2.5,
            freq_hz: 800.0,
            ..BandParams::default_for(Shape::Bell)
        };
        assert_eq!(cut.with_gain_scale(0.0).gain_db, 0.0);
        assert_eq!(cut.with_gain_scale(2.0).gain_db, -8.0);
        assert_eq!(cut.with_gain_scale(1.0), cut, "100 % is the identity");
    }

    // Every shape with a gain (Bell, both shelves, Tilt
    // Shelf, Even Tilt) is scaled and keeps every other field; every shape
    // without one (Low Cut VERIFIED untouched by the render; High Cut, Notch,
    // Band Pass, All Pass) comes back bit-identical, its stored gain included.
    #[test]
    fn gain_scale_touches_only_the_gain_of_gain_shapes() {
        use Shape::*;
        let scaled = [Bell, LowShelf, HighShelf, TiltShelf, FlatTilt];
        let untouched = [LowCut, HighCut, Notch, BandPass, AllPass];
        assert_eq!(scaled.len() + untouched.len(), Shape::ALL.len());
        for shape in Shape::ALL {
            let band = BandParams {
                shape,
                slope: db(24.0),
                freq_hz: 1234.5,
                gain_db: 7.0,
                q: 2.5,
                enabled: false,
            };
            let out = band.with_gain_scale(0.5);
            if scaled.contains(&shape) {
                assert_eq!(out.gain_db, 3.5, "{shape:?}");
                assert_eq!(
                    BandParams {
                        gain_db: 7.0,
                        ..out
                    },
                    band,
                    "{shape:?}"
                );
            } else {
                assert!(untouched.contains(&shape), "{shape:?}");
                assert_eq!(out, band, "{shape:?}");
                assert_eq!(out.gain_db.to_bits(), band.gain_db.to_bits());
            }
        }
    }

    // 24 bands.
    #[test]
    fn band_id_range() {
        assert_eq!(MAX_BANDS, 24);
        assert_eq!(BandId::new(0).map(BandId::index), Some(0));
        assert_eq!(BandId::new(23).map(BandId::get), Some(23));
        assert_eq!(BandId::new(24), None);
        // Review rev 2: TryFrom<usize>.
        assert_eq!(BandId::try_from(0usize), Ok(BandId(0)));
        assert_eq!(BandId::try_from(23usize), Ok(BandId(23)));
        assert_eq!(BandId::try_from(24usize), Err(BandIdOutOfRange(24)));
        assert_eq!(BandId::try_from(256usize), Err(BandIdOutOfRange(256)));
        assert_eq!(
            BandId::try_from(usize::MAX),
            Err(BandIdOutOfRange(usize::MAX))
        );
    }

    // A Low or High Cut offers Brickwall above 96 dB/oct: first in its list, one step steeper
    // than 96, kept by the clamp every path ends in; every other shape holds 96 instead.
    #[test]
    fn brickwall_is_the_cuts_steepest_slope() {
        use SlopeStep::*;
        let list = [96.0, 72.0, 48.0, 36.0, 30.0, 24.0, 18.0, 12.0, 6.0, 0.0].map(db);
        for cut in [Shape::LowCut, Shape::HighCut] {
            assert!(cut.allows_brickwall(), "{cut:?}");
            assert_eq!(cut.fixed_slopes().len(), 11, "{cut:?}");
            assert_eq!(cut.fixed_slopes()[0], Slope::Brickwall, "{cut:?}");
            assert_eq!(&cut.fixed_slopes()[1..], &list, "{cut:?}");
            assert_eq!(cut.clamp_slope(Slope::Brickwall), Slope::Brickwall);
            assert_eq!(db(96.0).next_fixed(cut, Steeper), Slope::Brickwall);
            assert_eq!(db(72.0).next_fixed(cut, Steeper), db(96.0), "{cut:?}");
            assert_eq!(Slope::Brickwall.next_fixed(cut, Shallower), db(96.0));
            let band = BandParams {
                slope: Slope::Brickwall,
                ..BandParams::default_for(cut)
            };
            assert_eq!(band.clamp().slope, Slope::Brickwall, "{cut:?}");
        }
        for shape in Shape::ALL {
            if !matches!(shape, Shape::LowCut | Shape::HighCut) {
                assert!(!shape.fixed_slopes().contains(&Slope::Brickwall));
                let band = BandParams {
                    slope: Slope::Brickwall,
                    ..BandParams::default_for(shape)
                };
                assert_eq!(band.clamp().slope, db(96.0), "{shape:?}");
            }
        }
    }

    // A cut asked for Brickwall runs the brickwall filter, not the 96 dB/oct cut: the
    // processor's impulse response differs from the 96 cut's, and 0.25 octave past 1 kHz the
    // heard response is in the brickwall's stop band (≤ -89 dB), where the 96 cut is near -24 dB.
    #[test]
    fn a_cut_asked_for_brickwall_runs_the_brickwall() {
        use crate::filter::Design;
        use crate::process::EqProcessor;
        use crate::response::magnitude_db;
        let impulse = |band: BandParams| {
            let mut p = EqProcessor::new(48_000.0, 1);
            p.set_band(0, Some(band));
            p.reset();
            let mut x = vec![0.0f32; 4096];
            x[0] = 1.0;
            p.process(&mut [&mut x[..]]);
            (x, p.band_status(0))
        };
        let quarter = 2f64.powf(0.25);
        for (cut, past) in [
            (Shape::LowCut, 1000.0 / quarter),
            (Shape::HighCut, 1000.0 * quarter),
        ] {
            let at = |slope| BandParams {
                slope,
                ..BandParams::default_for(cut)
            };
            let (wall, status) = impulse(at(Slope::Brickwall));
            let (steep, _) = impulse(at(db(96.0)));
            assert_eq!(status, None, "{cut:?}: designed");
            assert!(
                wall.iter()
                    .zip(&steep)
                    .any(|(a, b)| a.to_bits() != b.to_bits()),
                "{cut:?}: not the 96 cut"
            );
            let heard = magnitude_db(
                &at(Slope::Brickwall).clamp(),
                Design::Matched,
                48_000.0,
                past,
            );
            assert!(heard <= -89.0, "{cut:?}: {heard} dB at {past} Hz");
        }
    }
}
