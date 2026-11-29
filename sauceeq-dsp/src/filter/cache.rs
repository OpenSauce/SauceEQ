//! A band's memo of the pure calls its designs repeat. While only the gain
//! moves (a Depth ramp, a gain drag) every re-design used to recompute what depends on the
//! frequency, Q, slope and rate alone; a band keeps one [`Cache`] and reads them from it.
//!
//! Each entry holds the bits of every argument of one pure call next to its result, and starts
//! empty (no zero key that could match a real argument), so a hit returns exactly the bits the
//! call would compute: a design reads the same values with any cache, fresh or long used.
//! Nothing computed from a section's coefficients is stored. Fixed size, inline, read with
//! `get_mut` only: no allocation, lock or panic path.
#![deny(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use super::MAX_SECTIONS;
use super::digital::Rate;
use super::prototype::{FLAT_TILT_STEPS, butterworth_q, flat_tilt_pole, shelf_q_factor};

/// Root-pair slots: a band transform of order ≤ `MAX_SECTIONS` has at most this many pairs.
const PAIRS: usize = MAX_SECTIONS / 2;

/// One memo slot: the call's argument bits and its result.
type Slot<K, V> = Option<(K, V)>;

/// See the module docs.
#[derive(Clone, Copy, Debug)]
pub struct Cache {
    /// `Rate::new(f0, fs)`, keyed on `(f0.to_bits(), fs.to_bits())`.
    rate: Slot<(u64, u64), Rate>,
    /// `butterworth_q(n, k)` in slot `k`, keyed on `(n, k)`.
    butterworth_q: [Slot<(usize, usize), f64>; MAX_SECTIONS],
    /// `shelf_q_factor(q)`, keyed on `q.to_bits()`.
    shelf_q_factor: Slot<u64, f64>,
    /// `theta.sin_cos()` of root pair `k` in slot `k`, keyed on `theta.to_bits()` (an
    /// 18 dB/oct Bell's angle moves with the gain).
    sin_cos: [Slot<u64, (f64, f64)>; PAIRS],
    /// `flat_tilt_pole(k)` in slot `k`, keyed on `k`.
    flat_tilt_pole: [Slot<usize, f64>; FLAT_TILT_STEPS],
}

impl Cache {
    /// A cache that has seen nothing.
    pub const fn new() -> Cache {
        Cache {
            rate: None,
            butterworth_q: [None; MAX_SECTIONS],
            shelf_q_factor: None,
            sin_cos: [None; PAIRS],
            flat_tilt_pole: [None; FLAT_TILT_STEPS],
        }
    }

    /// `Rate::new(f0, fs)`.
    pub(super) fn rate(&mut self, f0: f64, fs: f64) -> Rate {
        let key = (f0.to_bits(), fs.to_bits());
        memo(Some(&mut self.rate), key, || Rate::new(f0, fs))
    }

    /// `butterworth_q(n, k)`.
    pub(super) fn butterworth_q(&mut self, n: usize, k: usize) -> f64 {
        memo(self.butterworth_q.get_mut(k), (n, k), || {
            butterworth_q(n, k)
        })
    }

    /// `shelf_q_factor(q)`.
    pub(super) fn shelf_q_factor(&mut self, q: f64) -> f64 {
        memo(Some(&mut self.shelf_q_factor), q.to_bits(), || {
            shelf_q_factor(q)
        })
    }

    /// `theta.sin_cos()`, `k` the root pair's index (a slot hint; the key is `theta`).
    pub(super) fn sin_cos(&mut self, k: usize, theta: f64) -> (f64, f64) {
        memo(self.sin_cos.get_mut(k), theta.to_bits(), || theta.sin_cos())
    }

    /// `flat_tilt_pole(k)`.
    pub(super) fn flat_tilt_pole(&mut self, k: usize) -> f64 {
        memo(self.flat_tilt_pole.get_mut(k), k, || flat_tilt_pole(k))
    }
}

/// The value in `slot` if it was stored under `key`; else `call()`, stored under `key` (when
/// there is a slot).
fn memo<K: Copy + PartialEq, V: Copy>(
    slot: Option<&mut Slot<K, V>>,
    key: K,
    call: impl FnOnce() -> V,
) -> V {
    match slot {
        Some(Some((k, v))) if *k == key => *v,
        Some(slot) => {
            let v = call();
            *slot = Some((key, v));
            v
        }
        None => call(),
    }
}
