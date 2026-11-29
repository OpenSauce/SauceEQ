//! The live processor's logic is bit-identical to the old code path.
//!
//! Every scenario drives the live [`EqProcessor`] and the frozen copy of the processor at
//! commit 24c0fbd (`reference::EqProcessor`) with the same calls and the same pseudo-random
//! input, block sizes cycling 64, 37, 128, 1. After every block it asserts, bit for bit: every
//! output sample, every `band_status`, and every value that decides the output (each band's
//! targets, smoothers, coefficients, filter state and fade counters, and the solo path's;
//! [`fingerprint`]).
//!
//! **Both processors design through the live `crate::filter`**
//! (`reference.rs`'s header), so this pins the processor's
//! logic only, not the designs: a filter-rule task that changes designs on purpose keeps it as
//! is. The designs are pinned in `filter/reference/tests.rs`. Any task that changes the
//! processor's logic on purpose must delete this test (with `reference.rs`) or re-freeze
//! `reference.rs` at its own base.
// Tests may index and unwrap: a panic is a failed test, not an audio-path bug.
#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::panic)]

use super::reference::EqProcessor as RefEq;
use super::{Band, EqProcessor, Path, Topology};
use crate::band::Shape::{
    AllPass, BandPass, Bell, FlatTilt, HighCut, HighShelf, LowCut, LowShelf, Notch, TiltShelf,
};
use crate::band::{BandParams, MAX_BANDS, Shape, Slope};
use crate::filter::{Sections, Unsupported};

// ---- fingerprints (shared with `reference.rs`) ----

pub(super) fn slope_bits(s: Slope) -> u64 {
    match s {
        Slope::DbPerOct(db) => u64::from(db.to_bits()),
        Slope::Brickwall => 1 << 40,
    }
}

pub(super) fn params_bits(p: Option<BandParams>, out: &mut Vec<u64>) {
    match p {
        None => out.push(0),
        Some(p) => out.extend([
            1,
            p.shape as u64,
            slope_bits(p.slope),
            p.freq_hz.to_bits(),
            p.gain_db.to_bits(),
            p.q.to_bits(),
            u64::from(p.enabled),
        ]),
    }
}

pub(super) fn status_bits(s: Option<Unsupported>) -> u64 {
    match s {
        None => 0,
        Some(Unsupported::Brickwall) => 1,
        Some(Unsupported::Slope(db)) => 2 << 32 | u64::from(db.to_bits()),
    }
}

pub(super) fn sections_bits(s: &Sections, out: &mut Vec<u64>) {
    out.push(s.as_slice().len() as u64);
    for b in s.as_slice() {
        out.extend([b.b0, b.b1, b.b2, b.a1, b.a2].map(f64::to_bits));
    }
}

fn path_bits(p: &Path, out: &mut Vec<u64>) {
    match p.topology {
        Topology::Off => out.push(0),
        Topology::On(shape, slope) => out.extend([1, shape as u64, slope_bits(slope)]),
    }
    sections_bits(&p.sections, out);
    out.extend(p.state.iter().flatten().flatten().map(|v| v.to_bits()));
}

fn band_bits(b: &Band, out: &mut Vec<u64>) {
    params_bits(b.target, out);
    params_bits(b.glide, out);
    out.push(status_bits(b.status));
    let s = &b.smoother;
    out.extend(s.cur.iter().chain(&s.target).map(|v| v.to_bits()));
    path_bits(&b.active, out);
    path_bits(&b.old, out);
    out.extend([b.fade_left as u64, u64::from(b.restart)]);
}

/// The live processor's counterpart of `reference::EqProcessor::fingerprint`, field for field
/// (the band's design cache is a memo of pure calls and decides nothing).
fn fingerprint(p: &EqProcessor) -> Vec<u64> {
    let slot = |s: Option<usize>| s.map_or(u64::MAX, |s| s as u64);
    let mut out = vec![
        p.fs.to_bits(),
        p.channels as u64,
        p.k.to_bits(),
        p.fade_len as u64,
        p.chunk_pos as u64,
    ];
    for b in &p.bands {
        band_bits(b, &mut out);
    }
    let solo = &p.solo;
    out.extend([
        slot(solo.requested),
        slot(solo.slot),
        u64::from(solo.on),
        solo.w as u64,
    ]);
    band_bits(&solo.path, &mut out);
    out
}

// ---- the harness ----

/// Block sizes, cycled: whole chunks, a split chunk, several chunks, one sample.
const BLOCKS: [usize; 4] = [64, 37, 128, 1];

type Set = [Option<BandParams>; MAX_BANDS];

/// A scenario step: the block it runs before, and its change to the set.
type Step<'a> = (usize, &'a dyn Fn(&mut Set));

/// One scenario: both processors, the host's last-sent bands, the noise generator.
struct Run {
    name: &'static str,
    new: EqProcessor,
    old: RefEq,
    channels: usize,
    sent: Set,
    noise: u32,
    block: usize,
}

impl Run {
    fn new(name: &'static str, fs: f64, channels: usize) -> Run {
        let run = Run {
            name,
            new: EqProcessor::new(fs, channels),
            old: RefEq::new(fs, channels),
            channels,
            sent: [None; MAX_BANDS],
            noise: 0x5eed,
            block: 0,
        };
        run.compare("new");
        run
    }

    /// Hands every band whose value under `scale` changed to both processors, as the plugin's
    /// `sync_bands` does (`sauceeq-plugin/src/lib.rs`).
    fn sync(&mut self, set: &Set, scale: f64) {
        for (i, (sent, band)) in self.sent.iter_mut().zip(set).enumerate() {
            let band = band.map(|b| b.with_gain_scale(scale));
            if band != *sent {
                self.new.set_band(i, band);
                self.old.set_band(i, band);
                *sent = band;
            }
        }
    }

    fn solo(&mut self, slot: Option<usize>) {
        self.new.set_solo(slot);
        self.old.set_solo(slot);
    }

    fn rate(&mut self, fs: f64) {
        self.new.set_sample_rate(fs);
        self.old.set_sample_rate(fs);
        self.compare("set_sample_rate");
    }

    /// One block of fresh noise through both, then everything compared.
    fn block(&mut self) {
        let len = BLOCKS[self.block % BLOCKS.len()];
        let mut a = vec![vec![0.0f32; len]; self.channels];
        for ch in &mut a {
            for s in ch.iter_mut() {
                self.noise = self
                    .noise
                    .wrapping_mul(1_664_525)
                    .wrapping_add(1_013_904_223);
                *s = ((self.noise >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * 0.25;
            }
        }
        let mut b = a.clone();
        let mut refs: Vec<&mut [f32]> = a.iter_mut().map(|c| c.as_mut_slice()).collect();
        self.new.process(&mut refs);
        let mut refs: Vec<&mut [f32]> = b.iter_mut().map(|c| c.as_mut_slice()).collect();
        self.old.process(&mut refs);
        for (ch, (x, y)) in a.iter().zip(&b).enumerate() {
            for (i, (x, y)) in x.iter().zip(y).enumerate() {
                assert_eq!(
                    x.to_bits(),
                    y.to_bits(),
                    "{}: block {}, channel {ch}, sample {i}: {x} vs {y}",
                    self.name,
                    self.block
                );
            }
        }
        self.compare("process");
        self.block += 1;
    }

    fn blocks(&mut self, n: usize) {
        for _ in 0..n {
            self.block();
        }
    }

    fn compare(&self, after: &str) {
        for i in 0..=MAX_BANDS {
            assert_eq!(
                self.new.band_status(i),
                self.old.band_status(i),
                "{}: block {} ({after}): band_status({i})",
                self.name,
                self.block
            );
        }
        let (new, old) = (fingerprint(&self.new), self.old.fingerprint());
        assert_eq!(new.len(), old.len(), "{}: block {}", self.name, self.block);
        if let Some(at) = new.iter().zip(&old).position(|(n, o)| n != o) {
            panic!(
                "{}: block {} ({after}): state differs at fingerprint word {at}: {:#x} vs {:#x}",
                self.name, self.block, new[at], old[at]
            );
        }
    }
}

fn band(shape: Shape, slope: f32, hz: f64, db: f64, q: f64) -> BandParams {
    BandParams {
        shape,
        slope: Slope::DbPerOct(slope),
        freq_hz: hz,
        gain_db: db,
        q,
        enabled: true,
    }
}

/// The 24 bands of the stress test (`sauceeq-plugin/tests/rt_safety.rs`
/// `HostParams::use_24_bands`): shapes cycling the ten shape indices at 96 dB/oct (bands 13
/// and 21 at 30), 30 Hz · 1.3ⁿ, ±3 dB. `bell18` puts an 18 dB/oct Bell (+3 dB, its root angle
/// moves with the gain) in slot 20, the second All Pass.
fn stress_set(bell18: bool) -> Set {
    let mut set = [None; MAX_BANDS];
    for (i, slot) in set.iter_mut().enumerate() {
        let n = i + 1;
        let boost = n % 2 == 0 || n == 1 || n == 21;
        let slope = if n == 13 || n == 21 { 30.0 } else { 96.0 };
        let hz = f64::from(30.0f32 * 1.3f32.powi(i as i32));
        let db = if boost { 3.0 } else { -3.0 };
        *slot = Some(band(Shape::ALL[i % 10], slope, hz, db, 1.0));
    }
    if bell18 {
        set[19] = Some(band(Bell, 18.0, set[19].unwrap().freq_hz, 3.0, 1.0));
    }
    set
}

/// The stress test's Depth ramp (`gain_scale_ramp`): a 2 s sine between 0 and 2, in f32 as
/// the host parameter carries it.
fn ramp(block: usize) -> f64 {
    f64::from(1.0 + (std::f32::consts::TAU * block as f32 / 1500.0).sin())
}

// ---- scenarios (spec acceptance 1 (a)–(e), approval item 7) ----

// (a) Nothing moving: the bands fade in from unused, then run steady.
#[test]
fn bit_exact_a_steady() {
    let mut run = Run::new("a steady", 48_000.0, 2);
    run.sync(&stress_set(true), 1.0);
    run.blocks(600);
}

// (b) Depth moving every block (the stress test's ramp, one whole period, which reaches
// exactly 0 and 2), on the stress test's own set and on the set with the 18 dB/oct Bell; then
// Depth held at exactly 0 (every gain ±0.0, the cuts −0.0) and released.
fn ramp_run(name: &'static str, fs: f64, channels: usize, set: &Set, rate_change: Option<f64>) {
    let mut run = Run::new(name, fs, channels);
    for block in 0..1500 {
        if block == 700
            && let Some(fs) = rate_change
        {
            run.rate(fs);
        }
        run.sync(set, ramp(block));
        run.block();
    }
    for scale in [0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 2.0] {
        run.sync(set, scale);
        run.blocks(40);
    }
}

#[test]
fn bit_exact_b_gain_scale_ramp_stress_set() {
    ramp_run("b ramp stress set", 48_000.0, 2, &stress_set(false), None);
}

#[test]
fn bit_exact_b_gain_scale_ramp_with_18_db_bell_and_rate_change() {
    let set = stress_set(true);
    ramp_run("b ramp 18 dB Bell", 48_000.0, 2, &set, Some(44_100.0));
}

#[test]
fn bit_exact_b_gain_scale_ramp_96k() {
    ramp_run("b ramp 96 kHz", 96_000.0, 2, &stress_set(true), None);
}

#[test]
fn bit_exact_b_gain_scale_ramp_mono() {
    ramp_run("b ramp mono", 48_000.0, 1, &stress_set(true), None);
}

// (c) One band's frequency, gain and Q every block (the 96 dB/oct Bell of slot 1, its gain
// through 0 dB both ways), while a Even Tilt and the 18 dB/oct Bell glide through 0 dB.
#[test]
fn bit_exact_c_one_band_automated() {
    let mut run = Run::new("c one band", 48_000.0, 2);
    let mut set = stress_set(true);
    for block in 0..900 {
        let t = block as f64 / 900.0;
        let b0 = set[0].as_mut().unwrap();
        b0.freq_hz = 40.0 + 15_000.0 * t;
        b0.gain_db = 12.0 * (6.0 * t).sin();
        b0.q = 0.3 + 6.0 * t;
        set[8].as_mut().unwrap().gain_db = 6.0 * (5.0 * t).cos();
        set[19].as_mut().unwrap().gain_db = 9.0 * (4.0 * t).cos();
        run.sync(&set, 1.0);
        run.block();
    }
}

// (d) Topology changes: shape, slope (to unsupported slopes and back), enable, used, a section
// count change, changes held during a fade (latest wins), a glide inside a fade.
#[test]
fn bit_exact_d_topology() {
    let mut run = Run::new("d topology", 48_000.0, 2);
    let mut set = stress_set(true);
    run.sync(&set, 1.0);
    run.blocks(40);
    let steps: [Step; 14] = [
        (0, &|s| s[0].as_mut().unwrap().shape = LowShelf),
        (2, &|s| s[0].as_mut().unwrap().slope = Slope::DbPerOct(30.5)),
        (3, &|s| s[0].as_mut().unwrap().slope = Slope::DbPerOct(48.0)),
        (12, &|s| s[5].as_mut().unwrap().enabled = false),
        (20, &|s| s[5].as_mut().unwrap().enabled = true),
        (30, &|s| s[7] = None),
        (34, &|s| {
            s[7] = Some(band(TiltShelf, 12.0, 700.0, -9.0, 2.0))
        }),
        (50, &|s| {
            s[9].as_mut().unwrap().slope = Slope::DbPerOct(12.0)
        }),
        (52, &|s| s[9].as_mut().unwrap().freq_hz = 2000.0),
        (60, &|s| {
            s[5].as_mut().unwrap().slope = Slope::DbPerOct(18.0)
        }),
        (66, &|s| s[2].as_mut().unwrap().slope = Slope::Brickwall),
        (80, &|s| s[2].as_mut().unwrap().slope = Slope::DbPerOct(6.0)),
        (81, &|s| s[5].as_mut().unwrap().shape = BandPass),
        (90, &|s| s[1].as_mut().unwrap().shape = HighCut),
    ];
    let mut block = 0;
    for (at, step) in steps {
        while block < at {
            run.sync(&set, 1.0);
            run.block();
            block += 1;
        }
        step(&mut set);
        // Gain moving too, so glides run inside the fades.
        run.sync(&set, 1.0 + 0.01 * block as f64);
        run.block();
        block += 1;
    }
    run.sync(&set, 1.0);
    run.blocks(200);
}

// (e) Solo: on (at rest), a slot switch, a switch during that fade (held), the soloed band
// moving and turned unused and back, off (the fade-out), on again on a cut.
#[test]
fn bit_exact_e_solo() {
    let mut run = Run::new("e solo", 48_000.0, 2);
    let mut set = stress_set(true);
    run.sync(&set, 1.0);
    run.blocks(30);
    run.solo(Some(0));
    run.blocks(50);
    run.solo(Some(3));
    run.blocks(3);
    run.solo(Some(6));
    run.blocks(40);
    for block in 0..30 {
        set[6].as_mut().unwrap().freq_hz = 500.0 + 40.0 * block as f64;
        run.sync(&set, 1.0);
        run.block();
    }
    set[6] = None;
    run.sync(&set, 1.0);
    run.blocks(10);
    set[6] = Some(band(BandPass, 12.0, 900.0, 0.0, 3.0));
    run.sync(&set, 1.0);
    run.blocks(20);
    run.solo(None);
    run.blocks(30);
    run.solo(Some(2));
    run.blocks(40);
    run.solo(None);
    run.blocks(40);
}

// Approval item 7: sections above 0.45·fs at 44.1 kHz (the fallback blends), a Tilt Shelf at
// +18 dB, Q 10, 4 kHz (the structure-error blend, `t_fit` > 0), a 12 dB/oct Bell and odd-order
// shelves gliding through 0 dB, first-order cuts; all gliding under a Depth ramp, then a
// rate change mid-stream.
#[test]
fn bit_exact_extremes() {
    let mut set: Set = [None; MAX_BANDS];
    let bands = [
        band(HighShelf, 96.0, 20_000.0, 6.0, 1.0),
        band(Bell, 96.0, 21_000.0, 9.0, 2.0),
        band(Bell, 12.0, 20_500.0, -6.0, 4.0),
        band(Bell, 12.0, 300.0, 0.5, 0.7),
        band(LowCut, 18.0, 19_000.0, 0.0, 2.0),
        band(HighCut, 6.0, 15_000.0, 0.0, 1.0),
        band(Notch, 24.0, 20_000.0, 0.0, 5.0),
        band(TiltShelf, 12.0, 4000.0, 18.0, 10.0),
        band(TiltShelf, 30.0, 18_000.0, 12.0, 0.5),
        band(LowShelf, 18.0, 60.0, 1.0, 3.0),
        band(HighShelf, 6.0, 9000.0, -1.0, 1.0),
        band(FlatTilt, 6.0, 12_000.0, 1.5, 1.0),
        band(AllPass, 24.0, 21_500.0, 0.0, 8.0),
        band(BandPass, 48.0, 21_000.0, 0.0, 0.3),
        band(LowCut, 96.0, 10.0, 0.0, 40.0),
        band(Bell, 30.0, 16_000.0, -18.0, 12.0),
    ];
    for (slot, b) in set.iter_mut().zip(bands) {
        *slot = Some(b);
    }
    let mut run = Run::new("extremes", 44_100.0, 2);
    for block in 0..700 {
        if block == 400 {
            run.rate(48_000.0);
        }
        // Through 0 dB and back: every gain band crosses zero.
        let scale = (std::f64::consts::TAU * block as f64 / 350.0).cos();
        run.sync(&set, scale);
        run.block();
    }
}
