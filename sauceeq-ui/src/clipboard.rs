//! The band clipboard: what Cut and Copy put away and Paste
//! creates again. It holds a list of bands' values ([`CopiedBand`]: the [`BandParams`] — shape,
//! slope, frequency, gain, Q and the enabled / bypassed state — and the band's [`BandDynamics`];
//! Solo is no band value and is never copied), in ascending band-number order at the time of the
//! copy. Not the system clipboard, and not part of undo.
//!
//! A [`BandClipboard`] is a handle to a store; its clones share that store.
//! [`BandClipboard::process`] is the one store of the loaded plug-in library, so every SauceEQ
//! editor a host runs in one process sees the same clipboard: that is how Paste works "across
//! instances" in this first pass. [`BandClipboard::private`] is a store of its own: tests, scenes
//! and [`SauceApp::new`](crate::app::SauceApp::new) use one, so parallel tests never see each
//! other's copies.
//!
//! **Thread:** UI thread only. The editors' `update` and `view` take the lock for a copy of at most
//! 24 small values; the audio thread never touches the store, so the `Mutex` is no real-time
//! hazard.
// INFERRED (the manual: Paste "in any instance"; the mechanism is
// unmeasured, an open check): one store per loaded library. Hosts that run each plug-in in its own
// process, or a CLAP and a VST3 build loaded side by side, do not share it.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use sauceeq_dsp::band::BandParams;

use crate::backend::params::BandDynamics;

/// One copied band: its values and its dynamics (a static band's are switched off, and a paste
/// writes them so: the pasted band is static).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CopiedBand {
    /// The band's values.
    pub params: BandParams,
    /// The band's dynamics.
    pub dynamics: BandDynamics,
}

impl From<BandParams> for CopiedBand {
    /// A static band's copy: `params` with [`BandDynamics::default`].
    fn from(params: BandParams) -> Self {
        CopiedBand {
            params,
            dynamics: BandDynamics::default(),
        }
    }
}

/// A handle to a store of copied bands (module docs).
#[derive(Clone, Debug, Default)]
pub struct BandClipboard {
    store: Arc<Mutex<Vec<CopiedBand>>>,
}

impl BandClipboard {
    /// A handle to the process-wide store (the plug-in editor's).
    #[must_use]
    pub fn process() -> Self {
        static STORE: OnceLock<Arc<Mutex<Vec<CopiedBand>>>> = OnceLock::new();
        let store = STORE.get_or_init(Arc::default);
        Self {
            store: Arc::clone(store),
        }
    }

    /// A handle to a new, empty store of its own (tests, scenes, `SauceApp::new`).
    #[must_use]
    pub fn private() -> Self {
        Self::default()
    }

    /// The copied bands, in the order they were copied.
    #[must_use]
    pub fn bands(&self) -> Vec<CopiedBand> {
        self.lock().clone()
    }

    /// Whether nothing was copied.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    /// Replaces the contents with `bands` (a Copy or a Cut).
    pub fn set(&self, bands: Vec<CopiedBand>) {
        *self.lock() = bands;
    }

    /// Whether `other` is a handle to the same store.
    #[must_use]
    pub fn shares(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.store, &other.store)
    }

    /// The store, locked. A panic while it was held (nothing in this module can panic there)
    /// leaves the list whole, so a poisoned lock is taken as it is.
    fn lock(&self) -> MutexGuard<'_, Vec<CopiedBand>> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sauceeq_dsp::band::Shape;

    fn bell(freq_hz: f64) -> CopiedBand {
        CopiedBand {
            params: BandParams {
                freq_hz,
                ..BandParams::default_for(Shape::Bell)
            },
            dynamics: BandDynamics::default(),
        }
    }

    /// A dynamic Bell: Dynamic on, range +9 dB.
    fn dynamic_bell(freq_hz: f64) -> CopiedBand {
        let dynamics = BandDynamics {
            on: true,
            range_db: 9.0,
            ..BandDynamics::default()
        };
        CopiedBand {
            dynamics,
            ..bell(freq_hz)
        }
    }

    /// Clones share their store; a private store is its own; the process store is one store
    /// for every handle taken from it (the manual's "across instances", INFERRED).
    #[test]
    fn handles_share_their_store() {
        let a = BandClipboard::private();
        let b = a.clone();
        let other = BandClipboard::private();
        assert!(a.is_empty() && a.bands().is_empty());
        b.set(vec![bell(100.0), dynamic_bell(2000.0)]);
        assert_eq!(
            a.bands(),
            [bell(100.0), dynamic_bell(2000.0)],
            "in copy order, with the dynamics"
        );
        assert!(!a.is_empty() && a.shares(&b));
        assert!(other.is_empty() && !other.shares(&a), "a private store");
        b.set(vec![bell(50.0)]);
        assert_eq!(a.bands(), [bell(50.0)], "a copy replaces the contents");
        assert!(BandClipboard::process().shares(&BandClipboard::process()));
        assert!(!BandClipboard::process().shares(&a));
    }
}
