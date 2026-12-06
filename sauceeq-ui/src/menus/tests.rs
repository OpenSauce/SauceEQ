//! The menus' rows, geometry, state and pointer rules. Geometry is
//! checked against measurements at the reference window,
//! where a Bell at 1 kHz puts the panel at P 444, top border row 554.

use iced::{Point, mouse};
use sauceeq_dsp::band::Shape::{self, *};
use sauceeq_dsp::band::{BandParams, Slope};

use super::*;
use crate::graph::interaction::clicks::{AltClick, next_shape};
pub(crate) const DB: fn(f32) -> Slope = Slope::DbPerOct;

// Ten rows in Shape::ALL order,
// the current one marked, the same rows whatever is current.
#[test]
fn shape_rows_in_shape_menu_order() {
    let names = [
        "Bell",
        "Low Shelf",
        "Low Cut",
        "High Shelf",
        "High Cut",
        "Notch",
        "Band Pass",
        "Tilt Shelf",
        "Even Tilt",
        "All Pass",
    ];
    for current in Shape::ALL {
        let rows = shape::rows(current);
        let got: Vec<&str> = rows
            .iter()
            .map(|r| match r.item {
                Item::Shape(s) => s.name(),
                Item::Slope(_) => "slope",
            })
            .collect();
        assert_eq!(got, names);
        let marked: Vec<Item> = rows.iter().filter(|r| r.current).map(|r| r.item).collect();
        assert_eq!(marked, [Item::Shape(current)], "{current:?}");
    }
}

/// The slope rows' items.
fn slopes(rows: &[Row]) -> Vec<Slope> {
    let slope = |r: &Row| match r.item {
        Item::Slope(s) => s,
        Item::Shape(_) => panic!("shape row"),
    };
    rows.iter().map(slope).collect()
}

// Bell 96, 72, 48, 36, 30, 24, 18, 12 (12 current); Low Cut Brickwall, 96, 72, 48, 36, 30, 24,
// 18, 12, 6, 0 (12 current); High Cut identical (72 current, the third row).
#[test]
fn slope_menu_rows_bell_and_cuts() {
    let bell = [96.0, 72.0, 48.0, 36.0, 30.0, 24.0, 18.0, 12.0].map(DB);
    let mut cut = vec![Slope::Brickwall];
    cut.extend([96.0, 72.0, 48.0, 36.0, 30.0, 24.0, 18.0, 12.0, 6.0, 0.0].map(DB));
    let cases = [
        (Bell, DB(12.0), bell.to_vec(), 7),
        (LowCut, DB(12.0), cut.clone(), 8),
        (HighCut, DB(72.0), cut, 2),
    ];
    for (shape, slope, want, current) in cases {
        let rows = slope::rows(shape, slope).expect("a slope menu");
        assert_eq!(slopes(&rows), want, "{shape:?}");
        let marked: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].current).collect();
        assert_eq!(marked, [current], "{shape:?}");
    }
}

// UNVERIFIED: every other shape's menu is the model's wheel / Alt+Shift list,
// steepest first; Even Tilt (no slope, dimmed text) has none.
#[test]
fn slope_menu_rows_of_the_other_shapes_unverified() {
    let list = |from: &[f32]| from.iter().copied().map(DB).collect::<Vec<_>>();
    let steep = [96.0, 72.0, 48.0, 36.0, 30.0, 24.0, 18.0, 12.0];
    let to_6 = [&steep[..], &[6.0]].concat();
    let to_0 = [&steep[..], &[6.0, 0.0]].concat();
    let cases = [
        (Notch, list(&steep)),
        (BandPass, list(&to_0)),
        (LowShelf, list(&to_6)),
        (HighShelf, list(&to_6)),
        (TiltShelf, list(&to_6)),
        (AllPass, list(&to_6)),
    ];
    for (shape, want) in cases {
        let rows = slope::rows(shape, DB(12.0)).expect("a slope menu");
        assert_eq!(slopes(&rows), want, "{shape:?}");
    }
    assert_eq!(slope::rows(FlatTilt, DB(12.0)), None);
    // A slope in between marks its nearest row on the host index, which shows it (#21: the
    // wheel's and the drag's live text; it marked none before).
    let rows = slope::rows(Bell, DB(14.3)).expect("menu");
    let marked: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].current).collect();
    assert_eq!(marked, [7], "14.3 marks the 12 row");
    // One shown as a row's value marks that row.
    let rows = slope::rows(Bell, DB(12.04)).expect("menu");
    assert!(rows[7].current);
}

/// The one band's slope after `actions`, `None` when they set nothing.
fn set_slope(actions: &[crate::graph::interaction::Action]) -> Option<Slope> {
    use crate::graph::interaction::Action;
    let mut sets = actions.iter().filter_map(|a| match a {
        Action::SetBand(_, p) => Some(p.slope),
        _ => None,
    });
    let slope = sets.next();
    assert_eq!(sets.next(), None, "one band");
    slope
}

// Every path reaches Brickwall on a Low or High Cut: its slope menu starts with the Brickwall
// row; the typed text "brickwall" and that row set it (nothing when it already is); the wheel
// steps up to it and no further; the Alt+Shift step goes 96 → Brickwall → 6; a loaded preset
// holding the word keeps it. On a Bell the same row asks 96 dB/oct (no Brickwall row there).
#[test]
fn brickwall_is_reached_on_a_cut_by_every_path() {
    use crate::graph::interaction::clicks::steeper_slope;
    use crate::param_display::edit::step_slopes;
    use crate::widgets::entry_logic::{FieldId, FieldValue, parse_field};
    let mut list = vec![Slope::Brickwall];
    list.extend([96.0, 72.0, 48.0, 36.0, 30.0, 24.0, 18.0, 12.0, 6.0, 0.0].map(DB));
    for cut in [LowCut, HighCut] {
        let rows = slope::rows(cut, DB(12.0)).expect("a slope menu");
        assert_eq!(slopes(&rows), list, "{cut:?}: the rows");
        for from in [DB(12.0), DB(96.0), Slope::Brickwall] {
            let mut eq = EqState::default();
            let params = BandParams {
                slope: from,
                ..BandParams::default_for(cut)
            };
            let band = eq.create_band(params).expect("a free slot");
            // Typed: the field's text goes to the slope row's rule (`SauceApp`'s typed slope).
            let typed = parse_field(FieldId::Slope, "brickwall");
            assert_eq!(typed, Some(FieldValue::Slope(Slope::Brickwall)));
            let asked = choose(&eq, band, Item::Slope(Slope::Brickwall));
            let want = (from != Slope::Brickwall).then_some(Slope::Brickwall);
            assert_eq!(
                set_slope(&asked),
                want,
                "{cut:?} from {from:?}: typed or a row"
            );
            // The wheel: up to Brickwall and no further (12 → Brickwall is 8 steps).
            let wheel = step_slopes(&eq, &[band], 12.0, false);
            assert_eq!(set_slope(&wheel), want, "{cut:?} from {from:?}: the wheel");
        }
        assert_eq!(steeper_slope(cut, DB(72.0)), DB(96.0), "{cut:?}");
        assert_eq!(steeper_slope(cut, DB(96.0)), Slope::Brickwall, "{cut:?}");
        assert_eq!(
            steeper_slope(cut, Slope::Brickwall),
            DB(6.0),
            "{cut:?}: the wrap"
        );
        let text = format!(
            r#"{{ "format": 1, "bands": [ {{ "band": 1, "shape": "{}", "slope": "brickwall",
                "freq_hz": 1000, "gain_db": 0, "q": 1, "enabled": true }} ],
                "output": {{ "gain_db": 0, "gain_scale": 1, "auto_gain": false,
                "phase_invert": false }} }}"#,
            if cut == LowCut { "low_cut" } else { "high_cut" }
        );
        let preset = crate::preset::file::read(&text).expect("reads");
        let band = preset.bands[0].expect("band 1");
        assert_eq!(
            (band.shape, band.slope),
            (cut, Slope::Brickwall),
            "{cut:?}: a loaded preset"
        );
    }
    let mut eq = EqState::default();
    let bell = (eq.create_band(BandParams::default_for(Bell))).expect("a free slot");
    let asked = choose(&eq, bell, Item::Slope(Slope::Brickwall));
    assert_eq!(set_slope(&asked), Some(DB(96.0)), "Bell: 96, not Brickwall");
}

// Row clicks apply the Ctrl+Alt dot click's shape rule (`AltClick::CycleShape`): the slope is
// kept, clamped when the new shape cannot hold it.
#[test]
fn a_shape_row_applies_the_ctrl_alt_click_rule() {
    for shape in Shape::ALL {
        for slope in [DB(0.0), DB(6.0), DB(12.0), DB(37.3), Slope::Brickwall] {
            let p = BandParams {
                slope: shape.clamp_slope(slope),
                ..BandParams::default_for(shape)
            };
            let row = Item::Shape(next_shape(shape)).apply(p);
            assert_eq!(row, AltClick::CycleShape.apply(p), "{shape:?} {slope:?}");
        }
    }
}

const LEFT: mouse::Button = mouse::Button::Left;
const PRESS: mouse::Event = mouse::Event::ButtonPressed(LEFT);
const RELEASE: mouse::Event = mouse::Event::ButtonReleased(LEFT);

// Rule 2 (INFERRED: the dismiss is not measured): with a menu open every press is taken; a
// press outside dismisses and its release is taken too; a press and release on one row choose it,
// on two rows nothing; with no menu nothing is taken.
#[test]
fn routing_takes_presses_and_chooses_on_release() {
    let mut r = Routing::default();
    let open = Some(1);
    assert_eq!(r.route(&PRESS, open, Spot::Row(3), false), (None, true));
    assert_eq!(
        r.route(&RELEASE, open, Spot::Row(3), false),
        (Some(RowEvent::Choose(3)), true)
    );
    // Closed by that choice: later events of the same batch pass.
    assert_eq!(r.route(&PRESS, open, Spot::Row(3), false), (None, false));
    assert_eq!(r.route(&RELEASE, open, Spot::Row(3), false), (None, false));
    let open = Some(2);
    assert_eq!(r.route(&PRESS, open, Spot::Row(1), false), (None, true));
    assert_eq!(
        r.route(&RELEASE, open, Spot::Row(2), false),
        (None, true),
        "moved off"
    );
    assert_eq!(r.route(&PRESS, open, Spot::Frame, false), (None, true));
    assert_eq!(r.route(&RELEASE, open, Spot::Frame, false), (None, true));
    let right = mouse::Event::ButtonPressed(mouse::Button::Right);
    assert_eq!(r.route(&right, open, Spot::Row(1), false), (None, true));
    assert_eq!(r.route(&RELEASE, open, Spot::Row(1), false), (None, false));
    assert_eq!(
        r.route(&PRESS, open, Spot::Outside, false),
        (Some(RowEvent::Dismiss), true)
    );
    assert_eq!(
        r.route(&RELEASE, open, Spot::Outside, false),
        (None, true),
        "owed release"
    );
    assert_eq!(r.route(&PRESS, None, Spot::Outside, false), (None, false));
    assert_eq!(r.route(&RELEASE, None, Spot::Outside, false), (None, false));
}

// Moves always pass (the layer takes the cursor instead); a wheel over the menu is taken, outside
// it passes; a press while closed clears a lost owed release so the display gets its release.
#[test]
fn routing_moves_wheel_and_lost_releases() {
    let mut r = Routing::default();
    let moved = mouse::Event::CursorMoved {
        position: Point::ORIGIN,
    };
    let wheel = mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
    };
    assert_eq!(r.route(&moved, Some(1), Spot::Row(0), false), (None, false));
    assert_eq!(r.route(&wheel, Some(1), Spot::Row(0), false), (None, true));
    assert_eq!(
        r.route(&wheel, Some(1), Spot::Outside, false),
        (None, false)
    );
    assert_eq!(
        r.route(&PRESS, Some(1), Spot::Outside, false),
        (Some(RowEvent::Dismiss), true)
    );
    // The release is lost; the next press comes with the menu closed.
    assert_eq!(r.route(&PRESS, None, Spot::Outside, false), (None, false));
    assert_eq!(r.route(&RELEASE, None, Spot::Outside, false), (None, false));
}

// ---- Taken presses after a choice ----------------------------------------------------------------

/// A press and release on row 0 of the menu of `serial`: it is chosen.
fn choose_row(r: &mut Routing, serial: u64) {
    assert_eq!(
        r.route(&PRESS, Some(serial), Spot::Row(0), false),
        (None, true)
    );
    let chosen = r.route(&RELEASE, Some(serial), Spot::Row(0), false);
    assert_eq!(chosen, (Some(RowEvent::Choose(0)), true));
}

// Item 1, rule 5 (INFERRED: a double-click on a menu row is not measured): after a row is
// chosen, the next press is taken with its release when it pairs with the choosing press (iced's
// consecutive-click rule) and lands in the closed menu's box: in the same event batch (the layer
// still has the menu, closed) or after the rebuild (the spot is the last place's). A third press,
// an unpaired one, one outside the box or on the control passes.
#[test]
fn routing_inferred_the_second_press_of_a_double_click_on_a_row_goes_no_further() {
    let mut r = Routing::default();
    choose_row(&mut r, 1);
    assert_eq!(r.route(&PRESS, Some(1), Spot::Row(0), true), (None, true));
    assert_eq!(
        r.route(&RELEASE, Some(1), Spot::Row(0), false),
        (None, true)
    );
    assert_eq!(
        r.route(&PRESS, None, Spot::Row(0), true),
        (None, false),
        "a third"
    );
    assert_eq!(r.route(&RELEASE, None, Spot::Row(0), false), (None, false));
    choose_row(&mut r, 2);
    assert_eq!(r.route(&PRESS, None, Spot::Frame, true), (None, true));
    assert_eq!(r.route(&RELEASE, None, Spot::Outside, false), (None, true));
    choose_row(&mut r, 3);
    assert_eq!(
        r.route(&PRESS, None, Spot::Row(0), false),
        (None, false),
        "unpaired"
    );
    choose_row(&mut r, 4);
    assert_eq!(
        r.route(&PRESS, None, Spot::Outside, true),
        (None, false),
        "outside"
    );
    choose_row(&mut r, 5);
    assert_eq!(
        r.route(&PRESS, None, Spot::Control, true),
        (None, false),
        "control"
    );
}

// Item 1, the toggle (INFERRED): a press on the open menu's own control closes it (rule 2) and
// the paired press on that control is taken with its release, so a double-click there leaves the
// menu closed. Unpaired it passes (the control reopens the menu), and so does a paired press
// elsewhere. A dismiss by a press outside arms nothing. A wheel over the control passes.
#[test]
fn routing_inferred_a_double_click_on_the_open_menus_control_leaves_it_closed() {
    let mut r = Routing::default();
    let dismiss = |r: &mut Routing, serial: u64, spot: Spot| {
        let pressed = r.route(&PRESS, Some(serial), spot, false);
        assert_eq!(pressed, (Some(RowEvent::Dismiss), true), "{spot:?}");
        assert_eq!(r.route(&RELEASE, Some(serial), spot, false), (None, true));
    };
    dismiss(&mut r, 1, Spot::Control);
    assert_eq!(r.route(&PRESS, None, Spot::Control, true), (None, true));
    assert_eq!(r.route(&RELEASE, None, Spot::Control, false), (None, true));
    dismiss(&mut r, 2, Spot::Control);
    assert_eq!(
        r.route(&PRESS, None, Spot::Control, false),
        (None, false),
        "unpaired"
    );
    dismiss(&mut r, 3, Spot::Control);
    assert_eq!(
        r.route(&PRESS, None, Spot::Outside, true),
        (None, false),
        "elsewhere"
    );
    dismiss(&mut r, 4, Spot::Control);
    assert_eq!(
        r.route(&PRESS, None, Spot::Row(0), true),
        (None, false),
        "the box"
    );
    dismiss(&mut r, 5, Spot::Outside);
    assert_eq!(
        r.route(&PRESS, None, Spot::Outside, true),
        (None, false),
        "outside"
    );
    let wheel = mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
    };
    assert_eq!(
        r.route(&wheel, Some(6), Spot::Control, false),
        (None, false)
    );
}

// Item 2: a menu whose panel stops fitting the window is closed by the layer once; later events
// find it closed and pass; a new opening can be hidden again.
#[test]
fn routing_hides_a_menu_once() {
    let mut r = Routing::default();
    assert!(r.is_open(1));
    assert!(r.hide(1));
    assert!(!r.hide(1), "once");
    assert!(!r.is_open(1));
    assert_eq!(r.route(&PRESS, Some(1), Spot::Row(0), false), (None, false));
    assert!(r.hide(2), "a new opening");
}

// Item 4: a left press on the menu's frame forgets the row an earlier press (its release lost)
// landed on, so a release back on that row chooses nothing; a right press does not.
#[test]
fn routing_a_press_on_the_frame_forgets_the_pressed_row() {
    let mut r = Routing::default();
    let open = Some(1);
    assert_eq!(r.route(&PRESS, open, Spot::Row(3), false), (None, true));
    assert_eq!(r.route(&PRESS, open, Spot::Frame, false), (None, true));
    assert_eq!(r.route(&RELEASE, open, Spot::Row(3), false), (None, true));
    let right = mouse::Event::ButtonPressed(mouse::Button::Right);
    assert_eq!(r.route(&PRESS, open, Spot::Row(3), false), (None, true));
    assert_eq!(r.route(&right, open, Spot::Frame, false), (None, true));
    let chosen = r.route(&RELEASE, open, Spot::Row(3), false);
    assert_eq!(chosen, (Some(RowEvent::Choose(3)), true));
}
