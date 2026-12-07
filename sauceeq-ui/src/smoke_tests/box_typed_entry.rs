//! Typed fields on the parameter box, opened by a double-click on a value of the box or on a dot,
//! through iced at 1187 × 712 on the product layout: real mouse and keyboard events into the live
//! widget tree, every published message through `SauceApp::update`.

use iced::event::Status::Captured;
use iced::keyboard::{self, key};
use sauceeq_dsp::band::BandId;

use super::typed_entry::{field, id, left, named, send_status, type_text};
use super::*;
use crate::entry;
use crate::param_display::input::Target;
use crate::param_display::layout::Field;
use crate::widgets::entry_logic::FieldId;
use crate::widgets::text_entry::{Mark, Shown};

/// A product rig holding `bands` (used, in slots 1, 2, …), nothing selected.
fn rig_of(bands: &[BandParams]) -> Rig {
    let mut snapshot = EqSnapshot::default();
    for (slot, &params) in snapshot.bands.iter_mut().zip(bands) {
        let (used, solo) = (true, false);
        *slot = BandSlot { used, params, solo };
    }
    Rig::product_with(snapshot)
}

/// A Bell at `freq_hz`, 0 dB, Q 1.
fn bell(freq_hz: f64) -> BandParams {
    BandParams {
        freq_hz,
        ..BandParams::default_for(Shape::Bell)
    }
}

/// `band`'s values now.
fn params(rig: &Rig, band: BandId) -> BandParams {
    rig.app.state().snapshot.band(band).params
}

/// The middle of `band`'s dot as drawn now.
fn dot(rig: &Rig, band: BandId) -> Point {
    let (x, y) = rig.centre(&params(rig, band));
    Point::new(x as f32 + 0.5, y as f32 + 0.5)
}

/// Press, release, press, release at `at`, timed within the double-click window; the open
/// field after the second press is returned (the second release changes nothing).
fn double_click_at(rig: &mut Rig, at: Point) -> Option<(FieldId, String)> {
    rig.move_to(at.x, at.y);
    let start = Instant::now();
    let _ = send_status(rig, left(true));
    let _ = send_status(rig, left(false));
    let _ = send_status(rig, left(true));
    let took = start.elapsed().as_secs_f64() * 1000.0;
    assert!(took <= DOUBLE_CLICK_MS, "double-click took {took} ms");
    let opened = field(rig);
    let (_, messages) = send_status(rig, left(false));
    assert!(
        !messages
            .iter()
            .any(|m| matches!(m, crate::app::Message::Entry(_))),
        "the second release: {messages:?}"
    );
    assert_eq!(field(rig), opened, "the second release keeps it");
    opened
}

/// The box shown now, as placed in the rig's window.
fn placed_box(rig: &Rig) -> crate::param_display::PlacedBox {
    let shown = rig.app.param_display().expect("a box shows");
    crate::param_display::geometry(&shown, REFERENCE_SIZE)
}

/// The middle of `field`'s value on the box shown now.
fn box_value(rig: &Rig, field: Field) -> Point {
    let area = placed_box(rig).area_of(Target::Value(field));
    area.expect("the value is on the box").center()
}

/// The open field's rectangle as the layer places it.
fn field_rect(rig: &Rig) -> iced::Rectangle {
    let open = rig.app.entry().expect("open");
    entry::rect(rig.app.state(), open, REFERENCE_SIZE, rig.app.regions()).expect("placed")
}

/// Shift+Tab, one shell iteration.
fn shift_tab(rig: &mut Rig) -> iced::event::Status {
    let k = keyboard::Key::Named(key::Named::Tab);
    let event = Event::Keyboard(keyboard::Event::KeyPressed {
        key: k.clone(),
        modified_key: k,
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::SHIFT,
        text: None,
        repeat: false,
    });
    send_status(rig, event).0
}

/// The open field as drawn (its text and its caret or selection), read through the live tree.
fn shown(rig: &mut Rig) -> Option<Shown> {
    use iced::advanced::widget::{Id, Operation};
    struct Find(Option<Shown>);
    impl Operation for Find {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn custom(&mut self, _: Option<&Id>, _: iced::Rectangle, state: &mut dyn std::any::Any) {
            if let Some(s) = state.downcast_ref::<Shown>() {
                self.0 = Some(s.clone());
            }
        }
    }
    let cache = std::mem::take(&mut rig.cache);
    let mut ui = UserInterface::build(rig.app.view(), REFERENCE_SIZE, cache, &mut rig.renderer);
    let mut find = Find(None);
    ui.operate(&rig.renderer, &mut find);
    rig.cache = ui.into_cache();
    find.0
}

/// `text` shown whole selected.
fn selected(text: &str) -> Shown {
    let mark = Mark::Selection(0, text.len());
    Shown {
        text: text.to_owned(),
        mark,
    }
}

/// The smoke test: a double-click on a Bell 1 kHz dot opens its box's frequency field on
/// "1000.0 Hz", whole selected, the press dragging nothing; "2k" + Enter → 2000 Hz, one
/// bracketed begin / set / end on the frequency, one undo state.
#[test]
fn row_dot_double_click_types_2k() {
    let mut rig = rig_of(&[bell(1000.0)]);
    let b = id(0);
    let at = dot(&rig, b);
    let opened = double_click_at(&mut rig, at);
    assert_eq!(opened, Some((FieldId::Frequency, "1000.0 Hz".into())));
    assert_eq!(
        rig.app.entry().map(entry::Open::place),
        Some(entry::Place::Box)
    );
    assert_eq!(shown(&mut rig), Some(selected("1000.0 Hz")));
    assert_eq!(params(&rig, b).freq_hz, 1000.0, "the press dragged nothing");
    assert_eq!(rig.app.state().selection.bands(), [b]);
    let depth = undo_depth(&rig);
    rig.mock.clear_calls();
    type_text(&mut rig, "2k");
    assert_eq!(named(&mut rig, key::Named::Enter), Captured);
    assert_eq!(rig.app.entry(), None);
    assert_eq!(params(&rig, b).freq_hz, 2000.0);
    let freq = ParamId::Band(b, BandParam::Freq);
    assert_eq!(call_kinds(&rig), [(freq, 'b'), (freq, 's'), (freq, 'e')]);
    assert_eq!(undo_depth(&rig), depth + 1);
    rig.mock.assert_bracketed();
    assert_eq!(rig.mock.snapshot(), rig.app.state().snapshot);
}

/// "A4" + Escape applies as Enter does: 440 Hz.
#[test]
fn row_dot_double_click_a4_escape_applies() {
    let mut rig = rig_of(&[bell(1000.0)]);
    let at = dot(&rig, id(0));
    double_click_at(&mut rig, at).expect("open");
    type_text(&mut rig, "A4");
    assert_eq!(named(&mut rig, key::Named::Escape), Captured);
    assert_eq!(rig.app.entry(), None);
    assert_eq!(params(&rig, id(0)).freq_hz, 440.0);
    rig.mock.assert_bracketed();
}

/// A click on the empty display applies the typed value and closes the field; that click creates
/// nothing and leaves the selection.
#[test]
fn row_dot_field_click_away_applies_and_creates_nothing() {
    let mut rig = rig_of(&[bell(1000.0)]);
    let at = dot(&rig, id(0));
    double_click_at(&mut rig, at).expect("open");
    type_text(&mut rig, "500");
    let empty = Point::new(at.x - 300.0, at.y + 150.0);
    rig.move_to(empty.x, empty.y);
    rig.press();
    rig.release();
    assert_eq!(rig.app.entry(), None);
    assert_eq!(params(&rig, id(0)).freq_hz, 500.0);
    assert_eq!(rig.app.state().used_bands(), [id(0)], "nothing created");
    assert_eq!(
        rig.app.state().selection.bands(),
        [id(0)],
        "the selection stays"
    );
}

/// The box's fields where the layout puts them: a double-click on the frequency, gain and Q
/// values of a Bell's 126 px box opens each at box 2, 1 · 56, 1 · 2, 16, 68 × 17, on its
/// opening text, whole selected; a Low Cut's slope field (Tab from Q) at box w − 70, 1 (57, 1 in
/// its 127 px box).
#[test]
fn box_fields_lie_over_their_values() {
    let mut rig = rig_of(&[bell(1000.0)]);
    let at = dot(&rig, id(0));
    rig.move_to(at.x, at.y);
    let r = placed_box(&rig).rect();
    assert_eq!(r.width, 126.0, "the narrowest box");
    let cases = [
        (Field::Freq, FieldId::Frequency, "1000.0 Hz", (2.0, 1.0)),
        (Field::Gain, FieldId::Gain, "0.00 dB", (56.0, 1.0)),
        (Field::Q, FieldId::Q, "Q: 1.000", (2.0, 16.0)),
    ];
    for (value, want, text, (dx, dy)) in cases {
        let p = box_value(&rig, value);
        assert_eq!(double_click_at(&mut rig, p), Some((want, text.into())));
        assert_eq!(shown(&mut rig), Some(selected(text)), "{want:?}");
        let f = field_rect(&rig);
        let want_rect =
            iced::Rectangle::new(Point::new(r.x + dx, r.y + dy), iced::Size::new(68.0, 17.0));
        assert_eq!(f, want_rect, "{want:?}");
        assert_eq!(named(&mut rig, key::Named::Escape), Captured);
        assert_eq!(rig.app.entry(), None);
        assert_eq!(placed_box(&rig).rect(), r, "nothing moved");
        // Out of the double-click window before the next value's.
        past_double_click_window();
    }
    let mut cut = rig_of(&[BandParams::default_for(Shape::LowCut)]);
    let at = dot(&cut, id(0));
    double_click_at(&mut cut, at).expect("open");
    let r = placed_box(&cut).rect();
    assert_eq!(r.width, 127.0, "the Low Cut's box");
    for _ in 0..2 {
        assert_eq!(named(&mut cut, key::Named::Tab), Captured);
    }
    assert_eq!(field(&cut).map(|f| f.0), Some(FieldId::Slope));
    let want = iced::Rectangle::new(
        Point::new(r.x + 57.0, r.y + 1.0),
        iced::Size::new(68.0, 17.0),
    );
    assert_eq!(field_rect(&cut), want);
}

/// Tab order in the box: a Bell Frequency → Gain ("0.00 dB", whole selected) → Q → Frequency,
/// Shift+Tab from Frequency → Q; a Low Cut Frequency → Q → Slope → Frequency.
#[test]
fn row_box_tab_order() {
    let mut rig = rig_of(&[bell(1000.0)]);
    let at = dot(&rig, id(0));
    double_click_at(&mut rig, at).expect("open");
    assert_eq!(named(&mut rig, key::Named::Tab), Captured);
    assert_eq!(field(&rig), Some((FieldId::Gain, "0.00 dB".into())));
    assert_eq!(shown(&mut rig), Some(selected("0.00 dB")));
    assert_eq!(named(&mut rig, key::Named::Tab), Captured);
    assert_eq!(field(&rig), Some((FieldId::Q, "Q: 1.000".into())));
    assert_eq!(named(&mut rig, key::Named::Tab), Captured);
    assert_eq!(field(&rig).map(|f| f.0), Some(FieldId::Frequency));
    assert_eq!(shift_tab(&mut rig), Captured);
    assert_eq!(field(&rig).map(|f| f.0), Some(FieldId::Q));
    assert_eq!(undo_depth(&rig), 0, "unchanged texts apply nothing");

    let mut cut = rig_of(&[BandParams::default_for(Shape::LowCut)]);
    let at = dot(&cut, id(0));
    double_click_at(&mut cut, at).expect("open");
    let mut seen = vec![field(&cut).expect("open").0];
    for _ in 0..3 {
        assert_eq!(named(&mut cut, key::Named::Tab), Captured);
        seen.push(field(&cut).expect("open").0);
    }
    use FieldId::{Frequency, Q, Slope};
    assert_eq!(seen, [Frequency, Q, Slope, Frequency]);
}

/// B1 (200 Hz) and B2 (2 kHz) selected: a double-click on B2's dot keeps both selected, and
/// "4k" puts B2 at exactly 4000 Hz and B1 where a FREQ turn taking B2 there puts it, 400 Hz
/// (in parallel on the log axis), one undo state. On an unselected band's box, that band alone.
#[test]
fn row_several_bands_follow_the_dot_field() {
    let mut rig = rig_selected_by(Rig::product_with, &[bell(200.0), bell(2000.0)]);
    let (b1, b2) = (id(0), id(1));
    let at = dot(&rig, b2);
    double_click_at(&mut rig, at).expect("open");
    assert_eq!(
        rig.app.state().selection.bands(),
        [b1, b2],
        "both still selected"
    );
    assert_eq!(rig.app.entry().map(entry::Open::band), Some(b2));
    let depth = undo_depth(&rig);
    type_text(&mut rig, "4k");
    assert_eq!(named(&mut rig, key::Named::Enter), Captured);
    assert_eq!(params(&rig, b2).freq_hz, 4000.0);
    let b1_hz = params(&rig, b1).freq_hz;
    assert!((b1_hz - 400.0).abs() < 1e-6, "B1 at {b1_hz}");
    assert_eq!(undo_depth(&rig), depth + 1);
    rig.mock.assert_bracketed();

    // B3 unselected: its box's frequency value → B3 alone, the selection unchanged.
    let mut rig = rig_of(&[bell(200.0), bell(2000.0), bell(8000.0)]);
    rig.app.state_mut().select_only(b1);
    let b3 = id(2);
    let at = dot(&rig, b3);
    rig.move_to(at.x, at.y);
    let p = box_value(&rig, Field::Freq);
    double_click_at(&mut rig, p).expect("open");
    type_text(&mut rig, "6k");
    assert_eq!(named(&mut rig, key::Named::Enter), Captured);
    assert_eq!(params(&rig, b3).freq_hz, 6000.0);
    assert_eq!(params(&rig, b1).freq_hz, 200.0);
    assert_eq!(params(&rig, b2).freq_hz, 2000.0);
    assert_eq!(rig.app.state().selection.bands(), [b1]);
}

/// Proportional Q on: a typed gain leaves Q, a typed Q leaves the gain.
#[test]
fn row_typed_box_values_never_couple_q() {
    let mut rig = rig_of(&[bell(1000.0)]);
    rig.app.state_mut().gain_q = true;
    let at = dot(&rig, id(0));
    double_click_at(&mut rig, at).expect("open");
    assert_eq!(named(&mut rig, key::Named::Tab), Captured);
    type_text(&mut rig, "6");
    assert_eq!(named(&mut rig, key::Named::Tab), Captured);
    assert_eq!(
        (params(&rig, id(0)).gain_db, params(&rig, id(0)).q),
        (6.0, 1.0)
    );
    type_text(&mut rig, "4");
    assert_eq!(named(&mut rig, key::Named::Enter), Captured);
    assert_eq!(
        (params(&rig, id(0)).gain_db, params(&rig, id(0)).q),
        (6.0, 4.0)
    );
}

/// The box stays while its field is open: the pointer leaves the window and 2 s of frames pass,
/// the box still shows on the band at full strength, in the same place. A Tab commit that moves
/// the dot moves the box, and the next field opens on it there. After the close the box holds
/// and fades on the normal timers.
#[test]
fn row_box_held_while_its_field_is_open() {
    let mut rig = rig_of(&[bell(1000.0)]);
    let b = id(0);
    let at = dot(&rig, b);
    double_click_at(&mut rig, at).expect("open");
    let r = placed_box(&rig).rect();
    rig.send(mouse::Event::CursorLeft);
    crate::param_display::run_out_fade(&mut rig.app);
    let t0 = Instant::now();
    rig.app
        .update(crate::app::Message::Tick(t0 + Duration::from_secs(2)));
    let shown = rig.app.param_display().expect("still shown");
    assert_eq!((shown.band, shown.alpha), (b, 1.0));
    assert_eq!(placed_box(&rig).rect(), r, "same place");

    type_text(&mut rig, "4k");
    assert_eq!(named(&mut rig, key::Named::Tab), Captured);
    assert_eq!(params(&rig, b).freq_hz, 4000.0);
    let moved = placed_box(&rig).rect();
    assert!(moved.x > r.x, "the box followed the dot: {r:?} → {moved:?}");
    assert_eq!(field(&rig).map(|f| f.0), Some(FieldId::Gain));
    let want = Point::new(moved.x + moved.width - 70.0, moved.y + 1.0);
    assert_eq!(field_rect(&rig).position(), want);

    assert_eq!(named(&mut rig, key::Named::Enter), Captured);
    assert_eq!(rig.app.entry(), None);
    assert!(rig.app.param_display().is_some(), "held after the close");
    crate::param_display::run_out_fade(&mut rig.app);
    assert_eq!(rig.app.param_display(), None, "faded on the normal timers");
}

/// With the box switched off in Help, a double-click on a dot shows the box for the field's
/// lifetime and opens its frequency field; once it closes the box is gone at once.
#[test]
fn row_box_switched_off_shows_while_the_field_is_open() {
    let mut rig = rig_of(&[bell(1000.0)]);
    rig.app.state_mut().switches.param_box = false;
    let at = dot(&rig, id(0));
    rig.move_to(at.x, at.y);
    assert_eq!(rig.app.param_display(), None, "no box while hovered");
    assert_eq!(
        double_click_at(&mut rig, at),
        Some((FieldId::Frequency, "1000.0 Hz".into()))
    );
    let shown = rig.app.param_display().expect("shown for the field");
    assert_eq!((shown.band, shown.alpha), (id(0), 1.0));
    assert_eq!(named(&mut rig, key::Named::Escape), Captured);
    assert_eq!(rig.app.param_display(), None, "gone with the field");
}

/// A Low Cut's slope value: a double-click closes the slope menu its first click opened and
/// opens the slope field on "12 dB/oct", whole selected; "24" + Enter → 24 dB/oct, one undo
/// state.
#[test]
fn row_box_slope_value_double_click_opens_its_field() {
    let mut rig = rig_of(&[BandParams::default_for(Shape::LowCut)]);
    let at = dot(&rig, id(0));
    rig.move_to(at.x, at.y);
    let p = box_value(&rig, Field::Slope);
    assert_eq!(
        double_click_at(&mut rig, p),
        Some((FieldId::Slope, "12 dB/oct".into()))
    );
    assert_eq!(rig.app.menus().open(), None, "the menu closed");
    assert_eq!(shown(&mut rig), Some(selected("12 dB/oct")));
    let depth = undo_depth(&rig);
    type_text(&mut rig, "24");
    assert_eq!(named(&mut rig, key::Named::Enter), Captured);
    let slope = sauceeq_dsp::band::Slope::DbPerOct(24.0);
    assert_eq!(params(&rig, id(0)).slope, slope);
    assert_eq!(undo_depth(&rig), depth + 1);
    rig.mock.assert_bracketed();
}

/// The open box field drawn: inside the box's outline only — the field's corner pixel at box
/// 3, 2, which its own 5 px corner would reach, is left as the closed box draws it — over the
/// box's other drawing elsewhere (box 5, 9 changes), and its text kept 4 px inside its right
/// edge (the last 3 columns on the text's row are the well, not the selection).
#[test]
fn box_field_drawn_inside_the_box() {
    let open_frame = |rig: &mut Rig| {
        let at = dot(rig, id(0));
        double_click_at(rig, at).expect("open");
        rig.frame()
    };
    let mut rig = rig_of(&[bell(1000.0)]);
    let img = open_frame(&mut rig);
    let r = placed_box(&rig).rect();
    let f = field_rect(&rig);
    assert_eq!(named(&mut rig, key::Named::Escape), Captured);
    let closed = rig.frame();
    let px = |dx: f32, dy: f32| ((r.x + dx) as u32, (r.y + dy) as u32);
    assert_eq!(
        rgb(&img, px(3.0, 2.0)),
        rgb(&closed, px(3.0, 2.0)),
        "clipped"
    );
    assert_ne!(rgb(&img, px(5.0, 9.0)), rgb(&closed, px(5.0, 9.0)), "drawn");
    let palette = theme::palette();
    let colour = |c: iced::Color| {
        let v = c.into_rgba8();
        [i32::from(v[0]), i32::from(v[1]), i32::from(v[2])]
    };
    let row = (f.y + f.height / 2.0) as u32;
    let end = (f.x + f.width) as u32;
    for x in end - 3..end {
        assert_eq!(rgb(&img, (x, row)), colour(palette.well), "column {x}");
    }
    let selection = rgb(&img, (end - 6, row));
    assert_ne!(
        selection,
        colour(palette.well),
        "the selection reaches near w − 4"
    );
}
