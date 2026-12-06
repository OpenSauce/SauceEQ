//! Scene `box-picker-open`: `BELL1`'s box with its shape picker open, rendered through the app at
//! the product's default window. The band hovered and its shape button clicked
//! ([`Step::BoxPicker`]): the picker above the box (the box above its node, its top row ≥ 79),
//! the Bell cell engaged, the shape button engaged; the pointer on the Band Pass cell (cell 6),
//! which takes the hover tint.

use super::{PRODUCT_SIZE, Scene, SceneState, Step, band_id, bell1_snapshot};
use crate::graph::layout::FreqView;
use crate::param_display::{self, Model, picker};
use crate::regions::Regions;

/// Scene id (directory under `sauceeq-ui/scenes/`).
pub const ID: &str = "box-picker-open";

/// The cell the pointer rests on: Band Pass.
const POINTED: usize = 6;

/// The scene definition.
#[must_use]
pub fn box_picker_open() -> Scene {
    let snapshot = bell1_snapshot();
    let band = band_id(0);
    let regions = &Regions::PRODUCT;
    let shown = Model {
        band,
        params: snapshot.bands[0].params,
        solo: false,
        alpha: 1.0,
        piano: snapshot.piano,
        range: snapshot.display_range,
        view: FreqView::full(),
        regions,
    };
    let from = param_display::picker_from(regions, Some(&shown), PRODUCT_SIZE, band)
        .expect("BELL1's box has a shape button");
    let cursor = picker::cell(from.rect.position(), POINTED).center();
    let state = SceneState {
        cursor: Some(cursor),
        snapshot,
        steps: vec![Step::BoxPicker(band)],
        ..SceneState::default()
    };
    Scene {
        id: ID,
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions,
    }
}
