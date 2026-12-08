//! The A/B switch and Copy on the model.
//!
//! - **A slot** is the whole [`EqSnapshot`] except band Solo. [`EqState::snapshot`] is the live
//!   slot; [`EqState::ab`] holds the live letter and the other slot.
//! - **Every slot transition** — A/B pressed, Undo of a switch, Redo of a switch — goes through
//!   the one function [`EqState::slot_transition`], which returns the parameters to send
//!   (the caller sends them as one bracketed gesture, `apply_changes_through`). Under model S its
//!   body is the swap of the live slot with the other one.
//! - **Copy** ([`EqState::copy_slot`]) sets the other slot to the live one and turns the Copy flag
//!   off; it touches nothing else, the history least of all.
//! - **"Copy" is lit** ([`EqState::copy_lit`]) when the flag is on or the slots differ
//!   ([`slots_equal`]).

use crate::backend::{AbSlots, BandSlot, EqSnapshot, OutputState, ParamId, ParamValue};
use crate::preset::{STORED_FREQ_Q_REL, STORED_GAIN_ABS, stored_dynamics_same, stored_slope_same};

use super::EqState;
use super::undo::SlotSwitch;
use sauceeq_dsp::band::BandParams;

/// Which slot transition [`EqState::slot_transition`] performs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotTransition {
    /// A/B pressed: records a switch state, then enters the other slot.
    Switch,
    /// Undo of a switch state, which has just moved to the redo history.
    Undo,
    /// Redo of a switch state, which has just moved back to the undo history.
    Redo,
}

impl EqState {
    /// A/B: records the switch as one undo state (Redo cleared, the Copy flag left
    /// alone) and makes the other slot live. Returns the parameters to send, as
    /// [`EqState::slot_transition`].
    // "Each A/B switch is one undo step in one history shared by both slots. A
    // switch clears Redo"; B starts as the default state.
    pub fn switch_slot(&mut self) -> Vec<(ParamId, ParamValue)> {
        self.slot_transition(SlotTransition::Switch)
    }

    /// Copy: the other slot becomes the live one (Solo off) and the Copy flag goes off.
    /// No parameter changes, so nothing is sent; no undo state, and the redo history stays.
    // "Copy copies the active slot into the other (after Copy in A, B holds A's
    // state) and the Copy button goes dim"; "Copy does not [clear Redo]". Copy is no undo state.
    pub fn copy_slot(&mut self) {
        self.ab.other = AbSlots::slot_of(&self.snapshot);
        self.undo.copied();
    }

    /// Whether "Copy" is lit: the Copy flag is on, or the live slot differs from the other
    /// ([`slots_equal`]). The flag starts off in a new editor, so a new editor lights Copy exactly
    /// when the slots differ.
    // Copy bright at `fresh` (A holds a band, B the defaults), dim after Copy
    // and through the switches while the slots are equal, bright after the range change; still
    // lit after undoing to the start. The comparison is made at editor open; a host change
    // lights Copy only by making the slots differ.
    #[must_use]
    pub fn copy_lit(&self) -> bool {
        self.undo.changed_since_start() || !slots_equal(&self.snapshot, &self.ab.other)
    }

    /// Performs a slot transition and returns the parameters to send, in [`ParamId::all`] order,
    /// each with its new value. The one place a slot transition happens: a model P
    /// replaces only this body.
    ///
    /// Model S: a [`SlotTransition::Switch`] first records the switch
    /// ([`UndoStack::push_switch`](super::UndoStack::push_switch)); then every transition swaps
    /// the live slot with the other one and flips the letter. Band Solo is outside a slot: the
    /// stored slot has it off, the live Solo stays and is never sent. The selection, the active
    /// band and the hover are cleared; the Undo selection rule (`select_after_step`) is not
    /// applied, as it would select every band the entered slot uses. Zoom, the Help switches and
    /// the undo history (beyond the switch's own state) are left alone.
    // Model S: Undo of a switch is the swap; a switch clears the selection and hover (as a
    // preset load does); zoom and the Help switches are outside a slot.
    pub(crate) fn slot_transition(&mut self, kind: SlotTransition) -> Vec<(ParamId, ParamValue)> {
        let entered = self.ab.active.other();
        match kind {
            SlotTransition::Switch => self.undo.push_switch(SlotSwitch { entered }),
            SlotTransition::Undo => debug_assert_eq!(
                self.undo.future.last().and_then(|e| e.switch),
                Some(SlotSwitch {
                    entered: self.ab.active
                }),
                "Undo of the switch that made the live slot live"
            ),
            SlotTransition::Redo => debug_assert_eq!(
                self.undo.past.last().and_then(|e| e.switch),
                Some(SlotSwitch { entered }),
                "Redo of a switch into the other slot"
            ),
        }
        let leaving = AbSlots::slot_of(&self.snapshot);
        let mut entering = std::mem::replace(&mut self.ab.other, leaving);
        for (slot, live) in entering.bands.iter_mut().zip(&self.snapshot.bands) {
            slot.solo = live.solo;
        }
        let sent = self
            .snapshot
            .diff(&entering)
            .into_iter()
            .map(|p| (p, entering.get(p)))
            .collect();
        self.snapshot = entering;
        self.ab.active = entered;
        self.clear_selection();
        self.hover = None;
        sent
    }
}

/// Whether two slots hold the same state: every slot member except band Solo. A used band
/// compares as `Preset::is_in` does — shape and the on switch exactly, the slope by
/// [`stored_slope_same`], frequency and Q within [`STORED_FREQ_Q_REL`] (relative), gain within
/// [`STORED_GAIN_ABS`], its dynamics by [`stored_dynamics_same`] — so a slot read back
/// through the host's f32 storage still equals the one written; an unused band slot compares only
/// on being unused. Output gain and Depth compare within [`STORED_GAIN_ABS`]; everything
/// else (the output switches, the analyzer, the display range, the piano display) exactly.
#[must_use]
pub fn slots_equal(a: &EqSnapshot, b: &EqSnapshot) -> bool {
    let rel = |x: f64, y: f64| x == y || (x - y).abs() <= STORED_FREQ_Q_REL * x.abs().max(y.abs());
    let abs = |x: f64, y: f64| x == y || (x - y).abs() <= STORED_GAIN_ABS;
    // Exhaustive destructuring: a member added to a slot fails to compile here until compared.
    let EqSnapshot {
        bands,
        dynamics,
        output,
        analyzer,
        display_range,
        piano,
    } = a;
    let band = |x: &BandSlot, y: &BandSlot| match (x, y.used) {
        // Solo is outside a slot.
        (
            BandSlot {
                used: true,
                params,
                solo: _,
            },
            true,
        ) => {
            let BandParams {
                shape,
                slope,
                freq_hz,
                gain_db,
                q,
                enabled,
            } = *params;
            let p = &y.params;
            (shape, enabled) == (p.shape, p.enabled)
                && stored_slope_same(slope, p.slope)
                && rel(freq_hz, p.freq_hz)
                && rel(q, p.q)
                && abs(gain_db, p.gain_db)
        }
        (BandSlot { used: false, .. }, false) => true,
        _ => false,
    };
    let OutputState {
        gain_db,
        gain_scale,
        auto_gain,
        phase_invert,
        bypass,
        metering,
    } = output;
    let o = &b.output;
    bands
        .iter()
        .zip(&b.bands)
        .zip(dynamics.iter().zip(&b.dynamics))
        // A used band also compares its dynamics; an unused one never does.
        .all(|((x, y), (dx, dy))| band(x, y) && (!x.used || stored_dynamics_same(dx, dy)))
        && abs(*gain_db, o.gain_db)
        && abs(*gain_scale, o.gain_scale)
        && (auto_gain, phase_invert, bypass, metering)
            == (&o.auto_gain, &o.phase_invert, &o.bypass, &o.metering)
        // The analyzer settings exactly, every one (`AnalyzerSettings`'s `==`).
        && *analyzer == b.analyzer
        && *display_range == b.display_range
        && *piano == b.piano
}
