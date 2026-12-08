//! The fade clock by event sequences, at fixed `t0 + Duration` frames (one `t0` per test). The
//! times are the design's (the constants' doc comments): the mark
//! full until 74 ms after the deselecting release's first frame, 0.5 at 189 ms, gone at 304 ms;
//! the summed fill 0 at 300 ms, 0.5 at 1400 ms, full at 2500 ms; the hover fill 0 at 50 ms, 0.5
//! at 250 ms, full at 450 ms; held 2109 ms after a leave, 0.5 at 2305 ms, gone at 2500 ms; idle
//! 0 at 2049 ms, 0.5 at 2800 ms, 1 at 3550 ms.

use std::time::{Duration, Instant};

use super::*;
use crate::graph::geometry::Point;
use crate::graph::interaction::Modifiers;

/// Bands 1 – 3 exist.
const USED: u32 = 0b111;

fn at(t0: Instant, ms: u64) -> Instant {
    t0 + Duration::from_millis(ms)
}

fn obs(selected: u32, hover: Option<usize>, input: Input) -> Observed {
    Observed {
        selected,
        used: USED,
        hover,
        range_open: false,
        input,
    }
}

fn near(got: f32, want: f32) -> bool {
    (got - want).abs() < 1e-4
}

/// The hover fill drawn (the clock observed every hover: `hover_now` is the observed one).
fn hover(c: &Clock, now: Option<usize>) -> Option<(usize, f32)> {
    match c.fills(now).hover {
        HoverFill::Shown(h) => h,
        HoverFill::AtOnce => panic!("the clock always names its hover fill"),
    }
}

const DESELECT: Input = Input::LeftRelease { deselect: true };

/// Band 1 selected, then the background click's press (nothing changes while held) and its
/// release, which empties the selection.
fn deselected() -> Clock {
    let mut c = Clock::default();
    c.observe(obs(1, None, Input::Pointer));
    c.observe(obs(1, None, Input::LeftPress));
    assert_eq!(c.fades(), Fades::default(), "held press: nothing changes");
    assert!(!c.animating());
    c.observe(obs(0, None, DESELECT));
    c
}

#[test]
fn deselect_sequence_mark_and_rest_form() {
    let t0 = Instant::now();
    let mut c = deselected();
    let f = c.fades();
    assert_eq!((f.leaving, f.mark), (1, 1.0), "full until the first frame");
    assert!(c.animating(), "the release starts the frames");
    for (ms, want) in [(0, 1.0), (74, 1.0), (189, 0.5), (303, 1.0 / 230.0)] {
        c.tick(at(t0, ms));
        let f = c.fades();
        assert_eq!(f.leaving, 1, "{ms} ms: still leaving");
        assert!(near(f.mark, want), "{ms} ms: mark {} want {want}", f.mark);
        assert!(f.leaving(0), "{ms} ms: the dot keeps its selected body");
    }
    c.tick(at(t0, 304));
    let f = c.fades();
    assert_eq!((f.leaving, f.mark), (0, 0.0), "304 ms: gone");
    assert!(!f.leaving(0), "304 ms: the dot's rest form");
    assert!(c.animating(), "the summed fill still rises");
}

#[test]
fn deselect_sequence_summed_fill() {
    let t0 = Instant::now();
    let mut c = deselected();
    assert_eq!(c.fills(None).sum, 0.0, "0 until the first frame");
    for (ms, want) in [
        (0, 0.0),
        (299, 0.0),
        (300, 0.0),
        (1400, 0.5),
        (2499, 1.0 - 1.0 / 2200.0),
    ] {
        c.tick(at(t0, ms));
        let sum = c.fills(None).sum;
        assert!(near(sum, want), "{ms} ms: sum {sum} want {want}");
        assert!(c.animating(), "{ms} ms: frames tick");
    }
    c.tick(at(t0, 2500));
    assert_eq!(c.fills(None).sum, 1.0, "2500 ms: full");
    assert!(!c.animating(), "2500 ms: every fade done");
}

#[test]
fn deselect_on_the_summed_curve_starts_at_the_release() {
    let t0 = Instant::now();
    let mut c = Clock::default();
    c.observe(obs(1, None, Input::Pointer));
    // The press on the summed curve clears the selection on the press.
    c.observe(obs(0, None, Input::LeftPress));
    let f = c.fades();
    assert_eq!((f.leaving, f.mark, c.fills(None).sum), (1, 1.0, 0.0));
    assert!(!c.animating(), "no frames while the press is held");
    c.tick(at(t0, 500));
    assert_eq!(c.fades().mark, 1.0, "held: the sequence has not started");
    let released = at(t0, 1000);
    c.observe(obs(0, None, Input::LeftRelease { deselect: false }));
    assert!(c.animating(), "the release starts it");
    c.tick(released);
    c.tick(released + Duration::from_millis(189));
    assert!(near(c.fades().mark, 0.5));
}

#[test]
fn the_other_ways_a_selection_goes_are_at_once() {
    let inputs = [
        // The right press off any band (its batch's ClearSelection).
        Input::Pointer,
        // Delete, Undo / Redo, A/B, a preset load (no pointer event).
        Input::Other,
        // A Ctrl+click releasing the only selected band (a toggle, not the background click).
        Input::LeftRelease { deselect: false },
        Input::Leave,
    ];
    for input in inputs {
        let mut c = Clock::default();
        c.observe(obs(1, None, Input::Pointer));
        c.observe(obs(0, None, input));
        assert_eq!(c.fades(), Fades::default(), "{input:?}: no mark leaving");
        assert_eq!(c.fills(None).sum, 1.0, "{input:?}: the summed fill at once");
        assert!(!c.animating(), "{input:?}: no frames");
    }
    // A band leaving a selection that stays (Ctrl+click, a click on another dot).
    let mut c = Clock::default();
    c.observe(obs(0b11, None, Input::Pointer));
    c.observe(obs(0b10, None, DESELECT));
    assert_eq!(
        c.fades(),
        Fades::default(),
        "a selection that stays: at once"
    );
    assert!(!c.animating());
}

#[test]
fn a_new_selection_during_the_sequence_shows_at_once() {
    let t0 = Instant::now();
    for again in [0b10, 0b01, 0b11] {
        let mut c = deselected();
        c.tick(at(t0, 0));
        c.tick(at(t0, 189));
        c.observe(obs(again, None, Input::Pointer));
        let f = c.fades();
        assert_eq!((f.leaving, f.mark), (0, 0.0), "{again:b}: no mark leaving");
        assert_eq!(
            c.fills(None).sum,
            1.0,
            "{again:b}: no summed-fill fade left"
        );
        assert!(!c.animating(), "{again:b}");
    }
}

#[test]
fn a_deleted_band_stops_leaving_at_once() {
    let t0 = Instant::now();
    let mut c = Clock::default();
    c.observe(obs(0b11, None, Input::Pointer));
    c.observe(obs(0, None, DESELECT));
    c.tick(at(t0, 0));
    let mut gone = obs(0, None, Input::Other);
    gone.used = 0b110;
    c.observe(gone);
    assert_eq!(
        c.fades().leaving,
        0b10,
        "band 1 deleted: only band 2 leaves"
    );
}

#[test]
fn hover_fill_arrives() {
    let t0 = Instant::now();
    let mut c = Clock::default();
    c.observe(obs(0, Some(0), Input::Pointer));
    assert!(c.animating(), "the arrival ticks");
    assert_eq!(hover(&c, Some(0)), None, "0 until the first frame");
    assert_eq!(c.fills(Some(0)).sum, 1.0);
    for (ms, want) in [(0, 0.0), (50, 0.0), (250, 0.5), (449, 399.0 / 400.0)] {
        c.tick(at(t0, ms));
        let a = hover(&c, Some(0)).map_or(0.0, |(b, a)| {
            assert_eq!(b, 0);
            a
        });
        assert!(near(a, want), "{ms} ms: α {a} want {want}");
        assert!(c.animating(), "{ms} ms");
    }
    c.tick(at(t0, 450));
    assert_eq!(hover(&c, Some(0)), Some((0, 1.0)), "450 ms: full");
    assert!(!c.animating(), "full: at rest");
}

/// Band 1's hover fill at full strength, then the pointer off it.
fn left_after_full(t0: Instant) -> Clock {
    let mut c = Clock::default();
    c.observe(obs(0, Some(0), Input::Pointer));
    c.tick(t0);
    c.tick(at(t0, 450));
    c.observe(obs(0, None, Input::Pointer));
    c
}

#[test]
fn hover_fill_leaves_after_its_hold() {
    let t0 = Instant::now();
    let mut c = left_after_full(t0);
    assert!(c.animating(), "the leave ticks");
    assert_eq!(
        hover(&c, None),
        Some((0, 1.0)),
        "full until the first frame"
    );
    let t1 = at(t0, 1000);
    for (ms, want) in [(0, 1.0), (2109, 1.0), (2305, 0.5)] {
        c.tick(t1 + Duration::from_millis(ms));
        let a = hover(&c, None).expect("still shown").1;
        assert!(near(a, want), "{ms} ms: α {a} want {want}");
        assert_eq!(c.fills(None).sum, 1.0);
        assert!(c.animating(), "{ms} ms");
    }
    c.tick(t1 + Duration::from_millis(2500));
    assert_eq!(hover(&c, None), None, "2500 ms: gone");
    assert!(!c.animating(), "gone: at rest");
}

#[test]
fn hover_fill_back_on_the_same_band_is_full_at_once() {
    let t0 = Instant::now();
    for into in [1000, 2305] {
        let mut c = left_after_full(t0);
        let t1 = at(t0, 1000);
        c.tick(t1);
        c.tick(t1 + Duration::from_millis(into));
        c.observe(obs(0, Some(0), Input::Pointer));
        assert_eq!(
            hover(&c, Some(0)),
            Some((0, 1.0)),
            "{into} ms: full at once"
        );
        assert!(!c.animating(), "{into} ms");
    }
}

#[test]
fn hover_fill_on_another_band_swaps_at_once() {
    let t0 = Instant::now();
    let mut c = left_after_full(t0);
    c.tick(at(t0, 1000));
    c.observe(obs(0, Some(1), Input::Pointer));
    assert_eq!(
        hover(&c, Some(1)),
        None,
        "the old one gone, the new one at 0"
    );
    c.tick(at(t0, 1100));
    c.tick(at(t0, 1350));
    let (b, a) = hover(&c, Some(1)).expect("arriving");
    assert!(b == 1 && near(a, 0.5), "the new one arrives: {b} {a}");
}

#[test]
fn hover_fill_left_during_its_arrival_fades_from_there() {
    let t0 = Instant::now();
    let mut c = Clock::default();
    c.observe(obs(0, Some(0), Input::Pointer));
    c.tick(t0);
    c.tick(at(t0, 250));
    c.observe(obs(0, None, Input::Pointer));
    let t1 = at(t0, 300);
    c.tick(t1);
    c.tick(t1 + Duration::from_millis(2109));
    assert!(near(hover(&c, None).expect("held").1, 0.5), "held at 0.5");
    c.tick(t1 + Duration::from_millis(2305));
    assert!(
        near(hover(&c, None).expect("fading").1, 0.25),
        "half of 0.5"
    );
    // Left before its first frame: nothing to fade.
    let mut c = Clock::default();
    c.observe(obs(0, Some(0), Input::Pointer));
    c.observe(obs(0, None, Input::Pointer));
    assert_eq!(hover(&c, None), None);
    assert!(!c.animating(), "nothing shown, nothing ticks");
}

#[test]
fn hover_fill_of_a_deleted_band_or_under_the_range_list_goes_at_once() {
    let t0 = Instant::now();
    let mut c = left_after_full(t0);
    let mut gone = obs(0, None, Input::Other);
    gone.used = 0b110;
    c.observe(gone);
    assert_eq!(hover(&c, None), None, "deleted: at once");
    let mut c = Clock::default();
    c.observe(obs(0, Some(0), Input::Pointer));
    c.tick(t0);
    c.tick(at(t0, 450));
    let mut open = obs(0, Some(0), Input::Other);
    open.range_open = true;
    c.observe(open);
    assert_eq!(hover(&c, None), None, "the range list: at once");
    assert!(!c.animating());
}

#[test]
fn hover_fill_of_a_band_deselected_while_pointed_at_stays() {
    let t0 = Instant::now();
    let mut c = Clock::default();
    c.observe(obs(1, Some(0), Input::Pointer));
    c.tick(t0);
    c.tick(at(t0, 450));
    c.observe(obs(0, Some(0), DESELECT));
    let t1 = at(t0, 500);
    c.tick(t1);
    c.tick(t1 + Duration::from_millis(189));
    assert_eq!(hover(&c, Some(0)), Some((0, 1.0)), "the layer stays");
    assert!(
        near(c.fades().mark, 0.5),
        "the selected fill fades with the mark"
    );
    // The summed fill's fade runs unseen; it is reported at what it has reached.
    c.tick(t1 + Duration::from_millis(1400));
    assert!(near(c.fills(Some(0)).sum, 0.5));
}

#[test]
fn a_hover_the_clock_has_not_observed_is_drawn_at_once() {
    let c = Clock::default();
    assert_eq!(hover(&c, Some(2)), Some((2, 1.0)));
    let t0 = Instant::now();
    let mut c = Clock::default();
    c.observe(obs(0, Some(0), Input::Pointer));
    c.tick(t0);
    c.tick(at(t0, 450));
    assert_eq!(hover(&c, None), None, "a hover dropped without an update");
}

/// Band 1 selected, the pointer leaves the display.
fn away() -> Clock {
    let mut c = Clock::default();
    c.observe(obs(1, None, Input::Pointer));
    c.observe(obs(1, None, Input::Leave));
    c
}

#[test]
fn idle_form_after_the_pointer_left() {
    let t0 = Instant::now();
    let mut c = away();
    assert!(c.animating(), "the wait ticks");
    for (ms, want) in [(0, 0.0), (2049, 0.0), (2800, 0.5), (3549, 1499.0 / 1500.0)] {
        c.tick(at(t0, ms));
        let idle = c.fades().idle;
        assert!(near(idle, want), "{ms} ms: idle {idle} want {want}");
        assert!(c.animating(), "{ms} ms");
    }
    c.tick(at(t0, 3550));
    assert_eq!(c.fades().idle, 1.0, "3550 ms: the idle form");
    assert!(!c.animating(), "the idle form: at rest");
    c.observe(obs(1, None, Input::Pointer));
    assert_eq!(c.fades().idle, 0.0, "one move: the selected form at once");
    assert!(!c.animating());
}

#[test]
fn idle_only_after_a_leave_with_no_button_held() {
    let t0 = Instant::now();
    let mut c = Clock::default();
    c.observe(obs(1, None, Input::Pointer));
    c.observe(obs(1, None, Input::LeaveHeld));
    c.tick(t0);
    c.tick(at(t0, 3550));
    assert_eq!(c.fades().idle, 0.0, "LeaveHeld: a drag goes on");
    assert!(!c.animating());
    // A pointer event during the wait ends it.
    let mut c = away();
    c.tick(t0);
    c.tick(at(t0, 2000));
    c.observe(obs(1, None, Input::Pointer));
    c.tick(at(t0, 2800));
    assert_eq!(c.fades().idle, 0.0, "back inside during the wait");
    assert!(!c.animating());
    // Nothing selected: nothing to settle, no frames.
    let mut c = Clock::default();
    c.observe(obs(0, None, Input::Leave));
    assert!(!c.animating(), "nothing selected");
}

#[test]
fn at_rest_nothing_ticks() {
    let t0 = Instant::now();
    let mut c = Clock::default();
    assert!(!c.animating());
    assert_eq!(c.fades(), Fades::default());
    assert_eq!(
        c.fills(None),
        Fills {
            hover: HoverFill::Shown(None),
            sum: 1.0
        }
    );
    c.observe(obs(1, None, Input::Pointer));
    c.tick(t0);
    assert!(!c.animating(), "selected, pointer in: at rest");
}

#[test]
fn settle_ends_every_fill_fade_and_the_idle_wait() {
    let t0 = Instant::now();
    let mut c = deselected();
    c.observe(obs(0, Some(1), Input::Leave));
    c.tick(t0);
    c.settle();
    assert_eq!(c.fades(), Fades::default());
    assert_eq!(c.fills(Some(1)).sum, 1.0);
    assert_eq!(hover(&c, Some(1)), Some((1, 1.0)));
    assert!(!c.animating());
}

/// Where the events of [`input_of_the_display_events`] happen (any display point).
const AT: Point = Point::new(10.0, 10.0);

#[test]
fn input_of_the_display_events() {
    let pos = AT;
    let mods = Modifiers::default();
    let deselect = Mode::BackgroundPress {
        origin: pos,
        mods,
        click: BackgroundClick::Deselect,
    };
    let create = Mode::BackgroundPress {
        origin: pos,
        mods,
        click: BackgroundClick::Create { select: false },
    };
    let release = |button| InputEvent::Release { button, pos, mods };
    let press = |button| InputEvent::Press {
        button,
        pos,
        mods,
        clicks: 1,
        t_ms: 0,
    };
    let cases = [
        (release(Button::Left), &deselect, DESELECT),
        (
            release(Button::Left),
            &create,
            Input::LeftRelease { deselect: false },
        ),
        (
            release(Button::Left),
            &Mode::Idle,
            Input::LeftRelease { deselect: false },
        ),
        (release(Button::Right), &deselect, Input::Pointer),
        (press(Button::Left), &Mode::Idle, Input::LeftPress),
        (press(Button::Right), &Mode::Idle, Input::Pointer),
        (InputEvent::Leave, &Mode::Idle, Input::Leave),
        (InputEvent::LeaveHeld, &Mode::Idle, Input::LeaveHeld),
        (
            InputEvent::Move { pos, mods, t_ms: 0 },
            &Mode::Idle,
            Input::Pointer,
        ),
    ];
    for (event, mode, want) in cases {
        assert_eq!(Input::of(event, mode), want, "{event:?} after {mode:?}");
    }
}
