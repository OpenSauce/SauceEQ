//! The layout design slice's product tests (revision 3; "The
//! reference layout" point 3). They build with `SauceApp::new` on `Regions::PRODUCT`; the
//! pins of the new REFERENCE fields read `Regions::REFERENCE`.
//!
//! Part a0 — the peak readout keeps its floor (the slice's section item 2): the readout judges a
//! level against the floor of the reference layout's tracks at the same window, view and Range,
//! never above the bars' floor, so part a1's shorter tracks turn no reading into "-INF".
//!
//! Part a1 — the plot, the right column, the analyzer's floor: the clause tests on the
//! layout table (expected values the clause table's numbers at 1187 × 712 and the rules after them).
//! The old bars are still drawn in a1 (the logo tab over the plot's rows 25 … 37, the bottom strip
//! over 687 … 711), so no check here presses there.
//!
//! Part a1′ — the function checks of "Function that must not change" marked (a1), each the
//! reference's evidence 25 rows down, through the app ([`Driven`]); a part of their own by the
//! slice's size rule (a part past ≈ 600 changed lines moves its function checks out).
//!
//! Part a2 — the bar's places (table B1), its capture (the top strip), the grip's corner (the
//! bottom-left one is gone, its x 0 … 15 are pinned by `light_dark_product_tests`): the
//! clause tests on what a2 places, the pins of its new REFERENCE fields,
//! and the revision 5 note's silent-spectrum tests and two assertions (`live_relayout`,
//! `scale_multiplies_the_two_sides`).
//!
//! Part a2′ — the function checks of "Function that must not change" marked (a2), through the app
//! ([`Driven`]): B1's undo and redo rects; a click on each of ‹, ›, A/B, Copy, bypass; the
//! output-gain drag and its Ctrl-click reset; the strip at y 703 / 705, at x 664 and at (8, 705)
//! (the strip's since the bottom-left corner went);
//! a dot on the bottom rows (y ≥ 687) selected, wheeled and right-clicked.

use std::sync::Arc;

use iced::advanced::clipboard;
use iced::advanced::renderer::Headless;
use iced::{Event, Pixels, Rectangle, Renderer, Size, keyboard, mouse};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;
use sauceeq_dsp::band::{BandId, BandParams, Shape};

use crate::app::{Message, SauceApp};
use crate::backend::{AnalyzerRange, BandSlot, DisplayRange, EqSnapshot, MockBackend};
use crate::bar::layout::{
    ANALYZER_LABEL, ANALYZER_VALUE, BarButton, Content, HELP, ITEMS, Icon, Item, Lit, Press,
    Readout as BarReadout, Tone, analyzer_trigger, bar_top, button_at, captures, help_rect,
    output_trigger, preset_group, preset_name_span,
};
use crate::graph::draw::readout;
use crate::graph::geometry::{self, Point as At};
use crate::graph::interaction::{Target, create, hit};
use crate::graph::layout::{FreqView, Layout};
use crate::hoverpanel::layer::panel_rect;
use crate::hoverpanel::{Control, Phase, Which};
use crate::menus::context::{Laid, Place, Target as MenuTarget};
use crate::menus::help;
use crate::meter::{Readout, readout_text};
use crate::model::EqState;
use crate::regions::{ReadoutFloor, Regions, WindowCorner};
use crate::scenes::REFERENCE_SIZE;

/// The reference window (1187 × 712; the product's default is [`LONG`], `window::PRODUCT_WINDOW`
/// 1312 × 668) and the smallest (`window::MIN_UI_SIZE`).
pub(crate) const DEFAULT: Size = Size::new(1187.0, 712.0);
pub(crate) const SMALLEST: Size = Size::new(920.0, 384.0);
const _: () = assert!(
    DEFAULT.width == crate::scenes::REFERENCE_SIZE.width
        && DEFAULT.height == crate::scenes::REFERENCE_SIZE.height
);
const _: () = assert!(
    SMALLEST.width as f64 == crate::window::MIN_UI_SIZE.width
        && SMALLEST.height as f64 == crate::window::MIN_UI_SIZE.height
);

fn amp(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

pub(crate) fn near(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol, "{what}: {a} vs {b} (± {tol})");
}

/// An iced rectangle from (x, y, w, h).
pub(crate) fn rect(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle::new(iced::Point::new(x, y), Size::new(w, h))
}

/// The product's layout at `size` and `range`, full view, Range 90.
pub(crate) fn product(size: Size, range: DisplayRange) -> Layout {
    Layout::new(size, &Regions::PRODUCT, range, FreqView::full())
}

/// What a fresh product app's peak readout reads at `size`, Range 90, after one take of a `db`
/// dBFS peak on both channels (a fresh app each time: the readout holds its highest level), and
/// whether the take lit a row (a bar or a hold mark on either track).
fn reads(size: Size, db: f32) -> (String, bool) {
    let mut snapshot = EqSnapshot::default();
    snapshot.analyzer.range = AnalyzerRange::Db90;
    let mock = MockBackend::new(snapshot);
    let mut app = SauceApp::new(Arc::new(mock.clone()));
    assert_eq!(app.regions(), &Regions::PRODUCT);
    app.update(Message::Resized(size));
    mock.push_output_peaks([amp(db), amp(db)]);
    app.update(Message::HostChanged);
    let text = readout_text(app.meter().readout_db().map(Readout::of));
    let draw = app.meter_draw();
    let lit = draw.bars.iter().chain(&draw.holds).any(Option::is_some);
    (text, lit)
}

/// The slice's readings (section item 2; part a0's tests), at Range 90: a −97 dBFS peak reads
/// "-97" at 1187 × 712; a −105 dBFS one "-105" at 920 × 384; a peak 0.01 dB under the reference
/// tracks' floor (−99.06 at 712, −111.30 at 384: `meter::floor_is_the_tracks_bottom`, the
/// slice's table) reads "-INF", as today. The two readings just above the floor and the two
/// cross-size ones pin the same bound from the other side. Part a1: −97 and −105 light no row,
/// where the product's bars' floor is −95.44 · −102.78 (section item 1); −95 and −102 do.
#[test]
fn readout_keeps_its_floor() {
    // The product's own span, the reference tracks' readings
    // (`regions/isolate_product_tests.rs`).
    assert!(matches!(
        Regions::PRODUCT.sides.readout_floor,
        ReadoutFloor::TrackSpan { .. }
    ));
    let readings = [
        (DEFAULT, -97.0, "-97", false),
        (DEFAULT, -99.05, "-99", false),
        (DEFAULT, -99.07, "-INF", false),
        (DEFAULT, -105.0, "-INF", false),
        (DEFAULT, -95.0, "-95", true),
        (SMALLEST, -97.0, "-97", true),
        (SMALLEST, -105.0, "-105", false),
        (SMALLEST, -111.29, "-111", false),
        (SMALLEST, -111.31, "-INF", false),
        (SMALLEST, -102.5, "-102", true),
    ];
    for (size, db, text, lit) in readings {
        assert_eq!(
            reads(size, db),
            (text.to_owned(), lit),
            "{db} dBFS at {size:?}"
        );
    }
}

/// The reference window is 1187 × 712, origin top-left; the product opens at 1312 × 668
/// and takes the reference size too.
#[test]
fn reference_window() {
    assert_eq!(REFERENCE_SIZE, Size::new(1187.0, 712.0));
    let default = crate::window::DEFAULT_UI_SIZE;
    assert_eq!((default.width, default.height), (1312.0, 668.0));
    let l = product(DEFAULT, DisplayRange::Db12);
    assert_eq!(l.window(), Size::new(1187.0, 712.0));
    assert_eq!(
        (l.plot().x, l.plot_left()),
        (0.0, 0.0),
        "origin at the left"
    );
}

/// The plot 0, 0, 1187, 687 → 0, 25, 1187, 687 (`plot_top` 25, `plot_bottom_inset` 0);
/// the axis scale unchanged — 324.17 px per decade, 1 kHz at x 664.43, 444 px ±range — and the
/// dB rows 79 / 301 / 523 at every range.
#[test]
fn plot_and_rows() {
    assert_eq!(
        (
            Regions::PRODUCT.plot_top,
            Regions::PRODUCT.plot_bottom_inset
        ),
        (25.0, 0.0)
    );
    for &range in DisplayRange::ALL {
        let l = product(DEFAULT, range);
        assert_eq!(l.plot(), rect(0.0, 25.0, 1187.0, 687.0), "{range:?}");
        near(l.x_of_freq(1000.0), 664.43, 1e-9, "1 kHz");
        let decade = l.x_of_freq(10_000.0) - l.x_of_freq(1000.0);
        near(decade, 324.17, 1e-9, "px per decade");
        let r = range.db();
        near(l.y_of_db(r), 79.0, 1e-9, "+range");
        near(l.y_of_db(0.0), 301.0, 1e-9, "0 dB");
        near(l.y_of_db(-r), 523.0, 1e-9, "−range");
    }
}

/// 10 Hz at x 16.09, 30 kHz at x 1143.27, x 0 ≈ 8.92 Hz, x 1186 ≈ 40.6 kHz; +range y 79,
/// 0 dB 301, −range 523 (74 / 37 / 18.5 / 7.4 px per dB at ranges 3 / 6 / 12 / 30); 54 rows above
/// +range (25 … 78); linear below −range to the bottom edge (−22.2 dB at range 12).
#[test]
fn level_map() {
    let l = product(DEFAULT, DisplayRange::Db12);
    near(l.x_of_freq(10.0), 16.09, 5e-3, "10 Hz");
    near(l.x_of_freq(30_000.0), 1143.27, 5e-3, "30 kHz");
    near(l.freq_of_x(0.0), 8.92, 5e-3, "x 0");
    near(l.freq_of_x(1186.0), 40_600.0, 50.0, "x 1186");
    for (range, px_per_db) in [
        (DisplayRange::Db3, 74.0),
        (DisplayRange::Db6, 37.0),
        (DisplayRange::Db12, 18.5),
        (DisplayRange::Db30, 7.4),
    ] {
        let l = product(DEFAULT, range);
        near(
            l.y_of_db(0.0) - l.y_of_db(1.0),
            px_per_db,
            1e-9,
            "px per dB",
        );
        near(
            l.y_of_db(range.db()) - l.plot_top(),
            54.0,
            1e-9,
            "rows above +range",
        );
    }
    near(l.db_of_y(712.0), -22.2, 0.05, "the bottom edge at range 12");
    near(
        l.db_of_y(711.0) - l.db_of_y(523.0),
        -188.0 / 18.5,
        1e-9,
        "linear",
    );
}

/// The analyzer and meter map at Range 90 — 0 dB on y 79, −90 dB on y H − 62, (H − 141)
/// / 90 px per dB (6.344 at 712, 2.70 at 384); the tracks y 75 … H − 26. The floor (section item
/// 1): the last lit row H − 28 (684 · 356), −95.44 · −102.78 at Range 90 and −127.25 · −137.04 at
/// Range 120 on today's re-spaced map.
#[test]
fn level_map_and_floor() {
    for (size, px_per_db, last_row, floors) in [
        (DEFAULT, 6.344, 684, [-95.44, -127.25]),
        (SMALLEST, 2.70, 356, [-102.78, -137.04]),
    ] {
        let h = f64::from(size.height);
        let l = product(size, DisplayRange::Db12);
        near(l.y_of_analyzer_db(0.0), 79.0, 1e-9, "0 dB");
        near(l.y_of_analyzer_db(-90.0), h - 62.0, 1e-9, "−90 dB");
        let per_db = (l.y_of_analyzer_db(-90.0) - l.y_of_analyzer_db(0.0)) / 90.0;
        near(per_db, px_per_db, 5e-3, "px per dB");
        near(per_db, (h - 141.0) / 90.0, 1e-9, "(H − 141) / 90");
        for track in l.meter_tracks() {
            assert_eq!((track.y, track.y + track.height), (75.0, (h - 26.0) as f32));
        }
        assert_eq!(geometry::meter_rows(&l), (76, last_row), "{size:?}");
        for (analyzer, floor) in [AnalyzerRange::Db90, AnalyzerRange::Db120]
            .into_iter()
            .zip(floors)
        {
            let got = geometry::meter_floor_db(&l.with_analyzer_range(analyzer));
            near(got, floor, 5e-3, &format!("{analyzer:?} floor at {size:?}"));
        }
    }
}

/// Re-states `layout_right_column` (A2P-02 R3: the two sides; the meter's press strip
/// gone). Range button x W − 53, 69, 45 × 20 (1134 at 1187); the gain labels' right
/// ink column W − 27 (edge W − 26; 1160) and each on its dB row; the analyzer labels' ink column 58
/// (edge 59); the drawn tracks x 6 / 15, 8 wide, rows 75 … H − 27 (611 rows at 712); the readout's
/// press 9, 61, 18 × 7. The range text keeps its place in the button (its x + 33: 1167 at 1187).
/// The same rules at 920 × 384.
#[test]
fn layout_two_sides() {
    for size in [DEFAULT, SMALLEST] {
        let (w, h) = (size.width, size.height);
        let l = product(size, DisplayRange::Db12);
        assert_eq!(l.range_button(), rect(w - 53.0, 69.0, 45.0, 20.0));
        let tracks = [6.0, 15.0].map(|x| rect(x, 75.0, 8.0, h - 101.0));
        assert_eq!(l.meter_tracks(), tracks, "{size:?}");
        assert_eq!(l.meter_readout(), rect(9.0, 61.0, 18.0, 7.0));
        assert!(l.db_labels().all(|lb| lb.x == f64::from(w) - 27.0));
        assert!(
            l.db_labels()
                .all(|lb| lb.centre_y == l.y_of_db(dbs(lb.text)))
        );
        assert!(l.gray_labels().all(|lb| lb.x == 58.0));
        assert_eq!(l.range_text_x(), f64::from(w) - 20.0);
    }
    let l = product(DEFAULT, DisplayRange::Db12);
    assert_eq!(l.range_button(), rect(1134.0, 69.0, 45.0, 20.0));
    let tracks = [rect(6.0, 75.0, 8.0, 611.0), rect(15.0, 75.0, 8.0, 611.0)];
    assert_eq!(l.meter_tracks(), tracks);
    assert_eq!(l.meter_readout(), rect(9.0, 61.0, 18.0, 7.0));
    assert_eq!((l.db_label_x(), l.range_text_x()), (1160.0, 1167.0));
    assert!(l.gray_labels().all(|lb| lb.x == 58.0));
    let nine = l.db_labels().find(|lb| lb.text == "+9").expect("+9");
    assert_eq!(nine.centre_y, 134.5, "+9 on its row, 79 + 3 × 18.5");
}

/// A2P-02's places table (replaces the const asserts on the right column's 23 / 14 /
/// 64): every x of the two sides at 1312 × 668, 920 × 384 and 1968 × 1002 — the readout block
/// 1 … 31 × 58 … 73 and its press 9 … 27 × 61 … 68; the groove 4 … 25 × 75 … H − 26, the tracks
/// 6 … 14 and 15 … 23 (mono 10 … 18); the analyzer labels' edge x 59 (ink column 58), `-90` on
/// row H − 62; the range button W − 53 … W − 8 × 69 … 89; the gain labels' edge W − 26 (ink column
/// W − 27); the range list W − 94 … W − 8 × 82 … 178; the band controls' clamps 64 … W − 487.
#[test]
fn level_side_and_gain_side() {
    use crate::graph::draw::scales::{meter_groove, meter_readout_block};
    // (size, range button x, gain ink column, range list x, `-90`'s row).
    let table = [
        (Size::new(1312.0, 668.0), 1259.0, 1285.0, 1218.0, 606.0),
        (SMALLEST, 867.0, 893.0, 826.0, 322.0),
        (Size::new(1968.0, 1002.0), 1915.0, 1941.0, 1874.0, 940.0),
    ];
    for (size, button_x, gain_x, list_x, minus_90) in table {
        let h = size.height;
        let l = product(size, DisplayRange::Db12);
        assert_eq!(
            meter_readout_block(&l),
            rect(1.0, 58.0, 30.0, 15.0),
            "{size:?}"
        );
        assert_eq!(l.meter_readout(), rect(9.0, 61.0, 18.0, 7.0), "{size:?}");
        assert_eq!(
            meter_groove(&l),
            rect(4.0, 75.0, 21.0, h - 101.0),
            "{size:?}"
        );
        let tracks = [6.0, 15.0].map(|x| rect(x, 75.0, 8.0, h - 101.0));
        assert_eq!(l.meter_tracks(), tracks, "{size:?}");
        assert_eq!(l.meter_mono_track(), rect(10.0, 75.0, 8.0, h - 101.0));
        assert!(l.gray_labels().all(|lb| lb.x == 58.0), "{size:?}");
        let row = l.y_of_analyzer_db(-90.0);
        assert_eq!(row, minus_90, "{size:?}: -90's row");
        assert_eq!(
            l.range_button(),
            rect(button_x, 69.0, 45.0, 20.0),
            "{size:?}"
        );
        assert_eq!(l.db_label_x(), gain_x, "{size:?}");
        assert!(l.db_labels().all(|lb| lb.x == gain_x));
        let list = crate::menus::range::Place::new(size, &Regions::PRODUCT).outer;
        assert_eq!(
            list,
            rect(list_x, 82.0, 86.0, 96.0),
            "{size:?}: the range list"
        );
    }
    assert_eq!(Regions::PRODUCT.panel_x_clamps, (64.0, 487.0));
}

/// A yellow label's dB from its text ("+9", "0", "-12").
fn dbs(text: &str) -> f64 {
    text.trim_start_matches('+').parse().expect("a whole dB")
}

/// No maximum; the layout follows each resize at once; the map at other sizes is
/// the same rules (+range 54 below the plot's top, −range H − 189, 10 Hz 16.09 from the left,
/// 30 kHz 43.73 from the right). Through the app: a resize re-judges the meter against the new
/// window's floor at the next feed (−102.78 at 920 × 384, −95.44 at 1187 × 712).
#[test]
fn live_relayout() {
    for size in [
        SMALLEST,
        Size::new(1015.0, 600.0),
        DEFAULT,
        Size::new(1400.0, 900.0),
        Size::new(6000.0, 4000.0),
    ] {
        let (w, h) = (f64::from(size.width), f64::from(size.height));
        let l = product(size, DisplayRange::Db12);
        assert_eq!(l.plot(), rect(0.0, 25.0, size.width, size.height - 25.0));
        near(l.y_of_db(12.0), 79.0, 1e-9, "+range");
        near(l.y_of_db(-12.0), h - 189.0, 1e-9, "−range");
        near(l.x_of_freq(10.0), 16.09, 5e-3, "10 Hz");
        near(w - l.x_of_freq(30_000.0), 43.73, 5e-3, "30 kHz");
    }
    // A relayout starts no frame loop — right after each
    // resize the app animates as before it (at rest: not), so nothing is drawn between layouts.
    let mut rest = SauceApp::new(Arc::new(MockBackend::new(EqSnapshot::default())));
    for size in [SMALLEST, DEFAULT, SMALLEST] {
        let before = rest.animating();
        rest.update(Message::Resized(size));
        assert_eq!(
            rest.animating(),
            before,
            "{size:?}: a resize animates nothing"
        );
        assert!(!rest.animating());
    }
    let mock = MockBackend::new(EqSnapshot::default());
    let mut app = SauceApp::new(Arc::new(mock.clone()));
    for (size, floor) in [(SMALLEST, -102.78), (DEFAULT, -95.44), (SMALLEST, -102.78)] {
        app.update(Message::Resized(size));
        mock.push_output_peaks([amp(-6.0), amp(-6.0)]);
        app.update(Message::HostChanged);
        let got = app.meter().floor_db();
        assert!((got - floor).abs() < 5e-3, "{size:?}: {got}");
    }
}

/// An app on `snapshot` with the bands `params` used.
pub(crate) fn with_bands(params: &[BandParams]) -> EqSnapshot {
    let mut snapshot = EqSnapshot::default();
    for (slot, p) in snapshot.bands.iter_mut().zip(params) {
        *slot = BandSlot {
            used: true,
            params: *p,
            ..BandSlot::default()
        };
    }
    snapshot
}

/// Bell 1 kHz 0 dB Q 1 (B1 of the single-click trace) or at `gain_db`.
pub(crate) fn bell(gain_db: f64) -> BandParams {
    BandParams {
        freq_hz: 1000.0,
        gain_db,
        q: 1.0,
        ..BandParams::default_for(Shape::Bell)
    }
}

/// A product app on a recording backend and a headless renderer, driven as `iced_baseview`'s
/// `run_instance` drives it (the smoke tests' `Rig`, private to `smoke_tests`, cut to what the
/// function checks need): one `UserInterface` pass per event, each published message to
/// `SauceApp::update`.
pub(crate) struct Driven {
    pub(crate) app: SauceApp,
    pub(crate) mock: MockBackend,
    renderer: Renderer,
    cache: Cache,
    cursor: mouse::Cursor,
    /// The window the interface is built at (the reference's unless [`Driven::product_at`]).
    size: Size,
    /// Every message the interface published, in order (part a2′: which bar action a click was).
    pub(crate) published: Vec<Message>,
    /// When the rig was made, and how many times [`settle`] has run the frames on from it.
    started: std::time::Instant,
    settled: u32,
}

impl Driven {
    pub(crate) fn product(snapshot: EqSnapshot) -> Self {
        let mock = MockBackend::new(snapshot);
        let mut app = SauceApp::new(Arc::new(mock.clone()));
        assert_eq!(app.regions(), &Regions::PRODUCT);
        // Told the window it is built at, as the editor tells it (`Scene::app`).
        app.update(Message::Resized(REFERENCE_SIZE));
        let renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
            crate::theme::FONT,
            Pixels(16.0),
            Some("tiny-skia"),
        ))
        .expect("headless tiny-skia renderer");
        let (cache, cursor) = (Cache::default(), mouse::Cursor::Unavailable);
        Driven {
            app,
            mock,
            renderer,
            cache,
            cursor,
            size: REFERENCE_SIZE,
            published: Vec::new(),
            started: std::time::Instant::now(),
            settled: 0,
        }
    }

    /// [`Driven::product`] in a `size` window (the app told by `Message::Resized`).
    pub(crate) fn product_at(snapshot: EqSnapshot, size: Size) -> Self {
        let mut d = Self::product(snapshot);
        d.app.update(Message::Resized(size));
        d.size = size;
        d
    }

    pub(crate) fn send(&mut self, event: mouse::Event) {
        if let mouse::Event::CursorMoved { position } = event {
            self.cursor = mouse::Cursor::Available(position);
        }
        self.send_event(Event::Mouse(event));
    }

    fn send_event(&mut self, event: Event) {
        let cache = std::mem::take(&mut self.cache);
        let r = &mut self.renderer;
        let mut ui = UserInterface::build(self.app.view(), self.size, cache, r);
        let mut messages = Vec::new();
        let events = [event];
        let _ = ui.update(&events, self.cursor, r, &mut clipboard::Null, &mut messages);
        self.cache = ui.into_cache();
        for message in messages {
            self.published.push(message.clone());
            self.app.update(message);
        }
    }

    /// The keyboard's modifiers become `modifiers`.
    pub(crate) fn modifiers(&mut self, modifiers: keyboard::Modifiers) {
        let event = keyboard::Event::ModifiersChanged(modifiers);
        self.send_event(Event::Keyboard(event));
    }

    /// The messages published since the last call but the display's pointer interactions.
    fn take_published(&mut self) -> Vec<Message> {
        let all = std::mem::take(&mut self.published);
        let action = |m: &Message| !matches!(m, Message::Interaction { .. });
        all.into_iter().filter(action).collect()
    }

    pub(crate) fn move_to(&mut self, x: f32, y: f32) {
        let position = iced::Point::new(x, y);
        self.send(mouse::Event::CursorMoved { position });
    }

    pub(crate) fn press(&mut self) {
        self.send(mouse::Event::ButtonPressed(mouse::Button::Left));
    }

    pub(crate) fn release(&mut self) {
        self.send(mouse::Event::ButtonReleased(mouse::Button::Left));
    }

    pub(crate) fn click_at(&mut self, x: f32, y: f32) {
        self.move_to(x, y);
        self.press();
        self.release();
    }

    pub(crate) fn notch(&mut self, y: f32) {
        let delta = mouse::ScrollDelta::Lines { x: 0.0, y };
        self.send(mouse::Event::WheelScrolled { delta });
    }

    fn range(&self) -> DisplayRange {
        self.app.state().snapshot.display_range
    }

    pub(crate) fn bands(&self) -> Vec<BandParams> {
        let state = self.app.state();
        let used = state.used_bands();
        used.iter()
            .map(|&b| state.snapshot.band(b).params)
            .collect()
    }

    /// The hover readout's text as the display shows it (`graph::view` → its readout layer).
    fn readout(&self) -> Option<String> {
        let x = self.app.state().hover.and_then(|h| h.readout_x)?;
        let state = self.app.state();
        let (range, view) = (state.snapshot.display_range, state.view);
        readout::text(
            &Layout::new(REFERENCE_SIZE, &Regions::PRODUCT, range, view),
            x,
        )
    }
}

/// The readout's columns follow the plot's columns, not its rows —
/// shown from x 41 to x 1145, none at x 40 and 1146; at x 663 it reads "991.2 Hz".
/// The traced single click at (487, 628 + 25) over B1 Bell 1 kHz 0 dB creates a
/// Low Cut 846.21 Hz −19.027027 dB Q 1 and the readout "283.9 Hz" shows.
#[test]
fn the_readout_and_a_single_click_creation() {
    let mut d = Driven::product(EqSnapshot::default());
    for (x, shown) in [(41.0, true), (40.0, false), (1145.0, true), (1146.0, false)] {
        d.move_to(x, 400.0);
        assert_eq!(d.readout().is_some(), shown, "x {x}");
    }
    d.move_to(663.0, 400.0);
    assert_eq!(d.readout().as_deref(), Some("991.2 Hz"));

    let mut d = Driven::product(with_bands(&[bell(0.0)]));
    d.click_at(487.0, 653.0);
    let bands = d.bands();
    assert_eq!(bands.len(), 2, "{bands:?}");
    let cut = bands[1];
    assert_eq!((cut.shape, cut.q), (Shape::LowCut, 1.0));
    near(cut.freq_hz, 846.21, 5e-3, "the cut's frequency");
    near(cut.gain_db, -19.027_027, 1e-6, "the cut's gain");
    assert_eq!(d.readout().as_deref(), Some("283.9 Hz"));
    d.mock.assert_bracketed();
}

/// The range button 25 rows down — one wheel notch up over it at
/// (1119, 79) goes 12 → 6 dB and one down 6 → 12 dB, no menu; a press there dragged
/// 40 px down to y 119 and released gives 6 dB (from y 54 to 94 on the reference).
#[test]
fn the_range_button_25_rows_down() {
    // The button's column 22 in (1119 before A2P-02 moved it to W − 53).
    let bx = product(DEFAULT, DisplayRange::Db12).range_button().x + 22.0;
    let mut d = Driven::product(EqSnapshot::default());
    assert_eq!(d.range(), DisplayRange::Db12);
    d.move_to(bx, 79.0);
    d.notch(1.0);
    assert_eq!(d.range(), DisplayRange::Db6, "up: 12 → 6 dB");
    assert!(!d.app.range_menu().is_open(), "no menu");
    d.notch(-1.0);
    assert_eq!(d.range(), DisplayRange::Db12, "down: 6 → 12 dB");

    let mut d = Driven::product(EqSnapshot::default());
    d.move_to(bx, 79.0);
    d.press();
    assert!(d.app.range_menu().is_open(), "open on the press");
    d.move_to(bx, 99.0);
    d.move_to(bx, 119.0);
    d.release();
    assert!(!d.app.range_menu().is_open());
    assert_eq!(d.range(), DisplayRange::Db6);
    d.mock.assert_bracketed();
}

/// The gain labels' column passes presses to the display — at (1110, 301), among
/// the moved labels (their edge 1124) and on the flat overall curve, a single click creates
/// nothing (the curve's clear band, as anywhere on the plot) and a double-click creates the
/// curve's band there; off the curve, at (1110, 200) on the "+5" label's column, a single click
/// creates the background's band ("a single click creates a band"; its press-drag
/// creation is the row's open difference, and not checked here).
#[test]
fn a_press_on_a_gain_label_creates_as_on_the_plot() {
    let l = product(DEFAULT, DisplayRange::Db12);
    // Among the gain labels, 10 px left of their ink column (1110 before A2P-02 moved the column
    // to W − 27).
    let gx = l.db_label_x() as f32 - 10.0;
    assert!(
        l.db_labels()
            .any(|lb| lb.text == "0" && lb.centre_y == 301.0)
    );
    let mut d = Driven::product(EqSnapshot::default());
    let at = At::new(f64::from(gx), 301.0);
    assert_eq!(hit::hit(d.app.state(), &l, at), Target::CompositeCurve);
    d.click_at(gx, 301.0);
    assert!(d.bands().is_empty(), "a single click in the clear band");
    let mut d = Driven::product(EqSnapshot::default());
    d.click_at(gx, 301.0);
    d.press();
    d.release();
    assert_eq!(d.bands(), [create::on_curve_double(&l, at)]);
    d.mock.assert_bracketed();

    let mut d = Driven::product(EqSnapshot::default());
    let off = At::new(f64::from(gx), 200.0);
    assert_eq!(hit::hit(d.app.state(), &l, off), Target::Background);
    d.click_at(gx, 200.0);
    assert_eq!(d.bands(), [create::on_background(&l, off)]);
    assert_eq!(d.bands()[0].shape, Shape::HighShelf, "the edge shelf");
}

/// A press on the readout, 25 rows down at (1170, 64), resets it; the
/// bars' floor of the shorter tracks at 1187 × 712 is −95.44 at Range 90 and −127.25 at Range 120
/// on today's re-spaced map (section item 1).
#[test]
fn the_readout_press_and_the_bars_floor() {
    let mut d = Driven::product(EqSnapshot::default());
    d.mock.push_output_peaks([amp(-6.0), amp(-6.0)]);
    d.app.update(Message::HostChanged);
    let text = |d: &Driven| readout_text(d.app.meter().readout_db().map(Readout::of));
    assert_eq!(text(&d), "-6.0");
    let l = product(DEFAULT, DisplayRange::Db12);
    // The press's column 6 in, row 64 (1170 before A2P-02 moved it to the level side).
    let r = l.meter_readout();
    let (rx, ry) = (r.x + 6.0, 64.0);
    assert!(geometry::over_meter_readout(
        &l,
        At::new(f64::from(rx), f64::from(ry))
    ));
    d.click_at(rx, ry);
    assert_eq!(text(&d), "-INF", "reset");
    assert!(d.bands().is_empty(), "nothing created");
    for (analyzer, floor) in [
        (AnalyzerRange::Db90, -95.44),
        (AnalyzerRange::Db120, -127.25),
    ] {
        let got = crate::meter::floor_db(&l.with_analyzer_range(analyzer));
        assert!((got - floor).abs() < 5e-3, "{analyzer:?}: {got}");
    }
}

/// The default window (A2P-02): 1312 × 668.
const LONG: Size = Size::new(1312.0, 668.0);

/// Band 1.
const B1: BandId = BandId::new(0).expect("band 1");

/// The shapes a click at `(x, y)` creates on an empty product in a `size` window.
fn click_shapes(size: Size, x: f32, y: f32) -> Vec<Shape> {
    let mut d = Driven::product_at(EqSnapshot::default(), size);
    d.click_at(x, y);
    d.bands().iter().map(|b| b.shape).collect()
}

/// Re-states `the_meter_strip_creates_nothing` (A2P-02: the meter takes no press
/// and blocks none). At 1312 × 668 clicks at x 4, 14 and 24 (under the groove) create a Low Shelf
/// and at x 1290 and 1300 (under the old meter's columns) a High Shelf; at 1187 × 712 clicks at
/// x 1162, 1170 and 1182 (the old strip) create a High Shelf and at x 4, 14, 24 a Low Shelf
/// (the edge shelves). The rows are 1187 × 712's 250 and 450 re-stated through the layout,
/// 51 px above and 149 px below the 0 dB row (301 there; 228 and 428 at 1312 × 668): the slice's
/// row 250 lies 29 px above 1312 × 668's 0 dB row 279, inside the clear band
/// (`PREVIEW_CLEAR_PX` 31.86), where a background click creates nothing anywhere on the plot.
/// With a Bell at 12 Hz, 0 dB (centre (44.6, 279)) the
/// pointer over the groove is the plot's: on the summed curve at (14, 279) the hit order gives
/// the composite curve (a curve ghost, no band: the flat 0 dB curve is no band's), off it at
/// (14, 330) — 51 px below the curve, outside the clear band (`PREVIEW_CLEAR_PX` 31.86) — the
/// background (a creation preview), each as at x 30 beside the meter; with the
/// Bell at +6 dB, (14, 270) lies in its area and hovers it (its box shows). A drag up
/// from the flat curve at x 14 creates a band, as `dd_101b_…`'s from x 8.
#[test]
fn the_meter_takes_no_press() {
    let range = EqSnapshot::default().display_range;
    let rows = |size: Size| {
        let zero = product(size, range).y_of_db(0.0) as f32;
        [zero - 51.0, zero + 149.0]
    };
    assert_eq!(rows(DEFAULT), [250.0, 450.0], "1187 × 712's rows");
    assert_eq!(rows(LONG), [228.0, 428.0], "re-stated at 1312 × 668");
    for (long_y, y) in rows(LONG).into_iter().zip(rows(DEFAULT)) {
        for x in [4.0, 14.0, 24.0] {
            let got = click_shapes(LONG, x, long_y);
            assert_eq!(got, [Shape::LowShelf], "1312 × 668 ({x}, {long_y})");
            let got = click_shapes(DEFAULT, x, y);
            assert_eq!(got, [Shape::LowShelf], "1187 × 712 ({x}, {y})");
        }
        for x in [1290.0, 1300.0] {
            let got = click_shapes(LONG, x, long_y);
            assert_eq!(got, [Shape::HighShelf], "1312 × 668 ({x}, {long_y})");
        }
        for x in [1162.0, 1170.0, 1182.0] {
            let got = click_shapes(DEFAULT, x, y);
            assert_eq!(got, [Shape::HighShelf], "1187 × 712 ({x}, {y})");
        }
    }
    // The hover over the groove (x 14) is the plot's, as at x 30.
    let twelve = |gain_db: f64| BandParams {
        freq_hz: 12.0,
        ..bell(gain_db)
    };
    let l = product(LONG, EqSnapshot::default().display_range);
    near(l.x_of_freq(12.0), 44.6, 0.05, "12 Hz at x 44.6");
    near(l.y_of_db(0.0), 279.0, 1e-9, "0 dB on row 279");
    let hovered = |gain_db: f64, x: f32, y: f32| {
        let mut d = Driven::product_at(with_bands(&[twelve(gain_db)]), LONG);
        d.move_to(x, y);
        let target = hit::hit(d.app.state(), &l, At::new(f64::from(x), f64::from(y)));
        (target, d.app.state().hover)
    };
    for x in [14.0, 30.0] {
        let (target, hover) = hovered(0.0, x, 279.0);
        assert_eq!(target, Target::CompositeCurve, "on the curve at ({x}, 279)");
        let hover = hover.expect("the curve's ghost");
        assert_eq!(hover.band, None, "({x}, 279): the flat curve is no band's");
        assert!(matches!(
            hover.preview,
            Some(crate::model::state::Preview::Curve { .. })
        ));
        let off = l.y_of_db(0.0) as f32 + 51.0;
        let (target, hover) = hovered(0.0, x, off);
        assert_eq!(target, Target::Background, "off the curve at ({x}, {off})");
        let hover = hover.expect("the creation preview");
        assert_eq!(hover.band, None);
        assert!(matches!(
            hover.preview,
            Some(crate::model::state::Preview::Background { .. })
        ));
        let (target, hover) = hovered(6.0, x, 270.0);
        assert_eq!(target, Target::Area(B1), "in B1's area at ({x}, 270)");
        let band = hover.and_then(|h| h.band);
        assert_eq!(band, Some(B1), "({x}, 270) hovers B1: its box shows");
    }
    // A drag up from the flat curve under the groove creates a band.
    let mut d = Driven::product_at(EqSnapshot::default(), LONG);
    d.move_to(14.0, 279.0);
    d.press();
    assert!(d.bands().is_empty(), "the press creates nothing");
    d.move_to(14.0, 249.0);
    d.move_to(14.0, 219.0);
    d.release();
    d.mock.assert_bracketed();
    assert_eq!(d.bands().len(), 1, "the drag from (14, 279) creates a band");
}

/// A2P-02: a Bell at 10 Hz, +12.6 dB at range 12 stands at
/// (16.09, 69.0) at 1312 × 668, over the readout's block. A press at (16, 69) takes the dot; at
/// (26, 64) — 11.10 px from the centre, outside the dot's grab reach (10.76), inside the
/// readout's 18 × 7 press — the readout; at (5, 59), inside the drawn block but outside the
/// press and the dot's reach, nothing of the readout.
#[test]
fn dot_wins_under_the_readout() {
    let ten = BandParams {
        freq_hz: 10.0,
        ..bell(12.6)
    };
    let mut snapshot = with_bands(&[ten]);
    snapshot.display_range = DisplayRange::Db12;
    let d = Driven::product_at(snapshot, LONG);
    let l = product(LONG, DisplayRange::Db12);
    near(l.x_of_freq(10.0), 16.09, 0.005, "10 Hz at x 16.09");
    near(l.y_of_db(12.6), 69.0, 1e-9, "+12.6 dB on row 69");
    let target = |x: f64, y: f64| hit::hit(d.app.state(), &l, At::new(x, y));
    assert_eq!(target(16.0, 69.0), Target::Node(B1));
    near(
        (16.09f64 - 26.0).hypot(69.0 - 64.0),
        11.10,
        0.005,
        "(26, 64)'s distance",
    );
    assert_eq!(target(26.0, 64.0), Target::MeterReadout);
    let corner = target(5.0, 59.0);
    assert!(
        !matches!(corner, Target::MeterReadout | Target::Control),
        "(5, 59) is the plot's: {corner:?}"
    );
    assert!(!geometry::over_control(&l, At::new(5.0, 59.0)));
}

/// A2P-02: the editor's default window is 1312 × 668; the reference window
/// 1187 × 712 stays a size the window takes.
#[test]
fn default_window_is_1312_by_668() {
    let d = crate::window::DEFAULT_UI_SIZE;
    assert_eq!((d.width, d.height), (1312.0, 668.0));
    assert_eq!(crate::window::PRODUCT_WINDOW, (1312.0, 668.0));
    assert_eq!(crate::window::WindowState::default().size(), d);
    let at_reference = crate::window::WindowState::default().resized(crate::window::UiSize {
        width: 1187.0,
        height: 712.0,
    });
    let s = at_reference.size();
    assert_eq!((s.width, s.height), (1187.0, 712.0));
}

/// A2P-02: the band controls' left clamp is x 64 — a 10 Hz band's block starts at
/// x 64 at 1312 × 668 and 920 × 384; a 1 kHz band's at round(736.33 − 220.5) = 516 at 1312.
#[test]
fn band_controls_left_clamp_64() {
    use crate::panel::placement::{border_columns, centre_x_in};
    let left = |size: Size, hz: f64| {
        let l = product(size, DisplayRange::Db12);
        let c = centre_x_in(l.x_of_freq(hz), size.width, Regions::PRODUCT.panel_x_clamps);
        border_columns(c).0
    };
    assert_eq!(left(LONG, 10.0), 64.0);
    assert_eq!(left(SMALLEST, 10.0), 64.0);
    near(
        product(LONG, DisplayRange::Db12).x_of_freq(1000.0),
        736.33,
        0.005,
        "1 kHz",
    );
    assert_eq!(left(LONG, 1000.0), 516.0);
}

/// A2P-02: the range list at 1312 × 668 lies at 1218 … 1304 × 82 … 178 (86 × 96), its
/// right edge on the button's (1259 … 1304).
#[test]
fn range_list_place() {
    let place = crate::menus::range::Place::new(LONG, &Regions::PRODUCT);
    assert_eq!(place.outer, rect(1218.0, 82.0, 86.0, 96.0));
    assert_eq!(place.button, rect(1259.0, 69.0, 45.0, 20.0));
}

// ---- Part a2 — the bar's places, its capture, the corners ------------------------------------

/// The product's bar item showing `content`.
pub(crate) fn product_item(content: Content) -> &'static Item {
    let item = ITEMS.iter().find(|i| i.content == content);
    item.unwrap_or_else(|| panic!("no product item shows {content:?}"))
}

/// An inclusive box (first and last column, first and last row) as a rectangle.
pub(crate) fn cols_rows((x0, x1): (f32, f32), (y0, y1): (f32, f32)) -> Rectangle {
    rect(x0, y0, x1 - x0 + 1.0, y1 - y0 + 1.0)
}

/// Whether the product's bars capture a press at `(x, y)` in `size`.
fn captured(size: Size, (x, y): (f32, f32)) -> bool {
    captures(&Regions::PRODUCT, size, iced::Point::new(x, y))
}

/// Whether a corner zone of the product holds `(x, y)` in `size`.
fn in_a_corner(size: Size, (x, y): (f32, f32)) -> bool {
    let at = iced::Point::new(x, y);
    Regions::PRODUCT.corners.iter().any(|c| c.holds(size, at))
}

/// The sizes the slice checks the bar at: the smallest, the name's last
/// narrow width, the default and a larger one.
const SIZES: [Size; 4] = [
    SMALLEST,
    Size::new(1015.0, 712.0),
    DEFAULT,
    Size::new(1400.0, 800.0),
];

/// The verified gesture points a2 could cover, on the product at 1187 × 712 (the slice's
/// "Function that must not change" and "Scenes", each the reference's point 25 rows down): the
/// node the click reach and the ghost were measured on (819.13, 215), its ghost (819, 217), the
/// pointer that measured it (819, 224) and its click reach rows 228 … 242; the presses at
/// x 1158, 1162, 1182, 1186 on rows 275 and 475; the strip's zoom and reset at (664, 703) and
/// (664, 705); the single click (487, 653); the creations at (664, 302) and (1117, 302);
/// the lasso's corners (592, 115), (859, 377); the selected bell (664, 250); the range button's
/// wheel (1119, 79); the label press (1110, 301); the readout press (1170, 64); the
/// far-left hover preview (30, 301).
const VERIFIED: [(f32, f32); 25] = [
    (819.13, 215.0),
    (819.0, 217.0),
    (819.0, 224.0),
    (819.0, 228.0),
    (819.0, 242.0),
    (1158.0, 275.0),
    (1158.0, 475.0),
    (1162.0, 275.0),
    (1162.0, 475.0),
    (1182.0, 275.0),
    (1182.0, 475.0),
    (1186.0, 275.0),
    (1186.0, 475.0),
    (664.0, 703.0),
    (664.0, 705.0),
    (487.0, 653.0),
    (664.0, 302.0),
    (1117.0, 302.0),
    (592.0, 115.0),
    (859.0, 377.0),
    (664.0, 250.0),
    (1119.0, 79.0),
    (1110.0, 301.0),
    (1170.0, 64.0),
    (30.0, 301.0),
];

/// Nothing a2 places that takes presses — the strip and its items, the
/// grip's corner (the only one) — covers a verified point ([`VERIFIED`]), and no
/// plot pixel at any of [`SIZES`] is the bars' but the grip's mark (inert, inside its corner): the
/// strip ends on row 24.
#[test]
fn nothing_placed_covers_a_verified_point() {
    for p in VERIFIED {
        assert!(!captured(DEFAULT, p), "the bars take {p:?}");
        assert!(!in_a_corner(DEFAULT, p), "a corner takes {p:?}");
    }
    for size in SIZES {
        let (w, h) = (size.width, size.height);
        let grip_mark = product_item(Content::Icon(Icon::Resize)).hit_rect(size);
        for y in 25..h as u32 {
            for x in 0..w as u32 {
                let p = (x as f32 + 0.5, y as f32 + 0.5);
                let mark = grip_mark.contains(iced::Point::new(p.0, p.1));
                assert_eq!(captured(size, p), mark, "{size:?}: {p:?}");
            }
        }
    }
}

/// The regions at 1187 × 712: R1 the bar 0, 0, 1187, 25 (every press on rows 0 … 24 the bars', row
/// 25 not, between items); R2 the plot 0, 25, 1187, 687; R4 the strip zone 0, 698, 1187, 14; R5 the
/// grip 1166, 690, 21, 22 (R3 is a1's right column; R6, R7 the band controls'). R8, the light / dark corner
/// 0, 690, 16, 22, is retired: (8, 700) and (0, 711) lie in R4 and in no corner.
#[test]
fn layout_regions() {
    for x in [0.0, 100.5, 610.0, 800.0, 1186.5] {
        assert!(
            captured(DEFAULT, (x, 0.0)) && captured(DEFAULT, (x, 24.9)),
            "x {x}"
        );
        assert!(!captured(DEFAULT, (x, 25.0)), "x {x}: row 25 is the plot's");
    }
    let l = product(DEFAULT, DisplayRange::Db12);
    assert_eq!(l.plot(), rect(0.0, 25.0, 1187.0, 687.0));
    // R4: the strip zone, rows 698 … 711 (H − 14 … H) — its labels' 10 rows from 698,
    // the scale's press rows under them, the plot's last row inert.
    assert_eq!(l.label_strip().y, 698.0);
    let eq = EqState::default();
    for y in [698.5, 703.0, 707.5, 710.5] {
        let target = hit::press_target(&eq, &l, At::new(664.0, y), 1);
        assert_eq!(target, Target::FreqScale, "row {y}");
    }
    let zones: Vec<Rectangle> = (Regions::PRODUCT.corners.iter())
        .map(|c| c.rect(DEFAULT))
        .collect();
    assert_eq!(zones, [rect(1166.0, 690.0, 21.0, 22.0)]);
    assert_eq!(
        Regions::PRODUCT
            .corners
            .iter()
            .map(|c| c.at)
            .collect::<Vec<_>>(),
        [WindowCorner::BottomRight]
    );
    // The former R8's points are R4's and no corner's.
    let r4 = rect(0.0, 698.0, 1187.0, 14.0);
    for p in [(8.0, 700.0), (0.0, 711.0)] {
        assert!(r4.contains(iced::Point::new(p.0, p.1)), "{p:?} in R4");
        assert!(!in_a_corner(DEFAULT, p), "{p:?} in no corner");
    }
    let target = hit::press_target(&eq, &l, At::new(8.0, 700.0), 1);
    assert_eq!(
        target,
        Target::FreqScale,
        "(8, 700): the strip's, as at x 664"
    );
}

/// The bar's blocks at 1187 × 712 (table B1): mark 8, 3, 81, 20 · the light / dark button 96, 3,
/// 24, 19 · undo 128, 3, 24, 19 · redo 156 ·
/// ‹ 372, 3, 22, 19 · name 394, 3, 180, 19 · › 574 · `Save` 602, 3, 42, 19 · A/B 658, 3, 46, 19 ·
/// copy 708, 3, 42, 19 · analyzer 860, 3, 88, 19 · output 954, 3, 146, 19 (both readouts) · bypass
/// 1106, 3, 44, 19 · `?` 1157, 3, 26, 19; the grip's mark 1170 … 1180 × 695 … 705.
#[test]
fn bar_items_blocks() {
    let blocks = [
        (Content::Logo, rect(8.0, 3.0, 81.0, 20.0)),
        (Content::Icon(Icon::LightDark), rect(96.0, 3.0, 24.0, 19.0)),
        (Content::Icon(Icon::Undo), rect(128.0, 3.0, 24.0, 19.0)),
        (Content::Icon(Icon::Redo), rect(156.0, 3.0, 24.0, 19.0)),
        (Content::Icon(Icon::Previous), rect(372.0, 3.0, 22.0, 19.0)),
        (Content::PresetName, rect(394.0, 3.0, 180.0, 19.0)),
        (Content::Icon(Icon::Next), rect(574.0, 3.0, 22.0, 19.0)),
        (Content::Text("Save"), rect(602.0, 3.0, 42.0, 19.0)),
        (Content::AB, rect(658.0, 3.0, 46.0, 19.0)),
        (Content::Text("Copy"), rect(708.0, 3.0, 42.0, 19.0)),
        (ANALYZER_VALUE, rect(860.0, 3.0, 88.0, 19.0)),
        (
            Content::Readout(BarReadout::GainScale),
            rect(954.0, 3.0, 146.0, 19.0),
        ),
        (
            Content::Readout(BarReadout::OutputGain),
            rect(954.0, 3.0, 146.0, 19.0),
        ),
        (Content::Icon(Icon::Bypass), rect(1106.0, 3.0, 44.0, 19.0)),
        (HELP, rect(1157.0, 3.0, 26.0, 19.0)),
        (Content::Icon(Icon::Resize), rect(1170.0, 695.0, 11.0, 11.0)),
    ];
    let got: Vec<(Content, Rectangle)> = ITEMS
        .iter()
        .map(|i| (i.content, i.block_rect(DEFAULT)))
        .collect();
    assert_eq!(got, blocks);
}

/// `Save`'s block, 42 × 19 on rows 3 … 21 at g + 50 + n of [`preset_group`]: 602 … 643 at
/// 1187 (g 372, n 180), 696 … 737 at the default window 1312 × 668 (g 466, n 180), 430 … 471 at
/// 1015 (g 200, n 180), 335 … 376 at 920 (g 200, n 85) — 6 px right of ›'s slot, clear of A/B
/// (6 px of ground between ›'s slot and `Save`, 14 between `Save` and A/B at every width). Its
/// press area is its block; it is the [`BarButton::Save`] button, never dim.
#[test]
fn the_save_buttons_block() {
    let long = Size::new(1312.0, 668.0);
    assert_eq!(
        (long.width, long.height),
        crate::window::PRODUCT_WINDOW,
        "the default window"
    );
    assert_eq!(preset_group(long), (180.0, 466.0));
    let save = product_item(Content::Text("Save"));
    for (size, cols) in [
        (DEFAULT, (602.0, 643.0)),
        (long, (696.0, 737.0)),
        (Size::new(1015.0, 712.0), (430.0, 471.0)),
        (SMALLEST, (335.0, 376.0)),
    ] {
        let block = save.block_rect(size);
        assert_eq!(block, cols_rows(cols, (3.0, 21.0)), "{size:?}");
        assert_eq!(
            save.hit_rect(size),
            block,
            "{size:?}: the press area is the block"
        );
        let next = product_item(Content::Icon(Icon::Next)).block_rect(size);
        let ab = product_item(Content::AB).block_rect(size);
        assert_eq!(block.x - (next.x + next.width), 6.0, "{size:?}: from ›");
        assert_eq!(ab.x - (block.x + block.width), 14.0, "{size:?}: to A/B");
        let mid = iced::Point::new(block.center_x(), block.center_y());
        assert_eq!(
            button_at(&Regions::PRODUCT, size, mid),
            Some(BarButton::Save),
            "{size:?}"
        );
    }
    assert_eq!(save.press, Press::Block);
    assert_eq!(save.tone, Lit::Always(Tone::Normal), "never dim");
    assert!(BarButton::Save.enabled(&crate::bar::BarState::default()));
}

/// n = min(180, max(85, W − 835)), g = floor(W / 2 − 189.5 + (180 − n) / 2) clamped to
/// 200 … W − 437 − (198 + n): (180, 372) at 1187, (180, 200) at 1015, (85, 200) at 920. At 920: ‹
/// 200 … 221, the name's block 222 … 306 with its press box 229 – 299, › 307 … 328, A/B 391 … 436,
/// copy 441 … 482 (the group ends at 483, the room's left edge); `preset_name_span` 217 … 312; at
/// 1187 389 … 578.
#[test]
fn preset_group_at_1187_1015_920() {
    assert_eq!(preset_group(DEFAULT), (180.0, 372.0));
    assert_eq!(preset_group(Size::new(1015.0, 712.0)), (180.0, 200.0));
    assert_eq!(preset_group(SMALLEST), (85.0, 200.0));
    assert_eq!(
        preset_group(Size::new(1251.0, 712.0)).1,
        436.0,
        "centred from 1251"
    );
    let at = |content| product_item(content).block_rect(SMALLEST);
    assert_eq!(
        at(Content::Icon(Icon::Previous)),
        cols_rows((200.0, 221.0), (3.0, 21.0))
    );
    assert_eq!(
        at(Content::PresetName),
        cols_rows((222.0, 306.0), (3.0, 21.0))
    );
    assert_eq!(
        at(Content::Icon(Icon::Next)),
        cols_rows((307.0, 328.0), (3.0, 21.0))
    );
    assert_eq!(at(Content::AB), cols_rows((391.0, 436.0), (3.0, 21.0)));
    assert_eq!(
        at(Content::Text("Copy")),
        cols_rows((441.0, 482.0), (3.0, 21.0))
    );
    let name = product_item(Content::PresetName).rect(SMALLEST);
    assert_eq!(name, cols_rows((229.0, 299.0), (7.0, 17.0)));
    assert_eq!(
        preset_name_span(&Regions::PRODUCT, SMALLEST),
        (217.0, 312.0)
    );
    assert_eq!(preset_name_span(&Regions::PRODUCT, DEFAULT), (389.0, 578.0));
}

/// The right group pinned right, each block one width at every size —
/// analyzer 860 … 948, output 954 … 1100, bypass 1106 … 1150, `?` 1157 … 1183 at 1187, moved by
/// W − 1187; the two readouts aligned as the readout rule aligns them (revision 2, K6): `100%` ending on
/// x 993 (W − 194), the output gain from x 999 (W − 188), 6 px apart at any value (`100%` and
/// `-48.0 dB` included, whose drawn widths would overlap centred).
#[test]
fn right_group_fixed() {
    for size in SIZES {
        let dx = size.width - 1187.0;
        let edges = |content| {
            let b = product_item(content).block_rect(size);
            (b.x - dx, b.x + b.width - dx)
        };
        assert_eq!(edges(ANALYZER_VALUE), (860.0, 948.0), "{size:?}");
        assert_eq!(
            edges(Content::Readout(BarReadout::OutputGain)),
            (954.0, 1100.0)
        );
        assert_eq!(edges(Content::Icon(Icon::Bypass)), (1106.0, 1150.0));
        assert_eq!(edges(HELP), (1157.0, 1183.0));
        let scale = product_item(Content::Readout(BarReadout::GainScale)).rect(size);
        let gain = product_item(Content::Readout(BarReadout::OutputGain)).rect(size);
        assert_eq!(
            scale.x + scale.width,
            size.width - 194.0,
            "100%'s right edge"
        );
        assert_eq!(gain.x, size.width - 188.0, "the gain's left edge");
    }
    // The two texts drawn aligned: centred, `100%` and `-48.0 dB` would overlap by 2.8 px.
    let measure = |s: &str| {
        crate::bar::draw::advance(s, crate::bar::draw::TEXT_FACE, crate::bar::draw::TEXT_PX)
    };
    let (w_scale, w_gain) = (measure("100%"), measure("-48.0 dB"));
    let scale = product_item(Content::Readout(BarReadout::GainScale)).rect(DEFAULT);
    let gain = product_item(Content::Readout(BarReadout::OutputGain)).rect(DEFAULT);
    let centred_gap = (gain.center_x() - w_gain / 2.0) - (scale.center_x() + w_scale / 2.0);
    println!("centred the two would be {centred_gap:.2} px apart; aligned 6");
    assert!(centred_gap < 0.0, "the case the alignment is for");
    assert_eq!(gain.x - (scale.x + scale.width), 6.0);
}

/// No bottom strip and nothing in the room — the product's table has none of the reference items
/// B1 has no row for (the chevron, the instance dot, the analyzer label, the character icon; the
/// two lower-strip texts are checked in the private tree) and no logo tab press (its mark takes none of its own);
/// no bottom band ([`bar_top`] is the window's bottom edge); no item's block or press box in the
/// room x W − 437 … W − 327 (750 … 860 at 1187; 483 … 593 at 920; `Save` lies at 602 … 643 at
/// 1187, outside it); only the grip's mark below the strip.
#[test]
fn no_bottom_bar_no_room_items() {
    let gone = [
        Content::Icon(Icon::Chevron),
        Content::Icon(Icon::Dot),
        ANALYZER_LABEL,
        Content::Icon(Icon::Character),
    ];
    for content in gone {
        assert!(ITEMS.iter().all(|i| i.content != content), "{content:?}");
    }
    assert_eq!(product_item(Content::Logo).press, Press::None);
    for size in SIZES {
        assert_eq!(bar_top(&Regions::PRODUCT, size), size.height, "{size:?}");
        let room = (size.width - 437.0, size.width - 327.0);
        for item in &ITEMS {
            for r in [item.block_rect(size), item.hit_rect(size)] {
                let clear = r.x + r.width <= room.0 || r.x >= room.1;
                assert!(
                    clear,
                    "{size:?}: {:?} {r:?} in the room {room:?}",
                    item.content
                );
                let below = item.content == Content::Icon(Icon::Resize);
                assert_eq!(r.y >= 25.0, below, "{size:?}: {:?}", item.content);
            }
        }
    }
}

/// The grip's corner is display-side — the bars capture none of its presses but the
/// mark's (so every floating layer above the display takes its presses first); the display's own
/// press test makes a press there a control's, while its hover and wheel test (`hit`) keeps the
/// display's targets. (The hover box's case over columns 10 … 15 of the light / dark corner is
/// retired with that corner: the box never reaches the grip, its last column W − 61.)
#[test]
fn the_grip_under_floating_layers() {
    let l = product(DEFAULT, DisplayRange::Db12);
    let eq = EqState::default();
    for p in [(1166.5, 690.5), (1186.5, 711.5), (1176.5, 700.5)] {
        assert!(in_a_corner(DEFAULT, p), "{p:?}");
        let mark = product_item(Content::Icon(Icon::Resize)).hit_rect(DEFAULT);
        let on_mark = mark.contains(iced::Point::new(p.0, p.1));
        assert_eq!(
            captured(DEFAULT, p),
            on_mark,
            "{p:?}: the bars take only the mark"
        );
        let at = At::new(f64::from(p.0), f64::from(p.1));
        assert_eq!(hit::press_target(&eq, &l, at, 1), Target::Control, "{p:?}");
    }
    // In the grip beside its mark, the hover's target is the strip's, as one column left of it.
    for x in [1185.5, 1165.5] {
        let target = hit::hit(&eq, &l, At::new(x, 709.5));
        assert_eq!(target, Target::FreqScale, "x {x}: the hover's, the strip's");
    }
}

/// From the smallest window, 920 × 384, up — the strip is rows 0 … 24 at every
/// width, the plot 0, 25, W, H − 25, the grip on the window's bottom-right corner (21 × 22; no
/// corner on the left), the left items fixed, the right group moved by W − 1187, the
/// preset group by its own rule; the room x W − 437 … W − 327 between the group and the analyzer at
/// every width.
#[test]
fn regions_at_920_1015_1187_1400() {
    for size in SIZES {
        let (w, h) = (size.width, size.height);
        let l = product(size, DisplayRange::Db12);
        assert_eq!(l.plot(), rect(0.0, 25.0, w, h - 25.0), "{size:?}");
        for x in [0.5, w / 2.0, w - 0.5] {
            assert!(
                captured(size, (x, 24.5)) && !captured(size, (x, 25.5)),
                "{size:?}"
            );
        }
        let zones: Vec<Rectangle> = (Regions::PRODUCT.corners.iter())
            .map(|c| c.rect(size))
            .collect();
        assert_eq!(zones, [rect(w - 21.0, h - 22.0, 21.0, 22.0)], "{size:?}");
        let block = |content| product_item(content).block_rect(size);
        assert_eq!(block(Content::Icon(Icon::Undo)).x, 128.0, "{size:?}");
        assert_eq!(block(HELP).x, w - 30.0, "{size:?}");
        assert_eq!(
            block(Content::Icon(Icon::Resize)),
            rect(w - 17.0, h - 17.0, 11.0, 11.0)
        );
        let (_, g) = preset_group(size);
        assert_eq!(block(Content::Icon(Icon::Previous)).x, g, "{size:?}");
        let copy = block(Content::Text("Copy"));
        assert!(
            copy.x + copy.width <= w - 437.0,
            "{size:?}: the group ends at the room"
        );
        assert_eq!(
            block(ANALYZER_VALUE).x,
            w - 327.0,
            "{size:?}: the room ends at the analyzer"
        );
    }
}

/// The grip's corner takes every press — through the app, a press dragged 100 px up at
/// (1185, 703), in the grip beside its mark, zooms nothing (at (664, 703) and at x 16.5, on the
/// strip, the same drag zooms), a double-click at (1185, 705) in a zoomed view returns no full
/// view, and presses and double-clicks in it create, select and record nothing. Through the app
/// these presses are the bar's: it captures every left and right press in the grip's zone
/// (`window_size::on_grip`, the whole 21 × 22 zone) before the display sees it, and a left press
/// there opens the window size list — asserted after the drag. So this test pins the outcome, not
/// the display's own gate: `press_target`'s is pinned, computed, by
/// `the_grip_under_floating_layers`, and `as_selected`'s and the right press's by
/// `light_dark_product_tests::a_dot_in_the_grip_does_not_take_the_press`. The light / dark
/// corner's points ((8, 703), (8, 705), (8, 700), (2, 690.5)) left this test with the opposite
/// expectation: `light_dark_product_tests`' `dd_101b_the_bottom_left_is_the_strips` and
/// `dd_101b_the_bottom_left_is_the_plots`.
#[test]
fn the_grip_takes_every_press() {
    let zoomed = |x: f32| {
        let mut d = Driven::product(EqSnapshot::default());
        d.move_to(x, 703.0);
        d.press();
        d.move_to(x, 603.0);
        d.release();
        let menu = d.app.context_menu().current().map(|o| o.target);
        let size_list = matches!(menu, Some(MenuTarget::WindowSize(_)));
        (d.app.state().view != FreqView::full(), size_list)
    };
    assert_eq!(zoomed(664.0), (true, false), "the strip zooms");
    assert_eq!(zoomed(16.5), (true, false), "the strip's first column");
    assert_eq!(
        zoomed(1185.0),
        (false, true),
        "the grip does not zoom: the bar's press opens the size list"
    );
    // Zoomed by the strip, a double-click in the grip returns no full view.
    let mut d = Driven::product(EqSnapshot::default());
    d.move_to(664.0, 703.0);
    d.press();
    d.move_to(664.0, 603.0);
    d.release();
    let view = d.app.state().view;
    assert_ne!(view, FreqView::full(), "zoomed");
    for _ in 0..2 {
        d.click_at(1185.0, 705.0);
    }
    assert_eq!(d.app.state().view, view, "no reset in the grip");
    // Presses and double-clicks in the grip create, select and record nothing — here with a dot
    // outside it; a dot drawn in the grip (a zoomed view whose top lies below the band) is
    // `light_dark_product_tests::a_dot_in_the_grip_does_not_take_the_press`.
    let mut d = Driven::product(with_bands(&[bell(0.0)]));
    for (x, y) in [(1176.0, 700.0), (1186.0, 711.0), (1185.0, 690.5)] {
        d.click_at(x, y);
        d.click_at(x, y);
        assert!(
            d.app.state().selection.is_empty(),
            "({x}, {y}) selects nothing"
        );
        assert_eq!(d.bands().len(), 1, "({x}, {y}) creates nothing");
    }
    assert!(d.mock.calls().is_empty(), "no host call");
    assert!(d.app.state().undo.past.is_empty(), "nothing recorded");
}

/// With digital silence the spectrum settles on the row 25 px below the
/// plot's bottom edge, out of sight — (a) row 737 reading −103.7 dB at 1187 × 712, (b) row 409
/// reading −122.2 dB at 920 × 384, both at Range 90 (the map: 0 dB on y 79, (H − 141) / 90
/// px per dB; −90 dB on H − 62).
#[test]
fn silent_settles_below_the_plot() {
    for (size, row, db, minus_90) in [
        (DEFAULT, 737.0, -103.713, 650.0),
        (SMALLEST, 409.0, -122.222, 322.0),
    ] {
        let l = product(size, DisplayRange::Db12).with_analyzer_range(AnalyzerRange::Db90);
        assert_eq!(l.analyzer_canvas_bottom(), row, "{size:?}");
        near(l.analyzer_bottom_db(), db, 0.05, "the floor's dB");
        near(
            l.y_of_analyzer_db(-90.0),
            minus_90,
            1e-9,
            "−90 dB at H − 62",
        );
        near(
            l.y_of_analyzer_db(0.0),
            79.0,
            1e-9,
            "0 dB on the +range row",
        );
    }
}

/// `app`'s frame at `size` (RGBA, tiny-skia, as shipped): one `UserInterface` pass with a redraw.
fn frame_at(app: &SauceApp, size: Size) -> Vec<u8> {
    use iced::advanced::renderer::Style;
    use iced::theme::Base;
    let mut renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
        crate::theme::FONT,
        Pixels(16.0),
        Some("tiny-skia"),
    ))
    .expect("headless tiny-skia renderer");
    let mut ui = UserInterface::build(app.view(), size, Cache::default(), &mut renderer);
    let cursor = mouse::Cursor::Unavailable;
    let redraw = [Event::Window(iced::window::Event::RedrawRequested(
        std::time::Instant::now(),
    ))];
    let mut messages = Vec::new();
    let r = &mut renderer;
    let _ = ui.update(&redraw, cursor, r, &mut clipboard::Null, &mut messages);
    let theme = iced::Theme::Dark;
    let text_color = theme.base().text_color;
    ui.draw(&mut renderer, &theme, &Style { text_color }, cursor);
    let px = Size::new(size.width as u32, size.height as u32);
    renderer.screenshot(px, 1.0, theme.base().background_color)
}

/// `len` samples of a 1 kHz sine at `db` dBFS peak, 48 kHz, faded in over the first half (an
/// abrupt onset would be a broadband click the first frame max-holds).
fn tone_1k_48k(db: f64, len: usize) -> Vec<f32> {
    use std::f64::consts::{PI, TAU};
    let amplitude = 10f64.powf(db / 20.0);
    let ramp = (len / 2) as f64;
    (0..len)
        .map(|i| {
            let i = i as f64;
            let env = if i < ramp {
                0.5 - 0.5 * (PI * i / ramp).cos()
            } else {
                1.0
            };
            (env * amplitude * (TAU * 1000.0 * i / 48_000.0).sin()) as f32
        })
        .collect()
}

/// The silent spectrum (c) (revision 5 §2) at 1187 × 712: no band, the analyzer on at Range 90: a −20 dBFS
/// 1 kHz tone draws the spectrum in the plot (control: the plot's rectangle differs from the frame
/// with the spectrum left out — the same app without analyzer sources, its labels drawn); then
/// digital silence until the analyzer is at rest (the frame loop idle) — 0 pixels of the plot's
/// rectangle (0, 25, 1187, 687) differ from that frame. A product render, not hashed. The 920 × 384
/// case (0, 25, 920, 359) is held: there the silent spectrum settles at −104 dB on the drawn scale,
/// inside the plot, and the loop does not idle (revision 5 §6, F21: the function track's; the a2
/// rev 1 report).
#[test]
fn silent_spectrum_leaves_no_pixel_in_the_plot() {
    use crate::analyzer_view::SharedSource;
    use std::time::{Duration, Instant};
    let (size, plot) = (DEFAULT, rect(0.0, 25.0, 1187.0, 687.0));
    let mut snapshot = EqSnapshot::default();
    snapshot.analyzer.range = AnalyzerRange::Db90;
    snapshot.analyzer.resolution = crate::backend::AnalyzerResolution::Medium;
    let mock = MockBackend::new(snapshot);
    let mut without = SauceApp::new(Arc::new(mock.clone()));
    without.update(Message::Resized(size));
    let range = without.state().snapshot.display_range;
    let layout = Layout::new(size, &Regions::PRODUCT, range, FreqView::full());
    assert_eq!(layout.plot(), plot, "{size:?}: the plot");
    let (pre, post) = (SharedSource::new(), SharedSource::new());
    let mut app = SauceApp::new(Arc::new(mock.clone())).with_analyzer_sources(
        Box::new(pre.clone()),
        Box::new(post.clone()),
        48_000.0,
    );
    app.update(Message::Resized(size));
    let left_out = frame_at(&without, size);
    let (x0, y0) = (plot.x as u32, plot.y as u32);
    let (x1, y1) = (x0 + plot.width as u32, y0 + plot.height as u32);
    let differ = |a: &[u8], b: &[u8]| {
        let w = size.width as u32;
        (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| ((y * w + x) * 4) as usize))
            .filter(|&i| a[i..i + 3] != b[i..i + 3])
            .count()
    };
    for source in [&pre, &post] {
        source.push(&tone_1k_48k(-20.0, 4096));
    }
    app.update(Message::HostChanged);
    let t0 = Instant::now();
    app.update(Message::Tick(t0));
    let tone = differ(&frame_at(&app, size), &left_out);
    assert!(
        tone > 40,
        "{size:?}: the tone draws the spectrum: {tone} px"
    );
    app.update(Message::Tick(t0 + Duration::from_secs(8)));
    assert!(!app.animating(), "{size:?}: at rest");
    let rest = differ(&frame_at(&app, size), &left_out);
    assert_eq!(rest, 0, "{size:?}: at rest, {rest} px of the plot differ");
}

// ---- Part a2′ — the bar rows' function checks on the product ---------------------------------

/// The press rect of the product's item showing `content` at 1187 × 712 (table B1).
fn press_rect(content: Content) -> Rectangle {
    product_item(content).hit_rect(DEFAULT)
}

/// The press rect's centre, and its first and last pixel's centres (top-left, bottom-right).
fn press_points(content: Content) -> [(f32, f32); 3] {
    let r = press_rect(content);
    [
        (r.center_x(), r.center_y()),
        (r.x + 0.5, r.y + 0.5),
        (r.x + r.width - 0.5, r.y + r.height - 0.5),
    ]
}

/// A display fixture given at 1187 × 712 (a window point on that plot) on the product's plot.
fn on_plot(p: iced::Point) -> (f32, f32) {
    let p = crate::scenes::on_plot(&Regions::PRODUCT, p);
    (p.x, p.y)
}

/// A click on B1's undo press rect (its block, 128 – 151 × 3 – 21)
/// undoes and one on its redo rect (156 – 179 × 3 – 21) redoes, at the rect's centre and at its first and last
/// pixel; one column left of either rect does neither. The state undone is one wheel notch on
/// the range button (12 → 6 dB, one undo state).
#[test]
fn undo_and_redo_on_b1s_press_rects() {
    use crate::bar::layout::Icon::{Redo, Undo};
    let (undo, redo) = (Content::Icon(Undo), Content::Icon(Redo));
    assert_eq!(press_rect(undo), cols_rows((128.0, 151.0), (3.0, 21.0)));
    assert_eq!(press_rect(redo), cols_rows((156.0, 179.0), (3.0, 21.0)));
    let left_of = |r: Rectangle| (r.x - 0.5, r.center_y());
    for n in 0..3 {
        let mut d = Driven::product(EqSnapshot::default());
        // The button's column 22 in, row 79 (`scenes::RANGE_BUTTON_AT` 25 rows down before
        // A2P-02 moved the button to W − 53).
        let b = product(DEFAULT, DisplayRange::Db12).range_button();
        let (x, y) = (b.x + 22.0, b.y + 10.0);
        d.move_to(x, y);
        d.notch(1.0);
        assert_eq!(d.range(), DisplayRange::Db6, "the state to undo");
        let _ = d.take_published();
        for (point, range) in [
            (left_of(press_rect(undo)), DisplayRange::Db6),
            (press_points(undo)[n], DisplayRange::Db12),
            (left_of(press_rect(redo)), DisplayRange::Db12),
            (press_points(redo)[n], DisplayRange::Db6),
        ] {
            d.click_at(point.0, point.1);
            assert_eq!(d.range(), range, "click at {point:?}");
        }
        let published = d.take_published();
        assert_eq!(published, [Message::Undo, Message::Redo], "point {n}");
        d.mock.assert_bracketed();
    }
}

/// The A/B items and the preset arrows (a2′): a click on each of A/B, Copy, ‹ and › at
/// its B1 press rect publishes that item's action — A/B `SwitchSlot` (A → B), a lit Copy
/// `CopySlot`, ‹ `PreviousPreset`, › `NextPreset` — at the rect's centre and at its first and
/// last pixel.
#[test]
fn the_preset_group_clicks_on_b1s_press_rects() {
    use crate::backend::SlotLetter;
    use crate::bar::layout::Icon::{Next, Previous};
    let copy = Content::Text("Copy");
    for n in 0..3 {
        // Slot A holds a band, B the default: after the switch Copy is lit.
        let mut d = Driven::product(with_bands(&[bell(6.0)]));
        let click = |d: &mut Driven, content: Content| {
            let (x, y) = press_points(content)[n];
            d.click_at(x, y);
            d.take_published()
        };
        assert_eq!(
            click(&mut d, Content::AB),
            [Message::SwitchSlot],
            "A/B, point {n}"
        );
        assert_eq!(d.app.state().ab.active, SlotLetter::B);
        assert_eq!(click(&mut d, copy), [Message::CopySlot], "Copy, point {n}");
        let previous = click(&mut d, Content::Icon(Previous));
        assert_eq!(previous, [Message::PreviousPreset], "‹, point {n}");
        let next = click(&mut d, Content::Icon(Next));
        assert_eq!(next, [Message::NextPreset], "›, point {n}");
        d.mock.assert_bracketed();
    }
}

/// A click on B1's bypass press rect (its block, 1106 – 1149 × 3 – 21)
/// bypasses the EQ, a
/// second click un-bypasses it, at the rect's centre and at its first and last pixel.
#[test]
fn the_bypass_click_on_b1s_press_rect() {
    let bypass = Content::Icon(Icon::Bypass);
    assert_eq!(press_rect(bypass), cols_rows((1106.0, 1149.0), (3.0, 21.0)));
    for (x, y) in press_points(bypass) {
        let mut d = Driven::product(EqSnapshot::default());
        d.click_at(x, y);
        assert!(d.app.state().snapshot.output.bypass, "({x}, {y}): bypassed");
        assert!(d.mock.snapshot().output.bypass, "({x}, {y}): the host's");
        d.click_at(x, y);
        assert!(!d.app.state().snapshot.output.bypass, "({x}, {y}): back");
        d.mock.assert_bracketed();
    }
}

/// A press on B1's output-gain press rect (its part of the output block,
/// 996 – 1099 × 3 – 21) dragged
/// 30 px down and released sets the output gain to −3.0 dB (0.1 dB per px, down quieter,
/// as the bar's own tests pin it); a Ctrl-click there resets it to 0 dB.
#[test]
fn the_output_gain_drag_and_ctrl_reset_on_b1s_press_rect() {
    let gain = Content::Readout(BarReadout::OutputGain);
    assert_eq!(press_rect(gain), cols_rows((996.0, 1099.0), (3.0, 21.0)));
    let (x, y) = press_points(gain)[0];
    let mut d = Driven::product(EqSnapshot::default());
    d.move_to(x, y);
    d.press();
    for dy in [5.0, 15.0, 30.0] {
        d.move_to(x, y + dy);
    }
    d.release();
    let db = d.app.state().snapshot.output.gain_db;
    near(db, -3.0, 1e-9, "the gain after 30 px down");
    near(d.mock.snapshot().output.gain_db, -3.0, 1e-9, "the host's");
    d.modifiers(keyboard::Modifiers::COMMAND);
    d.click_at(x, y);
    d.modifiers(keyboard::Modifiers::empty());
    assert_eq!(
        d.app.state().snapshot.output.gain_db,
        0.0,
        "Ctrl-click resets"
    );
    assert_eq!(d.mock.snapshot().output.gain_db, 0.0);
    d.mock.assert_bracketed();
}

/// On the product's strip — the reference's press row 678
/// (`ZOOM_1K_PRESS`) 25 rows down, y 703 — a press dragged 100 px up zooms ×2; a double-click on
/// the strip at y 705 (the reference's 680) returns the full view; zoomed, a double-click at
/// (8, 705) returns the full view and a press there dragged up zooms — x 0 … 15 are the strip's
/// now (the light / dark corner that took them is gone).
#[test]
fn the_strip_on_the_product() {
    let (x, y) = on_plot(crate::scenes::ZOOM_1K_PRESS);
    let (_, reset_y) = on_plot(iced::Point::new(x, 680.0));
    // The former light / dark corner's centre column: rev-ld's point.
    let left_x = 8.0;
    assert_eq!((x, y, reset_y), (664.0, 703.0, 705.0));
    let mut d = Driven::product(EqSnapshot::default());
    d.move_to(x, y);
    d.press();
    d.move_to(x, y - 50.0);
    d.move_to(x, y - 100.0);
    d.release();
    let view = d.app.state().view;
    near(view.zoom(), 2.0, 1e-9, "100 px up: ×2");
    for _ in 0..2 {
        d.click_at(left_x, reset_y);
    }
    assert!(
        d.app.state().view.is_full(),
        "the double-click at x 8 resets"
    );
    d.move_to(left_x, reset_y);
    d.press();
    d.move_to(left_x, reset_y - 100.0);
    d.release();
    assert!(!d.app.state().view.is_full(), "a drag up at x 8 zooms");
    for _ in 0..2 {
        d.click_at(x, reset_y);
    }
    assert!(d.app.state().view.is_full(), "the double-click resets");
    assert!(d.mock.calls().is_empty(), "no host call");
}

/// A dot on the product's bottom rows (y ≥ 687, under the
/// reference's bottom strip) — a Bell 1 kHz whose node lies on row 700 — is selected by a click on
/// it and takes the wheel there (its Q changes, one notch); a right-click on it opens its menu
/// and selects it.
#[test]
fn a_dot_on_the_bottom_rows_selects_takes_the_wheel_and_its_menu() {
    let l = product(DEFAULT, DisplayRange::Db12);
    let dot = BandParams {
        freq_hz: 1000.0,
        gain_db: l.db_of_y(700.0),
        ..bell(0.0)
    };
    let p = geometry::node_pos(&dot, &l);
    assert!(p.y >= 687.0 && p.y < 711.0, "{p:?}");
    let (x, y) = (p.x as f32, p.y as f32);
    let mut d = Driven::product(with_bands(&[dot]));
    d.click_at(x, y);
    assert_eq!(d.app.state().selection.len(), 1, "selected");
    let q = d.bands()[0].q;
    d.notch(-1.0);
    assert_ne!(d.bands()[0].q, q, "the wheel reaches it");
    let mut d = Driven::product(with_bands(&[dot]));
    d.move_to(x, y);
    d.send(mouse::Event::ButtonPressed(mouse::Button::Right));
    d.send(mouse::Event::ButtonReleased(mouse::Button::Right));
    assert!(d.app.context_menu().current().is_some(), "its menu");
    assert_eq!(d.app.state().selection.len(), 1, "and it is selected");
    d.mock.assert_bracketed();
}

// ---- Part c — the panels' anchors, the `?` menu's anchor, the hint's rule ---------------------

/// The product's drawer for `which` in `size`.
fn drawer(which: Which, size: Size) -> Rectangle {
    panel_rect(which, &Regions::PRODUCT, size)
}

/// The product's Help menu rect in `size` for a menu of `menu` size.
fn help_menu_at(menu: Size, size: Size) -> Rectangle {
    help::place(menu, &Regions::PRODUCT, size)
}

/// The size the Help menu is laid out at on the product today: its rows as the context layer lays
/// them out (`Laid::on`; the list form's 190 × 104 since task WINDOW-SIZE-IN-HELP B2's `Window size ▸`).
fn todays_help_menu() -> (Laid, Size) {
    // The type the plug-in loads (the width is measured in it), whichever test runs first.
    crate::theme::load_fonts();
    let rows = help::rows(
        Default::default(),
        Some(&crate::menus::window_size::Lists::fresh()),
    );
    let laid = Laid::on(&rows, &Regions::PRODUCT);
    let size = laid.size();
    (laid, size)
}

/// The own menu (the menu sheet's full menu): 190 × 204, rows 27 … 230.
const SHEET_HELP_MENU: Size = Size::new(190.0, 204.0);
// The window heights `floating_inside` probes: the lowest the sheet's menu keeps row 27 at
// (27 + 204 + 4) and one 14 rows lower, where it moves up to row 13.
const _: () = assert!(27.0 + SHEET_HELP_MENU.height + 4.0 == 235.0);
const _: () = assert!(13.0 + SHEET_HELP_MENU.height + 4.0 == 221.0);

/// A window `w` px wide at the default height.
fn wide(w: f32) -> Size {
    Size::new(w, DEFAULT.height)
}

/// Whether `r` keeps ≥ 4 px from every edge of `size`.
fn four_inside(r: Rectangle, size: Size) -> bool {
    r.x >= 4.0
        && r.y >= 4.0
        && r.x + r.width <= size.width - 4.0
        && r.y + r.height <= size.height - 4.0
}

/// Whether `a` and `b` share a pixel.
fn overlap(a: Rectangle, b: Rectangle) -> bool {
    a.intersection(&b)
        .is_some_and(|i| i.width > 0.0 && i.height > 0.0)
}

/// The drawers hang from the bar's lower edge under their buttons —
/// the analyzer drawer 712 … 947 × 25 … 190 (x W − 475 … W − 239, flush with its button's right
/// edge), the output drawer 954 … 1090 × 25 … 205 (x W − 233 … W − 96, flush with its button's
/// left edge); at W 920 445 … 680 and 687 … 823. At every width the slice checks they never
/// overlap each other, the range button (x W − 53 … W − 9, rows 69 … 88, A2P-02; 43 px right of
/// the output drawer, 6 px when it stood at W − 90) or the gain labels' column (from x W − 51),
/// end left of the gain labels' edge (x ≤ W − 26; the meter stood there before A2P-02) and keep
/// inside the window; each button's span lies on its drawer's top edge. The triggers are their
/// buttons' blocks.
#[test]
fn layout_drawers() {
    assert_eq!(
        drawer(Which::Analyzer, DEFAULT),
        cols_rows((712.0, 947.0), (25.0, 190.0))
    );
    assert_eq!(
        drawer(Which::Output, DEFAULT),
        cols_rows((954.0, 1090.0), (25.0, 205.0))
    );
    assert_eq!(
        drawer(Which::Analyzer, SMALLEST),
        cols_rows((445.0, 680.0), (25.0, 190.0))
    );
    assert_eq!(
        drawer(Which::Output, SMALLEST),
        cols_rows((687.0, 823.0), (25.0, 205.0))
    );
    let analyzer_button = product_item(ANALYZER_VALUE);
    let output_button = product_item(Content::Readout(BarReadout::OutputGain));
    for size in SIZES.into_iter().chain([wide(1100.0), wide(1600.0)]) {
        let w = size.width;
        let (a, o) = (drawer(Which::Analyzer, size), drawer(Which::Output, size));
        assert_eq!(a, rect(w - 475.0, 25.0, 236.0, 166.0), "{size:?}");
        assert_eq!(o, rect(w - 233.0, 25.0, 137.0, 181.0), "{size:?}");
        let range = product(size, DisplayRange::Db12).range_button();
        assert_eq!(range, rect(w - 53.0, 69.0, 45.0, 20.0), "{size:?}");
        assert!(!overlap(a, o) && o.x - (a.x + a.width) == 6.0, "{size:?}");
        assert!(!overlap(a, range) && !overlap(o, range), "{size:?}");
        assert_eq!(
            range.x - (o.x + o.width),
            43.0,
            "{size:?}: 43 px to the range button"
        );
        assert!(
            o.x + o.width <= w - 51.0,
            "{size:?}: clear of the gain labels"
        );
        assert!(
            o.x + o.width <= w - 26.0,
            "{size:?}: left of the labels' edge"
        );
        assert!(four_inside(a, size) && four_inside(o, size), "{size:?}");
        let (ab, ob) = (
            analyzer_button.block_rect(size),
            output_button.block_rect(size),
        );
        assert_eq!(ab.x + ab.width, a.x + a.width, "{size:?}: flush right");
        assert_eq!(ob.x, o.x, "{size:?}: flush left");
        assert_eq!(ab.y + ab.height + 3.0, a.y, "{size:?}: 3 rows above it");
    }
    assert_eq!(
        analyzer_trigger(&Regions::PRODUCT, DEFAULT),
        cols_rows((860.0, 947.0), (3.0, 21.0))
    );
    assert_eq!(
        output_trigger(&Regions::PRODUCT, DEFAULT),
        cols_rows((954.0, 1099.0), (3.0, 21.0))
    );
}

/// Frames far enough after every click that a fade has run out (`Message::Tick`): each call 10 s
/// past the last, since the panels' machine takes an event earlier than its latest as that one.
fn settle(d: &mut Driven) {
    d.settled += 1;
    let later = d.started + std::time::Duration::from_secs(10 * u64::from(d.settled));
    d.app.update(Message::Tick(later));
    d.app
        .update(Message::Tick(later + std::time::Duration::from_secs(1)));
}

/// What the hover panels show: (analyzer, output) each open and at rest.
fn shown(d: &Driven) -> (bool, bool) {
    let p = d.app.hover.panels();
    let at_rest = |w: Which| p.phase(w) == Phase::Shown;
    (at_rest(Which::Analyzer), at_rest(Which::Output))
}

/// The analyzer and output drawers (c), through the app at 1187 × 712 and
/// 920 × 384: a click on the analyzer trigger opens its drawer; while it is open a click inside
/// the drawer creates nothing (the rectangle is the press area) and one a column left of
/// it, on the plot, creates a band and leaves it open; a click on the output trigger swaps the two;
/// a click inside the output drawer creates nothing; a second click on the output trigger
/// closes it, and a click where it was creates a band.
#[test]
fn the_drawers_open_take_presses_and_swap() {
    for size in [DEFAULT, SMALLEST] {
        let centre = |r: Rectangle| (r.center_x(), r.center_y());
        let (a, o) = (drawer(Which::Analyzer, size), drawer(Which::Output, size));
        let (analyzer, output) = (
            centre(analyzer_trigger(&Regions::PRODUCT, size)),
            centre(output_trigger(&Regions::PRODUCT, size)),
        );
        // A row of the plot both drawers lie over, far from the flat curve.
        let row = 100.0;
        let mut d = Driven::product_at(EqSnapshot::default(), size);
        d.click_at(analyzer.0, analyzer.1);
        settle(&mut d);
        assert_eq!(shown(&d), (true, false), "{size:?}: the analyzer drawer");
        d.click_at(a.center_x(), row);
        assert!(d.bands().is_empty(), "{size:?}: inside the analyzer drawer");
        d.click_at(a.x - 0.5, row);
        assert_eq!(d.bands().len(), 1, "{size:?}: a column left of it");
        assert_eq!(shown(&d), (true, false), "{size:?}: still open");
        d.click_at(output.0, output.1);
        settle(&mut d);
        assert_eq!(shown(&d), (false, true), "{size:?}: swapped");
        d.click_at(o.center_x(), row);
        assert_eq!(d.bands().len(), 1, "{size:?}: inside the output drawer");
        // A separate click, not the second of a double-click on the bar's number (the drawer
        // captured the press between, which the bar does not see; that double-click opens a field).
        crate::smoke_tests::past_double_click_window();
        d.click_at(output.0, output.1);
        settle(&mut d);
        assert_eq!(shown(&d), (false, false), "{size:?}: closed");
        d.click_at(o.center_x(), row);
        assert_eq!(d.bands().len(), 2, "{size:?}: where it was");
        d.mock.assert_bracketed();
    }
}

/// The Help menu opens on the press on `?`'s press rect
/// (its block, 1157 – 1182 × 3 – 21, `help_rect`) with its right edge at W − 4 and its top on row 27,
/// whatever its size. Its rows by the rule over the menu's four wells — `Hints`; `Hover box`,
/// `Frequency readout`, `New-band preview`, `Auto-expand range`; `Window size ▸`, `Analyzer
/// colours ▸`; `About SauceEQ` — each row top = 27 + 4 + Σ over the wells above
/// (21 · rows + 4 + 4) + 2 + 21 · its index in its well, the height
/// 8 + Σ (21 · rows + 4) + 4 · (wells − 1): wells [1, 4, 2, 1] give 190 × 204, the menu sheet's
/// (`SHEET_HELP_MENU`), at x 993 … 1182 × 27 … 230 (rows 33; 62, 83, 104, 125; 154, 175
/// (`Analyzer colours`, 175 … 195); 204) at 1187 × 712 (the reference window), 1118 … 1307 at the
/// product's default window 1312 × 668 and 726 … 915 at 920 × 384 — x W − 194 … W − 5 at each.
/// Then its cover at both sizes (the slice's cover table, K5's press cost, re-stated for the
/// size): with the menu open a press on the range button's rows 69 … 82 toggles the second
/// well's first row's switch, on 83 … 88 its second row's (the menu covers the whole button: no
/// press there opens the range list; `Hover box`, then `Frequency readout`; the rows' switches
/// read through `help::WELLS`). The peak readout's press (x 9 … 26 × 61 … 67) lies on
/// the level side since A2P-02, outside the menu at every width (it lay under row 2 at
/// x W − 23 … W − 6 before, so a press there toggled row 2): with the menu open a press on its
/// rows 61 … 67 closes the menu and is taken by it — no row's switch changes and the display gets
/// no press (the readout resets nothing; the layers consume a press outside them).
#[test]
fn help_menu_anchor() {
    assert_eq!(
        help_rect(&Regions::PRODUCT, DEFAULT),
        cols_rows((1157.0, 1182.0), (3.0, 21.0))
    );
    let (laid, menu) = todays_help_menu();
    // The rule over the full menu's wells (`Hints`; the four switches; `Window size ▸`,
    // `Analyzer colours ▸`; About).
    let wells = [1.0_f32, 4.0, 2.0, 1.0];
    let gaps = (wells.len() - 1) as f32;
    let height = 8.0 + wells.iter().map(|n| 21.0 * n + 4.0).sum::<f32>() + 4.0 * gaps;
    let mut rule_tops = Vec::new();
    for (w, &n) in wells.iter().enumerate() {
        let above: f32 = wells[..w].iter().map(|m| 21.0 * m + 4.0 + 4.0).sum();
        for i in 0..n as usize {
            rule_tops.push(27.0 + 4.0 + above + 2.0 + 21.0 * i as f32);
        }
    }
    assert_eq!(
        rule_tops,
        [33.0, 62.0, 83.0, 104.0, 125.0, 154.0, 175.0, 204.0],
        "the rule"
    );
    assert_eq!(height, 204.0, "8 + 25 + 88 + 46 + 25 + 12");
    assert_eq!(menu, Size::new(190.0, height), "today's menu");
    assert_eq!(menu, SHEET_HELP_MENU, "the sheet's menu");
    let at_default = help_menu_at(menu, DEFAULT);
    assert_eq!(at_default, cols_rows((993.0, 1182.0), (27.0, 230.0)));
    assert_eq!(at_default, help_menu_at(SHEET_HELP_MENU, DEFAULT));
    let rows = Place {
        outer: at_default,
        sub: None,
    }
    .rows(&laid);
    let row_spans: Vec<_> = rows.iter().map(|r| (r.y, r.y + r.height - 1.0)).collect();
    // By the rule: each action row 21 high from its rule top, each separator the 8 rows between
    // one well's last row and the next well's first.
    let mut rule_spans = Vec::new();
    let mut tops = rule_tops.iter();
    for (w, &n) in wells.iter().enumerate() {
        if w > 0 {
            let (_, bottom) = *rule_spans.last().expect("a row above");
            rule_spans.push((bottom + 1.0, bottom + 8.0));
        }
        for _ in 0..n as usize {
            let top = *tops.next().expect("a rule top per row");
            rule_spans.push((top, top + 20.0));
        }
    }
    assert_eq!(row_spans, rule_spans, "every row's span by the rule");
    assert_eq!(
        row_spans,
        [
            (33.0, 53.0),
            (54.0, 61.0),
            (62.0, 82.0),
            (83.0, 103.0),
            (104.0, 124.0),
            (125.0, 145.0),
            (146.0, 153.0),
            (154.0, 174.0),
            (175.0, 195.0),
            (196.0, 203.0),
            (204.0, 224.0)
        ]
    );
    let action_tops: Vec<f32> = rows
        .iter()
        .zip(&row_spans)
        .filter(|(r, _)| r.height > 8.0)
        .map(|(_, &(top, _))| top)
        .collect();
    assert_eq!(action_tops, rule_tops, "every row top by the rule");
    assert_eq!(
        help_menu_at(menu, SMALLEST),
        cols_rows((726.0, 915.0), (27.0, 230.0))
    );
    assert_eq!(
        help_menu_at(menu, LONG),
        cols_rows((1118.0, 1307.0), (27.0, 230.0)),
        "the product's default window"
    );
    let sheet = |size| help_menu_at(SHEET_HELP_MENU, size);
    assert_eq!(sheet(DEFAULT), cols_rows((993.0, 1182.0), (27.0, 230.0)));
    assert_eq!(sheet(SMALLEST), cols_rows((726.0, 915.0), (27.0, 230.0)));
    assert_eq!(sheet(LONG), cols_rows((1118.0, 1307.0), (27.0, 230.0)));
    // Open over an open output drawer, it covers the drawer's columns 993 … 1090 on the rows
    // both take (27 … 205: the drawer ends above the menu's foot).
    let both = at_default.intersection(&drawer(Which::Output, DEFAULT));
    assert_eq!(both, Some(cols_rows((993.0, 1090.0), (27.0, 205.0))));
    for size in SIZES {
        let r = help_menu_at(menu, size);
        assert_eq!((r.x + r.width, r.y), (size.width - 4.0, 27.0), "{size:?}");
    }

    for size in [DEFAULT, SMALLEST] {
        let l = product(size, DisplayRange::Db12);
        let (range, readout) = (l.range_button(), l.meter_readout());
        let w = size.width;
        assert_eq!(
            range,
            cols_rows((w - 53.0, w - 9.0), (69.0, 88.0)),
            "{size:?}"
        );
        assert_eq!(readout, cols_rows((9.0, 26.0), (61.0, 67.0)), "{size:?}");
        let help = help_rect(&Regions::PRODUCT, size);
        let open = |d: &mut Driven| {
            d.click_at(help.center_x(), help.center_y());
            let target = d.app.context_menu().current().map(|o| o.target);
            assert!(
                matches!(target, Some(MenuTarget::Help(Some(_)))),
                "{size:?}: open on `?`"
            );
        };
        let switches = |d: &Driven| {
            let s = d.app.state().switches;
            (s.get(help::WELLS[1][0]), s.get(help::WELLS[1][1]))
        };
        // The second well's first two rows (`Hover box` 62 … 82, `Frequency readout` 83 … 103)
        // by the rule's spans: the range button's rows 69 … 88 lie on them.
        let span = |w: usize| row_spans[help::row_of(help::WELLS[1][w])];
        let (first, second) = (span(0), span(1));
        assert_eq!((first.1, second.0), (82.0, 83.0));
        // (point, the switches after (the well's row 1's, row 2's), the range list open)
        let cases = [
            ((range.center_x(), 69.5), (false, true), false),
            ((range.center_x(), first.1 + 0.5), (false, true), false),
            ((range.center_x(), second.0 + 0.5), (true, false), false),
            ((range.center_x(), 88.5), (true, false), false),
        ];
        for ((x, y), after, list) in cases {
            let mut d = Driven::product_at(EqSnapshot::default(), size);
            open(&mut d);
            d.move_to(x, y);
            d.press();
            let list_open = d.app.range_menu().is_open();
            d.release();
            assert_eq!(switches(&d), after, "{size:?}: press at ({x}, {y})");
            assert_eq!(list_open, list, "{size:?}: the range list at ({x}, {y})");
        }
        let menu = help_menu_at(menu, size);
        for y in [61.5, 67.5] {
            let x = readout.center_x();
            assert!(!menu.contains(iced::Point::new(x, y)), "{size:?}: outside");
            let mut snapshot = EqSnapshot::default();
            snapshot.output.metering = true;
            let mut d = Driven::product_at(snapshot, size);
            open(&mut d);
            d.move_to(x, y);
            let before = d.published.len();
            d.press();
            let reached = d.published[before..].iter().any(|m| {
                matches!(
                    m,
                    Message::Interaction {
                        event: crate::graph::interaction::InputEvent::Press { .. },
                        ..
                    }
                )
            });
            assert!(
                !reached,
                "{size:?}: the display gets no press at ({x}, {y})"
            );
            d.release();
            assert_eq!(
                switches(&d),
                (true, true),
                "{size:?}: ({x}, {y}) toggles none"
            );
            let open_now = d.app.context_menu().current().is_some();
            assert!(
                !open_now,
                "{size:?}: the press at ({x}, {y}) closes the menu"
            );
        }
    }
}

/// The drawers and the Help menu keep ≥ 4 px from every window edge at every size the
/// slice checks — the menu's right edge stays W − 4 and its top row 27 while it fits (the sheet's
/// 204-high menu down to H 235), and below that it moves up only as far as it must (row 13 at
/// H 221).
#[test]
fn floating_inside() {
    let (_, menu) = todays_help_menu();
    for size in SIZES
        .into_iter()
        .chain([Size::new(920.0, 235.0), Size::new(1187.0, 384.0)])
    {
        for which in [Which::Analyzer, Which::Output] {
            assert!(
                four_inside(drawer(which, size), size),
                "{which:?} at {size:?}"
            );
        }
        for m in [menu, SHEET_HELP_MENU] {
            let r = help_menu_at(m, size);
            assert!(four_inside(r, size), "{m:?} at {size:?}");
            assert_eq!(
                (r.x + r.width, r.y),
                (size.width - 4.0, 27.0),
                "{m:?} at {size:?}"
            );
        }
    }
    let short = Size::new(920.0, 221.0);
    assert_eq!(
        help_menu_at(SHEET_HELP_MENU, short),
        rect(726.0, 13.0, 190.0, 204.0)
    );
}

/// At 920 × 384 the Help menu (today's 726 … 915 × 27 … 230, the full menu's eight rows, equal to
/// the sheet's
/// 726 … 915 × 27 … 230) and both drawers (445 … 680 × 25 … 190, 687 … 823 × 25 … 205) open at their
/// places, each ≥ 4 px inside the window.
#[test]
fn floating_elements_at_920_384() {
    let (_, menu) = todays_help_menu();
    let placed = [
        (
            help_menu_at(menu, SMALLEST),
            cols_rows((726.0, 915.0), (27.0, 230.0)),
        ),
        (
            help_menu_at(SHEET_HELP_MENU, SMALLEST),
            cols_rows((726.0, 915.0), (27.0, 230.0)),
        ),
        (
            drawer(Which::Analyzer, SMALLEST),
            cols_rows((445.0, 680.0), (25.0, 190.0)),
        ),
        (
            drawer(Which::Output, SMALLEST),
            cols_rows((687.0, 823.0), (25.0, 205.0)),
        ),
    ];
    for (got, want) in placed {
        assert_eq!(got, want);
        assert!(four_inside(got, SMALLEST), "{got:?}");
    }
}

/// The drawers are its one exception — open, each takes every
/// press on 712 … 947 × 25 … 190 and 954 … 1090 × 25 … 205 — yet none of the verified points
/// ([`VERIFIED`]) lies under either; the open Help menu covers, of them, the range button's wheel
/// point (1119, 79) and the readout press (1170, 64) only — gestures verified with the menu closed
/// (the slice's cover table) — and nothing at all of the plot below row 230 (180 before the `Hints` and `Frequency readout` rows, 130 before the About row, 101 at three rows, 83 before the list form's
/// 190 × 75); the closed menu and
/// closed drawers take no press (`layout_drawers`' function check, the menu's own tests).
#[test]
fn what_c_places_covers_no_verified_point() {
    let (_, menu) = todays_help_menu();
    let open_menu = help_menu_at(menu, DEFAULT);
    let point = |(x, y): (f32, f32)| iced::Point::new(x, y);
    for p in VERIFIED {
        for which in [Which::Analyzer, Which::Output] {
            let r = drawer(which, DEFAULT);
            assert!(!r.contains(point(p)), "the {which:?} drawer covers {p:?}");
        }
    }
    let under_menu: Vec<_> = VERIFIED
        .into_iter()
        .filter(|&p| open_menu.contains(point(p)))
        .collect();
    assert_eq!(under_menu, [(1119.0, 79.0), (1170.0, 64.0)]);
    assert_eq!(open_menu.y + open_menu.height, 231.0, "its last row 230");
}

/// The help hint's place (`bar::hint::place`; no caller) for the clause's cases, at
/// 1187 × 712 unless named — the output button → right edge 1100, top 26 (897 … 1100 at w 203);
/// light / dark → left 96, top 26 (its block's bottom 22 + 4); the grip → right W − 4, bottom
/// H − 26; the range button → 1027 … 1179 × 93 … 163 (A2P-02: W − 160 … W − 8), with the output drawer shown 798 … 950;
/// bypass → 998 … 1150 × 26 … 96, with the output drawer shown 798 … 950 × 26 … 96; the analyzer
/// button → 734 … 948, with its own drawer open 494 … 708 × 26 … 51 (227 … 441 at W 920); the
/// output button with its own drawer open 747 … 950 (480 … 683 at W 920), with the analyzer drawer
/// open 954 … 1157; ‹ 372 … 592 × 26 … 51 (200 … 420 at W 920); › 574 … 771, with the analyzer
/// drawer open 399 … 596 (307 … 504 and 132 … 329 at W 920). Then revision 5 §3's box-value cases
/// H1 – H9 (`place_beside_box`; hint 152 × 55, boxes 126 × 54).
#[test]
fn hint_places() {
    use crate::bar::hint::{place, place_beside_box};
    use crate::bar::layout::Icon::{Bypass, Next, Previous};
    let block = |content: Content, size: Size| product_item(content).block_rect(size);
    let output = |size| block(Content::Readout(BarReadout::OutputGain), size);
    let analyzer = |size| block(ANALYZER_VALUE, size);
    let grip = |size| {
        let corners = Regions::PRODUCT.corners.iter();
        let mut grips = corners.filter(|c| matches!(c.at, WindowCorner::BottomRight));
        grips.next().expect("the grip's corner").rect(size)
    };
    // The light / dark button's block, table B1's x 96 … 119 × 3 … 21 (rev-ld).
    let light_dark = |size| block(Content::Icon(crate::bar::layout::Icon::LightDark), size);
    let range = |size| product(size, DisplayRange::Db12).range_button();
    let a = |size| Some(drawer(Which::Analyzer, size));
    let o = |size| Some(drawer(Which::Output, size));
    let (d, s) = (DEFAULT, SMALLEST);
    let h = |w: f32, l: f32| Size::new(w, l);
    // (case, control, hint size, shown drawer, window, expected (x, y, w, h))
    type Case = (
        &'static str,
        Rectangle,
        Size,
        Option<Rectangle>,
        Size,
        Rectangle,
    );
    let cases: [Case; 17] = [
        (
            "output",
            output(d),
            h(203.0, 25.0),
            None,
            d,
            rect(897.0, 26.0, 203.0, 25.0),
        ),
        (
            "light / dark",
            light_dark(d),
            h(175.0, 25.0),
            None,
            d,
            rect(96.0, 26.0, 175.0, 25.0),
        ),
        (
            "grip",
            grip(d),
            h(254.0, 25.0),
            None,
            d,
            rect(929.0, 661.0, 254.0, 25.0),
        ),
        (
            "light / dark 920",
            light_dark(s),
            h(175.0, 25.0),
            None,
            s,
            rect(96.0, 26.0, 175.0, 25.0),
        ),
        (
            "range",
            range(d),
            h(152.0, 70.0),
            None,
            d,
            rect(1027.0, 93.0, 152.0, 70.0),
        ),
        (
            "range, output",
            range(d),
            h(152.0, 70.0),
            o(d),
            d,
            rect(798.0, 93.0, 152.0, 70.0),
        ),
        (
            "bypass",
            block(Content::Icon(Bypass), d),
            h(152.0, 70.0),
            None,
            d,
            rect(998.0, 26.0, 152.0, 70.0),
        ),
        (
            "bypass, output",
            block(Content::Icon(Bypass), d),
            h(152.0, 70.0),
            o(d),
            d,
            rect(798.0, 26.0, 152.0, 70.0),
        ),
        (
            "analyzer",
            analyzer(d),
            h(214.0, 25.0),
            None,
            d,
            rect(734.0, 26.0, 214.0, 25.0),
        ),
        (
            "analyzer, own",
            analyzer(d),
            h(214.0, 25.0),
            a(d),
            d,
            rect(494.0, 26.0, 214.0, 25.0),
        ),
        (
            "analyzer, own 920",
            analyzer(s),
            h(214.0, 25.0),
            a(s),
            s,
            rect(227.0, 26.0, 214.0, 25.0),
        ),
        (
            "output, own",
            output(d),
            h(203.0, 25.0),
            o(d),
            d,
            rect(747.0, 26.0, 203.0, 25.0),
        ),
        (
            "output, own 920",
            output(s),
            h(203.0, 25.0),
            o(s),
            s,
            rect(480.0, 26.0, 203.0, 25.0),
        ),
        (
            "output, analyzer",
            output(d),
            h(203.0, 25.0),
            a(d),
            d,
            rect(954.0, 26.0, 203.0, 25.0),
        ),
        (
            "‹",
            block(Content::Icon(Previous), d),
            h(220.0, 25.0),
            None,
            d,
            rect(372.0, 26.0, 220.0, 25.0),
        ),
        (
            "›",
            block(Content::Icon(Next), d),
            h(197.0, 25.0),
            None,
            d,
            rect(574.0, 26.0, 197.0, 25.0),
        ),
        (
            "›, analyzer",
            block(Content::Icon(Next), d),
            h(197.0, 25.0),
            a(d),
            d,
            rect(399.0, 26.0, 197.0, 25.0),
        ),
    ];
    for (case, control, size, panel, window, want) in cases {
        assert_eq!(place(control, size, panel, window), want, "{case}");
    }
    let at_920 = [
        (block(Content::Icon(Previous), s), 220.0, None, 200.0),
        (block(Content::Icon(Next), s), 197.0, None, 307.0),
        (block(Content::Icon(Next), s), 197.0, a(s), 132.0),
    ];
    for (control, w, panel, x) in at_920 {
        let got = place(control, h(w, 25.0), panel, s);
        assert_eq!(got, rect(x, 26.0, w, 25.0), "{control:?} at 920");
    }

    let hint = h(152.0, 55.0);
    let boxed = |x: f32, y: f32| rect(x, y, 126.0, 54.0);
    let box_cases = [
        (
            "H1",
            boxed(500.0, 360.0),
            None,
            d,
            rect(630.0, 360.0, 152.0, 55.0),
        ),
        (
            "H2",
            boxed(876.0, 360.0),
            None,
            d,
            rect(1006.0, 360.0, 152.0, 55.0),
        ),
        (
            "H3",
            boxed(877.0, 360.0),
            None,
            d,
            rect(721.0, 360.0, 152.0, 55.0),
        ),
        (
            "H4",
            boxed(1001.0, 360.0),
            None,
            d,
            rect(845.0, 360.0, 152.0, 55.0),
        ),
        (
            "H5",
            boxed(300.0, 50.0),
            None,
            s,
            rect(430.0, 50.0, 152.0, 55.0),
        ),
        (
            "H6",
            boxed(734.0, 50.0),
            None,
            s,
            rect(578.0, 50.0, 152.0, 55.0),
        ),
        (
            "H7",
            boxed(540.0, 120.0),
            a(d),
            d,
            rect(384.0, 120.0, 152.0, 55.0),
        ),
        (
            "H8",
            boxed(540.0, 120.0),
            o(d),
            d,
            rect(670.0, 120.0, 152.0, 55.0),
        ),
        (
            "H9",
            boxed(1001.0, 120.0),
            o(d),
            d,
            rect(798.0, 120.0, 152.0, 55.0),
        ),
    ];
    for (case, hover_box, panel, window, want) in box_cases {
        let got = place_beside_box(hover_box, hint, panel, window);
        assert_eq!(got, want, "{case}");
        assert!(four_inside(got, window), "{case}: inside");
    }
}

/// The drawers rendered open (c; a product test render, not hashed): at 1187 × 712 and
/// 920 × 384, each drawer opened by its trigger draws inside its rectangle and nowhere
/// else — against the frame with both closed, every changed pixel lies in the drawer's
/// rectangle, and its centre is changed.
#[test]
fn drawers_render_in_their_rectangles() {
    for size in [DEFAULT, SMALLEST] {
        let closed = {
            let mut d = Driven::product_at(EqSnapshot::default(), size);
            settle(&mut d);
            frame_at(&d.app, size)
        };
        for which in [Which::Analyzer, Which::Output] {
            let trigger = match which {
                Which::Analyzer => analyzer_trigger(&Regions::PRODUCT, size),
                Which::Output => output_trigger(&Regions::PRODUCT, size),
            };
            let mut d = Driven::product_at(EqSnapshot::default(), size);
            d.click_at(trigger.center_x(), trigger.center_y());
            d.move_to(-10.0, -10.0);
            d.send(mouse::Event::CursorLeft);
            settle(&mut d);
            assert!(d.app.hover.panels().phase(which) == Phase::Shown);
            let open = frame_at(&d.app, size);
            let r = drawer(which, size);
            // The trigger's own button draws open while its drawer is: its
            // block, from the product layout, is the button's change, not the drawer's.
            let button = (Regions::PRODUCT.bar.items.iter())
                .map(|i| i.block_rect(size))
                .find(|b| b.contains(trigger.center()))
                .expect("the trigger's button block");
            // The controls' wells (part P4a; the knob has none) are the drawer's inside,
            // drawn in `--c-well`, which can equal the plot beneath: the block's 90 % is counted
            // off them.
            let wells: Vec<iced::Rectangle> = (Control::ANALYZER.iter().chain(&Control::OUTPUT))
                .filter(|c| c.drawer() == which && **c != Control::OutputKnob)
                .filter_map(|c| c.rect(&Regions::PRODUCT, size))
                .collect();
            let wells_area: f32 = wells.iter().map(|w| w.width * w.height).sum();
            let (w, mut inside, mut outside) = (size.width as usize, 0, Vec::new());
            for (i, (a, b)) in closed.chunks(4).zip(open.chunks(4)).enumerate() {
                let p = iced::Point::new((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                if a != b && !wells.iter().any(|w| w.contains(p)) {
                    let (x, y) = (p.x, p.y);
                    if r.contains(iced::Point::new(x, y)) {
                        inside += 1;
                    } else if !button.contains(iced::Point::new(x, y)) {
                        outside.push((x, y));
                    }
                }
            }
            assert!(
                inside > ((r.width * r.height - wells_area) * 0.9) as usize,
                "{which:?} {size:?}: {inside}"
            );
            let few: Vec<_> = outside.iter().take(8).collect();
            assert!(
                outside.is_empty(),
                "{which:?} {size:?}: outside {}: {few:?}",
                outside.len()
            );
            save_render(&open, size, which);
        }
    }
}

/// The drawer renders for the built audit (`LAYOUT_RENDER_DIR` set: one PNG per drawer and size,
/// with the `render` feature); nothing otherwise.
fn save_render(rgba: &[u8], size: Size, which: Which) {
    #[cfg(feature = "render")]
    if let Some(dir) = std::env::var_os("LAYOUT_RENDER_DIR") {
        use crate::scenes::render::{Rendered, encode_png, write_png};
        let (width, height) = (size.width as u32, size.height as u32);
        let image = Rendered {
            width,
            height,
            rgba: rgba.to_vec(),
        };
        let png = encode_png(&image).expect("encode");
        let name = format!("drawer-{which:?}-{width}x{height}.png").to_lowercase();
        write_png(&std::path::Path::new(&dir).join(name), &png).expect("write");
    }
    #[cfg(not(feature = "render"))]
    let _ = (rgba, size, which);
}

/// The renders (the `render` feature): what a1 places, read off the product's scenes.
#[cfg(feature = "render")]
mod renders {
    use super::*;
    use crate::scenes::{self, render::render};

    /// Pixel (x, y) of a render `width` px wide.
    fn px(rgba: &[u8], width: u32, (x, y): (u32, u32)) -> [u8; 4] {
        let i = ((y * width + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    }

    /// The first and last index of the run of `colour` through `at` along a line of `len`
    /// pixels read by `get`.
    fn run(get: impl Fn(u32) -> [u8; 4], at: u32, len: u32, colour: [u8; 4]) -> (u32, u32) {
        assert_eq!(get(at), colour, "the run's pixel {at}");
        let first = (0..=at)
            .rev()
            .take_while(|&i| get(i) == colour)
            .last()
            .unwrap_or(at);
        let last = (at..len)
            .take_while(|&i| get(i) == colour)
            .last()
            .unwrap_or(at);
        (first, last)
    }

    /// A scaling step multiplies lengths only — `default-empty` (1312 × 668) at scale 2 draws the
    /// range button on the gain side and the meter's groove on the level side at twice the
    /// scale-1 rectangles: the button's columns 1259 … 1303 (W − 53 … W − 9) on row 79, either
    /// side of its text; its rows 69 … 88 on its centre column 1281 (W − 31), above and below its
    /// value — centred on the button, which also rounds its corners; the groove's columns
    /// 4 … 24 on row 400. On column 800 s, inside the room (the bar's ground only), the bar's
    /// ground runs from row 0 to row 25 s − 1, and row 25 s is not it. Replaces
    /// `scale_multiplies_lengths` (retired; it read the button and the groove at their places
    /// before the two sides).
    #[test]
    fn scale_multiplies_the_two_sides() {
        let one = scenes::default_empty();
        assert_eq!((one.scale, one.regions), (1.0, &Regions::PRODUCT));
        let l = Layout::new(one.size, one.regions, DisplayRange::Db12, FreqView::full());
        let button = l.range_button();
        let groove = crate::graph::draw::scales::meter_groove(&l);
        let (bx, gx) = (button.x as u32, groove.x as u32);
        let (bw, gw) = (button.width as u32, groove.width as u32);
        // The slice's places at 1312 × 668 (A2P-02's table).
        assert_eq!((bx, bx + bw), (1259, 1304), "the button's place");
        assert_eq!((gx, gx + gw), (4, 25), "the groove's place");
        let two = scenes::Scene { scale: 2.0, ..one };
        let chip = crate::theme::palette().bar_chip.into_rgba8();
        let track = crate::theme::palette().meter_track.into_rgba8();
        for (scene, s) in [(scenes::default_empty(), 1), (two, 2)] {
            let r = render(&scene).expect("render");
            let (w, h) = (r.width, r.height);
            assert_eq!((w, h), (1312 * s, 668 * s));
            let rgba = &r.rgba;
            let row = |y: u32| move |x: u32| px(rgba, w, (x, y));
            let column = |x: u32| move |y: u32| px(rgba, w, (x, y));
            let (left, _) = run(row(79 * s), (bx + 3) * s, w, chip);
            let (_, right) = run(row(79 * s), (bx + 41) * s, w, chip);
            assert_eq!(
                (left, right),
                (bx * s, (bx + bw) * s - 1),
                "the button's columns"
            );
            // On its centre column, above and below the centred value (its rounded corners keep
            // the edge columns off rows 69 and 88).
            let centre = bx + 22;
            let (top, _) = run(column(centre * s), 70 * s, h, chip);
            let (_, bottom) = run(column(centre * s), 88 * s, h, chip);
            assert_eq!((top, bottom), (69 * s, 89 * s - 1), "the button's rows");
            let ground = crate::theme::palette().bar_bg.into_rgba8();
            let strip = run(column(800 * s), 0, h, ground);
            assert_eq!(strip, (0, 25 * s - 1), "the bar's ground rows");
            let left = run(row(400 * s), (gx + 5) * s, w, track);
            assert_eq!(
                left,
                (gx * s, (gx + gw) * s - 1),
                "the meter groove's columns"
            );
        }
    }

    /// The level side drawn, as the meter's groove: in `default-empty` (1312 × 668) the tracks'
    /// colour fills x 4 … 24 on row 400 — one block, the gap column and the pad columns
    /// included (3 and 25 not) — and the groove's centre column 14 from row 75 to row 641
    /// (74 and 642 not; the centre column, because the rounded corners soften the edge columns).
    /// The places come through the layout (`meter_groove`) and are checked against the places
    /// table. Replaces `the_tracks_as_drawn` (retired; it read the groove on the right).
    #[test]
    fn the_level_side_groove_as_drawn() {
        let scene = scenes::default_empty();
        let l = Layout::new(
            scene.size,
            scene.regions,
            DisplayRange::Db12,
            FreqView::full(),
        );
        let g = crate::graph::draw::scales::meter_groove(&l);
        let (x0, x1) = (g.x as u32, (g.x + g.width) as u32 - 1);
        let (y0, y1) = (g.y as u32, (g.y + g.height) as u32 - 1);
        let mid = (x0 + x1) / 2;
        // A2P-02's table at 1312 × 668: x 4 … 25 (columns 4 … 24), y 75 … 642 (rows 75 … 641).
        assert_eq!((x0, x1, y0, y1, mid), (4, 24, 75, 641, 14));
        let r = render(&scene).expect("render");
        let track = crate::theme::palette().meter_track.into_rgba8();
        let at = |x: u32, y: u32| px(&r.rgba, r.width, (x, y));
        for x in x0..=x1 {
            assert_eq!(at(x, 400), track, "x {x}");
        }
        for x in [x0 - 1, x1 + 1] {
            assert_ne!(at(x, 400), track, "x {x}");
        }
        for y in [y0, y0 + 1, y1 - 1, y1] {
            assert_eq!(at(mid, y), track, "y {y}");
        }
        for y in [y0 - 1, y1 + 1] {
            assert_ne!(at(mid, y), track, "y {y}");
        }
    }

    /// The help menu drawn (c): in `help-menu-open` at s = 1 and s = 2 the menu spans columns
    /// (W − 194) s … (W − 4) s − 1 (993 … 1183 at 1187 × 712; 1118 … 1308 in the scene's 1312 × 668)
    /// and rows 27 s … 231 s − 1 (its edge drawn inside it, ≤ 2 s px in; the
    /// list form, 190 × 204 since `Hints` and `Frequency readout` joined it; 154 before).
    /// With `LAYOUT_RENDER_DIR` set, the scale-2 render is written there for the built audit.
    #[test]
    fn help_menu_open_at_scale_1_and_2() {
        for s in [1, 2] {
            let scene = scenes::Scene {
                scale: s as f32,
                ..scenes::help_menu_open()
            };
            let r = render(&scene).expect("render");
            let w = r.width;
            let at = |x: u32, y: u32| px(&r.rgba, w, (x, y));
            // The menu is right-anchored: its columns from the window's width W.
            let ww = scene.size.width as u32;
            // Re-stated for the list form: the menu is
            // 190 × 204 at x 993 … 1182, y 27 … 230 (190 × 154 before `Hints` and `Frequency readout`, 190 × 133 before `Analyzer colours`, 190 × 104 before the About row, 190 × 75 before B2, 163 × 57 before the list form), a block with
            // rounded corners and its `--mn-edge` drawn inside it — the first edge pixel met
            // coming in from outside at the middle of each side, ≤ 2 s px in.
            let edge = crate::theme::DARK.menu_border.into_rgba8();
            let first = |(x, y): (u32, u32), (dx, dy): (i64, i64)| {
                (0..40 * i64::from(s))
                    .map(|i| {
                        (
                            (i64::from(x) + i * dx) as u32,
                            (i64::from(y) + i * dy) as u32,
                        )
                    })
                    .find(|&(x, y)| at(x, y) == edge)
                    .unwrap_or((0, 0))
            };
            let (mx, my) = ((ww - 99) * s, 64 * s);
            let left = first(((ww - 207) * s, my), (1, 0)).0;
            let right = first(((ww - 1) * s, my), (-1, 0)).0;
            let top = first((mx, 22 * s), (0, 1)).1;
            let bottom = first((mx, 241 * s), (0, -1)).1;
            let within = |got: u32, edge: u32, inward: i64| {
                let d = (i64::from(got) - i64::from(edge)) * inward;
                (0..=2 * i64::from(s)).contains(&d)
            };
            assert!(within(left, (ww - 194) * s, 1), "s {s}: left {left}");
            assert!(within(right, (ww - 4) * s - 1, -1), "s {s}: right {right}");
            assert!(within(top, 27 * s, 1), "s {s}: top {top}");
            assert!(within(bottom, 231 * s - 1, -1), "s {s}: bottom {bottom}");
            if let (2, Some(dir)) = (s, std::env::var_os("LAYOUT_RENDER_DIR")) {
                let png = crate::scenes::render::encode_png(&r).expect("encode");
                let path = std::path::Path::new(&dir).join("help-menu-open@2.png");
                crate::scenes::render::write_png(&path, &png).expect("write");
            }
        }
    }
}
