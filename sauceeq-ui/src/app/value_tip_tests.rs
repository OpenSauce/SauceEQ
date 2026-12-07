//! The value tooltip through the app (issue #36): the output knob and the Depth slider, on the
//! product rig with real iced events and frames at instants.
//!
//! "Shown": the block's `--c-tip` at a block-only pixel of the placed rectangle (3 px in, row
//! 17: clear of both text lines and the corners) and `value_tip` returning that tooltip. "None"
//! before the arrival: that pixel as the frame without a tooltip drew it (`value_tip` reads no
//! clock); everywhere else: no `--c-tip` there and `value_tip` `None`.

use std::time::{Duration, Instant};

use iced::{Event, Point, Rectangle, Size, mouse, window};
use sauceeq_dsp::band::{BandParams, Slope};

use super::{Message, SauceApp};
use crate::backend::{BandSlot, Call, EqSnapshot, OutputParam, ParamId, ParamValue};
use crate::hoverpanel::{Control, Event as Panel, Phase, Which};
use crate::panel::KnobId;
use crate::regions::Regions;
use crate::smoke_tests::reset_and_slope_wheel::{low_cut, notch, slope_text};
use crate::smoke_tests::{Rig, rgb, rig_selected_by};
use crate::theme;
use crate::widgets::tooltip::{Target, place};

const BIG: Size = Size::new(1187.0, 712.0);
const SMALL: Size = Size::new(920.0, 384.0);
const GAIN: ParamId = ParamId::Output(OutputParam::Gain);
const DEPTH: ParamId = ParamId::Output(OutputParam::GainScale);

fn product(snapshot: EqSnapshot) -> Rig {
    theme::load_fonts();
    Rig::with_regions(snapshot, &Regions::PRODUCT)
}

/// The drawer `which` opened and its fade run out (the hint tests' helper).
fn open_drawer(app: &mut SauceApp, which: Which) {
    static OPENINGS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = OPENINGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let at = crate::bar::highlight::fixed_instant() + Duration::from_secs(3600 + 10 * n);
    app.update(Message::HoverPanel(Panel::Click { which, at }));
    let at = at + Duration::from_secs(1);
    app.update(Message::HoverPanel(Panel::Tick { at }));
}

/// The product rig with the output drawer open.
fn drawer_rig() -> Rig {
    let mut rig = product(EqSnapshot::default());
    open_drawer(&mut rig.app, Which::Output);
    assert_eq!(rig.app.hover.panels().phase(Which::Output), Phase::Shown);
    rig
}

/// `control`'s press area at `window` on the product layout.
fn area(control: Control, window: Size) -> Rectangle {
    control
        .rect(&Regions::PRODUCT, window)
        .expect("a drawer control")
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle::new(Point::new(x, y), Size::new(w, h))
}

/// The frame clock's base for one test: far past the rig's fixed instant.
fn t0() -> Instant {
    crate::bar::highlight::fixed_instant() + Duration::from_secs(60)
}

fn ms(t: Instant, n: u64) -> Instant {
    t + Duration::from_millis(n)
}

/// A frame at `t`, as the shell sends it.
fn frame_at(rig: &mut Rig, t: Instant) {
    rig.send_event(Event::Window(window::Event::RedrawRequested(t)));
}

/// The drawn pixel at block-only spot of `block` (3 px in, row 17).
fn spot(rig: &mut Rig, block: Rectangle) -> [i32; 3] {
    let img = rig.frame();
    rgb(&img, ((block.x + 3.0) as u32, (block.y + 17.0) as u32))
}

/// `--c-tip` as 8-bit channels.
fn c_tip() -> [i32; 3] {
    let c = theme::palette().tooltip_bg_bottom;
    [c.r, c.g, c.b].map(|v| (v * 255.0).round() as i32)
}

fn is_tip(px: [i32; 3]) -> bool {
    px.iter().zip(c_tip()).all(|(g, w)| (g - w).abs() <= 2)
}

/// The tooltip `value_tip` gives with the pointer at `at`: (title, value, rectangle).
fn tip(app: &SauceApp, at: Option<Point>) -> Option<(String, String, Rectangle)> {
    let (t, r) = app.value_tip(at, BIG)?;
    Some((t.title, t.value.expect("a value"), r))
}

fn centre(r: Rectangle) -> Point {
    r.center()
}

/// Shown: `--c-tip` at the block's spot and `value_tip` that tooltip at `block`.
fn assert_shown(rig: &mut Rig, at: Option<Point>, block: Rectangle, what: &str) {
    assert!(
        is_tip(spot(rig, block)),
        "{what}: no block drawn at {block:?}"
    );
    let got = tip(&rig.app, at).unwrap_or_else(|| panic!("{what}: value_tip None"));
    assert_eq!(got.2, block, "{what}: the place");
}

/// None: no `--c-tip` at `block`'s spot and `value_tip` `None`.
fn assert_none(rig: &mut Rig, at: Option<Point>, block: Rectangle, what: &str) {
    assert!(
        !is_tip(spot(rig, block)),
        "{what}: a block drawn at {block:?}"
    );
    assert_eq!(tip(&rig.app, at), None, "{what}: value_tip");
}

fn gain_now(rig: &Rig) -> String {
    super::value_tip::gain_text(rig.app.state().snapshot.output.gain_db)
}

fn depth_now(rig: &Rig) -> String {
    super::value_tip::depth_text(rig.app.state().snapshot.output.gain_scale)
}

/// The output knob and Depth: nothing 40 ms after the arrival's frame (the pixel as the frame
/// without a tooltip drew it), shown at 150 ms at their places with their titles and values.
#[test]
fn knob_and_depth_arrive_after_50_ms_at_their_places() {
    let cases = [
        (
            Control::OutputKnob,
            rect(941.0, 91.0, 92.0, 34.0),
            "Output gain",
            "0.00 dB",
        ),
        (
            Control::Depth,
            rect(976.5, 65.0, 92.0, 34.0),
            "Depth",
            "100.0%",
        ),
    ];
    for (control, block, title, value) in cases {
        let mut rig = drawer_rig();
        let p = centre(area(control, BIG));
        rig.move_to(p.x, p.y);
        let t = t0();
        frame_at(&mut rig, t);
        let before = spot(&mut rig, block);
        assert!(!is_tip(before), "{control:?}: none at the arrival");
        frame_at(&mut rig, ms(t, 40));
        assert_eq!(spot(&mut rig, block), before, "{control:?}: none at 40 ms");
        frame_at(&mut rig, ms(t, 150));
        assert_shown(&mut rig, Some(p), block, &format!("{control:?} at 150 ms"));
        let got = tip(&rig.app, Some(p)).expect("shown");
        assert_eq!((got.0.as_str(), got.1.as_str()), (title, value));
    }
}

/// The texts through the app, the host setting each value.
#[test]
fn the_texts_follow_host_values() {
    let mut rig = drawer_rig();
    let knob = Some(centre(area(Control::OutputKnob, BIG)));
    let depth = Some(centre(area(Control::Depth, BIG)));
    let gains = [
        (36.0, "+36.00 dB"),
        (-9.72, "-9.72 dB"),
        (-10.08, "-10.08 dB"),
        (-21.6, "-21.60 dB"),
        (-100.0, "-INF dB"),
        (f64::NEG_INFINITY, "-INF dB"),
    ];
    for (db, want) in gains {
        assert!(rig.mock.host_set(GAIN, ParamValue::Float(db)), "{db}");
        rig.app.update(Message::HostChanged);
        let got = tip(&rig.app, knob).expect("the knob's");
        assert_eq!(
            (got.0.as_str(), got.1.as_str()),
            ("Output gain", want),
            "{db}"
        );
    }
    let depths = [
        (2.0, "200.0%"),
        (1.3333, "133.3%"),
        (0.505, "50.50%"),
        (0.0, "0.000%"),
    ];
    for (scale, want) in depths {
        assert!(
            rig.mock.host_set(DEPTH, ParamValue::Float(scale)),
            "{scale}"
        );
        rig.app.update(Message::HostChanged);
        let got = tip(&rig.app, depth).expect("Depth's");
        assert_eq!((got.0.as_str(), got.1.as_str()), ("Depth", want), "{scale}");
    }
}

/// The tooltip shown on `control` with the pointer at its centre, its arrival's frame at `t`;
/// returns the centre and the block.
fn shown_at(rig: &mut Rig, control: Control, t: Instant) -> (Point, Rectangle) {
    let p = centre(area(control, BIG));
    rig.move_to(p.x, p.y);
    frame_at(rig, t);
    frame_at(rig, ms(t, 150));
    let block = tip(&rig.app, Some(p)).expect("shown").2;
    assert_shown(rig, Some(p), block, &format!("{control:?}"));
    (p, block)
}

/// [`shown_at`] at the test clock's base.
fn shown_on(rig: &mut Rig, control: Control) -> (Point, Rectangle) {
    shown_at(rig, control, t0())
}

/// A knob turn: the value follows each move; held off the disc it stays, same place, same value;
/// the release there takes it in that frame.
#[test]
fn a_knob_drag_keeps_it_and_its_value_follows() {
    let mut rig = drawer_rig();
    let (p, block) = shown_on(&mut rig, Control::OutputKnob);
    rig.press();
    for step in 1..=3 {
        let at = Point::new(p.x, p.y - 10.0 * step as f32);
        rig.move_to(at.x, at.y);
        let got = tip(&rig.app, Some(at)).expect("held");
        assert_eq!(got.1, gain_now(&rig), "after move {step}");
    }
    assert_ne!(gain_now(&rig), "0.00 dB", "the knob turned");
    let held = gain_now(&rig);
    let off = Point::new(p.x - 150.0, p.y - 30.0);
    rig.move_to(off.x, off.y);
    assert!(!area(Control::OutputKnob, BIG).contains(off));
    assert_shown(&mut rig, Some(off), block, "held off the disc");
    assert_eq!(
        tip(&rig.app, Some(off)).expect("held").1,
        held,
        "value unchanged"
    );
    rig.release();
    assert_none(&mut rig, Some(off), block, "released off the disc");
}

/// A Depth drag: the same, 60 px right, then off the well.
#[test]
fn a_depth_drag_keeps_it_and_its_value_follows() {
    let mut rig = drawer_rig();
    let (p, block) = shown_on(&mut rig, Control::Depth);
    rig.press();
    for step in 1..=3 {
        let at = Point::new(p.x + 20.0 * step as f32, p.y);
        rig.move_to(at.x, at.y);
        let got = tip(&rig.app, Some(at)).expect("held");
        assert_eq!(got.1, depth_now(&rig), "after move {step}");
    }
    assert_ne!(depth_now(&rig), "100.0%", "Depth moved");
    let held = depth_now(&rig);
    let off = Point::new(p.x + 60.0, p.y + 60.0);
    rig.move_to(off.x, off.y);
    assert!(!area(Control::Depth, BIG).contains(off));
    assert_shown(&mut rig, Some(off), block, "held off the well");
    assert_eq!(
        tip(&rig.app, Some(off)).expect("held").1,
        held,
        "value unchanged"
    );
    rig.release();
    assert_none(&mut rig, Some(off), block, "released off the well");
}

/// A window leave with the knob's press held keeps it; a leave with no press takes it at once.
#[test]
fn a_leave_keeps_it_while_held_and_takes_it_otherwise() {
    let mut rig = drawer_rig();
    let (p, block) = shown_on(&mut rig, Control::OutputKnob);
    rig.press();
    rig.send(mouse::Event::CursorLeft);
    assert_shown(&mut rig, None, block, "left the window, held");
    rig.release();
    assert_none(&mut rig, None, block, "released out of the window");
    let (_, block) = shown_at(&mut rig, Control::OutputKnob, ms(t0(), 1000));
    assert_eq!(block, tip(&rig.app, Some(p)).expect("shown").2);
    rig.send(mouse::Event::CursorLeft);
    assert_none(&mut rig, None, block, "a leave, no press");
}

/// A wheel notch on the knob with the tooltip shown: the value text follows in the next frame.
#[test]
fn a_wheel_notch_shows_at_once() {
    let mut rig = drawer_rig();
    let (p, block) = shown_on(&mut rig, Control::OutputKnob);
    notch(&mut rig, 1.0);
    assert_ne!(gain_now(&rig), "0.00 dB", "the notch turned the knob");
    assert_shown(&mut rig, Some(p), block, "after the notch");
    assert_eq!(tip(&rig.app, Some(p)).expect("shown").1, gain_now(&rig));
}

/// A press 20 ms after the arrival, held: shown at 150 ms.
#[test]
fn a_press_before_the_arrival_keeps_it_coming() {
    let mut rig = drawer_rig();
    let p = centre(area(Control::OutputKnob, BIG));
    rig.move_to(p.x, p.y);
    let t = t0();
    frame_at(&mut rig, t);
    frame_at(&mut rig, ms(t, 20));
    rig.press();
    frame_at(&mut rig, ms(t, 150));
    assert_shown(
        &mut rig,
        Some(p),
        rect(941.0, 91.0, 92.0, 34.0),
        "pressed at 20 ms",
    );
}

/// One used band with `params`.
fn one_band(params: BandParams) -> EqSnapshot {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[0] = BandSlot {
        used: true,
        params,
        solo: false,
    };
    snapshot
}

/// Frames to 150 ms on the knob, the pointer at its centre: none.
fn none_on_the_knob(rig: &mut Rig, what: &str) {
    let p = centre(area(Control::OutputKnob, BIG));
    rig.move_to(p.x, p.y);
    let t = t0();
    frame_at(rig, t);
    frame_at(rig, ms(t, 150));
    assert_none(rig, Some(p), rect(941.0, 91.0, 92.0, 34.0), what);
}

/// None while the output field is open, while a menu is open, or with the drawer closed.
#[test]
fn none_while_a_field_or_a_menu_is_open_or_the_drawer_closed() {
    // The gain number double-clicked: its field opens; the pointer back on the disc.
    let mut rig = drawer_rig();
    let number = centre(area(Control::GainValue, BIG));
    rig.move_to(number.x, number.y);
    rig.double_click();
    assert!(rig.app.output_entry().is_some(), "the output field open");
    none_on_the_knob(&mut rig, "the output field open");

    // A band's right-click menu open, then the drawer.
    let params = BandParams::default();
    let mut rig = product(one_band(params));
    let (x, y) = rig.centre(&params);
    rig.move_to(x as f32 + 0.5, y as f32 + 0.5);
    rig.send(mouse::Event::ButtonPressed(mouse::Button::Right));
    rig.send(mouse::Event::ButtonReleased(mouse::Button::Right));
    assert!(rig.app.context_menu().current().is_some(), "the menu open");
    open_drawer(&mut rig.app, Which::Output);
    assert!(rig.app.keyboard_taken(), "the menu still open");
    assert_eq!(rig.app.hover.panels().phase(Which::Output), Phase::Shown);
    none_on_the_knob(&mut rig, "a menu open");

    // The drawer closed.
    let mut rig = product(EqSnapshot::default());
    none_on_the_knob(&mut rig, "the drawer closed");
}

/// The band knobs and the slope value keep their value lines: a 1 s rest on each, and a FREQ
/// drag, show no tooltip.
#[test]
fn none_on_the_band_knobs_and_the_slope_value() {
    let make: fn(EqSnapshot) -> Rig = product;
    let mut rig = rig_selected_by(make, &[low_cut(Slope::DbPerOct(12.0))]);
    let model = crate::panel::Model::of(rig.app.state()).expect("a panel");
    let o = crate::panel::widget::origin(&model, BIG, rig.app.regions()).expect("fits");
    let d = theme::KNOB_DISC_DIAMETER;
    let disc = |c: Point| rect(c.x - d / 2.0, c.y - d / 2.0, d, d);
    let mut spots: Vec<(String, Point, Rectangle)> = [KnobId::Freq, KnobId::Gain, KnobId::Q]
        .into_iter()
        .map(|k| {
            let c = k.centre_on(o, rig.app.regions());
            (format!("{k:?}"), c, disc(c))
        })
        .collect();
    let (sx, sy) = slope_text(&rig);
    spots.push((
        "slope".into(),
        Point::new(sx, sy),
        rect(sx - 20.0, sy - 8.0, 40.0, 16.0),
    ));
    for (what, c, control) in &spots {
        rig.move_to(c.x, c.y);
        let t = t0();
        frame_at(&mut rig, t);
        frame_at(&mut rig, ms(t, 150));
        frame_at(&mut rig, ms(t, 1000));
        let block = place(Target::Control(*control), BIG);
        assert_none(&mut rig, Some(*c), block, what);
    }
    // A FREQ drag.
    let (_, c, control) = spots[0].clone();
    let block = place(Target::Control(control), BIG);
    let before = rig.app.state().snapshot.bands[0].params.freq_hz;
    rig.move_to(c.x, c.y);
    rig.press();
    rig.move_to(c.x, c.y - 30.0);
    let t = t0();
    frame_at(&mut rig, ms(t, 2000));
    frame_at(&mut rig, ms(t, 2200));
    assert_ne!(
        rig.app.state().snapshot.bands[0].params.freq_hz,
        before,
        "it turned"
    );
    assert_none(
        &mut rig,
        Some(Point::new(c.x, c.y - 30.0)),
        block,
        "a FREQ drag",
    );
    rig.release();
}

/// At 920 × 384 the knob's tooltip is at 674, 91 and Depth's at 709.5, 65, both ≥ 4 px inside.
#[test]
fn the_places_at_920_by_384() {
    let mut app = drawer_rig().app;
    app.update(Message::Resized(SMALL));
    for (control, x, y) in [
        (Control::OutputKnob, 674.0, 91.0),
        (Control::Depth, 709.5, 65.0),
    ] {
        let p = centre(area(control, SMALL));
        let (_, r) = app.value_tip(Some(p), SMALL).expect("shown");
        assert_eq!(r, rect(x, y, 92.0, 34.0), "{control:?}");
        assert!(r.x >= 4.0 && r.y >= 4.0, "{control:?}");
        assert!(r.x + r.width <= SMALL.width - 4.0 && r.y + r.height <= SMALL.height - 4.0);
    }
}

/// The gain's host calls, as kinds.
fn gain_calls(rig: &Rig) -> Vec<char> {
    let kind = |c: &Call| match *c {
        Call::Begin(p) if p == GAIN => Some('b'),
        Call::Set(p, _) if p == GAIN => Some('s'),
        Call::End(p) if p == GAIN => Some('e'),
        _ => None,
    };
    rig.mock.calls().iter().filter_map(kind).collect()
}

/// The layer captures nothing: with the knob's tooltip shown a press on the disc turns it; with
/// Depth's shown, a press on its block's pixels over the disc reaches the disc.
#[test]
fn the_layer_takes_no_press() {
    let mut rig = drawer_rig();
    let (p, _) = shown_on(&mut rig, Control::OutputKnob);
    rig.mock.clear_calls();
    rig.press();
    rig.move_to(p.x, p.y - 20.0);
    rig.release();
    assert_eq!(gain_calls(&rig).first(), Some(&'b'), "the knob turned");
    assert_eq!(gain_calls(&rig).last(), Some(&'e'));

    let mut rig = drawer_rig();
    let (_, block) = shown_on(&mut rig, Control::Depth);
    let disc = area(Control::OutputKnob, BIG);
    let over = block
        .intersection(&disc)
        .expect("Depth's block over the disc");
    let at = over.center();
    rig.mock.clear_calls();
    rig.move_to(at.x, at.y);
    rig.press();
    rig.move_to(at.x, at.y - 20.0);
    rig.release();
    assert_eq!(
        gain_calls(&rig).first(),
        Some(&'b'),
        "the press reached the disc"
    );
}
