//! Rule C's caches on the product layout (pixel-free; the layout guard's
//! R2 keeps such a test in a `*product_tests.rs` file).

use sauceeq_dsp::band::{BandParams, Shape};

use super::MarkLayers;
use crate::backend::{BandSlot, DisplayRange, EqSnapshot};
use crate::graph::{Display, Layers, draw, geometry};
use crate::model::Selection;

/// The plot's caches on the product: a one-column pointer move,
/// 664.5 → 665.5, with the readout over `1k` changes the frequency labels' ramp key
/// (`draw::readout::ramp_key`), so `Layers::sync_ramp` clears the band canvas's `scales` and
/// `MarkLayers::sync_ramp` canvas 3's knock-outs; the same key again clears neither.
#[test]
fn plot_caches_on_the_product() {
    let product = geometry::product_layout(DisplayRange::Db12);
    let keys = [664.5, 665.5].map(|x| draw::readout::ramp_key(&product, Some(x)));
    assert!(keys[0].is_some() && keys[0] != keys[1], "{keys:?}");
    let (band, marks) = (Layers::default(), MarkLayers::default());
    assert!(band.sync_ramp(keys[0]) && marks.sync_ramp(keys[0]));
    assert!(band.sync_ramp(keys[1]), "the scales clear with the ramp");
    assert!(marks.sync_ramp(keys[1]), "the knock-outs clear with it");
    assert!(!band.sync_ramp(keys[1]) && !marks.sync_ramp(keys[1]));
}

/// The display of one Bell at `freq_hz`, `gain_db` on `range`.
fn bell(range: DisplayRange, freq_hz: f64, gain_db: f64) -> Display {
    let mut snapshot = EqSnapshot {
        display_range: range,
        ..EqSnapshot::default()
    };
    snapshot.bands[0] = BandSlot {
        used: true,
        params: BandParams {
            freq_hz,
            gain_db,
            ..BandParams::default_for(Shape::Bell)
        },
        solo: false,
    };
    Display {
        range,
        bands: draw::Bands::new(&snapshot, &Selection::default()),
        ..Display::default()
    }
}

/// The cost rule: the knock-outs' plates are placed — every scale label's text
/// shaped — once per label condition, not on every refill. A dot dragged over the plot's middle,
/// far from every label, clears the knock-outs on each step (`overlay`) and places no plate; a
/// new range, then a ramp key (the readout over `1k`), places them again.
#[test]
fn knockout_plates_placed_once() {
    let range = DisplayRange::Db12;
    let product = geometry::product_layout(range);
    let marks = MarkLayers::default();
    let _ = marks.sync(&bell(range, 1000.0, 0.0));
    let n = marks.plates(&product, None, None).len();
    assert!(n >= 20, "{n} plates");
    assert_eq!(marks.plate_fills.get(), 1);
    for (freq_hz, gain_db) in [(1100.0, 1.0), (1200.0, 2.0), (1300.0, 3.0)] {
        assert!(marks.sync(&bell(range, freq_hz, gain_db)).overlay);
        let _ = marks.sync_ramp(None);
        assert_eq!(marks.plates(&product, None, None).len(), n);
    }
    assert_eq!(
        marks.plate_fills.get(),
        1,
        "a drag far from every label shapes no text"
    );
    let _ = marks.plates(&geometry::product_layout(DisplayRange::Db30), None, None);
    assert_eq!(marks.plate_fills.get(), 2, "a new range places them again");
    let key = draw::readout::ramp_key(&product, Some(664.5));
    assert!(key.is_some());
    let _ = marks.plates(&product, Some(664.5), key);
    assert_eq!(
        marks.plate_fills.get(),
        3,
        "a new ramp key places them again"
    );
}
