//! The surfaces design slice's part c tests (revision 3, "Part c —
//! the typed fields"): look only. The field sheet (the kinds, the text, the caret, the selection,
//! a long text, the states, the band controls' fields), its contrasts (`contrast_fields`),
//! the value format at once (in `text_in_a_field`) and c's own `field_roles`,
//! `field_radii`. The field's value text is re-checked by the value-format tests, unedited.
//!
//! Expected values are the clauses' numbers, typed here. Every box is read from the product
//! layout's geometry: the field's rectangle is `entry::rect` on
//! `Regions::PRODUCT`; pixel tests drive the product app through iced (a double-click opens the
//! field, keys edit it) and read the headless renderer's frame at 1187 × 712, in both modes.

use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::advanced::clipboard;
use iced::advanced::renderer::{Headless, Style};
use iced::advanced::text::{self as adv_text, Paragraph as _};
use iced::advanced::widget::{Id, Operation};
use iced::event::Status;
use iced::keyboard::{self, key};
use iced::theme::Base;
use iced::widget::text::{LineHeight, Shaping, Wrapping};
use iced::{Color, Event, Pixels, Point, Rectangle, Renderer, Size, Theme, mouse, window};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;
use sauceeq_dsp::band::{BandId, BandParams, Shape};

use crate::app::SauceApp;
use crate::backend::{BandSlot, EqSnapshot, MockBackend};
use crate::entry;
use crate::panel::{KnobId, Model, widget};
use crate::regions::Regions;
use crate::theme::ds2_tests::contrast;
use crate::theme::{self, DARK, LIGHT, Mode, Palette};
use crate::widgets::entry_logic::{FieldId, format_field};
use crate::widgets::pairing::DOUBLE_CLICK_MS;
use crate::widgets::text_entry::{
    Anchor, BOX_CARET_H, BOX_FIELD_H, BOX_FIELD_PAD, BOX_FIELD_R, CARET_GAP, CARET_H, CARET_R,
    CARET_W, FIELD_PAD, FIELD_R, FieldKind, Host, Mark, MarkAt, NAME_FIELD_PAD, SCROLL_SLACK,
    SELECT_R, Shown, place,
};

const WINDOW: Size = crate::scenes::REFERENCE_SIZE;
const MODES: [Mode; 2] = [Mode::Dark, Mode::Light];

/// The product app over `bands` in slots 1, 2, …, the first selected.
struct App {
    app: SauceApp,
    renderer: Renderer,
    cache: Cache,
    cursor: mouse::Cursor,
}

impl App {
    fn new(bands: &[BandParams]) -> Self {
        theme::load_fonts();
        let mut snapshot = EqSnapshot::default();
        for (slot, &params) in snapshot.bands.iter_mut().zip(bands) {
            *slot = BandSlot {
                used: true,
                params,
                solo: false,
            };
        }
        let mock = MockBackend::new(snapshot);
        let mut app = SauceApp::with_regions(Arc::new(mock), &Regions::PRODUCT);
        app.update(crate::app::Message::Resized(WINDOW));
        app.state_mut().select_only(BandId::new(0).expect("id"));
        let renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
            theme::FONT,
            Pixels(16.0),
            Some("tiny-skia"),
        ))
        .expect("headless renderer");
        Self {
            app,
            renderer,
            cache: Cache::default(),
            cursor: mouse::Cursor::Unavailable,
        }
    }

    /// One shell iteration for `event` (the cursor following a move): its status.
    fn send(&mut self, event: Event) -> Status {
        if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
            self.cursor = mouse::Cursor::Available(position);
        }
        self.send_batch(&[event])[0]
    }

    /// `events` as one batch: one view, the owner updated after the last (as the shell does).
    fn send_batch(&mut self, events: &[Event]) -> Vec<Status> {
        let cache = std::mem::take(&mut self.cache);
        let r = &mut self.renderer;
        let mut ui = UserInterface::build(self.app.view(), WINDOW, cache, r);
        let mut messages = Vec::new();
        let (_, status) = ui.update(events, self.cursor, r, &mut clipboard::Null, &mut messages);
        self.cache = ui.into_cache();
        for m in messages {
            self.app.update(m);
        }
        status
    }

    fn move_to(&mut self, p: Point) {
        let _ = self.send(Event::Mouse(mouse::Event::CursorMoved { position: p }));
    }

    fn left(&mut self, pressed: bool) {
        let b = mouse::Button::Left;
        let _ = self.send(Event::Mouse(match pressed {
            true => mouse::Event::ButtonPressed(b),
            false => mouse::Event::ButtonReleased(b),
        }));
    }

    fn key(&mut self, k: keyboard::Key, text: Option<&str>) -> Status {
        self.send(char_key(k, text))
    }

    fn named(&mut self, k: key::Named) {
        let _ = self.key(keyboard::Key::Named(k), None);
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            let s = c.to_string();
            let status = self.key(keyboard::Key::Character(s.as_str().into()), Some(&s));
            assert_eq!(status, Status::Captured, "a key goes to the field");
        }
    }

    /// The band controls' top-left pixel.
    fn origin(&self) -> Point {
        let m = Model::of(self.app.state()).expect("a panel");
        widget::origin(&m, WINDOW, &Regions::PRODUCT).expect("fits")
    }

    /// The open field's field and text.
    fn field(&self) -> Option<(FieldId, String)> {
        let s = self.app.entry()?.session();
        Some((s.field(), s.text().to_owned()))
    }

    /// The open field's rectangle (the product layout's, `entry::rect`).
    fn field_rect(&self) -> Rectangle {
        let open = self.app.entry().expect("open");
        entry::rect(self.app.state(), open, WINDOW, &Regions::PRODUCT).expect("placed")
    }

    /// Double-clicks knob `k`'s value text of the shown band (`entry::value_area`): its field
    /// opens on the second press.
    fn open(&mut self, k: KnobId) {
        let area = entry::value_area(&Regions::PRODUCT, k);
        let c = k.centre_on(self.origin(), &Regions::PRODUCT) + (area.center() - Point::ORIGIN);
        self.move_to(c);
        let start = Instant::now();
        self.left(true);
        self.left(false);
        self.left(true);
        let took = start.elapsed().as_secs_f64() * 1000.0;
        assert!(took <= DOUBLE_CLICK_MS, "double-click took {took} ms");
        self.left(false);
        assert!(self.app.entry().is_some(), "open");
        // The pointer away from the band controls, so no tint lies under the frames.
        self.move_to(Point::new(600.0, 400.0));
    }

    /// The shell's draw in `mode` after a redraw at `now`: RGBA, 1187 × 712.
    fn frame_at(&mut self, mode: Mode, now: Instant) -> Vec<u8> {
        self.app.set_mode(mode);
        let cache = std::mem::take(&mut self.cache);
        let r = &mut self.renderer;
        let mut ui = UserInterface::build(self.app.view(), WINDOW, cache, r);
        let mut messages = Vec::new();
        let redraw = [Event::Window(window::Event::RedrawRequested(now))];
        let _ = ui.update(&redraw, self.cursor, r, &mut clipboard::Null, &mut messages);
        let theme = Theme::Dark;
        let base = theme.base();
        let style = Style {
            text_color: base.text_color,
        };
        ui.draw(r, &theme, &style, self.cursor);
        let rgba = r.screenshot(Size::new(1187, 712), 1.0, base.background_color);
        self.cache = ui.into_cache();
        rgba
    }

    fn frame(&mut self, mode: Mode) -> Vec<u8> {
        self.frame_at(mode, Instant::now())
    }

    /// A left press and release at `p`.
    fn click(&mut self, p: Point) {
        self.move_to(p);
        self.left(true);
        self.left(false);
    }

    /// The open field as drawn ([`Shown`]), read through the live widget tree.
    fn shown(&mut self) -> Option<Shown> {
        struct Find(Option<Shown>);
        impl Operation for Find {
            fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
                operate(self);
            }
            fn custom(&mut self, _: Option<&Id>, _: Rectangle, state: &mut dyn std::any::Any) {
                if let Some(s) = state.downcast_ref::<Shown>() {
                    self.0 = Some(s.clone());
                }
            }
        }
        let cache = std::mem::take(&mut self.cache);
        let r = &mut self.renderer;
        let mut ui = UserInterface::build(self.app.view(), WINDOW, cache, r);
        let mut find = Find(None);
        ui.operate(r, &mut find);
        self.cache = ui.into_cache();
        find.0
    }
}

/// A key press of `k` typing `text`, no modifiers.
fn char_key(k: keyboard::Key, text: Option<&str>) -> Event {
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: k.clone(),
        modified_key: k,
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: text.map(Into::into),
        repeat: false,
    })
}

/// The window x 0.5 px left of the middle of glyph `k` of `text` in `app`'s open knob field,
/// drawn with the cursor's moving end at `moving` (`place` on the field less its padding, the
/// paragraph's advances); the text's width and the text area's.
fn press_x(app: &App, text: &str, moving: usize, k: usize) -> (f32, f32, f32) {
    let look = FieldKind::Knob.look();
    let f = app.field_rect();
    let pad = look.padding(f.height);
    let room = Rectangle::new(
        Point::new(f.x + pad.left, f.y + pad.top),
        Size::new(
            f.width - pad.left - pad.right,
            f.height - pad.top - pad.bottom,
        ),
    );
    let para = knob_paragraph(text);
    let adv = |i: usize| para.grapheme_position(0, i).map_or(0.0, |p| p.x);
    let w = para.min_width();
    let x = place(&look, f, room, w, adv(moving), MarkAt::None).text_x;
    let x = x + (adv(k) + adv(k + 1)) / 2.0 - 0.5;
    assert!(
        x > f.x && x < f.x + f.width,
        "{text} glyph {k}: inside the field"
    );
    (x, w, room.width)
}

/// `text` laid out as a knob field lays it out (its face, size and shaping): its advances.
fn knob_paragraph(text: &str) -> <Renderer as adv_text::Renderer>::Paragraph {
    let look = FieldKind::Knob.look();
    <Renderer as adv_text::Renderer>::Paragraph::with_text(adv_text::Text {
        content: text,
        bounds: Size::new(f32::INFINITY, look.line_px()),
        size: Pixels(look.text_px),
        line_height: LineHeight::Absolute(Pixels(look.line_px())),
        font: look.font,
        align_x: adv_text::Alignment::Default,
        align_y: iced::alignment::Vertical::Top,
        shaping: Shaping::Advanced,
        wrapping: Wrapping::default(),
    })
}

/// The pixel at window (x, y).
fn at(img: &[u8], (x, y): (i32, i32)) -> [u8; 3] {
    let i = ((y * WINDOW.width as i32 + x) * 4) as usize;
    [img[i], img[i + 1], img[i + 2]]
}

fn rgb(c: Color) -> [u8; 3] {
    let [r, g, b, _] = c.into_rgba8();
    [r, g, b]
}

fn near(p: [u8; 3], c: [u8; 3], tol: u8) -> bool {
    (0..3).all(|i| p[i].abs_diff(c[i]) <= tol)
}

/// `top` composited over the opaque `ground` (the selection over the well), in float.
fn over(top: Color, ground: Color) -> Color {
    let mix = |t: f32, g: f32| t * top.a + g * (1.0 - top.a);
    Color::from_rgb(
        mix(top.r, ground.r),
        mix(top.g, ground.g),
        mix(top.b, ground.b),
    )
}

fn palette(mode: Mode) -> &'static Palette {
    match mode {
        Mode::Dark => &DARK,
        Mode::Light => &LIGHT,
    }
}

/// The field's top-left pixel as integers.
fn corner(r: Rectangle) -> (i32, i32) {
    (r.x as i32, r.y as i32)
}

fn bell(freq_hz: f64, gain_db: f64) -> BandParams {
    BandParams {
        freq_hz,
        gain_db,
        ..BandParams::default_for(Shape::Bell)
    }
}

/// The five kinds' blocks — radius 7 (the box's 5), the text's end 6 inside the right
/// edge (the box's 4), the save field's start 8 inside its left edge, 12.5 / 850 (the box's 11.5,
/// the save field's 12 / 750), the host's well and ink; the band controls' two blocks on the
/// product 68 × 21 and 80 × 24 (`entry::rect`), the box's 17 high. On the product the knob
/// field is filled with the well to its edges (no border: the middle of each edge is the well)
/// and its corners are cut (the corner pixel is the block's face).
#[test]
fn field_kinds() {
    let value = |k: FieldKind| {
        let l = k.look();
        (
            l.radius, l.pad, l.anchor, l.text_px, l.font, l.caret_h, l.host,
        )
    };
    let face = theme::FONT_VALUE;
    let (end, start) = (Anchor::End, Anchor::Start);
    let (band, chrome) = (Host::Band, Host::Chrome);
    assert_eq!(
        value(FieldKind::Knob),
        (7.0, 6.0, end, 12.5, face, 14.0, band)
    );
    assert_eq!(
        value(FieldKind::Slope),
        (7.0, 6.0, end, 12.5, face, 14.0, band)
    );
    assert_eq!(
        value(FieldKind::Box),
        (5.0, 4.0, end, 11.5, face, 12.0, band)
    );
    assert_eq!(
        value(FieldKind::Output),
        (7.0, 6.0, end, 12.5, face, 14.0, chrome)
    );
    assert_eq!(
        value(FieldKind::Save),
        (7.0, 8.0, start, 12.0, theme::FONT, 14.0, chrome)
    );
    assert_eq!(
        (BOX_FIELD_H, FIELD_PAD, BOX_FIELD_PAD, NAME_FIELD_PAD),
        (17.0, 6.0, 4.0, 8.0)
    );
    for (field, size) in [
        (FieldId::Frequency, (68.0, 21.0)),
        (FieldId::Gain, (68.0, 21.0)),
        (FieldId::Q, (68.0, 21.0)),
        (FieldId::Slope, (80.0, 24.0)),
    ] {
        let s = entry::size(&Regions::PRODUCT, field);
        assert_eq!((s.width, s.height), size, "{field:?}");
    }
    for mode in MODES {
        let mut app = App::new(&[bell(1000.0, 0.0)]);
        app.open(KnobId::Freq);
        let img = app.frame(mode);
        let (x, y) = corner(app.field_rect());
        let well = rgb(palette(mode).well);
        for edge in [(x, y + 10), (x + 67, y + 10), (x + 34, y), (x + 34, y + 20)] {
            assert_eq!(at(&img, edge), well, "{mode:?} the well at {edge:?}");
        }
        let o = app.origin();
        let face = at(&img, (o.x as i32 + 436, o.y as i32 + 63));
        assert_ne!(face, well, "{mode:?}: the block is not the well");
        assert_eq!(at(&img, (x, y)), face, "{mode:?}: the corner is cut");
    }
}

/// One line in the host's value ink, at full strength; the digits centred on
/// the field's middle row (10.5: the ink's rows from 6 to 14 for a cap height of 8.81); the
/// text's end at w − 6; the field opens on the value's text in its display format.
#[test]
fn text_in_a_field() {
    for mode in MODES {
        let mut app = App::new(&[bell(1000.0, 6.0)]);
        app.open(KnobId::Gain);
        assert_eq!(
            app.field(),
            Some((FieldId::Gain, format_field(FieldId::Gain, 6.0)))
        );
        assert_eq!(app.field().expect("open").1, "+6.00 dB", "the value format");
        app.named(key::Named::End);
        let img = app.frame(mode);
        let (x, y) = corner(app.field_rect());
        let (well, ink) = (rgb(palette(mode).well), rgb(palette(mode).panel_text));
        let inked = |p: [u8; 3]| (0..3).any(|i| p[i].abs_diff(well[i]) > 60);
        let cols = x..x + 62;
        let rows: Vec<i32> = (y..y + 21)
            .filter(|&r| cols.clone().any(|c| inked(at(&img, (c, r)))))
            .collect();
        let (top, bottom) = (rows[0] - y, rows[rows.len() - 1] - y);
        assert_eq!((top, bottom), (6, 14), "{mode:?}: centred on 10.5");
        let full = cols
            .clone()
            .any(|c| (y..y + 21).any(|r| near(at(&img, (c, r)), ink, 6)));
        assert!(full, "{mode:?}: the value ink at full strength");
        let last = cols
            .clone()
            .filter(|&c| (y..y + 21).any(|r| inked(at(&img, (c, r)))))
            .max()
            .expect("ink");
        assert!(
            (x + 59..x + 62).contains(&last),
            "{mode:?}: the end at w − 6 ({})",
            last - x
        );
    }
}

/// The caret 2 × 14 (the box's 12), r 1, at the end its left edge 1.5 right of the
/// last advance — x 63.5 … 65.5 in the knob field, 75.5 … 77.5 in the slope field, 65.5 … 67.5
/// in the box's —, inside the text centred on the boundary, in an empty field where the text's
/// end would be; centred on the middle row; fractional. On the product at the end: column 64 is
/// the caret on rows 4 … 16, columns 63 and 65 half, 66 (and 67 between the corners) the well.
#[test]
fn field_caret() {
    let field = |w: f32, h: f32| Rectangle::new(Point::ORIGIN, Size::new(w, h));
    let room = |w: f32, h: f32, pad: f32| Rectangle::new(Point::ORIGIN, Size::new(w - pad, h));
    let caret = |k: FieldKind, w: f32, h: f32, text: f32, mark: MarkAt| {
        let l = k.look();
        let c = place(&l, field(w, h), room(w, h, l.pad), text, text, mark).caret;
        let c = c.expect("a caret");
        (c.x, c.y, c.width, c.height)
    };
    let end = |x: f32| MarkAt::Caret { x, at_end: true };
    assert_eq!(
        caret(FieldKind::Knob, 68.0, 21.0, 50.0, end(50.0)),
        (63.5, 3.5, 2.0, 14.0)
    );
    assert_eq!(
        caret(FieldKind::Slope, 80.0, 24.0, 40.0, end(40.0)),
        (75.5, 5.0, 2.0, 14.0)
    );
    assert_eq!(
        caret(FieldKind::Box, 68.0, 17.0, 30.0, end(30.0)),
        (65.5, 2.5, 2.0, 12.0)
    );
    assert_eq!(
        caret(FieldKind::Output, 68.0, 21.0, 0.0, end(0.0)),
        (63.5, 3.5, 2.0, 14.0)
    );
    let inside = MarkAt::Caret {
        x: 30.25,
        at_end: false,
    };
    assert_eq!(
        caret(FieldKind::Knob, 68.0, 21.0, 50.0, inside),
        (41.25, 3.5, 2.0, 14.0)
    );
    assert_eq!(
        (CARET_W, CARET_H, BOX_CARET_H, CARET_GAP),
        (2.0, 14.0, 12.0, 1.5)
    );
    for mode in MODES {
        let mut app = App::new(&[bell(1000.0, 0.0)]);
        app.open(KnobId::Freq);
        app.named(key::Named::End);
        let img = app.frame(mode);
        let (x, y) = corner(app.field_rect());
        let p = palette(mode);
        let (well, caret) = (rgb(p.well), rgb(p.entry_caret));
        for r in y + 4..=y + 16 {
            assert_eq!(
                at(&img, (x + 64, r)),
                caret,
                "{mode:?} column 64, row {}",
                r - y
            );
        }
        for r in y + 5..=y + 15 {
            for c in [x + 63, x + 65] {
                let half = at(&img, (c, r));
                assert!(
                    half != well && half != caret,
                    "{mode:?} ({}, {}) half",
                    c - x,
                    r - y
                );
            }
            assert_eq!(at(&img, (x + 66, r)), well, "{mode:?} (66, {})", r - y);
            if (7..=14).contains(&(r - y)) {
                // Column 67 between the rounded corners (r 7).
                assert_eq!(at(&img, (x + 67, r)), well, "{mode:?} (67, {})", r - y);
            }
        }
        assert_eq!(
            at(&img, (x + 64, y + 2)),
            well,
            "{mode:?}: centred, 14 high"
        );
        assert_eq!(
            at(&img, (x + 64, y + 18)),
            well,
            "{mode:?}: centred, 14 high"
        );
    }
}

/// The selection in `--c-text-select` over the well, one em (12.5) high centred on the
/// middle row (rows 4.25 … 16.75: rows 5 … 15 whole), from the first selected glyph's advance to
/// the last one's (the whole text: to w − 6), its text in the value ink; no caret while text is
/// selected.
#[test]
fn field_selection() {
    for mode in MODES {
        let mut app = App::new(&[bell(1000.0, 6.0)]);
        app.open(KnobId::Gain);
        let img = app.frame(mode);
        let (x, y) = corner(app.field_rect());
        let p = palette(mode);
        let select = rgb(over(p.entry_selection, p.well));
        let hits: Vec<(i32, i32)> = (y..y + 21)
            .flat_map(|r| (x..x + 68).map(move |c| (c, r)))
            .filter(|&q| near(at(&img, q), select, 1))
            .collect();
        let rows = (
            hits.iter().map(|q| q.1).min(),
            hits.iter().map(|q| q.1).max(),
        );
        assert_eq!(
            rows,
            (Some(y + 5), Some(y + 15)),
            "{mode:?}: one em, centred"
        );
        let right = hits.iter().map(|q| q.0).max().expect("selected") - x;
        assert!(
            (60..=61).contains(&right),
            "{mode:?}: to the text's end, w − 6 ({right})"
        );
        let ink = rgb(p.panel_text);
        let inked = hits.iter().any(|&(c, r)| {
            (c - 2..=c + 2).any(|cc| (r - 1..=r + 1).any(|rr| near(at(&img, (cc, rr)), ink, 6)))
        });
        assert!(inked, "{mode:?}: the selected text keeps its ink");
        let caret = rgb(p.entry_caret);
        let none = (y..y + 21).all(|r| (x..x + 68).all(|c| at(&img, (c, r)) != caret));
        assert!(none, "{mode:?}: no caret while text is selected");
    }
}

/// A typed text longer than the field is cut at the field's edge, no wrap, no
/// ellipsis; right-anchored, its start is cut and the caret at its end stays at 63.5 … 65.5;
/// nothing is drawn outside the field's rectangle.
#[test]
fn long_text_is_cut() {
    for mode in MODES {
        let mut closed = App::new(&[bell(1000.0, 0.0)]);
        closed.move_to(Point::new(600.0, 400.0));
        let base = closed.frame(mode);
        let mut app = App::new(&[bell(1000.0, 0.0)]);
        app.open(KnobId::Freq);
        app.type_text("12345678901234567890");
        let img = app.frame(mode);
        let r = app.field_rect();
        let (x, y) = corner(r);
        let p = palette(mode);
        let caret = rgb(p.entry_caret);
        assert_eq!(
            at(&img, (x + 64, y + 10)),
            caret,
            "{mode:?}: the caret at the end"
        );
        let well = rgb(p.well);
        let start_cut = (y + 6..y + 15).any(|rr| (x..x + 3).any(|c| at(&img, (c, rr)) != well));
        assert!(
            start_cut,
            "{mode:?}: the text runs to the field's left edge"
        );
        for rr in y - 3..y + 24 {
            for c in [x - 3, x - 2, x - 1, x + 68, x + 69] {
                assert_eq!(
                    at(&img, (c, rr)),
                    at(&base, (c, rr)),
                    "{mode:?} ({c}, {rr})"
                );
            }
        }
    }
}

/// At index 0 of an
/// over-long typed text the caret is drawn whole at the field's left edge — columns 0 and 1 in
/// the caret's colour on rows 5 and 15 (its 14 px, 3.5 … 17.5, above and below the digits'
/// cap height, which the renderer draws over it), neither the well on rows 6 … 14; column 2
/// not the caret, rows 2 and 18 not; nothing outside the field. The text does not move (the
/// press tests in `dd_108_press_lands_on_the_glyph_drawn_under_it` are unchanged by it).
#[test]
fn caret_drawn_whole_at_index_0() {
    for mode in MODES {
        let mut closed = App::new(&[bell(1000.0, 0.0)]);
        closed.move_to(Point::new(600.0, 400.0));
        let base = closed.frame(mode);
        let mut app = App::new(&[bell(1000.0, 0.0)]);
        app.open(KnobId::Freq);
        app.type_text("12345678901234567890");
        app.named(key::Named::Home);
        assert_eq!(app.shown().map(|s| s.mark), Some(Mark::Caret(0)));
        let img = app.frame(mode);
        let (x, y) = corner(app.field_rect());
        let (caret, well) = (rgb(palette(mode).entry_caret), rgb(palette(mode).well));
        for r in y + 5..=y + 15 {
            for c in [x, x + 1] {
                let p = at(&img, (c, r));
                let what = format!("{mode:?} ({}, {})", c - x, r - y);
                if r == y + 5 || r == y + 15 {
                    assert_eq!(p, caret, "{what}");
                } else {
                    assert_ne!(p, well, "{what}");
                }
            }
            assert_ne!(
                at(&img, (x + 2, r)),
                caret,
                "{mode:?} (2, {}): 2 wide",
                r - y
            );
            assert_eq!(
                at(&img, (x - 1, r)),
                at(&base, (x - 1, r)),
                "{mode:?} outside"
            );
        }
        for r in [y + 2, y + 18] {
            assert_ne!(at(&img, (x, r)), caret, "{mode:?} row {}: 14 high", r - y);
        }
    }
}

/// A press or a drag inside an open field
/// puts the cursor at the glyph boundary drawn under it — read from the field's `Shown` on the
/// product rig. Each press lies 0.5 px left of a drawn glyph's middle, so a hit-test off by more
/// than 0.5 px either way lands on another boundary. The drawn place comes from `place` on the
/// field less its padding and the paragraph's advances (no literal coordinate). Cases: the
/// opened values "1000.0 Hz" and "+12.50 dB", which fit with less than [`SCROLL_SLACK`] to spare
/// (all selected, then the caret at the end); a typed text that just overflows; an over-long
/// one with the caret at the end and at the start; a drag-select's end in each; left of the
/// first glyph → `Caret(0)`; in the field's last 6 px → the end; 1 px left of the field → the
/// field closes (press-away).
#[test]
fn dd_108_press_lands_on_the_glyph_drawn_under_it() {
    let mark = |app: &mut App| app.shown().map(|s| s.mark);
    // A fresh field on knob `knob` of `band`, `typed` typed over the opened value, `home` the
    // caret to the start; its text.
    let fresh = |band: BandParams, knob: KnobId, typed: Option<&str>, home: bool| {
        let mut app = App::new(&[band]);
        app.open(knob);
        if let Some(t) = typed {
            app.type_text(t);
        }
        if home {
            app.named(key::Named::Home);
        }
        let text = app.field().expect("open").1;
        (app, text)
    };
    // Opened values that fit with less than the slack to spare: all selected (the moving end
    // at the end), then the caret at the end; a drag from glyph 6 to glyph 2.
    for (band, knob, want) in [
        (bell(1000.0, 0.0), KnobId::Freq, "1000.0 Hz"),
        (bell(1000.0, 12.5), KnobId::Gain, "+12.50 dB"),
    ] {
        let (mut app, text) = fresh(band, knob, None, false);
        assert_eq!(text, want);
        let len = text.chars().count();
        let (x, w, room) = press_x(&app, &text, len, 3);
        assert!(
            w <= room && w > room - SCROLL_SLACK,
            "{text}: {w} in {room}"
        );
        let mid = app.field_rect().center_y();
        assert_eq!(
            mark(&mut app),
            Some(Mark::Selection(0, len)),
            "{text} opened"
        );
        app.click(Point::new(x, mid));
        assert_eq!(
            mark(&mut app),
            Some(Mark::Caret(3)),
            "{text}: from all selected"
        );
        let (x, ..) = press_x(&app, &text, 3, 6);
        app.move_to(Point::new(x, mid));
        app.left(true);
        assert_eq!(
            mark(&mut app),
            Some(Mark::Caret(6)),
            "{text}: from the caret"
        );
        let (x, ..) = press_x(&app, &text, 6, 2);
        app.move_to(Point::new(x, mid));
        app.left(false);
        assert_eq!(
            mark(&mut app),
            Some(Mark::Selection(2, 6)),
            "{text}: drag end"
        );
    }
    // A typed text that just overflows, and an over-long one: the caret at the end, then at the
    // start; a press, then a drag back by three glyphs.
    for typed in ["-30.000 dB", "12345678901234567890"] {
        for home in [false, true] {
            let (mut app, text) = fresh(bell(1000.0, 0.0), KnobId::Freq, Some(typed), home);
            assert_eq!(text, typed);
            let len = text.chars().count();
            let from = if home { 0 } else { len };
            let k = if home { 7 } else { len - 2 };
            let (x, w, room) = press_x(&app, &text, from, k);
            if len == 10 {
                assert!(w > room && w < room + SCROLL_SLACK, "{text}: {w} in {room}");
            } else {
                assert!(w > room + SCROLL_SLACK, "{text}: over-long");
            }
            let mid = app.field_rect().center_y();
            app.move_to(Point::new(x, mid));
            app.left(true);
            let what = format!("{text}, from {from}");
            assert_eq!(mark(&mut app), Some(Mark::Caret(k)), "{what}");
            let (x, ..) = press_x(&app, &text, k, k - 3);
            app.move_to(Point::new(x, mid));
            app.left(false);
            assert_eq!(
                mark(&mut app),
                Some(Mark::Selection(k - 3, k)),
                "{what}: drag"
            );
        }
    }
    // Left of the first glyph; the field's last 6 px; 1 px outside.
    let (mut app, _) = fresh(bell(1000.0, 0.0), KnobId::Freq, Some("12345"), false);
    let f = app.field_rect();
    let (first, ..) = press_x(&app, "12345", 5, 0);
    assert!(first > f.x + 2.0, "the short text leaves room left of it");
    app.click(Point::new(f.x + 1.0, f.center_y()));
    assert_eq!(mark(&mut app), Some(Mark::Caret(0)), "left of the text");
    app.click(Point::new(f.x + f.width - 3.0, f.center_y()));
    assert_eq!(mark(&mut app), Some(Mark::Caret(5)), "in the last 6 px");
    app.click(Point::new(f.x - 1.0, f.center_y()));
    assert!(app.app.entry().is_none(), "1 px outside: the field closes");
}

/// A key and a press in one event batch (the checklist's "iced event batches"): a key and a press that
/// arrive together — the press lands on the glyph of the text as typed, because the field lays
/// its text node out again after an edit (`hit_node` follows the text's width). The key types
/// at the start: typed at the end, `text_input`'s scroll offset happens to make up for a stale
/// node.
#[test]
fn dd_108_press_in_the_batch_of_a_key_lands_on_the_typed_text() {
    let mut app = App::new(&[bell(1000.0, 0.0)]);
    app.open(KnobId::Freq);
    app.type_text("1234");
    app.named(key::Named::Home);
    let (x, ..) = press_x(&app, "51234", 1, 3);
    app.move_to(Point::new(x, app.field_rect().center_y()));
    let b = mouse::Button::Left;
    let five = keyboard::Key::Character("5".into());
    let _ = app.send_batch(&[
        char_key(five, Some("5")),
        Event::Mouse(mouse::Event::ButtonPressed(b)),
        Event::Mouse(mouse::Event::ButtonReleased(b)),
    ]);
    assert_eq!(app.field().map(|(_, t)| t), Some("51234".to_owned()));
    assert_eq!(app.shown().map(|s| s.mark), Some(Mark::Caret(3)));
}

/// Open — the whole value selected, no caret; editing — the caret, no selection;
/// invalid on Enter — as open (the typed text stays, selected); committed (Enter) — the field
/// is gone; Tab — the next field opens there as open.
#[test]
fn field_states() {
    for mode in MODES {
        let p = palette(mode);
        let (caret, select) = (rgb(p.entry_caret), rgb(over(p.entry_selection, p.well)));
        let count = |img: &[u8], r: Rectangle, c: [u8; 3]| {
            let (x, y) = corner(r);
            (y..y + r.height as i32)
                .flat_map(|rr| (x..x + r.width as i32).map(move |cc| (cc, rr)))
                .filter(|&q| near(at(img, q), c, 1))
                .count()
        };
        let mut app = App::new(&[bell(1000.0, 0.0)]);
        app.open(KnobId::Freq);
        let r = app.field_rect();
        let open = app.frame(mode);
        assert!(
            count(&open, r, select) > 50 && count(&open, r, caret) == 0,
            "{mode:?} open"
        );
        app.type_text("abc");
        let editing = app.frame(mode);
        let (s, c) = (count(&editing, r, select), count(&editing, r, caret));
        assert!(
            s == 0 && c >= 13,
            "{mode:?} editing: {s} selected, {c} caret"
        );
        app.named(key::Named::Enter);
        assert_eq!(
            app.field(),
            Some((FieldId::Frequency, "abc".into())),
            "{mode:?}"
        );
        let invalid = app.frame(mode);
        let (s, c) = (count(&invalid, r, select), count(&invalid, r, caret));
        assert!(
            s > 20 && c == 0,
            "{mode:?} invalid: {s} selected, {c} caret"
        );
        app.type_text("500");
        app.named(key::Named::Tab);
        assert_eq!(app.field().map(|f| f.0), Some(FieldId::Gain), "{mode:?}");
        let next = app.field_rect();
        assert_ne!(next, r, "{mode:?}: the gain field");
        let moved = app.frame(mode);
        assert!(count(&moved, next, select) > 50, "{mode:?}: open on Tab");
        app.type_text("3");
        app.named(key::Named::Enter);
        assert_eq!(app.field(), None, "{mode:?}: committed");
        let gone = app.frame(mode);
        assert_eq!(
            count(&gone, next, select) + count(&gone, next, caret),
            0,
            "{mode:?} gone"
        );
    }
}

/// "a click outside the plug-in — as the state it was in" (built audit session 45,
/// row 3): with the Freq field open — all selected, and editing with the
/// caret — the frame over the field's rectangle after `window::Event::Unfocused` equals the
/// frame before, pixel for pixel, in both modes; the field stays open on its text.
#[test]
fn click_outside_keeps_the_state() {
    let crop = |img: &[u8], r: Rectangle| {
        let (x, y) = corner(r);
        (y..y + r.height as i32)
            .flat_map(|rr| (x..x + r.width as i32).map(move |cc| (cc, rr)))
            .map(|q| at(img, q))
            .collect::<Vec<_>>()
    };
    for mode in MODES {
        for (state, typed) in [("open", ""), ("editing", "abc")] {
            let mut app = App::new(&[bell(1000.0, 0.0)]);
            app.open(KnobId::Freq);
            app.type_text(typed);
            let text = app.field();
            let r = app.field_rect();
            let before = crop(&app.frame(mode), r);
            // The state is drawn before the window loses focus: the selection, or the caret.
            let p = palette(mode);
            let mark = match typed.is_empty() {
                true => rgb(over(p.entry_selection, p.well)),
                false => rgb(p.entry_caret),
            };
            let drawn = before.iter().any(|&q| near(q, mark, 1));
            assert!(drawn, "{mode:?} {state}: drawn before");
            let _ = app.send(Event::Window(window::Event::Unfocused));
            assert_eq!(app.field(), text, "{mode:?} {state}: the field stays open");
            assert_eq!(app.field_rect(), r, "{mode:?} {state}: in its place");
            let after = crop(&app.frame(mode), r);
            let differ = before.iter().zip(&after).filter(|(a, b)| a != b).count();
            assert_eq!(differ, 0, "{mode:?} {state}: {differ} px differ in {r:?}");
        }
    }
}

/// The knob fields at cell x + 52, block y 75 (Freq 112, Gain 236, Q 360) and the slope
/// field on the slope button's rectangle 223, 9, 80 × 24 (block-local), each drawn as its kind's
/// well (the middle of its left edge).
#[test]
fn band_controls_fields_look() {
    let mut app = App::new(&[bell(1000.0, 0.0)]);
    app.open(KnobId::Freq);
    let o = app.origin();
    let local = |r: Rectangle| (r.x - o.x, r.y - o.y, r.width, r.height);
    let mut seen = vec![local(app.field_rect())];
    app.named(key::Named::Tab);
    seen.push(local(app.field_rect()));
    app.named(key::Named::Tab);
    seen.push(local(app.field_rect()));
    let img = app.frame(Mode::Dark);
    let (x, y) = corner(app.field_rect());
    assert_eq!(at(&img, (x, y + 10)), rgb(DARK.well), "the Q field's well");
    assert_eq!(
        seen,
        [
            (112.0, 75.0, 68.0, 21.0),
            (236.0, 75.0, 68.0, 21.0),
            (360.0, 75.0, 68.0, 21.0)
        ]
    );
    let low_cut = BandParams {
        freq_hz: 100.0,
        ..BandParams::default_for(Shape::LowCut)
    };
    let mut app = App::new(&[low_cut]);
    app.open(KnobId::Freq);
    app.named(key::Named::Tab);
    app.named(key::Named::Tab);
    assert_eq!(app.field().map(|f| f.0), Some(FieldId::Slope));
    let (r, o) = (app.field_rect(), app.origin());
    let local = (r.x - o.x, r.y - o.y, r.width, r.height);
    assert_eq!(local, (223.0, 9.0, 80.0, 24.0), "the slope field");
    let img = app.frame(Mode::Dark);
    let (x, y) = corner(r);
    assert_eq!(
        at(&img, (x, y + 12)),
        rgb(DARK.well),
        "the slope field's well"
    );
}

/// The field's pairs, WCAG 2 from the palettes — text 17.72 L / 17.58 D, selected
/// text (on the selection over the well) 12.30 / 10.22, caret 4.64 / 6.90.
#[test]
fn contrast_fields() {
    let two = |c: f64| format!("{c:.2}");
    for (p, text, selected, caret) in [
        (&LIGHT, "17.72", "12.30", "4.64"),
        (&DARK, "17.58", "10.22", "6.90"),
    ] {
        assert_eq!(two(contrast(p.panel_text, p.well)), text, "text");
        let ground = over(p.entry_selection, p.well);
        assert_eq!(
            two(contrast(p.panel_text, ground)),
            selected,
            "selected text"
        );
        assert_eq!(two(contrast(p.entry_caret, p.well)), caret, "caret");
    }
}

/// The caret does not blink — two frames 600 ms apart (iced's blink interval is 500 ms)
/// draw the same field, in both modes.
#[test]
fn caret_steady() {
    for mode in MODES {
        let mut app = App::new(&[bell(1000.0, 0.0)]);
        app.open(KnobId::Freq);
        app.type_text("5");
        let (x, y) = corner(app.field_rect());
        let t = Instant::now();
        let a = app.frame_at(mode, t);
        let b = app.frame_at(mode, t + Duration::from_millis(600));
        let caret = rgb(palette(mode).entry_caret);
        let lit = (y..y + 21).any(|r| (x..x + 68).any(|c| at(&a, (c, r)) == caret));
        assert!(lit, "{mode:?}: the caret drawn");
        for r in y..y + 21 {
            for c in x..x + 68 {
                assert_eq!(at(&a, (c, r)), at(&b, (c, r)), "{mode:?} ({c}, {r})");
            }
        }
    }
}

/// The caret `--c-caret` L `#E0107A` D `#FF5CAA`; the selection
/// `--c-text-select` L rgba(224, 16, 122, 0.22) D rgba(255, 92, 170, 0.34); the field's well
/// `--c-well` (L `#FFFFFF`, D `#0B0B0B`) and its ink the host's — `--bc-text` = `--c-ink` (L
/// `#1D1524`, D `#F2F2F2`).
#[test]
fn field_roles() {
    let hex = |c: Color| {
        let [r, g, b, a] = c.into_rgba8();
        ((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b), a)
    };
    assert_eq!(hex(LIGHT.entry_caret), (0xE0107A, 255));
    assert_eq!(hex(DARK.entry_caret), (0xFF5CAA, 255));
    assert_eq!(hex(theme::ENTRY_CARET), (0xFF5CAA, 255));
    let rgba = |c: Color| (hex(c).0, c.a);
    assert_eq!(rgba(LIGHT.entry_selection), (0xE0107A, 0.22));
    assert_eq!(rgba(DARK.entry_selection), (0xFF5CAA, 0.34));
    for (mode, well, ink) in [
        (Mode::Light, 0xFFFFFF, 0x1D1524),
        (Mode::Dark, 0x0B0B0B, 0xF2F2F2),
    ] {
        theme::in_mode(mode, || {
            for kind in [
                FieldKind::Knob,
                FieldKind::Slope,
                FieldKind::Box,
                FieldKind::Output,
                FieldKind::Save,
            ] {
                let l = kind.look();
                assert_eq!(hex(l.well()), (well, 255), "{mode:?} {kind:?} well");
                assert_eq!(hex(l.ink()), (ink, 255), "{mode:?} {kind:?} ink");
            }
        });
    }
}

/// `--r-field` 7, `--r-box-btn` 5 (the box's field), `--r-caret` 1,
/// `--r-select` 2.
#[test]
fn field_radii() {
    assert_eq!(
        (FIELD_R, BOX_FIELD_R, CARET_R, SELECT_R),
        (7.0, 5.0, 1.0, 2.0)
    );
    assert_eq!(FieldKind::Knob.look().radius, 7.0);
    assert_eq!(FieldKind::Box.look().radius, 5.0);
}

/// Review renders for the built audit: each field kind that exists today (the band controls'
/// Freq, Gain, Q and slope fields) open (all selected), with the caret at the end, mid-text and
/// with a partial selection, in both modes — and the Freq field open and with the caret at the
/// end after the window lost focus (`-unfocused`) — the band controls' block and around it, cropped
/// from the 1187 × 712 frame. Writes `<dir>/<mode>-<field>-<state>.png` for the directory in
/// `FIELD_RENDERS`; run by hand with `--ignored` (the task's
/// `sauceeq-ui/scenes/field-c-states/`).
#[cfg(feature = "render")]
#[test]
#[ignore = "writes review renders to $FIELD_RENDERS"]
fn field_state_renders() {
    use crate::scenes::render::{self, Rendered};
    let dir = std::env::var("FIELD_RENDERS").expect("FIELD_RENDERS names the directory");
    let dir = std::path::Path::new(&dir);
    let low_cut = BandParams {
        freq_hz: 100.0,
        ..BandParams::default_for(Shape::LowCut)
    };
    let shift = keyboard::Modifiers::SHIFT;
    for (mode, tag) in [(Mode::Dark, "dark"), (Mode::Light, "light")] {
        for (name, band, tabs) in [
            ("freq", bell(1000.0, 6.0), 0),
            ("gain", bell(1000.0, 6.0), 1),
            ("q", bell(1000.0, 6.0), 2),
            ("slope", low_cut, 2),
        ] {
            let states = [
                "open",
                "caret-end",
                "mid-text",
                "partial-selection",
                "open-unfocused",
                "caret-end-unfocused",
            ];
            for state in states {
                // The click outside the plug-in: the Freq field only.
                let unfocused = state.strip_suffix("-unfocused");
                if unfocused.is_some() && name != "freq" {
                    continue;
                }
                let mut app = App::new(&[band]);
                app.open(KnobId::Freq);
                for _ in 0..tabs {
                    app.named(key::Named::Tab);
                }
                match unfocused.unwrap_or(state) {
                    "caret-end" => app.named(key::Named::End),
                    "mid-text" => {
                        app.named(key::Named::End);
                        for _ in 0..3 {
                            app.named(key::Named::ArrowLeft);
                        }
                    }
                    "partial-selection" => {
                        app.named(key::Named::End);
                        let _ = app.send(Event::Keyboard(keyboard::Event::ModifiersChanged(shift)));
                        for _ in 0..3 {
                            let k = keyboard::Key::Named(key::Named::ArrowLeft);
                            let _ = app.send(Event::Keyboard(keyboard::Event::KeyPressed {
                                key: k.clone(),
                                modified_key: k,
                                physical_key: key::Physical::Unidentified(
                                    key::NativeCode::Unidentified,
                                ),
                                location: keyboard::Location::Standard,
                                modifiers: shift,
                                text: None,
                                repeat: false,
                            }));
                        }
                    }
                    _ => {}
                }
                if unfocused.is_some() {
                    let _ = app.send(Event::Window(window::Event::Unfocused));
                }
                let img = app.frame(mode);
                let o = app.origin();
                let (x0, y0, w, h) = ((o.x as i32 - 8).max(0), (o.y as i32 - 8).max(0), 470, 150);
                let mut rgba = Vec::with_capacity((w * h * 4) as usize);
                for y in y0..y0 + h {
                    let i = ((y * WINDOW.width as i32 + x0) * 4) as usize;
                    rgba.extend_from_slice(&img[i..i + (w * 4) as usize]);
                }
                let image = Rendered {
                    width: w as u32,
                    height: h as u32,
                    rgba,
                };
                let png = render::encode_png(&image).expect("encoded");
                let path = dir.join(format!("{tag}-{name}-{state}.png"));
                render::write_png(&path, &png).expect("written");
            }
        }
    }
}
