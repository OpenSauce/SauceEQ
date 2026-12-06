//! The box's shape picker through iced, as the shell drives it: the pointer on BELL1's dot shows
//! its box; a click on the box's shape button opens the picker; a click on its Notch cell sets the
//! band's shape — one host gesture on the shape, one undo state — and closes it.

use super::*;
use crate::param_display::picker;

/// The shape button's cell among the box's items.
const ICON: Pick = |i| match i {
    Item::Icon { cell, .. } => Some(*cell),
    _ => None,
};

#[test]
fn a_cell_of_the_box_picker_sets_the_shape() {
    let mut rig = bell1_rig_by(Rig::product_with);
    let band = rig.only();
    let id = rig.app.state().used_bands()[0];
    let (x, y) = rig.centre(&band);
    rig.move_to(x as f32 + 0.5, y as f32 + 0.5);
    assert!(rig.app.param_display().is_some(), "the box shows");
    let (x, y) = box_cell(&rig, &band, ICON);
    rig.move_to(x, y);
    rig.press();
    rig.release();
    let open = rig.app.menus().open().expect("the picker");
    let crate::menus::Anchor::Picker(from) = open.anchor else {
        panic!("not the picker: {open:?}");
    };
    assert_eq!(open.band, id);
    let depth = undo_depth(&rig);
    rig.mock.clear_calls();
    let notch = picker::cell(from.rect.position(), 5).center();
    rig.move_to(notch.x, notch.y);
    rig.press();
    rig.release();
    assert_eq!(rig.app.menus().open(), None, "closed");
    assert_eq!(rig.only().shape, sauceeq_dsp::band::Shape::Notch);
    assert_eq!(undo_depth(&rig), depth + 1, "one undo state");
    let shape = ParamId::Band(id, BandParam::Shape);
    let calls = rig.mock.calls();
    assert_eq!(calls.first(), Some(&Call::Begin(shape)), "{calls:?}");
    assert_eq!(calls.last(), Some(&Call::End(shape)), "{calls:?}");
    rig.mock.assert_bracketed();
}
