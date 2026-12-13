//! The Dynamic switch, the section's switches, the block's width and place, the live feed and
//! the band menu's row: product tests with SauceEQ's own numbers, on the product layout.

use std::sync::Arc;
use std::time::Instant;

use iced::{Point, Size, Vector};
use sauceeq_dsp::band::{BandId, BandParams, Shape};

use super::{Part, active, block_width};
use crate::app::{Message, SauceApp};
use crate::backend::params::{BandDynamics, BandSlot, EqSnapshot};
use crate::backend::{BandParam, Call, DynamicsLive, MockBackend, ParamId, ParamValue};
use crate::menus::context::Target;
use crate::menus::context::actions;
use crate::menus::context::items::{self, Command, Row};
use crate::panel::{Model, PanelButton, widget};
use crate::regions::Regions;

/// The default window.
const SIZE: Size = Size::new(1312.0, 668.0);

fn id(i: u8) -> BandId {
    BandId::new(i).expect("band id")
}

/// The app on the product layout over bands `(slot, shape)` at 1 kHz, the first one selected.
fn app(bands: &[(u8, Shape)]) -> (SauceApp, MockBackend) {
    app_with(bands, |_| {})
}

/// [`app`] with `edit` applied to the snapshot first.
fn app_with(bands: &[(u8, Shape)], edit: impl FnOnce(&mut EqSnapshot)) -> (SauceApp, MockBackend) {
    let mut snapshot = EqSnapshot::default();
    for &(i, shape) in bands {
        let params = BandParams {
            shape,
            freq_hz: 1000.0,
            gain_db: if shape.has_gain() { 3.0 } else { 0.0 },
            ..BandParams::default()
        };
        snapshot.bands[usize::from(i)] = BandSlot {
            used: true,
            params,
            solo: false,
        };
    }
    edit(&mut snapshot);
    let mock = MockBackend::new(snapshot);
    let mut app = SauceApp::with_regions(Arc::new(mock.clone()), &Regions::PRODUCT);
    app.update(Message::Resized(SIZE));
    if let Some(&(first, _)) = bands.first() {
        app.state_mut().select_only(id(first));
    }
    (app, mock)
}

fn press(app: &mut SauceApp, button: PanelButton) {
    app.update(Message::PanelPress { button, size: SIZE });
}

fn depth(app: &SauceApp) -> usize {
    app.state().undo.past.len()
}

fn dynamics(app: &SauceApp, i: u8) -> BandDynamics {
    app.state().snapshot.dynamics[usize::from(i)]
}

/// The values the backend was sent, in order.
fn sets(mock: &MockBackend) -> Vec<(ParamId, ParamValue)> {
    let set = |c: Call| match c {
        Call::Set(p, v) => Some((p, v)),
        _ => None,
    };
    mock.calls().into_iter().filter_map(set).collect()
}

fn dyn_id(i: u8, p: BandParam) -> ParamId {
    ParamId::Band(id(i), p)
}

/// The Dynamic switch on a static Bell (band 3, 1 kHz): only `band_dyn_3` is written, true, and
/// the band opens with the defaults — Auto on, range −6 dB; one host gesture, one undo state;
/// Undo makes it static again.
#[test]
fn the_switch_makes_a_static_band_dynamic_with_the_defaults() {
    let (mut app, mock) = app(&[(2, Shape::Bell)]);
    press(&mut app, PanelButton::Dynamic);
    let d = dynamics(&app, 2);
    assert!(d.on && d.auto, "{d:?}");
    assert_eq!(d.range_db, -6.0);
    assert_eq!(
        sets(&mock),
        [(dyn_id(2, BandParam::Dynamic), ParamValue::Bool(true))]
    );
    mock.assert_bracketed();
    assert_eq!(depth(&app), 1);
    // The release on the switch adds nothing: the press acted.
    app.update(Message::PanelButton {
        button: PanelButton::Dynamic,
        size: SIZE,
    });
    assert!(dynamics(&app, 2).on);
    assert_eq!(depth(&app), 1);
    app.update(Message::Undo);
    assert!(!dynamics(&app, 2).on, "Undo restores Dynamic off");
}

/// Off then on again keeps the range and threshold set before (+9 dB, −50 dBFS): only the
/// switch is written each time.
#[test]
fn off_and_on_again_keeps_the_settings() {
    let (mut app, mock) = app_with(&[(2, Shape::Bell)], |s| {
        s.dynamics[2] = BandDynamics {
            on: true,
            auto: false,
            range_db: 9.0,
            threshold_db: -50.0,
            ..BandDynamics::default()
        };
    });
    press(&mut app, PanelButton::Dynamic);
    assert!(!dynamics(&app, 2).on);
    press(&mut app, PanelButton::Dynamic);
    let d = dynamics(&app, 2);
    assert!(d.on && !d.auto);
    assert_eq!((d.range_db, d.threshold_db), (9.0, -50.0));
    let want = [false, true].map(|on| (dyn_id(2, BandParam::Dynamic), ParamValue::Bool(on)));
    assert_eq!(sets(&mock), want);
    assert_eq!(depth(&app), 2);
}

/// On a Low Cut (no gain) and on a bypassed band the switch is dimmed: a press writes nothing.
#[test]
fn a_dimmed_switch_writes_nothing() {
    let (mut app, mock) = app(&[(0, Shape::LowCut)]);
    press(&mut app, PanelButton::Dynamic);
    assert!(mock.calls().is_empty() && depth(&app) == 0);
    assert!(!dynamics(&app, 0).on);
    let (mut app, mock) = app_with(&[(0, Shape::Bell)], |s| s.bands[0].params.enabled = false);
    press(&mut app, PanelButton::Dynamic);
    assert!(mock.calls().is_empty() && depth(&app) == 0);
}

/// Two bands selected: the switch writes both, one host gesture, one undo state.
#[test]
fn the_switch_acts_on_every_selected_band() {
    let (mut app, mock) = app(&[(0, Shape::Bell), (4, Shape::HighShelf)]);
    app.state_mut().toggle_select(id(4));
    press(&mut app, PanelButton::Dynamic);
    assert!(dynamics(&app, 0).on && dynamics(&app, 4).on);
    let begins: Vec<Call> = mock
        .calls()
        .into_iter()
        .filter(|c| matches!(c, Call::Begin(_)))
        .collect();
    let want = [0, 4].map(|i| Call::Begin(dyn_id(i, BandParam::Dynamic)));
    assert_eq!(begins, want);
    mock.assert_bracketed();
    assert_eq!(depth(&app), 1);
}

/// The detector's cells write `band_det_free`; a press on the chosen cell writes nothing. Auto
/// writes `band_auto`. Each one undo state.
#[test]
fn the_detector_cells_and_auto_write_their_ids() {
    let (mut app, mock) = app_with(&[(1, Shape::Bell)], |s| s.dynamics[1].on = true);
    press(&mut app, PanelButton::DetectorFree);
    assert!(dynamics(&app, 1).free);
    press(&mut app, PanelButton::DetectorFree);
    press(&mut app, PanelButton::DetectorBand);
    assert!(!dynamics(&app, 1).free);
    press(&mut app, PanelButton::Auto);
    assert!(!dynamics(&app, 1).auto);
    let want = [
        (dyn_id(1, BandParam::DetFree), ParamValue::Bool(true)),
        (dyn_id(1, BandParam::DetFree), ParamValue::Bool(false)),
        (dyn_id(1, BandParam::Auto), ParamValue::Bool(false)),
    ];
    assert_eq!(sets(&mock), want);
    mock.assert_bracketed();
    assert_eq!(depth(&app), 3);
}

/// The section's switches do nothing while the band is static (the section is closed) or on a
/// shape without gain (inactive).
#[test]
fn a_closed_or_inactive_section_takes_no_switch() {
    let (mut app, mock) = app(&[(1, Shape::Bell)]);
    press(&mut app, PanelButton::Auto);
    press(&mut app, PanelButton::DetectorFree);
    let (mut gainless, gl) = app_with(&[(1, Shape::Notch)], |s| s.dynamics[1].on = true);
    press(&mut gainless, PanelButton::Auto);
    assert!(mock.calls().is_empty() && gl.calls().is_empty());
    assert_eq!(depth(&app) + depth(&gainless), 0);
}

/// Auto on: Threshold, Attack and Release take no input (values kept); Auto off: they do. The
/// corners take input only while Free; inactive (no gain, or bypassed), nothing does.
#[test]
fn auto_and_the_detector_decide_which_wells_take_input() {
    let model = |edit: fn(&mut EqSnapshot)| {
        let (app, _) = app_with(&[(0, Shape::Bell)], |s| {
            s.dynamics[0].on = true;
            edit(s);
        });
        Model::of(app.state()).expect("shown")
    };
    let timed = [Part::Threshold, Part::Attack, Part::Release];
    let auto = model(|_| {});
    assert!(timed.iter().all(|&p| !active(p, &auto)));
    assert!(active(Part::Range, &auto) && active(Part::Auto, &auto));
    assert!(!active(Part::Low, &auto) && !active(Part::High, &auto));
    let manual = model(|s| s.dynamics[0].auto = false);
    assert!(timed.iter().all(|&p| active(p, &manual)));
    let free = model(|s| s.dynamics[0].free = true);
    assert!(active(Part::Low, &free) && active(Part::High, &free));
    let bypassed = model(|s| s.bands[0].params.enabled = false);
    let gainless = model(|s| s.bands[0].params.shape = Shape::BandPass);
    for m in [bypassed, gainless] {
        assert!(Part::ALL.iter().all(|&p| !active(p, &m)));
    }
}

/// The block's columns and rows for band 0 at 1 kHz in a `size` window.
fn block(edit: fn(&mut EqSnapshot), size: Size) -> (f32, f32, f32, f32) {
    let (mut app, _) = app_with(&[(0, Shape::Bell)], edit);
    app.update(Message::Resized(size));
    let m = Model::of(app.state()).expect("shown");
    let o = widget::origin(&m, size, &Regions::PRODUCT).expect("fits");
    let w = block_width(&m, &Regions::PRODUCT);
    (o.x, o.x + w, o.y, o.y + 126.0)
}

/// The block's width and place: 441 static, 793 dynamic; at 1312 × 668 with the node at 1 kHz
/// 516 … 957 static and 473 … 1266 dynamic (the right clamp W − 46 − 793); at 920 × 384
/// 81 … 874 on rows 227 … 353.
#[test]
fn the_block_widens_and_keeps_inside_the_window() {
    let on = |s: &mut EqSnapshot| s.dynamics[0].on = true;
    assert_eq!(block(|_| {}, SIZE), (516.0, 957.0, 511.0, 637.0));
    assert_eq!(block(on, SIZE), (473.0, 1266.0, 511.0, 637.0));
    let small = Size::new(920.0, 384.0);
    assert_eq!(block(on, small), (81.0, 874.0, 227.0, 353.0));
}

/// A press at block x 600, y 60 lands on the block — not the plot beneath — only while the
/// shown band is dynamic; Auto's cell is a button there only then.
#[test]
fn the_wide_block_takes_presses_only_while_dynamic() {
    for on in [false, true] {
        let (app, _) = app_with(&[(0, Shape::Bell)], |s| s.dynamics[0].on = on);
        let m = Model::of(app.state()).expect("shown");
        let regions = &Regions::PRODUCT;
        let o = widget::origin(&m, SIZE, regions).expect("fits");
        let p = o + Vector::new(600.5, 60.5);
        assert_eq!(widget::body_takes(&m, SIZE, regions, p), on, "dynamic {on}");
        let auto = o + Vector::new(600.5, 20.5);
        let want = on.then_some(PanelButton::Auto);
        assert_eq!(widget::cell_at(&m, regions, auto, o), want);
        // The C1 cell is a button either way; the 793 block's cut corner takes nothing.
        let c1 = o + Vector::new(350.5, 20.5);
        assert_eq!(
            widget::cell_at(&m, regions, c1, o),
            Some(PanelButton::Dynamic)
        );
        let corner = o + Vector::new(792.5, 0.5);
        assert!(!widget::body_takes(&m, SIZE, regions, corner));
        let past = Point::new(o.x + 793.5, o.y + 60.5);
        assert!(!widget::body_takes(&m, SIZE, regions, past));
    }
}

/// Frames run while a used, enabled band on a gain shape is dynamic, and each frame tick reads
/// the band's live values from the backend.
#[test]
fn a_dynamic_band_runs_frames_and_its_live_values_are_read() {
    let (mut app, mock) = app(&[(0, Shape::LowCut)]);
    assert!(!app.animating());
    let (mut app2, _) = app_with(&[(0, Shape::LowCut)], |s| s.dynamics[0].on = true);
    assert!(!app2.animating(), "no gain: the band cannot move");
    app2.update(Message::Tick(Instant::now()));
    let (mut dynamic, mock2) = app_with(&[(0, Shape::Bell)], |s| s.dynamics[0].on = true);
    assert!(dynamic.animating());
    let live = DynamicsLive {
        move_db: -4.0,
        level_dbfs: -22.0,
        threshold_dbfs: -30.0,
    };
    mock2.set_dynamics_live(id(0), Some(live));
    assert_eq!(
        dynamic.dyn_live(id(0)),
        None,
        "read on the tick, not before"
    );
    dynamic.update(Message::Tick(Instant::now()));
    assert_eq!(dynamic.dyn_live(id(0)), Some(live));
    mock2.set_dynamics_live(id(0), None);
    dynamic.update(Message::Tick(Instant::now()));
    assert_eq!(dynamic.dyn_live(id(0)), None);
    app.update(Message::Tick(Instant::now()));
    assert!(mock.calls().is_empty());
}

/// The band menu's `Dynamic` row: right after Bypass, checked while the band is dynamic,
/// dimmed for a shape without gain; chosen, it is the switch's act on the menu's band and the
/// selection with it — one gesture on `band_dyn`.
#[test]
fn the_band_menu_row_is_the_switch() {
    let row = |app: &SauceApp| match &items::band_rows(app.state(), id(0), &[])[1] {
        Row::Action {
            label,
            command,
            enabled,
            checked,
        } => (label.clone(), *command, *enabled, *checked),
        other => panic!("{other:?}"),
    };
    let (mut app, mock) = app(&[(0, Shape::Bell), (3, Shape::Bell)]);
    assert_eq!(
        row(&app),
        ("Dynamic".to_owned(), Command::Dynamic, true, false)
    );
    app.state_mut().toggle_select(id(3));
    let acts = actions::of(app.state(), Target::Band(id(0)), Command::Dynamic, &[]);
    let ids = [0, 3].map(|i| dyn_id(i, BandParam::Dynamic)).to_vec();
    assert_eq!(
        acts.first(),
        Some(&crate::graph::interaction::Action::BeginGesture(
            ids.clone()
        ))
    );
    assert_eq!(
        acts.last(),
        Some(&crate::graph::interaction::Action::EndGesture(ids))
    );
    crate::graph::interaction::apply(&acts, app.state_mut(), &mock);
    assert!(dynamics(&app, 0).on && dynamics(&app, 3).on);
    mock.assert_bracketed();
    assert!(row(&app).3, "checked while dynamic");
    let (low_cut, _) = app_with(&[(0, Shape::LowCut)], |s| s.dynamics[0].on = true);
    assert!(!row(&low_cut).2, "dimmed without gain");
    let none = actions::of(low_cut.state(), Target::Band(id(0)), Command::Dynamic, &[]);
    assert!(none.is_empty());
}

/// The band menu's `Dynamic` row on a bypassed band: disabled, as the switch is dimmed there,
/// and shown checked while the band is dynamic; chosen anyway, it writes nothing. From a band
/// that takes it, the row acts on the bands the switch would act on: every selected used band,
/// a bypassed one and one without gain included.
#[test]
fn the_band_menu_row_is_disabled_on_a_bypassed_band() {
    let (mut app, mock) = app_with(
        &[(0, Shape::Bell), (1, Shape::Bell), (2, Shape::LowCut)],
        |s| {
            s.bands[1].params.enabled = false;
            s.dynamics[1].on = true;
        },
    );
    match &items::band_rows(app.state(), id(1), &[])[1] {
        Row::Action {
            command,
            enabled,
            checked,
            ..
        } => assert_eq!(
            (*command, *enabled, *checked),
            (Command::Dynamic, false, true)
        ),
        other => panic!("{other:?}"),
    }
    let none = actions::of(app.state(), Target::Band(id(1)), Command::Dynamic, &[]);
    assert!(none.is_empty(), "{none:?}");
    app.state_mut().toggle_select(id(1));
    app.state_mut().toggle_select(id(2));
    assert_eq!(app.state().selection.bands().len(), 3);
    let acts = actions::of(app.state(), Target::Band(id(0)), Command::Dynamic, &[]);
    assert_eq!(acts, super::switch(app.state()), "the switch's act");
    let ids = [0, 2].map(|i| dyn_id(i, BandParam::Dynamic)).to_vec();
    assert_eq!(
        acts.first(),
        Some(&crate::graph::interaction::Action::BeginGesture(ids))
    );
    crate::graph::interaction::apply(&acts, app.state_mut(), &mock);
    assert!((0..3).all(|i| dynamics(&app, i).on));
    mock.assert_bracketed();
}

/// The cell under block-local `p` of the panel showing band `i`'s app.
fn cell(app: &SauceApp, (x, y): (f32, f32)) -> Option<PanelButton> {
    let m = Model::of(app.state()).expect("shown");
    let o = widget::origin(&m, SIZE, &Regions::PRODUCT).expect("fits");
    widget::cell_at(&m, &Regions::PRODUCT, o + Vector::new(x, y), o)
}

/// The source's press cells are its drawn cells: the well 663, 40, 120 × 24, `Input` columns
/// 663 … 708 and `Sidechain` 709 … 782, rows 40 … 63; nothing a column or row outside.
#[test]
fn row_c10_source_cells_are_the_drawn_cells() {
    assert_eq!(Part::Source.rect(), [663.0, 40.0, 120.0, 24.0]);
    assert_eq!(super::SOURCE_CELLS, (46.0, 74.0));
    assert_eq!(super::SOURCE_WORDS, ["Input", "Sidechain"]);
    let rect = |b: PanelButton| {
        let (_, c) = super::CELLS.iter().find(|(c, _)| *c == b).expect("a cell");
        let r = c.rect(0.0, 0.0);
        [r.x, r.y, r.width, r.height]
    };
    // The drawn cells: the well split at its left + 46.
    let [x, y, w, h] = Part::Source.rect();
    let (input_w, sidechain_w) = super::SOURCE_CELLS;
    assert_eq!(rect(PanelButton::SourceInput), [x, y, input_w, h]);
    assert_eq!(
        rect(PanelButton::SourceSidechain),
        [x + input_w, y, sidechain_w, h]
    );
    assert_eq!(input_w + sidechain_w, w);
    assert_eq!(rect(PanelButton::SourceInput), [663.0, 40.0, 46.0, 24.0]);
    assert_eq!(
        rect(PanelButton::SourceSidechain),
        [709.0, 40.0, 74.0, 24.0]
    );
    let (app, _) = app_with(&[(1, Shape::Bell)], |s| s.dynamics[1].on = true);
    let input = Some(PanelButton::SourceInput);
    let sidechain = Some(PanelButton::SourceSidechain);
    let probes = [
        ((745.5, 52.5), sidechain),
        ((685.5, 52.5), input),
        ((663.5, 40.5), input),
        ((708.5, 63.5), input),
        ((709.5, 40.5), sidechain),
        ((782.5, 63.5), sidechain),
        ((662.5, 52.5), None),
        ((783.5, 52.5), None),
        ((745.5, 39.5), None),
        ((745.5, 64.5), None),
    ];
    for (p, want) in probes {
        assert_eq!(cell(&app, p), want, "{p:?}");
    }
}

/// A press on `Sidechain` (its centre 745, 52) on a dynamic Bell under Auto: `band_sidechain`
/// true, one host gesture, one undo state; a second press on it writes nothing; `Input` sets it
/// false. Undo restores false; the release adds nothing (the press acted).
#[test]
fn row_c10_a_source_press_writes_band_sidechain() {
    let (mut app, mock) = app_with(&[(1, Shape::Bell)], |s| s.dynamics[1].on = true);
    assert!(dynamics(&app, 1).auto, "Auto on");
    let at = cell(&app, (745.5, 52.5)).expect("a cell");
    assert_eq!(at, PanelButton::SourceSidechain);
    press(&mut app, at);
    assert!(dynamics(&app, 1).sidechain);
    assert_eq!(
        sets(&mock),
        [(dyn_id(1, BandParam::Sidechain), ParamValue::Bool(true))]
    );
    mock.assert_bracketed();
    assert_eq!(depth(&app), 1);
    app.update(Message::PanelButton {
        button: at,
        size: SIZE,
    });
    press(&mut app, at);
    assert_eq!(depth(&app), 1, "the chosen cell changes nothing");
    app.update(Message::Undo);
    assert!(!dynamics(&app, 1).sidechain, "Undo restores Input");
    press(&mut app, PanelButton::SourceSidechain);
    press(&mut app, PanelButton::SourceInput);
    assert!(!dynamics(&app, 1).sidechain);
    let last = sets(&mock).last().copied();
    let want = (dyn_id(1, BandParam::Sidechain), ParamValue::Bool(false));
    assert_eq!(last, Some(want));
    mock.assert_bracketed();
}

/// Two dynamic bands selected (slots 1 and 3): a press on `Sidechain` sets both, one host
/// gesture naming both, one undo state; one Undo restores both.
#[test]
fn row_c10_a_source_press_writes_every_selected_band() {
    let (mut app, mock) = app_with(&[(1, Shape::Bell), (3, Shape::Bell)], |s| {
        s.dynamics[1].on = true;
        s.dynamics[3].on = true;
    });
    app.state_mut().toggle_select(id(3));
    press(&mut app, PanelButton::SourceSidechain);
    assert!(dynamics(&app, 1).sidechain && dynamics(&app, 3).sidechain);
    let ids = [
        dyn_id(1, BandParam::Sidechain),
        dyn_id(3, BandParam::Sidechain),
    ];
    let begins: Vec<Call> = mock
        .calls()
        .into_iter()
        .filter(|c| matches!(c, Call::Begin(..)))
        .collect();
    assert_eq!(begins.len(), 2, "{begins:?}");
    assert!(ids.iter().all(|p| begins.contains(&Call::Begin(*p))));
    mock.assert_bracketed();
    assert_eq!(depth(&app), 1);
    app.update(Message::Undo);
    assert!(!dynamics(&app, 1).sidechain && !dynamics(&app, 3).sidechain);
}

/// On a Low Cut (no gain) and on a bypassed band the source is dimmed and a press on either cell
/// writes nothing and adds no undo state; under Auto it takes input (Auto does not dim it).
#[test]
fn row_c10_an_inactive_source_takes_no_press() {
    let gainless = app_with(&[(1, Shape::LowCut)], |s| s.dynamics[1].on = true);
    let bypassed = app_with(&[(1, Shape::Bell)], |s| {
        s.dynamics[1].on = true;
        s.bands[1].params.enabled = false;
    });
    for (mut app, mock) in [gainless, bypassed] {
        let m = Model::of(app.state()).expect("shown");
        assert!(!active(Part::Source, &m));
        press(&mut app, PanelButton::SourceSidechain);
        press(&mut app, PanelButton::SourceInput);
        assert!(!dynamics(&app, 1).sidechain);
        assert!(mock.calls().is_empty(), "{:?}", mock.calls());
        assert_eq!(depth(&app), 0);
    }
    let (app, _) = app_with(&[(1, Shape::Bell)], |s| s.dynamics[1].on = true);
    let m = Model::of(app.state()).expect("shown");
    assert!(m.dynamics.auto && active(Part::Source, &m));
}

/// A press on a source cell then a lost release (the pointer leaves, no release arrives): no
/// host gesture is left open and there is one undo state.
#[test]
fn row_c10_a_lost_release_leaves_no_gesture_open() {
    let (mut app, mock) = app_with(&[(1, Shape::Bell)], |s| s.dynamics[1].on = true);
    press(&mut app, PanelButton::SourceSidechain);
    app.update(Message::Tick(Instant::now()));
    mock.assert_bracketed();
    assert_eq!(depth(&app), 1);
    assert!(dynamics(&app, 1).sidechain);
}

/// A press on `Sidechain` then Undo: the host is sent `band_sidechain` true, then false (Undo
/// restores the value in the host too, not only in the app), each in a bracketed gesture.
#[test]
fn row_c10_undo_of_a_source_press_sends_input_back_to_the_host() {
    let (mut app, mock) = app_with(&[(1, Shape::Bell)], |s| s.dynamics[1].on = true);
    press(&mut app, PanelButton::SourceSidechain);
    app.update(Message::PanelButton {
        button: PanelButton::SourceSidechain,
        size: SIZE,
    });
    app.update(Message::Undo);
    assert!(!dynamics(&app, 1).sidechain, "Undo restores Input");
    let sidechain = dyn_id(1, BandParam::Sidechain);
    let sent: Vec<ParamValue> = sets(&mock)
        .into_iter()
        .filter_map(|(p, v)| (p == sidechain).then_some(v))
        .collect();
    assert_eq!(sent, [ParamValue::Bool(true), ParamValue::Bool(false)]);
    mock.assert_bracketed();
}

/// Not a check: the switch and the section's frame for the design audit.
#[cfg(feature = "render")]
mod renders {
    use iced::{Point, Size};
    use sauceeq_dsp::band::{BandId, BandParams, Shape};

    use crate::backend::params::{BandDynamics, BandSlot, EqSnapshot};
    use crate::panel::{Model, widget};
    use crate::regions::Regions;
    use crate::scenes::render::{Backend, Rendered, encode_png, render_in, write_png};
    use crate::scenes::{PRODUCT_SIZE, SMALLEST_SIZE, Scene, SceneState};
    use crate::theme::Mode;

    /// The product at `size`: bands `(shape, hz, dynamics)` in slots 1, 2, …, the first `selected`
    /// selected, the pointer at `cursor` (block-local) or outside.
    fn scene(
        bands: &[(Shape, f64, bool, Option<BandDynamics>)],
        selected: usize,
        size: Size,
    ) -> Scene {
        let mut snapshot = EqSnapshot::default();
        for (i, &(shape, freq_hz, enabled, d)) in bands.iter().enumerate() {
            let params = BandParams {
                freq_hz,
                enabled,
                gain_db: if shape.has_gain() { 4.0 } else { 0.0 },
                ..BandParams::default_for(shape)
            };
            snapshot.bands[i] = BandSlot {
                used: true,
                params,
                solo: false,
            };
            snapshot.dynamics[i] = d.unwrap_or_default();
        }
        let ids = (0..selected).filter_map(|i| BandId::new(i as u8));
        Scene {
            id: "panel-dyn-switch-probe",
            size,
            scale: 1.0,
            state: SceneState {
                snapshot,
                selection: ids.collect(),
                ..SceneState::default()
            },
            demo: None,
            regions: &Regions::PRODUCT,
        }
    }

    /// The states, each the block (793 wide while dynamic) and 24 px round it, both modes, to
    /// `$PANEL_DYN_SWITCH_RENDERS/<mode>-<state>.png` (committed under
    /// `sauceeq-ui/scenes/panel-dyn-switch-states/`). By hand: `PANEL_DYN_SWITCH_RENDERS=<dir>
    /// cargo test -p sauceeq-ui --features render -- --ignored dyn_switch_renders`.
    #[test]
    #[ignore = "writes the design audit's renders; run by hand"]
    fn dyn_switch_renders() {
        let Some(dir) = std::env::var_os("PANEL_DYN_SWITCH_RENDERS") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let on = Some(BandDynamics {
            on: true,
            ..BandDynamics::default()
        });
        let manual_free = Some(BandDynamics {
            on: true,
            auto: false,
            free: true,
            ..BandDynamics::default()
        });
        let (b, w) = (Shape::Bell, PRODUCT_SIZE);
        let states = [
            ("static", scene(&[(b, 1000.0, true, None)], 1, w)),
            ("dynamic-auto", scene(&[(b, 1000.0, true, on)], 1, w)),
            (
                "dynamic-manual-free",
                scene(&[(b, 1000.0, true, manual_free)], 1, w),
            ),
            (
                "dynamic-gainless",
                scene(&[(Shape::Notch, 1000.0, true, manual_free)], 1, w),
            ),
            ("dynamic-bypassed", scene(&[(b, 1000.0, false, on)], 1, w)),
            (
                "static-gainless",
                scene(&[(Shape::LowCut, 100.0, true, None)], 1, w),
            ),
            (
                "several-bands",
                scene(&[(b, 1000.0, true, on), (b, 3000.0, true, on)], 2, w),
            ),
            ("right-clamp", scene(&[(b, 20_000.0, true, on)], 1, w)),
            ("920x384", scene(&[(b, 1000.0, true, on)], 1, SMALLEST_SIZE)),
        ];
        for mode in [Mode::Dark, Mode::Light] {
            for (state, s) in &states {
                let img = render_in(s, Backend::TinySkia, mode).expect("render");
                let app = s.app();
                let m = Model::of(app.state()).expect("a panel");
                let o = widget::origin(&m, s.size, s.regions).expect("fits");
                let crop = crop(&img, o, 793 + 48, 126 + 48);
                let png = encode_png(&crop).expect("png");
                let name = format!("{}-{state}.png", format!("{mode:?}").to_lowercase());
                write_png(&dir.join(name), &png).expect("write");
            }
        }
    }

    /// `w` × `h` of `img` from 24 px up-left of `o`, kept inside the image.
    fn crop(img: &Rendered, o: Point, w: u32, h: u32) -> Rendered {
        let (w, h) = (w.min(img.width), h.min(img.height));
        let x0 = (o.x as u32).saturating_sub(24).min(img.width - w);
        let y0 = (o.y as u32).saturating_sub(24).min(img.height - h);
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for row in y0..y0 + h {
            let i = ((row * img.width + x0) * 4) as usize;
            rgba.extend_from_slice(&img.rgba[i..i + (w * 4) as usize]);
        }
        Rendered {
            width: w,
            height: h,
            rgba,
        }
    }
}

/// The source's segmented well as drawn on the `panel-dyn-*` scenes, both modes: pointed at, its
/// words, and dimmed (the chosen cell a `--c-chip-on` chip inset 2, r 6, its word
/// `--c-chip-on-text`, the other `--bc-text`; pointed at, the tint over the whole well; dimmed,
/// the chip at `--op-dim`, its word `--bc-dyn-dim-on`, the other `--bc-ink-dim`).
#[cfg(feature = "render")]
mod source_pixels {
    use iced::{Color, Point};

    use crate::panel::{Model, widget};
    use crate::scenes::Scene;
    use crate::scenes::panel_dyn::scene;
    use crate::scenes::render::{Backend, Rendered, render_in};
    use crate::theme::{self, Mode};

    type Rgb = [i32; 3];

    /// The block-local rows 46 … 58 of each cell's word, 6 in from the cell's sides: `Input`'s
    /// cell 663 … 708, `Sidechain`'s 709 … 782.
    const INPUT_WORD: [f32; 4] = [663.0 + 6.0, 46.0, 46.0 - 12.0, 13.0];
    const SIDECHAIN_WORD: [f32; 4] = [709.0 + 6.0, 46.0, 74.0 - 12.0, 13.0];

    /// The well's ground outside the chosen `Input` chip and every word: the 2 px inset left of
    /// the chip (column 664), above and below it (rows 41 and 62), and the `Sidechain` cell above
    /// and below its word (rows 44 and 60).
    const GROUND: [(f32, f32); 7] = [
        (664.0, 50.0),
        (664.0, 55.0),
        (685.0, 41.0),
        (685.0, 62.0),
        (715.0, 44.0),
        (760.0, 44.0),
        (775.0, 60.0),
    ];

    fn rgb(c: Color) -> Rgb {
        [c.r, c.g, c.b].map(|v| (v * 255.0).round() as i32)
    }

    /// `c` at its alpha × `a` over the opaque `g`.
    fn over(c: Color, a: f32, g: Rgb) -> Rgb {
        let (a, c) = (f64::from(a * c.a), rgb(c));
        [0, 1, 2].map(|k| (a * f64::from(c[k]) + (1.0 - a) * f64::from(g[k])).round() as i32)
    }

    /// Whether `got` is within 6 of `want` on every channel.
    fn near(got: Rgb, want: Rgb) -> bool {
        (0..3).all(|k| (got[k] - want[k]).abs() <= 6)
    }

    /// The pixel of `img` at block-local `(x, y)` of the block at `o`.
    fn at(img: &Rendered, o: Point, (x, y): (f32, f32)) -> Rgb {
        let i = (((o.y + y) as u32 * img.width + (o.x + x) as u32) * 4) as usize;
        [0, 1, 2].map(|k| i32::from(img.rgba[i + k]))
    }

    /// How many pixels of block-local `[x, y, w, h]` are within 6 of `want`.
    fn count(img: &Rendered, o: Point, [x, y, w, h]: [f32; 4], want: Rgb) -> usize {
        let mut n = 0;
        for row in 0..h as u32 {
            for col in 0..w as u32 {
                let p = at(img, o, (x + col as f32, y + row as f32));
                n += usize::from(near(p, want));
            }
        }
        n
    }

    /// The scene's shown band's model (in `mode`) and its block's origin.
    fn block(s: &Scene, mode: Mode) -> (Model, Point) {
        let m = theme::in_mode(mode, || Model::of(s.app().state())).expect("a panel");
        let o = widget::origin(&m, s.size, s.regions).expect("fits");
        (m, o)
    }

    /// `s` rendered in `mode`, its block's origin and the shown band's model.
    fn rendered(s: &Scene, mode: Mode) -> (Rendered, Point, Model) {
        theme::load_fonts();
        let img = render_in(s, Backend::TinySkia, mode).expect("render");
        let (m, o) = block(s, mode);
        (img, o, m)
    }

    /// `panel-dyn-moving` (`Input` chosen) with the pointer at block-local `p`.
    fn pointed(p: (f32, f32)) -> Scene {
        let mut s = scene("panel-dyn-moving");
        let (_, o) = block(&s, Mode::Dark);
        s.state.cursor = Some(Point::new(o.x + p.0, o.y + p.1));
        s
    }

    /// The pointer on the `Input` cell (670, 52) and on the `Sidechain` cell (760, 52): the tint
    /// — the band's pop at `well_hover` — over the whole well, both cells' ground (the inset left
    /// of the chosen chip, above and below it, the other cell round its word), the chip itself
    /// untinted; with the pointer outside, the well's untinted fill. Both modes.
    #[test]
    fn row_c10_the_source_well_pointed_at() {
        for mode in [Mode::Dark, Mode::Light] {
            let p = theme::in_mode(mode, theme::palette);
            let (img, o, m) = rendered(&scene("panel-dyn-moving"), mode);
            let fill = rgb(p.knob_body_top);
            for g in GROUND {
                let got = at(&img, o, g);
                assert!(near(got, fill), "{mode:?}: rest at {g:?}: {got:?}");
            }
            let pop = p.band_pop(m.band.index());
            let tinted = over(pop, p.well_hover, fill);
            assert!(!near(tinted, fill), "{mode:?}: the tint shows ({tinted:?})");
            for cell in [(670.0, 52.0), (760.0, 52.0)] {
                let (img, o, _) = rendered(&pointed(cell), mode);
                for g in GROUND {
                    let got = at(&img, o, g);
                    assert!(
                        near(got, tinted),
                        "{mode:?}: pointer at {cell:?}, {g:?}: {got:?}, want {tinted:?}"
                    );
                }
                let chip = at(&img, o, (685.0, 44.0));
                assert!(near(chip, rgb(p.bar_chip_on)), "{mode:?}: {cell:?} chip");
            }
        }
    }

    /// The words: on `panel-dyn-moving` `Input` (chosen) in `--c-chip-on-text` on its chip and
    /// `Sidechain` in `--bc-text` (`ink`) on the well; on `panel-dyn-source-sidechain` the other
    /// way round. On `panel-dyn-bypassed` (`Input` chosen, dimmed) the chip at `--op-dim` over the
    /// faded well (every pixel of rows 44 … 45 inside its corners), `Input` in `--bc-dyn-dim-on`,
    /// `Sidechain` in `--bc-ink-dim`. Each word: at least 12 pixels at its colour. Both modes.
    #[test]
    fn row_c10_the_source_words_as_drawn() {
        for mode in [Mode::Dark, Mode::Light] {
            let p = theme::in_mode(mode, theme::palette);
            let (on, off) = (rgb(p.bar_chip_on_text), rgb(p.ink));
            for (id, input, sidechain) in [
                ("panel-dyn-moving", on, off),
                ("panel-dyn-source-sidechain", off, on),
            ] {
                let (img, o, _) = rendered(&scene(id), mode);
                let n = count(&img, o, INPUT_WORD, input);
                assert!(n >= 12, "{mode:?} {id}: Input's word ({n})");
                let n = count(&img, o, SIDECHAIN_WORD, sidechain);
                assert!(n >= 12, "{mode:?} {id}: Sidechain's word ({n})");
            }
            let (img, o, _) = rendered(&scene("panel-dyn-bypassed"), mode);
            let well = at(&img, o, (664.0, 52.0));
            let chip = over(p.bar_chip_on, theme::DIM, well);
            let rows = [663.0 + 6.0, 44.0, 46.0 - 12.0, 2.0];
            let n = count(&img, o, rows, chip);
            assert_eq!(n, 68, "{mode:?}: the dimmed chip {chip:?} over {well:?}");
            let dim_on = over(p.bc_dyn_dim_on, 1.0, chip);
            let n = count(&img, o, INPUT_WORD, dim_on);
            assert!(n >= 12, "{mode:?}: dimmed Input's word ({n})");
            let dim = over(p.panel_ink_dim, 1.0, well);
            let n = count(&img, o, SIDECHAIN_WORD, dim);
            assert!(n >= 12, "{mode:?}: dimmed Sidechain's word ({n})");
        }
    }
}

/// The block's hold at the Dynamic switch's press (band 0 at 1 kHz, at the right clamp) belongs
/// to the band pressed: band 1 (dynamic) shown with the hold still set is not held, 793 wide. A
/// new window size ends the hold, and so does the second press.
#[test]
fn the_hold_belongs_to_its_band_and_window() {
    let held = |app: &SauceApp| app.state().block_hold;
    let bands = [(0, Shape::Bell), (1, Shape::Bell)];
    let (mut app, _) = app_with(&bands, |s| s.dynamics[1].on = true);
    press(&mut app, PanelButton::Dynamic);
    let hold = crate::model::state::BlockHold {
        band: id(0),
        was_on: false,
    };
    assert_eq!(held(&app), Some(hold), "held at the press");
    let m = Model::of(app.state()).expect("shown");
    assert_eq!(
        (m.held_was_on, block_width(&m, &Regions::PRODUCT)),
        (Some(false), 441.0)
    );
    app.state_mut().select_only(id(1));
    let other = Model::of(app.state()).expect("shown");
    assert_eq!(other.held_was_on, None, "band 1's model");
    assert_eq!(block_width(&other, &Regions::PRODUCT), 793.0);
    let o = widget::origin(&other, SIZE, &Regions::PRODUCT).expect("fits");
    assert_eq!(o.x, 473.0, "band 1's place");

    let (mut app, _) = app_with(&[(0, Shape::Bell)], |_| {});
    press(&mut app, PanelButton::Dynamic);
    assert!(held(&app).is_some());
    app.update(Message::Resized(Size::new(1200.0, 668.0)));
    assert_eq!(held(&app), None, "a new size ends it");

    let (mut app, _) = app_with(&[(0, Shape::Bell)], |_| {});
    press(&mut app, PanelButton::Dynamic);
    assert!(held(&app).is_some());
    press(&mut app, PanelButton::Dynamic);
    assert_eq!(held(&app), None, "the second press ends it");
    assert!(!dynamics(&app, 0).on);
}
