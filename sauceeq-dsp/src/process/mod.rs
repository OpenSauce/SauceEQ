//! The real-time EQ: up to
//! [`MAX_BANDS`] bands of matched cascades
//! (`filter::design(band, Design::Matched, fs)`) on up to [`MAX_CHANNELS`]
//! channels, in place. Its magnitude response is `response::magnitude_db`:
//! what is drawn is what is heard (tests/processor_response.rs).
//!
//! **Arithmetic: `f64` coefficients and state, Transposed Direct Form II;
//! `f32` in and out.** An engineering choice:
//! low-frequency, high-Q sections at 96 kHz put poles within ~1e-4 of the
//! unit circle, where `f32` coefficients and state lose the response.
//!
//! **Click-free updates** (timing UNVERIFIED):
//! - continuous parameters (freq in log2 Hz, gain in dB, Q in ln, the slope
//!   as the host index 0…9 of [`SLOPE_NODES`]) glide on a one-pole stepped once
//!   per [`CHUNK`] samples, with one re-design per chunk per moving band; once
//!   every parameter has snapped, the coefficients are `design(target)`
//!   verbatim and re-design stops. A slope jump sweeps every slope between;
//! - while a slope glides, each chunk's design keeps the filter state section
//!   by section ([`Structure`]): on a 6 dB/oct step change (a section born,
//!   gone or realised in another form) every section's state is re-derived
//!   from its last two input and output samples, recorded at each chunk's end;
//!   where the sections themselves change (the ladders' end, a Notch / Band
//!   Pass birth with bw ≥ 2, a Bell's regrouped ζ = 1 crossing) the glide
//!   crossfades from the last design to the new one and goes on gliding;
//! - a slope jump towards a gentler slope ([`JUMP_INDEX`]) crossfades instead (never on an Even
//!   Tilt, which has no slope: its slope changes re-design in place), except while a slope drag is live ([`EqProcessor::set_slope_drag`]): then the slope glides no faster than
//!   [`DRAG_SLEW`]` · f0 / 100` index/s and never crossfades (#40);
//! - topology changes (shape, used, enabled, supported, Brickwall ↔ a slope)
//!   crossfade the band's old output to the new one, linear and equal-gain
//!   (the two paths are correlated; equal-power would add +3 dB mid-fade). A
//!   topology change during a fade is held (latest wins) and starts at the
//!   sample the fade ends; continuous changes during a fade move the new set
//!   only (a structure change the glide reaches then waits for the fade's end).
//!
//! **Solo** ([`EqProcessor::set_solo`]):
//! while a band is soloed the output is a copy of each chunk's input run
//! through [`solo_listen_band`] of that band, on one extra path with the same
//! glide and crossfade, mixed with the EQ's output by an integer counter
//! stepped once per sample over the topology fade length. The 24 bands keep
//! running, so the return to the EQ is click-free and, once the counter is
//! back at 0, bit-exact.
//!
//! **Auto Gain's law** ([`auto_gain`]): `set_band` only
//! marks the band; [`EqProcessor::auto_gain_target`] evaluates the marked bands and returns the
//! linear target gain; `process` never evaluates it and does not apply it (the plug-in does).
//!
//! **Dynamic bands** ([`EqProcessor::set_dynamics`]): once per chunk a dynamic band reads its
//! detector (fed with the plug-in's input, or the key, never the cascade), steps its move `g`
//! and designs at its effective gain (`set_band`'s gain + the designed move, held to ±30 dB)
//! whenever the glide moves or `g` differs from the designed move. The designed move follows `g`
//! at most `6 · 16 / τp` dB per chunk, `τp` the design's slowest pole time constant in samples
//! (the onset bound), and a move across a Bell's regrouping boundary lands on its new side
//! first; with `g` and the designed move back at 0.0 the band is the static band bit for bit
//! (`dynamic.rs`).
//!
//! Real-time rules: no allocation, lock, I/O or panic path after [`EqProcessor::new`];
//! state below 1e-20 is flushed after every block (denormal-safe without FTZ),
//! non-finite state zeroes the band.
#![deny(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

pub mod auto_gain;
#[cfg(test)]
mod bit_exact;
mod dynamic;
#[cfg(test)]
mod dynamic_tests;
#[cfg(test)]
mod reference;
mod solo;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod timing;

pub use dynamic::DynamicReadout;
pub use solo::solo_listen_band;

// The slope map is the band's (#41): `slope_index` gives a brickwall cut 10 (it never glides:
// Brickwall ↔ a slope crossfades); `slope_from_index` only ever sees a glide's index, 0 … 9
// (both ends a dB/oct slope; a brickwall's index is snapped, `retarget`).
use crate::band::{
    BandParams, Dynamics, MAX_BANDS, SLOPE_INDEX_DB, Shape, Slope, slope_from_index, slope_index,
};
use crate::dynamics::{DEPTH_MAX, DEPTH_MIN};
use crate::filter::{self, Biquad, Cache, Design, MAX_SECTIONS, Sections, Unsupported};
use dynamic::{BandDynamics, Pass, PoleTrend, Tuning};
use std::ops::Range;

/// Most channels the processor keeps state for; extra channels pass through.
pub const MAX_CHANNELS: usize = 2;

/// Control-rate chunk in samples: smoothers step and re-design once per chunk.
// UNVERIFIED (no outside timing reference).
pub const CHUNK: usize = 16;

/// Smoother time constant in seconds (k = exp(−CHUNK/(τ·fs)) per chunk).
// UNVERIFIED (no outside timing reference).
pub const SMOOTH_TAU_S: f64 = 0.020;

/// Topology crossfade length in seconds.
// UNVERIFIED (no outside timing reference).
pub const FADE_S: f64 = 0.010;

/// Snap distances: [octaves (log2 Hz), dB, ln Q, slope index].
// UNVERIFIED (no outside timing reference); the slope's 0.01 index from the
// 20-FRACSLOPE note §3 (≈ 7 τ for a 6 → 96 jump).
const SNAP: [f64; 4] = [1e-4, 1e-3, 1e-4, 1e-2];

/// The slope at each whole host index 0…9 in dB/oct (the fixed list without
/// Brickwall); between two the slope is linear in the index (20-FRACSLOPE
/// note §4.1). The slope glides in this index: the band's own map
/// ([`slope_index`], [`slope_from_index`]), so the processor and the host index agree.
pub const SLOPE_NODES: [f64; 10] = SLOPE_INDEX_DB;

/// The smallest slope jump towards a gentler slope (either way on a Bell; in index) that
/// crossfades instead of gliding (`Band::jumps`; never on an Even Tilt: it has no slope). Measured on picks from 96 dB/oct at 48 kHz, Q 1, the
/// glide's swell over both static levels: 0.5 index (96 → 84) 0.58 / 0.84 dB (Low Cut / Band
/// Pass) at 100 Hz, 1.34 / 2.07 dB at 30 Hz; 1 index (96 → 72) 1.39 / 2.23 dB at 100 Hz.
pub const JUMP_INDEX: f64 = 0.5;

/// While a slope drag is live ([`EqProcessor::set_slope_drag`]) the heard slope moves at most
/// `DRAG_SLEW · f0 / 100 Hz` index per second, either way, and never crossfades (#40).
/// A fast fall of a steep filter's slope lets out what its sections hold; measured with drags
/// 96 ↔ 6 (Bell 12) in 0.1 – 0.5 s at f0 30 / 100 / 200 / 1000 Hz, Q 1, the worst window over
/// the static levels at the host's slopes: 8 → +0.88 dB (Band Pass down, 100 Hz) at 44.1 / 48 /
/// 96 kHz, 12 → +1.27, 16 → +1.69 (the crossfade the drag replaced: +19.7 dB, a Low Cut's stop
/// band at 200 Hz). The cost: a full drag settles 8 / (0.08·f0) s after it starts, 3.3 s at
/// 30 Hz, 1 s at 100 Hz.
pub const DRAG_SLEW: f64 = 8.0;

/// State magnitudes below this are zeroed after each block (ARCHITECTURE §4).
const DENORMAL_FLOOR: f64 = 1e-20;

// Provisional constants pinned to the spec's values.
const _: () = assert!(CHUNK == 16 && SMOOTH_TAU_S > 0.0199 && SMOOTH_TAU_S < 0.0201);
const _: () = assert!(FADE_S > 0.0099 && FADE_S < 0.0101 && DENORMAL_FLOOR == 1e-20);
const _: () = assert!(SNAP[0] == 1e-4 && SNAP[1] == 1e-3 && SNAP[2] == 1e-4 && SNAP[3] == 1e-2);
const _: () = assert!(JUMP_INDEX == 0.5 && DRAG_SLEW == 8.0);
const _: () = assert!(SLOPE_NODES[1] == 6.0 && SLOPE_NODES[6] == 36.0 && SLOPE_NODES[9] == 96.0);

/// The design every band runs.
// Matched for every family.
const DESIGN: Design = Design::Matched;

/// Sample rate before the first valid `set_sample_rate`.
const FALLBACK_FS: f64 = 48_000.0;

type State = [[f64; 2]; MAX_SECTIONS];

/// Samples of history kept per node.
const HIST: usize = 4;

/// Each channel's signal at the cascade's nodes (0 = the input, `k + 1` = section `k`'s
/// output), the last [`HIST`] samples `[x[n−1], x[n−2], …]`.
type History = [[f64; HIST]; MAX_SECTIONS + 1];

/// What a section set computes: the shape and the slope it is designed at. `Off` = unused,
/// disabled or unsupported: audio passes through unchanged and the band costs nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Topology {
    Off,
    On(Shape, Slope),
}

/// Whether the active set can glide from `a` to `b` (same shape; Brickwall stays Brickwall),
/// else the band crossfades.
fn glides(a: Topology, b: Topology) -> bool {
    match (a, b) {
        (Topology::Off, Topology::Off) => true,
        (Topology::On(sa, la), Topology::On(sb, lb)) => {
            sa == sb && (la == Slope::Brickwall) == (lb == Slope::Brickwall)
        }
        _ => false,
    }
}

/// How a design's sections hang together, as far as a glide's state can follow them.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Structure {
    /// A brickwall cut: its own filter.
    Brickwall,
    /// A cut below 6 dB/oct, a Band Pass below 12: the ladders (`prototype::cut_ladder`,
    /// `band_ladder_between`), the same sections all the way.
    Ladder,
    /// Every other design. `step`: the 6 dB/oct bracket of the slope, `2·m` on step `m`,
    /// `2·m + 1` between `m` and `m + 1` (a Notch below 12 dB/oct is the 12). `pre`: a Bell
    /// between 12 → 18, 36 → 42, 60 → 66 or 84 → 90 (or on the lower step) whose merged
    /// root pair still has ζ > 1 (`between::bell`).
    Graded { step: u32, pre: bool },
}

/// The slope's 6 dB/oct bracket (`Structure::Graded`'s `step`) and the real order.
fn bracket(slope: f32) -> (u32, f64) {
    let n = filter::prototype::order_for_slope(slope).unwrap_or(0.0);
    let m = n.floor();
    let step = 2 * m as u32 + u32::from(n != m);
    (step, n)
}

/// The structure of `p`'s design (`p` is designable).
fn structure(p: &BandParams) -> Structure {
    let Slope::DbPerOct(s) = p.slope else {
        return Structure::Brickwall;
    };
    let ladder = match p.shape {
        Shape::LowCut | Shape::HighCut => s < 6.0,
        Shape::BandPass => s < 12.0,
        _ => false,
    };
    if ladder {
        return Structure::Ladder;
    }
    match p.shape {
        Shape::FlatTilt => Structure::Graded {
            step: 0,
            pre: false,
        },
        Shape::Notch => Structure::Graded {
            step: bracket(s.max(12.0)).0,
            pre: false,
        },
        Shape::Bell => {
            let (step, n) = bracket(s);
            Structure::Graded {
                step,
                pre: bell_merge(p, n).is_some_and(|(pre, _)| pre),
            }
        }
        _ => Structure::Graded {
            step: bracket(s).0,
            pre: false,
        },
    }
}

/// A Bell at the real order `n` inside a merge segment (`m` → `m + 1`, `m` = 2, 6, 10, 14:
/// node a's real root merges with a pad root into node b's last pair, `between::interpolate`):
/// whether the merged pair still has ζ > 1, and whether its ζ = 1 crossing regroups the
/// sections (`bw·ρ ≥ 2` there; below, both forms are the same two sections). The slots as
/// `between::bell_node` builds them; `bell_merge_matches_the_prototype` (process tests) pins
/// this against the live prototype.
fn bell_merge(p: &BandParams, n: f64) -> Option<(bool, bool)> {
    use filter::prototype::{bell_section_q, eased_order, half_order_18_damping};
    let order = eased_order(n, 1.0);
    let m = order.floor();
    let alpha = order - m;
    let m = m as usize;
    if m % 4 != 2 || m >= 16 {
        return None;
    }
    let gain = p.gain_db.abs();
    let ln_g = gain * std::f64::consts::LN_10 / 20.0;
    let from_e = 0.5 / m as f64;
    let from_z = (from_e * ln_g).cosh();
    let to_e = 1.0 / (m + 2) as f64;
    let to_z = if m == 2 {
        half_order_18_damping(gain)
    } else {
        (std::f64::consts::PI * (2 * (m / 4) + 1) as f64 / (m + 1) as f64).sin()
    };
    let zeta = (1.0 - alpha) * from_z + alpha * to_z;
    let at = ((from_z - 1.0) / (from_z - to_z)).clamp(0.0, 1.0);
    let rho = (((1.0 - at) * from_e + at * to_e) * ln_g).exp();
    Some((zeta > 1.0, rho / bell_section_q(p.q) >= 2.0))
}

/// How the active set's state follows a glide's chunk from one structure to another
/// ([`Path::replace`]). Every section continues an old one, or a run of old ones: its
/// state is re-derived from their input and output history ([`Path::replace`]).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    /// Same sections: state kept.
    Keep,
    /// A step crossed (a section born, gone or realised in another form): section `k`
    /// continues old section `k` (a newborn one an identity at the old output).
    Step,
    /// A Notch / Band Pass birth (N = 2j + 1, the newborn pair's zero section goes in at
    /// `at`, ahead of the section that was there): up, sections `at`, `at + 1` continue old
    /// section `at`; down, section `at` continues old `at`, `at + 1`; the rest shift by one.
    Birth { at: usize, up: bool },
    /// A Bell's merged pair crossing ζ = 1 where the sections regroup (`bell_merge`): its two
    /// sections, the last, continue the old last two together.
    Regroup,
    /// A cut or Band Pass leaving its ladder upwards (N = 1): the new sections continue
    /// the whole old cascade.
    LadderEnd,
    /// Into a ladder (downwards through N = 1): the ladder's sections, none like the old
    /// ones and with poles far below f0 (Band Pass: down to f0/(5793·bw)), start at rest —
    /// a state re-derived from another cascade's signals would ring for seconds.
    LadderStart,
}

impl Change {
    /// Whether the change also crossfades from the last design (`now` the new params): the
    /// ladders' end both ways (the ladder's sections are not the step's), a Bell regroup,
    /// a Notch / Band Pass birth where bw ≥ 2 (the newborn zero section is no identity,
    /// review C2). The incoming set starts from the re-derived state all the same.
    fn fades(self, now: &BandParams) -> bool {
        match self {
            Change::Keep | Change::Step => false,
            Change::Birth { .. } => 1.0 / filter::prototype::band_q(now.q) >= 2.0,
            Change::Regroup | Change::LadderEnd | Change::LadderStart => true,
        }
    }
}

/// The change from a design of structure `from` to `now`'s (structure `to`), and whether
/// it crossfades.
fn change(from: Structure, to: Structure, now: &BandParams) -> (Change, bool) {
    let c = match (from, to) {
        _ if from == to => Change::Keep,
        (Structure::Ladder, Structure::Graded { .. }) => Change::LadderEnd,
        (Structure::Graded { .. }, Structure::Ladder) => Change::LadderStart,
        (Structure::Graded { step: a, pre: pa }, Structure::Graded { step: b, pre: pb }) => {
            // Notch / Band Pass births: N = 2j + 1 (12, 36, 60, 84 dB/oct, step code 8j + 4).
            let (lo, hi) = (a.min(b), a.max(b));
            let birth = (0..4u32).find(|j| lo <= 8 * j + 4 && 8 * j + 4 < hi);
            let regroups = pa != pb
                && matches!(now.slope, Slope::DbPerOct(s)
                    if bell_merge(now, bracket(s).1).is_some_and(|(_, regroups)| regroups));
            match (now.shape, birth) {
                _ if regroups => Change::Regroup,
                (Shape::Notch | Shape::BandPass, Some(j)) => Change::Birth {
                    at: 2 * j as usize,
                    up: b > a,
                },
                _ if a == b => Change::Keep,
                _ => Change::Step,
            }
        }
        // A brickwall's own filter (never glided into: `glides`).
        _ => Change::LadderStart,
    };
    (c, c.fades(now))
}

/// The fixed step count of a boundary-first regroup's bisection: 24 halvings of
/// a move step of at most 60 dB leave the boundary found to 4e-6 dB.
const BISECT_STEPS: usize = 24;
const _: () = assert!(BISECT_STEPS == 24);

/// The smallest `1 − |p|` the pole scan uses: a pole on or past the unit circle (rounding)
/// or a non-finite section reads as this, never as a division by ≤ 0.
const POLE_GAP_MIN: f64 = 1e-9;
const _: () = assert!(POLE_GAP_MIN == 1e-9);

/// The slowest pole's time constant in samples, `1 / (1 − |p|max)` (1.0 for no sections or
/// identities), the onset bound's `τp`. Per section (poles of `z² + a1·z + a2`): a
/// complex pair has `|p| = √a2`, a real pair `(|a1| + √(a1² − 4·a2)) / 2`, which a first-order
/// section (`a2 = 0`) reads as `|a1|`.
fn pole_tau(sections: &[Biquad]) -> f64 {
    let mut r_max = 0.0f64;
    for s in sections {
        let d = s.a1 * s.a1 - 4.0 * s.a2;
        let r = if d < 0.0 {
            s.a2.sqrt()
        } else {
            0.5 * (s.a1.abs() + d.sqrt())
        };
        // A non-finite section reads as the unit circle.
        r_max = r_max.max(if r.is_finite() { r.min(1.0) } else { 1.0 });
    }
    1.0 / (1.0 - r_max).max(POLE_GAP_MIN)
}

/// The TDF-II state of `s` after its inputs `x` and outputs `y` (`[n−1, n−2, …]`):
/// `z1 = b1·x1 − a1·y1 + b2·x2 − a2·y2`, `z2 = b2·x1 − a2·y1`.
fn tdf2_state(s: &Biquad, x: &[f64; HIST], y: &[f64; HIST]) -> [f64; 2] {
    let [x1, x2, ..] = *x;
    let [y1, y2, ..] = *y;
    [
        s.b1 * x1 - s.a1 * y1 + s.b2 * x2 - s.a2 * y2,
        s.b2 * x1 - s.a2 * y1,
    ]
}

/// The signal `v` between `a` and `b` (in cascade) whose last four samples make `a` map
/// `x` to `v` and `b` map `v` to `y` at `n−1` and `n−2`: the four difference equations
/// solved for `v[n−1 … n−4]` (Gaussian elimination, partial pivoting). `None` when they have
/// no single solution (`a`'s poles on `b`'s zeros).
fn split(a: &Biquad, b: &Biquad, x: &[f64; HIST], y: &[f64; HIST]) -> Option<[f64; HIST]> {
    let [x1, x2, x3, x4] = *x;
    let [y1, y2, y3, y4] = *y;
    let mut m = [
        [1.0, a.a1, a.a2, 0.0, a.b0 * x1 + a.b1 * x2 + a.b2 * x3],
        [0.0, 1.0, a.a1, a.a2, a.b0 * x2 + a.b1 * x3 + a.b2 * x4],
        [b.b0, b.b1, b.b2, 0.0, y1 + b.a1 * y2 + b.a2 * y3],
        [0.0, b.b0, b.b1, b.b2, y2 + b.a1 * y3 + b.a2 * y4],
    ];
    let scale = m.iter().flatten().fold(0.0f64, |s, v| s.max(v.abs()));
    for col in 0..HIST {
        let pivot = (col..HIST).max_by(|&i, &j| {
            let at = |r: usize| m.get(r).and_then(|r| r.get(col)).map_or(0.0, |v| v.abs());
            at(i).total_cmp(&at(j))
        })?;
        m.swap(col, pivot);
        let p = *m.get(col)?.get(col)?;
        if p.abs() <= 1e-12 * scale || p.is_nan() {
            return None;
        }
        let row = *m.get(col)?;
        for (r, other) in m.iter_mut().enumerate() {
            if r == col {
                continue;
            }
            let f = other.get(col).copied().unwrap_or(0.0) / p;
            for (o, v) in other.iter_mut().zip(row) {
                *o -= f * v;
            }
        }
    }
    let mut v = [0.0; HIST];
    for (i, out) in v.iter_mut().enumerate() {
        let r = m.get(i)?;
        *out = r.get(HIST)? / r.get(i)?;
    }
    v.iter().all(|v| v.is_finite()).then_some(v)
}

/// One section set with its per-channel state.
#[derive(Clone, Copy, Debug)]
struct Path {
    topology: Topology,
    /// The structure of the design `sections` holds (meaningful when on).
    structure: Structure,
    sections: Sections,
    state: [State; MAX_CHANNELS],
    /// Each channel's node signals at the end of the last range run.
    hist: [History; MAX_CHANNELS],
    /// `hist` belongs to `sections`' cascade (a range has run since the set was made).
    hist_valid: bool,
    /// A per-sample coefficient ramp into `sections` (a moving dynamic band's `Keep`).
    ramp: Ramp,
}

/// A coefficient ramp: at ramp sample `r` (0-based) each section runs
/// `new + (from − new)·(1 − w)`, `w = (r + 1) / len`, so the last sample runs `new` exactly.
/// `len == 0`: no ramp, the set runs `sections` as they are.
#[derive(Clone, Copy, Debug)]
struct Ramp {
    from: [Biquad; MAX_SECTIONS],
    /// Samples run (once per sample, whatever the channel count).
    pos: usize,
    len: usize,
}

impl Ramp {
    const NONE: Ramp = Ramp {
        from: [Biquad::IDENTITY; MAX_SECTIONS],
        pos: 0,
        len: 0,
    };

    /// `1 − w` at ramp sample `r` (`len > 0`): 0.0 from the last sample on.
    fn left(&self, r: usize) -> f64 {
        1.0 - (r + 1).min(self.len) as f64 / self.len as f64
    }

    /// [`Ramp::left`] at ramp samples `pos …` for a run of up to [`CHUNK`] samples: computed
    /// once per run for every section (one division per sample, not per sample and section).
    fn lefts(&self) -> [f64; CHUNK] {
        let mut u = [0.0; CHUNK];
        for (j, v) in u.iter_mut().enumerate() {
            *v = self.left(self.pos + j);
        }
        u
    }

    /// Section `new` at ramp sample `r`, `d` = `from − new`.
    fn at(&self, new: &Biquad, d: &Biquad, r: usize) -> Biquad {
        Ramp::at_left(new, d, self.left(r))
    }

    /// Section `new` with `u` = [`Ramp::left`] of `d` = `from − new` left.
    fn at_left(new: &Biquad, d: &Biquad, u: f64) -> Biquad {
        if u == 0.0 {
            return *new;
        }
        Biquad {
            b0: new.b0 + d.b0 * u,
            b1: new.b1 + d.b1 * u,
            b2: new.b2 + d.b2 * u,
            a1: new.a1 + d.a1 * u,
            a2: new.a2 + d.a2 * u,
        }
    }
}

/// `a − b`, coefficient by coefficient.
fn minus(a: &Biquad, b: &Biquad) -> Biquad {
    Biquad {
        b0: a.b0 - b.b0,
        b1: a.b1 - b.b1,
        b2: a.b2 - b.b2,
        a1: a.a1 - b.a1,
        a2: a.a2 - b.a2,
    }
}

/// `h` ← the last [`HIST`] samples of `buf`, newest first (a shorter `buf` shifts the
/// older ones along).
fn record(h: &mut [f64; HIST], buf: &[f64]) {
    if let [.., d, c, b, a] = *buf {
        *h = [a, b, c, d];
        return;
    }
    for &v in buf {
        h.rotate_right(1);
        if let Some(newest) = h.first_mut() {
            *newest = v;
        }
    }
}

impl Path {
    const OFF: Path = Path {
        topology: Topology::Off,
        structure: Structure::Ladder,
        sections: Sections::EMPTY,
        state: [[[0.0; 2]; MAX_SECTIONS]; MAX_CHANNELS],
        hist: [[[0.0; HIST]; MAX_SECTIONS + 1]; MAX_CHANNELS],
        hist_valid: false,
        ramp: Ramp::NONE,
    };

    fn count(&self) -> usize {
        self.sections.as_slice().len()
    }

    /// The coefficients the set ran at its last sample: `sections`, or the ramp's value at
    /// its last run sample (`from` itself before the first).
    fn held(&self) -> [Biquad; MAX_SECTIONS] {
        let mut out = [Biquad::IDENTITY; MAX_SECTIONS];
        let r = self.ramp;
        for ((o, s), f) in out.iter_mut().zip(self.sections.as_slice()).zip(&r.from) {
            *o = match r.pos {
                _ if r.len == 0 => *s,
                0 => *f,
                pos => r.at(s, &minus(f, s), pos - 1),
            };
        }
        out
    }

    /// A `Keep` re-design that ramps: `sections` come in over `len` samples from the
    /// coefficients the set holds now (state kept, [`Path::replace`]). A held section that is
    /// the identity (a gain shape at 0 dB designs it) ramps from the identity written over
    /// the new section's poles, `b = a = [1, a1, a2]`: the same response and the same (zero)
    /// state, so only the zeros move. From `[1, 0, 0]` the poles would sweep out from the
    /// origin, and the response in between is no blend of the two (b2: −28.5 dB against
    /// −52 dB for a first move of −0.75 dB).
    fn ramp_to(&mut self, sections: Sections, len: usize) {
        let mut from = self.held();
        for (f, s) in from.iter_mut().zip(sections.as_slice()) {
            if *f == Biquad::IDENTITY {
                *f = Biquad {
                    b0: 1.0,
                    b1: s.a1,
                    b2: s.a2,
                    ..*s
                };
            }
        }
        self.replace(sections, Change::Keep);
        self.ramp = Ramp { from, pos: 0, len };
    }

    /// `n` samples run (every channel): the ramp ends at its length.
    fn advance(&mut self, n: usize) {
        if self.ramp.len > 0 {
            self.ramp.pos = self.ramp.pos.saturating_add(n);
            if self.ramp.pos >= self.ramp.len {
                self.ramp.len = 0;
            }
        }
    }

    /// TDF-II cascade over `buf`, in place; records the node history. During a ramp the
    /// samples run ramp positions `pos …` (the caller advances once for all channels).
    fn run(&mut self, ch: usize, buf: &mut [f64]) {
        if self.ramp.len > 0 {
            self.run_ramp(ch, buf);
            return;
        }
        let (Some(state), Some(hist)) = (self.state.get_mut(ch), self.hist.get_mut(ch)) else {
            return;
        };
        let mut nodes = hist.iter_mut();
        if let Some(h) = nodes.next() {
            record(h, buf);
        }
        for ((s, z), h) in self
            .sections
            .as_slice()
            .iter()
            .zip(state.iter_mut())
            .zip(nodes)
        {
            let [mut z1, mut z2] = *z;
            for x in buf.iter_mut() {
                let y = s.b0 * *x + z1;
                z1 = s.b1 * *x - s.a1 * y + z2;
                z2 = s.b2 * *x - s.a2 * y;
                *x = y;
            }
            *z = [z1, z2];
            record(h, buf);
        }
    }

    /// [`Path::run`] during a ramp: each sample's coefficients from [`Ramp::at`].
    fn run_ramp(&mut self, ch: usize, buf: &mut [f64]) {
        let r = self.ramp;
        let lefts = r.lefts();
        let (Some(state), Some(hist)) = (self.state.get_mut(ch), self.hist.get_mut(ch)) else {
            return;
        };
        let mut nodes = hist.iter_mut();
        if let Some(h) = nodes.next() {
            record(h, buf);
        }
        let sections = self.sections.as_slice().iter().zip(&r.from);
        for (((s, f), z), h) in sections.zip(state.iter_mut()).zip(nodes) {
            let d = minus(f, s);
            let [mut z1, mut z2] = *z;
            for (j, x) in buf.iter_mut().enumerate() {
                let u = lefts.get(j).copied().unwrap_or_else(|| r.left(r.pos + j));
                let c = Ramp::at_left(s, &d, u);
                let y = c.b0 * *x + z1;
                z1 = c.b1 * *x - c.a1 * y + z2;
                z2 = c.b2 * *x - c.a2 * y;
                *x = y;
            }
            *z = [z1, z2];
            record(h, buf);
        }
    }

    /// [`Path::run_both`] during a ramp: each sample's coefficients computed once for both
    /// channels.
    fn run_both_ramp(&mut self, x0: &mut [f64], x1: &mut [f64]) {
        let r = self.ramp;
        let lefts = r.lefts();
        let [st0, st1] = &mut self.state;
        let [h0, h1] = &mut self.hist;
        let (mut n0, mut n1) = (h0.iter_mut(), h1.iter_mut());
        if let (Some(a), Some(b)) = (n0.next(), n1.next()) {
            record(a, x0);
            record(b, x1);
        }
        let states = st0.iter_mut().zip(st1.iter_mut());
        let sections = self.sections.as_slice().iter().zip(&r.from).zip(states);
        for (((s, f), (z0, z1)), (g0, g1)) in sections.zip(n0.zip(n1)) {
            let d = minus(f, s);
            let [mut p1, mut p2] = *z0;
            let [mut q1, mut q2] = *z1;
            for (j, (x, u)) in x0.iter_mut().zip(x1.iter_mut()).enumerate() {
                let w = lefts.get(j).copied().unwrap_or_else(|| r.left(r.pos + j));
                let c = Ramp::at_left(s, &d, w);
                let y = c.b0 * *x + p1;
                p1 = c.b1 * *x - c.a1 * y + p2;
                p2 = c.b2 * *x - c.a2 * y;
                *x = y;
                let v = c.b0 * *u + q1;
                q1 = c.b1 * *u - c.a1 * v + q2;
                q2 = c.b2 * *u - c.a2 * v;
                *u = v;
            }
            *z0 = [p1, p2];
            *z1 = [q1, q2];
            record(g0, x0);
            record(g1, x1);
        }
    }

    /// [`Path::run`] on both channels in one sample loop per section: each
    /// channel runs `run`'s statements, in their order, on its own state and
    /// buffer. `x0` and `x1` have the same length.
    fn run_both(&mut self, x0: &mut [f64], x1: &mut [f64]) {
        if self.ramp.len > 0 {
            self.run_both_ramp(x0, x1);
            return;
        }
        let [st0, st1] = &mut self.state;
        let [h0, h1] = &mut self.hist;
        let (mut n0, mut n1) = (h0.iter_mut(), h1.iter_mut());
        if let (Some(a), Some(b)) = (n0.next(), n1.next()) {
            record(a, x0);
            record(b, x1);
        }
        let states = st0.iter_mut().zip(st1.iter_mut());
        let sections = self.sections.as_slice().iter().zip(states);
        for ((s, (z0, z1)), (g0, g1)) in sections.zip(n0.zip(n1)) {
            let [mut p1, mut p2] = *z0;
            let [mut q1, mut q2] = *z1;
            for (x, u) in x0.iter_mut().zip(x1.iter_mut()) {
                let y = s.b0 * *x + p1;
                p1 = s.b1 * *x - s.a1 * y + p2;
                p2 = s.b2 * *x - s.a2 * y;
                *x = y;
                let v = s.b0 * *u + q1;
                q1 = s.b1 * *u - s.a1 * v + q2;
                q2 = s.b2 * *u - s.a2 * v;
                *u = v;
            }
            *z0 = [p1, p2];
            *z1 = [q1, q2];
            record(g0, x0);
            record(g1, x1);
        }
    }

    /// `sections` replace the set's under `change`: state kept (the dropped sections'
    /// zeroed, so a section born later starts at rest) or re-derived from `hist`
    /// ([`Change`]; kept when `hist` is not the old cascade's). A section that continues one
    /// old section takes the TDF-II state the new coefficients have after its last two
    /// inputs `x` and outputs `y` ([`tdf2_state`]); two sections that continue a run of old
    /// ones share an intermediate signal, solved from the run's last four inputs and outputs
    /// ([`split`]). Fixed work: ≤ [`MAX_SECTIONS`] sections per channel and one 4 × 4 solve,
    /// no allocation.
    fn replace(&mut self, sections: Sections, change: Change) {
        // Stepped: a running ramp ends at the new set ([`Path::ramp_to`] ramps).
        self.ramp.len = 0;
        let old_count = self.count();
        // After a shift or a regroup the history no longer lines up with the sections.
        let hist_valid = self.hist_valid;
        self.hist_valid &= matches!(change, Change::Keep | Change::Step);
        self.sections = sections;
        let new = sections.as_slice();
        if change == Change::LadderStart {
            self.state = Path::OFF.state;
            return;
        }
        let rederive = hist_valid && change != Change::Keep;
        // The group of `len` new sections from `at` continuing old nodes `at ..= at + span`
        // together; the sections after it continue old `k − len + span`.
        let (at, len, span) = match change {
            Change::Birth { at, up: true } => (at, 2, 1),
            Change::Birth { at, up: false } => (at, 1, 2),
            Change::Regroup => (new.len().saturating_sub(2), 2, 2),
            Change::LadderEnd => (0, new.len().min(2), old_count),
            Change::Keep | Change::Step | Change::LadderStart => (usize::MAX, 0, 0),
        };
        for (state, hist) in self.state.iter_mut().zip(self.hist.iter()) {
            let node = |i: usize| hist.get(i.min(old_count)).copied().unwrap_or_default();
            for (k, z) in state.iter_mut().enumerate() {
                let Some(s) = new.get(k) else {
                    *z = [0.0; 2];
                    continue;
                };
                if !rederive || (k >= at && k < at + len) {
                    continue;
                }
                let j = if k < at { k } else { k + span - len };
                *z = tdf2_state(s, &node(j), &node(j + 1));
            }
            if !rederive || len == 0 {
                continue;
            }
            let (x, y) = (node(at), node(at + span));
            match (new.get(at), new.get(at + 1), len) {
                (Some(a), _, 1) => {
                    if let Some(z) = state.get_mut(at) {
                        *z = tdf2_state(a, &x, &y);
                    }
                }
                (Some(a), Some(b), 2) => {
                    // No solution (A's poles on B's zeros): the run's input on both.
                    let v = split(a, b, &x, &y).unwrap_or(x);
                    if let Some(z) = state.get_mut(at) {
                        *z = tdf2_state(a, &x, &v);
                    }
                    if let Some(z) = state.get_mut(at + 1) {
                        *z = tdf2_state(b, &v, &y);
                    }
                }
                _ => {}
            }
        }
    }

    /// Zeroes state below [`DENORMAL_FLOOR`]; false if any state is non-finite.
    fn flush(&mut self) -> bool {
        let mut finite = true;
        for z in self.state.iter_mut().flatten().flatten() {
            finite &= z.is_finite();
            if z.abs() < DENORMAL_FLOOR {
                *z = 0.0;
            }
        }
        finite
    }
}

/// `[log2 Hz, dB, ln Q, slope index]` of a band.
fn coords(p: &BandParams) -> [f64; 4] {
    [p.freq_hz.log2(), p.gain_db, p.q.ln(), slope_index(p.slope)]
}

#[derive(Clone, Copy, Debug)]
struct Smoother {
    cur: [f64; 4],
    target: [f64; 4],
}

impl Smoother {
    fn moving(&self) -> bool {
        self.cur != self.target
    }

    fn snap(&mut self, p: &BandParams) {
        self.target = coords(p);
        self.cur = self.target;
    }

    /// One chunk of the one-pole; the slope moves at most `slew` index (`INFINITY`: no limit).
    fn step(&mut self, k: f64, slew: f64) {
        for (i, ((c, t), snap)) in self.cur.iter_mut().zip(self.target).zip(SNAP).enumerate() {
            let was = *c;
            *c = t + (*c - t) * k;
            if i == 3 && slew.is_finite() {
                // `slew` ≥ 0 (a clamped f0, a guarded fs); `max` keeps `clamp`'s bounds ordered.
                let slew = slew.max(0.0);
                *c = was + (*c - was).clamp(-slew, slew);
            }
            if (*c - t).abs() <= snap {
                *c = t;
            }
        }
    }

    /// `p` with each still-moving parameter at its smoothed value; snapped
    /// ones keep `p`'s exact value; `p` itself once nothing moves.
    fn params(&self, p: &BandParams) -> BandParams {
        if !self.moving() {
            return *p;
        }
        let [f, g, q, s] = self.cur;
        let [tf, tg, tq, ts] = self.target;
        BandParams {
            freq_hz: if f == tf { p.freq_hz } else { f.exp2() },
            gain_db: if g == tg { p.gain_db } else { g },
            q: if q == tq { p.q } else { q.exp() },
            slope: if s == ts {
                p.slope
            } else {
                // A glide's index lies between two dB/oct slopes' (0 … 9; the one-pole and a
                // drag's rate limit never leave the span from `cur` to `target`); the clamp keeps
                // it off the band map's Brickwall (≥ 9.5) whatever happens (identity in range).
                slope_from_index(s.clamp(0.0, 9.0))
            },
            ..*p
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Band {
    /// Latest `set_band` value, clamped.
    target: Option<BandParams>,
    /// What the active set glides toward: `target`, except while a topology
    /// change is held, when it keeps the active topology's last params.
    glide: Option<BandParams>,
    /// Why `target` cannot be designed.
    status: Option<Unsupported>,
    smoother: Smoother,
    /// The current (during a fade: the incoming) section set.
    active: Path,
    /// The outgoing section set while `fade_left > 0`.
    old: Path,
    /// Crossfade samples still to run; 0 = not fading.
    fade_left: usize,
    /// The next `set_target` crossfades to a new set started at rest even
    /// when the topology is unchanged (held while a fade runs). Only the solo
    /// path sets it: a switch between soloed slots never glides.
    restart: bool,
    /// The glide reached a structure change while a fade ran: the active set
    /// keeps its last design and the change starts when the fade ends.
    held: bool,
    /// A slope drag is live ([`EqProcessor::set_slope_drag`]).
    drag_live: bool,
    /// The slope follows a drag: rate-limited ([`DRAG_SLEW`]), never a jump crossfade, however
    /// far apart its values arrive (a host hands one per buffer). Set by any slope change while
    /// a drag is live; a latch, released only when the slope has reached its target with no
    /// drag live, so the drag's last values, which reach the processor up to a buffer after the
    /// release, still slew. A slope change after that (a pick, a typed value, automation) takes
    /// the jump rule.
    slewing: bool,
    /// The pure calls this band's designs repeat (`filter::design_cached`:
    /// the same results as `filter::design`).
    cache: Cache,
    /// Dynamics: settings, detector, move and the move the active set is designed at.
    dynamics: BandDynamics,
    /// Filter designs this band's re-designs have run ([`EqProcessor::redesigns`]): every
    /// design `follow_effective` runs. Never reset; wraps.
    redesigns: u64,
    /// How the slowest pole moved with the move over the last bounded re-design: the onset
    /// bound's next step without a design to read the new poles.
    trend: PoleTrend,
}

impl Band {
    const UNUSED: Band = Band {
        target: None,
        glide: None,
        status: None,
        smoother: Smoother {
            cur: [0.0; 4],
            target: [0.0; 4],
        },
        active: Path::OFF,
        old: Path::OFF,
        fade_left: 0,
        restart: false,
        held: false,
        drag_live: false,
        slewing: false,
        cache: Cache::new(),
        dynamics: BandDynamics::IDLE,
        redesigns: 0,
        trend: PoleTrend::NONE,
    };

    /// Sets `target` (clamped, `None` = unused): a glide within the active
    /// topology ([`glides`]), else a crossfade, held while a fade runs.
    /// Designs only what is used: the status comes from the shape and slope
    /// alone (`filter::unsupported`, equal to `design(target).err()`).
    fn set_target(&mut self, params: Option<BandParams>, fs: f64, fade_len: usize) {
        self.status = params.and_then(|p| filter::unsupported(&p));
        let before = self.target.map(|p| p.slope);
        self.target = params;
        if params.map(|p| p.slope) != before {
            self.slewing |= self.drag_live;
        }
        if !self.capable() {
            self.dynamics.discard();
            self.trend = PoleTrend::NONE;
        }
        let same = !self.restart && glides(self.wanted(), self.active.topology) && !self.jumps();
        match (self.fade_left > 0, same) {
            (_, true) => self.retarget(fs, fade_len),
            (false, false) => self.start_fade(fs, fade_len),
            // Held: starts when the current fade ends; `glide` keeps the
            // active set's params until then.
            (true, false) => {}
        }
    }

    /// At rest on `target`: zero state, smoothers snapped, no fade (a held
    /// change applies at once).
    fn reset(&mut self, fs: f64) {
        self.active = Path::OFF;
        self.old = Path::OFF;
        self.fade_left = 0;
        self.restart = false;
        self.held = false;
        self.slewing = false;
        self.active.topology = self.wanted();
        if let (Topology::On(..), Some(p)) = (self.active.topology, self.target) {
            self.active.sections =
                filter::design_cached(&p, DESIGN, fs, &mut self.cache).unwrap_or(Sections::EMPTY);
            self.active.structure = structure(&p);
        }
        self.glide = self.target;
        if let Some(p) = self.glide {
            self.smoother.snap(&p);
        }
        let capable = self.capable();
        match self.target {
            Some(p) => self.dynamics.reset(capable, &p, fs),
            None => self.dynamics.discard(),
        }
        self.trend = PoleTrend::NONE;
    }

    /// A slope jump of [`JUMP_INDEX`] or more towards a gentler slope, or either way on a
    /// Bell: it crossfades instead of gliding. A steep filter's sections hold the signal its
    /// group delay stored; a fast fall of that delay lets it out at once, a swell above both
    /// static levels (a 100 Hz Band Pass pick 96 → 6: +6.7 dB gliding, ≤ 0.44 dB
    /// crossfading); a +12 dB Bell picked 12 → 96 swells over its gain (+4.1 dB at 100 Hz).
    /// Small and continuous moves, and a cut's or a shelf's move towards a steeper slope, glide.
    /// An Even Tilt never jumps: its design has no slope (as `retarget` forces it), so a jump
    /// would crossfade between two identical sets and cut a running gain move (#73).
    fn jumps(&self) -> bool {
        !self.slewing
            && matches!(
                (self.active.topology, self.target),
                (Topology::On(..), Some(p))
                    if p.shape != Shape::FlatTilt
                        && (slope_index(p.slope) <= self.smoother.cur[3] - JUMP_INDEX
                            || (p.shape == Shape::Bell
                                && slope_index(p.slope) >= self.smoother.cur[3] + JUMP_INDEX))
            )
    }

    /// Whether the band can run its dynamics: on (used, enabled, designable) with a gain shape.
    fn capable(&self) -> bool {
        matches!(self.wanted(), Topology::On(shape, _) if crate::dynamics::supports(shape))
    }

    /// [`Band::follow`] at the effective gain of the move this re-design lands on, which then
    /// is the designed move (only when it designs: a change held behind a running fade keeps
    /// the move the held set has). `ramp`: a `Keep` re-design ramps over that many samples
    /// (0: stepped). `dt`: the time step in samples this re-design covers (a tick's
    /// [`Tuning::ramp_len`] on the stride; 0 off it and for a call between ticks, which keeps
    /// the designed move). `step`: the guard zeroed the state, so the move goes straight to `g`.
    ///
    /// A moving band (`g` or the designed move not 0.0, the ramp's test; at rest the band is the
    /// static band) moves its designed move towards `g` by at most [`dynamic::tau_step`] of the
    /// slower of the active design and the new one (a rest design at 0 dB is identities,
    /// so the new one counts too). The new design's poles come from the trend the last bounded
    /// re-design measured ([`PoleTrend`]), so a bounded tick designs once; without a trend
    /// (the first bounded tick after rest, a glide, a regroup, an identity design) the move is
    /// designed at the active design's step to read them, and once more at their smaller
    /// step when they ask for one (at most two designs). A move that crosses a
    /// Bell's regrouping boundary lands on the boundary's new side, found by a fixed
    /// [`BISECT_STEPS`] bisection, so the outgoing and incoming designs agree where the state is
    /// re-derived (boundary-first); the next ticks go on as `Keep`.
    fn follow_effective(
        &mut self,
        now: &BandParams,
        fs: f64,
        fade_len: usize,
        ramp: usize,
        dt: usize,
        step: bool,
    ) {
        let base = self.dynamics.designed;
        let g = self.dynamics.g();
        let bounded = self.dynamics.moving() && dt > 0 && !step;
        let mut m = match () {
            _ if step => g,
            _ if dt == 0 => base,
            _ => g,
        };
        let mut designed = None;
        let tau_from = if bounded {
            pole_tau(self.active.sections.as_slice())
        } else {
            1.0
        };
        if bounded {
            match self.trend.step(now, base, g, tau_from, dt) {
                Some(s) => {
                    m = dynamic::toward(base, g, s);
                    if m == base {
                        self.trend.idle(tau_from, dt);
                        return;
                    }
                }
                None => {
                    // No trend for this design: read the new design's poles from a design at
                    // the active design's step (less the debt), and design once more at their
                    // smaller step (less the debt) when they ask for one. A debt of a step or
                    // more holds the move at `base` (a glide still follows its params there);
                    // the landing pays it.
                    self.trend.forget();
                    m = dynamic::toward(base, g, self.trend.first_step(tau_from, dt).max(0.0));
                    let p = self.dynamics.effective_at(now, m);
                    let tried = if m != base {
                        self.redesigns = self.redesigns.wrapping_add(1);
                        filter::design_cached(&p, DESIGN, fs, &mut self.cache).ok()
                    } else {
                        None
                    };
                    if let Some(s) = tried {
                        let limit = self.trend.first_step(pole_tau(s.as_slice()), dt);
                        if (m - base).abs() > limit {
                            m = dynamic::toward(base, g, limit.max(0.0));
                        } else {
                            designed = Some((m, s));
                        }
                    }
                }
            }
        }
        let p = self.dynamics.effective_at(now, m);
        let (change, fades) = change(self.active.structure, structure(&p), &p);
        if fades && self.fade_left > 0 {
            self.held = true;
            return;
        }
        if bounded && change == Change::Regroup {
            let old = self.active.structure;
            let at = |x: f64| structure(&self.dynamics.effective_at(now, x));
            // The glide's own params moved the structure (no sign change on the move's axis):
            // today's step at `m`.
            if at(base) == old {
                let (mut lo, mut hi) = (base, m);
                for _ in 0..BISECT_STEPS {
                    let mid = 0.5 * (lo + hi);
                    if at(mid) == old {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                m = hi;
            }
        }
        let p = self.dynamics.effective_at(now, m);
        let sections = designed.and_then(|(at, s)| (at == m).then_some(s));
        if self.follow(&p, sections, fs, fade_len, ramp) {
            self.dynamics.designed_to(m, now);
            if bounded {
                let tau_to = pole_tau(self.active.sections.as_slice());
                self.trend.landed(now, (base, tau_from), (m, tau_to), dt);
                // A regroup's `τp` jumps, so it teaches no trend; a band back at rest departs
                // again without one. Both keep the debt.
                if change != Change::Keep || !self.dynamics.moving() {
                    self.trend.forget();
                }
            }
        }
    }

    /// The topology `target` asks for.
    fn wanted(&self) -> Topology {
        match self.target {
            Some(p) if p.enabled && self.status.is_none() => Topology::On(p.shape, p.slope),
            _ => Topology::Off,
        }
    }

    /// Starts a crossfade from the active set to `wanted()`, designed from
    /// `target` when it is on, with the smoothers snapped to it.
    fn start_fade(&mut self, fs: f64, fade_len: usize) {
        let topology = self.wanted();
        // A change between two gain shapes keeps the designed move: the incoming set has it
        // (no time passes here, so the onset bound lets the move go nowhere; the next ticks
        // catch up).
        let (sections, structure, designed) = match (topology, self.target) {
            (Topology::On(..), Some(p)) => {
                let m = self.dynamics.designed;
                let e = self.dynamics.effective_at(&p, m);
                (
                    filter::design_cached(&e, DESIGN, fs, &mut self.cache)
                        .unwrap_or(Sections::EMPTY),
                    structure(&e),
                    (m, p),
                )
            }
            // A move of 0.0 is heard as 0.0 on any params.
            _ => (
                Sections::EMPTY,
                Path::OFF.structure,
                (0.0, BandParams::default()),
            ),
        };
        self.dynamics.designed_to(designed.0, &designed.1);
        self.begin_fade(topology, structure, sections, fade_len);
        self.glide = self.target;
        if let Some(p) = self.glide {
            self.smoother.snap(&p);
        }
    }

    /// The crossfade: the active set goes out, `sections` come in. The new
    /// set's state is zeroed when the band was off (no replay of old audio),
    /// the section count changed, either set is a brickwall cut (its Q-34
    /// sections started from another filter's state ring up to +16 dB re the
    /// signal: `tests/brickwall.rs`, C4) or a restart was asked for, else kept.
    fn begin_fade(
        &mut self,
        topology: Topology,
        structure: Structure,
        sections: Sections,
        fade_len: usize,
    ) {
        self.old = self.active;
        if std::mem::take(&mut self.restart)
            || self.active.topology == Topology::Off
            || sections.as_slice().len() != self.active.count()
            || matches!(self.active.topology, Topology::On(_, Slope::Brickwall))
            || matches!(topology, Topology::On(_, Slope::Brickwall))
        {
            self.active.state = Path::OFF.state;
        }
        self.active.topology = topology;
        self.active.structure = structure;
        self.active.sections = sections;
        self.active.ramp.len = 0;
        self.active.hist_valid = false;
        self.held = false;
        self.fade_left = fade_len;
    }

    /// A change within the active topology: glide towards `target`;
    /// `design(target)` as is when nothing moves (designed only then).
    fn retarget(&mut self, fs: f64, fade_len: usize) {
        self.glide = self.target;
        let Some(p) = self.glide else {
            return;
        };
        if self.active.topology == Topology::Off {
            self.smoother.snap(&p);
            return;
        }
        self.smoother.target = coords(&p);
        if !p.shape.has_gain() {
            self.smoother.cur[1] = self.smoother.target[1];
        }
        if p.shape == Shape::FlatTilt || p.slope == Slope::Brickwall {
            // No slope to glide.
            self.smoother.cur[3] = self.smoother.target[3];
        }
        if self.smoother.moving() {
            return;
        }
        // Between ticks: at the designed move.
        self.follow_effective(&p, fs, fade_len, 0, 0, false);
    }

    /// Re-designs the active set at `now` (a glide's chunk, or the target):
    /// state kept or re-derived ([`Change`]); a structure change crossfades
    /// from the last design, or waits while a fade runs.
    /// `ramp` > 0: a `Keep` ramps its coefficients over that many samples; any other change
    /// steps (and ends a running ramp), except a re-design onto the running ramp's own target,
    /// which lets it run on. `designed`: `now`'s design when the caller has it.
    /// Returns whether it designed.
    fn follow(
        &mut self,
        now: &BandParams,
        designed: Option<Sections>,
        fs: f64,
        fade_len: usize,
        ramp: usize,
    ) -> bool {
        let to = structure(now);
        let (change, fades) = change(self.active.structure, to, now);
        if fades && self.fade_left > 0 {
            self.held = true;
            return false;
        }
        self.held = false;
        let s = match designed {
            Some(s) => s,
            None => {
                self.redesigns = self.redesigns.wrapping_add(1);
                match filter::design_cached(now, DESIGN, fs, &mut self.cache) {
                    Ok(s) => s,
                    Err(_) => return false,
                }
            }
        };
        if fades {
            self.old = self.active;
            self.fade_left = fade_len;
        }
        if change == Change::Keep && ramp > 0 {
            self.active.ramp_to(s, ramp);
        } else if change == Change::Keep && self.active.ramp.len > 0 && s == self.active.sections {
            // While `ramp.len > 0`, `sections` is the ramp's target (only `ramp_to` starts a
            // ramp; `advance`, `replace`, `begin_fade` and `reset` end it): the set already is
            // this design, its ramp runs on to it (#73).
        } else {
            self.active.replace(s, change);
        }
        self.active.topology = Topology::On(now.shape, now.slope);
        self.active.structure = to;
        true
    }

    /// Starts a held topology change (or restart), or a held structure
    /// change of the glide, once no fade is running.
    fn start_held(&mut self, fs: f64, fade_len: usize) {
        if self.fade_left > 0 {
            return;
        }
        if self.restart || !glides(self.wanted(), self.active.topology) || self.jumps() {
            self.start_fade(fs, fade_len);
        } else if std::mem::take(&mut self.held)
            && let Some(p) = self.glide
        {
            let now = self.smoother.params(&p);
            // At the designed move the held set has: a move that waited behind the fade
            // crosses on the next tick, boundary-first.
            self.follow_effective(&now, fs, fade_len, 0, 0, false);
        }
    }

    /// Chunk boundary: start a held change, step the smoothers and the dynamics, and re-design
    /// the active set from `glide` (never from a held `target`) when the glide moves or the
    /// move changed ([`Pass`]: Depth, tuning, stride).
    fn tick(&mut self, k: f64, fs: f64, fade_len: usize, pass: &Pass) {
        self.start_held(fs, fade_len);
        let mut now = None;
        let mut glided = false;
        if let (Topology::On(..), Some(p)) = (self.active.topology, self.glide) {
            if self.smoother.moving() {
                // A drag's slope: at most DRAG_SLEW·f0/100 index per second.
                let slew = if self.slewing {
                    DRAG_SLEW * p.freq_hz / 100.0 * CHUNK as f64 / fs
                } else {
                    f64::INFINITY
                };
                self.smoother.step(k, slew);
                glided = true;
            }
            now = Some(self.smoother.params(&p));
        }
        let capable = self.capable();
        // A band switched on (fading in from Off) starts its move only after the fade: a
        // move's structure change would wait behind the fade-in, then step.
        let hold = self.fade_left > 0 && self.old.topology == Topology::Off;
        match now {
            Some(now) => self.dynamics.tick(capable, &now, fs, pass, hold),
            None => {
                self.dynamics.discard();
                self.trend = PoleTrend::NONE;
            }
        }
        // After the guard (state zeroed) the next re-design steps, as a reset band would; the
        // flag lives one tick only, so a band at rest at the guard ramps its next move.
        let step = self.dynamics.take_step();
        // The move steps on the stride only, so a designed move that trails it (the onset
        // bound) catches up there too, a stride's time step at a time; the guard's step goes at
        // once.
        if let Some(now) = now
            && (glided
                || ((pass.on_stride || step) && self.dynamics.wants_design(pass.tuning.skip_db)))
        {
            // Only a moving band ramps: at rest (both moves 0.0) it is the static band.
            let moving = self.dynamics.moving();
            let ramp = if pass.tuning.interpolate && moving && !step {
                pass.tuning.ramp_len()
            } else {
                0
            };
            let dt = if pass.on_stride {
                pass.tuning.ramp_len()
            } else {
                0
            };
            self.follow_effective(&now, fs, fade_len, ramp, dt, step);
        }
        if self.slewing && !self.drag_live && self.smoother.cur[3] == self.smoother.target[3] {
            self.slewing = false;
        }
    }

    /// Filters one chunk (`len` ≤ [`CHUNK`] samples per channel) in place. A
    /// held topology change starts at the sample the running fade ends.
    fn run(&mut self, bufs: &mut [[f64; CHUNK]], len: usize, fs: f64, fade_len: usize) {
        let mut from = 0;
        while from < len {
            self.start_held(fs, fade_len);
            let to = match self.fade_left {
                0 => len,
                left => len.min(from.saturating_add(left)),
            };
            self.run_range(bufs, from..to, fade_len);
            from = to;
        }
    }

    /// Filters `range` of each channel's chunk; a fade, if any, covers it all.
    fn run_range(&mut self, bufs: &mut [[f64; CHUNK]], range: Range<usize>, fade_len: usize) {
        if self.fade_left == 0 && self.active.count() == 0 {
            self.active.hist_valid = false;
            return;
        }
        self.active.hist_valid = true;
        if self.fade_left == 0
            && let [b0, b1] = &mut *bufs
            && let (Some(x0), Some(x1)) = (b0.get_mut(range.clone()), b1.get_mut(range.clone()))
            && x0.len() == x1.len()
        {
            // Two channels, no fade: both in one loop.
            self.active.run_both(x0, x1);
            self.active.advance(range.len());
            return;
        }
        let fading = self.fade_left > 0;
        let done = fade_len.saturating_sub(self.fade_left);
        for (ch, buf) in bufs.iter_mut().enumerate() {
            let Some(x) = buf.get_mut(range.clone()) else {
                continue;
            };
            if self.fade_left == 0 {
                self.active.run(ch, x);
                continue;
            }
            let mut out = [0.0; CHUNK];
            for (o, v) in out.iter_mut().zip(x.iter()) {
                *o = *v;
            }
            let Some(o) = out.get_mut(..x.len()) else {
                continue;
            };
            self.old.run(ch, o);
            self.active.run(ch, x);
            for (j, (y, o)) in x.iter_mut().zip(o.iter()).enumerate() {
                let w = ((done + j + 1) as f64 / fade_len as f64).min(1.0);
                *y = o + w * (*y - o);
            }
        }
        // A ramp advances once per sample, after every channel ran it.
        self.active.advance(range.len());
        if fading {
            self.old.advance(range.len());
        }
        self.fade_left = self.fade_left.saturating_sub(range.len());
    }

    /// Block end: denormals flushed; non-finite sections zero the sections and clear the
    /// dynamics (the next tick steps the band back to its static gain); a non-finite detector
    /// alone clears the dynamics only (the band releases through its ramps).
    fn flush(&mut self) {
        let fading = self.fade_left > 0;
        let detector = self.dynamics.flush();
        if !(self.active.flush() & (!fading || self.old.flush())) {
            self.active.state = Path::OFF.state;
            self.old.state = Path::OFF.state;
            self.active.hist_valid = false;
            self.dynamics.guard(true);
        } else if !detector {
            self.dynamics.guard(false);
        }
    }
}

/// The solo path and its mix with the EQ's output (module docs "Solo").
#[derive(Clone, Copy, Debug)]
struct Solo {
    /// The slot `set_solo` asked for, kept until the next `set_solo`.
    requested: Option<usize>,
    /// The slot whose listen band `path` targets; kept through the fade-out.
    slot: Option<usize>,
    /// The requested slot is heard: in range, used, listen band designed.
    on: bool,
    /// Mix counter in `0..=fade_len`: the solo signal's weight × `fade_len`.
    w: usize,
    /// Runs on a copy of each chunk's input (the signal before band 0).
    path: Band,
}

impl Solo {
    const NONE: Solo = Solo {
        requested: None,
        slot: None,
        on: false,
        w: 0,
        path: Band::UNUSED,
    };

    /// Whether the path runs this chunk: heard, or still fading out.
    fn runs(&self) -> bool {
        self.on || self.w > 0
    }

    /// Steps the counter once per sample of `len` and mixes `heard` (the
    /// path's output) into `bufs` (the EQ's): `w == 0` leaves the EQ's
    /// samples untouched, `w == fade_len` copies `heard`.
    fn mix(
        &mut self,
        bufs: &mut [[f64; CHUNK]],
        heard: &[[f64; CHUNK]],
        len: usize,
        fade_len: usize,
    ) {
        let target = if self.on { fade_len } else { 0 };
        for j in 0..len {
            self.w = match self.w.cmp(&target) {
                std::cmp::Ordering::Less => self.w + 1,
                std::cmp::Ordering::Greater => self.w - 1,
                std::cmp::Ordering::Equal => self.w,
            };
            let weight = self.w as f64 / fade_len as f64;
            for (eq, solo) in bufs.iter_mut().zip(heard) {
                let (Some(y), Some(&s)) = (eq.get_mut(j), solo.get(j)) else {
                    continue;
                };
                *y = match self.w {
                    0 => *y,
                    w if w == fade_len => s,
                    _ => *y + weight * (s - *y),
                };
            }
        }
    }
}

/// Up to [`MAX_BANDS`] bands in cascade on up to [`MAX_CHANNELS`] channels.
///
/// `Clone` allocates: Auto Gain's rows are one boxed block, so a clone is a heap allocation.
/// Never clone an `EqProcessor` on the audio thread (nothing in the workspace clones one).
#[derive(Clone, Debug)]
pub struct EqProcessor {
    fs: f64,
    channels: usize,
    /// Smoother coefficient per chunk.
    k: f64,
    /// Crossfade length in samples.
    fade_len: usize,
    /// Position inside the current chunk; persists across `process` calls.
    chunk_pos: usize,
    bands: [Band; MAX_BANDS],
    solo: Solo,
    /// Auto Gain's law: the dirty bits `set_band` sets, the per-band rows
    /// (one heap block, allocated here only) and the last target.
    auto_gain: auto_gain::AutoGain,
    /// The global Depth of the dynamic moves (a factor, 1.0 = 100 %).
    depth: f64,
    /// The dynamics' fallback consts ([`Tuning::DEFAULT`]; unit tests switch them).
    tuning: Tuning,
    /// Chunk ticks since `reset` (the redesign stride counts them).
    chunks: usize,
}

impl EqProcessor {
    /// A processor with every slot unused. `max_channels` is clamped to
    /// 1..=[`MAX_CHANNELS`]; an invalid `fs` falls back to 48 kHz.
    pub fn new(fs: f64, max_channels: usize) -> EqProcessor {
        let mut p = EqProcessor {
            fs: FALLBACK_FS,
            channels: max_channels.clamp(1, MAX_CHANNELS),
            k: 0.0,
            fade_len: 1,
            chunk_pos: 0,
            bands: [Band::UNUSED; MAX_BANDS],
            solo: Solo::NONE,
            auto_gain: auto_gain::AutoGain::new(),
            depth: 1.0,
            tuning: Tuning::DEFAULT,
            chunks: 0,
        };
        p.set_sample_rate(fs);
        p
    }

    /// Switches the fallback consts (unit tests only), then resets.
    #[cfg(test)]
    fn set_tuning(&mut self, tuning: Tuning) {
        self.tuning = tuning;
        self.reset();
    }

    /// Changes the rate (ignored unless finite and positive): re-designs
    /// every band, zeroes state, snaps the smoothers, ends any fade.
    pub fn set_sample_rate(&mut self, fs: f64) {
        if fs.is_finite() && fs > 0.0 {
            self.fs = fs;
        }
        self.k = (-(CHUNK as f64) / (SMOOTH_TAU_S * self.fs)).exp();
        self.fade_len = ((FADE_S * self.fs).round() as usize).max(1);
        for b in &mut self.bands {
            b.status = b.target.and_then(|p| filter::unsupported(&p));
        }
        self.reset();
    }

    /// Zeroes all state, snaps the smoothers and ends any fade (a held
    /// topology change applies at once). The solo path is put at rest on
    /// the requested slot's listen band if it is heard (else off), and the
    /// solo mix snaps to its end.
    pub fn reset(&mut self) {
        let fs = self.fs;
        for b in &mut self.bands {
            b.reset(fs);
        }
        self.solo = Solo {
            requested: self.solo.requested,
            ..Solo::NONE
        };
        if let Some((slot, listen)) = self.solo_listen() {
            self.solo.path.target = Some(listen);
            self.solo.path.reset(fs);
            self.solo.slot = Some(slot);
            self.solo.on = true;
            self.solo.w = self.fade_len;
        }
        self.chunk_pos = 0;
        self.chunks = 0;
    }

    /// Sets slot `i` (`None` = unused). Call at block start, only when the
    /// band's snapshot changed. Out-of-range `i` is ignored. For Auto Gain it
    /// only marks the band changed ([`EqProcessor::auto_gain_target`]).
    pub fn set_band(&mut self, i: usize, params: Option<BandParams>) {
        let (fs, fade_len) = (self.fs, self.fade_len);
        let Some(b) = self.bands.get_mut(i) else {
            return;
        };
        b.set_target(params.map(BandParams::clamp), fs, fade_len);
        self.auto_gain.mark(i);
        if self.solo.requested == Some(i) {
            self.update_solo();
        }
    }

    /// Band `i`'s dynamics (`None` = static), clamped ([`Dynamics::clamp`]). Call at block start,
    /// like `set_band`. `None` releases a running move through the smoother; once the move and
    /// the move the band is designed at are both 0.0 the band is the static band again. A band
    /// that is off, unused or of a shape without gain ignores them. Does not mark Auto Gain (it
    /// counts the static gain). Out-of-range `i` is ignored. Allocation-free.
    pub fn set_dynamics(&mut self, i: usize, dynamics: Option<Dynamics>) {
        if let Some(b) = self.bands.get_mut(i) {
            b.dynamics.set(dynamics);
        }
    }

    /// Whether band `i`'s detector reads the key given to [`EqProcessor::process_with_key`]
    /// (`true`) or the plug-in's input (`false`, the default). On the sidechain with no key it
    /// hears silence, so the band stays at rest (no fallback to the input). Kept across `reset`.
    /// Out-of-range `i` is ignored. Allocation-free.
    pub fn set_dynamic_source(&mut self, i: usize, sidechain: bool) {
        if let Some(b) = self.bands.get_mut(i) {
            b.dynamics.set_sidechain(sidechain);
        }
    }

    /// The global Depth of the dynamic moves as a factor (1.0 = 100 %), clamped
    /// [`DEPTH_MIN`] … [`DEPTH_MAX`], NaN → 1.0; default 1.0. The static gains get their Depth
    /// from the caller (`BandParams::with_gain_scale` before `set_band`). Call at block start.
    pub fn set_dynamic_depth(&mut self, depth: f64) {
        self.depth = if depth.is_nan() {
            1.0
        } else {
            depth.clamp(DEPTH_MIN, DEPTH_MAX)
        };
    }

    /// Filter designs the bands' re-designs have run since `new`, the 24 bands summed (not the
    /// solo path): a moving dynamic band's or a glide's re-design counts one, a tick whose onset
    /// bound designed the move once more at a smaller step two. A topology crossfade's and
    /// `reset`'s designs are not re-designs and do not count. Never reset; allocation-free;
    /// wraps.
    pub fn redesigns(&self) -> u64 {
        self.bands
            .iter()
            .fold(0u64, |n, b| n.wrapping_add(b.redesigns))
    }

    /// Band `i`'s dynamics at its last chunk tick (move, level, threshold), or `None` while it
    /// runs the static path. Cleared at once by `reset`, a rate change and a non-finite block.
    pub fn dynamic_state(&self, i: usize) -> Option<DynamicReadout> {
        self.bands.get(i).and_then(|b| b.dynamics.readout())
    }

    /// Whether a slope drag on band `i` is live (the plug-in: from the drag's first move to
    /// its release). While it is, the band's slope follows each new value, however far apart
    /// they arrive, at most [`DRAG_SLEW`]` · f0 / 100` index per second and never crossfades,
    /// and keeps doing so after the release, for late values too, until it reaches the last
    /// value. A slope change after that (picks, typed values, automation) keeps the glide or
    /// crossfade of [`JUMP_INDEX`]. Call at block start, before the block's `set_band` calls.
    /// Allocation-free.
    pub fn set_slope_drag(&mut self, i: usize, live: bool) {
        if let Some(b) = self.bands.get_mut(i) {
            b.drag_live = live;
        }
        if self.solo.slot == Some(i) {
            self.solo.path.drag_live = live;
        }
    }

    /// Solos slot `slot` (`None` = no solo). Call at block
    /// start, after the block's `set_band` calls. The request is kept and is
    /// heard while the slot is in range and used and its listen band
    /// ([`solo_listen_band`]) can be designed; it is re-evaluated on every
    /// `set_band` of that slot, so a request that arrives before the band
    /// does takes effect when the band appears. INFERRED: a
    /// disabled band can be soloed; a listen band that is flat (a 0 dB/oct
    /// cut) leaves the EQ's output playing (every listen band designs: a
    /// fractional cut slope too).
    pub fn set_solo(&mut self, slot: Option<usize>) {
        self.solo.requested = slot;
        self.update_solo();
    }

    /// The requested slot and its listen band, if it is heard.
    fn solo_listen(&self) -> Option<(usize, BandParams)> {
        let slot = self.solo.requested?;
        // INFERRED: a used band is soloed whether or not it is
        // enabled (or designed itself): `target` ignores both.
        let band = self.bands.get(slot)?.target?;
        let listen = solo_listen_band(&band);
        // INFERRED: a listen band with no sections (0 dB/oct cut) is no
        // solo. Defensive: no listen band is left without a design
        // (`solo_listen_band` clamps; every clamped cut slope designs).
        let designed = filter::design(&listen, DESIGN, self.fs).ok()?;
        (!designed.as_slice().is_empty()).then_some((slot, listen))
    }

    /// Re-evaluates the request. Start (counter at 0): the path is put at
    /// rest on the listen design, never faded in from `Off`, which would
    /// blend dry input in. Stop: the path keeps its last target and runs
    /// until the counter is back at 0. The same slot again: the usual glide
    /// or topology crossfade. Another slot: a crossfade to a new set started
    /// at rest, never a glide from one band to the other.
    fn update_solo(&mut self) {
        let Some((slot, listen)) = self.solo_listen() else {
            self.solo.on = false;
            return;
        };
        let (fs, fade_len) = (self.fs, self.fade_len);
        let live = self.bands.get(slot).is_some_and(|b| b.drag_live);
        let path = &mut self.solo.path;
        path.drag_live = live;
        if self.solo.w == 0 {
            path.target = Some(listen);
            path.status = None;
            path.reset(fs);
        } else {
            if self.solo.slot != Some(slot) {
                path.restart = true;
            }
            path.set_target(Some(listen), fs, fade_len);
        }
        self.solo.slot = Some(slot);
        self.solo.on = true;
    }

    /// Auto Gain's target: the **linear** gain the law puts after the EQ for
    /// the bands as the processor holds them ([`auto_gain`]: `clamp(Σ w / Σ w·|H|, 10^−1.5,
    /// 10^+1.5)`), before any ramp. Evaluates only the bands `set_band` marked since the last
    /// call, then the composite; with none marked it returns the last value. Never called by
    /// [`EqProcessor::process`]. Allocation and lock free, bounded (≤ 24 bands × 513 points ×
    /// 8 sections, plus 24 × 513): safe on the audio thread.
    ///
    /// Use (for the plug-in):
    /// - call it at block start, after the block's `set_band` calls, only while Auto Gain is on:
    ///   while it is off the marks pile up and cost nothing, and the first call after any time
    ///   off evaluates every band changed meanwhile (at most the bound above);
    /// - [`EqProcessor::auto_gain_pending`] tells whether the call will evaluate, for a rate
    ///   limit kept by the caller (the evaluation itself is unthrottled);
    /// - the bands read are the targets after `set_band`'s clamp (so after the Depth the
    ///   caller applies before `set_band`), not the gliding or crossfading values; a topology
    ///   change held behind a running fade counts as its target at once; a solo does not change
    ///   it;
    /// - [`EqProcessor::reset`] and [`EqProcessor::set_sample_rate`] keep the rows and the
    ///   value valid (the law has no sample rate): a call after them returns the same target;
    /// - a flat EQ (no counted band: none used or enabled, all at 0 dB, All Pass, bands without
    ///   a design) gives exactly `1.0`.
    pub fn auto_gain_target(&mut self) -> f64 {
        self.auto_gain.target(&mut self.bands)
    }

    /// Whether a band changed since the last [`EqProcessor::auto_gain_target`], i.e. whether the
    /// next call evaluates rather than returning the last value.
    pub fn auto_gain_pending(&self) -> bool {
        self.auto_gain.pending()
    }

    /// Why band `i` passes audio through unchanged, if it cannot be designed.
    pub fn band_status(&self, i: usize) -> Option<Unsupported> {
        self.bands.get(i).and_then(|b| b.status)
    }

    /// Filters `channels` in place. The first `max_channels` channels are
    /// processed over their common length; further channels and the tail of
    /// longer ones are left unchanged.
    pub fn process(&mut self, channels: &mut [&mut [f32]]) {
        self.process_with_key(channels, None);
    }

    /// [`EqProcessor::process`] with an optional key: a dynamic band whose source is the
    /// sidechain ([`EqProcessor::set_dynamic_source`]) detects from `key` (silence when `None`)
    /// over the same frame indices (samples past a key channel's end read as silence, channels past
    /// [`MAX_CHANNELS`] are ignored); every other dynamic band detects from the input. The
    /// detector reads up to the previous sample at each chunk tick: no latency.
    pub fn process_with_key(&mut self, channels: &mut [&mut [f32]], key: Option<&[&[f32]]>) {
        let n_ch = channels.len().min(self.channels);
        let channels = channels.get_mut(..n_ch).unwrap_or_default();
        let frames = channels.iter().map(|c| c.len()).min().unwrap_or(0);
        let mut done = 0;
        let mut solo_ran = false;
        while done < frames {
            let solo = self.solo.runs();
            if self.chunk_pos == 0 {
                let pass = Pass {
                    depth: self.depth,
                    tuning: self.tuning,
                    on_stride: self.chunks.is_multiple_of(self.tuning.stride()),
                };
                self.chunks = self.chunks.wrapping_add(1);
                for b in &mut self.bands {
                    b.tick(self.k, self.fs, self.fade_len, &pass);
                }
                if solo {
                    self.solo.path.tick(self.k, self.fs, self.fade_len, &pass);
                }
            }
            let len = (CHUNK - self.chunk_pos).min(frames - done);
            let range = done..done + len;
            // Detection on the input (still in `channels` until the write-back) or the key.
            for b in &mut self.bands {
                match (key, b.dynamics.uses_key()) {
                    (Some(key), true) => b.dynamics.detect(key, range.clone()),
                    // No key: the sidechain is silence (the band stays at rest).
                    (None, true) => b.dynamics.detect::<&[f32]>(&[], range.clone()),
                    (_, false) => b.dynamics.detect(channels, range.clone()),
                }
            }
            let mut bufs = [[0.0f64; CHUNK]; MAX_CHANNELS];
            let bufs = bufs.get_mut(..n_ch).unwrap_or_default();
            for (buf, ch) in bufs.iter_mut().zip(channels.iter()) {
                let src = ch.get(range.clone()).unwrap_or_default();
                for (d, s) in buf.iter_mut().zip(src) {
                    *d = f64::from(*s);
                }
            }
            // The solo path hears the input (the signal before band 0).
            let mut heard = solo.then(|| {
                let mut copy = [[0.0f64; CHUNK]; MAX_CHANNELS];
                for (h, b) in copy.iter_mut().zip(bufs.iter()) {
                    *h = *b;
                }
                copy
            });
            if let Some(h) = &mut heard {
                let h = h.get_mut(..n_ch).unwrap_or_default();
                self.solo.path.run(h, len, self.fs, self.fade_len);
                solo_ran = true;
            }
            for b in &mut self.bands {
                b.run(bufs, len, self.fs, self.fade_len);
            }
            if let Some(h) = &heard {
                let h = h.get(..n_ch).unwrap_or_default();
                self.solo.mix(bufs, h, len, self.fade_len);
            }
            for (buf, ch) in bufs.iter().zip(channels.iter_mut()) {
                let dst = ch.get_mut(range.clone()).unwrap_or_default();
                for (d, s) in dst.iter_mut().zip(buf.iter()) {
                    *d = *s as f32;
                }
            }
            self.chunk_pos = (self.chunk_pos + len) % CHUNK;
            done += len;
        }
        for b in &mut self.bands {
            b.flush();
        }
        if solo_ran {
            self.solo.path.flush();
        }
    }
}
