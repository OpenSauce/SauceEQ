//! Scene `box-field-open`: `BELL1`'s box with its gain field open, rendered through the app at
//! the product's default window. The band hovered and its gain value double-clicked
//! ([`Step::BoxEntry`]): the gain's typed field (the box kind, 68 × 17 at box w − 70, 1) over
//! the gain value, its whole text "+6.00 dB" selected; the box held at full strength by the open
//! field. No pointer.

use super::{PRODUCT_SIZE, Scene, SceneState, Step, band_id, bell1_snapshot};
use crate::param_display::layout::Field;
use crate::regions::Regions;

/// Scene id (directory under `sauceeq-ui/scenes/`).
pub const ID: &str = "box-field-open";

/// The scene definition.
#[must_use]
pub fn box_field_open() -> Scene {
    let state = SceneState {
        snapshot: bell1_snapshot(),
        steps: vec![Step::BoxEntry(band_id(0), Field::Gain)],
        ..SceneState::default()
    };
    Scene {
        id: ID,
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::entry_logic::FieldId;

    /// The scene's app has the gain field of band 1 open on its box, on the box's opening text,
    /// and the box shown on band 1 at full strength.
    #[test]
    fn the_scene_opens_the_gain_field_on_the_box() {
        let app = box_field_open().app();
        let open = app.entry().expect("a field is open");
        assert_eq!(open.place(), crate::entry::Place::Box);
        assert_eq!(open.band(), band_id(0));
        assert_eq!(open.session().field(), FieldId::Gain);
        assert_eq!(open.session().text(), "+6.00 dB");
        let shown = app.param_display().expect("the box is shown");
        assert_eq!((shown.band, shown.alpha), (band_id(0), 1.0));
    }
}
