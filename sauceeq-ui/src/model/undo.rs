//! [`UndoStack`]: SauceEQ's own undo history, independent of host undo.
//!
//! One undo state is an [`UndoEntry`]: the parameters one gesture changed, each with its value
//! before and after the gesture. The caller pushes it at the gesture's first change and
//! adds the gesture's later changes with [`UndoStack::extend_last`]. Undo sets the `before`
//! values and Redo the `after` values ([`UndoEntry::restore`]); the caller sends the ones that
//! changed through the backend with [`apply_changes_through`](super::apply::apply_changes_through).
//! A parameter the gesture did not change is never touched, so a host change to it (automation,
//! another control surface) stays. Host automation never pushes.
//!
//! An A/B switch is an entry of its own in the same history:
//! [`UndoStack::push_switch`] records a marker ([`UndoEntry::switch`]) with no parameters, and
//! Undo or Redo of it performs the slot transition (`EqState`'s, `model::ab`). Such an entry is
//! never dropped, retracted or extended.

use crate::backend::{EqSnapshot, ParamId, ParamValue, SlotLetter};

/// History depth.
// 100 is provisional.
pub const DEFAULT_UNDO_LIMIT: usize = 100;

/// One parameter of an undo state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    /// The parameter.
    pub param: ParamId,
    /// Its value before the gesture's first change to it: what Undo sets.
    pub before: ParamValue,
    /// Its value after the gesture's last change to it: what Redo sets.
    pub after: ParamValue,
}

/// One undo state: the parameters one gesture changed, in [`ParamId::all`] order; or an
/// A/B switch ([`UndoEntry::switch`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UndoEntry {
    /// The changed parameters (none in a switch entry).
    pub changes: Vec<Change>,
    /// `Some` when the entry is an A/B switch: Undo and Redo of it perform the slot transition
    /// instead of restoring `changes`.
    pub switch: Option<SlotSwitch>,
}

/// The payload of an A/B switch entry. Under model S a switch's Undo and Redo are the swap
/// itself and need nothing stored; the
/// entered letter is kept for checks. A later model P (each switch holding both slots' content)
/// adds its two snapshots here and nowhere else.
// "Each A/B switch is one undo step in one history shared by both slots".
// Model S: Undo of a switch is the swap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotSwitch {
    /// The letter the switch made live.
    pub entered: SlotLetter,
}

impl UndoEntry {
    /// Whether the entry is an A/B switch ([`UndoEntry::switch`]).
    #[must_use]
    pub fn is_switch(&self) -> bool {
        self.switch.is_some()
    }

    /// The parameters that differ between `from` and `to` ([`EqSnapshot::diff`]), each from
    /// `from`'s value to `to`'s.
    #[must_use]
    pub fn between(from: &EqSnapshot, to: &EqSnapshot) -> Self {
        let mut entry = Self::default();
        entry.extend(from, to);
        entry
    }

    /// Adds a later change of the same gesture, `from` → `to`: a parameter already recorded
    /// keeps its `before` and takes `to`'s value as its `after`; a new one is recorded from
    /// `from`'s value. Parameters equal in both snapshots are not looked at, so a host change
    /// made between two of the gesture's changes is never recorded.
    pub fn extend(&mut self, from: &EqSnapshot, to: &EqSnapshot) {
        let mut added = false;
        for param in from.diff(to) {
            let after = to.get(param);
            match self.changes.iter_mut().find(|c| c.param == param) {
                Some(c) => c.after = after,
                None => {
                    let before = from.get(param);
                    self.changes.push(Change {
                        param,
                        before,
                        after,
                    });
                    added = true;
                }
            }
        }
        if added {
            let all = ParamId::all();
            self.changes
                .sort_by_cached_key(|c| all.iter().position(|&p| p == c.param));
        }
    }

    /// Whether every recorded parameter is back at its `before` value: the gesture changed
    /// nothing in the end. Never for a switch entry (its empty `changes` is no no-op; a
    /// switch with the two slots equal is still a step).
    #[must_use]
    pub fn is_noop(&self) -> bool {
        !self.is_switch() && self.changes.iter().all(|c| c.before.same_as(c.after))
    }

    /// Whether every recorded parameter of `snapshot` is at its `before` value: the gesture
    /// leaves no net change there, also when a host change put a value back (which
    /// [`UndoEntry::is_noop`] does not see). Never for a switch entry.
    #[must_use]
    pub fn is_back_in(&self, snapshot: &EqSnapshot) -> bool {
        let back = |c: &Change| snapshot.get(c.param).same_as(c.before);
        !self.is_switch() && self.changes.iter().all(back)
    }

    /// Sets every recorded parameter of `snapshot` to its `before` value (Undo, `redo` false) or
    /// its `after` value (Redo) and returns the ones that changed with their new values, in
    /// order: what the host must be sent. A parameter already at its target is left out.
    pub fn restore(&self, snapshot: &mut EqSnapshot, redo: bool) -> Vec<(ParamId, ParamValue)> {
        let mut sent = Vec::new();
        for c in &self.changes {
            let target = if redo { c.after } else { c.before };
            if !snapshot.get(c.param).same_as(target) && snapshot.set(c.param, target) {
                sent.push((c.param, target));
            }
        }
        sent
    }
}

/// The wheel a notch came from: the display's (a dot, a
/// band's curve) or the parameter box's (a value). Each has its own clock, so a notch of one
/// never joins the other's [`WheelGroup`].
// A notch on the box after one on the dot (or the other way round) is never the same target,
// even on the same parameter; the display's notches on a dot and on its band's curve are one
// source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelSource {
    /// The display's wheel (`graph::interaction::wheel`), on its `t_ms` clock.
    Display,
    /// The parameter box's wheel on a value (`param_display::edit::wheel`), on its own clock.
    Box,
}

/// A burst of wheel notches on one target whose undo state is the newest one: a
/// notch from the same `source` that begins `params` or some of them, within the wheel's group
/// interval of `last_ms`, adds its change to that state instead of pushing one (the app's undo
/// gate decides the join). Ended by anything else that reaches the history: a push, a
/// retraction, Undo, Redo, a preset mark, and a discard that drops the state — which the app's
/// gate never asks for a burst's state: a joined notch skips the discard, so a burst whose
/// notches cancel keeps its state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WheelGroup {
    /// The wheel the burst's notches came from.
    pub source: WheelSource,
    /// The parameters the burst's first notch began, in [`ParamId::all`] order.
    pub params: Vec<ParamId>,
    /// The time of the burst's last notch, whole ms on `source`'s clock.
    pub last_ms: u64,
    /// The history position (`past.len()`) of the burst's state.
    pub at: usize,
}

/// Past and future undo states around the current state.
#[derive(Clone, Debug)]
pub struct UndoStack {
    /// States before the current one, oldest first.
    pub past: Vec<UndoEntry>,
    /// States undone, most recently undone last.
    pub future: Vec<UndoEntry>,
    /// Maximum length of `past`; the oldest entry is dropped beyond it.
    pub limit: usize,
    /// The Copy flag: an edit's push, a change
    /// [`UndoStack::extend_last`] adds to the newest state (a wheel notch joining the open burst
    /// too), and Undo or Redo of an edit, turn it on; an `extend_last` that changes nothing leaves
    /// it; [`UndoStack::copied`] turns it off; a switch and its Undo and Redo leave it; a
    /// retraction restores it. "Copy" is lit when it is on or the two slots differ
    /// (`EqState::copy_lit`).
    // After a Copy any change lights it, also when the values return to the copied state; only
    // Copy dims it. Also a change inside the wheel burst the Copy click fell into.
    changed: bool,
    /// The history position (`past.len()`) of the preset's own state: the one the instance
    /// started in, or the one a preset load left ([`UndoStack::mark_preset`]); `None` once the
    /// limit dropped it, when unmarked, or when a new change discarded the redo branch it was on.
    preset: Option<usize>,
    /// The redo history, the `changed` flag and the preset position the newest push replaced,
    /// while that push is the history's latest change ([`UndoStack::retract_last`]); `None` after
    /// an undo, a redo, a discard, or a push the limit trimmed.
    cleared: Option<(Vec<UndoEntry>, bool, Option<usize>)>,
    /// The open wheel burst, whose state is the newest one ([`WheelGroup`]); `None` when none is.
    group: Option<WheelGroup>,
}

impl Default for UndoStack {
    fn default() -> Self {
        Self::with_limit(DEFAULT_UNDO_LIMIT)
    }
}

/// Two stacks are equal when their histories are: the open wheel burst ([`WheelGroup`]) is how
/// the next notch is recorded, not part of the history, and takes no part.
impl PartialEq for UndoStack {
    fn eq(&self, other: &Self) -> bool {
        let UndoStack {
            past,
            future,
            limit,
            changed,
            preset,
            cleared,
            group: _,
        } = self;
        (past, future, limit, changed, preset, cleared)
            == (
                &other.past,
                &other.future,
                &other.limit,
                &other.changed,
                &other.preset,
                &other.cleared,
            )
    }
}

impl UndoStack {
    /// An empty stack keeping at most `limit` undo states.
    pub fn with_limit(limit: usize) -> Self {
        UndoStack {
            past: Vec::new(),
            future: Vec::new(),
            limit,
            changed: false,
            preset: Some(0),
            cleared: None,
            group: None,
        }
    }

    /// Records `entry` (a gesture's first change) as one undo state and clears the redo
    /// history (one state per gesture). It ends the open wheel burst.
    pub fn push(&mut self, entry: UndoEntry) {
        self.group = None;
        let preset = self.preset;
        let future = std::mem::take(&mut self.future);
        self.cleared = Some((future, self.changed, preset));
        // A preset position on the redo branch goes with it.
        self.preset = preset.filter(|&at| at <= self.past.len());
        self.changed = true;
        self.past.push(entry);
        self.apply_limit();
    }

    /// Records an A/B switch as one undo state: ends the open wheel burst, clears the
    /// redo history (with a preset position on it) as [`UndoStack::push`] does, and leaves the
    /// Copy flag alone. The entry can never be retracted (`cleared` is `None`), dropped as a
    /// no-op or extended. It counts toward the limit like any state.
    // A switch clears Redo, also with the two slots equal (Redo dim after a switch that follows
    // a Copy); the Copy button stays dim through the switches after it.
    pub fn push_switch(&mut self, switch: SlotSwitch) {
        self.group = None;
        self.future.clear();
        self.preset = self.preset.filter(|&at| at <= self.past.len());
        self.cleared = None;
        self.past.push(UndoEntry {
            changes: Vec::new(),
            switch: Some(switch),
        });
        self.apply_limit();
    }

    /// Drops the oldest states beyond the limit, with a preset position on them; a trimmed push
    /// can no longer be retracted.
    fn apply_limit(&mut self) {
        if self.past.len() > self.limit {
            let excess = self.past.len() - self.limit;
            self.past.drain(..excess);
            self.preset = self.preset.and_then(|at| at.checked_sub(excess));
            self.cleared = None;
        }
    }

    /// Copy: turns the Copy flag off. Nothing else: Copy is no undo state and leaves
    /// the history, the redo history included, as it is.
    // "Copy does not [clear Redo] (Redo still bright after Copy)", "the Copy
    // button goes dim". No entry.
    pub fn copied(&mut self) {
        self.changed = false;
    }

    /// Drops the newest state, a gesture taken back (a ⏻ press released off the button),
    /// whatever it holds): as if it had never been pushed, the redo history and "Copy"
    /// its push cleared come back; where they are gone (see `cleared`) only the state is dropped.
    /// Returns whether there was a state. The wheel burst its push ended stays ended.
    ///
    /// Precondition: the newest state is the caller's own push, holding that gesture's changes
    /// alone (`SauceApp`'s undo gate: the hold's own owner); any other
    /// state would be lost.
    // It leaves no undo state and no net change, also when the host put the value back during
    // the hold. A ⏻ press taken back between two wheel notches still ends their burst: the later
    // notch is a state of its own.
    pub(crate) fn retract_last(&mut self) -> bool {
        // A switch is never taken back; the stack stays as it is (a lost ⏻ release after
        // A/B leaves the marker in place).
        if self.past.last().is_some_and(UndoEntry::is_switch) {
            return false;
        }
        self.group = None;
        let cleared = self.cleared.take();
        if self.past.pop().is_none() {
            return false;
        }
        if let Some((future, changed, preset)) = cleared {
            (self.future, self.changed, self.preset) = (future, changed, preset);
        }
        true
    }

    /// Adds a later change of the gesture whose state is the newest one ([`UndoEntry::extend`]),
    /// turning the Copy flag on when `from` and `to` differ (a call with no change leaves it);
    /// pushes a change as a state of its own when there is none, or when the newest is an A/B
    /// switch, which is never extended.
    pub fn extend_last(&mut self, from: &EqSnapshot, to: &EqSnapshot) {
        match self.past.last_mut().filter(|e| !e.is_switch()) {
            Some(entry) => {
                entry.extend(from, to);
                if !from.diff(to).is_empty() {
                    self.changed = true;
                }
            }
            None => {
                let entry = UndoEntry::between(from, to);
                if !entry.changes.is_empty() {
                    self.push(entry);
                }
            }
        }
    }

    /// Drops the newest state if its gesture ended with every parameter back at its start
    /// value ([`UndoEntry::is_noop`]); returns whether it did. The redo history its push
    /// cleared stays cleared. A drop ends the open wheel burst; a call that drops nothing leaves
    /// it (every gesture's end calls it, a burst's first notch too; a joined notch does not).
    // A gesture that ends where it started drops its state. Not a wheel burst: one whose joined
    // notches bring every parameter back keeps its state, with no net change (its Undo changes
    // no value and the host sees nothing), so the app's gate skips this call for a joined notch.
    // The same when the burst follows anything other than the pointer's travel, as a burst
    // starts at its first notch.
    pub fn discard_last_if_noop(&mut self) -> bool {
        let noop = self.past.last().is_some_and(UndoEntry::is_noop);
        if noop {
            self.group = None;
            self.past.pop();
            self.cleared = None;
            // A preset position on the dropped state goes with it.
            self.preset = self.preset.filter(|&at| at <= self.past.len());
        }
        noop
    }

    /// The Copy flag ([`UndoStack`]'s rules): on after the first change, and still on after
    /// undoing to the start; off after Copy until the next edit. The name is
    /// kept from before A/B; "Copy" is lit by `EqState::copy_lit`: this flag, or the two slots
    /// differing.
    pub fn changed_since_start(&self) -> bool {
        self.changed
    }

    /// Whether the current state is not the preset's own state: the preset name dims.
    /// Decided by the history position, not by comparing values: undoing back to the start
    /// restores the preset (name at the normal level), while
    /// changing the range 3 → 6 → 30 → 12 dB, back to the fresh instance's values, leaves the
    /// name dimmed.
    // A value comparison would show the range case unmodified. Host changes move no position,
    // so they never dim it.
    pub fn differs_from_preset(&self) -> bool {
        self.preset != Some(self.past.len())
    }

    /// Marks the current position as the preset's own state (`here`: a preset loaded, or the
    /// state found equal to the loaded preset when the editor opens) or none as the preset's
    /// (the state found different then). The position rule of
    /// [`UndoStack::differs_from_preset`] holds from there. It ends
    /// the open wheel burst, so the marked state is never extended by a later notch.
    // Otherwise a notch after the mark would land on the marked state, and the name would show
    // unmodified while the EQ differs.
    pub fn mark_preset(&mut self, here: bool) {
        self.group = None;
        self.preset = here.then_some(self.past.len());
    }

    /// The open wheel burst, whose state is the newest one ([`WheelGroup`]).
    #[must_use]
    pub fn wheel_group(&self) -> Option<&WheelGroup> {
        self.group.as_ref()
    }

    /// Opens a wheel burst of `source` on `params` at `t_ms` on the newest state: the state a
    /// notch that began `params` has just pushed, which a later notch can join.
    pub fn open_wheel_group(&mut self, source: WheelSource, params: &[ParamId], t_ms: u64) {
        let all = ParamId::all();
        let mut params = params.to_vec();
        params.sort_by_cached_key(|p| all.iter().position(|q| q == p));
        params.dedup();
        let at = self.past.len();
        self.group = Some(WheelGroup {
            source,
            params,
            last_ms: t_ms,
            at,
        });
    }

    /// Moves the open wheel burst's last notch to `t_ms`: a notch joined it (each joined notch
    /// restarts the interval).
    pub fn refresh_wheel_group(&mut self, t_ms: u64) {
        if let Some(group) = self.group.as_mut() {
            group.last_ms = t_ms;
        }
    }

    /// Ends the open wheel burst: something else reached the history (a gesture began).
    pub fn end_wheel_group(&mut self) {
        self.group = None;
    }

    /// Steps back: moves the newest state to the redo history and returns it, for the caller to
    /// restore its `before` values. `None` (and no change) when there is nothing to undo. Either
    /// way it ends the open wheel burst, as Redo does.
    // A notch after an Undo, or after an Undo and a Redo back to the burst's state, is a state
    // of its own.
    pub fn undo(&mut self) -> Option<&UndoEntry> {
        self.group = None;
        self.cleared = None;
        let entry = self.past.pop()?;
        self.step_flag(&entry);
        self.future.push(entry);
        self.future.last()
    }

    /// Steps forward to the most recently undone state, moving it back to the undo
    /// history and returning it, for the caller to restore its `after` values. `None` when
    /// there is nothing to redo.
    pub fn redo(&mut self) -> Option<&UndoEntry> {
        self.group = None;
        self.cleared = None;
        let entry = self.future.pop()?;
        self.step_flag(&entry);
        self.past.push(entry);
        self.past.last()
    }

    /// The Copy flag at an Undo or Redo of `entry`: an edit's turns it on, a switch's leaves it.
    // The Undo of an edit made after a Copy lights Copy; the same for an Undo or Redo of an edit
    // made before the Copy.
    fn step_flag(&mut self, entry: &UndoEntry) {
        if !entry.is_switch() {
            self.changed = true;
        }
    }

    /// Whether Undo is available (button not dimmed).
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    /// Whether Redo is available (button not dimmed).
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{BandParam, OutputParam, OutputState};
    use sauceeq_dsp::band::BandId;

    const GAIN: ParamId = ParamId::Output(OutputParam::Gain);

    fn snap(piano: bool, gain: f64) -> EqSnapshot {
        let d = EqSnapshot::default();
        EqSnapshot {
            piano,
            output: OutputState {
                gain_db: gain,
                ..d.output.clone()
            },
            ..d
        }
    }

    /// The undo state of a gesture from `from` to `to`.
    fn entry(from: (bool, f64), to: (bool, f64)) -> UndoEntry {
        UndoEntry::between(&snap(from.0, from.1), &snap(to.0, to.1))
    }

    fn f(x: f64) -> ParamValue {
        ParamValue::Float(x)
    }

    // A state holds the changed parameters only, each with its value before and after.
    #[test]
    fn an_entry_holds_only_the_changed_parameters() {
        let e = entry((false, 0.0), (true, -3.0));
        let piano = ParamId::PianoDisplay;
        let (off, on) = (ParamValue::Bool(false), ParamValue::Bool(true));
        let expected = [
            Change {
                param: GAIN,
                before: f(0.0),
                after: f(-3.0),
            },
            Change {
                param: piano,
                before: off,
                after: on,
            },
        ];
        assert_eq!(
            e.changes, expected,
            "ParamId::all order: output before piano"
        );
        assert!(UndoEntry::between(&snap(false, 1.0), &snap(false, 1.0)).is_noop());
    }

    // A later batch of the same gesture keeps each parameter's first `before`, takes its
    // last `after`, adds new parameters in ParamId::all order, and a host change made between the
    // batches (equal in both snapshots of the next batch) is not recorded.
    #[test]
    fn extend_keeps_the_first_before_and_ignores_host_changes() {
        let band = BandId::new(2).expect("id");
        let freq = ParamId::Band(band, BandParam::Freq);
        let mut a = EqSnapshot::default();
        let mut e = UndoEntry::default();
        // Batch 1: output gain 0 → 2.
        let mut b = a.clone();
        b.output.gain_db = 2.0;
        e.extend(&a, &b);
        // A host change between the batches: piano on.
        b.piano = true;
        // Batch 2: gain 2 → 5 and band 3's frequency 1000 → 400.
        a = b.clone();
        b.output.gain_db = 5.0;
        b.band_mut(band).params.freq_hz = 400.0;
        e.extend(&a, &b);
        let expected = [
            Change {
                param: freq,
                before: f(1000.0),
                after: f(400.0),
            },
            Change {
                param: GAIN,
                before: f(0.0),
                after: f(5.0),
            },
        ];
        assert_eq!(e.changes, expected);
        // Batch 3: back to the start values: a no-op gesture.
        let back = EqSnapshot {
            piano: true,
            ..EqSnapshot::default()
        };
        e.extend(&b, &back);
        assert!(e.is_noop() && e.changes.len() == 2);
    }

    // Undo / Redo set only the recorded parameters, and report only those not already at
    // the target; every other parameter (a host change) is kept.
    #[test]
    fn restore_sets_only_the_recorded_parameters() {
        let e = entry((false, 0.0), (false, 6.0));
        // The host turned the piano on and the output gain is still the gesture's 6 dB.
        let mut s = snap(true, 6.0);
        assert_eq!(e.restore(&mut s, false), [(GAIN, f(0.0))]);
        assert_eq!(s, snap(true, 0.0), "the piano stays on");
        assert!(e.restore(&mut s, false).is_empty(), "already at the target");
        assert_eq!(e.restore(&mut s, true), [(GAIN, f(6.0))]);
        assert_eq!(s, snap(true, 6.0));
    }

    // A gesture whose values a host change put back
    // leaves no net change although its entry is no no-op; a change of another parameter does
    // not count.
    #[test]
    fn is_back_in_compares_the_current_values_with_before() {
        let e = entry((false, 0.0), (false, 6.0));
        assert!(!e.is_noop() && !e.is_back_in(&snap(false, 6.0)));
        assert!(e.is_back_in(&snap(false, 0.0)), "the host put 0 dB back");
        assert!(e.is_back_in(&snap(true, 0.0)), "the piano is not recorded");
        assert!(!e.is_back_in(&snap(false, 0.5)));
    }

    // Round trip and button state.
    #[test]
    fn round_trip_and_flags() {
        let mut u = UndoStack::default();
        assert!(!u.can_undo() && !u.can_redo());

        // Two gestures: s0 → s1 → s2.
        let e1 = entry((false, 0.0), (false, 3.0));
        let e2 = entry((false, 3.0), (true, 3.0));
        u.push(e1.clone());
        u.push(e2.clone());
        assert!(u.can_undo() && !u.can_redo());

        assert_eq!(u.undo(), Some(&e2));
        assert!(u.can_undo() && u.can_redo());
        assert_eq!(u.undo(), Some(&e1));
        assert!(!u.can_undo() && u.can_redo());
        assert_eq!(u.undo(), None, "nothing left to undo");
        assert!(u.can_redo());

        assert_eq!(u.redo(), Some(&e1));
        assert_eq!(u.redo(), Some(&e2));
        assert!(u.can_undo() && !u.can_redo());
        assert_eq!(u.redo(), None);

        // A new change after an undo discards the redo branch.
        assert_eq!(u.undo(), Some(&e2));
        assert!(u.can_redo());
        u.push(e2);
        assert!(!u.can_redo());
    }

    // The open gesture's later changes go into its own state; a gesture that ends where it
    // started is dropped, the states before it kept.
    #[test]
    fn extend_last_and_discard_last_if_noop() {
        let mut u = UndoStack::default();
        u.extend_last(&snap(false, 0.0), &snap(false, 0.0));
        assert!(!u.can_undo(), "no state and no change: nothing");
        u.extend_last(&snap(false, 0.0), &snap(true, 0.0));
        assert_eq!(u.past.len(), 1, "with no state, a state of its own");
        assert!(!u.discard_last_if_noop());
        u.push(entry((true, 0.0), (true, 4.0)));
        u.extend_last(&snap(true, 4.0), &snap(true, 0.0));
        assert_eq!(u.past.len(), 2);
        assert!(u.discard_last_if_noop(), "4 dB and back");
        assert_eq!(u.past, [entry((false, 0.0), (true, 0.0))]);
    }

    // A gesture taken back leaves no trace: its state goes, and the redo
    // history and "Copy" its push cleared come back, whatever the state holds (a state whose
    // value the host already put back is still a change on record).
    #[test]
    fn retract_last_restores_what_the_push_cleared() {
        let mut u = UndoStack::default();
        u.push(entry((false, 0.0), (true, 0.0)));
        assert!(u.retract_last(), "piano on, taken back");
        assert!(
            !u.can_undo() && !u.changed_since_start(),
            "as on a fresh instance"
        );
        let (e1, e2) = (
            entry((false, 0.0), (false, 3.0)),
            entry((false, 3.0), (false, 5.0)),
        );
        u.push(e1.clone());
        u.push(e2.clone());
        assert!(u.undo().is_some());
        u.push(entry((false, 3.0), (true, 3.0)));
        assert!(!u.can_redo(), "the push cleared the redo step");
        assert!(u.retract_last());
        assert_eq!((&u.past, &u.future), (&vec![e1.clone()], &vec![e2.clone()]));
        assert!(u.changed_since_start());
        // The state before it: what its push cleared is no longer known, only the state goes.
        assert!(u.retract_last() && u.past.is_empty());
        assert_eq!(u.future, [e2]);
        assert!(!u.retract_last(), "nothing more to take back");
    }

    // After a Copy any change lights Copy, a change that joins the open wheel burst's state as
    // well. A call with no change leaves the flag
    // off, and a ⏻ push's retraction still restores the flag that push saved.
    #[test]
    fn a_joined_change_after_copy_turns_the_flag_on() {
        let mut u = burst();
        u.copied();
        assert!(!u.changed_since_start(), "Copy turns it off");
        u.extend_last(&snap(false, 1.0), &snap(false, 1.0));
        assert!(!u.changed_since_start(), "from == to: left off");
        u.extend_last(&snap(false, 1.0), &snap(false, 2.0));
        assert!(u.changed_since_start(), "a joined change turns it on");
        assert_eq!(u.past, [entry((false, 0.0), (false, 2.0))], "joined");
        // A ⏻ push after a Copy saves the flag off; its gesture's later change turns it on; the
        // retraction restores the value saved at the push.
        u.copied();
        u.push(entry((false, 2.0), (true, 2.0)));
        u.extend_last(&snap(true, 2.0), &snap(true, 3.0));
        assert!(u.changed_since_start());
        assert!(u.retract_last());
        assert!(!u.changed_since_start(), "the value saved at the push");
        assert_eq!(u.past.len(), 1);
    }

    #[test]
    fn limit_drops_oldest() {
        let mut u = UndoStack::with_limit(3);
        for g in 0..5 {
            u.push(entry((false, f64::from(g)), (false, f64::from(g + 1))));
        }
        assert_eq!(u.past.len(), 3);
        assert_eq!(u.past[0], entry((false, 2.0), (false, 3.0)));
        assert_eq!(UndoStack::default().limit, 100);
    }

    // "Copy" off on a fresh instance, lit after the first change and still lit after undoing
    // to the start.
    #[test]
    fn changed_since_start_survives_undo_to_the_start() {
        let mut u = UndoStack::default();
        assert!(!u.changed_since_start(), "fresh instance");
        let e = entry((false, 0.0), (false, 1.0));
        u.push(e.clone());
        assert!(u.changed_since_start(), "after the first change");
        assert_eq!(u.undo(), Some(&e));
        assert!(!u.can_undo());
        assert!(u.changed_since_start(), "after undoing to the start");
    }

    // A fresh instance: name normal; range 3 → 6 → 30 → 12 (the fresh values again): dimmed;
    // undone to the start: normal.
    #[test]
    fn preset_name_follows_the_history_position() {
        let mut u = UndoStack::default();
        assert!(!u.differs_from_preset(), "fresh instance");
        // Four range-like changes ending on the fresh values: still dimmed.
        for g in 0..4 {
            let to = if g == 3 { 0.0 } else { f64::from(g + 1) };
            u.push(entry((false, f64::from(g)), (false, to)));
        }
        assert!(
            u.differs_from_preset(),
            "back on the fresh values by changes"
        );
        // Undo all the way: the preset again; one redo: modified.
        while u.undo().is_some() {
            assert!(u.can_undo() == u.differs_from_preset());
        }
        assert!(!u.differs_from_preset(), "undone to the start");
        assert!(u.redo().is_some());
        assert!(u.differs_from_preset(), "redone");
        // Back to the start, then a new change there: the start stays one undo away.
        assert!(u.undo().is_some());
        let first = entry((false, 0.0), (true, 0.0));
        u.push(first.clone());
        assert!(u.differs_from_preset() && !u.can_redo());
        assert_eq!(u.undo(), Some(&first));
        assert!(!u.differs_from_preset(), "the start is still the preset");
    }

    // A preset load marks the position after its own state as the
    // preset's; the position rule then holds from there (an edit dims, Undo of the edit restores,
    // Undo of the load dims, Redo of it restores). Unmarked, no position is the preset's.
    #[test]
    fn mark_preset_moves_the_preset_position_to_the_current_state() {
        let mut u = UndoStack::default();
        u.push(entry((false, 0.0), (false, 1.0)));
        u.push(entry((false, 1.0), (false, -6.0)));
        assert!(u.differs_from_preset());
        u.mark_preset(true);
        assert!(!u.differs_from_preset(), "after the load");
        u.push(entry((false, -6.0), (true, -6.0)));
        assert!(u.differs_from_preset(), "one edit");
        assert!(u.undo().is_some());
        assert!(!u.differs_from_preset(), "the edit undone");
        assert!(u.undo().is_some());
        assert!(u.differs_from_preset(), "the load undone");
        assert!(u.redo().is_some());
        assert!(!u.differs_from_preset(), "the load redone");
        u.mark_preset(false);
        assert!(u.differs_from_preset());
        while u.undo().is_some() {
            assert!(u.differs_from_preset(), "no position is the preset's");
        }
        while u.redo().is_some() {
            assert!(u.differs_from_preset());
        }
    }

    // A marked position on the redo branch goes with that branch when a new change discards it;
    // a ⏻ press taken back (`retract_last`) brings the branch and its mark back; a gesture
    // dropped as a no-op takes a mark set on its own state with it.
    #[test]
    fn a_marked_position_leaves_with_its_redo_branch_and_comes_back_with_it() {
        let mut u = UndoStack::default();
        u.push(entry((false, 0.0), (false, 1.0)));
        u.mark_preset(true);
        assert!(u.undo().is_some() && u.differs_from_preset());
        u.push(entry((false, 0.0), (true, 0.0)));
        assert!(
            u.differs_from_preset(),
            "a new state at the marked position number"
        );
        assert!(u.retract_last(), "taken back: the redo branch is back");
        assert!(u.redo().is_some());
        assert!(!u.differs_from_preset(), "and its mark");
        assert!(u.undo().is_some());
        u.push(entry((false, 0.0), (true, 0.0)));
        assert!(u.undo().is_some());
        assert!(
            u.redo().is_some() && u.differs_from_preset(),
            "discarded for good"
        );
        // A mark on a gesture's own pushed state, the gesture then dropped as a no-op.
        let mut u = UndoStack::default();
        u.push(entry((false, 0.0), (false, 1.0)));
        u.push(entry((false, 1.0), (false, 1.0)));
        u.mark_preset(true);
        assert!(u.discard_last_if_noop());
        assert!(u.differs_from_preset());
        u.push(entry((false, 1.0), (false, 2.0)));
        assert!(
            u.differs_from_preset(),
            "not the dropped state's number either"
        );
    }

    // A preset state dropped by the limit is gone for good. (A preset position on a redo branch
    // goes with the branch: `push`.)
    #[test]
    fn preset_position_leaves_with_its_state() {
        let mut u = UndoStack::with_limit(2);
        let e = |g: i32| entry((false, f64::from(g)), (false, f64::from(g + 1)));
        for g in 0..2 {
            u.push(e(g));
        }
        assert!(u.undo().is_some() && u.undo().is_some());
        assert!(!u.differs_from_preset());
        for g in 4..7 {
            u.push(e(g));
        }
        assert_eq!(u.past.len(), 2, "the start was dropped");
        while u.undo().is_some() {}
        assert!(
            u.differs_from_preset(),
            "the oldest kept state is not the start"
        );
    }

    /// A stack with one state and a wheel burst open on it (gain, at 1000 ms on the display).
    fn burst() -> UndoStack {
        let mut u = UndoStack::default();
        u.push(entry((false, 0.0), (false, 1.0)));
        u.open_wheel_group(WheelSource::Display, &[GAIN], 1000);
        u
    }

    // The burst sits on the newest state, its parameters in
    // ParamId::all order whatever the order given, and a joined notch moves its last time.
    #[test]
    fn a_wheel_burst_opens_on_the_newest_state() {
        let piano = ParamId::PianoDisplay;
        let mut u = burst();
        u.open_wheel_group(WheelSource::Box, &[piano, GAIN, piano], 2000);
        let want = WheelGroup {
            source: WheelSource::Box,
            params: vec![GAIN, piano],
            last_ms: 2000,
            at: 1,
        };
        assert_eq!(u.wheel_group(), Some(&want));
        u.refresh_wheel_group(2400);
        assert_eq!(u.wheel_group().map(|g| g.last_ms), Some(2400));
        u.end_wheel_group();
        assert_eq!(u.wheel_group(), None);
        u.refresh_wheel_group(2800);
        assert_eq!(u.wheel_group(), None, "nothing to refresh");
    }

    // Whatever else reaches the history ends the burst —
    // a push, a retraction (which never brings it back), Undo, Redo (also with nothing to step), a
    // preset mark either way, and a discard that drops the state; a discard that drops nothing
    // leaves it (every notch's own end calls it).
    #[test]
    fn what_ends_a_wheel_burst() {
        type End = (&'static str, fn(&mut UndoStack));
        let ends: [End; 7] = [
            ("push", |u| u.push(entry((false, 1.0), (false, 2.0)))),
            ("retract_last", |u| assert!(u.retract_last())),
            ("undo", |u| assert!(u.undo().is_some())),
            ("redo with nothing to redo", |u| assert!(u.redo().is_none())),
            ("mark_preset here", |u| u.mark_preset(true)),
            ("mark_preset none", |u| u.mark_preset(false)),
            ("a discard that drops", |u| {
                u.extend_last(&snap(false, 1.0), &snap(false, 0.0));
                assert!(u.discard_last_if_noop());
            }),
        ];
        for (name, end) in ends {
            let mut u = burst();
            end(&mut u);
            assert_eq!(u.wheel_group(), None, "{name}");
        }
        let mut u = burst();
        assert!(!u.discard_last_if_noop());
        assert!(u.wheel_group().is_some(), "a discard that drops nothing");
        u.extend_last(&snap(false, 1.0), &snap(false, 2.0));
        assert!(u.wheel_group().is_some(), "extend_last on the state");
        // Undo then Redo: back at the burst's position, still ended.
        let mut u = burst();
        assert!(u.undo().is_some() && u.redo().is_some());
        assert_eq!((u.past.len(), u.wheel_group()), (1, None));
        // A push the limit trims ends it as any push.
        let mut u = UndoStack::with_limit(1);
        u.push(entry((false, 0.0), (false, 1.0)));
        u.open_wheel_group(WheelSource::Display, &[GAIN], 0);
        u.push(entry((false, 1.0), (false, 2.0)));
        assert_eq!(u.wheel_group(), None, "a trimmed push");
    }

    // The open burst is how the next notch is recorded, not part of
    // the history, so two stacks with the same history are equal with or without one.
    #[test]
    fn a_wheel_burst_takes_no_part_in_equality() {
        let mut plain = UndoStack::default();
        plain.push(entry((false, 0.0), (false, 1.0)));
        let open = burst();
        assert!(open.wheel_group().is_some() && plain.wheel_group().is_none());
        assert_eq!(open, plain);
        let mut other = burst();
        other.push(entry((false, 1.0), (false, 2.0)));
        assert_ne!(other, plain, "the history still counts");
    }
}
