//! Pixel tests on the `Default` tag's scenes: the tag drawn on the tagged row
//! only, in `--c-ink-2` at rest and `--mn-hover-text` on the pointed-at row, in both modes.

use iced::{Color, Point, Rectangle, Size};

use super::render::{Backend, Rendered, render_in, render_with};
use super::*;
use crate::menus::presets;
use crate::theme::{self, Mode, Palette};

/// The first-column row `row`'s rectangle of the list over `files` in the product window.
fn row_rect(files: &[(&str, bool)], row: usize) -> Rectangle {
    let centre = preset_row_centre(files, row);
    let (_, width) = presets::anchor(&Regions::PRODUCT, PRODUCT_SIZE).expect("the name");
    let inset = Regions::PRODUCT.lists.form().pad.inset();
    let size = Size::new(width - 2.0 * inset, crate::widgets::list::LIST_ROW);
    Rectangle::new(
        Point::new(centre.x - size.width / 2.0, centre.y - size.height / 2.0),
        size,
    )
}

/// The tag's box on row `r`: [`presets::TAG_W_PX`] wide, ending `--sz-row-pad` 8 inside the
/// row's right edge.
fn tag_box(r: Rectangle) -> Rectangle {
    let right = r.x + r.width - crate::widgets::list::ROW_PAD;
    Rectangle::new(
        Point::new(right - presets::TAG_W_PX, r.y),
        Size::new(presets::TAG_W_PX, r.height),
    )
}

/// The 8-bit channels of `c`.
fn rgb(c: Color) -> [i32; 3] {
    [c.r, c.g, c.b].map(|v| (v * 255.0).round() as i32)
}

/// How many pixels of `img` in `area` are within 6 of `c` on every channel.
fn count_near(img: &Rendered, area: Rectangle, c: Color) -> usize {
    let want = rgb(c);
    let mut n = 0;
    for y in area.y as u32..(area.y + area.height) as u32 {
        for x in area.x as u32..(area.x + area.width) as u32 {
            let i = ((y * img.width + x) * 4) as usize;
            let got = [0, 1, 2].map(|c| i32::from(img.rgba[i + c]));
            if (0..3).all(|c| (got[c] - want[c]).abs() <= 6) {
                n += 1;
            }
        }
    }
    n
}

/// `scene` rendered in `mode`.
fn rendered(scene: &Scene, mode: Mode) -> Rendered {
    match mode {
        Mode::Dark => render_with(scene, Backend::TinySkia),
        Mode::Light => render_in(scene, Backend::TinySkia, Mode::Light),
    }
    .expect("render")
}

/// L-10 (`ds_v02_l10_default_tag`, the drawing): on `preset-list-default-tag` the tag is drawn
/// on `Lead vocal air`'s row in `--c-ink-2` and not on `Drum bus`'s; pointed at, the tagged
/// row's tag is `--mn-hover-text` (board `g2-tag-pointed`), with no `--c-ink-2` left in its box.
/// Both modes.
#[test]
fn ds_v02_l10_the_tag_is_drawn_in_its_inks() {
    theme::load_fonts();
    let files = &PRESET_TAG_FILES;
    // `Lead vocal air`: the fifth saved preset, row 4 + 2; `Drum bus` row 2 + 2.
    let (tagged, other) = (row_rect(files, 6), row_rect(files, 4));
    for (mode, palette) in [(Mode::Dark, &theme::DARK), (Mode::Light, &theme::LIGHT)] {
        let p: &Palette = palette;
        let scene = preset_list_default_tag();
        let img = rendered(&scene, mode);
        let rest = count_near(&img, tag_box(tagged), p.ink_2);
        assert!(rest > 3, "{mode:?}: the tag at rest in ink 2 ({rest})");
        let none = count_near(&img, tag_box(other), p.ink_2);
        assert_eq!(none, 0, "{mode:?}: no tag on Drum bus");
        let mut pointed = scene.clone();
        pointed.state.cursor = Some(preset_row_centre(files, 6));
        let img = rendered(&pointed, mode);
        let lit = count_near(&img, tag_box(tagged), p.menu_highlight_text);
        assert!(
            lit > 3,
            "{mode:?}: the pointed tag in the hover text ({lit})"
        );
        let left = count_near(&img, tag_box(tagged), p.ink_2);
        assert_eq!(left, 0, "{mode:?}: no ink 2 left on the pointed row");
    }
}

/// L-11 with the empty field's caret rule (`ds_v02_l11_placeholder`, the drawing): on
/// `preset-save-field-open` the empty save field's caret fills the field's columns 8 and 9 (x
/// 8 … 10, at the text's start), and column 10, between it and the placeholder at 11.5, is the
/// well only (the built audit measured the caret at 9.5 … 11.5, touching the placeholder). Both
/// modes.
#[test]
fn ds_v02_l11_the_empty_caret_leaves_a_clear_column() {
    theme::load_fonts();
    let field = crate::entry::save::rect(&Regions::PRODUCT, PRODUCT_SIZE).expect("the field");
    let column = |dx: f32| {
        Rectangle::new(
            Point::new(field.x + dx, field.y),
            Size::new(1.0, field.height),
        )
    };
    let mid = Rectangle::new(
        Point::new(field.x + 8.0, (field.y + field.height / 2.0).floor()),
        Size::new(2.0, 1.0),
    );
    for (mode, palette) in [(Mode::Dark, &theme::DARK), (Mode::Light, &theme::LIGHT)] {
        let p: &Palette = palette;
        let img = rendered(&preset_save_field_open(), mode);
        let caret = count_near(&img, mid, p.entry_caret);
        assert_eq!(caret, 2, "{mode:?}: the caret on columns 8 and 9");
        assert_eq!(
            count_near(&img, column(7.0), p.entry_caret),
            0,
            "{mode:?}: nothing left of it"
        );
        let well = count_near(&img, column(10.0), p.well);
        assert_eq!(
            well, field.height as usize,
            "{mode:?}: column 10 the well only"
        );
    }
}
