//! The ghost under global Bypass on the product layout (`Regions::PRODUCT`): under global
//! Bypass the ghost node follows the summed curve as drawn, flat on the 0 dB row.

use sauceeq_dsp::band::{BandParams, Shape};

use super::{InputEvent, Interaction, Modifiers, Target, apply, handle, hit, hover};
use crate::backend::{DisplayRange, MockBackend};
use crate::graph::draw::Bands;
use crate::graph::draw::preview::Look;
use crate::graph::geometry::{Point, product_layout};
use crate::model::EqState;

/// BELL1 (Bell 1 kHz +6 dB Q 1, unselected) on the product
/// layout, the pointer on the 0 dB row at 1 kHz and at 550 Hz (x 580 in the reference). Bypass
/// off: the background's creation curve, no ghost. Bypass on: the ghost centred on the pointer, on that row (± 0.5 px),
/// and the press is the summed curve's (INFERRED: what a press there does is unmeasured).
#[test]
fn ghost_on_the_flat_row_under_bypass_product() {
    let layout = product_layout(DisplayRange::Db12);
    for hz in [1000.0, 550.0] {
        let mut eq = EqState::default();
        let mut bell = BandParams::default_for(Shape::Bell);
        bell.gain_db = 6.0;
        eq.create_band(bell);
        let (mut m, backend) = (Interaction::default(), MockBackend::default());
        let p = Point::new(layout.x_of_freq(hz), layout.y_of_db(0.0));
        let mut look_at = |eq: &mut EqState| {
            let (pos, mods) = (p, Modifiers::default());
            for event in [InputEvent::Leave, InputEvent::Move { pos, mods, t_ms: 0 }] {
                let actions = handle(&mut m, eq, &layout, event);
                apply(&actions, eq, &backend);
            }
            let bands = Bands::new(&eq.snapshot, &eq.selection);
            hover::look_on(&bands, &layout, eq.hover, eq.snapshot.output.bypass)
        };
        assert!(
            matches!(look_at(&mut eq), Some(Look::Curve { dashed: false, .. })),
            "{hz} Hz unbypassed"
        );
        eq.snapshot.output.bypass = true;
        let Some(Look::Ghost { centre, .. }) = look_at(&mut eq) else {
            panic!("{hz} Hz bypassed: a ghost node");
        };
        assert!(
            (centre.x - p.x).abs() <= 0.5,
            "{hz} Hz: {centre:?} at {p:?}"
        );
        assert!(
            (centre.y - p.y).abs() <= 0.5,
            "{hz} Hz: {centre:?} at {p:?}"
        );
        let pressed = hit::press_target(&eq, &layout, p, 1);
        assert_eq!(pressed, Target::CompositeCurve, "{hz} Hz press");
    }
}
