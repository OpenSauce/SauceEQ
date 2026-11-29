//! The A/B pair: the
//! letter of the live slot and the other slot's content. The host parameters (and the UI-only
//! values in the snapshot) always hold the live slot; [`AbSlots::other`] holds the one not shown.
//! The pair is kept by the instance through [`ParamBackend::ab_slots`](super::ParamBackend::ab_slots)
//! / [`ParamBackend::set_ab_slots`](super::ParamBackend::set_ab_slots): it survives the editor
//! closing and is not saved with the session.

use super::{BandParam, EqSnapshot, OutputParam, ParamId};

/// One of the two slots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SlotLetter {
    /// Slot A: the live one in a new instance.
    // `fresh` reads "A" (measured).
    #[default]
    A,
    /// Slot B.
    B,
}

impl SlotLetter {
    /// The other letter.
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            SlotLetter::A => SlotLetter::B,
            SlotLetter::B => SlotLetter::A,
        }
    }
}

/// The A/B pair an instance keeps: which slot is live, and the content of the other one.
///
/// A slot is the whole [`EqSnapshot`] except band Solo: bands,
/// output, analyzer, display range, piano. The stored slot never carries Solo
/// ([`AbSlots::slot_of`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AbSlots {
    /// The live slot's letter.
    pub active: SlotLetter,
    /// The content of the slot that is not live, Solo off.
    // "B starts as the default state (no bands, every host value at its
    // default), not as a copy of A" (measured): `EqSnapshot::default()`.
    pub other: EqSnapshot,
}

impl AbSlots {
    /// The slot content of `snapshot`: every member as it is, every band's Solo off (Solo is a
    /// momentary audition outside a slot).
    // INFERRED: unverified (band Solo) — Solo cannot be held
    // while A/B is clicked with the one pointer.
    #[must_use]
    pub fn slot_of(snapshot: &EqSnapshot) -> EqSnapshot {
        let mut slot = snapshot.clone();
        for band in &mut slot.bands {
            band.solo = false;
        }
        slot
    }
}

/// A slot transition whose host writes were not yet known to be taken when the pair was stored:
/// the pair already reads as after it, and if the editor closes
/// before the outcome is known, this record is what the next editor needs to undo it
/// (`SauceApp::new`). Plain data, UI thread only, never saved (C1).
#[derive(Clone, Debug, PartialEq)]
pub struct PendingSwitch {
    /// The live letter before the transition.
    pub left: SlotLetter,
    /// The content of the slot the transition entered, Solo off: what the host is being asked to
    /// take. The stored pair's [`AbSlots::other`] holds the slot it left.
    pub entered: EqSnapshot,
}

/// Everything the instance keeps for A/B in its one unsaved field (C1): the pair, and the record
/// of a transition whose outcome is still unknown ([`PendingSwitch`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AbKept {
    /// The pair ([`ParamBackend::ab_slots`](super::ParamBackend::ab_slots)).
    pub slots: AbSlots,
    /// [`ParamBackend::pending_switch`](super::ParamBackend::pending_switch).
    pub pending: Option<PendingSwitch>,
}

/// Whether `p`'s writes go through the host (where a host can drop them) rather than straight
/// into the instance's UI state: every band parameter but Solo, and the output's gain, Bypass,
/// Depth, Phase Invert and Auto Gain. Metering, the analyzer settings, the display range and
/// the piano display are UI state, taken at once (`sauceeq-plugin`'s `host_slot`, whose
/// agreement a plug-in test pins).
#[must_use]
pub fn through_host(p: ParamId) -> bool {
    match p {
        ParamId::Band(_, param) => param != BandParam::Solo,
        ParamId::Output(param) => param != OutputParam::Metering,
        ParamId::Analyzer(_) | ParamId::DisplayRange | ParamId::PianoDisplay => false,
    }
}

/// `host`'s members that go through the host ([`through_host`]) with every other member taken
/// from `ui`: what the live slot reads when the host holds `host` and the UI state holds `ui`.
#[must_use]
pub fn with_ui_of(host: &EqSnapshot, ui: &EqSnapshot) -> EqSnapshot {
    let mut mixed = host.clone();
    for p in ParamId::all().into_iter().filter(|&p| !through_host(p)) {
        let _same_kind = mixed.set(p, ui.get(p));
    }
    mixed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::DisplayRange;

    // C1: a new instance (and a session reload) starts with A live and B the default state
    // (measured).
    #[test]
    fn a_new_pair_is_a_live_and_b_at_defaults() {
        let ab = AbSlots::default();
        assert_eq!(ab.active, SlotLetter::A);
        assert_eq!(ab.other, EqSnapshot::default());
        assert!(ab.other.bands.iter().all(|b| !b.used));
        assert_eq!(ab.other.display_range, DisplayRange::Db12);
        assert!(!ab.other.output.bypass);
        assert!(ab.other.analyzer.pre);
    }

    #[test]
    fn other_letter_flips() {
        assert_eq!(SlotLetter::A.other(), SlotLetter::B);
        assert_eq!(SlotLetter::B.other(), SlotLetter::A);
    }

    #[test]
    fn a_slot_never_carries_solo() {
        let mut live = EqSnapshot::default();
        live.bands[3].used = true;
        live.bands[3].solo = true;
        live.bands[7].solo = true;
        let slot = AbSlots::slot_of(&live);
        assert!(slot.bands.iter().all(|b| !b.solo));
        assert!(slot.bands[3].used, "everything else kept");
        live.bands[3].solo = false;
        live.bands[7].solo = false;
        assert_eq!(slot, live);
    }
}
