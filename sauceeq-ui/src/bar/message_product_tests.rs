//! The failure message's clause tests (L-1 – L-7): the block,
//! its two places, its layer and that it takes no input, and its three lives. L-8's words are
//! `words_tests.rs`' `ds_v02_l8_words`.
//!
//! Expected values are the clauses' numbers, typed here. Where a number depends on a text's
//! width, the place rule is checked on the drawn block (`size_of`: the build measures a text as
//! it draws it) against the clause's anchors (slice revision 1: the clauses' widths are the
//! boards' Chromium shaping, worked examples within 4 px of the drawn ones). Routing and pixel tests drive the product app
//! through iced (`UserInterface` over `SauceApp::view`) and read the headless renderer's frame at
//! 1312 × 668 or 920 × 384, in both modes.

use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::advanced::clipboard;
use iced::advanced::renderer::{Headless, Style};
use iced::advanced::widget::{Id, Operation};
use iced::event::Status;
use iced::keyboard::{self, key};
use iced::theme::Base;
use iced::{Color, Event, Pixels, Point, Rectangle, Renderer, Size, Theme, mouse, window};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;

use iced::widget::canvas::{self, Event as CanvasEvent};

use super::draw::{TEXT_FACE, TEXT_PX, advance};
use super::message::*;
use crate::app::{Message, SauceApp};
use crate::backend::{EqSnapshot, MockBackend};
use crate::hoverpanel::Which;
use crate::menus::context::{self, Laid, Open, Target};
use crate::menus::presets;
use crate::menus::presets::Listed;
use crate::menus::window_size::SIZES;
use crate::preset::store::Entry;
use crate::preset::tests::TempStore;
use crate::preset::{BUILT_IN, Preset};
use crate::regions::Regions;
use crate::theme;
use crate::theme::{DARK, LIGHT, Mode, Palette};
use crate::widgets::text_entry::CARET_R;
use crate::widgets::text_entry::{Mark, Shown};

/// The product's default window.
const BIG: Size = Size::new(1312.0, 668.0);
/// The smallest window.
const SMALL: Size = Size::new(920.0, 384.0);
const MODES: [Mode; 2] = [Mode::Dark, Mode::Light];

fn rgb8(c: Color) -> [u8; 3] {
    let [r, g, b, _] = c.into_rgba8();
    [r, g, b]
}

fn palette(mode: Mode) -> &'static Palette {
    match mode {
        Mode::Dark => &DARK,
        Mode::Light => &LIGHT,
    }
}

/// Every failure the message names, in [`TEXTS`]' order, then the fallback.
fn every_failure() -> Vec<Failure> {
    use crate::preset::store::NameRule as R;
    let rules = [
        R::Empty,
        R::TooManyChars,
        R::TooManyBytes,
        R::ReservedChar,
        R::ControlChar,
        R::LeadingDot,
        R::TrailingDot,
        R::Flat,
        R::DeviceName,
    ];
    let mut all: Vec<Failure> = rules.map(|r| Failure::Refused(Some(r))).to_vec();
    all.extend([
        Failure::SaveFailed,
        Failure::LoadFailed,
        Failure::Greyed(Greyed::Format),
        Failure::Greyed(Greyed::NotPreset),
        Failure::Greyed(Greyed::TooLarge),
        Failure::DefaultFailed,
        Failure::Refused(None),
    ]);
    all
}

/// A listing of `names`, the ones in `greyed` of format 2 (P-8).
fn listing(names: &[String], greyed: &[usize]) -> Vec<Entry> {
    (names.iter().enumerate())
        .map(|(i, name)| Entry {
            name: name.clone(),
            unreadable: greyed
                .contains(&i)
                .then_some(crate::preset::PresetError::Format(2)),
        })
        .collect()
}

/// `Preset 001` … `Preset <n>`.
fn numbered(n: usize) -> Vec<String> {
    (1..=n).map(|i| format!("Preset {i:03}")).collect()
}

/// The eight presets of the slice's boards (`g1-greyed-reason`), `Mastering 2027` greyed.
fn board_listing() -> Vec<Entry> {
    let files = crate::scenes::PRESET_TAG_FILES;
    let names: Vec<String> = files.iter().map(|(n, _)| (*n).to_owned()).collect();
    let greyed: Vec<usize> = (files.iter().enumerate())
        .filter(|(_, (_, reads))| !reads)
        .map(|(i, _)| i)
        .collect();
    listing(&names, &greyed)
}

/// The preset list open on `entries` (the opening only: no app).
fn opened() -> Open {
    let mut menu = crate::menus::context::ContextMenu::default();
    menu.open(Target::Presets, Point::ORIGIN);
    menu.current().expect("open")
}

fn listed<'a>(entries: &'a [Entry], loaded: &'a str) -> Listed<'a> {
    Listed {
        entries,
        loaded,
        dimmed: false,
        default: None,
    }
}

// ---------------------------------------------------------------------------------------
// The rig: the product app through iced
// ---------------------------------------------------------------------------------------

/// The product app (`SauceApp::new`, `Regions::PRODUCT`) in a `window` window, through iced.
struct Rig {
    app: SauceApp,
    window: Size,
    renderer: Renderer,
    cache: Cache,
    cursor: mouse::Cursor,
}

impl Rig {
    fn new(window: Size, store: Option<&TempStore>) -> Self {
        theme::load_fonts();
        let mock = Arc::new(MockBackend::new(EqSnapshot::default()));
        let mut app = SauceApp::new(mock);
        if let Some(temp) = store {
            app = app.with_presets(temp.store.clone());
        }
        app.update(Message::Resized(window));
        let renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
            theme::FONT,
            Pixels(16.0),
            Some("tiny-skia"),
        ))
        .expect("headless renderer");
        Self {
            app,
            window,
            renderer,
            cache: Cache::default(),
            cursor: mouse::Cursor::Unavailable,
        }
    }

    /// One shell iteration for `event` (the cursor following a move): its status.
    fn send(&mut self, event: Event) -> Status {
        self.send_logged(event).0
    }

    /// [`Rig::send`], also giving the messages the batch published, in their order.
    fn send_logged(&mut self, event: Event) -> (Status, Vec<Message>) {
        if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
            self.cursor = mouse::Cursor::Available(position);
        }
        let cache = std::mem::take(&mut self.cache);
        let r = &mut self.renderer;
        let mut ui = UserInterface::build(self.app.view(), self.window, cache, r);
        let mut messages = Vec::new();
        let (_, status) = ui.update(
            &[event],
            self.cursor,
            r,
            &mut clipboard::Null,
            &mut messages,
        );
        self.cache = ui.into_cache();
        for m in messages.iter().cloned() {
            self.app.update(m);
        }
        (status[0], messages)
    }

    fn move_to(&mut self, p: Point) {
        let _ = self.send(Event::Mouse(mouse::Event::CursorMoved { position: p }));
    }

    fn button(&mut self, pressed: bool) -> Status {
        let b = mouse::Button::Left;
        self.send(Event::Mouse(match pressed {
            true => mouse::Event::ButtonPressed(b),
            false => mouse::Event::ButtonReleased(b),
        }))
    }

    fn click(&mut self, p: Point) {
        self.move_to(p);
        let _ = self.button(true);
        let _ = self.button(false);
    }

    fn key(&mut self, k: keyboard::Key, text: Option<&str>) -> Status {
        self.send(Event::Keyboard(keyboard::Event::KeyPressed {
            key: k.clone(),
            modified_key: k,
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: text.map(Into::into),
            repeat: false,
        }))
    }

    fn named(&mut self, k: key::Named) -> Status {
        self.key(keyboard::Key::Named(k), None)
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            let s = c.to_string();
            let status = self.key(keyboard::Key::Character(s.as_str().into()), Some(&s));
            assert_eq!(status, Status::Captured, "a key goes to the field");
        }
    }

    /// The shell's draw in `mode` after a redraw: RGBA of the window.
    fn frame(&mut self, mode: Mode) -> Vec<u8> {
        self.app.set_mode(mode);
        let cache = std::mem::take(&mut self.cache);
        let r = &mut self.renderer;
        let mut ui = UserInterface::build(self.app.view(), self.window, cache, r);
        let mut messages = Vec::new();
        let redraw = [Event::Window(
            window::Event::RedrawRequested(Instant::now()),
        )];
        let _ = ui.update(&redraw, self.cursor, r, &mut clipboard::Null, &mut messages);
        let theme = Theme::Dark;
        let base = theme.base();
        let style = Style {
            text_color: base.text_color,
        };
        ui.draw(r, &theme, &style, self.cursor);
        let size = Size::new(self.window.width as u32, self.window.height as u32);
        let rgba = r.screenshot(size, 1.0, base.background_color);
        self.cache = ui.into_cache();
        rgba
    }

    fn pixel(&self, img: &[u8], (x, y): (f32, f32)) -> [u8; 3] {
        let i = ((y as usize) * self.window.width as usize + x as usize) * 4;
        [img[i], img[i + 1], img[i + 2]]
    }

    /// The open save field as drawn, read through the live widget tree.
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
        let mut ui = UserInterface::build(self.app.view(), self.window, cache, r);
        let mut find = Find(None);
        ui.operate(r, &mut find);
        self.cache = ui.into_cache();
        find.0
    }

    /// The message under the name as the app's layer places it: its rectangle and text.
    fn named_block(&self) -> Option<(Rectangle, &'static str)> {
        self.app.message_layer().named_block(self.window)
    }

    /// The open preset list's row `row` (the menu's row, separators counted).
    fn row_rect(&self, row: usize) -> Rectangle {
        let open = self.app.context_menu().current().expect("the list");
        let listed = self.app.listed();
        let rows = listed.rows();
        let laid = Laid::presets(
            &rows,
            &Regions::PRODUCT,
            self.window,
            Some(listed.tagged_row()),
        );
        let place = context::place_of(open, &laid, None, (&Regions::PRODUCT, self.window), None);
        place.row_rect(&laid, row).expect("a row in a column")
    }
}

/// The block's fill, edge and badge read on the frame `img` of `rig` at the block `b`, in
/// `mode`: the edge's outer column on the middle row is `--c-fail`, the fill between the edge
/// and the badge `--mn-block`, the badge's middle `--c-fail`, the bar's middle `--c-fail-on`.
fn assert_block_drawn(rig: &Rig, img: &[u8], b: Rectangle, mode: Mode, what: &str) {
    let p = palette(mode);
    let near = |got: [u8; 3], want: Color, tol: i32, part: &str| {
        let want = rgb8(want);
        let ok = (0..3).all(|i| (i32::from(got[i]) - i32::from(want[i])).abs() <= tol);
        assert!(ok, "{what} {mode:?}: {part} {got:?}, want {want:?}");
    };
    let mid = b.y + 12.0;
    near(rig.pixel(img, (b.x, mid)), p.fail(), 12, "edge");
    near(rig.pixel(img, (b.x + 4.0, mid)), p.menu_bg, 2, "fill");
    near(
        rig.pixel(img, (b.x + 10.0, b.y + 7.0)),
        p.fail(),
        2,
        "badge",
    );
    near(
        rig.pixel(img, (b.x + 16.0, b.y + 12.0)),
        p.fail_on(),
        2,
        "bar",
    );
    near(
        rig.pixel(img, (b.x + b.width - 4.0, mid)),
        p.menu_bg,
        2,
        "fill, right",
    );
}

// ---------------------------------------------------------------------------------------
// L-1 · the block
// ---------------------------------------------------------------------------------------

/// L-1: for each of [`TEXTS`] (and the fallback), one line, height 25, width = the measured text
/// plus 41, the text from x 31 on the baseline 16.45, the badge (8, 4.5, 16 × 16) and its bar
/// (12, 11.5, 8 × 2) in block coordinates, the edge in `--c-fail` (= `--c-meter-over`), the
/// badge's bar in `--c-fail-on` (= `--c-plot`), the fill `--mn-block`; drawn so on the product
/// frame in both modes.
#[test]
fn ds_v02_l1_message_block() {
    theme::load_fonts();
    for f in every_failure() {
        let text = f.text();
        let measured = advance(text, TEXT_FACE, TEXT_PX).round();
        assert_eq!(size_of(text), Size::new(measured + 41.0, 25.0), "{text}");
        let rect = Rectangle::new(Point::new(100.0, 50.0), size_of(text));
        let t = text_of(rect, text);
        assert_eq!(t.position.x, 131.0, "text x 31: {text}");
        // One line: the canvas text has no width to wrap at.
        assert_eq!(t.max_width, f32::INFINITY, "never wrapped: {text}");
        assert!(!text.contains('\n'), "{text}");
    }
    assert_eq!(
        BADGE,
        Rectangle::new(Point::new(8.0, 4.5), Size::new(16.0, 16.0))
    );
    assert_eq!(
        MARK,
        Rectangle::new(Point::new(12.0, 11.5), Size::new(8.0, 2.0))
    );
    assert_eq!(theme::HINT_RADIUS, 12.0);
    assert_eq!(theme::HINT_BADGE_RADIUS, 5.0);
    assert_eq!(CARET_R, 1.0);
    // The roles: the edge and badge `--c-fail` = `--c-meter-over`, the bar `--c-fail-on` =
    // `--c-plot`, the fill `--mn-block` (their values: `theme::ds2_tests`' token rows).
    for p in [&LIGHT, &DARK] {
        assert_eq!(p.fail(), p.meter_clip, "one value, one source");
        assert_eq!(p.fail_on(), p.display_bg_mid);
    }

    // Drawn: a failed `Set as default` (no folder), the block at (488, 26) in both modes.
    let mut rig = Rig::new(BIG, None);
    assert!(matches!(
        rig.app.set_default_preset(),
        crate::app::Defaulted::Failed { .. }
    ));
    let (b, text) = rig.named_block().expect("the message");
    assert_eq!(text, TEXTS[14]);
    assert_eq!((b.x, b.y, b.height), (488.0, 26.0, 25.0));
    for mode in MODES {
        let img = rig.frame(mode);
        assert_block_drawn(&rig, &img, b, mode, "text 15");
        // The drawn baseline: the first cap's (`N`) stem ends at 16.45 ± 0.5 in the block.
        let bottom = stem_bottom(&rig, &img, b, mode);
        assert!(
            (bottom - 16.45).abs() <= 0.5,
            "text 15 {mode:?}: the N's stem ends at {bottom:.2}, want 16.45 ± 0.5"
        );
    }
}

/// Where the stem of the first glyph of the block `b` ends, rows below the block's top, read on
/// the frame `img` in `mode`: in the column of x 31 … 37 with the most ink, each row's coverage
/// (its distance from `--mn-block` towards `--c-ink`) on rows 3 … 21 (inside the edge), the last
/// inked row plus its coverage.
fn stem_bottom(rig: &Rig, img: &[u8], b: Rectangle, mode: Mode) -> f32 {
    let p = palette(mode);
    let (fill, ink) = (rgb8(p.menu_bg), rgb8(p.ink));
    let sum = |c: [u8; 3]| c.iter().map(|&v| f32::from(v)).sum::<f32>();
    let span = sum(ink) - sum(fill);
    let coverage = |x: f32, row: f32| {
        let got = sum(rig.pixel(img, (b.x + x, b.y + row)));
        ((got - sum(fill)) / span).clamp(0.0, 1.0)
    };
    // Inside the edge (1.5 px and its anti-aliased row).
    let rows = 3..b.height as usize - 3;
    let column = (31..=37)
        .map(|x| x as f32)
        .max_by(|&a, &c| {
            let total = |x: f32| rows.clone().map(|r| coverage(x, r as f32)).sum::<f32>();
            total(a).total_cmp(&total(c))
        })
        .expect("columns");
    let last = rows
        .rev()
        .find(|&r| coverage(column, r as f32) > 0.05)
        .expect("an inked row") as f32;
    last + coverage(column, last)
}

// ---------------------------------------------------------------------------------------
// L-2 · under the preset name
// ---------------------------------------------------------------------------------------

/// L-2: (488, 26) at 1312 × 668 and (222, 26) at 920 × 384; with the analyzer drawer shown, a
/// drawn block that would come within 4 px of it has its right edge at 833 at 1312 and 441 at 920
/// (left = W − 479 − the drawn block: texts 15 and 4), one that does not stays (text 11 at
/// 1312, text 1 at 920). The drawn widths are the boards' within 4 px. At every
/// size of the size list and the smallest, with and without each drawer, every block lies inside
/// the window, its top > 22, and it does not meet a shown drawer.
#[test]
fn ds_v02_l2_message_place() {
    theme::load_fonts();
    let r = &Regions::PRODUCT;
    let at = |window: Size, size: Size, drawers: &[Rectangle]| {
        let b = under_name(r, window, size, drawers).expect("the name");
        (b.x, b.y)
    };
    let analyzer = |window| crate::hoverpanel::layer::panel_rect(Which::Analyzer, r, window);
    assert_eq!(analyzer(BIG).x, 837.0, "the drawer at W − 475");
    assert_eq!(analyzer(SMALL).x, 445.0);
    // The drawn blocks of texts 15, 11, 4 and 1, and the boards' widths (worked examples).
    let [w15, w11, w4, w1] = [14, 10, 3, 0].map(|i| size_of(TEXTS[i]));
    for (size, board) in [(w15, 371.0), (w11, 333.0), (w4, 254.0), (w1, 215.0)] {
        assert!(
            (size.width - board).abs() <= 4.0,
            "{size:?} vs the board's {board}"
        );
        assert_eq!(at(BIG, size, &[]), (488.0, 26.0));
        assert_eq!(at(SMALL, size, &[]), (222.0, 26.0));
    }
    let (big, small) = (&[analyzer(BIG)][..], &[analyzer(SMALL)][..]);
    assert_eq!(at(BIG, w15, big), (1312.0 - 479.0 - w15.width, 26.0));
    assert_eq!(at(BIG, w15, big).0 + w15.width, 833.0, "right edge 833");
    assert_eq!(at(SMALL, w15, small).0 + w15.width, 441.0, "right edge 441");
    assert_eq!(at(SMALL, w15, small), (920.0 - 479.0 - w15.width, 26.0));
    assert_eq!(at(SMALL, w4, small), (920.0 - 479.0 - w4.width, 26.0));
    assert!(488.0 + w11.width <= 833.0, "text 11 clear of the drawer");
    assert_eq!(at(BIG, w11, big), (488.0, 26.0), "text 11 stays");
    assert!(222.0 + w1.width <= 441.0, "text 1 clear of the drawer");
    assert_eq!(at(SMALL, w1, small), (222.0, 26.0), "text 1 stays");

    // The app's layer: the drawers it is given, the measured block.
    let named = Named {
        failure: Failure::DefaultFailed,
        goes_on_input: true,
    };
    let layer = Layer::new(r, Some(named), [true, false], None);
    let (b, _) = layer.named_block(SMALL).expect("shown");
    assert_eq!(b.x + b.width, 441.0, "4 px left of the drawer");

    let mut windows: Vec<Size> = SIZES
        .iter()
        .map(|s| Size::new(s.width as f32, s.height as f32))
        .collect();
    windows.push(SMALL);
    for window in windows {
        let both = [Which::Analyzer, Which::Output]
            .map(|w| crate::hoverpanel::layer::panel_rect(w, r, window));
        for drawers in [&[][..], &both[..1], &both[1..], &both[..]] {
            for f in every_failure() {
                let size = size_of(f.text());
                let b = under_name(r, window, size, drawers).expect("the name");
                let what = format!("{} at {window:?}, {} drawers", f.text(), drawers.len());
                assert!(
                    b.x >= 4.0 && b.x + b.width <= window.width - 4.0,
                    "{what}: {b:?}"
                );
                assert!(
                    b.y > 22.0 && b.y + b.height <= window.height - 4.0,
                    "{what}"
                );
                for d in drawers {
                    assert!(b.intersection(d).is_none(), "{what}: meets {d:?}");
                    assert!(b.x + b.width <= d.x - 4.0 || b.x >= d.x + d.width, "{what}");
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// L-3 · beside a greyed row
// ---------------------------------------------------------------------------------------

/// L-3: the block's x = the column's right edge + 4, top = the row's top − 2: (672, 161) at
/// 1312 × 668 for the boards' sixth preset (text 12, 319 wide, ending at 991), (364, row − 2) at
/// 920 × 384; flipped 4 px left of a further column near the right edge; the clamp to W − 4 − w
/// where neither side has room; unchanged with the drawers shown.
#[test]
fn ds_v02_l3_reason_place() {
    theme::load_fonts();
    let r = &Regions::PRODUCT;
    let entries = board_listing();
    let shown = listed(&entries, "Drum bus");
    let big = reasons(opened(), shown, r, BIG);
    assert_eq!(big.len(), 1, "one greyed row");
    let reason = big[0];
    assert_eq!(reason.failure, Failure::Greyed(Greyed::Format));
    assert_eq!(reason.row.height, 21.0);
    assert_eq!((reason.block.x, reason.block.y), (672.0, 161.0));
    assert_eq!(reason.block.y, reason.row.y - 2.0);
    assert_eq!(reason.block.width, 319.0);
    assert_eq!(reason.block.x + reason.block.width, 991.0);

    let small = reasons(opened(), shown, r, SMALL);
    let reason = small[0];
    assert_eq!(reason.block.x, 364.0, "the list 222 … 360");
    assert_eq!(reason.block.y, reason.row.y - 2.0);

    // Forced into further columns at 920 × 384 (four: 362, 502, 642, 82): a greyed preset in the
    // column at 642 flips to its left, 642 − 4 − 319 = 319; one in the column at 82 stays right
    // of it, 220 + 4 = 224.
    let names = numbered(60);
    let first = presets::split(
        &presets::rows(&listing(&names, &[]), BUILT_IN, false),
        r.lists.form(),
        23.0,
        SMALL,
        4,
    );
    let per_column = first.further[0].len();
    let in_column = |c: usize| first.further[c].start - 2;
    let greyed = [in_column(2), in_column(3)];
    let entries = listing(&names, &greyed);
    let laid = reasons(opened(), listed(&entries, BUILT_IN), r, SMALL);
    assert_eq!(laid.len(), 2, "{per_column} per column");
    assert_eq!(laid[0].block.x, 319.0, "flipped left of the column at 642");
    assert_eq!(laid[1].block.x, 224.0, "right of the column at 82");

    // The clamp: a column with no room on either side.
    let column = Rectangle::new(Point::new(200.0, 23.0), Size::new(600.0, 300.0));
    let row = Rectangle::new(Point::new(203.0, 100.0), Size::new(594.0, 21.0));
    let b = beside_row(row, column, Size::new(319.0, 25.0), SMALL);
    assert_eq!((b.x, b.y), (920.0 - 4.0 - 319.0, 98.0));

    // A drawer shown changes nothing (the reason lies over it).
    let entries = board_listing();
    for drawers in [[false, false], [true, false], [true, true]] {
        let layer = Layer::new(
            r,
            None,
            drawers,
            Some((opened(), listed(&entries, "Drum bus"))),
        );
        let laid = layer.reasons(SMALL);
        assert_eq!(laid, small, "{drawers:?}");
    }
}

// ---------------------------------------------------------------------------------------
// L-4 · its layer and its input
// ---------------------------------------------------------------------------------------

/// L-4: with a greyed row's reason drawn over a further column of the list, a press there
/// chooses the row under it (the preset loads) and the block is drawn above the list; with the
/// save field open and its message shown, a typed key edits the field (taken by the field) and
/// Escape closes it (P-24). The layer captures no event and shows no pointer look.
#[test]
fn ds_v02_l4_message_takes_no_input() {
    // Over the list: 40 presets at 1312 × 668, the fourth greyed (first column), its reason
    // reaching over the second column (670 … 850); `Preset 030`, in that column, saved.
    let temp = TempStore::new("message-l4");
    let names = numbered(40);
    let target = "Preset 030";
    let preset = Preset::of(&EqSnapshot::default());
    temp.store.save(target, &preset).expect("save");
    let mut rig = Rig::new(BIG, Some(&temp));
    rig.app.open_presets_on(listing(&names, &[3]), None);
    let greyed = rig.row_rect(3 + 2);
    rig.move_to(greyed.center());
    let (_, reason) = (rig.app.message_layer().reasons(BIG))
        .into_iter()
        .map(|r| (r.row, r.block))
        .find(|(row, _)| *row == greyed)
        .expect("the reason");
    // A row of the second column under the block.
    let under = (0..names.len())
        .map(|i| (i, rig.row_rect(i + 2)))
        .find(|(_, r)| r.x >= 670.0 && r.y + r.height > reason.y && r.y < reason.y + reason.height)
        .expect("a row under the reason");
    let pick = Point::new(under.1.center_x(), under.1.y + under.1.height / 2.0);
    assert!(reason.contains(pick), "{pick:?} on the reason {reason:?}");
    // The block above the list there: drawn while the pointer is on the greyed row.
    let img = rig.frame(Mode::Dark);
    assert_block_drawn(&rig, &img, reason, Mode::Dark, "the reason over the list");
    // The pointer moves to the row under the block (the reason goes) and presses it.
    let name = names[under.0].clone();
    temp.store.save(&name, &preset).expect("save");
    rig.click(pick);
    assert_eq!(
        rig.app.preset_label(),
        name,
        "the press chose the row under it"
    );
    assert!(
        rig.app.context_menu().current().is_none(),
        "the list closed (P-9)"
    );

    // The save field open with a message: keys go to the field.
    let mut rig = Rig::new(BIG, None);
    rig.app.update(Message::SavePreset);
    rig.type_text("a/b");
    assert_eq!(rig.named(key::Named::Enter), Status::Captured);
    let failure = rig.app.save_field().and_then(|f| f.failure());
    assert_eq!(failure.map(Failure::text), Some(TEXTS[3]));
    rig.type_text("c");
    assert_eq!(
        rig.shown().map(|s| s.text),
        Some("c".to_owned()),
        "the key edited the field"
    );
    assert_eq!(rig.app.save_field().and_then(|f| f.failure()), None);
    rig.type_text("/");
    let _ = rig.named(key::Named::Enter);
    assert!(rig.app.save_field().and_then(|f| f.failure()).is_some());
    assert_eq!(rig.named(key::Named::Escape), Status::Captured);
    assert!(rig.app.save_field().is_none(), "Escape closed it (P-24)");
    assert_eq!(rig.named_block(), None);

    // The layer itself: no capture, no pointer look, for every event it sees.
    let named = Named {
        failure: Failure::LoadFailed,
        goes_on_input: true,
    };
    let layer = Layer::new(&Regions::PRODUCT, Some(named), [false; 2], None);
    let mut state = State::default();
    let bounds = Rectangle::new(Point::ORIGIN, BIG);
    let on = mouse::Cursor::Available(Point::new(500.0, 30.0));
    let press = CanvasEvent::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let action = canvas::Program::update(&layer, &mut state, &press, bounds, on);
    let (message, _, status) = action.expect("an action").into_inner();
    assert_eq!(message, Some(Message::DismissFailure));
    assert_eq!(status, Status::Ignored, "the press goes on");
    let interaction = canvas::Program::mouse_interaction(&layer, &state, bounds, on);
    assert_eq!(interaction, mouse::Interaction::None);
}

// ---------------------------------------------------------------------------------------
// L-5 – L-7 · when it shows and goes
// ---------------------------------------------------------------------------------------

/// The field's selection: wholly selected.
fn wholly_selected(rig: &mut Rig, text: &str) -> bool {
    rig.shown()
        .is_some_and(|s| s.text == text && s.mark == Mark::Selection(0, text.chars().count()))
}

/// L-5 – L-7 (a): Enter on `Drums / room` shows text 4 with the text wholly selected; an Arrow
/// key keeps it; a typed key hides it; Enter on `.x` shows text 6; Escape hides it; a write made
/// to fail shows text 10 and keeps the field open, its text selected, and the name's tone as it
/// was.
#[test]
fn ds_v02_l5_field_message_life() {
    let mut rig = Rig::new(BIG, None);
    rig.app.update(Message::SavePreset);
    rig.type_text("Drums / room");
    let _ = rig.named(key::Named::Enter);
    let (b, text) = rig.named_block().expect("the message");
    assert_eq!(text, "Not saved. No / \\ : * ? \" < > | in a name.");
    assert_eq!((b.x, b.y), (488.0, 26.0));
    assert!(wholly_selected(&mut rig, "Drums / room"), "P-25");
    for mode in MODES {
        let img = rig.frame(mode);
        assert_block_drawn(&rig, &img, b, mode, "text 4");
    }
    let _ = rig.named(key::Named::ArrowLeft);
    assert_eq!(
        rig.named_block().map(|(_, t)| t),
        Some(TEXTS[3]),
        "the caret moved: kept"
    );
    let _ = rig.named(key::Named::ArrowRight);
    assert!(rig.named_block().is_some());
    rig.type_text("x");
    assert_eq!(rig.named_block(), None, "the text changed: gone");
    // Empty, then `.x`.
    let _ = rig.named(key::Named::End);
    for _ in 0..20 {
        let _ = rig.named(key::Named::Backspace);
    }
    rig.type_text(".x");
    let _ = rig.named(key::Named::Enter);
    assert_eq!(
        rig.named_block().map(|(_, t)| t),
        Some("Not saved. A name cannot start with a full stop.")
    );
    let _ = rig.named(key::Named::Escape);
    assert!(rig.app.save_field().is_none());
    assert_eq!(rig.named_block(), None, "the field closed: gone");

    // A failed write (no preset folder): text 10, the field open and selected, the tone kept.
    let label = rig.app.preset_label().to_owned();
    let dimmed = rig.app.state().undo.differs_from_preset();
    rig.app.update(Message::SavePreset);
    rig.type_text("Vocal bus");
    let _ = rig.named(key::Named::Enter);
    rig.app.settle_saves();
    assert_eq!(
        rig.named_block().map(|(_, t)| t),
        Some("Not saved. The preset folder cannot be written to.")
    );
    assert!(rig.app.save_field().is_some(), "P-30: open");
    assert!(wholly_selected(&mut rig, "Vocal bus"), "P-30: selected");
    assert_eq!(rig.app.preset_label(), label);
    assert_eq!(rig.app.state().undo.differs_from_preset(), dimmed);
    // Enter again: the same text written again; the field stays open with its message while
    // that write runs, and the failed write sets the message again.
    let _ = rig.named(key::Named::Enter);
    assert!(rig.app.save_field().is_some(), "open while writing");
    assert_eq!(rig.named_block().map(|(_, t)| t), Some(TEXTS[9]));
    rig.app.settle_saves();
    assert_eq!(rig.named_block().map(|(_, t)| t), Some(TEXTS[9]));
}

/// L-5 – L-7 (b): a pick of a removed file shows text 11 under the name with the list closed;
/// with no input it is still shown after any number of frames (no timer); a press on the plot
/// (on the block) hides it and still does its own act (a double-click there makes a band); a key
/// hides it; a failed `Set as default` shows text 15.
#[test]
fn ds_v02_l6_message_life() {
    let mut rig = Rig::new(BIG, None);
    let names = vec!["Gone".to_owned(), "Kept".to_owned()];
    rig.app.open_presets_on(listing(&names, &[]), None);
    let gone = rig.row_rect(2);
    rig.click(gone.center());
    assert!(
        rig.app.context_menu().current().is_none(),
        "the list closed"
    );
    let (b, text) = rig.named_block().expect("the message");
    assert_eq!(
        text,
        "Not loaded. The preset\u{2019}s file is gone or unreadable."
    );
    assert_eq!((b.x, b.y), (488.0, 26.0));
    assert_eq!(rig.app.preset_label(), BUILT_IN, "nothing changed (P-17)");
    let later = Instant::now() + Duration::from_secs(3600);
    for i in 0..5 {
        rig.app
            .update(Message::Tick(later + Duration::from_secs(i)));
        let _ = rig.frame(Mode::Dark);
    }
    assert!(rig.named_block().is_some(), "no timer");
    let img = rig.frame(Mode::Light);
    assert_block_drawn(&rig, &img, b, Mode::Light, "text 11");

    // A double-click on the block: the first press hides it, the pair makes a band there.
    let on = Point::new(b.x + 100.0, b.y + 12.0);
    let bands = |rig: &Rig| {
        rig.app
            .state()
            .snapshot
            .bands
            .iter()
            .filter(|s| s.used)
            .count()
    };
    assert_eq!(bands(&rig), 0);
    rig.move_to(on);
    let _ = rig.button(true);
    assert_eq!(rig.named_block(), None, "the press hid it");
    let _ = rig.button(false);
    let _ = rig.button(true);
    let _ = rig.button(false);
    assert_eq!(bands(&rig), 1, "the press did its own act");

    // A failed `Set as default` (no preset folder), with the band taken back (the name not
    // dimmed, P-36).
    rig.app.update(Message::Undo);
    let failed = rig.app.set_default_preset();
    assert!(matches!(failed, crate::app::Defaulted::Failed { .. }));
    assert_eq!(
        rig.named_block().map(|(_, t)| t),
        Some("Not set as default. The preset folder cannot be written to.")
    );
    // A key hides it (and goes where it goes without it).
    let _ = rig.key(keyboard::Key::Character("q".into()), Some("q"));
    assert_eq!(rig.named_block(), None, "a key hid it");
}

/// DS-5 (b) (review minor 1): a retry that fails again shows its message in the same frame —
/// with text 11 shown and the list open again, one press on the gone row publishes the dismiss
/// before the load, so after that one batch text 11 is shown (a later re-stacking that puts the
/// message below an acting layer would show nothing).
#[test]
fn ds_v02_l6_retry_fails_again_same_frame() {
    let mut rig = Rig::new(BIG, None);
    let names = vec!["Gone".to_owned(), "Kept".to_owned()];
    rig.app.open_presets_on(listing(&names, &[]), None);
    rig.click(rig.row_rect(2).center());
    let gone = "Not loaded. The preset\u{2019}s file is gone or unreadable.";
    assert_eq!(rig.named_block().map(|(_, t)| t), Some(gone));

    rig.app.open_presets_on(listing(&names, &[]), None);
    assert_eq!(
        rig.named_block().map(|(_, t)| t),
        Some(gone),
        "kept by the opening"
    );
    rig.move_to(rig.row_rect(2).center());
    let (_, published) = rig.send_logged(Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Left,
    )));
    let (_, released) = rig.send_logged(Event::Mouse(mouse::Event::ButtonReleased(
        mouse::Button::Left,
    )));
    let batch: Vec<Message> = published.into_iter().chain(released).collect();
    let dismiss = batch
        .iter()
        .position(|m| *m == Message::DismissFailure)
        .expect("the press dismissed the message");
    assert_eq!(dismiss, 0, "the dismiss first: {batch:?}");
    assert!(batch.len() > 1, "and the pick acted: {batch:?}");
    assert_eq!(
        rig.named_block().map(|(_, t)| t),
        Some(gone),
        "shown again after the batch"
    );
    assert!(
        rig.app.context_menu().current().is_none(),
        "the list closed"
    );
}

/// L-5 – L-7 (c): the pointer onto a greyed row (format 2) shows text 12 at anchor B in the
/// same frame; onto the next row, gone; back, and Escape with the pointer on it: gone with the
/// list. (There is no `Hints` switch to turn off: the reason reads none.)
#[test]
fn ds_v02_l7_reason_life() {
    let mut rig = Rig::new(BIG, None);
    rig.app
        .open_presets_on(board_listing(), Some("Lead vocal air".to_owned()));
    let greyed = rig.row_rect(5 + 2);
    let block = Rectangle::new(Point::new(672.0, 161.0), Size::new(319.0, 25.0));
    rig.move_to(greyed.center());
    for mode in MODES {
        let img = rig.frame(mode);
        assert_block_drawn(&rig, &img, block, mode, "text 12");
    }
    let next = rig.row_rect(6 + 2);
    rig.move_to(next.center());
    let img = rig.frame(Mode::Dark);
    let ground = rig.pixel(&img, (block.x + 4.0, block.y + 12.0));
    assert_ne!(ground, rgb8(DARK.menu_bg), "gone with the pointer");
    rig.move_to(greyed.center());
    let img = rig.frame(Mode::Dark);
    assert_block_drawn(&rig, &img, block, Mode::Dark, "back");
    let _ = rig.named(key::Named::Escape);
    assert!(
        rig.app.context_menu().current().is_none(),
        "Escape closed the list"
    );
    let img = rig.frame(Mode::Dark);
    let ground = rig.pixel(&img, (block.x + 4.0, block.y + 12.0));
    assert_ne!(ground, rgb8(DARK.menu_bg), "gone with the list");
    assert_eq!(rig.named_block(), None, "nothing under the name");
}

// ---------------------------------------------------------------------------------------
// The silent cases
// ---------------------------------------------------------------------------------------

/// Every file under `dir`, with its bytes, sorted by path (directories walked, links not
/// followed).
fn files_under(dir: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut open = vec![dir.to_owned()];
    while let Some(d) = open.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(t) if t.is_dir() => open.push(path),
                _ => {
                    let bytes = std::fs::read(&path).unwrap_or_default();
                    out.push((path, bytes));
                }
            }
        }
    }
    out.sort();
    out
}

/// Revision 1, silent case (a): `Drum bus` loaded, the list opened on it (readable, so `Set as
/// default` is enabled), its file then removed; a press on `Set as default` closes the list
/// (P-9), takes the `Defaulted::NoFile` path and shows **no** message: nothing was written —
/// every file under the store (the marker naming `Kept` included) is as it was.
#[test]
fn fix_msg_cases_a_set_default_with_the_file_gone_shows_nothing() {
    let temp = TempStore::new("msg-nofile");
    let preset = Preset::of(&EqSnapshot::default());
    let mut drum_bus = EqSnapshot::default();
    drum_bus.bands[0].used = true;
    temp.store
        .save("Drum bus", &Preset::of(&drum_bus))
        .expect("save");
    temp.store.save("Kept", &preset).expect("save");
    temp.store.set_default(Some("Kept")).expect("the marker");
    let mut rig = Rig::new(BIG, Some(&temp));
    rig.app.update(Message::OpenPresets);
    rig.click(rig.row_rect(2).center());
    assert_eq!(rig.app.preset_label(), "Drum bus");
    rig.app.update(Message::OpenPresets);
    let rows = rig.app.listed().rows();
    assert!(
        matches!(&rows[7], context::Row::Action { label, enabled: true, .. }
            if label == presets::SET_DEFAULT),
        "`Set as default` enabled: {:?}",
        rows[7]
    );
    std::fs::remove_file(temp.store.dir().join("Drum bus.json")).expect("remove");
    let root = temp
        .store
        .dir()
        .parent()
        .expect("the store's root")
        .to_owned();
    let before = files_under(&root);
    assert!(before.iter().any(|(p, _)| p.ends_with("Kept.json")));

    rig.click(rig.row_rect(7).center());
    assert!(
        rig.app.context_menu().current().is_none(),
        "the press acted: the list closed"
    );
    assert_eq!(rig.named_block(), None, "no message");
    let img = rig.frame(Mode::Dark);
    let at = rig.pixel(&img, (488.0 + 4.0, 26.0 + 12.0));
    assert_ne!(at, rgb8(DARK.menu_bg), "no block drawn under the name");
    assert_eq!(files_under(&root), before, "nothing written");
    assert_eq!(temp.store.default_name().as_deref(), Some("Kept"));
    // The path it took: the same call again is `NoFile`, and still silent.
    assert!(matches!(
        rig.app.set_default_preset(),
        crate::app::Defaulted::NoFile
    ));
    assert_eq!(rig.named_block(), None);
}

/// Revision 1, silent case (b): an entry whose read fails with an I/O error — neither Format,
/// Parse nor TooLarge; here a symbolic link to itself, which Linux opens with `ELOOP` (also as
/// root) — is greyed, and its reason is text 13, drawn beside it with the pointer on it.
#[test]
#[cfg_attr(
    not(unix),
    ignore = "a self-referencing symbolic link (the Io read error) needs a Unix file system"
)]
fn fix_msg_cases_b_an_io_read_error_greys_with_w143_13() {
    let temp = TempStore::new("msg-io");
    temp.store
        .save("Drum bus", &Preset::of(&EqSnapshot::default()))
        .expect("save");
    let dir = temp.store.dir().to_owned();
    #[cfg(unix)]
    std::os::unix::fs::symlink("Loop.json", dir.join("Loop.json")).expect("the link");
    #[cfg(not(unix))]
    let _ = dir;
    let mut rig = Rig::new(BIG, Some(&temp));
    rig.app.update(Message::OpenPresets);
    let list = rig.app.preset_list();
    assert_eq!(
        list.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        ["Drum bus", "Loop"]
    );
    let error = list[1].unreadable.clone().expect("greyed");
    assert!(
        matches!(error, crate::preset::PresetError::Io(..)),
        "an I/O error, not Format, Parse, TooLarge or NotFound: {error:?}"
    );
    assert!(list[1].is_greyed());
    let rows = rig.app.listed().rows();
    assert!(
        matches!(&rows[3], context::Row::Action { label, enabled: false, .. } if label == "Loop"),
        "the row greyed: {:?}",
        rows[3]
    );

    let row = rig.row_rect(3);
    let laid = rig.app.message_layer().reasons(BIG);
    assert_eq!(laid.len(), 1, "one greyed row");
    assert_eq!(laid[0].row, row);
    assert_eq!(laid[0].failure, Failure::Greyed(Greyed::NotPreset));
    assert_eq!(laid[0].failure.text(), TEXTS[12]);
    assert_eq!(
        TEXTS[12], "Cannot load. The file is not a readable preset.",
        "text 13"
    );
    rig.move_to(row.center());
    for mode in MODES {
        let img = rig.frame(mode);
        assert_block_drawn(&rig, &img, laid[0].block, mode, "text 13");
    }
}
