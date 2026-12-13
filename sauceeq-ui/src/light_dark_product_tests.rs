//! The light / dark design slice on the product, revision "ld".
//!
//! Part a2-z — the bottom-left corner zone goes (rev-ld item 6): the product's
//! `Regions::corners` holds the grip's zone alone, so x 0 … 15 on the window's bottom 22 rows are
//! the strip's (rows H − 14 … H) and the plot's (rows H − 22 … H − 15), as at x 16. Every gate the
//! corner had (`hit::press_target`, `hit::as_selected`, the right press) is pressed here through
//! the app ([`Driven`], `layout_product_tests`), at 1187 × 712 and, for the strip, 920 × 384.
//! Parts a1 and a2-b add their tests to this file.

use iced::{Size, mouse};
use sauceeq_dsp::band::{BandId, BandParams, Shape};

use crate::backend::EqSnapshot;
use crate::bar;
use crate::graph::geometry::{self, Point as At};
use crate::graph::interaction::{
    self, Action, Button, InputEvent, Interaction, Modifiers, Target, hit,
};
use crate::graph::layout::{FreqView, Layout};
use crate::layout_product_tests::{DEFAULT, Driven, SMALLEST, bell, with_bands};
use crate::menus::context::Target as MenuTarget;
use crate::regions::{Regions, WindowCorner};

/// The former light / dark corner's centre column: rev-ld's point, now the strip's
/// and the plot's.
const LEFT_X: f32 = 8.0;

/// `a` within `tol` of `b`.
fn near(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol, "{what}: {a} vs {b} (± {tol})");
}

/// The view after a press at `(x, y)` dragged 100 px up (in two moves) and released, from the
/// full view, in a `size` window.
fn zoom_drag(size: Size, (x, y): (f32, f32)) -> FreqView {
    let mut d = Driven::product_at(EqSnapshot::default(), size);
    d.move_to(x, y);
    d.press();
    d.move_to(x, y - 50.0);
    d.move_to(x, y - 100.0);
    d.release();
    assert!(
        d.mock.calls().is_empty(),
        "{size:?} ({x}, {y}): no host call"
    );
    d.app.state().view
}

/// A rig in a `size` window zoomed × 2 by a drag up on the strip at `(664, press_y)`.
fn zoomed_at_664(size: Size, press_y: f32) -> Driven {
    let mut d = Driven::product_at(EqSnapshot::default(), size);
    d.move_to(664.0, press_y);
    d.press();
    d.move_to(664.0, press_y - 50.0);
    d.move_to(664.0, press_y - 100.0);
    d.release();
    near(d.app.state().view.zoom(), 2.0, 1e-9, "zoomed × 2 at x 664");
    d
}

/// Zoom, pan and reset at x 8 (rev-ld "a2's tests" row
/// `dd_101b_the_bottom_left_is_the_strips`, with the review's Z3), at 1187 × 712 (press row 703,
/// reset row 705) and 920 × 384 (rows 375, 377):
/// - Zoom: a press at x 8 dragged 100 px up zooms × 2. x 8 is below 10 Hz (the axis's left
///   anchor is x 16.09), so the view's left end is held at 10 Hz (`FreqView::clamped`): the view is
///   10 Hz … √(10 · 30 000) = 547.7225575 Hz (half the full view's 3.4771 decades from 10 Hz), as
///   a drag from x 16 gives — never "x 8's frequency kept at x 8".
/// - Pan: in a × 2 view (zoomed at x 664, both ends free) a press at x 8 dragged 100 px
///   right pans the view as the same drag from x 664 does; in x 8's own × 2 view (held at 10 Hz)
///   a 100 px left drag pans as the same drag from x 664 does.
/// - Reset: zoomed, a double-click at x 8 on the reset row returns the full view.
/// - Zoomed, a single click and a wheel notch at (8, H − 10) do what they do at (664, H − 10).
#[test]
fn dd_101b_the_bottom_left_is_the_strips() {
    for (size, press_y, reset_y) in [(DEFAULT, 703.0, 705.0), (SMALLEST, 375.0, 377.0)] {
        let from_8 = zoom_drag(size, (LEFT_X, press_y));
        near(
            from_8.zoom(),
            2.0,
            1e-9,
            &format!("{size:?}: x 8 zooms × 2"),
        );
        near(
            from_8.lo_hz(),
            10.0,
            1e-9,
            &format!("{size:?}: held at 10 Hz"),
        );
        let hi = 547.722_557_5; // √(10 · 30 000) Hz
        near(
            from_8.hi_hz(),
            hi,
            1e-6,
            &format!("{size:?}: x 8's right end"),
        );
        // x 16 is 0.09 px left of the 10 Hz anchor: its view is x 8's within 1e-6 decades
        // (0.0007 px at × 2; measured 8.2e-8 at 1187 × 712, its left end 10.0000019 Hz).
        let from_16 = zoom_drag(size, (16.0, press_y));
        near(
            from_16.zoom(),
            2.0,
            1e-9,
            &format!("{size:?}: x 16 zooms × 2"),
        );
        for (a, b) in [
            (from_8.lo_hz(), from_16.lo_hz()),
            (from_8.hi_hz(), from_16.hi_hz()),
        ] {
            near(
                a.log10(),
                b.log10(),
                1e-6,
                &format!("{size:?}: x 8 as x 16"),
            );
        }
        // x 16.5 is right of the anchor: its frequency is kept, so its view is not x 8's.
        let from_16_5 = zoom_drag(size, (16.5, press_y));
        assert!(
            from_16_5.lo_hz() > 10.01,
            "{size:?}: x 16.5's view {from_16_5:?}"
        );
        // In the × 2 view zoomed at x 664 (a right drag moves it).
        let pan = |view_by: fn(Size, f32) -> Driven, from_x: f32, dx: f32| {
            let mut d = view_by(size, press_y);
            let before = d.app.state().view;
            d.move_to(from_x, reset_y);
            d.press();
            d.move_to(from_x + dx / 2.0, reset_y);
            d.move_to(from_x + dx, reset_y);
            d.release();
            let after = d.app.state().view;
            assert!(d.mock.calls().is_empty(), "{size:?}: no host call");
            assert_ne!(after, before, "{size:?}: x {from_x} by {dx} pans");
            near(after.zoom(), before.zoom(), 1e-9, "a pan keeps the zoom");
            after
        };
        let (at_8, at_664) = (
            pan(zoomed_at_664, LEFT_X, 100.0),
            pan(zoomed_at_664, 664.0, 100.0),
        );
        near(
            at_8.lo_hz(),
            at_664.lo_hz(),
            1e-9,
            &format!("{size:?}: right pan"),
        );
        // In x 8's own × 2 view (held at 10 Hz: only a left drag moves it).
        let own_view = |size, press_y| {
            let mut d = Driven::product_at(EqSnapshot::default(), size);
            d.move_to(LEFT_X, press_y);
            d.press();
            d.move_to(LEFT_X, press_y - 50.0);
            d.move_to(LEFT_X, press_y - 100.0);
            d.release();
            near(d.app.state().view.lo_hz(), 10.0, 1e-9, "x 8's view");
            d
        };
        let (at_8, at_664) = (pan(own_view, LEFT_X, -100.0), pan(own_view, 664.0, -100.0));
        near(
            at_8.lo_hz(),
            at_664.lo_hz(),
            1e-9,
            &format!("{size:?}: left pan"),
        );
        let mut d = zoomed_at_664(size, press_y);
        for _ in 0..2 {
            d.click_at(LEFT_X, reset_y);
        }
        assert!(d.app.state().view.is_full(), "{size:?}: x 8 resets");
        assert!(d.mock.calls().is_empty(), "{size:?}: no host call");
        // At (8, H − 10), zoomed: a single click and a wheel notch do what they do at x 664
        // (the wheel was never the corner's: `hit::hit` did not ask it).
        // The zoomed view is set, not dragged, so no earlier press makes the click a double-click.
        let (h, view) = (
            size.height - 10.0,
            zoomed_at_664(size, press_y).app.state().view,
        );
        let after = |x: f32| {
            let mut d = Driven::product_at(EqSnapshot::default(), size);
            d.app.state_mut().view = view;
            d.click_at(x, h);
            let clicked = (d.app.state().view, d.bands().len());
            d.notch(-1.0);
            let wheeled = (d.app.state().view, d.bands().len());
            assert!(d.mock.calls().is_empty(), "{size:?} x {x}: no host call");
            (clicked, wheeled)
        };
        let (at_8, at_664) = (after(LEFT_X), after(664.0));
        assert_eq!(at_8, at_664, "{size:?}: (8, H − 10) as (664, H − 10)");
        assert_eq!(at_8.0, (view, 0), "{size:?}: the click changes nothing");
    }
}

/// The band one click at `(x, y)` creates on an empty product at 1187 × 712, and whether
/// anything is selected after it.
fn click_creates(x: f32, y: f32) -> (BandParams, bool) {
    let mut d = Driven::product(EqSnapshot::default());
    d.click_at(x, y);
    let bands = d.bands();
    assert_eq!(bands.len(), 1, "({x}, {y}) creates one band");
    (bands[0], !d.app.state().selection.is_empty())
}

/// What a press at `(x, y)` dragged 60 px up (30 px steps) leaves on an empty product at
/// 1187 × 712: the bands, whether the press itself created one, and whether anything is
/// selected.
fn drag_up(x: f32, y: f32) -> (Vec<BandParams>, bool, bool) {
    let mut d = Driven::product(EqSnapshot::default());
    d.move_to(x, y);
    d.press();
    let on_press = !d.bands().is_empty();
    d.move_to(x, y - 30.0);
    d.move_to(x, y - 60.0);
    d.release();
    d.mock.assert_bracketed();
    let selected = !d.app.state().selection.is_empty();
    (d.bands(), on_press, selected)
}

/// The flat overall curve's row on the empty product at 1187 × 712 (0 dB; the reference's 276
/// 25 rows down).
fn flat_curve_y() -> f32 {
    let range = EqSnapshot::default().display_range;
    let l = Layout::new(DEFAULT, &Regions::PRODUCT, range, FreqView::full());
    let y = l.y_of_db(0.0);
    near(y, 301.0, 0.5, "0 dB on row 301");
    y as f32
}

/// The × 2 view a drag up at (664, 703) gives (both ends free; x 8 there is ≈ 97 Hz), and a Bell
/// whose dot stands at `(x, 700)` in it.
fn dot_in_zoomed_view(x: f64) -> (FreqView, BandParams) {
    let view = zoomed_at_664(DEFAULT, 703.0).app.state().view;
    let range = EqSnapshot::default().display_range;
    let l = Layout::new(DEFAULT, &Regions::PRODUCT, range, view);
    let dot = BandParams {
        freq_hz: l.freq_of_x(x),
        gain_db: l.db_of_y(700.0),
        ..bell(0.0)
    };
    assert!(dot.freq_hz > 10.0, "x {x}: {dot:?} above the floor");
    (view, dot)
}

/// A rig in that view with that one band, nothing selected.
fn rig_with_dot(x: f64) -> Driven {
    let (view, dot) = dot_in_zoomed_view(x);
    let mut d = Driven::product(with_bands(&[dot]));
    d.app.state_mut().view = view;
    d
}

/// A right press and release at `(x, y)`: the menu it opened, if any.
fn right_click(d: &mut Driven, x: f32, y: f32) -> Option<MenuTarget> {
    d.move_to(x, y);
    d.send(mouse::Event::ButtonPressed(mouse::Button::Right));
    d.send(mouse::Event::ButtonReleased(mouse::Button::Right));
    d.app.context_menu().current().map(|o| o.target)
}

/// Creation by click, by drag and its shape at x 8 and the dot gates there (rev-ld row
/// `dd_101b_the_bottom_left_is_the_plots`, with the review's Z4 and Z5), at 1187 × 712:
/// - A click at (8, 693) (the Notch strip's rows, as built) creates
///   one band, unselected (as built: a single click leaves the selection as it was —
///   rev-ld's "the only selection" is a double-click's), of the shape and gain a click
///   at (40, 693) creates, at
///   10.0 Hz — x 8's pointer frequency (below 10 Hz) is held at the floor by `BandParams::clamp`
///   (`FREQ_MIN`): a Low Cut created at x 2 is 10.000000 Hz.
/// - A press on the overall curve dragged up creates a band and drags it (the function row,
///   `smoke_tests::curve_drag`): on the flat curve at x 8 (row 301) a press creates nothing, and
///   dragged 60 px up it creates a band and drags it, as at x 40 — a Low Cut (the zone table's "on the
///   curve LC (x ≤ 30)"; both below `CURVE_LOW_CUT_BELOW_HZ`), the same dragged gain and Q, the
///   only selection, at 10.0 Hz. rev-ld's point (8, 693) is the background's Notch rows, where
///   a drag is no creation: there the same drag does what it does at (40, 693) — nothing
///   created, nothing selected.
/// - The shape at x 8 is x 40's (both left of x 664).
/// - The right press on the background at (8, 693) opens the background menu, as at (40, 693);
///   on the strip at (8, 705) it opens nothing, as at (16, 705).
/// - Zoomed, a dot at (8, 700) takes a left press (selects its band) and a right press (opens its
///   band menu, selects its band); with its band the only selection, `hit::as_selected` gives its
///   dot (`Target::Node`) and a left press there dragged 40 px up moves that band — each as at
///   (40, 700).
#[test]
fn dd_101b_the_bottom_left_is_the_plots() {
    let (at_8, selected_8) = click_creates(LEFT_X, 693.0);
    let (at_40, selected_40) = click_creates(40.0, 693.0);
    assert_eq!(
        (selected_8, selected_40),
        (false, false),
        "unselected, as at x 40"
    );
    assert_eq!(
        at_8.freq_hz, 10.0,
        "x 8 creates at the 10 Hz floor: {at_8:?}"
    );
    assert!(at_40.freq_hz > 10.0, "{at_40:?}");
    assert_eq!(at_8.shape, Shape::Notch, "the Notch strip's rows");
    let rest = |b: BandParams| (b.shape, b.gain_db, b.q, b.slope, b.enabled);
    assert_eq!(rest(at_8), rest(at_40), "x 8 creates what x 40 creates");
    // On the flat curve.
    let y = flat_curve_y();
    let (bands_8, on_press_8, selected_8) = drag_up(LEFT_X, y);
    let (bands_40, on_press_40, selected_40) = drag_up(40.0, y);
    assert_eq!(
        (bands_8.len(), bands_40.len()),
        (1, 1),
        "{bands_8:?} {bands_40:?}"
    );
    let (drag_8, drag_40) = (bands_8[0], bands_40[0]);
    assert_eq!(
        (on_press_8, on_press_40),
        (false, false),
        "the press creates nothing"
    );
    assert_eq!(
        (selected_8, selected_40),
        (true, true),
        "the only selection"
    );
    assert_eq!(
        drag_8.freq_hz, 10.0,
        "x 8 creates at the 10 Hz floor: {drag_8:?}"
    );
    assert!(drag_40.freq_hz > 10.0, "{drag_40:?}");
    assert_eq!(drag_8.shape, Shape::LowCut, "LC on the curve at x ≤ 30");
    assert_eq!(
        rest(drag_8),
        rest(drag_40),
        "x 8's drag creates what x 40's does"
    );
    // The same drag on the background's Notch rows: no creation, at x 8 as at x 40.
    for x in [LEFT_X, 40.0] {
        let (bands, _, selected) = drag_up(x, 693.0);
        assert_eq!((bands.len(), selected), (0, false), "x {x}: {bands:?}");
    }
    // The right press on the background and on the strip.
    for x in [LEFT_X, 40.0] {
        let mut d = Driven::product(EqSnapshot::default());
        let menu = right_click(&mut d, x, 693.0);
        assert_eq!(
            menu,
            Some(MenuTarget::Background),
            "x {x}: the background menu"
        );
    }
    for x in [LEFT_X, 16.0] {
        let mut d = Driven::product(EqSnapshot::default());
        assert_eq!(
            right_click(&mut d, x, 705.0),
            None,
            "x {x}: the strip opens nothing"
        );
        assert!(d.app.state().selection.is_empty(), "x {x}");
    }
    // The dot at (8, 700) in a zoomed view, as at (40, 700).
    let band = BandId::new(0).expect("B1");
    let mut moved = Vec::new();
    for x in [LEFT_X, 40.0] {
        let (y, xf) = (700.0, f64::from(x));
        let mut d = rig_with_dot(xf);
        d.click_at(x, y);
        assert_eq!(d.app.state().selection.bands(), [band], "x {x}: selected");
        let mut d = rig_with_dot(xf);
        let menu = right_click(&mut d, x, y);
        assert_eq!(menu, Some(MenuTarget::Band(band)), "x {x}: its band menu");
        assert_eq!(
            d.app.state().selection.bands(),
            [band],
            "x {x}: and selected"
        );
        // The selected dot wins (`hit::as_selected`), computed and pressed through the app.
        let mut d = rig_with_dot(xf);
        d.app.state_mut().selection.set_only(band);
        let state = d.app.state();
        let range = state.snapshot.display_range;
        let l = Layout::new(DEFAULT, &Regions::PRODUCT, range, state.view);
        let at = At::new(xf, y.into());
        let given = hit::press_target(state, &l, at, 2);
        assert_eq!(given, Target::Node(band), "x {x}: the press is the dot's");
        for target in [Target::Background, given] {
            let got = hit::as_selected(state, &l, at, band, target);
            assert_eq!(got, Target::Node(band), "x {x} given {target:?}");
        }
        let before = d.bands()[0];
        d.move_to(x, y);
        d.press();
        d.move_to(x, y - 20.0);
        d.move_to(x, y - 40.0);
        d.release();
        let after = d.bands()[0];
        assert_ne!(after.gain_db, before.gain_db, "x {x}: the drag moves B1");
        moved.push(after.gain_db - before.gain_db);
        d.mock.assert_bracketed();
    }
    near(moved[0], moved[1], 1e-6, "x 8's drag moves B1 as x 40's");
}

/// The grip's dot cases (the layout's a2 rev 1 ruling 2: the corner takes every press, the
/// right press too; rev-ld l. 116 – 117), re-stated at the grip with the removal of the
/// bottom-left corner (the a2-z review, blocker). A band's frequency is capped at 30 kHz, but
/// its dot's column is not capped at the view's right anchor: in the × 2 view zoomed at x 664
/// (≈ 100 Hz … 5.48 kHz) a Bell at x 1185's frequency (≈ 6.3 kHz) and y 700's gain draws its dot
/// at (1185, 700), in the grip (1166 … 1186 × 690 … 711) beside its mark, unclipped. (The
/// review's point (1176, 700) lies on the mark — the bar's `Resize` item, hit box 1167 … 1183 ×
/// 692 … 708 — which `hit::hit` gives as a control before any dot, so there the corner's rule
/// decides nothing; x 1185 is off the mark, where only `in_corner` stands between the press and
/// the dot. (1176, 700) is kept as a case: the dot loses there too.) At (1185, 700), computed on
/// the product layout:
/// - `hit::hit` gives its dot (`Node`), `hit::press_target(.., 2)` the grip's `Control`;
/// - with its band the only selection, `hit::as_selected` keeps the target it was given
///   (`Background` stays `Background`, `Control` stays `Control`) — fails without `as_selected`'s
///   `in_corner` check;
/// - a right press fed to the display's machine (`interaction::handle`, the bar not in the way)
///   opens no menu and selects nothing (its only action the hover, the display's there as
///   built) — fails without `right_press`'s `in_corner` check;
/// - through the app, a right press there opens no menu and selects nothing (the bar takes it
///   first: `window_size::on_grip`, a right press opening nothing).
///
/// The same dot at x 1150, left of the grip, takes each: `press_target` and `as_selected` give
/// `Node`, the machine's right press and the app's open its band menu and select its band.
#[test]
fn a_dot_in_the_grip_does_not_take_the_press() {
    let band = BandId::new(0).expect("B1");
    // (x, in the grip, on its mark): beside the mark, on it, left of the grip.
    for (x, in_grip, on_mark) in [
        (1185.0_f64, true, false),
        (1176.0, true, true),
        (1150.0, false, false),
    ] {
        let y = 700.0_f64;
        let (view, dot) = dot_in_zoomed_view(x);
        assert!(dot.freq_hz < 30_000.0, "x {x}: {dot:?} under the cap");
        let range = EqSnapshot::default().display_range;
        let l = Layout::new(DEFAULT, &Regions::PRODUCT, range, view);
        let drawn = geometry::node_pos(&dot, &l);
        assert!(
            (drawn.x - x).abs() < 1e-6 && (drawn.y - y).abs() < 1e-6,
            "x {x}: the dot drawn at {drawn:?}"
        );
        let corners = Regions::PRODUCT.corners.iter();
        let mut grips = corners.filter(|c| c.at == WindowCorner::BottomRight);
        let grip = grips.next().expect("the grip's corner");
        let p = iced::Point::new(x as f32, y as f32);
        assert_eq!(grip.holds(DEFAULT, p), in_grip, "x {x}: in the grip");
        let mark = bar::layout::captures(&Regions::PRODUCT, DEFAULT, p);
        assert_eq!(mark, on_mark, "x {x}: on the grip's mark");
        // Computed: `hit`, `press_target`, `as_selected`.
        let mut d = rig_with_dot(x);
        d.app.state_mut().selection.set_only(band);
        let state = d.app.state();
        let at = At::new(x, y);
        let dot_or_mark = if on_mark {
            Target::Control
        } else {
            Target::Node(band)
        };
        assert_eq!(
            hit::hit(state, &l, at),
            dot_or_mark,
            "x {x}: B1's dot, or the mark over it"
        );
        let given = hit::press_target(state, &l, at, 2);
        let expected = |target| if in_grip { target } else { Target::Node(band) };
        assert_eq!(given == Target::Control, in_grip, "x {x}: {given:?}");
        for target in [Target::Background, given] {
            assert_eq!(
                hit::as_selected(state, &l, at, band, target),
                expected(target),
                "x {x} given {target:?}"
            );
        }
        // Computed: the display's machine, nothing selected.
        let d = rig_with_dot(x);
        let press = InputEvent::Press {
            button: Button::Right,
            pos: at,
            mods: Modifiers::default(),
            clicks: 1,
            t_ms: 0,
        };
        let actions = interaction::handle(&mut Interaction::default(), d.app.state(), &l, press);
        let menu = actions
            .iter()
            .any(|a| matches!(a, Action::ContextMenu { band: Some(b), .. } if *b == band));
        let selects = actions.contains(&Action::SelectOnly(band));
        assert_eq!((menu, selects), (!in_grip, !in_grip), "x {x}: {actions:?}");
        if in_grip {
            // Only the hover, which stays the display's in the grip (`hit::in_corner`'s doc).
            let hover_only = actions.iter().all(|a| matches!(a, Action::SetHover(_)));
            assert!(hover_only, "x {x}: {actions:?}");
        }
        // Through the app, nothing selected.
        let mut d = rig_with_dot(x);
        let (xf, yf) = (x as f32, y as f32);
        let menu = right_click(&mut d, xf, yf);
        let selected = d.app.state().selection.bands().to_vec();
        if in_grip {
            assert_eq!(menu, None, "x {x}: no menu");
            assert!(selected.is_empty(), "x {x}: nothing selected");
        } else {
            assert_eq!(menu, Some(MenuTarget::Band(band)), "x {x}: its band menu");
            assert_eq!(selected, [band], "x {x}: and selected");
        }
        assert!(d.mock.calls().is_empty(), "x {x}: no host call");
    }
}

/// Part a2-b — the light / dark button (rev-ld items 1 – 5 and 7; the note's review B1 – B10):
/// a row of the bar's product table at 96, 3, 24, 19, its press area its block, its click
/// [`Message::FlipMode`](crate::app::Message::FlipMode) through the bar's rule. Every gesture is
/// sent through the app's widget tree on a running window (part a1's frame helper `Window`, with
/// its `send`); every app here is on the default private holder (B6: no settings file touched).
mod part_a2b {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use iced::{Color, Event, Point, Rectangle, Size, keyboard, mouse};

    use super::{DEFAULT, SMALLEST};
    use crate::app::{Message, SauceApp};
    use crate::backend::{DisplayRange, EqSnapshot, MockBackend};
    use crate::bar::OutputEvent;
    use crate::bar::draw::{drawn_texts, light_dark_mark};
    use crate::bar::layout::{
        BLOCK_ROWS, BarButton, Content, ITEMS, Icon, Item, LIGHT_DARK_MARK, Readout, button_at,
    };
    use crate::glyphs::{self, MOON, Op, Paint, Part, SUN, SUN_RAY, Shape};
    use crate::hoverpanel::{Event as Panel, Which};
    use crate::layout_product_tests::{bell, with_bands};
    use crate::mode_cache_product_tests::{Window, assert_same, diff, other};
    use crate::regions::Regions;
    use crate::theme::ds2_tests::contrast;
    use crate::theme::{DARK, LIGHT, Mode, Palette};

    const SIZES: [Size; 2] = [DEFAULT, SMALLEST];
    const MODES: [Mode; 2] = [Mode::Dark, Mode::Light];
    /// rev-ld's click point on the button (its block's centre column, row 12).
    const ON: (f32, f32) = (108.0, 12.0);

    /// The button's row of the product table.
    fn the_row() -> &'static Item {
        let row = ITEMS
            .iter()
            .find(|i| i.content == Content::Icon(Icon::LightDark));
        row.expect("the light / dark row")
    }

    /// The centre of the press area of the product row showing `content` in `size`.
    fn centre_of(content: Content, size: Size) -> (f32, f32) {
        let item = ITEMS.iter().find(|i| i.content == content).expect("a row");
        let c = item.hit_rect(size).center();
        (c.x, c.y)
    }

    fn palette(mode: Mode) -> Palette {
        match mode {
            Mode::Dark => DARK,
            Mode::Light => LIGHT,
        }
    }

    /// A product window of `size` in `mode` on a recording backend holding `snapshot`.
    struct Rig {
        w: Window,
        mock: MockBackend,
        size: Size,
    }

    impl Rig {
        fn product(size: Size, mode: Mode, snapshot: EqSnapshot) -> Self {
            let mock = MockBackend::new(snapshot);
            let mut app = SauceApp::new(Arc::new(mock.clone())).with_mode(mode);
            assert_eq!(app.regions(), &Regions::PRODUCT);
            app.update(Message::Resized(size));
            let w = Window::new(app, size, 1.0, None);
            Rig { w, mock, size }
        }

        fn dark(size: Size) -> Self {
            Self::product(size, Mode::Dark, EqSnapshot::default())
        }

        fn mode(&self) -> Mode {
            self.w.app.mode()
        }

        fn mouse(&mut self, event: mouse::Event) -> Vec<Message> {
            self.w.send(Event::Mouse(event))
        }

        fn to(&mut self, (x, y): (f32, f32)) -> Vec<Message> {
            let position = Point::new(x, y);
            self.mouse(mouse::Event::CursorMoved { position })
        }

        fn down(&mut self, button: mouse::Button) -> Vec<Message> {
            self.mouse(mouse::Event::ButtonPressed(button))
        }

        fn up(&mut self, button: mouse::Button) -> Vec<Message> {
            self.mouse(mouse::Event::ButtonReleased(button))
        }

        fn modifiers(&mut self, m: keyboard::Modifiers) {
            let _ = self
                .w
                .send(Event::Keyboard(keyboard::Event::ModifiersChanged(m)));
        }

        /// A `button` click at `at`: move, press, release; every message published.
        fn click_with(&mut self, at: (f32, f32), button: mouse::Button) -> Vec<Message> {
            let mut all = self.to(at);
            all.extend(self.down(button));
            all.extend(self.up(button));
            all
        }

        fn click(&mut self, at: (f32, f32)) -> Vec<Message> {
            self.click_with(at, mouse::Button::Left)
        }

        /// The frame's pixel (x, y) as RGB levels.
        fn pixel(frame: &[u8], size: Size, (x, y): (u32, u32)) -> [i32; 3] {
            let i = (y as usize * size.width as usize + x as usize) * 4;
            [frame[i].into(), frame[i + 1].into(), frame[i + 2].into()]
        }
    }

    fn levels(c: Color) -> [i32; 3] {
        let [r, g, b, _] = c.into_rgba8();
        [r.into(), g.into(), b.into()]
    }

    fn within(got: [i32; 3], want: Color, tol: i32) -> bool {
        got.iter()
            .zip(levels(want))
            .all(|(g, w)| (g - w).abs() <= tol)
    }

    fn flips(messages: &[Message]) -> usize {
        messages.iter().filter(|m| **m == Message::FlipMode).count()
    }

    /// The mode button's place (rev-ld "a2's tests" `mode_button_lives_on_the_bar`, B4's edge points):
    /// the block is (96, 3, 24, 19) at 1187 × 712 and 920 × 384 (pinned left), and so is its press
    /// area; clicks at (96, 3), (119, 21), (108, 12) and (119.99, 21.99) flip the mode; at
    /// (108, 2), (108, 22), (95, 12) and (120, 12) none (iced's `contains` leaves out the right and
    /// bottom edges).
    #[test]
    fn mode_button_lives_on_the_bar() {
        let row = the_row();
        for size in SIZES {
            let block = Rectangle::new(Point::new(96.0, 3.0), Size::new(24.0, 19.0));
            assert_eq!(row.block_rect(size), block, "{size:?}: the block");
            assert_eq!(row.hit_rect(size), block, "{size:?}: the press area");
            for (at, flipped) in [
                ((96.0, 3.0), true),
                ((119.0, 21.0), true),
                (ON, true),
                ((119.99, 21.99), true),
                ((108.0, 2.0), false),
                ((108.0, 22.0), false),
                ((95.0, 12.0), false),
                ((120.0, 12.0), false),
            ] {
                let p = Point::new(at.0, at.1);
                let button = button_at(&Regions::PRODUCT, size, p);
                let on = button == Some(BarButton::LightDark);
                assert_eq!(on, flipped, "{size:?} {at:?}: {button:?}");
                let mut r = Rig::dark(size);
                let published = r.click(at);
                let want = if flipped { Mode::Light } else { Mode::Dark };
                assert_eq!(r.mode(), want, "{size:?} {at:?}: {published:?}");
                assert_eq!(flips(&published), usize::from(flipped), "{size:?} {at:?}");
                assert!(r.mock.calls().is_empty(), "{size:?} {at:?}: no host call");
            }
        }
    }

    /// The block's pixel (98, 12): on its straight left side, clear of the mark (columns
    /// 101 … 114) and of the 7 px corner arcs.
    const FILL_PROBE: (u32, u32) = (98, 12);

    /// The bar's rule on the button (rev-ld `mode_button_release_acts`, B4), at both sizes:
    /// press, out, back in, release flips; press, release off at (108, 40) does not, and the
    /// pressed fill ends while off; a press at (120, 12) or on Undo released on the block does
    /// not; right and middle clicks flip nothing, open nothing, change nothing; Ctrl and Shift
    /// clicks flip; two clicks flip twice; an output drag whose release was lost, then a click on
    /// the block: `DragEnd` on the press, the flip on the release.
    #[test]
    fn mode_button_release_acts() {
        use mouse::Button::{Left, Middle, Right};
        let off = (108.0, 40.0);
        for size in SIZES {
            // Press, out, back in, release.
            let mut r = Rig::dark(size);
            r.to(ON);
            r.down(Left);
            r.to(off);
            r.to(ON);
            assert_eq!(flips(&r.up(Left)), 1, "{size:?}: back in");
            assert_eq!(r.mode(), Mode::Light);

            // Press, release off: no flip; the pressed fill shows on the block, ends off it.
            let mut r = Rig::dark(size);
            let p = palette(Mode::Dark);
            r.to(ON);
            r.down(Left);
            let held = r.w.screenshot();
            let px = Rig::pixel(&held, size, FILL_PROBE);
            assert!(
                within(px, p.bar_item_open_fill, 1),
                "{size:?}: pressed {px:?}"
            );
            r.to(off);
            let away = r.w.screenshot();
            let px = Rig::pixel(&away, size, FILL_PROBE);
            assert!(within(px, p.bar_chip, 1), "{size:?}: off, at rest {px:?}");
            assert_eq!(flips(&r.up(Left)), 0, "{size:?}: released off");
            assert_eq!(r.mode(), Mode::Dark);

            // A press elsewhere released on the block.
            let undo = centre_of(Content::Icon(Icon::Undo), size);
            for from in [(120.0, 12.0), undo] {
                let mut r = Rig::dark(size);
                r.to(from);
                r.down(Left);
                r.to(ON);
                assert_eq!(flips(&r.up(Left)), 0, "{size:?}: from {from:?}");
                assert_eq!(r.mode(), Mode::Dark);
            }

            // Right and middle clicks: nothing.
            for button in [Right, Middle] {
                let mut r = Rig::product(size, Mode::Dark, with_bands(&[bell(6.0)]));
                let (state, bar) = (r.w.app.state().clone(), r.w.app.bar_state());
                let published = r.click_with(ON, button);
                assert_eq!(flips(&published), 0, "{size:?} {button:?}");
                assert_eq!(r.mode(), Mode::Dark);
                let menu = r.w.app.context_menu().is_open();
                assert!(!menu, "{size:?} {button:?}: no menu");
                assert_eq!(r.w.app.state(), &state, "{size:?} {button:?}: state");
                assert_eq!(r.w.app.bar_state(), bar, "{size:?} {button:?}: bars");
            }

            // Ctrl and Shift clicks flip: the bar's buttons ignore modifiers.
            for m in [keyboard::Modifiers::CTRL, keyboard::Modifiers::SHIFT] {
                let mut r = Rig::dark(size);
                r.modifiers(m);
                assert_eq!(flips(&r.click(ON)), 1, "{size:?} {m:?}");
                assert_eq!(r.mode(), Mode::Light);
            }

            // A double-click: two flips, back to the start.
            let mut r = Rig::dark(size);
            let mut both = r.click(ON);
            both.extend(r.click(ON));
            assert_eq!(flips(&both), 2, "{size:?}: double-click");
            assert_eq!(r.mode(), Mode::Dark);

            // An output drag whose release was lost, then a click on the block.
            let mut r = Rig::dark(size);
            let gain = centre_of(Content::Readout(Readout::OutputGain), size);
            r.to(gain);
            r.down(Left);
            r.to((gain.0, gain.1 - 20.0));
            r.to(ON);
            let pressed = r.down(Left);
            let ended = Message::Output(OutputEvent::DragEnd);
            assert!(pressed.contains(&ended), "{size:?}: {pressed:?}");
            assert_eq!(flips(&pressed), 0, "{size:?}: not on the press");
            assert_eq!(flips(&r.up(Left)), 1, "{size:?}: the click flips");
            assert_eq!(r.mode(), Mode::Light);
            r.mock.assert_bracketed();
        }
    }

    /// The block's pixels (x 96 … 119, y 3 … 21) of `frame` as (x, y, rgb).
    fn block_pixels(frame: &[u8], size: Size) -> Vec<(u32, u32, [i32; 3])> {
        let mut px = Vec::new();
        for y in 3..=21 {
            for x in 96..=119 {
                px.push((x, y, Rig::pixel(frame, size, (x, y))));
            }
        }
        px
    }

    /// Whether (x, y) of the block lies in one of its four 7 × 7 corner squares (the arcs).
    fn in_a_corner(x: u32, y: u32) -> bool {
        let (left, right) = (x < 96 + 7, x > 119 - 7);
        let (top, bottom) = (y < 3 + 7, y > 21 - 7);
        (left || right) && (top || bottom)
    }

    /// The mode button at rest (rev-ld `rest_is_a_bar_item`), each mode at 1187 × 712 and
    /// 920 × 384: the block's pixels outside the mark's columns 101 … 114 and the corner arcs are
    /// `chip`; the ink (any channel more than 30 levels from `chip`) lies inside columns
    /// 101 … 114, rows 6 … 18; dark: the sun's disc pixel (107, 12) is `ink_2`; light: the moon's
    /// body pixel (106, 13) is `ink_2`; light draws the moon's glyph, dark the sun's.
    #[test]
    fn rest_is_a_bar_item() {
        assert!(std::ptr::eq(light_dark_mark(Mode::Light).0, &MOON));
        assert!(std::ptr::eq(light_dark_mark(Mode::Dark).0, &SUN));
        for size in SIZES {
            for mode in MODES {
                let p = palette(mode);
                let mut r = Rig::product(size, mode, EqSnapshot::default());
                let frame = r.w.screenshot();
                let what = |x, y| format!("{size:?} {mode:?} ({x}, {y})");
                for (x, y, c) in block_pixels(&frame, size) {
                    let in_mark_columns = (101..=114).contains(&x);
                    if !in_mark_columns && !in_a_corner(x, y) {
                        assert!(within(c, p.bar_chip, 1), "{}: chip {c:?}", what(x, y));
                    }
                    let chip = levels(p.bar_chip);
                    let ink = c.iter().zip(chip).any(|(g, w)| (g - w).abs() > 30);
                    if ink {
                        let inside = in_mark_columns && (6..=18).contains(&y);
                        assert!(inside, "{}: ink outside the mark {c:?}", what(x, y));
                    }
                }
                let body = match mode {
                    Mode::Dark => (107, 12),
                    Mode::Light => (106, 13),
                };
                let c = Rig::pixel(&frame, size, body);
                let what = format!("{size:?} {mode:?}: the mark's body {c:?}");
                assert!(within(c, p.ink_2, 1), "{what}");
            }
        }
    }

    /// The mode button pressed (rev-ld `pressed_fills_the_block`): a left press held at
    /// (108, 12): the block's pixels away from the mark and the corners are `chip_press`
    /// (`bar_item_open_fill`); (96, 3) and (119, 21) keep the bar's colour (the 7 px arcs).
    #[test]
    fn pressed_fills_the_block() {
        for size in SIZES {
            for mode in MODES {
                let p = palette(mode);
                let mut r = Rig::product(size, mode, EqSnapshot::default());
                r.to(ON);
                r.down(mouse::Button::Left);
                let frame = r.w.screenshot();
                for (x, y, c) in block_pixels(&frame, size) {
                    if !(101..=114).contains(&x) && !in_a_corner(x, y) {
                        let what = format!("{size:?} {mode:?} ({x}, {y})");
                        assert!(within(c, p.bar_item_open_fill, 1), "{what}: {c:?}");
                    }
                }
                for corner in [(96, 3), (119, 21)] {
                    let c = Rig::pixel(&frame, size, corner);
                    let what = format!("{size:?} {mode:?} {corner:?}: {c:?}");
                    assert!(within(c, p.bar_bg, 1), "{what}");
                }
                assert_eq!(r.mode(), mode, "a held press flips nothing");
            }
        }
    }

    /// The moon's box 12 × 12, one part filled, no stroke, its path the clause's.
    #[test]
    fn the_moon_is_its_path() {
        assert_eq!((MOON.box_w, MOON.box_h), (12.0, 12.0));
        let want = [Part {
            shape: Shape::Path("M7.6 1.3 A4.9 4.9 0 1 0 10.9 8.2 A4 4 0 0 1 7.6 1.3 Z"),
            paint: Paint::Fill,
        }];
        assert_eq!(MOON.paths, want);
        let (_, stroke) = light_dark_mark(Mode::Light);
        let size = Size::new(LIGHT_DARK_MARK, LIGHT_DARK_MARK);
        let (ink, ground) = (Color::BLACK, Color::WHITE);
        let mut ops = glyphs::ops(&MOON, Point::ORIGIN, size, stroke, ink, ground);
        assert!(ops.all(|op| matches!(op, Op::Fill { .. })), "filled only");
    }

    /// The sun's box 12 × 12, the disc (6, 6, 2.5) filled, the clause's eight lines
    /// stroked, in its order.
    #[test]
    fn the_sun_is_its_path() {
        assert_eq!((SUN.box_w, SUN.box_h), (12.0, 12.0));
        let line = |d| Part {
            shape: Shape::Path(d),
            paint: Paint::Stroke,
        };
        let disc = Shape::Circle {
            cx: 6.0,
            cy: 6.0,
            r: 2.5,
        };
        let want = [
            Part {
                shape: disc,
                paint: Paint::Fill,
            },
            line("M10.10 6.00 L11.40 6.00"),
            line("M8.90 8.90 L9.82 9.82"),
            line("M6.00 10.10 L6.00 11.40"),
            line("M3.10 8.90 L2.18 9.82"),
            line("M1.90 6.00 L0.60 6.00"),
            line("M3.10 3.10 L2.18 2.18"),
            line("M6.00 1.90 L6.00 0.60"),
            line("M8.90 3.10 L9.82 2.18"),
        ];
        assert_eq!(SUN.paths, want);
    }

    /// `--sw-sun-ray` 1.4 per 12-unit box — the sun drawn 12 px strokes its rays 1.4 px,
    /// drawn 24 px (scale 2) 2.8 px.
    #[test]
    fn the_sun_ray() {
        assert_eq!(SUN_RAY, 1.4);
        let (glyph, stroke) = light_dark_mark(Mode::Dark);
        for (px, want) in [(12.0, 1.4), (24.0, 2.8)] {
            let size = Size::new(px, px);
            let (ink, ground) = (Color::BLACK, Color::WHITE);
            let ops = glyphs::ops(glyph, Point::ORIGIN, size, stroke, ink, ground);
            let widths: Vec<f32> = ops
                .filter_map(|op| match op {
                    Op::Stroke { width, .. } => Some(width),
                    Op::Fill { .. } => None,
                })
                .collect();
            assert_eq!(widths.len(), 8, "eight rays");
            for w in widths {
                assert!((w - want).abs() < 1e-5, "{px} px: {w} vs {want}");
            }
        }
    }

    /// `c` composited over the opaque `ground`.
    fn over(c: Color, ground: Color) -> Color {
        let a = c.a;
        Color::from_rgb(
            c.r * a + ground.r * (1.0 - a),
            c.g * a + ground.g * (1.0 - a),
            c.b * a + ground.b * (1.0 - a),
        )
    }

    /// `ink_2` on `chip` 5.67 L / 7.69 D, on `chip_hover` 5.05 / 6.69, on
    /// `chip_press` 4.50 / 5.72 — computed from the palette (alphas over the bar's ground first),
    /// each within 0.01 and at or above the mark floor 3.
    #[test]
    fn the_light_dark_pairs() {
        let cases = [
            (Mode::Light, [5.67, 5.05, 4.50]),
            (Mode::Dark, [7.69, 6.69, 5.72]),
        ];
        for (mode, want) in cases {
            let p = palette(mode);
            let ground = |c: Color| over(c, p.bar_bg);
            let ink = ground(p.ink_2);
            let fills = [p.bar_chip, p.chip_hover, p.bar_item_open_fill];
            for (fill, want) in fills.into_iter().zip(want) {
                let got = contrast(ink, ground(fill));
                assert!((got - want).abs() <= 0.01, "{mode:?}: {got:.3} vs {want}");
                assert!(got >= 3.0, "{mode:?}: {got:.3} under the floor");
            }
        }
    }

    /// `--sz-ld-x` 96 and `--sz-ld-w` 24 are the row's block x and width; `--sz-item-y`
    /// 3 / `--sz-item-h` 19 its rows, `BLOCK_ROWS`; `--sz-corner-mark` 12 the mark's box;
    /// `--sw-sun-ray` 1.4 `SUN_RAY`; the colour tokens the palette fields the drawing reads
    /// (`--c-chip` `bar_chip`, `--c-chip-hover` `chip_hover`, `--c-chip-press`
    /// `bar_item_open_fill`, `--c-ink-2` `ink_2`), both modes, at their `tokens.css` values.
    #[test]
    fn the_light_dark_constants() {
        let row = the_row();
        assert_eq!((row.block.x, row.block.width), (96.0, 24.0));
        assert_eq!(BLOCK_ROWS, (3.0, 21.0));
        let rows = (row.block.y, row.block.y + row.block.height - 1.0);
        assert_eq!(rows, BLOCK_ROWS);
        assert_eq!(LIGHT_DARK_MARK, 12.0);
        assert_eq!(SUN_RAY, 1.4);
        let hex = |c: Color| {
            let [r, g, b, a] = c.into_rgba8();
            assert_eq!(a, 255, "opaque");
            u32::from_be_bytes([0, r, g, b])
        };
        for (p, want) in [
            (LIGHT, [0xE8E3EE, 0xDDD6E6, 0xD2CADD, 0x5D5469]),
            (DARK, [0x1F1F1F, 0x2A2A2A, 0x353535, 0xB1B1B1]),
        ] {
            let got = [p.bar_chip, p.chip_hover, p.bar_item_open_fill, p.ink_2].map(hex);
            assert_eq!(got, want);
        }
    }

    /// A fresh product window at 1187 × 712 in `mode` with the pointer at `at`: its first frame.
    fn fresh_frame(mode: Mode, at: (f32, f32)) -> Vec<u8> {
        let mock = MockBackend::new(EqSnapshot::default());
        let app = SauceApp::new(Arc::new(mock)).with_mode(mode);
        let cursor = Some(Point::new(at.0, at.1));
        Window::new(app, DEFAULT, 1.0, cursor).screenshot()
    }

    /// The scene `id`'s app on a window at its size and scale, the pointer where it has it.
    fn scene_window(id: &str) -> (Window, Size) {
        let scenes = crate::scenes::all();
        let scene = scenes.iter().find(|s| s.id == id).expect("the scene");
        let w = Window::new(scene.app(), scene.size, scene.scale, scene.state.cursor);
        (w, scene.size)
    }

    /// A left click at `at` sent to `w`.
    fn click_on(w: &mut Window, at: (f32, f32)) {
        let position = Point::new(at.0, at.1);
        let _ = w.send(Event::Mouse(mouse::Event::CursorMoved { position }));
        let _ = w.send(Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        )));
        let _ = w.send(Event::Mouse(mouse::Event::ButtonReleased(
            mouse::Button::Left,
        )));
    }

    /// A click at (108, 12) through the app's routing flips the mode, and the
    /// next frame equals byte for byte a fresh app's in the other mode (from each mode); then the
    /// three cases: (1) a typed field open — the click closes it, the mode stays, the next click
    /// flips; (2) `shape-menu-open` — the click closes the menu, the mode stays, the next click
    /// flips; (3) `range-dropdown-open-empty` — the click closes the list and flips, and a lit
    /// Undo clicked under the same open list steps (the two take one route).
    #[test]
    fn one_press_flips_the_mode() {
        let width = DEFAULT.width as u32;
        for x in MODES {
            let mut r = Rig::product(DEFAULT, x, EqSnapshot::default());
            let _ = r.w.screenshot();
            r.click(ON);
            assert_eq!(r.mode(), other(x));
            let flipped = r.w.screenshot();
            let what = format!("{x:?} → {:?}: the next frame", other(x));
            assert_same(&flipped, &fresh_frame(other(x), ON), width, &what);
            assert_ne!(diff(&flipped, &fresh_frame(x, ON), width).0, 0, "{what}");
        }

        // (1) A typed field on the band panel (FREQ, as a double-click on its knob asks).
        let (mut w, size) = scene_window("bell-1k-plus6-selected");
        w.app.update(Message::Panel {
            knob: crate::panel::KnobId::Freq,
            action: crate::knob::KnobAction::RequestTextEntry,
            size,
        });
        assert!(w.app.entry().is_some(), "(1) the field opened");
        click_on(&mut w, ON);
        assert!(w.app.entry().is_none(), "(1) the field closed");
        assert_eq!(w.app.mode(), Mode::Dark, "(1) the mode stays");
        click_on(&mut w, ON);
        assert_eq!(w.app.mode(), Mode::Light, "(1) the next click flips");

        // (2) The shape menu.
        let (mut w, _) = scene_window("shape-menu-open");
        assert!(w.app.menus().open().is_some(), "(2) the menu is open");
        click_on(&mut w, ON);
        assert!(w.app.menus().open().is_none(), "(2) the menu closed");
        assert_eq!(w.app.mode(), Mode::Dark, "(2) the mode stays");
        click_on(&mut w, ON);
        assert_eq!(w.app.mode(), Mode::Light, "(2) the next click flips");

        // (3) The range list: it closes and the mode flips.
        let (mut w, _) = scene_window("range-dropdown-open-empty");
        assert!(w.app.range_menu().is_open(), "(3) the list is open");
        click_on(&mut w, ON);
        assert!(!w.app.range_menu().is_open(), "(3) the list closed");
        assert_eq!(w.app.mode(), Mode::Light, "(3) and the mode flipped");
        // A lit Undo under the same open list steps.
        let mut r = Rig::dark(DEFAULT);
        r.w.app.update(Message::DisplayRange(DisplayRange::Db6));
        assert!(r.w.app.bar_state().can_undo);
        r.w.app
            .update(Message::RangeMenu(crate::menus::range::Event::Open));
        assert!(r.w.app.range_menu().is_open());
        r.click(centre_of(Content::Icon(Icon::Undo), DEFAULT));
        assert!(!r.w.app.range_menu().is_open(), "(3) Undo: the list closed");
        let range = r.w.app.state().snapshot.display_range;
        assert_eq!(range, DisplayRange::Db12, "(3) Undo: it stepped");
    }

    /// How a surface opens on a rig.
    type Open = fn(&mut Rig);
    /// Whether a surface is open on an app.
    type IsOpen = fn(&SauceApp) -> bool;

    fn typed(r: &mut Rig) {
        let size = r.size;
        r.w.app.update(Message::Panel {
            knob: crate::panel::KnobId::Freq,
            action: crate::knob::KnobAction::RequestTextEntry,
            size,
        });
    }

    fn shape_menu(r: &mut Rig) {
        let (button, size) = (crate::panel::PanelButton::Shape, r.size);
        r.w.app.update(Message::PanelButton { button, size });
    }

    fn slope_menu(r: &mut Rig) {
        let (button, size) = (crate::panel::PanelButton::Slope, r.size);
        r.w.app.update(Message::PanelButton { button, size });
    }

    fn range_list(r: &mut Rig) {
        let open = crate::menus::range::Event::Open;
        r.w.app.update(Message::RangeMenu(open));
    }

    /// The background menu, by a right click on the empty plot through the window.
    fn right_click_menu(r: &mut Rig) {
        let _ = r.click_with((600.0, 400.0), mouse::Button::Right);
    }

    fn help_menu(r: &mut Rig) {
        r.w.app.update(Message::OpenHelp);
    }

    fn size_list(r: &mut Rig) {
        let grip = crate::menus::window_size::Opener::Grip;
        r.w.app.update(Message::OpenWindowSize(grip));
    }

    /// A drawer opened by a click on its value, its fade-in run out a second later.
    fn drawer(r: &mut Rig, which: Which) {
        let at = Instant::now();
        r.w.app
            .update(Message::HoverPanel(Panel::Click { which, at }));
        let at = at + Duration::from_secs(1);
        r.w.app.update(Message::HoverPanel(Panel::Tick { at }));
    }

    fn analyzer_drawer(r: &mut Rig) {
        drawer(r, Which::Analyzer);
    }

    fn output_drawer(r: &mut Rig) {
        drawer(r, Which::Output);
    }

    /// B5's surfaces: their names, how each opens and whether it is open.
    fn surfaces() -> [(&'static str, Open, IsOpen); 9] {
        let entry: IsOpen = |a| a.entry().is_some();
        let menu: IsOpen = |a| a.menus().open().is_some();
        let list: IsOpen = |a| a.range_menu().is_open();
        let context: IsOpen = |a| a.context_menu().is_open();
        let panel: IsOpen = |a| a.bar_look().panel.is_some();
        [
            ("the typed field", typed, entry),
            ("the shape menu", shape_menu, menu),
            ("the slope menu", slope_menu, menu),
            ("the range list", range_list, list),
            ("the right-click menu", right_click_menu, context),
            ("the Help menu", help_menu, context),
            ("the window-size list", size_list, context),
            ("the analyzer drawer", analyzer_drawer, panel),
            ("the output drawer", output_drawer, panel),
        ]
    }

    /// B5 (rev-ld `mode_button_as_a_bar_item_under_other_surfaces`): under each surface that can be
    /// open, a click on the button at (108, 12) has the same outcome as a click on a lit Undo —
    /// whether the surface is still open, and whether the button acted (the mode flipped) as Undo
    /// acted (one step back). One bell selected and one undo step (a range change) before the
    /// surface opens.
    #[test]
    fn mode_button_as_a_bar_item_under_other_surfaces() {
        let setup = |open: Open| {
            let mut r = Rig::product(DEFAULT, Mode::Dark, with_bands(&[bell(6.0)]));
            let band = sauceeq_dsp::band::BandId::new(0).expect("B1");
            r.w.app.state_mut().select_only(band);
            r.w.app.update(Message::DisplayRange(DisplayRange::Db6));
            assert!(r.w.app.bar_state().can_undo, "one undo step");
            open(&mut r);
            r
        };
        let undo = centre_of(Content::Icon(Icon::Undo), DEFAULT);
        for (name, open, is_open) in surfaces() {
            let mut r = setup(open);
            assert!(is_open(&r.w.app), "{name}: opened");
            r.click(undo);
            let stepped = r.w.app.state().snapshot.display_range == DisplayRange::Db12;
            let undo_outcome = (is_open(&r.w.app), stepped);

            let mut r = setup(open);
            r.click(ON);
            let flipped = r.mode() == Mode::Light;
            let button_outcome = (is_open(&r.w.app), flipped);
            assert_eq!(
                button_outcome, undo_outcome,
                "{name}: (still open, acted) — the button's vs a lit Undo's"
            );
        }
    }

    /// rev-ld item 5 / a2 item 4 (`mode_flip_changes_the_mode_only`): the flip changes the
    /// mode and nothing else — no backend call, no undo state; the snapshot, the selection, the
    /// A / B slots, the preset name and the open drawer unchanged — by the message and by a click.
    #[test]
    fn mode_flip_changes_the_mode_only() {
        let mut r = Rig::product(DEFAULT, Mode::Dark, with_bands(&[bell(6.0)]));
        let band = sauceeq_dsp::band::BandId::new(0).expect("B1");
        r.w.app.state_mut().select_only(band);
        r.w.app.update(Message::DisplayRange(DisplayRange::Db6));
        analyzer_drawer(&mut r);
        let calls = r.mock.calls().len();
        let seen = |a: &SauceApp| {
            (
                a.state().clone(),
                a.bar_state(),
                a.preset_label().to_owned(),
                a.bar_look(),
            )
        };
        let was = seen(&r.w.app);
        assert!(was.3.panel.is_some(), "the drawer is open");
        r.w.app.update(Message::FlipMode);
        assert_eq!(r.mode(), Mode::Light);
        assert_eq!(seen(&r.w.app), was, "only the mode changed");
        assert_eq!(r.mock.calls().len(), calls, "no backend call");

        let mut r = Rig::dark(DEFAULT);
        let was = seen(&r.w.app);
        r.click(ON);
        assert_eq!(r.mode(), Mode::Light);
        assert_eq!(seen(&r.w.app), was, "a click: only the mode changed");
        assert!(r.mock.calls().is_empty(), "a click: no backend call");
    }

    /// After a flip, the pointer moved off
    /// the button (part c's highlight would animate otherwise) and nothing else animating, the app
    /// asks for no frame of its own, and frames 50 and 100 ms later equal the first frame after.
    #[test]
    fn light_dark_does_not_animate() {
        let width = DEFAULT.width as u32;
        for x in MODES {
            let mut r = Rig::product(DEFAULT, x, EqSnapshot::default());
            let _ = r.w.screenshot();
            assert!(!r.w.app.animating(), "{x:?}: nothing animating before");
            r.click(ON);
            r.to((250.0, 12.0));
            assert!(!r.w.app.animating(), "{x:?}: the flip schedules no frame");
            let first = r.w.screenshot();
            for later in [50, 100] {
                let at = Instant::now() + Duration::from_millis(later);
                r.w.app.update(Message::Tick(at));
                let frame = r.w.screenshot();
                assert_same(&frame, &first, width, &format!("{x:?}: + {later} ms"));
            }
        }
    }

    use iced::window::RedrawRequest as Redraw;

    /// The product bars (undo lit) driven by `Bars::update` alone: the pointer on `at`, frames at
    /// 0 … 140 ms, then on the plot, frames to 600 ms; per frame, `key`'s α and the request.
    fn pointed_path(at: (f32, f32), key: Content, t0: Instant) -> Vec<(f32, Redraw)> {
        use crate::bar::{BarLook, BarState, Bars, BarsState, Output, Surface};
        use iced::widget::canvas;
        let state = BarState {
            can_undo: true,
            ..BarState::default()
        };
        let name: Arc<str> = Arc::from(crate::preset::BUILT_IN);
        let look = BarLook::default();
        let bars = Bars(
            state,
            Output::default(),
            name,
            &Regions::PRODUCT,
            look,
            Surface::default(),
        );
        let mut s = BarsState::default();
        let bounds = Rectangle::with_size(DEFAULT);
        let send = |s: &mut BarsState, cursor: mouse::Cursor, e: Event| {
            let action = canvas::Program::<Message>::update(&bars, s, &e, bounds, cursor);
            action.map_or(Redraw::Wait, |a| a.into_inner().1)
        };
        let to = |s: &mut BarsState, (x, y): (f32, f32)| {
            let position = Point::new(x, y);
            let cursor = mouse::Cursor::Available(position);
            let _ = send(
                s,
                cursor,
                Event::Mouse(mouse::Event::CursorMoved { position }),
            );
            cursor
        };
        let mut cursor = to(&mut s, at);
        let mut seen = Vec::new();
        for t in [0, 30, 60, 100, 140, 300, 340, 390, 440, 540, 600] {
            if t == 140 {
                cursor = to(&mut s, (600.0, 300.0));
            }
            let now = t0 + Duration::from_millis(t);
            let frame = Event::Window(iced::window::Event::RedrawRequested(now));
            let asked = send(&mut s, cursor, frame);
            seen.push((s.clock().alpha(key), asked));
        }
        seen
    }

    /// The mode button pointed at (rev-ld `pointed_at_is_a_bar_items`; part c):
    /// on the same pointer path the button's α and frame requests equal a lit undo's, frame for
    /// frame (in, held, out). With the pointer resting on the button at α 1, a click flips the
    /// mode and the block shows the new palette's `chip_hover` on the first frame after and 0.2 s
    /// later: no fade, no restart (review condition 17).
    #[test]
    fn pointed_at_is_a_bar_items() {
        let undo = Content::Icon(Icon::Undo);
        let ld = Content::Icon(Icon::LightDark);
        let t0 = Instant::now();
        let button = pointed_path(ON, ld, t0);
        assert_eq!(button, pointed_path(centre_of(undo, DEFAULT), undo, t0));
        let alphas: Vec<f32> = button
            .iter()
            .map(|&(a, _)| (a * 1e4).round() / 1e4)
            .collect();
        let want = [0.0, 0.3, 0.6, 1.0, 1.0, 1.0, 1.0, 0.75, 0.5, 0.0, 0.0];
        assert_eq!(alphas, want, "in 0.10 s, held 0.20 s, out 0.20 s");
        let probes = [(98, 12), (117, 12)];
        for x in MODES {
            let mut r = Rig::product(DEFAULT, x, EqSnapshot::default());
            r.to(ON);
            let _ = r.w.screenshot();
            let full = crate::bar::highlight::fixed_instant() + Duration::from_secs(1);
            let _ =
                r.w.send(Event::Window(iced::window::Event::RedrawRequested(full)));
            let lit = r.w.screenshot();
            for at in probes {
                let c = Rig::pixel(&lit, DEFAULT, at);
                assert!(
                    within(c, palette(x).chip_hover, 1),
                    "{x:?} {at:?}: lit {c:?}"
                );
            }
            assert_eq!(flips(&r.click(ON)), 1, "{x:?}: one flip");
            let y = other(x);
            assert_eq!(r.mode(), y, "{x:?}: flipped");
            let first = r.w.screenshot();
            let later = full + Duration::from_millis(200);
            let _ =
                r.w.send(Event::Window(iced::window::Event::RedrawRequested(later)));
            let held = r.w.screenshot();
            for (frame, when) in [(&first, "first frame"), (&held, "+0.2 s")] {
                for at in probes {
                    let c = Rig::pixel(frame, DEFAULT, at);
                    let what = format!("{x:?} → {y:?} {at:?}, {when}: {c:?}");
                    assert!(within(c, palette(y).chip_hover, 1), "{what}");
                }
            }
        }
    }

    /// The grip review's m4 (the mode change rule in its terms, for the grip's highlight): the pointer resting
    /// on the grip beside its mark, the grip lit (α 1), the mode changed (`set_mode`) — the next
    /// frame equals, byte for byte, a fresh window drawn in the new mode with the grip lit at the
    /// same point, and the grip's rectangle is the new palette's `chip_hover`.
    #[test]
    fn the_lit_grip_takes_the_new_mode() {
        let grip = crate::menus::window_size::grip(&Regions::PRODUCT, DEFAULT).expect("a grip");
        let at = (grip.x + grip.width - 1.5, grip.y + grip.height - 1.5);
        // Inside the rectangle, clear of the mark and of the rounded corner.
        let probe = (grip.x as u32 + 2, grip.y as u32 + 18);
        let lit = |mode: Mode| {
            let mut r = Rig::product(DEFAULT, mode, EqSnapshot::default());
            let _ = r.to(at);
            let _ = r.w.screenshot();
            let full = crate::bar::highlight::fixed_instant() + Duration::from_secs(1);
            let _ =
                r.w.send(Event::Window(iced::window::Event::RedrawRequested(full)));
            r
        };
        for x in MODES {
            let y = other(x);
            let mut r = lit(x);
            let before = Rig::pixel(&r.w.screenshot(), DEFAULT, probe);
            assert!(
                within(before, palette(x).chip_hover, 1),
                "{x:?}: lit {before:?}"
            );
            r.w.app.set_mode(y);
            let flipped = r.w.screenshot();
            let fresh = lit(y).w.screenshot();
            let what = format!("the lit grip, {x:?} → {y:?}");
            assert_same(&flipped, &fresh, DEFAULT.width as u32, &what);
            let after = Rig::pixel(&flipped, DEFAULT, probe);
            assert!(within(after, palette(y).chip_hover, 1), "{what}: {after:?}");
        }
    }

    /// B7, the scene hook: `ld-button-pressed` holds its press where its pointer is, on the
    /// button, and passes `Scene::check`; a held press with no pointer, or away from it, is
    /// refused; every other scene holds none (the harness sends them what it always sent).
    #[test]
    fn mode_button_held_press_scene() {
        let scenes = crate::scenes::all();
        let scene = scenes.iter().find(|s| s.id == "ld-button-pressed");
        let scene = scene.expect("the scene").clone();
        let at = Point::new(ON.0, ON.1);
        assert_eq!(scene.state.held_press, Some(at));
        assert_eq!(scene.state.cursor, Some(at));
        assert_eq!(scene.regions, &Regions::PRODUCT);
        assert_eq!(scene.check(), Ok(()));
        let mut no_pointer = scene.clone();
        no_pointer.state.cursor = None;
        assert!(no_pointer.check().is_err(), "a press with no pointer");
        let mut elsewhere = scene.clone();
        elsewhere.state.cursor = Some(Point::new(ON.0 + 1.0, ON.1));
        assert!(elsewhere.check().is_err(), "a press away from the pointer");
        let held = scenes.iter().filter(|s| s.state.held_press.is_some());
        let ids: Vec<&str> = held.map(|s| s.id).collect();
        assert_eq!(
            ids,
            [
                "ld-button-pressed",
                "analyzer-panel-pre-pressed",
                "output-panel-phase-pressed"
            ]
        );
    }

    /// The texts the bars draw in a frame of a fresh product window in `mode`.
    fn texts_drawn(mode: Mode) -> Vec<drawn_texts::Drawn> {
        let mut r = Rig::product(DEFAULT, mode, EqSnapshot::default());
        drawn_texts::capture(|| {
            let _ = r.w.screenshot();
        })
    }

    /// The button's drawing has no text — no
    /// text the bars draw is anchored on its block, in either mode (its mark is a glyph).
    #[test]
    fn the_button_shows_no_text() {
        let block = the_row().block_rect(DEFAULT);
        for mode in MODES {
            let texts = texts_drawn(mode);
            assert!(!texts.is_empty(), "{mode:?}: the bars' texts are captured");
            let on = texts.iter().filter(|t| block.contains(t.at)).count();
            assert_eq!(on, 0, "{mode:?}: {texts:?}");
        }
    }

    /// The hint is not on
    /// main yet (re-pin 11), so "light mode" and "dark mode" (any case) appear nowhere in the texts
    /// the bars draw, in either mode — the button shows a mark, no words.
    #[test]
    fn mode_words_stay_off_the_bars() {
        for mode in MODES {
            for t in texts_drawn(mode) {
                let lower = t.content.to_lowercase();
                let named = lower.contains("light mode") || lower.contains("dark mode");
                assert!(!named, "{mode:?}: {:?}", t.content);
            }
        }
    }
}
