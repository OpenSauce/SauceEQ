//! The value tooltip: one fixed 92 × 34 block, radius
//! 9, in `--c-tip`, no edge, a small title over a larger value, drawn as
//! one group at the opacity its caller gives, placed above or below its target and kept inside the
//! window by the window margin ([`place`]). When it shows, swaps and goes is the knob's;
//! this module adds no caller and sets no time.
//!
//! Colours: `theme::TOOLTIP_BG_BOTTOM` (`--c-tip`), `TOOLTIP_TITLE` (`--c-tip-text-2`),
//! `TOOLTIP_TEXT` (`--c-tip-text`), both palettes; the shadow stays at α 0.

use iced::advanced::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::text::{self, Renderer as _};
use iced::advanced::widget::Tree;
use iced::advanced::{Widget, mouse, renderer};
use iced::alignment::Vertical;
use iced::{
    Border, Color, Element, Font, Length, Pixels, Point, Rectangle, Renderer, Shadow, Size, Theme,
    Vector,
};

use crate::overlay::constants::WINDOW_MARGIN_PLACEHOLDER;
use crate::overlay::{Anchor, OverlayEntry, OverlayId, OverlayKind, Policy, Side};
use crate::theme::{self, Palette};

/// The block's width (`--sz-tip-w`): the same for every knob, value and band count; a title or
/// value wider than it allows grows the block ([`Tooltip::size`]).
pub const WIDTH: f32 = 92.0;
/// The room kept each side of the widest line when the block grows past [`WIDTH`], px: half the
/// 17 px the widest knob text leaves.
pub const INSET_X: f32 = 8.5;
/// The block's height (`--sz-tip-h`).
pub const HEIGHT: f32 = 34.0;
/// The block (92 × 34).
pub const SIZE: Size = Size::new(WIDTH, HEIGHT);
/// Corner radius (`--r-tip`).
pub const RADIUS: f32 = 9.0;
/// The title's size (line 0), logical px: `--fs-tip-title` 10.
pub const TITLE_SIZE: f32 = 10.0;
/// The value's size: `--fs-tip-value` 13.
pub const VALUE_SIZE: f32 = 13.0;
/// The title's line box top below the block's top (`--sz-tip-pad`: from y 5).
pub const TITLE_TOP: f32 = 5.0;
/// The title's line box height (10 high, the title's size).
pub const TITLE_LINE: f32 = TITLE_SIZE;
/// From the title's line box to the value's (`--sz-tip-gap`: 3 below).
pub const LINE_GAP: f32 = 3.0;
/// The value's line box top below the block's top (from y 18).
pub const VALUE_TOP: f32 = TITLE_TOP + TITLE_LINE + LINE_GAP;
/// The value's line box height (13 high, the value's size).
pub const VALUE_LINE: f32 = VALUE_SIZE;
/// The old two-line pitch, kept because the design's map names it ("the value tooltip's, not the
/// help hint's pitch"). The 92 × 34 block reads it nowhere: its lines stand at [`TITLE_TOP`] and
/// [`VALUE_TOP`].
pub const LINE_HEIGHT: f32 = 17.0;
/// The column both lines are centred on, from the block's left (x 46, the middle).
pub const CENTRE_X: f32 = WIDTH / 2.0;
/// The block's distance from its control (`--sz-tip-off`: bottom 8 px above the
/// control's top, or top 8 px under its bottom).
pub const OFFSET: f32 = 8.0;
/// Beside the open slope menu: the block's top above the current row's top (− 6).
pub const MENU_ROW_RISE: f32 = 6.0;
/// Beside the open slope menu, right side: the block's left past the menu's right (+ 8).
pub const MENU_RIGHT_GAP: f32 = 8.0;
/// Beside the open slope menu, left side: the block's right edge left of the menu's left
/// (− 19, clear of the tab in both its states).
pub const MENU_LEFT_GAP: f32 = 19.0;
/// Half a slope-menu row: while the tab is dragged to an in-between slope the block stays level
/// with the tab, top = the tab's centre − 10.5 − 6.
pub const TAB_ROW_HALF: f32 = 10.5;
/// Drop shadow: offset (1 px down); its colour is `theme::TOOLTIP_SHADOW` (α 0).
pub const SHADOW_OFFSET: Vector = Vector::new(0.0, 1.0);
/// Drop shadow: blur radius. See [`SHADOW_OFFSET`].
pub const SHADOW_BLUR: f32 = 3.0;
/// The title's face (line 0): Nunito 750 (`--fw-label`).
pub const TITLE_FONT: Font = theme::FONT_SEMIBOLD;
/// The value's face: Nunito 850 (`--fw-value`). Nunito's
/// default figures are tabular, so a value changing under a drag does not shift.
pub const VALUE_FONT: Font = theme::FONT_VALUE;

// The two line boxes at y 5 … 15 and 18 … 31 inside the 34 px block, centred on x 46.
const _: () = assert!(VALUE_TOP == 18.0 && VALUE_TOP + VALUE_LINE <= HEIGHT && CENTRE_X == 46.0);

/// A value tooltip: its title, its value (none on the gainless Gain) and the opacity
/// the whole block is drawn at (the caller gives it).
#[derive(Debug, Clone, PartialEq)]
pub struct Tooltip {
    /// The title.
    pub title: String,
    /// The value in the parameter's own format, as given; `None`: the title alone.
    pub value: Option<String>,
    /// The group's opacity, 0 … 1: one multiplier on the block and both texts.
    pub alpha: f32,
}

impl Tooltip {
    /// Two-line tooltip: `title` over `value`, opaque.
    #[must_use]
    pub fn new(title: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            value: Some(value.into()),
            alpha: 1.0,
        }
    }

    /// The title alone, no value text (the gainless Gain's drawn fallback, its value
    /// line empty).
    #[must_use]
    pub fn title_only(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            value: None,
            alpha: 1.0,
        }
    }

    /// The same tooltip drawn at the group opacity `alpha`, clamped to 0 … 1.
    #[must_use]
    pub fn with_alpha(mut self, alpha: f32) -> Self {
        self.alpha = alpha.clamp(0.0, 1.0);
        self
    }

    /// The block's size: [`HEIGHT`] high, [`WIDTH`] wide or, when a line with [`INSET_X`] each
    /// side is wider, that width in whole px — never clipping a line.
    #[must_use]
    pub fn size(&self) -> Size {
        let value = self.value.as_deref().map(|v| (1, v));
        let widest = std::iter::once((0, self.title.as_str()))
            .chain(value)
            .map(|(index, text)| {
                let (font, size) = line_type(index);
                crate::bar::draw::advance(text, font, size)
            })
            .fold(0.0, f32::max);
        Size::new(WIDTH.max((widest + 2.0 * INSET_X).ceil()), HEIGHT)
    }

    /// What the block draws with its top-left corner at `origin`, in palette `p`: the block,
    /// then the title, then the value. Nothing at α 0 ("Hidden:
    /// nothing drawn").
    #[must_use]
    pub fn parts(&self, origin: Point, p: &Palette) -> [Option<Part<'_>>; 3] {
        if self.alpha <= 0.0 {
            return [None, None, None];
        }
        let a = self.alpha;
        let size = self.size();
        let mid = size.width / 2.0;
        let block = Part::Block {
            bounds: Rectangle::new(origin, size),
            radius: RADIUS,
            color: group(p.tooltip_bg_bottom, a),
        };
        let line = |content, index, top: f32, height, color| {
            let (font, size) = line_type(index);
            Part::Text {
                content,
                at: Point::new(origin.x + mid, origin.y + top),
                font,
                size,
                line_height: height,
                color: group(color, a),
            }
        };
        let title = line(&self.title, 0, TITLE_TOP, TITLE_LINE, p.tooltip_title);
        let value = self
            .value
            .as_deref()
            .filter(|v| !v.is_empty())
            .map(|v| line(v, 1, VALUE_TOP, VALUE_LINE, p.tooltip_text));
        [Some(block), Some(title), value]
    }

    /// The view widget (always [`SIZE`]).
    #[must_use]
    pub fn view<'a, Message: 'a>(&self) -> Element<'a, Message> {
        Element::new(TooltipView { tip: self.clone() })
    }
}

/// One part of the drawn tooltip ([`Tooltip::parts`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Part<'a> {
    /// The block: a filled rounded rectangle, no edge.
    Block {
        /// Window rectangle.
        bounds: Rectangle,
        /// Corner radius.
        radius: f32,
        /// Fill, the group's α applied.
        color: Color,
    },
    /// A text line, centred on `at.x`, its line box from `at.y`.
    Text {
        /// The text as given.
        content: &'a str,
        /// Centre column and line box top, window px.
        at: Point,
        /// Face.
        font: Font,
        /// Size, px.
        size: f32,
        /// Line box height, px.
        line_height: f32,
        /// Colour, the group's α applied.
        color: Color,
    },
}

/// `colour` inside a group drawn at opacity `alpha`: the part's own α
/// times the group's one multiplier. The block is opaque and both texts lie inside it, so at the
/// rest frames (α 0 and 1, the only ones this part draws) this is the group's composite exactly;
/// a fade's middle frames are not drawn yet.
#[must_use]
pub fn group(colour: Color, alpha: f32) -> Color {
    Color {
        a: colour.a * alpha,
        ..colour
    }
}

/// What the tooltip belongs to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target {
    /// A control the block opens above (or, without room, below): a band knob's disc, the slope
    /// value's button, the output knob's disc, the Depth slider's well.
    Control(Rectangle),
    /// The open slope menu's current row: the block beside the menu, right or left.
    MenuRow {
        /// The current row (or the tab's level, [`Target::menu_tab`]).
        row: Rectangle,
        /// The open menu's rectangle (without its tab).
        menu: Rectangle,
        /// The menu hangs beside the hover box on the box's left: the block takes the menu's
        /// far side from the box, the left.
        box_left: bool,
    },
}

impl Target {
    /// The open slope menu while its tab is dragged to an in-between slope: no row is current,
    /// the block stays level with the tab, top = the tab's centre − 10.5 − 6.
    #[must_use]
    pub fn menu_tab(tab_centre_y: f32, menu: Rectangle, box_left: bool) -> Self {
        Self::MenuRow {
            row: Rectangle::new(
                Point::new(menu.x, tab_centre_y - TAB_ROW_HALF),
                Size::new(menu.width, 2.0 * TAB_ROW_HALF),
            ),
            menu,
            box_left,
        }
    }
}

/// The block's rectangle for `target` in `window`, kept ≥ 4 px inside every edge.
/// A control: above it, centred, its bottom 8 px over the control's top; below it
/// (top 8 px under the control's bottom) only when above its top would come within 4 px of the
/// window's top. The slope menu's row: top = row top − 6, right of the menu (left = 8 past the
/// menu's right), or left of it (right edge = menu left − 19) when the right side would pass
/// W − 4 or the menu hangs on the hover box's left.
#[must_use]
pub fn place(target: Target, window: Size) -> Rectangle {
    place_sized(target, window, SIZE)
}

/// [`place`] for a block of `size` (a grown block, [`Tooltip::size`]): a control's block stays
/// centred on it; beside the slope menu the fixed block's rule.
#[must_use]
pub fn place_sized(target: Target, window: Size, size: Size) -> Rectangle {
    let m = WINDOW_MARGIN_PLACEHOLDER;
    match target {
        // The stack places an [`entry`] by the same anchor, side and size.
        Target::Control(control) => {
            crate::overlay::place(anchor_for(control), size, window, Side::Above).rect
        }
        Target::MenuRow {
            row,
            menu,
            box_left,
        } => {
            let right = menu.x + menu.width + MENU_RIGHT_GAP;
            let x = if box_left || right + WIDTH > window.width - m {
                menu.x - MENU_LEFT_GAP - WIDTH
            } else {
                right
            };
            let y = row.y - MENU_ROW_RISE;
            let clamp = |v: f32, len: f32, total: f32| v.min(total - m - len).max(m);
            Rectangle::new(
                Point::new(
                    clamp(x, WIDTH, window.width),
                    clamp(y, HEIGHT, window.height),
                ),
                SIZE,
            )
        }
    }
}

/// The anchor rectangle for a tooltip on `control`: the control grown by [`OFFSET`] above and
/// below, so the block keeps 8 px from it on either side.
#[must_use]
pub fn anchor_for(control: Rectangle) -> Anchor {
    Anchor::Rect(Rectangle {
        x: control.x,
        y: control.y - OFFSET,
        width: control.width,
        height: control.height + 2.0 * OFFSET,
    })
}

/// A stack entry for a tooltip on `control`: [`place`]'s control rule (above, centred, below
/// without room), always on top, taking no presses.
/// The block is fixed, so `_size`, the old seed, is not read.
#[must_use]
pub fn entry(id: OverlayId, control: Rectangle, _size: Size) -> OverlayEntry {
    OverlayEntry {
        id,
        kind: OverlayKind::Tooltip,
        anchor: anchor_for(control),
        prefer: Side::Above,
        policy: Policy::TOOLTIP,
        size: SIZE,
    }
}

/// Line `index`'s face and size: the title's for line 0, the value's for every other line.
pub(crate) fn line_type(index: usize) -> (Font, f32) {
    if index == 0 {
        (TITLE_FONT, TITLE_SIZE)
    } else {
        (VALUE_FONT, VALUE_SIZE)
    }
}

struct TooltipView {
    tip: Tooltip,
}

impl<Message> Widget<Message, Theme, Renderer> for TooltipView {
    fn size(&self) -> Size<Length> {
        let size = self.tip.size();
        Size::new(Length::Fixed(size.width), Length::Fixed(HEIGHT))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = self.tip.size();
        layout::Node::new(limits.resolve(Length::Fixed(size.width), Length::Fixed(HEIGHT), size))
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let b = layout.bounds();
        for part in self
            .tip
            .parts(b.position(), theme::palette())
            .into_iter()
            .flatten()
        {
            match part {
                Part::Block {
                    bounds,
                    radius,
                    color,
                } => renderer.fill_quad(
                    renderer::Quad {
                        bounds,
                        border: Border {
                            radius: radius.into(),
                            ..Border::default()
                        },
                        // α 0: kept as drawn, nothing of it shows.
                        shadow: Shadow {
                            color: theme::palette().tooltip_shadow,
                            offset: SHADOW_OFFSET,
                            blur_radius: SHADOW_BLUR,
                        },
                        snap: false,
                    },
                    color,
                ),
                Part::Text {
                    content,
                    at,
                    font,
                    size,
                    line_height,
                    color,
                } => renderer.fill_text(
                    iced::advanced::Text {
                        content: content.to_owned(),
                        bounds: Size::new(b.width, line_height),
                        size: Pixels(size),
                        line_height: text::LineHeight::Absolute(Pixels(line_height)),
                        font,
                        align_x: text::Alignment::Center,
                        align_y: Vertical::Top,
                        shaping: text::Shaping::Advanced,
                        wrapping: text::Wrapping::None,
                    },
                    at,
                    color,
                    b,
                ),
            }
        }
    }
}
