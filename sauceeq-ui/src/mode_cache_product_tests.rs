//! The light / dark slice's part a1, "the caches learn the mode": a change of mode
//! redraws the whole window in the new mode in one frame (every token takes its other
//! value in the same frame). Frames are drawn on one renderer that keeps the UI tree's cache from
//! frame to frame ([`Window`]), so the canvas caches are the ones a running window keeps; a fresh
//! frame is the render harness's (`render_in`).
//!
//! [`Window`] is shared test support (`pub(crate)`): the mode button's part (a2-b) reuses it, with
//! [`Window::send`] for the events it presses with.

use std::time::{Duration, Instant};

use iced::advanced::clipboard;
use iced::advanced::renderer::{Headless, Style};
use iced::theme::Base;
use iced::{Event, Pixels, Point, Renderer, Size, Theme, mouse, window};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;

use crate::app::{Message, SauceApp};
use crate::graph::plot_layers::{MarkLayers, ReadoutLayers};
use crate::graph::{BackdropLayers, Cleared, Display, Layers};
#[cfg(feature = "render")]
use crate::scenes::render::{Backend, render_in, render_with};
use crate::scenes::{self, Scene};
use crate::theme::{self, DARK, LIGHT, Mode};

/// A running window of `app`: one renderer and the UI tree's cache, kept from frame to frame as
/// the shell keeps them, at a window `size`, `scale` and pointer of its own.
pub(crate) struct Window {
    /// The app the window shows; a test may change it between frames (its mode, its state).
    pub(crate) app: SauceApp,
    renderer: Renderer,
    cache: Cache,
    cursor: mouse::Cursor,
    size: Size,
    scale: f32,
}

impl Window {
    /// A window of `app` at `size` × `scale` with the pointer at `cursor` (`None`: outside).
    pub(crate) fn new(mut app: SauceApp, size: Size, scale: f32, cursor: Option<Point>) -> Self {
        theme::load_fonts();
        // Told the window it is built at, as the editor tells it (`Scene::app`).
        app.update(Message::Resized(size));
        // The harness's renderer (`scenes::render`): its font, its text size, tiny-skia.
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
            cursor: cursor.map_or(mouse::Cursor::Unavailable, mouse::Cursor::Available),
            size,
            scale,
        }
    }

    /// The window rasterised at `scale` from the next frame on, and the app told so as the
    /// plug-in editor tells it (`SauceApp::set_scale`, on every update).
    pub(crate) fn set_scale(&mut self, scale: f32) {
        self.scale = scale;
        self.app.set_scale(scale);
    }

    /// Draws one frame and returns its pixels (RGBA, `size × scale` device px): the app's `view`
    /// (which applies its mode on this thread) built on the kept cache, the pointer's move and a
    /// redraw request sent as the harness sends them (their messages dropped: the app is the
    /// test's), drawn and read back; the cache is kept for the next frame.
    pub(crate) fn screenshot(&mut self) -> Vec<u8> {
        let theme = Theme::Dark;
        let base = theme.base();
        let cache = std::mem::take(&mut self.cache);
        let mut ui = UserInterface::build(self.app.view(), self.size, cache, &mut self.renderer);
        let moved = self
            .cursor
            .position()
            .map(|position| Event::Mouse(mouse::Event::CursorMoved { position }));
        // A fixed instant (a review condition: a harness line): the grip
        // held lit under its size list (part B) does not move between frames.
        let now = crate::bar::highlight::fixed_instant();
        let redraw = Event::Window(window::Event::RedrawRequested(now));
        let events: Vec<Event> = moved.into_iter().chain([redraw]).collect();
        let mut messages: Vec<Message> = Vec::new();
        let r = &mut self.renderer;
        let _ = ui.update(&events, self.cursor, r, &mut clipboard::Null, &mut messages);
        let style = Style {
            text_color: base.text_color,
        };
        ui.draw(r, &theme, &style, self.cursor);
        let (w, h) = (self.size.width * self.scale, self.size.height * self.scale);
        let device = Size::new(w.round() as u32, h.round() as u32);
        let rgba = r.screenshot(device, self.scale, base.background_color);
        self.cache = ui.into_cache();
        rgba
    }

    /// One shell iteration for `event` (part a2-b): the pointer follows a move first, as the
    /// shell's window state does; the UI tree is built on the kept cache, takes the event, keeps
    /// its cache, and every message it publishes is applied to the app in order. Returns them.
    pub(crate) fn send(&mut self, event: Event) -> Vec<Message> {
        if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
            self.cursor = mouse::Cursor::Available(position);
        }
        let cache = std::mem::take(&mut self.cache);
        let mut ui = UserInterface::build(self.app.view(), self.size, cache, &mut self.renderer);
        let mut messages: Vec<Message> = Vec::new();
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
}

/// The other mode.
pub(crate) fn other(mode: Mode) -> Mode {
    match mode {
        Mode::Dark => Mode::Light,
        Mode::Light => Mode::Dark,
    }
}

/// The number of pixels where `a` and `b` differ and the first such pixel (x, y) in a `width`-px
/// wide frame.
pub(crate) fn diff(a: &[u8], b: &[u8], width: u32) -> (usize, Option<(usize, usize)>) {
    assert_eq!(a.len(), b.len(), "frames of one size");
    let mut first = None;
    let mut n = 0;
    for (i, (pa, pb)) in a
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .enumerate()
    {
        if pa != pb {
            n += 1;
            first.get_or_insert((i % width as usize, i / width as usize));
        }
    }
    (n, first)
}

/// Asserts `got` equals `want` byte for byte, naming how many pixels differ and the first.
pub(crate) fn assert_same(got: &[u8], want: &[u8], width: u32, what: &str) {
    let (n, first) = diff(got, want, width);
    assert_eq!(n, 0, "{what}: {n} px differ, the first at {first:?}");
}

/// One state of the test: a scene, and what the app's messages do on top of it (`open`: the two
/// states built by messages), and whether it shows a surface that can be closed (`overlay`).
struct Case {
    name: &'static str,
    scene: Scene,
    open: Option<fn(&mut SauceApp, Size)>,
    overlay: bool,
}

impl Case {
    /// The case's app in `mode`, built as the harness builds it (inside `theme::in_mode`).
    fn app(&self, mode: Mode) -> SauceApp {
        let mut app = theme::in_mode(mode, || {
            self.scene
                .app()
                .with_mode(mode)
                .with_scale(self.scene.scale)
        });
        if let Some(open) = self.open {
            theme::in_mode(mode, || open(&mut app, self.scene.size));
        }
        app
    }

    /// The case's app in `mode` with its surface closed: before the messages that open it, or the
    /// scene without the steps, pointer and hover that open it.
    fn closed(&self, mode: Mode) -> SauceApp {
        let scene = match self.open {
            Some(_) => self.scene.clone(),
            None => {
                let mut s = self.scene.clone();
                s.state.steps.clear();
                s.state.cursor = None;
                s.state.hover = None;
                s
            }
        };
        theme::in_mode(mode, || scene.app().with_mode(mode).with_scale(scene.scale))
    }

    /// A window of `app` at the scene's size, scale and pointer.
    fn window(&self, app: SauceApp) -> Window {
        let s = &self.scene;
        Window::new(app, s.size, s.scale, s.state.cursor)
    }

    /// The device width of the case's frames.
    fn width(&self) -> u32 {
        (self.scene.size.width * self.scene.scale).round() as u32
    }

    /// A fresh app's first frame in `mode`: a fresh window of the case's app (with the harness
    /// built, checked against its render for every scene case).
    fn fresh(&self, mode: Mode) -> Vec<u8> {
        let mut window = self.window(self.app(mode));
        let frame = window.screenshot();
        #[cfg(feature = "render")]
        if self.open.is_none() {
            let harness = render_in(&self.scene, Backend::TinySkia, mode).expect("render");
            let what = format!("{}: the window's first frame is the harness's", self.name);
            assert_same(&frame, &harness.rgba, self.width(), &what);
        }
        frame
    }
}

/// The scene called `id`.
fn scene(all: &[Scene], id: &str) -> Scene {
    all.iter()
        .find(|s| s.id == id)
        .unwrap_or_else(|| panic!("scene {id}"))
        .clone()
}

/// The slice's states that are harness scenes (re-listed at the build's main), and whether each
/// shows a surface that closes: the range drop-down, the shape menu, the right-click menu, the
/// Help menu, the hover box, the window size list and the band panel (a selection).
fn scene_cases() -> Vec<Case> {
    let all = scenes::all();
    let case = |id: &'static str, overlay| Case {
        name: id,
        scene: scene(&all, id),
        open: None,
        overlay,
    };
    vec![
        case("default-empty", false),
        case("bell-1k-plus6-selected", true),
        case("range-12db", false),
        case("panel-multi-two", false),
        case("paramdisplay-below", true),
        case("analyzer-pink", false),
        case("output-meter-falling", false),
        case("bypassed-set5", false),
        case("solo-bell-1k", false),
        case("range-dropdown-open-empty", true),
        case("shape-menu-open", true),
        case("context-menu-greyed", true),
        case("help-menu-open", true),
        case("size-list-open", true),
    ]
}

/// The two states the test builds by the app's messages: a typed field open on the band panel
/// (FREQ, as a double-click on its knob asks) and the analyzer value's panel open (a
/// click on the value, then a frame a second later: the fade-in run out).
fn message_cases() -> Vec<Case> {
    let all = scenes::all();
    let typed = |app: &mut SauceApp, size: Size| {
        app.update(Message::Panel {
            knob: crate::panel::KnobId::Freq,
            action: crate::knob::KnobAction::RequestTextEntry,
            size,
        });
        assert!(app.entry().is_some(), "the field opened");
    };
    let analyzer = |app: &mut SauceApp, _: Size| {
        use crate::hoverpanel::{Event, Which};
        let at = Instant::now();
        app.update(Message::HoverPanel(Event::Click {
            which: Which::Analyzer,
            at,
        }));
        let at = at + Duration::from_secs(1);
        app.update(Message::HoverPanel(Event::Tick { at }));
    };
    vec![
        Case {
            name: "a typed field on the band panel",
            scene: scene(&all, "bell-1k-plus6-selected"),
            open: Some(typed),
            overlay: true,
        },
        Case {
            name: "the analyzer value's panel",
            scene: scene(&all, "default-empty"),
            open: Some(analyzer),
            overlay: true,
        },
    ]
}

/// The mode change rule for `case`: from each mode X, two frames in X, the mode changed through the app's one
/// point (`SauceApp::set_mode`), one frame — equal byte for byte to a fresh app's in Y; changed
/// back, one frame — equal to a fresh app's in X.
fn every_token_in_the_same_frame(case: &Case) {
    let fresh = [Mode::Dark, Mode::Light].map(|m| case.fresh(m));
    let fresh_of = |m: Mode| &fresh[usize::from(m == Mode::Light)];
    for x in [Mode::Dark, Mode::Light] {
        let y = other(x);
        let mut w = case.window(case.app(x));
        let _ = w.screenshot();
        let in_x = w.screenshot();
        assert_same(
            &in_x,
            fresh_of(x),
            case.width(),
            &format!("{}: {x:?}", case.name),
        );
        w.app.set_mode(y);
        let flipped = w.screenshot();
        let what = format!("{}: {x:?} → {y:?}, the next frame", case.name);
        assert_ne!(diff(&flipped, &in_x, case.width()).0, 0, "{what}: changed");
        assert_same(&flipped, fresh_of(y), case.width(), &what);
        w.app.set_mode(x);
        let back = w.screenshot();
        let what = format!("{}: {x:?} → {y:?} → {x:?}, the next frame", case.name);
        assert_same(&back, fresh_of(x), case.width(), &what);
    }
}

/// The hidden caches for `case`: its surface opened in X (drawn), closed (drawn), the mode changed
/// while it is closed (drawn), then opened again — equal to a fresh app in Y with it open. Opening
/// and closing are the app's state between frames on the one window (its tree and caches kept).
fn hidden_caches_take_the_new_mode(case: &Case) {
    for x in [Mode::Dark, Mode::Light] {
        let y = other(x);
        let mut w = case.window(case.closed(x));
        let _ = w.screenshot();
        let _ = w.screenshot();
        w.app = case.app(x);
        let _ = w.screenshot();
        w.app = case.closed(x);
        let _ = w.screenshot();
        w.app.set_mode(y);
        let _ = w.screenshot();
        let mut reopened = case.app(x);
        reopened.set_mode(y);
        w.app = reopened;
        let frame = w.screenshot();
        let what = format!("{}: open in {x:?}, closed, {y:?}, reopened", case.name);
        assert_same(&frame, &case.fresh(y), case.width(), &what);
    }
}

/// Every harness state of the slice's list.
#[test]
fn mode_change_every_token_in_the_same_frame() {
    for case in scene_cases() {
        every_token_in_the_same_frame(&case);
    }
}

/// The mode change rule for the two states built by the app's messages.
#[test]
fn every_token_in_the_same_frame_built_by_messages() {
    for case in message_cases() {
        every_token_in_the_same_frame(&case);
    }
}

/// Item 1's hidden caches: every state with a surface that closes.
#[test]
fn mode_change_hidden_caches_take_the_new_mode() {
    let cases = scene_cases().into_iter().chain(message_cases());
    for case in cases.filter(|c| c.overlay) {
        hidden_caches_take_the_new_mode(&case);
    }
}

/// Item 2: `Layers::sync` and `BackdropLayers::sync` (and the marks' and readouts' layers, which
/// share the band canvas's step) report every field after a change of mode, and exactly what they
/// reported before with the mode unchanged; `Display` and `Cleared` keep their fields.
#[test]
fn a_mode_change_clears_every_layer() {
    // The fields, by name and no more (a field added or removed fails to compile here).
    let Cleared {
        background,
        analyzer,
        hover_fill,
        bands,
        labels,
        overlay,
        preview,
        readout,
        dim,
        meter,
    } = Cleared::ALL;
    let all = [
        background, analyzer, hover_fill, bands, labels, overlay, preview, readout, dim, meter,
    ];
    assert_eq!(all, [true; 10], "ALL sets every field");
    let Display {
        range: _,
        view: _,
        analyzer_range: _,
        bands: _,
        hover: _,
        lasso: _,
        bypassed: _,
        held: _,
        fades: _,
        fills: _,
        shown_box: _,
        meter: _,
        range_open: _,
        drawn_out: _,
        param_box: _,
        size_list: _,
        analyzer_style: _,
        dyn_pointer: _,
    } = Display::default();

    let (band, back) = (Layers::default(), BackdropLayers::default());
    let (marks, readouts) = (MarkLayers::default(), ReadoutLayers::default());
    let sync = |d: &Display, mode: Mode| {
        theme::in_mode(mode, || {
            [
                band.sync(d),
                back.sync(d, None),
                marks.sync(d),
                readouts.sync(d),
            ]
        })
    };
    let none = Cleared::default();
    let d = Display::default();
    assert_eq!(sync(&d, Mode::Dark), [none; 4], "the first draw");
    assert_eq!(sync(&d, Mode::Dark), [none; 4], "unchanged");
    assert_eq!(sync(&d, Mode::Light), [Cleared::ALL; 4], "dark → light");
    assert_eq!(sync(&d, Mode::Light), [none; 4], "light, unchanged");
    // With the mode unchanged a display change reports what it reports today: the bypass flag
    // clears only the dimming (the bypass tests).
    let bypassed = Display {
        bypassed: true,
        ..d
    };
    let dim = Cleared { dim: true, ..none };
    assert_eq!(
        sync(&bypassed, Mode::Light),
        [dim, none, dim, dim],
        "bypass on"
    );
    // A display change and a change of mode at once: every field.
    assert_eq!(
        sync(&d, Mode::Dark),
        [Cleared::ALL; 4],
        "light → dark, bypass off"
    );
    assert_eq!(sync(&d, Mode::Dark), [none; 4], "dark, unchanged");
    // The key is the palette in effect: two reads of one palette are one mode.
    assert_eq!(DARK, DARK);
    assert_eq!(LIGHT, LIGHT);
    assert_ne!(DARK, LIGHT, "the two modes' palettes differ");
}

/// Item 4: `SauceApp::new` is dark, and the harness's `render_with` renders dark — also after a
/// light render on the same thread.
#[cfg(feature = "render")]
#[test]
fn tests_and_scenes_keep_dark() {
    use crate::backend::{EqSnapshot, MockBackend};
    let app = SauceApp::new(std::sync::Arc::new(MockBackend::new(EqSnapshot::default())));
    assert_eq!(app.mode(), Mode::Dark);
    let scene = scenes::default_empty();
    let dark = render_in(&scene, Backend::TinySkia, Mode::Dark).expect("render");
    let light = render_in(&scene, Backend::TinySkia, Mode::Light).expect("render");
    assert_ne!(dark.rgba, light.rgba, "the two modes differ");
    let plain = render_with(&scene, Backend::TinySkia).expect("render");
    assert_eq!(
        plain.rgba, dark.rgba,
        "render_with renders dark after a light render"
    );
}

/// The RGB of device pixel (`x`, `y`) of a `width`-px wide frame.
fn rgb(rgba: &[u8], width: u32, (x, y): (u32, u32)) -> [u8; 3] {
    let i = (y as usize * width as usize + x as usize) * 4;
    [rgba[i], rgba[i + 1], rgba[i + 2]]
}

/// Whole device pixels through the app (a1 item B; the open half): the app hands its UI
/// scale to the grid, so at 125 and 150 % the empty plot's grid lies on whole device pixels — the
/// 10 Hz line (logical column 16) from device column 20 / 24 and the 15 Hz line (column 73) from
/// 91 / 110, 1 / 2 device px wide (the table, `whole_device_pixels_at_fractional_
/// scales`), each in its pure colour (its pixel at 100 %), and no blended pixel across a device row
/// between the plot's top and the readout block's (every pixel the ground or a colour that row has
/// at 100 %). The row lay between the −6 and −9 dB lines until A2P-02 put the meter's groove over
/// the 10 Hz line's column on those rows; above the block the column is the grid's alone.
#[test]
fn the_app_s_grid_on_whole_device_pixels() {
    use crate::graph::layout::{DisplayRange, FreqView, Layout};
    // At the 1187 × 712 window, where the device columns were read (the scene renders at the
    // product's default window).
    let scene = Scene {
        size: scenes::REFERENCE_SIZE,
        ..scenes::default_empty()
    };
    let size = scene.size;
    let layout = Layout::new(size, scene.regions, DisplayRange::Db12, FreqView::full());
    // Above the readout block and the groove, clear of every label and of the range button
    // (rows 69 … 88) and 25 px in from the right edge: the plot's lines only.
    let right = size.width - 25.0;
    let probe = (layout.plot().y + layout.meter_readout_block().y) as f64 / 2.0;
    assert!(
        probe > layout.plot_top() + 4.0,
        "row {probe} inside the plot"
    );
    let mut at_one = Window::new(scene.app(), size, 1.0, None);
    let one = at_one.screenshot();
    let w1 = size.width as u32;
    let row1 = probe.floor() as u32;
    let pure = |x: u32| rgb(&one, w1, (x, row1));
    let ground = pure(30);
    assert_ne!(pure(16), ground, "the 10 Hz line at 100 %");
    assert_ne!(pure(73), ground, "the 15 Hz line at 100 %");
    let colours: std::collections::BTreeSet<[u8; 3]> = (0..right as u32)
        .map(|x| rgb(&one, w1, (x, row1)))
        .collect();
    for (s, [d10, d15], n) in [(1.25, [20u32, 91], 1u32), (1.5, [24, 110], 2)] {
        let mut window = Window::new(scene.app().with_scale(s), size, s, None);
        let img = window.screenshot();
        let width = (size.width * s).round() as u32;
        let row = (probe * f64::from(s)) as u32;
        let at = |x| rgb(&img, width, (x, row));
        for (first, logical) in [(d10, 16), (d15, 73)] {
            let line: Vec<_> = (first..first + n).map(at).collect();
            let what = format!("{s}: the line at logical {logical}");
            assert_eq!(
                line,
                vec![pure(logical); n as usize],
                "{what}: its pure colour"
            );
            assert_eq!(
                [at(first - 1), at(first + n)],
                [ground, ground],
                "{what}: {n} device px"
            );
        }
        let blended: Vec<u32> = (0..(right * s) as u32)
            .filter(|&x| !colours.contains(&at(x)))
            .collect();
        assert_eq!(blended, Vec::<u32>::new(), "{s}: blended device columns");
    }
}

/// Item B's rule: the UI scale is a "last drawn" value of the plot's layers — a change between two
/// frames on one window clears the caches snapped for the old scale (the grid, the near tint the
/// scene's pointer shows, the 0 dB line), so the next frame equals a fresh app's at the new scale;
/// and back.
#[test]
fn a_scale_change_redraws_the_grid() {
    let all = scenes::all();
    let scene = scene(&all, "bell-1k-plus6-selected");
    let cursor = scene.state.cursor;
    assert!(cursor.is_some(), "a pointer: the near tint shows");
    let fresh = |s: f32| Window::new(scene.app().with_scale(s), scene.size, s, cursor).screenshot();
    let (at_125, at_150) = (fresh(1.25), fresh(1.5));
    let width = |s: f32| (scene.size.width * s).round() as u32;
    let mut w = Window::new(scene.app().with_scale(1.25), scene.size, 1.25, cursor);
    let _ = w.screenshot();
    assert_same(&w.screenshot(), &at_125, width(1.25), "125 %");
    w.set_scale(1.5);
    assert_same(
        &w.screenshot(),
        &at_150,
        width(1.5),
        "125 → 150 %, the next frame",
    );
    w.set_scale(1.25);
    assert_same(
        &w.screenshot(),
        &at_125,
        width(1.25),
        "150 → 125 %, the next frame",
    );
}

/// Round half up (the device pixel rule, revision 1): x.5 → x + 1.
fn round_half_up(v: f64) -> u32 {
    (v + 0.5).floor() as u32
}

/// Whole device pixels through the app for the 0 dB line and the near tint (a built audit's
/// open point; the grid slice's 0 dB line, near tint and device pixel
/// clauses): `bell-1k-plus6-selected`
/// (BELL1, the pointer on the plot) at 125 and 150 %, each probe against the same logical pixel at
/// 100 %.
/// - The 0 dB line (rows y0 − 1 and y0, y0 = (79 + 712 − 189) / 2 = 301) between the
///   1 and 2 kHz lines, where BELL1 lifts the summed curve off 0 dB: 3 device rows (the device pixel
///   table: 3 at 125 %, 3 at 150 %) from round-half-up(300 s) = 375 / 450, in its 100 % colour;
///   the device rows either side are not that colour.
/// - The near tint on the minor vertical line nearest the pointer: 1 / 2 device px
///   (1 px → 1 at 125 %, 2 at 150 %) from round-half-up(p × s), in its 100 % colour on
///   a row between the −6 and −9 dB lines, the plot's ground either side; it starts on the plot's
///   first device row round-half-up(25 s) = 31 / 38; where a gain line crosses it the horizontal
///   line keeps its own colour, the device rows just above and below are tinted.
#[test]
fn the_app_s_zero_line_and_near_tint_at_125_and_150() {
    use crate::graph::layout::{DisplayRange, FreqView, Layout};
    let all = scenes::all();
    // At the 1187 × 712 window, where the rows were read, the pointer at the scene's fixture
    // there (the scene renders at the product's default window).
    let mut scene = Scene {
        size: scenes::REFERENCE_SIZE,
        ..scene(&all, "bell-1k-plus6-selected")
    };
    scene.state.cursor = Some(scenes::on_plot(scene.regions, scenes::BELL1_SELECTED_AT));
    let size = scene.size;
    let cursor = scene.state.cursor.expect("a pointer on the plot");
    let layout = Layout::new(size, scene.regions, DisplayRange::Db12, FreqView::full());
    let col = |v: f64| v.round() as u32;
    let line_x = |hz: f64| {
        layout
            .vertical_lines()
            .find(|v| v.freq_hz == hz)
            .expect("a line")
            .x
    };
    let zero_x = col((line_x(1000.0) + line_x(2000.0)) / 2.0);
    let pointer = f64::from(cursor.x.floor());
    let tinted = layout
        .vertical_lines()
        .filter(|v| v.weight <= 1.0)
        .map(|v| col(v.x))
        .filter(|&x| (f64::from(x) - pointer).abs() >= 10.0)
        .min_by_key(|&x| (f64::from(x) - pointer).abs() as u32)
        .expect("a minor line near the pointer");
    assert!(
        (f64::from(tinted) - pointer).abs() < 100.0,
        "within the reach"
    );
    let probe = layout.y_of_db(-7.5);
    let gain_rows: Vec<f64> = layout
        .db_lines()
        .filter(|h| h.db != 0.0)
        .map(|h| h.y)
        .chain(layout.below_range_lines().map(|h| h.y))
        .collect();
    let w1 = size.width as u32;
    let one = Window::new(scene.app(), size, 1.0, Some(cursor)).screenshot();
    let pure = |p: (u32, u32)| rgb(&one, w1, p);
    let zero = pure((zero_x, 300));
    assert_eq!(
        pure((zero_x, 301)),
        zero,
        "the 0 dB line's two rows at 100 %"
    );
    let tint = pure((tinted, col(probe)));
    let ground = pure((tinted - 3, col(probe)));
    assert_ne!(tint, ground, "the tinted line at 100 %");
    for (s, zero_rows, zero_start, n, top) in
        [(1.25, 3u32, 375u32, 1u32, 31u32), (1.5, 3, 450, 2, 38)]
    {
        let img = Window::new(scene.app().with_scale(s), size, s, Some(cursor)).screenshot();
        let width = (size.width * s).round() as u32;
        let at = |x: u32, y: u32| rgb(&img, width, (x, y));
        let sf = f64::from(s);
        // The 0 dB line.
        assert_eq!(
            round_half_up(300.0 * sf),
            zero_start,
            "{s}: the clause's start"
        );
        let zx = round_half_up(f64::from(zero_x) * sf);
        let rows: Vec<_> = (zero_start..zero_start + zero_rows)
            .map(|y| at(zx, y))
            .collect();
        assert_eq!(
            rows,
            vec![zero; zero_rows as usize],
            "{s}: the 0 dB line's rows"
        );
        assert_ne!(
            at(zx, zero_start - 1),
            zero,
            "{s}: the row above the 0 dB line"
        );
        assert_ne!(
            at(zx, zero_start + zero_rows),
            zero,
            "{s}: the row below the 0 dB line"
        );
        // The near tint: its width on the probe row.
        let x0 = round_half_up(f64::from(tinted) * sf);
        let row = round_half_up(probe.round() * sf);
        let run: Vec<_> = (x0..x0 + n).map(|x| at(x, row)).collect();
        assert_eq!(run, vec![tint; n as usize], "{s}: the tint's {n} device px");
        assert_eq!(
            [at(x0 - 1, row), at(x0 + n, row)],
            [ground, ground],
            "{s}: the ground either side of the tint"
        );
        // Its rows: from the plot's first device row.
        assert_eq!(
            round_half_up(25.0 * sf),
            top,
            "{s}: the plot's first device row"
        );
        assert_eq!(
            at(x0, top),
            pure((tinted, 25)),
            "{s}: the tint on the first row"
        );
        assert_ne!(at(x0, top - 1), pure((tinted, 25)), "{s}: above the plot");
        // A gain line crossing it keeps its own colour; the tint either side — at each crossing
        // whose rows above and below are the bare tint at 100 %: +12, −3, −6, −9, −12 dB (+9 … +3
        // lie under BELL1, the two below −range under the band panel).
        let mut crossings = Vec::new();
        for y in &gain_rows {
            let c = col(*y);
            if pure((tinted, c - 1)) != tint || pure((tinted, c + 1)) != tint {
                continue;
            }
            crossings.push(c);
            let r = round_half_up(y.round() * sf);
            let what = format!("{s}: the crossing at logical row {c}");
            assert_ne!(pure((tinted, c)), tint, "{what}: its own colour at 100 %");
            assert_eq!(at(x0, r), pure((tinted, c)), "{what}");
            assert_eq!(
                [at(x0, r - 1), at(x0, r + n)],
                [tint, tint],
                "{what}, either side"
            );
        }
        assert_eq!(
            crossings,
            [79, 357, 412, 468, 523],
            "{s}: the crossings read"
        );
    }
}
