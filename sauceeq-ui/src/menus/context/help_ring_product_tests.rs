//! The `?` opener: with a band selected, the `?` menu's
//! `Window size ▸` submenu open hides the selected dot's ring as the grip's list does (part A,
//! `graph/draw/size_list_dots_tests.rs`); the panel and the selection stay.
//!
//! The rule: pointer traces
//! with B1 selected and its Resize menu open draw no ring on B1 and
//! the panel as in the selected state. SauceEQ's `Window size ▸` is the same list, so the
//! same rule holds while it is open.
//!
//! The route: the layer
//! publishes `Event::Submenu` when the Help menu's open submenu changes parent (a move or a frame
//! at rest, never a press); the app keeps it and reads it only for the same opening
//! (`SauceApp::size_list_open`). The live tests go through `SauceApp::view`'s widget tree with
//! every message handed to `update` as `iced_baseview`'s shell does, the redraw included
//! (`vendor/iced_baseview/src/shell/mod.rs`: up to three `RedrawRequested` passes before drawing,
//! each pass's messages applied and the interface rebuilt).

use std::sync::Arc;

use iced::advanced::clipboard;
use iced::advanced::renderer::{Headless, Style};
use iced::keyboard::{self, key};
use iced::theme::Base;
use iced::{Event as IcedEvent, Point, Rectangle, Renderer, Theme, mouse, window};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;
use sauceeq_dsp::band::BandId;

use super::{
    Command, ContextMenu, Core, Event, Laid, Menu, Place, Row, Target, items, place_in_app,
    place_of,
};
use crate::app::{Message, SauceApp};
use crate::backend::{Call, MockBackend};
use crate::graph::draw::nodes;
use crate::graph::layout::Layout;
use crate::layout_product_tests::{bell, with_bands};
use crate::menus::help;
use crate::menus::window_size::{self, Lists};
use crate::panel::shown_band;
use crate::regions::Regions;
use crate::scenes::REFERENCE_SIZE;
use crate::theme::{self, Mode};

// ---- the shell ---------------------------------------------------------------------------------

/// The app on a recording backend in a `REFERENCE_SIZE` window, driven as `iced_baseview`'s shell
/// drives it.
struct Shell {
    app: SauceApp,
    mock: MockBackend,
    renderer: Renderer,
    cache: Cache,
    cursor: mouse::Cursor,
}

impl Shell {
    /// The product app in `mode`, B1 (Bell 1 kHz 0 dB Q 1, as in the resize trace) used and
    /// selected, no pointer.
    fn product(mode: Mode) -> (Self, BandId) {
        theme::load_fonts();
        let mock = MockBackend::new(with_bands(&[bell(0.0)]));
        let mut app = SauceApp::new(Arc::new(mock.clone())).with_mode(mode);
        app.update(Message::Resized(REFERENCE_SIZE));
        let b1 = BandId::new(0).expect("B1");
        app.state_mut().select_only(b1);
        let renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
            theme::FONT,
            iced::Pixels(16.0),
            Some("tiny-skia"),
        ))
        .expect("headless renderer");
        let shell = Shell {
            app,
            mock,
            renderer,
            cache: Cache::default(),
            cursor: mouse::Cursor::Unavailable,
        };
        (shell, b1)
    }

    /// One shell iteration for `event`: the cursor follows a move first; build on the kept cache,
    /// update, keep the cache, every message to `SauceApp::update` in order. Returns them.
    fn send(&mut self, event: IcedEvent) -> Vec<Message> {
        if let IcedEvent::Mouse(mouse::Event::CursorMoved { position }) = event {
            self.cursor = mouse::Cursor::Available(position);
        }
        let cache = std::mem::take(&mut self.cache);
        let mut ui =
            UserInterface::build(self.app.view(), REFERENCE_SIZE, cache, &mut self.renderer);
        let mut messages = Vec::new();
        let r = &mut self.renderer;
        let _ = ui.update(
            &[event],
            self.cursor,
            r,
            &mut clipboard::Null,
            &mut messages,
        );
        self.cache = ui.into_cache();
        for message in &messages {
            self.app.update(message.clone());
        }
        messages
    }

    fn move_to(&mut self, at: Point) -> Vec<Message> {
        self.send(IcedEvent::Mouse(mouse::Event::CursorMoved { position: at }))
    }

    fn press(&mut self) -> Vec<Message> {
        self.send(IcedEvent::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        )))
    }

    fn release(&mut self) -> Vec<Message> {
        self.send(IcedEvent::Mouse(mouse::Event::ButtonReleased(
            mouse::Button::Left,
        )))
    }

    /// The shell's frame: `RedrawRequested` passes on the live interface, each pass's messages
    /// handed to `update` and the interface rebuilt, until a pass publishes nothing (at most
    /// three, as the shell); then `draw` and the pixels. Returns them and each pass's messages.
    fn frame(&mut self) -> (Vec<u8>, Vec<Vec<Message>>) {
        let now = crate::bar::highlight::fixed_instant();
        let redraw = [IcedEvent::Window(window::Event::RedrawRequested(now))];
        let mut passes = Vec::new();
        for pass in 0..3 {
            let cache = std::mem::take(&mut self.cache);
            let mut ui =
                UserInterface::build(self.app.view(), REFERENCE_SIZE, cache, &mut self.renderer);
            let mut messages = Vec::new();
            let r = &mut self.renderer;
            let _ = ui.update(&redraw, self.cursor, r, &mut clipboard::Null, &mut messages);
            if messages.is_empty() || pass == 2 {
                let theme = Theme::Dark;
                let base = theme.base();
                let style = Style {
                    text_color: base.text_color,
                };
                ui.draw(r, &theme, &style, self.cursor);
                let size =
                    iced::Size::new(REFERENCE_SIZE.width as u32, REFERENCE_SIZE.height as u32);
                let rgba = r.screenshot(size, 1.0, base.background_color);
                self.cache = ui.into_cache();
                for message in &messages {
                    self.app.update(message.clone());
                }
                passes.push(messages);
                return (rgba, passes);
            }
            self.cache = ui.into_cache();
            for message in &messages {
                self.app.update(message.clone());
            }
            passes.push(messages);
        }
        unreachable!("the third pass draws")
    }

    /// The pixels of a frame around B1's dot.
    fn dot(&mut self) -> Crop {
        let at = self.dot_at();
        crop(&self.frame().0, at, REACH)
    }

    /// B1's drawn centre on the app's layout.
    fn dot_at(&self) -> Point {
        nodes::centre(&bell(0.0), &self.layout())
    }

    fn layout(&self) -> Layout {
        let state = self.app.state();
        let (range, view) = (state.snapshot.display_range, state.view);
        Layout::new(REFERENCE_SIZE, self.app.regions(), range, view)
    }

    /// The open opening's serial.
    fn serial(&self) -> u64 {
        self.app.context_menu().current().expect("open").serial
    }

    /// The undo history and the backend log, for "nothing changed".
    fn untouched(&self) -> (bool, usize, Vec<Call>) {
        let undo = &self.app.state().undo;
        (undo.can_undo(), undo.past.len(), self.mock.calls())
    }

    /// A click on `?` (it opens on the press) and the `?` path's layout.
    fn open_help(&mut self) -> HelpPath {
        let at = centre_of(crate::bar::layout::help_rect(
            self.app.regions(),
            REFERENCE_SIZE,
        ));
        self.move_to(at);
        self.press();
        self.release();
        let open = self.app.context_menu().current().expect("`?` open");
        assert!(
            matches!(open.target, Target::Help(Some(_))),
            "the product's `?`"
        );
        HelpPath::of(&self.app)
    }
}

/// The open `?` menu as the layer lays it out: its rows, `Window size`'s index, the menu's row
/// rects and the size list's row rects (its submenu open).
struct HelpPath {
    rows: Vec<Row>,
    window_size: usize,
    menu: Vec<Rectangle>,
    sizes: Vec<Rectangle>,
}

impl HelpPath {
    fn of(app: &SauceApp) -> Self {
        let target = app.context_menu().current().expect("open").target;
        let rows = items::rows(app.state(), target);
        let laid = Laid::on(&rows, app.regions());
        let window_size = window_size_row(&rows);
        let place = place_in_app(app, &laid, Some(window_size), REFERENCE_SIZE);
        HelpPath {
            menu: place.rows(&laid),
            sizes: place.sub_rows(&laid),
            rows,
            window_size,
        }
    }

    /// The centre of `Window size ▸`.
    fn window_size_at(&self) -> Point {
        centre_point(self.menu[self.window_size])
    }

    /// The centre of the first switch row.
    fn switch_at(&self) -> Point {
        assert!(matches!(self.rows[0], Row::Action { .. }), "a switch row");
        centre_point(self.menu[0])
    }
}

/// `Window size ▸`'s index among `rows`, by its label (`window_size::WINDOW_SIZE`).
fn window_size_row(rows: &[Row]) -> usize {
    let i = rows
        .iter()
        .position(|r| r.label() == Some(window_size::WINDOW_SIZE));
    i.expect("`Window size ▸` on the product's `?`")
}

fn centre_of(r: Rectangle) -> Point {
    centre_point(r)
}

fn centre_point(r: Rectangle) -> Point {
    Point::new(r.center_x().round(), r.center_y().round())
}

fn escape() -> IcedEvent {
    IcedEvent::Keyboard(keyboard::Event::KeyPressed {
        key: keyboard::Key::Named(key::Named::Escape),
        modified_key: keyboard::Key::Named(key::Named::Escape),
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: None,
        repeat: false,
    })
}

/// The `Submenu` events among `messages`.
fn submenus(messages: &[Message]) -> Vec<Event> {
    let of = |m: &Message| match m {
        Message::ContextMenu(e @ Event::Submenu(..)) => Some(*e),
        _ => None,
    };
    messages.iter().filter_map(of).collect()
}

// ---- the dot's pixels (as part A's `size_list_dots_tests`) --------------------------------------

/// `(dx, dy, rgb)` for every pixel within `REACH` px of a point.
type Crop = Vec<(i32, i32, [u8; 3])>;

/// The crop's reach: past the ring (checked below) with room for its antialiasing.
const REACH: i32 = 14;

fn crop(rgba: &[u8], at: Point, reach: i32) -> Crop {
    let width = REFERENCE_SIZE.width as i32;
    let (cx, cy) = (at.x.floor() as i32, at.y.floor() as i32);
    let mut out = Vec::new();
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let i = (((cy + dy) * width + cx + dx) * 4) as usize;
            out.push((dx, dy, [rgba[i], rgba[i + 1], rgba[i + 2]]));
        }
    }
    out
}

/// The pixels of `a` and `b` that differ within the ring's outer edge (+1 px antialiasing), off
/// B1's 0 dB curve (rows within 2 px of the centre: the curve's highlight with the list open is
/// UNVERIFIED and kept, part A).
fn differing(a: &Crop, b: &Crop) -> Vec<(i32, i32)> {
    let ring = (theme::DOT_RING_RADIUS + theme::DOT_RING_WIDTH / 2.0).ceil() as i32 + 1;
    a.iter()
        .zip(b)
        .filter(|((dx, dy, _), _)| dy.abs() > 2 && dx * dx + dy * dy <= ring * ring)
        .filter(|((_, _, pa), (_, _, pb))| pa != pb)
        .map(|((dx, dy, _), _)| (*dx, *dy))
        .collect()
}

const _: () = assert!(theme::DOT_RING_RADIUS + theme::DOT_RING_WIDTH / 2.0 + 1.0 < REACH as f32);

/// B1's dot selected and unselected, the menus closed and no pointer; the selection restored.
fn references(shell: &mut Shell, b1: BandId) -> (Crop, Crop) {
    let selected = shell.dot();
    shell.app.state_mut().clear_selection();
    let unselected = shell.dot();
    shell.app.state_mut().select_only(b1);
    assert_eq!(differing(&shell.dot(), &selected), [], "selected again");
    assert!(
        !differing(&selected, &unselected).is_empty(),
        "the ring shows when selected"
    );
    (selected, unselected)
}

// ---- C5: both opening paths, end to end ---------------------------------------------------------

/// C5 (a), C1, C3: `?` opened, the pointer **moved** onto `Window size ▸` → exactly one
/// `Submenu` event naming that row; the frame after it draws B1's dot as the unselected dot's, the
/// panel still shows B1, the selection, the undo history and the backend log unchanged; a second
/// frame publishes nothing. Into the size list and onto its `Scaling ▸` (a deeper box, same
/// parent) nothing more is published and the ring stays hidden; onto a switch row the submenu
/// closes (`Submenu(_, None)`) and the ring is back in the next frame. Both themes.
#[test]
fn row_fix_resize_ring_b_hover_opened_submenu_hides_the_ring() {
    for mode in [Mode::Dark, Mode::Light] {
        let (mut shell, b1) = Shell::product(mode);
        let (selected, unselected) = references(&mut shell, b1);
        let selection = shell.app.state().selection.clone();
        let path = shell.open_help();
        let s = shell.serial();
        assert!(!shell.app.size_list_open(), "{mode:?}: `?` alone");
        assert_eq!(
            differing(&shell.dot(), &selected),
            [],
            "{mode:?}: `?` alone"
        );
        let before = shell.untouched();

        let got = shell.move_to(path.window_size_at());
        assert_eq!(
            submenus(&got),
            [Event::Submenu(s, Some(path.window_size))],
            "{mode:?}"
        );
        assert_eq!(got.len(), 1, "{mode:?}: only the Submenu event: {got:?}");
        assert!(
            shell.app.size_list_open(),
            "{mode:?}: handed to the display"
        );
        let (rgba, passes) = shell.frame();
        let open = crop(&rgba, shell.dot_at(), REACH);
        assert_eq!(passes, [vec![]], "{mode:?}: the frame publishes nothing");
        assert_eq!(differing(&open, &unselected), [], "{mode:?}: no ring");
        assert_eq!(shown_band(shell.app.state()), Some(b1), "{mode:?}: panel");
        assert_eq!(shell.app.state().selection, selection, "{mode:?}");
        assert_eq!(shell.untouched(), before, "{mode:?}: no undo, no call");
        assert_eq!(shell.serial(), s, "{mode:?}: the same opening");

        // A deeper box under the same parent: nothing published, the ring still hidden.
        let lists = window_size::rows(&Lists::ask(&shell.mock));
        let scaling = lists.iter().position(|r| r.submenu().is_some());
        let scaling = scaling.expect("`Scaling ▸`");
        let mut deeper = shell.move_to(centre_point(path.sizes[0]));
        deeper.extend(shell.move_to(centre_point(path.sizes[scaling])));
        assert_eq!(submenus(&deeper), [], "{mode:?}: same parent");
        assert!(
            shell.app.size_list_open(),
            "{mode:?}: the scaling list open"
        );
        assert_eq!(differing(&shell.dot(), &unselected), [], "{mode:?}");

        let got = shell.move_to(path.switch_at());
        assert_eq!(submenus(&got), [Event::Submenu(s, None)], "{mode:?}");
        assert!(!shell.app.size_list_open(), "{mode:?}: closed");
        assert_eq!(
            differing(&shell.dot(), &selected),
            [],
            "{mode:?}: ring back"
        );
        assert_eq!(shell.untouched(), before, "{mode:?}: still nothing");
    }
}

/// C5 (b), C3: the pointer **resting** on where `Window size ▸` hangs when `?` opens (the bar's
/// `OpenHelp`, no move): the first frame's redraw pass opens the submenu (rule 3, `rested`) and
/// publishes its `Submenu` event, which the shell hands to `update` and re-runs the pass before
/// drawing — that same frame has no ring, and its second pass publishes nothing (the shell's loop
/// ends after one rebuild); the next frame publishes nothing either. A move onto a switch row
/// brings the ring back in the next frame. Both themes.
#[test]
fn row_fix_resize_ring_b_frame_opened_submenu_hides_the_ring() {
    for mode in [Mode::Dark, Mode::Light] {
        let (mut shell, b1) = Shell::product(mode);
        let (selected, unselected) = references(&mut shell, b1);
        let path = shell.open_help();
        shell.send(escape());
        assert!(!shell.app.context_menu().is_open(), "{mode:?}: closed");
        let rest = path.window_size_at();
        // The resting point is clear of B1's curve (0 dB), whose hover would change the dot.
        let curve_y = shell.layout().y_of_db(0.0) as f32;
        assert!((rest.y - curve_y).abs() > 40.0, "{mode:?}: {rest:?}");
        shell.move_to(rest);
        let before = shell.untouched();
        shell.app.update(Message::OpenHelp);
        let s = shell.serial();
        assert!(!shell.app.size_list_open(), "{mode:?}: not yet drawn");

        let (rgba, passes) = shell.frame();
        assert_eq!(
            passes,
            [
                vec![Message::ContextMenu(Event::Submenu(
                    s,
                    Some(path.window_size)
                ))],
                vec![]
            ],
            "{mode:?}: one rebuild"
        );
        assert!(shell.app.size_list_open(), "{mode:?}");
        let open = crop(&rgba, shell.dot_at(), REACH);
        assert_eq!(differing(&open, &unselected), [], "{mode:?}: same frame");
        assert_eq!(shown_band(shell.app.state()), Some(b1), "{mode:?}: panel");
        assert_eq!(shell.untouched(), before, "{mode:?}: no undo, no call");
        let (_, passes) = shell.frame();
        assert_eq!(passes, [vec![]], "{mode:?}: a redraw publishes nothing");

        let got = shell.move_to(path.switch_at());
        assert_eq!(submenus(&got), [Event::Submenu(s, None)], "{mode:?}");
        assert_eq!(
            differing(&shell.dot(), &selected),
            [],
            "{mode:?}: ring back"
        );
    }
}

// ---- C2: every close, no Submenu event needed ---------------------------------------------------

/// A way the opening ends, from the submenu open: the messages it published.
type Close = fn(&mut Shell, &HelpPath) -> Vec<Message>;

/// C2: with the submenu open by a move, each way the opening ends gives `size_list_open() ==
/// false` with no `Submenu` event: (a) Escape, (b) the window losing focus, (c) a left press on the
/// empty display (the closing press goes on: B1 deselected on its release, as with no menu),
/// (d) a size row chosen, (e) `?` pressed again (a new opening), (f) the
/// parent closing on a row of its own chosen (a switch). Where B1 stays selected its ring is back
/// in the next frame.
#[test]
fn row_fix_resize_ring_b_every_close_ends_the_flag() {
    let closes: [(&str, Close); 6] = [
        ("Escape", |shell, _| shell.send(escape())),
        ("focus lost", |shell, _| {
            shell.send(IcedEvent::Window(window::Event::Unfocused))
        }),
        ("closing press", |shell, _| {
            let layout = shell.layout();
            let x = layout.pointer_x_of_freq(100.0).round() as f32;
            let y = layout.y_of_db(-9.0).round() as f32;
            let mut got = shell.move_to(Point::new(x, y));
            got.extend(shell.press());
            got
        }),
        ("size row", |shell, path| {
            let mut got = shell.move_to(centre_point(path.sizes[0]));
            got.extend(shell.press());
            got.extend(shell.release());
            got
        }),
        ("`?` again", |shell, _| {
            let at = centre_of(crate::bar::layout::help_rect(
                shell.app.regions(),
                REFERENCE_SIZE,
            ));
            let mut got = shell.move_to(at);
            got.extend(shell.press());
            got.extend(shell.release());
            got
        }),
        ("parent's row", |shell, _| {
            let s = shell.serial();
            let choose = Event::Choose(s, Command::Switch(help::ORDER[0]));
            shell.app.update(Message::ContextMenu(choose));
            vec![Message::ContextMenu(choose)]
        }),
    ];
    for (name, close) in closes {
        let (mut shell, b1) = Shell::product(Mode::Dark);
        let (selected, _) = references(&mut shell, b1);
        let path = shell.open_help();
        let s = shell.serial();
        shell.move_to(path.window_size_at());
        assert!(shell.app.size_list_open(), "{name}: open");
        let got = close(&mut shell, &path);
        let stale = submenus(&got)
            .into_iter()
            .filter(|e| *e != Event::Submenu(s, None))
            .collect::<Vec<_>>();
        assert_eq!(stale, [], "{name}: {got:?}");
        let current = shell.app.context_menu().current();
        assert!(current.is_none_or(|o| o.serial != s), "{name}: ended");
        assert!(!shell.app.size_list_open(), "{name}: {current:?}");
        match name {
            "closing press" => {
                assert_eq!(shell.app.state().selection.bands(), [b1], "held");
                shell.release();
                assert!(shell.app.state().selection.bands().is_empty(), "deselected");
            }
            _ => {
                assert_eq!(shell.app.state().selection.bands(), [b1], "{name}");
                assert_eq!(differing(&shell.dot(), &selected), [], "{name}: ring back");
            }
        }
        if name == "size row" {
            assert_eq!(shell.mock.calls(), [Call::Resize(1050, 534)], "chosen");
        }
    }
}

// ---- A double click through the `?` → `Window size ▸` submenu ----------------------------------

/// Which menu [`double_click_through`] opens before the double click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Through {
    NoMenu,
    Help,
    HelpSizeList,
}

/// What a double click left: the bands used, the selection, the undo count and the backend calls.
type Created = (
    Vec<(BandId, sauceeq_dsp::band::BandParams)>,
    Vec<BandId>,
    usize,
    Vec<Call>,
);

/// On the product with B1 selected, `through` opened by real events, then two presses at
/// (150 Hz, −3 dB) on the empty display: the first press closes the menu (and the size list's
/// flag) before it acts.
fn double_click_through(through: Through) -> Created {
    let (mut shell, _) = Shell::product(Mode::Dark);
    let layout = shell.layout();
    let at = Point::new(
        layout.pointer_x_of_freq(150.0).round() as f32,
        layout.y_of_db(-3.0).round() as f32,
    );
    if through != Through::NoMenu {
        let path = shell.open_help();
        if through == Through::HelpSizeList {
            shell.move_to(path.window_size_at());
        }
    }
    shell.move_to(at);
    let sized = through == Through::HelpSizeList;
    assert_eq!(shell.app.size_list_open(), sized, "{through:?}: before");
    assert_eq!(
        shell.app.context_menu().is_open(),
        sized || through == Through::Help
    );
    shell.mock.clear_calls();
    shell.press();
    assert!(!shell.app.context_menu().is_open(), "{through:?}: closed");
    assert!(!shell.app.size_list_open(), "{through:?}: flag cleared");
    shell.release();
    shell.press();
    shell.release();
    shell.mock.assert_bracketed();
    let state = shell.app.state();
    let bands = (state.used_bands().into_iter()).map(|id| (id, state.snapshot.band(id).params));
    (
        bands.collect(),
        state.selection.bands().to_vec(),
        state.undo.past.len(),
        shell.mock.calls(),
    )
}

/// B1 Bell 1 kHz 0 dB
/// selected; a double click on the empty display at (150 Hz, −3 dB) with no menu, with `?` open and
/// with `?` → `Window size ▸` open (`size_list_open()` true before the press) gives the same bands,
/// selection, undo count and backend calls — B2 Bell 149.794307 Hz −3.027027 dB Q 1 (the audit's
/// probe at 35711b3c), the only selection, one undo state. The first press closes the menu and
/// clears `size_list_open`. The rule: a pointer trace (the Resize menu: as with no menu).
#[test]
fn q1_double_click_through_the_help_size_submenu() {
    let control = double_click_through(Through::NoMenu);
    for through in [Through::Help, Through::HelpSizeList] {
        assert_eq!(double_click_through(through), control, "{through:?}");
    }
    let (bands, selection, undo, calls) = control;
    assert_eq!(bands.len(), 2, "{bands:?}");
    let (b1, p1) = bands[0];
    assert_eq!(BandId::new(0), Some(b1));
    assert_eq!((p1.freq_hz, p1.gain_db, p1.q), (1000.0, 0.0, 1.0), "B1");
    let (b2, p) = bands[1];
    assert_eq!(p.shape, sauceeq_dsp::band::Shape::Bell);
    assert!((p.freq_hz - 149.794_307).abs() < 0.01, "{} Hz", p.freq_hz);
    assert!((p.gain_db - -3.027_027).abs() < 1e-5, "{} dB", p.gain_db);
    assert_eq!(p.q, 1.0, "Q");
    assert_eq!(selection, [b2], "the only selection");
    assert_eq!(undo, 1, "one undo state");
    assert!(!calls.is_empty(), "the creation's host calls");
}

// ---- C1 / C4: the app's route and the row it reads ----------------------------------------------

/// C1, C2, C4 on the product: a `Submenu` event goes no further than `help_sub` — no undo state,
/// no backend call, the menu neither closed nor reopened, no switch toggled; one naming a row other
/// than `Window size ▸`, or of another opening, does not set the flag; one naming `Window size ▸`
/// of this opening does, and `None` clears it.
#[test]
fn row_fix_resize_ring_b_the_submenu_event_takes_its_own_route() {
    let (mut shell, _) = Shell::product(Mode::Dark);
    shell.app.update(Message::OpenHelp);
    let open = shell.app.context_menu().current().expect("open");
    let path = HelpPath::of(&shell.app);
    let switches = shell.app.state().switches;
    let before = shell.untouched();
    let s = open.serial;
    for row in (0..path.rows.len() + 2).filter(|&r| r != path.window_size) {
        shell
            .app
            .update(Message::ContextMenu(Event::Submenu(s, Some(row))));
        assert!(!shell.app.size_list_open(), "row {row}");
    }
    let stale = Event::Submenu(s + 1, Some(path.window_size));
    shell.app.update(Message::ContextMenu(stale));
    assert!(!shell.app.size_list_open(), "another opening's");
    let ws = Event::Submenu(s, Some(path.window_size));
    shell.app.update(Message::ContextMenu(ws));
    assert!(shell.app.size_list_open(), "`Window size ▸`");
    shell.app.update(Message::ContextMenu(stale));
    assert!(shell.app.size_list_open(), "a stale event changes nothing");
    assert_eq!(
        shell.app.context_menu().current(),
        Some(open),
        "same opening"
    );
    assert_eq!(shell.app.state().switches, switches, "nothing toggled");
    assert_eq!(shell.untouched(), before, "no undo state, no backend call");
    shell
        .app
        .update(Message::ContextMenu(Event::Submenu(s, None)));
    assert!(!shell.app.size_list_open(), "closed");
    assert_eq!(shell.app.context_menu().current(), Some(open));
    // `ContextMenu::on_event` takes it as nothing.
    let mut menu = shell.app.context_menu();
    let clipboard = crate::clipboard::BandClipboard::private();
    let actions = menu.on_event(shell.app.state(), &clipboard, ws);
    assert!(actions.is_empty());
    assert_eq!(menu.current(), Some(open));
}

/// C1: the `Submenu` arm returns before the update's tail (`close_if_stale` and the rest). B1's
/// band menu open by a right click, B1 then made unused behind the app's back: a `Submenu` event
/// leaves the menu open (the tail would close it as stale); the next ordinary message does close
/// it — the tail is skipped, not broken.
#[test]
fn row_fix_resize_ring_b_the_submenu_event_skips_the_update_tail() {
    let (mut shell, b1) = Shell::product(Mode::Dark);
    let at = shell.dot_at();
    shell.move_to(at);
    shell.send(IcedEvent::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Right,
    )));
    shell.send(IcedEvent::Mouse(mouse::Event::ButtonReleased(
        mouse::Button::Right,
    )));
    let open = shell.app.context_menu().current().expect("B1's menu");
    assert_eq!(open.target, Target::Band(b1));
    shell.app.state_mut().snapshot.bands[0].used = false;
    let before = shell.untouched();
    shell
        .app
        .update(Message::ContextMenu(Event::Submenu(open.serial, Some(0))));
    assert_eq!(shell.app.context_menu().current(), Some(open), "untouched");
    assert_eq!(shell.untouched(), before);
    shell.app.update(Message::FlipMode);
    assert_eq!(
        shell.app.context_menu().current(),
        None,
        "the tail closes it"
    );
}

// ---- C3 / C7: the layer's rules -----------------------------------------------------------------

/// The layer's rules on the product's `?` menu, the app's state kept by hand.
struct Layer {
    core: Core,
    menu: ContextMenu,
    rows: Vec<Row>,
    laid: Laid,
}

impl Layer {
    fn new() -> Self {
        let lists = Lists::fresh();
        let rows = help::rows(Default::default(), Some(&lists));
        let laid = Laid::on(&rows, &Regions::PRODUCT);
        Layer {
            core: Core::default(),
            menu: ContextMenu::default(),
            rows,
            laid,
        }
    }

    fn open(&mut self) -> u64 {
        let lists = Lists::fresh();
        self.menu.open(Target::Help(Some(lists)), Point::ORIGIN);
        self.menu.current().expect("open").serial
    }

    fn send(&mut self, event: IcedEvent, at: Point) -> super::Out {
        let menu = self.menu.current().map(|open| Menu {
            open,
            rows: &self.rows,
            laid: &self.laid,
            shown: None,
        });
        let regions = &Regions::PRODUCT;
        self.core
            .event(menu.as_ref(), regions, REFERENCE_SIZE, Some(at), &event)
    }

    fn mouse(&mut self, event: mouse::Event, at: Point) -> super::Out {
        self.send(IcedEvent::Mouse(event), at)
    }

    fn move_to(&mut self, at: Point) -> super::Out {
        self.mouse(mouse::Event::CursorMoved { position: at }, at)
    }

    fn redraw(&mut self, at: Point) -> super::Out {
        let now = std::time::Instant::now();
        self.send(IcedEvent::Window(window::Event::RedrawRequested(now)), at)
    }

    /// The menu's place with `Window size ▸`'s submenu open, as the layer places it.
    fn place(&self) -> Place {
        let open = self.menu.current().expect("open");
        let sub = Some(window_size_row(&self.rows));
        place_of(
            open,
            &self.laid,
            sub,
            (&Regions::PRODUCT, REFERENCE_SIZE),
            None,
        )
    }

    fn at(&self, row: usize) -> Point {
        centre_point(self.place().rows(&self.laid)[row])
    }

    fn size_at(&self, row: usize) -> Point {
        centre_point(self.place().sub_rows(&self.laid)[row])
    }
}

/// C3: the layer publishes `Submenu` only when the open submenu's parent row changes, on a move
/// or a frame at rest: onto `Window size ▸` once; a move within it, into its list, onto its
/// `Scaling ▸` (the third box, same parent) and frames at rest publish nothing; onto a switch row
/// `None`; a frame resting on `Window size ▸` again opens it (once). Never with a Dismiss: Escape
/// publishes its Dismiss alone, and after it a move onto `Window size ▸` publishes nothing (the
/// layer no longer has the menu open).
#[test]
fn row_fix_resize_ring_b_the_layer_publishes_on_change_only() {
    let mut l = Layer::new();
    let s = l.open();
    let ws = window_size_row(&l.rows);
    let scaling = window_size::rows(&Lists::fresh())
        .iter()
        .position(|r| r.submenu().is_some())
        .expect("`Scaling ▸`");
    let on = l.at(ws);
    let out = l.move_to(on);
    assert_eq!(out.publish, Some(Event::Submenu(s, Some(ws))));
    assert!(out.capture && out.redraw);
    assert_eq!(out.passed, None);
    let quiet = [
        ("within", l.move_to(Point::new(on.x + 3.0, on.y))),
        ("rest", l.redraw(Point::new(on.x + 3.0, on.y))),
        ("into the list", l.move_to(l.size_at(0))),
        ("onto Scaling", l.move_to(l.size_at(scaling))),
        ("rest there", l.redraw(l.size_at(scaling))),
    ];
    for (name, out) in quiet {
        assert_eq!(out.publish, None, "{name}");
    }
    assert_eq!(
        l.core.path_of(s),
        Some((ws, Some(scaling))),
        "the third box"
    );
    let out = l.move_to(l.at(0));
    assert_eq!(out.publish, Some(Event::Submenu(s, None)), "onto a switch");
    assert_eq!(l.redraw(l.at(0)).publish, None, "rest on the switch");
    assert_eq!(l.redraw(on).publish, Some(Event::Submenu(s, Some(ws))));
    assert_eq!(l.redraw(on).publish, None, "the second frame at rest");
    let out = l.send(escape(), on);
    assert_eq!(out.publish, Some(Event::Dismiss(s)));
    l.move_to(l.at(0));
    assert_eq!(l.move_to(on).publish, None, "closed by the layer");
}

/// C7: `?`'s own left press held (it went past the layer, which had no menu open), dragged onto
/// `Window size ▸`: the Submenu event is published and the move captured as any move over the
/// menu; released there it chooses nothing (rule 2: a ▸ row) and goes on (rule 6); after the
/// release the layer owes nothing — no held or swallowed button, no right press pending.
#[test]
fn row_fix_resize_ring_b_held_help_press_released_on_window_size() {
    let mut l = Layer::new();
    let help = centre_of(crate::bar::layout::help_rect(
        &Regions::PRODUCT,
        REFERENCE_SIZE,
    ));
    let press = l.mouse(mouse::Event::ButtonPressed(mouse::Button::Left), help);
    assert_eq!((press.publish, press.capture), (None, false), "went past");
    // The bar opens `?` on that press.
    let s = l.open();
    let ws = window_size_row(&l.rows);
    let on = l.at(ws);
    let out = l.move_to(on);
    assert_eq!(out.publish, Some(Event::Submenu(s, Some(ws))));
    assert!(out.capture);
    let up = l.mouse(mouse::Event::ButtonReleased(mouse::Button::Left), on);
    assert_eq!((up.publish, up.capture, up.passed), (None, false, None));
    assert!(l.core.is_open(s), "still open");
    assert_eq!((l.core.held, l.core.swallowed), (0, 0), "owes nothing");
    assert_eq!(l.core.right, None);
}

/// C7 end to end: the same drag on the live interface — nothing chosen, `?` open, the flag on (the
/// ring hidden); a click on a size row then chooses it (nothing owed).
#[test]
fn row_fix_resize_ring_b_held_help_press_live() {
    let (mut shell, b1) = Shell::product(Mode::Dark);
    let (_, unselected) = references(&mut shell, b1);
    let help = centre_of(crate::bar::layout::help_rect(
        shell.app.regions(),
        REFERENCE_SIZE,
    ));
    shell.move_to(help);
    shell.press();
    let path = HelpPath::of(&shell.app);
    shell.move_to(path.window_size_at());
    let got = shell.release();
    assert_eq!(submenus(&got), [], "{got:?}");
    assert!(shell.mock.calls().is_empty(), "nothing chosen");
    assert!(shell.app.context_menu().is_open(), "`?` open");
    assert!(shell.app.size_list_open(), "the flag on");
    assert_eq!(differing(&shell.dot(), &unselected), [], "no ring");
    shell.move_to(centre_point(path.sizes[0]));
    shell.press();
    shell.release();
    assert_eq!(
        shell.mock.calls(),
        [Call::Resize(1050, 534)],
        "nothing owed"
    );
}
