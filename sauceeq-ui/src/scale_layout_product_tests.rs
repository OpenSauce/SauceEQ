//! The window at every scale (#79): at UI scales 1, 1.25, 1.5, 2 and 3, and at every size a
//! scale gives — the smallest window, the one a host frame one physical px larger gives, the
//! reference window, the four size rows and the largest on a 3840 × 2160 monitor — every
//! control's box lies inside the window and every floating surface (menus and their submenus,
//! drawers, lists, the box, the About view, hints) keeps ≥ 4 px from every edge
//! (`bar::hint::keep_inside`'s margin). Every box is read from the place function its layer
//! draws it at; the surfaces that open are opened through the app with scene steps, the app
//! built at the scale. The layout is in UI units and the scale reaches only the drawing, so no
//! box moves with the scale; the test holds that.
//!
//! At the integer scales 2 and 3 straight chrome lines are whole device pixels: each device pixel
//! of a logical pixel on a line, and on its two neighbours across it, equals the 1 × render's.

use iced::{Point, Rectangle, Size};
use sauceeq_dsp::band::{BandId, BandParams, Shape, Slope};

use crate::backend::BandSlot;

use crate::backend::{DisplayRange, EqSnapshot};
use crate::bar::layout::ITEMS;
use crate::graph::layout::{FreqView, Layout};
use crate::hoverpanel::Which;
use crate::hoverpanel::controls::{Control, Setting};
use crate::hoverpanel::layer::panel_rect;
use crate::menus::context::{Laid, Place, Target, items, place_in_app, third_of};
use crate::model::Hover;
use crate::panel::PanelButton;
use crate::regions::Regions;
use crate::scenes::{REFERENCE_SIZE, Scene, SceneState, Step};
use crate::window::{PhysicalSize, Scaling, UiSize, WindowState};

/// The scales the issue lists.
const SCALES: [f32; 5] = [1.0, 1.25, 1.5, 2.0, 3.0];

/// The largest monitor the test lays the window out on, physical px.
const MONITOR: PhysicalSize = PhysicalSize {
    width: 3840.0,
    height: 2160.0,
};

/// The product's layout.
const PRODUCT: &Regions = &Regions::PRODUCT;

/// The window at scale `s` (its step), clamped as the model clamps it.
fn state_at(s: f32) -> WindowState {
    let step = crate::window::Step::from_percent((s * 100.0).round() as u16).expect("a step");
    let state = WindowState::default().with_scaling(Scaling::Step(step));
    state.expect("the default window fits at every step")
}

fn size_of(ui: UiSize) -> Size {
    Size::new(ui.width as f32, ui.height as f32)
}

/// The UI sizes the test lays out at scale `s`, each named: the smallest; the one a host frame
/// one physical px larger than the smallest's gives (unrounded, through the model); the
/// reference window; the four size rows; the largest on [`MONITOR`].
fn sizes(s: f32) -> Vec<(String, Size)> {
    let state = state_at(s);
    let smallest = state.resized(UiSize {
        width: 920.0,
        height: 384.0,
    });
    let f = f64::from(s);
    let plus_one = state.resized_physical(PhysicalSize {
        width: (920.0 * f).ceil() + 1.0,
        height: (384.0 * f).ceil() + 1.0,
    });
    let largest = state.resized_physical(MONITOR);
    let mut out = vec![
        ("smallest".to_owned(), size_of(smallest.size())),
        ("smallest + 1 px".to_owned(), size_of(plus_one.size())),
        ("reference".to_owned(), REFERENCE_SIZE),
    ];
    for row in crate::menus::window_size::SIZES {
        out.push((format!("row {}", row.width), size_of(row)));
    }
    out.push(("largest".to_owned(), size_of(largest.size())));
    out
}

/// Whether `r` lies inside a `size` window.
fn inside(r: Rectangle, size: Size) -> bool {
    r.x >= 0.0 && r.y >= 0.0 && r.x + r.width <= size.width && r.y + r.height <= size.height
}

/// Whether `r` keeps ≥ 4 px from every edge of a `size` window.
fn four_inside(r: Rectangle, size: Size) -> bool {
    let m = crate::overlay::constants::WINDOW_MARGIN_PLACEHOLDER;
    r.x >= m && r.y >= m && r.x + r.width <= size.width - m && r.y + r.height <= size.height - m
}

/// The findings of one run: every box outside, named by surface, size and scale.
#[derive(Default)]
struct Findings {
    /// The size's name and the scale (`smallest + 1 px at 1.25`).
    key: String,
    /// The same with the size.
    at: String,
    outside: Vec<String>,
    /// The surfaces outside, by [`Self::key`] and name.
    keys: Vec<String>,
    checked: usize,
    skipped: Vec<String>,
    /// Where the background's right press landed.
    pressed: Vec<String>,
}

impl Findings {
    /// A control's box: inside the window.
    fn control(&mut self, what: &str, r: Rectangle, size: Size) {
        self.checked += 1;
        if !inside(r, size) {
            self.outside
                .push(format!("{}: {what} {r:?} outside", self.at));
            self.keys.push(format!("{}: {what}", self.key));
        }
    }

    /// A floating surface: ≥ 4 px from every edge.
    fn floating(&mut self, what: &str, r: Rectangle, size: Size) {
        self.checked += 1;
        if !four_inside(r, size) {
            self.outside
                .push(format!("{}: {what} {r:?} not 4 px inside", self.at));
            self.keys.push(format!("{}: {what}", self.key));
        }
    }

    fn skip(&mut self, what: &str) {
        self.skipped.push(format!("{}: {what}", self.at));
    }
}

/// The product scene at `size` and `s` with `state`.
fn scene(size: Size, s: f32, state: SceneState) -> Scene {
    Scene {
        id: "scale-layout-probe",
        size,
        scale: s,
        state,
        demo: None,
        regions: PRODUCT,
    }
}

/// The app of `scene`, built at its scale.
fn app(scene: &Scene) -> crate::app::SauceApp {
    scene.app().with_scale(scene.scale)
}

/// One band at `hz` / `gain_db` (a Bell, 12 dB/oct, Q 1) in slot 1, dynamic when `dynamic`,
/// selected when `selected`, with `steps`.
fn one_band(
    hz: f64,
    gain_db: f64,
    (dynamic, selected): (bool, bool),
    steps: Vec<Step>,
) -> SceneState {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[0] = band(hz, gain_db);
    snapshot.dynamics[0].on = dynamic;
    snapshot.dynamics[0].range_db = -9.0;
    SceneState {
        snapshot,
        selection: selected.then(|| band_id(0)).into_iter().collect(),
        steps,
        ..SceneState::default()
    }
}

/// Band 1.
fn band_id(index: u8) -> BandId {
    BandId::new(index).expect("a band index")
}

/// A used Bell at `hz` / `gain_db`, Q 1, 12 dB/oct.
fn band(hz: f64, gain_db: f64) -> BandSlot {
    BandSlot {
        used: true,
        params: BandParams {
            shape: Shape::Bell,
            slope: Slope::DbPerOct(12.0),
            freq_hz: hz,
            gain_db,
            q: 1.0,
            enabled: true,
        },
        solo: false,
    }
}

/// The bar, the corner zones and the plot's boxes.
fn fixed_boxes(f: &mut Findings, size: Size) {
    for (i, item) in ITEMS.iter().enumerate() {
        f.control(&format!("bar item {i} block"), item.block_rect(size), size);
        f.control(
            &format!("bar item {i} press area"),
            item.hit_rect(size),
            size,
        );
    }
    for (i, corner) in PRODUCT.corners.iter().enumerate() {
        f.control(&format!("corner zone {i}"), corner.rect(size), size);
    }
    let layout = Layout::new(size, PRODUCT, DisplayRange::Db12, FreqView::full());
    f.control("plot", layout.plot(), size);
    f.control("label strip", layout.label_strip(), size);
    f.control("range button", layout.range_button(), size);
    f.control(
        "save field",
        crate::entry::save::rect(PRODUCT, size).expect("a place"),
        size,
    );
}

/// The drawers, their controls and lists, their typed fields and the range list.
fn drawers(f: &mut Findings, size: Size) {
    use crate::entry::output::{self, OutputField};
    for which in [Which::Analyzer, Which::Output] {
        f.floating(
            &format!("{which:?} drawer"),
            panel_rect(which, PRODUCT, size),
            size,
        );
    }
    for c in Control::ANALYZER.into_iter().chain(Control::OUTPUT) {
        let r = c.rect(PRODUCT, size).expect("a drawer control");
        f.control(&format!("{c:?}"), r, size);
    }
    for setting in [
        Setting::Range,
        Setting::Resolution,
        Setting::Speed,
        Setting::Tilt,
    ] {
        let place = crate::menus::analyzer::Place::new(setting, size, PRODUCT).expect("a list");
        f.floating(&format!("{setting:?} list"), place.outer, size);
    }
    f.floating(
        "range list",
        crate::menus::range::Place::new(size, PRODUCT).outer,
        size,
    );
    let out = crate::backend::OutputState::default();
    for field in [OutputField::Gain, OutputField::Depth] {
        let open = output::open(PRODUCT, &out, field).expect("an output field");
        let r = output::rect(PRODUCT, size, &open).expect("a place");
        f.control(&format!("{field:?} field"), r, size);
    }
}

/// The band controls of a band at 10 Hz and at 20 kHz, static and dynamic: the block, its typed
/// fields and, at 20 kHz, its shape and slope menus.
fn band_controls(f: &mut Findings, size: Size, s: f32) {
    use crate::entry::{self, Place as FieldPlace};
    use crate::widgets::entry_logic::FieldId;
    if !crate::panel::placement::fits(size) {
        f.skip("the band controls (panel::placement::fits)");
        return;
    }
    for (hz, dynamic) in [
        (10.0, false),
        (20_000.0, false),
        (10.0, true),
        (20_000.0, true),
    ] {
        let name = format!("{hz} Hz {}", if dynamic { "dynamic" } else { "static" });
        let a = app(&scene(
            size,
            s,
            one_band(hz, 0.0, (dynamic, true), Vec::new()),
        ));
        let eq = a.state();
        let m = crate::panel::Model::of(eq).expect("band 1 shown");
        let o = crate::panel::widget::origin(&m, size, PRODUCT).expect("the panel fits");
        let w = crate::panel::dynamics::block_width(&m, PRODUCT);
        let block = Rectangle::new(o, Size::new(w, crate::chrome::constants::BLOCK_SIZE.1));
        f.floating(&format!("{name}: band controls (w {w})"), block, size);
        for field in [FieldId::Frequency, FieldId::Gain, FieldId::Q] {
            let open = entry::open(eq, FieldPlace::Panel, band_id(0), field).expect("a field");
            let r = entry::rect(eq, &open, size, PRODUCT).expect("a place");
            f.control(&format!("{name}: {field:?} field"), r, size);
        }
        if dynamic {
            for well in crate::panel::dynamics::wells::Well::ALL {
                let Some(open) = entry::dynamics::open(eq, well) else {
                    continue;
                };
                let r = entry::dynamics::rect(eq, &open, size, PRODUCT).expect("a place");
                f.control(&format!("{name}: {well:?} field"), r, size);
            }
        }
        if hz < 1000.0 {
            continue;
        }
        for button in [PanelButton::Shape, PanelButton::Slope] {
            let steps = vec![Step::PanelButton(button)];
            let sc = scene(size, s, one_band(hz, 0.0, (dynamic, true), steps));
            let a = app(&sc);
            let m = crate::menus::Model::of(a.state(), PRODUCT, a.menus()).expect("a menu open");
            let place = m.place(size).expect("the panel fits");
            f.floating(&format!("{name}: {button:?} menu"), menu_box(&place), size);
        }
    }
}

/// A band menu's box in window coordinates: its outline columns and its rows, top to bottom.
fn menu_box(place: &crate::menus::Place) -> Rectangle {
    let frame = place.frame;
    let (x0, x1) = frame.outline;
    let (top, bottom) = (frame.top(), frame.bottom);
    Rectangle::new(
        place.origin + iced::Vector::new(x0, top),
        Size::new(x1 - x0 + 1.0, bottom - top + 1.0),
    )
}

/// The open right-click menu of `a` laid out, with its first submenu row's submenu open when it
/// has one: (its place, its layout, that row).
fn context_open(a: &crate::app::SauceApp, size: Size) -> (Place, Laid, Option<usize>) {
    let target = a.context_menu().current().expect("a menu open").target;
    let rows = items::rows(a.state(), target);
    let laid = Laid::on(&rows, a.regions());
    let sub = rows.iter().position(|r| r.submenu().is_some());
    (place_in_app(a, &laid, sub, size), laid, sub)
}

/// The right-click layer's menus: `?` with `Window size ▸` and `Scaling ▸` open, the grip's
/// size list with its scaling list, the preset list, the background's and a band's menu pressed
/// 5 px inside the plot's bottom-right corner with a submenu open.
fn context_menus(f: &mut Findings, size: Size, s: f32) {
    let open = |steps: Vec<Step>| {
        app(&scene(
            size,
            s,
            SceneState {
                steps,
                ..SceneState::default()
            },
        ))
    };
    // `?`: its size list is its first submenu, the scaling list that one's first.
    let a = open(vec![Step::HelpButton]);
    let Some(Target::Help(Some(lists))) = a.context_menu().current().map(|o| o.target) else {
        panic!("{}: the product's `?` open", f.at);
    };
    let (place, laid, _) = context_open(&a, size);
    f.floating("? menu", place.outer, size);
    let (_, sizes) = place.sub.expect("`Window size ▸` open");
    f.floating("? size list", sizes, size);
    let rows = crate::menus::window_size::rows(&lists);
    let scaling = rows
        .iter()
        .position(|r| r.submenu().is_some())
        .expect("a Scaling row");
    let third = third_of(place, &laid, scaling, size).expect("`Scaling ▸` open");
    f.floating("? scaling list", third, size);
    // The grip's size list and its scaling list.
    let a = open(vec![Step::GripPress]);
    let (place, _, _) = context_open(&a, size);
    f.floating("grip size list", place.outer, size);
    f.floating(
        "grip scaling list",
        place.sub.expect("`Scaling ▸` open").1,
        size,
    );
    // The preset list.
    let a = open(vec![Step::PresetListOf(12)]);
    let (place, _, _) = context_open(&a, size);
    f.floating("preset list", place.outer, size);
    // The background's menu and a band's whose dot is at the same point.
    let layout = Layout::new(size, PRODUCT, DisplayRange::Db12, FreqView::full());
    let plot = layout.plot();
    // From 5 px inside the plot's bottom-right corner, 5 px up and left at a time to the first
    // point the display takes a right press on (the corner zone and the strips take none).
    let corner = Point::new(plot.x + plot.width - 5.0, plot.y + plot.height - 5.0);
    let (at, a) = (0..40_u8)
        .map(|k| corner - iced::Vector::new(5.0, 5.0) * f32::from(k))
        .map(|at| (at, open(vec![Step::RightClick(at)])))
        .find(|(_, a)| a.context_menu().current().is_some())
        .expect("the display takes a right press within 200 px of its corner");
    let target = a.context_menu().current().map(|o| o.target);
    assert_eq!(target, Some(Target::Background), "{}: {at:?}", f.at);
    f.pressed.push(format!("{}: {at:?}", f.at));
    let (place, _, _) = context_open(&a, size);
    f.floating("background menu", place.outer, size);
    if let Some((_, r)) = place.sub {
        f.floating("background submenu", r, size);
    }
    let hz = layout.freq_of_x(f64::from(at.x));
    let db = layout.db_of_y(f64::from(at.y));
    let steps = vec![Step::RightClick(at)];
    let a = app(&scene(size, s, one_band(hz, db, (false, false), steps)));
    let target = a.context_menu().current().map(|o| o.target);
    assert!(
        matches!(target, Some(Target::Band(_))),
        "{}: {target:?}",
        f.at
    );
    let (place, _, _) = context_open(&a, size);
    f.floating("band menu", place.outer, size);
    f.floating("band submenu", place.sub.expect("a submenu").1, size);
}

/// The box of a band near the top-right and of one near the bottom-left, hovered; the About
/// view; the bar items' hints.
fn box_about_hints(f: &mut Findings, size: Size, s: f32) {
    for (name, hz, db) in [("top-right", 18_000.0, 11.0), ("bottom-left", 25.0, -11.0)] {
        let mut state = one_band(hz, db, (false, false), Vec::new());
        state.hover = Some(Hover {
            band: Some(band_id(0)),
            ..Hover::default()
        });
        let a = app(&scene(size, s, state));
        let m = a.param_display().expect("the box shows");
        let r = crate::param_display::geometry(&m, size).rect();
        f.floating(&format!("{name} box"), r, size);
    }
    let a = app(&scene(
        size,
        s,
        SceneState {
            steps: vec![Step::About],
            ..SceneState::default()
        },
    ));
    let shown = a.about().expect("the about view shows");
    f.floating("about view", crate::about::place(size, shown.width), size);
    let a = app(&scene(size, s, SceneState::default()));
    let mut hints = 0;
    for (i, item) in ITEMS.iter().enumerate() {
        let r = item.hit_rect(size);
        let Some(target) = a.hint_target(Point::new(r.center_x(), r.center_y()), size) else {
            continue;
        };
        hints += 1;
        f.floating(
            &format!("bar item {i} ({:?})'s hint", item.content),
            a.hint_for(target, size).rect,
            size,
        );
    }
    if hints < 8 {
        f.outside
            .push(format!("{}: only {hints} bar hints found", f.at));
    }
}

/// Every control's box inside the window and every floating surface 4 px inside it, at every
/// scale and size; a surface that does not open at a size is skipped by its rule and named.
#[test]
fn every_box_inside_at_every_scale() {
    crate::theme::load_fonts();
    let mut all = Findings::default();
    for s in SCALES {
        for (name, size) in sizes(s) {
            let mut f = Findings {
                key: format!("{name} at {s}"),
                at: format!("{name} {} × {} at {s}", size.width, size.height),
                ..Findings::default()
            };
            fixed_boxes(&mut f, size);
            drawers(&mut f, size);
            band_controls(&mut f, size, s);
            context_menus(&mut f, size, s);
            box_about_hints(&mut f, size, s);
            all.outside.append(&mut f.outside);
            all.keys.append(&mut f.keys);
            all.skipped.append(&mut f.skipped);
            all.checked += f.checked;
            all.pressed.append(&mut f.pressed);
        }
    }
    println!(
        "{} boxes checked; skipped: {:#?}; background pressed at {:#?}",
        all.checked, all.skipped, all.pressed
    );
    println!("outside: {:#?}", all.outside);
    // Found by this test (#79, reported, not moved): at the UI sizes one physical px over the
    // smallest at 125, 150 and 200 % (920.8, 920.667, 920.5 wide) these place against the window
    // width rounded to whole UI px (921), so they end up to 0.5 px past the 4 px margin (the
    // grip's corner zone past the window's right edge); at 920.333 (300 %) the width rounds down
    // and they fit.
    let known: Vec<String> = ["1.25", "1.5", "2"]
        .into_iter()
        .flat_map(|s| {
            [
                "corner zone 0",
                "? menu",
                "grip size list",
                "bar item 14 (Text(\"?\"))'s hint",
                "bar item 15 (Icon(Resize))'s hint",
            ]
            .map(|what| format!("smallest + 1 px at {s}: {what}"))
        })
        .collect();
    assert_eq!(all.keys, known, "{:#?}", all.outside);
    // Only the smallest windows are below the band controls' minimum.
    for skipped in &all.skipped {
        assert!(skipped.starts_with("smallest"), "{skipped}");
    }
}

/// The sizes are the model's: the smallest 920 × 384 at every scale, one physical px more
/// 921 × 385, 920.8 × 384.8, 920.667 × 384.667, 920.5 × 384.5, 920.333 × 384.333, the largest
/// 3840 / s × 2160 / s.
#[test]
fn the_sizes_are_the_models() {
    let want = [
        (1.0, 921.0, 385.0),
        (1.25, 920.8, 384.8),
        (1.5, 920.667, 384.667),
        (2.0, 920.5, 384.5),
        (3.0, 920.333, 384.333),
    ];
    for (s, w, h) in want {
        let sizes = sizes(s);
        assert_eq!(sizes[0].1, Size::new(920.0, 384.0), "{s}");
        let one = sizes[1].1;
        assert!(
            (one.width - w).abs() < 1e-3 && (one.height - h).abs() < 1e-3,
            "{s}: {one:?}"
        );
        let largest = sizes[sizes.len() - 1].1;
        assert_eq!(largest, Size::new(3840.0 / s, 2160.0 / s), "{s}");
        assert_eq!(sizes.len(), 8, "{s}");
    }
}

/// Straight chrome lines at the integer scales, on the product window: the bar's lower edge, the
/// band block's top border and the 1 kHz grid line (1 px), the shape menu's top edge and the
/// analyzer drawer's left edge (the menus' and drawers' edge, `theme::MENU_EDGE_W` 1.5 px, drawn
/// from the box's first row / column). A line `w` px wide from logical row (column) `y` is whole
/// device pixels at scale s when w · s is whole: then every device pixel of logical `y − 1` is
/// the 1 × render's `y − 1`, the w · s device rows from s · y are the 1 × render's `y` (the
/// line's full colour), and the device rows after it up to the end of logical `y + ⌈w⌉` are the
/// 1 × render's `y + ⌈w⌉` — no blended row beside or inside the line. A 1.5 px edge is whole at
/// 2 (3 rows) and not at 3 (4.5): those two probes are not asserted at 3 (named in the test).
/// A chrome probe: (name, scene, the line's first logical pixel, across the line horizontally,
/// width px).
#[cfg(feature = "render")]
type Probe<'a> = (&'a str, &'a Scene, (f32, f32), bool, f32);

#[cfg(feature = "render")]
#[test]
fn chrome_lines_whole_device_pixels_at_2_and_3() {
    use crate::scenes::render::{Backend, Rendered, render_in};
    use crate::scenes::{analyzer_panel_open, menu_scenes};
    use crate::theme::MENU_EDGE_W;
    crate::theme::load_fonts();
    let size = crate::scenes::PRODUCT_SIZE;
    let [shape_menu, ..] = menu_scenes();
    let drawer = analyzer_panel_open();
    let layout = Layout::new(size, PRODUCT, DisplayRange::Db12, FreqView::full());
    let plot = layout.plot();
    let a = shape_menu.app();
    let m = crate::panel::Model::of(a.state()).expect("band 1 shown");
    let block = crate::panel::widget::origin(&m, size, PRODUCT).expect("the panel fits");
    let menu = crate::menus::Model::of(a.state(), PRODUCT, a.menus()).expect("the shape menu");
    let menu = menu_box(&menu.place(size).expect("placed"));
    let analyzer = panel_rect(Which::Analyzer, PRODUCT, size);
    let one_k = layout.vertical_lines().find(|v| v.freq_hz == 1000.0);
    let one_k = one_k.expect("1 kHz").x.floor() as f32;
    let mid = (plot.x + plot.width / 2.0).floor();
    // (name, scene, the line's first logical pixel, across the line horizontally, width px)
    let probes: [Probe; 5] = [
        (
            "bar lower edge",
            &shape_menu,
            (mid, plot.y - 1.0),
            false,
            1.0,
        ),
        (
            "band block top",
            &shape_menu,
            (block.x + 200.0, block.y),
            false,
            1.0,
        ),
        (
            "shape menu top",
            &shape_menu,
            (menu.center_x().floor(), menu.y),
            false,
            MENU_EDGE_W,
        ),
        (
            "analyzer drawer left",
            &drawer,
            (analyzer.x, analyzer.center_y().floor()),
            true,
            MENU_EDGE_W,
        ),
        (
            "1 kHz grid line",
            &shape_menu,
            (one_k, plot.y + 40.0),
            true,
            1.0,
        ),
    ];
    let shot = |scene: &Scene, s: f32| -> Rendered {
        let scene = Scene {
            scale: s,
            ..scene.clone()
        };
        render_in(&scene, Backend::TinySkia, crate::theme::Mode::Dark).expect("render")
    };
    let one = [shot(&shape_menu, 1.0), shot(&drawer, 1.0)];
    let px = |r: &Rendered, (x, y): (u32, u32)| {
        let i = ((y * r.width + x) * 4) as usize;
        [r.rgba[i], r.rgba[i + 1], r.rgba[i + 2]]
    };
    let (mut wrong, mut not_whole) = (Vec::new(), Vec::new());
    for s in [2_u32, 3] {
        let scaled = [shot(&shape_menu, s as f32), shot(&drawer, s as f32)];
        for (name, sc, (x, y), across_x, w) in probes {
            let k = usize::from(std::ptr::eq(sc, &drawer));
            let device = w * s as f32;
            if device.fract() != 0.0 {
                not_whole.push(format!("{name} at {s}"));
                continue;
            }
            let (at, along) = if across_x {
                (x as u32, y as u32)
            } else {
                (y as u32, x as u32)
            };
            let pick = |a: u32, b: u32| if across_x { (a, b) } else { (b, a) };
            let wide = w.ceil() as u32;
            // (device rows across the line, the 1 × row they show)
            let bands = [
                (s * (at - 1)..s * at, at - 1),
                (s * at..s * at + device as u32, at),
                (s * at + device as u32..s * (at + wide + 1), at + wide),
            ];
            for (rows, logical) in bands {
                let want = px(&one[k], pick(logical, along));
                for (d, c) in rows.flat_map(|d| (0..s).map(move |c| (d, s * along + c))) {
                    let got = px(&scaled[k], pick(d, c));
                    if got != want {
                        wrong.push(format!(
                            "{name} at {s}: device {:?} {got:?}, the 1 × {:?} {want:?}",
                            pick(d, c),
                            pick(logical, along)
                        ));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert_eq!(
        not_whole,
        ["shape menu top at 3", "analyzer drawer left at 3"]
    );
}
