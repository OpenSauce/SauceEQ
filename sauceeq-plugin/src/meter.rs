//! Audio-thread side of the output meter and its clip indicator: each block's per-channel
//! sample peak, max |x| of what leaves the plug-in,
//! max-merged into one atomic per channel until the UI takes it.
//!
//! **Publication.** [`MeterPeaks`] holds two `AtomicU32`s (f32 bits), made once in
//! the constructor ([`crate::SauceEq::starting_from`]) and never replaced, so an editor's clone survives `activate`. The audio
//! thread merges with `fetch_max` on the bits: every stored value is non-negative and finite
//! (`abs` turns −0.0 into +0.0, non-finite samples are skipped), and for those the bits' `u32`
//! order is the numeric order, so `fetch_max` is an exact f32 max. The UI takes with `swap(0)`.
//!
//! **Wake.** A block that takes a slot from 0 to above 0 notifies the UI once
//! ([`MeterTap::publish`]); zeros never notify, and further blocks before the next take do not
//! either (the slot is not 0). So the UI is woken by the first block that carries signal after
//! each take, also while the analyzer sends nothing (Bypass, the analyzer off).
//!
//! **Channel count**. [`MeterPeaks`] also carries how many channels the
//! instance has, set by `activate` (main thread) and read by the editor each frame: the editor
//! draws one track with one channel. It lives here because these slots are the one shared
//! object that is made once and outlives every `activate`, so an open editor follows a
//! re-activate with no new plumbing. The audio thread never touches it. Its wake is ordered as
//! the peaks' is: a `Release` fence before `notify()`, an `Acquire` fence before the read.
//!
//! **Real-time.** No lock, allocation, system call, log or panic: per block ≤ 2 relaxed loads,
//! ≤ 2 `fetch_max` (`ldumax` on aarch64 LSE; a `cmpxchg` loop on x86_64 whose only rival is the UI's
//! swap, at most once per frame, so at most one retry per take), one fence and one relaxed store
//! when it wakes. The fold is 2·N·(abs, compare, select, max) over the block.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering, fence};

use nice_plug_iced::iced::PollSubNotifier;

/// The two peak slots (L, R) shared by the audio thread and the editor: f32 bits of the largest
/// |sample| since the UI's last [`MeterPeaks::take`], 0 = none; and the instance's channel count
/// ([`MeterPeaks::channels`]).
#[derive(Debug)]
pub struct MeterPeaks {
    peaks: [AtomicU32; 2],
    /// The instance's main-output channel count, 1 or 2; 2 until an `activate` says otherwise
    /// (stereo is the first layout).
    channels: AtomicU32,
}

impl Default for MeterPeaks {
    fn default() -> Self {
        Self {
            peaks: Default::default(),
            channels: AtomicU32::new(2),
        }
    }
}

impl MeterPeaks {
    /// The instance's channel count as the last `activate` set it (2 before any): the editor
    /// draws one meter track with 1. Paired as the peaks' wake: the
    /// `Acquire` fence here pairs with the `Release` fence [`MeterTap::set_channels`] puts before
    /// its `notify()`, so the frame the wake's flag brings reads the new count, not the old one.
    #[must_use]
    pub fn channels(&self) -> usize {
        // An `Acquire` load alone would not pair: the UI's flag read (the shell's `Relaxed` swap)
        // is the access that sees the `Release` side's store, so the fence must follow it.
        fence(Ordering::Acquire);
        self.channels.load(Ordering::Relaxed) as usize
    }

    /// Stores the channel count, clamped to 1 … 2. Returns whether it changed. Main thread. The
    /// store is `Relaxed`; its ordering for the wake is the caller's fence ([`MeterTap::set_channels`]).
    pub fn set_channels(&self, channels: usize) -> bool {
        let n = channels.clamp(1, 2) as u32;
        self.channels.swap(n, Ordering::Relaxed) != n
    }

    /// Max-merges one block's per-channel peaks (each finite and ≥ +0.0: [`block_peak`]) into the
    /// slots. Returns whether a slot went from 0 to above 0: the UI must be woken. All `Relaxed`;
    /// the ordering for the wake is the caller's fence ([`MeterTap::publish`]).
    pub fn merge(&self, block: [f32; 2]) -> bool {
        let mut woke = false;
        for (slot, p) in self.peaks.iter().zip(block) {
            let bits = p.to_bits();
            // Equal or smaller: nothing to store, no read-modify-write.
            if bits > slot.load(Ordering::Relaxed) {
                let prev = slot.fetch_max(bits, Ordering::Relaxed);
                woke |= prev == 0;
            }
        }
        woke
    }

    /// The linear sample peaks (L, R) since the last call, emptying the slots. UI thread.
    pub fn take(&self) -> [f32; 2] {
        // Review condition 1: pairs with the `Release` fence `MeterTap::publish` puts before its
        // `notify()`. The UI reads the notifier's flag (the shell's swap) before it calls this;
        // without the pair a weakly ordered CPU could show the UI the flag and a stale 0 here,
        // and every later block would then see the slot non-zero and never wake the UI again
        // (in Bypass no analyzer wake arrives, so the meter would stay dark).
        fence(Ordering::Acquire);
        self.peaks
            .each_ref()
            .map(|slot| f32::from_bits(slot.swap(0, Ordering::Relaxed)))
    }
}

/// The largest finite |x| of `samples`, +0.0 for none. NaN and ±inf are skipped: they would
/// poison the UI's dB maths.
/// Branch-free (a compare and a select per sample), so the loop can vectorise.
#[must_use]
pub fn block_peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0f32, |m, x| {
        let a = x.abs();
        // `NaN <= MAX` and `inf <= MAX` are false.
        if a <= f32::MAX { m.max(a) } else { m }
    })
}

/// The audio thread's handle: the shared slots and the editor's wake flag. A plain field of the
/// plug-in; `reset` / `activate` leave the slots alone.
#[derive(Debug)]
pub struct MeterTap {
    shared: Arc<MeterPeaks>,
    notifier: PollSubNotifier,
}

impl MeterTap {
    /// A tap over fresh slots, waking through `notifier`. Allocates (the `Arc`): main thread only.
    #[must_use]
    pub fn new(notifier: PollSubNotifier) -> Self {
        Self {
            shared: Arc::new(MeterPeaks::default()),
            notifier,
        }
    }

    /// The slots, for the editor's backend.
    #[must_use]
    pub fn shared(&self) -> Arc<MeterPeaks> {
        Arc::clone(&self.shared)
    }

    /// Records the instance's channel count (`activate`, main thread; clamped to 1 … 2) and
    /// wakes the editor if it changed, so a window open across a re-activate redraws its meter
    /// with the new count on the next frame. Never called by the audio thread.
    pub fn set_channels(&self, channels: usize) {
        if self.shared.set_channels(channels) {
            // As `publish`: the count happens-before the UI's read that
            // follows the flag (the `Acquire` fence in `MeterPeaks::channels`).
            fence(Ordering::Release);
            self.notifier.notify();
        }
    }

    /// Publishes the block in `channels` (what leaves the plug-in, after `run`). Review condition
    /// 3: the channels are reached through `get` only — one channel fills both slots (mono: the
    /// editor draws slot 0 alone on one track), more than two use the first two,
    /// none does nothing.
    /// Condition 2: at most one `notify()` per block, sent when a slot goes from 0 to above 0.
    pub fn publish(&self, channels: &[&mut [f32]]) {
        let Some(left) = channels.first() else {
            return;
        };
        let right = channels.get(1).unwrap_or(left);
        if self.shared.merge([block_peak(left), block_peak(right)]) {
            // Review condition 1: everything the slots hold happens-before the UI's take that
            // follows the flag (the `Acquire` fence in `MeterPeaks::take`). All-`Relaxed` would
            // let the UI see the flag and a stale 0, and no later block would wake it again.
            fence(Ordering::Release);
            self.notifier.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use nice_plug::prelude::*;

    use crate::SauceEq;
    use crate::params::SauceEqParams;

    /// 10^(−6/20).
    const MINUS_6_DB: f32 = 0.501_187_2;
    /// 10^(+6/20): the output of a +12 dB Bell at its centre on a −6 dBFS sine.
    const PLUS_6_DB: f32 = 1.995_262_3;

    /// `len` samples of a 1 kHz sine of amplitude `amp` at 48 kHz: sample 12 of each 48-sample
    /// period is the crest, so the sample peak is `amp` itself.
    fn sine(amp: f32, len: usize) -> Vec<f32> {
        (0..len)
            .map(|n| amp * (std::f32::consts::TAU * n as f32 / 48.0).sin())
            .collect()
    }

    /// A reset plug-in at 48 kHz over `params`.
    fn plugin(params: SauceEqParams) -> SauceEq {
        let mut plugin = SauceEq {
            params: Arc::new(params),
            ..SauceEq::starting_from(None)
        };
        plugin.reset();
        plugin
    }

    /// Band 1 a used Bell 1 kHz (the default band) at `db`; Bypass `bypass`.
    fn bell(db: f32, bypass: bool) -> SauceEqParams {
        let mut p = SauceEqParams::default();
        let range = p.bands[0].gain.range();
        p.bands[0].used = BoolParam::new("u", true);
        p.bands[0].gain = FloatParam::new("g", db, range);
        p.bypass = BoolParam::new("b", bypass);
        p
    }

    /// Runs `len` samples of sines of amplitudes (`left`, `right`) through `process_channels`
    /// in 64-sample blocks (the slots merge across blocks until a take).
    fn run(plugin: &mut SauceEq, (left, right): (f32, f32), len: usize) {
        let (mut l, mut r) = (sine(left, len), sine(right, len));
        for (l, r) in l.chunks_mut(64).zip(r.chunks_mut(64)) {
            plugin.process_channels(&mut [l, r]);
        }
    }

    /// Part 1: a known sine's peak within 1e-6 of its amplitude, per channel, L and R independent
    /// (0.25 and 0.5 on a flat EQ: no band, output gain 0 dB).
    #[test]
    fn publishes_each_channels_sample_peak() {
        let mut p = plugin(SauceEqParams::default());
        run(&mut p, (0.25, 0.5), 4800);
        let [pl, pr] = p.meter.shared().take();
        assert!((pl - 0.25).abs() < 1e-6, "L {pl}");
        assert!((pr - 0.5).abs() < 1e-6, "R {pr}");
        assert_eq!(
            p.meter.shared().take(),
            [0.0, 0.0],
            "the take empties the slots"
        );
    }

    /// Part 1, "the output is not clipped inside the plug-in": a +12 dB Bell at 1 kHz on a
    /// −6 dBFS 1 kHz sine publishes ≈ +6 dBFS (1.995), above 1.0. (The spec's +6 dB band gives
    /// exactly 0 dBFS, 1.000, which cannot show "above 1.0": reported.)
    #[test]
    fn peak_above_full_scale_is_published_unclipped() {
        let mut p = plugin(bell(12.0, false));
        run(&mut p, (MINUS_6_DB, MINUS_6_DB), 9600);
        let _ = p.meter.shared().take(); // the EQ's start
        run(&mut p, (MINUS_6_DB, MINUS_6_DB), 9600);
        let [pl, pr] = p.meter.shared().take();
        for peak in [pl, pr] {
            assert!(peak > 1.0, "{peak}");
            // The sampled crest of the filtered sine is within 0.2 % of its amplitude.
            assert!((peak / PLUS_6_DB - 1.0).abs() < 0.005, "{peak}");
        }
    }

    /// Part 1: settled Bypass publishes the dry input's peak (the +12 dB band is not heard).
    /// INFERRED: the meter while bypassed is not measured.
    #[test]
    fn settled_bypass_publishes_the_dry_peak() {
        let mut p = plugin(bell(12.0, true));
        run(&mut p, (MINUS_6_DB, 0.25), 4800);
        let [pl, pr] = p.meter.shared().take();
        assert!((pl - MINUS_6_DB).abs() < 1e-6, "L {pl}");
        assert!((pr - 0.25).abs() < 1e-6, "R {pr}");
    }

    /// Condition 3: one channel fills both slots, three use the first two, none does nothing.
    #[test]
    fn channels_through_get_only() {
        let tap = MeterTap::new(PollSubNotifier::new());
        let mut mono = [0.5f32, -0.75];
        tap.publish(&[&mut mono[..]]);
        assert_eq!(tap.shared().take(), [0.75, 0.75], "mono");
        let (mut a, mut b, mut c) = ([0.1f32], [-0.2f32], [0.9f32]);
        tap.publish(&[&mut a[..], &mut b[..], &mut c[..]]);
        assert_eq!(tap.shared().take(), [0.1, 0.2], "the first two");
        tap.publish(&[]);
        assert_eq!(tap.shared().take(), [0.0, 0.0], "none");
    }

    /// The count is 2 in fresh slots (stereo, the first layout), follows
    /// `set_channels` (clamped to 1 … 2), and reports a change only when there is one (the
    /// tap's wake follows that report).
    #[test]
    fn channel_count_defaults_to_stereo_and_reports_changes() {
        let tap = MeterTap::new(PollSubNotifier::new());
        let peaks = tap.shared();
        assert_eq!(peaks.channels(), 2, "fresh: stereo");
        assert!(!peaks.set_channels(2), "no change");
        assert!(peaks.set_channels(1), "stereo → mono");
        assert_eq!(peaks.channels(), 1);
        assert!(!peaks.set_channels(1));
        tap.set_channels(2);
        assert_eq!(peaks.channels(), 2, "through the tap");
        assert!(peaks.set_channels(0), "clamped up to 1");
        assert_eq!(peaks.channels(), 1);
        assert!(peaks.set_channels(8), "clamped down to 2");
        assert_eq!(peaks.channels(), 2);
    }

    /// Condition 2: a slot going from 0 to above 0 asks for one wake per block; zeros and later
    /// blocks before a take do not; after a take the next signal does again.
    #[test]
    fn wakes_once_per_take_on_the_first_signal() {
        let peaks = MeterPeaks::default();
        assert!(!peaks.merge([0.0, 0.0]), "zeros never wake");
        assert!(peaks.merge([0.5, 0.25]), "both slots 0 → > 0: one wake");
        assert!(!peaks.merge([0.75, 0.5]), "rising, not from 0");
        assert!(!peaks.merge([0.1, 0.1]), "falling");
        assert_eq!(peaks.take(), [0.75, 0.5]);
        assert!(peaks.merge([0.0, 0.1]), "one slot from 0 after the take");
        assert!(peaks.merge([0.2, 0.0]), "the other slot from 0");
    }

    /// The fold skips NaN and ±inf; −0.0 counts as +0.0; subnormals keep the bit order, so the
    /// bits' `fetch_max` is the exact f32 max (also between a subnormal and a normal value).
    #[test]
    fn non_finite_skipped_bit_order_exact() {
        let tiny = f32::from_bits(1); // the smallest subnormal
        let sub = f32::MIN_POSITIVE / 2.0;
        assert_eq!(block_peak(&[f32::NAN, 0.25, f32::INFINITY]), 0.25);
        assert_eq!(block_peak(&[f32::NEG_INFINITY, -0.5, f32::NAN]), 0.5);
        assert_eq!(block_peak(&[f32::NAN]).to_bits(), 0, "only NaN: +0.0");
        assert_eq!(block_peak(&[-0.0]).to_bits(), 0, "−0.0 is +0.0");
        assert_eq!(block_peak(&[]).to_bits(), 0);
        assert_eq!(block_peak(&[tiny, -sub]), sub);
        assert_eq!(block_peak(&[f32::MAX, -f32::MAX]), f32::MAX);
        let peaks = MeterPeaks::default();
        for (a, b) in [
            (tiny, sub),
            (sub, f32::MIN_POSITIVE),
            (0.5, 0.25),
            (sub, 1.0),
        ] {
            let _ = peaks.merge([a, b]);
            let _ = peaks.merge([b, a]);
            assert_eq!(peaks.take(), [a.max(b), a.max(b)], "{a:e} {b:e}");
        }
        let _ = peaks.merge([block_peak(&[-0.0]), tiny]);
        assert_eq!(peaks.take().map(f32::to_bits), [0, 1]);
    }

    /// Part 1: the allocation check of `sauceeq-dsp`'s `push_and_poll_do_not_allocate`, applied to
    /// the tap: publish and take run under `nice_assert_no_alloc::assert_no_alloc` (debug builds
    /// abort on any allocation or free; the guard's liveness is `tests/rt_safety.rs`'s
    /// `control_debug_guard_aborts_on_allocation`). The whole `process_channels` too.
    #[test]
    fn publish_and_take_do_not_allocate() {
        let tap = MeterTap::new(PollSubNotifier::new());
        let shared = tap.shared();
        let mut p = plugin(bell(12.0, false));
        let (mut l, mut r) = (sine(0.5, 512), sine(0.25, 512));
        let peaks = nice_assert_no_alloc::assert_no_alloc(|| {
            for (cl, cr) in l.chunks_mut(64).zip(r.chunks_mut(64)) {
                tap.publish(&[&mut cl[..], &mut cr[..]]);
                p.process_channels(&mut [cl, cr]);
            }
            let _ = p.meter.shared.take();
            shared.take()
        });
        assert!((peaks[0] - 0.5).abs() < 1e-6 && (peaks[1] - 0.25).abs() < 1e-6);
    }
}
