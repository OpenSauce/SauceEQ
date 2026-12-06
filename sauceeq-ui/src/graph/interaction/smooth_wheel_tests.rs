//! Touchpad and smooth-wheel scrolling on the display (#31): fractions of a notch take the speed
//! of the scrolling, not a speed-up per event, and a cut dot's slope adds them up into steps.
//! Expected values are SauceEQ's own numbers from the spec: an isolated notch up on a Bell at Q 1
//! gives Q 0.970920 (1600^−0.004), two notches 96 ms apart 0.832590 (1600^(−0.004 · (1 + 500 /
//! 96))); Shift 0.981845 ((1600^−0.0004)^(1 + 500 / 96)); during a drag the reciprocals,
//! 1.201072 and 1.018490.
// Tests may index and panic: a panic is a failed test.
#![allow(clippy::indexing_slicing, clippy::panic)]

use std::sync::Arc;

use sauceeq_dsp::band::{BandId, BandParams, Shape, Slope};

use super::super::{Action, Button, InputEvent, Interaction, Modifiers, apply, handle};
use super::k;
use crate::app::{Message, SauceApp};
use crate::backend::{BandParam, Call, DisplayRange, MockBackend, ParamId, ParamValue};
use crate::graph::geometry::{Point, node_pos, product_layout};
use crate::model::EqState;
use crate::regions::Regions;

const NONE: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
};
const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..NONE
};

/// The spec's whole-notch values (6 decimals).
const ONE_NOTCH: f64 = 0.970_920;
const TWO_NOTCHES_96: f64 = 0.832_590;
const TWO_SHIFT_96: f64 = 0.981_845;
const TWO_NOTCHES_96_DRAG: f64 = 1.201_072;
const TWO_SHIFT_96_DRAG: f64 = 1.018_490;
/// A 6-decimal literal against the computed value.
const SIX_DECIMALS: f64 = 5e-7;
/// What "about the same" is in this rule: a fragment stream at the same speed as whole notches
/// lands on the whole notches' Q to f64 rounding (Q ratio within 1e-9).
const SAME_Q_RATIO: f64 = 1e-9;

fn db(v: f32) -> Slope {
    Slope::DbPerOct(v)
}

/// A display on `bands` (the first selected), its machine and a recording mock.
struct Display {
    m: Interaction,
    eq: EqState,
    mock: MockBackend,
    ids: Vec<BandId>,
}

impl Display {
    fn new(bands: &[BandParams]) -> Self {
        let mut eq = EqState::default();
        eq.snapshot.display_range = DisplayRange::Db30;
        let ids: Vec<BandId> = bands.iter().filter_map(|&p| eq.create_band(p)).collect();
        eq.select_only(ids[0]);
        let mock = MockBackend::new(eq.snapshot.clone());
        Display {
            m: Interaction::default(),
            eq,
            mock,
            ids,
        }
    }

    fn at(&self, i: usize) -> Point {
        let layout = product_layout(DisplayRange::Db30);
        node_pos(&self.eq.snapshot.band(self.ids[i]).params, &layout)
    }

    fn send(&mut self, event: InputEvent) -> Vec<Action> {
        let layout = product_layout(DisplayRange::Db30);
        let actions = handle(&mut self.m, &self.eq, &layout, event);
        apply(&actions, &mut self.eq, &self.mock);
        actions
    }

    /// A wheel turn of `notches` at `pos` with `mods` at `t_ms`.
    fn turn(&mut self, pos: Point, notches: f64, mods: Modifiers, t_ms: u64) -> Vec<Action> {
        self.send(InputEvent::Scroll {
            pos,
            notches,
            mods,
            t_ms,
        })
    }

    /// `events` (time, notches) on band `i`'s dot (where it was at the first) with `mods`.
    fn stream(&mut self, i: usize, events: &[(u64, f64)], mods: Modifiers) {
        let pos = self.at(i);
        for &(t, n) in events {
            self.turn(pos, n, mods, t);
        }
    }

    fn params(&self, i: usize) -> BandParams {
        self.eq.snapshot.band(self.ids[i]).params
    }
}

fn bell() -> BandParams {
    BandParams {
        q: 1.0,
        ..BandParams::default_for(Shape::Bell)
    }
}

fn low_cut(slope: Slope) -> BandParams {
    BandParams {
        slope,
        ..BandParams::default_for(Shape::LowCut)
    }
}

/// The Q a Bell at Q 1 ends on after `events` on its dot with `mods`.
fn q_after(events: &[(u64, f64)], mods: Modifiers) -> f64 {
    let mut d = Display::new(&[bell()]);
    d.stream(0, events, mods);
    d.params(0).q
}

/// Two whole notches 96 ms apart from 1000 ms.
const WHOLE_96: [(u64, f64); 2] = [(1000, 1.0), (1096, 1.0)];

/// The same two notches as sixteen 0.125-notch turns 12 ms apart (the same speed: 1 notch in
/// 96 ms).
fn eighths_12ms() -> Vec<(u64, f64)> {
    (0..16).map(|i| (1000 + 12 * i, 0.125)).collect()
}

/// Whole notches keep today's values: one isolated notch, two notches 96 ms apart, plain and
/// Shift; a notch 500 ms and more after the last is isolated again.
#[test]
fn row_31_whole_notches_unchanged() {
    assert!((q_after(&[(1000, 1.0)], NONE) - ONE_NOTCH).abs() < SIX_DECIMALS);
    assert!((q_after(&WHOLE_96, NONE) - TWO_NOTCHES_96).abs() < SIX_DECIMALS);
    assert!((q_after(&WHOLE_96, SHIFT) - TWO_SHIFT_96).abs() < SIX_DECIMALS);
    // A two-notch event 96 ms after a notch: each of its notches at ×500/96, as today
    // (1600^(−0.004 · (1 + 2 · 500 / 96))); a first two-notch event 1600^−0.008.
    let double = q_after(&[(1000, 1.0), (1096, 2.0)], NONE);
    assert!((double - 0.713_968).abs() < SIX_DECIMALS, "{double}");
    let first = q_after(&[(1000, 2.0)], NONE);
    assert!((first - 0.942_686).abs() < SIX_DECIMALS, "{first}");
    let apart = q_after(&[(1000, 1.0), (1500, 1.0)], NONE);
    assert!(
        (apart - ONE_NOTCH * ONE_NOTCH).abs() < SIX_DECIMALS,
        "{apart}"
    );
}

/// The fault: sixteen 0.125 turns 12 ms apart once drove Q to its floor (each fragment took the
/// full ×41.7 of its own 12 ms); now they land on the two whole notches' Q, plain and Shift.
/// As pixels at the display's 50 px a notch (6.25 px a turn) the same.
#[test]
fn row_31_fragments_take_the_scrolling_speed() {
    let frag = q_after(&eighths_12ms(), NONE);
    assert!((frag - TWO_NOTCHES_96).abs() < SIX_DECIMALS, "{frag}");
    assert!((frag / q_after(&WHOLE_96, NONE) - 1.0).abs() < SAME_Q_RATIO);
    let shift = q_after(&eighths_12ms(), SHIFT);
    assert!((shift - TWO_SHIFT_96).abs() < SIX_DECIMALS, "{shift}");
    let px: Vec<(u64, f64)> = (0..16)
        .map(|i| (1000 + 12 * i, 6.25 / k::WHEEL_PX_PER_NOTCH))
        .collect();
    let pixels = q_after(&px, NONE);
    assert!((pixels - TWO_NOTCHES_96).abs() < SIX_DECIMALS, "{pixels}");
}

/// The speed does not hang on how events arrive: two 1/12-notch turns per 16 ms frame with the
/// same time (a batch), ten 0.1 turns a notch (their sum one notch only to rounding), 0.02-notch
/// turns 2 ms apart (finer than the kept turns: their own speed) and 0.3-notch turns 30 ms apart
/// (across notch boundaries) each give the whole notches' Q at the same speed.
#[test]
fn row_31_speed_is_distance_over_time() {
    let batched: Vec<(u64, f64)> = (0..24).map(|i| (1000 + 16 * (i / 2), 1.0 / 12.0)).collect();
    assert!((q_after(&batched, NONE) - TWO_NOTCHES_96).abs() < SIX_DECIMALS);
    // Two notches 100 ms apart: 1600^(−0.004 · 6) = 0.837724.
    let tenths: Vec<(u64, f64)> = (0..20).map(|i| (1000 + 10 * i, 0.1)).collect();
    assert!((q_after(&tenths, NONE) - 0.837_724).abs() < SIX_DECIMALS);
    let fine: Vec<(u64, f64)> = (0..100).map(|i| (1000 + 2 * i, 0.02)).collect();
    assert!((q_after(&fine, NONE) - 0.837_724).abs() < SIX_DECIMALS);
    // Six notches 100 ms apart: 1600^(−0.004 · 26) = 0.464271.
    let thirds: Vec<(u64, f64)> = (0..20).map(|i| (1000 + 30 * i, 0.3)).collect();
    assert!((q_after(&thirds, NONE) - 0.464_271).abs() < SIX_DECIMALS);
    let six: Vec<(u64, f64)> = (0..6).map(|i| (1000 + 100 * i, 1.0)).collect();
    assert!((q_after(&six, NONE) - 0.464_271).abs() < SIX_DECIMALS);
}

/// During a held dot drag the same: two notches up 96 ms apart and the sixteen fragments raise
/// Q alike, plain and Shift.
#[test]
fn row_31_fragments_during_a_drag() {
    let drag_q = |events: &[(u64, f64)], mods: Modifiers| {
        let mut d = Display::new(&[bell()]);
        let pos = d.at(0);
        d.send(InputEvent::Press {
            button: Button::Left,
            pos,
            mods: NONE,
            clicks: 1,
            t_ms: 1,
        });
        let below = Point::new(pos.x, pos.y + 20.0);
        d.send(InputEvent::Move {
            pos: below,
            mods: NONE,
            t_ms: 2,
        });
        for &(t, n) in events {
            d.turn(below, n, mods, t);
        }
        d.params(0).q
    };
    let whole = drag_q(&WHOLE_96, NONE);
    assert!(
        (whole - TWO_NOTCHES_96_DRAG).abs() < SIX_DECIMALS,
        "{whole}"
    );
    let frag = drag_q(&eighths_12ms(), NONE);
    assert!((frag / whole - 1.0).abs() < SAME_Q_RATIO, "{frag}");
    let shift = drag_q(&eighths_12ms(), SHIFT);
    assert!((shift - TWO_SHIFT_96_DRAG).abs() < SIX_DECIMALS, "{shift}");
}

/// A Low Cut's dot: eight 0.125 turns up step 12 → 18 dB/oct at the eighth and send nothing
/// before; Shift's eight make one fine step (12 → 12.3); +0.5 then −0.5 steps nothing, and the
/// carry is then empty (another +0.5 steps nothing either).
#[test]
fn row_31_cut_dot_slope_adds_fractions() {
    let mut d = Display::new(&[low_cut(db(12.0))]);
    let pos = d.at(0);
    let s = ParamId::Band(d.ids[0], BandParam::Slope);
    for i in 0..7 {
        let actions = d.turn(pos, 0.125, NONE, 1000 + 12 * i);
        assert!(actions.is_empty(), "turn {}: {actions:?}", i + 1);
    }
    assert!(d.mock.calls().is_empty(), "no host call before the step");
    d.turn(pos, 0.125, NONE, 1084);
    assert_eq!(d.params(0).slope, db(18.0));
    let set = Call::Set(s, ParamValue::Slope(db(18.0)));
    assert_eq!(d.mock.calls(), [Call::Begin(s), set, Call::End(s)]);

    let mut d = Display::new(&[low_cut(db(12.0))]);
    for i in 0..8 {
        d.turn(pos, 0.125, SHIFT, 1000 + 12 * i);
        let want = if i < 7 { db(12.0) } else { db(12.3) };
        assert_eq!(d.params(0).slope, want, "Shift turn {}", i + 1);
    }

    let mut d = Display::new(&[low_cut(db(12.0))]);
    for (t, n) in [(1000, 0.5), (1010, -0.5), (1020, 0.5)] {
        assert!(d.turn(pos, n, NONE, t).is_empty(), "{n} at {t}");
    }
    assert!(d.mock.calls().is_empty());
}

/// The remainder belongs to its dot: half a notch on B1 does not carry to B2, and coming back to
/// B1 it is gone; a turn on a Bell between drops it too; plain and Shift carry apart.
#[test]
fn row_31_cut_dot_remainder_per_target() {
    let b2 = BandParams {
        freq_hz: 4000.0,
        ..low_cut(db(12.0))
    };
    let mut d = Display::new(&[low_cut(db(12.0)), b2]);
    d.eq.clear_selection();
    let (p1, p2) = (d.at(0), d.at(1));
    assert!(d.turn(p1, 0.5, NONE, 1000).is_empty());
    assert!(d.turn(p2, 0.5, NONE, 1010).is_empty(), "B1's half on B2");
    assert!(d.turn(p1, 0.5, NONE, 1020).is_empty(), "B1's half gone");
    assert!(d.mock.calls().is_empty());
    d.turn(p1, 0.5, NONE, 1030);
    assert_eq!(d.params(0).slope, db(18.0), "two halves on B1");

    let other = BandParams {
        freq_hz: 4000.0,
        ..bell()
    };
    let mut d = Display::new(&[low_cut(db(12.0)), other]);
    d.eq.clear_selection();
    let (cut, bell_at) = (d.at(0), d.at(1));
    d.turn(cut, 0.5, NONE, 1000);
    d.turn(bell_at, 0.25, NONE, 1010);
    assert!(
        d.turn(cut, 0.5, NONE, 1020).is_empty(),
        "dropped by the Bell"
    );

    let mut d = Display::new(&[low_cut(db(12.0))]);
    d.turn(cut, 0.5, NONE, 1000);
    assert!(d.turn(cut, 0.5, SHIFT, 1010).is_empty(), "Shift apart");
    d.turn(cut, 0.5, NONE, 1020);
    assert_eq!(d.params(0).slope, db(18.0), "the plain half kept");
    d.turn(cut, 0.5, SHIFT, 1030);
    assert_eq!(d.params(0).slope, db(18.3), "the Shift half kept");

    // A wheel during a held drag of the dot (its Q, `on_drag`) drops it too.
    let mut d = Display::new(&[low_cut(db(12.0))]);
    d.turn(cut, 0.5, NONE, 1000);
    d.send(InputEvent::Press {
        button: Button::Left,
        pos: cut,
        mods: NONE,
        clicks: 1,
        t_ms: 1100,
    });
    let right = Point::new(cut.x + 20.0, cut.y);
    d.send(InputEvent::Move {
        pos: right,
        mods: NONE,
        t_ms: 1110,
    });
    d.turn(right, 1.0, NONE, 1120);
    d.send(InputEvent::Release {
        button: Button::Left,
        pos: right,
        mods: NONE,
    });
    let moved = d.at(0);
    assert!(
        d.turn(moved, 0.5, NONE, 3000).is_empty(),
        "dropped by the drag's wheel"
    );
    assert_eq!(d.params(0).slope, db(12.0));
}

/// The carry's snap (a Windows precision touchpad sends 12 / 120 or 10 / 120 of a line): ten
/// 0.1-notch turns step at the tenth, and twelve 1/12-notch turns — whose f32 sum is 0.99999988 —
/// at the twelfth, not the thirteenth.
#[test]
fn row_31_cut_dot_slope_snaps_to_whole_steps() {
    for (n, turns) in [(0.1, 10), (1.0 / 12.0, 12)] {
        let mut d = Display::new(&[low_cut(db(12.0))]);
        let pos = d.at(0);
        for i in 1..=turns {
            d.turn(pos, n, NONE, 1000 + 10 * i);
            let want = if i < turns { db(12.0) } else { db(18.0) };
            assert_eq!(d.params(0).slope, want, "{n}: turn {i}");
        }
    }
}

/// Undo through the app: a fragment stream on a cut's slope is one undo state while its steps
/// come within 525 ms of each other (the turns 10, 10 and 515 ms apart), two at 530 ms (10, 10,
/// 520); turns that step nothing neither join nor part the burst.
#[test]
fn row_31_fragment_undo_grouping() {
    for (last, states) in [(1535, 1), (1540, 2)] {
        let mut eq = EqState::default();
        eq.snapshot.display_range = DisplayRange::Db30;
        let b = eq.create_band(low_cut(db(12.0))).expect("a band");
        let mock = MockBackend::new(eq.snapshot.clone());
        let mut app = SauceApp::with_regions(Arc::new(mock.clone()), &Regions::PRODUCT);
        app.state_mut().select_only(b);
        let layout = product_layout(DisplayRange::Db30);
        let size = crate::scenes::REFERENCE_SIZE;
        let pos = node_pos(&app.state().snapshot.band(b).params, &layout);
        for t_ms in [1000, 1010, 1020, last] {
            let event = InputEvent::Scroll {
                pos,
                notches: 0.5,
                mods: NONE,
                t_ms,
            };
            app.update(Message::Interaction { event, size });
        }
        let slope = app.state().snapshot.band(b).params.slope;
        assert_eq!(slope, db(24.0), "two steps, last at {last}");
        assert_eq!(app.state().undo.past.len(), states, "last at {last}");
        mock.assert_bracketed();
    }
}
