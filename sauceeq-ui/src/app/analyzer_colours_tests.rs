//! The `?` menu's analyzer colours list and the kept style through `SauceApp`: the list's rows,
//! check and place; a click that draws the spectrum in the style at once in every window on the
//! holder and keeps it on the machine; nothing of it in the session, a preset, a slot or the
//! undo history. Every app that keeps the style is on a holder of the test's own over a
//! temporary folder ([`TempFolder`]); no test touches the process's holder or the user's folder.

use std::sync::Arc;

use iced::{Point, Rectangle, Size};

use super::{Message, SauceApp};
use crate::backend::MockBackend;
use crate::graph::draw::analyzer::AnalyzerStyle;
use crate::menus::context::{self, Command, Laid, Place, Row};
use crate::menus::help;
use crate::menus::window_size::Lists;
use crate::regions::Regions;
use crate::settings::KeptHolder;
use crate::settings::kept::tests::TempFolder;

/// The reference window (the rig's, 1187 × 712 — no product size), the product's default window
/// (`window::PRODUCT_WINDOW`) and the smallest (`window::MIN_UI_SIZE`).
const DEFAULT: Size = Size::new(1187.0, 712.0);
const PRODUCT: Size = Size::new(1312.0, 668.0);
const SMALLEST: Size = Size::new(920.0, 384.0);
const _: () = assert!(
    PRODUCT.width == crate::window::PRODUCT_WINDOW.0
        && PRODUCT.height == crate::window::PRODUCT_WINDOW.1
);
const _: () = assert!(
    SMALLEST.width as f64 == crate::window::MIN_UI_SIZE.width
        && SMALLEST.height as f64 == crate::window::MIN_UI_SIZE.height
);

/// The product's `?` menu with `style` checked, laid out as the layer lays it out, and the index
/// of its `Analyzer colours ▸` row.
fn laid_help(style: AnalyzerStyle) -> (Vec<Row>, Laid, usize) {
    crate::theme::load_fonts();
    let rows = help::rows_checking(Default::default(), Some(&Lists::fresh()), style);
    let laid = Laid::on(&rows, &Regions::PRODUCT);
    let at = rows
        .iter()
        .position(|r| r.label() == Some("Analyzer colours"));
    (rows, laid, at.expect("an Analyzer colours row"))
}

/// The open menu's place in `window` with its `Analyzer colours` list open.
fn placed(laid: &Laid, row: usize, window: Size) -> Place {
    let outer = help::place(laid.size(), &Regions::PRODUCT, window);
    Place::around(outer, laid, Some(row), window)
}

/// The list: four rows in order — `Grey`, `Two-tone`, `Prism`, `Heat` — each enabled, choosing
/// its style, the style in force checked and only it. Hung from its row: its top 6 px above the
/// row's top, 96 high, 132 wide, 2 px left of the menu (x W − 328 … W − 196), its first row level
/// with the row: x 984 … 1116 at the product's default window 1312, 859 … 991 at 1187 and
/// 592 … 724 at 920, y 169 … 265 under the full menu's rows (the row at y 175). Every place read from the
/// layer's layout.
#[test]
fn analyzer_colours_list() {
    for current in AnalyzerStyle::ALL {
        let (rows, _, at) = laid_help(current);
        let list = rows[at].submenu().expect("a submenu row");
        let seen: Vec<_> = list
            .iter()
            .map(|r| match r {
                Row::Action {
                    label,
                    command,
                    enabled,
                    checked,
                } => (label.as_str(), *command, *enabled, *checked),
                other => panic!("an action row: {other:?}"),
            })
            .collect();
        let want = [
            ("Grey", AnalyzerStyle::Grey),
            ("Two-tone", AnalyzerStyle::TwoTone),
            ("Prism", AnalyzerStyle::Prism),
            ("Heat", AnalyzerStyle::Heat),
        ]
        .map(|(label, style)| {
            let command = Command::AnalyzerColours(style);
            (label, command, true, style == current)
        });
        assert_eq!(seen, want, "{current:?} checked");
    }
    let (_, laid, at) = laid_help(AnalyzerStyle::TwoTone);
    for (window, left) in [(PRODUCT, 984.0), (DEFAULT, 859.0), (SMALLEST, 592.0)] {
        let place = placed(&laid, at, window);
        let row = place.rows(&laid)[at];
        let (parent, list) = place.sub.expect("the list open");
        assert_eq!(parent, at);
        assert_eq!(
            list,
            Rectangle::new(Point::new(left, 169.0), Size::new(132.0, 96.0)),
            "{window:?}"
        );
        assert_eq!(list.y, row.y - 6.0, "top = the row's top − 6");
        assert_eq!(place.outer.x - (list.x + list.width), 2.0, "2 px left");
        assert_eq!(list.x + list.width, window.width - 196.0);
        let ys: Vec<(f32, f32)> = place
            .sub_rows(&laid)
            .iter()
            .map(|r| (r.y, r.height))
            .collect();
        let want = [(175.0, 21.0), (196.0, 21.0), (217.0, 21.0), (238.0, 21.0)];
        assert_eq!(ys, want, "{window:?}: one well, level with the row");
    }
}

/// The fit rule for texts (a text fits its room, else it is cut with an ellipsis), the list's
/// half: every row of the analyzer colours list fits its room of 86 px
/// (`--sz-mn-choice-w` 132 − 46), the room and the label each measured as the list draws them —
/// the room from the laid list's rows, the label in the product's menu face and size.
#[test]
fn analyzer_colours_list_rows_fit_their_room() {
    let (rows, help_laid, at) = laid_help(AnalyzerStyle::TwoTone);
    let list = rows[at].submenu().expect("a submenu row");
    let place = placed(&help_laid, at, PRODUCT);
    let (_, sub) = place.sub.expect("the list open");
    assert_eq!(sub.size(), Size::new(132.0, 96.0), "the list");
    let text = Regions::PRODUCT.text;
    let mut labels = 0;
    for (row, rect) in list.iter().zip(place.sub_rows(&help_laid)) {
        let label = row.label().expect("a labelled row");
        let room = crate::widgets::list::row_parts(rect, false).text_room;
        assert_eq!(room, 86.0, "{label}: the room the list draws");
        let width = crate::widgets::menu::label_width_in(label, text.menu_face, text.menu_px);
        println!("{label}: {width:.3} in {room}");
        assert!(width <= room, "{label}: {width} in {room}");
        labels += 1;
    }
    assert_eq!(labels, 4, "every row");
}

/// A product rig whose app keeps its values on `holder` (as the plug-in editor builds it).
fn rig_on(holder: &KeptHolder) -> crate::smoke_tests::Rig {
    let mut rig = crate::smoke_tests::Rig::product();
    let backend = Arc::new(rig.mock.clone());
    rig.app = SauceApp::with_regions(backend, &Regions::PRODUCT).with_kept(holder.clone());
    rig.app
        .update(Message::Resized(crate::scenes::REFERENCE_SIZE));
    rig
}

/// RGBA bytes of `frame` (the rig's window, 1187 px wide) inside `r`.
fn crop(frame: &[u8], r: Rectangle) -> Vec<u8> {
    let w = DEFAULT.width as usize;
    let (x0, y0) = (r.x as usize, r.y as usize);
    let (x1, y1) = ((r.x + r.width) as usize, (r.y + r.height) as usize);
    let mut out = Vec::new();
    for y in y0..y1 {
        out.extend_from_slice(&frame[(y * w + x0) * 4..(y * w + x1) * 4]);
    }
    out
}

/// Through the pointer, as a user does it: a press on `?` opens the menu; the pointer on
/// `Analyzer colours` opens its list; the pointed-at row is drawn in the pointed look (the
/// pointer on `Prism`, then on `Heat`: Prism's row changes, Grey's does not); a click on `Prism`
/// sets the style, writes `"prism"` to the settings file and closes the menu — no backend call,
/// no undo state.
#[test]
fn analyzer_colours_click_sets_the_style() {
    let t = TempFolder::new("style-click");
    let holder = t.holder();
    let mut rig = rig_on(&holder);
    assert_eq!(rig.app.analyzer_style(), AnalyzerStyle::Grey);
    let help = crate::bar::layout::help_rect(&Regions::PRODUCT, DEFAULT).center();
    rig.move_to(help.x, help.y);
    rig.press();
    rig.release();
    assert!(
        matches!(
            rig.app.context_menu().current().map(|o| o.target),
            Some(context::Target::Help(Some(_)))
        ),
        "the `?` menu open"
    );
    let (_, laid, at) = laid_help(AnalyzerStyle::TwoTone);
    let place = placed(&laid, at, DEFAULT);
    let row = place.rows(&laid)[at].center();
    rig.move_to(row.x, row.y);
    let list = place.sub_rows(&laid);
    let (grey, prism, heat) = (list[0], list[2], list[3]);
    rig.move_to(prism.center_x(), prism.center_y());
    let on_prism = rig.frame();
    rig.move_to(heat.center_x(), heat.center_y());
    let on_heat = rig.frame();
    assert_ne!(
        crop(&on_prism, prism),
        crop(&on_heat, prism),
        "pointed look"
    );
    assert_eq!(
        crop(&on_prism, grey),
        crop(&on_heat, grey),
        "Grey not pointed"
    );
    let past = rig.app.state().undo.past.len();
    rig.mock.clear_calls();
    rig.move_to(prism.center_x(), prism.center_y());
    rig.press();
    rig.release();
    assert_eq!(rig.app.analyzer_style(), AnalyzerStyle::Prism);
    assert_eq!(holder.analyzer_colours(), AnalyzerStyle::Prism);
    assert!(!rig.app.context_menu().is_open(), "the menu closed");
    assert_eq!(rig.mock.calls(), Vec::new(), "no backend call");
    assert_eq!(rig.app.state().undo.past.len(), past, "no undo state");
    let text = std::fs::read_to_string(t.file().path()).expect("the file");
    assert!(text.contains("\"analyzer_colours\": \"prism\""), "{text}");
}

/// The menu's pointed-at state: the `Analyzer colours` row pointed at — the `?` menu open, the
/// pointer resting on the row, the list not entered — fills `--mn-hover` over the row's pill,
/// x W − 188 … W − 11 × y 175 … 195 (999 … 1176 at the rig's 1187; the audit's 1124 … 1302 at
/// 1312), and draws its text and its ▸ in `--mn-hover-text`. Both modes.
#[test]
fn analyzer_colours_row_pointed_at() {
    use crate::theme::{self, DARK, LIGHT, Mode};
    crate::theme::load_fonts();
    let px = |frame: &[u8], x: f32, y: f32| {
        let i = (y as usize * DEFAULT.width as usize + x as usize) * 4;
        [frame[i], frame[i + 1], frame[i + 2]]
    };
    let rgb = |c: iced::Color| {
        let [r, g, b, _] = c.into_rgba8();
        [r, g, b]
    };
    // The pixel of `frame` in `r` nearest to `c`: its largest channel difference.
    let nearest = |frame: &[u8], r: Rectangle, c: iced::Color| {
        let want = rgb(c);
        let (xs, ys) = (
            r.x as u32..(r.x + r.width) as u32,
            r.y as u32..(r.y + r.height) as u32,
        );
        ys.flat_map(|y| xs.clone().map(move |x| (x as f32, y as f32)))
            .map(|(x, y)| {
                let got = px(frame, x, y);
                (0..3).map(|i| got[i].abs_diff(want[i])).max().unwrap_or(0)
            })
            .min()
            .unwrap_or(u8::MAX)
    };
    for (mode, p) in [(Mode::Dark, &DARK), (Mode::Light, &LIGHT)] {
        let mut rig = crate::smoke_tests::Rig::product();
        let backend = Arc::new(rig.mock.clone());
        rig.app = SauceApp::with_regions(backend, &Regions::PRODUCT).with_mode(mode);
        rig.app
            .update(Message::Resized(crate::scenes::REFERENCE_SIZE));
        let help = crate::bar::layout::help_rect(&Regions::PRODUCT, DEFAULT).center();
        let (_, laid, at) = laid_help(AnalyzerStyle::TwoTone);
        let place = placed(&laid, at, DEFAULT);
        let row = place.rows(&laid)[at];
        let (_, list) = place.sub.expect("the list");
        let frame = theme::in_mode(mode, || {
            rig.move_to(help.x, help.y);
            rig.press();
            rig.release();
            rig.move_to(row.center_x(), row.center_y());
            rig.frame()
        });
        assert!(
            matches!(
                rig.app.context_menu().current().map(|o| o.target),
                Some(context::Target::Help(Some(_)))
            ),
            "{mode:?}: the `?` menu open"
        );
        assert!(
            !list.contains(row.center()),
            "{mode:?}: the list not entered"
        );
        let fill = rgb(p.menu_highlight);
        let (mid, cx) = (row.center_y(), row.center_x());
        let ((left, right), (top, bottom)) = ((999.0, 1176.0), (175.0, 195.0));
        for (x, y) in [(left, mid), (right, mid), (cx, top), (cx, bottom)] {
            assert_eq!(px(&frame, x, y), fill, "{mode:?}: the fill at ({x}, {y})");
        }
        let outside = [
            (left - 1.0, mid),
            (right + 1.0, mid),
            (cx, top - 1.0),
            (cx, bottom + 1.0),
        ];
        for (x, y) in outside {
            assert_ne!(px(&frame, x, y), fill, "{mode:?}: outside at ({x}, {y})");
        }
        for y in [top + 1.0, bottom - 1.0] {
            for x in (left as u32 + 6)..=(right as u32 - 6) {
                let x = x as f32;
                assert_eq!(px(&frame, x, y), fill, "{mode:?}: the fill at ({x}, {y})");
            }
        }
        let parts = crate::widgets::list::row_parts(row, true);
        let text = Rectangle::new(
            Point::new(parts.text_x, parts.text_line.0),
            Size::new(parts.text_room, parts.text_line.1),
        );
        let ink = p.menu_highlight_text;
        assert!(nearest(&frame, text, ink) <= 8, "{mode:?}: the text");
        assert!(nearest(&frame, parts.mark, ink) <= 8, "{mode:?}: the mark");
    }
}

/// The analyzer scene's app (Pre and Post fed pink noise, dark): the spectrum each style draws.
fn spectrum_app() -> SauceApp {
    crate::scenes::analyzer_form(true, true).app()
}

/// Chooses `style` in `app`'s `?` menu as its list's click publishes it.
fn choose(app: &mut SauceApp, style: AnalyzerStyle) {
    app.update(Message::OpenHelp);
    let open = app.context_menu().current().expect("the `?` menu");
    let event = context::Event::Choose(open.serial, Command::AnalyzerColours(style));
    app.update(Message::ContextMenu(event));
}

/// A window of `app` at the scene's size, the pointer outside.
fn window(app: SauceApp) -> crate::mode_cache_product_tests::Window {
    let size = crate::scenes::analyzer_form(true, true).size;
    crate::mode_cache_product_tests::Window::new(app, size, 1.0, None)
}

/// Two windows on one holder: a choice in A wakes B (its waker called) and B's next frame equals
/// byte for byte a fresh B in the new style — Prism, then Heat; B was given no input.
#[test]
fn analyzer_colours_open_windows_follow() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let t = TempFolder::new("style-windows");
    let holder = t.holder();
    let mut a = spectrum_app().with_kept(holder.clone());
    let mut b = window(spectrum_app().with_kept(holder.clone()));
    let woken = Arc::new(AtomicUsize::new(0));
    let w = Arc::clone(&woken);
    let _wake = holder.on_change(move || {
        w.fetch_add(1, Ordering::Relaxed);
    });
    let _ = b.screenshot();
    let grey = b.screenshot();
    let fresh = |style| window(spectrum_app().with_analyzer_style(style)).screenshot();
    assert!(grey == fresh(AnalyzerStyle::Grey), "B in Grey, the default");
    choose(&mut a, AnalyzerStyle::Prism);
    assert_eq!(woken.load(Ordering::Relaxed), 1, "B woken");
    let prism = b.screenshot();
    assert!(prism != grey, "B changed with no input to B");
    assert!(
        prism == fresh(AnalyzerStyle::Prism),
        "B's next frame: Prism"
    );
    choose(&mut a, AnalyzerStyle::Heat);
    assert!(b.screenshot() == fresh(AnalyzerStyle::Heat), "then Heat");
}

/// The frame after the click is wholly the new style: byte for byte the frame of a fresh window
/// in that style (no frame mixes the two; the menu closed with it).
#[test]
fn analyzer_colours_change_at_once() {
    let t = TempFolder::new("style-once");
    let mut w = window(spectrum_app().with_kept(t.holder()));
    let before = w.screenshot();
    w.app.update(Message::OpenHelp);
    let _menu = w.screenshot();
    let open = w.app.context_menu().current().expect("the `?` menu");
    let event = context::Event::Choose(open.serial, Command::AnalyzerColours(AnalyzerStyle::Heat));
    w.app.update(Message::ContextMenu(event));
    let after = w.screenshot();
    assert!(after != before);
    let fresh = window(spectrum_app().with_analyzer_style(AnalyzerStyle::Heat)).screenshot();
    assert!(after == fresh, "the next frame is wholly Heat");
}

/// Not in the session or a preset: around a choice the backend's state (every parameter, the
/// display switches, the preset name, the slots) is equal, no backend call is made, and a preset
/// saved after is byte-equal to one saved before; a slot switch, a preset load, Undo and Redo
/// leave the style.
#[test]
fn analyzer_colours_not_in_the_session_or_a_preset() {
    let t = TempFolder::new("style-session");
    let mock = MockBackend::new(crate::app::mode_tests::one_bell());
    let mut app = SauceApp::new(Arc::new(mock.clone())).with_kept(t.holder());
    app.update(Message::Resized(DEFAULT));
    let saved = |mock: &MockBackend| {
        crate::preset::file::write(&crate::preset::Preset::of(&mock.snapshot()))
    };
    let (snapshot, preset) = (mock.snapshot(), saved(&mock));
    let (switches, ab) = (app.state().switches, app.state().ab.clone());
    mock.clear_calls();
    choose(&mut app, AnalyzerStyle::Grey);
    assert_eq!(app.analyzer_style(), AnalyzerStyle::Grey);
    assert_eq!(mock.calls(), Vec::new(), "no backend call");
    assert_eq!(mock.snapshot(), snapshot, "every parameter equal");
    assert_eq!(
        saved(&mock),
        preset,
        "a preset saved after equals one saved before"
    );
    assert_eq!(app.state().switches, switches);
    assert_eq!(app.state().ab, ab, "the slots");
    app.update(Message::SwitchSlot);
    assert_eq!(app.analyzer_style(), AnalyzerStyle::Grey, "a slot switch");
    app.load_named(crate::preset::BUILT_IN);
    assert_eq!(app.analyzer_style(), AnalyzerStyle::Grey, "a preset load");
    app.update(Message::Undo);
    assert_eq!(app.analyzer_style(), AnalyzerStyle::Grey, "Undo");
    app.update(Message::Redo);
    assert_eq!(app.analyzer_style(), AnalyzerStyle::Grey, "Redo");
}
