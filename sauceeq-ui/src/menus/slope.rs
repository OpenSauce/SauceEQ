//! The slope menu: the
//! band shape's fixed slopes, steepest at the top, growing upward from a bottom row that stays
//! where it is whatever the count. No check column: each row the slope's marker
//! and its text; at rest both `--c-ink-2`; the current row and the row under the
//! pointer alike — the text `--c-ink` at `--fw-value`, the marker `--b-line` — with no fill; the
//! current row has the tab at rest, half outside the block. Its box is the layout's
//! (`menus::frame_on`); the reference keeps its measured outline and pitch as positions.

use iced::widget::canvas::{Frame, Path};
use iced::{Point, Rectangle, Size};
use sauceeq_dsp::band::{Shape, Slope};
use sauceeq_dsp::units::format::format_slope;

use super::{Ink, Item, Model, Row, row_glyph, row_rect, row_text};
use crate::glyphs::{self, StrokeRule};
use crate::graph::draw::scales::{CAP_HEIGHT_EM, text_size};
use crate::theme;
use crate::widgets::list;

/// The texts' right edge before the current menu (x 521). No longer drawn (the menu draws the text
/// from row x 24); pinned by `theme::ds2_tests`.
pub const TEXT_RIGHT: f32 = 78.0;
/// The texts' cap height before the current menu: `--fs-menu` 13 px. No
/// longer drawn as such; see [`TEXT_RIGHT`].
pub const DIGIT_ROWS: f32 = 13.0 * CAP_HEIGHT_EM;
const _: () = assert!(TEXT_RIGHT == 78.0 && text_size(DIGIT_ROWS) == 13.0);

/// The marker's left edge in its row, px (`--sz-menu-row-in`) …
pub const MARKER_X: f32 = list::ROW_IN;
/// … its drawn size, px (`--sz-slope-mark-w` × `-h`), centred on the row (y 4 … 17) …
pub const MARKER: Size = Size::new(14.0, 13.0);
/// … and the text's left edge after it and `--sz-row-gap`, px (row x 24).
pub const TEXT_X: f32 = MARKER_X + MARKER.width + list::ROW_GAP;
/// The marker's stroke (`--sw-glyph-own`).
pub const MARKER_STROKE: StrokeRule = StrokeRule::Own(glyphs::OWN_STROKE);
/// The tab at rest, px (`--sz-tab-w` × `--sz-tab-h`), centred on the current row …
pub const TAB: Size = Size::new(22.0, 17.0);
/// … its left edge this far left of the menu's (11 px outside the block, 11 over it) …
pub const TAB_OUT: f32 = 11.0;
/// … its corner (`--r-box-btn`) …
pub const TAB_RADIUS: f32 = 5.0;
/// … its two grip lines (`--sz-tab-grip-w` × `-h`) …
pub const GRIP: Size = Size::new(2.0, 7.0);
/// … their corner (`--r-caret`) …
pub const GRIP_RADIUS: f32 = 1.0;
/// … and the gap between them (`--sz-tab-grip-gap`), the pair centred in the tab.
pub const GRIP_GAP: f32 = 2.0;

const _: () = assert!(MARKER_X == 4.0 && MARKER.width == 14.0 && MARKER.height == 13.0);
const _: () = assert!(TEXT_X == 24.0 && TAB.width == 22.0 && TAB.height == 17.0);
const _: () = assert!(TAB_OUT == 11.0 && TAB_RADIUS == 5.0 && GRIP_RADIUS == 1.0);
const _: () = assert!(GRIP.width == 2.0 && GRIP.height == 7.0 && GRIP_GAP == 2.0);

/// The rows for a band of `shape` at `slope`: `shape.fixed_slopes()` (the wheel's and the
/// Alt+Shift click's list), steepest first, the one `slope` shows as marked (by the displayed
/// value: 12.04 shows as "12" and marks the 12 row, which then snaps it, [`super::choose`]);
/// `None` for Even Tilt, whose slope text is dimmed (no slope) and stays inert.
// Bell, Low Cut, High Cut VERIFIED; every other shape's list is
// the model's, UNVERIFIED.
#[must_use]
pub fn rows(shape: Shape, slope: Slope) -> Option<Vec<Row>> {
    if shape == Shape::FlatTilt {
        return None;
    }
    let shown = slope.quantised();
    let row = |&s: &Slope| Row {
        item: Item::Slope(s),
        current: s == shown,
    };
    Some(shape.fixed_slopes().iter().map(row).collect())
}

/// Row `r`'s marker box (row x 4 … 18, y 4 … 17).
#[must_use]
pub fn marker_box(r: Rectangle) -> Rectangle {
    let at = Point::new(r.x + MARKER_X, r.y + (r.height - MARKER.height) / 2.0);
    Rectangle::new(at, MARKER)
}

/// The tab at rest on row `r` of a menu whose block starts at `left`: left − 11,
/// centred on the row's centre.
#[must_use]
pub fn tab_box(left: f32, r: Rectangle) -> Rectangle {
    let at = Point::new(left - TAB_OUT, r.y + (r.height - TAB.height) / 2.0);
    Rectangle::new(at, TAB)
}

/// The tab's two grip lines in the tab `t`, centred.
#[must_use]
pub fn grips(t: Rectangle) -> [Rectangle; 2] {
    let x = t.x + (t.width - 2.0 * GRIP.width - GRIP_GAP) / 2.0;
    let y = t.y + (t.height - GRIP.height) / 2.0;
    let grip = |x: f32| Rectangle::new(Point::new(x, y), GRIP);
    [grip(x), grip(x + GRIP.width + GRIP_GAP)]
}

/// The rows of `m` at the origin `o`, row `lit` under the pointer, at the fade's `ink`
/// (the block and well are `menus`'): its rows and, on the current row, its tab
/// (`--b-line`, its grips `--b-on`) — drawn last, over the block's edge.
pub fn draw(f: &mut Frame, o: Point, m: &Model, lit: Option<usize>, ink: Ink) {
    let (b, p) = (m.frame(), theme::palette());
    let band = super::shape::accent(m);
    let mut tab = None;
    for (i, row) in m.rows.iter().enumerate() {
        let Item::Slope(slope) = row.item else {
            continue;
        };
        let r = row_rect(b, o, i);
        let marked = row.current || lit == Some(i);
        let (marker, text, font) = if marked {
            (band, p.menu_text, theme::FONT_VALUE)
        } else {
            (p.ink_2, p.ink_2, crate::widgets::menu::TEXT_FONT)
        };
        let glyph = glyphs::slope_mark(match slope {
            Slope::Brickwall => None,
            Slope::DbPerOct(db) => Some(db),
        });
        if let Some(glyph) = glyph {
            row_glyph(f, glyph, marker_box(r), MARKER_STROKE, ink.of(marker), ink);
        }
        row_text(f, &format_slope(slope), r.x + TEXT_X, r, font, ink.of(text));
        if row.current {
            tab = Some(r);
        }
    }
    if let Some(r) = tab {
        let left = o.x + b.outline_box().dx.0;
        let t = tab_box(left, r);
        let path = Path::rounded_rectangle(t.position(), t.size(), TAB_RADIUS.into());
        f.fill(&path, ink.of(band));
        for g in grips(t) {
            let path = Path::rounded_rectangle(g.position(), g.size(), GRIP_RADIUS.into());
            f.fill(&path, ink.of(p.display_bg_mid));
        }
    }
}
