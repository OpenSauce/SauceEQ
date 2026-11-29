//! The bypass dimming through the whole app with real iced events:
//! a click on the bottom strip's Bypass icon dims the display in the next frame, the next
//! click brings it back; a host change of `bypass` (automation, the host's own bypass) does the
//! same once the app reads the new snapshot; while bypassed a dot drag still moves the band. The
//! bands are SET5's at 12 dB (B2 Bell 120 Hz +3 dB, node centre (366, 221)), nothing selected.

use super::{Px, Rig, body_pixel, rgb};
use crate::app::Message;
use crate::backend::{DisplayRange, OutputParam, ParamId, ParamValue};
use crate::bar::layout::{BarButton, Content, ITEMS, Icon, button_at};
use crate::graph::display_of;
use crate::scenes::{REFERENCE_SIZE, set5_snapshot};
use crate::theme;

/// The Bypass icon's centre (`bar::layout::ITEMS`), checked to be the Bypass button.
fn bypass_icon() -> (f32, f32) {
    let item = ITEMS
        .iter()
        .find(|i| i.content == Content::Icon(Icon::Bypass))
        .expect("the Bypass icon");
    let c = item.rect(REFERENCE_SIZE).center();
    let product = &crate::regions::Regions::PRODUCT;
    assert_eq!(
        button_at(product, REFERENCE_SIZE, c),
        Some(BarButton::Bypass)
    );
    (c.x, c.y)
}

/// Whether the display the app's state gives the next view is bypassed (`graph::view`).
fn bypassed(rig: &Rig) -> bool {
    display_of(rig.app.state()).bypassed
}

/// Rec. 601 luma of pixel `p`.
fn luma(img: &[u8], p: Px) -> f64 {
    let [r, g, b] = rgb(img, p).map(f64::from);
    0.299 * r + 0.587 * g + 0.114 * b
}

/// B2's dot's body pixel nearest the centre `c` in `plain`, a frame without the dimming (slice
/// F-b3: [`body_pixel`] for B2's palette colour).
fn b2_body(rig: &Rig, plain: &[u8], c: Px) -> Px {
    let b2 = rig.app.state().used_bands()[1];
    let colour = theme::palette().band_colour(b2.index());
    body_pixel(plain, c, colour).expect("B2's dot in the frame without the dimming")
}

/// The function probes: B2's dot's body pixel nearest its centre in
/// `plain`, a frame with Bypass off (F-b3; the centre is (366, 221) at the
/// reference), on `rig`'s layout.
fn probes(rig: &Rig, plain: &[u8]) -> [Px; 1] {
    let b2 = rig.app.state().used_bands()[1];
    let centre = rig.centre(&rig.app.state().snapshot.band(b2).params);
    [b2_body(rig, plain, centre)]
}

/// Global bypass through the app: pointer on Bypass (frame A); a click → the next view's display is
/// bypassed and B2's dot (at its body pixel nearest its centre in frame A, F-b3)
/// is darker; a second click → not bypassed, the frame
/// is A again, bit for bit (no fade). The host sets `bypass` → nothing until the app reads the
/// snapshot (`HostChanged`), then the same dimmed frame as the click's; the host clears it → A.
/// The 1 kHz grid line (b1-10) is look.
#[test]
fn bypass_clicks_and_host_changes_dim_the_display_through_the_app() {
    let mut rig = Rig::product_with(set5_snapshot(DisplayRange::Db12));
    let (x, y) = bypass_icon();
    rig.move_to(x, y);
    let before = rig.frame();
    assert!(!bypassed(&rig));

    rig.press();
    rig.release();
    assert!(
        rig.mock.snapshot().output.bypass,
        "the click bypassed the plug-in"
    );
    assert!(bypassed(&rig), "one click: the display is bypassed");
    let on = rig.frame();
    for p in probes(&rig, &before) {
        let (a, b) = (luma(&on, p), luma(&before, p));
        assert!(a < b - 2.0, "{p:?}: luma {a:.1} bypassed, {b:.1} before");
    }

    rig.press();
    rig.release();
    assert!(!bypassed(&rig), "the second click");
    assert!(rig.frame() == before, "off: frame A again, bit for bit");

    let id = ParamId::Output(OutputParam::Bypass);
    assert!(rig.mock.host_set(id, ParamValue::Bool(true)));
    assert!(!bypassed(&rig), "until the next snapshot");
    rig.app.update(Message::HostChanged);
    assert!(bypassed(&rig), "the host's bypass");
    assert!(rig.frame() == on, "drawn as the click's");

    assert!(rig.mock.host_set(id, ParamValue::Bool(false)));
    rig.app.update(Message::HostChanged);
    assert!(!bypassed(&rig), "the host's bypass off");
    assert!(rig.frame() == before, "frame A again");
    rig.mock.assert_bracketed();
}

/// The display stays usable while bypassed — a 37 px drag up on B2's dot raises its gain
/// by 2.0 dB (`double_click_drag_and_wheel_through_the_app`'s rate at the default range), the
/// display stays bypassed and the moved dot is drawn under the dimming: darker than the same
/// state not bypassed, at its body pixel nearest its centre in the frame without the dimming
/// (F-b3), the direction only — by how much is
/// [`bypass_dims_a_dragged_dot_by_more_than_20_levels_through_the_app`].
#[test]
fn a_dot_drag_moves_the_band_while_bypassed() {
    let mut rig = Rig::product_with(set5_snapshot(DisplayRange::Db12));
    let (x, y) = bypass_icon();
    rig.move_to(x, y);
    rig.press();
    rig.release();
    assert!(bypassed(&rig));
    let b2 = rig.app.state().used_bands()[1];
    let band = rig.app.state().snapshot.band(b2).params;
    let at = rig.centre(&band);
    let (x, y) = (at.0 as f32, at.1 as f32);
    rig.move_to(x, y);
    rig.press();
    for dy in [12.0, 25.0, 37.0] {
        rig.move_to(x, y - dy);
    }
    rig.release();
    let moved = rig.app.state().snapshot.band(b2).params;
    let rise = moved.gain_db - band.gain_db;
    assert!((rise - 2.0).abs() < 1e-9, "drag: gain +{rise} dB");
    assert_eq!(moved.freq_hz, band.freq_hz, "a vertical drag");
    assert!(bypassed(&rig), "still bypassed");
    rig.mock.assert_bracketed();
    let to = rig.centre(&moved);
    assert_eq!(to, (at.0, at.1 - 37));
    let dimmed = rig.frame();
    let id = ParamId::Output(OutputParam::Bypass);
    assert!(rig.mock.host_set(id, ParamValue::Bool(false)));
    rig.app.update(Message::HostChanged);
    let plain = rig.frame();
    let p = b2_body(&rig, &plain, to);
    let (a, b) = (luma(&dimmed, p), luma(&plain, p));
    assert!(
        a < b - 2.0,
        "{p:?}: the moved dot, {a:.1} bypassed, {b:.1} not"
    );
}

/// Today's dimming of a dragged dot under Bypass (L-a5; no row id): with
/// [`a_dot_drag_moves_the_band_while_bypassed`]'s setup, word for word, the moved dot
/// is more than 20 levels of luma darker than the same state not bypassed, at the same sampled
/// pixel (its body pixel nearest its centre in the frame without the dimming).
#[test]
fn bypass_dims_a_dragged_dot_by_more_than_20_levels_through_the_app() {
    let mut rig = Rig::product_with(set5_snapshot(DisplayRange::Db12));
    let (x, y) = bypass_icon();
    rig.move_to(x, y);
    rig.press();
    rig.release();
    assert!(bypassed(&rig));
    let b2 = rig.app.state().used_bands()[1];
    let band = rig.app.state().snapshot.band(b2).params;
    let at = rig.centre(&band);
    let (x, y) = (at.0 as f32, at.1 as f32);
    rig.move_to(x, y);
    rig.press();
    for dy in [12.0, 25.0, 37.0] {
        rig.move_to(x, y - dy);
    }
    rig.release();
    let moved = rig.app.state().snapshot.band(b2).params;
    let rise = moved.gain_db - band.gain_db;
    assert!((rise - 2.0).abs() < 1e-9, "drag: gain +{rise} dB");
    assert_eq!(moved.freq_hz, band.freq_hz, "a vertical drag");
    assert!(bypassed(&rig), "still bypassed");
    rig.mock.assert_bracketed();
    let to = rig.centre(&moved);
    assert_eq!(to, (at.0, at.1 - 37));
    let dimmed = rig.frame();
    let id = ParamId::Output(OutputParam::Bypass);
    assert!(rig.mock.host_set(id, ParamValue::Bool(false)));
    rig.app.update(Message::HostChanged);
    let plain = rig.frame();
    let p = b2_body(&rig, &plain, to);
    let (a, b) = (luma(&dimmed, p), luma(&plain, p));
    assert!(
        a < b - 20.0,
        "{p:?}: the moved dot, {a:.1} bypassed, {b:.1} not"
    );
}
