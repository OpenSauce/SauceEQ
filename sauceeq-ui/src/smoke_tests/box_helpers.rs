//! The box's smoke helpers read the box's locator (the box slice's part a, "The box's
//! geometry" point 2): [`param_box`] and [`box_cell`] take the box from
//! `param_display::geometry`, and on part a's merge they return today's values. This file keeps
//! today's bodies (main `add1b5d3`, the part's base) as `todays_*` and pins the equality at BELL1
//! (its box above), a lone 1 kHz Low Cut (the slope row and ⇕) and `paramdisplay-below`'s B3 (its
//! box below its node), on the reference rig.

use sauceeq_dsp::band::BandId;

use super::*;
use crate::param_display::Model;

/// The box model the helpers place for `band` on `rig` (revision 3, Known
/// 15): built from the band and the rig — its snapshot's piano setting and chosen range, its
/// frequency view and its layout — never from the box the app shows, so the helpers answer with
/// no box shown (after a fade, for a moved box). Its band is the used band holding `band`'s
/// values (band 1 if none does) and its solo off: the box's place reads neither.
pub(crate) fn box_model(rig: &Rig, band: &BandParams) -> Model {
    let state = rig.app.state();
    let snapshot = &state.snapshot;
    let used = state.used_bands();
    let id = used.into_iter().find(|&b| snapshot.band(b).params == *band);
    Model {
        band: id.unwrap_or(BandId::new(0).expect("band 1")),
        params: *band,
        solo: false,
        alpha: 1.0,
        piano: snapshot.piano,
        range: snapshot.display_range,
        view: state.view,
        regions: rig.app.regions(),
    }
}
