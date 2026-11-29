//! Selection by dot clicks, and by clicks in a band's coloured area, which
//! select the same way. Ctrl and Shift act on the click (release
//! before the drag threshold, [`past_threshold`](super::drag::past_threshold)), so a modified press
//! can still become a drag; one from an area does nothing (INFERRED, spec rule 4).

use sauceeq_dsp::band::BandId;

use super::{Action, Modifiers};
use crate::model::EqState;

/// The press: an unselected dot is selected exclusively at once (a drag then moves it alone);
/// a selected dot keeps the selection (a drag moves them all).
#[must_use]
pub fn on_press(eq: &EqState, band: BandId, mods: Modifiers) -> Vec<Action> {
    if mods.ctrl || mods.shift || eq.selection.contains(band) {
        Vec::new()
    } else {
        vec![Action::SelectOnly(band)]
    }
}

/// The click: Ctrl toggles the dot (VERIFIED), Shift selects the range in
/// frequency order from the anchor (INFERRED), a plain click leaves the dot the only
/// selected band.
#[must_use]
pub fn on_click(eq: &EqState, band: BandId, mods: Modifiers) -> Vec<Action> {
    if mods.ctrl {
        vec![Action::ToggleSelect(band)]
    } else if mods.shift {
        vec![Action::SelectRange(band)]
    } else if eq.selection.bands() != [band] {
        vec![Action::SelectOnly(band)]
    } else {
        Vec::new()
    }
}
