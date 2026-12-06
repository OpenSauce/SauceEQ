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
//!
//! A preset load is an ordinary entry that also carries the name change ([`UndoEntry::name`],
//! [`UndoStack::mark_load`]): Undo of it brings back the name and the preset position from
//! before the load, Redo the loaded name with the position of the state that name's file holds.
//! A save rewrites those positions for its name ([`UndoStack::mark_saved`]). Such an entry is
//! never extended, retracted or dropped as a no-op either.

use crate::backend::{EqSnapshot, ParamId, ParamValue, SlotLetter};
use crate::preset::store::same_preset;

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
    /// `Some` when the entry is a preset load's ([`UndoStack::mark_load`]): the name and the
    /// preset position Undo and Redo of it bring back.
    pub name: Option<NameChange>,
}

/// The preset name a load changed, carried by the load's undo state: Undo of the load shows
/// `before` with the preset position `mark_before`, Redo shows `after` with the position
/// `mark_after`. Each mark is the history position (`past.len()`) of the state that name's file
/// holds, `None` where no state of the history is known to hold it. A save is no undo state, but
/// it rewrites the marks the history holds for its name ([`UndoStack::mark_saved`]); a new
/// change drops a mark on the redo branch it discards, the limit shifts and drops them as
/// [`UndoStack`]'s own, and a restored session forgets them all ([`UndoStack::forget_marks`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameChange {
    /// The name before the load, as the backend holds it (`None`: none was loaded).
    pub before: Option<String>,
    /// The loaded name.
    pub after: String,
    /// The position of the state `before`'s file holds: at the load, the preset position then.
    pub mark_before: Option<usize>,
    /// The position of the state `after`'s file holds: at the load, the position right after it.
    pub mark_after: Option<usize>,
}

/// The marks of one load's state a push dropped ([`UndoStack::push`]), for a retraction of that
/// push to bring back: the state's index in the undo history, then its `mark_before` and
/// `mark_after` before the push.
type DroppedMarks = (usize, Option<usize>, Option<usize>);

/// What the newest push replaced, while that push is the history's latest change
/// ([`UndoStack::retract_last`]).
#[derive(Clone, Debug, PartialEq)]
struct Cleared {
    /// The redo history it cleared.
    future: Vec<UndoEntry>,
    /// The Copy flag before it.
    changed: bool,
    /// The preset position before it.
    preset: Option<usize>,
    /// The stored marks it dropped (they were on the redo branch it cleared).
    marks: Vec<DroppedMarks>,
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

    /// Whether the entry is a preset load's ([`UndoEntry::name`]).
    #[must_use]
    pub fn is_load(&self) -> bool {
        self.name.is_some()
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
    /// switch with the two slots equal is still a step), nor for a load's (it changed the name).
    #[must_use]
    pub fn is_noop(&self) -> bool {
        !self.is_switch()
            && !self.is_load()
            && self.changes.iter().all(|c| c.before.same_as(c.after))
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
/// band's curve), the parameter box's (a value) or the panel's (its slope text). Each has its own
/// clock, so a notch of one never joins another's [`WheelGroup`].
// A notch on the box after one on the dot (or the other way round) is never the same target,
// even on the same parameter; the display's notches on a dot and on its band's curve are one
// source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelSource {
    /// The display's wheel (`graph::interaction::wheel`), on its `t_ms` clock.
    Display,
    /// The parameter box's wheel on a value (`param_display::edit::wheel`), on its own clock.
    Box,
    /// The panel's wheel on its slope text (`panel::widget::slope_wheel`), on its own clock.
    Panel,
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

/// A history position kept for a save in flight ([`UndoStack::pin`]): the position of the state
/// the save wrote, for [`UndoStack::mark_saved_at`] to mark when the write returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavePin(u64);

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
    /// started in, or the one a preset load left ([`UndoStack::mark_preset`],
    /// [`UndoStack::mark_load`]); `None` once the limit dropped it, when unmarked, or when a new
    /// change discarded the redo branch it was on. Undo of a load sets it to the load's
    /// [`NameChange::mark_before`], Redo of a load to its [`NameChange::mark_after`].
    preset: Option<usize>,
    /// What the newest push replaced (the redo history, the `changed` flag, the preset position
    /// and the stored marks it dropped), while that push is the history's latest change
    /// ([`UndoStack::retract_last`]); `None` after an undo, a redo, a discard, a save, a
    /// restored session, or a push the limit trimmed.
    cleared: Option<Cleared>,
    /// The open wheel burst, whose state is the newest one ([`WheelGroup`]); `None` when none is.
    group: Option<WheelGroup>,
    /// The positions the saves in flight wrote ([`UndoStack::pin`]), oldest first: each moves
    /// with the history as the stack's own preset position does, and becomes `None` once that
    /// state is no longer in the history as it was (changed, dropped, or on a discarded redo
    /// branch). Not part of the history: takes no part in equality.
    pins: Vec<(SavePin, Option<usize>)>,
    /// The next [`SavePin`]'s number.
    next_pin: u64,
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
            pins: _,
            next_pin: _,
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
            pins: Vec::new(),
            next_pin: 0,
        }
    }

    /// Records `entry` (a gesture's first change) as one undo state and clears the redo
    /// history (one state per gesture). It ends the open wheel burst.
    pub fn push(&mut self, entry: UndoEntry) {
        self.group = None;
        let preset = self.preset;
        let future = std::mem::take(&mut self.future);
        // A preset position on the redo branch goes with it, the stored ones too.
        let marks = self.drop_marks_above(self.past.len());
        self.cleared = Some(Cleared {
            future,
            changed: self.changed,
            preset,
            marks,
        });
        self.preset = preset.filter(|&at| at <= self.past.len());
        self.drop_pins_above(self.past.len());
        self.changed = true;
        self.past.push(entry);
        self.apply_limit();
    }

    /// Forgets every save's pinned position above `at` (its state is leaving the history).
    fn drop_pins_above(&mut self, at: usize) {
        for (_, pinned) in &mut self.pins {
            *pinned = pinned.filter(|&p| p <= at);
        }
    }

    /// Drops every mark the undo history's load states keep above position `at` (on a redo
    /// branch being discarded) and returns them as they were.
    fn drop_marks_above(&mut self, at: usize) -> Vec<DroppedMarks> {
        let above = |m: Option<usize>| m.is_some_and(|m| m > at);
        let mut dropped = Vec::new();
        for (i, name) in (self.past.iter_mut().enumerate())
            .filter_map(|(i, e)| e.name.as_mut().map(|n| (i, n)))
            .filter(|(_, n)| above(n.mark_before) || above(n.mark_after))
        {
            dropped.push((i, name.mark_before, name.mark_after));
            name.mark_before = name.mark_before.filter(|&m| m <= at);
            name.mark_after = name.mark_after.filter(|&m| m <= at);
        }
        dropped
    }

    /// Every load state's name change, in the undo and the redo history.
    fn names_mut(&mut self) -> impl Iterator<Item = &mut NameChange> {
        (self.past.iter_mut().chain(&mut self.future)).filter_map(|e| e.name.as_mut())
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
        self.drop_marks_above(self.past.len());
        self.drop_pins_above(self.past.len());
        self.cleared = None;
        self.past.push(UndoEntry {
            changes: Vec::new(),
            switch: Some(switch),
            name: None,
        });
        self.apply_limit();
    }

    /// Drops the oldest states beyond the limit, with a preset position on them (the stack's
    /// own and those the loads' states hold, which shift with the history); a trimmed push can
    /// no longer be retracted.
    fn apply_limit(&mut self) {
        if self.past.len() > self.limit {
            let excess = self.past.len() - self.limit;
            self.past.drain(..excess);
            let shift = |at: Option<usize>| at.and_then(|at| at.checked_sub(excess));
            self.preset = shift(self.preset);
            for name in self.names_mut() {
                name.mark_before = shift(name.mark_before);
                name.mark_after = shift(name.mark_after);
            }
            for (_, pinned) in &mut self.pins {
                *pinned = shift(*pinned);
            }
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
        // A switch or a load is never taken back; the stack stays as it is (a lost ⏻ release
        // after A/B leaves the marker in place).
        if (self.past.last()).is_some_and(|e| e.is_switch() || e.is_load()) {
            return false;
        }
        self.group = None;
        let cleared = self.cleared.take();
        if self.past.pop().is_none() {
            return false;
        }
        // The state taken back leaves; a pinned redo branch its push dropped stays dropped.
        self.drop_pins_above(self.past.len());
        if let Some(cleared) = cleared {
            (self.future, self.changed, self.preset) =
                (cleared.future, cleared.changed, cleared.preset);
            for (i, mark_before, mark_after) in cleared.marks {
                if let Some(name) = self.past.get_mut(i).and_then(|e| e.name.as_mut()) {
                    (name.mark_before, name.mark_after) = (mark_before, mark_after);
                }
            }
        }
        true
    }

    /// Adds a later change of the gesture whose state is the newest one ([`UndoEntry::extend`]),
    /// turning the Copy flag on when `from` and `to` differ (a call with no change leaves it);
    /// pushes a change as a state of its own when there is none, or when the newest is an A/B
    /// switch or a preset load's, which are never extended.
    pub fn extend_last(&mut self, from: &EqSnapshot, to: &EqSnapshot) {
        match self
            .past
            .last_mut()
            .filter(|e| !e.is_switch() && !e.is_load())
        {
            Some(entry) => {
                entry.extend(from, to);
                if !from.diff(to).is_empty() {
                    self.changed = true;
                    // The newest state is another one now: a save that pinned it wrote the old.
                    let newest = self.past.len();
                    self.drop_pins_above(newest - 1);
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
    /// value ([`UndoEntry::is_noop`]); returns whether it did. Never a load's state. The redo history its push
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
            // A preset position on the dropped state goes with it, a stored one too.
            self.preset = self.preset.filter(|&at| at <= self.past.len());
            self.drop_marks_above(self.past.len());
            self.drop_pins_above(self.past.len());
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
    /// name dimmed. The rule: normal only when the history knows the state is the file; host
    /// changes never dim; a state that returns to a file by value may stay dimmed.
    // A value comparison would show the range case unmodified. Host changes move no position,
    // so they never dim it. Known limit: a host restore naming the preset the bar already shows
    // (indistinguishable from automation, `generation()`) keeps the normal tone over a state that
    // may differ from the file, also after an Undo across it — as main's automation case.
    pub fn differs_from_preset(&self) -> bool {
        self.preset != Some(self.past.len())
    }

    /// Marks the current position as the preset's own state (`here`: a preset loaded, or the
    /// state found equal to the loaded preset when the editor opens) or none as the preset's
    /// (the state found different then). The position rule of
    /// [`UndoStack::differs_from_preset`] holds from there. It ends
    /// the open wheel burst, so the marked state is never extended by a later notch.
    ///
    /// A retraction of the newest state (`cleared`) then brings back no mark: the new mark is
    /// either on the state taken back (it goes with it) or none, and the one from before the
    /// push never comes back.
    // Otherwise a notch after the mark would land on the marked state, and the name would show
    // unmodified while the EQ differs.
    pub fn mark_preset(&mut self, here: bool) {
        self.group = None;
        self.preset = here.then_some(self.past.len());
        if let Some(cleared) = self.cleared.as_mut() {
            cleared.preset = None;
        }
    }

    /// Marks the newest state as the preset load `after`'s own push: it keeps `before` (the name
    /// before the load) with the preset position before it, and `after` with the position right
    /// after it ([`NameChange`]), then the current position becomes the preset's
    /// ([`UndoStack::mark_preset`]). Nothing is kept when the newest state is a switch
    /// (precondition: it is the load's push).
    pub fn mark_load(&mut self, before: Option<String>, after: &str) {
        let mark_before = self.preset;
        let mark_after = Some(self.past.len());
        if let Some(entry) = self.past.last_mut().filter(|e| !e.is_switch()) {
            entry.name = Some(NameChange {
                before,
                after: after.to_owned(),
                mark_before,
                mark_after,
            });
        }
        self.mark_preset(true);
    }

    /// The current state saved as the preset `name` (a Save onto the loaded name, or a Save as,
    /// after which `name` is the loaded one): the current position becomes the preset's
    /// ([`UndoStack::mark_preset`]), and every mark the history keeps for `name` (a load's
    /// name before or loaded name, in the undo and the redo history; a name equal to it ignoring
    /// case is the same preset, [`same_preset`], P-32) becomes the current position, as
    /// `name`'s file now holds the current state. Marks of other names stay. A
    /// retraction of the newest state then drops only that state: the redo history, Copy flag
    /// and marks from before its push no longer match the files.
    // The save path closes every open gesture first, so no held press is on top in practice.
    pub fn mark_saved(&mut self, name: &str) {
        self.group = None;
        self.mark_file(name, Some(self.past.len()));
    }

    /// `name`'s file now holds the state at `at` (none: no state the history holds): the
    /// preset's position and every mark the history keeps for `name` (equal ignoring case,
    /// [`same_preset`]) become `at`; the retraction record goes ([`UndoStack::mark_saved`]).
    fn mark_file(&mut self, name: &str, at: Option<usize>) {
        self.preset = at;
        self.cleared = None;
        for change in self.names_mut() {
            if same_preset(&change.after, name) {
                change.mark_after = at;
            }
            if change
                .before
                .as_deref()
                .is_some_and(|b| same_preset(b, name))
            {
                change.mark_before = at;
            }
        }
    }

    /// The preset `old` was renamed `new` (no undo state; answers 2, review N4): every name the
    /// history keeps equal to `old` ignoring case ([`same_preset`]) — a load's name before and
    /// loaded name, in the undo and the redo history and in the redo history a retraction would
    /// bring back (`cleared`) — becomes `new`, so no Undo, Redo or retraction shows the old name
    /// (whose file is gone, and which a `Save` would re-create). The marks are positions and
    /// stay: a dimmed name stays dimmed.
    pub fn renamed(&mut self, old: &str, new: &str) {
        let cleared = self.cleared.iter_mut().flat_map(|c| c.future.iter_mut());
        let entries = self.past.iter_mut().chain(&mut self.future).chain(cleared);
        for change in entries.filter_map(|e| e.name.as_mut()) {
            if same_preset(&change.after, old) {
                new.clone_into(&mut change.after);
            }
            if let Some(before) = change.before.as_mut().filter(|b| same_preset(b, old)) {
                new.clone_into(before);
            }
        }
    }

    /// The preset `name`'s file was deleted (no undo state; answers 2, approach §2.2 "Delete"):
    /// no state the history holds is its file any more — the preset's position and every mark
    /// the history keeps for `name` (equal ignoring case, [`same_preset`]) become none
    /// ([`UndoStack::mark_file`]), so the name dims now and an Undo / Redo bringing it back
    /// shows it dimmed. Marks of other names stay; the names themselves stay (a `Save` writes
    /// the file back, P-21).
    pub fn deleted(&mut self, name: &str) {
        self.mark_file(name, None);
    }

    /// A session restored by the host: every mark the history keeps is forgotten (the state is
    /// no longer one the history built, so no position is known to hold any preset's file).
    /// Undo or Redo of a load then shows its name dimmed. The stack's own position is the
    /// caller's ([`UndoStack::mark_preset`]). A retraction of the newest state then drops only
    /// that state, as after a save.
    pub fn forget_marks(&mut self) {
        self.cleared = None;
        for change in self.names_mut() {
            (change.mark_before, change.mark_after) = (None, None);
        }
        for (_, pinned) in &mut self.pins {
            *pinned = None;
        }
    }

    /// Pins the current position for a save that writes the current state (the click's
    /// snapshot), to be marked by [`UndoStack::mark_saved_at`] when the write returns or let go
    /// by [`UndoStack::unpin`] when it fails. It ends the open wheel burst, as the mark itself
    /// does ([`UndoStack::mark_preset`]): a notch after the click is a state of its own, so the
    /// pinned state is never extended. The pin follows the history until then: Undo and Redo
    /// leave it, the limit shifts it, and a change of that state (an extension, a retraction,
    /// a discard, a new change that drops the redo branch it is on) or a restored session
    /// forgets it.
    pub fn pin(&mut self) -> SavePin {
        self.group = None;
        let pin = SavePin(self.next_pin);
        self.next_pin += 1;
        self.pins.push((pin, Some(self.past.len())));
        pin
    }

    /// Lets go of `pin` (its write failed): nothing else changes.
    pub fn unpin(&mut self, pin: SavePin) {
        self.pins.retain(|(p, _)| *p != pin);
    }

    /// The save of `pin` wrote its state as the preset `name` ([`UndoStack::mark_saved`] for
    /// the state at the click, not the current one): the pinned position becomes the preset's,
    /// and every mark the history keeps for `name` becomes that position, as `name`'s file now
    /// holds that state. A change made after the click therefore leaves the current state
    /// different from the preset (the name dims) and Undo back to the pinned state shows it
    /// again. A pin whose state has left the history marks no position: then the preset's
    /// position and the marks for `name` become none (no state the history holds is known to be
    /// the file). Marks of other names stay; a retraction of the newest state then drops only
    /// that state, as after [`UndoStack::mark_saved`]. Lets go of the pin. A ⏻ press pushed
    /// after the click and still held when the write returns then retracts without restoring
    /// the redo branch or Copy flag its push cleared (the record could name a stale position).
    pub fn mark_saved_at(&mut self, name: &str, pin: SavePin) {
        let at = (self.pins.iter())
            .find(|(p, _)| *p == pin)
            .and_then(|(_, at)| *at);
        self.unpin(pin);
        if at == Some(self.past.len()) {
            self.group = None;
        }
        self.mark_file(name, at);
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
        if let Some(name) = &entry.name {
            self.preset = name.mark_before;
        }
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
        if let Some(name) = &entry.name {
            self.preset = name.mark_after;
        }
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

    /// A load's push (gain `from` → `to`) marked as the load of `after`, the name before
    /// `before`.
    fn load(u: &mut UndoStack, from: f64, to: f64, before: Option<&str>, after: &str) {
        u.push(entry((false, from), (false, to)));
        u.mark_load(before.map(str::to_owned), after);
    }

    /// The name change the state at `i` of the undo history carries.
    fn name_at(u: &UndoStack, i: usize) -> Option<&NameChange> {
        u.past.get(i).and_then(|e| e.name.as_ref())
    }

    // Undo of a load sets the preset position kept from before it; Redo of it the position
    // right after it. The state returned carries the names to show.
    #[test]
    fn undo_of_a_load_brings_back_the_mark_from_before_and_redo_marks_the_load() {
        let mut u = UndoStack::default();
        u.push(entry((false, 0.0), (false, 1.0)));
        assert!(u.differs_from_preset(), "an edit");
        load(&mut u, 1.0, 2.0, None, "A");
        assert!(!u.differs_from_preset(), "loaded");
        let kept = NameChange {
            before: None,
            after: "A".to_owned(),
            mark_before: Some(0),
            mark_after: Some(2),
        };
        assert_eq!(name_at(&u, 1), Some(&kept));
        let undone = u.undo().and_then(|e| e.name.clone());
        assert_eq!(undone, Some(kept.clone()));
        assert_eq!(u.preset, Some(0));
        assert!(u.differs_from_preset(), "the load undone: the edited state");
        assert!(u.undo().is_some() && !u.differs_from_preset(), "the start");
        assert!(
            u.redo().is_some() && u.differs_from_preset(),
            "the edit redone"
        );
        assert!(u.redo().is_some_and(|e| e.name == Some(kept.clone())));
        assert_eq!(u.preset, Some(2));
        assert!(!u.differs_from_preset(), "the load redone");

        // A load on the preset's own state: its Undo shows the old name at the normal tone.
        let mut u = UndoStack::default();
        load(&mut u, 0.0, 1.0, Some("X"), "A");
        assert_eq!(name_at(&u, 0).map(|n| n.mark_before), Some(Some(0)));
        assert!(u.undo().is_some() && !u.differs_from_preset());
    }

    // The positions loads keep are history positions: the limit shifts them by the number of
    // states it drops, a position it drops goes, and a load's state it drops goes with its own.
    #[test]
    fn stored_marks_shift_with_the_limit_and_go_with_trimmed_states() {
        let e = |g: i32| entry((false, f64::from(g)), (false, f64::from(g + 1)));
        // Marked at 1, then trimmed by one: 0.
        let mut u = UndoStack::with_limit(3);
        u.push(e(0));
        u.mark_preset(true);
        load(&mut u, 1.0, 2.0, Some("X"), "A");
        u.push(e(2));
        u.push(e(3));
        assert_eq!(u.past.len(), 3, "one state dropped");
        assert_eq!(name_at(&u, 0).map(|n| n.mark_before), Some(Some(0)));
        for _ in 0..3 {
            assert!(u.undo().is_some());
        }
        assert!(!u.differs_from_preset(), "the oldest kept state is X's");
        // Redo all and one more push: the load's state is dropped with its position.
        while u.redo().is_some() {}
        u.push(e(4));
        assert!(
            u.past.iter().all(|s| s.name.is_none()),
            "the load's state is gone"
        );

        // Marked at 0, then trimmed by one: none.
        let mut u = UndoStack::with_limit(3);
        u.push(e(0));
        load(&mut u, 1.0, 2.0, None, "A");
        u.push(e(2));
        u.push(e(3));
        assert_eq!(name_at(&u, 0).map(|n| n.mark_before), Some(None));
        for _ in 0..3 {
            assert!(u.undo().is_some());
        }
        assert_eq!(u.preset, None);
        assert!(u.differs_from_preset(), "the start is gone");
    }

    // A load's state is never extended, retracted or dropped as unchanged: a later change is a
    // state of its own.
    #[test]
    fn a_load_state_is_never_extended_retracted_or_dropped() {
        let mut u = UndoStack::default();
        load(&mut u, 0.0, 1.0, None, "A");
        u.extend_last(&snap(false, 1.0), &snap(false, 2.0));
        assert_eq!(u.past.len(), 2, "the change pushed a state");
        assert_eq!(u.past[0].changes, entry((false, 0.0), (false, 1.0)).changes);
        assert!(u.undo().is_some());
        assert!(!u.retract_last() && !u.discard_last_if_noop());
        assert_eq!(u.past.len(), 1);
        // A load's state whose values ended where they began is still no no-op.
        let mut back = entry((false, 0.0), (false, 1.0));
        back.changes[0].after = back.changes[0].before;
        back.name = name_at(&u, 0).cloned();
        assert!(!back.is_noop());
    }

    // A mark set after a push replaces the position a retraction of that push brings back: the
    // state taken back takes its mark along, and the mark from before the push never returns.
    #[test]
    fn mark_preset_rewrites_the_mark_a_retraction_brings_back() {
        let mut u = UndoStack::default();
        u.push(entry((false, 0.0), (false, 1.0)));
        u.mark_preset(true);
        assert!(u.retract_last());
        assert_eq!(u.preset, None, "the marked state was taken back");
        assert!(u.differs_from_preset());
        u.push(entry((false, 0.0), (false, 2.0)));
        assert!(u.differs_from_preset(), "a later push");

        let mut u = UndoStack::default();
        u.push(entry((false, 0.0), (false, 1.0)));
        u.mark_preset(false);
        assert!(u.retract_last());
        assert_eq!(u.preset, None, "unmarked stays unmarked");

        // No mark set after the push: its retraction brings back the mark from before it.
        let mut u = UndoStack::default();
        u.push(entry((false, 0.0), (false, 1.0)));
        u.mark_preset(true);
        u.push(entry((false, 1.0), (false, 2.0)));
        assert!(u.retract_last());
        assert_eq!(u.preset, Some(1));
        assert!(!u.differs_from_preset());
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

    /// Whether the state is the preset's (`!differs_from_preset`) after each of `steps` (`true`:
    /// Redo, `false`: Undo).
    fn tones(u: &mut UndoStack, steps: &[bool]) -> Vec<bool> {
        (steps.iter())
            .map(|&redo| {
                let stepped = if redo { u.redo() } else { u.undo() };
                assert!(stepped.is_some(), "a step");
                !u.differs_from_preset()
            })
            .collect()
    }

    const UNDO: bool = false;
    const REDO: bool = true;

    // A save onto the loaded name: the load's state now holds a state that is not the file
    // (the old one), the edit after it the one that is. Undo, Undo, Redo, Redo: the edit's
    // Undo leaves the old file's state, the load's Undo the start, its Redo the old file's
    // state, the edit's Redo the saved one.
    #[test]
    fn a_save_onto_the_loaded_name_rewrites_the_mark_its_load_keeps() {
        let mut u = UndoStack::default();
        load(&mut u, 0.0, 1.0, None, "A");
        u.push(entry((false, 1.0), (false, 2.0)));
        assert!(u.differs_from_preset(), "edited");
        u.mark_saved("A");
        assert!(!u.differs_from_preset(), "saved");
        assert_eq!(name_at(&u, 0).map(|n| n.mark_after), Some(Some(2)));
        assert_eq!(
            tones(&mut u, &[UNDO, UNDO, REDO, REDO]),
            [false, true, false, true]
        );
    }

    // Load X, edit, load A, edit, save as X: the second load's name before (X) and the first
    // load's loaded name (X) are both the state saved last. Undo × 4, Redo × 4.
    #[test]
    fn a_save_onto_the_name_before_a_load_rewrites_the_mark_that_load_keeps() {
        let mut u = UndoStack::default();
        load(&mut u, 0.0, 1.0, None, "X");
        u.push(entry((false, 1.0), (false, 2.0)));
        load(&mut u, 2.0, 3.0, Some("X"), "A");
        u.push(entry((false, 3.0), (false, 4.0)));
        u.mark_saved("X");
        assert_eq!(name_at(&u, 2).map(|n| n.mark_before), Some(Some(4)));
        assert_eq!(name_at(&u, 2).map(|n| n.mark_after), Some(Some(3)));
        assert_eq!(
            tones(&mut u, &[UNDO, UNDO, UNDO, UNDO]),
            // X at 3, X at 2, X at 1: none is the saved state; the start is the built-in's.
            [false, false, false, true]
        );
        assert_eq!(
            tones(&mut u, &[REDO, REDO, REDO, REDO]),
            // X at 1, X at 2, A at 3 (A's file is the one loaded), A at 4.
            [false, false, true, false]
        );
    }

    // A save leaves the marks of other names as they are.
    #[test]
    fn a_save_leaves_the_marks_of_other_names() {
        let mut u = UndoStack::default();
        load(&mut u, 0.0, 1.0, Some("X"), "A");
        u.push(entry((false, 1.0), (false, 2.0)));
        u.mark_saved("B");
        assert!(!u.differs_from_preset(), "B is the state");
        assert_eq!(
            name_at(&u, 0).map(|n| (n.mark_before, n.mark_after)),
            Some((Some(0), Some(1)))
        );
    }

    // A mark the history keeps on its redo branch goes with that branch when a new change
    // drops it, and a retraction of that change brings it back with the branch.
    #[test]
    fn a_new_change_drops_the_stored_marks_on_the_redo_branch_and_a_retraction_restores_them() {
        let mut u = UndoStack::default();
        load(&mut u, 0.0, 1.0, None, "A");
        u.push(entry((false, 1.0), (false, 2.0)));
        u.mark_saved("A");
        assert!(u.undo().is_some(), "back to the load's state");
        u.push(entry((false, 1.0), (true, 1.0)));
        assert_eq!(name_at(&u, 0).map(|n| n.mark_after), Some(None), "dropped");
        assert!(u.retract_last());
        assert_eq!(name_at(&u, 0).map(|n| n.mark_after), Some(Some(2)), "back");
        assert_eq!(
            tones(&mut u, &[REDO, UNDO, UNDO, REDO, REDO]),
            [true, false, true, false, true]
        );
        // Kept dropped: the redo branch gone for good.
        assert!(u.undo().is_some() && u.undo().is_some());
        assert!(u.redo().is_some());
        u.push(entry((false, 1.0), (false, 5.0)));
        assert_eq!(name_at(&u, 0).map(|n| n.mark_after), Some(None));
        assert_eq!(tones(&mut u, &[UNDO, UNDO, REDO]), [false, true, false]);
    }

    // A restored session forgets every mark the history keeps: Undo of a load then shows the
    // name before it dimmed, Redo the loaded name dimmed.
    #[test]
    fn forget_marks_leaves_no_stored_mark() {
        let mut u = UndoStack::default();
        load(&mut u, 0.0, 1.0, Some("X"), "A");
        u.push(entry((false, 1.0), (false, 2.0)));
        u.mark_preset(false);
        u.forget_marks();
        assert_eq!(
            name_at(&u, 0).map(|n| (n.mark_before, n.mark_after)),
            Some((None, None))
        );
        assert_eq!(tones(&mut u, &[UNDO, UNDO, REDO]), [false, false, false]);
    }

    // The save off the UI thread: a save marks the state at its click, pinned there, when its write returns.
    // Load A (position 1), edit (2), the save's click pins 2, an edit during the write (3): the
    // mark lands on 2 — dimmed at 3, normal at 2 after Undo, and the load's mark for A is 2.
    #[test]
    fn a_save_marks_the_state_its_click_pinned() {
        let mut u = UndoStack::default();
        load(&mut u, 0.0, 1.0, None, "A");
        u.push(entry((false, 1.0), (false, 2.0)));
        let pin = u.pin();
        u.push(entry((false, 2.0), (false, 3.0)));
        u.mark_saved_at("A", pin);
        assert!(u.differs_from_preset(), "the edit after the click");
        assert_eq!(name_at(&u, 0).map(|n| n.mark_after), Some(Some(2)));
        assert_eq!(
            tones(&mut u, &[UNDO, UNDO, REDO, REDO]),
            [true, false, true, false]
        );
        // With nothing after the click the mark is the current position (`mark_saved`).
        let pin = u.pin();
        u.mark_saved_at("A", pin);
        assert!(!u.differs_from_preset());
        assert!(u.pins.is_empty(), "every pin let go");
    }

    // The pin leaves with its state: an Undo below it and a new change (the redo branch it was
    // on is dropped), a retraction or a discard of the pinned newest state, an extension of it,
    // a restored session. Then the save marks no position: the preset's and A's marks are none.
    #[test]
    fn a_pin_whose_state_left_the_history_marks_nothing() {
        type Leave = (&'static str, fn(&mut UndoStack));
        let drops: [Leave; 5] = [
            ("undo, new change", |u| {
                u.undo();
                u.push(entry((false, 1.0), (false, 9.0)));
            }),
            ("retraction", |u| {
                u.retract_last();
            }),
            ("discard", |u| {
                // The pinned state's own entry back at its start: a no-op dropped.
                u.past.last_mut().expect("newest").changes.clear();
                u.discard_last_if_noop();
            }),
            ("extension", |u| {
                u.extend_last(&snap(false, 2.0), &snap(false, 4.0))
            }),
            ("restore", UndoStack::forget_marks),
        ];
        for (what, drop) in drops {
            let mut u = UndoStack::default();
            load(&mut u, 0.0, 1.0, None, "A");
            u.push(entry((false, 1.0), (false, 2.0)));
            let pin = u.pin();
            drop(&mut u);
            u.mark_saved_at("A", pin);
            assert!(u.differs_from_preset(), "{what}");
            assert_eq!(name_at(&u, 0).map(|n| n.mark_after), Some(None), "{what}");
            assert!(u.pins.is_empty(), "{what}");
        }
    }

    // Undo and Redo leave the pin (the states stay); the limit shifts it, and drops it with its
    // state; a failed write lets it go with nothing marked.
    #[test]
    fn a_pin_follows_undo_redo_and_the_limit() {
        let mut u = UndoStack::with_limit(3);
        u.push(entry((false, 0.0), (false, 1.0)));
        u.push(entry((false, 1.0), (false, 2.0)));
        let pin = u.pin();
        u.undo();
        u.redo();
        u.push(entry((false, 2.0), (false, 3.0)));
        u.push(entry((false, 3.0), (false, 4.0)));
        // Four states over a limit of three: the oldest dropped, the pin moves from 2 to 1.
        assert_eq!(u.past.len(), 3);
        u.mark_saved_at("A", pin);
        assert_eq!(u.preset, Some(1));
        let pin = u.pin();
        for n in 5..9 {
            u.push(entry((false, f64::from(n) - 1.0), (false, f64::from(n))));
        }
        u.mark_saved_at("A", pin);
        assert_eq!(u.preset, None, "trimmed with its state");
        u.mark_preset(true);
        let pin = u.pin();
        u.unpin(pin);
        assert!(u.pins.is_empty());
        assert!(!u.differs_from_preset(), "a failed write marks nothing");
    }

    // Names that differ only in case (P-32: names equal ignoring case are one preset). `Drum bus`
    // loaded and edited, then saved under the file's spelling `drum bus` (the file renamed on disk while
    // loaded; the name `Store::save_under` returns): the load's mark is that file's, as in the
    // exact-name save. Undo, Undo, Redo, Redo.
    #[test]
    fn fix_mark_case_a_save_under_another_case_rewrites_the_load_mark() {
        let mut u = UndoStack::default();
        load(&mut u, 0.0, 1.0, None, "Drum bus");
        u.push(entry((false, 1.0), (false, 2.0)));
        u.mark_saved("drum bus");
        assert_eq!(name_at(&u, 0).map(|n| n.mark_after), Some(Some(2)));
        assert_eq!(
            tones(&mut u, &[UNDO, UNDO, REDO, REDO]),
            [false, true, false, true]
        );
    }

    // The same case rule: the name before a load, in another case than the save's, is rewritten
    // too; a name that differs by more than case keeps its mark.
    #[test]
    fn fix_mark_case_a_save_under_another_case_rewrites_the_name_before() {
        let mut u = UndoStack::default();
        load(&mut u, 0.0, 1.0, None, "Drum bus");
        u.push(entry((false, 1.0), (false, 2.0)));
        load(&mut u, 2.0, 3.0, Some("Drum bus"), "Drum bus 2");
        u.push(entry((false, 3.0), (false, 4.0)));
        u.mark_saved("DRUM BUS");
        assert_eq!(name_at(&u, 0).map(|n| n.mark_after), Some(Some(4)));
        assert_eq!(name_at(&u, 2).map(|n| n.mark_before), Some(Some(4)));
        assert_eq!(
            name_at(&u, 2).map(|n| n.mark_after),
            Some(Some(3)),
            "`Drum bus 2` is another preset"
        );
    }

    // The same case rule through the app: `Drum bus` loaded, band 1's gain one notch up, the file
    // renamed on disk to `drum bus.json` while loaded, then `Save`. The store writes over
    // `drum bus.json` (P-32) and the mark is that file's: after Undo, Undo, Redo the state is
    // the load's, which the file no longer holds, so the name is dimmed; the next Redo is the
    // saved state.
    #[test]
    fn fix_mark_case_a_file_renamed_to_another_case_while_loaded_then_saved() {
        use crate::app::{Message, SauceApp, Saved};
        use crate::backend::MockBackend;
        use crate::preset::Preset;
        use crate::preset::tests::TempStore;
        use std::sync::Arc;

        let temp = TempStore::new("fix-mark-case");
        let mut stored = EqSnapshot::default();
        stored.bands[0].used = true;
        stored.bands[0].params.gain_db = -3.0;
        let drum_bus = Preset::of(&stored);
        temp.store.save("Drum bus", &drum_bus).expect("save");
        let mock = Arc::new(MockBackend::new(EqSnapshot::default()));
        let mut app = SauceApp::new(mock).with_presets(temp.store.clone());
        app.load_named("Drum bus");
        assert_eq!(app.preset_label(), "Drum bus");
        assert!(!app.state().undo.differs_from_preset(), "loaded");
        app.update(Message::ParamDisplay(crate::param_display::Event::Wheel {
            band: BandId::new(0).expect("band id"),
            field: crate::param_display::layout::Field::Gain,
            notches: 1.0,
            fine: false,
            t_ms: 0,
        }));
        assert!(app.state().undo.differs_from_preset(), "edited");
        let dir = temp.store.dir();
        std::fs::rename(dir.join("Drum bus.json"), dir.join("drum bus.json")).expect("rename");

        assert_eq!(app.save_preset(), Saved::Queued);
        assert_eq!(app.settle_saves(), [Saved::Written("drum bus".to_owned())]);
        let file = || temp.store.load("drum bus").expect("the file");
        assert!(
            !drum_bus.is_in(&app.state().snapshot),
            "an edit of the preset"
        );
        let tone = |app: &SauceApp| {
            let dimmed = app.state().undo.differs_from_preset();
            let holds = file().is_in(&app.state().snapshot);
            (app.preset_label().to_owned(), dimmed, holds)
        };
        assert_eq!(tone(&app), ("drum bus".to_owned(), false, true), "saved");
        let steps = [
            (Message::Undo, ("drum bus", true, false)),
            (Message::Undo, (crate::preset::BUILT_IN, false, false)),
            (Message::Redo, ("Drum bus", true, false)),
            (Message::Redo, ("Drum bus", false, true)),
        ];
        for (n, (step, (label, dimmed, holds))) in steps.into_iter().enumerate() {
            app.update(step);
            assert_eq!(tone(&app), (label.to_owned(), dimmed, holds), "step {n}");
        }
    }

    /// Review N4: a rename rewrites the names in the redo history a retraction brings back
    /// (`Cleared::future`), case-blind, and in the undo history; marks stay. Load `Drum bus`,
    /// load `Kick` (its name before spelled `DRUM BUS`), Undo, a change (it clears the redo
    /// branch), rename `Drum bus` → `Drum room`, the change taken back: the `Kick` load's name
    /// before and the first load's name are `Drum room`.
    #[test]
    fn retract_after_rename_shows_the_new_name() {
        let mut u = UndoStack::default();
        u.push(entry((false, 0.0), (false, 3.0)));
        u.mark_load(None, "Drum bus");
        u.push(entry((false, 3.0), (false, 5.0)));
        u.mark_load(Some("DRUM BUS".to_owned()), "Kick");
        assert!(u.undo().is_some());
        u.push(entry((false, 3.0), (true, 3.0)));
        assert!(!u.can_redo(), "the push cleared the `Kick` load");
        u.renamed("Drum bus", "Drum room");
        assert!(u.retract_last(), "taken back");
        let kick = u.future.last().and_then(|e| e.name.clone()).expect("Kick");
        assert_eq!(kick.before.as_deref(), Some("Drum room"));
        assert_eq!((kick.after.as_str(), kick.mark_before), ("Kick", Some(1)));
        let first = u.past.last().and_then(|e| e.name.clone()).expect("load");
        assert_eq!((first.before, first.after.as_str()), (None, "Drum room"));
        assert_eq!(first.mark_after, Some(1), "marks are positions: kept");
    }
}
