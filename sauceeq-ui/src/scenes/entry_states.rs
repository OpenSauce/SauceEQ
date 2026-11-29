//! Scene `entry-states`: the value fields of a parameter-box-shaped
//! dark rounded rect, with the gain row open for typed entry and its text
//! selected (the state right after a double-click on the gain value).
//!
//! Rows: "1000.0 Hz" and "Q: 1.000" are [`DragValue`]s, "+6.00 dB" is an
//! open [`TextEntry`] of the band controls' knob kind (
//! 68 × 21, [`BLOCK_FIELD_WIDTH`] × [`BLOCK_FIELD_HEIGHT`], its row as
//! high as the field). Strings come from `sauceeq_dsp::units::format` via
//! [`format_field`].
//!
//! Box geometry: the `overlay-states` placeholder (7.9 × 3.0 node diameters,
//! radius 6) with its width rounded to whole px so the centred
//! field lands on the pixel grid; the closed rows on the capture's 15 px pitch. The real
//! box layout (icons, solo, delete, menu chevron, row positions) is
//! still the placeholder's. Text is in iced's embedded Fira Sans, not the product's
//! face.

use iced::widget::{Column, column, container};
use iced::{Background, Border, Element, Length, Padding, Point};

use super::overlay_states::{BOX_H, BOX_RADIUS};
use super::{Demo, PRODUCT_SIZE, Scene, SceneState};
use crate::theme;
// The test module reads these through `use super::*` (its expected pixels).
use crate::entry::constants::{BLOCK_FIELD_HEIGHT, BLOCK_FIELD_WIDTH};
#[cfg(all(test, feature = "render"))]
use crate::theme::{DISPLAY_BG_MID, PARAM_BOX_BG};
use crate::widgets::drag_value::DragValue;
use crate::widgets::entry_logic::{FieldId, format_field};
use crate::widgets::text_entry::{FieldKind, TextEntry};

/// Scene id (directory under `sauceeq-ui/scenes/`).
pub const ID: &str = "entry-states";

/// Top-left corner of the box (box centred on the window's x centre).
pub const BOX_AT: Point = Point::new(529.0, 300.0);

/// Box width: [`BOX_W`](super::overlay_states::BOX_W) rounded to whole px, so the centred 68 px field has
/// integral edges (no half-covered pixel columns).
pub const BOX_W_PX: f32 = 142.0;

/// Row pitch of the parameter display in logical px.
// measured on the typed-entry capture
// (1187×712 @ 100 %): value cap tops at y 211, 226, 241.
pub const ROW_PITCH: f32 = 15.0;

/// Space above the first row: the open field's top sits 4 px under the box's
/// top edge in the capture (box 204, field 208); a row centres its 13 px text
/// box in [`ROW_PITCH`], i.e. 1 px lower than the row top.
// measured, see [`ROW_PITCH`].
pub const ROWS_TOP: f32 = 3.0;

/// The scene definition (the product's default window, 100 %, mouse outside).
#[must_use]
pub fn entry_states() -> Scene {
    Scene {
        id: ID,
        size: PRODUCT_SIZE,
        scale: 1.0,
        state: SceneState::default(),
        demo: Some(Demo::EntryStates),
        regions: &crate::regions::Regions::PRODUCT,
    }
}

/// One row of the box: content centred on a line `height` px high.
fn row<'a>(content: impl Into<Element<'a, ()>>, height: f32) -> Element<'a, ()> {
    container(content)
        .center_x(Length::Fill)
        .center_y(Length::Fixed(height))
        .into()
}

/// The scene's element.
#[must_use]
pub fn entry_demo() -> Element<'static, ()> {
    let rows: Column<'static, ()> = column![
        row(
            DragValue::new(FieldId::Frequency, format_field(FieldId::Frequency, 1000.0)),
            ROW_PITCH
        ),
        row(
            TextEntry::new(
                FieldId::Gain,
                0,
                &format_field(FieldId::Gain, 6.0),
                |_| (),
                |_| ()
            )
            .kind(FieldKind::Knob)
            .width(BLOCK_FIELD_WIDTH)
            .padding(FieldKind::Knob.look().padding(BLOCK_FIELD_HEIGHT)),
            BLOCK_FIELD_HEIGHT
        ),
        row(
            DragValue::new(FieldId::Q, format_field(FieldId::Q, 1.0)),
            ROW_PITCH
        ),
    ];
    let param_box = container(rows)
        .padding(Padding::default().top(ROWS_TOP))
        .width(Length::Fixed(BOX_W_PX))
        .height(Length::Fixed(BOX_H))
        .style(|_| container::Style {
            background: Some(Background::Color(theme::palette().param_box_bg)),
            border: Border {
                radius: BOX_RADIUS.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    container(param_box)
        .padding(Padding::default().top(BOX_AT.y).left(BOX_AT.x))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(theme::palette().display_bg_mid)),
            ..container::Style::default()
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenes::by_id;

    #[test]
    fn registered_with_demo() {
        let s = by_id(ID).expect("registered");
        assert_eq!(s.demo, Some(Demo::EntryStates));
        assert_eq!(s.size, PRODUCT_SIZE);
        assert_eq!(s.scale, 1.0);
    }

    #[test]
    fn box_width_is_the_placeholder_rounded() {
        assert_eq!(BOX_W_PX, super::super::overlay_states::BOX_W.round());
    }

    #[cfg(feature = "render")]
    mod render {
        use super::*;
        use crate::scenes::render::{Rendered, render};
        use crate::theme::DARK;
        use crate::widgets::text_entry::FIELD_PAD;

        fn rgb(c: iced::Color) -> [u8; 3] {
            let [r, g, b, _] = c.into_rgba8();
            [r, g, b]
        }

        fn px(img: &Rendered, x: u32, y: u32) -> [u8; 3] {
            let i = ((y * img.width + x) * 4) as usize;
            [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]]
        }

        fn near(p: [u8; 3], c: [u8; 3]) -> bool {
            (0..3).all(|i| p[i].abs_diff(c[i]) <= 1)
        }

        /// The well and the selection composited over it, dark.
        fn field_colours() -> ([u8; 3], [u8; 3]) {
            let (top, ground) = (DARK.entry_selection, DARK.well);
            let mix = |t: f32, g: f32| ((t * top.a + g * (1.0 - top.a)) * 255.0).round() as u8;
            let select = [
                mix(top.r, ground.r),
                mix(top.g, ground.g),
                mix(top.b, ground.b),
            ];
            (rgb(ground), select)
        }

        /// Bounding box (x0, y0, x1, y1 inclusive) of the box's pixels near any of `colours`,
        /// clear of the box's rounded corners (the display shows there, a level from the well).
        fn bbox(img: &Rendered, colours: &[[u8; 3]]) -> Option<(u32, u32, u32, u32)> {
            let mut b: Option<(u32, u32, u32, u32)> = None;
            let (bx, by, r) = (BOX_AT.x as u32, BOX_AT.y as u32, BOX_RADIUS as u32);
            for y in by..by + BOX_H as u32 {
                for x in bx + r..bx + BOX_W_PX as u32 - r {
                    if colours.iter().any(|&c| near(px(img, x, y), c)) {
                        b = Some(b.map_or((x, y, x, y), |(x0, y0, x1, y1)| {
                            (x0.min(x), y0.min(y), x1.max(x), y1.max(y))
                        }));
                    }
                }
            }
            b
        }

        #[test]
        fn renders_deterministically() {
            let scene = entry_states();
            assert_eq!(render(&scene).expect("a"), render(&scene).expect("b"));
        }

        #[test]
        fn box_and_display_backgrounds() {
            let img = render(&entry_states()).expect("render");
            let (x, y) = (BOX_AT.x as u32, BOX_AT.y as u32);
            assert_eq!(px(&img, x + 4, y + 10), rgb(PARAM_BOX_BG), "box body");
            assert_eq!(px(&img, x - 10, y), rgb(DISPLAY_BG_MID), "display");
        }

        /// The open field is the knob kind's block, 68 × 21,
        /// centred in the box's second row (x 529 + (142 − 68) / 2, y 300 + 3 + 15) —
        /// its well and its selection, inside the box.
        #[test]
        fn open_field_is_54_by_13_centred_in_the_second_row() {
            let img = render(&entry_states()).expect("render");
            let (well, select) = field_colours();
            let (x0, y0, x1, y1) = bbox(&img, &[well, select]).expect("field drawn");
            assert_eq!((x1 - x0 + 1, y1 - y0 + 1), (68, 21), "68 × 21");
            assert_eq!((x0, y0), (566, 318), "position");
        }

        /// The whole text selected, the
        /// selection one em (12.5 px) high centred on the field's middle row (field rows
        /// 4.25 … 16.75: whole rows 5 … 16) and ending at the text's end, [`FIELD_PAD`] inside
        /// the field's right edge; no caret while text is selected (the pad right of the
        /// selection is the well on the rows between the corners).
        #[test]
        fn highlight_reaches_the_right_edge_with_no_dark_ink() {
            let img = render(&entry_states()).expect("render");
            let (well, select) = field_colours();
            let (fx0, fy0, fx1, fy1) = bbox(&img, &[well, select]).expect("field drawn");
            let (sx0, sy0, sx1, sy1) = bbox(&img, &[select]).expect("selection drawn");
            assert_eq!((sy0 - fy0, sy1 - fy0), (5, 15), "one em, centred");
            assert_eq!(
                fx1 - sx1,
                FIELD_PAD as u32,
                "the text's end, 6 inside the edge"
            );
            assert!(sx0 > fx0 + 1, "the right-anchored text's start");
            for y in fy0 + 7..=fy1 - 7 {
                for x in sx1 + 1..=fx1 {
                    assert!(near(px(&img, x, y), well), "the well at ({x}, {y})");
                }
            }
        }

        /// Every row's value string leaves light ink in the box.
        #[test]
        fn value_strings_are_drawn() {
            let img = render(&entry_states()).expect("render");
            let x0 = BOX_AT.x as u32;
            let x1 = (BOX_AT.x + BOX_W_PX) as u32;
            for row in 0..3u32 {
                // The open row is the field's, 21 px high.
                let (top, h) = [(0, 15), (15, 21), (36, 15)][row as usize];
                let y0 = (BOX_AT.y + ROWS_TOP) as u32 + top;
                let lit = (y0..y0 + h)
                    .flat_map(|y| (x0..x1).map(move |x| (x, y)))
                    .filter(|&(x, y)| px(&img, x, y)[0] > 160)
                    .count();
                assert!(lit > 20, "row {row}: {lit} light ink px");
            }
        }
    }
}
