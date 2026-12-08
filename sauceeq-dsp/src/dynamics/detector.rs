//! The level detector: the band's region of the input, linked across channels, peak-held.
//!
//! - **Filter** ([`DetectorFilter`], bilinear biquads in `f64`): a Bell and the tilts hear a
//!   band-pass at the band's frequency (0 dB there) with the band's Q held to
//!   [`DETECTOR_Q_MIN`] … [`DETECTOR_Q_MAX`]; a Low Shelf a Butterworth low-pass at its
//!   frequency; a High Shelf a Butterworth high-pass. **Free** replaces any of these with a
//!   12 dB/oct high-pass at its low corner and a 12 dB/oct low-pass at its high corner, each
//!   Q [`FREE_Q`] (2.5 dB down at its corner). If low ≥ high the two run as given.
//! - **Peak between samples:** once per sub-window of the hold, its largest `|filtered x|` is
//!   raised to the peak of the sine through it and its two neighbours (`sample_peak_sq`), so a
//!   steady tone reads its true peak at any frequency and phase; the detector reads one sample
//!   late. Callers run [`Detector::flush`] before [`Detector::level_db`] each chunk.
//! - **Stereo is linked:** per sample the louder channel's peak decides for both, so
//!   left = −right still reads the full level.
//! - **Peak hold:** the level is the largest of those values over one period of the lowest
//!   frequency the filter passes ([`DetectorFilter::low_side_hz`], ≥ [`HOLD_F_MIN_HZ`]) and at
//!   least [`HOLD_MIN_SAMPLES`]. It is a sliding maximum over [`HOLD_SUB_WINDOWS`] finished
//!   sub-windows plus the running one, so a peak is held for 1 … 1.125 windows; the release
//!   starts that late.
//!
//! Real-time: [`Detector::configure`], [`Detector::process`], [`Detector::level_db`],
//! [`Detector::flush`] and [`Detector::reset`] allocate nothing and have no panic path.

use super::{CORNER_MAX_HZ, CORNER_MIN_HZ};
use crate::band::{DEFAULT_FREQ_HZ, Shape};
use crate::filter::Biquad;
use crate::process::{CHUNK, MAX_CHANNELS};
use crate::units::{freq, q as q_units};
use std::f64::consts::{FRAC_1_SQRT_2, PI};
use std::ops::Range;

/// The band-pass detector's Q is held to at least this.
pub const DETECTOR_Q_MIN: f64 = 0.3;
/// The band-pass detector's Q is held to at most this.
pub const DETECTOR_Q_MAX: f64 = 10.0;
/// Q of each Free corner: 20·log10(0.75) = −2.50 dB at the corner, 12 dB/oct beyond.
pub const FREE_Q: f64 = 0.75;
/// Q of the shelves' low-pass / high-pass detectors (Butterworth, −3.01 dB at the corner).
pub const SHELF_DETECTOR_Q: f64 = FRAC_1_SQRT_2;

/// The hold window is never sized for a frequency below this, in Hz (so it holds at most
/// 1.125 / 20 Hz = 56.25 ms).
pub const HOLD_F_MIN_HZ: f64 = 20.0;
/// The hold window is at least this many samples.
pub const HOLD_MIN_SAMPLES: usize = 2 * CHUNK;
/// Finished sub-windows the sliding maximum keeps (plus the running one).
pub const HOLD_SUB_WINDOWS: usize = 8;
/// The band-pass's −10 dB points sit at `f0·x` and `f0/x` with `1/x − x = BAND_PASS_SPAN / Q`
/// (`BAND_PASS_SPAN = √(10 − 1)`: |H|² = 1 / (1 + Q²(x − 1/x)²) = 1/10).
pub const BAND_PASS_SPAN: f64 = 3.0;
/// The Butterworth high-pass is 10 dB down at this fraction of its corner (`(1/9)^(1/4)` =
/// 0.57735, rounded up: the window is 0.46 % short).
pub const HIGH_PASS_LOW_SIDE: f64 = 0.58;
/// The Free high-pass (Q 0.75) is 10 dB down at about 0.567 × its corner; rounded down to this.
pub const FREE_LOW_SIDE: f64 = 0.55;
/// Detector corners are kept below this fraction of the sample rate (the bilinear designs
/// fold at Nyquist).
pub const F_MAX_RATIO: f64 = 0.49;
/// The level of silence, in dBFS (far below any threshold minus any knee, and finite so the
/// level can be subtracted from).
pub const LEVEL_FLOOR_DB: f64 = -200.0;
/// Filter state below this is zeroed by [`Detector::flush`] (denormal-safe without FTZ).
const DENORMAL_FLOOR: f64 = 1e-20;

const _: () = assert!(
    DETECTOR_Q_MIN == 0.3
        && DETECTOR_Q_MAX == 10.0
        && FREE_Q == 0.75
        && HOLD_F_MIN_HZ == 20.0
        && HOLD_MIN_SAMPLES == 32
        && HOLD_SUB_WINDOWS == 8
        && BAND_PASS_SPAN == 3.0
        && HIGH_PASS_LOW_SIDE == 0.58
        && FREE_LOW_SIDE == 0.55
);

/// Which filter a dynamic band's detector runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DetectorFilter {
    /// Band-pass, 0 dB at `f0_hz`, Q already held to the detector's range.
    BandPass { f0_hz: f64, q: f64 },
    /// Butterworth low-pass at `f0_hz`.
    LowPass { f0_hz: f64 },
    /// Butterworth high-pass at `f0_hz`.
    HighPass { f0_hz: f64 },
    /// 2nd-order high-pass at `low_hz` then 2nd-order low-pass at `high_hz`, each Q [`FREE_Q`].
    Free { low_hz: f64, high_hz: f64 },
}

impl DetectorFilter {
    /// The detector of a band of `shape` at `freq_hz` / `q`, or the Free detector when `free`
    /// holds its `(low, high)` corners. `None` for a shape that cannot be dynamic
    /// ([`super::supports`]). Frequencies are clamped to their ranges (NaN to the defaults), the
    /// band-pass Q to [`DETECTOR_Q_MIN`] … [`DETECTOR_Q_MAX`].
    pub fn for_band(
        shape: Shape,
        freq_hz: f64,
        q: f64,
        free: Option<(f64, f64)>,
    ) -> Option<DetectorFilter> {
        if !super::supports(shape) {
            return None;
        }
        if let Some((low, high)) = free {
            return Some(DetectorFilter::Free {
                low_hz: clamp_corner(low, super::CORNER_LOW_DEFAULT_HZ),
                high_hz: clamp_corner(high, super::CORNER_HIGH_DEFAULT_HZ),
            });
        }
        let f0_hz = freq::clamp_hz(freq_hz, DEFAULT_FREQ_HZ);
        Some(match shape {
            Shape::LowShelf => DetectorFilter::LowPass { f0_hz },
            Shape::HighShelf => DetectorFilter::HighPass { f0_hz },
            // Bell, Tilt Shelf, Even Tilt: a band-pass at the band's frequency (the tilt's pivot).
            _ => DetectorFilter::BandPass {
                f0_hz,
                q: q_units::clamp_q(q, q_units::Q_DEFAULT).clamp(DETECTOR_Q_MIN, DETECTOR_Q_MAX),
            },
        })
    }

    /// The lowest frequency the filter passes, which sizes the hold window: its −10 dB point on
    /// the low side, never below [`HOLD_F_MIN_HZ`]. Band-pass `f0·x` with
    /// `1/x − x = 3/Q`; high-pass 0.58 × f0; Free 0.55 × its lower corner; low-pass
    /// [`HOLD_F_MIN_HZ`] (it passes everything below its corner).
    pub fn low_side_hz(&self) -> f64 {
        let f = match *self {
            DetectorFilter::BandPass { f0_hz, q } => {
                let s = BAND_PASS_SPAN / q;
                f0_hz * 0.5 * ((s * s + 4.0).sqrt() - s)
            }
            DetectorFilter::LowPass { .. } => HOLD_F_MIN_HZ,
            DetectorFilter::HighPass { f0_hz } => HIGH_PASS_LOW_SIDE * f0_hz,
            DetectorFilter::Free { low_hz, high_hz } => FREE_LOW_SIDE * low_hz.min(high_hz),
        };
        if f.is_nan() {
            HOLD_F_MIN_HZ
        } else {
            f.max(HOLD_F_MIN_HZ)
        }
    }

    /// The hold window in samples at `fs`: one period of [`DetectorFilter::low_side_hz`], at
    /// least [`HOLD_MIN_SAMPLES`].
    pub fn window_samples(&self, fs: f64) -> usize {
        let w = fs / self.low_side_hz();
        if w.is_finite() && w > HOLD_MIN_SAMPLES as f64 {
            // `w` ≤ fs / 20 Hz, so this cannot overflow; `as` saturates in any case.
            w.ceil() as usize
        } else {
            HOLD_MIN_SAMPLES
        }
    }

    /// The filter's sections at `fs` and how many of them run (1 or 2; the second is the
    /// identity when only one runs).
    pub fn sections(&self, fs: f64) -> ([Biquad; 2], usize) {
        match *self {
            DetectorFilter::BandPass { f0_hz, q } => {
                ([band_pass(f0_hz, q, fs), Biquad::IDENTITY], 1)
            }
            DetectorFilter::LowPass { f0_hz } => {
                ([low_pass(f0_hz, SHELF_DETECTOR_Q, fs), Biquad::IDENTITY], 1)
            }
            DetectorFilter::HighPass { f0_hz } => (
                [high_pass(f0_hz, SHELF_DETECTOR_Q, fs), Biquad::IDENTITY],
                1,
            ),
            DetectorFilter::Free { low_hz, high_hz } => (
                [high_pass(low_hz, FREE_Q, fs), low_pass(high_hz, FREE_Q, fs)],
                2,
            ),
        }
    }

    /// The filter's magnitude in dB at `f` Hz, sample rate `fs` (for tests and displays).
    pub fn magnitude_db(&self, fs: f64, f: f64) -> f64 {
        let (sections, n) = self.sections(fs);
        let w = 2.0 * PI * f / fs;
        let sq: f64 = sections.iter().take(n).map(|s| s.magnitude_sq(w)).product();
        10.0 * sq.log10()
    }
}

fn clamp_corner(hz: f64, fallback: f64) -> f64 {
    if hz.is_nan() {
        fallback
    } else {
        hz.clamp(CORNER_MIN_HZ, CORNER_MAX_HZ)
    }
}

/// `(cos w0, sin w0)` with `f0` held to 1 Hz … [`F_MAX_RATIO`] × fs.
fn angle(f0: f64, fs: f64) -> (f64, f64) {
    // `min` then `max`, not `clamp`: `clamp` panics when fs is NaN or below 2.04 Hz.
    let f0 = f0.min(F_MAX_RATIO * fs).max(1.0);
    let (s, c) = (2.0 * PI * f0 / fs).sin_cos();
    (c, s)
}

/// RBJ band-pass, constant 0 dB peak gain.
fn band_pass(f0: f64, q: f64, fs: f64) -> Biquad {
    let (c, s) = angle(f0, fs);
    let alpha = s / (2.0 * q);
    let a0 = 1.0 + alpha;
    Biquad {
        b0: alpha / a0,
        b1: 0.0,
        b2: -alpha / a0,
        a1: -2.0 * c / a0,
        a2: (1.0 - alpha) / a0,
    }
}

/// RBJ low-pass.
fn low_pass(f0: f64, q: f64, fs: f64) -> Biquad {
    let (c, s) = angle(f0, fs);
    let alpha = s / (2.0 * q);
    let a0 = 1.0 + alpha;
    let b = (1.0 - c) / a0;
    Biquad {
        b0: 0.5 * b,
        b1: b,
        b2: 0.5 * b,
        a1: -2.0 * c / a0,
        a2: (1.0 - alpha) / a0,
    }
}

/// RBJ high-pass.
fn high_pass(f0: f64, q: f64, fs: f64) -> Biquad {
    let (c, s) = angle(f0, fs);
    let alpha = s / (2.0 * q);
    let a0 = 1.0 + alpha;
    let b = (1.0 + c) / a0;
    Biquad {
        b0: 0.5 * b,
        b1: -b,
        b2: 0.5 * b,
        a1: -2.0 * c / a0,
        a2: (1.0 - alpha) / a0,
    }
}

/// Sliding maximum over [`HOLD_SUB_WINDOWS`] finished sub-windows plus the running one.
///
/// Per sample it keeps only the running sub-window's largest linked sample with its two
/// neighbours (one compare); the sine fit ([`sample_peak_sq`]) runs once, when the sub-window
/// closes, and on the running one when the level is read. The largest sample over the held
/// span is a local maximum unless it sits at the span's very edge, so a steady tone still reads
/// its true peak.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PeakHold {
    /// Samples per sub-window (≥ 1).
    sub_len: usize,
    /// Samples in the running sub-window so far.
    count: usize,
    /// The running sub-window's largest sample `[before, centre, after]` and its `|centre|`.
    running: [f64; 3],
    running_abs: f64,
    /// The finished sub-windows' squared peaks, oldest first.
    done: [f64; HOLD_SUB_WINDOWS],
}

impl PeakHold {
    const fn new() -> PeakHold {
        PeakHold {
            sub_len: HOLD_MIN_SAMPLES / HOLD_SUB_WINDOWS,
            count: 0,
            running: [0.0; 3],
            running_abs: 0.0,
            done: [0.0; HOLD_SUB_WINDOWS],
        }
    }

    /// Sub-windows of `window / HOLD_SUB_WINDOWS` samples (rounded up), so the finished ones span at least
    /// one window. Takes effect from the next sub-window; held values are kept.
    fn set_window(&mut self, window: usize) {
        self.sub_len = window.div_ceil(HOLD_SUB_WINDOWS).max(1);
    }

    /// One sample's loudest channel: `[before, centre, after]` and `|centre|` (a NaN `abs`
    /// compares false and is ignored).
    #[inline]
    fn push(&mut self, triple: [f64; 3], abs: f64) {
        if abs > self.running_abs {
            self.running_abs = abs;
            self.running = triple;
        }
        self.count += 1;
        if self.count >= self.sub_len {
            let [before, centre, after] = self.running;
            self.done.rotate_left(1);
            if let Some(last) = self.done.last_mut() {
                *last = sample_peak_sq(before, centre, after);
            }
            self.running = [0.0; 3];
            self.running_abs = 0.0;
            self.count = 0;
        }
    }

    /// The held squared peak.
    fn held(&self) -> f64 {
        let [before, centre, after] = self.running;
        self.done
            .iter()
            .fold(sample_peak_sq(before, centre, after), |m, &v| m.max(v))
    }

    fn clear(&mut self) {
        let sub_len = self.sub_len;
        *self = PeakHold::new();
        self.sub_len = sub_len;
    }
}

/// One dynamic band's level detector: the filter per channel (up to
/// [`MAX_CHANNELS`]), the channel link and the peak hold.
///
/// Per control chunk a processor calls [`Detector::configure`] while the band's frequency, Q,
/// shape, Free corners or the sample rate move, runs [`Detector::process`] on each sub-range
/// of the input as it arrives, and reads [`Detector::level_db`] at the chunk boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Detector {
    filter: Option<DetectorFilter>,
    sections: [Biquad; 2],
    active: usize,
    /// Per channel: the TDF-II state `[s1, s2]` of each section, then the last two filtered
    /// samples `[y(n−2), y(n−1)]` for the peak estimate.
    state: [[[f64; 2]; 3]; MAX_CHANNELS],
    hold: PeakHold,
}

impl Default for Detector {
    fn default() -> Self {
        Detector::new()
    }
}

impl Detector {
    /// A detector that passes nothing yet (level [`LEVEL_FLOOR_DB`]) until configured.
    pub const fn new() -> Detector {
        Detector {
            filter: None,
            sections: [Biquad::IDENTITY; 2],
            active: 0,
            state: [[[0.0; 2]; 3]; MAX_CHANNELS],
            hold: PeakHold::new(),
        }
    }

    /// Designs `filter` at `fs` and sizes the hold window. Filter state is kept while the
    /// filter's kind stays the same (a gliding frequency or Q) and cleared when it changes
    /// (Free on / off, a shape change between kinds); the held level is kept.
    pub fn configure(&mut self, filter: DetectorFilter, fs: f64) {
        let same_kind = self
            .filter
            .is_some_and(|old| std::mem::discriminant(&old) == std::mem::discriminant(&filter));
        if !same_kind {
            self.state = [[[0.0; 2]; 3]; MAX_CHANNELS];
        }
        let (sections, active) = filter.sections(fs);
        self.sections = sections;
        self.active = active;
        self.filter = Some(filter);
        self.hold.set_window(filter.window_samples(fs));
    }

    /// The filter last configured.
    pub const fn filter(&self) -> Option<DetectorFilter> {
        self.filter
    }

    /// Runs samples `range` of every channel (at most [`MAX_CHANNELS`]; missing samples are
    /// skipped) through the filter, links them and feeds the hold. Before
    /// [`Detector::configure`] nothing is heard.
    pub fn process<C: AsRef<[f32]>>(&mut self, channels: &[C], range: Range<usize>) {
        self.run::<C, false>(channels, range);
    }

    /// [`Detector::process`] on a key: a non-finite sample reads as silence (0.0).
    pub fn process_key<C: AsRef<[f32]>>(&mut self, channels: &[C], range: Range<usize>) {
        self.run::<C, true>(channels, range);
    }

    fn run<C: AsRef<[f32]>, const KEY: bool>(&mut self, channels: &[C], range: Range<usize>) {
        let [first, second] = self.sections;
        let two = self.active >= 2;
        if self.active == 0 {
            return;
        }
        for n in range {
            // The louder channel's sample (one sample back) with its two neighbours.
            let mut loudest = [0.0f64; 3];
            let mut loudest_abs = 0.0f64;
            for (channel, state) in channels.iter().zip(self.state.iter_mut()) {
                let Some(&x) = channel.as_ref().get(n) else {
                    continue;
                };
                let x = if KEY && !x.is_finite() { 0.0 } else { x };
                let [s0, s1, prev] = state;
                let mut y = tdf2(&first, s0, f64::from(x));
                if two {
                    y = tdf2(&second, s1, y);
                }
                let [before, centre] = *prev;
                // A NaN compares false: it never becomes the loudest.
                if centre.abs() > loudest_abs {
                    loudest_abs = centre.abs();
                    loudest = [before, centre, y];
                }
                *prev = [centre, y];
            }
            self.hold.push(loudest, loudest_abs);
        }
    }

    /// The held peak in dBFS, never below [`LEVEL_FLOOR_DB`].
    pub fn level_db(&self) -> f64 {
        (10.0 * self.hold.held().log10()).max(LEVEL_FLOOR_DB)
    }

    /// Zeroes filter state below 1e-20 (denormals); `false` if any state is non-finite, in which
    /// case the caller resets every piece of the band's dynamics ([`Detector::reset`] here).
    pub fn flush(&mut self) -> bool {
        let mut finite = true;
        for z in self.state.iter_mut().flatten().flatten() {
            finite &= z.is_finite();
            if z.abs() < DENORMAL_FLOOR {
                *z = 0.0;
            }
        }
        finite
    }

    /// Clears the filter state and the held level (the filter stays configured).
    pub fn reset(&mut self) {
        self.state = [[[0.0; 2]; 3]; MAX_CHANNELS];
        self.hold.clear();
    }
}

/// The squared peak around the filtered sample `centre`, with `before` and `after` its
/// neighbours (so the detector reads one sample late).
///
/// Where `|centre|` is a local maximum the peak between the samples is estimated by the sine
/// through the three samples: for `y(n) = A·sin(θn + φ)`,
/// `A² = (y(n)² − y(n−1)·y(n+1)) · 4y(n)² / (4y(n)² − (y(n−1) + y(n+1))²)`, exact for any
/// steady tone at any frequency and phase (a plain sample maximum reads a tone at fs/4 up to
/// 3 dB low). The estimate is never below `centre²` and is capped at [`PEAK_FIT_MAX`] ×
/// `centre²` (+3.01 dB, the largest a steady tone needs at a local maximum), so a signal that
/// is not a tone cannot over-read by more. Elsewhere the value is `centre²`.
#[inline]
fn sample_peak_sq(before: f64, centre: f64, after: f64) -> f64 {
    let c2 = centre * centre;
    if centre.abs() < before.abs() || centre.abs() < after.abs() {
        return c2;
    }
    let sum = before + after;
    let den = 4.0 * c2 - sum * sum;
    if den > 0.0 {
        let fit = (c2 - before * after) * 4.0 * c2 / den;
        fit.min(PEAK_FIT_MAX * c2).max(c2)
    } else {
        c2
    }
}

/// The sine fit raises a local maximum by at most this factor in power: a tone's peak lies at
/// most 45° of its phase from the sample nearest it in `|y|` (at fs/4), and 1/cos²(45°) = 2.
/// The `1e-9` keeps rounding from clipping that exact case.
pub const PEAK_FIT_MAX: f64 = 2.0 * (1.0 + 1e-9);

/// One TDF-II step.
#[inline]
fn tdf2(s: &Biquad, z: &mut [f64; 2], x: f64) -> f64 {
    let [z0, z1] = z;
    let y = s.b0 * x + *z0;
    *z0 = s.b1 * x - s.a1 * y + *z1;
    *z1 = s.b2 * x - s.a2 * y;
    y
}
