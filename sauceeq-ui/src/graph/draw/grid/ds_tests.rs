//! The grid and the range: one clause test each, its expected values
//! the clause's numbers, every pixel on the product layout found through `Layout`, never a
//! literal place.
//!
//! Colours (slice table A1): the plot (11, 11, 11) dark, (255, 255, 255) light;
//! `--c-grid-minor` (20, 20, 20) / (240, 237, 243); `--c-grid-major` (30, 30, 30) /
//! (227, 222, 233); `--c-grid-zero` (53, 53, 53) / (204, 196, 214); `--c-grid-near` (46, 46, 46) /
//! (211, 204, 220). The near tint at d is `near` · (1 − d / 100) + `minor` · d / 100 a channel:
//! dark 46 at d 0, 33 at 50, 20.26 at 99, the minor line's 20 at 100 (the clause's own numbers).

use std::sync::Arc;
use std::time::Instant;

use iced::advanced::clipboard;
use iced::advanced::renderer::{Headless, Style};
use iced::theme::Base;
use iced::{Event, Point, Renderer, Size, Theme, mouse, window};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;

use super::*;
use crate::app::SauceApp;
use crate::backend::{DisplayRange, EqSnapshot, MockBackend};
use crate::graph::draw::grid;
use crate::graph::layout::{AnalyzerRange, FreqView};
use crate::regions::Regions;
use crate::scenes::render::{Backend, Rendered, render_in};
use crate::scenes::{REFERENCE_SIZE, Scene, SceneState};
use crate::theme::Mode;

type Rgb = [u8; 3];

/// One mode's grid colours (the module's table).
struct Tones {
    mode: Mode,
    plot: Rgb,
    minor: Rgb,
    major: Rgb,
    zero: Rgb,
    near: Rgb,
}

const DARK: Tones = Tones {
    mode: Mode::Dark,
    plot: [11, 11, 11],
    minor: [20, 20, 20],
    major: [30, 30, 30],
    zero: [53, 53, 53],
    near: [46, 46, 46],
};

const LIGHT: Tones = Tones {
    mode: Mode::Light,
    plot: [255, 255, 255],
    minor: [240, 237, 243],
    major: [227, 222, 233],
    zero: [204, 196, 214],
    near: [211, 204, 220],
};

const MODES: [Tones; 2] = [DARK, LIGHT];

/// The product layout of the reference window at `range`, full view.
fn layout(range: DisplayRange) -> Layout {
    Layout::new(REFERENCE_SIZE, &Regions::PRODUCT, range, FreqView::full())
}

/// The pixel column or row of coordinate `v` ([`line_pixel`]).
fn cell(v: f64) -> u32 {
    line_pixel(v) as u32
}

fn px(rgba: &[u8], width: u32, (x, y): (u32, u32)) -> Rgb {
    let i = ((y * width + x) * 4) as usize;
    [rgba[i], rgba[i + 1], rgba[i + 2]]
}

/// Whether `got` is `want` to ± 1 level a channel (`want` unrounded).
fn within_1(got: Rgb, want: [f32; 3]) -> bool {
    got.iter()
        .zip(want)
        .all(|(&g, w)| (f32::from(g) - w).abs() <= 1.0)
}

fn float(c: Rgb) -> [f32; 3] {
    c.map(f32::from)
}

/// The near tint over a minor line at d px (the module's mix).
fn tinted(t: &Tones, d: f32) -> [f32; 3] {
    let a = 1.0 - d / 100.0;
    std::array::from_fn(|i| f32::from(t.near[i]) * a + f32::from(t.minor[i]) * (1.0 - a))
}

/// The product scene of `snapshot` at `scale`, the pointer outside the window.
fn scene(snapshot: EqSnapshot, scale: f32) -> Scene {
    Scene {
        id: "grid-probe",
        size: REFERENCE_SIZE,
        scale,
        state: SceneState {
            snapshot,
            ..SceneState::default()
        },
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

fn empty(range: DisplayRange) -> EqSnapshot {
    EqSnapshot {
        display_range: range,
        ..EqSnapshot::default()
    }
}

fn shot(scene: &Scene, mode: Mode) -> Rendered {
    render_in(scene, Backend::TinySkia, mode).expect("render")
}

/// A row clear of every gain line, the curves of an empty display and BELL1 (+6 dB), and the
/// labels: midway between the −6 and −9 dB lines at range 12.
fn probe_row(l: &Layout) -> u32 {
    cell(l.y_of_db(-7.5))
}

/// The probe row of a line at `x`: [`probe_row`], or for a line under the meter (the 10 Hz
/// line's column 16.09 in the full view) a row above it. A2P-02 put the meter's groove (x 4 … 24
/// from row 75) and its readout block (x 1 … 31 × 58 … 73) over those columns on [`probe_row`],
/// so such a line is read midway between the plot's top and the block's, where the column is
/// the grid's alone.
fn probe_row_at(l: &Layout, x: f64) -> u32 {
    let block = l.meter_readout_block();
    if x < f64::from(block.x + block.width) {
        cell((f64::from(l.plot().y) + f64::from(block.y)) / 2.0)
    } else {
        probe_row(l)
    }
}

/// The app on the product layout driven through iced as the plug-in window's shell drives it
/// (the smoke tests' rig, cut down): build, update with the event, each message to the app.
struct Shell {
    app: SauceApp,
    renderer: Renderer,
    cache: Cache,
    cursor: mouse::Cursor,
}

impl Shell {
    fn new(mode: Mode) -> Self {
        Self::with(mode, empty(DisplayRange::Db12))
    }

    fn with(mode: Mode, snapshot: EqSnapshot) -> Self {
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

    fn deliver(&mut self, event: mouse::Event) {
        if let mouse::Event::CursorMoved { position } = event {
            self.cursor = mouse::Cursor::Available(position);
        }
        self.dispatch(Event::Mouse(event));
    }

    fn point_to(&mut self, x: f32, y: f32) {
        self.deliver(mouse::Event::CursorMoved {
            position: Point::new(x, y),
        });
    }

    fn dispatch(&mut self, event: Event) {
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
        for message in messages {
            self.app.update(message);
        }
    }

    /// The shell's draw: a `RedrawRequested` pass, `draw`, screenshot (rgba, 1187 px wide).
    fn draw_frame(&mut self) -> Vec<u8> {
        let cache = std::mem::take(&mut self.cache);
        let mut ui =
            UserInterface::build(self.app.view(), REFERENCE_SIZE, cache, &mut self.renderer);
        let mut messages = Vec::new();
        let redraw = [Event::Window(
            window::Event::RedrawRequested(Instant::now()),
        )];
        let r = &mut self.renderer;
        let _ = ui.update(&redraw, self.cursor, r, &mut clipboard::Null, &mut messages);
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

/// The 200 Hz line's column (a minor line) and the 100 Hz line's (a decade line) at range 12.
fn columns(l: &Layout) -> (f64, f64) {
    let at = |hz: f64| {
        let line = l
            .vertical_lines()
            .find(|v| v.freq_hz == hz)
            .expect("a line");
        (line.weight > 1.0, f64::from(line_pixel(line.x)))
    };
    let ((minor_is_decade, minor), (decade_is_decade, decade)) = (at(200.0), at(100.0));
    assert!(
        !minor_is_decade && decade_is_decade,
        "200 Hz minor, 100 Hz decade"
    );
    (minor, decade)
}

#[test]
fn near_alpha_falls_linearly_over_100_px() {
    assert_eq!(near_alpha(0.0), Some(1.0));
    assert_eq!(near_alpha(50.0), Some(0.5));
    assert_eq!(near_alpha(-50.0), Some(0.5));
    let a99 = near_alpha(99.0).expect("inside the reach");
    assert!((a99 - 0.01).abs() < 1e-6, "{a99}");
    assert_eq!(near_alpha(100.0), None, "the reach is 100 px");
    assert_eq!(near_alpha(140.0), None);
    assert_eq!(pointer_column(300.7), 300.0);
}

/// The near tint through the app: the pointer on the plot's +9 dB row, d 0, 50, 99 and 100 px right of
/// the 200 Hz line's column; on the probe row the line reads the near tint's mix of `--c-grid-near`
/// over `--c-grid-minor` (dark 46, 33, 20.26, 20), the 100 Hz decade line with the pointer on it
/// keeps `--c-grid-major`; after a `CursorLeft` the frame is the one before the pointer came.
#[test]
fn grid_near_tint() {
    let l = layout(DisplayRange::Db12);
    let (minor, decade) = columns(&l);
    let (row, at_row) = (probe_row(&l), l.y_of_db(9.0) as f32);
    let w = REFERENCE_SIZE.width as u32;
    for t in MODES {
        crate::theme::in_mode(t.mode, || {
            let mut shell = Shell::new(t.mode);
            let before = shell.draw_frame();
            assert_eq!(
                px(&before, w, (minor as u32, row)),
                t.minor,
                "{:?} at rest",
                t.mode
            );
            for d in [0.0_f32, 50.0, 99.0, 100.0] {
                shell.point_to(minor as f32 + d + 0.5, at_row);
                assert!(shell.app.state().hover.is_some(), "the pointer on the plot");
                let got = px(&shell.draw_frame(), w, (minor as u32, row));
                let want = if d < 100.0 {
                    tinted(&t, d)
                } else {
                    float(t.minor)
                };
                assert!(
                    within_1(got, want),
                    "{:?} d {d}: {got:?}, want {want:?}",
                    t.mode
                );
            }
            shell.point_to(decade as f32 + 0.5, at_row);
            let got = px(&shell.draw_frame(), w, (decade as u32, row));
            assert_eq!(got, t.major, "{:?}: a decade line keeps its colour", t.mode);
            shell.point_to(minor as f32 + 0.5, at_row);
            shell.deliver(mouse::Event::CursorLeft);
            assert_eq!(shell.app.state().hover, None);
            let after = shell.draw_frame();
            assert_eq!(
                px(&after, w, (minor as u32, row)),
                t.minor,
                "{:?} left",
                t.mode
            );
            assert!(
                after == before,
                "{:?}: no tint after the pointer left",
                t.mode
            );
        });
    }
}

/// How far right of the 200 Hz line the menu tests put the pointer, px (inside the reach, so the
/// line is tinted; the menu, opening right of the pointer, stays off the line).
const MENU_D: f32 = 30.0;

/// The dark shell with the pointer `MENU_D` px right of the 200 Hz line on the +9 dB row and a
/// right click there: the plot's menu open at the pointer. Returns the shell, the line's column,
/// the probe row and the open menu's box (found with the layer's own placement and measure).
fn menu_open() -> (Shell, u32, u32, iced::Rectangle) {
    use crate::menus::context::{Laid, Place, items};
    let l = layout(DisplayRange::Db12);
    let (minor, _) = columns(&l);
    let (row, at_row) = (probe_row(&l), l.y_of_db(9.0) as f32);
    let mut shell = Shell::new(Mode::Dark);
    shell.point_to(minor as f32 + MENU_D + 0.5, at_row);
    shell.deliver(mouse::Event::ButtonPressed(mouse::Button::Right));
    shell.deliver(mouse::Event::ButtonReleased(mouse::Button::Right));
    let open = shell
        .app
        .context_menu()
        .current()
        .expect("the menu is open");
    let rows = items::rows(shell.app.state(), open.target);
    let laid = Laid::on(&rows, shell.app.regions());
    let menu = Place::new(open.at, &laid, None, REFERENCE_SIZE).outer;
    let probe = Point::new(minor as f32 + 0.5, row as f32 + 0.5);
    assert!(!menu.contains(probe), "the probe pixel beside the menu");
    (shell, minor as u32, row, menu)
}

/// The near tint during a held lasso: the pointer is over the plot and not over a block,
/// so the tint shows — with one band (a lasso needs one: a 0 dB Bell at 5 kHz, far
/// right), a press on the empty plot 60 px right of the 200 Hz line on the +3 dB row, dragged up
/// and left in steps onto the line (d 0) on the +9 dB row and held: the line reads the tint at
/// d 0 on the probe row, below the lasso's rectangle.
#[test]
fn tint_while_lasso_held() {
    let l = layout(DisplayRange::Db12);
    let (minor, _) = columns(&l);
    let row = probe_row(&l);
    let (from, to) = (
        (minor as f32 + 60.5, l.y_of_db(3.0) as f32),
        (minor as f32 + 0.5, l.y_of_db(9.0) as f32),
    );
    let w = REFERENCE_SIZE.width as u32;
    let mut snapshot = empty(DisplayRange::Db12);
    let params = sauceeq_dsp::band::BandParams {
        freq_hz: 5000.0,
        ..sauceeq_dsp::band::BandParams::default()
    };
    snapshot.bands[0] = crate::backend::BandSlot {
        used: true,
        params,
        solo: false,
    };
    crate::theme::in_mode(Mode::Dark, || {
        let mut shell = Shell::with(Mode::Dark, snapshot);
        shell.point_to(from.0, from.1);
        shell.deliver(mouse::Event::ButtonPressed(mouse::Button::Left));
        for i in 1..=10u8 {
            let t = f32::from(i) / 10.0;
            shell.point_to(
                (from.0 + (to.0 - from.0) * t).round() + 0.5,
                (from.1 + (to.1 - from.1) * t).round(),
            );
        }
        assert!(shell.app.state().lasso.is_some(), "a lasso is held");
        let got = px(&shell.draw_frame(), w, (minor as u32, row));
        let want = tinted(&DARK, 0.0);
        assert!(within_1(got, want), "held lasso: {got:?}, want {want:?}");
    });
}

/// The minor line nearest the pointer at window x `x` on `l` (its column) and its distance `d`
/// from the pointer's column, px, as the tint measures it (`pointer_column`); the 10 Hz line is
/// left out (drawn minor by the build, `ten_hz_line_is_major`).
fn nearest_minor(l: &Layout, x: f32) -> (u32, f32) {
    let pointer = pointer_column(x);
    let (column, d) = l
        .vertical_lines()
        .filter(|v| v.weight <= 1.0 && v.freq_hz != 10.0)
        .map(|v| line_pixel(v.x))
        .map(|c| (c, (c - pointer).abs()))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .expect("a minor line");
    (column as u32, d)
}

/// The dark shell's minor line on `column` read on the probe row with the pointer moved to `at`:
/// the tint at `d` = the line's distance from the pointer's column, within one level.
fn assert_tint_at(shell: &mut Shell, at: Point, column: u32, what: &str) {
    let l = layout(DisplayRange::Db12);
    let d = (column as f32 - pointer_column(at.x)).abs();
    assert!(d < NEAR_REACH_PX, "{what}: the line within the reach ({d})");
    shell.point_to(at.x, at.y);
    let w = REFERENCE_SIZE.width as u32;
    let got = px(&shell.draw_frame(), w, (column, probe_row(&l)));
    let want = tinted(&DARK, d);
    assert!(
        within_1(got, want),
        "{what}: {got:?}, want {want:?} (d {d})"
    );
}

/// The near tint over the label strip ("the label strip and the corners included"): the pointer
/// on the frequency-label strip's centre row (`Layout::label_strip`), 30 px right
/// of the 200 Hz line — the machine shows nothing there (no hover) and the line reads the tint at
/// d 30 on the probe row.
#[test]
fn tint_over_label_strip() {
    let l = layout(DisplayRange::Db12);
    let (minor, _) = columns(&l);
    let strip = l.label_strip();
    crate::theme::in_mode(Mode::Dark, || {
        let mut shell = Shell::new(Mode::Dark);
        let at = Point::new(minor as f32 + MENU_D + 0.5, strip.center_y());
        shell.point_to(at.x, at.y);
        assert_eq!(shell.app.state().hover, None, "the strip: no hover");
        assert_tint_at(&mut shell, at, minor as u32, "over the label strip");
    });
}

/// The near tint in the corners ("the corners included"): the pointer in the plot rectangle's top-left and
/// bottom-left corner cells (`Layout::plot`) — the nearest minor line reads the tint at its
/// distance; the 15 Hz line is within the reach of both.
#[test]
fn tint_in_a_corner() {
    let l = layout(DisplayRange::Db12);
    let plot = l.plot();
    crate::theme::in_mode(Mode::Dark, || {
        let mut shell = Shell::new(Mode::Dark);
        let top_left = Point::new(plot.x + 0.5, plot.y + 0.5);
        let fifteen = nearest_minor(&l, top_left.x).0;
        assert_tint_at(&mut shell, top_left, fifteen, "top-left corner");
        let bottom_left = Point::new(plot.x + 0.5, plot.y + plot.height - 0.5);
        assert_tint_at(&mut shell, bottom_left, fifteen, "bottom-left corner");
    });
}

/// The near tint over the plot's last row (`Layout::plot`'s bottom cell; the machine's
/// `Target::Control`, no hover), 30 px right of the 200 Hz line: the tint at d 30.
#[test]
fn tint_on_the_last_row() {
    let l = layout(DisplayRange::Db12);
    let (minor, _) = columns(&l);
    let plot = l.plot();
    crate::theme::in_mode(Mode::Dark, || {
        let mut shell = Shell::new(Mode::Dark);
        let at = Point::new(minor as f32 + MENU_D + 0.5, plot.y + plot.height - 0.5);
        shell.point_to(at.x, at.y);
        assert_eq!(shell.app.state().hover, None, "the last row: no hover");
        assert_tint_at(&mut shell, at, minor as u32, "on the last row");
    });
}

/// The near tint during a held scale drag: a press on the label strip 30 px right of the
/// 200 Hz line, dragged up and right in steps and held — the view has changed (the drag is live)
/// and the 200 Hz line of the new view reads the tint at its distance from the pointer.
#[test]
fn tint_during_scale_drag() {
    let l = layout(DisplayRange::Db12);
    let (minor, _) = columns(&l);
    let strip = l.label_strip();
    let from = Point::new(minor as f32 + MENU_D + 0.5, strip.center_y());
    crate::theme::in_mode(Mode::Dark, || {
        let mut shell = Shell::new(Mode::Dark);
        shell.point_to(from.x, from.y);
        shell.deliver(mouse::Event::ButtonPressed(mouse::Button::Left));
        for i in 1..=10u8 {
            let i = f32::from(i);
            shell.point_to(from.x + 3.0 * i, from.y - 4.0 * i);
        }
        let at = Point::new(from.x + 30.0, from.y - 40.0);
        let view = shell.app.state().view;
        assert_ne!(view, FreqView::full(), "the scale drag is live");
        let held = Layout::new(REFERENCE_SIZE, &Regions::PRODUCT, DisplayRange::Db12, view);
        let column = columns(&held).0;
        let d = (column as f32 - pointer_column(at.x)).abs();
        assert!(d < NEAR_REACH_PX, "the 200 Hz line within the reach ({d})");
        let w = REFERENCE_SIZE.width as u32;
        let got = px(&shell.draw_frame(), w, (column as u32, probe_row(&held)));
        let want = tinted(&DARK, d);
        assert!(
            within_1(got, want),
            "held scale drag: {got:?}, want {want:?} (d {d})"
        );
    });
}

/// No near tint over a block ("not over a block that lies above the plot there (band controls …)"):
/// one 0 dB Bell at 1 kHz, selected, so the band-controls block shows over the plot. The pointer
/// on the plot 10 px above the block (`panel::widget::origin` + the regions' bare point's x): the
/// nearest minor line reads the tint; moved onto the block's bare point (`panel_bare_point`): the
/// same line reads `--c-grid-minor` on the +7.5 dB row, above the block.
#[test]
fn no_tint_over_the_band_controls() {
    let l = layout(DisplayRange::Db12);
    let row = cell(l.y_of_db(7.5));
    let mut snapshot = empty(DisplayRange::Db12);
    snapshot.bands[0] = crate::backend::BandSlot {
        used: true,
        params: sauceeq_dsp::band::BandParams {
            freq_hz: 1000.0,
            ..sauceeq_dsp::band::BandParams::default()
        },
        solo: false,
    };
    crate::theme::in_mode(Mode::Dark, || {
        let mut shell = Shell::with(Mode::Dark, snapshot);
        let band = sauceeq_dsp::band::BandId::new(0).expect("band 1");
        shell.app.state_mut().select_only(band);
        let model = crate::panel::Model::of(shell.app.state()).expect("the block shows");
        let regions = &Regions::PRODUCT;
        let o = crate::panel::widget::origin(&model, REFERENCE_SIZE, regions).expect("fits");
        let on_block = o + regions.panel_bare_point;
        assert!((row as f32) < o.y, "the probe row above the block");
        let (column, d) = nearest_minor(&l, on_block.x);
        assert!(d < NEAR_REACH_PX, "a minor line within the reach ({d})");
        let w = REFERENCE_SIZE.width as u32;
        shell.point_to(on_block.x, o.y - 10.0);
        let got = px(&shell.draw_frame(), w, (column, row));
        let want = tinted(&DARK, d);
        assert!(
            within_1(got, want),
            "above the block: {got:?}, want {want:?}"
        );
        shell.point_to(on_block.x, on_block.y);
        let got = px(&shell.draw_frame(), w, (column, row));
        assert_eq!(got, DARK.minor, "over the band controls: no tint");
    });
}

/// The near tint only "while the pointer is over the plot rectangle": the band canvas spans the top bar
/// beneath it, but the bar is not the plot. The pointer on the plot's top row 30 px right of the
/// 200 Hz line: the tint at d 30; moved straight up to the bar's middle row (above
/// `Layout::plot`): the line reads `--c-grid-minor`.
#[test]
fn no_tint_over_the_top_bar() {
    let l = layout(DisplayRange::Db12);
    let (minor, _) = columns(&l);
    let plot = l.plot();
    assert!(plot.y >= 2.0, "a bar above the plot on the product layout");
    crate::theme::in_mode(Mode::Dark, || {
        let mut shell = Shell::new(Mode::Dark);
        let x = minor as f32 + MENU_D + 0.5;
        let top_row = Point::new(x, plot.y + 0.5);
        assert_tint_at(&mut shell, top_row, minor as u32, "the plot's top row");
        shell.point_to(x, plot.y / 2.0);
        let w = REFERENCE_SIZE.width as u32;
        let got = px(&shell.draw_frame(), w, (minor as u32, probe_row(&l)));
        assert_eq!(got, DARK.minor, "over the top bar: no tint");
    });
}

/// A key press of `named`, no modifiers (as the smoke tests' `key_event`).
fn key(named: iced::keyboard::key::Named) -> Event {
    use iced::keyboard::{self, key};
    let k = keyboard::Key::Named(named);
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: k.clone(),
        modified_key: k,
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: None,
        repeat: false,
    })
}

/// No near tint with the right-click menu open: the menu
/// takes every move, so the plot has no moves and a tint could not follow the pointer — none
/// while it is open. The pointer where it opened the menu (`MENU_D` px right of the 200 Hz line,
/// over the plot beside the menu), then moved 2 · `MENU_D` px right of the line (still beside it):
/// the line reads `--c-grid-minor` both times. Escape closes the menu: still no tint before a move
/// (the display last saw the pointer where the menu opened); a move to `MENU_D` / 2 px right of
/// the line on the +9 dB row: the tint at that column (d 15).
#[test]
fn no_tint_while_a_menu_is_open() {
    crate::theme::in_mode(Mode::Dark, || {
        let (mut shell, minor, row, menu) = menu_open();
        let w = REFERENCE_SIZE.width as u32;
        let got = px(&shell.draw_frame(), w, (minor, row));
        assert_eq!(got, DARK.minor, "beside the open menu: no tint");
        let beside = Point::new(minor as f32 + 2.0 * MENU_D + 0.5, row as f32 + 0.5);
        assert!(!menu.contains(beside), "the second point beside the menu");
        shell.point_to(beside.x, beside.y);
        assert!(shell.app.context_menu().is_open(), "still open");
        let got = px(&shell.draw_frame(), w, (minor, row));
        assert_eq!(got, DARK.minor, "moved beside the open menu: no tint");
        shell.dispatch(key(iced::keyboard::key::Named::Escape));
        assert!(!shell.app.context_menu().is_open(), "Escape closes it");
        let got = px(&shell.draw_frame(), w, (minor, row));
        assert_eq!(got, DARK.minor, "closed, before a move: no tint");
        let d = MENU_D / 2.0;
        let at_row = layout(DisplayRange::Db12).y_of_db(9.0) as f32;
        shell.point_to(minor as f32 + d + 0.5, at_row);
        let got = px(&shell.draw_frame(), w, (minor, row));
        let want = tinted(&DARK, d);
        assert!(within_1(got, want), "after a move: {got:?}, want {want:?}");
    });
}

/// No near tint with the right-click menu open: the pointer moved onto the menu (its
/// box's centre) is over a block above the plot, so no line is tinted — the 200 Hz line beside
/// the menu reads `--c-grid-minor`.
#[test]
fn no_tint_over_open_menu() {
    crate::theme::in_mode(Mode::Dark, || {
        let (mut shell, minor, row, menu) = menu_open();
        let centre = menu.center();
        shell.point_to(centre.x, centre.y);
        assert!(shell.app.context_menu().is_open(), "still open");
        let w = REFERENCE_SIZE.width as u32;
        let got = px(&shell.draw_frame(), w, (minor, row));
        assert_eq!(got, DARK.minor, "over the menu: no tint");
    });
}

/// No near tint with the range drop-down open (a click
/// on its button, `menus::range::Place`): it takes every move, so no tint — the pointer
/// moved onto the 200 Hz line on the +9 dB row reads `--c-grid-minor` on the probe row. Escape
/// closes it; a move to `MENU_D` px right of the line: the tint at that column.
#[test]
fn no_tint_while_the_range_drop_down_is_open() {
    let l = layout(DisplayRange::Db12);
    let (minor, _) = columns(&l);
    let (row, at_row) = (probe_row(&l), l.y_of_db(9.0) as f32);
    let w = REFERENCE_SIZE.width as u32;
    crate::theme::in_mode(Mode::Dark, || {
        let mut shell = Shell::new(Mode::Dark);
        let place = crate::menus::range::Place::new(REFERENCE_SIZE, shell.app.regions());
        let button = place.button.center();
        shell.point_to(button.x, button.y);
        shell.deliver(mouse::Event::ButtonPressed(mouse::Button::Left));
        shell.deliver(mouse::Event::ButtonReleased(mouse::Button::Left));
        assert!(shell.app.range_menu().is_open(), "the drop-down is open");
        let on_line = Point::new(minor as f32 + 0.5, at_row);
        assert!(
            !place.outer.contains(on_line),
            "the line's point off the drop-down"
        );
        shell.point_to(on_line.x, on_line.y);
        assert!(shell.app.range_menu().is_open(), "still open");
        let got = px(&shell.draw_frame(), w, (minor as u32, row));
        assert_eq!(
            got, DARK.minor,
            "over the plot, the drop-down open: no tint"
        );
        shell.dispatch(key(iced::keyboard::key::Named::Escape));
        assert!(!shell.app.range_menu().is_open(), "Escape closes it");
        shell.point_to(minor as f32 + MENU_D + 0.5, at_row);
        let got = px(&shell.draw_frame(), w, (minor as u32, row));
        let want = tinted(&DARK, MENU_D);
        assert!(within_1(got, want), "after a move: {got:?}, want {want:?}");
    });
}

/// 31 lines at 10 … 90, 100 … 900 Hz, 1 … 9 kHz, 10, 20, 30 kHz, x by the frequency map (10 Hz
/// 16.09, 1 kHz 664.43, 30 kHz W − 43.73 at 1187), each on the column `line_pixel` gives it; the
/// four decade lines `--c-grid-major`, the 27 others `--c-grid-minor`, read on the probe row of
/// an empty display in both modes (the 10 Hz line above the meter, [`probe_row_at`]).
#[test]
fn frequency_grid_lines() {
    let l = layout(DisplayRange::Db12);
    let lines: Vec<VLine> = l.vertical_lines().collect();
    let mut want: Vec<f64> = Vec::new();
    for decade in [10.0, 100.0, 1000.0] {
        want.extend((1..=9).map(|k| f64::from(k) * decade));
    }
    want.extend([10_000.0, 20_000.0, 30_000.0]);
    // 15 Hz is the 31st line ("10, 15, 20, 30 … 90 Hz").
    want.insert(1, 15.0);
    let got: Vec<f64> = lines.iter().map(|v| v.freq_hz).collect();
    assert_eq!(got, want);
    assert_eq!(lines.len(), 31);
    let x = |hz: f64| lines.iter().find(|v| v.freq_hz == hz).expect("line").x;
    assert!((x(10.0) - 16.09).abs() <= 0.005, "10 Hz {}", x(10.0));
    assert!((x(1000.0) - 664.43).abs() <= 0.005, "1 kHz {}", x(1000.0));
    assert!((x(30_000.0) - (1187.0 - 43.73)).abs() <= 0.005, "30 kHz");
    for t in MODES {
        let img = shot(&scene(empty(DisplayRange::Db12), 1.0), t.mode);
        for v in &lines {
            let want = if DECADES.contains(&v.freq_hz) {
                t.major
            } else {
                t.minor
            };
            let got = px(&img.rgba, img.width, (cell(v.x), probe_row_at(&l, v.x)));
            assert_eq!(got, want, "{:?} {} Hz", t.mode, v.freq_hz);
        }
    }
}

/// The four decade lines.
const DECADES: [f64; 4] = [10.0, 100.0, 1000.0, 10_000.0];

/// The 10 Hz line `--c-grid-major` (a decade line), in both modes (read above the meter,
/// [`probe_row_at`]); and
/// the near tint (minor lines only) leaves it alone with the pointer on it.
#[test]
fn ten_hz_line_is_major() {
    let l = layout(DisplayRange::Db12);
    let ten = l
        .vertical_lines()
        .find(|v| v.freq_hz == 10.0)
        .expect("10 Hz");
    assert!(ten.weight > 1.0, "the 10 Hz line carries the decade weight");
    let (column, row) = (cell(ten.x), probe_row_at(&l, ten.x));
    let w = REFERENCE_SIZE.width as u32;
    for t in MODES {
        let img = shot(&scene(empty(DisplayRange::Db12), 1.0), t.mode);
        assert_eq!(
            px(&img.rgba, img.width, (column, row)),
            t.major,
            "{:?}",
            t.mode
        );
        crate::theme::in_mode(t.mode, || {
            let mut shell = Shell::new(t.mode);
            shell.point_to(column as f32 + 0.5, l.y_of_db(9.0) as f32);
            assert!(shell.app.state().hover.is_some(), "the pointer on the plot");
            let got = px(&shell.draw_frame(), w, (column, row));
            assert_eq!(got, t.major, "{:?}: no near tint on the 10 Hz line", t.mode);
        });
    }
}

/// The lines' extents and crossings as the clauses give them: a vertical line from
/// y 25 to H (row H − 7 on the 300 Hz line, which meets no label), a gain line to x W (column
/// W − 1 on the −9 dB line), and where a gain line crosses a vertical one the horizontal line's
/// colour (the 1 kHz decade line × the −9 dB minor line reads minor). Before the designed grid the
/// vertical lines ended at row 686 and the horizontal ones at column 1160, and the vertical lines
/// were drawn over the horizontal ones.
#[test]
fn grid_extents_and_crossings() {
    let l = layout(DisplayRange::Db12);
    let w = REFERENCE_SIZE.width as u32;
    let h = REFERENCE_SIZE.height as u32;
    let x = |hz: f64| {
        l.vertical_lines()
            .find(|v| v.freq_hz == hz)
            .expect("a line")
            .x
    };
    let nine = cell(l.db_lines().find(|h| h.db == -9.0).expect("−9 dB").y);
    let img = shot(&scene(empty(DisplayRange::Db12), 1.0), Mode::Dark);
    let at = |p| px(&img.rgba, img.width, p);
    assert_eq!(
        at((cell(x(300.0)), h - 7)),
        DARK.minor,
        "a vertical line to H"
    );
    assert_eq!(at((w - 1, nine)), DARK.minor, "a gain line to W");
    assert_eq!(
        at((cell(x(1000.0)), nine)),
        DARK.minor,
        "the horizontal line over"
    );
}

/// Per range the gain lines of −range … +range (12 → 9 every 3 dB, 30 → 7 every 10,
/// 6 → 13 every 1, 3 → 7 every 1), +range on row 79 and −range on H − 189; a non-zero multiple
/// of 6 major (±6, ±12 at 12; ±6 at 6; ±30 at 30; none at 3), the others minor; the two lines
/// below −range minor on rows 79 + (H − 141) · 8 / 9 and H − 62 (586.6 and 650). Read on a column
/// between the 300 and 400 Hz lines of each range's empty display (the 0 dB row is the summed
/// curve's there; the zero-line test reads it), both modes.
#[test]
fn grid_gain_lines() {
    let h = f64::from(REFERENCE_SIZE.height);
    let cases: [(DisplayRange, &[f64], &[f64]); 4] = [
        (
            DisplayRange::Db12,
            &[12.0, 9.0, 6.0, 3.0, 0.0, -3.0, -6.0, -9.0, -12.0],
            &[12.0, 6.0, -6.0, -12.0],
        ),
        (
            DisplayRange::Db30,
            &[30.0, 20.0, 10.0, 0.0, -10.0, -20.0, -30.0],
            &[30.0, -30.0],
        ),
        (
            DisplayRange::Db6,
            &[
                6.0, 5.0, 4.0, 3.0, 2.0, 1.0, 0.0, -1.0, -2.0, -3.0, -4.0, -5.0, -6.0,
            ],
            &[6.0, -6.0],
        ),
        (
            DisplayRange::Db3,
            &[3.0, 2.0, 1.0, 0.0, -1.0, -2.0, -3.0],
            &[],
        ),
    ];
    for (range, dbs, majors) in cases {
        let l = layout(range);
        let lines: Vec<HLine> = l.db_lines().collect();
        let got: Vec<f64> = lines.iter().map(|h| h.db).collect();
        assert_eq!(got, dbs, "{range:?}");
        assert_eq!(line_pixel(lines[0].y), 79.0, "{range:?} +range row");
        let bottom = lines[lines.len() - 1].y;
        assert_eq!(
            line_pixel(bottom),
            (h - 189.0) as f32,
            "{range:?} −range row"
        );
        let below: Vec<f64> = l.below_range_lines().map(|h| h.y).collect();
        let want_below = [79.0 + (h - 141.0) * 8.0 / 9.0, h - 62.0];
        assert_eq!(below.len(), 2, "{range:?}");
        for (g, w) in below.iter().zip(want_below) {
            assert!((g - w).abs() < 0.01, "{range:?} below −range {g} vs {w}");
        }
        let x = |hz: f64| {
            l.vertical_lines()
                .find(|v| v.freq_hz == hz)
                .expect("a line")
                .x
        };
        let column = cell((x(300.0) + x(400.0)) / 2.0);
        for t in MODES {
            let img = shot(&scene(empty(range), 1.0), t.mode);
            for line in lines.iter().filter(|h| h.db != 0.0) {
                let want = if majors.contains(&line.db) {
                    t.major
                } else {
                    t.minor
                };
                let got = px(&img.rgba, img.width, (column, cell(line.y)));
                assert_eq!(got, want, "{:?} {range:?} {} dB", t.mode, line.db);
            }
            for y in &below {
                let got = px(&img.rgba, img.width, (column, cell(*y)));
                assert_eq!(got, t.minor, "{:?} {range:?} below −range", t.mode);
            }
        }
    }
}

/// Measured:
/// below −range the product draws a line on every 10 dB step of the analyzer's current map — the
/// steps strictly below the −range row (H − 189), on the gray map 79 … H − 62 — not two
/// fixed rows (an earlier choice, taken back).
/// - The layout, every display range: H 712 Range 90 → −80, −90 (586.56, 650: two); H 712 Range
///   120 → −100, −110, −120 (554.83, 602.42, 650); H 384 Range 90 → −50 … −90 (rows 214, 241,
///   268, 295, 322: five).
/// - The drawn frame at the smallest window, 920 × 384 (`scenes::SMALLEST_SIZE`), range 12,
///   analyzer Range 90: down pixel column 400, over the plot's rows, the grid colours light the
///   gain rows of −range … +range (the 0 dB row is the summed curve's) and below −range the five
///   rows 214, 241, 268, 295, 322, both modes.
#[test]
fn dd_111_a_line_on_every_10_db_step_below_range() {
    /// A line below −range: its analyzer dB, its y, its pixel row.
    type Below = (f64, f64, u32);
    let cases: [(f32, AnalyzerRange, &[Below]); 3] = [
        (
            712.0,
            AnalyzerRange::Db90,
            &[(-80.0, 586.555_556, 587), (-90.0, 650.0, 650)],
        ),
        (
            712.0,
            AnalyzerRange::Db120,
            &[
                (-100.0, 554.833_333, 555),
                (-110.0, 602.416_667, 602),
                (-120.0, 650.0, 650),
            ],
        ),
        (
            384.0,
            AnalyzerRange::Db90,
            &[
                (-50.0, 214.0, 214),
                (-60.0, 241.0, 241),
                (-70.0, 268.0, 268),
                (-80.0, 295.0, 295),
                (-90.0, 322.0, 322),
            ],
        ),
    ];
    let ranges = [
        DisplayRange::Db3,
        DisplayRange::Db6,
        DisplayRange::Db12,
        DisplayRange::Db30,
    ];
    for (h, analyzer, want) in cases {
        for range in ranges {
            let l = Layout::new(
                Size::new(1187.0, h),
                &Regions::PRODUCT,
                range,
                FreqView::full(),
            )
            .with_analyzer_range(analyzer);
            let below: Vec<(f64, f64)> = l
                .below_range_lines()
                .map(|line| (line.db, line.y))
                .collect();
            let what = format!("H {h} {analyzer:?} {range:?}");
            assert_eq!(below.len(), want.len(), "{what}: {below:?}");
            for ((db, y), (want_db, want_y, row)) in below.iter().zip(want) {
                assert_eq!(db, want_db, "{what}");
                assert!((y - want_y).abs() < 1e-5, "{what}: {y} vs {want_y}");
                assert_eq!(cell(*y), *row, "{what} row");
            }
        }
    }
    let size = crate::scenes::SMALLEST_SIZE;
    let l = Layout::new(
        size,
        &Regions::PRODUCT,
        DisplayRange::Db12,
        FreqView::full(),
    );
    const COLUMN: u32 = 400;
    assert!(
        l.vertical_lines()
            .all(|v| (i64::from(cell(v.x)) - i64::from(COLUMN)).abs() >= 2),
        "column {COLUMN} clear of the vertical lines"
    );
    let mut want: Vec<u32> = l
        .db_lines()
        .filter(|h| h.db != 0.0)
        .map(|h| cell(h.y))
        .collect();
    want.extend([214, 241, 268, 295, 322]);
    let probe = Scene {
        size,
        ..scene(empty(DisplayRange::Db12), 1.0)
    };
    for t in MODES {
        let img = shot(&probe, t.mode);
        let lit: Vec<u32> = (cell(l.plot_top())..img.height)
            .filter(|&y| {
                let c = px(&img.rgba, img.width, (COLUMN, y));
                c == t.minor || c == t.major
            })
            .collect();
        assert_eq!(lit, want, "{:?} column {COLUMN}", t.mode);
    }
}

/// `--c-grid-zero` 2 px on rows y0 − 1 and y0 of the 0 dB row y0 = (79 + H − 189) / 2
/// (301 at 712), over the fills (L7). Read where BELL1 (+6 dB at 1 kHz) lifts the summed curve
/// off 0 dB — between the 1 and 2 kHz lines — both modes: the two rows are `--c-grid-zero`, the
/// rows either side are not.
#[test]
fn zero_db_line() {
    let l = layout(DisplayRange::Db12);
    let zero = l.db_lines().find(|h| h.db == 0.0).expect("the 0 dB line");
    let y0 = line_pixel(zero.y);
    assert_eq!(y0, ((79.0 + 712.0 - 189.0) / 2.0) as f32, "y0 at 712");
    let x = |hz: f64| {
        l.vertical_lines()
            .find(|v| v.freq_hz == hz)
            .expect("a line")
            .x
    };
    let column = cell((x(1000.0) + x(2000.0)) / 2.0);
    let mut bell = EqSnapshot::default();
    bell.bands[0] = crate::backend::BandSlot {
        used: true,
        params: sauceeq_dsp::band::BandParams {
            shape: sauceeq_dsp::band::Shape::Bell,
            slope: sauceeq_dsp::band::Slope::DbPerOct(12.0),
            freq_hz: 1000.0,
            gain_db: 6.0,
            q: 1.0,
            enabled: true,
        },
        solo: false,
    };
    let y0 = y0 as u32;
    for t in MODES {
        let img = shot(&scene(bell.clone(), 1.0), t.mode);
        let at = |y: u32| px(&img.rgba, img.width, (column, y));
        assert_eq!(at(y0 - 1), t.zero, "{:?} row y0 − 1", t.mode);
        assert_eq!(at(y0), t.zero, "{:?} row y0", t.mode);
        assert_ne!(at(y0 - 2), t.zero, "{:?} row y0 − 2", t.mode);
        assert_ne!(at(y0 + 1), t.zero, "{:?} row y0 + 1", t.mode);
        assert_eq!(grid::ZERO_DB_ROWS, 2, "--sw-grid-zero");
    }
}

/// Range 12 auto-expanded to 30 (a dot drag's `expanded_range`) renders the
/// grid, the gain labels and the range button's value pixel-equal to range 30 chosen: every row
/// of the window from the plot's top down, empty display.
#[test]
fn grid_auto_expand() {
    let render = |chosen: DisplayRange, expanded: Option<DisplayRange>| {
        let mock = MockBackend::new(empty(chosen));
        let mut app = SauceApp::with_regions(Arc::new(mock), &Regions::PRODUCT);
        let size = REFERENCE_SIZE;
        // Told its window first: every message ends with no drag held, so it clears the
        // expanded range set below (`refresh_drawn_range`).
        app.update(crate::app::Message::Resized(size));
        app.state_mut().expanded_range = expanded;
        assert_eq!(app.state().drawn_range(), DisplayRange::Db30);
        crate::scenes::render::render_element(app.view(), size, 1.0, Backend::TinySkia)
            .expect("render")
            .rgba
    };
    let expanded = render(DisplayRange::Db12, Some(DisplayRange::Db30));
    let chosen = render(DisplayRange::Db30, None);
    // The plot from its top row down (the grid, the gain labels, the range button); the bar
    // above it shows the preset's state, which a chosen range changes (not the clause's).
    let top = layout(DisplayRange::Db30).plot_top() as usize * REFERENCE_SIZE.width as usize * 4;
    let (expanded, chosen) = (&expanded[top..], &chosen[top..]);
    assert!(expanded == chosen, "a drawn 30 looks like a chosen 30");
}

/// In `zoom-1k-150` (× 2.83 about 1 kHz) the lines stand at 1 … 9 × each decade inside
/// the view, decade lines major, the others minor (read on the probe row, dark); the labels are
/// the zoomed set's `300 400 500 600 700 800 900 1k 2k`.
#[test]
fn grid_zoomed_lines() {
    // At the 1187 × 712 window the layout below reads (the scene renders at the product's size).
    let scene = crate::scenes::zoom_1k_150_in(REFERENCE_SIZE);
    let app = scene.app();
    let view = app.state().view;
    assert!(view != FreqView::full(), "zoomed");
    let l = Layout::new(REFERENCE_SIZE, &Regions::PRODUCT, DisplayRange::Db12, view);
    let lines: Vec<VLine> = l.vertical_lines().collect();
    assert!(!lines.is_empty());
    for v in &lines {
        let decade = 10f64.powf(v.freq_hz.log10().floor());
        let k = (v.freq_hz / decade).round();
        assert!(
            (v.freq_hz - k * decade).abs() < 1e-6,
            "{} Hz: k × decade",
            v.freq_hz
        );
        assert!((1.0..=9.0).contains(&k), "{} Hz", v.freq_hz);
        assert_eq!(v.weight > 1.0, k == 1.0, "{} Hz: decades major", v.freq_hz);
        assert!(
            (0.0..1187.0).contains(&v.x),
            "{} Hz inside the view",
            v.freq_hz
        );
    }
    let texts: Vec<&str> = l.freq_labels().map(|label| label.text).collect();
    assert_eq!(
        texts,
        ["300", "400", "500", "600", "700", "800", "900", "1k", "2k"]
    );
    let img = shot(&scene, Mode::Dark);
    for v in &lines {
        let want = if v.weight > 1.0 {
            DARK.major
        } else {
            DARK.minor
        };
        // On the probe row, or above the meter for a line under it (A2P-02).
        let got = px(&img.rgba, img.width, (cell(v.x), probe_row_at(&l, v.x)));
        assert_eq!(got, want, "{} Hz", v.freq_hz);
    }
}

/// The rule — round-half-up(width × s) device px — at the clause's scales, for the
/// 1 px lines (`GRID_PX`) and the 2 px 0 dB line (`ZERO_DB_ROWS`); and a scale-2 render of an
/// empty display: the 200 Hz line two whole device columns of `--c-grid-minor` with the plot on
/// both sides, the −9 dB line two whole device rows.
#[test]
fn grid_scale_rule() {
    let one = [
        (1.25, 1.0),
        (1.5, 2.0),
        (1.75, 2.0),
        (2.0, 2.0),
        (2.25, 2.0),
        (2.5, 3.0),
        (2.75, 3.0),
        (3.0, 3.0),
    ];
    for (s, want) in one {
        assert_eq!(device_px(theme::GRID_PX, s), want, "1 px at {s}");
    }
    let zero = [
        (1.25, 3.0),
        (1.5, 3.0),
        (1.75, 4.0),
        (2.0, 4.0),
        (2.25, 5.0),
        (2.5, 5.0),
        (2.75, 6.0),
        (3.0, 6.0),
    ];
    for (s, want) in zero {
        let width = f32::from(grid::ZERO_DB_ROWS);
        assert_eq!(device_px(width, s), want, "the 0 dB line at {s}");
    }
    let l = layout(DisplayRange::Db12);
    let (minor, _) = columns(&l);
    let (c, r) = (minor as u32 * 2, probe_row(&l) * 2);
    let img = shot(&scene(empty(DisplayRange::Db12), 2.0), Mode::Dark);
    assert_eq!(img.width, 2374);
    let at = |p| px(&img.rgba, img.width, p);
    assert_eq!(
        [at((c - 1, r)), at((c, r)), at((c + 1, r)), at((c + 2, r))],
        [DARK.plot, DARK.minor, DARK.minor, DARK.plot]
    );
    let x = |hz: f64| {
        l.vertical_lines()
            .find(|v| v.freq_hz == hz)
            .expect("a line")
            .x
    };
    let column = cell((x(300.0) + x(400.0)) / 2.0) * 2;
    let nine = l.db_lines().find(|h| h.db == -9.0).expect("−9 dB");
    let y = cell(nine.y) * 2;
    let col = |y| at((column, y));
    assert_eq!(
        [col(y - 1), col(y), col(y + 1), col(y + 2)],
        [DARK.plot, DARK.minor, DARK.minor, DARK.plot]
    );
}

/// One flat `--c-plot` — every background stop of both palettes is the plot's colour,
/// and an empty display's ground reads it on the probe row between two lines.
#[test]
fn plot_ground_colour() {
    for (p, t) in [(&crate::theme::DARK, &DARK), (&crate::theme::LIGHT, &LIGHT)] {
        for (f, c) in p.display_bg_stops {
            let got = [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8);
            assert_eq!(got, t.plot, "{:?} stop {f}", t.mode);
        }
        let l = layout(DisplayRange::Db12);
        let x = |hz: f64| {
            l.vertical_lines()
                .find(|v| v.freq_hz == hz)
                .expect("a line")
                .x
        };
        let column = cell((x(300.0) + x(400.0)) / 2.0);
        let img = shot(&scene(empty(DisplayRange::Db12), 1.0), t.mode);
        assert_eq!(px(&img.rgba, img.width, (column, probe_row(&l))), t.plot);
    }
}

/// Where the product's lines end: a vertical line lights rows
/// 25 … 711 at 712 (y 25 … H), a gain line columns 0 … 1186 at 1187 (x 0 … W). Read on an empty
/// display in both modes: the 300 Hz line (no label) on its first and last rows, the −9 dB line
/// on its first and last columns. The strips are drawn through those ends (the knots' first and
/// last).
#[test]
fn grid_line_ends() {
    let l = layout(DisplayRange::Db12);
    assert_eq!(l.v_line_rows(), (25.0, 711.0), "y 25 … H");
    assert_eq!(l.h_line_columns(), (0.0, 1186.0), "x 0 … W");
    let v = v_knots_of(&l);
    assert_eq!((v[0], v[v.len() - 1]), (25.0, 711.0), "the vertical strips");
    let h = h_knots_of(&l);
    assert_eq!(
        (h[0], h[h.len() - 1]),
        (0.0, 1186.0),
        "the horizontal strips"
    );
    let three = l
        .vertical_lines()
        .find(|v| v.freq_hz == 300.0)
        .expect("300 Hz");
    let nine = cell(l.db_lines().find(|h| h.db == -9.0).expect("−9 dB").y);
    let ((top, bottom), (left, right)) = (l.v_line_rows(), l.h_line_columns());
    for t in MODES {
        let img = shot(&scene(empty(DisplayRange::Db12), 1.0), t.mode);
        let at = |p| px(&img.rgba, img.width, p);
        let column = cell(three.x);
        assert_eq!(at((column, top as u32)), t.minor, "{:?} first row", t.mode);
        assert_eq!(
            at((column, bottom as u32)),
            t.minor,
            "{:?} last row",
            t.mode
        );
        assert_eq!(
            at((left as u32, nine)),
            t.minor,
            "{:?} first column",
            t.mode
        );
        assert_eq!(
            at((right as u32, nine)),
            t.minor,
            "{:?} last column",
            t.mode
        );
    }
}

/// The near tint with the crossings, "a horizontal line crossing it keeps its own
/// colour": the pointer on the 200 Hz line (d 0); on its column the −9 dB line reads
/// `--c-grid-minor`, the −6 dB line `--c-grid-major`, the first line below −range
/// `--c-grid-minor`, and the rows either side of the −9 dB crossing and the probe row the tint at
/// d 0 (dark 46), both modes.
#[test]
fn crossings_keep_the_horizontal_colour() {
    let l = layout(DisplayRange::Db12);
    let (minor, _) = columns(&l);
    let row_of = |db: f64| cell(l.db_lines().find(|h| h.db == db).expect("a gain line").y);
    let below = l.below_range_lines().next().expect("a line below −range");
    let w = REFERENCE_SIZE.width as u32;
    for t in MODES {
        crate::theme::in_mode(t.mode, || {
            let mut shell = Shell::new(t.mode);
            shell.point_to(minor as f32 + 0.5, l.y_of_db(9.0) as f32);
            assert!(shell.app.state().hover.is_some(), "the pointer on the plot");
            let frame = shell.draw_frame();
            let at = |y: u32| px(&frame, w, (minor as u32, y));
            let near = tinted(&t, 0.0);
            for y in [probe_row(&l), row_of(-9.0) - 1, row_of(-9.0) + 1] {
                assert!(within_1(at(y), near), "{:?} row {y}: {:?}", t.mode, at(y));
            }
            assert_eq!(at(row_of(-9.0)), t.minor, "{:?} × −9 dB", t.mode);
            assert_eq!(at(row_of(-6.0)), t.major, "{:?} × −6 dB", t.mode);
            assert_eq!(at(cell(below.y)), t.minor, "{:?} × below −range", t.mode);
        });
    }
}

/// The empty plot's ground, grid lines and 0 dB line of `layout` drawn at UI scale `scale`
/// (`lines_at`, `zero_line_at`) on a canvas filling the window.
struct GridAt {
    layout: Layout,
    scale: f32,
}

impl iced::widget::canvas::Program<()> for GridAt {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: iced::Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry> {
        let mut frame = iced::widget::canvas::Frame::new(renderer, bounds.size());
        grid::background(&mut frame, &self.layout);
        grid::lines_at(&mut frame, &self.layout, self.scale);
        grid::zero_line_at(&mut frame, &self.layout, self.scale);
        vec![frame.into_geometry()]
    }
}

/// [`GridAt`] of the product's range-12 layout rendered at `scale` (dark).
fn render(scale: f32) -> Rendered {
    let program = GridAt {
        layout: layout(DisplayRange::Db12),
        scale,
    };
    let element: iced::Element<'_, ()> = iced::widget::Canvas::new(program)
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .into();
    crate::scenes::render::render_element(element, REFERENCE_SIZE, scale, Backend::TinySkia)
        .expect("render")
}

/// Runs of `pixels` that are not `ground`: (first index, length, colour).
fn runs(pixels: impl Iterator<Item = Rgb>, ground: Rgb) -> Vec<(usize, usize, Rgb)> {
    let mut out: Vec<(usize, usize, Rgb)> = Vec::new();
    for (i, p) in pixels.enumerate() {
        match out.last_mut() {
            Some((first, n, c)) if p != ground && *c == p && *first + *n == i => *n += 1,
            _ if p != ground => out.push((i, 1, p)),
            _ => {}
        }
    }
    out
}

/// The scale rule at the fractional scales: the rule puts a line on whole device
/// pixels — logical column 16 (the 10 Hz line) from device 20, 24, 28, 32, 40, 48 and column 73
/// (15 Hz) from 91, 110, 128, 146, 183, 219 at 125, 150, 175, 200, 250, 300 %, 1, 2, 2, 2, 3, 3
/// device px wide; the 0 dB line's rows 300 – 301 from 375, 450, 525, 600, 750, 900, 3, 3, 4, 4,
/// 5, 6 px. The grid drawn at those scales has no
/// blended pixel: across a device row between the −6 and −9 dB lines every pixel is the plot or a
/// line's colour, 31 runs of 1, 2, 2, 3 device columns; down a device column between the 300 and
/// 400 Hz lines 11 runs — the 0 dB line 3, 3, 4, 5 rows of `--c-grid-zero`, the 10 others
/// 1, 2, 2, 3; down the 1 kHz line every row a line's colour.
#[test]
fn whole_device_pixels_at_fractional_scales() {
    let cases: [(f32, [f32; 2], f32, f32, f32); 6] = [
        (1.25, [20.0, 91.0], 1.0, 375.0, 3.0),
        (1.5, [24.0, 110.0], 2.0, 450.0, 3.0),
        (1.75, [28.0, 128.0], 2.0, 525.0, 4.0),
        (2.0, [32.0, 146.0], 2.0, 600.0, 4.0),
        (2.5, [40.0, 183.0], 3.0, 750.0, 5.0),
        (3.0, [48.0, 219.0], 3.0, 900.0, 6.0),
    ];
    let close = |got: f32, want: f32| (got - want).abs() < 1e-3;
    let l = layout(DisplayRange::Db12);
    let x = |hz: f64| {
        l.vertical_lines()
            .find(|v| v.freq_hz == hz)
            .expect("a line")
            .x
    };
    for (s, starts, one, zero_at, zero) in cases {
        for (p, want) in [16.0, 73.0].into_iter().zip(starts) {
            let (start, width) = device_strip(p, 1.0, s);
            assert!(close(start * s, want), "column {p} at {s}: {}", start * s);
            assert!(close(width * s, one), "width at {s}");
        }
        let (start, width) = device_strip(300.0, 2.0, s);
        assert!(close(start * s, zero_at), "0 dB at {s}: {}", start * s);
        assert!(close(width * s, zero), "0 dB width at {s}");

        let img = render(s);
        let (iw, ih) = (img.width as usize, img.height as usize);
        let at = |c: usize, r: usize| px(&img.rgba, img.width, (c as u32, r as u32));
        let device = |v: u32| ((v as f32 + 0.5) * s).floor() as usize;
        let lines = [DARK.minor, DARK.major, DARK.zero];
        let row = device(probe_row(&l));
        let across = runs((0..iw).map(|c| at(c, row)), DARK.plot);
        assert_eq!(across.len(), 31, "{s}: vertical lines {across:?}");
        for (first, n, c) in &across {
            assert!(lines.contains(c), "{s}: column {first} {c:?}");
            assert_eq!(*n as f32, one, "{s}: line at device column {first}");
        }
        let column = device(cell((x(300.0) + x(400.0)) / 2.0));
        let down = runs((0..ih).map(|r| at(column, r)), DARK.plot);
        assert_eq!(down.len(), 11, "{s}: horizontal lines {down:?}");
        for (first, n, c) in &down {
            let want = if *c == DARK.zero { zero } else { one };
            assert!(lines.contains(c), "{s}: row {first} {c:?}");
            assert_eq!(*n as f32, want, "{s}: line at device row {first}");
        }
        assert_eq!(down.iter().filter(|r| r.2 == DARK.zero).count(), 1, "{s}");
        let one_k = device(cell(x(1000.0)));
        let top = device(l.v_line_rows().0 as u32);
        for r in top..ih {
            assert!(
                lines.contains(&at(one_k, r)),
                "{s}: 1 kHz row {r} {:?}",
                at(one_k, r)
            );
        }
    }
}

/// Not a check: writes part a's renders for the design audit — the near tint with the pointer
/// d 0, 50, 99 and 100 px right of the 200 Hz line and after it left (`<mode>-near-d<d>.png`,
/// `<mode>-near-left.png`), and an empty display at scale 2 (`<mode>-scale-2.png`) — into
/// `$GRID_A_RENDERS`. By hand: `GRID_A_RENDERS=<dir> cargo test -p sauceeq-ui --features
/// render -- --ignored a_state_renders`.
#[test]
#[ignore = "writes the design audit's renders; run by hand"]
fn a_state_renders() {
    let Some(dir) = std::env::var_os("GRID_A_RENDERS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let l = layout(DisplayRange::Db12);
    let (minor, _) = columns(&l);
    let at_row = l.y_of_db(9.0) as f32;
    let (w, h) = (REFERENCE_SIZE.width as u32, REFERENCE_SIZE.height as u32);
    let write = |name: String, img: &Rendered| {
        let png = crate::scenes::render::encode_png(img).expect("png");
        crate::scenes::render::write_png(&dir.join(name), &png).expect("write");
    };
    for t in MODES {
        let mode = format!("{:?}", t.mode).to_lowercase();
        crate::theme::in_mode(t.mode, || {
            let mut shell = Shell::new(t.mode);
            for d in [0.0_f32, 50.0, 99.0, 100.0] {
                shell.point_to(minor as f32 + d + 0.5, at_row);
                let rgba = shell.draw_frame();
                let img = Rendered {
                    width: w,
                    height: h,
                    rgba,
                };
                write(format!("{mode}-near-d{d}.png"), &img);
            }
            shell.deliver(mouse::Event::CursorLeft);
            let rgba = shell.draw_frame();
            let img = Rendered {
                width: w,
                height: h,
                rgba,
            };
            write(format!("{mode}-near-left.png"), &img);
        });
        let img = shot(&scene(empty(DisplayRange::Db12), 2.0), t.mode);
        write(format!("{mode}-scale-2.png"), &img);
    }
}

/// Not a check: writes part a2's renders for the design audit into `$GRID_A2_RENDERS` — the
/// empty plot through the app at UI scales 100, 125, 150 and 200 % in both modes
/// (`<mode>-<scale>.png`), and the grid alone as `lines_at` / `zero_line_at` draw it at 125 and
/// 150 % (`dark-grid-only-<scale>.png`; the app does not hand the grid its scale yet — the
/// report's blocker). By hand: `GRID_A2_RENDERS=<dir> cargo test -p sauceeq-ui --features
/// render -- --ignored a2_state_renders`.
#[test]
#[ignore = "writes the design audit's renders; run by hand"]
fn a2_state_renders() {
    let Some(dir) = std::env::var_os("GRID_A2_RENDERS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let write = |name: String, img: &Rendered| {
        let png = crate::scenes::render::encode_png(img).expect("png");
        crate::scenes::render::write_png(&dir.join(name), &png).expect("write");
    };
    for t in MODES {
        let mode = format!("{:?}", t.mode).to_lowercase();
        for (s, pct) in [(1.0, 100), (1.25, 125), (1.5, 150), (2.0, 200)] {
            let img = shot(&scene(empty(DisplayRange::Db12), s), t.mode);
            write(format!("{mode}-{pct}.png"), &img);
        }
    }
    for (s, pct) in [(1.25, 125), (1.5, 150)] {
        write(format!("dark-grid-only-{pct}.png"), &render(s));
    }
}
