//! The analyzer and output panels through iced (item 5, review condition
//! 4): real mouse events into `SauceApp::view`'s live widget tree
//! at 1187 × 712, every published message through `SauceApp::update`, frames as
//! `Message::Tick`s. A click on a value opens its panel and a second click closes it; resting on
//! a value or leaving it changes nothing.
//!
//! **Clock.** [`Clock::start`] ticks once at an instant a minute ahead; the bars stamp their
//! clicks `Instant::now()`, earlier, so the machine counts each at the latest tick
//! (`HoverPanels::update`: an earlier event counts at the last instant): a click made after
//! `c.to(n)` lands exactly on frame n. Frame `n` is that tick plus n/60 s, so the fades below
//! are exact: the analyzer panel's α k/11 on the k-th frame after the click (its 10-frame
//! fades), the output panel's k/10 (its 9; `hoverpanel/constants.rs`). Each test finishes
//! well within the minute.

use iced::Rectangle;

use super::*;
use crate::app::Message;
use crate::hoverpanel::Which;
use crate::hoverpanel::constants::PANEL_FILL;
use crate::hoverpanel::layer::{panel_rect, trigger_rect};
use Which::{Analyzer as A, Output as O};

/// The plot, away from both panels.
pub(crate) const PLOT: (f32, f32) = (300.0, 300.0);

/// A point of the product rig, through its layout.
type At = fn(&Rig) -> (f32, f32);

/// The centre of `r`.
fn centre(r: Rectangle) -> (f32, f32) {
    (r.center_x(), r.center_y())
}

/// The analyzer value's trigger centre in `rig`'s regions ([`ANALYZER`] at the reference).
fn analyzer_at(rig: &Rig) -> (f32, f32) {
    centre(trigger_rect(A, rig.app.regions(), REFERENCE_SIZE))
}

/// The output-gain text's hit-rect centre in `rig`'s regions ([`GAIN`] at the reference).
fn gain_at(rig: &Rig) -> (f32, f32) {
    let gain = crate::bar::layout::Content::Readout(crate::bar::layout::Readout::OutputGain);
    bar_point(rig, gain)
}

/// "100%"'s hit-rect centre in `rig`'s regions ([`SCALE`] at the reference).
fn scale_at(rig: &Rig) -> (f32, f32) {
    let scale = crate::bar::layout::Content::Readout(crate::bar::layout::Readout::GainScale);
    bar_point(rig, scale)
}

/// The centre of `w`'s panel rect in `rig`'s regions: a bare fill pixel (the panels are plain
/// rounded rects), over the plot ([`ON_PANEL`] at the reference: the analyzer panel's centre).
/// The output drawer's centre holds the Depth slider since part P4a: there, the centre
/// column at the row between the knob's area and the Depth label, clear of every control.
/// The analyzer drawer's centre holds the Resolution value since part P2b-2: there, the
/// centre column at the row between the Range and the Resolution values.
fn on_panel(rig: &Rig, w: Which) -> (u32, u32) {
    let r = panel_rect(w, rig.app.regions(), REFERENCE_SIZE);
    let (x, mut y) = centre(r);
    if w == A {
        use crate::hoverpanel::{Control::Setting as Value, controls::Setting};
        let range = Value(Setting::Range).area();
        let resolution = Value(Setting::Resolution).area();
        y = r.y + (range.y + range.height + resolution.y) / 2.0;
    }
    if w == O {
        let knob = crate::hoverpanel::Control::OutputKnob.area();
        let label = crate::hoverpanel::output::DEPTH_LABEL_AT.1;
        y = r.y + (knob.y + knob.height + label) / 2.0;
    }
    (x as u32, y as u32)
}

const EPS: f32 = 1e-5;

/// Frames after one base tick (module text).
pub(crate) struct Clock {
    base: Instant,
    pub(crate) now: u32,
}

impl Clock {
    pub(crate) fn start(rig: &mut Rig) -> Self {
        let base = Instant::now() + Duration::from_secs(60);
        rig.app.update(Message::Tick(base));
        Self { base, now: 0 }
    }

    /// Ticks every frame after the current one up to and including `n`.
    pub(crate) fn to(&mut self, rig: &mut Rig, n: u32) {
        while self.now < n {
            self.now += 1;
            let at = self.base + Duration::from_secs(u64::from(self.now)) / 60;
            rig.app.update(Message::Tick(at));
        }
    }
}

pub(crate) fn alpha(rig: &Rig, w: Which) -> Option<f32> {
    rig.app.hover.panels().shown(w)
}

/// `alpha(w)` is `n / d` (`None` for 0).
#[track_caller]
pub(crate) fn assert_alpha(rig: &Rig, w: Which, n: u8, d: u8) {
    let got = alpha(rig, w);
    let want = (n > 0).then(|| f32::from(n) / f32::from(d));
    let ok = match (got, want) {
        (Some(a), Some(b)) => (a - b).abs() < EPS,
        (a, b) => a == b,
    };
    assert!(ok, "{w:?}: α {got:?}, want {n}/{d}");
}

pub(crate) fn to(rig: &mut Rig, (x, y): (f32, f32)) {
    rig.move_to(x, y);
}

pub(crate) fn click(rig: &mut Rig, at: (f32, f32)) {
    to(rig, at);
    rig.press();
    rig.release();
}

/// The panel's fill at α 1 as 8-bit RGB.
fn fill_rgb() -> [i32; 3] {
    [PANEL_FILL.r, PANEL_FILL.g, PANEL_FILL.b].map(|c| (c * 255.0).round() as i32)
}

/// Pixels of `rect` (a panel's rect, found through the layout the frames were rendered on)
/// that differ between `a` and `b`.
fn changed_in_panel(a: &[u8], b: &[u8], rect: Rectangle) -> usize {
    let (x0, y0) = (rect.x.max(0.0) as u32, rect.y.max(0.0) as u32);
    let x1 = ((rect.x + rect.width).ceil() as u32).min(W) - 1;
    let y1 = ((rect.y + rect.height).ceil() as u32).min(H) - 1;
    changed_in_box(a, b, x0..=x1, y0..=y1)
}

/// `frames` frames tick with the pointer where it is: at every one neither panel is drawn, the
/// panels' machine asks for no frame, and the app's own `animating()` stays `app_was`.
pub(crate) fn nothing_opens(rig: &mut Rig, c: &mut Clock, frames: u32, app_was: bool, what: &str) {
    for _ in 0..frames {
        c.to(rig, c.now + 1);
        let f = c.now;
        let shown = (alpha(rig, A), alpha(rig, O));
        assert_eq!(shown, (None, None), "{what} f{f}: nothing drawn");
        assert!(!rig.app.hover.animating(), "{what} f{f}: no frame asked");
        assert_eq!(
            rig.app.animating(),
            app_was,
            "{what} f{f}: the app's frames"
        );
    }
}

/// A click on `value` at frame 10 opens `w`: nothing drawn on the click's frame, α k / `d` on
/// the k-th frame after it, 1 from frame 10 + `d` on; then at rest, drawn in its rect.
/// Returns the frame before the click.
fn click_opens(rig: &mut Rig, c: &mut Clock, w: Which, value: (f32, f32), d: u8) -> Vec<u8> {
    let before = rig.frame();
    c.to(rig, 10);
    click(rig, value);
    assert!(
        rig.app.hover.panels().sticky(w),
        "{w:?} opened by the click"
    );
    assert_alpha(rig, w, 0, d);
    for k in 1..=d {
        c.to(rig, 10 + u32::from(k));
        assert_alpha(rig, w, k, d);
    }
    assert!(
        !rig.app.hover.animating() && !rig.app.animating(),
        "open: at rest"
    );
    let rect = panel_rect(w, rig.app.regions(), REFERENCE_SIZE);
    let drawn = changed_in_panel(&rig.frame(), &before, rect);
    assert!(
        drawn >= 20,
        "{w:?} drawn in its rect {rect:?}: {drawn} pixels"
    );
    before
}

/// A click opens the panel at its fade (`click_opens`); the pointer on
/// the plot, then out of the window, 120 frames in each place: α stays 1, nothing animates.
fn a_click_opens_and_leaving_closes_nothing(w: Which, value: At, d: u8) {
    let mut rig = Rig::product();
    let mut c = Clock::start(&mut rig);
    let value = value(&rig);
    click_opens(&mut rig, &mut c, w, value, d);
    for place in ["plot", "left"] {
        if place == "plot" {
            to(&mut rig, PLOT);
        } else {
            rig.send(mouse::Event::CursorLeft);
        }
        for _ in 0..120 {
            c.to(&mut rig, c.now + 1);
            let f = c.now;
            assert_eq!(alpha(&rig, w), Some(1.0), "{place} f{f}: stays open");
            assert!(!rig.app.hover.animating(), "{place} f{f}: at rest");
            assert!(!rig.app.animating(), "{place} f{f}: no frame asked");
        }
    }
}

// Look (no row; `click_opens`' look lines): at rest after the fade each panel is drawn
// in the panel's fill at α 1 at one sample point over the plot, which the frame before the click
// does not show. The drawers' part f2 retires it.
#[test]
fn hover_panels_rest_in_panel_fill_at_900_612_through_the_app() {
    for (w, value, d) in [(A, analyzer_at as At, 11), (O, gain_at, 10)] {
        let mut rig = Rig::product();
        let mut c = Clock::start(&mut rig);
        let value = value(&rig);
        let before = click_opens(&mut rig, &mut c, w, value, d);
        let p = on_panel(&rig, w);
        assert_eq!(rgb(&rig.frame(), p), fill_rgb(), "drawn at α 1");
        assert_ne!(rgb(&before, p), fill_rgb());
    }
}

#[test]
fn analyzer_a_click_opens_and_leaving_closes_nothing() {
    a_click_opens_and_leaving_closes_nothing(A, analyzer_at, 11);
}

#[test]
fn output_a_click_opens_and_leaving_closes_nothing() {
    a_click_opens_and_leaving_closes_nothing(O, gain_at, 10);
}

/// Open by a click on `first`, a second click on `second` at frame 40:
/// α (d − k) / d on the k-th frame after it, nothing drawn from frame 40 + d, the panel's rect
/// back to the frame with no panel; the pointer resting on the value 120 more frames reopens
/// nothing.
fn a_second_click_closes_and_resting_reopens_nothing(w: Which, (first, second): (At, At), d: u8) {
    let mut rig = Rig::product();
    let mut c = Clock::start(&mut rig);
    let (first, second) = (first(&rig), second(&rig));
    let before = click_opens(&mut rig, &mut c, w, first, d);
    c.to(&mut rig, 40);
    click(&mut rig, second);
    assert!(
        !rig.app.hover.panels().sticky(w),
        "{w:?} closed by the click"
    );
    assert_alpha(&rig, w, d, d);
    for k in 1..=d {
        c.to(&mut rig, 40 + u32::from(k));
        assert_alpha(&rig, w, d - k, d);
    }
    let rect = panel_rect(w, rig.app.regions(), REFERENCE_SIZE);
    let left = changed_in_panel(&rig.frame(), &before, rect);
    assert_eq!(left, 0, "{w:?} gone: its rect {rect:?} as before");
    let app_was = rig.app.animating();
    assert!(!app_was, "closed: at rest");
    nothing_opens(&mut rig, &mut c, 120, app_was, "resting on the value");
}

#[test]
fn analyzer_a_second_click_closes_and_resting_reopens_nothing() {
    a_second_click_closes_and_resting_reopens_nothing(A, (analyzer_at, analyzer_at), 11);
}

// The output value closes from "100%" as from the gain text (one trigger rect).
#[test]
fn output_a_second_click_closes_and_resting_reopens_nothing() {
    a_second_click_closes_and_resting_reopens_nothing(O, (gain_at, scale_at), 10);
}
