//! The slope menu: the
//! band shape's fixed slopes, steepest at the top, growing upward from a bottom row that stays
//! where it is whatever the count. No check column: each row the slope's marker
//! and its text; at rest both `--c-ink-2`; the current row and the row under the
//! pointer alike — the text `--c-ink` at `--fw-value`, the marker `--b-line` — with no fill; the
//! current row has the tab at rest, half outside the block. Its box is the layout's
//! (`menus::frame_on`); the reference keeps its measured outline and pitch as positions.

use iced::alignment::Vertical;
use iced::widget::canvas::{Frame, Path, Text};
use iced::widget::text::Alignment;
use iced::{Pixels, Point, Rectangle, Size};
use sauceeq_dsp::band::{Shape, Slope, SlopeStep, slope_from_index, slope_index};
use sauceeq_dsp::units::format::format_slope;

use super::{Ink, Item, Model, Row, row_glyph, row_rect, row_text};
use crate::glyphs::{self, StrokeRule};
use crate::graph::draw::scales::{CAP_HEIGHT_EM, text_size};
use crate::param_display::edit;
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

/// The dragged tab, px (`--sz-tab-w-drag` × `--sz-tab-h`), following the pointer's y …
pub const TAB_DRAG: Size = Size::new(29.0, 17.0);
/// … its left edge this far left of the menu's (the layout keeps room for it,
/// [`super::SLOPE_TAB_REACH`]) …
pub const TAB_DRAG_OUT: f32 = 15.0;
/// … the pad around its value (`--sz-tab-pad`), the value centred in what is left, at
/// `--fs-hint` ([`theme::HINT_TEXT_PX`]) / `--fw-value` ([`theme::FONT_VALUE`]) …
pub const TAB_PAD: f32 = 4.0;
/// … and its text at Brickwall, which has no number.
pub const TAB_BRICKWALL: &str = "BW";

const _: () = assert!(MARKER_X == 4.0 && MARKER.width == 14.0 && MARKER.height == 13.0);
const _: () = assert!(TEXT_X == 24.0 && TAB.width == 22.0 && TAB.height == 17.0);
const _: () = assert!(TAB_OUT == 11.0 && TAB_RADIUS == 5.0 && GRIP_RADIUS == 1.0);
const _: () = assert!(GRIP.width == 2.0 && GRIP.height == 7.0 && GRIP_GAP == 2.0);
const _: () = assert!(TAB_DRAG.width == 29.0 && TAB_DRAG.height == 17.0 && TAB_PAD == 4.0);
const _: () = assert!(TAB_DRAG_OUT == 15.0 && TAB_DRAG_OUT == super::SLOPE_TAB_REACH);

/// The rows for a band of `shape` at `slope`: `shape.fixed_slopes()` (the wheel's and the
/// Alt+Shift click's list), steepest first, a row current only when `slope` **is** its slope at
/// the menu's shown precision ([`Slope::quantised`]: 12.04 marks the 12 row; 12.1 and 21.7, in
/// between, mark none); every row shows its own text ([`draw`]); a click on the
/// current row snaps to the row's own value ([`super::choose`]). `None` for Even Tilt, whose
/// slope text is dimmed (no slope) and stays inert. A slope that is not a number marks no row.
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
        current: s.quantised() == shown,
    };
    Some(shape.fixed_slopes().iter().map(row).collect())
}

/// The row of `rows` nearest `slope` on the host index (`slope_index`, a row one index step from
/// the next; a tie goes to the steeper row): a listed slope's own row (the current row), and for
/// a slope in between the nearer of its two. A left press on it starts the menu's drag (#21).
/// `None` for a slope that is not a number.
#[must_use]
pub fn nearest(rows: &[Row], slope: Slope) -> Option<usize> {
    let at = slope_index(slope);
    let off = |i: usize| match rows[i].item {
        Item::Slope(s) => (slope_index(s) - at).abs(),
        Item::Shape(_) => f64::INFINITY,
    };
    (0..rows.len())
        .filter(|_| at.is_finite())
        .min_by(|&a, &b| off(a).total_cmp(&off(b)))
}

/// The tab's rest centre (y) for `slope` among `rows` (steepest first), row `i`'s centre at
/// `centre(i)`: the current row's centre; for a slope v between two listed slopes a and b
/// (dB/oct, the list's neighbours), centre(a) + (v − a) / (b − a) · (centre(b) − centre(a))
/// (the design); below the list's last slope or above its steepest number, that end row's.
/// Brickwall is a row of its own (no value lies between 96 and it). `None` for a slope that is
/// not a number.
#[must_use]
pub fn rest_centre(rows: &[Row], slope: Slope, centre: impl Fn(usize) -> f32) -> Option<f32> {
    if let Some(i) = rows.iter().position(|r| r.current) {
        return Some(centre(i));
    }
    let Slope::DbPerOct(v) = slope else {
        return None;
    };
    let db = |i: usize| match rows.get(i)?.item {
        Item::Slope(Slope::DbPerOct(d)) => Some(d),
        _ => None,
    };
    let top = (0..rows.len()).find(|&i| db(i).is_some())?;
    let last = (0..rows.len()).rfind(|&i| db(i).is_some())?;
    if !v.is_finite() {
        return None;
    }
    // Row i steeper (above), row i + 1 its shallower neighbour (below).
    for i in top..last {
        let (Some(b), Some(a)) = (db(i), db(i + 1)) else {
            continue;
        };
        if a <= v && v <= b && b > a {
            return Some(centre(i + 1) + (v - a) / (b - a) * (centre(i) - centre(i + 1)));
        }
    }
    Some(centre(if db(top).is_some_and(|b| v > b) {
        top
    } else {
        last
    }))
}

/// The slope menu `m`'s tab at rest at the origin `o`: [`TAB`] at the menu's left − [`TAB_OUT`],
/// centred on [`rest_centre`] (the current row's centre, or between two rows). It is also the
/// tab's target (#81): every pointer event inside it goes to the tab, before the row beneath and
/// before "a press outside closes the menu" (the menu layer reads it).
#[must_use]
pub fn rest_tab(m: &Model, o: Point) -> Option<Rectangle> {
    let b = m.frame();
    let centre = |i: usize| {
        let r = row_rect(b, o, i);
        r.y + r.height / 2.0
    };
    let y = rest_centre(&m.rows, m.slope, centre)?;
    let left = o.x + b.outline_box().dx.0;
    let at = Point::new(left - TAB_OUT, y - TAB.height / 2.0);
    Some(Rectangle::new(at, TAB))
}

/// The dragged tab of a menu whose block starts at `left`, the pointer at y `y`: [`TAB_DRAG`]
/// at `left` − [`TAB_DRAG_OUT`], centred on `y` (unclamped).
#[must_use]
pub fn drag_tab(left: f32, y: f32) -> Rectangle {
    let at = Point::new(left - TAB_DRAG_OUT, y - TAB_DRAG.height / 2.0);
    Rectangle::new(at, TAB_DRAG)
}

/// The dragged tab's text for `slope`, the slope the drag sets: one decimal, no unit (`21.7`),
/// the decimal [`Slope::quantised`]'s (the one the slope's value text shows: 7.7499995 is `7.8`);
/// [`TAB_BRICKWALL`] at Brickwall.
#[must_use]
pub fn drag_text(slope: Slope) -> String {
    match slope.quantised() {
        Slope::DbPerOct(db) => format!("{db:.1}"),
        Slope::Brickwall => TAB_BRICKWALL.to_owned(),
    }
}

/// The drag on the current row (#21): travel inside this many px of the press, up or down, moves
/// nothing (SauceEQ's own number) …
pub const DRAG_DEAD_ZONE_PX: f32 = 4.0;
/// … and past it, one row pitch of travel is this many host-index steps (one list step), up
/// steeper, measured from the dead zone's edge it left by (so going live moves nothing).
pub const DRAG_INDEX_PER_ROW: f64 = 1.0;
/// The most notches one wheel event steps (a bound; the whole list is 200 notches).
const MAX_NOTCHES: f32 = 400.0;
const _: () = assert!(DRAG_DEAD_ZONE_PX == 4.0 && DRAG_INDEX_PER_ROW == 1.0);
/// `slope` on a band of `shape` after a wheel turn of `notches` over the open slope menu (#21):
/// one fine step of the host index per whole notch, up steeper — the Shift + wheel's step
/// elsewhere ([`edit::fine_slope`]: 0.05 of the index on its grain, clamped by the shape; one
/// notch up from 96 is a cut's Brickwall, one notch down from Brickwall is 96).
#[must_use]
pub fn nudged(shape: Shape, slope: Slope, notches: f32) -> Slope {
    let whole = notches.trunc();
    if !whole.is_finite() {
        return slope;
    }
    let dir = if whole > 0.0 {
        SlopeStep::Steeper
    } else {
        SlopeStep::Shallower
    };
    let mut s = slope;
    // Bounded: at most `MAX_NOTCHES` steps.
    for _ in 0..whole.abs().min(MAX_NOTCHES) as u32 {
        s = edit::fine_slope(shape, s, dir);
    }
    s
}

/// The slope a drag of `rows` row pitches up from the press (down negative) sets on a band of
/// `shape` that had `from` at the press: [`DRAG_INDEX_PER_ROW`] index steps per row from
/// `from`'s index (Brickwall's is the list's top, 10, a row above 96's), mapped back and clamped
/// by the shape.
#[must_use]
pub fn dragged(shape: Shape, from: Slope, rows: f32) -> Slope {
    let index = slope_index(from) + f64::from(rows) * DRAG_INDEX_PER_ROW;
    shape.clamp_slope(slope_from_index(index))
}

/// A held left press on the slope menu's current row, its nearest row or its tab at rest, on a
/// step or between two rows (#21, #81): dead until the pointer has travelled
/// [`DRAG_DEAD_ZONE_PX`] up or down from the press, then live for good, each position read from
/// the edge of the dead zone it left by (not added up move by move), so it starts at no travel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowDrag {
    /// The opening of the menu it was pressed in.
    pub serial: u64,
    press_y: f32,
    /// The pointer's last y (the dragged tab follows it).
    y: f32,
    /// Once live, the travel up from the press of the dead zone's edge it crossed (± 4 px).
    edge: Option<f32>,
}

impl RowDrag {
    /// A press at window y `press_y` on the current row of the menu opening `serial`.
    #[must_use]
    pub fn new(serial: u64, press_y: f32) -> Self {
        Self {
            serial,
            press_y,
            y: press_y,
            edge: None,
        }
    }

    /// The pointer's last y once the drag is live (the dragged tab's centre), `None` before.
    #[must_use]
    pub fn tab_y(self) -> Option<f32> {
        self.edge.map(|_| self.y)
    }

    /// The pointer at window y `y`, the menu's rows `pitch` px apart: the row pitches travelled
    /// up from the crossed edge once the drag is live, `None` while it is not.
    pub fn moved(&mut self, y: f32, pitch: f32) -> Option<f32> {
        self.y = y;
        let up = self.press_y - y;
        let edge = match self.edge {
            Some(edge) => edge,
            None if up.abs() < DRAG_DEAD_ZONE_PX => return None,
            None => *self.edge.insert(DRAG_DEAD_ZONE_PX.copysign(up)),
        };
        Some((up - edge) / pitch)
    }

    /// Whether it has left the dead zone (its release keeps the value and the menu open).
    #[must_use]
    pub fn live(self) -> bool {
        self.edge.is_some()
    }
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
/// (the block and well are `menus`'), `dragged` the y of the pointer of a live drag in the menu
/// (`None`: no live drag): its rows, each with its own text, and its tab (`--b-line`) — drawn
/// last, over the block's edge. At rest the tab ([`rest_tab`]) on the current row or between
/// two rows, its grips `--b-on`; dragged ([`drag_tab`]) on the pointer's y, the slope it sets
/// in their place ([`drag_text`]), and no row marked, neither current nor under the pointer.
pub fn draw(
    f: &mut Frame,
    o: Point,
    m: &Model,
    lit: Option<usize>,
    ink: Ink,
    dragged: Option<f32>,
) {
    let (b, p) = (m.frame(), theme::palette());
    let band = super::shape::accent(m);
    let lit = lit.filter(|_| dragged.is_none());
    for (i, row) in m.rows.iter().enumerate() {
        let Item::Slope(slope) = row.item else {
            continue;
        };
        let r = row_rect(b, o, i);
        let marked = (row.current && dragged.is_none()) || lit == Some(i);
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
    }
    let on = ink.of(p.display_bg_mid);
    if let Some(y) = dragged {
        let t = drag_tab(o.x + b.outline_box().dx.0, y);
        let path = Path::rounded_rectangle(t.position(), t.size(), TAB_RADIUS.into());
        f.fill(&path, ink.of(band));
        f.fill_text(Text {
            content: drag_text(m.slope),
            position: t.center(),
            max_width: t.width - 2.0 * TAB_PAD,
            color: on,
            size: Pixels(theme::HINT_TEXT_PX),
            font: theme::FONT_VALUE,
            align_x: Alignment::Center,
            align_y: Vertical::Center,
            ..Text::default()
        });
    } else if let Some(t) = rest_tab(m, o) {
        let path = Path::rounded_rectangle(t.position(), t.size(), TAB_RADIUS.into());
        f.fill(&path, ink.of(band));
        for g in grips(t) {
            let path = Path::rounded_rectangle(g.position(), g.size(), GRIP_RADIUS.into());
            f.fill(&path, on);
        }
    }
}
