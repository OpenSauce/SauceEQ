//! The `?` menu's `Hints` and `Frequency readout` switches through the app (issue #66), on the
//! product rig with real iced events and frames at made-up instants (as the hint tests).
//!
//! - `Hints` off: no hint anywhere — a rest past `REST_MS` on a bar item or a knob draws nothing
//!   and starts nothing; a hint shown goes in the next frame; on again, the hint comes after its
//!   rest. The value tooltip is not a hint: it shows with `Hints` off.
//! - `Frequency readout` off: no readout at the pointer, the frequency labels it would knock out
//!   drawn as with no readout, the bars told no plate over the grip; the hover itself (band, part,
//!   preview, box) unchanged. On again, the readout shows after the next move.

use std::time::{Duration, Instant};

use iced::{Event, Point, Rectangle, Size, mouse, window};
use sauceeq_dsp::band::{BandParams, Shape};

use super::{Message, SauceApp};
use crate::backend::{BandSlot, DisplaySwitch, EqSnapshot, ParamBackend};
use crate::bar::hint::rest::REST_MS;
use crate::hoverpanel::{Control, Event as Panel, Phase, Which};
use crate::panel::KnobId;
use crate::regions::Regions;
use crate::smoke_tests::help_menu::{click_row, open_help_at};
use crate::smoke_tests::{Px, Rig, changed, rgb};
use crate::theme;

/// The rig's window.
const WINDOW: Size = crate::scenes::REFERENCE_SIZE;

/// A product rig on `snapshot`.
fn product(snapshot: EqSnapshot) -> Rig {
    theme::load_fonts();
    Rig::with_regions(snapshot, &Regions::PRODUCT)
}

/// One used band with `params`, band 1.
fn one_band(params: BandParams) -> EqSnapshot {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[0] = BandSlot {
        used: true,
        params,
        solo: false,
    };
    snapshot
}

/// A Bell at 1 kHz, + 9 dB.
fn bell() -> BandParams {
    BandParams {
        gain_db: 9.0,
        ..BandParams::default_for(Shape::Bell)
    }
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

/// The centre of the `?` item (`bar::layout::help_rect`).
fn help_item() -> (f32, f32) {
    let r = crate::bar::layout::help_rect(&Regions::PRODUCT, WINDOW);
    (r.center_x(), r.center_y())
}

/// `switch` flipped through the `?` menu: opened by a press on its item, its row clicked.
fn toggle(rig: &mut Rig, switch: DisplaySwitch) {
    open_help_at(rig, help_item());
    click_row(rig, switch);
    assert!(rig.app.context_menu().current().is_none(), "closed");
}

/// The pixels of `img` whose centre lies in `r`, as a list.
fn pixels_in(img: &[u8], r: Rectangle) -> Vec<[i32; 3]> {
    let (x0, y0) = (r.x.floor() as u32, r.y.floor() as u32);
    let (x1, y1) = (
        (r.x + r.width).ceil() as u32,
        (r.y + r.height).ceil() as u32,
    );
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .map(|p: Px| rgb(img, p))
        .collect()
}

/// How many pixels of `r` differ between `a` and `b`.
fn differing(a: &[u8], b: &[u8], r: Rectangle) -> usize {
    let (pa, pb) = (pixels_in(a, r), pixels_in(b, r));
    pa.iter().zip(&pb).filter(|(x, y)| x != y).count()
}

/// The pointer at `at` and left there past the rest: the frame after the move (the rest's
/// start) at `t`, then at `t` + 1400 ms and `t` + `REST_MS` + 100 ms. Returns the frames before
/// and after the rest.
fn rest_on(rig: &mut Rig, at: Point, t: Instant) -> (Vec<u8>, Vec<u8>) {
    rig.move_to(at.x, at.y);
    frame_at(rig, t);
    let before = rig.frame();
    frame_at(rig, ms(t, 1400));
    frame_at(rig, ms(t, REST_MS + 100));
    (before, rig.frame())
}

/// A control with a hint at `at` (asked with `Hints` on): its hint's block.
fn block_at(app: &SauceApp, at: Point) -> Rectangle {
    assert!(app.state().switches.hints, "asked with the hints on");
    let target = app.hint_target(at, WINDOW).expect("a control with a hint");
    app.hint_for(target, WINDOW).rect
}

/// The Freq knob's centre on the shown band panel.
fn freq_knob(app: &SauceApp) -> Point {
    let m = crate::panel::Model::of(app.state()).expect("a selected band");
    let o = crate::panel::widget::origin(&m, WINDOW, app.regions()).expect("the panel shown");
    KnobId::Freq.centre_on(o, app.regions())
}

/// `Hints` off through the `?` menu (stored through the backend): a rest past `REST_MS` on the
/// `?` item draws nothing where its hint goes, and no control has a hint; on again through the
/// menu, the same rest shows it.
#[test]
fn hints_off_no_hint_on_a_bar_item_and_on_again_after_the_rest() {
    let mut rig = product(EqSnapshot::default());
    let (x, y) = help_item();
    let at = Point::new(x, y);
    let block = block_at(&rig.app, at);
    toggle(&mut rig, DisplaySwitch::Hints);
    assert!(!rig.app.state().switches.hints, "off");
    assert!(!rig.mock.display_switches().hints, "stored");
    assert_eq!(rig.app.hint_target(at, WINDOW), None, "no target");
    // Away first, so the rest starts on the item.
    rig.move_to(x - 200.0, y + 300.0);
    let (before, after) = rest_on(&mut rig, at, t0());
    assert_eq!(
        differing(&before, &after, block),
        0,
        "nothing drawn past the rest"
    );
    toggle(&mut rig, DisplaySwitch::Hints);
    assert!(rig.app.state().switches.hints && rig.mock.display_switches().hints);
    rig.move_to(x - 200.0, y + 300.0);
    let t = ms(t0(), 10_000);
    rig.move_to(at.x, at.y);
    frame_at(&mut rig, t);
    let before = rig.frame();
    frame_at(&mut rig, ms(t, REST_MS - 100));
    assert_eq!(
        differing(&before, &rig.frame(), block),
        0,
        "none before the rest"
    );
    frame_at(&mut rig, ms(t, REST_MS + 100));
    let shown = differing(&before, &rig.frame(), block);
    assert!(
        shown >= 200,
        "on again: the hint after its rest ({shown} px)"
    );
}

/// `Hints` off: a rest on the Freq knob of a selected band draws nothing; a hint already shown
/// goes in the next frame when the switch goes off; on again, the rest shows it.
#[test]
fn hints_off_no_hint_on_a_knob_and_a_shown_one_goes() {
    let mut rig = product(one_band(bell()));
    let (x, y) = rig.centre(&bell());
    crate::smoke_tests::click_dot(&mut rig, (x as f32 + 0.5, y as f32 + 0.5));
    let knob = freq_knob(&rig.app);
    let block = block_at(&rig.app, knob);
    // Shown with the hints on.
    let (before, after) = rest_on(&mut rig, knob, t0());
    let shown = differing(&before, &after, block);
    assert!(
        shown >= 200,
        "the knob's hint with the hints on ({shown} px)"
    );
    // Off while shown: gone in the next frame.
    rig.app.state_mut().switches.hints = false;
    frame_at(&mut rig, ms(t0(), REST_MS + 200));
    assert_eq!(
        differing(&before, &rig.frame(), block),
        0,
        "gone in the next frame"
    );
    // A new rest with the hints off: nothing.
    rig.move_to(knob.x + 200.0, knob.y - 300.0);
    let (before, after) = rest_on(&mut rig, knob, ms(t0(), 10_000));
    assert_eq!(
        differing(&before, &after, block),
        0,
        "nothing past the rest"
    );
    assert_eq!(rig.app.hint_target(knob, WINDOW), None);
    // On again: after the rest.
    rig.app.state_mut().switches.hints = true;
    rig.move_to(knob.x + 200.0, knob.y - 300.0);
    let (before, after) = rest_on(&mut rig, knob, ms(t0(), 20_000));
    let shown = differing(&before, &after, block);
    assert!(shown >= 200, "on again after the rest ({shown} px)");
}

/// The drawer `which` opened and its fade run out (the hint tests' helper).
fn open_drawer(app: &mut SauceApp, which: Which) {
    let at = crate::bar::highlight::fixed_instant() + Duration::from_secs(3600);
    app.update(Message::HoverPanel(Panel::Click { which, at }));
    let at = at + Duration::from_secs(1);
    app.update(Message::HoverPanel(Panel::Tick { at }));
}

/// The value tooltip is not a hint: with `Hints` off, the output knob's tooltip still comes
/// (`value_tip` gives it and its block is drawn), while the knob has no hint.
#[test]
fn hints_off_keeps_the_value_tooltip() {
    let mut rig = product(EqSnapshot::default());
    open_drawer(&mut rig.app, Which::Output);
    assert_eq!(rig.app.hover.panels().phase(Which::Output), Phase::Shown);
    rig.app.state_mut().switches.hints = false;
    let knob = Control::OutputKnob
        .rect(&Regions::PRODUCT, WINDOW)
        .expect("the output knob")
        .center();
    rig.move_to(knob.x, knob.y);
    let t = t0();
    frame_at(&mut rig, t);
    let before = rig.frame();
    frame_at(&mut rig, ms(t, 150));
    let (tip, block) = rig.app.value_tip(Some(knob), WINDOW).expect("the tooltip");
    assert_eq!(tip.title, "Output gain");
    let drawn = differing(&before, &rig.frame(), block);
    assert!(drawn >= 200, "its block drawn ({drawn} px)");
    assert_eq!(rig.app.hint_target(knob, WINDOW), None, "no hint");
}

/// The label strip's rows, every column but those the grid's near tint may take with the
/// pointer at `pointer` (within 1 px of a minor line within `NEAR_REACH_PX` of its column: the
/// grid's own rule).
fn strip(img: &[u8], rig: &Rig, pointer: f32) -> Vec<[i32; 3]> {
    use crate::graph::draw::grid::{NEAR_REACH_PX, line_pixel, pointer_column};
    let layout = rig.layout();
    let s = layout.label_strip();
    let column = pointer_column(pointer);
    let near: Vec<f32> = layout
        .vertical_lines()
        .filter(|v| v.weight <= 1.0)
        .map(|v| line_pixel(v.x))
        .filter(|&line| (line - column).abs() < NEAR_REACH_PX)
        .collect();
    let tinted = |x: u32| near.iter().any(|&l| (x as f32 - l).abs() <= 1.0);
    let (top, rows) = (s.y as u32, s.height as u32);
    let cols: Vec<u32> = (0..WINDOW.width as u32).filter(|&x| !tinted(x)).collect();
    (top..top + rows)
        .flat_map(|y| cols.iter().map(move |&x| (x, y)))
        .map(|p| rgb(img, p))
        .collect()
}

/// `Frequency readout` off through the `?` menu: with the pointer over the empty display at
/// 1 kHz's column no readout is drawn and the label strip (the `900` and `1k` labels it knocks
/// out included) is the strip with no hover at all; the state's hover keeps its readout column
/// (the hover is unchanged), the drawn hover has none. On again: after the next move, the strip
/// with the readout as before.
#[test]
fn readout_off_draws_none_and_the_labels_stay() {
    let mut rig = product(EqSnapshot::default());
    let layout = rig.layout();
    let x = layout.pointer_x_of_freq(1000.0).floor() as f32;
    let y = layout.y_of_db(-6.0).round() as f32;
    // No hover: the pointer outside the window.
    rig.send(mouse::Event::CursorLeft);
    let none = rig.frame();
    assert_eq!(rig.app.state().hover, None);
    rig.move_to(x, y);
    let with = rig.frame();
    let hover_on = rig.app.state().hover.expect("a hover");
    assert!(
        hover_on.readout_x.is_some(),
        "the readout with the switch on"
    );
    let differs = strip(&with, &rig, x)
        .iter()
        .zip(&strip(&none, &rig, x))
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        differs >= 100,
        "the readout drawn in the strip: {differs} px"
    );
    toggle(&mut rig, DisplaySwitch::Readout);
    assert!(!rig.app.state().switches.readout && !rig.mock.display_switches().readout);
    rig.move_to(x, y);
    let off = rig.frame();
    assert_eq!(rig.app.state().hover, Some(hover_on), "the hover unchanged");
    let drawn = crate::graph::display_of(rig.app.state()).hover;
    assert_eq!(
        drawn.map(|h| h.readout_x),
        Some(None),
        "the drawn hover has none"
    );
    assert!(
        strip(&off, &rig, x) == strip(&none, &rig, x),
        "the strip as with no readout"
    );
    toggle(&mut rig, DisplaySwitch::Readout);
    assert!(rig.app.state().switches.readout && rig.mock.display_switches().readout);
    rig.move_to(x, y);
    let again = rig.frame();
    assert!(
        strip(&again, &rig, x) == strip(&with, &rig, x),
        "on again: the readout after the next move"
    );
}

/// `Frequency readout` off: the bars are told no plate over the grip at a pointer whose readout
/// plate reaches it with the switch on (found by walking left from the grip's right edge); on
/// again, the plate.
#[test]
fn readout_off_no_plate_over_the_grip() {
    let mut rig = product(EqSnapshot::default());
    let grip = crate::menus::window_size::grip(&Regions::PRODUCT, WINDOW).expect("a grip");
    let y = rig.layout().y_of_db(0.0).round() as f32;
    let right = (grip.x + grip.width) as i32;
    let x = (0..200)
        .map(|d| (right - d) as f32)
        .find(|&x| {
            rig.move_to(x, y);
            rig.app.bar_look().plate.is_some()
        })
        .expect("a pointer column whose plate reaches the grip");
    assert!(rig.app.bar_look().plate.is_some());
    rig.app.state_mut().switches.readout = false;
    rig.move_to(x, y);
    assert_eq!(rig.app.bar_look().plate, None, "off: no plate");
    assert!(rig.app.state().hover.is_some_and(|h| h.readout_x.is_some()));
    rig.app.state_mut().switches.readout = true;
    rig.move_to(x, y);
    assert!(rig.app.bar_look().plate.is_some(), "on again");
}

/// `Frequency readout` off leaves the rest of the hover alone: with the pointer on a band's dot
/// the frame is the frame with the switch on (band, fill, box; no readout on a dot either way);
/// with the pointer in the band's area the drawn hover is the state's but for the readout column.
#[test]
fn readout_off_keeps_the_band_hover() {
    let band = bell();
    let mut rig = product(one_band(band));
    let (dx, dy) = rig.centre(&band);
    let dot = (dx as f32 + 0.5, dy as f32 + 0.5);
    rig.move_to(dot.0, dot.1);
    let on = rig.frame();
    let hover = rig.app.state().hover.expect("on the dot");
    assert!(hover.band.is_some());
    rig.app.state_mut().switches.readout = false;
    rig.move_to(dot.0 + 0.25, dot.1);
    rig.move_to(dot.0, dot.1);
    assert_eq!(rig.app.state().hover, Some(hover));
    assert_eq!(
        changed(&on, &rig.frame()),
        0,
        "the frame on the dot unchanged"
    );
    // In the band's area: half way between 0 dB and the dot, 30 px right of it.
    let zero = rig.layout().y_of_db(0.0) as f32;
    let area = (dot.0 + 30.0, (zero + dot.1) / 2.0);
    rig.app.state_mut().switches.readout = true;
    rig.move_to(area.0, area.1);
    let state = rig.app.state().hover.expect("in the band's area");
    assert!(
        state.band.is_some() && state.readout_x.is_some(),
        "{state:?}"
    );
    let drawn_on = crate::graph::display_of(rig.app.state()).hover;
    rig.app.state_mut().switches.readout = false;
    rig.move_to(area.0, area.1);
    assert_eq!(
        rig.app.state().hover,
        Some(state),
        "the state's hover unchanged"
    );
    let drawn_off = crate::graph::display_of(rig.app.state()).hover;
    let want = drawn_on.map(|h| crate::model::Hover {
        readout_x: None,
        ..h
    });
    assert_eq!(drawn_off, want, "band, part, preview kept; no readout");
}
