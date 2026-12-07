//! The help hint (issue #33): after a rest on a control, a small block beside it says what the
//! control does.
//!
//! - **Its texts** are [`words::TABLE`], one per control, keyed by the words' id.
//! - **When it shows** is [`rest::Rest`]: [`rest::REST_MS`] at rest on one control; gone at once
//!   on a press or when the pointer leaves; one at a time.
//! - **Which control** the pointer is on, and whether it is dimmed, is the app's
//!   (`app::hints`), from the layouts the controls take their presses from.
//! - **Its size** is [`layout_hint`]: one line, or wrapped at the [`theme::HINT_TEXT_W`] column,
//!   as the words' table says.
//! - **Its place** is [`place`] or [`place_beside_box`]: pure functions of the hovered control's
//!   rectangle, the hint's size, the shown panel and the window. [`keep_inside`] also keeps the
//!   drawers (`hoverpanel::layer::panel_rect`) and the `?` menu (`menus::help::place`) inside the
//!   window, which sets their press areas too.
//! - **Its layer** is the app's (`app::hints`): it takes no press and no pointer look, watches
//!   the moves, presses, releases and leaves pass, and draws [`Shown`] with [`draw_block`].
//!
//! **The one rule** ([`place`]): 4 px off the control — below a control on the top edge or in the
//! plot, above one in a bottom corner (and above any control whose hint would pass H − 4 below
//! it) — aligned to the control's outer edge by window half (right-aligned in the right half,
//! left-aligned in the left half; a control centred on the middle column counts as the right
//! half), kept ≥ 4 px inside the window.
//!
//! **Against a shown panel** (one at a time): where the one rule's place would lie over it,
//! the first of these that lies over no shown panel and inside the window — (i) the same rows,
//! aligned to the control's other edge; (ii) the same rows, beside the panel on the window's
//! centre side; (iii) under the panel, aligned to its outer edge — then the window margin
//! ([`keep_inside`]).
//!
//! **A hovered value of the hover box** ([`place_beside_box`]): beside the box (left = its right
//! edge + 4, top = its top), flipped to its left (right edge = its left edge − 4) when the right
//! side would pass W − 29; against a shown panel the same (i) – (iii), (i) being that flip.

use iced::alignment::Vertical;
use iced::widget::canvas::{Frame, Path, Stroke, Text};
use iced::widget::text::{Alignment, LineHeight};
use iced::{Pixels, Point, Rectangle, Size};

use super::draw::{TEXT_FACE, TEXT_PX, advance};
use super::layout::TEXT_ROWS;
use super::message::{BADGE, text_of, text_width};
use crate::graph::draw::scales::{TextStyle, drawn_text_top};
use crate::overlay::constants::WINDOW_MARGIN_PLACEHOLDER;
use crate::theme;

pub mod rest;
pub mod words;

/// The hint's distance from its control ("4 px off the hovered control"), and from a
/// panel it steps beside or under.
pub const GAP_PX: f32 = 4.0;

/// The box value's hint flips to the box's left when its right edge would pass the window's
/// right edge less this ("when its right edge would pass W − 29").
pub const BOX_FLIP_FROM_RIGHT_PX: f32 = 29.0;

const _: () = assert!(GAP_PX == 4.0 && BOX_FLIP_FROM_RIGHT_PX == 29.0);
// The window margin: the one every floating element keeps (the tooltip's too).
const _: () = assert!(WINDOW_MARGIN_PLACEHOLDER == 4.0);

/// The window's whole-px size (as every layout rounds it).
fn whole(window: Size) -> Size {
    Size::new(window.width.round(), window.height.round())
}

/// `r` moved along each axis it overflows until it keeps ≥ 4 px from every window edge
/// (from the top-left when it is larger than the room). Called by [`place`] and
/// [`place_beside_box`], and today by `hoverpanel::layer::panel_rect` (the drawers) and
/// `menus::help::place` (the `?` menu), so it sets those press areas as well as where they draw.
#[must_use]
pub fn keep_inside(r: Rectangle, window: Size) -> Rectangle {
    let (w, m) = (whole(window), WINDOW_MARGIN_PLACEHOLDER);
    let clamp = |v: f32, len: f32, total: f32| v.min(total - m - len).max(m);
    Rectangle::new(
        Point::new(clamp(r.x, r.width, w.width), clamp(r.y, r.height, w.height)),
        r.size(),
    )
}

/// Whether `r` keeps ≥ 4 px from every edge of `window`.
fn inside(r: Rectangle, window: Size) -> bool {
    let (w, m) = (whole(window), WINDOW_MARGIN_PLACEHOLDER);
    r.x >= m && r.y >= m && r.x + r.width <= w.width - m && r.y + r.height <= w.height - m
}

/// Whether `a` and `b` share a pixel (edges touching do not).
fn overlap(a: Rectangle, b: Rectangle) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

/// Whether `r` lies in the window's right half: its centre on or right of the middle column.
fn right_half(r: Rectangle, window: Size) -> bool {
    r.center_x() >= whole(window).width / 2.0
}

/// A rectangle of `size` with its left edge on `x` and its top on `y`.
fn at(x: f32, y: f32, size: Size) -> Rectangle {
    Rectangle::new(Point::new(x, y), size)
}

/// The places against a shown `panel` ((ii) and (iii)) for a hint of `size` on the rows
/// from `y`, the control or box `of` deciding the window half.
fn beside_and_under(
    of: Rectangle,
    y: f32,
    size: Size,
    panel: Rectangle,
    window: Size,
) -> [Rectangle; 2] {
    let right = right_half(of, window);
    let beside = if right {
        panel.x - GAP_PX - size.width
    } else {
        panel.x + panel.width + GAP_PX
    };
    let under_x = if right_half(panel, window) {
        panel.x + panel.width - size.width
    } else {
        panel.x
    };
    [
        at(beside, y, size),
        at(under_x, panel.y + panel.height + GAP_PX, size),
    ]
}

/// The first of `places` that lies over no shown panel and inside the window, else the last one;
/// then the window margin.
fn first_clear(places: &[Rectangle], panel: Option<Rectangle>, window: Size) -> Rectangle {
    let clear = |r: &&Rectangle| inside(**r, window) && panel.is_none_or(|p| !overlap(**r, p));
    let chosen = places.iter().find(clear).or(places.last());
    keep_inside(chosen.copied().unwrap_or_default(), window)
}

/// The help hint's rectangle for a hovered control (the module text states the rule):
/// `control` its rectangle, `size` the hint's, `shown_panel` the open drawer's rectangle if one is
/// shown, all in a `window` window.
#[must_use]
pub fn place(
    control: Rectangle,
    size: Size,
    shown_panel: Option<Rectangle>,
    window: Size,
) -> Rectangle {
    let w = whole(window);
    let below = control.y + control.height + GAP_PX;
    let y = if below + size.height > w.height - GAP_PX {
        control.y - GAP_PX - size.height
    } else {
        below
    };
    let (left, right) = (control.x, control.x + control.width - size.width);
    let (own, other) = if right_half(control, window) {
        (right, left)
    } else {
        (left, right)
    };
    let one_rule = keep_inside(at(own, y, size), window);
    let Some(panel) = shown_panel.filter(|p| overlap(one_rule, *p)) else {
        return one_rule;
    };
    let [beside, under] = beside_and_under(control, y, size, panel, window);
    first_clear(&[at(other, y, size), beside, under], Some(panel), window)
}

/// The help hint's rectangle for a hovered value of the hover box (the last case):
/// `hover_box` the whole box's rectangle, not the value's; the rest as [`place`].
#[must_use]
pub fn place_beside_box(
    hover_box: Rectangle,
    size: Size,
    shown_panel: Option<Rectangle>,
    window: Size,
) -> Rectangle {
    let w = whole(window);
    let y = hover_box.y;
    let right_side = hover_box.x + hover_box.width + GAP_PX;
    let left_side = hover_box.x - GAP_PX - size.width;
    let flipped = right_side + size.width > w.width - BOX_FLIP_FROM_RIGHT_PX;
    let (own, other) = if flipped {
        (left_side, right_side)
    } else {
        (right_side, left_side)
    };
    let one_rule = at(own, y, size);
    let Some(panel) = shown_panel.filter(|p| overlap(one_rule, *p)) else {
        return keep_inside(one_rule, window);
    };
    let [beside, under] = beside_and_under(hover_box, y, size, panel, window);
    first_clear(&[at(other, y, size), beside, under], Some(panel), window)
}

/// The hint's text width as drawn, px: its advance in the bar's type (`--fs-bar` / `--fw-bar`).
#[must_use]
pub fn measure(text: &str) -> f32 {
    advance(text, TEXT_FACE, TEXT_PX)
}

/// `text` broken into lines no wider than `column` by `measure`: greedy, a break allowed after a
/// space (dropped at the line's end) but not after a digit (a value keeps its unit), or after a
/// `-` between two letters; a part wider than the column alone stays whole on its line.
#[must_use]
pub fn wrap(text: &str, column: f32, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let letter = |j: usize| chars.get(j).is_some_and(|c| c.is_alphabetic());
    let digit = |j: usize| chars.get(j).is_some_and(char::is_ascii_digit);
    let mut parts: Vec<String> = Vec::new();
    let mut part = String::new();
    for (i, &c) in chars.iter().enumerate() {
        part.push(c);
        let hyphen = c == '-' && i > 0 && letter(i - 1) && letter(i + 1);
        let space = c == ' ' && !(i > 0 && digit(i - 1));
        if space || hyphen {
            parts.push(std::mem::take(&mut part));
        }
    }
    if !part.is_empty() {
        parts.push(part);
    }
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for part in parts {
        let joined = format!("{line}{part}");
        if line.is_empty() || measure(joined.trim_end()) <= column {
            line = joined;
        } else {
            lines.push(line.trim_end().to_owned());
            line = part;
        }
    }
    if !line.trim_end().is_empty() {
        lines.push(line.trim_end().to_owned());
    }
    lines
}

/// The lines and size of `hint` in its form, which the words' table gives ([`words::form`]):
/// one line as wide as its text in whole px (`message::text_width`) + the text's inset + the right inset
/// (+ 41), 25 high; else wrapped at the [`theme::HINT_TEXT_W`] column, 152 wide,
/// + [`theme::HINT_LINE`] high for each further line.
#[must_use]
pub fn layout_hint(hint: words::Hint) -> (Size, Vec<String>) {
    let text = words::text(hint);
    let insets = theme::HINT_TEXT_IN + theme::HINT_PAD_X;
    let one_line = theme::MSG_HEIGHT;
    if words::form(hint) == words::Form::One {
        return (
            Size::new(text_width(text) + insets, one_line),
            vec![text.to_owned()],
        );
    }
    let lines = wrap(text, theme::HINT_TEXT_W, measure);
    let more = lines.len().saturating_sub(1) as f32;
    let size = Size::new(
        theme::HINT_TEXT_W + insets,
        one_line + more * theme::HINT_LINE,
    );
    (size, lines)
}

/// The hint shown: its rectangle and its lines.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    /// Its block, window px.
    pub rect: Rectangle,
    /// Its text's lines, top first.
    pub lines: Vec<String>,
}

/// The hint's block: the menus' fill and edge inside the outline, the badge
/// with its "?", each line from x 31, one line pitch apart.
pub fn draw_block(frame: &mut Frame, shown: &Shown) {
    let (p, rect) = (theme::palette(), shown.rect);
    let block = Path::rounded_rectangle(rect.position(), rect.size(), theme::HINT_RADIUS.into());
    frame.fill(&block, p.menu_bg);
    let (w, half) = (theme::MENU_EDGE_W, theme::MENU_EDGE_W / 2.0);
    let edge = Path::rounded_rectangle(
        Point::new(rect.x + half, rect.y + half),
        Size::new(rect.width - w, rect.height - w),
        (theme::HINT_RADIUS - half).into(),
    );
    frame.stroke(
        &edge,
        Stroke::default().with_color(p.menu_border).with_width(w),
    );
    let badge_at = Point::new(rect.x + BADGE.x, rect.y + BADGE.y);
    let badge = Path::rounded_rectangle(badge_at, BADGE.size(), theme::HINT_BADGE_RADIUS.into());
    frame.fill(&badge, p.brand);
    frame.fill_text(mark_of(rect));
    for (i, line) in shown.lines.iter().enumerate() {
        let dy = i as f32 * theme::HINT_LINE;
        let line_rect = Rectangle::new(Point::new(rect.x, rect.y + dy), rect.size());
        frame.fill_text(text_of(line_rect, line));
    }
}

/// The badge's "?": the marks' face at `--fs-bar` in `--c-brand-on`, centred on the badge, its
/// baseline at [`theme::HINT_MARK_BASELINE`] (the text's rule, `message::text_of`).
fn mark_of(rect: Rectangle) -> Text {
    const MARK: &str = "?";
    let ink = theme::palette().brand_on;
    let centre = rect.x + BADGE.x + BADGE.width / 2.0;
    let style = TextStyle {
        rows: TEXT_ROWS,
        size: TEXT_PX,
        font: theme::FONT_MARK,
        colour: ink,
        align_x: Alignment::Center,
    };
    let cap_top = rect.y + theme::HINT_MARK_BASELINE - TEXT_ROWS;
    let top = drawn_text_top(style, MARK, cap_top);
    Text {
        content: MARK.to_owned(),
        position: Point::new(centre, top + TEXT_ROWS / 2.0),
        color: ink,
        size: Pixels(TEXT_PX),
        line_height: LineHeight::Absolute(Pixels(TEXT_ROWS)),
        font: theme::FONT_MARK,
        align_x: Alignment::Center,
        align_y: Vertical::Center,
        ..Text::default()
    }
}
