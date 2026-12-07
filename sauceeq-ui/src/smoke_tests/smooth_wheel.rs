//! Touchpad scrolling through the whole app with real iced events (#31): pixel deltas on a Low
//! Cut's dot (the display's 50 px a notch) and on the band panel's slope text (20 px a notch)
//! add up into slope steps; the turns that make none reach neither the host nor the undo history.
// Tests may index and panic: a panic is a failed test.
#![allow(clippy::indexing_slicing, clippy::panic)]

use iced::mouse;
use sauceeq_dsp::band::{BandParams, Slope};

use super::reset_and_slope_wheel::{low_cut, slope_text};
use super::{Rig, rig_selected_by, undo_depth};
use crate::backend::{BandParam, Call, ParamId, ParamValue};

/// One touchpad turn of `y` px where the pointer is.
fn pixels(rig: &mut Rig, y: f32) {
    let delta = mouse::ScrollDelta::Pixels { x: 0.0, y };
    rig.send(mouse::Event::WheelScrolled { delta });
}

/// Eight turns of `px` at the pointer: nothing before the eighth, then 12 → 18 dB/oct, begin /
/// set / end once, one undo state.
fn eighths_step_once(rig: &mut Rig, px: f32, what: &str) {
    let db = Slope::DbPerOct;
    let id = rig.app.state().used_bands()[0];
    let s = ParamId::Band(id, BandParam::Slope);
    rig.mock.clear_calls();
    for i in 0..7 {
        pixels(rig, px);
        let got = (rig.only().slope, undo_depth(rig));
        assert_eq!(got, (db(12.0), 0), "{what}: turn {}", i + 1);
        assert!(rig.mock.calls().is_empty(), "{what}: turn {}", i + 1);
    }
    pixels(rig, px);
    let after = BandParams {
        slope: db(18.0),
        ..low_cut(db(12.0))
    };
    assert_eq!(
        rig.only(),
        after,
        "{what}: the eighth steps the slope alone"
    );
    let set = Call::Set(s, ParamValue::Slope(db(18.0)));
    assert_eq!(
        rig.mock.calls(),
        [Call::Begin(s), set, Call::End(s)],
        "{what}"
    );
    assert_eq!(undo_depth(rig), 1, "{what}");
}

/// On a selected Low Cut's dot: eight 6.25 px turns (an eighth of a notch each).
#[test]
fn touchpad_eighths_on_a_cut_dot_step_its_slope_once() {
    let cut = low_cut(Slope::DbPerOct(12.0));
    let mut rig = rig_selected_by(Rig::product_with, &[cut]);
    let (x, y) = rig.centre(&cut);
    rig.move_to(x as f32, y as f32);
    eighths_step_once(&mut rig, 6.25, "dot");
}

/// On the band panel's slope text: eight 2.5 px turns (an eighth of a notch each).
#[test]
fn touchpad_eighths_on_the_panel_slope_text_step_once() {
    let cut = low_cut(Slope::DbPerOct(12.0));
    let mut rig = rig_selected_by(Rig::product_with, &[cut]);
    let (x, y) = slope_text(&rig);
    rig.move_to(x, y);
    eighths_step_once(&mut rig, 2.5, "panel");
}
