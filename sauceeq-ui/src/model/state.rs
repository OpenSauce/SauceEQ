//! [`EqState`]: what the UI shows and edits. The parameter values live in an
//! [`EqSnapshot`] mirrored from the backend; selection, hover, zoom and the
//! active band are UI-only state.
//!
//! The methods here are pure transitions on the local model. They do not talk
//! to the host: a caller that changes parameters takes a copy of the snapshot
//! first and replays the difference with
//! [`apply_snapshot_through`](super::apply_snapshot_through) (one bracketed
//! gesture per parameter), pushing the changed parameters to [`UndoStack`] where an
//! undo state is due.

use sauceeq_dsp::band::{BandId, BandParams, MAX_BANDS};

use super::ab::SlotTransition;
use super::{Selection, UndoStack};
use crate::backend::params::BandDynamics;
use crate::backend::{
    AbSlots, BandParam, DisplayRange, DisplaySwitches, EqSnapshot, ParamId, ParamValue,
};
use crate::graph::layout::FreqView;

/// What the mouse is over, as `graph::interaction::hover` finds it: the
/// hovered band and which part of it, and the creation preview. Both can be set at once: on the
/// overall curve over a band's area the band's fill and the ghost node both show.
/// Whether the band's hover fill shows is the draw
/// code's decision from [`Hover::part`] (`graph::draw::hover_fill_band`). The
/// hover also holds the pointer x of the hover readout, so every moment the
/// hover ends or is replaced ends the readout too.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hover {
    /// The band whose dot, coloured area or curve is under the pointer; its
    /// parameter display reads it.
    pub band: Option<BandId>,
    /// Which part of [`Hover::band`] is under the pointer; meaningless without a band (then the
    /// default).
    pub part: BandPart,
    /// Where the creation preview is drawn.
    pub preview: Option<Preview>,
    /// The pointer's x (display pixel-index coordinates) while the hover readout shows the
    /// frequency there in the label row, over a band or not; `None` while it is hidden
    /// (a button held, a control, outside its limits: `graph::interaction::hover::readout_x`).
    pub readout_x: Option<f64>,
}

/// Which part of the hovered band the pointer is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BandPart {
    /// Its dot (its hover fill, no warm fill).
    #[default]
    Dot,
    /// Its own curve, or the overall curve over its area (with nothing selected the warm fill
    /// stays).
    Curve,
    /// Its coloured area away from both curves.
    Area,
    /// Outside its area, within the own-curve tolerance of its curve, on the overall curve (the
    /// fallback that keeps its parameter display there): never a hover
    /// fill; with nothing selected the warm fill stays, as for [`BandPart::Curve`].
    NearCurve,
}

impl Hover {
    /// The pointer on `band`'s dot, no preview.
    #[must_use]
    pub const fn band(band: BandId) -> Self {
        Self::on(band, BandPart::Dot)
    }

    /// The pointer on `part` of `band`, no preview, no readout.
    #[must_use]
    pub const fn on(band: BandId, part: BandPart) -> Self {
        Hover {
            band: Some(band),
            part,
            preview: None,
            readout_x: None,
        }
    }

    /// This hover without its creation preview; `None` if that leaves nothing (no band, no
    /// readout).
    #[must_use]
    pub fn without_preview(self) -> Option<Self> {
        let preview = None;
        Hover { preview, ..self }.or_none()
    }

    /// This hover without its creation preview and its readout (a button is held); `None` if that
    /// leaves nothing (no band).
    #[must_use]
    pub fn while_held(self) -> Option<Self> {
        let (preview, readout_x) = (None, None);
        Hover {
            preview,
            readout_x,
            ..self
        }
        .or_none()
    }

    /// `None` for a hover that shows nothing: no band, no preview, no readout.
    fn or_none(self) -> Option<Self> {
        let shows = self.band.is_some() || self.preview.is_some() || self.readout_x.is_some();
        shows.then_some(self)
    }
}

/// A creation preview's place, in display pixel-index coordinates (`graph/layout`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Preview {
    /// Off the overall curve at the pointer (`x`, `y`): the curve of the band a click there
    /// creates.
    Background { x: f64, y: f64 },
    /// On the overall curve at column `x`: the ghost node.
    Curve { x: f64 },
}

/// The band block held at the Dynamic switch's press ([`EqState::block_hold`]): `band`'s switch
/// was `was_on` before the press. UI-only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockHold {
    /// The shown band whose switch was pressed.
    pub band: BandId,
    /// Its switch before the press.
    pub was_on: bool,
}

/// The lasso rectangle while a background drag is held: from the
/// press point (`x0`, `y0`) to the pointer (`x1`, `y1`), display pixel-index coordinates
/// (`graph/layout`), both clamped to the plot. `graph::interaction::lasso` sets and clears it;
/// `graph::draw::lasso` draws it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LassoRect {
    /// Press point, x.
    pub x0: f64,
    /// Press point, y.
    pub y0: f64,
    /// Pointer, x.
    pub x1: f64,
    /// Pointer, y.
    pub y1: f64,
}

impl LassoRect {
    /// `(left, top, right, bottom)`, whichever way the drag went.
    #[must_use]
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        let (x0, y0, x1, y1) = (self.x0, self.y0, self.x1, self.y1);
        (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1))
    }

    /// Whether (`x`, `y`) lies inside the rectangle, its edges included.
    #[must_use]
    pub fn contains(&self, x: f64, y: f64) -> bool {
        let (left, top, right, bottom) = self.bounds();
        (left..=right).contains(&x) && (top..=bottom).contains(&y)
    }
}

/// The UI's state model.
#[derive(Clone, Debug, PartialEq)]
pub struct EqState {
    /// Parameter values, mirrored from the backend.
    pub snapshot: EqSnapshot,
    /// Selected bands and the range anchor.
    pub selection: Selection,
    /// Current hover target.
    pub hover: Option<Hover>,
    /// The frequency view every layout of the display is built with: the scale's zoom and pan
    /// (`graph::interaction::zoom`). UI-only: no parameter,
    /// no host call, no undo state, not in the snapshot or a preset; full in a new editor.
    pub view: FreqView,
    /// The band whose number the floating panel shows.
    pub active_band: Option<BandId>,
    /// SauceEQ's own undo history.
    pub undo: UndoStack,
    /// The lasso being drawn, if a background drag is held. UI-only.
    pub lasso: Option<LassoRect>,
    /// The range the display draws instead of the chosen one ([`EqSnapshot::display_range`])
    /// while a held dot drag keeps a node beyond 1.1 × the chosen one
    /// (`graph::geometry::drag_range`); `None` otherwise. The app refreshes it after every message.
    /// UI-only: no parameter, no host call, no undo state.
    pub expanded_range: Option<DisplayRange>,
    /// A press on the Dynamic switch that would have moved the band block (at the right clamp)
    /// holds it 441 wide at its place until the pointer leaves the switch's cell or the window
    /// (`panel::dynamics::place_width`). The app sets it at the press and clears it after any
    /// message once the switch is back, the shown band changed or the window resized.
    /// UI-only: no parameter, no host call, no undo state.
    pub block_hold: Option<BlockHold>,
    /// The Help menu's switches (`crate::menus::help`), as the backend keeps
    /// them with the session. UI-only: no parameter, no undo state, not in a preset; all on by
    /// default.
    pub switches: DisplaySwitches,
    /// The Gain-Q switch, as the backend keeps
    /// it for the instance ([`ParamBackend::gain_q`](crate::backend::ParamBackend::gain_q)). One
    /// setting, not per band. UI-only: no parameter, no host call, not in [`EqState::snapshot`],
    /// so in no undo state, preset or A/B slot, and not saved with the session. Off in a new
    /// state.
    pub gain_q: bool,
    /// The A/B pair (`model::ab`): the live slot's letter and the other slot's
    /// content, as the backend keeps it ([`ParamBackend::ab_slots`](crate::backend::ParamBackend::ab_slots)).
    /// [`EqState::snapshot`] is the live slot. A live and B at the defaults in a new state.
    pub ab: AbSlots,
}

impl Default for EqState {
    fn default() -> Self {
        Self::new(EqSnapshot::default())
    }
}

impl EqState {
    /// A state showing `snapshot` with nothing selected or hovered, no zoom,
    /// empty undo history.
    pub fn new(snapshot: EqSnapshot) -> Self {
        EqState {
            snapshot,
            selection: Selection::default(),
            hover: None,
            view: FreqView::full(),
            active_band: None,
            undo: UndoStack::default(),
            lasso: None,
            expanded_range: None,
            block_hold: None,
            switches: DisplaySwitches::default(),
            gain_q: false,
            ab: AbSlots::default(),
        }
    }

    /// The display range everything on the dB axis is drawn and placed at: the graph, the
    /// parameter display, the panel, the range button's text, the analyzer's floor. The chosen
    /// range, or [`EqState::expanded_range`] while a dot drag has expanded it. Pointer travel
    /// keeps the chosen range's px per dB, so the interaction layouts do not read this.
    #[must_use]
    pub fn drawn_range(&self) -> DisplayRange {
        self.expanded_range.unwrap_or(self.snapshot.display_range)
    }

    /// Whether `band` exists (is shown).
    pub fn is_used(&self, band: BandId) -> bool {
        self.snapshot.band(band).used
    }

    /// Every existing band, ascending by id (band number).
    pub fn used_bands(&self) -> Vec<BandId> {
        (0..MAX_BANDS)
            .filter_map(|i| BandId::try_from(i).ok())
            .filter(|&b| self.is_used(b))
            .collect()
    }

    /// The slot a new band takes: the lowest unused one, so band numbers
    /// count 1, 2, 3… in creation order and a freed number is reused by the
    /// next band. `None` when all 24 are in use.
    // A freed number is reused, lowest free first
    pub fn next_free_band(&self) -> Option<BandId> {
        (0..MAX_BANDS)
            .filter_map(|i| BandId::try_from(i).ok())
            .find(|&b| !self.is_used(b))
    }

    /// Creates a band with `params` (clamped to their legal ranges) in
    /// [`EqState::next_free_band`] and returns its id; `None`, with nothing
    /// changed, when all 24 slots are used. Existing bands keep their numbers.
    /// Selection is left to the caller.
    // A 25th band is refused silently; provisional.
    pub fn create_band(&mut self, params: BandParams) -> Option<BandId> {
        // A new band is static, even in a slot a deleted dynamic band left.
        self.create_band_with(params, BandDynamics::default())
    }

    /// [`EqState::create_band`] with `dynamics` (clamped, [`BandDynamics::clamp`]) instead of
    /// the static default: a pasted band carries its copy's dynamics.
    pub fn create_band_with(
        &mut self,
        params: BandParams,
        dynamics: BandDynamics,
    ) -> Option<BandId> {
        let band = self.next_free_band()?;
        let slot = self.snapshot.band_mut(band);
        slot.used = true;
        slot.params = params.clamp();
        slot.solo = false;
        self.snapshot.dynamics[band.index()] = dynamics.clamp();
        Some(band)
    }

    /// Deletes `bands`: each becomes `used = false`, `enabled = false`,
    /// `solo = false`; other bands keep their
    /// numbers. Deleted bands leave the selection, the hover target
    /// and the active band.
    pub fn delete_bands(&mut self, bands: &[BandId]) {
        for &band in bands {
            let slot = self.snapshot.band_mut(band);
            slot.used = false;
            slot.params.enabled = false;
            slot.solo = false;
        }
        self.drop_stale_references();
    }

    /// Existing bands sorted by ascending frequency (the display
    /// order); equal frequencies keep band-number order.
    pub fn bands_in_display_order(&self) -> Vec<BandId> {
        let mut bands = self.used_bands();
        // Stable sort: ties stay in id order.
        bands.sort_by(|&a, &b| {
            self.snapshot
                .band(a)
                .params
                .freq_hz
                .total_cmp(&self.snapshot.band(b).params.freq_hz)
        });
        bands
    }

    /// Selects `band` exclusively; it becomes the range anchor and
    /// the active band. No-op for an unused band.
    pub fn select_only(&mut self, band: BandId) {
        if !self.is_used(band) {
            return;
        }
        self.selection.set_only(band);
        self.active_band = Some(band);
    }

    /// Adds `band` to the selection, or removes it if already selected; it
    /// becomes the range anchor. An added band becomes the active
    /// band; removing the active band makes the first remaining selected
    /// band in display order active (or none). No-op for an unused band.
    // Whether Ctrl+click on a selected dot
    // removes it is unknown; removing is provisional. The active-band fallback
    // is a SauceEQ choice pending the PANEL rows.
    pub fn toggle_select(&mut self, band: BandId) {
        if !self.is_used(band) {
            return;
        }
        if self.selection.toggle(band) {
            self.active_band = Some(band);
        } else if self.active_band == Some(band) {
            self.active_band = self.first_selected_in_display_order();
        }
    }

    /// Selects the consecutive run of bands, in display (frequency) order,
    /// from the anchor to `band` inclusive, replacing the selection; the
    /// anchor stays put so successive Shift+clicks re-span from it, and `band`
    /// becomes active. Without a valid anchor this is
    /// [`EqState::select_only`]. No-op for an unused band.
    // Frequency (display) order, not band-number order.
    pub fn select_range(&mut self, band: BandId) {
        if !self.is_used(band) {
            return;
        }
        let Some(anchor) = self.selection.anchor().filter(|&a| self.is_used(a)) else {
            self.select_only(band);
            return;
        };
        let order = self.bands_in_display_order();
        let pos = |id: BandId| order.iter().position(|&b| b == id);
        let (Some(i), Some(j)) = (pos(anchor), pos(band)) else {
            return;
        };
        let (lo, hi) = if i <= j { (i, j) } else { (j, i) };
        self.selection.set_many(order[lo..=hi].iter().copied());
        self.active_band = Some(band);
    }

    /// Deselects everything; no band is active.
    pub fn clear_selection(&mut self) {
        self.selection.clear();
        self.active_band = None;
    }

    /// The band the floating panel shows: the first-clicked selected used band
    /// ([`Selection::clicked`], `panel::shown_band` is the same rule).
    #[must_use]
    pub fn shown_band(&self) -> Option<BandId> {
        let mut clicked = self.selection.clicked().iter().copied();
        clicked.find(|&b| self.is_used(b))
    }

    /// The band that becomes the only selection when the selection shown from `shown` leaves
    /// (the panel's ✕, an Undo / Redo step that removes every selected band): the used band with
    /// the next higher number after `shown`, wrapping to the lowest, other than `shown` and the
    /// bands of `leaving`. `None` when no such band is left.
    // After ✕ another band is the only selection: B4 after deleting B3 alone and after B3 + B1,
    // not the frequency neighbour B1. The rule: the next higher number, wrapping.
    #[must_use]
    pub fn next_band_after(&self, shown: BandId, leaving: &[BandId]) -> Option<BandId> {
        let mut left = self.used_bands();
        left.retain(|&b| b != shown && !leaving.contains(&b));
        let next = left.iter().find(|&&b| b > shown).or(left.first());
        next.copied()
    }

    /// Takes a snapshot the host changed behind the UI's back (automation,
    /// preset load). Selection, anchor, hover and active band survive for
    /// bands that still exist and are dropped for the rest. No undo state is
    /// created.
    pub fn apply_host_snapshot(&mut self, snapshot: EqSnapshot) {
        self.snapshot = snapshot;
        self.drop_stale_references();
    }

    /// Undo: the newest undo state moves to the redo history and the parameters its
    /// gesture changed take their values from before it; every other parameter keeps its
    /// current value, a host change included. The selection follows the step
    /// (`select_after_step`). Returns the parameters that changed with their new
    /// values, for the caller to send through the backend
    /// ([`apply_changes_through`](super::apply::apply_changes_through)); `None`, with nothing
    /// changed, when there is nothing to undo. When the state is an A/B switch, the step is the
    /// slot transition instead ([`EqState::slot_transition`]: the other slot becomes live and the
    /// selection is cleared: the first Undo after a switch makes the other slot active again
    /// with its state).
    pub fn step_back(&mut self) -> Option<Vec<(ParamId, ParamValue)>> {
        self.step(false)
    }

    /// Redo: [`EqState::step_back`]'s mirror: the most recently undone state's
    /// parameters take their values from after its gesture.
    pub fn step_forward(&mut self) -> Option<Vec<(ParamId, ParamValue)>> {
        self.step(true)
    }

    fn step(&mut self, redo: bool) -> Option<Vec<(ParamId, ParamValue)>> {
        let shown = self.shown_band();
        let entry = if redo {
            self.undo.redo()?
        } else {
            self.undo.undo()?
        };
        if entry.is_switch() {
            let kind = if redo {
                SlotTransition::Redo
            } else {
                SlotTransition::Undo
            };
            return Some(self.slot_transition(kind));
        }
        let sent = entry.restore(&mut self.snapshot, redo);
        self.select_after_step(&sent, redo, shown);
        Some(sent)
    }

    /// The selection after an Undo (`redo` false) or Redo step that sent `sent`, `shown` being
    /// the band the panel showed before it (`None` with nothing selected). Hover, active band and
    /// selection first keep the bands that still exist ([`EqState::apply_host_snapshot`]'s
    /// rule). Then a Redo that made bands used again (the Redo of a creation) selects them, in
    /// number order, the lowest shown; else a step that left the selection empty selects
    /// [`EqState::next_band_after`] `shown`. An Undo that makes bands used again (the Undo of a
    /// ✕) leaves them unselected and the selection as it was. No undo state: the selection is no
    /// parameter.
    // Redo of an undone creation brings B5 back selected ("‹ 5 ›"); several bands made by one
    // Redo are all selected with the lowest shown (no gesture creates several yet). Undo of ✕
    // brings B3 and B1 back unselected, the panel stays "‹ 4 ›".
    fn select_after_step(
        &mut self,
        sent: &[(ParamId, ParamValue)],
        redo: bool,
        shown: Option<BandId>,
    ) {
        self.drop_stale_references();
        let mut created: Vec<BandId> = sent
            .iter()
            .filter_map(|&(p, v)| match (p, v) {
                (ParamId::Band(b, BandParam::Used), ParamValue::Bool(true)) => Some(b),
                _ => None,
            })
            .collect();
        created.sort_unstable();
        if redo && !created.is_empty() {
            self.selection.set_clicked(&created);
            self.active_band = created.first().copied();
        } else if self.selection.is_empty() {
            // With one band left it is that band; with several left the delete rule
            // (`next_band_after`) applies.
            if let Some(next) = shown.and_then(|s| self.next_band_after(s, &[])) {
                self.select_only(next);
            }
        }
    }

    fn first_selected_in_display_order(&self) -> Option<BandId> {
        self.bands_in_display_order()
            .into_iter()
            .find(|&b| self.selection.contains(b))
    }

    /// Removes references to bands that no longer exist.
    fn drop_stale_references(&mut self) {
        let used: [bool; MAX_BANDS] = std::array::from_fn(|i| self.snapshot.bands[i].used);
        let alive = |b: BandId| used[b.index()];
        self.selection.retain(alive);
        if self
            .hover
            .is_some_and(|h| h.band.is_some_and(|b| !alive(b)))
        {
            self.hover = None;
        }
        if self.active_band.is_some_and(|b| !alive(b)) {
            self.active_band = self.first_selected_in_display_order();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{BandParam, MockBackend, ParamBackend, ParamId, ParamValue};
    use crate::model::apply_snapshot_through;
    use sauceeq_dsp::band::Shape;
    use sauceeq_dsp::units::freq::FREQ_MAX;

    fn b(i: u8) -> BandId {
        BandId::new(i).expect("id")
    }

    fn bell_at(hz: f64) -> BandParams {
        BandParams {
            freq_hz: hz,
            ..BandParams::default_for(Shape::Bell)
        }
    }

    /// Creates bands at the given frequencies, returning their ids.
    fn with_bands(freqs: &[f64]) -> (EqState, Vec<BandId>) {
        let mut s = EqState::default();
        let ids = freqs
            .iter()
            .map(|&f| s.create_band(bell_at(f)).expect("free slot"))
            .collect();
        (s, ids)
    }

    // Numbered 1,2,3 in creation order, never renumbered.
    #[test]
    fn numbering_stable_after_delete() {
        let (mut s, ids) = with_bands(&[100.0, 1000.0, 10_000.0]);
        // Band numbers are id + 1.
        assert_eq!(ids, vec![b(0), b(1), b(2)]);
        s.delete_bands(&[b(1)]);
        assert_eq!(s.used_bands(), vec![b(0), b(2)], "band 3 stays band 3");
        assert_eq!(s.snapshot.band(b(2)).params.freq_hz, 10_000.0);
        assert!(!s.snapshot.band(b(1)).params.enabled);
        // Provisional: the freed number is reused by the next band.
        assert_eq!(s.next_free_band(), Some(b(1)));
        assert_eq!(s.create_band(bell_at(500.0)), Some(b(1)));
        assert_eq!(s.create_band(bell_at(600.0)), Some(b(3)));
    }

    // Maximum 24 bands; a 25th is refused silently (provisional).
    #[test]
    fn twenty_fifth_band_refused() {
        let mut s = EqState::default();
        for i in 0..24 {
            assert_eq!(s.create_band(bell_at(100.0 + f64::from(i))), BandId::new(i));
        }
        let before = s.clone();
        assert_eq!(s.next_free_band(), None);
        assert_eq!(s.create_band(bell_at(50.0)), None);
        assert_eq!(s, before, "a refused create changes nothing");
    }

    #[test]
    fn create_band_clamps_params() {
        let mut s = EqState::default();
        let id = s.create_band(bell_at(1e6)).expect("slot");
        assert_eq!(s.snapshot.band(id).params.freq_hz, FREQ_MAX);
    }

    // A new band is static: creating into a slot whose dynamics a deleted dynamic band left on
    // gives that slot the defaults (Auto on, range −6 dB, …).
    #[test]
    fn create_band_resets_the_slots_dynamics() {
        let mut s = EqState::default();
        s.snapshot.dynamics[0] = BandDynamics {
            on: true,
            auto: false,
            range_db: 9.0,
            free: true,
            ..BandDynamics::default()
        };
        let id = s.create_band(bell_at(500.0)).expect("slot");
        assert_eq!(id, b(0));
        assert_eq!(s.snapshot.dynamics[0], BandDynamics::default());
        assert!(!s.snapshot.dynamics[0].on && s.snapshot.dynamics[0].auto);
    }

    // Display order is ascending frequency.
    // The tie rule for equal frequencies (band-number order) is a SauceEQ
    // choice.
    #[test]
    fn display_order_by_frequency() {
        let (mut s, _) = with_bands(&[5000.0, 80.0, 1200.0, 80.0]);
        // b before b at 80 Hz: SauceEQ's tie rule.
        assert_eq!(s.bands_in_display_order(), vec![b(1), b(3), b(2), b(0)]);
        s.delete_bands(&[b(2)]);
        assert_eq!(s.bands_in_display_order(), vec![b(1), b(3), b(0)]);
    }

    #[test]
    fn select_only_and_toggle() {
        let (mut s, _) = with_bands(&[100.0, 200.0, 300.0]);
        s.select_only(b(1));
        assert_eq!(s.selection.bands(), &[b(1)]);
        assert_eq!(s.active_band, Some(b(1)));
        s.toggle_select(b(2));
        assert_eq!(s.selection.bands(), &[b(1), b(2)]);
        assert_eq!(s.active_band, Some(b(2)));
        assert_eq!(s.selection.anchor(), Some(b(2)));
        // Provisional: toggling a selected band removes it.
        s.toggle_select(b(2));
        assert_eq!(s.selection.bands(), &[b(1)]);
        assert_eq!(s.active_band, Some(b(1)));
        // Unused bands cannot be selected.
        s.select_only(b(10));
        s.toggle_select(b(10));
        s.select_range(b(10));
        assert_eq!(s.selection.bands(), &[b(1)]);
        s.clear_selection();
        assert!(s.selection.is_empty());
        assert_eq!(s.active_band, None);
        assert_eq!(s.selection.anchor(), None);
    }

    // Range in display order from the anchor.
    #[test]
    fn select_range_in_display_order() {
        // Ids 0..4 at 8k, 100, 2k, 500, 50 Hz → display order 4,1,3,2,0.
        let (mut s, _) = with_bands(&[8000.0, 100.0, 2000.0, 500.0, 50.0]);
        assert_eq!(
            s.bands_in_display_order(),
            vec![b(4), b(1), b(3), b(2), b(0)]
        );

        // No anchor: behaves as select_only.
        s.select_range(b(3));
        assert_eq!(s.selection.bands(), &[b(3)]);
        assert_eq!(s.selection.anchor(), Some(b(3)));

        // Anchor 3 (500 Hz) → 0 (8 kHz): 3, 2, 0 — not ids 0..=3.
        s.select_range(b(0));
        assert_eq!(s.selection.bands(), &[b(0), b(2), b(3)]);
        assert_eq!(s.active_band, Some(b(0)));
        assert_eq!(s.selection.anchor(), Some(b(3)), "anchor stays");

        // Re-span from the same anchor the other way: 4, 1, 3; replaces.
        s.select_range(b(4));
        assert_eq!(s.selection.bands(), &[b(1), b(3), b(4)]);

        // A stale anchor (band deleted) falls back to select_only.
        s.delete_bands(&[b(3)]);
        assert_eq!(s.selection.anchor(), None);
        s.select_range(b(2));
        assert_eq!(s.selection.bands(), &[b(2)]);
    }

    #[test]
    fn delete_removes_from_selection_hover_and_active() {
        let (mut s, _) = with_bands(&[100.0, 200.0, 300.0]);
        s.select_only(b(0));
        s.toggle_select(b(2));
        s.hover = Some(Hover::band(b(2)));
        s.delete_bands(&[b(2)]);
        assert_eq!(s.selection.bands(), &[b(0)]);
        assert_eq!(s.hover, None);
        assert_eq!(s.active_band, Some(b(0)));
    }

    #[test]
    fn apply_host_snapshot_keeps_valid_selection() {
        let (mut s, _) = with_bands(&[100.0, 200.0, 300.0]);
        let m = MockBackend::new(s.snapshot.clone());
        s.select_only(b(0));
        s.toggle_select(b(1));
        s.toggle_select(b(2));
        s.hover = Some(Hover::band(b(1)));

        // Automation deletes band 2 and moves band 1.
        let g0 = m.generation();
        m.host_set(
            ParamId::Band(b(1), BandParam::Used),
            ParamValue::Bool(false),
        );
        m.host_set(
            ParamId::Band(b(0), BandParam::Freq),
            ParamValue::Float(4000.0),
        );
        assert_eq!(m.generation(), g0 + 2);

        s.apply_host_snapshot(m.read_all());
        assert_eq!(s.selection.bands(), &[b(0), b(2)]);
        assert_eq!(s.active_band, Some(b(2)));
        assert_eq!(s.hover, None);
        assert_eq!(s.snapshot.band(b(0)).params.freq_hz, 4000.0);
        assert!(!s.undo.can_undo(), "host changes create no undo state");

        // The active band itself disappears: falls back to the first selected
        // band in display order.
        m.host_set(
            ParamId::Band(b(2), BandParam::Used),
            ParamValue::Bool(false),
        );
        s.apply_host_snapshot(m.read_all());
        assert_eq!(s.selection.bands(), &[b(0)]);
        assert_eq!(s.active_band, Some(b(0)));
    }

    #[test]
    fn default_view_is_full() {
        let v = EqState::default().view;
        assert!(v.is_full());
        assert_eq!((v.lo_hz(), v.hi_hz().round()), (10.0, 30_000.0));
    }

    // An edit, undo and redo replayed through the
    // backend restore the snapshots, each param bracketed.
    #[test]
    fn round_trip_through_backend() {
        use crate::model::apply::apply_changes_through;
        use crate::model::undo::UndoEntry;
        let mut s = EqState::default();
        let m = MockBackend::new(s.snapshot.clone());

        // Gesture: create a band.
        let before = s.snapshot.clone();
        let id = s.create_band(bell_at(250.0)).expect("slot");
        apply_snapshot_through(&m, &before, &s.snapshot);
        s.undo.push(UndoEntry::between(&before, &s.snapshot));
        let after = s.snapshot.clone();
        assert_eq!(m.read_all(), after);
        assert!(s.undo.can_undo() && !s.undo.can_redo());

        // Undo.
        let sent = s.step_back().expect("undo");
        apply_changes_through(&m, &sent);
        assert_eq!(s.snapshot, before);
        assert_eq!(m.read_all(), before);
        assert!(!s.snapshot.band(id).used);
        assert!(!s.undo.can_undo() && s.undo.can_redo());

        // Redo.
        let sent = s.step_forward().expect("redo");
        apply_changes_through(&m, &sent);
        assert_eq!(s.snapshot, after);
        assert_eq!(m.read_all(), after);
        assert!(s.undo.can_undo() && !s.undo.can_redo());

        m.assert_bracketed();
    }

    // `step_back` / `step_forward` walk the history and return what
    // changed; the selection keeps the bands that still exist (the host-snapshot rule).
    #[test]
    fn steps_keep_the_surviving_selection() {
        use crate::model::undo::UndoEntry;
        let (mut s, _) = with_bands(&[100.0, 200.0]);
        let two = s.snapshot.clone();
        s.select_only(b(0));
        s.toggle_select(b(1));
        // Gesture: delete B2.
        s.delete_bands(&[b(1)]);
        s.undo.push(UndoEntry::between(&two, &s.snapshot));
        let one = s.snapshot.clone();
        assert_eq!(s.selection.bands(), &[b(0)]);
        let [used, enabled] = [BandParam::Used, BandParam::Enabled].map(|p| ParamId::Band(b(1), p));
        let to = |on: bool| {
            vec![
                (used, ParamValue::Bool(on)),
                (enabled, ParamValue::Bool(on)),
            ]
        };

        assert_eq!(s.step_back(), Some(to(true)), "returns what it changed");
        assert_eq!(s.snapshot, two, "B2 is back with all its parameters");
        assert_eq!(
            s.selection.bands(),
            &[b(0)],
            "a restored band is not reselected"
        );
        assert_eq!(s.step_back(), None, "nothing more to undo");
        assert_eq!(s.snapshot, two);

        // Redo: B2 deleted again. Select it first: it leaves the selection and the active band.
        s.toggle_select(b(1));
        assert_eq!(s.active_band, Some(b(1)));
        assert_eq!(s.step_forward(), Some(to(false)));
        assert_eq!(s.snapshot, one);
        assert_eq!(s.selection.bands(), &[b(0)]);
        assert_eq!(s.active_band, Some(b(0)));
        assert_eq!(s.step_forward(), None, "nothing more to redo");
    }

    // The shared rule on four bands (B1 5 kHz, B2 100 Hz, B3 1 kHz, B4 8.2 kHz): the next
    // higher used number after the shown band, wrapping to the lowest, never the shown band or a
    // leaving band. {B3 shown, B1} leave → B4.
    #[test]
    fn next_band_after_wraps_to_the_lowest() {
        let (mut s, _) = with_bands(&[5000.0, 100.0, 1000.0, 8200.0]);
        assert_eq!(s.next_band_after(b(2), &[b(2), b(0)]), Some(b(3)), "B3+B1");
        assert_eq!(s.next_band_after(b(3), &[b(3)]), Some(b(0)), "wraps");
        assert_eq!(s.next_band_after(b(3), &[b(3), b(0)]), Some(b(1)));
        assert_eq!(
            s.next_band_after(b(1), &[]),
            Some(b(2)),
            "not the shown band"
        );
        s.delete_bands(&[b(0), b(1), b(3)]);
        assert_eq!(
            s.next_band_after(b(2), &[]),
            None,
            "only the shown band left"
        );
        assert_eq!(s.next_band_after(b(0), &[b(2)]), None, "nothing left");
    }

    // A Redo that makes several bands used again (no gesture creates several
    // yet) selects them all, in number order, the lowest shown, active and the anchor; the Undo
    // of that state selects nothing new.
    #[test]
    fn inferred_a_redo_creating_several_bands_selects_them_lowest_first() {
        use crate::model::undo::UndoEntry;
        let (mut s, _) = with_bands(&[100.0, 200.0]);
        let before = s.snapshot.clone();
        let made = [5000.0, 3000.0].map(|f| s.create_band(bell_at(f)).expect("slot"));
        s.undo.push(UndoEntry::between(&before, &s.snapshot));
        s.select_only(b(0));
        assert!(s.step_back().is_some());
        assert_eq!(s.selection.bands(), &[b(0)], "an Undo selects nothing new");
        assert!(s.step_forward().is_some());
        assert_eq!(made, [b(2), b(3)]);
        let sel = &s.selection;
        assert_eq!((sel.bands(), sel.clicked()), (&made[..], &made[..]));
        let lowest = Some(b(2));
        assert_eq!(
            (s.shown_band(), s.active_band, sel.anchor()),
            (lowest, lowest, lowest)
        );
    }

    /// A state with one Bell at 1 kHz, and the same state with the Gain-Q switch turned on.
    fn gain_q_off_and_on() -> (EqState, EqState) {
        let (off, _) = with_bands(&[1000.0]);
        let mut on = off.clone();
        on.gain_q = true;
        (off, on)
    }

    // Off in a new state (the gear unlit, a −40 px dot drag leaves Q at 1.000000).
    #[test]
    fn gain_q_is_off_in_a_new_state() {
        assert!(!EqState::default().gain_q);
        let (s, _) = with_bands(&[1000.0]);
        assert!(!s.gain_q);
        assert!(!EqState::new(s.snapshot.clone()).gain_q);
    }

    // In no snapshot and no undo state. The toggle
    // leaves the snapshot and the history as they were, `UndoEntry::between` across it is empty,
    // and the UI's write through the backend logs no begin / set / end. An Undo, a Redo and a
    // host snapshot (HostChanged) leave the switch as it is (the gear click changes no host
    // parameter and not the saved state; an Undo restores the gain only).
    #[test]
    fn gain_q_is_in_no_snapshot_and_no_undo_state() {
        use crate::model::undo::UndoEntry;
        let (off, mut on) = gain_q_off_and_on();
        assert_eq!((&on.snapshot, &on.undo), (&off.snapshot, &off.undo));
        let entry = UndoEntry::between(&off.snapshot, &on.snapshot);
        assert_eq!(entry, UndoEntry::default(), "no change and no switch");
        let m = MockBackend::new(off.snapshot.clone());
        m.set_gain_q(on.gain_q);
        assert_eq!(m.calls(), [], "a host sees nothing");
        assert!(m.gain_q() && !on.undo.can_undo() && !on.undo.can_redo());

        let before = on.snapshot.clone();
        let id = on.create_band(bell_at(250.0)).expect("slot");
        on.undo.push(UndoEntry::between(&before, &on.snapshot));
        on.gain_q = false;
        assert!(on.step_back().is_some());
        assert!(
            !on.snapshot.band(id).used && !on.gain_q,
            "Undo leaves it off"
        );
        on.gain_q = true;
        assert!(on.step_forward().is_some());
        assert!(on.snapshot.band(id).used && on.gain_q, "Redo leaves it on");
        on.apply_host_snapshot(EqSnapshot::default());
        assert!(on.gain_q, "a host snapshot leaves it on");
    }

    // In no preset. The preset of the state, and its file's text,
    // are the same with the switch on and off, the text names no Gain-Q key, and loading a preset
    // leaves the switch as it was.
    #[test]
    fn gain_q_is_in_no_preset() {
        use crate::preset::{Preset, file};
        let (off, mut on) = gain_q_off_and_on();
        let preset = Preset::of(&on.snapshot);
        assert_eq!(preset, Preset::of(&off.snapshot));
        let text = file::write(&preset);
        assert_eq!(text, file::write(&Preset::of(&off.snapshot)));
        assert!(!text.contains("gain_q"), "{text}");
        Preset::of(&EqSnapshot::default()).apply(&mut on.snapshot);
        assert!(!on.is_used(b(0)) && on.gain_q, "a load leaves it on");
    }

    // In no A/B slot. The slot the state would store is the same
    // with the switch on and off; Copy stores the same pair; a switch, its Undo and its Redo leave
    // the switch on (one setting for the instance, not per slot).
    #[test]
    fn gain_q_is_in_no_ab_slot() {
        let (mut off, mut on) = gain_q_off_and_on();
        assert_eq!(
            AbSlots::slot_of(&on.snapshot),
            AbSlots::slot_of(&off.snapshot)
        );
        on.copy_slot();
        off.copy_slot();
        assert_eq!(on.ab, off.ab, "Copy stores the same slot");
        let _sent = on.switch_slot();
        assert!(on.gain_q, "a switch leaves it on");
        assert!(
            on.step_back().is_some() && on.gain_q,
            "the switch's Undo leaves it on"
        );
        assert!(
            on.step_forward().is_some() && on.gain_q,
            "its Redo leaves it on"
        );
    }
}
