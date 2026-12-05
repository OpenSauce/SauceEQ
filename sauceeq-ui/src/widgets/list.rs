//! The list form:
//! every light list of the window drawn one way from its layout's `lists`
//! (`Regions::lists`, [`ListForm`]): a **block** with corner `--r-box` 12 in `--mn-block`, its
//! `--mn-edge` [`theme::MENU_EDGE_W`] px drawn inside it; **wells** of `--c-well` (corner
//! `--r-btn` 8) [`LIST_PAD`] in from the block, [`LIST_GAP`] apart, one per group (a separator is
//! the gap: no line); **rows** [`LIST_ROW`] high, [`WELL_PAD`] inside their well, no fill at rest,
//! the pointed-at row a `--mn-hover` pill (corner `--r-step` 6), the open submenu's row
//! `--mn-open`; the check, text, submenu mark and tag at the row parts' columns ([`row_parts`]). No
//! shadow, no gradient. A disabled row keeps its look when pointed at (no fill).
//!
//! The rows' rectangles are `widgets::menu::item_rects_on`'s for the same form, so what is drawn
//! and what a press reaches are one geometry. Look values live in this module's constants and the
//! theme's palette.

use iced::alignment::Vertical;
use iced::widget::canvas::{Frame, Path, Stroke, Text};
use iced::{Color, Pixels, Point, Rectangle, Size, advanced::text};

use super::menu::{self, MenuItem};
use crate::chrome::geometry::snap_edge;
use crate::glyphs::{self, Glyph, StrokeRule};
use crate::regions::{ListForm, ListPad, ListTokens, ListWidth};
use crate::theme;

/// A row's height, px (`--sz-row` 21).
pub const LIST_ROW: f32 = 21.0;
/// From the block's edge to its wells, px (`--sz-menu-pad`).
pub const LIST_PAD: f32 = 4.0;
/// Between two wells, px (`--sz-menu-gap`; a separator).
pub const LIST_GAP: f32 = 4.0;
/// From a well's edge to its rows, px (`--sz-well-pad`).
pub const WELL_PAD: f32 = 2.0;
/// From a row's left edge to its check column, px (`--sz-menu-row-in`).
pub const ROW_IN: f32 = 4.0;
/// The check column's width, px (`--sz-menu-gutter`).
pub const GUTTER: f32 = 16.0;
/// Between the check column and the text, px (`--sz-row-gap`).
pub const ROW_GAP: f32 = 6.0;
/// From the submenu mark's or the tag's end to the row's right edge, px (`--sz-row-pad`).
pub const ROW_PAD: f32 = 8.0;
/// The check's drawn size, px (`--sz-glyph-sm`).
pub const GLYPH_SM: f32 = 14.0;
/// The submenu mark's drawn size, px (`--sz-row-sub-glyph`).
pub const ROW_SUB_GLYPH: f32 = 13.0;
/// The block's corner radius, px (`--r-box` 12).
pub const BLOCK_RADIUS: f32 = crate::param_display::constants::CORNER_RADIUS;
/// A well's corner radius, px (`--r-btn` 8).
pub const WELL_RADIUS: f32 = crate::panel::constants::WELL_RADIUS;
/// A row's fill's corner radius, px (`--r-step` 6).
pub const ROW_RADIUS: f32 = crate::panel::constants::STEP_RADIUS;
/// A row's text line box, px (`--fs-menu` 13's, centred on the row: y 4 … 17).
pub const TEXT_LINE: f32 = 13.0;
/// A tag's size, px (`--fs-label` 10.5).
pub const TAG_PX: f32 = 10.5;

// The eleven list widths, px (the design's tokens).
/// `--sz-mn-bg-w`: the background menu.
pub const MN_BG_W: f32 = 155.0;
/// `--sz-mn-size-w`: the window size list.
pub const MN_SIZE_W: f32 = 132.0;
/// `--sz-mn-range-w`: the range list.
pub const MN_RANGE_W: f32 = 86.0;
/// `--sz-mn-band-w`: the band menu.
pub const MN_BAND_W: f32 = 150.0;
/// `--sz-mn-shape-w`: the shape submenu and the shape menu.
pub const MN_SHAPE_W: f32 = 150.0;
/// `--sz-mn-slope-sub-w`: the band menu's slope submenu.
pub const MN_SLOPE_SUB_W: f32 = 124.0;
/// `--sz-mn-help-w`: the `?` menu.
pub const MN_HELP_W: f32 = 190.0;
/// `--sz-mn-scale-w`: the scaling list.
pub const MN_SCALE_W: f32 = 140.0;
/// `--sz-mn-slope-w`: the slope menu.
pub const MN_SLOPE_W: f32 = 120.0;
/// `--sz-mn-choice-w`: an analyzer setting's choice list.
pub const MN_CHOICE_W: f32 = 132.0;
/// `--sz-mn-preset-min-w`: the preset list's least width.
pub const MN_PRESET_MIN_W: f32 = 138.0;

/// The product's token widths of the lists part b draws (`Regions::PRODUCT.lists.width`).
pub const TOKENS: ListTokens = ListTokens {
    band: MN_BAND_W,
    background: MN_BG_W,
    shape_sub: MN_SHAPE_W,
    slope_sub: MN_SLOPE_SUB_W,
    help: MN_HELP_W,
    size: MN_SIZE_W,
    scaling: MN_SCALE_W,
    choice: MN_CHOICE_W,
};

/// The list form: 21 px rows, a 4 px block pad and a 2 px well pad,
/// a separator spanning a well's bottom pad, the 4 px gap and the next well's top pad, token
/// widths, a submenu [`SUBMENU_GAP`] beside its parent block.
/// `Regions::PRODUCT`'s lists read it, and `widgets::menu::MenuView` lays out in it (its submenu
/// at today's place until part e, `widgets::menu`'s `VIEW_FORM`).
pub const FORM: ListForm = ListForm {
    row: LIST_ROW,
    pad: ListPad::Wells {
        block: LIST_PAD,
        well: WELL_PAD,
    },
    separator: 2.0 * WELL_PAD + LIST_GAP,
    width: ListWidth::Token(TOKENS),
    submenu_gap: SUBMENU_GAP,
};

/// A submenu opens 2 px right of its parent block's outer edge (2 px left of it when it
/// would pass W − 4), its first row level with the row that opens it.
pub const SUBMENU_GAP: f32 = 2.0;

// The one form's height: 8 + Σ (21 · rows + 4) + 4 · (wells − 1) = 2 · 6 + 21 · rows + 8 · separators.
const _: () = assert!(LIST_PAD + WELL_PAD == 6.0 && FORM.separator == 8.0);

// The row parts' columns add up: text from row x 26, the check centred in its column at row x 5, the
// text room w − 46 (19 less on a submenu row).
const _: () = assert!(ROW_IN + GUTTER + ROW_GAP == 26.0);
const _: () = assert!(ROW_IN + (GUTTER - GLYPH_SM) / 2.0 == 5.0);
const _: () = assert!(2.0 * (LIST_PAD + WELL_PAD) + ROW_IN + GUTTER + ROW_GAP + ROW_PAD == 46.0);
const _: () = assert!(ROW_SUB_GLYPH + ROW_GAP == 19.0);

/// The glyphs' stroke (`--sw-glyph` 2.2 per 16 units).
pub(crate) const GLYPH_RULE: StrokeRule =
    StrokeRule::PerUnits(glyphs::GLYPH_STROKE, glyphs::GLYPH_UNITS);

/// The glyph row `item` carries and the box it is drawn in: a checked action
/// the check mark in its check column, a submenu row the chevron right as
/// its mark; else none. [`draw_list`] draws exactly this.
#[must_use]
pub fn row_glyph(item: &MenuItem, parts: &RowParts) -> Option<(&'static Glyph, Rectangle)> {
    match item {
        MenuItem::Action { checked: true, .. } => Some((&glyphs::CHECK, parts.check)),
        MenuItem::Submenu { .. } => Some((&glyphs::CHEVRON_RIGHT, parts.mark)),
        _ => None,
    }
}

/// A row's parts, window coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowParts {
    /// The check's box ([`GLYPH_SM`] square, centred in the check column).
    pub check: Rectangle,
    /// The text's left edge.
    pub text_x: f32,
    /// The text's line box: its top and height.
    pub text_line: (f32, f32),
    /// Room for the text, px (to [`ROW_PAD`] before the row's end, or before the submenu mark).
    pub text_room: f32,
    /// The submenu mark's box ([`ROW_SUB_GLYPH`] square).
    pub mark: Rectangle,
    /// Where a tag's right edge is.
    pub tag_right: f32,
}

/// The parts of row `row` (a rectangle `item_rects_on` gives); `submenu`: whether it carries the
/// submenu mark (the text room 19 less).
#[must_use]
pub fn row_parts(row: Rectangle, submenu: bool) -> RowParts {
    let end = row.x + row.width - ROW_PAD;
    let text_x = row.x + ROW_IN + GUTTER + ROW_GAP;
    let mark_less = if submenu {
        ROW_SUB_GLYPH + ROW_GAP
    } else {
        0.0
    };
    RowParts {
        check: Rectangle::new(
            Point::new(
                row.x + ROW_IN + (GUTTER - GLYPH_SM) / 2.0,
                row.y + (row.height - GLYPH_SM) / 2.0,
            ),
            Size::new(GLYPH_SM, GLYPH_SM),
        ),
        text_x,
        text_line: (row.y + (row.height - TEXT_LINE) / 2.0, TEXT_LINE),
        text_room: end - text_x - mark_less,
        mark: Rectangle::new(
            Point::new(
                end - ROW_SUB_GLYPH,
                row.y + (row.height - ROW_SUB_GLYPH) / 2.0,
            ),
            Size::new(ROW_SUB_GLYPH, ROW_SUB_GLYPH),
        ),
        tag_right: end,
    }
}

/// The wells of a list of `items` with outer rect `outer` in `form`, top to bottom: one per run of
/// rows between separators, the block's width less its pad on each side, from its first row's top
/// to its last row's bottom with the well's pad around them.
#[must_use]
pub fn wells(form: ListForm, outer: Rectangle, items: &[MenuItem]) -> Vec<Rectangle> {
    let (block, well) = form.pad.block_and_well();
    let (x, width) = (outer.x + block, outer.width - 2.0 * block);
    let mut out = Vec::new();
    let mut run: Option<(f32, f32)> = None;
    let rows = items.iter().zip(menu::item_rects_on(form, outer, items));
    for (item, r) in rows {
        match (item, run) {
            (MenuItem::Separator, Some((top, bottom))) => {
                out.push(Rectangle::new(
                    Point::new(x, top),
                    Size::new(width, bottom - top),
                ));
                run = None;
            }
            (MenuItem::Separator, None) => {}
            (_, Some((top, _))) => run = Some((top, r.y + r.height + well)),
            (_, None) => run = Some((r.y - well, r.y + r.height + well)),
        }
    }
    if let Some((top, bottom)) = run {
        out.push(Rectangle::new(
            Point::new(x, top),
            Size::new(width, bottom - top),
        ));
    }
    out
}

/// What a list shows besides its rows: the pointed-at row, the row whose submenu is open, the
/// band colour of the two band lists (the context layer's lists pass none), and tags.
#[derive(Debug, Clone, Copy, Default)]
pub struct ListState<'a> {
    /// The row under the pointer (or pressed, keyboard-marked, nearest).
    pub lit: Option<usize>,
    /// The row whose submenu is open.
    pub open: Option<usize>,
    /// The band colour a checked row's text and check take: only the shape and slope
    /// menus.
    pub accent: Option<Color>,
    /// Tags: (row, text).
    pub tags: &'a [(usize, &'a str)],
    /// Shape marks: (row, mark) — the shape submenu's.
    pub marks: &'a [(usize, &'static Glyph)],
}

/// A shape submenu row's mark (`--sz-shape-mark-w` × `-h`, the band controls' box) from
/// the text's place, centred on the row; the text after it and [`ROW_GAP`].
pub const ROW_MARK: Size = Size::new(
    crate::panel::constants::SHAPE_MARK.0,
    crate::panel::constants::SHAPE_MARK.1,
);

const _: () = assert!(ROW_MARK.width == 20.0 && ROW_MARK.height == 12.0);

/// The shape mark's box of row `row` (row x 26 … 46, y 4.5 … 16.5) and the text's left
/// edge after it (row x 52).
#[must_use]
pub fn row_mark(row: Rectangle) -> (Rectangle, f32) {
    let x = row_parts(row, false).text_x;
    let at = Point::new(x, row.y + (row.height - ROW_MARK.height) / 2.0);
    (Rectangle::new(at, ROW_MARK), x + ROW_MARK.width + ROW_GAP)
}

/// The inks of a row: (text and check, submenu mark and tag).
fn inks(item: &MenuItem, lit: bool, accent: Option<Color>) -> (Color, Color) {
    let p = theme::palette();
    let enabled = match item {
        MenuItem::Action { enabled, .. } => *enabled,
        MenuItem::Submenu { items, .. } => !items.is_empty(),
        MenuItem::Separator => false,
    };
    let checked = matches!(item, MenuItem::Action { checked: true, .. });
    match (enabled, lit) {
        (false, _) => (p.menu_text_disabled, p.menu_text_disabled),
        (true, true) => (p.menu_highlight_text, p.menu_highlight_text),
        (true, false) => {
            let text = accent.filter(|_| checked).unwrap_or(p.menu_text);
            (text, p.ink_2)
        }
    }
}

/// Draws the list of `items` with outer rect `outer` into `frame` (frame coordinates) in `form`
/// (the layout's, `Regions::lists`), showing `state` (module docs).
pub fn draw_list(
    frame: &mut Frame,
    form: ListForm,
    outer: Rectangle,
    items: &[MenuItem],
    state: ListState<'_>,
) {
    let p = theme::palette();
    let outer = Rectangle::new(
        Point::new(snap_edge(outer.x), snap_edge(outer.y)),
        outer.size(),
    );
    let block = Path::rounded_rectangle(outer.position(), outer.size(), BLOCK_RADIUS.into());
    frame.fill(&block, p.menu_bg);
    let (w, half) = (theme::MENU_EDGE_W, theme::MENU_EDGE_W / 2.0);
    let edge = Path::rounded_rectangle(
        Point::new(outer.x + half, outer.y + half),
        Size::new(outer.width - w, outer.height - w),
        (BLOCK_RADIUS - half).into(),
    );
    frame.stroke(
        &edge,
        Stroke::default().with_color(p.menu_border).with_width(w),
    );
    for well in wells(form, outer, items) {
        let path = Path::rounded_rectangle(well.position(), well.size(), WELL_RADIUS.into());
        frame.fill(&path, p.well);
    }
    let rows = items.iter().zip(menu::item_rects_on(form, outer, items));
    for (i, (item, r)) in rows.enumerate() {
        let label = match item {
            MenuItem::Separator => continue,
            MenuItem::Action { label, .. } | MenuItem::Submenu { label, .. } => label,
        };
        let lit = state.lit == Some(i) && item.selectable();
        let open = !lit && state.open == Some(i) && item.opens_submenu();
        let fill = (lit.then_some(p.menu_highlight)).or(open.then_some(p.chip_hover));
        if let Some(fill) = fill {
            let pill = Path::rounded_rectangle(r.position(), r.size(), ROW_RADIUS.into());
            frame.fill(&pill, fill);
        }
        let (ink, ink_2) = inks(item, lit, state.accent);
        let parts = row_parts(r, matches!(item, MenuItem::Submenu { .. }));
        let glyph = |frame: &mut Frame, g: &Glyph, at: Rectangle, colour: Color| {
            glyphs::draw(
                frame,
                g,
                at.position(),
                at.size(),
                GLYPH_RULE,
                colour,
                p.well,
            );
        };
        if let Some((g, at)) = row_glyph(item, &parts) {
            // The check takes the text's ink, the submenu mark the mark's.
            let colour = if matches!(item, MenuItem::Submenu { .. }) {
                ink_2
            } else {
                ink
            };
            glyph(frame, g, at, colour);
        }
        let mut text_x = parts.text_x;
        if let Some(&(_, mark)) = state.marks.iter().find(|(row, _)| *row == i) {
            let (at, x) = row_mark(r);
            glyph(frame, mark, at, ink_2);
            text_x = x;
        }
        let (top, line) = parts.text_line;
        frame.fill_text(Text {
            content: label.clone(),
            position: Point::new(text_x, top + line / 2.0),
            color: ink,
            size: Pixels(menu::TEXT_SIZE),
            line_height: text::LineHeight::Absolute(Pixels(line)),
            font: menu::TEXT_FONT,
            align_x: text::Alignment::Left,
            align_y: Vertical::Center,
            ..Text::default()
        });
        if let Some(&(_, tag)) = state.tags.iter().find(|(row, _)| *row == i) {
            frame.fill_text(Text {
                content: tag.to_owned(),
                position: Point::new(parts.tag_right, top + line / 2.0),
                color: ink_2,
                size: Pixels(TAG_PX),
                line_height: text::LineHeight::Absolute(Pixels(line)),
                font: theme::FONT_SEMIBOLD,
                align_x: text::Alignment::Right,
                align_y: Vertical::Center,
                ..Text::default()
            });
        }
    }
}
