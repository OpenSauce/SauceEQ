//! The frequency labels give way to the readout on the product
//! layout: the ramp's whole-px advances, its numbers at d₀, (d₀ + 97) / 2 and 97 (the clause's
//! example `500` beside `991.2 Hz`), the drawn labels beside the readout, and the `scales` cache's
//! condition (rule C). Expected values are the clause's literals (d₀ 43 at the readout pad 5,
//! the readout centred 1.25 px left of the pointer — part c), never `LABEL_CLEAR_PX` /
//! `LABEL_RAMP_REACH_PX`.

use iced::Size;

use super::*;
use crate::graph::layout::{DisplayRange, FreqView};
use crate::regions::Regions;

/// The product layout at the reference window.
fn product() -> Layout {
    crate::theme::load_fonts();
    Layout::new(
        Size::new(1187.0, 712.0),
        &Regions::PRODUCT,
        DisplayRange::Db12,
        FreqView::full(),
    )
}

/// Whole-px advances, the boards' widths — `991.2 Hz` and `11.94 Hz` 49,
/// `30429 Hz` 53 in the readout's type; `500` 21, `1k` 13, `10k` 20, `20` 14 in the labels'.
#[test]
fn readout_whole_px_advances() {
    let layout = product();
    let t = &layout.regions().text;
    for (text, want) in [("991.2 Hz", 49.0), ("11.94 Hz", 49.0), ("30429 Hz", 53.0)] {
        assert_eq!(
            whole_px_advance(text, t.readout_face, t.readout_px),
            want,
            "{text}"
        );
    }
    for (text, want) in [("500", 21.0), ("1k", 13.0), ("10k", 20.0), ("20", 14.0)] {
        assert_eq!(
            whole_px_advance(text, t.label_face, t.label_px),
            want,
            "{text}"
        );
    }
}

/// The readout ramp, at d₀, (d₀ + 97) / 2 and 97: `500` beside `991.2 Hz` (pointer x 663, the
/// readout centred 1.25 px left of it on 661.75). With the readout pad 5 (part c):
/// d₀ = 24.5 + 5 + 3 + 10.5 = 43 — opacity 0 at 43, 0.5 at 70, 1 at 97 (the clause's example);
/// 1 / 54 at 44; hidden nearer than d₀.
#[test]
fn readout_ramp() {
    let built = product();
    let (layout, d0, c) = (&built, 43.0_f32, 661.75_f32);
    assert_eq!(text(layout, 663.0).as_deref(), Some("991.2 Hz"));
    let ramp = LabelRamp::of(layout, Some(663.0)).expect("a ramp on the product");
    assert_eq!(ramp.centre, c);
    let at = |d: f32| ramp.alpha(layout, "500", c - d);
    let mid = (d0 + 97.0) / 2.0;
    assert_eq!(mid, 70.0);
    assert_eq!(at(d0), 0.0, "d₀ {d0}");
    assert!((at(mid) - 0.5).abs() < 1e-6, "{mid}: {}", at(mid));
    assert_eq!(at(97.0), 1.0);
    assert_eq!(at(120.0), 1.0);
    assert_eq!(at(d0 - 10.0), 0.0, "hidden nearer than d₀");
    // The other side of the readout alike.
    assert!((ramp.alpha(layout, "500", c + mid) - 0.5).abs() < 1e-6);
    assert!((ramp.alpha(&built, "500", c - 44.0) - 1.0 / 54.0).abs() < 1e-6);
    // No readout, no ramp.
    assert_eq!(LabelRamp::of(&built, None), None);
    assert_eq!(LabelRamp::of(&built, Some(20.0)), None, "x 20: none shows");
}

/// The ramp in the drawn labels (`scales::freq_labels`): with the pointer at x 663 (`991.2 Hz`
/// on 661.75) `1k` (664.4) is not drawn, nor its plate, and every other label is at full; at x 620
/// (a `xxx.x Hz` text, 49 whole px, on 618.75) `1k` fades at (d − 39) / 58 and `500` at
/// (d − 43) / 54, each keeping its full plate; the plate is the text's own (no label widens
/// it): its whole-px advance 49 + 2 × 5 = 59, from 632.25 (unsnapped).
#[test]
fn labels_give_way_to_the_readout() {
    let layout = product();
    let at = |x: f64, label: &str| scales::freq_labels(&layout, Some(x)).find(|p| p.text == label);
    assert_eq!(at(663.0, "1k"), None, "hidden beside 991.2 Hz");
    let shown: Vec<_> = scales::freq_labels(&layout, Some(663.0)).collect();
    assert_eq!(shown.len(), 9);
    let x = |hz: f64| layout.x_of_freq(hz) as f32;
    // `500` lies just inside the reach (d < 97): (d − 43) / 54; the rest at full.
    for p in &shown {
        assert!(p.plate.rect.width > 0.0, "{}: on its plate", p.text);
        let want = if p.text == "500" {
            (661.75 - x(500.0) - 43.0) / 54.0
        } else {
            1.0
        };
        assert!((p.alpha - want).abs() < 1e-5, "{}: {}", p.text, p.alpha);
    }

    for (label, hz, d0, span) in [("1k", 1000.0, 39.0, 58.0), ("500", 500.0, 43.0, 54.0)] {
        let p = at(620.0, label).expect(label);
        let d = (x(hz) - 618.75).abs();
        assert!(d > d0 && d < 97.0, "{label}: {d}");
        assert!(
            (p.alpha - (d - d0) / span).abs() < 1e-5,
            "{label}: {} at {d}",
            p.alpha
        );
        let full = scales::freq_labels(&layout, None)
            .find(|q| q.text == label)
            .expect(label);
        assert_eq!(p.plate, full.plate, "{label}: the plate at full");
    }

    let (content, centre, backing) = place(&layout, 663.0).expect("shown");
    assert_eq!(content, "991.2 Hz");
    assert_eq!((centre, backing.x, backing.width), (661.75, 632.25, 59.0));
}

/// Rule C for part b: the `scales` cache clears under the readout's condition, narrowed to the
/// moves that change a label (`ramp_key`, `Layers::sync_ramp`): the key is the pointer x while
/// its readout reaches a label (x 663: `1k`), `None` with no readout or off its columns (the
/// reference layout's labels ramp too); the cache clears when
/// the key changes and only then.
#[test]
fn scales_clear_with_the_ramp() {
    let layout = product();
    assert_eq!(ramp_key(&layout, Some(663.0)), Some(663.0));
    assert_eq!(ramp_key(&layout, None), None);
    assert_eq!(
        ramp_key(&layout, Some(20.0)),
        None,
        "off the readout's columns"
    );
    let layers = crate::graph::Layers::default();
    let steps = [
        (None, false),
        (Some(663.0), true),
        (Some(663.0), false),
        (Some(663.4), true),
        (None, true),
        (None, false),
    ];
    for (key, cleared) in steps {
        assert_eq!(layers.sync_ramp(key), cleared, "{key:?}");
    }
}
