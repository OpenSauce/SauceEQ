//! Two resets through the whole app with real iced events: Ctrl+click on the bottom
//! bar's output-gain text resets the output gain to 0 dB (A), and the wheel on the band panel's slope text
//! steps the slope (B). Positions come from the bar's and the panel's
//! own geometry at the reference window.

use iced::mouse;
use sauceeq_dsp::band::{BandParams, Shape, Slope};

use super::{Rig, changed_in_box, rig_selected_by, undo_depth};
use crate::app::Message;
use crate::backend::{BandParam, Call, ParamId, ParamValue};
use crate::scenes::REFERENCE_SIZE;

// ---- B: the wheel on the panel's slope text ---------------------------------------------------

/// The centre of the slope cell of the panel `rig` shows (the rig's layout's `Regions::panel_cells`).
pub(crate) fn slope_text(rig: &Rig) -> (f32, f32) {
    use crate::panel::{Model, PanelButton, widget};
    let model = Model::of(rig.app.state()).expect("a panel");
    let regions = rig.app.regions();
    let o = widget::origin(&model, REFERENCE_SIZE, regions).expect("fits");
    let (_, cell) = (regions.panel_cells.iter().copied())
        .find(|(b, _)| *b == PanelButton::Slope)
        .expect("the slope cell");
    let c = cell.rect(o.x, o.y).center();
    (c.x, c.y)
}

/// One wheel event of `y` lines where the pointer is.
pub(crate) fn notch(rig: &mut Rig, y: f32) {
    let delta = mouse::ScrollDelta::Lines { x: 0.0, y };
    rig.send(mouse::Event::WheelScrolled { delta });
}

pub(crate) fn low_cut(slope: Slope) -> BandParams {
    BandParams {
        slope,
        ..BandParams::default_for(Shape::LowCut)
    }
}

/// A selected Low Cut at 12 dB/oct, the pointer on the panel's slope text: a notch up steps to 18,
/// the text redrawn, and one Undo takes it back. Then each notch up steps 18, 24, 30, 36, 48, 72,
/// 96, Brickwall — the slope alone, begin / set / end on it once; up at Brickwall nothing. Down
/// runs the list back to 0 (96 … 12, 6, 0) and down at 0 does nothing. The notches come within
/// the 525 ms window of each other (real iced events, nothing drawn between them): one undo
/// state for the burst (#41), which one Undo takes back.
#[test]
fn the_wheel_on_the_panel_slope_text_steps_a_low_cut_through_the_app() {
    let db = Slope::DbPerOct;
    let cut = low_cut(db(12.0));
    let mut rig = rig_selected_by(Rig::product_with, &[cut]);
    let id = rig.app.state().used_bands()[0];
    let s = ParamId::Band(id, BandParam::Slope);
    let (x, y) = slope_text(&rig);
    rig.move_to(x, y);
    // The draw check renders between two notches, which could part them on a slow machine: it
    // runs on a notch of its own, taken back before the burst.
    let before = rig.frame();
    notch(&mut rig, 1.0);
    assert_eq!((rig.only().slope, undo_depth(&rig)), (db(18.0), 1));
    let text = (x - 41.0) as u32..=(x + 41.0) as u32;
    let rows = (y - 12.0) as u32..=(y + 12.0) as u32;
    let drawn = changed_in_box(&before, &rig.frame(), text, rows);
    assert!(drawn > 0, "\"18\" drawn over \"12\"");
    rig.app.update(Message::Undo);
    let start = (rig.only().slope, undo_depth(&rig));
    assert_eq!(start, (db(12.0), 0), "one Undo, one notch");
    let up = [24.0, 30.0, 36.0, 48.0, 72.0, 96.0].map(db);
    let up = [db(18.0)].into_iter().chain(up).chain([Slope::Brickwall]);
    for (n, want) in up.enumerate() {
        rig.mock.clear_calls();
        notch(&mut rig, 1.0);
        let after = BandParams { slope: want, ..cut };
        assert_eq!(rig.only(), after, "notch {}: the slope alone", n + 1);
        let set = Call::Set(s, ParamValue::Slope(want));
        assert_eq!(rig.mock.calls(), [Call::Begin(s), set, Call::End(s)]);
        assert_eq!(undo_depth(&rig), 1, "notch {}: the burst's state", n + 1);
    }
    rig.mock.clear_calls();
    notch(&mut rig, 1.0);
    assert!(rig.mock.calls().is_empty(), "Brickwall is the top");
    assert_eq!(undo_depth(&rig), 1);
    let down = [96.0, 72.0, 48.0, 36.0, 30.0, 24.0, 18.0, 12.0, 6.0, 0.0].map(db);
    for want in down {
        notch(&mut rig, -1.0);
        assert_eq!(rig.only().slope, want, "down");
    }
    rig.mock.clear_calls();
    notch(&mut rig, -1.0);
    assert!(rig.mock.calls().is_empty(), "0 is the bottom");
    assert_eq!((rig.only().slope, undo_depth(&rig)), (db(0.0), 1));
    assert_eq!(rig.mock.snapshot(), rig.app.state().snapshot);
    assert_eq!(rig.app.state().selection.bands(), &[id], "still selected");
    rig.app.update(Message::Undo);
    assert_eq!(rig.only().slope, db(12.0), "one Undo, the whole burst");
}
