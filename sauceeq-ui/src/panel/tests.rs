//! Panel dims, model, knob gestures and event routing (pure; the iced wiring is in
//! `smoke_tests.rs`).

use iced::mouse::{self, Button};
use sauceeq_dsp::band::{BandParams, Shape, Slope};

use super::widget::{ButtonEvent, Buttons, Route};
use super::*;

/// GAIN by shape, Even Tilt's Q, Q at 0 / 6 dB/oct and Brickwall and on a cut below 6,
/// Even Tilt's slope text,
/// the gear lit for Bell only, every Low Cut slope dimmed.
#[test]
fn dims_by_shape_and_slope() {
    use Shape::*;
    let db = Slope::DbPerOct;
    let cases = [
        (Bell, db(12.0), false, false),
        (LowShelf, db(12.0), false, false),
        (HighShelf, db(12.0), false, false),
        (TiltShelf, db(12.0), false, false),
        (LowCut, db(12.0), true, false),
        (HighCut, db(12.0), true, false),
        (Notch, db(12.0), true, false),
        (BandPass, db(12.0), true, false),
        (AllPass, db(12.0), true, false),
        (FlatTilt, db(12.0), false, true),
        (LowCut, db(6.0), true, true),
        (LowCut, db(0.0), true, true),
        (LowCut, Slope::Brickwall, true, true),
        (LowCut, db(96.0), true, false),
        (LowShelf, db(6.0), false, true),
        // In-between slopes: a cut below 6 dB/oct runs the ladder (no Q); Band Pass keeps its Q
        // there; above 6 Q is live.
        (LowCut, db(3.0), true, true),
        (HighCut, db(4.5), true, true),
        (BandPass, db(3.0), true, false),
        (BandPass, db(6.0), true, false),
        (LowCut, db(7.5), true, false),
        (LowShelf, db(7.5), false, false),
    ];
    for (shape, slope, gain, q) in cases {
        let p = BandParams {
            slope,
            ..BandParams::default_for(shape)
        };
        let d = Dims::of(&p);
        assert_eq!((d.gain, d.q), (gain, q), "{shape:?} {slope:?}");
        assert_eq!(d.slope, shape == FlatTilt, "{shape:?}");
        assert_eq!(d.gear, shape != Bell, "{shape:?} {slope:?}");
        assert!(!d.bypassed);
    }
    let off = BandParams {
        enabled: false,
        ..BandParams::default()
    };
    assert!(Dims::of(&off).bypassed && !Dims::of(&off).gear);
}

#[test]
fn routing_takes_what_lands_on_the_panel_and_lets_a_display_drag_through() {
    let press = mouse::Event::ButtonPressed(Button::Left);
    let release = mouse::Event::ButtonReleased(Button::Left);
    let position = iced::Point::ORIGIN;
    let moved = mouse::Event::CursorMoved { position };
    let delta = mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 };
    let wheel = mouse::Event::WheelScrolled { delta };
    let r = |knobs, capture| Route { knobs, capture };
    let mut b = Buttons::default();
    // Inside: the wheel, a press and its release (wherever it lands) are taken; a move with no
    // button held reaches the knobs and goes on to the display (the panel's
    // `mouse_interaction` takes the cursor from the display instead).
    assert_eq!(b.route(&moved, true), r(true, false));
    assert_eq!(b.route(&wheel, true), r(true, true));
    assert_eq!(b.route(&press, true), r(true, true));
    assert_eq!(
        b.route(&moved, false),
        r(true, true),
        "a knob drag leaving the panel"
    );
    // rev 2 item 1: a wheel during a held panel press goes nowhere, inside or out.
    assert_eq!(b.route(&wheel, false), r(false, true));
    assert_eq!(b.route(&wheel, true), r(false, true));
    // rev 2 item 4: leaving the window keeps the knob turn until its release.
    let (left, entered) = (mouse::Event::CursorLeft, mouse::Event::CursorEntered);
    assert_eq!(b.route(&left, false), r(true, false));
    assert_eq!(b.route(&entered, false), r(true, false));
    assert_eq!(b.route(&moved, false), r(true, true), "the turn goes on");
    assert_eq!(b.route(&release, false), r(true, true));
    // Outside nothing is taken; a display press keeps the panel transparent until released.
    assert_eq!(b.route(&moved, false), r(false, false));
    assert_eq!(b.route(&wheel, false), r(false, false));
    assert_eq!(b.route(&press, false), r(false, false));
    assert_eq!(
        b.route(&moved, true),
        r(false, false),
        "a node drag over the panel"
    );
    assert_eq!(b.route(&release, true), r(true, false));
    assert_eq!(b.route(&moved, true), r(true, false));
    // A left display press goes on through the window edge (the
    // display keeps a dot drag there); a Right one ends there, as the display's does.
    assert_eq!(b.route(&press, false), r(false, false));
    assert_eq!(b.route(&left, false), r(true, false));
    assert_eq!(
        b.route(&moved, true),
        r(false, false),
        "back over the panel"
    );
    assert_eq!(b.route(&release, true), r(true, false));
    let right = mouse::Event::ButtonPressed(Button::Right);
    assert_eq!(b.route(&right, false), r(false, false));
    assert_eq!(b.route(&left, false), r(true, false));
    assert_eq!(b.route(&moved, true), r(true, false));
    // A press whose release was lost is replaced by the next press of that button.
    assert_eq!(b.route(&press, true), r(true, true));
    assert_eq!(b.route(&press, false), r(false, false));
    assert_eq!(
        b.route(&moved, false),
        r(false, false),
        "the display's press now"
    );
}

/// ⏻ reports
/// its press; its release on ⏻ is its click (the gesture's end); a release anywhere else, the
/// pointer leaving the window or a new left press elsewhere is its cancel. Off and back before
/// the release still clicks (› dragged off and back steps). ‹ › ✕ keep acting on the
/// release only (UNVERIFIED, unchanged).
#[test]
fn bypass_press_release_and_cancel_routing() {
    use ButtonEvent::{Cancel, Click, Press};
    use PanelButton::{Bypass, Delete, Slope};
    use mouse::Event as E;
    let (press, release) = (
        E::ButtonPressed(Button::Left),
        E::ButtonReleased(Button::Left),
    );
    let moved = E::CursorMoved {
        position: iced::Point::ORIGIN,
    };
    let r = |knobs, capture| Route { knobs, capture };
    // Press on ⏻, then (events before the release), release at (inside, button under it).
    type Release<'a> = (&'a str, &'a [E], bool, Option<PanelButton>, ButtonEvent);
    let releases: [Release; 6] = [
        ("on ⏻", &[], true, Some(Bypass), Click(Bypass)),
        (
            "54 px below, on the slope text",
            &[moved],
            true,
            Some(Slope),
            Cancel(Bypass),
        ),
        ("on a knob", &[moved], true, None, Cancel(Bypass)),
        ("on the display", &[moved], false, None, Cancel(Bypass)),
        (
            "on ⏻'s rect outside the outline",
            &[],
            false,
            Some(Bypass),
            Cancel(Bypass),
        ),
        (
            "back on ⏻",
            &[moved, moved],
            true,
            Some(Bypass),
            Click(Bypass),
        ),
    ];
    for (what, between, inside, on, want) in releases {
        let mut b = Buttons::default();
        let pressed = b.route_button(&press, true, Some(Bypass));
        assert_eq!(pressed, (r(false, true), Some(Press(Bypass))), "{what}");
        for e in between {
            assert_eq!(b.route_button(e, false, None).1, None, "{what}: held");
        }
        let got = b.route_button(&release, inside, on);
        assert_eq!(got, (r(true, true), Some(want)), "released {what}");
    }
    // The pointer leaving the window with ⏻ held cancels at once; the release then does nothing.
    let mut b = Buttons::default();
    b.route_button(&press, true, Some(Bypass));
    let left = b.route_button(&E::CursorLeft, false, None);
    assert_eq!(left, (r(true, false), Some(Cancel(Bypass))));
    assert_eq!(b.route_button(&release, true, Some(Bypass)).1, None);
    // A new left press while ⏻ is held (its release lost): elsewhere it cancels, and is a press
    // of its own (✕ clicks on its release); on ⏻ it is a new press (the app takes back the old).
    let mut b = Buttons::default();
    b.route_button(&press, true, Some(Bypass));
    assert_eq!(
        b.route_button(&press, true, Some(Delete)).1,
        Some(Cancel(Bypass))
    );
    assert_eq!(
        b.route_button(&release, true, Some(Delete)).1,
        Some(Click(Delete))
    );
    b.route_button(&press, true, Some(Bypass));
    assert_eq!(
        b.route_button(&press, true, Some(Bypass)).1,
        Some(Press(Bypass))
    );
    // Another mouse button while ⏻ is held changes nothing; the left release on ⏻ clicks.
    let (right, right_up) = (
        E::ButtonPressed(Button::Right),
        E::ButtonReleased(Button::Right),
    );
    assert_eq!(b.route_button(&right, true, Some(Slope)).1, None);
    assert_eq!(b.route_button(&right_up, true, None).1, None);
    assert_eq!(
        b.route_button(&release, true, Some(Bypass)).1,
        Some(Click(Bypass))
    );
    // ✕ acts on the release only: leaving the window with it held reports nothing.
    let mut b = Buttons::default();
    assert_eq!(b.route_button(&press, true, Some(Delete)).1, None);
    assert_eq!(b.route_button(&E::CursorLeft, false, None).1, None);
    assert_eq!(b.route_button(&release, false, None).1, None);
}

// ---- Ctrl+click reset -----------------------------------------

// ---- A dimmed Q knob takes no input ------------------------------------------

// ---- Typed commit ---------------------------------------

// ---- The wheel on the slope text ---------------------------------------------------------

/// Routing: a wheel on the slope text inside the outline, no press held, is the slope
/// text's ([`Buttons::slope_notches`]: a line a notch, 20 px of touchpad scroll one, the box's
/// conversion) and reaches no knob; it is still captured. Elsewhere in the panel the knobs see it
/// as before; on the slope rect outside the outline, during a panel press (the wheel goes nowhere)
/// or a display press (it passes through) it is not the slope text's.
#[test]
fn a_wheel_on_the_slope_text_is_its_own() {
    use PanelButton::{Delete, Slope as Text};
    let r = |knobs, capture| Route { knobs, capture };
    let wheel = |y| mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Lines { x: 0.0, y },
    };
    let pixels = |y| mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Pixels { x: 0.0, y },
    };
    let (press, release) = (
        mouse::Event::ButtonPressed(Button::Left),
        mouse::Event::ButtonReleased(Button::Left),
    );
    let mut b = Buttons::default();
    assert_eq!(b.slope_notches(&wheel(1.0), true, Some(Text)), Some(1.0));
    assert_eq!(b.slope_notches(&wheel(-2.0), true, Some(Text)), Some(-2.0));
    assert_eq!(b.slope_notches(&pixels(20.0), true, Some(Text)), Some(1.0));
    assert_eq!(
        b.slope_notches(&pixels(-10.0), true, Some(Text)),
        Some(-0.5)
    );
    let got = b.route_button(&wheel(1.0), true, Some(Text));
    assert_eq!(got, (r(false, true), None), "no knob, captured");
    assert_eq!(b.slope_notches(&wheel(1.0), true, None), None);
    assert_eq!(
        b.route_button(&wheel(1.0), true, None),
        (r(true, true), None)
    );
    assert_eq!(b.slope_notches(&wheel(1.0), true, Some(Delete)), None);
    assert_eq!(b.slope_notches(&wheel(1.0), false, Some(Text)), None);
    assert_eq!(b.slope_notches(&press, true, Some(Text)), None);
    b.route_button(&press, true, None);
    assert_eq!(
        b.slope_notches(&wheel(1.0), true, Some(Text)),
        None,
        "panel press"
    );
    let got = b.route_button(&wheel(1.0), true, Some(Text));
    assert_eq!(got, (r(false, true), None));
    b.route_button(&release, true, None);
    b.route_button(&press, false, None);
    assert_eq!(
        b.slope_notches(&wheel(1.0), true, Some(Text)),
        None,
        "display press"
    );
    let got = b.route_button(&wheel(1.0), true, Some(Text));
    assert_eq!(got, (r(false, false), None));
    b.route_button(&release, true, None);
    assert_eq!(b.slope_notches(&wheel(1.0), true, Some(Text)), Some(1.0));
}

/// #31: the slope text's fractions add up ([`Buttons::slope_steps`]): eight 0.125-notch turns
/// make one step at the eighth and nothing before; Shift carries its own; +0.5 then −0.5 makes
/// nothing; half a notch on one band does not carry to another; a wheel that is not the slope
/// text's drops it; whole notches pass as they are.
#[test]
fn row_31_slope_text_wheel_adds_fractions() {
    let [b1, b2] = [0, 1].map(|i| BandId::new(i).expect("band id"));
    let wheel = mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Lines { x: 0.0, y: 0.125 },
    };
    let mut b = Buttons::default();
    for i in 0..7 {
        let got = b.slope_steps(&wheel, Some(0.125), b1, false);
        assert_eq!(got, None, "turn {}", i + 1);
    }
    assert_eq!(b.slope_steps(&wheel, Some(0.125), b1, false), Some(1.0));
    for _ in 0..7 {
        assert_eq!(b.slope_steps(&wheel, Some(0.125), b1, true), None);
    }
    assert_eq!(b.slope_steps(&wheel, Some(0.125), b1, true), Some(1.0));
    for n in [0.5, -0.5, 0.5] {
        assert_eq!(b.slope_steps(&wheel, Some(n), b1, false), None, "{n}");
    }
    assert_eq!(
        b.slope_steps(&wheel, Some(0.5), b2, false),
        None,
        "B1's half"
    );
    assert_eq!(
        b.slope_steps(&wheel, Some(0.5), b1, false),
        None,
        "B2's half"
    );
    assert_eq!(b.slope_steps(&wheel, None, b1, false), None, "elsewhere");
    assert_eq!(b.slope_steps(&wheel, Some(0.5), b1, false), None, "dropped");
    assert_eq!(b.slope_steps(&wheel, Some(0.5), b1, false), Some(1.0));
    assert_eq!(b.slope_steps(&wheel, Some(-2.0), b1, false), Some(-2.0));
}
