//! The analyzer and output panels by event sequences (a click opens, a second click closes,
//! nothing else changes a panel — the
//! machine takes clicks and frames only). Frame n is one base `Instant` plus n/60 s; events
//! happen at a frame's instant. The fade lengths are the measured clips':
//! the analyzer panel's first visible f46 → α 1 at f56, first
//! dimmer f166 → gone f176; the output panel's f47 → f56, f167 → f176. Every α value below is a
//! literal fraction of those fades (1/11 per frame for the analyzer's, 1/10 for the output's).

use std::time::{Duration, Instant};

use super::{Event, Hover, HoverPanels, Phase, Which};
use Which::{Analyzer as A, Output as O};

const EPS: f32 = 1e-5;
const ONE: Option<f32> = Some(1.0);
const NO: Option<f32> = None;
const HIDDEN: Phase = Phase::Hidden;
const APPEARING: Phase = Phase::Appearing;
const SHOWN: Phase = Phase::Shown;
/// Going away because a click closed it.
const CLICKED: Phase = Phase::Disappearing;

/// α = `n` / `d`.
fn a(n: u8, d: u8) -> Option<f32> {
    Some(f32::from(n) / f32::from(d))
}

fn close(a: Option<f32>, b: Option<f32>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => (x - y).abs() < EPS,
        _ => false,
    }
}

struct Sim {
    m: HoverPanels,
    t0: Instant,
    now: u32,
}

impl Sim {
    fn new() -> Self {
        Self {
            m: HoverPanels::default(),
            t0: Instant::now(),
            now: 0,
        }
    }

    /// Frame `n`'s instant.
    fn t(&self, n: u32) -> Instant {
        self.t0 + Duration::from_secs(u64::from(n)) / 60
    }

    /// Ticks every frame after the current one up to and including `n`.
    fn to(&mut self, n: u32) {
        while self.now < n {
            self.now += 1;
            self.m.tick(self.t(self.now));
        }
    }

    /// A click on `which` at the current frame.
    fn click(&mut self, which: Which) {
        let at = self.t(self.now);
        self.m.update(Event::Click { which, at });
    }

    /// α of `w` at each frame after the current one up to and including `n`.
    fn trace(&mut self, w: Which, n: u32) -> Vec<(u32, Option<f32>)> {
        let mut out = Vec::new();
        while self.now < n {
            self.to(self.now + 1);
            out.push((self.now, self.m.shown(w)));
        }
        out
    }
}

/// One step of a scripted sequence, at a frame.
#[derive(Debug, Clone, Copy)]
enum S {
    /// `Click { which }`.
    C(Which),
    /// `shown(which)` is this at the frame.
    Is(Which, Option<f32>),
    /// From the next frame up to this one `shown(which)` stays this and nothing animates.
    Rests(Which, Option<f32>),
    /// `sticky(which)` at the frame.
    Sticky(Which, bool),
    /// `animating()` at the frame.
    Anim(bool),
    /// `phase(which)` at the frame.
    Ph(Which, Phase),
}
use S::{Anim, C, Is, Ph, Rests, Sticky};

/// Runs `steps` (frame, step) in order; every frame up to a step's frame ticks first.
fn play(steps: &[(u32, S)]) {
    let mut s = Sim::new();
    for (i, &(n, step)) in steps.iter().enumerate() {
        if let Rests(w, want) = step {
            while s.now < n {
                s.to(s.now + 1);
                let (f, got) = (s.now, s.m.shown(w));
                assert!(
                    close(got, want),
                    "step {i} f{f} {w:?}: α {got:?}, want {want:?}"
                );
                assert!(!s.m.animating(), "step {i} f{f}: animating at rest");
            }
            continue;
        }
        s.to(n);
        let at = s.t(n);
        match step {
            C(which) => s.m.update(Event::Click { which, at }),
            Is(w, want) => {
                let got = s.m.shown(w);
                assert!(
                    close(got, want),
                    "step {i} f{n} {w:?}: α {got:?}, want {want:?}"
                );
            }
            Sticky(w, want) => assert_eq!(s.m.sticky(w), want, "step {i} f{n} sticky {w:?}"),
            Anim(want) => assert_eq!(s.m.animating(), want, "step {i} f{n} animating"),
            Ph(w, want) => assert_eq!(s.m.phase(w), want, "step {i} f{n} phase {w:?}"),
            Rests(..) => {}
        }
    }
}

/// One sequence per rule (and per line of the approach note's §1); a line per phase.
#[rustfmt::skip] // rustfmt would put every (frame, step) on its own line
mod rules {
    use super::*;

    #[test]
    fn rule2_reversed_sticky_fade_runs_at_the_fade_out_slope() {
        for (w, n) in [(A, 11), (O, 10)] {
            play(&[
                (10, C(w)), (15, Is(w, a(5, n))),
                (15, C(w)), (15, Sticky(w, false)),
                (16, Is(w, a(4, n))), (19, Is(w, a(1, n))), (200, Rests(w, NO)),
            ]);
        }
    }

    #[test]
    fn rule2_click_from_closed_is_sticky_and_fades_in_from_the_click() {
        // (panel, the click's frame, α steps per fade)
        for (w, c, n) in [(A, 10, 11), (A, 17, 11), (O, 10, 10), (O, 21, 10)] {
            let full = c + u32::from(n);
            play(&[
                (c, C(w)), (c, Sticky(w, true)), (c, Anim(true)), (c, Is(w, NO)),
                (c + 1, Is(w, a(1, n))), (full - 1, Is(w, a(n - 1, n))), (full - 1, Anim(true)),
                (full, Is(w, ONE)), (full, Anim(false)),
                (c + 200, Rests(w, ONE)), (c + 200, Sticky(w, true)),
            ]);
        }
    }

    #[test]
    fn rule2_second_click_hides_at_once() {
        play(&[
            (10, C(A)),
            (50, C(A)), (50, Sticky(A, false)), (50, Is(A, ONE)),
            (51, Is(A, a(10, 11))), (60, Is(A, a(1, 11))),
            (300, Rests(A, NO)),
        ]);
    }

    #[test]
    fn rule2_click_again_while_hiding_resticks_from_current_alpha() {
        play(&[
            (10, C(A)), (50, C(A)), (54, Is(A, a(7, 11))),
            (54, C(A)), (54, Sticky(A, true)),
            (55, Is(A, a(8, 11))), (57, Is(A, a(10, 11))), (58, Is(A, ONE)),
            (200, Rests(A, ONE)),
        ]);
    }

    #[test]
    fn rule3_click_on_the_other_swaps_and_fades_the_first_at_once() {
        play(&[
            (10, C(A)),
            (40, C(O)), (40, Sticky(O, true)), (40, Sticky(A, false)),
            (41, Is(A, a(10, 11))), (41, Is(O, a(1, 10))),
            (50, Is(A, a(1, 11))), (50, Is(O, ONE)), (51, Is(A, NO)),
            (200, Rests(A, NO)),
            (300, Rests(O, ONE)),
        ]);
    }

    /// `Disappearing` ends with the fade-out it marks: re-stuck by a click, or run to its end.
    #[test]
    fn phase_disappearing_ends_when_its_fade_out_is_reversed_or_ends() {
        play(&[
            (10, C(A)), (50, C(A)), (54, C(A)), (54, Ph(A, APPEARING)),
            (58, Ph(A, SHOWN)),
        ]);
        play(&[
            (10, C(A)), (50, C(A)), (60, Ph(A, CLICKED)), (61, Ph(A, HIDDEN)),
        ]);
    }

    /// The phase of every stage: closed is hidden, so is a click's fade-in on its own frame
    /// (α 0); a sticky panel at α 1 is shown; a click on the other value hides the first by a
    /// click.
    #[test]
    fn phase_of_every_stage() {
        play(&[
            (0, Ph(A, HIDDEN)),
            (90, C(O)), (90, Ph(O, HIDDEN)), (90, Is(O, NO)), // the click's frame
            (91, Ph(O, APPEARING)), (100, Ph(O, SHOWN)), (100, Sticky(O, true)),
            (110, C(A)), (110, Ph(O, CLICKED)), (110, Ph(A, HIDDEN)),
            (111, Ph(A, APPEARING)), (111, Ph(O, CLICKED)), (120, Ph(O, HIDDEN)),
            (121, Ph(A, SHOWN)),
        ]);
    }

    #[test]
    fn rule6_nothing_ticks_at_rest() {
        play(&[
            (0, Anim(false)),                                   // closed
            (100, C(A)), (100, Anim(true)),                     // sticky, fading in
            (120, Anim(false)),                                 // settled sticky
            (120, C(A)), (200, Anim(false)),                    // hidden by a click, gone
        ]);
    }

    /// Rule 4: a click on the output value while the analyzer panel fades in (5/11 at f15)
    /// fades the analyzer panel out from 5/11 at once (4/11 at f16, gone f20) and the output
    /// panel in from the click (1/10 at f16, α 1 at f25).
    #[test]
    fn rule4_click_on_the_other_while_one_fades_in_fades_it_out_from_its_alpha() {
        play(&[
            (10, C(A)), (15, Is(A, a(5, 11))),
            (15, C(O)), (15, Sticky(A, false)), (15, Sticky(O, true)), (15, Ph(A, CLICKED)),
            (15, Is(A, a(5, 11))), (15, Is(O, NO)),
            (16, Is(A, a(4, 11))), (16, Is(O, a(1, 10))),
            (19, Is(A, a(1, 11))), (20, Is(A, NO)), (20, Ph(A, HIDDEN)),
            (24, Is(O, a(9, 10))), (25, Is(O, ONE)), (200, Rests(A, NO)), (300, Rests(O, ONE)),
        ]);
    }

    /// Rules 2 and 4, condition 2: two clicks at one instant. The first opens a panel at α 0, so
    /// the second — on the other value, in either order, or on its own value — closes it at once
    /// (nothing drawn, nothing animates); a second panel opened by the second click shows 1/n
    /// on the next frame.
    #[test]
    fn rule2_two_clicks_at_one_instant_close_the_first_at_once() {
        // (first, second, the second's steps per fade)
        for (first, second, n) in [(A, O, 10u8), (O, A, 11)] {
            let full = 10 + u32::from(n);
            play(&[
                (10, C(first)), (10, C(second)),
                (10, Is(first, NO)), (10, Ph(first, HIDDEN)), (10, Sticky(first, false)),
                (10, Is(second, NO)), (10, Sticky(second, true)),
                (11, Is(first, NO)), (11, Is(second, a(1, n))),
                (full, Is(second, ONE)), (300, Rests(first, NO)), (300, Is(second, ONE)),
            ]);
        }
        for w in [A, O] {
            play(&[
                (10, C(w)), (10, C(w)),
                (10, Is(w, NO)), (10, Ph(w, HIDDEN)), (10, Sticky(w, false)), (10, Anim(false)),
                (300, Rests(w, NO)),
            ]);
        }
    }

    /// Rules 2 and 3, four reversals in a row: opened f10, hidden f15, reopened f17, hidden
    /// f20 — α 5/n at f15, 3/n at f17, 6/n at f20, each fade from the α it found; gone at f26.
    #[test]
    fn rule2_four_reversals_each_start_from_the_current_alpha() {
        for (w, n) in [(A, 11u8), (O, 10)] {
            play(&[
                (10, C(w)), (15, Is(w, a(5, n))),
                (15, C(w)), (16, Is(w, a(4, n))), (17, Is(w, a(3, n))),
                (17, C(w)), (18, Is(w, a(4, n))), (20, Is(w, a(6, n))),
                (20, C(w)), (21, Is(w, a(5, n))), (25, Is(w, a(1, n))), (26, Is(w, NO)),
                (300, Rests(w, NO)),
            ]);
        }
    }
}

/// Rule 4 through [`Hover`]: a click on the output value while the analyzer panel fades out by
/// its own click (8/11 at f33) leaves that fade-out running unchanged (7/11 at f34 … 1/11 at
/// f40, gone f41); the output panel fades in from the click (k/10 at f33 + k) and is drawn on
/// top from its first visible frame.
#[test]
fn rule4_click_on_the_other_while_one_fades_out_leaves_it_falling() {
    let t0 = Instant::now();
    let at = |n: u32| t0 + Duration::from_secs(u64::from(n)) / 60;
    let click = |h: &mut Hover, which: Which, n: u32| h.update(Event::Click { which, at: at(n) });
    let mut h = Hover::default();
    click(&mut h, A, 10);
    (11..=30).for_each(|n| h.tick(at(n)));
    click(&mut h, A, 30);
    (31..=33).for_each(|n| h.tick(at(n)));
    assert!(
        close(h.panels().shown(A), a(8, 11)),
        "{:?}",
        h.panels().shown(A)
    );
    assert_eq!(h.top(), A);
    click(&mut h, O, 33);
    assert!(!h.panels().sticky(A) && h.panels().sticky(O));
    assert_eq!(h.top(), A, "f33: the output panel not drawn yet");
    for n in 34..=43u32 {
        h.tick(at(n));
        let want = (n <= 40).then(|| (41 - n) as f32 / 11.0);
        let (ga, go) = (h.panels().shown(A), h.panels().shown(O));
        assert!(close(ga, want), "f{n} A: α {ga:?}, want {want:?}");
        assert!(close(go, a((n - 33) as u8, 10)), "f{n} O: α {go:?}");
        assert_eq!(h.top(), O, "f{n}");
    }
    assert!(!h.animating(), "f43: at rest");
}

/// A click on `w` at f34 and another at f154: (first visible, α 1, first dimmer, gone), every
/// frame's α checked against the fade's 1 / `steps` per frame.
fn click_fade_frames(w: Which, steps: f32) -> [u32; 4] {
    let mut s = Sim::new();
    s.to(34);
    s.click(w);
    assert!(s.m.animating(), "the fade-in ticks");
    let opened = s.trace(w, 154);
    assert!(!s.m.animating(), "open: at rest");
    s.click(w);
    assert!(s.m.animating(), "the fade-out ticks");
    let closed = s.trace(w, 240);
    assert!(!s.m.animating(), "closed: at rest");
    let first = |v: &[(u32, Option<f32>)], p: fn(Option<f32>) -> bool| {
        v.iter().find(|(_, a)| p(*a)).map_or(0, |(n, _)| *n)
    };
    let c = [
        first(&opened, |a| a.is_some()),
        first(&opened, |a| a == Some(1.0)),
        first(&closed, |a| a != Some(1.0)),
        first(&closed, |a| a.is_none()),
    ];
    for &(n, a) in &opened {
        let want = (n >= c[0]).then(|| ((n + 1 - c[0]) as f32 / steps).min(1.0));
        assert!(close(a, want), "{w:?} f{n}: α {a:?}, want {want:?}");
    }
    for &(n, a) in &closed {
        let want = (n < c[3]).then(|| ((c[3] - n) as f32 / steps).min(1.0));
        assert!(close(a, want), "{w:?} f{n}: α {a:?}, want {want:?}");
    }
    c
}

/// The click opens and closes; the fade lengths stay the measured ones: the analyzer's fades
/// are 10 frames each way — first visible f46 → α 1 at f56, first dimmer f166 → gone f176.
/// Clicked at f34 and f154: the first
/// visible frame is the one after the click.
#[test]
fn analyzer_click_fades_take_10_frames() {
    let c = click_fade_frames(A, 11.0);
    assert_eq!(c, [35, 45, 155, 165]);
    assert_eq!(
        (c[1] - c[0], c[3] - c[2]),
        (10, 10),
        "f46 → f56, f166 → f176"
    );
}

/// The output panel, as above: its fades are 9 frames each way — first visible f47 → α 1 at f56,
/// first dimmer f167 → gone f176.
#[test]
fn output_click_fades_take_9_frames() {
    let c = click_fade_frames(O, 10.0);
    assert_eq!(c, [35, 44, 155, 164]);
    assert_eq!((c[1] - c[0], c[3] - c[2]), (9, 9), "f47 → f56, f167 → f176");
}

/// Rule 8, an event stamped earlier than the last one counts at the last instant: the
/// analyzer panel clicked open at f10 (5/11 at f15); a click on it stamped f12 that arrives after
/// f15's frame is the hide at f15, and a tick stamped f13 changes nothing; then 4/11 at f16 …
/// 1/11 at f19, gone from f20.
#[test]
fn an_earlier_stamped_click_counts_at_the_last_instant() {
    let mut s = Sim::new();
    s.to(10);
    s.click(A);
    s.to(15);
    assert!(close(s.m.shown(A), a(5, 11)), "f15: {:?}", s.m.shown(A));
    let late = s.t(12);
    s.m.update(Event::Click { which: A, at: late });
    assert!(!s.m.sticky(A), "the hide");
    assert!(
        close(s.m.shown(A), a(5, 11)),
        "late click: {:?}",
        s.m.shown(A)
    );
    s.m.tick(s.t(13));
    assert!(
        close(s.m.shown(A), a(5, 11)),
        "late tick: {:?}",
        s.m.shown(A)
    );
    for (n, alpha) in s.trace(A, 30) {
        let want = match n {
            16..=19 => a((20 - n) as u8, 11),
            _ => NO,
        };
        assert!(close(alpha, want), "f{n}: α {alpha:?}, want {want:?}");
    }
    assert!(!s.m.animating());
}

/// The phase agrees with α, `sticky` and `animating`: `Hidden` ⇔ no α; `Shown` ⇒ α 1, and at
/// rest `Shown` ⇔ α 1; α 1 but not `Shown` ⇒ disappearing; a fade ⇒ animating; a disappearing
/// panel is not sticky. Rule 9 (review condition 1, `sticky` ⇔ fading in or open): `Appearing`
/// or `Shown` ⇒ sticky, and sticky ⇒ not `Disappearing`.
fn check_phase(m: &HoverPanels, at: &str) {
    for w in [A, O] {
        let (phase, alpha, sticky) = (m.phase(w), m.shown(w), m.sticky(w));
        let what = || format!("{at} {w:?}: {phase:?}, α {alpha:?}, sticky {sticky}");
        assert_eq!(
            phase == HIDDEN,
            alpha.is_none(),
            "Hidden ⇔ no α — {}",
            what()
        );
        match phase {
            Phase::Hidden => {}
            Phase::Shown => assert_eq!(alpha, ONE, "Shown ⇒ α 1 — {}", what()),
            Phase::Appearing => assert!(
                alpha.is_some_and(|a| a < 1.0) && m.animating(),
                "Appearing ⇒ α < 1, animating — {}",
                what()
            ),
            Phase::Disappearing => assert!(
                m.animating() && !sticky,
                "Disappearing ⇒ animating, not sticky — {}",
                what()
            ),
        }
        assert!(
            alpha != ONE || matches!(phase, Phase::Shown | Phase::Disappearing),
            "α 1 ⇒ Shown or Disappearing — {}",
            what()
        );
        assert!(
            m.animating() || matches!(phase, Phase::Hidden | Phase::Shown),
            "at rest ⇒ Hidden or Shown — {}",
            what()
        );
        assert!(
            sticky || !matches!(phase, Phase::Appearing | Phase::Shown),
            "Appearing or Shown ⇒ sticky — {}",
            what()
        );
        assert!(
            !sticky || phase != Phase::Disappearing,
            "sticky ⇒ not Disappearing — {}",
            what()
        );
    }
}

/// xorshift64*: the rest test's seeded generator.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

const SEQUENCES: u32 = 3000;
const MAX_INPUTS: u64 = 40;
const FRAME_US: u64 = 16_667;

/// The rest test (T5; rules 7 and 9): over the inputs the machine still takes — a click on
/// either value and a frame — 3000 sequences of at most 40 inputs, `check_phase` after every
/// input and tick; whatever happened, two seconds of frames leave nothing animating and only a
/// sticky panel shown (at α 1) — `app.rs`'s `while app.animating()` loops rely on it.
#[test]
fn rule6_every_sequence_comes_to_rest() {
    let mut rng = Rng(0x5eed_cafe_f00d_0001);
    let t0 = Instant::now();
    let (mut inputs, mut ended_sticky, mut busy_at_cleanup) = (0u64, 0u32, 0u32);
    for _ in 0..SEQUENCES {
        let mut m = HoverPanels::default();
        let ticking = rng.below(4) != 0;
        let (mut us, mut frame_us) = (0u64, 0u64);
        for _ in 0..=rng.below(MAX_INPUTS) {
            us += match rng.below(4) {
                0 => 0,
                1 => rng.below(FRAME_US),
                _ => rng.below(400_000),
            };
            while ticking && m.animating() && frame_us + FRAME_US <= us {
                frame_us += FRAME_US;
                m.tick(t0 + Duration::from_micros(frame_us));
                check_phase(&m, "tick");
            }
            frame_us = frame_us.max(us);
            let at = t0 + Duration::from_micros(us);
            m.update(match rng.below(3) {
                0 => Event::Click { which: A, at },
                1 => Event::Click { which: O, at },
                _ => Event::Tick { at },
            });
            inputs += 1;
            check_phase(&m, "input");
            for w in [A, O] {
                assert!(
                    m.shown(w).is_none_or(|a| a > 0.0 && a <= 1.0),
                    "α in (0, 1]"
                );
            }
            assert!(!(m.sticky(A) && m.sticky(O)), "one sticky panel at most");
        }
        us += rng.below(FRAME_US);
        let at = t0 + Duration::from_micros(us);
        busy_at_cleanup += u32::from(m.animating());
        for f in 1..=120 {
            m.tick(at + Duration::from_micros(f * FRAME_US));
            check_phase(&m, "cleanup");
        }
        assert!(!m.animating(), "at rest after 2 s");
        for w in [A, O] {
            let want = m.sticky(w).then_some(1.0);
            assert_eq!(m.shown(w), want, "{w:?}: only a sticky panel shows, at α 1");
            let phase = if m.sticky(w) { SHOWN } else { HIDDEN };
            assert_eq!(m.phase(w), phase, "{w:?}: phase at rest");
        }
        ended_sticky += u32::from(m.sticky(A) || m.sticky(O));
    }
    println!(
        "rest test: {SEQUENCES} sequences, {inputs} inputs, {busy_at_cleanup} busy at cleanup, \
         {ended_sticky} ended sticky"
    );
    assert!(
        busy_at_cleanup > SEQUENCES / 10 && ended_sticky > SEQUENCES / 10,
        "coverage"
    );
}
