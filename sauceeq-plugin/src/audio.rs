//! Audio-thread side of the analyzer: two lock-free SPSC rings (`rtrb`) carry mono-summed
//! pre- and post-EQ
//! samples to the UI thread, which owns the FFT (`sauceeq_ui::analyzer_view`).
//!
//! Real-time rules honoured here: the producers are created in
//! `Plugin::activate`; `push_pre` / `push_post` never allocate, lock, block
//! or panic — when a ring is full the surplus samples are **dropped** and
//! counted, never waited for. The only cross-thread signal besides the rings
//! is `PollSubNotifier::notify()`, a relaxed atomic store that makes
//! iced_baseview emit its poll event on the next poll tick.
//!
//! Spike scope: mono sum `(L+R)/2` — stereo handling is a
//! later decision; the consumers are handed to the editor through
//! [`SharedAnalyzerConsumers`], a mutex the UI thread locks to take them and
//! the audio thread never touches.
//!
//! Editor design: call
//! [`take_consumers`] on every poll tick, before draining. `None` means
//! nothing changed and the view keeps its sources; `Some` means the plugin
//! (re)activated and created fresh rings, so the editor rebuilds its
//! `AnalyzerView` from them — the old consumers it held are abandoned and
//! simply dropped. The cost per tick is one uncontended mutex lock on the
//! UI thread.
//!
//! `PollSubNotifier` is a sticky flag (iced_baseview 0.6.0
//! `src/shell/mod.rs:59-65`: `notify` stores `true`, the shell `swap`s it to
//! `false` when it emits the poll event), so a notification issued while no
//! editor is open is still pending when one opens. That is what lets a
//! late-opening editor recover from a ring that filled up meanwhile: a full
//! ring pushes nothing and so issues no new notification, but the last one
//! is still set, the first poll drains the ring and the flow resumes.

use std::sync::{Arc, Mutex};

use nice_plug_iced::iced::PollSubNotifier;
use rtrb::{Consumer, Producer, RingBuffer};
use sauceeq_dsp::analyzer::Resolution;
use sauceeq_ui::analyzer_view::SampleSource;

/// Ring capacity lower bound in host blocks: `4 × max_buffer_size × channels` samples.
pub const TAP_CAPACITY_BLOCKS: usize = 4;

/// Ring capacity lower bound in seconds of audio. Deviation from the spec's
/// block-based minimum alone (reported): at 64-sample buffers four blocks are
/// 5 ms, shorter than iced_baseview's 1/64 s poll interval, so the ring would
/// overrun every frame and the analyzer would miss most of the signal exactly
/// in the 24-band stress configuration. A quarter second also rides out a UI stall
/// (resize, menu) without dropping; 12 000 `f32` per ring at 48 kHz.
pub const TAP_MIN_SECONDS: f32 = 0.25;

/// The audio thread notifies the UI after this many mono samples have been
/// pushed: one hop of the finest resolution, i.e. "a frame's worth" at the
/// highest update rate. Coarser resolutions simply accumulate several
/// notifications per frame; the flag is a single atomic store either way.
pub const NOTIFY_EVERY_SAMPLES: usize = Resolution::Low.hop();

/// Ring capacity for the given activation parameters (see the two bounds).
#[must_use]
pub fn tap_capacity(max_buffer_size: u32, channels: usize, sample_rate: f32) -> usize {
    let by_blocks = TAP_CAPACITY_BLOCKS * max_buffer_size as usize * channels.max(1);
    let by_time = (sample_rate.max(0.0) * TAP_MIN_SECONDS).ceil() as usize;
    let capacity = by_blocks.max(by_time).max(1);
    // A ring smaller than the notification interval would fill up before the
    // UI is ever woken (`push_pre` notifies every NOTIFY_EVERY_SAMPLES pushed
    // samples). Any real sample rate satisfies this through `by_time`.
    debug_assert!(
        capacity > NOTIFY_EVERY_SAMPLES,
        "tap capacity {capacity} must exceed the notify interval {NOTIFY_EVERY_SAMPLES}"
    );
    capacity
}

/// Producer side: owned by the plugin, fed from `process()`.
pub struct AnalyzerTaps {
    pre: Producer<f32>,
    post: Producer<f32>,
    notifier: PollSubNotifier,
    /// While the global bypass is on nothing is pushed,
    /// so the UI's spectra release to silence.
    bypass: bool,
    since_notify: usize,
    dropped: u64,
    capacity: usize,
    /// Samples the last `push_pre` wrote, which the next `push_post` writes too: the post
    /// ring always receives exactly the pre ring's samples (issue #4: no false fill on a flat EQ).
    post_quota: usize,
}

impl std::fmt::Debug for AnalyzerTaps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnalyzerTaps")
            .field("capacity", &self.capacity)
            .field("bypass", &self.bypass)
            .field("dropped", &self.dropped)
            .finish_non_exhaustive()
    }
}

/// Consumer side: taken once by the UI thread.
pub struct AnalyzerConsumers {
    /// Pre-EQ mono samples.
    pub pre: RingSource,
    /// Post-EQ mono samples.
    pub post: RingSource,
    /// Sample rate the rings were created for (the UI builds its analyzers
    /// from it).
    pub sample_rate: f32,
}

impl std::fmt::Debug for AnalyzerConsumers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnalyzerConsumers")
            .field("sample_rate", &self.sample_rate)
            .finish_non_exhaustive()
    }
}

/// Slot the plugin fills in `activate` and the editor empties. The audio
/// thread never locks it (`process` only sees [`AnalyzerTaps`]).
pub type SharedAnalyzerConsumers = Arc<Mutex<Option<AnalyzerConsumers>>>;

/// Takes the consumers out of the shared slot: `Some` exactly once per
/// `activate`, when the plugin created new rings that nobody took yet;
/// `None` otherwise. UI thread only; call it every poll tick (module docs).
#[must_use]
pub fn take_consumers(shared: &SharedAnalyzerConsumers) -> Option<AnalyzerConsumers> {
    shared.lock().ok().and_then(|mut slot| slot.take())
}

impl AnalyzerTaps {
    /// Creates both rings. Allocates; call from `activate`, never from
    /// `process`.
    #[must_use]
    pub fn new(
        sample_rate: f32,
        max_buffer_size: u32,
        channels: usize,
        notifier: PollSubNotifier,
    ) -> (Self, AnalyzerConsumers) {
        let capacity = tap_capacity(max_buffer_size, channels, sample_rate);
        let (pre, pre_consumer) = RingBuffer::new(capacity);
        let (post, post_consumer) = RingBuffer::new(capacity);
        (
            Self {
                pre,
                post,
                notifier,
                bypass: false,
                since_notify: 0,
                dropped: 0,
                capacity,
                post_quota: 0,
            },
            AnalyzerConsumers {
                pre: RingSource {
                    consumer: pre_consumer,
                },
                post: RingSource {
                    consumer: post_consumer,
                },
                sample_rate,
            },
        )
    }

    /// Capacity of each ring in samples.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Samples dropped because a ring was full (both rings combined).
    #[must_use]
    pub fn dropped_samples(&self) -> u64 {
        self.dropped
    }

    /// Global bypass disables the analyzer: while set,
    /// `push_pre` / `push_post` push nothing and do not notify the UI.
    ///
    /// Switching the bypass **on** notifies the UI once, so it gets one
    /// wake-up to show that the input stopped (drain what is queued, start
    /// the release); the timer that keeps the release running after that
    /// is the UI side's. Switching it off needs nothing: the next pushes notify.
    /// Real-time safe (an atomic store at most).
    pub fn set_bypass(&mut self, bypass: bool) {
        if bypass && !self.bypass {
            self.since_notify = 0;
            self.notifier.notify();
        }
        self.bypass = bypass;
    }

    /// Whether the taps are currently bypassed.
    #[must_use]
    pub fn is_bypassed(&self) -> bool {
        self.bypass
    }

    /// `Plugin::reset` counterpart: clears the counters. The rings keep
    /// whatever the UI has not drained yet (clearing is the consumer's side).
    /// Real-time safe.
    pub fn reset(&mut self) {
        self.since_notify = 0;
        self.dropped = 0;
        self.post_quota = 0;
    }

    /// Pushes the mono sum of `channels` into the pre-EQ ring and notifies
    /// the UI every [`NOTIFY_EVERY_SAMPLES`] samples. Call before the EQ runs.
    ///
    /// Writes only as many samples as **both** rings have room for, and the
    /// following [`Self::push_post`] writes the same count, so a full ring drops
    /// the same samples on both sides. The UI drains the two rings one after the
    /// other; when they are full, a block pushed between the two drains would
    /// otherwise be kept by the pre ring and dropped by the post ring, and the
    /// post stream would run a block ahead of the pre stream from then on — two
    /// spectra of the same signal, differing wherever a window holds less than a
    /// few cycles (the lowest bins; issue #4). The post ring cannot lose room
    /// before `push_post` (only the consumer acts in between, and it frees slots).
    pub fn push_pre(&mut self, channels: &[&mut [f32]]) {
        if self.bypass {
            self.post_quota = 0;
            return;
        }
        let room = self.post.slots();
        let (pushed, dropped) = push_mono(&mut self.pre, channels, room);
        self.post_quota = pushed;
        self.dropped += dropped as u64;
        self.since_notify += pushed;
        if self.since_notify >= NOTIFY_EVERY_SAMPLES {
            self.since_notify = 0;
            self.notifier.notify();
        }
    }

    /// Pushes the mono sum of `channels` into the post-EQ ring: the count the
    /// preceding [`Self::push_pre`] wrote, the rest counted as dropped. Call
    /// after the EQ has run, once per `push_pre`.
    pub fn push_post(&mut self, channels: &[&mut [f32]]) {
        let quota = std::mem::take(&mut self.post_quota);
        if self.bypass {
            return;
        }
        let (pushed, dropped) = push_mono(&mut self.post, channels, quota);
        // The post ring cannot lose room between the taps and gets the channels `push_pre` got,
        // so it takes the whole quota; a caller that breaks this lets pre run ahead (debug only).
        debug_assert_eq!(pushed, quota, "push_post wrote less than push_pre");
        self.dropped += dropped as u64;
    }
}

/// Writes `mean(channels)` per sample into `producer`, as many as fit and at
/// most `limit`. Returns `(pushed, dropped)`. No allocation, no blocking, no
/// panics: the sample count is the shortest channel and the write is bounded by
/// the free slots.
fn push_mono(
    producer: &mut Producer<f32>,
    channels: &[&mut [f32]],
    limit: usize,
) -> (usize, usize) {
    let samples = channels.iter().map(|c| c.len()).min().unwrap_or(0);
    if samples == 0 {
        return (0, 0);
    }
    let scale = 1.0 / channels.len() as f32;
    let fit = samples.min(producer.slots()).min(limit);
    let pushed = match producer.write_chunk_uninit(fit) {
        Ok(chunk) if fit > 0 => chunk
            .fill_from_iter((0..fit).map(|i| channels.iter().map(|c| c[i]).sum::<f32>() * scale)),
        _ => 0,
    };
    (pushed, samples - pushed)
}

/// `rtrb::Consumer` as the UI's [`SampleSource`]: one `read_chunk` of
/// what is queued (up to the limit), handed over as the ring's (at most two) slices.
pub struct RingSource {
    consumer: Consumer<f32>,
}

impl std::fmt::Debug for RingSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RingSource")
            .field("queued", &self.consumer.slots())
            .finish()
    }
}

impl RingSource {
    /// Samples currently queued.
    #[must_use]
    pub fn queued(&self) -> usize {
        self.consumer.slots()
    }
}

impl SampleSource for RingSource {
    fn queued(&self) -> usize {
        self.consumer.slots()
    }

    fn drain_at_most(&mut self, max: usize, sink: &mut dyn FnMut(&[f32])) -> usize {
        let queued = self.consumer.slots().min(max);
        if queued == 0 {
            return 0;
        }
        let Ok(chunk) = self.consumer.read_chunk(queued) else {
            return 0;
        };
        let (first, second) = chunk.as_slices();
        if !first.is_empty() {
            sink(first);
        }
        if !second.is_empty() {
            sink(second);
        }
        chunk.commit_all();
        queued
    }
}

#[cfg(test)]
mod tests;
