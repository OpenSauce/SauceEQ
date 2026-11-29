//! The shape menu: ten rows in
//! [`Shape::ALL`] order on the shape button, no check column — each row the shape's mark
//! and its name; the current row's name heavier and, with its mark and a
//! check at the row's end, in the band's colour; the row under the pointer filled as every list's.
//! The menu never moves with the current shape. Its box is the layout's
//! (`menus::frame_on`); the reference keeps its measured outline and pitch as positions.

use iced::widget::canvas::{Frame, Path};
use iced::{Color, Point, Rectangle, Size};
use sauceeq_dsp::band::Shape;

use super::{Ink, Item, Model, Row, row_glyph, row_rect, row_text};
use crate::glyphs;
use crate::graph::draw::scales::{CAP_HEIGHT_EM, text_size};
use crate::theme;
use crate::widgets::list;

/// The names' cap height before the current menu: 11.5 px, the largest 0.5 px step at which every name
/// ended inside the 88 px outline. No longer drawn (the menu draws
/// `--fs-menu` 13 in the 150 px block); pinned by `theme::ds2_tests`.
pub const NAME_ROWS: f32 = 11.5 * CAP_HEIGHT_EM;
/// The names' left edge before the current menu (dx 27 of the measured ink). No longer drawn; see
/// [`NAME_ROWS`].
pub const NAME_LEFT: f32 = 26.0;

const _: () = assert!(NAME_LEFT == 26.0 && text_size(NAME_ROWS) == 11.5);

/// The mark's left edge in its row, px (`--sz-menu-row-in`) …
pub const MARK_X: f32 = list::ROW_IN;
/// … its drawn size, px (`--sz-shape-mark-w` × `-h`), centred on the row (y 4.5 … 16.5) …
pub const MARK: Size = list::ROW_MARK;
/// … and the name's left edge after it and `--sz-row-gap`, px (row x 30).
pub const NAME_X: f32 = MARK_X + MARK.width + list::ROW_GAP;
/// The current row's check, `--sz-glyph-sm` square, ending `--sz-row-pad` before the
/// row's end (row x w − 34 … w − 20 of the list's width w), centred on the row.
pub const CHECK: f32 = list::GLYPH_SM;

const _: () = assert!(MARK_X == 4.0 && MARK.width == 20.0 && MARK.height == 12.0);
const _: () = assert!(NAME_X == 30.0 && CHECK == 14.0 && list::ROW_PAD == 8.0);

/// The rows: every shape in [`Shape::ALL`] order, `current` marked.
#[must_use]
pub fn rows(current: Shape) -> Vec<Row> {
    let row = |s: Shape| Row {
        item: Item::Shape(s),
        current: s == current,
    };
    Shape::ALL.into_iter().map(row).collect()
}

/// The band colour of the band whose panel or box opened the menu (`--b-line`): the panel's
/// accent (`INK_2` for a multi-selection), else the box's band's line tone.
pub(super) fn accent(m: &Model) -> Color {
    let band = || theme::palette().band_colour(m.open.band.index());
    m.panel.as_ref().map_or_else(band, |p| p.accent)
}

/// Row `r`'s mark box (row x 4 … 24, centred on the row).
#[must_use]
pub fn mark_box(r: Rectangle) -> Rectangle {
    let at = Point::new(r.x + MARK_X, r.y + (r.height - MARK.height) / 2.0);
    Rectangle::new(at, MARK)
}

/// Row `r`'s check box (row x w − 34 … w − 20, y 3.5 … 17.5).
#[must_use]
pub fn check_box(r: Rectangle) -> Rectangle {
    let x = r.x + r.width - list::ROW_PAD - CHECK;
    let at = Point::new(x, r.y + (r.height - CHECK) / 2.0);
    Rectangle::new(at, Size::new(CHECK, CHECK))
}

/// The rows of `m` at the origin `o`, row `lit` under the pointer, at the fade's `ink` (the
/// block and well are `menus`'): at rest the mark `--c-ink-2` and the name `--c-ink`; the current
/// row's name at `--fw-value`, it, the mark and the check in `--b-line`; the row under the pointer
/// (the current one too) the `--mn-hover` fill, its name, mark and check `--mn-hover-text`, the
/// weight kept.
pub fn draw(f: &mut Frame, o: Point, m: &Model, lit: Option<usize>, ink: Ink) {
    let (b, p) = (m.frame(), theme::palette());
    let band = accent(m);
    for (i, row) in m.rows.iter().enumerate() {
        let Item::Shape(shape) = row.item else {
            continue;
        };
        let r = row_rect(b, o, i);
        let lit = lit == Some(i);
        if lit {
            let pill = Path::rounded_rectangle(r.position(), r.size(), list::ROW_RADIUS.into());
            f.fill(&pill, ink.of(p.menu_highlight));
        }
        let (mark, name) = match (lit, row.current) {
            (true, _) => (p.menu_highlight_text, p.menu_highlight_text),
            (false, true) => (band, band),
            (false, false) => (p.ink_2, p.menu_text),
        };
        let glyph = glyphs::shape_mark(shape.index());
        row_glyph(f, glyph, mark_box(r), list::GLYPH_RULE, ink.of(mark), ink);
        let font = if row.current {
            theme::FONT_VALUE
        } else {
            crate::widgets::menu::TEXT_FONT
        };
        row_text(f, shape.name(), r.x + NAME_X, r, font, ink.of(name));
        if row.current {
            row_glyph(
                f,
                &glyphs::CHECK,
                check_box(r),
                list::GLYPH_RULE,
                ink.of(name),
                ink,
            );
        }
    }
}
