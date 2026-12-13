//! End-to-end interaction smoke tests (session-7 retro P1).
//!
//! [`Rig`] drives [`SauceApp`] the way `iced_baseview`'s `run_instance` does: build an iced
//! `UserInterface` from [`SauceApp::view`] with the previous cache, feed it one real
//! `iced::Event::Mouse` with the matching cursor, `SauceApp::update` every message it
//! publishes, keep the cache, rebuild. A frame is a `RedrawRequested` pass, `draw` and a
//! tiny-skia screenshot of that same live `UserInterface`. Nothing here calls the interaction
//! layer or a canvas program directly, so the widget tree, `canvas::Program::update`, widget
//! state kept across rebuilds (iced's click counting) and the drawing of the live bands are all
//! in the loop. Expected values are the pure layer's: the zone table in
//! `graph/interaction/tests.rs` and `graph/mod.rs` `interaction_wiring_tests`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::advanced::clipboard;
use iced::advanced::renderer::{Headless, Style};
use iced::theme::Base;
use iced::{Event, Pixels, Point, Renderer, Size, Theme, mouse, window};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;
use sauceeq_dsp::band::{BandParams, Shape};

use crate::analyzer_view::SharedSource;
use crate::app::SauceApp;
use crate::backend::{BandParam, BandSlot, Call, EqSnapshot, MockBackend, ParamId, ParamValue};
use crate::graph::draw::nodes;
use crate::graph::layout::{FreqView, Layout};
use crate::regions::Regions;
use crate::scenes::REFERENCE_SIZE;
use crate::theme;
use crate::widgets::pairing::DOUBLE_CLICK_MS;

pub(crate) mod ab;
mod analyzer_panel;
mod arrow_keys;
pub(crate) mod band_clipboard;
mod bar_depth;
mod bar_look;
mod box_picker;
mod box_typed_entry;
mod bypass_view;
pub(crate) mod context_menu;
mod curve_drag;
mod curve_moments;
mod depth_curve;
mod dyn_display;
mod dyn_stay;
mod dyn_switch;
mod dyn_wells;
mod editor_close;
mod entry_odd;
mod held_shift;
pub(crate) mod help_menu;
mod hover_readout;
pub(crate) mod hoverpanel;
mod key_layout;
mod lost_release;
mod menu_look;
mod modifiers_focus;
mod output_entry;
mod output_panel;
mod overlap;
mod panel_look;
mod panel_routing;
mod plot_look;
mod proportional_q;
pub(crate) mod reset_and_slope_wheel;
pub(crate) mod scale_zoom;
mod smooth_wheel;
mod solo_sweep;
mod solo_view;
pub(crate) mod typed_entry;
pub(crate) mod window_size;

/// Physical frame size: the reference window at 100 %.
pub(crate) const W: u32 = 1187;
pub(crate) const H: u32 = 712;

/// A pixel (column, row).
pub(crate) type Px = (u32, u32);

/// The headless tiny-skia renderer every frame here is drawn with.
pub(crate) fn headless() -> Renderer {
    iced::futures::executor::block_on(<Renderer as Headless>::new(
        theme::FONT,
        Pixels(16.0),
        Some("tiny-skia"),
    ))
    .expect("headless tiny-skia renderer")
}

/// The app on a recording backend, a headless renderer and the shell's loop state.
pub(crate) struct Rig {
    pub(crate) app: SauceApp,
    pub(crate) mock: MockBackend,
    pub(crate) renderer: Renderer,
    pub(crate) cache: Cache,
    pub(crate) cursor: mouse::Cursor,
    /// What [`Rig::advance`] added to the frame clock: every `RedrawRequested` instant the rig
    /// sends is a fixed base ([`crate::bar::highlight::fixed_instant`]) plus this, so the bars
    /// see one instant unless a test advances the clock.
    clock: Duration,
}

impl Rig {
    /// The rig on the product layout ([`SauceApp::new`]), for tests that read its pixels.
    pub(crate) fn product() -> Self {
        Self::product_with(EqSnapshot::default())
    }

    /// The product rig on a backend holding `snapshot`.
    fn product_with(snapshot: EqSnapshot) -> Self {
        Self::with_regions(snapshot, &Regions::PRODUCT)
    }

    /// The rig on `regions` on a backend holding `snapshot` (the regions type's own tests; every
    /// other test names its layout through the two constructors above).
    pub(crate) fn with_regions(snapshot: EqSnapshot, regions: &'static Regions) -> Self {
        let mock = MockBackend::new(snapshot);
        let mut app = SauceApp::with_regions(Arc::new(mock.clone()), regions);
        // The window the rig builds the interface at, as the editor tells a new app.
        app.update(crate::app::Message::Resized(REFERENCE_SIZE));
        let renderer = headless();
        let (cache, cursor) = (Cache::default(), mouse::Cursor::Unavailable);
        Rig {
            app,
            mock,
            renderer,
            cache,
            cursor,
            clock: Duration::ZERO,
        }
    }

    /// The frame clock's now: a fixed base plus what [`Rig::advance`] added.
    fn now(&self) -> Instant {
        crate::bar::highlight::fixed_instant() + self.clock
    }

    /// Lets `d` pass on the frame clock: a redraw pass now — the shell's
    /// frame after the last event, which starts a fade an event began (`menus::Fade`) — then
    /// every later `RedrawRequested` instant `d` later. A test that frames a just-opened shape or
    /// slope menu calls it past the fade's end first.
    fn advance(&mut self, d: Duration) {
        let cache = std::mem::take(&mut self.cache);
        let mut ui =
            UserInterface::build(self.app.view(), REFERENCE_SIZE, cache, &mut self.renderer);
        let redraw = [Event::Window(window::Event::RedrawRequested(self.now()))];
        let mut messages = Vec::new();
        let r = &mut self.renderer;
        let _ = ui.update(&redraw, self.cursor, r, &mut clipboard::Null, &mut messages);
        assert!(messages.is_empty(), "a redraw publishes nothing");
        self.cache = ui.into_cache();
        self.clock += d;
    }

    /// One shell iteration for `event`: the cursor follows `CursorMoved` first, as the shell's
    /// window state does, then build → update → cache → `SauceApp::update` each message.
    pub(crate) fn send(&mut self, event: mouse::Event) {
        if let mouse::Event::CursorMoved { position } = event {
            self.cursor = mouse::Cursor::Available(position);
        }
        self.send_event(Event::Mouse(event));
    }

    /// One shell iteration for any `event` (keyboard ones included), the cursor as it is.
    pub(crate) fn send_event(&mut self, event: Event) {
        self.send_event_seen(event);
    }

    /// [`Rig::send`], returning the messages the interface published (each already through
    /// `SauceApp::update`).
    pub(crate) fn send_seen(&mut self, event: mouse::Event) -> Vec<crate::app::Message> {
        if let mouse::Event::CursorMoved { position } = event {
            self.cursor = mouse::Cursor::Available(position);
        }
        self.send_event_seen(Event::Mouse(event))
    }

    /// [`Rig::send_event`], returning the messages the interface published.
    pub(crate) fn send_event_seen(&mut self, event: Event) -> Vec<crate::app::Message> {
        let cache = std::mem::take(&mut self.cache);
        let mut ui =
            UserInterface::build(self.app.view(), REFERENCE_SIZE, cache, &mut self.renderer);
        let mut messages = Vec::new();
        let events = [event];
        let r = &mut self.renderer;
        let _ = ui.update(&events, self.cursor, r, &mut clipboard::Null, &mut messages);
        self.cache = ui.into_cache();
        for message in messages.clone() {
            self.app.update(message);
        }
        messages
    }

    pub(crate) fn move_to(&mut self, x: f32, y: f32) {
        let position = Point::new(x, y);
        self.send(mouse::Event::CursorMoved { position });
    }

    pub(crate) fn press(&mut self) {
        self.send(mouse::Event::ButtonPressed(mouse::Button::Left));
    }

    pub(crate) fn release(&mut self) {
        self.send(mouse::Event::ButtonReleased(mouse::Button::Left));
    }

    /// Press + release + press + release where the pointer is, timed: the shared pairing
    /// (`widgets::pairing`) only makes the second press a double within `DOUBLE_CLICK_MS`.
    pub(crate) fn double_click(&mut self) {
        let start = Instant::now();
        for _ in 0..2 {
            self.press();
            self.release();
        }
        let took = start.elapsed();
        assert!(
            took.as_secs_f64() * 1000.0 < DOUBLE_CLICK_MS,
            "double-click took {took:?}"
        );
    }

    /// The shell's draw: one `RedrawRequested` pass on the live interface, `draw`, screenshot.
    pub(crate) fn frame(&mut self) -> Vec<u8> {
        let cache = std::mem::take(&mut self.cache);
        let mut ui =
            UserInterface::build(self.app.view(), REFERENCE_SIZE, cache, &mut self.renderer);
        let mut messages = Vec::new();
        let redraw = [Event::Window(window::Event::RedrawRequested(self.now()))];
        let r = &mut self.renderer;
        let _ = ui.update(&redraw, self.cursor, r, &mut clipboard::Null, &mut messages);
        assert!(
            messages.is_empty(),
            "a redraw publishes nothing: {messages:?}"
        );
        let theme = Theme::Dark;
        let base = theme.base();
        let text_color = base.text_color;
        ui.draw(
            &mut self.renderer,
            &theme,
            &Style { text_color },
            self.cursor,
        );
        let size = Size::new(W, H);
        let rgba = self.renderer.screenshot(size, 1.0, base.background_color);
        self.cache = ui.into_cache();
        assert_eq!(rgba.len(), (W * H * 4) as usize);
        rgba
    }

    /// The one used band.
    pub(crate) fn only(&self) -> BandParams {
        let state = self.app.state();
        let used = state.used_bands();
        assert_eq!(used.len(), 1, "used bands: {used:?}");
        state.snapshot.band(used[0]).params
    }

    /// The display's layout, as `SauceApp::update` builds it (the app's regions, the chosen
    /// range, the state's frequency view).
    pub(crate) fn layout(&self) -> Layout {
        let state = self.app.state();
        let (range, view) = (state.snapshot.display_range, state.view);
        Layout::new(REFERENCE_SIZE, self.app.regions(), range, view)
    }

    /// Pixel of the drawn centre of `band`'s node (`nodes::centre`).
    pub(crate) fn centre(&self, band: &BandParams) -> Px {
        let c = nodes::centre(band, &self.layout());
        (c.x as u32, c.y as u32)
    }

    /// The window point standing for `hz` and `db` on the rig's display, found through its own
    /// layout: the pointer column of `hz`
    /// (`Layout::pointer_x_of_freq`) and the scale row of `db` at the rig's range
    /// (`Layout::y_of_db`), each rounded to the whole pixel.
    fn spot(&self, hz: f64, db: f64) -> (f32, f32) {
        let l = self.layout();
        let (x, y) = (l.pointer_x_of_freq(hz), l.y_of_db(db));
        (x.round() as f32, y.round() as f32)
    }
}

/// A whole-pixel window point as a frame pixel.
fn px((x, y): (f32, f32)) -> Px {
    (x as u32, y as u32)
}

pub(crate) fn rgb(img: &[u8], (x, y): Px) -> [i32; 3] {
    let i = ((y * W + x) * 4) as usize;
    [img[i], img[i + 1], img[i + 2]].map(i32::from)
}

/// The ±8 px box around `c`.
fn around(c: Px) -> impl Iterator<Item = Px> {
    (c.1 - 8..=c.1 + 8).flat_map(move |y| (c.0 - 8..=c.0 + 8).map(move |x| (x, y)))
}

/// `colour` moved half-way to white on each sRGB channel, `v + (1 − v) × 0.5` — the formula of
/// the drawing's `nodes::toward_white` at 0.5, computed here so the dot finder does not depend
/// on a drawing helper ("The dot finder").
fn half_way_to_white(colour: iced::Color) -> iced::Color {
    let up = |v: f32| v + (1.0 - v) * 0.5;
    iced::Color::from_rgb(up(colour.r), up(colour.g), up(colour.b))
}

/// The dot finder's window for a band of colour `colour`: every channel between the band colour
/// and [`half_way_to_white`] of it (the disc's centre → rim gradient), ±10 for antialiasing.
fn on_dot(colour: iced::Color) -> impl Fn([i32; 3]) -> bool {
    let lo = rgb(&colour.into_rgba8(), (0, 0));
    let hi = rgb(&half_way_to_white(colour).into_rgba8(), (0, 0));
    move |p: [i32; 3]| (0..3).all(|i| p[i] >= lo[i] - 10 && p[i] <= hi[i] + 10)
}

/// Pixels of the box around `c` on band 1's disc: every channel between the band colour and
/// halfway to white (the disc's centre → rim gradient), ±10 for antialiasing.
fn node_pixels(img: &[u8], c: Px) -> usize {
    let on_disc = on_dot(theme::band_colour(0));
    around(c).filter(|&p| on_disc(rgb(img, p))).count()
}

/// The dot's body pixel nearest `c` (F-b3): of the box around `c`, the nearest
/// pixel (ties: the smaller row, then the smaller column) in the dot finder's window
/// ([`on_dot`]) for the band colour `colour`. `None` when no pixel of the box is in it: a test
/// never falls back to the centre.
fn body_pixel(img: &[u8], c: Px, colour: iced::Color) -> Option<Px> {
    let on_body = on_dot(colour);
    around(c)
        .filter(|&p| on_body(rgb(img, p)))
        .min_by_key(|&(x, y)| {
            let (dx, dy) = (i64::from(x) - i64::from(c.0), i64::from(y) - i64::from(c.1));
            (dx * dx + dy * dy, y, x)
        })
}

/// The 49 pixels whose offsets from `c` keep dx² + dy² ≤ 16: inside the dot's own body
/// (F-a6).
fn within_4_px(c: Px) -> impl Iterator<Item = Px> {
    (-4i64..=4).flat_map(move |dy| {
        (-4i64..=4)
            .filter(move |dx| dx * dx + dy * dy <= 16)
            .map(move |dx| {
                let at = |v: u32, d: i64| u32::try_from(i64::from(v) + d).expect("in the frame");
                (at(c.0, dx), at(c.1, dy))
            })
    })
}

/// Pixels of the box around `c` that differ between `a` and `b`.
fn changed_around(a: &[u8], b: &[u8], c: Px) -> usize {
    around(c).filter(|&p| rgb(a, p) != rgb(b, p)).count()
}

/// Pixels of the whole frame that differ between `a` and `b`.
pub(crate) fn changed(a: &[u8], b: &[u8]) -> usize {
    let (a, b) = (a.as_chunks::<4>().0, b.as_chunks::<4>().0);
    a.iter().zip(b).filter(|(p, q)| p != q).count()
}

/// Double-click creates, a 37 px drag moves, a wheel notch changes Q: through iced, on screen.
#[test]
fn double_click_drag_and_wheel_through_the_app() {
    let mut rig = Rig::product();
    // The empty display with the pointer outside it (inside, the hover preview shows).
    let empty = rig.frame();
    // Off the band: 600 px right of the press, on its row.
    let (x, y) = rig.spot(75.201, -9.41);
    let off = (x + 600.0, y);
    rig.move_to(x, y);

    // Create. 75.201 Hz, −9.41 dB: background zone, one Bell there per double-click (zone
    // table).
    rig.double_click();
    let band = rig.only();
    assert_eq!(band.shape, Shape::Bell);
    assert!((band.gain_db + 9.41).abs() <= 0.03, "{band:?}");
    rig.mock.assert_bracketed();
    assert_eq!(rig.mock.snapshot(), rig.app.state().snapshot);
    let at = rig.centre(&band);
    let created = rig.frame();
    assert_eq!(
        node_pixels(&empty, at),
        0,
        "no node colour at {at:?} before"
    );
    let n = node_pixels(&created, at);
    assert!(n >= 20, "create: {n} node pixels at {at:?} (≥ 20)");
    assert!(
        changed_around(&empty, &created, at) >= 20,
        "create: frame unchanged at {at:?}"
    );

    // Drag: 37 px up at the default range = +2.0 dB (`interaction_wiring_tests`), in 3 moves.
    rig.press();
    for dy in [12.0, 25.0, 37.0] {
        rig.move_to(x, y - dy);
    }
    rig.release();
    let dragged = rig.only();
    let rise = dragged.gain_db - band.gain_db;
    assert!((rise - 2.0).abs() < 1e-9, "drag: gain +{rise} dB");
    rig.mock.assert_bracketed();
    let to = rig.centre(&dragged);
    assert_eq!(to, (at.0, at.1 - 37));
    let moved = rig.frame();
    let n = node_pixels(&moved, to);
    assert!(n >= 20, "drag: {n} node pixels at {to:?} (≥ 20)");
    // The hovered node's parameter display sits below it, over the old
    // centre; with the pointer off the band and the box's fade run out, the old centre is bare.
    rig.move_to(off.0, off.1);
    run_out_fade(&mut rig);
    let bare = rig.frame();
    let left = changed_around(&empty, &bare, at);
    rig.move_to(x, y - 37.0);
    assert_eq!(
        left, 0,
        "drag: {left} px at the old centre {at:?} differ from the empty display"
    );

    // Wheel: one notch up over the node, Q 1 → 1600^−0.004 = 0.970920 (the traced one-up;
    // `interaction_wiring_tests`), the display's first notch (no acceleration).
    rig.mock.clear_calls();
    let delta = mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 };
    rig.send(mouse::Event::WheelScrolled { delta });
    let wheeled = rig.only();
    let notch_up = crate::graph::interaction::measured::NOTCH_UP;
    let ok = crate::graph::interaction::measured::exact(wheeled.q, notch_up);
    assert!(ok, "wheel: Q {}", wheeled.q);
    let id = rig.app.state().used_bands()[0];
    let q = ParamId::Band(id, BandParam::Q);
    let calls = rig.mock.calls();
    assert_eq!(calls.first(), Some(&Call::Begin(q)), "wheel: {calls:?}");
    assert!(
        calls
            .iter()
            .any(|c| matches!(c, Call::Set(p, _) if *p == q))
    );
    assert_eq!(calls.last(), Some(&Call::End(q)), "wheel: {calls:?}");
    rig.mock.assert_bracketed();
    let narrowed = rig.frame();
    assert!(
        node_pixels(&narrowed, to) >= 20,
        "wheel: node still at {to:?}"
    );
    // The hovered node's parameter display shows the new Q text, and the
    // band's hover fill is redrawn with it; the curves themselves are checked with neither
    // drawn, outside the box, against the bare frame from before the wheel.
    let (min, max) = param_box(&rig, &wheeled);
    let in_box = |(x, y): Px| (min.0..=max.0).contains(&x) && (min.1..=max.1).contains(&y);
    let frame = || (0..H).flat_map(|y| (0..W).map(move |x| (x, y)));
    let text = frame().filter(|&p| in_box(p) && rgb(&moved, p) != rgb(&narrowed, p));
    assert!(
        text.count() > 0,
        "wheel: the box's Q text at {min:?}…{max:?}"
    );
    rig.move_to(off.0, off.1);
    run_out_fade(&mut rig);
    let after = rig.frame();
    let curves = frame().filter(|&p| !in_box(p) && rgb(&bare, p) != rgb(&after, p));
    // 2617 px at the time of writing; 6 when the bands layer keeps its cache on a Q change.
    let n = curves.count();
    assert!(n >= 200, "wheel: {n} px outside the box changed (≥ 200)");
}

/// Presses on the bars never reach the display: a double-click on "Help"
/// creates no band and only opens the Help menu, which Escape closes with the
/// frame as before; one just below its hit rectangle still creates.
#[test]
fn a_double_click_on_help_creates_no_band() {
    let mut rig = Rig::product();
    // Help's hit rect (`bar::layout::help_rect`); "below" is 14 px under it, on the display.
    let help = crate::bar::layout::help_rect(rig.app.regions(), REFERENCE_SIZE);
    let (on, below) = (help.center(), help.y + help.height + 14.0);
    rig.move_to(on.x, on.y);
    let before = rig.frame();
    rig.double_click();
    let used = rig.app.state().used_bands();
    assert!(used.is_empty(), "Help: created {used:?}");
    assert!(rig.mock.calls().is_empty(), "Help: host calls");
    assert!(rig.app.context_menu().is_open(), "Help: its menu");
    key_press(&mut rig, iced::keyboard::key::Named::Escape);
    assert_eq!(changed(&before, &rig.frame()), 0, "Help: frame changed");
    rig.move_to(on.x, below);
    rig.double_click();
    let used = rig.app.state().used_bands().len();
    assert_eq!(used, 1, "({}, {below}) is the display", on.x);
}

/// [`rig_with_bell`] built by `make` (`Rig::with` on the reference, `Rig::product_with` for a pixel
/// test).
pub(crate) fn rig_with_bell_by(
    make: fn(EqSnapshot) -> Rig,
    gain_db: f64,
) -> (Rig, BandParams, (f32, f32)) {
    let mut snapshot = EqSnapshot::default();
    let params = BandParams {
        gain_db,
        ..BandParams::default()
    };
    let (used, solo) = (true, false);
    snapshot.bands[0] = BandSlot { used, params, solo };
    let rig = make(snapshot);
    let band = rig.only();
    let (x, y) = rig.centre(&band);
    (rig, band, (x as f32 + 0.5, y as f32 + 0.5))
}

/// Alt-click bypass through iced: with Alt held (`ModifiersChanged`), a
/// click on the dot of a Bell 1 kHz +6 dB bypasses it as one gesture on Enabled and selects
/// nothing; the dot is then drawn differently — at least 20 of the 49 pixels within 4 px of its
/// centre change, the pointer on the dot in both frames (r ≤ 4 is the dot's
/// own opaque body, so a dot drawn the same leaves them equal). How it changes is look.
#[test]
fn an_alt_click_bypasses_the_band() {
    use iced::keyboard::{Event::ModifiersChanged, Modifiers};
    let (mut rig, band, (x, y)) = rig_with_bell_by(Rig::product_with, 6.0);
    let at = rig.centre(&band);
    rig.move_to(x, y);
    let before = rig.frame();
    rig.send_event(Event::Keyboard(ModifiersChanged(Modifiers::ALT)));
    rig.press();
    rig.release();
    rig.send_event(Event::Keyboard(ModifiersChanged(Modifiers::empty())));
    assert!(!rig.only().enabled, "bypassed");
    let id = rig.app.state().used_bands()[0];
    let p = ParamId::Band(id, BandParam::Enabled);
    let set = Call::Set(p, ParamValue::Bool(false));
    assert_eq!(rig.mock.calls(), [Call::Begin(p), set, Call::End(p)]);
    assert!(rig.app.state().selection.is_empty(), "selects nothing");
    let after = rig.frame();
    let n = within_4_px(at)
        .filter(|&q| rgb(&before, q) != rgb(&after, q))
        .count();
    assert!(
        n >= 20,
        "the bypassed dot is drawn as the enabled one: {n} of 49 px within 4 px of {at:?} differ"
    );
}

/// The frame of one bypassed band `params` on the product, selected alone or not selected, and
/// its dot's drawn centre (`nodes::centre`); no pointer.
fn bypassed_dot_frame(params: BandParams, selected: bool) -> (Vec<u8>, Px) {
    let mut snapshot = EqSnapshot::default();
    let (used, solo) = (true, false);
    snapshot.bands[0] = BandSlot { used, params, solo };
    let mut rig = Rig::product_with(snapshot);
    let id = rig.app.state().used_bands()[0];
    if selected {
        rig.app.state_mut().select_only(id);
    }
    let band = rig.only();
    assert!(!band.enabled, "bypassed in the model");
    if selected {
        assert_eq!(rig.app.state().selection.bands(), &[id], "selected alone");
    } else {
        assert!(rig.app.state().selection.is_empty(), "not selected");
    }
    let at = rig.centre(&band);
    (rig.frame(), at)
}

/// A selected bypassed band still shows
/// that it is selected. One bypassed band, rendered on the product selected and not selected at
/// the same place: its dot's region — the pixels within 10 px of its centre (dx² + dy² ≤ 100,
/// 317 px: today's selected rings reach 9.5, the design's knockout disc r 10) — differs in at
/// least 20 pixels between the two frames (the form F-b1, selected against unselected
/// rather than bypassed against enabled; the same place, so their positions explain none of
/// it). A Bell at 0 dB keeps the band's own curve on the 0 dB line and its fill without area,
/// so what selection does to them does not reach the region as a count of 20 (a mutant that
/// did so passed). How the selection shows (ring, grey) is look.
#[test]
fn a_selected_bypassed_band_still_shows_it_is_selected() {
    let params = BandParams {
        enabled: false,
        gain_db: 0.0,
        ..BandParams::default()
    };
    let (selected, at) = bypassed_dot_frame(params, true);
    let (unselected, here) = bypassed_dot_frame(params, false);
    assert_eq!(at, here, "the dot at the same place in both frames");
    let region = (-10i64..=10).flat_map(|dy| {
        (-10i64..=10)
            .filter(move |dx| dx * dx + dy * dy <= 100)
            .map(move |dx| {
                let on = |v: u32, d: i64| u32::try_from(i64::from(v) + d).expect("in the frame");
                (on(at.0, dx), on(at.1, dy))
            })
    });
    let n = region
        .filter(|&p| rgb(&selected, p) != rgb(&unselected, p))
        .count();
    assert!(
        n >= 20,
        "the selected bypassed dot is drawn as the unselected one: {n} of 317 px within 10 px \
         of {at:?} differ"
    );
}

/// On the curve only iced's double-click creates (the zone table: a single click there makes
/// nothing; (495, 277) → Bell 300.51 Hz 0 dB), so this needs the click count kept in the
/// display's widget state across rebuilds.
#[test]
fn double_click_on_the_curve_needs_iced_click_counting() {
    let mut rig = Rig::product();
    // On the flat curve: 1 px below its row (0 dB).
    let on_curve = |rig: &Rig, hz: f64| {
        let (x, y) = rig.spot(hz, 0.0);
        (x, y + 1.0)
    };
    let (x, y) = on_curve(&rig, 1000.0);
    rig.move_to(x, y);
    let empty = rig.frame();
    rig.press();
    rig.release();
    assert!(
        rig.app.state().used_bands().is_empty(),
        "a single click on the curve"
    );
    assert_eq!(
        changed(&empty, &rig.frame()),
        0,
        "single click: frame changed"
    );
    // ≥ 6 px away, so the single click above does not pair with the next press.
    let (x, y) = on_curve(&rig, 300.51);
    rig.move_to(x, y);
    rig.double_click();
    let band = rig.only();
    assert_eq!((band.shape, band.gain_db), (Shape::Bell, 0.0));
    let layout = (rig.layout()).with_analyzer_range(rig.app.state().snapshot.analyzer.range);
    let off = layout.x_of_freq(band.freq_hz) - layout.x_of_freq(300.51);
    assert!(off.abs() <= 0.5, "{band:?}: {off} px off 300.51 Hz");
    rig.mock.assert_bracketed();
    let at = rig.centre(&band);
    let n = node_pixels(&rig.frame(), at);
    assert!(n >= 20, "curve create: {n} node pixels at {at:?} (≥ 20)");
}

/// The luma change of pixel `p` between frames `a` and `b`.
fn luma_change(a: &[u8], b: &[u8], p: Px) -> f64 {
    let l =
        |c: [i32; 3]| 0.299 * f64::from(c[0]) + 0.587 * f64::from(c[1]) + 0.114 * f64::from(c[2]);
    (l(rgb(b, p)) - l(rgb(a, p))).abs()
}

/// Row of the preview curve the pure layer computes for a pointer at (`x`, `y`), in column `c`.
fn preview_row(rig: &Rig, (x, y): (f64, f64), c: u32) -> u32 {
    use crate::graph::geometry;
    let layout = (rig.layout()).with_analyzer_range(rig.app.state().snapshot.analyzer.range);
    let band =
        crate::graph::interaction::create::on_background(&layout, geometry::Point::new(x, y));
    let db = geometry::band_db(&band, layout.freq_of_x(f64::from(c)));
    layout.y_of_db(db).round() as u32
}

/// The creation preview through iced: a move over the empty display (no button) draws the
/// preview near the pointer, on both sides, and creates nothing. How strongly, and that nothing
/// is drawn beyond its fade (118 px) and glow (28 px), is today's look:
/// `plot_look::preview_peaks_18_and_ends_130_px_from_the_pointer_through_the_app`.
#[test]
fn hover_shows_the_preview_near_the_pointer() {
    let mut rig = Rig::product();
    let outside = rig.frame();
    let (x, y) = rig.spot(5000.0, -6.1);
    rig.move_to(x, y);
    assert!(rig.app.state().hover.is_some_and(|h| h.preview.is_some()));
    let hovered = rig.frame();
    let at = px((x, y)).0;
    for c in [at - 20, at - 10, at + 10, at + 20, at + 40] {
        let r = preview_row(&rig, (f64::from(x), f64::from(y)), c);
        let peak = (r - 2..=r + 2)
            .map(|y| luma_change(&outside, &hovered, (c, y)))
            .fold(0.0, f64::max);
        assert!(peak > 0.0, "column {c}: curve Δ{peak:.1} near row {r}");
    }
    assert!(
        rig.app.state().used_bands().is_empty(),
        "hovering creates nothing"
    );
}

/// The preview's dashes through iced, F-b2-6 (re-stated — the
/// row's fact: dashed while a band is selected, one unbroken line with none, Ctrl changing
/// neither; the dash's period and direction are look). With BELL1 (created and selected by a
/// double-click at 1 kHz / +6 dB) the preview at 5 kHz / −6.1 dB is dashed: over the columns
/// pointer.x − 40 … + 40 it is drawn in separate runs of columns with gaps between them (three
/// gaps or more); on the empty display (none selected) at the same point it is one unbroken
/// line (every one of those columns drawn). A column is drawn where some pixel within ± 2 rows
/// of the preview's row there changes a channel by more than 46 levels — more than A-05's fill
/// under the no-selection preview (α ≤ 0.18) or the grid's near-pointer tint can, so only the
/// stroke counts (F-b3-11's bound). With Ctrl held (`ModifiersChanged`), still and after a 2 px
/// move, the frame equals the frame without Ctrl (as replayed), in both
/// states.
#[test]
fn with_a_band_selected_the_preview_is_dashed() {
    use iced::keyboard::{Event::ModifiersChanged, Modifiers};
    /// The most A-05's fill (α ≤ 0.18) changes a channel: 0.18 × 255.
    const FILL_MOST: i32 = 46;
    let drawn_columns = |rig: &Rig, outside: &[u8], hovered: &[u8], (x, y): (f32, f32)| {
        let at = px((x, y)).0;
        (at - 40..=at + 40)
            .map(|c| {
                let r = preview_row(rig, (f64::from(x), f64::from(y)), c);
                (r - 2..=r + 2).any(|y| {
                    let (a, b) = (rgb(outside, (c, y)), rgb(hovered, (c, y)));
                    (0..3).any(|k| (a[k] - b[k]).abs() > FILL_MOST)
                })
            })
            .collect::<Vec<bool>>()
    };
    // Ctrl held still, then a 2 px move with it held, then released there: each frame equals
    // the one without Ctrl at the same point.
    let ctrl_changes_nothing = |rig: &mut Rig, (x, y): (f32, f32), what: &str| {
        let plain = rig.frame();
        rig.send_event(Event::Keyboard(ModifiersChanged(Modifiers::CTRL)));
        assert!(
            rig.frame() == plain,
            "{what}: Ctrl held still changes the frame"
        );
        rig.move_to(x + 2.0, y);
        let moved = rig.frame();
        rig.send_event(Event::Keyboard(ModifiersChanged(Modifiers::empty())));
        assert!(
            rig.frame() == moved,
            "{what}: Ctrl held over a 2 px move changes the frame"
        );
    };

    let mut rig = Rig::product();
    let (x, y) = rig.spot(1000.0, 6.0);
    rig.move_to(x, y);
    rig.double_click();
    assert_eq!(rig.only().gain_db, 6.0);
    assert_eq!(rig.app.state().selection.bands().len(), 1);
    rig.send(mouse::Event::CursorLeft);
    let outside = rig.frame();
    let p = rig.spot(5000.0, -6.1);
    rig.move_to(p.0, p.1);
    let dashed = rig.frame();
    let drawn = drawn_columns(&rig, &outside, &dashed, p);
    // Gaps: runs of undrawn columns with a drawn column on each side.
    let gaps = (drawn.windows(2))
        .filter(|w| w[0] && !w[1])
        .count()
        .saturating_sub(usize::from(!drawn[drawn.len() - 1]));
    println!("F-b2-6: drawn columns {drawn:?}, gaps {gaps}");
    assert!(
        drawn.iter().any(|&d| d) && gaps >= 3,
        "BELL1 selected: separate runs with gaps between them: {drawn:?}"
    );
    ctrl_changes_nothing(&mut rig, p, "BELL1 selected");

    let mut rig = Rig::product();
    let outside = rig.frame();
    rig.move_to(p.0, p.1);
    assert!(rig.app.state().selection.bands().is_empty());
    let solid = rig.frame();
    let drawn = drawn_columns(&rig, &outside, &solid, p);
    assert!(
        drawn.iter().all(|&d| d),
        "none selected: one unbroken line: {drawn:?}"
    );
    ctrl_changes_nothing(&mut rig, p, "none selected");
}

/// A click inside a fill through iced, the D3 probe: BELL1 created by a double-click at (664, 165), then
/// deselected by a background click; a click at (664, 225), inside its fill 60 px below the
/// dot, selects it and creates nothing (it once created a second band); a second
/// single click in the fill, 10 px lower so iced does not pair it into a double-click (which
/// creates in an area), keeps it selected (it deselected).
#[test]
fn click_in_a_band_fill_selects_it_and_creates_nothing() {
    let mut rig = Rig::product();
    let dot = rig.spot(1000.0, 6.0);
    rig.move_to(dot.0, dot.1);
    rig.double_click();
    let id = rig.app.state().used_bands()[0];
    let background = rig.spot(75.201, -17.5);
    rig.move_to(background.0, background.1);
    rig.press();
    rig.release();
    assert!(
        rig.app.state().selection.is_empty(),
        "background click deselects"
    );
    // The deselect's fades run out, then the hover fill's arrival (`graph::fades`).
    crate::graph::fades_product_tests::run_out(&mut rig.app);
    let deselected = rig.frame();
    rig.mock.clear_calls();
    // The probe: 60 px below the dot, in BELL1's fill.
    let probe = (dot.0, dot.1 + 60.0);
    rig.move_to(probe.0, probe.1);
    crate::graph::fades_product_tests::run_out(&mut rig.app);
    let hovered = rig.frame();
    assert!(
        luma_change(&deselected, &hovered, px(probe)) > 0.0,
        "the hovered fill shows at the probe"
    );
    for y in [probe.1, probe.1 + 10.0] {
        rig.move_to(probe.0, y);
        rig.press();
        rig.release();
        assert_eq!(rig.app.state().used_bands(), [id], "no band created");
        assert_eq!(rig.app.state().selection.bands(), &[id], "selected");
    }
    assert!(rig.mock.calls().is_empty(), "no parameter reached the host");
}

/// Rev 2 item 6 through iced: `CursorLeft` clears the hover, and the frame is the one drawn
/// with the pointer outside.
#[test]
fn cursor_left_clears_the_hover() {
    let mut rig = Rig::product();
    let outside = rig.frame();
    let (x, y) = rig.spot(5000.0, -6.1);
    rig.move_to(x, y);
    assert!(rig.app.state().hover.is_some());
    assert!(changed(&outside, &rig.frame()) > 0, "preview drawn");
    rig.send(mouse::Event::CursorLeft);
    assert_eq!(rig.app.state().hover, None);
    assert_eq!(changed(&outside, &rig.frame()), 0, "preview gone");
}

/// Rev 2 item 4 through iced: the host sets BELL1's gain to 0 dB while the pointer rests in its
/// area (595, 234); the shell's next redraw replays the pointer position, so the hover drops the
/// band (its area is gone) for the background preview there. (off the box,
/// which the flat band's node at y 276 moves to rows 199…256 over (664, 225), the old resting
/// point; a box under the pointer takes it, so the display would replay nothing there.
/// The point is 42 px above the flat curve — at the earlier (640, 260), 16 px
/// above it, no creation preview shows any more (none within 32 px) —
/// and left of the box's columns; BELL1's own curve passes about 12 px above it.)
#[test]
fn host_change_under_a_resting_pointer_refreshes_the_hover() {
    let mut rig = Rig::product();
    let (x, y) = rig.spot(1000.0, 6.0);
    rig.move_to(x, y);
    rig.double_click();
    let id = rig.app.state().used_bands()[0];
    // 42 px above the flat curve's row (0 dB), left of the box's columns.
    let (x, y) = rig.spot(610.0, 0.0);
    rig.move_to(x, y - 42.0);
    let _ = rig.frame();
    assert!(rig.app.state().hover.is_some_and(|h| h.band == Some(id)));
    let gain = ParamId::Band(id, BandParam::Gain);
    rig.mock
        .host_set(gain, crate::backend::ParamValue::Float(0.0));
    rig.app.update(crate::app::Message::HostChanged);
    // The shell's redraw pass (vendor/iced_baseview `shell/mod.rs`): `RedrawRequested`, then
    // every message it publishes goes to `SauceApp::update`.
    let cache = std::mem::take(&mut rig.cache);
    let mut ui = UserInterface::build(rig.app.view(), REFERENCE_SIZE, cache, &mut rig.renderer);
    let mut messages = Vec::new();
    let redraw = [Event::Window(
        window::Event::RedrawRequested(Instant::now()),
    )];
    let r = &mut rig.renderer;
    let _ = ui.update(&redraw, rig.cursor, r, &mut clipboard::Null, &mut messages);
    rig.cache = ui.into_cache();
    assert_eq!(messages.len(), 1, "one replayed move");
    for message in messages {
        rig.app.update(message);
    }
    let hover = rig.app.state().hover.expect("hover");
    assert_eq!(hover.band, None, "BELL1 is flat now: no area");
    assert!(
        hover.preview.is_some(),
        "the background preview at the pointer"
    );
}

// ---- Band panel -----------------------------------------------------------

/// The panel's body + hump rows at the reference window (y 531–655).
const PANEL_ROWS: std::ops::RangeInclusive<u32> = 531..=655;

/// Pixels in columns `cols` × [`PANEL_ROWS`] that differ between `a` and `b`.
fn changed_in(a: &[u8], b: &[u8], cols: std::ops::RangeInclusive<u32>) -> usize {
    PANEL_ROWS
        .flat_map(|y| cols.clone().map(move |x| (x, y)))
        .filter(|&p| rgb(a, p) != rgb(b, p))
        .count()
}

/// Selects the rig's band 1 with a click on its dot (`(x, y)`, the dot centre).
pub(crate) fn click_dot(rig: &mut Rig, (x, y): (f32, f32)) {
    rig.move_to(x, y);
    rig.press();
    rig.release();
    let id = sauceeq_dsp::band::BandId::new(0).expect("id");
    assert_eq!(
        rig.app.state().selection.bands(),
        &[id],
        "dot click selects"
    );
}

/// The centre of the panel's knob `k` as drawn now: the panel's origin and the knob's centre on
/// the rig's layout (`panel::widget::origin`, `KnobId::centre_on`).
fn knob_centre(rig: &Rig, k: crate::panel::KnobId) -> Point {
    k.centre_on(panel_origin(rig), rig.app.regions())
}

/// Knob `k`'s label box as drawn now: the columns of its advance from its line box's left edge
/// and the line box's rows (`KnobId::label_line` on the rig's layout, `LABEL_PX` rows).
fn label_region(
    rig: &Rig,
    k: crate::panel::KnobId,
) -> (std::ops::RangeInclusive<u32>, std::ops::RangeInclusive<u32>) {
    use crate::knob::widget::LABEL_PX;
    let (o, regions) = (panel_origin(rig), rig.app.regions());
    let line = k.label_line(o, regions);
    let w = crate::bar::draw::advance(k.label(), crate::theme::FONT_SEMIBOLD, LABEL_PX);
    let (x, y) = (line.x as u32, line.y as u32);
    (x..=(line.x + w).ceil() as u32, y..=y + LABEL_PX as u32)
}

/// The panel's origin as drawn now (`panel::widget::origin`): its left border column and top
/// border row, which its body points are offsets from.
fn panel_origin(rig: &Rig) -> Point {
    let model = crate::panel::Model::of(rig.app.state()).expect("a panel");
    let o = crate::panel::widget::origin(&model, REFERENCE_SIZE, rig.app.regions());
    o.expect("fits")
}

/// A created band is selected and the panel appears under it once its arrival has run (the
/// creating double-click's fade in, `panel::fade`) (node x 300 → body columns 80–520).
#[test]
fn creating_a_band_shows_the_panel() {
    let mut rig = Rig::product();
    let (x, y) = rig.spot(75.201, -9.41);
    rig.move_to(x, y);
    let empty = rig.frame();
    rig.double_click();
    assert_eq!(rig.app.state().selection.len(), 1);
    crate::panel::band_controls_product_tests::run_out_block(&mut rig.app);
    let shown = rig.frame();
    let n = changed_in(&empty, &shown, 90..=510);
    assert!(n >= 30_000, "panel body: only {n} px changed");
    let right = changed_in(&empty, &shown, 540..=1000);
    assert_eq!(right, 0, "nothing right of the panel");
}

/// Knob drag wiring: a 40 px upward drag on FREQ (575.5, 597.5) raises the frequency by the
/// knob's drag rate, moves the node and is one bracketed host gesture.
#[test]
fn dragging_the_freq_knob_up_raises_the_frequency() {
    use crate::knob::constants::DRAG_PX_FULL_RANGE_PLACEHOLDER as FULL;
    use sauceeq_dsp::units::freq;
    let (mut rig, band, dot) = rig_with_bell_by(Rig::product_with, 0.0);
    click_dot(&mut rig, dot);
    let before = rig.frame();
    let at = rig.centre(&band);
    rig.mock.clear_calls();
    let k = knob_centre(&rig, crate::panel::KnobId::Freq);
    rig.move_to(k.x, k.y);
    rig.press();
    for dy in [12.0, 27.0, 40.0] {
        rig.move_to(k.x, k.y - dy);
    }
    rig.release();
    let p = rig.only();
    let want = freq::normalized_to_hz(freq::hz_to_normalized(1000.0) + 40.0 / FULL);
    let off = p.freq_hz / want - 1.0;
    assert!(off.abs() < 1e-9, "{} Hz, want {want}", p.freq_hz);
    assert_eq!(
        (p.gain_db, p.q),
        (band.gain_db, band.q),
        "only the frequency"
    );
    let f = ParamId::Band(rig.app.state().used_bands()[0], BandParam::Freq);
    let calls = rig.mock.calls();
    assert_eq!(calls.first(), Some(&Call::Begin(f)), "{calls:?}");
    assert_eq!(calls.last(), Some(&Call::End(f)), "{calls:?}");
    rig.mock.assert_bracketed();
    let moved = rig.frame();
    let to = rig.centre(&p);
    assert!(to.0 > at.0 + 200, "node at {to:?}, was {at:?}");
    assert!(node_pixels(&moved, to) >= 20, "node not drawn at {to:?}");
    assert_eq!(node_pixels(&before, to), 0);
    assert!(
        changed_around(&before, &moved, at) >= 20,
        "old dot still drawn"
    );
}

/// A click or double-click on the panel body (below the slope text left of FREQ, and in the hump
/// beside GAIN) neither creates nor deselects, and changes nothing on screen. (480, 620), the
/// first point once, is on the slope text, which now opens its menu.
#[test]
fn a_click_inside_the_panel_body_creates_and_deselects_nothing() {
    let (mut rig, band, dot) = rig_with_bell_by(Rig::product_with, 0.0);
    click_dot(&mut rig, dot);
    rig.mock.clear_calls();
    // Panel-local: below the slope text left of FREQ, and a bare body pixel from the rig's
    // layout (`Regions::panel_bare_point`; the block has no hump, so
    // the hump point beside GAIN, (172, -2), left the body).
    let o = panel_origin(&rig);
    let bare = rig.app.regions().panel_bare_point;
    for (dx, dy) in [(56.0, 91.0), (bare.x + 0.5, bare.y + 0.5)] {
        let (x, y) = (o.x + dx, o.y + dy);
        rig.move_to(x, y);
        let before = rig.frame();
        rig.press();
        rig.release();
        rig.double_click();
        assert_eq!(rig.app.state().selection.len(), 1, "({x}, {y}) deselected");
        assert_eq!(rig.only(), band, "({x}, {y}) changed the band");
        assert!(rig.mock.calls().is_empty(), "({x}, {y}): host calls");
        let n = changed(&before, &rig.frame());
        assert_eq!(n, 0, "({x}, {y}): frame changed");
    }
}

/// A click on the empty background deselects and the panel hides once its hold and fade out
/// have run (`panel::fade`).
#[test]
fn a_click_on_the_background_hides_the_panel() {
    let (mut rig, _, dot) = rig_with_bell_by(Rig::product_with, 0.0);
    let (x, y) = rig.spot(75.201, -9.41);
    rig.move_to(x, y);
    let unselected = rig.frame();
    click_dot(&mut rig, dot);
    rig.move_to(x, y);
    let selected = rig.frame();
    let n = changed_in(&unselected, &selected, 444..=884);
    assert!(n >= 30_000, "panel not shown: {n} px");
    rig.press();
    rig.release();
    assert!(rig.app.state().selection.is_empty(), "deselected");
    crate::panel::band_controls_product_tests::run_out_block(&mut rig.app);
    let hidden = rig.frame();
    let n = changed_in(&unselected, &hidden, 400..=930);
    assert_eq!(n, 0, "panel still drawn");
}

/// Luma of a pixel (Rec. 601).
fn luma(img: &[u8], p: Px) -> f64 {
    let [r, g, b] = rgb(img, p).map(f64::from);
    0.299 * r + 0.587 * g + 0.114 * b
}

/// Brightest luma over columns `xs` × rows `ys`.
fn peak(img: &[u8], xs: std::ops::RangeInclusive<u32>, ys: std::ops::RangeInclusive<u32>) -> f64 {
    ys.flat_map(|y| xs.clone().map(move |x| (x, y)))
        .map(|p| luma(img, p))
        .fold(0.0, f64::max)
}

/// The frame of one selected 1 kHz band of `shape` at `slope`.
fn panel_frame(shape: Shape, slope: sauceeq_dsp::band::Slope) -> Vec<u8> {
    let params = BandParams {
        slope,
        ..BandParams::default_for(shape)
    };
    params_frame(params)
}

/// The frame of one selected band with `params` (at 1 kHz its panel's border column is 444).
fn params_frame(params: BandParams) -> Vec<u8> {
    let mut snapshot = EqSnapshot::default();
    let (used, solo) = (true, false);
    snapshot.bands[0] = BandSlot { used, params, solo };
    let mut rig = Rig::product_with(snapshot);
    let id = rig.app.state().used_bands()[0];
    rig.app.state_mut().select_only(id);
    rig.frame()
}

/// Re-stated for the new form after the function track's answer
/// (*which* controls dim is function — `Dims::of`, F-a1 — *how* is look). Through the app on the
/// product (dark), one selected 1 kHz band at its shape's defaults (0 dB, Q 1: both heads at
/// 12 o'clock over their default dots); every point from the layout (`knob_centre`,
/// `Regions::panel_bare_point`). A Low Cut's GAIN is case (a): the disc faded — `--c-well`
/// (11) at `--op-dim` 0.38 over the block's ground G, ± 1 — no head (the 12 o'clock pixel on
/// r 19 is the faded track, `#272727` at 0.38 over G), its default dot `--bc-ink-dim` `#797979`
/// (121). At 12 dB/oct Q is at rest: its dot `--c-ink-2` (177), its head `--c-ink` (242), its disc
/// the well. At 6 dB/oct, case (b): only Q's dot (and label) dim — head and disc as at rest; at
/// Brickwall, case (c): the disc faded and the head in the dim ink too. Each dimmed label's
/// brightest pixel is no brighter than the dim ink (121 + 1) and lies over the ground; the lit
/// Bell's is brighter. FREQ never dims.
#[test]
fn gainless_and_6_db_cuts_dim_their_knobs() {
    use crate::panel::KnobId;
    use sauceeq_dsp::band::Slope;
    let rig = rig_selected_by(Rig::product_with, &[BandParams::default()]);
    let o = panel_origin(&rig);
    let bare = o + rig.app.regions().panel_bare_point;
    let bare = (bare.x as u32, bare.y as u32);
    // The pixel holding the point `up` px above knob `k`'s centre (below it for a negative `up`).
    let at = |k: KnobId, up: f32| {
        let c = knob_centre(&rig, k);
        (c.x.floor() as u32, (c.y - up).floor() as u32)
    };
    // The default dot's probe is its pixel on the side away from the head, the point half a pixel
    // above its centre r 23.6: with the knob centres on pixel corners the
    // pixel holding r 23.6 itself also holds the 12 o'clock head's top edge (r 19 + 4.5 = 23.5).
    let (dot, head, disc) = (23.6 + 0.5, 19.0, -10.0);
    // The label's box: its line box's rows × its advance (`label_region`).
    let label_peak = |img: &[u8], k: KnobId| {
        let (xs, ys) = label_region(&rig, k);
        peak(img, xs, ys)
    };
    let grey = |img: &[u8], p: Px, want: f64, what: &str| {
        let got = rgb(img, p);
        let ok = got.iter().all(|&v| (f64::from(v) - want).abs() <= 1.0);
        assert!(ok, "{what} {p:?}: {got:?}, want {want} ± 1");
    };
    let faded = |img: &[u8], p: Px, part: f64, what: &str| {
        let (g, got) = (rgb(img, bare), rgb(img, p));
        let ok = (0..3).all(|i| {
            let want = f64::from(g[i]) + 0.38 * (part - f64::from(g[i]));
            (f64::from(got[i]) - want).abs() <= 1.0
        });
        assert!(ok, "{what} {p:?}: {got:?} — {part} at 0.38 over {g:?}");
    };
    let dim_label = |img: &[u8], k: KnobId, what: &str| {
        let (got, g) = (label_peak(img, k), luma(img, bare));
        assert!(got <= 122.0 && got > g + 30.0, "{what}: peak L {got:.1}");
    };
    let bell = panel_frame(Shape::Bell, Slope::DbPerOct(12.0));
    assert!(label_peak(&bell, KnobId::Gain) > 150.0, "lit GAIN label");
    assert!(label_peak(&bell, KnobId::Q) > 150.0, "lit Q label");
    let cut = panel_frame(Shape::LowCut, Slope::DbPerOct(12.0));
    // (a) GAIN of a Low Cut.
    grey(&cut, at(KnobId::Gain, dot), 121.0, "GAIN default dot");
    faded(
        &cut,
        at(KnobId::Gain, head),
        39.0,
        "GAIN: no head, the track faded",
    );
    faded(&cut, at(KnobId::Gain, disc), 11.0, "GAIN disc faded");
    dim_label(&cut, KnobId::Gain, "GAIN label");
    // Q at rest at 12 dB/oct.
    grey(&cut, at(KnobId::Q, dot), 177.0, "12 dB/oct: Q default dot");
    grey(&cut, at(KnobId::Q, head), 242.0, "12 dB/oct: Q head");
    grey(&cut, at(KnobId::Q, disc), 11.0, "12 dB/oct: Q disc");
    // (b) Q at 6 dB/oct.
    let six = panel_frame(Shape::LowCut, Slope::DbPerOct(6.0));
    grey(&six, at(KnobId::Q, dot), 121.0, "6 dB/oct: Q default dot");
    grey(
        &six,
        at(KnobId::Q, head),
        242.0,
        "6 dB/oct: Q head as at rest",
    );
    grey(
        &six,
        at(KnobId::Q, disc),
        11.0,
        "6 dB/oct: Q disc as at rest",
    );
    dim_label(&six, KnobId::Q, "6 dB/oct: Q label");
    // (c) Q at Brickwall.
    let wall = panel_frame(Shape::LowCut, Slope::Brickwall);
    grey(&wall, at(KnobId::Q, dot), 121.0, "Brickwall: Q default dot");
    grey(&wall, at(KnobId::Q, head), 121.0, "Brickwall: Q head");
    faded(&wall, at(KnobId::Q, disc), 11.0, "Brickwall: Q disc faded");
    dim_label(&wall, KnobId::Q, "Brickwall: Q label");
    for img in [&cut, &six, &wall] {
        let freq = label_peak(img, KnobId::Freq);
        assert_eq!(freq, label_peak(&bell, KnobId::Freq), "FREQ never dims");
    }
}

/// Dimmed controls on the face, look-free (F-a1): a Low
/// Cut dims GAIN's label and knob; a 6 dB/oct or Brickwall Low Cut dims Q's label and knob,
/// each on its own; a 12 dB/oct one keeps Q lit; FREQ never dims. "Dims" is the region
/// moving toward the block's ground: its contrast K = Σ |luma − G| over the region falls, G the
/// luma of a bare block pixel of the same frame on the region's rows (the ground does not change
/// with shape or slope) — the direction only, never by how much: today's veils are the look test,
/// [`gainless_and_6_db_cuts_dim_their_knobs`]. The regions, through the layout
/// the frames are drawn on: the labels' glyph boxes, GAIN's less the pixels within 2 px of the
/// GAIN ring circle (`placement::ring_radius`), which dims with GAIN too; GAIN's knob is its
/// press disc itself (the pixel centres within `geometry().radius` of `KnobId::centre`), Q's
/// the disc's square by the same pixel-centre rule. Q's
/// default mark (once the "1" text, the default dot since)
/// lies inside Q's square, so its dimming is read with the knob's (F-a1 (3);
/// the marker's own box lapsed with the dot). The model's decision is
/// `panel::tests::dims_by_shape_and_slope`.
#[test]
fn gain_and_q_dim_through_the_app() {
    use crate::panel::{KnobId, placement};
    use sauceeq_dsp::band::Slope;
    type Region = (std::ops::RangeInclusive<u32>, std::ops::RangeInclusive<u32>);
    let bell = panel_frame(Shape::Bell, Slope::DbPerOct(12.0));
    let cut = panel_frame(Shape::LowCut, Slope::DbPerOct(12.0));
    // The places: the panel of one selected 1 kHz band as these frames draw it (a shape or
    // slope does not move it) — its origin and the knob centres.
    let rig = rig_selected_by(Rig::product_with, &[BandParams::default()]);
    let o = panel_origin(&rig);
    let (left, top) = (o.x as u32, o.y as u32);
    let (gain_label_box, q_label_box) = (
        label_region(&rig, KnobId::Gain),
        label_region(&rig, KnobId::Q),
    );
    let freq_label_box = label_region(&rig, KnobId::Freq);
    let ground = (left + 256, top + 87);
    let square = |k: KnobId| -> Region {
        // The pixels whose centres lie in the press disc's bounding square.
        let (c, r) = (knob_centre(&rig, k), k.geometry().radius);
        let span = |m: f32| (m - r - 0.5).ceil() as u32..=(m + r - 0.5).floor() as u32;
        (span(c.x), span(c.y))
    };
    let pixels = |(xs, ys): &Region| {
        let xs = xs.clone();
        ys.clone()
            .flat_map(move |y| xs.clone().map(move |x| (x, y)))
    };
    // How far a pixel's centre lies from `c`.
    let from = |c: Point, (x, y): Px| {
        (f64::from(x) + 0.5 - f64::from(c.x)).hypot(f64::from(y) + 0.5 - f64::from(c.y))
    };
    // GAIN's regions leave out its ring, which dims with GAIN too: the knob is
    // its press disc (the pixel centres within the disc's radius of its centre); the label is its
    // box less the pixels within 2 px of the ring circle (`placement::ring_radius`).
    let (gain_centre, gain_r) = (
        knob_centre(&rig, KnobId::Gain),
        KnobId::Gain.geometry().radius,
    );
    let gain_knob: Vec<Px> = pixels(&square(KnobId::Gain))
        .filter(|&p| from(gain_centre, p) <= f64::from(gain_r))
        .collect();
    let ring = f64::from(placement::ring_radius());
    let gain_label: Vec<Px> = pixels(&gain_label_box)
        .filter(|&p| (from(gain_centre, p) - ring).abs() > 2.0)
        .collect();
    let q_knob: Vec<Px> = pixels(&square(KnobId::Q)).collect();
    let q_centre = knob_centre(&rig, KnobId::Q);
    let q_body = ((q_centre.x - 0.5) as u32, (q_centre.y + 12.5) as u32);
    let q_label = |img: &[u8]| peak(img, q_label_box.0.clone(), q_label_box.1.clone());
    let freq_label = |img: &[u8]| peak(img, freq_label_box.0.clone(), freq_label_box.1.clone());
    let contrast = |img: &[u8], region: &[Px], at: Px| {
        let g = luma(img, at);
        region
            .iter()
            .map(|&p| (luma(img, p) - g).abs())
            .sum::<f64>()
    };
    let dims = |lit: &[u8], img: &[u8], region: &[Px], at: Px, what: &str| {
        let (a, b) = (contrast(img, region, at), contrast(lit, region, at));
        assert!(a < b, "{what}: contrast {a:.0}, lit {b:.0}");
    };
    // GAIN dims for a Low Cut.
    dims(&bell, &cut, &gain_label, ground, "GAIN label, Low Cut");
    dims(&bell, &cut, &gain_knob, ground, "GAIN knob, Low Cut");
    // Q is lit at 12 dB/oct (word for word from the test).
    assert_eq!(q_label(&bell), q_label(&cut), "12 dB/oct cut: Q enabled");
    assert_eq!(
        rgb(&cut, q_body),
        rgb(&bell, q_body),
        "12 dB/oct cut: Q body"
    );
    let q_label_px: Vec<Px> = pixels(&q_label_box).collect();
    // Q's label and knob dim at 6 dB/oct and Brickwall.
    for slope in [Slope::DbPerOct(6.0), Slope::Brickwall] {
        let img = panel_frame(Shape::LowCut, slope);
        dims(
            &cut,
            &img,
            &q_label_px,
            ground,
            &format!("Q label, {slope:?}"),
        );
        dims(&cut, &img, &q_knob, ground, &format!("Q knob, {slope:?}"));
        assert_eq!(freq_label(&bell), freq_label(&img), "FREQ never dims");
    }
}

// ---- Band panel, rev 2 --------------------------------------------

/// [`rig_selected`] built by `make` (`Rig::with` on the reference, `Rig::product_with` for a pixel
/// test).
pub(crate) fn rig_selected_by(make: fn(EqSnapshot) -> Rig, bands: &[BandParams]) -> Rig {
    let mut snapshot = EqSnapshot::default();
    for (slot, &params) in snapshot.bands.iter_mut().zip(bands) {
        let (used, solo) = (true, false);
        *slot = BandSlot { used, params, solo };
    }
    let mut rig = make(snapshot);
    let state = rig.app.state_mut();
    let ids = state.used_bands();
    state.select_only(ids[0]);
    ids[1..].iter().for_each(|&b| state.toggle_select(b));
    rig
}

/// A vertical drag of `dy` px (negative = up) from `at`, in two moves, then release.
pub(crate) fn knob_drag(rig: &mut Rig, (x, y): (f32, f32), dy: f32) {
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y + dy / 2.0);
    rig.move_to(x, y + dy);
    rig.release();
}

/// The host calls as (parameter, kind) pairs: 'b' begin, 's' set, 'e' end.
pub(crate) fn call_kinds(rig: &Rig) -> Vec<(ParamId, char)> {
    let kind = |c: &Call| match *c {
        Call::Begin(p) => Some((p, 'b')),
        Call::Set(p, _) => Some((p, 's')),
        Call::End(p) => Some((p, 'e')),
        Call::Resize(..) => None,
    };
    rig.mock.calls().iter().filter_map(kind).collect()
}

/// Item 5: GAIN (664.5, 594.5) 40 px up and Q (753.5, 597.5) 40 px down on a selected 1 kHz
/// Bell, through iced: each moves its parameter by the knob's drag rate, the frame changes and
/// each is one bracketed gesture on its own parameter.
#[test]
fn gain_and_q_knob_turns_through_the_app() {
    use crate::knob::constants::DRAG_PX_FULL_RANGE_PLACEHOLDER as FULL;
    use sauceeq_dsp::units::{gain, q};
    let mut rig = rig_selected_by(Rig::product_with, &[BandParams::default()]);
    let id = rig.app.state().used_bands()[0];
    let before = rig.frame();
    let g = knob_centre(&rig, crate::panel::KnobId::Gain);
    knob_drag(&mut rig, (g.x, g.y), -40.0);
    let p = rig.only();
    let want = gain::normalized_to_db(gain::db_to_normalized(0.0) + 40.0 / FULL);
    assert!(
        (p.gain_db - want).abs() < 1e-9,
        "gain {} dB, want {want}",
        p.gain_db
    );
    assert_eq!((p.freq_hz, p.q), (1000.0, 1.0));
    let g = ParamId::Band(id, BandParam::Gain);
    let kinds = call_kinds(&rig);
    assert!(
        kinds.iter().all(|&(p, _)| p == g) && kinds.len() >= 3,
        "{kinds:?}"
    );
    let raised = rig.frame();
    assert!(changed(&before, &raised) >= 1000, "GAIN: frame unchanged");
    rig.mock.clear_calls();
    let q = knob_centre(&rig, crate::panel::KnobId::Q);
    knob_drag(&mut rig, (q.x, q.y), 40.0);
    let p = rig.only();
    let want = q::normalized_to_q(q::q_to_normalized(1.0) - 40.0 / FULL);
    assert!((p.q / want - 1.0).abs() < 1e-9, "Q {}, want {want}", p.q);
    let qp = ParamId::Band(id, BandParam::Q);
    let kinds = call_kinds(&rig);
    assert!(
        kinds.iter().all(|&(p, _)| p == qp) && kinds.len() >= 3,
        "{kinds:?}"
    );
    rig.mock.assert_bracketed();
    assert!(changed(&raised, &rig.frame()) >= 1000, "Q: frame unchanged");
}

/// Item 6: the only selected band is gainless: dragging its dimmed GAIN knob does nothing, not
/// even for a frame (no move and snap back), and sends nothing (INFERRED).
#[test]
fn a_single_gainless_band_ignores_the_gain_knob() {
    let cut = BandParams::default_for(Shape::LowCut);
    let mut rig = rig_selected_by(Rig::product_with, &[cut]);
    let g = knob_centre(&rig, crate::panel::KnobId::Gain);
    rig.move_to(g.x, g.y);
    let before = rig.frame();
    rig.press();
    rig.move_to(g.x, g.y - 20.0);
    let mid = rig.frame();
    rig.release();
    assert_eq!(rig.only(), cut);
    assert!(
        rig.mock.calls().is_empty(),
        "host calls: {:?}",
        rig.mock.calls()
    );
    assert_eq!(changed(&before, &mid), 0, "the knob moved during the drag");
    assert_eq!(rig.app.state().selection.len(), 1, "still selected");
}

// ---- Ctrl+click reset -----------------------------------------

/// A dimmed Q knob through iced: it is dimmed and does not respond to Ctrl+clicks, because the
/// value cannot change anyway. The only selected
/// band is a 6 dB/oct Low Cut at Q 2, so its Q knob is dimmed. A 40 px drag on the
/// knob, a wheel notch over it, a Ctrl+click and a double-click on it do nothing: no move even
/// for a frame, no host call, no undo state, the band still selected. FREQ still turns and
/// resets with Ctrl+click. INFERRED: the drag and the wheel follow from
/// the user's note; the harness sweep (group H4) measures the turn.
#[test]
fn a_dimmed_q_knob_ignores_drag_wheel_and_clicks_through_the_app() {
    use crate::panel::KnobId;
    use iced::keyboard::{Event::ModifiersChanged, Modifiers};
    use sauceeq_dsp::band::Slope;
    let cut = BandParams {
        slope: Slope::DbPerOct(6.0),
        q: 2.0,
        ..BandParams::default_for(Shape::LowCut)
    };
    let mut rig = rig_selected_by(Rig::product_with, &[cut]);
    let id = rig.app.state().used_bands()[0];
    let knob = |rig: &Rig, k: KnobId| knob_centre(rig, k);
    let ctrl_click = |rig: &mut Rig| {
        rig.send_event(Event::Keyboard(ModifiersChanged(Modifiers::COMMAND)));
        rig.press();
        rig.release();
        rig.send_event(Event::Keyboard(ModifiersChanged(Modifiers::empty())));
    };
    let q = knob(&rig, KnobId::Q);
    rig.move_to(q.x, q.y);
    let before = rig.frame();
    rig.press();
    rig.move_to(q.x, q.y - 20.0);
    let mid = rig.frame();
    rig.move_to(q.x, q.y - 40.0);
    rig.release();
    rig.move_to(q.x, q.y);
    rig.send(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
    });
    ctrl_click(&mut rig);
    rig.double_click();
    assert_eq!(rig.only(), cut);
    assert!(rig.mock.calls().is_empty(), "{:?}", rig.mock.calls());
    assert_eq!(changed(&before, &mid), 0, "the knob moved during the drag");
    assert_eq!(changed(&before, &rig.frame()), 0, "something changed");
    assert_eq!(undo_depth(&rig), 0);
    assert_eq!(rig.app.state().selection.bands(), &[id], "still selected");
    // FREQ turns 30 px up, then Ctrl+click on it resets to 1000.0 Hz; Q stays 2.
    let f = knob(&rig, KnobId::Freq);
    knob_drag(&mut rig, (f.x, f.y), -30.0);
    assert!(rig.only().freq_hz > 1000.0, "FREQ turns: {:?}", rig.only());
    let f = knob(&rig, KnobId::Freq);
    rig.move_to(f.x, f.y);
    ctrl_click(&mut rig);
    assert_eq!((rig.only().freq_hz, rig.only().q), (1000.0, 2.0));
    assert_eq!(undo_depth(&rig), 2);
    rig.mock.assert_bracketed();
}

/// Preview re-check: BELL1 (double-click at (664, 165)) selected, so the panel shows (centred
/// on x 664). A move from the background (430, 620), where the dashed preview shows, onto the
/// panel body (480, 620) ends the hover: the panel takes the cursor from the display, and the
/// frame is the one drawn with the pointer outside the window.
#[test]
fn moving_onto_the_panel_clears_the_hover() {
    let mut rig = Rig::product();
    let (x, y) = rig.spot(1000.0, 6.0);
    rig.move_to(x, y);
    rig.double_click();
    assert_eq!(rig.app.state().selection.len(), 1, "BELL1 selected");
    rig.send(mouse::Event::CursorLeft);
    let outside = rig.frame();
    // From the background 14 px left of the panel onto its body, panel-local (36, 66).
    let o = panel_origin(&rig);
    rig.move_to(o.x - 14.0, o.y + 66.0);
    assert!(rig.app.state().hover.is_some_and(|h| h.preview.is_some()));
    assert!(changed(&outside, &rig.frame()) > 0, "dashed preview drawn");
    rig.move_to(o.x + 36.0, o.y + 66.0);
    assert_eq!(rig.app.state().hover, None, "over the panel");
    assert_eq!(changed(&outside, &rig.frame()), 0, "preview gone");
}

// ---- Panel buttons --------------------------------------------------------

/// A left click where the pointer moves to.
pub(crate) fn click_at(rig: &mut Rig, x: f32, y: f32) {
    rig.move_to(x, y);
    rig.press();
    rig.release();
}

/// Delete through iced: a click on ✕ (dx 428, dy 13 of the panel at 444) deletes
/// the band as one gesture on Used and Enabled, the panel hides and its region is the empty
/// display's again. Undo is not wired yet (UNDO rows).
#[test]
fn the_delete_button_deletes_through_the_app() {
    let mut rig = rig_selected_by(Rig::product_with, &[BandParams::default()]);
    let id = rig.app.state().used_bands()[0];
    click_at(&mut rig, 872.5, 567.5);
    assert!(rig.app.state().used_bands().is_empty());
    assert!(rig.app.state().selection.is_empty());
    let (u, e) = (BandParam::Used, BandParam::Enabled);
    let [u, e] = [u, e].map(|p| ParamId::Band(id, p));
    let off = ParamValue::Bool(false);
    let want = [Call::Begin(u), Call::Begin(e), Call::Set(u, off)];
    let want = want
        .into_iter()
        .chain([Call::Set(e, off), Call::End(u), Call::End(e)]);
    assert_eq!(rig.mock.calls(), want.collect::<Vec<_>>());
    rig.mock.assert_bracketed();
    let empty = Rig::product().frame();
    assert_eq!(
        changed_in(&empty, &rig.frame(), 400..=930),
        0,
        "panel still drawn"
    );
}

/// The centre of the panel button `button`'s hit cell (the rig's layout's
/// `Regions::panel_cells`) on the panel as drawn now ([`panel_origin`]).
fn panel_button(rig: &Rig, button: crate::panel::PanelButton) -> (f32, f32) {
    let (_, cells) = (rig.app.regions().panel_cells.iter().copied())
        .find(|(b, _)| *b == button)
        .expect("a panel button");
    let o = panel_origin(rig);
    let c = cells.rect(o.x, o.y).center();
    (c.x, c.y)
}

/// F-a2 (ii): how many pixels of the ⏻ press cell (the `Bypass` cell of `regions`'
/// `panel_cells` at the panel's origin `o`; the rig's layout), at least 2 px inside the block's
/// outline (dx, dy ≥ 2 and, in the corner, within r − 2 of (r, r), r the block's corner radius
/// `chrome::constants::BLOCK_RADIUS` — once the hump's r 13 arc),
/// change from `enabled` to `bypassed` beyond the block's own change: in some channel outside
/// [min(0, Δq) − 2, max(0, Δq) + 2], Δq the change of the bare block pixel `q`. An unchanged face
/// over a block that greys changes by (1 − α) · Δq and never leaves that interval. Returns the
/// count and Δq.
fn bypass_cell_changes(
    regions: &crate::regions::Regions,
    (enabled, bypassed): (&[u8], &[u8]),
    o: Point,
    q: Px,
) -> (usize, [i32; 3]) {
    let (_, cell) = (regions.panel_cells.iter().copied())
        .find(|(b, _)| *b == crate::panel::PanelButton::Bypass)
        .expect("⏻");
    let r = cell.rect(o.x, o.y);
    let (left, top) = (o.x as u32, o.y as u32);
    let arc = f64::from(crate::chrome::constants::BLOCK_RADIUS);
    let delta = |p: Px| {
        let (b, e) = (rgb(bypassed, p), rgb(enabled, p));
        [b[0] - e[0], b[1] - e[1], b[2] - e[2]]
    };
    let dq = delta(q);
    let inside = |(x, y): Px| {
        let (dx, dy) = (x - left, y - top);
        let d = |v: u32| arc - f64::from(v) - 0.5;
        let r = arc as u32;
        dx >= 2 && dy >= 2 && (dx >= r || dy >= r || d(dx).hypot(d(dy)) <= arc - 2.0)
    };
    let (xs, ys) = (
        r.x as u32..(r.x + r.width) as u32,
        r.y as u32..(r.y + r.height) as u32,
    );
    let n = ys
        .flat_map(|y| xs.clone().map(move |x| (x, y)))
        .filter(|&p| inside(p))
        .filter(|&p| {
            let d = delta(p);
            (0..3).any(|c| d[c] < dq[c].min(0) - 2 || d[c] > dq[c].max(0) + 2)
        })
        .count();
    (n, dq)
}

/// Band bypass through iced: ⏻ (dx 12, dy 12) bypasses the band as one gesture on
/// Enabled; the click's frame is the bypassed state's (the frame of the same app built with the
/// band bypassed, selected, the pointer on ⏻; the top bar's undo items aside, which the click's
/// history lights); a bypassed band's ⏻ shows a change of its own beyond the block's
/// ([`bypass_cell_changes`], ≥ 20 px; F-a2). A second click restores the frame
/// exactly. How the face changes is look (the wash's test L-a2 is retired), as is
/// the shape text's.
#[test]
fn the_bypass_button_bypasses_through_the_app() {
    let mut rig = rig_selected_by(Rig::product_with, &[BandParams::default()]);
    let id = rig.app.state().used_bands()[0];
    let (x, y) = panel_button(&rig, crate::panel::PanelButton::Bypass);
    rig.move_to(x, y);
    let before = rig.frame();
    let before_tones = undo_item_tones(&rig);
    rig.press();
    rig.release();
    assert!(!rig.only().enabled, "bypassed");
    let e = ParamId::Band(id, BandParam::Enabled);
    let set = Call::Set(e, ParamValue::Bool(false));
    assert_eq!(rig.mock.calls(), [Call::Begin(e), set, Call::End(e)]);
    let after = rig.frame();
    // F-a2 (i): the click's frame is the bypassed state's.
    let bypassed = BandParams {
        enabled: false,
        ..BandParams::default()
    };
    let mut want = rig_selected_by(Rig::product_with, &[bypassed]);
    let (x, y) = panel_button(&want, crate::panel::PanelButton::Bypass);
    want.move_to(x, y);
    let n = changed_outside_undo_items(&rig, &want.frame(), &after);
    assert_eq!(
        n, 0,
        "the click's frame and the bypassed state's differ in {n} px"
    );
    // F-a2 (ii): a bypassed band's ⏻ shows a change of its own, the same band at the same place
    // enabled and bypassed, no pointer; q a bare block pixel (panel-local (56, 86)).
    let o = panel_origin(&rig);
    let q = ((o.x + 56.0) as u32, (o.y + 86.0) as u32);
    let (enabled, off) = (params_frame(BandParams::default()), params_frame(bypassed));
    let (n, dq) = bypass_cell_changes(rig.app.regions(), (&enabled, &off), o, q);
    assert!(
        n >= 20,
        "a bypassed band's ⏻ shows no change of its own: {n} px beyond the block's {dq:?} at {q:?}"
    );
    rig.press();
    rig.release();
    assert!(rig.only().enabled, "restored");
    // Everything is back except the top bar's undo items: two changes light Undo and "Copy"
    // and dim the preset name.
    let restored = rig.frame();
    // Form N (a5): nothing but the undo items changes (Redo stays dim).
    use crate::bar::layout::{Content as C, Icon::Undo};
    let m = [C::Icon(Undo), C::Text("Copy"), C::PresetName];
    assert_nothing_but(&rig, &before, &restored, &m);
    use crate::bar::layout::Tone::{Disabled, Modified, Normal};
    // F-a5: the model's tones of the restored state, and form T between the two frames.
    let tones = undo_item_tones(&rig);
    assert_eq!(tones, [Normal, Disabled, Normal, Modified], "the model");
    lit_above_dim(&rig, (&before, before_tones), (&restored, tones));
}

/// The next-band step through iced: SET5 with B2 selected (panel 146–586), a click on › (dx 396, dy 12)
/// selects B3, the next band up the frequency axis, and the panel moves to where B3's selection
/// puts it: the frame equals the same app's with B3 selected directly. The spec's "B4,
/// 599–1039" skips B3 800 Hz and is reported. Where the moved block's border columns lie
/// (413–853) is look.
#[test]
fn the_next_button_moves_the_panel_through_the_app() {
    use crate::backend::DisplayRange;
    use sauceeq_dsp::band::BandId;
    let b = |i: u8| BandId::new(i).expect("id");
    let (nx, ny) = {
        let mut rig = Rig::product_with(crate::scenes::set5_snapshot(DisplayRange::Db12));
        rig.app.state_mut().select_only(b(1));
        panel_button(&rig, crate::panel::PanelButton::Next)
    };
    let set5 = || {
        let mut rig = Rig::product_with(crate::scenes::set5_snapshot(DisplayRange::Db12));
        rig.move_to(nx, ny);
        rig
    };
    let mut rig = set5();
    rig.app.state_mut().select_only(b(1));
    rig.press();
    rig.release();
    assert_eq!(rig.app.state().selection.bands(), &[b(2)]);
    let after = rig.frame();
    let mut want = set5();
    want.app.state_mut().select_only(b(2));
    assert_eq!(changed(&want.frame(), &after), 0);
    assert!(rig.mock.calls().is_empty(), "selection only");
}

// ---------------------------------------------------------------------------------------
// Live analyzer
// ---------------------------------------------------------------------------------------

/// The rig with analyzer sources at 48 kHz and Resolution Medium (the default is High,
/// the test's columns are Medium's); the two handles feed them.
fn rig_with_analyzer() -> (Rig, SharedSource, SharedSource) {
    let mut rig = Rig::product();
    let (pre, post) = (SharedSource::new(), SharedSource::new());
    let regions = rig.app.regions();
    let mut plain = std::mem::replace(
        &mut rig.app,
        SauceApp::with_regions(Arc::new(rig.mock.clone()), regions),
    );
    plain.state_mut().snapshot.analyzer.resolution = crate::backend::AnalyzerResolution::Medium;
    rig.app = plain.with_analyzer_sources(Box::new(pre.clone()), Box::new(post.clone()), 48_000.0);
    rig.app.update(crate::app::Message::Resized(REFERENCE_SIZE));
    (rig, pre, post)
}

/// `len` samples of a sine at `freq_hz`, `db` dBFS peak, 48 kHz, with a raised-cosine fade-in
/// over the first `len / 2` samples: an abrupt onset against the analyzer's zero history is a
/// broadband click the first frame would max-hold across the display.
fn sine_48k(freq_hz: f64, db: f64, len: usize) -> Vec<f32> {
    use std::f64::consts::{PI, TAU};
    let amplitude = 10f64.powf(db / 20.0);
    let ramp = (len / 2).max(1) as f64;
    (0..len)
        .map(|i| {
            let env = if (i as f64) < ramp {
                0.5 - 0.5 * (PI * i as f64 / ramp).cos()
            } else {
                1.0
            };
            (env * amplitude * (TAU * freq_hz * i as f64 / 48_000.0).sin()) as f32
        })
        .collect()
}

/// Whether pixel column `x` may carry the grid's near tint with the
/// pointer at window x `pointer`: within 1 px of a **minor** vertical line of `layout` whose column
/// lies within `NEAR_REACH_PX` of the pointer's column (`draw::grid::near_tint`'s own rule). Tests
/// that compare a frame with the pointer over the plot against one without leave these columns
/// out; every other grid column stays checked.
fn near_tint_column(layout: &Layout, pointer: f32, x: u32) -> bool {
    use crate::graph::draw::grid::{NEAR_REACH_PX, line_pixel, pointer_column};
    let pointer = pointer_column(pointer);
    layout
        .vertical_lines()
        .filter(|v| v.weight <= 1.0)
        .map(|v| line_pixel(v.x))
        .filter(|&line| (line - pointer).abs() < NEAR_REACH_PX)
        .any(|line| (x as f32 - line).abs() <= 1.0)
}

/// Pixels that differ between `a` and `b` inside columns `cols` × rows `rows`.
pub(crate) fn changed_in_box(
    a: &[u8],
    b: &[u8],
    cols: std::ops::RangeInclusive<u32>,
    rows: std::ops::RangeInclusive<u32>,
) -> usize {
    rows.flat_map(|y| cols.clone().map(move |x| (x, y)))
        .filter(|&p| rgb(a, p) != rgb(b, p))
        .count()
}

/// The analyzer through real iced events: a 1 kHz tone at −12 dBFS in the post source
/// (Medium resolution, 48 kHz) reaches the display after the host wake path and one frame tick,
/// as pixels in the 1 kHz columns between the gray "0" and "−30" rows (y 54–244) and
/// nowhere far from it; the frames subscription is on while the spectrum is visible, gone once
/// the source has been silent for the idle timeout and the spectrum released below the range
/// floor, and back when samples arrive again (acceptance 1 and 2).
#[test]
fn post_tone_draws_near_1k_and_the_loop_idles() {
    use crate::app::Message;
    let (mut rig, pre, post) = rig_with_analyzer();
    assert_eq!(
        rig.app.subscription().units(),
        1,
        "silent sources: resize only"
    );
    let before = rig.frame();

    // The view takes pre and post in step (issue #4): the pre side carries silence.
    pre.push(&[0.0; 4096]);
    post.push(&sine_48k(1000.0, -12.0, 4096));
    rig.app.update(Message::HostChanged);
    assert_eq!(
        rig.app.subscription().units(),
        2,
        "samples: frames + resize"
    );
    let t0 = Instant::now();
    rig.app.update(Message::Tick(t0));
    let tone = rig.frame();
    // The bin nearest 1 kHz at Medium resolution is 1007.8 Hz (column 666). The Hann
    // window's skirt stays above the −90 dB floor from about 680 Hz to 1.3 kHz (columns
    // 610–702), so the "far" boxes start outside it. The boxes were read at the reference,
    // whose plot starts at the window's (0, 0): here they are counted from the rig's plot
    // (the rig's own layout).
    let plot = rig.layout().plot();
    let (left, top) = (plot.x as u32, plot.y as u32);
    let near = changed_in_box(
        &before,
        &tone,
        left + 656..=left + 674,
        top + 54..=top + 244,
    );
    // Drawn near 1 kHz (b2-2); how much, and where its top lies against the gray scale, is
    // today's look (`plot_look::the_post_tone_tops_at_the_gray_scale_row`).
    assert!(near > 0, "pixels near 1 kHz on the gray scale: {near}");
    assert_eq!(
        changed_in_box(
            &before,
            &tone,
            left + 200..=left + 600,
            top + 54..=top + 620
        ),
        0,
        "nothing drawn far from the tone (columns at the floor draw nothing)"
    );
    assert_eq!(
        changed_in_box(
            &before,
            &tone,
            left + 720..=left + 1100,
            top + 54..=top + 620
        ),
        0,
        "nothing drawn right of the tone"
    );

    // Silence: 8 s later everything has released (the 0.57 s no-input hold, then the
    // exponential release onto the −104 dB floor) and the loop stops.
    rig.app.update(Message::Tick(t0 + Duration::from_secs(8)));
    assert_eq!(rig.app.subscription().units(), 1, "idle: resize only");
    assert!(!rig.app.animating());
    let idle = rig.frame();
    assert_eq!(
        changed(&before, &idle),
        0,
        "a released spectrum draws nothing"
    );

    // Samples arriving bring the loop back through the same wake path.
    pre.push(&[0.0; 4096]);
    post.push(&sine_48k(1000.0, -12.0, 4096));
    rig.app.update(Message::HostChanged);
    assert_eq!(
        rig.app.subscription().units(),
        2,
        "samples again: frames + resize"
    );
    rig.app.update(Message::Tick(Instant::now()));
    let again = rig.frame();
    assert!(
        changed_in_box(
            &before,
            &again,
            left + 656..=left + 674,
            top + 54..=top + 244
        ) > 0
    );
}

// ---- The bar's forms T and N -----------------------------------------------------------------
// Every cell is found through the regions of the app the frame was rendered on, by content
// never a literal pixel.

type BarContent = crate::bar::layout::Content;
type BarItem = crate::bar::layout::Item;
type BarTone = crate::bar::layout::Tone;
use crate::bar::layout::Icon as BarIcon;

/// The four undo items form T reads, in [`top_bar_peaks`]' order: undo, redo, "Copy", the preset
/// name.
const UNDO_ITEMS: [BarContent; 4] = [
    BarContent::Icon(BarIcon::Undo),
    BarContent::Icon(BarIcon::Redo),
    BarContent::Text("Copy"),
    BarContent::PresetName,
];

/// The bar item of `rig`'s regions showing `content`.
fn bar_item(rig: &Rig, content: BarContent) -> BarItem {
    let items = rig.app.regions().bar.items;
    let item = items.iter().find(|i| i.content == content);
    *item.unwrap_or_else(|| panic!("no bar item shows {content:?}"))
}

/// The centre of the hit rect of `rig`'s bar item showing `content`: where a test on the product
/// rig presses it (the point through the rig's layout).
fn bar_point(rig: &Rig, content: BarContent) -> (f32, f32) {
    let r = bar_item(rig, content).hit_rect(REFERENCE_SIZE);
    (r.center_x(), r.center_y())
}

/// [`pixels_of`] `r` (inside the frame) as first..=last column × first..=last row.
fn cells_of(r: iced::Rectangle) -> Cells {
    let first = |v: f32| (v - 0.5).ceil().max(0.0) as u32;
    let (x1, y1) = (first(r.x + r.width).min(W), first(r.y + r.height).min(H));
    (first(r.x)..=x1 - 1, first(r.y)..=y1 - 1)
}

/// Columns × rows of a region.
type Cells = (std::ops::RangeInclusive<u32>, std::ops::RangeInclusive<u32>);

/// An item's cell (form N): its hit rect; the logo's is its rect (its press is the tab's outline,
/// not a box).
fn cell_of(item: &BarItem) -> iced::Rectangle {
    if item.content == BarContent::Logo {
        item.rect(REFERENCE_SIZE)
    } else {
        item.hit_rect(REFERENCE_SIZE)
    }
}

/// The model's tones of the four undo items ([`UNDO_ITEMS`]) in `rig`'s state.
fn undo_item_tones(rig: &Rig) -> [BarTone; 4] {
    let (state, output) = (rig.app.bar_state(), rig.app.bar_output());
    UNDO_ITEMS.map(|c| bar_item(rig, c).tone.tone(&state, &output))
}

/// The bar's ground pixel (form K's G for form T): on Redo's middle row, half way between Redo's
/// hit rect and the next item's to its right on that row.
fn bar_ground(rig: &Rig) -> Px {
    let redo = bar_item(rig, BarContent::Icon(BarIcon::Redo)).hit_rect(REFERENCE_SIZE);
    let row = redo.center_y();
    let right = redo.x + redo.width;
    let next = (rig.app.regions().bar.items.iter())
        .map(|i| i.hit_rect(REFERENCE_SIZE))
        .filter(|r| r.x >= right && r.y <= row && row <= r.y + r.height)
        .map(|r| r.x)
        .fold(f32::INFINITY, f32::min);
    assert!(next.is_finite(), "an item right of Redo on its row");
    (((right + next) / 2.0) as u32, row as u32)
}

/// Form K: Σ over the region `cols` × `rows` of |luma(img, p) − luma(img, g)|.
fn contrast_sum(img: &[u8], (cols, rows): Cells, g: Px) -> f64 {
    let ground = luma(img, g);
    rows.flat_map(|y| cols.clone().map(move |x| (x, y)))
        .map(|p| (luma(img, p) - ground).abs())
        .sum()
}

/// Form T: for frames `a`, `b` of the app with the model's tones of the four undo items, where an
/// item is `Normal` in one frame and `Disabled` or `Modified` in the other, K(the Normal frame,
/// its cell) > K(the other frame, its cell), K against the bar's ground ([`bar_ground`]). The
/// frames have no pointer on a bar item. Returns the K pairs compared (Normal frame first).
fn lit_above_dim(
    rig: &Rig,
    (a, ta): (&[u8], [BarTone; 4]),
    (b, tb): (&[u8], [BarTone; 4]),
) -> Vec<(BarContent, f64, f64)> {
    let g = bar_ground(rig);
    let mut pairs = Vec::new();
    for (i, content) in UNDO_ITEMS.into_iter().enumerate() {
        let dim = |t: BarTone| matches!(t, BarTone::Disabled | BarTone::Modified);
        let (lit, other) = match (ta[i], tb[i]) {
            (BarTone::Normal, t) if dim(t) => (a, b),
            (t, BarTone::Normal) if dim(t) => (b, a),
            _ => continue,
        };
        let cell = cells_of(bar_item(rig, content).hit_rect(REFERENCE_SIZE));
        let (k_lit, k_dim) = (
            contrast_sum(lit, cell.clone(), g),
            contrast_sum(other, cell, g),
        );
        println!("form T {content:?}: K(lit) {k_lit:.1}, K(dim) {k_dim:.1}, ground {g:?}");
        assert!(
            k_lit > k_dim,
            "{content:?}: lit {k_lit:.1} ≤ dim {k_dim:.1}"
        );
        pairs.push((content, k_lit, k_dim));
    }
    pairs
}

/// Form N: nothing changes between `a` and `b` (frames of `rig`'s app) but the bar items `m`.
/// (1) The bar's strip is every column of rows 0 … y₁, y₁ the larger of the plot's top row − 1
/// and the lowest row of `m`'s hit rects: every pixel outside it is equal in the two frames.
/// (2) Inside it, every item not in `m` keeps its cell ([`cell_of`]) equal. Returns y₁.
fn assert_nothing_but(rig: &Rig, a: &[u8], b: &[u8], m: &[BarContent]) -> u32 {
    let items = rig.app.regions().bar.items;
    let lowest = (items.iter())
        .filter(|i| m.contains(&i.content))
        .map(|i| *cells_of(i.hit_rect(REFERENCE_SIZE)).1.end())
        .max()
        .expect("the items m names");
    let plot_top = rig.layout().plot().y as u32;
    let y1 = lowest.max(plot_top.saturating_sub(1));
    let outside = changed_in_box(a, b, 0..=W - 1, y1 + 1..=H - 1);
    println!("form N: y1 {y1}; outside the strip {outside} px");
    assert_eq!(
        outside, 0,
        "nothing outside the bar's strip (rows 0 … {y1}) changes"
    );
    for item in items.iter().filter(|i| !m.contains(&i.content)) {
        let (cols, rows) = cells_of(cell_of(item));
        let n = changed_in_box(a, b, cols.clone(), rows.clone());
        println!(
            "form N: {:?} cell {cols:?} × {rows:?}: {n} px",
            item.content
        );
        assert_eq!(n, 0, "{:?} changed in its cell", item.content);
    }
    y1
}

/// Glyph peaks of undo, redo, "Copy" and the preset name: over each item's box in `rig`'s
/// regions ([`UNDO_ITEMS`]; ink boxes on the reference, 483–494 / 511–522 × 15–21,
/// 587–610 / 739–809 × 14–24; the boxes through the rig's layout).
fn top_bar_peaks(rig: &Rig, img: &[u8]) -> [f64; 4] {
    UNDO_ITEMS.map(|content| {
        let (xs, ys) = cells_of(bar_item(rig, content).rect(REFERENCE_SIZE));
        peak(img, xs, ys)
    })
}

/// The glyph peaks [`top_bar_peaks`] expects for the four items' tones:
/// each tone's luma in the dark palette — `Tone::Normal` → `BAR_TEXT`, `Disabled` →
/// `BAR_TEXT_DISABLED`, `Modified` → `BAR_TEXT_MODIFIED` (dark 242 / 114 / 177).
fn tone_peaks(tones: [crate::bar::layout::Tone; 4]) -> [f64; 4] {
    use crate::bar::layout::Tone;
    tones.map(|tone| {
        let colour = match tone {
            Tone::Normal => theme::BAR_TEXT,
            Tone::Disabled => theme::BAR_TEXT_DISABLED,
            Tone::Modified => theme::BAR_TEXT_MODIFIED,
            Tone::Dim | Tone::Active => unreachable!("no undo item takes {tone:?}"),
        };
        f64::from(theme::luma(colour))
    })
}

/// Whether each peak is within ±10 % of the expected glyph peak it is paired with.
fn near(got: [f64; 4], want: [f64; 4]) -> bool {
    println!("top bar peaks {got:.1?}, expected {want:?}");
    got.iter().zip(want).all(|(&g, p)| (g - p).abs() <= 0.1 * p)
}

/// Pixels that differ between `a` and `b` outside the bar's undo items (undo, redo, "Copy" and
/// the preset name: their cells in `rig`'s regions, [`UNDO_ITEMS`] / [`cell_of`], with their
/// drawn blocks — the product's, which hold their cells, on the reference they
/// lie in x 478–815 × y 10–28), which change with the undo history alone
/// (the items through the rig's layout).
fn changed_outside_undo_items(rig: &Rig, a: &[u8], b: &[u8]) -> usize {
    let drawn = |item: BarItem| cell_of(&item).union(&item.block_rect(REFERENCE_SIZE));
    let cells = UNDO_ITEMS.map(|content| cells_of(drawn(bar_item(rig, content))));
    let in_items = |(x, y): Px| (cells.iter()).any(|(xs, ys)| xs.contains(&x) && ys.contains(&y));
    (0..H)
        .flat_map(|y| (0..W).map(move |x| (x, y)))
        .filter(|&p| !in_items(p))
        .filter(|&p| rgb(a, p) != rgb(b, p))
        .count()
}

/// Undo and redo on the bar through iced: a creation lights Undo and "Copy" and dims the preset name;
/// a click on the dim Redo does nothing; a click on Undo removes the band and lights Redo; a
/// press on Undo released on Redo clicks nothing; a click on Redo brings the band back.
/// The glyph peaks follow the tones each state gives ([`tone_peaks`]): fresh undo /
/// redo / Copy disabled, name normal (default-empty); one change undo normal, redo disabled, Copy
/// normal, name modified (create-dbl-1k-mid); undone to the start undo disabled, the rest normal
/// (create-click-25k).
#[test]
fn undo_and_redo_clicks_through_the_app() {
    use crate::bar::layout::Tone::{Disabled, Modified, Normal};
    // F-a6: the tones on the model at the three points, and form T between
    // fresh and created, and created and undone (the bar's own peaks: L-a6,
    // `bar_look::the_undo_items_peak_at_their_tone_lumas_through_the_app`).
    let (fresh, changed_once, undone) = (
        [Disabled, Disabled, Disabled, Normal],
        [Normal, Disabled, Normal, Modified],
        [Disabled, Normal, Normal, Normal],
    );
    let mut rig = Rig::product();
    let fresh_frame = rig.frame();
    assert_eq!(undo_item_tones(&rig), fresh, "fresh");
    let (x, y) = rig.spot(75.201, -9.41);
    rig.move_to(x, y);
    rig.double_click();
    let created = rig.app.state().snapshot.clone();
    assert_eq!(rig.app.state().used_bands().len(), 1);
    // Below the window, 38 rows under its bottom ((700, 750) at the reference).
    rig.move_to(x + 400.0, REFERENCE_SIZE.height + 38.0);
    let created_frame = rig.frame();
    assert_eq!(undo_item_tones(&rig), changed_once, "created");
    lit_above_dim(&rig, (&fresh_frame, fresh), (&created_frame, changed_once));

    // Undo and Redo through the rig's layout ((488, 18) and (516, 18) at
    // the reference).
    let (undo, redo) = (
        bar_point(&rig, BarContent::Icon(BarIcon::Undo)),
        bar_point(&rig, BarContent::Icon(BarIcon::Redo)),
    );
    let click = |rig: &mut Rig, (x, y): (f32, f32), to: (f32, f32)| {
        rig.move_to(x, y);
        rig.press();
        rig.move_to(to.0, to.1);
        rig.release();
    };
    rig.mock.clear_calls();
    click(&mut rig, redo, redo);
    assert!(rig.mock.calls().is_empty(), "the dim Redo: nothing");
    assert_eq!(rig.app.state().snapshot, created);
    click(&mut rig, undo, undo);
    assert!(
        rig.app.state().used_bands().is_empty(),
        "Undo removed the band"
    );
    assert_eq!(rig.mock.snapshot(), EqSnapshot::default());
    // The pointer rests on Undo: form T reads one more frame after it leaves.
    rig.send(mouse::Event::CursorLeft);
    rig.cursor = mouse::Cursor::Unavailable;
    let undone_frame = rig.frame();
    assert_eq!(undo_item_tones(&rig), undone, "undone");
    lit_above_dim(
        &rig,
        (&created_frame, changed_once),
        (&undone_frame, undone),
    );
    click(&mut rig, undo, redo);
    assert!(
        rig.app.state().used_bands().is_empty(),
        "press Undo, release Redo: nothing"
    );
    click(&mut rig, redo, redo);
    assert_eq!(rig.app.state().snapshot, created, "Redo brought it back");
    assert_eq!(rig.mock.snapshot(), created);
    rig.mock.assert_bracketed();
}

// ---- Creation and selection -------------------------------------------------

/// Single-click creation through iced: B1 Bell 1 kHz 0 dB, nothing
/// selected; a single click at (487, 628) adds B2 (Low Cut 846.21 Hz) unselected and opens no
/// panel. Once the
/// pointer has left, the frame is the `create-single-click-unselected` scene's outside the top
/// bar's undo items (which show the one recorded change), and under the
/// cut at (400, 450) it carries the all-bands fill over the same bands with B1 selected, which
/// has no fill of its own there at 0 dB: every channel rises, by one α of `SUM_FILL` composited
/// over that frame.
#[test]
fn a_single_click_adds_an_unselected_band_through_the_app() {
    use sauceeq_dsp::band::BandId;
    let scene = crate::scenes::create_single_click_unselected();
    let mut before = scene.state.snapshot.clone();
    before.bands[1] = BandSlot::default();
    let mut rig = Rig::product_with(before);
    // The scene's click, on the plot of the rig's regions (`scenes::on_plot`).
    let at = crate::scenes::on_plot(rig.app.regions(), crate::scenes::SINGLE_CLICK_AT);
    rig.move_to(at.x, at.y);
    rig.press();
    rig.release();
    let state = rig.app.state();
    assert_eq!(state.used_bands().len(), 2);
    assert!(state.selection.is_empty() && state.active_band.is_none());
    assert_eq!(crate::panel::Model::of(state), None, "no panel");
    assert_eq!(
        rig.mock.snapshot(),
        scene.state.snapshot,
        "the scene's bands"
    );
    rig.mock.assert_bracketed();
    // The pointer leaves: the shell's window state drops the cursor.
    rig.send(mouse::Event::CursorLeft);
    rig.cursor = mouse::Cursor::Unavailable;
    // B2's parameter display (the pointer was on its curve) fades out first.
    run_out_fade(&mut rig);
    let after = rig.frame();
    let mut unselected = Rig::product_with(scene.state.snapshot.clone());
    // The scene has no undo history; the click recorded one state, which lights Undo and
    // "Copy" and dims the preset name.
    // Form N: nothing but those three items differs from the scene's frame
    // (Redo stays dim).
    let scene_frame = unselected.frame();
    use crate::bar::layout::{Content as C, Icon::Undo};
    let m = [C::Icon(Undo), C::Text("Copy"), C::PresetName];
    assert_nothing_but(&rig, &after, &scene_frame, &m);
    // F-b2-3: the model's tones, and form T between the scene's frame and the click's.
    use crate::bar::layout::Tone::{Disabled, Modified, Normal};
    let tones = undo_item_tones(&rig);
    assert_eq!(tones, [Normal, Disabled, Normal, Modified], "the model");
    let scene_tones = undo_item_tones(&unselected);
    println!("F-b2-3: tones, the scene {scene_tones:?}, the click's {tones:?}");
    lit_above_dim(&rig, (&scene_frame, scene_tones), (&after, tones));
    let mut selected = Rig::product_with(scene.state.snapshot.clone());
    let b1 = BandId::new(0).expect("id");
    selected.app.state_mut().select_only(b1);
    // In the sum fill: 153 Hz on the −9.4 dB row ((400, 450) at the reference).
    let fill_at = px(rig.spot(153.0, -9.4));
    // F-b2-3: the all-bands fill is drawn there with nothing selected. Its α is today's look
    // (`plot_look::the_all_bands_fill_is_one_fill_sum_alpha_through_the_app`).
    let (w, s) = (rgb(&after, fill_at), rgb(&selected.frame(), fill_at));
    println!("F-b2-3: at {fill_at:?} the click's frame {w:?}, B1 selected {s:?}");
    assert_ne!(w, s, "the all-bands fill at {fill_at:?}");
}

// ---- Shape and slope menus ----------------------------------------------

/// Which menu the app has open.
pub(crate) fn menu(rig: &Rig) -> Option<crate::menus::MenuKind> {
    rig.app.menus().kind()
}

/// The centre of row `i` of the open panel menu as the rig's layout places it (`menus::Model::
/// place`).
fn menu_row(rig: &Rig, i: usize) -> (f32, f32) {
    let regions = rig.app.regions();
    let m = crate::menus::Model::of(rig.app.state(), regions, rig.app.menus()).expect("a menu");
    let place = m.place(REFERENCE_SIZE).expect("placed");
    let c = place
        .frame
        .row(i)
        .rect(place.origin.x, place.origin.y)
        .center();
    (c.x, c.y)
}

/// The window pixel at the top-left of the panel button `button`'s press cell on the rig's
/// layout (`Regions::panel_cells` at [`panel_origin`]). Today's faces are
/// drawn at their cells' top-lefts on every layout until parts c3 – c5, so a face's pixels are
/// offsets from it: those of today's tests are their window points less the cell's top-left on
/// today's layout at today's panel origin (444, 555) — the shape cell's (444, 591).
fn cell_px(rig: &Rig, button: crate::panel::PanelButton) -> (u32, u32) {
    let (_, cells) = (rig.app.regions().panel_cells.iter().copied())
        .find(|(b, _)| *b == button)
        .expect("a panel button");
    let o = panel_origin(rig);
    let r = cells.rect(o.x, o.y);
    (r.x as u32, r.y as u32)
}

/// Where the open panel menu is on the rig's layout (`menus::Model::place`):
/// the menus' tests find its rows through it ([`menu_row_cells`]).
fn menu_place(rig: &Rig) -> crate::menus::Place {
    let regions = rig.app.regions();
    let m = crate::menus::Model::of(rig.app.state(), regions, rig.app.menus()).expect("a menu");
    m.place(REFERENCE_SIZE).expect("placed")
}

/// Row `i`'s cells of the open panel menu in the window on the rig's layout
/// (`menus::MenuBox::row`): its first and last column and row, inclusive.
fn menu_row_cells(rig: &Rig, i: usize) -> ((u32, u32), (u32, u32)) {
    let place = menu_place(rig);
    let r = place.frame.row(i).rect(place.origin.x, place.origin.y);
    let (x0, y0) = (r.x as u32, r.y as u32);
    let (x1, y1) = (x0 + r.width as u32 - 1, y0 + r.height as u32 - 1);
    ((x0, x1), (y0, y1))
}

/// Past a shape or slope menu's fade on the frame clock (in 76 + 180 ms, out 69 +
/// 200 ms; `menus::FADE_*`), one frame over.
const PAST_THE_FADE: Duration = Duration::from_millis(269 + 17);

/// The shape menu through iced: a click on the shape button (43, 11 into its
/// cell — today's (487, 602), the session-1 driver's point) opens the menu over the display
/// above it and draws the button engaged (the shape well); a click on the Low
/// Cut row (row 2's centre on the layout — the driver's 390 + 21 · 2) changes the shape
/// as one gesture, creates and deselects nothing, and closes the menu: the frame is then the Low
/// Cut panel's with no menu. Every point from the layout ([`cell_px`], [`menu_row`]).
/// The menu's lines: framed after its fade-in has run out on the rig's
/// clock ([`Rig::advance`]), drawn over ≥ 80 % of its box (the layout's); the frame after
/// the row's click taken after its fade-out has run out.
#[test]
fn a_shape_row_click_through_the_app() {
    use crate::menus::MenuKind;
    use crate::panel::PanelButton;
    let mut rig = rig_selected_by(Rig::product_with, &[BandParams::default()]);
    let id = rig.app.state().used_bands()[0];
    let closed = rig.frame();
    let (cx, cy) = cell_px(&rig, PanelButton::Shape);
    click_at(&mut rig, (cx + 43) as f32, (cy + 11) as f32);
    assert_eq!(menu(&rig), Some(MenuKind::Shape));
    // Step: past the fade-in (76 + 180 ms).
    rig.advance(PAST_THE_FADE);
    let open = rig.frame();
    for i in 0..10 {
        let drawn = changed_rows(&closed, &open, menu_row_cells(&rig, i));
        assert!(drawn >= 20, "row {i} drawn over the display: {drawn} px");
    }
    // Re-stated on the shape well (the sweep's
    // row 129): the button is engaged while its menu is open — its fill (2, 13 into its cell, on
    // the straight side) `--c-chip-on` open, `--c-well` closed; today's pressed face (the name
    // brightest and 1 px right and down, the icon in the accent, the lighter face and edge) is
    // gone with the face.
    let palette = theme::palette();
    let fill = |img: &[u8]| rgb(img, (cx + 2, cy + 13));
    let on = palette.bar_chip_on.into_rgba8();
    let well = palette.knob_body_top.into_rgba8();
    let near =
        |got: [i32; 3], want: [u8; 4]| (0..3).all(|c| (got[c] - i32::from(want[c])).abs() <= 1);
    assert!(
        near(fill(&open), on),
        "engaged while open: {:?}",
        fill(&open)
    );
    assert!(
        near(fill(&closed), well),
        "the well closed: {:?}",
        fill(&closed)
    );
    rig.mock.clear_calls();
    let (x, y) = menu_row(&rig, 2);
    click_at(&mut rig, x, y);
    assert_eq!(rig.only().shape, Shape::LowCut);
    assert_eq!(menu(&rig), None, "a row closes the menu");
    assert_eq!(rig.app.state().selection.bands(), &[id], "still selected");
    let s = ParamId::Band(id, BandParam::Shape);
    let low_cut = ParamValue::Shape(Shape::LowCut);
    let want = [Call::Begin(s), Call::Set(s, low_cut), Call::End(s)];
    assert_eq!(rig.mock.calls(), want);
    // Step: past the fade-out (69 + 200 ms).
    rig.advance(PAST_THE_FADE);
    let after = rig.frame();
    let mut fresh = rig_selected_by(Rig::product_with, &[BandParams::default_for(Shape::LowCut)]);
    fresh.cursor = rig.cursor;
    // Below the top bar, which now shows the undo state.
    let f = fresh.frame();
    let below = (40..H).flat_map(|y| (0..W).map(move |x| (x, y)));
    let left = below.filter(|&p| rgb(&f, p) != rgb(&after, p)).count();
    assert_eq!(left, 0, "no menu left on screen");
}

/// The slope menu through iced: a click on a Low Cut's slope text (487, 628)
/// opens the slope menu (the menu kind is the model's); a click on the top row (Brickwall)
/// sets Brickwall as one gesture on Slope. The points through the rig's layout (the slope
/// cell, the open menu's top row; the open text's look test
/// L-e0 is retired).
#[test]
fn a_slope_row_click_through_the_app() {
    use crate::menus::MenuKind;
    use sauceeq_dsp::band::Slope;
    let mut rig = rig_selected_by(Rig::product_with, &[BandParams::default_for(Shape::LowCut)]);
    let id = rig.app.state().used_bands()[0];
    let (x, y) = panel_button(&rig, crate::panel::PanelButton::Slope);
    click_at(&mut rig, x, y);
    assert_eq!(menu(&rig), Some(MenuKind::Slope));
    rig.mock.clear_calls();
    let (x, y) = menu_row(&rig, 0);
    click_at(&mut rig, x, y);
    assert_eq!(rig.only().slope, Slope::Brickwall);
    assert_eq!(menu(&rig), None);
    let s = ParamId::Band(id, BandParam::Slope);
    let set = Call::Set(s, ParamValue::Slope(Slope::Brickwall));
    assert_eq!(rig.mock.calls(), [Call::Begin(s), set, Call::End(s)]);
}

// ---- Menu follow-ups -----------------------------------------------------

/// Waits out the double-click window (`DOUBLE_CLICK_MS`), so the next press pairs with nothing:
/// a press `DOUBLE_CLICK_MS` or more after the last does not pair (H1: 500 ms does not).
pub(crate) fn past_double_click_window() {
    const PAST: Duration = Duration::from_millis(500);
    const _: () = assert!(PAST.as_millis() as f64 >= DOUBLE_CLICK_MS);
    std::thread::sleep(PAST);
}

// ---- Background press / release and the lasso -----------------------------

/// [`rig_two_bands`] built by `make` (`Rig::with` on the reference, `Rig::product_with` for a pixel
/// test).
pub(crate) fn rig_two_bands_by(make: fn(EqSnapshot) -> Rig) -> Rig {
    let mut snapshot = EqSnapshot::default();
    for (slot, (freq_hz, gain_db)) in [(1000.0, 0.0), (3000.0, 6.0)].into_iter().enumerate() {
        let params = BandParams {
            freq_hz,
            gain_db,
            ..BandParams::default()
        };
        let (used, solo) = (true, false);
        snapshot.bands[slot] = BandSlot { used, params, solo };
    }
    make(snapshot)
}

/// Undo states recorded.
pub(crate) fn undo_depth(rig: &Rig) -> usize {
    rig.app.state().undo.past.len()
}

/// The lasso through iced: a press at (592, 90)
/// dragged to (859, 352) in the driver's 75 steps and held draws the lasso over the display — its
/// four sides drawn within ± 1 of press and pointer (F-b2-1), nothing outside x 591–860 × y 89–353
/// changed — selects B1 and B2 live, creates nothing and records nothing. After the release the
/// rectangle is gone and the selection stays. Every pixel of the rectangle lighter than without
/// it is today's look (`plot_look`).
#[test]
fn a_lasso_through_the_app() {
    let mut rig = rig_two_bands_by(Rig::product_with);
    // From 600 Hz on the +10.05 dB row to 4 kHz on the −4.1 dB row ((592, 90) to (859, 352) at
    // the reference) — the pointer's end then moved, on the same row, to the column midway between
    // the two adjacent vertical grid lines nearest it (4 and 5 kHz on the product layout), so the
    // pointer-side box (x1 ± 1) below holds no grid column and F-b2-1 sees the border there
    // (the near tint brightens grid columns in the held frame).
    let (from, to) = (rig.spot(600.0, 10.05), rig.spot(4000.0, -4.1));
    let columns: Vec<f32> = rig
        .layout()
        .vertical_lines()
        .map(|v| crate::graph::draw::grid::line_pixel(v.x))
        .collect();
    let mid = columns
        .windows(2)
        .map(|w| ((w[0] + w[1]) / 2.0).round())
        .min_by(|a, b| (a - to.0).abs().total_cmp(&(b - to.0).abs()))
        .expect("two vertical lines");
    assert!(
        columns.iter().all(|c| (c - mid).abs() > 2.0),
        "the pointer-side box holds no grid column"
    );
    let to = (mid, to.1);
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    rig.move_to(from.0, from.1);
    rig.press();
    for i in 1..=75u16 {
        let t = f32::from(i) / 75.0;
        rig.move_to((from.0 + dx * t).round(), (from.1 + dy * t).round());
    }
    let state = rig.app.state();
    assert_eq!(state.used_bands().len(), 2, "no band at the press point");
    assert_eq!(state.selection.len(), 2, "B1 and B2 selected while held");
    assert!(state.lasso.is_some());
    // The pointer crossed B2's area on the way, so B2's parameter display
    // showed; it has faded by the time the gesture is held still.
    run_out_fade(&mut rig);
    let held = rig.frame();
    rig.release();
    let state = rig.app.state();
    assert!(state.lasso.is_none() && state.selection.len() == 2);
    // The pointer leaves, so no creation preview is drawn where it was.
    rig.send(mouse::Event::CursorLeft);
    rig.cursor = mouse::Cursor::Unavailable;
    let after = rig.frame();
    // The rectangle and its 1 px border: one pixel beyond each corner of the drag.
    let ((x0, y0), (x1, y1)) = (px(from), px(to));
    let inside = |(x, y): Px| (x0 - 1..=x1 + 1).contains(&x) && (y0 - 1..=y1 + 1).contains(&y);
    let all = (0..H).flat_map(|y| (0..W).map(move |x| (x, y)));
    // The minor grid lines within the near tint's reach of the held pointer, each grown by 1 px,
    // are left out: the tint brightens them while the pointer is held
    // and is gone once it leaves (`near_tint_column`).
    let layout = rig.layout();
    let on_a_line = |x: u32| near_tint_column(&layout, to.0, x);
    let outside: usize = all
        .clone()
        .filter(|&p| !inside(p) && !on_a_line(p.0) && rgb(&held, p) != rgb(&after, p))
        .count();
    assert_eq!(outside, 0, "only the rectangle differs");
    // F-b2-1: each of the rectangle's four sides — columns press.x ± 1 and
    // pointer.x ± 1, rows press.y ± 1 and pointer.y ± 1 — holds a pixel that differs between the
    // held frame and the one after. How it differs is today's look
    // (`plot_look::lasso_lightens_every_pixel_of_its_rectangle_through_the_app`).
    let side = |(cols, rows): Cells| changed_in_box(&held, &after, cols, rows);
    let sides = [
        side((x0 - 1..=x0 + 1, y0 - 1..=y1 + 1)),
        side((x1 - 1..=x1 + 1, y0 - 1..=y1 + 1)),
        side((x0 - 1..=x1 + 1, y0 - 1..=y0 + 1)),
        side((x0 - 1..=x1 + 1, y1 - 1..=y1 + 1)),
    ];
    println!("F-b2-1: sides (press x, pointer x, press y, pointer y) {sides:?}");
    assert!(sides.iter().all(|&n| n >= 1), "a side not drawn: {sides:?}");
    assert!(rig.mock.calls().is_empty() && undo_depth(&rig) == 0);
}

/// A 1 px background drag through iced (held part):
/// with B2 selected, a background press at (300, 450) moved 1 px and held keeps the selection and
/// the panel; the release deselects and the panel hides (once its hold and fade out have run,
/// `panel::fade`); nothing is created or recorded.
#[test]
fn a_held_background_press_keeps_the_panel_through_the_app() {
    let mut rig = rig_two_bands_by(Rig::product_with);
    let (x, y) = rig.spot(75.201, -9.41);
    rig.move_to(x, y);
    let unselected = rig.frame();
    rig.app
        .state_mut()
        .select_only(sauceeq_dsp::band::BandId::new(1).expect("id"));
    rig.press();
    rig.move_to(x + 1.0, y);
    assert_eq!(rig.app.state().selection.len(), 1, "held: still selected");
    let held = rig.frame();
    let n = changed_in(&unselected, &held, 600..=1040);
    assert!(n >= 30_000, "held: panel not shown ({n} px)");
    rig.release();
    assert!(
        rig.app.state().selection.is_empty(),
        "deselected on release"
    );
    crate::panel::band_controls_product_tests::run_out_block(&mut rig.app);
    let hidden = rig.frame();
    assert_eq!(
        changed_in(&unselected, &hidden, 400..=1100),
        0,
        "panel hidden"
    );
    assert_eq!(rig.app.state().used_bands().len(), 2);
    assert!(rig.mock.calls().is_empty() && undo_depth(&rig) == 0);
}

// ---- Range drop-down ------------------------------------------------------
// LM = the menu notes. The driver's points: the button (1119, 54), the
// rows at x 1125, y 77 / 94 / 111 / 128 (LM §2, §10.1).

/// Whether the range drop-down is open.
pub(crate) fn range_open(rig: &Rig) -> bool {
    rig.app.range_menu().is_open()
}

/// The colour token `c` as a frame pixel.
fn token(c: iced::Color) -> [i32; 3] {
    rgb(&c.into_rgba8(), (0, 0))
}

/// Where the range drop-down and its button sit on `rig`'s layout (`menus::range::Place`).
fn range_place(rig: &Rig) -> crate::menus::range::Place {
    crate::menus::range::Place::new(REFERENCE_SIZE, rig.app.regions())
}

/// The middle of the range button on `rig`'s layout.
fn range_button_middle(rig: &Rig) -> Point {
    range_place(rig).button.center()
}

/// The middle of the drop-down's row `k` (0 = "3 dB" … 3 = "30 dB") on `rig`'s layout.
fn range_row_middle(rig: &Rig, k: usize) -> Point {
    range_place(rig).rows().nth(k).expect("four rows").center()
}

/// A pixel inside the "6 dB" row's item rect, 6 columns and 8 rows in from its corner ((1105, 93)
/// at the reference): where the tests read whether the row is lit.
fn range_row_inner(rig: &Rig) -> Px {
    let (x, y) = corner(range_place(rig).rows().nth(1).expect("6 dB"));
    (x + 6, y + 8)
}

/// The top-left pixel of `r` (a `Layout` / menu rect on whole pixels).
fn corner(r: iced::Rectangle) -> Px {
    (r.x as u32, r.y as u32)
}

/// The range-button text's ink box (x0, x1, y0, y1) inside the button `b`'s 1 px border (x 1098–
/// 1140, y 45–62 at the reference): the pixels nearer in luma to the text's colour (the palette's
/// `range_text`) than to the button's fill 7 columns and 2 rows in from its corner. It found the
/// text by its yellow hue once.
fn range_text_ink(img: &[u8], b: iced::Rectangle) -> (u32, u32, u32, u32) {
    let [r, g, b0] = token(theme::palette().range_text).map(f64::from);
    let (bx, by) = corner(b);
    let (w, h) = (b.width as u32, b.height as u32);
    let mid = (0.299 * r + 0.587 * g + 0.114 * b0 + luma(img, (bx + 7, by + 2))) / 2.0;
    let ink: Vec<Px> = (by + 1..=by + h - 2)
        .flat_map(|y| (bx + 1..=bx + w - 2).map(move |x| (x, y)))
        .filter(|&p| luma(img, p) > mid)
        .collect();
    let xs = ink.iter().map(|p| p.0);
    let ys = ink.iter().map(|p| p.1);
    let (x0, x1) = (xs.clone().min(), xs.max());
    let (y0, y1) = (ys.clone().min(), ys.max());
    (x0.zip(x1).zip(y0.zip(y1))).map_or((0, 0, 0, 0), |((a, b), (c, d))| (a, b, c, d))
}

/// The range drop-down through iced: a left press on the range button opens
/// the drop-down (on the product: the list's block
/// x 1056 … 1142, y 82 … 178 over the display, its face `--mn-block` inside its 1.5 px edge
/// `--mn-edge`, the check in the "12 dB" row's check column in `--c-ink` and in no
/// other row's), the button pressed while open (`--c-chip-press`, the
/// value unmoved), and nothing else changes. A click on "3 dB" sets the 3 dB range as one undo
/// state and closes the menu: the frame is then a fresh 3 dB instance's, horizontal lines every
/// 74 px.
#[test]
fn the_range_button_opens_the_drop_down_and_a_row_sets_the_range() {
    use crate::backend::DisplayRange;
    let mut rig = Rig::product();
    // The menu's outer rect (x 1056 … 1142, y 82 … 178 on the product), its button `b`, and its
    // rows from the layout.
    let place = range_place(&rig);
    let (b, (ox, oy)) = (place.button, corner(place.outer));
    let (ow, oh) = (place.outer.width as u32, place.outer.height as u32);
    let at = range_button_middle(&rig);
    rig.move_to(at.x, at.y);
    let closed = rig.frame();
    rig.press();
    assert!(range_open(&rig), "opens on the press");
    rig.release();
    assert!(range_open(&rig));
    let open = rig.frame();
    let mid = (ox + 34, oy + 35);
    assert_eq!(
        rgb(&open, (ox + 2, mid.1)),
        token(theme::MENU_BG),
        "menu face"
    );
    for p in [
        (ox, mid.1),
        (ox + ow - 1, mid.1),
        (mid.0, oy),
        (mid.0, oy + oh - 1),
    ] {
        assert_eq!(rgb(&open, p), token(theme::MENU_BORDER), "border at {p:?}");
    }
    assert_ne!(
        rgb(&open, (ox - 1, mid.1)),
        token(theme::MENU_BORDER),
        "no wider"
    );
    assert_eq!(
        rgb(&open, (mid.0, oy + oh)),
        rgb(&closed, (mid.0, oy + oh)),
        "no shadow"
    );
    // The check's pixels: those of a row's check box nearer `--c-ink` than the well.
    let sum = |c: [i32; 3]| c.iter().sum::<i32>();
    let half = (sum(token(theme::MENU_TEXT)) + sum(token(theme::WELL))) / 2;
    for (k, row) in place.rows().enumerate() {
        let check = crate::widgets::list::row_parts(row, false).check;
        let ink = pixels_of(check).filter(|&p| sum(rgb(&open, p)) > half);
        assert_eq!(ink.count() > 0, k == 2, "the check on 12 dB only (row {k})");
    }
    // Pointed at `--c-chip-hover` #2A2A2A, open `--c-chip-press`
    // #353535, the value in the same place.
    let fill = (corner(b).0 + 7, corner(b).1 + 2);
    assert_eq!(rgb(&closed, fill), [0x2A; 3], "pointed at");
    assert_eq!(rgb(&open, fill), [0x35; 3], "pressed while open");
    let (a, b2) = (range_text_ink(&closed, b), range_text_ink(&open, b));
    assert_eq!(b2, a, "text in the same place: {a:?} → {b2:?}");
    assert_eq!(
        (b2.1 - b2.0, b2.3 - b2.2),
        (a.1 - a.0, a.3 - a.2),
        "same text"
    );
    let elsewhere = (0..H).flat_map(|y| (0..W).map(move |x| (x, y)));
    // The menu and the button: one column either side of the outer rect, from 2 rows above the
    // button down to one row below the menu.
    let (xs, ys) = (ox - 1..=ox + ow, corner(b).1 - 2..=oy + oh);
    let in_menu = |(x, y): Px| xs.contains(&x) && ys.contains(&y);
    // The near tint over the plot's minor lines by the button (the range button lies in
    // the plot rectangle) leaves while the drop-down is open : those
    // columns are left out (`near_tint_column`).
    let layout = rig.layout();
    let tint = |(x, _): Px| near_tint_column(&layout, at.x, x);
    let changed =
        elsewhere.filter(|&p| !in_menu(p) && !tint(p) && rgb(&closed, p) != rgb(&open, p));
    assert_eq!(changed.count(), 0, "nothing else changes");
    assert!(rig.mock.calls().is_empty());

    let three = range_row_middle(&rig, 0);
    click_at(&mut rig, three.x, three.y);
    assert!(!range_open(&rig), "a row closes it");
    assert_eq!(rig.app.state().snapshot.display_range, DisplayRange::Db3);
    assert_eq!(undo_depth(&rig), 1);
    let after = rig.frame();
    let mut fresh = Rig::product_with(EqSnapshot {
        display_range: DisplayRange::Db3,
        ..EqSnapshot::default()
    });
    fresh.cursor = rig.cursor;
    let f = fresh.frame();
    // Below the top bar's items: from 4 rows above the range button (row 40 at the reference).
    let top = corner(b).1 - 4;
    let below = (top..H).flat_map(|y| (0..W).map(move |x| (x, y)));
    let left = below.filter(|&p| rgb(&f, p) != rgb(&after, p)).count();
    assert_eq!(left, 0, "the 3 dB display, no menu left");
    let ys: Vec<f64> = rig.layout().db_lines().map(|l| l.y).collect();
    assert!(
        ys.windows(2).all(|w| (w[1] - w[0] - 74.0).abs() < 1e-9),
        "{ys:?}"
    );
}

/// The range drop-down's function lines through iced (F-d3: the function lines of
/// [`the_range_button_opens_the_drop_down_and_a_row_sets_the_range`], word for word;
/// that test stays, unedited): a left press on the range button opens the
/// drop-down, drawn over at least half of its rect, and nothing outside the menu and the button
/// changes. A click on "3 dB" sets the 3 dB range as one undo state and closes the menu: the
/// frame is then a fresh 3 dB instance's, horizontal lines every 74 px.
#[test]
fn the_range_drop_down_opens_and_a_row_sets_one_state_through_the_app() {
    use crate::backend::DisplayRange;
    let mut rig = Rig::product();
    // The menu's outer rect (x 1096–1162, y 65–138 at the reference) and its button `b`.
    let place = range_place(&rig);
    let (b, (ox, oy)) = (place.button, corner(place.outer));
    let (ow, oh) = (place.outer.width as u32, place.outer.height as u32);
    let at = range_button_middle(&rig);
    rig.move_to(at.x, at.y);
    let closed = rig.frame();
    rig.press();
    assert!(range_open(&rig), "opens on the press");
    rig.release();
    assert!(range_open(&rig));
    let open = rig.frame();
    // The list is shown: every row's rectangle changes when it opens (its text is drawn). Not a
    // share of the outer rect: the product's well has the plot's colour (`theme::WELL`), so over
    // the bare plot only the pad, the edge and the texts differ (the per-row
    // form, as the range list's test).
    for (k, row) in place.rows().enumerate() {
        let drawn = differing_in(&closed, &open, row);
        assert!(drawn >= 20, "row {k} drawn: {drawn} px");
    }
    let elsewhere = (0..H).flat_map(|y| (0..W).map(move |x| (x, y)));
    // The menu and the button: one column either side of the outer rect, from 2 rows above the
    // button down to one row below the menu.
    let (xs, ys) = (ox - 1..=ox + ow, corner(b).1 - 2..=oy + oh);
    let in_menu = |(x, y): Px| xs.contains(&x) && ys.contains(&y);
    // The near tint over the plot's minor lines by the button (the range button lies in
    // the plot rectangle) leaves while the drop-down is open : those
    // columns are left out (`near_tint_column`).
    let layout = rig.layout();
    let tint = |(x, _): Px| near_tint_column(&layout, at.x, x);
    let changed =
        elsewhere.filter(|&p| !in_menu(p) && !tint(p) && rgb(&closed, p) != rgb(&open, p));
    assert_eq!(changed.count(), 0, "nothing else changes");
    assert!(rig.mock.calls().is_empty());

    let three = range_row_middle(&rig, 0);
    click_at(&mut rig, three.x, three.y);
    assert!(!range_open(&rig), "a row closes it");
    assert_eq!(rig.app.state().snapshot.display_range, DisplayRange::Db3);
    assert_eq!(undo_depth(&rig), 1);
    let after = rig.frame();
    let mut fresh = Rig::product_with(EqSnapshot {
        display_range: DisplayRange::Db3,
        ..EqSnapshot::default()
    });
    fresh.cursor = rig.cursor;
    let f = fresh.frame();
    // Below the top bar's items: from 4 rows above the range button (row 40 at the reference).
    let top = corner(b).1 - 4;
    let below = (top..H).flat_map(|y| (0..W).map(move |x| (x, y)));
    let left = below.filter(|&p| rgb(&f, p) != rgb(&after, p)).count();
    assert_eq!(left, 0, "the 3 dB display, no menu left");
    let ys: Vec<f64> = rig.layout().db_lines().map(|l| l.y).collect();
    assert!(
        ys.windows(2).all(|w| (w[1] - w[0] - 74.0).abs() < 1e-9),
        "{ys:?}"
    );
}

/// The hover row (INFERRED, LM §1 / Q1) through iced (design; re-stated for the list form):
/// the "6 dB" row's pill (its item rect on the product, x 1062 … 1135,
/// y 109 … 129, corner 6) takes `--mn-hover` under the pointer and no other
/// row does (the well beside and between them); the display beneath gets no hover there; off the
/// menu nothing is highlighted.
#[test]
fn the_range_drop_down_highlights_the_row_under_the_pointer() {
    let mut rig = Rig::product();
    let at = range_button_middle(&rig);
    click_at(&mut rig, at.x, at.y);
    let six = range_place(&rig).rows().nth(1).expect("6 dB");
    let ((x, y), (w, h)) = (corner(six), (six.width as u32, six.height as u32));
    let (on, inner) = (range_row_middle(&rig, 1), range_row_inner(&rig));
    rig.move_to(on.x, on.y);
    assert_eq!(rig.app.state().hover, None, "the menu takes the pointer");
    let img = rig.frame();
    let hl = token(theme::MENU_HIGHLIGHT);
    // Inside the pill's round corners (`ROW_RADIUS` in from each corner) and at the inner point.
    let r = crate::widgets::list::ROW_RADIUS as u32;
    for p in [(x + r, y + r), (x + w - 1 - r, y + h - 1 - r), inner] {
        assert_eq!(rgb(&img, p), hl, "row 2 at {p:?}");
    }
    for p in [
        (x - 1, inner.1),
        (inner.0, y - 1),
        (inner.0, y + h),
        (inner.0, y - 10),
    ] {
        assert_eq!(rgb(&img, p), token(theme::WELL), "not lit at {p:?}");
    }
    let off = rig.spot(1290.0, -1.3);
    rig.move_to(off.0, off.1);
    let img = rig.frame();
    assert_eq!(rgb(&img, inner), token(theme::WELL), "off the menu");
    assert!(range_open(&rig), "moves never close it");
}

/// One shell iteration for the pointer `event` (a move sets the cursor first, as [`Rig::send`]):
/// the frame request the widgets made, read from `UserInterface::update` itself, since the Rig
/// draws every frame and `iced_baseview`'s shell only the ones asked for; and the messages it
/// published, which `SauceApp::update` has taken.
pub(crate) fn redraw_request(
    rig: &mut Rig,
    event: mouse::Event,
) -> (iced::window::RedrawRequest, Vec<crate::app::Message>) {
    use iced_test::runtime::user_interface::State;
    if let mouse::Event::CursorMoved { position } = event {
        rig.cursor = mouse::Cursor::Available(position);
    }
    let cache = std::mem::take(&mut rig.cache);
    let mut ui = UserInterface::build(rig.app.view(), REFERENCE_SIZE, cache, &mut rig.renderer);
    let mut messages = Vec::new();
    let events = [Event::Mouse(event)];
    let r = &mut rig.renderer;
    let (state, _) = ui.update(&events, rig.cursor, r, &mut clipboard::Null, &mut messages);
    rig.cache = ui.into_cache();
    for m in &messages {
        rig.app.update(m.clone());
    }
    match state {
        State::Updated { redraw_request, .. } => (redraw_request, messages),
        State::Outdated => panic!("outdated"),
    }
}

/// The shell as it is: `iced_baseview`'s window state drops the
/// cursor on `CursorLeft` (`vendor/iced_baseview/src/shell/window/state.rs`
/// `update_cursor_position`). With the "6 dB" row lit (x 1062 … 1135, y 109 … 129 on the
/// product), the pointer leaving asks for a frame and that frame, drawn with no cursor, lights no
/// row — its pill gone, the well under it (design); the menu
/// stays open (LM §8).
#[test]
fn the_range_row_goes_dark_when_the_pointer_leaves_and_the_shell_drops_the_cursor() {
    use iced::window::RedrawRequest;
    let mut rig = Rig::product();
    let at = range_button_middle(&rig);
    click_at(&mut rig, at.x, at.y);
    let (on, inner) = (range_row_middle(&rig, 1), range_row_inner(&rig));
    rig.move_to(on.x, on.y);
    let lit = rig.frame();
    let hl = token(theme::MENU_HIGHLIGHT);
    assert_eq!(rgb(&lit, inner), hl, "control: the row is lit");
    rig.cursor = mouse::Cursor::Unavailable;
    let (request, _) = redraw_request(&mut rig, mouse::Event::CursorLeft);
    assert_eq!(request, RedrawRequest::NextFrame, "the unlit row is drawn");
    for _ in 0..2 {
        let img = rig.frame();
        assert_eq!(rgb(&img, inner), token(theme::WELL), "not lit");
    }
    assert!(range_open(&rig), "leaving the window keeps it");
}

/// Amendment C, a host that sends no move after `CursorLeft`, so the cursor keeps the last
/// position (the Rig's `send` keeps it, on the "6 dB" row's middle): the frames after the
/// pointer left light no row (the well under the row's inner point; design);
/// the next move lights the row under it again.
#[test]
fn the_range_row_stays_dark_after_the_pointer_leaves_with_the_last_cursor_kept() {
    let mut rig = Rig::product();
    let at = range_button_middle(&rig);
    click_at(&mut rig, at.x, at.y);
    let (on, inner) = (range_row_middle(&rig, 1), range_row_inner(&rig));
    rig.move_to(on.x, on.y);
    rig.send(mouse::Event::CursorLeft);
    let kept = mouse::Cursor::Available(on);
    assert_eq!(rig.cursor, kept, "the stale cursor");
    for i in 0..2 {
        let img = rig.frame();
        let px = rgb(&img, inner);
        assert_eq!(px, token(theme::WELL), "frame {i} after leaving");
    }
    rig.move_to(on.x, on.y);
    let img = rig.frame();
    let hl = token(theme::MENU_HIGHLIGHT);
    assert_eq!(rgb(&img, inner), hl, "a move lights it again");
}

// ---- Menu row hover ------------------------------------------------
// A Bell 1 kHz 12 dB/oct, selected; its slope menu (8 rows, 12 dB/oct current, row k = 0 the
// 96 dB/oct at the top). Every row and point from the rig's layout ([`menu_row`],
// [`menu_row_cells`]; the list form's rows).

/// Pixels of row `row`'s cells (a [`menu_row_cells`] of the rig) that differ between `a` and `b`.
fn changed_rows(a: &[u8], b: &[u8], row: ((u32, u32), (u32, u32))) -> usize {
    let ((x0, x1), (y0, y1)) = row;
    let px = (y0..=y1).flat_map(|y| (x0..=x1).map(move |x| (x, y)));
    px.filter(|&p| rgb(a, p) != rgb(b, p)).count()
}

/// The Bell's slope menu opened by a click on its slope text (its cell's centre on the rig's
/// layout; today's (487, 628)): the rig and the frame with the pointer still on the slope
/// text (no row lit), taken after the menu's fade-in has run out on the rig's clock.
fn bell_slope_menu() -> (Rig, Vec<u8>) {
    use crate::menus::MenuKind;
    let mut rig = rig_selected_by(Rig::product_with, &[BandParams::default()]);
    let (x, y) = panel_button(&rig, crate::panel::PanelButton::Slope);
    click_at(&mut rig, x, y);
    assert_eq!(menu(&rig), Some(MenuKind::Slope));
    // Step: past the fade-in (76 + 180 ms).
    rig.advance(PAST_THE_FADE);
    let plain = rig.frame();
    (rig, plain)
}

/// What goes dark: with the "24 dB/oct" row lit, the pointer leaving the window (the
/// shell's cursor dropped, or a host's last position kept) leaves every row as the unlit frame
/// draws it until the next move; a menu closed (a click on its slope text) and opened again
/// lights no row. The frames after the fades have run out on the rig's clock, the rows
/// from the layout ([`menu_row`], [`menu_row_cells`]).
#[test]
fn nothing_lit_after_the_pointer_leaves_or_the_menu_reopens() {
    use crate::menus::MenuKind;
    let (mut rig, plain) = bell_slope_menu();
    // "24 dB/oct" (k 5), the pointer on its centre (today's (487, 560)).
    let row = menu_row_cells(&rig, 5);
    let lit_at = menu_row(&rig, 5);
    for gone in [false, true] {
        rig.move_to(lit_at.0, lit_at.1);
        assert!(changed_rows(&plain, &rig.frame(), row) > 0, "control: lit");
        rig.send(mouse::Event::CursorLeft);
        if gone {
            rig.cursor = mouse::Cursor::Unavailable;
        }
        for i in 0..2 {
            let n = changed_rows(&plain, &rig.frame(), row);
            assert_eq!(n, 0, "frame {i} after leaving (cursor dropped: {gone})");
        }
    }
    rig.move_to(lit_at.0, lit_at.1);
    let slope = panel_button(&rig, crate::panel::PanelButton::Slope);
    past_double_click_window();
    click_at(&mut rig, slope.0, slope.1);
    assert_eq!(menu(&rig), None, "its slope text closes it");
    past_double_click_window();
    click_at(&mut rig, slope.0, slope.1);
    assert_eq!(menu(&rig), Some(MenuKind::Slope), "opened again");
    // Step: past the fade-in (76 + 180 ms).
    rig.advance(PAST_THE_FADE);
    let again = rig.frame();
    for k in 0..8 {
        let n = changed_rows(&plain, &again, menu_row_cells(&rig, k));
        assert_eq!(n, 0, "row {k}");
    }
}

/// The slope menu's hover with the button held (UNVERIFIED: the video's button is up; "draw the
/// same"): a press on "24 dB/oct" (k 5) dragged to "30 dB/oct" (k 4) lights row 4 exactly as a
/// plain move there does. Both frames after the fade-in has run out on the rig's clock
/// ([`bell_slope_menu`]), the rows and the points (their centres) from the layout ([`menu_row`],
/// [`menu_row_cells`]).
#[test]
fn a_held_button_lights_the_row_the_same() {
    let (mut rig, _) = bell_slope_menu();
    let (k4, k5) = (menu_row(&rig, 4), menu_row(&rig, 5));
    rig.move_to(k4.0, k4.1);
    let moved = rig.frame();
    rig.move_to(k5.0, k5.1);
    rig.press();
    rig.move_to(k4.0, k4.1);
    let held = rig.frame();
    for k in 0..8 {
        let n = changed_rows(&moved, &held, menu_row_cells(&rig, k));
        assert_eq!(n, 0, "row {k}");
    }
    rig.release();
}

// ---- EQ parameter display ----------------------------------------------

/// Lets the parameter display's fade run out ([`crate::param_display::run_out_fade`]; the rig
/// has no frame subscription of its own).
pub(crate) fn run_out_fade(rig: &mut Rig) {
    crate::param_display::run_out_fade(&mut rig.app);
    // A created band's hover fill shows at once and leaves over 2.5 s (`graph::fades`).
    crate::graph::fades_product_tests::run_out(&mut rig.app);
    // The shape / slope menus' fade keeps the shell's ticks for its length on the wall clock from
    // the opening (`menus::Menus::animating`); the ticks do not run it: wait it out.
    while rig.app.menus().animating() {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!rig.app.animating(), "nothing else animates in the rig");
}

/// The parameter display's outline rectangle for `band` hovered, (x0, top) to (R, bottom)
/// inclusive: the box's locator (`param_display::geometry`) at the
/// rig's size, range, view and piano setting on the rig's layout, whether or not a box shows
/// ([`box_helpers::box_model`]).
pub(crate) fn param_box(rig: &Rig, band: &BandParams) -> (Px, Px) {
    let model = box_helpers::box_model(rig, band);
    let r = crate::param_display::geometry(&model, REFERENCE_SIZE).rect();
    let px = |v: f32| v as u32;
    let (right, bottom) = (r.x + r.width - 1.0, r.y + r.height - 1.0);
    ((px(r.x), px(r.y)), (px(right), px(bottom)))
}

/// [`bell1_rig`] built by `make` (`Rig::with` on the reference, `Rig::product_with` for a pixel
/// test).
pub(crate) fn bell1_rig_by(make: fn(EqSnapshot) -> Rig) -> Rig {
    let mut snapshot = EqSnapshot::default();
    let params = BandParams {
        gain_db: 6.0,
        ..BandParams::default()
    };
    let (used, solo) = (true, false);
    snapshot.bands[0] = BandSlot { used, params, solo };
    make(snapshot)
}

/// A body pixel of the rig's only band's box on its layout: 4 px inside its left outline and 38
/// rows below its top ([`param_box`]), between the gain and Q rows ((602, 126) in BELL1's box at
/// the reference).
fn box_body(rig: &Rig) -> Px {
    let ((x0, top), _) = param_box(rig, &rig.only());
    (x0 + 4, top + 38)
}

/// [`BOX_EMPTY`] on `rig`'s layout: [`box_body`]'s pixel centre.
fn box_empty(rig: &Rig) -> (f32, f32) {
    let (x, y) = box_body(rig);
    (x as f32 + 0.5, y as f32 + 0.5)
}

/// The window point of the centre pixel of the rig's only band's dot ([`Rig::centre`]).
fn dot(rig: &Rig) -> (f32, f32) {
    let (x, y) = rig.centre(&rig.only());
    (x as f32, y as f32)
}

/// A point on the empty display away from a 1 kHz band and its box: 5.34 kHz on the −9.4 dB
/// row ((900, 450) at the reference).
fn away(rig: &Rig) -> (f32, f32) {
    rig.spot(5340.0, -9.4)
}

/// The box's hover through iced (VERIFIED, traced): hovering the dot draws the box at once;
/// leaving keeps it at full strength until the frames tick and through 1.065 s after the first
/// one, half way at 1.165 s (linear over 0.20 s), gone at 1.265 s, and the loop stops.
#[test]
fn the_box_shows_on_hover_and_fades_through_the_app() {
    /// Form P ("Forms used below"; part c1): among the pixels of the box's rect
    /// `(p0, p1)`, the first in row-major order that differs between `s` and `s0`, equals `s0` in
    /// `bare`, equals its 8 neighbours in `s` and lies at least 10 levels (summed over the
    /// channels) from `bare`: a flat body pixel of the box. None fails the test.
    fn form_p(s: &[u8], s0: &[u8], bare: &[u8], (p0, p1): (Px, Px)) -> Px {
        let flat = |(x, y): Px| {
            let v = rgb(s, (x, y));
            (y - 1..=y + 1).all(|j| (x - 1..=x + 1).all(|i| rgb(s, (i, j)) == v))
        };
        let far = |p: Px| {
            let (v, b) = (rgb(s, p), rgb(bare, p));
            (0..3).map(|i| (v[i] - b[i]).abs()).sum::<i32>() >= 10
        };
        (p0.1..=p1.1)
            .flat_map(|y| (p0.0..=p1.0).map(move |x| (x, y)))
            .find(|&p| rgb(s, p) != rgb(s0, p) && rgb(s0, p) == rgb(bare, p) && flat(p) && far(p))
            .expect("form P: a flat body pixel of the box")
    }
    let mut rig = bell1_rig_by(Rig::product_with);
    let bare = rig.frame();
    let (on, off) = (dot(&rig), away(&rig));
    rig.move_to(on.0, on.1);
    let shown = rig.frame();
    // Form P in place of `BOX_BODY` (S = `shown`, S₀ = `shown` with the box off).
    let without = frame_without_the_box(&mut rig);
    let body = form_p(&shown, &without, &bare, param_box(&rig, &rig.only()));
    let (b, s) = (rgb(&bare, body), rgb(&shown, body));
    rig.move_to(off.0, off.1);
    assert!(rig.app.animating(), "the leave starts the frames");
    assert_eq!(rgb(&rig.frame(), body), s, "full until a frame ticks");
    let t0 = Instant::now();
    for ms in [0, 500, 1065] {
        tick(&mut rig, t0, ms);
        assert_eq!(rgb(&rig.frame(), body), s, "{ms} ms: held at full");
        assert!(rig.app.animating(), "{ms} ms: the hold keeps the frames");
    }
    tick(&mut rig, t0, 1165);
    let half = rgb(&rig.frame(), body);
    for i in 0..3 {
        let mid = f64::from(b[i] + s[i]) / 2.0;
        assert!(
            (f64::from(half[i]) - mid).abs() <= 1.5,
            "1165 ms: {half:?} vs {b:?} / {s:?}"
        );
    }
    tick(&mut rig, t0, 1265);
    assert!(!rig.app.animating(), "the fade ended");
    assert_eq!(rgb(&rig.frame(), body), b, "gone");
}

/// A frame tick `ms` after `t0`.
pub(crate) fn tick(rig: &mut Rig, t0: Instant, ms: u64) {
    let now = t0 + Duration::from_millis(ms);
    rig.app.update(crate::app::Message::Tick(now));
}

/// A faded-out box takes nothing,
/// so a click where it was reaches the display, which adds a band there.
#[test]
fn a_faded_out_box_takes_nothing() {
    let mut rig = bell1_rig_by(Rig::product_with);
    let (on, off) = (dot(&rig), away(&rig));
    let gain_value = box_gain_value(&rig);
    rig.move_to(on.0, on.1);
    rig.move_to(off.0, off.1);
    run_out_fade(&mut rig);
    rig.move_to(gain_value.x, gain_value.y);
    // Form X "no box": the frame equals the one with the box off in its rect.
    let (s, without) = (rig.frame(), frame_without_the_box(&mut rig));
    let b = box_rect(param_box(&rig, &rig.only()));
    assert_eq!(box_drawn(&s, &without, b), 0, "no box");
    rig.press();
    rig.release();
    let used = rig.app.state().used_bands();
    assert_eq!(used.len(), 2, "the click created a band: {used:?}");
    rig.mock.assert_bracketed();
}

/// A point on the gain value of the rig's only band's box, 42 columns and 32 rows in from the
/// box's corner ((640, 120) in BELL1's box at the reference, x 598…731, rows 88…145).
fn box_gain_value(rig: &Rig) -> Point {
    let ((x0, top), _) = param_box(rig, &rig.only());
    Point::new(x0 as f32 + 42.0, top as f32 + 32.0)
}

/// The messages the live interface publishes for `event` (the cursor follows `CursorMoved`
/// first), each then handed to `SauceApp::update` as the shell does.
pub(crate) fn publish(rig: &mut Rig, event: mouse::Event) -> Vec<crate::app::Message> {
    if let mouse::Event::CursorMoved { position } = event {
        rig.cursor = mouse::Cursor::Available(position);
    }
    let cache = std::mem::take(&mut rig.cache);
    let mut ui = UserInterface::build(rig.app.view(), REFERENCE_SIZE, cache, &mut rig.renderer);
    let mut messages = Vec::new();
    let (events, r) = ([Event::Mouse(event)], &mut rig.renderer);
    let _ = ui.update(&events, rig.cursor, r, &mut clipboard::Null, &mut messages);
    rig.cache = ui.into_cache();
    for m in &messages {
        rig.app.update(m.clone());
    }
    messages
}

/// A move into the box and
/// a wheel notch over an empty part of it publish only the box's own message — none reaches the
/// display beneath — and the band stays hovered with no creation preview. (A notch on a value
/// changes it: `smoke_tests::param_box_values`.)
#[test]
fn a_move_and_a_wheel_on_the_box_stay_on_it() {
    use crate::app::Message;
    use crate::param_display::Event;
    let mut rig = bell1_rig_by(Rig::product_with);
    let (on, empty) = (dot(&rig), box_empty(&rig));
    rig.move_to(on.0, on.1);
    let id = rig.app.state().used_bands()[0];
    // Inside BELL1's box, on its gain value.
    let position = box_gain_value(&rig);
    let got = publish(&mut rig, mouse::Event::CursorMoved { position });
    assert_eq!(got, [Message::ParamDisplay(Event::Over(id))]);
    let hover = rig.app.state().hover;
    assert_eq!(hover, Some(crate::model::Hover::band(id)), "no preview");
    let over = rig.frame();
    // Form X "the box is drawn" on `over`. S₀ is drawn on a fresh widget tree
    // and the live one put back: on the live tree the box, which took the pointer, would hand it
    // back to the display on that redraw (a move, `input::Pointer::hand_back`) — a message a
    // frame may not publish, and a change to the state the rest of the test reads.
    let live = std::mem::take(&mut rig.cache);
    let without = frame_without_the_box(&mut rig);
    rig.cache = live;
    let b = box_rect(param_box(&rig, &rig.only()));
    assert!(box_drawn(&over, &without, b) >= 20, "the box");
    let position = Point::new(empty.0, empty.1);
    let got = publish(&mut rig, mouse::Event::CursorMoved { position });
    assert_eq!(got, [Message::ParamDisplay(Event::Over(id))]);
    let delta = mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 };
    let got = publish(&mut rig, mouse::Event::WheelScrolled { delta });
    assert_eq!(got, [Message::ParamDisplay(Event::Over(id))]);
    assert!(rig.mock.calls().is_empty(), "nothing changed");
}

/// Half way through the
/// fade (1.165 s after the first frame after the leave) the host lowers BELL1 to 0 dB; the box
/// moves down with the node (still above it), still at α 0.5, and nothing is left at its old
/// place.
#[test]
fn the_box_follows_a_parameter_change_during_the_fade() {
    /// Form P ("Forms used below"; part c2), as in
    /// `the_box_shows_on_hover_and_fades_through_the_app`: the first flat body pixel
    /// of the box's rect `(p0, p1)` in row-major order. None fails the test.
    fn form_p(s: &[u8], s0: &[u8], bare: &[u8], (p0, p1): (Px, Px)) -> Px {
        let flat = |(x, y): Px| {
            let v = rgb(s, (x, y));
            (y - 1..=y + 1).all(|j| (x - 1..=x + 1).all(|i| rgb(s, (i, j)) == v))
        };
        let far = |p: Px| {
            let (v, b) = (rgb(s, p), rgb(bare, p));
            (0..3).map(|i| (v[i] - b[i]).abs()).sum::<i32>() >= 10
        };
        (p0.1..=p1.1)
            .flat_map(|y| (p0.0..=p1.0).map(move |x| (x, y)))
            .find(|&p| rgb(s, p) != rgb(s0, p) && rgb(s0, p) == rgb(bare, p) && flat(p) && far(p))
            .expect("form P: a flat body pixel of the box")
    }
    let mut rig = bell1_rig_by(Rig::product_with);
    let on = dot(&rig);
    rig.move_to(on.0, on.1);
    // The pointer leaves the window (a move inside it would replay over the changed band).
    rig.send(mouse::Event::CursorLeft);
    rig.cursor = mouse::Cursor::Unavailable;
    let t0 = Instant::now();
    tick(&mut rig, t0, 0);
    tick(&mut rig, t0, 1165);
    let id = rig.app.state().used_bands()[0];
    let old = rig.only();
    rig.mock
        .host_set(ParamId::Band(id, BandParam::Gain), ParamValue::Float(0.0));
    rig.app.update(crate::app::Message::HostChanged);
    let new = rig.only();
    assert_eq!(new.gain_db, 0.0);
    assert!(rig.app.animating(), "the fade still runs");
    let fading = rig.frame();
    run_out_fade(&mut rig);
    let gone = rig.frame();
    let at = rig.centre(&new);
    rig.move_to(at.0 as f32, at.1 as f32);
    let full = rig.frame();
    // Its old place, rows 88…145, is clear of the new one: nothing of the box is left there.
    let ((ox0, otop), (or, obottom)) = param_box(&rig, &old);
    let ((x0, top), corner) = param_box(&rig, &new);
    assert!(top > obottom, "the box moved down: {top} vs {obottom}");
    let old_place = (otop..=obottom).flat_map(|y| (ox0..=or).map(move |x| (x, y)));
    let left = old_place
        .filter(|&p| rgb(&fading, p) != rgb(&gone, p))
        .count();
    assert_eq!(left, 0, "{left} px of the box at its old place");
    // Form P (S = `full`, S₀ = `full` with the box off, bare = `gone`) in the
    // new place's box: a body pixel there, half way between bare and full.
    let without = frame_without_the_box(&mut rig);
    let body = form_p(&full, &without, &gone, ((x0, top), corner));
    let (b, s, half) = (rgb(&gone, body), rgb(&full, body), rgb(&fading, body));
    for i in 0..3 {
        let mid = f64::from(b[i] + s[i]) / 2.0;
        assert!(
            (f64::from(half[i]) - mid).abs() <= 1.5,
            "1165 ms: {half:?} vs {b:?} / {s:?}"
        );
    }
}

// ---- ⏻ acts on the press --------------------------------------------------

/// The ⏻ button's rect (the `Bypass` cell of the rig's layout's `panel_cells` at the panel's
/// origin as drawn now: its left border column from the band controls' placement, its top row
/// `buttons::top_row`) as inclusive columns and rows (F-e0b; the cell from the rig's
/// layout: on the product ⏻ stands at block (60, 8)).
fn bypass_button_rect(rig: &Rig) -> (std::ops::RangeInclusive<u32>, std::ops::RangeInclusive<u32>) {
    let (_, cell) = (rig.app.regions().panel_cells.iter().copied())
        .find(|(b, _)| *b == crate::panel::PanelButton::Bypass)
        .expect("⏻");
    let o = panel_origin(rig);
    let r = cell.rect(o.x, o.y);
    let (x0, y0) = (r.x as u32, r.y as u32);
    let (x1, y1) = ((r.x + r.width) as u32 - 1, (r.y + r.height) as u32 - 1);
    (x0..=x1, y0..=y1)
}

/// A held ⏻ through iced:
/// held on ⏻ (dx 12, dy 12 of the panel at 444) the band is already bypassed — the backend saw
/// the begin and the value, and the window outside the ⏻ button (node, curve, panel) is drawn
/// as after a click on ⏻, while the button itself shows the press (≥ 20 of its pixels change
/// from the frame before it; F-e0b — the held well's look is its own test's);
/// still held 54 px below it stays bypassed; released there it is enabled again, the gesture
/// ended, no undo state, and the window is drawn as before the press.
#[test]
fn bypass_shows_on_the_press_and_a_release_off_takes_it_back() {
    let all = |a: &[u8], b: &[u8]| changed_in_box(a, b, 0..=W - 1, 0..=H - 1);
    let mut clicked = rig_selected_by(Rig::product_with, &[BandParams::default()]);
    let (bx, by) = panel_button(&clicked, crate::panel::PanelButton::Bypass);
    let away = panel_origin(&clicked) + clicked.app.regions().panel_bare_point;
    click_at(&mut clicked, bx, by);
    let mut rig = rig_selected_by(Rig::product_with, &[BandParams::default()]);
    let e = ParamId::Band(rig.app.state().used_bands()[0], BandParam::Enabled);
    let (on, off) = (ParamValue::Bool(true), ParamValue::Bool(false));
    rig.move_to(bx, by);
    let before = rig.frame();
    rig.press();
    assert!(!rig.only().enabled, "bypassed while held");
    assert_eq!(rig.mock.calls(), [Call::Begin(e), Call::Set(e, off)]);
    // F-e0b: the band already shows bypassed outside the button; the press shows on it.
    let (xs, ys) = bypass_button_rect(&rig);
    let (held, done) = (rig.frame(), clicked.frame());
    let outside = (0..H)
        .flat_map(|y| (0..W).map(move |x| (x, y)))
        .filter(|(x, y)| !(xs.contains(x) && ys.contains(y)))
        .filter(|&p| rgb(&held, p) != rgb(&done, p))
        .count();
    assert_eq!(
        outside, 0,
        "drawn bypassed while held, outside ⏻ {xs:?} × {ys:?}"
    );
    let pressed = changed_in_box(&before, &held, xs.clone(), ys.clone());
    assert!(
        pressed >= 20,
        "the press shows on ⏻ {xs:?} × {ys:?}: {pressed} px"
    );
    rig.move_to(away.x + 0.5, away.y + 0.5);
    assert!(!rig.only().enabled, "held off ⏻: still bypassed");
    rig.release();
    assert!(rig.only().enabled, "released off ⏻: nothing toggled");
    let want = [
        Call::Begin(e),
        Call::Set(e, off),
        Call::Set(e, on),
        Call::End(e),
    ];
    assert_eq!(rig.mock.calls(), want);
    assert!(rig.app.state().undo.past.is_empty(), "no undo state");
    rig.move_to(bx, by);
    // The whole window, the bar's "Copy" included: no trace of the press.
    assert_eq!(all(&rig.frame(), &before), 0, "drawn as before the press");
}

/// The shell's `CursorLeft`: its cursor is dropped (`vendor/iced_baseview/src/shell/window/
/// state.rs`) until the next move.
pub(crate) fn leave_window(rig: &mut Rig) {
    rig.cursor = mouse::Cursor::Unavailable;
    rig.send(mouse::Event::CursorLeft);
}

/// (Begin, End) calls on band 1's `param`.
pub(crate) fn brackets(rig: &Rig, param: BandParam) -> (usize, usize) {
    let p = ParamId::Band(sauceeq_dsp::band::BandId::new(0).expect("id"), param);
    let calls = rig.mock.calls();
    let begins = calls.iter().filter(|c| **c == Call::Begin(p)).count();
    let ends = calls.iter().filter(|c| **c == Call::End(p)).count();
    (begins, ends)
}

/// The messages of a move to (`x`, `y`) ([`publish`]).
pub(crate) fn publish_move(rig: &mut Rig, x: f32, y: f32) -> Vec<crate::app::Message> {
    let position = Point::new(x, y);
    publish(rig, mouse::Event::CursorMoved { position })
}

// ---- Auto-expanding display range --------------------

/// [`rig_dw_pressed_at`] built by `make` (`Rig::with` on the reference, `Rig::product_with` for a pixel
/// test).
pub(crate) fn rig_dw_pressed_at_by(
    make: fn(EqSnapshot) -> Rig,
    range: crate::backend::DisplayRange,
) -> Rig {
    let params = BandParams {
        freq_hz: 1000.0,
        gain_db: 0.0,
        ..BandParams::default_for(Shape::Bell)
    };
    let mut snapshot = EqSnapshot {
        display_range: range,
        ..EqSnapshot::default()
    };
    let (used, solo) = (true, false);
    snapshot.bands[0] = BandSlot { used, params, solo };
    let mut rig = make(snapshot);
    let on = dot(&rig);
    rig.move_to(on.0, on.1);
    rig.press();
    rig
}

/// Where the rig's pointer is (the press point of a held drag).
fn pointer(rig: &Rig) -> Point {
    rig.cursor.position().expect("the pointer is in the window")
}

/// The centre pixel of the rig's only band's node as drawn now: at the drawn range, which a
/// drag above the window expands (`State::drawn_range`; [`Rig::centre`] reads the chosen one).
fn drawn_centre(rig: &Rig) -> Px {
    let state = rig.app.state();
    let (range, view) = (state.drawn_range(), state.view);
    let layout = Layout::new(REFERENCE_SIZE, rig.app.regions(), range, view);
    let c = nodes::centre(&rig.only(), &layout);
    (c.x as u32, c.y as u32)
}

/// (chosen, drawn) display range.
pub(crate) fn ranges(rig: &Rig) -> (crate::backend::DisplayRange, crate::backend::DisplayRange) {
    let state = rig.app.state();
    (state.snapshot.display_range, state.drawn_range())
}

/// The range button's pixels in `img`, a frame of a rig on `regions` (its text, fill and
/// border).
fn range_button_pixels(img: &[u8], regions: &'static Regions) -> Vec<[i32; 3]> {
    let b = crate::menus::range::button(REFERENCE_SIZE, regions);
    let (x0, y0) = (b.x as u32, b.y as u32);
    let (x1, y1) = (x0 + b.width as u32, y0 + b.height as u32);
    let px = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y)));
    px.map(|p| rgb(img, p)).collect()
}

/// The range button of an empty display at `range`, the shell's way.
fn range_button_at(range: crate::backend::DisplayRange) -> Vec<[i32; 3]> {
    let snapshot = EqSnapshot {
        display_range: range,
        ..EqSnapshot::default()
    };
    let mut rig = Rig::product_with(snapshot);
    range_button_pixels(&rig.frame(), rig.app.regions())
}

/// Whether any host call touched the display range.
fn display_range_calls(rig: &Rig) -> bool {
    let range = ParamId::DisplayRange;
    let on_range =
        |c: &Call| matches!(c, Call::Begin(p) | Call::Set(p, _) | Call::End(p) if *p == range);
    rig.mock.calls().iter().any(on_range)
}

/// The drag-above path at `range` from the held press, the shell's way (the cursor dropped at
/// `CursorLeft`, set again by the moves outside): up 76 px (to y 200 at the reference), out of
/// the window, 336 px above the press (60 px above the window's top at the reference). Returns
/// the gain there.
pub(crate) fn dw05_above_the_top(rig: &mut Rig) -> f64 {
    let press = pointer(rig);
    rig.move_to(press.x, press.y - 76.0);
    leave_window(rig);
    rig.move_to(press.x, press.y - 306.0);
    rig.move_to(press.x, press.y - 336.0);
    rig.only().gain_db
}

/// Range expansion while dragging (box and range button read from the
/// trace's frames): at 12 dB the dot dragged 60 px
/// above the window: +18.16 dB (the drag-start 18.5 px per dB) with the range drawn at 30 dB, the
/// chosen range still 12 dB; the node drawn at y ≈ 142 (276 − 18.16 × 7.4), the range button
/// reading "30 dB" (as an empty 30 dB display's), the panel placed at 30 dB; no host call for
/// the range, one undo state (the drag). Back at y 200, still held: +4.11 dB, drawn at 12 dB,
/// the node at y 200. Released: drawn = chosen = 12 dB.
#[test]
fn range_12_db_expands_to_30_above_the_window_through_the_app() {
    use crate::backend::DisplayRange::{Db12, Db30};
    let (at_12, at_30) = (range_button_at(Db12), range_button_at(Db30));
    assert_ne!(at_12, at_30, "the button text differs between the ranges");
    let mut rig = rig_dw_pressed_at_by(Rig::product_with, Db12);
    let press = pointer(&rig);
    let gain = dw05_above_the_top(&mut rig);
    assert!((gain - 18.16).abs() < 0.005, "above the window: {gain}");
    assert_eq!(
        ranges(&rig),
        (Db12, Db30),
        "(chosen, drawn) above the window"
    );
    let panel = crate::panel::Model::of(rig.app.state()).map(|m| m.range);
    assert_eq!(panel, Some(Db30), "the panel is placed at the drawn range");
    let state = rig.app.state();
    let hovered = crate::param_display::hovered_band(state);
    let mut shown = crate::param_display::Visibility::default();
    shown.observe(hovered, |b| state.is_used(b));
    let model =
        crate::param_display::model(state, rig.app.regions(), &shown).map(|m| (m.band, m.range));
    let band = state.used_bands().first().copied();
    assert_eq!(
        model,
        band.map(|b| (b, Db30)),
        "the box placed at the drawn range"
    );
    let held = rig.frame();
    let at = drawn_centre(&rig);
    let n = node_pixels(&held, at);
    assert!(n >= 20, "{n} node pixels at {at:?}");
    assert!(
        range_button_pixels(&held, rig.app.regions()) == at_30,
        "the button reads 30 dB"
    );
    assert!(!display_range_calls(&rig), "{:?}", rig.mock.calls());
    assert_eq!(undo_depth(&rig), 1, "the drag's undo state only");

    rig.send(mouse::Event::CursorEntered);
    rig.move_to(press.x, press.y - 76.0);
    let gain = rig.only().gain_db;
    assert!((gain - 4.11).abs() < 0.005, "back 76 px up: {gain}");
    assert_eq!(ranges(&rig), (Db12, Db12), "back inside, still held");
    let back = rig.frame();
    let at = drawn_centre(&rig);
    let n = node_pixels(&back, at);
    assert!(n >= 20, "{n} node pixels at {at:?}");
    assert!(
        range_button_pixels(&back, rig.app.regions()) == at_12,
        "the button reads 12 dB"
    );
    rig.release();
    assert_eq!(ranges(&rig), (Db12, Db12), "released");
    assert_eq!(brackets(&rig, BandParam::Gain), (1, 1), "one gesture");
    assert!(!display_range_calls(&rig), "{:?}", rig.mock.calls());
    assert_eq!(undo_depth(&rig), 1, "one undo state");
    rig.mock.assert_bracketed();
}

/// Range expansion while dragging: the same path at
/// 3 dB: +4.54 dB (74 px per dB) drawn at 6 dB, the node at y ≈ 108 (276 − 4.54 × 37); back at
/// y 200: +1.03 dB drawn at 3 dB. A 240 px drag up at 3 dB, +3.24 dB with the node at
/// y 36 (above the +3 dB line, inside the window), does not expand.
#[test]
fn range_3_db_expands_to_6_and_a_drag_inside_does_not_through_the_app() {
    use crate::backend::DisplayRange::{Db3, Db6};
    let mut rig = rig_dw_pressed_at_by(Rig::product_with, Db3);
    let press = pointer(&rig);
    let gain = dw05_above_the_top(&mut rig);
    assert!((gain - 4.54).abs() < 0.005, "above the window: {gain}");
    assert_eq!(ranges(&rig), (Db3, Db6), "(chosen, drawn) above the window");
    let at = drawn_centre(&rig);
    let n = node_pixels(&rig.frame(), at);
    assert!(n >= 20, "{n} node pixels at {at:?}");
    rig.send(mouse::Event::CursorEntered);
    rig.move_to(press.x, press.y - 76.0);
    let gain = rig.only().gain_db;
    assert!((gain - 1.03).abs() < 0.005, "back 76 px up: {gain}");
    assert_eq!(ranges(&rig), (Db3, Db3), "back inside, still held");
    rig.release();
    assert_eq!(ranges(&rig), (Db3, Db3), "released");

    let mut rig = rig_dw_pressed_at_by(Rig::product_with, Db3);
    let press = pointer(&rig);
    rig.move_to(press.x, press.y - 126.0);
    rig.move_to(press.x, press.y - 240.0);
    let gain = rig.only().gain_db;
    assert!((gain - 3.24).abs() < 0.005, "240 px up: {gain}");
    assert_eq!(ranges(&rig), (Db3, Db3), "no expansion");
    rig.release();
    assert_eq!(ranges(&rig), (Db3, Db3));
}

// ---- The range drop-down as a popup menu ----------------------------
// The button (1119, 54); the rows at x 1125,
// y 77 / 94 / 111 / 128 ("3 dB" / "6 dB" / "12 dB" / "30 dB", item rects y 68 / 85 / 102 / 119,
// 17 px, x 1099–1159: `menus::range::Place`).

/// A key press of `named`, no modifiers.
pub(crate) fn key_event(named: iced::keyboard::key::Named) -> Event {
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

/// One shell iteration for a key press of `named`.
pub(crate) fn key_press(rig: &mut Rig, named: iced::keyboard::key::Named) {
    rig.send_event(key_event(named));
}

/// The chosen display range.
pub(crate) fn range_now(rig: &Rig) -> crate::backend::DisplayRange {
    rig.app.state().snapshot.display_range
}

/// The pixels of `r`: those whose centres lie inside it (left and top edges in, right and bottom
/// out), so a rect on whole pixels gives exactly its own.
fn pixels_of(r: iced::Rectangle) -> impl Iterator<Item = Px> {
    let first = |v: f32| (v - 0.5).ceil().max(0.0) as u32;
    let (x0, x1) = (first(r.x), first(r.x + r.width));
    let (y0, y1) = (first(r.y), first(r.y + r.height));
    (y0..y1).flat_map(move |y| (x0..x1).map(move |x| (x, y)))
}

/// Whether pixel `p` is one of [`pixels_of`] `r`.
fn holds(r: iced::Rectangle, (x, y): Px) -> bool {
    let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
    (r.x..r.x + r.width).contains(&cx) && (r.y..r.y + r.height).contains(&cy)
}

/// The pixels of `r` that differ between frames `a` and `b`.
fn differing_in(a: &[u8], b: &[u8], r: iced::Rectangle) -> usize {
    pixels_of(r).filter(|&p| rgb(a, p) != rgb(b, p)).count()
}

/// Form R ("Forms used below"): row `i` of an open menu whose row rects are `rows`
/// (the menu's own layout) is lit in frame `m` against `n`, the same menu open with no row
/// highlighted — at least 20 pixels of row `i`'s rect differ between `m` and `n`, and every other
/// row's rect is equal in both. False when no row lights, another row lights, or two do.
fn row_is_lit(rows: &[iced::Rectangle], n: &[u8], m: &[u8], i: usize) -> bool {
    row_is_lit_off(rows, None, n, m, i)
}

/// [`row_is_lit`] with the pixels of `over` left out of every row: for a menu whose submenu, open
/// in `m` only, is drawn over the rows' edge (the band menu's Shape ▸, whose submenu's left border
/// lies on the rows' last column — d9).
fn row_is_lit_off(
    rows: &[iced::Rectangle],
    over: Option<iced::Rectangle>,
    n: &[u8],
    m: &[u8],
    i: usize,
) -> bool {
    let off = |p: Px| over.is_none_or(|o| !holds(o, p));
    let differ = |r: iced::Rectangle| {
        let px = pixels_of(r).filter(|&p| off(p));
        px.filter(|&p| rgb(n, p) != rgb(m, p)).count()
    };
    (rows.iter().enumerate()).all(|(k, &r)| {
        if k == i {
            differ(r) >= 20
        } else {
            differ(r) == 0
        }
    })
}

/// Whether drop-down row `i` (0 = "3 dB") is lit in `img`: form R ([`row_is_lit`]) against
/// `none`, the same drop-down open with no row lit, on the drop-down's rows on `rig`'s layout
/// (`menus::range::Place::rows`). Today's drawing of a lit row (the highlight token at its
/// corners) is `smoke_tests::menu_look`'s.
fn row_lit(rig: &Rig, none: &[u8], img: &[u8], i: u32) -> bool {
    let rows: Vec<iced::Rectangle> = range_place(rig).rows().collect();
    row_is_lit(&rows, none, img, i as usize)
}

/// Form X's S₀ ("Forms used below"): the frame of the same app state, pointer and
/// time with the parameter box switched off on the state (`switches.param_box`, never a replay:
/// a replayed pointer could reach the display under the box), the switch then put back. (The field
/// is set directly: the layout guard resolves a `.with(` call to `Rig::with`, the reference rig.)
fn frame_without_the_box(rig: &mut Rig) -> Vec<u8> {
    let switches = rig.app.state().switches;
    let mut off = switches;
    off.param_box = false;
    rig.app.state_mut().switches = off;
    let img = rig.frame();
    rig.app.state_mut().switches = switches;
    img
}

/// The rect of [`param_box`]'s inclusive corners `(p0, p1)`.
fn box_rect((p0, p1): (Px, Px)) -> iced::Rectangle {
    let (x, y) = (p0.0 as f32, p0.1 as f32);
    let (w, h) = ((p1.0 - p0.0 + 1) as f32, (p1.1 - p0.1 + 1) as f32);
    iced::Rectangle::new(Point::new(x, y), Size::new(w, h))
}

/// Form X "the box is drawn": the pixels of the box's rect `b` ([`box_rect`]) that differ between
/// `s` and `s0` ([`frame_without_the_box`] of the same moment); drawn ⇔ at least 20.
fn box_drawn(s: &[u8], s0: &[u8], b: iced::Rectangle) -> usize {
    differing_in(s, s0, b)
}

/// The press on
/// the button opens the drop-down and it stays open while held; the row under the held pointer is
/// lit as on hover; released on "30 dB" it chooses 30 dB and closes: one undo state, one gesture.
#[test]
fn range_press_on_the_button_release_on_30_db_chooses_it() {
    use crate::backend::DisplayRange;
    let mut rig = Rig::product();
    let at = range_button_middle(&rig);
    rig.move_to(at.x, at.y);
    rig.press();
    assert!(range_open(&rig), "open on the press");
    // Form R's N: the drop-down open on the press, the pointer on the button.
    let none = rig.frame();
    let row_lit = |rig: &Rig, img: &[u8], i: u32| row_lit(rig, &none, img, i);
    let (six, thirty) = (range_row_middle(&rig, 1), range_row_middle(&rig, 3));
    rig.move_to(six.x, six.y);
    rig.move_to(thirty.x, thirty.y);
    assert!(range_open(&rig), "open while held");
    let held = rig.frame();
    assert!(row_lit(&rig, &held, 3), "the 30 dB row is lit while held");
    assert!(!row_lit(&rig, &held, 1), "only that row");
    rig.release();
    assert!(!range_open(&rig), "the release closes it");
    assert_eq!(range_now(&rig), DisplayRange::Db30);
    assert_eq!(undo_depth(&rig), 1);
    assert!(display_range_calls(&rig));
    rig.mock.assert_bracketed();
    assert!(rig.app.state().used_bands().is_empty(), "nothing created");
}

/// One shell iteration for the pointer `event` (a move sets the cursor first): whether a widget
/// captured it (the shell reports an uncaptured event to the host as ignored), and the messages.
pub(crate) fn captured(rig: &mut Rig, event: mouse::Event) -> (bool, Vec<crate::app::Message>) {
    if let mouse::Event::CursorMoved { position } = event {
        rig.cursor = mouse::Cursor::Available(position);
    }
    let cache = std::mem::take(&mut rig.cache);
    let mut ui = UserInterface::build(rig.app.view(), REFERENCE_SIZE, cache, &mut rig.renderer);
    let mut messages = Vec::new();
    let (events, r) = ([Event::Mouse(event)], &mut rig.renderer);
    let (_, status) = ui.update(&events, rig.cursor, r, &mut clipboard::Null, &mut messages);
    rig.cache = ui.into_cache();
    for m in &messages {
        rig.app.update(m.clone());
    }
    (status == [iced::event::Status::Captured], messages)
}

/// The drop-down shields the plot (traced):
/// with the drop-down open the pointer on B2's dot shows no hover, fill,
/// parameter display or preview (the frame is the one with the pointer on the button), and a wheel
/// notch there leaves Q 1.000; the move and the notches reach nothing beneath (the drop-down
/// captures them, no message). After Escape the next move hovers B2.
#[test]
fn range_list_nothing_beneath_hovers_or_takes_the_wheel_while_open() {
    let mut rig = rig_two_bands_by(Rig::product_with);
    let ids = rig.app.state().used_bands();
    let b2 = rig.app.state().snapshot.band(ids[1]).params;
    let dot = rig.centre(&b2);
    let at = (dot.0 as f32 + 0.5, dot.1 as f32 + 0.5);
    let button = range_button_middle(&rig);
    click_at(&mut rig, button.x, button.y);
    let on_button = rig.frame();
    let position = Point::new(at.0, at.1);
    let moved = captured(&mut rig, mouse::Event::CursorMoved { position });
    assert_eq!(
        moved,
        (true, Vec::new()),
        "the move reaches nothing beneath"
    );
    assert_eq!(rig.app.state().hover, None, "no hover");
    assert!(!rig.app.animating(), "no parameter display fading in");
    let on_dot = rig.frame();
    assert_eq!(changed(&on_button, &on_dot), 0, "nothing beneath reacts");
    for y in [1.0, -1.0] {
        let delta = mouse::ScrollDelta::Lines { x: 0.0, y };
        let wheel = captured(&mut rig, mouse::Event::WheelScrolled { delta });
        assert_eq!(
            wheel,
            (true, Vec::new()),
            "the notch reaches nothing beneath"
        );
    }
    assert!(range_open(&rig));
    assert_eq!(
        changed(&on_button, &rig.frame()),
        0,
        "nothing after the wheel"
    );
    assert!(rig.mock.calls().is_empty(), "{:?}", rig.mock.calls());
    key_press(&mut rig, iced::keyboard::key::Named::Escape);
    assert_eq!(
        rig.app.state().snapshot.band(ids[1]).params.q,
        1.0,
        "Q 1.000"
    );
    rig.move_to(at.0, at.1);
    let hovered = rig.app.state().hover.and_then(|h| h.band);
    assert_eq!(hovered, Some(ids[1]), "after closing the move hovers B2");
    let (p0, p1) = param_box(&rig, &b2);
    let after = rig.frame();
    // Form X: B2's box is drawn on `after`; its 100 px against `on_dot` are
    // `menu_look::the_box_after_closing_covers_100_px_through_the_app`'s.
    let without = frame_without_the_box(&mut rig);
    let drawn = box_drawn(&after, &without, box_rect((p0, p1)));
    assert!(drawn >= 20, "the parameter display shows: {drawn} px");
}

/// The drop-down's keys (traced): from 12 dB, the pointer on the
/// button and no row lit, Down lights "3 dB", Down "6 dB", Enter chooses 6 dB and closes the menu:
/// one undo state.
#[test]
fn range_list_down_down_enter_chooses_6_db() {
    use crate::backend::DisplayRange;
    use iced::keyboard::key::Named;
    let mut rig = Rig::product();
    let at = range_button_middle(&rig);
    click_at(&mut rig, at.x, at.y);
    // Form R's N: the drop-down open before the first key.
    let none = rig.frame();
    let row_lit = |rig: &Rig, img: &[u8], i: u32| row_lit(rig, &none, img, i);
    let img = rig.frame();
    assert!((0..4).all(|i| !row_lit(&rig, &img, i)), "no row lit");
    key_press(&mut rig, Named::ArrowDown);
    let img = rig.frame();
    assert!(row_lit(&rig, &img, 0), "3 dB lit");
    key_press(&mut rig, Named::ArrowDown);
    let img = rig.frame();
    assert!(
        row_lit(&rig, &img, 1) && !row_lit(&rig, &img, 0),
        "6 dB lit"
    );
    key_press(&mut rig, Named::Enter);
    assert!(!range_open(&rig));
    assert_eq!(range_now(&rig), DisplayRange::Db6);
    assert_eq!(undo_depth(&rig), 1);
}

/// The pointer moving onto a row takes the keyboard's highlight over:
/// Down lights "3 dB", a move onto "30 dB" lights that row only, Enter chooses 30 dB.
#[test]
fn the_pointer_onto_a_row_takes_the_highlight_over() {
    use crate::backend::DisplayRange;
    use iced::keyboard::key::Named;
    let mut rig = Rig::product();
    let at = range_button_middle(&rig);
    click_at(&mut rig, at.x, at.y);
    // Form R's N: the drop-down open before the first key (after ArrowDown
    // "3 dB" is lit).
    let none = rig.frame();
    let row_lit = |rig: &Rig, img: &[u8], i: u32| row_lit(rig, &none, img, i);
    key_press(&mut rig, Named::ArrowDown);
    let thirty = range_row_middle(&rig, 3);
    rig.move_to(thirty.x, thirty.y);
    let img = rig.frame();
    assert!(
        row_lit(&rig, &img, 3) && !row_lit(&rig, &img, 0),
        "30 dB lit, 3 dB not"
    );
    key_press(&mut rig, Named::Enter);
    assert_eq!(range_now(&rig), DisplayRange::Db30);
}

// ---- A release while the range is auto-expanded keeps it ----------
// A drag at 12 dB released at y −60 stays at 30 dB, the range
// drop-down then checks 30 dB, and one Undo restores both the gain and 12 dB. The numbers of the
// path are the measured drag's (box OCR): +18.16 dB with the node at y ≈ 142 at 12 dB, +4.54 dB at y ≈ 108
// at 3 dB.

/// The host calls on the display range.
pub(crate) fn range_calls(rig: &Rig) -> Vec<Call> {
    let range = ParamId::DisplayRange;
    let on_range =
        |c: &Call| matches!(c, Call::Begin(p) | Call::Set(p, _) | Call::End(p) if *p == range);
    rig.mock.calls().into_iter().filter(on_range).collect()
}

/// Asserts the display range reached the host once, as `want`, bracketed inside the drag's own
/// gesture on band 1's gain (Begin gain … Begin / Set / End range … End gain).
pub(crate) fn assert_range_sent_inside_the_drag(rig: &Rig, want: crate::backend::DisplayRange) {
    let calls = range_calls(rig);
    assert_eq!(calls.len(), 3, "one Begin / Set / End: {calls:?}");
    assert_eq!(rig.mock.snapshot().display_range, want, "the host's range");
    let band = sauceeq_dsp::band::BandId::new(0).expect("id");
    let gain = ParamId::Band(band, BandParam::Gain);
    let all = rig.mock.calls();
    let at = |c: &Call| all.iter().position(|x| x == c).expect("call");
    let range = ParamId::DisplayRange;
    let (begin, end) = (at(&Call::Begin(range)), at(&Call::End(range)));
    assert!(
        at(&Call::Begin(gain)) < begin && end < at(&Call::End(gain)),
        "inside the drag's gesture: {all:?}"
    );
}

/// The open range drop-down's rows (x 1099–1159, y 68–135 at the reference) after a click on the
/// range button, the pointer left on the button (no row lit), the shell's way.
fn drop_down_rows(rig: &mut Rig) -> Vec<[i32; 3]> {
    let at = range_button_middle(rig);
    click_at(rig, at.x, at.y);
    assert!(range_open(rig), "the drop-down is open");
    let rows: Vec<iced::Rectangle> = range_place(rig).rows().collect();
    let ((x0, y0), last) = (corner(rows[0]), rows[3]);
    let (x1, y1) = (x0 + last.width as u32, (last.y + last.height) as u32);
    let img = rig.frame();
    let px = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y)));
    px.map(|p| rgb(&img, p)).collect()
}

/// The open drop-down of an empty display at `range`.
fn drop_down_rows_at(range: crate::backend::DisplayRange) -> Vec<[i32; 3]> {
    let snapshot = EqSnapshot {
        display_range: range,
        ..EqSnapshot::default()
    };
    drop_down_rows(&mut Rig::product_with(snapshot))
}

/// A drag above the window at 12 dB: Bell 1 kHz 0 dB, the drag-above path to 60 px above the window (+18.16 dB, drawn
/// at 30 dB, the node at y ≈ 142), released there: the gain stays, the chosen range is 30 dB (sent
/// once, inside the drag's gesture), drawn = chosen = 30 dB, the node still at y ≈ 142 and the
/// button reading "30 dB" (nothing jumps), the drop-down's 30 dB checked (its rows as an empty
/// 30 dB display's). One undo state for the whole drag; one Undo → 0 dB and 12 dB, both sent;
/// Redo → +18.16 dB and 30 dB.
#[test]
fn range_12_db_released_above_the_window_keeps_30_db_through_the_app() {
    use crate::app::Message;
    use crate::backend::DisplayRange::{Db12, Db30};
    let (at_30, rows_30) = (range_button_at(Db30), drop_down_rows_at(Db30));
    assert_ne!(rows_30, drop_down_rows_at(Db12), "the check moves");
    let mut rig = rig_dw_pressed_at_by(Rig::product_with, Db12);
    assert_eq!(undo_depth(&rig), 0, "nothing before the drag");
    let gain = dw05_above_the_top(&mut rig);
    assert!((gain - 18.16).abs() < 0.005, "above the window: {gain}");
    assert_eq!(ranges(&rig), (Db12, Db30), "held");
    let at = drawn_centre(&rig);
    let n = node_pixels(&rig.frame(), at);
    assert!(n >= 20, "held: {n} node pixels at {at:?}");
    rig.release();
    assert_eq!(rig.only().gain_db, gain, "the release keeps the gain");
    assert_eq!(
        ranges(&rig),
        (Db30, Db30),
        "(chosen, drawn) after the release"
    );
    assert_range_sent_inside_the_drag(&rig, Db30);
    assert_eq!(brackets(&rig, BandParam::Gain), (1, 1), "one gesture");
    assert_eq!(undo_depth(&rig), 1, "one state for the drag and the range");
    assert!(rig.app.bar_state().can_undo);
    rig.mock.assert_bracketed();
    assert_eq!(rig.mock.snapshot(), rig.app.state().snapshot);
    let released = rig.frame();
    let at = drawn_centre(&rig);
    let n = node_pixels(&released, at);
    assert!(n >= 20, "released: {n} node pixels at {at:?}");
    assert!(
        range_button_pixels(&released, rig.app.regions()) == at_30,
        "the button reads 30 dB"
    );
    let items = crate::menus::range::items(rig.app.state().snapshot.display_range);
    let checked = |i: &crate::widgets::menu::MenuItem| {
        matches!(
            i,
            crate::widgets::menu::MenuItem::Action { checked: true, .. }
        )
    };
    let row = items.iter().position(checked);
    assert_eq!(row, Some(3), "the model checks the 30 dB row");
    assert!(
        drop_down_rows(&mut rig) == rows_30,
        "the drop-down checks 30 dB"
    );
    key_press(&mut rig, iced::keyboard::key::Named::Escape);
    assert!(!range_open(&rig));

    let band = rig.app.state().used_bands()[0];
    let gain_id = ParamId::Band(band, BandParam::Gain);
    let start = rig.mock.calls().len();
    rig.app.update(Message::Undo);
    let sent = rig.mock.calls()[start..].to_vec();
    assert_eq!(rig.only().gain_db, 0.0, "Undo: the start gain");
    assert_eq!(rig.only().freq_hz, 1000.0, "Undo: the start frequency");
    assert_eq!(ranges(&rig), (Db12, Db12), "Undo: the drag's start range");
    let gain_back = Call::Set(gain_id, ParamValue::Float(0.0));
    assert!(sent.contains(&gain_back), "the gain sent back: {sent:?}");
    let range_set = |c: &Call| matches!(c, Call::Set(ParamId::DisplayRange, _));
    assert!(sent.iter().any(range_set), "the range sent back: {sent:?}");
    assert_eq!(rig.mock.snapshot(), rig.app.state().snapshot);
    rig.app.update(Message::Redo);
    let g = rig.only().gain_db;
    assert!((g - 18.16).abs() < 0.005, "Redo: {g}");
    assert_eq!(ranges(&rig), (Db30, Db30), "Redo: the expanded range again");
    assert_eq!(rig.mock.snapshot(), rig.app.state().snapshot);
    rig.mock.assert_bracketed();
}

/// At 3 dB (unmeasured beyond 12 dB): the same drag path gives
/// +4.54 dB drawn at 6 dB; released there the chosen range is 6 dB, sent once inside the drag's
/// gesture, the node still at y ≈ 108, one undo state.
#[test]
fn range_3_db_released_above_the_window_keeps_6_db_through_the_app() {
    use crate::backend::DisplayRange::{Db3, Db6};
    let mut rig = rig_dw_pressed_at_by(Rig::product_with, Db3);
    let gain = dw05_above_the_top(&mut rig);
    assert!((gain - 4.54).abs() < 0.005, "above the window: {gain}");
    assert_eq!(ranges(&rig), (Db3, Db6), "held");
    rig.release();
    assert_eq!(rig.only().gain_db, gain);
    assert_eq!(
        ranges(&rig),
        (Db6, Db6),
        "(chosen, drawn) after the release"
    );
    assert_range_sent_inside_the_drag(&rig, Db6);
    assert_eq!(undo_depth(&rig), 1);
    let at = drawn_centre(&rig);
    let n = node_pixels(&rig.frame(), at);
    assert!(n >= 20, "released: {n} node pixels at {at:?}");
    rig.mock.assert_bracketed();
}

// ---- The box takes the pointer; ⏻, ✕ and 🎧 -----------------------------

use crate::param_display::layout::{Cell, Item};

pub(crate) mod box_helpers;

/// Picks a cell of the box.
pub(crate) type Pick = fn(&Item) -> Option<Cell>;

pub(crate) const SOLO: Pick = |i| match i {
    Item::Solo(c) => Some(*c),
    _ => None,
};
pub(crate) const DELETE: Pick = |i| match i {
    Item::Delete(c) => Some(*c),
    _ => None,
};

/// The cell `pick` finds in `band`'s box, among the items the box's locator lays at the place
/// [`param_box`] gives (`param_display::geometry`).
fn box_cell_span(rig: &Rig, band: &BandParams, pick: Pick) -> Cell {
    let model = box_helpers::box_model(rig, band);
    let placed = crate::param_display::geometry(&model, REFERENCE_SIZE);
    placed.items.iter().find_map(pick).expect("the cell")
}

/// The centre of [`box_cell_span`]'s cell.
pub(crate) fn box_cell(rig: &Rig, band: &BandParams, pick: Pick) -> (f32, f32) {
    let c = box_cell_span(rig, band, pick);
    ((c.x.0 + c.x.1 + 1.0) / 2.0, (c.y.0 + c.y.1 + 1.0) / 2.0)
}

/// The host sets BELL1's gain to 0 dB while the pointer rests in its area at
/// (664, 225); the box follows the node to y 276 and now lies under the pointer (rows 199…256),
/// so it takes the pointer: the shell's next redraw replays no move to the display beneath, the
/// band stays hovered and its box stays at full opacity.
#[test]
fn a_box_moved_under_the_resting_pointer_takes_it() {
    let mut rig = Rig::product();
    let (x, y) = rig.spot(1000.0, 6.0);
    rig.move_to(x, y);
    rig.double_click();
    let id = rig.app.state().used_bands()[0];
    // In BELL1's area, 60 px below its dot.
    rig.move_to(x, y + 60.0);
    let _ = rig.frame();
    let gain = ParamId::Band(id, BandParam::Gain);
    rig.mock.host_set(gain, ParamValue::Float(0.0));
    rig.app.update(crate::app::Message::HostChanged);
    // `Rig::frame` is the shell's redraw pass; it asserts that the pass publishes nothing.
    let _ = rig.frame();
    let hover = rig.app.state().hover.expect("hover");
    assert_eq!(hover.band, Some(id));
    let m = rig.app.param_display().expect("the box");
    assert_eq!((m.band, m.alpha), (id, 1.0));
}

// ---- Revision 1 -------------------------------------------------

/// The shell's redraw pass with no mouse event (`iced_baseview`'s `shell/mod.rs`):
/// `RedrawRequested` through the live interface, every message it publishes handed to
/// `SauceApp::update`; the messages are returned.
pub(crate) fn redraw(rig: &mut Rig) -> Vec<crate::app::Message> {
    let cache = std::mem::take(&mut rig.cache);
    let mut ui = UserInterface::build(rig.app.view(), REFERENCE_SIZE, cache, &mut rig.renderer);
    let mut messages = Vec::new();
    let redraw = [Event::Window(
        window::Event::RedrawRequested(Instant::now()),
    )];
    let r = &mut rig.renderer;
    let _ = ui.update(&redraw, rig.cursor, r, &mut clipboard::Null, &mut messages);
    rig.cache = ui.into_cache();
    for m in &messages {
        rig.app.update(m.clone());
    }
    messages
}

/// The display's move at `(x, y)` with no modifiers, as a published message.
fn display_move((x, y): (f32, f32)) -> crate::app::Message {
    use crate::graph::{geometry, interaction};
    let pos = geometry::Point::new(f64::from(x), f64::from(y));
    let mods = interaction::Modifiers::default();
    let event = interaction::InputEvent::Move { pos, mods, t_ms: 0 };
    crate::app::Message::Interaction {
        event,
        size: REFERENCE_SIZE,
    }
}

/// The hovered band and whether a creation preview shows.
pub(crate) fn hovered(rig: &Rig) -> (Option<sauceeq_dsp::band::BandId>, bool) {
    let hover = rig.app.state().hover;
    let band = hover.and_then(|h| h.band);
    (band, hover.is_some_and(|h| h.preview.is_some()))
}

/// The box's band and α, if one shows.
pub(crate) fn shown(rig: &Rig) -> Option<(sauceeq_dsp::band::BandId, f32)> {
    rig.app.param_display().map(|m| (m.band, m.alpha))
}

/// [`bell1_over_a_dot_rig`] built by `make` (`Rig::with` on the reference, `Rig::product_with` for a pixel
/// test).
pub(crate) fn bell1_over_a_dot_rig_by(
    make: fn(EqSnapshot) -> Rig,
) -> (Rig, [sauceeq_dsp::band::BandId; 2], (f32, f32)) {
    let bell1 = BandParams {
        gain_db: 6.0,
        ..BandParams::default()
    };
    let probe = bell1_rig_by(make);
    let (x, y) = box_cell(&probe, &bell1, DELETE);
    let view = probe.layout();
    let under = BandParams {
        freq_hz: view.freq_of_x(f64::from(x)),
        gain_db: view.db_of_y(f64::from(y)),
        ..BandParams::default()
    };
    let mut snapshot = EqSnapshot::default();
    for (slot, params) in [bell1, under].into_iter().enumerate() {
        let (used, solo) = (true, false);
        snapshot.bands[slot] = BandSlot { used, params, solo };
    }
    let rig = make(snapshot);
    let ids = rig.app.state().used_bands();
    let c = rig.centre(&under);
    let ((x0, top), (r, bottom)) = param_box(&rig, &bell1);
    assert!((x0..=r).contains(&c.0) && (top..=bottom).contains(&c.1));
    (rig, [ids[0], ids[1]], (c.0 as f32 + 0.5, c.1 as f32 + 0.5))
}

/// The pointer rests on BELL1's box at an empty spot; the host lowers
/// BELL1 to 0 dB, which moves the box down from under the pointer (rows 199…256). With no mouse
/// event, the shell's next redraw sends the display one move at the pointer: the display hovers
/// the empty background there (its preview, BELL1 not hovered), and BELL1's box, at its new
/// place, starts its hold. The pass after that publishes nothing.
#[test]
fn a_box_moved_from_under_the_resting_pointer_hands_it_back() {
    let mut rig = bell1_rig_by(Rig::product_with);
    let id = rig.app.state().used_bands()[0];
    let (on, empty) = (dot(&rig), box_empty(&rig));
    rig.move_to(on.0, on.1);
    rig.move_to(empty.0, empty.1);
    let _ = rig.frame();
    assert_eq!(hovered(&rig), (Some(id), false), "on the box");
    let gain = ParamId::Band(id, BandParam::Gain);
    rig.mock.host_set(gain, ParamValue::Float(0.0));
    rig.app.update(crate::app::Message::HostChanged);
    assert_eq!(hovered(&rig), (Some(id), false), "stale until a redraw");
    assert_eq!(redraw(&mut rig), [display_move(empty)]);
    assert_eq!(hovered(&rig), (None, true), "the background at the pointer");
    let m = rig.app.param_display().expect("BELL1's box, held");
    assert_eq!((m.band, m.alpha, m.params.gain_db), (id, 1.0, 0.0));
    assert!(rig.app.animating(), "the hold started");
    let _ = rig.frame();
}

/// A click on BELL1's ✕ deletes it and its box goes; the pointer rests
/// where ✕ was, on the second band's dot. With no mouse event, the shell's next redraw sends the
/// display a move there: that band is hovered and its box shows.
#[test]
fn after_delete_the_dot_beneath_is_hovered() {
    let (mut rig, [bell1, under], at) = bell1_over_a_dot_rig_by(Rig::product_with);
    let on = rig.centre(&rig.app.state().snapshot.band(bell1).params);
    rig.move_to(on.0 as f32, on.1 as f32);
    click_at(&mut rig, at.0, at.1);
    assert_eq!(rig.app.state().used_bands(), [under], "BELL1 deleted");
    assert_eq!(hovered(&rig).0, None, "nothing hovered until a redraw");
    assert_eq!(redraw(&mut rig), [display_move(at)]);
    assert_eq!(hovered(&rig), (Some(under), false), "the dot beneath");
    assert_eq!(shown(&rig), Some((under, 1.0)), "its box");
    assert_ne!(under, bell1);
    let _ = rig.frame();
}
