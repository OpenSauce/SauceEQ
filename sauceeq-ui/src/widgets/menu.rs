//! OS-style light menu with check marks, separators and submenus
//! that open on hover to the right (flipping left at the window edge through
//! [`place`]).
//!
//! **Box model** (read
//! pixel by pixel from Win32 menus, identical in all six measured menus): a
//! 1 px border on all four sides with square corners and no shadow, 2 px padding, 17 px items
//! from outer.top + 3 whose rect runs from outer + 3 to outer.right − 3, 9 px separators with a
//! 1 px line on their 5th row from outer + 4 to outer.right − 4, text ink from outer + 20 with an
//! 8 px cap height and its baseline at item.top + 12, a 6 × 6 check at outer + 6 / item.top + 6, a
//! 5 × 9 solid ▸ ending 5 px inside the right border, the highlighted row filling its whole item
//! rect. Width = 20 + widest label + 23; height = 6 + 17 · items + 9 · separators. Every offset
//! is from the outer rect (border included). The menu metrics are in UI units and ignore SauceEQ's
//! own scaling.
//!
//! Colours are SauceEQ's tokens (`menu_bg` / `menu_text` / `menu_highlight` /
//! `menu_highlight_text` / `menu_border`); the measured theme levels are kept
//! as roles only. The highlighted row is a saturated fill with its label, check mark and ▸ in the
//! light `menu_highlight_text`, inverted on the saturated highlight.
//! Separators and disabled rows are never highlighted.

use std::rc::Rc;

use iced::advanced::Renderer as _;
use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::text::{self, Paragraph as _};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse, overlay, renderer};
use iced::alignment::Vertical;
use iced::widget::canvas::{Frame, Text};
use iced::{
    Color, Element, Event, Font, Length, Pixels, Point, Rectangle, Renderer, Size, Theme, Vector,
};

use crate::chrome::geometry::snap_edge;
use crate::graph::draw::scales::{CAP_HEIGHT_EM, text_size};
use crate::overlay::{Anchor, Placement, Side, place};
use crate::regions::{ListForm, ListKind};
use crate::theme::{self, FONT, MENU_GREYED_ALPHA as GREYED_ALPHA};

/// Border width, all four sides, square corners.
// Measured.
pub const BORDER: f32 = 1.0;
/// The separator's 1 px line: its row below the item top (the 5th row).
// Measured.
pub const SEPARATOR_LINE_ROW: f32 = 4.0;
/// The separator line's inset from the outer left and right edges.
// Measured ("outer + 4 … outer.right − 4").
pub const SEPARATOR_INSET: f32 = 4.0;
/// Label ink's left edge from the outer left edge.
// Measured.
pub const TEXT_X: f32 = 20.0;
/// Label cap / digit height, rows: `--fs-menu` 13 px × Nunito's cap height;
/// its top stays [`CAP_TOP`] below the item's.
pub const CAP_HEIGHT: f32 = 13.0 * CAP_HEIGHT_EM;
/// Label cap top below the item top (baseline at item.top + 12).
// Measured.
pub const CAP_TOP: f32 = 5.0;
/// Label size, px: `--fs-menu` 13, the size whose cap height is [`CAP_HEIGHT`].
pub const TEXT_SIZE: f32 = text_size(CAP_HEIGHT);
/// Label face: the theme's [`FONT`]. One constant the labels' drawing, the theme's measure
/// ([`label_width`]) and `Regions::PRODUCT` read; a menu
/// that opens over a layout measures in that layout's type ([`label_width_in`] with its
/// `Regions::text`).
pub const TEXT_FONT: Font = FONT;
/// Check glyph's left column from the outer left edge.
// Measured.
pub const CHECK_X: f32 = 6.0;
/// Check glyph's top row below the item top.
// Measured.
pub const CHECK_Y: f32 = 6.0;
/// The 6 × 6 check glyph, rows top → bottom, bit `c` = column `c` lit (aliased, solid).
// Measured (r0: 5 · r1: 0, 4, 5 · r2: 0, 1, 3, 4, 5 ·
// r3: 0–4 · r4: 1–3 · r5: 2).
pub const CHECK_GLYPH: [u8; 6] = [
    0b10_0000, 0b11_0001, 0b11_1011, 0b01_1111, 0b00_1110, 0b00_0100,
];
/// The ▸ glyph's first column, left of the outer right border column.
// Measured ("columns outer.right − 9 … − 5").
pub const ARROW_FROM_BORDER: f32 = 9.0;
/// The ▸ glyph's top row below the item top (tip at item.top + 8).
// Measured.
pub const ARROW_Y: f32 = 4.0;
/// The ▸ glyph's column heights, left → right, each centred on the tip row.
// Measured.
pub const ARROW_COLUMNS: [u8; 5] = [9, 7, 5, 3, 1];
/// A submenu's outer edge overlaps its parent's item rect by this much (its left border column on
/// the parent's outer right − 3, i.e. the item rect's last column).
// Measured (Scaling at x 1199 under Resize's 1111–1199 row).
pub const SUBMENU_OVERLAP_PX: f32 = 1.0;
/// Width of the check glyph's rows ([`CHECK_GLYPH`]), px.
pub const CHECK_SIZE: u8 = 6;
/// Thickness of the separator line and of the glyphs' pixel columns, px (aliased, solid).
pub const LINE_PX: f32 = 1.0;

const _: () = assert!(SEPARATOR_LINE_ROW == 4.0);
const _: () = assert!(TEXT_X == 20.0 && CHECK_X == 6.0 && CHECK_Y == 6.0);

/// Identifies an action row; the owner decides what it means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MenuActionId(pub u32);

/// One menu row.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuItem {
    /// A selectable row.
    Action {
        /// Text.
        label: String,
        /// Shows a check mark.
        checked: bool,
        /// Disabled rows are dimmed and not selectable.
        enabled: bool,
        /// Reported when chosen.
        id: MenuActionId,
    },
    /// A row that opens a submenu (chevron at the right).
    Submenu {
        /// Text.
        label: String,
        /// Submenu rows.
        items: Vec<MenuItem>,
    },
    /// A horizontal rule.
    Separator,
}

impl MenuItem {
    /// An enabled, unchecked action.
    #[must_use]
    pub fn action(label: impl Into<String>, id: MenuActionId) -> Self {
        Self::Action {
            label: label.into(),
            checked: false,
            enabled: true,
            id,
        }
    }

    /// The row's label, if it has one.
    #[must_use]
    pub fn label(&self) -> Option<&str> {
        match self {
            Self::Action { label, .. } | Self::Submenu { label, .. } => Some(label),
            Self::Separator => None,
        }
    }

    /// Whether the row opens a submenu: a submenu row with rows.
    #[must_use]
    pub fn opens_submenu(&self) -> bool {
        matches!(self, Self::Submenu { items, .. } if !items.is_empty())
    }

    /// The row's height in `form`: a separator's or a row's.
    fn height_in(&self, form: ListForm) -> f32 {
        match self {
            Self::Separator => form.separator,
            _ => form.row,
        }
    }

    /// Whether the row can be highlighted: an enabled action or a submenu with rows, never a
    /// separator or a disabled row (a submenu with no rows is a disabled one:
    /// "Slope ▸" of a shape without slope).
    pub(crate) fn selectable(&self) -> bool {
        match self {
            Self::Separator | Self::Action { enabled: false, .. } => false,
            Self::Submenu { items, .. } => !items.is_empty(),
            Self::Action { .. } => true,
        }
    }
}

/// A menu: rows top to bottom.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Menu {
    /// Rows.
    pub items: Vec<MenuItem>,
}

/// Height of a menu with `items` in `form` (a layout's, `Regions::lists`): its pad above and
/// below, each row's and each separator's height.
#[must_use]
pub fn menu_height_on(form: ListForm, items: &[MenuItem]) -> f32 {
    2.0 * form.pad.inset() + items.iter().map(|i| i.height_in(form)).sum::<f32>()
}

/// Item rects (window coordinates) of a menu with outer rect `outer`, top to bottom, in `form`
/// (a layout's, `Regions::lists`): from the pad's inset on the left, right and top, each its row's
/// or separator's height.
pub fn item_rects_on(
    form: ListForm,
    outer: Rectangle,
    items: &[MenuItem],
) -> impl Iterator<Item = Rectangle> + '_ {
    let inset = form.pad.inset();
    let mut y = outer.y + inset;
    let width = (outer.width - 2.0 * inset).max(0.0);
    items.iter().map(move |item| {
        let height = item.height_in(form);
        let r = Rectangle::new(Point::new(outer.x + inset, y), Size::new(width, height));
        y += height;
        r
    })
}

/// Item rectangles (menu-local) and the menu size of a `kind` list in `form` (a layout's,
/// `Regions::lists`), given a label width function: `FromText` (the reference) the width is
/// `text_x` + the widest label + `right_pad` ([`TEXT_X`], [`RIGHT_PAD`]), rounded up to a whole
/// pixel (the ▸ adds none); `Token` (the product) the kind's token width; the height
/// [`menu_height_on`].
#[must_use]
pub fn layout_rows_on(
    form: ListForm,
    kind: ListKind,
    items: &[MenuItem],
    text_width: impl Fn(&str) -> f32,
) -> (Vec<Rectangle>, Size) {
    let widest = items
        .iter()
        .filter_map(MenuItem::label)
        .map(&text_width)
        .fold(0.0_f32, f32::max);
    let width = form.width.of(kind, widest);
    let size = Size::new(width, menu_height_on(form, items));
    let rows = item_rects_on(form, Rectangle::with_size(size), items).collect();
    (rows, size)
}

/// Where the submenu of item rect `row` (window coordinates) goes in `form` (a layout's,
/// `Regions::lists`): its outer left `submenu_gap` px right of `row`'s right edge and its outer
/// top the pad's inset above `row`, so its first item is level with `row`; flipped to the mirror
/// position left of the parent when the window has no room on the right (SauceEQ's own
/// rule; OS popups leave the window). [`TODAY`]'s: its outer left on the parent's
/// outer right − 3, its outer top 3 above `row`.
#[must_use]
pub fn submenu_placement_on(
    form: ListForm,
    row: Rectangle,
    submenu: Size,
    window: Size,
) -> Placement {
    // Today's: the parent's outer right border column is row.right + 2; the submenu starts 3 left
    // of it (a gap of −1).
    let gap = form.submenu_gap;
    let anchor = Rectangle {
        x: row.x - gap,
        y: row.y - form.pad.inset(),
        width: (row.width + 2.0 * gap).max(0.0),
        height: row.height,
    };
    place(Anchor::Rect(anchor), submenu, window, Side::Right)
}

/// Where a button-anchored menu of `size` goes in `window`: its outer top-left on the
/// anchor's open-state outer rect `outline` at (left, bottom + 1 row); above the anchor
/// when it does not fit below and does above; shifted up into the window when it fits on neither
/// side; shifted left when it would leave the window on the right.
#[must_use]
pub fn anchored_below(outline: Rectangle, size: Size, window: Size) -> Rectangle {
    let below = outline.y + outline.height;
    let above = outline.y - size.height;
    let y = if below + size.height <= window.height {
        below
    } else if above >= 0.0 {
        above
    } else {
        (window.height - size.height).max(0.0)
    };
    let x = outline.x.min(window.width - size.width).max(0.0);
    Rectangle::new(Point::new(x, y), size)
}

/// Where a pointer-anchored menu of `size` goes in `window` (SauceEQ's
/// own in-window rule; OS popups leave the window): its outer top-left at the pointer's
/// pixel `at` + `offset`; on each axis mirrored to the other side of the pointer (its far edge
/// `offset` before it) when it would leave the window, and pushed inside the window when it fits
/// on neither side. With a positive offset on both axes the box never covers the pointer's pixel
/// unless it fits on neither side.
#[must_use]
pub fn at_point(at: Point, offset: Vector, size: Size, window: Size) -> Rectangle {
    let axis = |p: f32, d: f32, len: f32, room: f32| {
        let (after, before) = (p + d, p - d - len);
        if after + len <= room {
            after
        } else if before >= 0.0 {
            before
        } else {
            (room - len).max(0.0)
        }
    };
    let (x, y) = (at.x.floor(), at.y.floor());
    let x = axis(x, offset.x, size.width, window.width);
    let y = axis(y, offset.y, size.height, window.height);
    Rectangle::new(Point::new(x, y), size)
}

/// A label's width in the theme's type ([`TEXT_FONT`], [`TEXT_SIZE`]), as [`MenuView`] measures
/// it (and `words_tests.rs`, the product's words): [`label_width_in`] in the menus' own face and
/// size. A menu over a layout measures in the layout's type instead (`menus::context::Laid::
/// measured`).
#[must_use]
pub fn label_width(label: &str) -> f32 {
    label_width_in(label, TEXT_FONT, TEXT_SIZE)
}

/// A label's width in `face` at `px`: the advance width of its paragraph (`min_width`), shaped
/// as a menu label is.
#[must_use]
pub fn label_width_in(label: &str, face: Font, px: f32) -> f32 {
    <Renderer as text::Renderer>::Paragraph::with_text(label_text(label, face, px)).min_width()
}

/// A disabled row's ink: `MENU_TEXT_DISABLED` at [`GREYED_ALPHA`].
fn greyed() -> Color {
    Color {
        a: GREYED_ALPHA,
        ..theme::palette().menu_text_disabled
    }
}

/// Whether row `i` of `items` is drawn highlighted with `hovered` lit: only a selectable row.
fn is_lit(items: &[MenuItem], i: usize, hovered: Option<usize>) -> bool {
    hovered == Some(i) && items.get(i).is_some_and(MenuItem::selectable)
}

/// Draws a light menu with outer rect `outer` into `frame` (frame coordinates), its rows where
/// `form` (the layout's, `Regions::lists`) puts them ([`item_rects_on`]): border, face, the
/// highlighted item, separators, check marks, ▸ glyphs and labels (module docs). No product list
/// draws with it (the range list is in `widgets::list`'s form);
/// the reference layout's lists still do (`menus::context`, `menus::range`: positions for
/// replaying traces).
pub fn draw_box_on(
    frame: &mut Frame,
    form: ListForm,
    outer: Rectangle,
    items: &[MenuItem],
    hovered: Option<usize>,
) {
    let outer = Rectangle::new(
        Point::new(snap_edge(outer.x), snap_edge(outer.y)),
        outer.size(),
    );
    frame.fill_rectangle(outer.position(), outer.size(), theme::palette().menu_border);
    let face = outer.shrink(BORDER);
    frame.fill_rectangle(face.position(), face.size(), theme::palette().menu_bg);
    let pixel = |frame: &mut Frame, x: f32, y: f32, h: f32, colour: Color| {
        frame.fill_rectangle(Point::new(x, y), Size::new(LINE_PX, h), colour);
    };
    let rows = items.iter().zip(item_rects_on(form, outer, items));
    for (i, (item, r)) in rows.enumerate() {
        let lit = is_lit(items, i, hovered);
        if lit {
            frame.fill_rectangle(r.position(), r.size(), theme::palette().menu_highlight);
        }
        let ink = if lit {
            theme::palette().menu_highlight_text
        } else {
            theme::palette().menu_text
        };
        let (label, enabled) = match item {
            MenuItem::Separator => {
                let x0 = outer.x + SEPARATOR_INSET;
                let w = outer.width - 2.0 * SEPARATOR_INSET;
                let line = Point::new(x0, r.y + SEPARATOR_LINE_ROW);
                frame.fill_rectangle(line, Size::new(w, LINE_PX), theme::palette().menu_border);
                continue;
            }
            MenuItem::Action {
                label,
                checked,
                enabled,
                ..
            } => {
                if *checked {
                    for (row, bits) in CHECK_GLYPH.iter().enumerate() {
                        let y = r.y + CHECK_Y + row as f32;
                        for col in (0..CHECK_SIZE).filter(|c| bits & (1 << c) != 0) {
                            pixel(frame, outer.x + CHECK_X + f32::from(col), y, LINE_PX, ink);
                        }
                    }
                }
                (label, *enabled)
            }
            // A submenu with no rows is disabled: its ▸ greyed like its label.
            MenuItem::Submenu { label, items } => {
                let enabled = !items.is_empty();
                let arrow = if enabled { ink } else { greyed() };
                let x0 = outer.x + outer.width - BORDER - ARROW_FROM_BORDER;
                let tip = ARROW_COLUMNS[0];
                for (col, &h) in ARROW_COLUMNS.iter().enumerate() {
                    let top = r.y + ARROW_Y + f32::from((tip - h) / 2);
                    pixel(frame, x0 + col as f32, top, f32::from(h), arrow);
                }
                (label, enabled)
            }
        };
        let colour = if enabled { ink } else { greyed() };
        frame.fill_text(Text {
            content: label.clone(),
            position: Point::new(outer.x + TEXT_X, r.y + CAP_TOP + CAP_HEIGHT / 2.0),
            color: colour,
            size: Pixels(TEXT_SIZE),
            line_height: text::LineHeight::Absolute(Pixels(CAP_HEIGHT)),
            font: TEXT_FONT,
            align_x: text::Alignment::Left,
            align_y: Vertical::Center,
            ..Text::default()
        });
    }
}

/// The form [`MenuView`] lays out and draws in: the product's (one
/// drawing, `widgets::list`), its submenu at today's place (the window size lists keep it until
/// part e; part c moves the right-click layer's submenus).
const VIEW_FORM: ListForm = ListForm {
    submenu_gap: -SUBMENU_OVERLAP_PX,
    ..super::list::FORM
};

/// Iced widget for a [`Menu`]: the window size list's form (part e gives it that list's rows) — a
/// [`ListKind::Size`] list whose submenus are [`ListKind::Scaling`] lists, in [`VIEW_FORM`].
pub struct MenuView<'a, Message> {
    menu: Menu,
    on_select: Option<Rc<dyn Fn(MenuActionId) -> Message + 'a>>,
    /// Submenu widgets, one per row (`None` for non-submenu rows).
    submenus: Vec<Option<MenuView<'a, Message>>>,
    initial_open: Option<usize>,
    /// Which list it is, for its width.
    kind: ListKind,
}

impl<'a, Message: 'a> MenuView<'a, Message> {
    /// A view of `menu`.
    #[must_use]
    pub fn new(menu: &Menu) -> Self {
        Self::build(menu.clone(), None, ListKind::Size)
    }

    fn build(
        menu: Menu,
        on_select: Option<Rc<dyn Fn(MenuActionId) -> Message + 'a>>,
        kind: ListKind,
    ) -> Self {
        let submenus = menu
            .items
            .iter()
            .map(|item| match item {
                MenuItem::Submenu { items, .. } => Some(Self::build(
                    Menu {
                        items: items.clone(),
                    },
                    on_select.clone(),
                    ListKind::Scaling,
                )),
                _ => None,
            })
            .collect();
        Self {
            menu,
            on_select,
            submenus,
            initial_open: None,
            kind,
        }
    }

    /// Reports chosen actions.
    #[must_use]
    pub fn on_select(self, f: impl Fn(MenuActionId) -> Message + 'a) -> Self {
        let mut out = Self::build(self.menu, Some(Rc::new(f)), self.kind);
        out.initial_open = self.initial_open;
        out
    }

    /// Starts with the submenu of row `index` open and that row highlighted
    /// (as after hovering it). Scenes use this; it does not change later hover.
    #[must_use]
    pub fn open_submenu(mut self, index: usize) -> Self {
        self.initial_open = Some(index);
        self
    }

    fn rows(&self) -> (Vec<Rectangle>, Size) {
        layout_rows_on(VIEW_FORM, self.kind, &self.menu.items, label_width)
    }
}

/// A label in `face` at `px` as the paragraph a menu measures its width with (unbounded, one
/// line: the line height does not change the width).
fn label_text(content: &str, face: Font, px: f32) -> iced::advanced::Text<&str> {
    iced::advanced::Text {
        content,
        bounds: Size::INFINITE,
        size: Pixels(px),
        line_height: text::LineHeight::Absolute(Pixels(CAP_HEIGHT)),
        font: face,
        align_x: text::Alignment::Left,
        align_y: Vertical::Center,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::None,
    }
}

/// Hover state of a menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct State {
    /// Row under the pointer (or the row whose submenu is open).
    hovered: Option<usize>,
    /// Row whose submenu is open.
    open: Option<usize>,
}

impl<'a, Message: 'a> Widget<Message, Theme, Renderer> for MenuView<'a, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            hovered: self.initial_open,
            open: self.initial_open,
        })
    }

    fn children(&self) -> Vec<Tree> {
        self.submenus
            .iter()
            .map(|s| {
                s.as_ref().map_or_else(Tree::empty, |s| {
                    Tree::new(s as &dyn Widget<Message, Theme, Renderer>)
                })
            })
            .collect()
    }

    fn diff(&self, tree: &mut Tree) {
        if tree.children.len() != self.submenus.len() {
            tree.children = self.children();
            return;
        }
        for (child, sub) in tree.children.iter_mut().zip(&self.submenus) {
            if let Some(sub) = sub {
                child.diff(sub as &dyn Widget<Message, Theme, Renderer>);
            }
        }
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let (_, size) = self.rows();
        layout::Node::new(limits.resolve(Length::Shrink, Length::Shrink, size))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let (rows, _) = self.rows();
        let state = tree.state.downcast_mut::<State>();
        let row_at = |p: Point| {
            rows.iter()
                .position(|r| r.contains(Point::new(p.x - bounds.x, p.y - bounds.y)))
        };
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                // Off the menu (e.g. on the open submenu): keep the state.
                if let Some(p) = cursor.position_over(bounds) {
                    let (next_hover, next_open) = match row_at(p) {
                        Some(i) => {
                            let item = &self.menu.items[i];
                            let open = item.opens_submenu().then_some(i);
                            (item.selectable().then_some(i), open)
                        }
                        // The border and padding (as the range drop-down's): no row lit but
                        // the one whose submenu stays open.
                        None => (state.open, state.open),
                    };
                    if (next_hover, next_open) != (state.hovered, state.open) {
                        state.hovered = next_hover;
                        state.open = next_open;
                        shell.invalidate_layout();
                        shell.request_redraw();
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                // The border and padding take the press too.
                if let Some(p) = cursor.position_over(bounds) {
                    if let Some(i) = row_at(p)
                        && self.menu.items[i].opens_submenu()
                    {
                        state.open = Some(i);
                        state.hovered = Some(i);
                        shell.invalidate_layout();
                    }
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(i) = cursor.position_over(bounds).and_then(row_at)
                    && let MenuItem::Action {
                        enabled: true, id, ..
                    } = self.menu.items[i]
                {
                    if let Some(f) = &self.on_select {
                        shell.publish(f(id));
                    }
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Idle
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let state = tree.state.downcast_ref::<State>();
        let mut frame = Frame::new(renderer, bounds.size());
        let outer = Rectangle::with_size(bounds.size());
        let shown = super::list::ListState {
            lit: state.hovered,
            open: state.open,
            ..Default::default()
        };
        super::list::draw_list(&mut frame, VIEW_FORM, outer, &self.menu.items, shown);
        let at = Vector::new(snap_edge(bounds.x), snap_edge(bounds.y));
        renderer.with_translation(at, |renderer| {
            renderer.draw_geometry(frame.into_geometry());
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        _renderer: &Renderer,
        _viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let open = tree.state.downcast_ref::<State>().open?;
        let (rows, _) = self.rows();
        let bounds = layout.bounds() + translation;
        let row = rows.get(open)?;
        let row = Rectangle::new(Point::new(bounds.x + row.x, bounds.y + row.y), row.size());
        let menu = self.submenus.get_mut(open)?.as_mut()?;
        let tree = tree.children.get_mut(open)?;
        Some(overlay::Element::new(Box::new(Submenu { menu, tree, row })))
    }
}

impl<'a, Message: 'a> From<MenuView<'a, Message>> for Element<'a, Message> {
    fn from(menu: MenuView<'a, Message>) -> Self {
        Element::new(menu)
    }
}

/// A submenu, nested above its parent menu.
struct Submenu<'a, 'b, Message> {
    menu: &'b mut MenuView<'a, Message>,
    tree: &'b mut Tree,
    /// Parent row, window coordinates.
    row: Rectangle,
}

impl<'a, Message: 'a> overlay::Overlay<Message, Theme, Renderer> for Submenu<'a, '_, Message> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let node = self.menu.layout(
            self.tree,
            renderer,
            &layout::Limits::new(Size::ZERO, bounds),
        );
        let placement = submenu_placement_on(VIEW_FORM, self.row, node.size(), bounds);
        // Root spans the window, the layer Nested opens around this overlay.
        layout::Node::with_children(bounds, vec![node.move_to(placement.rect.position())])
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        if let Some(child) = layout.children().next() {
            let viewport = layout.bounds();
            self.menu.update(
                self.tree, event, child, cursor, renderer, clipboard, shell, &viewport,
            );
        }
    }

    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        if let Some(child) = layout.children().next() {
            let viewport = layout.bounds();
            self.menu
                .draw(self.tree, renderer, theme, style, child, cursor, &viewport);
        }
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        layout
            .children()
            .next()
            .map_or(mouse::Interaction::None, |child| {
                self.menu
                    .mouse_interaction(self.tree, child, cursor, &layout.bounds(), renderer)
            })
    }

    fn overlay<'c>(
        &'c mut self,
        layout: Layout<'c>,
        renderer: &Renderer,
    ) -> Option<overlay::Element<'c, Message, Theme, Renderer>> {
        let child = layout.children().next()?;
        let viewport = layout.bounds();
        self.menu
            .overlay(self.tree, child, renderer, &viewport, Vector::ZERO)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn rect(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
        Rectangle::new(Point::new(x, y), Size::new(w, h))
    }

    // Every light menu's height is 6 + 17 · items + 9 · separators
    // (range 74, band Bell 237, band Low Cut 177, Help 246, Resize 117, Scaling 142).
    // Outer x 1108–1202,
    // y 709–825; the five size rows at 712, 729, 746, 763, 780, separator
    // 797–805 (line 801), Scaling 806–822; item rects x 1111–1199; width 95 = 20 + the widest
    // size label's ink 52 + 23; the Scaling
    // submenu's outer top-left at (1199, 803). The highlight is the whole item rect.
    // SauceEQ's own in-window rule for submenus — mirrored to the left of the parent at the
    // right edge (its right border column on the parent's left border column + 3), pushed up
    // inside the window at the bottom.
    // The range menu's top-left (1096, 65) on the open button's
    // outline x 1096–1142, y 43–64. Above the anchor when only that fits, shifted up into a
    // window too short for either side, shifted left at the right edge.
    #[test]
    fn anchored_below_follows_the_anchor_rule_then_fits_the_window() {
        let size = Size::new(67.0, 74.0);
        let outline = rect(1096.0, 43.0, 47.0, 22.0);
        let window = Size::new(1187.0, 712.0);
        let at = anchored_below(outline, size, window);
        assert_eq!(at, rect(1096.0, 65.0, 67.0, 74.0));
        let low = rect(500.0, 250.0, 47.0, 22.0);
        let short = Size::new(1187.0, 300.0);
        assert_eq!(anchored_below(low, size, short).y, 176.0, "flipped above");
        let tiny = Size::new(1187.0, 100.0);
        assert_eq!(anchored_below(outline, size, tiny).y, 26.0, "shifted up");
        let right = rect(1150.0, 43.0, 47.0, 22.0);
        assert_eq!(
            anchored_below(right, size, window).x,
            1120.0,
            "shifted left"
        );
    }

    // A separator or a disabled row is never drawn lit,
    // whatever row `hovered` names; an enabled action and a submenu row are.
    #[test]
    fn disabled_rows_and_separators_are_never_lit() {
        let disabled = MenuItem::Action {
            label: "b".to_owned(),
            checked: true,
            enabled: false,
            id: MenuActionId(1),
        };
        let submenu = MenuItem::Submenu {
            label: "c".to_owned(),
            items: vec![MenuItem::action("d", MenuActionId(2))],
        };
        // A submenu with no rows is a disabled one.
        let empty = MenuItem::Submenu {
            label: "e".to_owned(),
            items: Vec::new(),
        };
        let items = [
            MenuItem::action("a", MenuActionId(0)),
            MenuItem::Separator,
            disabled,
            submenu,
            empty,
        ];
        let lit: Vec<bool> = (0..6).map(|i| is_lit(&items, i, Some(i))).collect();
        assert_eq!(lit, [true, false, false, true, false, false]);
        assert!(!is_lit(&items, 0, None));
        assert!(!is_lit(&items, 0, Some(3)));
        let opens: Vec<bool> = items.iter().map(MenuItem::opens_submenu).collect();
        assert_eq!(opens, [false, false, false, true, false]);
    }

    // SauceEQ's own rule: a 120 × 200 box at the pointer + (1, 1) in a
    // 1187 × 712 window; near the right edge it goes left of the pointer, near the bottom above
    // it, in each corner both; a window too small for either side pushes it inside. A fractional
    // pointer is its pixel.
    #[test]
    fn at_point_flips_at_the_edges_and_never_covers_the_pointer() {
        let (size, window, d) = (
            Size::new(120.0, 200.0),
            Size::new(1187.0, 712.0),
            Vector::new(1.0, 1.0),
        );
        let at = |x: f32, y: f32| at_point(Point::new(x, y), d, size, window);
        assert_eq!(
            at(400.5, 300.7),
            rect(401.0, 301.0, 120.0, 200.0),
            "below right"
        );
        assert_eq!(at(1100.0, 300.0), rect(979.0, 301.0, 120.0, 200.0), "left");
        assert_eq!(at(400.0, 650.0), rect(401.0, 449.0, 120.0, 200.0), "above");
        assert_eq!(
            at(1100.0, 650.0),
            rect(979.0, 449.0, 120.0, 200.0),
            "above left"
        );
        assert_eq!(at(0.0, 0.0), rect(1.0, 1.0, 120.0, 200.0), "top left");
        assert_eq!(
            at(1186.0, 711.0),
            rect(1065.0, 510.0, 120.0, 200.0),
            "bottom right"
        );
        let tiny = Size::new(150.0, 150.0);
        let pushed = at_point(Point::new(75.0, 75.0), d, size, tiny);
        assert_eq!(
            pushed,
            rect(30.0, 0.0, 120.0, 200.0),
            "fits on neither side"
        );
    }
}
