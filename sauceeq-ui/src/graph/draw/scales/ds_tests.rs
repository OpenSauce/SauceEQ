//! The hover readout, the range button and
//! auto-expand drawn at once on the product layout at the reference window (1187 × 712,
//! H = 712), through the app as the plug-in's shell drives it. Every point comes from `Layout` /
//! `menus::range::Place`; the colours are the clause's literals (`--c-chip` #1F1F1F / #E8E3EE,
//! `--c-chip-hover` #2A2A2A / #DDD6E6, `--c-chip-press` #353535 / #D2CADD, `--c-ink` #F2F2F2 /
//! #1D1524, `--c-plot` #0B0B0B / #FFFFFF), never the theme's constants.

use std::sync::Arc;
use std::time::Instant;

use iced::advanced::clipboard;
use iced::advanced::renderer::{Headless, Style};
use iced::theme::Base;
use iced::{Event, Point, Rectangle, Renderer, Size, Theme, mouse, window};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;
use sauceeq_dsp::band::{BandParams, Shape};

use crate::app::SauceApp;
use crate::backend::{BandSlot, DisplayRange, EqSnapshot, MockBackend};
use crate::graph::layout::{FreqView, Layout};
use crate::regions::Regions;
use crate::scenes::REFERENCE_SIZE;
use crate::theme::Mode;

/// The app on the product layout driven through iced (the smoke tests' rig, cut down; as
/// `grid::ds_tests`' shell): build, update with the event, each message to the app.
struct Shell {
    /// The app.
    pub app: SauceApp,
    renderer: Renderer,
    cache: Cache,
    cursor: mouse::Cursor,
}

impl Shell {
    /// The app showing `snapshot` in `mode`, the pointer outside the window.
    pub fn with(mode: Mode, snapshot: EqSnapshot) -> Self {
        let mock = MockBackend::new(snapshot);
        let mut app = SauceApp::with_regions(Arc::new(mock), &Regions::PRODUCT).with_mode(mode);
        app.update(crate::app::Message::Resized(REFERENCE_SIZE));
        crate::theme::load_fonts();
        let renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
            crate::theme::FONT,
            iced::Pixels(16.0),
            Some("tiny-skia"),
        ))
        .expect("headless renderer");
        Shell {
            app,
            renderer,
            cache: Cache::default(),
            cursor: mouse::Cursor::Unavailable,
        }
    }

    /// Sends `event` (a move also moves the cursor).
    pub fn deliver(&mut self, event: mouse::Event) {
        if let mouse::Event::CursorMoved { position } = event {
            self.cursor = mouse::Cursor::Available(position);
        }
        let cache = std::mem::take(&mut self.cache);
        let mut ui =
            UserInterface::build(self.app.view(), REFERENCE_SIZE, cache, &mut self.renderer);
        let mut messages = Vec::new();
        let r = &mut self.renderer;
        let event = [Event::Mouse(event)];
        let _ = ui.update(&event, self.cursor, r, &mut clipboard::Null, &mut messages);
        self.cache = ui.into_cache();
        for message in messages {
            self.app.update(message);
        }
    }

    /// Moves the pointer to `p`.
    pub fn point_to(&mut self, p: Point) {
        self.deliver(mouse::Event::CursorMoved { position: p });
    }

    /// A left press, then its release.
    pub fn press_release(&mut self) {
        self.deliver(mouse::Event::ButtonPressed(mouse::Button::Left));
        self.deliver(mouse::Event::ButtonReleased(mouse::Button::Left));
    }

    /// The shell's draw: a `RedrawRequested` pass, `draw`, screenshot (rgba, 1187 px wide).
    pub fn draw_frame(&mut self) -> Vec<u8> {
        let cache = std::mem::take(&mut self.cache);
        let mut ui =
            UserInterface::build(self.app.view(), REFERENCE_SIZE, cache, &mut self.renderer);
        let redraw = [Event::Window(
            window::Event::RedrawRequested(Instant::now()),
        )];
        let r = &mut self.renderer;
        let _ = ui.update(
            &redraw,
            self.cursor,
            r,
            &mut clipboard::Null,
            &mut Vec::new(),
        );
        let theme = Theme::Dark;
        let base = theme.base();
        let style = Style {
            text_color: base.text_color,
        };
        ui.draw(&mut self.renderer, &theme, &style, self.cursor);
        let size = Size::new(REFERENCE_SIZE.width as u32, REFERENCE_SIZE.height as u32);
        let rgba = self.renderer.screenshot(size, 1.0, base.background_color);
        self.cache = ui.into_cache();
        rgba
    }
}

/// The pixel (x, y) of a frame from [`Shell::frame`].
fn px(img: &[u8], (x, y): (u32, u32)) -> [u8; 3] {
    let i = ((y * REFERENCE_SIZE.width as u32 + x) * 4) as usize;
    [img[i], img[i + 1], img[i + 2]]
}

fn hex(v: u32) -> [u8; 3] {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

/// The product layout at the reference window and `range`.
fn layout(range: DisplayRange) -> Layout {
    Layout::new(REFERENCE_SIZE, &Regions::PRODUCT, range, FreqView::full())
}

/// The value's ink box (x0, x1, y0, y1) inside the block `b`: the pixels whose channel sum is
/// nearer the ink's `ink` than the block's fill at its first column clear of the corners.
fn ink_box(img: &[u8], b: Rectangle, ink: [u8; 3]) -> (u32, u32, u32, u32) {
    let sum = |c: [u8; 3]| c.iter().map(|&v| i32::from(v)).sum::<i32>();
    let (bx, by) = (b.x as u32, b.y as u32);
    let fill = px(img, (bx + 7, by + 2));
    let half = (sum(ink) + sum(fill)) / 2;
    let near_ink = |c: [u8; 3]| (sum(c) > half) == (sum(ink) > sum(fill));
    let mut found = (u32::MAX, 0, u32::MAX, 0);
    for y in by + 1..by + b.height as u32 - 1 {
        for x in bx + 1..bx + b.width as u32 - 1 {
            if near_ink(px(img, (x, y))) {
                found = (
                    found.0.min(x),
                    found.1.max(x),
                    found.2.min(y),
                    found.3.max(y),
                );
            }
        }
    }
    found
}

/// The range button through the app, dark and light: the block W − 53, 69, 45 × 20 (the press rectangle);
/// rest `--c-chip`, the pointer on it `--c-chip-hover`, pressed and while its list is open
/// `--c-chip-press` — read inside the block clear of the value and the corners, and on rows
/// 82 … 87 where the open button lies over the list's top rows; the value's ink in the
/// same place in all three, its digits centred on row 79; a wheel step leaves it pointed at.
#[test]
fn range_button_states() {
    let l = layout(DisplayRange::Db12);
    let b = l.range_button();
    assert_eq!(
        (b.x, b.y, b.width, b.height),
        (1187.0 - 53.0, 69.0, 45.0, 20.0)
    );
    let place = crate::menus::range::Place::new(REFERENCE_SIZE, &Regions::PRODUCT);
    assert_eq!(
        place.button, b,
        "the open button over its list is the same block"
    );
    // The columns 4 px in from each side: whole block pixels on every row 70 … 87 beside the
    // radius-7 corners (`RANGE_BUTTON_RADIUS`), clear of the value's ink.
    assert_eq!(crate::graph::draw::scales::RANGE_BUTTON_RADIUS, 7.0);
    let (left, right) = (b.x as u32 + 4, (b.x + b.width) as u32 - 5);
    for (mode, rest, pointed, pressed, ink) in [
        (Mode::Dark, 0x1F1F1F, 0x2A2A2A, 0x353535, 0xF2F2F2),
        (Mode::Light, 0xE8E3EE, 0xDDD6E6, 0xD2CADD, 0x1D1524),
    ] {
        let mut s = Shell::with(mode, EqSnapshot::default());
        let at_rest = s.draw_frame();
        s.point_to(b.center());
        let at_point = s.draw_frame();
        s.deliver(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
        });
        assert!(!s.app.range_menu().is_open());
        let after_wheel = s.draw_frame();
        s.point_to(b.center());
        s.press_release();
        assert!(s.app.range_menu().is_open(), "{mode:?}: the press opens");
        let open = s.draw_frame();
        for (img, want, what) in [
            (&at_rest, rest, "rest"),
            (&at_point, pointed, "pointed at"),
            (&after_wheel, pointed, "after a wheel step"),
            (&open, pressed, "open"),
        ] {
            for x in [left, right] {
                for y in [b.y as u32 + 2, 79, b.y as u32 + 18] {
                    assert_eq!(px(img, (x, y)), hex(want), "{mode:?} {what} at ({x}, {y})");
                }
            }
        }
        for y in 82..=87 {
            for x in [left, right] {
                assert_eq!(
                    px(&open, (x, y)),
                    hex(pressed),
                    "{mode:?} over the list ({x}, {y})"
                );
            }
        }
        // The wheel step changed the range: the open value is compared with the closed one at
        // that range (pointed at, before the press).
        let boxes = [&at_rest, &at_point, &after_wheel, &open].map(|i| ink_box(i, b, hex(ink)));
        assert_eq!(
            boxes[0], boxes[1],
            "{mode:?} rest and pointed at: same place"
        );
        assert_eq!(
            boxes[2], boxes[3],
            "{mode:?} pointed at and open: same place"
        );
        let (x0, x1, y0, y1) = boxes[0];
        assert!(
            x0 > left && x1 < right,
            "{mode:?} the value clear of the read columns"
        );
        // Ink rows y0 … y1 span y0 … y1 + 1: their middle on 79 (cap top 74.95, baseline 83.05).
        let centre = (y0 + y1 + 1) as f32 / 2.0;
        assert!(
            (centre - 79.0).abs() <= 0.5,
            "{mode:?} digits on row 79: {y0} … {y1}"
        );
    }
}

/// Auto-expand (as built): a dot dragged up at range 12 — the frame of the move whose gain
/// first passes 13.2 dB shows the range button reading `30 dB` (as range 30 chosen draws it),
/// the frame of the move before it `12 dB`: at once, no frame between.
#[test]
fn range_button_text_changes_at_once() {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[0] = BandSlot {
        used: true,
        params: BandParams {
            freq_hz: 1000.0,
            gain_db: 0.0,
            ..BandParams::default_for(Shape::Bell)
        },
        solo: false,
    };
    let l = layout(DisplayRange::Db12);
    let dot = Point::new(l.x_of_freq(1000.0) as f32, l.y_of_db(0.0) as f32);
    let drag = |s: &mut Shell, stop: Option<f32>| -> f32 {
        s.point_to(dot);
        s.deliver(mouse::Event::ButtonPressed(mouse::Button::Left));
        let mut y = dot.y;
        while stop.is_none_or(|end| y > end) {
            y -= 1.0;
            s.point_to(Point::new(dot.x, y));
            if stop.is_none() && s.app.state().drawn_range() == DisplayRange::Db30 {
                break;
            }
            assert!(y > 0.0, "never expanded");
        }
        y
    };
    let crossing = drag(&mut Shell::with(Mode::Dark, snapshot.clone()), None);
    let mut s = Shell::with(Mode::Dark, snapshot);
    drag(&mut s, Some(crossing + 1.0));
    let gain = |s: &Shell| s.app.state().snapshot.bands[0].params.gain_db;
    assert!(gain(&s) <= 13.2, "before: {}", gain(&s));
    assert_eq!(s.app.state().drawn_range(), DisplayRange::Db12);
    let before = s.draw_frame();
    s.point_to(Point::new(dot.x, crossing));
    assert!(gain(&s) > 13.2, "after: {}", gain(&s));
    assert_eq!(s.app.state().drawn_range(), DisplayRange::Db30);
    let after = s.draw_frame();
    let chosen = |range| {
        Shell::with(
            Mode::Dark,
            EqSnapshot {
                display_range: range,
                ..EqSnapshot::default()
            },
        )
        .draw_frame()
    };
    let block = |img: &[u8]| -> Vec<[u8; 3]> {
        let b = l.range_button();
        let (x, y) = (b.x as u32, b.y as u32);
        (y..y + b.height as u32)
            .flat_map(|r| (x..x + b.width as u32).map(move |c| (c, r)))
            .map(|p| px(img, p))
            .collect()
    };
    assert!(
        block(&before) == block(&chosen(DisplayRange::Db12)),
        "12 dB before"
    );
    assert!(
        block(&after) == block(&chosen(DisplayRange::Db30)),
        "30 dB at once"
    );
}

/// Rule C for part c: the range button's key (pointed at, its list open) clears canvas 4's
/// `range` cache when it changes and only then; `Display::range_open` is read by no `Cleared`
/// condition.
#[test]
fn button_key_clears_only_the_range_cache() {
    let layers = crate::graph::plot_layers::ReadoutLayers::default();
    let steps = [
        ((false, false), false),
        ((true, false), true),
        ((true, false), false),
        ((true, true), true),
        ((false, true), true),
        ((false, false), true),
    ];
    for (key, cleared) in steps {
        assert_eq!(layers.sync_button(key), cleared, "{key:?}");
    }
    let readouts = crate::graph::plot_layers::ReadoutLayers::default();
    let shut = crate::graph::Display::default();
    let open = crate::graph::Display {
        range_open: true,
        ..shut
    };
    assert_eq!(readouts.sync(&shut), crate::graph::Cleared::default());
    assert_eq!(readouts.sync(&open), crate::graph::Cleared::default());
    assert_eq!(readouts.sync(&shut), crate::graph::Cleared::default());
}

/// Channel distance, the largest of the three.
fn dist(c: [u8; 3], to: [u8; 3]) -> i32 {
    c.iter()
        .zip(to)
        .map(|(&a, b)| (i32::from(a) - i32::from(b)).abs())
        .max()
        .unwrap_or(0)
}

/// Whether the readout's `plate` is drawn over a grid line in `img`: at row H − 2 (710, under the
/// text) on the first vertical line inside the plate (5 px clear of its corners) that `bare` (no
/// readout) shows off the plot's colour; `None` if no line lies there.
fn plate_over_line(
    l: &Layout,
    img: &[u8],
    bare: &[u8],
    plate: Rectangle,
    plot: u32,
) -> Option<bool> {
    let line = l
        .vertical_lines()
        .map(|v| crate::graph::draw::grid::line_pixel(v.x) as u32)
        .filter(|&c| c as f32 > plate.x + 5.0 && (c as f32) < plate.x + plate.width - 5.0)
        .find(|&c| px(bare, (c, 710)) != hex(plot))?;
    Some(px(img, (line, 710)) == hex(plot))
}

/// The readout's place at pointer x 41, 600 and W − 42 (1145): the text centred at x − 1.25, its
/// plate the whole-px advance + 2 × 5 (49 + 10 at x 41 and 600, 53 + 10 for the five-digit text
/// at 1145), rows 698 … 712, unsnapped and unclamped; the product's plate form r 4. Drawn, dark
/// and light, at x 600 off every dot: the text's ink on rows H − 12 … H − 5 (its baseline the
/// labels', H − 4.5) centred on 598.75, its peak `--c-ink`; the plate in `--c-plot` over a grid
/// line that crosses its rows below the text.
#[test]
fn readout_plate() {
    use crate::graph::draw::readout::{LEFT_OF_POINTER, PLATE_RADIUS, place};
    let l = layout(DisplayRange::Db12);
    assert_eq!((LEFT_OF_POINTER, PLATE_RADIUS), (1.25, 4.0));
    for (x, centre, left, right) in [
        (41.0, 39.75, 10.25, 69.25),
        (600.0, 598.75, 569.25, 628.25),
        (1145.0, 1143.75, 1112.25, 1175.25),
    ] {
        let (content, c, plate) = place(&l, x).expect("shown");
        assert_eq!(c, centre, "x {x} ({content})");
        let edges = (plate.x, plate.x + plate.width);
        assert_eq!(edges, (left, right), "x {x} ({content})");
        assert_eq!((plate.y, plate.height), (698.0, 14.0), "x {x}");
    }
    assert_eq!(1187.0 - 11.75, 1175.25, "to W − 11.75");

    let (_, _, plate) = place(&l, 600.0).expect("shown");
    let y = l.y_of_db(-7.5) as f32;
    for (mode, ink, plot) in [
        (Mode::Dark, 0xF2F2F2, 0x0B0B0B),
        (Mode::Light, 0x1D1524, 0xFFFFFF),
    ] {
        let mut s = Shell::with(mode, EqSnapshot::default());
        let without = s.draw_frame();
        s.point_to(Point::new(600.0, y));
        assert_eq!(s.app.state().hover.and_then(|h| h.readout_x), Some(600.0));
        let with = s.draw_frame();
        let cols = plate.x.ceil() as u32..(plate.x + plate.width) as u32;
        let inked: Vec<(u32, u32)> = (698..712)
            .flat_map(|r| cols.clone().map(move |c| (c, r)))
            .filter(|&p| dist(px(&with, p), hex(ink)) < dist(px(&with, p), hex(plot)))
            .collect();
        let rows = inked.iter().map(|p| p.1);
        let (y0, y1) = (rows.clone().min(), rows.max());
        assert_eq!((y0, y1), (Some(700), Some(707)), "{mode:?}: ink rows");
        let xs = inked.iter().map(|p| p.0);
        let (x0, x1) = (xs.clone().min().unwrap_or(0), xs.max().unwrap_or(0));
        let mid = (x0 + x1 + 1) as f32 / 2.0;
        assert!((mid - 598.75).abs() <= 1.0, "{mode:?}: ink {x0} … {x1}");
        let peak = inked.iter().map(|&p| dist(px(&with, p), hex(ink))).min();
        assert!(
            peak.is_some_and(|d| d <= 2),
            "{mode:?}: peak ink {peak:?} levels off"
        );
        let over = plate_over_line(&l, &with, &without, plate, plot);
        assert_eq!(over, Some(true), "{mode:?}: the plate over a grid line");
    }
}

/// The readout's place rule through the app (the times are the function's): shown at once
/// above the strip in its columns x 41 … W − 42 (its plate over the grid line under it), hidden
/// at x 40 and W − 41 and on the label strip (that line drawn), and outside the window; kept
/// through a held press on the empty display.
#[test]
fn hover_readout_shown_and_hidden_by_place() {
    use crate::graph::draw::readout::place;
    let l = layout(DisplayRange::Db12);
    let mut s = Shell::with(Mode::Dark, EqSnapshot::default());
    let bare = s.draw_frame();
    let y = l.y_of_db(-7.5) as f32;
    let strip = l.label_strip();
    let shown = |s: &Shell| s.app.state().hover.and_then(|h| h.readout_x);
    // (pointer, the column whose plate is read, shown)
    for (x, at_y, column, want) in [
        (600.0, y, 600.0, true),
        (41.0, y, 41.0, true),
        (1145.0, y, 1145.0, true),
        (40.0, y, 41.0, false),
        (1146.0, y, 1145.0, false),
        (600.0, strip.y + 1.0, 600.0, false),
        (600.0, y, 600.0, true),
    ] {
        s.point_to(Point::new(x, at_y));
        assert_eq!(shown(&s), want.then_some(f64::from(x)), "({x}, {at_y})");
        let (_, _, plate) = place(&l, column).expect("a plate there");
        let img = s.draw_frame();
        if let Some(over) = plate_over_line(&l, &img, &bare, plate, 0x0B0B0B) {
            assert_eq!(over, want, "({x}, {at_y}): the plate drawn");
        }
    }
    s.deliver(mouse::Event::ButtonPressed(mouse::Button::Left));
    assert_eq!(shown(&s), Some(600.0), "held");
    s.deliver(mouse::Event::ButtonReleased(mouse::Button::Left));
    s.deliver(mouse::Event::CursorLeft);
    assert_eq!(shown(&s), None, "outside");
}

/// The part's state renders for the design audit, dark and light: the range button at rest,
/// pointed at and open over its list; the hover readout at pointer x 41, 600 and W − 42.
#[cfg(feature = "render")]
#[test]
#[ignore = "writes renders: SCALES_C_RENDERS=<dir> cargo test --features render -- --ignored"]
fn range_button_and_readout_state_renders() {
    use crate::scenes::render::{Rendered, encode_png, write_png};
    let Some(dir) = std::env::var_os("SCALES_C_RENDERS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let l = layout(DisplayRange::Db12);
    let (button, y) = (l.range_button().center(), l.y_of_db(-7.5) as f32);
    for (mode, name) in [(Mode::Dark, "dark"), (Mode::Light, "light")] {
        let mut shots = Vec::new();
        let mut s = Shell::with(mode, EqSnapshot::default());
        shots.push(("range-rest", s.draw_frame()));
        s.point_to(button);
        shots.push(("range-pointed", s.draw_frame()));
        s.press_release();
        shots.push(("range-open", s.draw_frame()));
        for x in [41.0, 600.0, 1145.0] {
            let mut s = Shell::with(mode, EqSnapshot::default());
            s.point_to(Point::new(x, y));
            shots.push((
                ["readout-x41", "readout-x600", "readout-x1145"]
                    [usize::from(x > 41.0) + usize::from(x > 600.0)],
                s.draw_frame(),
            ));
        }
        for (what, rgba) in shots {
            let image = Rendered {
                width: REFERENCE_SIZE.width as u32,
                height: REFERENCE_SIZE.height as u32,
                rgba,
            };
            let png = encode_png(&image).expect("png");
            write_png(&dir.join(format!("{what}-{name}.png")), &png).expect("write");
        }
    }
}

/// A Bell at `hz`, `gain_db` (Q 1), used, unselected.
fn bell_at(hz: f64, gain_db: f64) -> BandSlot {
    BandSlot {
        used: true,
        params: BandParams {
            freq_hz: hz,
            gain_db,
            q: 1.0,
            ..BandParams::default_for(Shape::Bell)
        },
        solo: false,
    }
}

/// The pixels of a dot's body (within `DOT_RADIUS` − 1 of its centre `c`) that lie inside the
/// rectangle `r` clear of its four `corner` × `corner` corner squares (where the plot shows
/// past a rounded corner).
fn body_in(c: Point, r: Rectangle, corner: f32) -> Vec<(u32, u32)> {
    let reach = crate::theme::DOT_RADIUS - 1.0;
    let inside = |x: f32, y: f32| {
        let (x0, x1, y0, y1) = (r.x, r.x + r.width, r.y, r.y + r.height);
        let in_x = x >= x0 && x < x1;
        let in_y = y >= y0 && y < y1;
        let near_x = x < x0 + corner || x >= x1 - corner;
        let near_y = y < y0 + corner || y >= y1 - corner;
        in_x && in_y && !(near_x && near_y)
    };
    let (cx, cy) = (c.x.round() as i32, c.y.round() as i32);
    let span = reach.ceil() as i32 + 1;
    let mut out = Vec::new();
    for y in cy - span..=cy + span {
        for x in cx - span..=cx + span {
            let (px_c, py_c) = (x as f32 + 0.5, y as f32 + 0.5);
            let near = (px_c - c.x).hypot(py_c - c.y) <= reach;
            if near && inside(px_c, py_c) {
                out.push((x as u32, y as u32));
            }
        }
    }
    out
}

/// The dot at 30 kHz, +12 dB at range 12 — centre (W − 43.73, 79), 9.27 px inside the range
/// button's left edge on its rows 69 … 88 — and the button's place at 1187 × 712.
fn dot_on_the_button() -> (EqSnapshot, Point, Rectangle) {
    let l = layout(DisplayRange::Db12);
    let c = Point::new(l.x_of_freq(30_000.0) as f32, l.y_of_db(12.0) as f32);
    assert!(
        (c.x - (1187.0 - 43.73)).abs() < 0.01,
        "30 kHz at W − 43.73: {}",
        c.x
    );
    assert_eq!(c.y, 79.0, "+12 dB on row 79 at range 12");
    let button = l.range_button();
    assert_eq!(
        (button.x, button.y, button.width, button.height),
        (1187.0 - 53.0, 69.0, 45.0, 20.0)
    );
    let mut snapshot = EqSnapshot {
        display_range: DisplayRange::Db12,
        ..EqSnapshot::default()
    };
    snapshot.bands[0] = bell_at(30_000.0, 12.0);
    (snapshot, c, button)
}

/// Draw order R4, the list closed: a dot on the range button's rows is drawn
/// above the button. Every pixel of its body over the button (clear of the radius-7 corners)
/// differs from the same frame without the band, in both modes; with the band absent those
/// pixels are the button's (its rest colour, or the `12 dB` value's ink where it lies).
#[test]
fn dd_130c_dot_above_the_closed_range_button() {
    let (snapshot, c, button) = dot_on_the_button();
    let corner = crate::graph::draw::scales::RANGE_BUTTON_RADIUS;
    let body = body_in(c, button, corner);
    assert!(
        body.len() >= 60,
        "{} body pixels over the button",
        body.len()
    );
    for (mode, rest) in [(Mode::Dark, 0x1F1F1F), (Mode::Light, 0xE8E3EE)] {
        let empty = EqSnapshot {
            display_range: DisplayRange::Db12,
            ..EqSnapshot::default()
        };
        let bare = Shell::with(mode, empty).draw_frame();
        let mut s = Shell::with(mode, snapshot.clone());
        assert!(!s.app.range_menu().is_open());
        let img = s.draw_frame();
        let face = body.iter().filter(|&&p| px(&bare, p) == hex(rest)).count();
        assert!(
            face >= 30,
            "{mode:?}: {face} body pixels on the button's face"
        );
        for &p in &body {
            assert_ne!(px(&img, p), px(&bare, p), "{mode:?}: the dot at {p:?}");
        }
    }
}

/// Draw order R4, the list open: the button (part of its open menu) and the list are
/// drawn above the dots. The same dot as [`dd_130c_dot_above_the_closed_range_button`]: with
/// the list opened by a press on the button's centre (13.2 px from the dot, outside its grab
/// reach), every pixel of its body over the open button is the frame's without the band — the
/// button's pressed face or its value's ink —, and so is every pixel of a second dot at the open
/// list's centre.
#[test]
fn dd_131_open_range_button_and_list_above_the_dots() {
    let (mut snapshot, c, button) = dot_on_the_button();
    let l = layout(DisplayRange::Db12);
    let place = crate::menus::range::Place::new(REFERENCE_SIZE, &Regions::PRODUCT);
    assert_eq!(place.button, button);
    let list = place.outer;
    let mid = Point::new(list.center_x(), list.center_y());
    let hz = l.freq_of_x(f64::from(mid.x));
    let db = l.db_of_y(f64::from(mid.y));
    snapshot.bands[1] = bell_at(hz, db);
    let c2 = Point::new(l.x_of_freq(hz) as f32, l.y_of_db(db) as f32);
    let corner = crate::graph::draw::scales::RANGE_BUTTON_RADIUS;
    let on_button = body_in(c, button, corner);
    let on_list = body_in(c2, list, corner);
    assert!(
        on_button.len() >= 60,
        "{} pixels over the button",
        on_button.len()
    );
    assert!(
        on_list.len() >= 60,
        "{} pixels over the list",
        on_list.len()
    );
    let press = Point::new(button.center_x(), button.center_y());
    assert!(
        (press.x - c.x).hypot(press.y - c.y) > 10.76,
        "outside the dot's reach"
    );
    for (mode, pressed) in [(Mode::Dark, 0x353535), (Mode::Light, 0xD2CADD)] {
        let open = |snapshot: EqSnapshot| {
            let mut s = Shell::with(mode, snapshot);
            s.point_to(press);
            s.press_release();
            assert!(s.app.range_menu().is_open(), "{mode:?}: the press opens");
            s.draw_frame()
        };
        let empty = EqSnapshot {
            display_range: DisplayRange::Db12,
            ..EqSnapshot::default()
        };
        let (bare, img) = (open(empty), open(snapshot.clone()));
        let face = on_button
            .iter()
            .filter(|&&p| px(&bare, p) == hex(pressed))
            .count();
        assert!(
            face >= 30,
            "{mode:?}: {face} body pixels on the open button's face"
        );
        for &p in &on_button {
            assert_eq!(
                px(&img, p),
                px(&bare, p),
                "{mode:?}: no dot over the button at {p:?}"
            );
        }
        for &p in &on_list {
            assert_eq!(
                px(&img, p),
                px(&bare, p),
                "{mode:?}: no dot over the list at {p:?}"
            );
        }
    }
}
