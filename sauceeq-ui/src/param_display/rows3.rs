//! The product's box, a layout's [`BoxInterior::Rows3`](crate::regions::BoxInterior::Rows3):
//! three lines in a w × 54 box — the frequency and the gain (shapes with gain) or the slope (the others,
//! [`layout::has_gain`], the function's); Q, and `Ctrl` or the slope control; the button row —
//! w = max(126, ⌈t₁ + t₂ + 18⌉) in the layout's box type (`Regions::text`), placed by the
//! function's rule with h 54 ([`draw::place_sized`]). Its outline is the w × 54 rectangle (no
//! pointer's tail); every target is its rectangle (no pad); the chip and everything else inside is
//! [`Target::Empty`]. No note row: the piano display is version 1.1 (the function track's answer
//! to the slice's question F4). Pure; pixel-index coordinates (`graph::layout`).

use iced::{Point, Size};
use sauceeq_dsp::band::{BandParams, Shape};

use super::constants as k;
use super::input::{PressArea, Target};
use super::layout::{self, Anchor, Cell, Field, Item, Role, Row};
use super::{EMPTY_OFFSET, Model, PlacedBox, draw};
use crate::bar::draw::advance;

/// The edge a cell's left column is counted from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Edge {
    /// `n` px right of the box's left edge (box column `n`).
    Left(f32),
    /// `n` px left of the box's right edge (box column `w − n`): what sits at the right keeps its
    /// distance to the right edge.
    Right(f32),
}

/// A cell of the box: its left column (from an edge), top row, width and height, box px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// Its left column.
    pub x: Edge,
    /// Its top row.
    pub y: f32,
    /// Its width, px.
    pub w: f32,
    /// Its height, px.
    pub h: f32,
}

impl Place {
    /// Its inclusive window cell in a box at left column `x0`, top row `top`, `w` wide.
    #[must_use]
    pub fn cell(&self, x0: f32, top: f32, w: f32) -> Cell {
        let left = x0
            + match self.x {
                Edge::Left(n) => n,
                Edge::Right(n) => w - n,
            };
        let top = top + self.y;
        Cell {
            x: (left, left + self.w - 1.0),
            y: (top, top + self.h - 1.0),
        }
    }
}

/// The places of the box's cells (box px).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cells {
    /// The band's number chip (drawn by `draw`, part c1; no target: a press on it is the
    /// box's).
    pub chip: Place,
    /// The bypass well.
    pub power: Place,
    /// The solo well.
    pub solo: Place,
    /// The delete well.
    pub delete: Place,
    /// The shape button.
    pub shape: Place,
    /// The band-menu button.
    pub menu: Place,
    /// The slope control's two press rectangles, left first (shapes without gain; the columns
    /// between them are the box's).
    pub step: [Place; 2],
}

/// A well of the button row at box column `x`, `w` wide.
const fn well(x: f32, w: f32) -> Place {
    Place {
        x: Edge::Left(x),
        y: k::BOX_BTN_Y,
        w,
        h: k::BOX_BTN_H,
    }
}

/// A press rectangle of the slope control `n` px left of the right edge.
const fn step(n: f32) -> Place {
    Place {
        x: Edge::Right(n),
        y: k::BOX_STEP_Y,
        w: k::BOX_STEP_W,
        h: k::BOX_STEP_H,
    }
}

/// Chip 5, 34, 18, 16 · bypass 27 · solo 45 · delete 63 (15 × 16 at row 34) · shape
/// 84, 34, 20, 16 · band menu 106, 34, 15, 16 · the slope control w − 39, 17 and w − 21, 17,
/// 15 × 14 each. The button row keeps its distance to the left edge, the slope control to the
/// right.
pub const CELLS: Cells = Cells {
    chip: well(5.0, k::BOX_CHIP_W),
    power: well(27.0, k::BOX_BTN_W),
    solo: well(45.0, k::BOX_BTN_W),
    delete: well(63.0, k::BOX_BTN_W),
    shape: well(84.0, k::BOX_SHAPE_W),
    menu: well(106.0, k::BOX_BTN_W),
    step: [step(39.0), step(21.0)],
};

/// The box's width for a first line of texts `t1` (the frequency) and `t2` (the gain, or the
/// slope) px wide: max(126, ⌈t₁ + t₂ + 18⌉) — 6 px inset on each side and at least 6 between
/// the two texts.
#[must_use]
pub fn width(t1: f32, t2: f32) -> f32 {
    let need = t1 + t2 + 2.0 * k::BOX_INSET + k::BOX_TEXT_GAP;
    need.ceil().max(k::BOX_MIN_W)
}

/// The box's texts for a band (the function's strings, `layout::rows`, without the note row).
struct Texts {
    freq: String,
    /// The gain or the slope, and which.
    right: (String, Field),
    q: String,
    shape: Shape,
}

impl Texts {
    fn of(params: &BandParams) -> Self {
        let mut texts = Texts {
            freq: String::new(),
            right: (String::new(), Field::Gain),
            q: String::new(),
            shape: params.shape,
        };
        for row in layout::rows(params, false) {
            match row {
                Row::Frequency(s) => texts.freq = s,
                Row::Gain(s) => texts.right = (s, Field::Gain),
                Row::Q(s) | Row::QCtrl { q: s, .. } => texts.q = s,
                Row::Slope { slope, .. } => texts.right = (slope, Field::Slope),
                Row::Note(_) => {}
            }
        }
        texts
    }

    /// Shapes with gain show `Ctrl`; the others the slope control.
    fn gain(&self) -> bool {
        self.right.1 == Field::Gain
    }
}

/// A line's cap rows' top for a line at box row `y`, `line` rows high, at a box top `top`, for a
/// text whose cap box is `rows` high: the cap box centred on the line, on a whole row (the drawing
/// centres the text on its cap box).
fn cap_top(top: f32, y: f32, line: f32, rows: f32) -> f32 {
    (top + y + (line - rows) / 2.0).round()
}

/// The press area of an inclusive cell.
fn area(target: Target, c: Cell) -> PressArea {
    PressArea {
        target,
        x: (c.x.0, c.x.1 + 1.0),
        y: (c.y.0, c.y.1 + 1.0),
    }
}

/// The product's box for `model` in a `size` window (`super::geometry` for
/// [`BoxInterior::Rows3`](crate::regions::BoxInterior::Rows3)): placed by the function's rule
/// with h 54 and w by [`width`]; its targets the wells', the slope control's two rectangles and
/// each value's advance box on its 13-row line; its items the wells' cells, the two slope
/// rectangles (`Item::UpDown`, left first) and the texts, each value anchored at its last column
/// whatever its alignment.
#[must_use]
pub fn geometry(model: &Model, size: Size) -> PlacedBox {
    let text = &model.regions.text;
    let measure = |s: &str| advance(s, text.box_face, text.box_px);
    let texts = Texts::of(&model.params);
    let (t1, t2, tq) = (
        measure(&texts.freq),
        measure(&texts.right.0),
        measure(&texts.q),
    );
    let w = width(t1, t2);
    let mut placement = draw::place_sized(model, size, w, k::BOX_H);
    placement.pointer = None;
    let (x0, top) = (placement.x0, placement.top);
    let cell = |p: &Place| p.cell(x0, top, w);

    let mut items = vec![
        Item::Power(cell(&CELLS.power)),
        Item::Solo(cell(&CELLS.solo)),
        Item::Delete(cell(&CELLS.delete)),
        Item::Icon {
            shape: texts.shape,
            cell: cell(&CELLS.shape),
        },
        Item::Menu(cell(&CELLS.menu)),
    ];
    let mut targets: Vec<PressArea> = vec![
        area(Target::Power, cell(&CELLS.power)),
        area(Target::Solo, cell(&CELLS.solo)),
        area(Target::Delete, cell(&CELLS.delete)),
        area(Target::Icon, cell(&CELLS.shape)),
        area(Target::Menu, cell(&CELLS.menu)),
    ];

    // The values: each its advance box on its line; its item anchored at its last column.
    let (y1, y2, line) = (k::BOX_LINE1_Y, k::BOX_LINE2_Y, k::BOX_LINE);
    let left = x0 + k::BOX_INSET;
    let right = x0 + w - k::BOX_INSET;
    let values = [
        (&texts.freq, Field::Freq, (left, left + t1), y1),
        (&texts.right.0, texts.right.1, (right - t2, right), y1),
        (&texts.q, Field::Q, (left, left + tq), y2),
    ];
    for (s, field, x, y) in values {
        items.push(Item::Text {
            text: s.clone(),
            anchor: Anchor::Right(x.1 - 1.0),
            cap_top: cap_top(top, y, line, k::CAP_ROWS),
            role: Role::Value(field),
        });
        targets.push(PressArea {
            target: Target::Value(field),
            x,
            y: (top + y, top + y + line),
        });
    }

    if texts.gain() {
        let (cx, cy) = k::BOX_CTRL;
        items.push(Item::Text {
            text: "Ctrl".to_owned(),
            anchor: Anchor::Left(x0 + cx),
            cap_top: cap_top(top, cy, k::BOX_HINT_LINE, k::HINT_CAP_ROWS),
            role: Role::Ctrl,
        });
    } else {
        // The slope control: each of its two rectangles does what today's ⇕ does.
        for p in &CELLS.step {
            items.push(Item::UpDown(cell(p)));
            targets.push(area(Target::UpDown, cell(p)));
        }
    }

    PlacedBox {
        interior: model.regions.hover_box.interior,
        targets,
        empty: Point::new(x0, top) + EMPTY_OFFSET,
        placement,
        items,
        slope_menu: model.regions.hover_box.slope_menu,
    }
}

/// Unit tests of the pure pieces; the product's layout has its own test modules.
#[cfg(test)]
mod tests {
    use super::*;

    /// The width rule on measured advances (the shipped type, 11.5 px, 850):
    /// 126 (`3000.0 Hz` + `+2.00 dB`), 127 (`80.000 Hz` + `48 dB/oct`), 130 (`1000.0 Hz` +
    /// `+30.00 dB`), 137 (`1000.0 Hz` + `21.7 dB/oct`), and 126 for `20000 Hz` + `12 dB/oct`.
    #[test]
    fn the_width_rule_on_the_slices_advances() {
        assert_eq!(width(55.37, 49.00), 126.0);
        assert_eq!(width(55.37, 53.20), 127.0);
        assert_eq!(width(55.37, 55.90), 130.0);
        assert_eq!(width(55.37, 63.16), 137.0);
        assert_eq!(width(52.31, 53.20), 126.0);
    }

    /// The cells at w 126 and 137: the button row from the left edge, the slope control's
    /// rectangles from the right (columns 87 … 101 and 105 … 119 at 126).
    #[test]
    fn the_cells_at_126_and_137() {
        let at = |p: &Place, w: f32| p.cell(0.0, 0.0, w);
        for w in [126.0, 137.0] {
            assert_eq!(
                at(&CELLS.chip, w),
                Cell {
                    x: (5.0, 22.0),
                    y: (34.0, 49.0)
                }
            );
            assert_eq!(at(&CELLS.menu, w).x, (106.0, 120.0));
        }
        assert_eq!(at(&CELLS.step[0], 126.0).x, (87.0, 101.0));
        assert_eq!(at(&CELLS.step[1], 126.0).x, (105.0, 119.0));
        assert_eq!(at(&CELLS.step[1], 137.0).x, (116.0, 130.0));
        assert_eq!(at(&CELLS.step[0], 137.0).y, (17.0, 30.0));
    }
}
