//! The box's shape picker: a click on the box's shape
//! button opens it, a block of every shape in [`Shape::ALL`](sauceeq_dsp::band::Shape::ALL)'s order (Bell first) above or below
//! the box; a click on a cell sets that shape on the band and closes it; Escape, a press outside
//! it or a second click on the shape button closes it with no change. It is a menu of
//! `crate::menus` (`menus::Anchor::Picker`): the menus' layer routes and draws it, by their rules
//! (a press outside is consumed, a chosen cell is one gesture through `menus::choose`); this
//! module gives it its place ([`place`], the picker's rule), its cells ([`cell`], [`spot`]) and
//! its drawing ([`draw`]).
//!
//! **Look**: the picker [`k::PICK_SIZE`], r [`k::PICK_RADIUS`], filled as the box with
//! its edge (`draw::draw_block`, the box's ground); its cells [`k::PICK_CELL`], r
//! [`k::PICK_CELL_RADIUS`], at x [`k::PICK_PAD`] + [`k::PICK_PITCH`].0 · (k mod 5), y
//! [`k::PICK_PAD`] + [`k::PICK_PITCH`].1 · ⌊k / 5⌋, each a well with its shape's mark
//! [`k::PICK_MARK`] centred in it; the current shape's cell engaged; a cell's states those of the
//! box's wells (pointed at, pressed, engaged).

use iced::widget::canvas::Frame;
use iced::{Point, Rectangle, Size};

use super::PlacedBox;
use super::constants as k;
use super::draw::{self, Tint, Well};
use super::input::Target;
use super::placement::{Placement, Side};
use crate::glyphs;
use crate::menus::{Row, Spot, WINDOW_MARGIN};
use crate::regions::BoxPicker;

/// An open picker as placed, window px: its rectangle and the box's shape button it was opened
/// from (its press area: a press there is the menus' `Spot::Control`, which closes it).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PickerFrom {
    /// The picker's rectangle ([`place`]).
    pub rect: Rectangle,
    /// The shape button's press area.
    pub button: Rectangle,
}

/// The picker's rectangle for a box at `p` by the layout's `rule` in a `size` window (the
/// layout's rule): left = the box's left; above the box — bottom row the box's top row −
/// `rule.rows_apart`, so rows t − 50 … t − 5 — only when the box is above its node and that top
/// row is ≥ `rule.min_top` (t ≥ 79); otherwise below it, top row the box's bottom row +
/// `rule.rows_apart` (t + 58 … t + 103 for the 54-row box). Then inside the window by
/// [`WINDOW_MARGIN`], moving along the axis that overflows (the rule's own numbers
/// keep it inside at every window size; this only guards them).
#[must_use]
pub fn place(p: &Placement, rule: BoxPicker, size: Size) -> Rectangle {
    let (w, h) = k::PICK_SIZE;
    let above = p.top - rule.rows_apart - (h - 1.0);
    let top = if p.side == Side::Above && above >= rule.min_top {
        above
    } else {
        p.bottom() + rule.rows_apart
    };
    let m = WINDOW_MARGIN;
    let top = top.min(size.height - m - h).max(m);
    let left = p.x0.min(size.width - m - w).max(m);
    Rectangle::new(Point::new(left, top), Size::new(w, h))
}

/// The picker the box `placed` opens in a `size` window by its layout's `rule`; `None` for a box
/// with no shape button.
#[must_use]
pub fn from_box(placed: &PlacedBox, rule: BoxPicker, size: Size) -> Option<PickerFrom> {
    let button = placed.targets.iter().find(|a| a.target == Target::Icon)?;
    Some(PickerFrom {
        rect: place(&placed.placement, rule, size),
        button: button.rect(),
    })
}

/// Cell `k`'s rectangle in a picker whose top-left corner is `o`.
#[must_use]
pub fn cell(o: Point, k: usize) -> Rectangle {
    let (col, row) = ((k % k::PICK_COLUMNS) as f32, (k / k::PICK_COLUMNS) as f32);
    let x = o.x + k::PICK_PAD + k::PICK_PITCH.0 * col;
    let y = o.y + k::PICK_PAD + k::PICK_PITCH.1 * row;
    Rectangle::new(Point::new(x, y), Size::new(k::PICK_CELL.0, k::PICK_CELL.1))
}

/// Whether the pixel holding `p` lies in `r` (whole-pixel edges).
fn holds(r: Rectangle, p: Point) -> bool {
    let (x, y) = (p.x.floor(), p.y.floor());
    x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height
}

/// What the window point `p` is on with the picker `from` open, among `cells` cells: cell `k`
/// (`Spot::Row(k)`), the picker's block between and around its cells (`Spot::Frame`), the shape
/// button it was opened from (`Spot::Control`), or `Spot::Outside`.
#[must_use]
pub fn spot(from: PickerFrom, cells: usize, p: Point) -> Spot {
    if holds(from.rect, p) {
        let o = from.rect.position();
        return (0..cells)
            .find(|&k| holds(cell(o, k), p))
            .map_or(Spot::Frame, Spot::Row);
    }
    if holds(from.button, p) {
        return Spot::Control;
    }
    Spot::Outside
}

/// The state of cell `k`: engaged for the current shape; the press tint while a
/// press on it is held (a cell acts on the click); the hover tint while the pointer is on it and
/// no press is held, over the engaged fill too.
#[must_use]
pub(crate) fn cell_state(
    current: bool,
    k: usize,
    lit: Option<usize>,
    pressed: Option<usize>,
) -> (Well, Option<Tint>) {
    let well = if current { Well::Engaged } else { Well::Rest };
    let tint = match pressed {
        Some(p) if p == k => Some(Tint::Press),
        Some(_) => None,
        None => (lit == Some(k)).then_some(Tint::Hover),
    };
    (well, tint)
}

/// Draws the picker of the band at 0-based `index` at `rect` (window px) with `rows` (the
/// shape menu's rows, [`Shape::ALL`](sauceeq_dsp::band::Shape::ALL)'s order, the current one marked), cell `lit` under the
/// pointer and cell `pressed` held, every colour at opacity `a` (the menus' fade).
pub fn draw(
    f: &mut Frame,
    rect: Rectangle,
    index: usize,
    rows: &[Row],
    lit: Option<usize>,
    pressed: Option<usize>,
    a: f32,
) {
    let ground = draw::block_colour(index);
    let o = rect.position();
    let cells = (0..rows.len()).map(|k| cell(o, k));
    let radii = (k::PICK_RADIUS, k::PICK_CELL_RADIUS);
    draw::draw_block(f, rect, radii, ground, cells, a);
    let mark = Size::new(k::PICK_MARK.0, k::PICK_MARK.1);
    for (n, row) in rows.iter().enumerate() {
        let crate::menus::Item::Shape(shape) = row.item else {
            continue;
        };
        let r = cell(o, n);
        let look = draw::state_look(cell_state(row.current, n, lit, pressed), index, ground);
        let fill = draw::faded(look.fill, a);
        f.fill(&draw::rounded(r, k::PICK_CELL_RADIUS), fill);
        let glyph = glyphs::shape_mark(shape.index());
        let at = draw::glyph_at(r, mark);
        let colour = draw::faded(look.mark, a);
        glyphs::draw(f, glyph, at, mark, draw::BOX_GLYPH_STROKE, colour, fill);
    }
}
