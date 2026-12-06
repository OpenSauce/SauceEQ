//! Shift + wheel on a slope (#21): the fine step in host-index space on a cut's dot, on the
//! parameter box's slope value and on the band panel's slope text. Expected slopes are the host
//! index map's literals (`sauceeq_dsp::band::SLOPE_INDEX_DB`, index ± 0.05 = 1/20 of the step
//! between two list entries): 6 + 6 / 20 = 6.3, 36 + 12 / 20 = 36.6, 72 + 24 / 20 = 73.2.
// Tests may index and panic: a panic is a failed test.
#![allow(clippy::indexing_slicing, clippy::panic)]

use std::sync::Arc;

use iced::Event;
use iced::keyboard::{Event::ModifiersChanged, Modifiers as IcedModifiers};
use sauceeq_dsp::band::{BandId, BandParams, Shape, Slope, SlopeStep};

use crate::app::{Message, SauceApp};
use crate::backend::{BandParam, Call, DisplayRange, EqSnapshot, MockBackend, ParamId, ParamValue};
use crate::graph::geometry::{Point, node_pos, product_layout};
use crate::graph::interaction::{Action, InputEvent, Interaction, Modifiers, apply, handle};
use crate::model::EqState;
use crate::param_display::edit::{self, fine_slope, stepped_slope};
use crate::param_display::{Event as BoxEvent, Field};
use crate::regions::Regions;
use crate::smoke_tests::reset_and_slope_wheel::{low_cut, notch, slope_text};
use crate::smoke_tests::{Rig, rig_selected_by, undo_depth};

const SHIFT: Modifiers = Modifiers {
    shift: true,
    ctrl: false,
    alt: false,
};

fn db(v: f32) -> Slope {
    Slope::DbPerOct(v)
}

fn band(shape: Shape, slope: Slope) -> BandParams {
    BandParams {
        slope,
        ..BandParams::default_for(shape)
    }
}

/// `p`'s slope after a Shift turn of `notches` on the box / panel (no lower stop).
fn shift(p: &BandParams, notches: f32) -> Option<Slope> {
    stepped_slope(p, notches, true, None)
}

fn slopes_of(ids: &[BandId]) -> Vec<ParamId> {
    ids.iter()
        .map(|&b| ParamId::Band(b, BandParam::Slope))
        .collect()
}

fn gesture_calls(id: ParamId, slope: Slope) -> [Call; 3] {
    let set = Call::Set(id, ParamValue::Slope(slope));
    [Call::Begin(id), set, Call::End(id)]
}

/// One notch at several slopes, in index space: 1/20 of the step to the neighbouring entry.
#[test]
fn row_21_fine_step_in_index_space() {
    let up = [
        (6.0, 6.3),
        (12.0, 12.3),
        (36.0, 36.6),
        (48.0, 49.2),
        (72.0, 73.2),
        (0.0, 0.3),
    ];
    for (from, to) in up {
        let p = band(Shape::LowCut, db(from));
        assert_eq!(shift(&p, 1.0), Some(db(to)), "{from} up");
    }
    // Down: into the span below the entry (36: 30 + 6 × 0.95; 96: 72 + 24 × 0.95).
    for (from, to) in [(36.0, 35.7), (6.0, 5.7), (72.0, 70.8), (96.0, 94.8)] {
        let p = band(Shape::LowCut, db(from));
        assert_eq!(shift(&p, -1.0), Some(db(to)), "{from} down");
    }
    // Twenty notches are one list step, exactly; three notches in one event step three times.
    let six = band(Shape::LowCut, db(6.0));
    assert_eq!(shift(&six, 20.0), Some(db(12.0)));
    assert_eq!(shift(&six, 3.0), Some(db(6.9)));
    let mut p = six;
    for _ in 0..20 {
        p.slope = shift(&p, 1.0).expect("a step");
    }
    assert_eq!(p.slope, db(12.0), "twenty single notches");
    // A touchpad's fraction of a notch is no step.
    assert_eq!(shift(&six, 0.6), None);
}

/// The ends: the shape's range clamps; Brickwall sits above 96 on the cuts only (index ≥ 9.5),
/// one notch from 96 either way; Even Tilt has no slope.
#[test]
fn row_21_fine_step_clamps_and_brickwall_on_cuts_only() {
    for cut in [Shape::LowCut, Shape::HighCut] {
        assert_eq!(shift(&band(cut, db(96.0)), 1.0), Some(Slope::Brickwall));
        assert_eq!(shift(&band(cut, Slope::Brickwall), 1.0), None, "the top");
        assert_eq!(shift(&band(cut, Slope::Brickwall), -1.0), Some(db(96.0)));
        assert_eq!(shift(&band(cut, db(0.0)), -1.0), None, "the bottom");
        assert_eq!(shift(&band(cut, db(95.0)), 1.0), Some(db(96.0)));
        assert_eq!(shift(&band(cut, db(96.0)), 400.0), Some(Slope::Brickwall));
        assert_eq!(shift(&band(cut, db(96.0)), -400.0), Some(db(0.0)));
    }
    for other in [Shape::Bell, Shape::LowShelf, Shape::Notch, Shape::AllPass] {
        assert_eq!(
            shift(&band(other, db(96.0)), 1.0),
            None,
            "{other:?}: 96 is its top"
        );
        assert_eq!(fine_slope(other, db(96.0), SlopeStep::Steeper), db(96.0));
    }
    assert_eq!(shift(&band(Shape::Bell, db(12.0)), -1.0), None, "Bell's 12");
    assert_eq!(shift(&band(Shape::Bell, db(12.1)), -1.0), Some(db(12.0)));
    assert_eq!(shift(&band(Shape::TiltShelf, db(6.0)), -1.0), None);
    assert_eq!(
        shift(&band(Shape::FlatTilt, db(6.0)), 1.0),
        None,
        "no slope"
    );
}

/// Every shape with a slope takes the step; the plain wheel still steps the fixed list.
#[test]
fn row_21_every_shape_with_a_slope_and_plain_unchanged() {
    let shapes = [
        (Shape::LowCut, 12.3),
        (Shape::HighCut, 12.3),
        (Shape::Notch, 12.3),
        (Shape::BandPass, 0.3),
        (Shape::Bell, 12.3),
        (Shape::LowShelf, 12.3),
        (Shape::HighShelf, 12.3),
        (Shape::TiltShelf, 6.3),
        (Shape::AllPass, 6.3),
    ];
    for (shape, want) in shapes {
        let p = BandParams::default_for(shape);
        assert_eq!(shift(&p, 1.0), Some(db(want)), "{shape:?}");
        let plain = stepped_slope(&p, 1.0, false, None);
        let fixed = p.slope.next_fixed(shape, SlopeStep::Steeper);
        assert_eq!(plain, Some(fixed), "{shape:?}: plain");
    }
    let between = band(Shape::LowCut, db(12.3));
    assert_eq!(stepped_slope(&between, 1.0, false, None), Some(db(18.0)));
}

/// The display: a machine, a recording mock, `bands` created (the first selected).
fn display(bands: &[BandParams]) -> (Interaction, EqState, MockBackend, Vec<BandId>) {
    let mut eq = EqState::default();
    eq.snapshot.display_range = DisplayRange::Db30;
    let ids: Vec<BandId> = bands.iter().filter_map(|&p| eq.create_band(p)).collect();
    eq.select_only(ids[0]);
    let mock = MockBackend::new(eq.snapshot.clone());
    (Interaction::default(), eq, mock, ids)
}

/// One wheel event of `notches` at `pos` with `mods` at `t_ms` on the display's machine.
fn scroll(
    m: &mut Interaction,
    eq: &EqState,
    (pos, notches): (Point, f64),
    mods: Modifiers,
    t_ms: u64,
) -> Vec<Action> {
    let layout = product_layout(DisplayRange::Db30);
    let event = InputEvent::Scroll {
        pos,
        notches,
        mods,
        t_ms,
    };
    handle(m, eq, &layout, event)
}

/// Shift + wheel on a cut's dot: its slope by the fine step, begin / set / end per notch; down
/// it stops at the dot wheel's 6 dB/oct floor; on the cut's curve nothing; a Bell's dot keeps
/// the fine Q step.
#[test]
fn row_21_shift_wheel_on_a_cut_dot() {
    let layout = product_layout(DisplayRange::Db30);
    let (mut m, mut eq, mock, ids) = display(&[band(Shape::LowCut, db(12.0))]);
    let s = ParamId::Band(ids[0], BandParam::Slope);
    for (t, want) in [(1000, 12.3), (1100, 12.6)] {
        mock.clear_calls();
        let at = node_pos(&eq.snapshot.band(ids[0]).params, &layout);
        let actions = scroll(&mut m, &eq, (at, 1.0), SHIFT, t);
        apply(&actions, &mut eq, &mock);
        let p = eq.snapshot.band(ids[0]).params;
        assert_eq!(p, band(Shape::LowCut, db(want)), "the slope alone");
        assert_eq!(mock.calls(), gesture_calls(s, db(want)));
    }
    // The floor: 6.3 → 6, then nothing.
    let (mut m, mut eq, mock, ids) = display(&[band(Shape::LowCut, db(6.3))]);
    let at = node_pos(&eq.snapshot.band(ids[0]).params, &layout);
    let actions = scroll(&mut m, &eq, (at, -1.0), SHIFT, 1000);
    apply(&actions, &mut eq, &mock);
    assert_eq!(eq.snapshot.band(ids[0]).params.slope, db(6.0));
    let more = scroll(&mut m, &eq, (at, -1.0), SHIFT, 2000);
    assert!(more.is_empty(), "6 is the dot's floor: {more:?}");
    // A step that would cross the floor stops on it (6.1 → 5.8 on the map, 6 on the dot); below
    // the floor a notch down changes nothing and sends no gesture (3 → 2.7 on the map).
    for (from, want) in [(6.1, Some(6.0)), (3.0, None)] {
        let (mut m, mut eq, mock, ids) = display(&[band(Shape::LowCut, db(from))]);
        let at = node_pos(&eq.snapshot.band(ids[0]).params, &layout);
        let actions = scroll(&mut m, &eq, (at, -1.0), SHIFT, 1000);
        apply(&actions, &mut eq, &mock);
        let slope = eq.snapshot.band(ids[0]).params.slope;
        let s = ParamId::Band(ids[0], BandParam::Slope);
        match want {
            Some(to) => {
                assert_eq!(slope, db(to), "{from} down");
                assert_eq!(mock.calls(), gesture_calls(s, db(to)), "{from} down");
            }
            None => {
                assert_eq!(slope, db(from), "{from} down: unchanged");
                assert!(
                    actions.is_empty() && mock.calls().is_empty(),
                    "{from}: no gesture"
                );
            }
        }
    }
    // The cut's curve, off its dot (an octave above, in the pass band): nothing.
    let curve = Point::new(layout.pointer_x_of_freq(2000.0), layout.y_of_db(0.0));
    let off = scroll(&mut m, &eq, (curve, 1.0), SHIFT, 3000);
    assert!(off.is_empty(), "the cut's curve: {off:?}");
    // A Bell's dot: Shift still steps Q, not the slope.
    let (mut m, eq, _, ids) = display(&[band(Shape::Bell, db(12.0))]);
    let at = node_pos(&eq.snapshot.band(ids[0]).params, &layout);
    let actions = scroll(&mut m, &eq, (at, 1.0), SHIFT, 1000);
    let q = ParamId::Band(ids[0], BandParam::Q);
    assert_eq!(actions.first(), Some(&Action::BeginGesture(vec![q])));
}

/// The box's slope value: Shift steps the box's band and the other selected bands with a slope,
/// in one gesture; the plain wheel steps the fixed list.
#[test]
fn row_21_shift_wheel_on_the_box_slope_value() {
    let layout = product_layout(DisplayRange::Db30);
    let bands = [band(Shape::LowCut, db(36.0)), band(Shape::Bell, db(72.0))];
    let (_, mut eq, mock, ids) = display(&bands);
    eq.toggle_select(ids[1]);
    let actions = edit::wheel(&eq, &layout, (ids[0], Field::Slope), 1.0, true);
    let slopes = slopes_of(&ids);
    assert_eq!(actions.first(), Some(&Action::BeginGesture(slopes.clone())));
    assert_eq!(actions.last(), Some(&Action::EndGesture(slopes)));
    apply(&actions, &mut eq, &mock);
    let got = ids.iter().map(|&b| eq.snapshot.band(b).params.slope);
    assert_eq!(got.collect::<Vec<_>>(), [db(36.6), db(73.2)]);
    let actions = edit::wheel(&eq, &layout, (ids[0], Field::Slope), 1.0, false);
    apply(&actions, &mut eq, &mock);
    let got = ids.iter().map(|&b| eq.snapshot.band(b).params.slope);
    assert_eq!(got.collect::<Vec<_>>(), [db(48.0), db(96.0)], "plain");
    mock.assert_bracketed();
}

/// The undo rule through the app (`OpenNotch::joins`): the dot's, the box's and the panel slope
/// text's Shift notches on one slope up to 525 ms apart are one undo state, farther apart one
/// each.
#[test]
fn row_21_shift_wheel_undo_rule() {
    let mut eq = EqState::default();
    eq.snapshot.display_range = DisplayRange::Db30;
    let b = eq
        .create_band(band(Shape::LowCut, db(12.0)))
        .expect("a band");
    let mock = MockBackend::new(eq.snapshot.clone());
    let mut app = SauceApp::with_regions(Arc::new(mock.clone()), &Regions::PRODUCT);
    app.state_mut().select_only(b);
    let layout = product_layout(DisplayRange::Db30);
    let size = crate::scenes::REFERENCE_SIZE;
    let slope = |app: &SauceApp| app.state().snapshot.band(b).params.slope;
    let depth = |app: &SauceApp| app.state().undo.past.len();

    // The dot: 1000 / 1500 ms join (500 ms apart), 2100 ms does not (600 ms).
    for t_ms in [1000, 1500, 2100] {
        let pos = node_pos(&app.state().snapshot.band(b).params, &layout);
        let event = InputEvent::Scroll {
            pos,
            notches: 1.0,
            mods: SHIFT,
            t_ms,
        };
        app.update(Message::Interaction { event, size });
    }
    assert_eq!((slope(&app), depth(&app)), (db(12.9), 2), "dot");
    app.update(Message::Undo);
    assert_eq!(slope(&app), db(12.6));
    app.update(Message::Undo);
    assert_eq!(slope(&app), db(12.0), "one Undo for the burst");

    // The box's slope value, on its own clock: 520 ms joins, 580 ms does not.
    for t_ms in [10_000, 10_520, 11_100] {
        let event = BoxEvent::Wheel {
            band: b,
            field: Field::Slope,
            notches: 1.0,
            fine: true,
            t_ms,
        };
        app.update(Message::ParamDisplay(event));
    }
    assert_eq!((slope(&app), depth(&app)), (db(12.9), 2), "box");
    app.update(Message::Undo);
    app.update(Message::Undo);
    assert_eq!((slope(&app), depth(&app)), (db(12.0), 0));

    // The panel's slope text, on its own clock: 525 ms joins, 526 ms does not.
    for t_ms in [20_000, 20_525, 21_051] {
        let (notches, fine) = (1.0, true);
        app.update(Message::PanelSlopeWheel {
            notches,
            fine,
            t_ms,
        });
    }
    assert_eq!((slope(&app), depth(&app)), (db(12.9), 2), "panel");
    app.update(Message::Undo);
    assert_eq!(slope(&app), db(12.6));
    app.update(Message::Undo);
    assert_eq!(
        (slope(&app), depth(&app)),
        (db(12.0), 0),
        "one Undo for the burst"
    );
    mock.assert_bracketed();
}

/// The panel's slope text through the app (#41): 20 Shift notches each within the 525 ms window
/// of the last are one undo state — one Undo takes the slope from 18 back to 12 — while each is
/// still its own host gesture (begin / set / end on the slope, 20 times); a pause longer than
/// the window starts a second state, and a notch of another wheel (the box's) never joins.
#[test]
fn row_41_panel_slope_wheel_groups_its_undo() {
    let mut eq = EqState::default();
    eq.snapshot.display_range = DisplayRange::Db30;
    let b = eq
        .create_band(band(Shape::LowCut, db(12.0)))
        .expect("a band");
    let mock = MockBackend::new(eq.snapshot.clone());
    let mut app = SauceApp::with_regions(Arc::new(mock.clone()), &Regions::PRODUCT);
    app.state_mut().select_only(b);
    let id = ParamId::Band(b, BandParam::Slope);
    let slope = |app: &SauceApp| app.state().snapshot.band(b).params.slope;
    let depth = |app: &SauceApp| app.state().undo.past.len();
    let panel = |app: &mut SauceApp, t_ms: u64| {
        let (notches, fine) = (1.0, true);
        app.update(Message::PanelSlopeWheel {
            notches,
            fine,
            t_ms,
        });
    };

    // 20 fine notches, 100 ms apart (and the last two 525 ms): one state, 20 host gestures.
    mock.clear_calls();
    let times: Vec<u64> = (0..19).map(|i| 5_000 + 100 * i).chain([7_325]).collect();
    for &t_ms in &times {
        panel(&mut app, t_ms);
    }
    assert_eq!(
        (slope(&app), depth(&app)),
        (db(18.0), 1),
        "20 notches, one state"
    );
    let begins = mock
        .calls()
        .iter()
        .filter(|c| **c == Call::Begin(id))
        .count();
    let ends = mock.calls().iter().filter(|c| **c == Call::End(id)).count();
    assert_eq!((begins, ends), (20, 20), "one host gesture per notch");
    app.update(Message::Undo);
    assert_eq!((slope(&app), depth(&app)), (db(12.0), 0), "one Undo");
    app.update(Message::Redo);
    assert_eq!(slope(&app), db(18.0), "one Redo");
    app.update(Message::Undo);

    // A pause of 600 ms (> 525) between the 10th and the 11th notch: two states.
    let times: Vec<u64> = (0..10)
        .map(|i| 9_000 + 100 * i)
        .chain((0..10).map(|i| 10_500 + 100 * i))
        .collect();
    for &t_ms in &times {
        panel(&mut app, t_ms);
    }
    assert_eq!(
        (slope(&app), depth(&app)),
        (db(18.0), 2),
        "a pause: two states"
    );
    app.update(Message::Undo);
    assert_eq!(slope(&app), db(15.0));
    app.update(Message::Undo);
    assert_eq!((slope(&app), depth(&app)), (db(12.0), 0));

    // The box's notch 100 ms after the panel's is another wheel: a state of its own.
    panel(&mut app, 20_000);
    let event = BoxEvent::Wheel {
        band: b,
        field: Field::Slope,
        notches: 1.0,
        fine: true,
        t_ms: 20_100,
    };
    app.update(Message::ParamDisplay(event));
    assert_eq!((slope(&app), depth(&app)), (db(12.6), 2), "another wheel");
    mock.assert_bracketed();
}

/// The product rig on a backend holding `snapshot` (`Rig::product_with`, private to the rig).
fn product_with(snapshot: EqSnapshot) -> Rig {
    Rig::with_regions(snapshot, &Regions::PRODUCT)
}

/// Through iced: with Shift held (`ModifiersChanged`), a notch on the panel's slope text and one
/// on the cut's dot each step the slope by the fine step — begin / set / end on the slope once,
/// the slope alone, one undo state each; Shift released, the next notch steps the fixed list.
#[test]
fn row_21_shift_wheel_through_iced() {
    let mut rig = rig_selected_by(product_with, &[low_cut(db(12.0))]);
    let id = rig.app.state().used_bands()[0];
    let s = ParamId::Band(id, BandParam::Slope);
    rig.send_event(Event::Keyboard(ModifiersChanged(IcedModifiers::SHIFT)));
    let (x, y) = slope_text(&rig);
    rig.move_to(x, y);
    rig.mock.clear_calls();
    notch(&mut rig, 1.0);
    assert_eq!(rig.only(), low_cut(db(12.3)), "panel: the slope alone");
    assert_eq!(rig.mock.calls(), gesture_calls(s, db(12.3)));
    assert_eq!(undo_depth(&rig), 1);
    let (cx, cy) = rig.centre(&rig.only());
    rig.move_to(cx as f32, cy as f32);
    rig.mock.clear_calls();
    notch(&mut rig, 1.0);
    assert_eq!(rig.only(), low_cut(db(12.6)), "dot: the slope alone");
    assert_eq!(rig.mock.calls(), gesture_calls(s, db(12.6)));
    assert_eq!(undo_depth(&rig), 2, "a state of its own (another wheel)");
    rig.send_event(Event::Keyboard(ModifiersChanged(IcedModifiers::empty())));
    notch(&mut rig, 1.0);
    assert_eq!(rig.only().slope, db(18.0), "plain: the next fixed slope");
    assert_eq!(rig.mock.snapshot(), rig.app.state().snapshot);
}
