//! The fade clock through the product (`SauceApp::update` with the display's real events and
//! `Message::Tick` frames on one `t0`): the values the app hands `graph::view_held`
//! (`SauceApp::view`: `fades.fades()`, `fades.fills(hover_now)`) follow `graph::fades`' times,
//! and the fade scenes' pixels show them (light and dark).

use std::time::{Duration, Instant};

use iced::mouse;
use sauceeq_dsp::band::BandId;

use super::fades::{self, Fills, HoverFill};
use crate::app::{Message, SauceApp};
use crate::regions::Regions;
use crate::smoke_tests::{Rig, bell1_rig_by, param_box};

/// Runs every fill fade on `app` out to its end: frames at `t0` and `t0` + 2.5 s (a deselect's
/// summed fill, a hover fill's arrival and its leave all end by then). For tests that read a
/// fill after a move, a click or a creation as it stands once the fades have run.
pub(crate) fn run_out(app: &mut SauceApp) {
    let t0 = Instant::now();
    let end = Duration::from_millis(fades::SUM_DELAY_MS + fades::SUM_FADE_MS);
    for now in [t0, t0 + end] {
        app.update(Message::Tick(now));
    }
}

/// `BELL1` on the product's layout, nothing selected.
fn bell1() -> Rig {
    bell1_rig_by(|s| Rig::with_regions(s, &Regions::PRODUCT))
}

/// The window point of `hz`, `db` on the rig's layout (a pixel centre).
fn spot(rig: &Rig, hz: f64, db: f64) -> (f32, f32) {
    let l = rig.layout();
    (l.x_of_freq(hz) as f32 + 0.5, l.y_of_db(db) as f32 + 0.5)
}

/// The background well below `BELL1`'s curve, more than 100 px from its dot: no hover there.
fn background(rig: &Rig) -> (f32, f32) {
    spot(rig, 60.0, -20.0)
}

/// What the app's view draws now: the dots' fades and the fills' (`SauceApp::view`).
fn drawn(rig: &Rig) -> (super::draw::nodes::Fades, Fills) {
    let hover_now = fades::hover_now(rig.app.state());
    (rig.app.fades.fades(), rig.app.fades.fills(hover_now))
}

fn near(got: f32, want: f32) -> bool {
    (got - want).abs() < 1e-4
}

/// `BELL1` selected by a click on its dot, then the pointer on the background.
fn selected_then_away() -> Rig {
    let mut rig = bell1();
    let dot = spot(&rig, 1000.0, 6.0);
    rig.move_to(dot.0, dot.1);
    rig.press();
    rig.release();
    assert_eq!(rig.app.state().selection.len(), 1, "the click selects");
    let away = background(&rig);
    rig.move_to(away.0, away.1);
    assert_eq!(fades::hover_now(rig.app.state()), None, "no hover there");
    run_out(&mut rig.app);
    assert!(!rig.app.fades.animating(), "at rest before the click");
    rig
}

/// The background click deselects on its release (nothing while held); from the first frame
/// after it the mark and the selected fill hold until 74 ms, are at 0.5 at 189 ms and gone at
/// 304 ms (the dot's rest form), and the summed fill is 0 at 300 ms, 0.5 at 1400 ms, full at
/// 2500 ms, where every fade is done and the app asks for no frame.
#[test]
fn a_background_click_deselects_through_the_sequence() {
    let mut rig = selected_then_away();
    rig.press();
    assert_eq!(rig.app.state().selection.len(), 1, "held: still selected");
    assert_eq!(drawn(&rig).0, Default::default(), "held: nothing changes");
    rig.release();
    assert!(
        rig.app.state().selection.is_empty(),
        "the release deselects"
    );
    assert!(rig.app.animating(), "the release starts the frames");
    let t0 = Instant::now();
    let tick = |rig: &mut Rig, ms: u64| {
        rig.app
            .update(Message::Tick(t0 + Duration::from_millis(ms)));
        drawn(rig)
    };
    let marks = [(0, 1.0), (74, 1.0), (189, 0.5), (300, 4.0 / 230.0)];
    for (ms, mark) in marks {
        let (f, fills) = tick(&mut rig, ms);
        assert_eq!(f.leaving, 1, "{ms} ms: band 1's mark leaving");
        assert!(near(f.mark, mark), "{ms} ms: mark {} want {mark}", f.mark);
        assert_eq!(fills.sum, 0.0, "{ms} ms: the summed fill not in yet");
    }
    let (f, _) = tick(&mut rig, 304);
    assert!(!f.leaving(0), "304 ms: the rest form");
    let (_, fills) = tick(&mut rig, 1400);
    assert!(near(fills.sum, 0.5), "1400 ms: sum {}", fills.sum);
    let (f, fills) = tick(&mut rig, 2500);
    assert_eq!(
        (f, fills.sum),
        (Default::default(), 1.0),
        "2500 ms: at rest"
    );
    assert!(!rig.app.animating(), "every fade done: no frame ticks");
}

/// A right press off any band deselects on the press, at once: no mark leaving, the summed
/// fill full, no frames for the fades.
#[test]
fn a_right_press_off_a_band_leaves_no_fade() {
    let mut rig = selected_then_away();
    rig.send(mouse::Event::ButtonPressed(mouse::Button::Right));
    assert!(
        rig.app.state().selection.is_empty(),
        "the right press deselects"
    );
    let (f, fills) = drawn(&rig);
    assert_eq!((f, fills.sum), (Default::default(), 1.0));
    assert!(!rig.app.fades.animating(), "no fade runs");
}

/// The pointer reaching `BELL1`'s dot brings its hover fill in (0.5 at 250 ms, full at 450 ms).
/// On the band's box the state still names the band hovered (the box's `Over`), so the fill
/// stays full with the pointer resting there; off the box it is held until 2109 ms after the
/// leave, 0.5 at 2305 ms, gone at 2500 ms.
#[test]
fn the_hover_fill_arrives_holds_on_its_box_and_leaves() {
    let mut rig = bell1();
    let dot = spot(&rig, 1000.0, 6.0);
    rig.move_to(dot.0, dot.1);
    let hover = |rig: &Rig| match drawn(rig).1.hover {
        HoverFill::Shown(h) => h,
        HoverFill::AtOnce => panic!("the app's fills are the clock's"),
    };
    assert_eq!(hover(&rig), None, "0 until 50 ms after the first frame");
    let t0 = Instant::now();
    let at = |ms: u64| Message::Tick(t0 + Duration::from_millis(ms));
    for (ms, want) in [(0, None), (50, None), (250, Some(0.5)), (450, Some(1.0))] {
        rig.app.update(at(ms));
        let got = hover(&rig).map(|(b, a)| {
            assert_eq!(b, 0);
            a
        });
        assert_eq!(
            got.map(|a| (a * 1e4).round()),
            want.map(|a| (a * 1e4_f32).round())
        );
    }
    // The pointer onto its box.
    let ((x0, top), (right, bottom)) = param_box(&rig, &rig.only());
    let on_box = ((x0 + right) as f32 / 2.0, (top + bottom) as f32 / 2.0 + 0.5);
    rig.move_to(on_box.0, on_box.1);
    let band = rig.app.state().hover.and_then(|h| h.band);
    assert_eq!(band, BandId::new(0), "on its box the band stays hovered");
    rig.app.update(at(500));
    rig.app.update(at(3500));
    assert_eq!(hover(&rig), Some((0, 1.0)), "resting on the box: full");
    assert!(!rig.app.fades.animating());
    // Off the box and the dot.
    let away = background(&rig);
    rig.move_to(away.0, away.1);
    let t1 = 4000;
    for (ms, want) in [
        (0, Some(1.0)),
        (2109, Some(1.0)),
        (2305, Some(0.5)),
        (2500, None),
    ] {
        rig.app.update(at(t1 + ms));
        let got = hover(&rig).map(|(_, a)| (a * 1e4).round());
        assert_eq!(
            got,
            want.map(|a: f32| (a * 1e4).round()),
            "{ms} ms after the leave"
        );
    }
    assert!(!rig.app.fades.animating(), "gone: no frames");
}

/// The pointer leaving the window with `BELL1` selected: idle 0 at 2049 ms, 0.5 at 2800 ms, 1
/// at 3550 ms (no frames after), back to 0 on the first move inside.
#[test]
fn the_selected_dot_goes_idle_with_the_pointer_away() {
    let mut rig = selected_then_away();
    rig.send(mouse::Event::CursorLeft);
    assert!(rig.app.animating(), "the wait ticks");
    let t0 = Instant::now();
    for (ms, want) in [(0, 0.0), (2049, 0.0), (2800, 0.5), (3550, 1.0)] {
        rig.app
            .update(Message::Tick(t0 + Duration::from_millis(ms)));
        let idle = drawn(&rig).0.idle;
        assert!(near(idle, want), "{ms} ms: idle {idle} want {want}");
    }
    assert!(!rig.app.animating(), "the idle form: at rest");
    let away = background(&rig);
    rig.move_to(away.0, away.1);
    assert_eq!(drawn(&rig).0.idle, 0.0, "one move inside: at once");
}

/// The FREQ knob's centre of the block the rig shows (its layout's place).
fn freq_knob(rig: &Rig) -> (f32, f32) {
    let m = crate::panel::Model::of(rig.app.state()).expect("a block");
    let size = crate::scenes::REFERENCE_SIZE;
    let o = crate::panel::widget::origin(&m, size, rig.app.regions()).expect("fits");
    let c = crate::panel::KnobId::Freq.centre_on(o, rig.app.regions());
    (c.x, c.y)
}

/// The selected dot's idle value at frames `t0` + each `ms`, against `want`.
fn idle_at(rig: &mut Rig, t0: Instant, steps: &[(u64, f32)]) {
    for &(ms, want) in steps {
        rig.app
            .update(Message::Tick(t0 + Duration::from_millis(ms)));
        let idle = drawn(rig).0.idle;
        assert!(near(idle, want), "{ms} ms: idle {idle} want {want}");
    }
}

/// The band controls count as on the display: a knob turn there (the display's leave as the
/// pointer went onto the block) held 3 s keeps the selected form, and so does resting there
/// after it.
#[test]
fn a_knob_turn_on_the_band_controls_keeps_the_selected_form() {
    let mut rig = selected_then_away();
    let (x, y) = freq_knob(&rig);
    rig.move_to(x, y);
    rig.press();
    let t0 = Instant::now();
    for (i, ms) in [0, 1000, 2050, 3000].into_iter().enumerate() {
        rig.move_to(x, y - 4.0 * i as f32);
        idle_at(&mut rig, t0, &[(ms, 0.0)]);
    }
    rig.release();
    idle_at(&mut rig, t0, &[(6000, 0.0)]);
    assert!(!rig.app.fades.animating(), "on the display: no wait");
}

/// From the band controls onto the top bar (away): idle 0 at 2049 ms after the first frame,
/// 0.5 at 2800 ms.
#[test]
fn from_the_band_controls_onto_the_top_bar_goes_idle() {
    let mut rig = selected_then_away();
    let (x, y) = freq_knob(&rig);
    rig.move_to(x, y);
    assert!(!rig.app.fades.animating(), "on the block: no wait");
    let seen = rig.send_seen(mouse::Event::CursorMoved {
        position: iced::Point::new(600.0, 10.0),
    });
    assert!(
        seen.contains(&Message::PointerZone(fades::Zone::Away)),
        "the top bar is away: {seen:?}"
    );
    assert!(rig.app.fades.animating(), "the wait ticks");
    idle_at(
        &mut rig,
        Instant::now(),
        &[(0, 0.0), (2049, 0.0), (2800, 0.5)],
    );
}

/// A dot drag released outside the window starts the wait from the release (none while held):
/// idle 0 at 2049 ms after the release's first frame, 0.5 at 2800 ms.
#[test]
fn a_dot_drag_released_outside_the_window_goes_idle() {
    let mut rig = selected_then_away();
    let dot = spot(&rig, 1000.0, 6.0);
    rig.move_to(dot.0, dot.1);
    rig.press();
    rig.move_to(dot.0, -30.0);
    rig.send(mouse::Event::CursorLeft);
    let t0 = Instant::now();
    idle_at(&mut rig, t0, &[(0, 0.0), (3000, 0.0)]);
    assert!(!rig.app.fades.animating(), "held: no wait");
    rig.release();
    assert_eq!(rig.app.state().selection.len(), 1, "still selected");
    assert!(rig.app.fades.animating(), "the release starts the wait");
    idle_at(
        &mut rig,
        Instant::now(),
        &[(0, 0.0), (2049, 0.0), (2800, 0.5)],
    );
}

/// A single click on the background with nothing selected adds a band, unselected, under the
/// pointer: while the pointer stays, no hover fill is drawn and the summed fill is, full (its
/// curve, box and readout with it); nothing ticks. The first move on the band (1 px, inside its
/// hover disc) brings its hover fill in as any hover does: 0 until 50 ms after the first frame,
/// 0.5 at 250 ms, full at 450 ms.
#[test]
fn a_single_click_creation_keeps_the_summed_fill_until_the_pointer_moves() {
    let mut rig = bell1();
    run_out(&mut rig.app);
    let p = background(&rig);
    rig.move_to(p.0, p.1);
    rig.press();
    rig.release();
    let used = rig.app.state().used_bands();
    assert_eq!(used.len(), 2, "the click created a band");
    assert!(rig.app.state().selection.is_empty(), "unselected");
    let new = used[1].index();
    assert_eq!(fades::hover_now(rig.app.state()), Some(new), "under it");
    let want = Fills {
        hover: HoverFill::Shown(None),
        sum: 1.0,
    };
    assert_eq!(drawn(&rig).1, want, "the summed fill, no hover fill");
    assert!(!rig.app.fades.animating(), "nothing ticks");
    run_out(&mut rig.app);
    assert_eq!(drawn(&rig).1, want, "still, with frames run");
    rig.move_to(p.0 + 1.0, p.1);
    assert_eq!(fades::hover_now(rig.app.state()), Some(new), "still on it");
    assert!(rig.app.fades.animating(), "the move starts the arrival");
    let t0 = Instant::now();
    for (ms, want) in [(0, 0.0), (50, 0.0), (250, 0.5), (450, 1.0)] {
        rig.app
            .update(Message::Tick(t0 + Duration::from_millis(ms)));
        let got = match drawn(&rig).1.hover {
            HoverFill::Shown(h) => h.map_or(0.0, |(b, a)| {
                assert_eq!(b, new);
                a
            }),
            HoverFill::AtOnce => panic!("the clock names it"),
        };
        assert!(near(got, want), "{ms} ms: {got} want {want}");
    }
}

/// A curve drag on the empty display creates a band, selected, under the pointer at the drag's
/// threshold: its hover fill is drawn at once at full strength in that update, no frames.
#[test]
fn a_curve_drag_creation_shows_its_hover_fill_at_once() {
    let mut rig = Rig::product();
    let (x, y) = spot(&rig, 1000.0, 0.0);
    rig.move_to(x, y);
    rig.press();
    assert!(
        rig.app.state().used_bands().is_empty(),
        "the press creates nothing"
    );
    rig.move_to(x, y - 6.0);
    let used = rig.app.state().used_bands();
    assert_eq!(used.len(), 1, "the threshold's move created the band");
    assert_eq!(rig.app.state().selection.bands(), &[used[0]], "selected");
    let new = used[0].index();
    assert_eq!(drawn(&rig).1.hover, HoverFill::Shown(Some((new, 1.0))));
    assert!(!rig.app.fades.animating(), "no arrival runs");
}

/// A double-click on the background with nothing selected creates a band and selects it: its
/// hover fill is drawn at once at full strength after the second press (held there while the
/// state names no hover, as after any hover), no arrival.
#[test]
fn a_double_click_creation_shows_its_hover_fill_at_once() {
    let mut rig = bell1();
    run_out(&mut rig.app);
    let p = background(&rig);
    rig.move_to(p.0, p.1);
    rig.double_click();
    let used = rig.app.state().used_bands();
    assert_eq!(used.len(), 2, "the double-click created one band");
    assert_eq!(rig.app.state().selection.bands(), &[used[1]], "selected");
    let new = used[1].index();
    assert_eq!(drawn(&rig).1.hover, HoverFill::Shown(Some((new, 1.0))));
}

/// The window's height (the rig's size).
fn window_height() -> f32 {
    crate::scenes::REFERENCE_SIZE.height
}

/// The middle of the product's top bar, in window coordinates.
fn top_bar_y() -> f32 {
    match Regions::PRODUCT.bar.capture {
        crate::bar::layout::Capture::TopStrip { rows } => rows / 2.0,
        crate::bar::layout::Capture::BottomStrip { .. } => panic!("the product's bar is on top"),
    }
}

/// A knob turn that runs past the window's bottom edge (then the pointer leaves the window), or
/// up over the top bar, is held: idle 0 through 3 s of frames; its release there starts the wait
/// from the release (0 at 2049 ms, 0.5 at 2800 ms).
#[test]
fn a_knob_turn_past_the_window_keeps_the_selected_form_until_its_release() {
    for over_the_bar in [false, true] {
        let mut rig = selected_then_away();
        let (x, y) = freq_knob(&rig);
        rig.move_to(x, y);
        rig.press();
        if over_the_bar {
            rig.move_to(x, top_bar_y());
        } else {
            rig.move_to(x, window_height() + 30.0);
            rig.send(mouse::Event::CursorLeft);
        }
        let t0 = Instant::now();
        idle_at(&mut rig, t0, &[(0, 0.0), (2050, 0.0), (3000, 0.0)]);
        assert!(!rig.app.fades.animating(), "held: no wait ({over_the_bar})");
        rig.release();
        assert!(rig.app.fades.animating(), "the release starts the wait");
        let t1 = Instant::now();
        idle_at(&mut rig, t1, &[(0, 0.0), (2049, 0.0), (2800, 0.5)]);
    }
}

/// The right-click menu open counts as on the display: the pointer out of the window and back
/// over the plot, or onto the top bar, starts no wait (idle 0 through 4 s of frames). Closed
/// (Escape) with the pointer on the top bar, the wait starts from the close (0.5 at 2800 ms).
#[test]
fn an_open_context_menu_counts_as_on_the_display() {
    let mut rig = bell1();
    run_out(&mut rig.app);
    let dot = spot(&rig, 1000.0, 6.0);
    rig.move_to(dot.0, dot.1);
    rig.send(mouse::Event::ButtonPressed(mouse::Button::Right));
    rig.send(mouse::Event::ButtonReleased(mouse::Button::Right));
    assert_eq!(
        rig.app.state().selection.len(),
        1,
        "the right press selects"
    );
    assert!(rig.app.display_covered(), "its menu is open");
    rig.send(mouse::Event::CursorLeft);
    let away = background(&rig);
    rig.move_to(away.0, away.1);
    let t0 = Instant::now();
    idle_at(&mut rig, t0, &[(0, 0.0), (2800, 0.0)]);
    rig.move_to(away.0, top_bar_y());
    idle_at(&mut rig, t0, &[(4000, 0.0)]);
    assert!(!rig.app.fades.animating(), "under the menu: no wait");
    assert!(rig.app.display_covered(), "still open");
    crate::smoke_tests::key_press(&mut rig, iced::keyboard::key::Named::Escape);
    assert!(!rig.app.display_covered(), "Escape closed it");
    assert!(
        rig.app.fades.animating(),
        "closed over the top bar: the wait"
    );
    idle_at(
        &mut rig,
        Instant::now(),
        &[(0, 0.0), (2049, 0.0), (2800, 0.5)],
    );
}

/// Ctrl+A, a selection with no pointer event: the pointer on the display as last seen (it went
/// onto the top bar and came back with nothing selected) — no wait in 3 s of frames; the pointer
/// out of the window as last seen — the wait starts from the selection (0.5 at 2800 ms).
#[test]
fn a_selection_by_key_takes_the_pointer_zone_last_seen() {
    use iced::keyboard::{self, Key, Modifiers, key};
    let select_all = |rig: &mut Rig| {
        let k = Key::Character("a".into());
        rig.send_event(iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: k.clone(),
            modified_key: k,
            physical_key: key::Physical::Code(key::Code::KeyA),
            location: keyboard::Location::Standard,
            modifiers: Modifiers::COMMAND,
            text: None,
            repeat: false,
        }));
    };
    let mut rig = bell1();
    let p = background(&rig);
    rig.move_to(p.0, p.1);
    rig.move_to(p.0, top_bar_y());
    rig.move_to(p.0, p.1);
    run_out(&mut rig.app);
    select_all(&mut rig);
    assert_eq!(rig.app.state().selection.len(), 1, "Ctrl+A selects");
    idle_at(&mut rig, Instant::now(), &[(0, 0.0), (3000, 0.0)]);
    assert!(!rig.app.fades.animating(), "on the display: no wait");
    let mut rig = bell1();
    rig.move_to(p.0, p.1);
    rig.send(mouse::Event::CursorLeft);
    run_out(&mut rig.app);
    select_all(&mut rig);
    assert_eq!(rig.app.state().selection.len(), 1, "Ctrl+A selects");
    assert!(rig.app.fades.animating(), "away: the wait");
    idle_at(
        &mut rig,
        Instant::now(),
        &[(0, 0.0), (2049, 0.0), (2800, 0.5)],
    );
}

/// A right press off any band during the band controls' hold (300 ms) or their fade-out
/// (615 ms, at 0.5) takes the block at once: value 0, no block, no frames for it.
#[test]
fn a_right_press_during_the_hold_or_the_fade_takes_the_block() {
    for (ms, k) in [(300, 1.0), (615, 0.5)] {
        let mut rig = selected_then_away();
        rig.press();
        rig.release();
        assert!(rig.app.state().selection.is_empty(), "the click deselects");
        let t0 = Instant::now();
        for now in [t0, t0 + Duration::from_millis(ms)] {
            rig.app.update(Message::Tick(now));
        }
        let got = rig.app.panel_fade();
        assert!(near(got, k), "{ms} ms: {got} want {k}");
        rig.send(mouse::Event::ButtonPressed(mouse::Button::Right));
        assert!(rig.app.state().selection.is_empty(), "off any band");
        assert_eq!(rig.app.panel_fade(), 0.0, "{ms} ms: gone at once");
        assert!(!rig.app.block_fade.animating(), "{ms} ms: no frames");
        assert!(
            rig.app.block_fade.model(rig.app.state()).is_none(),
            "no block"
        );
    }
}

// ---- pixels ---------------------------------------------------------------

#[cfg(feature = "render")]
mod pixels {
    use crate::graph::draw::nodes::centre;
    use crate::graph::layout::Layout;
    use crate::scenes::{self, Fade, Scene, render};
    use crate::theme::Mode;

    /// The fade scene `id` with its fade at `ms` instead of its own time.
    fn scene_at(id: &str, ms: u64) -> Scene {
        let mut scene = (scenes::fade_scenes().into_iter())
            .find(|s| s.id == id)
            .expect("a fade scene");
        scene.state.fade = scene.state.fade.map(|f| match f {
            Fade::Click { at, .. } => Fade::Click { at, ms },
            Fade::Frames { .. } => Fade::Frames { ms },
            Fade::Leave { .. } => Fade::Leave { ms },
        });
        scene
    }

    fn shot(id: &str, ms: u64, mode: Mode) -> render::Rendered {
        let scene = scene_at(id, ms);
        render::render_in(&scene, render::Backend::TinySkia, mode).expect("render")
    }

    /// `BELL1`'s dot centre on the fade scenes' window (pixel indices).
    fn dot() -> (i64, i64) {
        let scene = scene_at("fade-deselect-mid", 0);
        let app = scene.app();
        let state = app.state();
        let layout = Layout::new(scene.size, scene.regions, state.drawn_range(), state.view);
        let band = state.snapshot.bands[0].params;
        let c = centre(&band, &layout);
        (c.x.floor() as i64, c.y.floor() as i64)
    }

    fn rgb(r: &render::Rendered, (x, y): (i64, i64)) -> [i32; 3] {
        let i = ((y as u32 * r.width + x as u32) * 4) as usize;
        [0, 1, 2].map(|c| i32::from(r.rgba[i + c]))
    }

    /// `got` = `under` + `k` × (`top` − `under`) on every channel, ± 2 levels.
    fn half_way(got: [i32; 3], top: [i32; 3], under: [i32; 3], k: f64) -> bool {
        (0..3).all(|c| {
            let want = f64::from(under[c]) + k * f64::from(top[c] - under[c]);
            (f64::from(got[c]) - want).abs() <= 2.0
        })
    }

    /// `fade-deselect-mid` at 189 ms against the same click at 0 ms (mark and selected fill
    /// full) and at 304 ms (both gone, the summed fill not in yet): outside the dot (more than
    /// 12 px from its centre) every pixel the two differ on — the selected fill, the curves over
    /// it — is half way between them (± 2; one multiplier at 0.5), every other pixel unchanged;
    /// in the mark's knockout, 8 px either side of the centre, the pixel is neither the full
    /// mark's nor the rest form's. The mark's parts at a given strength are the dots' look
    /// (`dots_product_tests`, per part, which do not lie between the two ends where they
    /// overlap); its strength at 189 ms, 0.5, is the clock's
    /// (`a_background_click_deselects_through_the_sequence`).
    #[test]
    fn deselect_mid_shows_the_mark_and_the_fill_at_half() {
        let c = dot();
        for mode in [Mode::Dark, Mode::Light] {
            let full = shot("fade-deselect-mid", 0, mode);
            let rest = shot("fade-deselect-mid", 304, mode);
            let mid = shot("fade-deselect-mid", scenes::FADE_DESELECT_MS, mode);
            let mut fill = 0;
            for y in 0..i64::from(full.height) {
                for x in 0..i64::from(full.width) {
                    if (x - c.0).abs() <= 12 && (y - c.1).abs() <= 12 {
                        continue;
                    }
                    let p = (x, y);
                    let (f, r, m) = (rgb(&full, p), rgb(&rest, p), rgb(&mid, p));
                    fill += usize::from(f != r);
                    assert!(
                        half_way(m, f, r, 0.5),
                        "{mode:?} {p:?}: {m:?}, want half of {f:?} over {r:?}"
                    );
                }
            }
            assert!(fill > 5000, "{mode:?}: the selected fill ({fill} px)");
            for d in [8, -8] {
                let knockout = (c.0 + d, c.1);
                let (f, r, m) = (
                    rgb(&full, knockout),
                    rgb(&rest, knockout),
                    rgb(&mid, knockout),
                );
                assert!(
                    m != f && m != r,
                    "{mode:?} {d}: the mark part-way: {f:?} {m:?} {r:?}"
                );
            }
        }
    }

    /// The same deselect at 1400 ms: the summed-curve fill half way in. 60 px below the dot, in
    /// the summed fill, the pixel is the one at 304 ms (no fill: the band's gone, the summed
    /// fill at 4 / 2200) + half of (the one at 2500 ms, the summed fill full − it), ± 2.
    #[test]
    fn deselect_summed_fill_is_half_in_at_1400_ms() {
        let c = dot();
        let p = (c.0, c.1 + 60);
        for mode in [Mode::Dark, Mode::Light] {
            let none = shot("fade-deselect-mid", 304, mode);
            let full = shot("fade-deselect-mid", 2500, mode);
            let mid = shot("fade-deselect-mid", 1400, mode);
            let (n, f, m) = (rgb(&none, p), rgb(&full, p), rgb(&mid, p));
            assert!(
                (0..3).any(|i| (f[i] - n[i]).abs() >= 8),
                "{mode:?}: a summed-fill pixel"
            );
            assert!(
                half_way(m, f, n, 0.5),
                "{mode:?} {p:?}: {m:?}, want half of {f:?} over {n:?}"
            );
        }
    }

    /// `fade-hover-fill-mid` at 250 ms: in `BELL1`'s fill, 60 px below its dot (clear of the
    /// box), the pixel is the ground (the same window with no band) + half of (the full hover
    /// fill at 450 ms − the ground), ± 2.
    #[test]
    fn hover_fill_mid_is_half_the_full_fill_over_the_ground() {
        let mut empty = scenes::default_empty();
        empty.size = scene_at("fade-hover-fill-mid", 0).size;
        let c = dot();
        let p = (c.0, c.1 + 60);
        for mode in [Mode::Dark, Mode::Light] {
            let ground =
                render::render_in(&empty, render::Backend::TinySkia, mode).expect("render");
            let full = shot("fade-hover-fill-mid", 450, mode);
            let mid = shot("fade-hover-fill-mid", scenes::FADE_HOVER_FILL_MS, mode);
            let (g, f, m) = (rgb(&ground, p), rgb(&full, p), rgb(&mid, p));
            assert!(
                (0..3).any(|i| (f[i] - g[i]).abs() >= 8),
                "{mode:?}: a fill pixel"
            );
            assert!(
                half_way(m, f, g, 0.5),
                "{mode:?} {p:?}: {m:?}, want half of {f:?} over {g:?}"
            );
        }
    }

    /// `fade-idle-mid` at 2800 ms: the selected dot part way to its idle form — its ring neither
    /// the selected form's (at 2049 ms, the wait not over) nor the idle form's (at 3550 ms);
    /// nothing else of the window changes. The parts at 0.5 are the dots' look
    /// (`dots_product_tests`, d3).
    #[test]
    fn idle_mid_is_between_the_selected_and_the_idle_form() {
        let c = dot();
        for mode in [Mode::Dark, Mode::Light] {
            let selected = shot("fade-idle-mid", 2049, mode);
            let idle = shot("fade-idle-mid", 3550, mode);
            let mid = shot("fade-idle-mid", scenes::FADE_IDLE_MS, mode);
            let mut changed = 0;
            for y in 0..i64::from(mid.height) {
                for x in 0..i64::from(mid.width) {
                    let p = (x, y);
                    let near_dot = (x - c.0).abs() <= 12 && (y - c.1).abs() <= 12;
                    let (s, i, m) = (rgb(&selected, p), rgb(&idle, p), rgb(&mid, p));
                    if near_dot {
                        changed += usize::from(s != i);
                    } else {
                        assert!(s == i && m == s, "{mode:?} {p:?}: away from the dot");
                    }
                }
            }
            assert!(changed > 20, "{mode:?}: the dot changes ({changed} px)");
            let ring = (c.0 + 9, c.1);
            let (s, i, m) = (rgb(&selected, ring), rgb(&idle, ring), rgb(&mid, ring));
            assert!(
                m != s && m != i,
                "{mode:?}: the ring part-way: {s:?} {m:?} {i:?}"
            );
        }
    }
}

/// The ghost's shape mark through the app (`SauceApp::view` hands `graph::view_held` the band
/// whose box is drawn, at any strength above 0): B1 (a Bell at 1 kHz, +6 dB) hovered on its dot,
/// its box above the node; the pointer then 40 columns right of the node and 6 px above the summed
/// curve — inside the curve's ghost reach (`COMPOSITE_HIT_PX`), beyond B1's own-curve reach
/// (`CURVE_HIT_PX`) and outside its area, so no band is hovered — where a ghost shows on the
/// curve's row, below the box's middle row. While the left box
/// holds (α 1) and while it fades (α ½) the mark's block is drawn below the ghost — the ghost's
/// centre as drawn + (9, +7), 28 × 18, its shape mark in `ink_2` at + (13, +10), 20 × 12 — and
/// nothing of the mark's ink at + (13, −22); once the box is gone, the mark is above
/// (+ (9, −25)), none of its ink below. The times are the box's hold and fade
/// (`param_display::constants`), from the first frame after the leave.
#[test]
fn ghost_mark_below_while_the_left_box_holds_and_fades_through_the_app() {
    use crate::graph::draw::preview::{Look, ghost_centre};
    use crate::param_display::constants::{FADE_OUT_MS, HOLD_MS};
    use crate::smoke_tests::{rgb, shown};
    let mut rig = bell1();
    run_out(&mut rig.app);
    let b1 = rig.only();
    let id = BandId::new(0).expect("B1");
    let dot = spot(&rig, 1000.0, 6.0);
    rig.move_to(dot.0, dot.1);
    assert_eq!(shown(&rig), Some((id, 1.0)), "B1's box on its dot");
    let ((_, top), (_, bottom)) = param_box(&rig, &b1);
    let l = rig.layout();
    let x = l.x_of_freq(1000.0).round() + 40.0;
    let db = crate::graph::geometry::BandResponse::new(&b1).db(l.freq_of_x(x));
    let lift = 6.0;
    use crate::graph::interaction::constants::{COMPOSITE_HIT_PX, CURVE_HIT_PX};
    assert!(CURVE_HIT_PX + 1.0 <= lift && lift + 1.0 <= COMPOSITE_HIT_PX);
    rig.move_to(x as f32, (l.y_of_db(db) - lift) as f32);
    let hover = rig.app.state().hover.expect("a hover");
    assert_eq!(hover.band, None, "off B1's hover");
    let state = rig.app.state();
    let bands = super::draw::Bands::new(&state.snapshot, &state.selection);
    let look = super::interaction::hover::look(&bands, &l, state.hover);
    let Some(Look::Ghost { centre, .. }) = look else {
        panic!("a ghost on the curve: {look:?}");
    };
    let g = ghost_centre(centre);
    let middle = (top + bottom) as f32 / 2.0;
    assert!(
        g.y > middle,
        "the ghost's row {} below the box's {middle}",
        g.y
    );
    // The pixels of the 20 × 12 mark at the ghost + (13, dy) with the mark's ink.
    let ink_at = |frame: &[u8], dy: f32| {
        let ink = crate::theme::palette().ink_2.into_rgba8();
        let ink = [ink[0], ink[1], ink[2]].map(i32::from);
        let (x0, y0) = ((g.x + 13.0) as u32, (g.y + dy) as u32);
        (y0..y0 + 12)
            .flat_map(|y| (x0..x0 + 20).map(move |x| (x, y)))
            .filter(|&p| rgb(frame, p) == ink)
            .count()
    };
    let (below, above) = (10.0, -22.0);
    let t0 = Instant::now();
    // (ms after the first frame after the leave, the box's α, the mark below).
    let clock = [
        (0, Some(1.0), true),
        (HOLD_MS / 2, Some(1.0), true),
        (HOLD_MS + FADE_OUT_MS / 2, Some(0.5), true),
        (HOLD_MS + FADE_OUT_MS + 100, None, false),
    ];
    for (ms, alpha, mark_below) in clock {
        rig.app
            .update(Message::Tick(t0 + Duration::from_millis(ms)));
        match (shown(&rig), alpha) {
            (Some((band, a)), Some(want)) => {
                assert_eq!(band, id, "{ms} ms");
                assert!((a - want).abs() < 1e-3, "{ms} ms: α {a}");
            }
            (None, None) => {}
            other => panic!("{ms} ms: {other:?}"),
        }
        let frame = rig.frame();
        let (on, off) = match mark_below {
            true => (below, above),
            false => (above, below),
        };
        let (here, there) = (ink_at(&frame, on), ink_at(&frame, off));
        assert!(here > 0, "{ms} ms: the mark at + {on} ({here} px)");
        assert_eq!(there, 0, "{ms} ms: none of it at + {off}");
    }
}
