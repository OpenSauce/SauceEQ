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
//! - continuous parameters (freq in log2 Hz, gain in dB, Q in ln) glide on a
//!   one-pole stepped once per [`CHUNK`] samples, with one re-design per chunk
//!   per moving band; once every parameter has snapped, the coefficients are
//!   `design(target)` verbatim and re-design stops;
//! - topology changes (shape, slope, used, enabled, supported) crossfade the
//!   band's old output to the new one, linear and equal-gain (the two paths
//!   are correlated; equal-power would add +3 dB mid-fade). A topology change
//!   during a fade is held (latest wins) and starts at the sample the fade
//!   ends; continuous changes during a fade move the new set only.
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
#[cfg(test)]
mod reference;
mod solo;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod timing;

pub use solo::solo_listen_band;

use crate::band::{BandParams, MAX_BANDS, Shape, Slope};
use crate::filter::{self, Cache, Design, MAX_SECTIONS, Sections, Unsupported};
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

/// Snap distances: [octaves (log2 Hz), dB, ln Q].
// UNVERIFIED (no outside timing reference).
const SNAP: [f64; 3] = [1e-4, 1e-3, 1e-4];

/// State magnitudes below this are zeroed after each block (ARCHITECTURE §4).
const DENORMAL_FLOOR: f64 = 1e-20;

// Provisional constants pinned to the spec's values.
const _: () = assert!(CHUNK == 16 && SMOOTH_TAU_S > 0.0199 && SMOOTH_TAU_S < 0.0201);
const _: () = assert!(FADE_S > 0.0099 && FADE_S < 0.0101 && DENORMAL_FLOOR == 1e-20);
const _: () = assert!(SNAP[0] == 1e-4 && SNAP[1] == 1e-3 && SNAP[2] == 1e-4);

/// The design every band runs.
// Matched for every family.
const DESIGN: Design = Design::Matched;

/// Sample rate before the first valid `set_sample_rate`.
const FALLBACK_FS: f64 = 48_000.0;

type State = [[f64; 2]; MAX_SECTIONS];

/// What a section set computes. `Off` = unused, disabled or unsupported:
/// audio passes through unchanged and the band costs nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Topology {
    Off,
    On(Shape, Slope),
}

/// One section set with its per-channel state.
#[derive(Clone, Copy, Debug)]
struct Path {
    topology: Topology,
    sections: Sections,
    state: [State; MAX_CHANNELS],
}

impl Path {
    const OFF: Path = Path {
        topology: Topology::Off,
        sections: Sections::EMPTY,
        state: [[[0.0; 2]; MAX_SECTIONS]; MAX_CHANNELS],
    };

    fn count(&self) -> usize {
        self.sections.as_slice().len()
    }

    /// TDF-II cascade over `buf`, in place.
    fn run(&mut self, ch: usize, buf: &mut [f64]) {
        let Some(state) = self.state.get_mut(ch) else {
            return;
        };
        for (s, z) in self.sections.as_slice().iter().zip(state.iter_mut()) {
            let [mut z1, mut z2] = *z;
            for x in buf.iter_mut() {
                let y = s.b0 * *x + z1;
                z1 = s.b1 * *x - s.a1 * y + z2;
                z2 = s.b2 * *x - s.a2 * y;
                *x = y;
            }
            *z = [z1, z2];
        }
    }

    /// [`Path::run`] on both channels in one sample loop per section: each
    /// channel runs `run`'s statements, in their order, on its own state and
    /// buffer. `x0` and `x1` have the same length.
    fn run_both(&mut self, x0: &mut [f64], x1: &mut [f64]) {
        let [st0, st1] = &mut self.state;
        let states = st0.iter_mut().zip(st1.iter_mut());
        for (s, (z0, z1)) in self.sections.as_slice().iter().zip(states) {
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

/// `[log2 Hz, dB, ln Q]` of a band.
fn coords(p: &BandParams) -> [f64; 3] {
    [p.freq_hz.log2(), p.gain_db, p.q.ln()]
}

#[derive(Clone, Copy, Debug)]
struct Smoother {
    cur: [f64; 3],
    target: [f64; 3],
}

impl Smoother {
    fn moving(&self) -> bool {
        self.cur != self.target
    }

    fn snap(&mut self, p: &BandParams) {
        self.target = coords(p);
        self.cur = self.target;
    }

    fn step(&mut self, k: f64) {
        for ((c, t), snap) in self.cur.iter_mut().zip(self.target).zip(SNAP) {
            *c = t + (*c - t) * k;
            if (*c - t).abs() <= snap {
                *c = t;
            }
        }
    }

    /// `p` with each still-moving parameter at its smoothed value; snapped
    /// ones keep `p`'s exact value.
    fn params(&self, p: &BandParams) -> BandParams {
        let [f, g, q] = self.cur;
        let [tf, tg, tq] = self.target;
        BandParams {
            freq_hz: if f == tf { p.freq_hz } else { f.exp2() },
            gain_db: if g == tg { p.gain_db } else { g },
            q: if q == tq { p.q } else { q.exp() },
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
    /// The pure calls this band's designs repeat (`filter::design_cached`:
    /// the same results as `filter::design`).
    cache: Cache,
}

impl Band {
    const UNUSED: Band = Band {
        target: None,
        glide: None,
        status: None,
        smoother: Smoother {
            cur: [0.0; 3],
            target: [0.0; 3],
        },
        active: Path::OFF,
        old: Path::OFF,
        fade_left: 0,
        restart: false,
        cache: Cache::new(),
    };

    /// Sets `target` (clamped, `None` = unused): a glide within the active
    /// topology, else a crossfade, held while a fade runs. Designs only what
    /// is used: the status comes from the shape and slope alone
    /// (`filter::unsupported`, equal to `design(target).err()`).
    fn set_target(&mut self, params: Option<BandParams>, fs: f64, fade_len: usize) {
        self.status = params.and_then(|p| filter::unsupported(&p));
        self.target = params;
        let same = !self.restart && self.wanted() == self.active.topology;
        match (self.fade_left > 0, same) {
            (_, true) => self.retarget(fs),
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
        self.active.topology = self.wanted();
        if let (Topology::On(..), Some(p)) = (self.active.topology, self.target) {
            self.active.sections =
                filter::design_cached(&p, DESIGN, fs, &mut self.cache).unwrap_or(Sections::EMPTY);
        }
        self.glide = self.target;
        if let Some(p) = self.glide {
            self.smoother.snap(&p);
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
    /// `target` when it is on. The new set starts at the target with its
    /// smoothers snapped; its state is zeroed when the band was off (no
    /// replay of old audio), the section count changed, either set is a
    /// brickwall cut (its Q-34 sections started from another filter's state
    /// ring up to +16 dB re the signal: `tests/brickwall.rs`, C4) or a
    /// restart was asked for, else kept.
    fn start_fade(&mut self, fs: f64, fade_len: usize) {
        let topology = self.wanted();
        let sections = match topology {
            Topology::On(..) => self
                .target
                .and_then(|p| filter::design_cached(&p, DESIGN, fs, &mut self.cache).ok())
                .unwrap_or(Sections::EMPTY),
            Topology::Off => Sections::EMPTY,
        };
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
        self.active.sections = sections;
        self.glide = self.target;
        if let Some(p) = self.glide {
            self.smoother.snap(&p);
        }
        self.fade_left = fade_len;
    }

    /// A change within the active topology: glide towards `target`;
    /// `design(target)` as is when nothing moves (designed only then).
    fn retarget(&mut self, fs: f64) {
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
        if self.smoother.moving() {
            return;
        }
        if let Ok(s) = filter::design_cached(&p, DESIGN, fs, &mut self.cache) {
            self.active.sections = s;
        }
    }

    /// Starts a held topology change (or restart) once no fade is running.
    fn start_held(&mut self, fs: f64, fade_len: usize) {
        if self.fade_left == 0 && (self.restart || self.wanted() != self.active.topology) {
            self.start_fade(fs, fade_len);
        }
    }

    /// Chunk boundary: start a held topology change, step the smoothers and
    /// re-design the active set from `glide` (never from a held `target`).
    fn tick(&mut self, k: f64, fs: f64, fade_len: usize) {
        self.start_held(fs, fade_len);
        if let (Topology::On(..), Some(p), true) =
            (self.active.topology, self.glide, self.smoother.moving())
        {
            self.smoother.step(k);
            let now = if self.smoother.moving() {
                self.smoother.params(&p)
            } else {
                p
            };
            if let Ok(s) = filter::design_cached(&now, DESIGN, fs, &mut self.cache) {
                self.active.sections = s;
            }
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
            return;
        }
        if self.fade_left == 0
            && let [b0, b1] = &mut *bufs
            && let (Some(x0), Some(x1)) = (b0.get_mut(range.clone()), b1.get_mut(range.clone()))
            && x0.len() == x1.len()
        {
            // Two channels, no fade: both in one loop.
            self.active.run_both(x0, x1);
            return;
        }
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
        self.fade_left = self.fade_left.saturating_sub(range.len());
    }

    fn flush(&mut self) {
        let fading = self.fade_left > 0;
        if !(self.active.flush() & (!fading || self.old.flush())) {
            self.active.state = Path::OFF.state;
            self.old.state = Path::OFF.state;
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
        };
        p.set_sample_rate(fs);
        p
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
        let path = &mut self.solo.path;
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
        let n_ch = channels.len().min(self.channels);
        let channels = channels.get_mut(..n_ch).unwrap_or_default();
        let frames = channels.iter().map(|c| c.len()).min().unwrap_or(0);
        let mut done = 0;
        let mut solo_ran = false;
        while done < frames {
            let solo = self.solo.runs();
            if self.chunk_pos == 0 {
                for b in &mut self.bands {
                    b.tick(self.k, self.fs, self.fade_len);
                }
                if solo {
                    self.solo.path.tick(self.k, self.fs, self.fade_len);
                }
            }
            let len = (CHUNK - self.chunk_pos).min(frames - done);
            let range = done..done + len;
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
