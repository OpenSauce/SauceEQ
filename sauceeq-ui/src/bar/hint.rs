//! The help hint's place (with the box-value
//! case): pure functions of the hovered control's rectangle, the hint's size, the shown panel and
//! the window. [`place`] and [`place_beside_box`] have no caller yet — the hint itself
//! is not built yet. [`keep_inside`] is called today: it keeps the
//! drawers (`hoverpanel::layer::panel_rect`) and the `?` menu (`menus::help::place`) inside the
//! window, which sets their press areas too.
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

use iced::{Point, Rectangle, Size};

use crate::overlay::constants::WINDOW_MARGIN_PLACEHOLDER;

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
