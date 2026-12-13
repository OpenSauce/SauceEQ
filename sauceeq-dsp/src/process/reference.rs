//! FROZEN COPY, test only: `sauceeq-dsp/src/process/mod.rs` lines 1-666 at
//! commit 24c0fbd (the whole processor: `EqProcessor`, `Band`, `Path`, `Smoother`, `Solo`),
//! the old processor logic `bit_exact` compares the live processor with. Verbatim below the
//! `// ---- frozen` line except this mechanical edit:
//! - lines 41-45 (`mod solo;`, `#[cfg(test)] mod tests;`, `pub use solo::solo_listen_band;`)
//!   read `use super::solo_listen_band;` (`solo.rs` changed since only in what a Brickwall
//!   cut listens through, its own slope instead of 96 dB/oct: a listen rule, not logic).
//!
//! **Re-frozen once, on purpose (#22, the brickwall cut offered):** `start_fade` also zeroes
//! the incoming set's state when either set is a brickwall cut (the two `Slope::Brickwall`
//! lines below, the live `start_fade`'s), so the copy keeps pinning the live logic.
//!
//! **Designs are live:** line 48,
//! `use crate::filter::{self, Design, MAX_SECTIONS, Sections, Unsupported};`, is 24c0fbd's own
//! line again, so every `filter::design` below is the live `crate::filter::design` (before
//! then it read the frozen `filter::reference`). `bit_exact` therefore pins the
//! processor's logic only (glide, re-design per chunk, crossfade, solo, flush); a filter-rule
//! task may change designs without touching this copy. What ties the live processor's own design
//! calls (`filter::design_cached` with the band's cache, status from `filter::unsupported`) to
//! the `filter::design` used here is `filter/reference/tests.rs`'s live-against-live cache and
//! `unsupported` tests; the designs themselves are pinned by its design-grid tests.
//!
//! The copy ends at the `// ---- end of the frozen block` line; below it, test access for
//! `bit_exact` (`BAND_SIZE`, `fingerprint`) that is not part of the copy.
//!
//! **Re-frozen a second time, on purpose (#20, the slope glides):** the slope is the smoother's
//! fourth coordinate (`SNAP`, `coords`, `Smoother::params`), `set_target` / `start_held` glide
//! whenever the live `glides` says so, every re-design goes through `follow` (state kept,
//! re-derived through `Path::replace` from the node history `Path::run` records, or a
//! crossfade from the last design), `start_fade` shares `begin_fade`, and `run_range` /
//! `flush` keep `hist_valid`: each mirrors the live function of the same name, in this copy's
//! style (`filter::design`, one channel per `run`). The pure helpers the live processor
//! classifies designs with (`structure`, `change`, `Change`, `slope_index`, `slope_at`,
//! `tdf2_state`, `split`, `record`) are used from `super`, as the designs are: the process
//! tests pin them on their own.
//!
//! **The slope map is the band's since #41** (not a re-freeze): the live processor's own
//! `slope_index` / `slope_at` gave way to `band::slope_index` / `band::slope_from_index`, which
//! return the same bits on every value the processor passes them
//! (`the_slope_map_is_the_bands_bit_for_bit`, process tests); the import above reads
//! `slope_from_index as slope_at`, the copy below is unchanged.
//!
//! **Re-frozen a third time, on purpose (#73):** an Even Tilt never jumps (`jumps`), as the
//! live one.
//!
//! Pins the processor's logic: delete or re-freeze in any task that changes the processor's
//! logic on purpose (not its designs).
// Not every item of the verbatim copy is called by the tests.
#![allow(dead_code)]
// ---- frozen: sauceeq-dsp/src/process/mod.rs:1-666 @ 24c0fbd ----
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
//! Real-time rules: no allocation, lock, I/O or panic path after [`EqProcessor::new`];
//! state below 1e-20 is flushed after every block (denormal-safe without FTZ),
//! non-finite state zeroes the band.
#![deny(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use super::solo_listen_band;
use super::{
    Change, HIST, History, JUMP_INDEX, Structure, change, record, slope_from_index as slope_at,
    slope_index, split, structure, tdf2_state,
};

use crate::band::{BandParams, MAX_BANDS, Shape, Slope};
use crate::filter::{self, Design, MAX_SECTIONS, Sections, Unsupported};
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
// UNVERIFIED (no outside timing reference).
const SNAP: [f64; 4] = [1e-4, 1e-3, 1e-4, 1e-2];

/// State magnitudes below this are zeroed after each block (ARCHITECTURE §4).
const DENORMAL_FLOOR: f64 = 1e-20;

// Provisional constants pinned to the spec's values.
const _: () = assert!(CHUNK == 16 && SMOOTH_TAU_S > 0.0199 && SMOOTH_TAU_S < 0.0201);
const _: () = assert!(FADE_S > 0.0099 && FADE_S < 0.0101 && DENORMAL_FLOOR == 1e-20);
const _: () = assert!(SNAP[0] == 1e-4 && SNAP[1] == 1e-3 && SNAP[2] == 1e-4 && SNAP[3] == 1e-2);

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

/// The live `glides` on this copy's `Topology`.
fn glides(a: Topology, b: Topology) -> bool {
    match (a, b) {
        (Topology::Off, Topology::Off) => true,
        (Topology::On(sa, la), Topology::On(sb, lb)) => {
            sa == sb && (la == Slope::Brickwall) == (lb == Slope::Brickwall)
        }
        _ => false,
    }
}

/// One section set with its per-channel state.
#[derive(Clone, Copy, Debug)]
struct Path {
    topology: Topology,
    structure: Structure,
    sections: Sections,
    state: [State; MAX_CHANNELS],
    hist: [History; MAX_CHANNELS],
    hist_valid: bool,
}

impl Path {
    const OFF: Path = Path {
        topology: Topology::Off,
        structure: Structure::Ladder,
        sections: Sections::EMPTY,
        state: [[[0.0; 2]; MAX_SECTIONS]; MAX_CHANNELS],
        hist: [[[0.0; HIST]; MAX_SECTIONS + 1]; MAX_CHANNELS],
        hist_valid: false,
    };

    fn count(&self) -> usize {
        self.sections.as_slice().len()
    }

    /// TDF-II cascade over `buf`, in place; records the node history.
    fn run(&mut self, ch: usize, buf: &mut [f64]) {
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

    fn replace(&mut self, sections: Sections, change: Change) {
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

    fn step(&mut self, k: f64) {
        for ((c, t), snap) in self.cur.iter_mut().zip(self.target).zip(SNAP) {
            *c = t + (*c - t) * k;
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
            slope: if s == ts { p.slope } else { slope_at(s) },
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
    held: bool,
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
    };

    fn set_target(&mut self, params: Option<BandParams>, fs: f64, fade_len: usize) {
        let designed = params.map(|p| filter::design(&p, DESIGN, fs));
        self.status = designed.and_then(Result::err);
        self.target = params;
        let same = !self.restart && glides(self.wanted(), self.active.topology) && !self.jumps();
        match (self.fade_left > 0, same) {
            (_, true) => self.retarget(fs, fade_len),
            (false, false) => self.start_fade(fs, fade_len),
            (true, false) => {}
        }
    }

    fn reset(&mut self, fs: f64) {
        self.active = Path::OFF;
        self.old = Path::OFF;
        self.fade_left = 0;
        self.restart = false;
        self.held = false;
        self.active.topology = self.wanted();
        if let (Topology::On(..), Some(p)) = (self.active.topology, self.target) {
            self.active.sections = filter::design(&p, DESIGN, fs).unwrap_or(Sections::EMPTY);
            self.active.structure = structure(&p);
        }
        self.glide = self.target;
        if let Some(p) = self.glide {
            self.smoother.snap(&p);
        }
    }

    fn jumps(&self) -> bool {
        matches!(
            (self.active.topology, self.target),
            (Topology::On(..), Some(p))
                if p.shape != Shape::FlatTilt
                    && (slope_index(p.slope) <= self.smoother.cur[3] - JUMP_INDEX
                        || (p.shape == Shape::Bell
                            && slope_index(p.slope) >= self.smoother.cur[3] + JUMP_INDEX))
        )
    }

    /// The topology `target` asks for.
    fn wanted(&self) -> Topology {
        match self.target {
            Some(p) if p.enabled && self.status.is_none() => Topology::On(p.shape, p.slope),
            _ => Topology::Off,
        }
    }

    fn start_fade(&mut self, fs: f64, fade_len: usize) {
        let topology = self.wanted();
        let (sections, structure) = match (topology, self.target) {
            (Topology::On(..), Some(p)) => (
                filter::design(&p, DESIGN, fs).unwrap_or(Sections::EMPTY),
                structure(&p),
            ),
            _ => (Sections::EMPTY, Path::OFF.structure),
        };
        self.begin_fade(topology, structure, sections, fade_len);
        self.glide = self.target;
        if let Some(p) = self.glide {
            self.smoother.snap(&p);
        }
    }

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
        self.active.hist_valid = false;
        self.held = false;
        self.fade_left = fade_len;
    }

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
            self.smoother.cur[3] = self.smoother.target[3];
        }
        if self.smoother.moving() {
            return;
        }
        self.follow(&p, fs, fade_len);
    }

    fn follow(&mut self, now: &BandParams, fs: f64, fade_len: usize) {
        let to = structure(now);
        let (change, fades) = change(self.active.structure, to, now);
        if fades && self.fade_left > 0 {
            self.held = true;
            return;
        }
        self.held = false;
        let Ok(s) = filter::design(now, DESIGN, fs) else {
            return;
        };
        let last = self.active;
        self.active.replace(s, change);
        self.active.topology = Topology::On(now.shape, now.slope);
        self.active.structure = to;
        if fades {
            self.old = last;
            self.fade_left = fade_len;
        }
    }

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
            self.follow(&now, fs, fade_len);
        }
    }

    fn tick(&mut self, k: f64, fs: f64, fade_len: usize) {
        self.start_held(fs, fade_len);
        if let (Topology::On(..), Some(p), true) =
            (self.active.topology, self.glide, self.smoother.moving())
        {
            self.smoother.step(k);
            let now = self.smoother.params(&p);
            self.follow(&now, fs, fade_len);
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
            self.active.hist_valid = false;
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
        let fs = self.fs;
        for b in &mut self.bands {
            b.status = b.target.and_then(|p| filter::design(&p, DESIGN, fs).err());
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
    /// band's snapshot changed. Out-of-range `i` is ignored.
    pub fn set_band(&mut self, i: usize, params: Option<BandParams>) {
        let (fs, fade_len) = (self.fs, self.fade_len);
        let Some(b) = self.bands.get_mut(i) else {
            return;
        };
        b.set_target(params.map(BandParams::clamp), fs, fade_len);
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
    /// disabled band can be soloed; a listen band that cannot be designed
    /// or is flat (a fractional or 0 dB/oct cut) leaves the EQ's output
    /// playing.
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
        // INFERRED: a listen band without a design (fractional
        // cut slope) or with no sections (0 dB/oct cut) is no solo.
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

// ---- end of the frozen block. Below: test access for `bit_exact`, not part of the copy. ----

/// `Band`'s size at 24c0fbd, for the report.
pub(super) const BAND_SIZE: usize = size_of::<Band>();

impl EqProcessor {
    /// Every value that decides this processor's output, as bits, in the order
    /// `bit_exact::fingerprint` lists the live processor's.
    pub(super) fn fingerprint(&self) -> Vec<u64> {
        use super::bit_exact::{params_bits, sections_bits, slope_bits, status_bits};
        let band = |b: &Band, out: &mut Vec<u64>| {
            params_bits(b.target, out);
            params_bits(b.glide, out);
            out.push(status_bits(b.status));
            let s = &b.smoother;
            out.extend(s.cur.iter().chain(&s.target).map(|v| v.to_bits()));
            for p in [&b.active, &b.old] {
                match p.topology {
                    Topology::Off => out.push(0),
                    Topology::On(shape, slope) => out.extend([1, shape as u64, slope_bits(slope)]),
                }
                sections_bits(&p.sections, out);
                out.extend(p.state.iter().flatten().flatten().map(|v| v.to_bits()));
            }
            out.extend([b.fade_left as u64, u64::from(b.restart)]);
        };
        let slot = |s: Option<usize>| s.map_or(u64::MAX, |s| s as u64);
        let mut out = vec![
            self.fs.to_bits(),
            self.channels as u64,
            self.k.to_bits(),
            self.fade_len as u64,
            self.chunk_pos as u64,
        ];
        for b in &self.bands {
            band(b, &mut out);
        }
        let solo = &self.solo;
        out.extend([
            slot(solo.requested),
            slot(solo.slot),
            u64::from(solo.on),
            solo.w as u64,
        ]);
        band(&solo.path, &mut out);
        out
    }
}
