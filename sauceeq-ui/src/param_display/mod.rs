//! The EQ parameter display: the small box
//! shown next to the node of the band under the pointer — ⏻ · frequency · 🎧 · ✕, the
//! gain or Q, the shape icon with Q + "Ctrl" or slope + ⇕, and ⌄; with the piano display on, a
//! note row under the frequency.
//!
//! - [`layout`]: rows per shape, size by content, every item's cell (pure).
//! - [`placement`]: centred on the node, near edge 20 px away, clamp, side and flip (pure).
//! - [`state`]: when it shows and its fade (pure machine).
//! - [`draw`]: the canvas layer `SauceApp::view` stacks over the display, at its layout's place
//!   ([`stack_index`]: under the band panel on the reference, over it on the product).
//! - [`input`]: the box takes the pointer; ⏻, ✕ and 🎧, a value's drag,
//!   wheel and double-click, ⌄ and a right press open the band menu
//!   (pure). [`box_at`]: where it takes a press, for the menus' shields.
//! - [`geometry`]: the box as placed by its layout's interior — rectangle, press areas, empty
//!   point, laid items ([`PlacedBox`]). Every reader goes through it.
//! - [`edit`]: what a value's drag and wheel change, as host gestures (pure).
//!
//! Typing in the box is `crate::entry`'s; the slope menu is `crate::menus`'.

pub mod constants;
pub mod draw;
pub mod edit;
pub mod input;
pub mod layout;
pub mod picker;
pub mod placement;
pub mod rows3;
pub mod state;
pub mod sweep;

use std::time::{Duration, Instant};

use iced::widget::Canvas;
use iced::{Element, Length, Point, Rectangle, Size, Vector};
use sauceeq_dsp::band::{BandId, BandParams};

pub use draw::target_at;
pub use input::Event;
pub use layout::Field;
use layout::{Anchor, Cell, Item, Role};
use placement::Placement;
pub use state::Visibility;

use crate::app::{Message, SauceApp};
use crate::backend::DisplayRange;
use crate::graph::layout::FreqView;
use crate::menus::range::Passed;
use crate::menus::{BoxAnchor, FromBox};
use crate::model::EqState;
use crate::regions::{BoxInterior, BoxLayer, BoxSlopeMenu, Regions};

/// The hovered band: the one place this module reads [`EqState::hover`]. Whatever the
/// [`part`](crate::model::state::BandPart) — dot, area, own curve or near curve — the box shows.
#[must_use]
pub fn hovered_band(eq: &EqState) -> Option<BandId> {
    eq.hover.and_then(|h| h.band)
}

/// What the box layer draws: the band, its values, the fade α and the display settings it
/// depends on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Model {
    /// The band (its colour tints the box).
    pub band: BandId,
    /// Its parameters now (the box follows them, fading or not).
    pub params: BandParams,
    /// Solo is on for the band (its 🎧 is held): 🎧 is drawn lit.
    pub solo: bool,
    /// Opacity of the whole box, 0…1.
    pub alpha: f32,
    /// Piano display on: the note row.
    pub piano: bool,
    /// The drawn display range (node height, flip limit; `EqState::drawn_range`).
    pub range: DisplayRange,
    /// The frequency view the display shows (`EqState::view`): the box sits beside the dot as
    /// drawn in it. A view change is a model change, so the layer's
    /// cache and its placed box are redone.
    pub view: FreqView,
    /// The layout the box is placed in (the app's: `SauceApp::regions`).
    pub regions: &'static Regions,
}

impl Model {
    /// Whether the box takes the pointer: only at full strength (its band hovered, or in
    /// the fade's hold); fading it takes nothing. The one rule
    /// the box layer (`draw`) and the menus' shields ([`box_at`]) both read.
    #[must_use]
    pub fn takes_pointer(&self) -> bool {
        self.alpha >= 1.0
    }
}

/// The band of the box `shown` (the layer's model, [`model`]) if the box takes a press at the
/// window point `at` in a `size` window: at full strength ([`Model::takes_pointer`]) and `at`
/// inside its outline ([`PlacedBox::contains`]) at the place the layer draws it ([`geometry`]).
/// The menus' shields read it (`menus::range::Shield`): a press there is the box's, not one on a
/// dot the box covers.
#[must_use]
pub fn box_at(shown: Option<&Model>, size: Size, at: Point) -> Option<BandId> {
    let m = shown.filter(|m| m.takes_pointer())?;
    geometry(m, size).contains(at).then_some(m.band)
}

/// The empty point of a placed box from its top-left corner ("The box's
/// geometry" point 2): [`Target::Empty`](input::Target::Empty) in every interior — in today's
/// box at BELL1 the body pixel (602, 126)'s centre, left of the ✕ / gain row's text column and
/// under ⏻'s grown cell.
pub const EMPTY_OFFSET: Vector = Vector::new(4.5, 38.5);

/// The box as placed (the locator; not `chrome::geometry::BoxGeometry`,
/// the drawn outline): its rectangle, each target's press area, an empty point and the interior's
/// items laid at the place. Every reader of the box's place goes through [`geometry`]: the layer's
/// drawing and hit tests (`draw`), [`box_at`] and the smoke helpers.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedBox {
    /// The interior it was laid out by (its layout's `HoverBox::interior`).
    pub interior: BoxInterior,
    /// Where it is placed: x0, top, w, h, the side of its node and its pointer.
    pub placement: Placement,
    /// Each target's press area, window px, the first holding a point taking it.
    pub targets: Vec<input::PressArea>,
    /// A point inside it on no target ([`EMPTY_OFFSET`] from its top-left corner).
    pub empty: Point,
    /// The interior's items laid at the place (the cells the tests' picks read).
    pub items: Vec<Item>,
    /// Where its slope menu opens (its layout's `HoverBox::slope_menu`).
    pub slope_menu: BoxSlopeMenu,
}

impl PlacedBox {
    /// The box's rectangle, x0, top, w, h (the outline without its pointer).
    #[must_use]
    pub fn rect(&self) -> Rectangle {
        let p = &self.placement;
        Rectangle::new(Point::new(p.x0, p.top), Size::new(p.w, p.h))
    }

    /// Whether `at` (window px) is inside its outline: for [`BoxInterior::Tailed`] the box and its
    /// pointer's tail ([`input::contains`]).
    #[must_use]
    pub fn contains(&self, at: Point) -> bool {
        match self.interior {
            BoxInterior::Tailed => input::contains(&self.placement, at),
            // The drawn w × 54 rectangle, no tail.
            BoxInterior::Rows3 => {
                let r = self.rect();
                (r.x..r.x + r.width).contains(&at.x) && (r.y..r.y + r.height).contains(&at.y)
            }
        }
    }

    /// What `at` is on, `None` outside the outline: the first of [`PlacedBox::targets`] holding
    /// it, else [`Target::Empty`](input::Target::Empty) ([`input::target`]'s rule).
    #[must_use]
    pub fn target(&self, at: Point) -> Option<input::Target> {
        input::target_in(&self.targets, self.contains(at), at)
    }

    /// The press area of `target`, window px, `None` where the box has none (a shape without
    /// that value or control).
    #[must_use]
    pub fn area_of(&self, target: input::Target) -> Option<Rectangle> {
        let a = self.targets.iter().find(|a| a.target == target)?;
        let (x, y) = (a.x, a.y);
        Some(Rectangle::new(
            Point::new(x.0, y.0),
            Size::new(x.1 - x.0, y.1 - y.0),
        ))
    }

    /// Where ⌄'s band menu is anchored ([`input::menu_anchor`]), `None` without ⌄.
    #[must_use]
    pub fn menu_anchor(&self) -> Option<Point> {
        input::menu_anchor(&self.items)
    }

    /// Where the slope menu a click on the slope value or ⇕ opens is anchored, by
    /// [`PlacedBox::slope_menu`], `None` without ⇕: beside the box, the menu outline's
    /// bottom-left corner ([`input::slope_anchor_beside`]); in three places, the
    /// slope value's right edge on the box's top row, the point the menu's places 1 and 2 hang
    /// from ([`PlacedBox::slope_from`] carries the whole box).
    #[must_use]
    pub fn slope_anchor(&self) -> Option<Point> {
        match self.slope_menu {
            BoxSlopeMenu::BesideBox { gap } => {
                input::slope_anchor_beside(&self.placement, &self.items, gap)
            }
            BoxSlopeMenu::ThreePlaces => self
                .slope_value_right()
                .map(|r| Point::new(r, self.placement.top)),
        }
    }

    /// Where a click on the slope value or ⇕ opens the slope menu, by [`PlacedBox::slope_menu`]
    /// (`menus::Menus::open_from_box`), `None` without ⇕: beside the box at
    /// [`PlacedBox::slope_anchor`], or the menu's three places from this box's rectangle and its
    /// slope value's right edge.
    #[must_use]
    pub fn slope_from(&self) -> Option<BoxAnchor> {
        match self.slope_menu {
            BoxSlopeMenu::BesideBox { .. } => self.slope_anchor().map(BoxAnchor::Beside),
            BoxSlopeMenu::ThreePlaces => self.slope_value_right().map(|value_right| {
                BoxAnchor::Places(FromBox {
                    rect: self.rect(),
                    value_right,
                })
            }),
        }
    }

    /// The edge after the slope value's last column, `None` without ⇕ (a shape with no slope).
    fn slope_value_right(&self) -> Option<f32> {
        if !self.items.iter().any(|i| matches!(i, Item::UpDown(_))) {
            return None;
        }
        self.items.iter().find_map(|item| match *item {
            Item::Text {
                anchor: Anchor::Right(r),
                role: Role::Value(Field::Slope),
                ..
            } => Some(r + 1.0),
            _ => None,
        })
    }

    /// This box with its rectangle, press areas, empty point and items moved by whole px `d`.
    fn moved(self, d: Vector) -> Self {
        let cell = |c: Cell| Cell {
            x: (c.x.0 + d.x, c.x.1 + d.x),
            y: (c.y.0 + d.y, c.y.1 + d.y),
        };
        let item = |item: Item| match item {
            Item::Power(c) => Item::Power(cell(c)),
            Item::Solo(c) => Item::Solo(cell(c)),
            Item::Delete(c) => Item::Delete(cell(c)),
            Item::Icon { shape, cell: c } => Item::Icon {
                shape,
                cell: cell(c),
            },
            Item::UpDown(c) => Item::UpDown(cell(c)),
            Item::Menu(c) => Item::Menu(cell(c)),
            Item::Text {
                text,
                anchor,
                cap_top,
                role,
            } => Item::Text {
                text,
                anchor: match anchor {
                    Anchor::Right(x) => Anchor::Right(x + d.x),
                    Anchor::Left(x) => Anchor::Left(x + d.x),
                },
                cap_top: cap_top + d.y,
                role,
            },
        };
        let mut placement = self.placement;
        placement.x0 += d.x;
        placement.top += d.y;
        Self {
            placement,
            targets: (self.targets.into_iter())
                .map(|a| input::PressArea {
                    x: (a.x.0 + d.x, a.x.1 + d.x),
                    y: (a.y.0 + d.y, a.y.1 + d.y),
                    ..a
                })
                .collect(),
            empty: self.empty + d,
            items: self.items.into_iter().map(item).collect(),
            ..self
        }
    }
}

/// The locator ("The box's geometry" point 2): `model`'s box placed in a
/// `size` window by its layout's interior (`model.regions.hover_box`). For
/// [`BoxInterior::Tailed`] today's rows, place ([`draw::place_box`]), items
/// (`layout::items(&layout::rows(..), x0, top, w)`) and press areas ([`input::press_areas`]).
#[must_use]
pub fn geometry(model: &Model, size: Size) -> PlacedBox {
    let hover_box = model.regions.hover_box;
    match hover_box.interior {
        BoxInterior::Tailed => {
            let rows = layout::rows(&model.params, model.piano);
            let placement = draw::place_box(model, size, &rows);
            let items = layout::items(&rows, placement.x0, placement.top, placement.w);
            PlacedBox {
                interior: hover_box.interior,
                targets: input::press_areas(&placement, &items),
                empty: Point::new(placement.x0, placement.top) + EMPTY_OFFSET,
                placement,
                items,
                slope_menu: hover_box.slope_menu,
            }
        }
        BoxInterior::Rows3 => rows3::geometry(model, size),
    }
}

/// [`geometry`], held ("While things move"): on a layout
/// whose box holds while pressed (`HoverBox::hold_while_pressed`), with `held` the placement the
/// box had at the press of one of its values or of its solo (in this `size` window; the box
/// layer keeps it while that press is held), the box stays where it was — its left edge, top
/// row and side — its width following its text, moved left only as far as the right clamp needs
/// ([`placement::held`]); placed by the rule otherwise.
#[must_use]
pub fn geometry_held(model: &Model, size: Size, held: Option<Placement>) -> PlacedBox {
    let placed = geometry(model, size);
    let Some(at) = held.filter(|_| model.regions.hover_box.hold_while_pressed) else {
        return placed;
    };
    let layout = crate::graph::layout::Layout::new(size, model.regions, model.range, model.view);
    let limits = draw::limits(&layout, model.range);
    let now = placement::held(&placed.placement, &at, limits);
    let d = Vector::new(now.x0 - placed.placement.x0, now.top - placed.placement.top);
    let mut moved = placed.moved(d);
    moved.placement = now;
    moved
}

/// Where a click on the slope value or ⇕ of `band`'s box opens the slope menu on `regions`
/// (`regions::BoxSlopeMenu`; `menus::Menus::open_from_box`): beside the box at `at`, the anchor
/// the click carried ([`Event::SlopeMenu`]), or the
/// three places from the box `shown` (the layer's model, [`model`]) as placed in a `size`
/// window ([`PlacedBox::slope_from`]), `None` when `band`'s box is not the one shown or has no ⇕.
#[must_use]
pub fn slope_menu_anchor(
    regions: &Regions,
    shown: Option<&Model>,
    size: Size,
    band: BandId,
    at: Point,
) -> Option<BoxAnchor> {
    match regions.hover_box.slope_menu {
        BoxSlopeMenu::BesideBox { .. } => Some(BoxAnchor::Beside(at)),
        BoxSlopeMenu::ThreePlaces => {
            let m = shown.filter(|m| m.band == band)?;
            geometry(m, size).slope_from()
        }
    }
}

/// Where a click on the shape button of `band`'s box opens its shape picker on `regions`
/// (`regions::BoxPicker`, [`picker::place`]): from the box `shown` (the layer's model,
/// [`model`]) as placed in a `size` window — the window the box layer saw the click in —
/// `None` when `band`'s box is not the one shown.
#[must_use]
pub fn picker_from(
    regions: &Regions,
    shown: Option<&Model>,
    size: Size,
    band: BandId,
) -> Option<picker::PickerFrom> {
    let m = shown.filter(|m| m.band == band)?;
    picker::from_box(&geometry(m, size), regions.hover_box.picker, size)
}

/// The box layer's index in `SauceApp::view`'s stack for a layout's `layer`
/// (`HoverBox::layer`), the stack without it being the graph (0), the range drop-down's and the
/// right-click menus' shields (1, 2), the band controls (3), the bars (4), the hover panels, the
/// lists, the menus and the typed-entry field: [`BoxLayer::UnderBandControls`] over the graph,
/// under the shields and the band controls; [`BoxLayer::OverBandControls`] over the band
/// controls, under the bars.
#[must_use]
pub const fn stack_index(layer: BoxLayer) -> usize {
    match layer {
        BoxLayer::UnderBandControls => 1,
        BoxLayer::OverBandControls => 4,
    }
}

/// The menus' per-press cells a box over the band controls reads:
/// the range drop-down layer's, the right-click menus' layer's and the analyzer lists' layer's
/// [`Passed`], each set for every press the layer sees to whether that press closed its menu or
/// list and goes on (the right-click menus' never for a right press, their rule 2). Their
/// shields take such a press where the box is (`menus::range::Shield`: it only closes the menu);
/// a box over the band controls lies above those shields and below the three layers, so it keeps
/// their rule itself on the same cells (`draw::ParamDisplay`), read, never spent.
pub type MenuCells = (Passed, Passed, Passed);

/// A menu of the box's own that is open: its button is
/// drawn engaged while it is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxOpen {
    /// The band menu of the band the box shows, however it was opened — from the box's band-menu
    /// well or by a right press on the band's dot: the band-menu well.
    BandMenu,
    /// The slope menu the box opened, from its slope well or its slope value
    /// while it is drawn (`menus::Menus::slope_shown_beside_box`: from its first
    /// drawn frame to its fade-out's end after a row's click): the slope well.
    SlopeMenu,
    /// That slope menu open but not drawn yet (its fade-in's delay): the slope well keeps
    /// the press tint of the click that opened it, at rest when the slope value opened it.
    SlopeMenuComing,
    /// The shape picker its shape button opened, while it is open (`menus::Anchor::Picker`):
    /// the shape button.
    Picker,
}

/// The box's open menu (the lead's call i): the right-click band menu of the band the
/// box `shown` shows (`context`'s target), or the slope menu that box opened (`menus`' open menu
/// of kind slope for that band, hung from the box — not the band controls' slope menu) while it
/// is drawn, and before that while it is open ([`BoxOpen::SlopeMenuComing`]); `None` with no box
/// shown or no such menu open. Now, on the wall clock ([`box_open_at`]).
#[must_use]
pub fn box_open(
    shown: Option<&Model>,
    context: crate::menus::context::ContextMenu,
    menus: &crate::menus::Menus,
) -> Option<BoxOpen> {
    box_open_at(shown, context, menus, Instant::now())
}

/// [`box_open`] at `now` (`menus::Menus::slope_shown_beside_box_at`).
#[must_use]
pub fn box_open_at(
    shown: Option<&Model>,
    context: crate::menus::context::ContextMenu,
    menus: &crate::menus::Menus,
    now: Instant,
) -> Option<BoxOpen> {
    use crate::menus::context::Target as Menu;
    let band = shown?.band;
    if context
        .current()
        .is_some_and(|o| o.target == Menu::Band(band))
    {
        return Some(BoxOpen::BandMenu);
    }
    if menus.picker_open(band) {
        return Some(BoxOpen::Picker);
    }
    if menus.slope_shown_beside_box_at(band, now) {
        return Some(BoxOpen::SlopeMenu);
    }
    let coming = menus.open().is_some_and(|o| {
        o.kind == crate::menus::MenuKind::Slope && o.band == band && menus.beside_box()
    });
    coming.then_some(BoxOpen::SlopeMenuComing)
}

/// The box `eq` shows on `regions` with `visibility`, if any (a band that no longer exists shows
/// none, nor does any band with the Help menu's parameter box off).
#[must_use]
pub fn model(eq: &EqState, regions: &'static Regions, visibility: &Visibility) -> Option<Model> {
    // The parameter display switched off → the
    // box is hidden. The one gate: the layer draws nothing and takes nothing,
    // the menus' shields see no box ([`box_at`]), and a box showing when it goes off is gone on the
    // next frame. INFERRED: hover, drags and the band panel are otherwise unchanged. The one
    // exception: a typed field open on a box ([`Visibility::pin`]) shows that box for the
    // field's lifetime, switched off or not, and only that one.
    if !eq.switches.param_box && visibility.pinned().is_none() {
        return None;
    }
    let (band, alpha) = visibility.shown(hovered_band(eq))?;
    model_at(eq, regions, band, alpha)
}

/// `band`'s box at full strength on `regions`, whatever is hovered and however the Help menu's
/// switch stands: the box a typed field on it is placed on (`entry::Place::Box`; the box layer
/// shows it while the field is open, [`Visibility::pin`]). `None` for a band not used.
#[must_use]
pub fn model_of(eq: &EqState, regions: &'static Regions, band: BandId) -> Option<Model> {
    model_at(eq, regions, band, 1.0)
}

/// `band`'s box at opacity `alpha`; `None` for a band not used.
fn model_at(eq: &EqState, regions: &'static Regions, band: BandId, alpha: f32) -> Option<Model> {
    let slot = eq.snapshot.band(band);
    slot.used.then_some(Model {
        band,
        params: slot.params,
        solo: slot.solo,
        alpha,
        piano: eq.snapshot.piano,
        range: eq.drawn_range(),
        view: eq.view,
        regions,
    })
}

/// Runs a hold and fade the box has pending on `app` out to its end: the two frames the shell
/// ticks while the app is `animating()`, [`HOLD_MS`](constants::HOLD_MS) +
/// [`FADE_OUT_MS`](constants::FADE_OUT_MS) apart. For the scenes and the smoke tests, which have
/// no frame subscription; the ticks advance every other animation too (an analyzer feed), which
/// the caller rules out.
pub(crate) fn run_out_fade(app: &mut SauceApp) {
    let t0 = Instant::now();
    let fade = Duration::from_millis(constants::HOLD_MS + constants::FADE_OUT_MS);
    for now in [t0, t0 + fade] {
        app.update(Message::Tick(now));
    }
}

/// The box layer on `regions`, filling the window, at its layout's place in the stack
/// ([`stack_index`]), with the menus' per-press cells ([`MenuCells`]; read only by a box over
/// the band controls, `None` for none) and the box's open menu ([`box_open`]; drawn only).
#[must_use]
pub fn view<'a>(
    eq: &EqState,
    regions: &'static Regions,
    visibility: &Visibility,
    menus: Option<MenuCells>,
    open: Option<BoxOpen>,
) -> Element<'a, Message> {
    let menus = match regions.hover_box.layer {
        BoxLayer::UnderBandControls => None,
        BoxLayer::OverBandControls => menus,
    };
    let program = draw::ParamDisplay(model(eq, regions, visibility), menus, open);
    Canvas::new(program)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// The look tokens against PD's levels (written out here, not read from the constants) and the
/// model's visibility rule.
#[cfg(test)]
mod tests {
    use sauceeq_dsp::band::Shape;

    use super::*;
    use crate::model::Hover;

    use crate::regions::Regions;

    /// The box layer of `eq` on the product's layout ([`view`]) drawn alone in a 1187 × 712
    /// window, no pointer: its RGBA rows.
    fn box_layer_frame(eq: &EqState) -> Vec<u8> {
        use iced::advanced::clipboard;
        use iced::advanced::renderer::{Headless, Style};
        use iced::theme::Base;
        use iced::{Pixels, Renderer, Theme, mouse, window};
        use iced_test::runtime::UserInterface;
        use iced_test::runtime::user_interface::Cache;
        crate::theme::load_fonts();
        let mut renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
            crate::theme::FONT,
            Pixels(16.0),
            Some("tiny-skia"),
        ))
        .expect("headless renderer");
        let size = Size::new(1187.0, 712.0);
        let root = view(eq, &Regions::PRODUCT, &Visibility::default(), None, None);
        let mut ui = UserInterface::build(root, size, Cache::default(), &mut renderer);
        let redraw = [iced::Event::Window(window::Event::RedrawRequested(
            Instant::now(),
        ))];
        let (cursor, mut messages) = (mouse::Cursor::Unavailable, Vec::new());
        let r = &mut renderer;
        let _ = ui.update(&redraw, cursor, r, &mut clipboard::Null, &mut messages);
        let theme = Theme::Dark;
        let base = theme.base();
        let text_color = base.text_color;
        ui.draw(&mut renderer, &theme, &Style { text_color }, cursor);
        renderer.screenshot(Size::new(1187, 712), 1.0, base.background_color)
    }

    /// The 🎧 half (user hands-on 2026-11-13: "the solo button shows no indication of
    /// when it's pressed"): while a band's Solo is on, its box says so and 🎧 shows it — form O:
    /// between the box with Solo off and on, at least 20 pixels of the
    /// 🎧 cell (≥ 2 px inside it, from the box's own layout) change beyond what a bare pixel next
    /// to the box changes. The box drawn through this module's own layer, on the product.
    #[test]
    fn the_box_shows_a_held_solo() {
        let mut eq = EqState::default();
        let band = (eq.create_band(BandParams::default_for(Shape::Bell))).expect("a free slot");
        eq.hover = Some(Hover::band(band));
        let v = Visibility::default();
        assert!(
            !model(&eq, &Regions::PRODUCT, &v).expect("hovered").solo,
            "idle"
        );
        let idle = box_layer_frame(&eq);
        eq.snapshot.band_mut(band).solo = true;
        assert!(
            model(&eq, &Regions::PRODUCT, &v).expect("hovered").solo,
            "Solo on"
        );
        let held = box_layer_frame(&eq);
        // Form O: E = `idle`, B = `held`; the 🎧 cell from the box's layout on the product.
        let m = model(&eq, &Regions::PRODUCT, &v).expect("hovered");
        let placed = geometry(&m, Size::new(1187.0, 712.0));
        let solo = (placed.items.iter())
            .find_map(|i| match i {
                Item::Solo(c) => Some(*c),
                _ => None,
            })
            .expect("the 🎧 cell");
        let at = |img: &[u8], x: f32, y: f32| {
            let i = ((y as usize) * 1187 + x as usize) * 4;
            [img[i], img[i + 1], img[i + 2]].map(i32::from)
        };
        // q: a bare pixel 4 columns left of the box, on its middle row.
        let r = placed.rect();
        let (qx, qy) = (r.x - 4.0, r.y + r.height / 2.0);
        let dq: [i32; 3] = std::array::from_fn(|k| at(&held, qx, qy)[k] - at(&idle, qx, qy)[k]);
        let own = |x: f32, y: f32| {
            let (e, b) = (at(&idle, x, y), at(&held, x, y));
            (0..3).any(|k| {
                let d = b[k] - e[k];
                d < dq[k].min(0) - 2 || d > dq[k].max(0) + 2
            })
        };
        let inside = (solo.y.0 as i32 + 2..=solo.y.1 as i32 - 2).flat_map(|y| {
            (solo.x.0 as i32 + 2..=solo.x.1 as i32 - 2).map(move |x| (x as f32, y as f32))
        });
        let shown = inside.filter(|&(x, y)| own(x, y)).count();
        assert!(shown >= 20, "{shown} px of the 🎧 cell show the held solo");
    }
}
