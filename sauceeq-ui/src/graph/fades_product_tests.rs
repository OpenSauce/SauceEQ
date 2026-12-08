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
