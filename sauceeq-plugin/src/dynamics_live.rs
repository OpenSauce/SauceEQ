//! Audio-thread side of the dynamic bands' live values: once per block, each band's move (dB),
//! detector level (dBFS) and threshold in use (dBFS) as the engine reports them
//! (`EqProcessor::dynamic_state`), for the editor to draw.
//!
//! **Publication.** [`DynamicsSlots`] holds three `AtomicU64`s per band (f64 bits), made once in
//! the constructor ([`crate::SauceEq::starting_from`]) and never replaced, so an editor's clone
//! survives `activate` (the meter's pattern, [`crate::meter`]). Each field is its own atomic and
//! carries either a value the engine reported for that field or [`NONE`]: a band reads `None`
//! when any of its three fields is [`NONE`]. A read that overlaps a block's stores may mix the
//! fields of two blocks, but every field it returns is one the engine reported for that field
//! (an engine value equal to [`NONE`]'s bits is stored as the canonical NaN, so it never reads
//! as `None`).
//!
//! **Wake.** A block that changes any stored field puts one `Release` fence after its stores and
//! notifies the UI once; a block that changes nothing (every band static, or settled) neither
//! stores nor notifies. The UI's read puts an `Acquire` fence first ([`DynamicsSlots::read`]).
//!
//! **Sequence.** Every publication (each `process` call, split sub-blocks included, and
//! `deactivate`) advances a block sequence number ([`DynamicsSlots::sequence`]), changed fields
//! or not, so the editor can tell a report the audio thread keeps confirming from one it stopped
//! updating (the host stopped calling `process` without `deactivate`: the backend's stale rule).
//!
//! **Real-time.** No lock, allocation, system call, log or panic: per block 24 × 3 relaxed loads,
//! a relaxed store per changed field, one relaxed load and store (the sequence), at most one
//! fence and one relaxed store (the notify). Nothing runs per sample.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering, fence};

use nice_plug_iced::iced::PollSubNotifier;
use sauceeq_dsp::band::MAX_BANDS;
use sauceeq_dsp::process::DynamicReadout;
use sauceeq_ui::backend::DynamicsLive;

/// The bits a field holds while its band reports nothing (a NaN no arithmetic produces:
/// sign set, every payload bit set).
pub const NONE: u64 = u64::MAX;

/// `v`'s bits as a slot stores them: never [`NONE`].
fn field_bits(v: f64) -> u64 {
    match v.to_bits() {
        NONE => f64::NAN.to_bits(),
        bits => bits,
    }
}

/// The three live values of every band slot, shared by the audio thread and the editor.
#[derive(Debug)]
pub struct DynamicsSlots {
    /// Per band: move, level, threshold (f64 bits), or [`NONE`].
    bands: [[AtomicU64; 3]; MAX_BANDS],
    /// Publications so far (wraps).
    sequence: AtomicU64,
    /// Whether the active audio layout has a sidechain input ([`DynamicsTap::set_sidechain`]).
    sidechain: AtomicBool,
}

impl Default for DynamicsSlots {
    /// Every band `None`, no sidechain (nothing activated yet).
    fn default() -> Self {
        Self {
            bands: std::array::from_fn(|_| std::array::from_fn(|_| AtomicU64::new(NONE))),
            sequence: AtomicU64::new(0),
            sidechain: AtomicBool::new(false),
        }
    }
}

impl DynamicsSlots {
    /// Whether the layout of the last `activate` has a sidechain input; `false` before the first.
    /// The layout's port, not a signal: a VST3 host that passes fewer buses than the layout
    /// (the wrapper then zero-fills the sidechain) cannot be told from a silent sidechain here.
    /// UI thread; relaxed (a lone flag, no data hangs on it).
    #[must_use]
    pub fn sidechain(&self) -> bool {
        self.sidechain.load(Ordering::Relaxed)
    }

    /// Band `band`'s (0-based) values as the last published block left them, `None` for a band
    /// the engine reported none for (or `band` ≥ [`MAX_BANDS`]). UI thread, each frame.
    #[must_use]
    pub fn read(&self, band: usize) -> Option<DynamicsLive> {
        // Pairs with the `Release` fence `DynamicsTap::publish` puts before its `notify()`: the
        // frame the flag brings reads that block's values (as `MeterPeaks::take`).
        fence(Ordering::Acquire);
        let [m, l, t] = self
            .bands
            .get(band)?
            .each_ref()
            .map(|slot| slot.load(Ordering::Relaxed));
        if m == NONE || l == NONE || t == NONE {
            return None;
        }
        Some(DynamicsLive {
            move_db: f64::from_bits(m),
            level_dbfs: f64::from_bits(l),
            threshold_dbfs: f64::from_bits(t),
        })
    }

    /// The block sequence number: advanced by every publication, so it stands still only while
    /// the audio thread publishes nothing. UI thread; relaxed (only its change matters).
    #[must_use]
    pub fn sequence(&self) -> u64 {
        self.sequence.load(Ordering::Relaxed)
    }

    /// Stores `value` in band `band`'s slots, each field only if it changed. Returns whether
    /// one did. All `Relaxed`; the ordering for the wake is the caller's fence. Audio thread
    /// only (the single writer, so its loads read its own last stores).
    fn store(&self, band: &[AtomicU64; 3], value: Option<DynamicReadout>) -> bool {
        let new = value.map_or([NONE; 3], |r| {
            [
                field_bits(r.move_db),
                field_bits(r.level_db),
                field_bits(r.threshold_db),
            ]
        });
        let mut changed = false;
        for (slot, bits) in band.iter().zip(new) {
            if slot.load(Ordering::Relaxed) != bits {
                slot.store(bits, Ordering::Relaxed);
                changed = true;
            }
        }
        changed
    }
}

/// The audio thread's handle: the shared slots and the editor's wake flag. A plain field of the
/// plug-in; `reset` / `activate` leave the slots alone.
#[derive(Debug)]
pub struct DynamicsTap {
    shared: Arc<DynamicsSlots>,
    notifier: PollSubNotifier,
}

impl DynamicsTap {
    /// A tap over fresh slots (every band `None`), waking through `notifier`. Allocates (the
    /// `Arc`): main thread only.
    #[must_use]
    pub fn new(notifier: PollSubNotifier) -> Self {
        Self {
            shared: Arc::new(DynamicsSlots::default()),
            notifier,
        }
    }

    /// The slots, for the editor's backend.
    #[must_use]
    pub fn shared(&self) -> Arc<DynamicsSlots> {
        Arc::clone(&self.shared)
    }

    /// Records whether the layout being activated has a sidechain input ([`DynamicsSlots::sidechain`])
    /// and, when that changes, wakes an open editor so it redraws the notice. Main thread, in
    /// `activate`; one relaxed swap and at most one `notify()`.
    pub fn set_sidechain(&self, present: bool) {
        if self.shared.sidechain.swap(present, Ordering::Relaxed) != present {
            self.notifier.notify();
        }
    }

    /// Publishes `state(i)` for every band slot `i` (the engine's `dynamic_state`, read after
    /// the block's last pass), `None` as `None`, and advances the sequence. At most one fence
    /// and one `notify()`, only when a field changed.
    pub fn publish(&self, state: impl Fn(usize) -> Option<DynamicReadout>) {
        // The single writer: a load and a store, no read-modify-write needed.
        let seq = &self.shared.sequence;
        seq.store(
            seq.load(Ordering::Relaxed).wrapping_add(1),
            Ordering::Relaxed,
        );
        let mut changed = false;
        for (i, band) in self.shared.bands.iter().enumerate() {
            changed |= self.shared.store(band, state(i));
        }
        if changed {
            // Every store above happens-before the UI's read that follows the flag (the
            // `Acquire` fence in `DynamicsSlots::read`).
            fence(Ordering::Release);
            self.notifier.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn readout(m: f64, l: f64, t: f64) -> DynamicReadout {
        DynamicReadout {
            move_db: m,
            level_db: l,
            threshold_db: t,
        }
    }

    // Fresh slots are all `None`; a publish shows each band's three values exactly (bands 1 and
    // 24, the rest `None`), out of range is `None`, and a band back to `None` reads `None`.
    #[test]
    fn publish_and_read_round_trip() {
        let tap = DynamicsTap::new(PollSubNotifier::new());
        let slots = tap.shared();
        assert!((0..MAX_BANDS).all(|i| slots.read(i).is_none()));
        let a = readout(-3.25, -17.5, -30.0);
        let z = readout(0.0, -120.0, -41.125);
        tap.publish(|i| match i {
            0 => Some(a),
            23 => Some(z),
            _ => None,
        });
        let live = |r: DynamicReadout| DynamicsLive {
            move_db: r.move_db,
            level_dbfs: r.level_db,
            threshold_dbfs: r.threshold_db,
        };
        assert_eq!(slots.read(0), Some(live(a)));
        assert_eq!(slots.read(23), Some(live(z)));
        assert!((1..23).all(|i| slots.read(i).is_none()));
        assert_eq!(slots.read(MAX_BANDS), None);
        tap.publish(|i| (i == 23).then_some(z));
        assert_eq!(slots.read(0), None);
        assert_eq!(slots.read(23), Some(live(z)));
    }

    // Every publication advances the sequence by one, a publication that changes nothing too.
    #[test]
    fn every_publication_advances_the_sequence() {
        let tap = DynamicsTap::new(PollSubNotifier::new());
        let slots = tap.shared();
        assert_eq!(slots.sequence(), 0);
        tap.publish(|_| None);
        assert_eq!(slots.sequence(), 1, "nothing changed, still a publication");
        tap.publish(|i| (i == 3).then(|| readout(-1.0, -20.0, -30.0)));
        tap.publish(|i| (i == 3).then(|| readout(-1.0, -20.0, -30.0)));
        assert_eq!(slots.sequence(), 3);
    }

    // An engine value with the sentinel's bits reads as the canonical NaN, never as `None`;
    // −0.0 keeps its sign bit (the bits are the engine's).
    #[test]
    fn a_value_with_the_sentinel_bits_is_not_none() {
        let tap = DynamicsTap::new(PollSubNotifier::new());
        tap.publish(|_| Some(readout(f64::from_bits(NONE), -0.0, -30.0)));
        let got = tap.shared().read(5).expect("reported");
        assert_eq!(got.move_db.to_bits(), f64::NAN.to_bits());
        assert_eq!(got.level_dbfs.to_bits(), (-0.0f64).to_bits());
    }
}
