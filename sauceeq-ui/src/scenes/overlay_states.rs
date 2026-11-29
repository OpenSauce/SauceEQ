//! Scene `overlay-states`: the overlay primitives on a dark
//! background, hosted by [`OverlayHost`] through the scene's demo element.
//!
//! - (a) a demo menu ([`demo_menu`]: the window sizes, `Scaling ▸`) open at a point, the
//!   default size checked, its Scaling submenu open to the right (the light OS look);
//! - (b) the value tooltip "Band 1 · Slope / 18 dB/oct" above a 40 × 20 px
//!   trigger rectangle, its bottom 8 px over the trigger's top;
//! - (c) a placeholder parameter box (the box's placement; the real box is
//!   the panel's): preferred above a node near the top edge, flipped below it,
//!   pointer aiming at the node.
//!
//! Placeholder box geometry (visual-language §5 and the manual's images, node diameter
//! `NODE_D` = selected-ring outer 18 px): body 7.9 × 3.0 node diameters,
//! radius 6, pointer 6 px; body bottom 33/22 node diameters above the node
//! centre (`eqdisplay@2x.jpg`: 33 px with a 22 px ring), body top 27.75/25.5
//! node diameters below it when flipped (`solo@2x.jpg`: ring 25.5 px, box top
//! 15 px under the ring). The flip threshold is UNVERIFIED (D27).

use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme, mouse};

use super::{Demo, PRODUCT_SIZE, Scene, SceneState};
use crate::menus::window_size::{SCALING, SIZES, size_label};
use crate::overlay::{
    Anchor, OverlayEntry, OverlayHost, OverlayId, OverlayKind, OverlayStack, Placement, Policy,
    Side, place,
};
use crate::theme;
// The test module reads it through `use super::*` (its expected pixels).
#[cfg(all(test, feature = "render"))]
use crate::theme::PARAM_BOX_BG;
use crate::widgets::menu::{Menu, MenuActionId, MenuItem, MenuView};
use crate::widgets::tooltip::{self, Tooltip};
use crate::window::Step;

/// Scene id (directory under `sauceeq-ui/scenes/`).
pub const ID: &str = "overlay-states";

/// Selected node outer diameter (visual-language §5).
pub const NODE_D: f32 = 18.0;
/// Placeholder parameter-box body width (7.9 node diameters).
pub const BOX_W: f32 = 7.9 * NODE_D;
/// Placeholder parameter-box body height (3.0 node diameters).
pub const BOX_H: f32 = 3.0 * NODE_D;
/// Body corner radius (visual-language §5).
pub const BOX_RADIUS: f32 = 6.0;
/// Pointer height and half-width (visual-language §5 "pointer 6 px").
pub const POINTER: f32 = 6.0;
/// Body bottom above the node centre when above (33/22 node diameters).
pub const GAP_ABOVE: f32 = 33.0 / 22.0 * NODE_D;
/// Body top below the node centre when flipped below (27.75/25.5 node diameters).
pub const GAP_BELOW: f32 = 27.75 / 25.5 * NODE_D;

/// Menu anchor (its top-left corner).
pub const MENU_AT: Point = Point::new(640.0, 120.0);
/// The trigger rectangle the tooltip belongs to.
pub const TRIGGER: Rectangle = Rectangle {
    x: 200.0,
    y: 300.0,
    width: 40.0,
    height: 20.0,
};
/// Node the parameter box belongs to: near the top edge, so the box flips below.
pub const NODE: Point = Point::new(420.0, 40.0);
/// The tooltip's title: "Band", the band's number, " · ", the knob's label.
pub const TIP_TITLE: &str = "Band 1 \u{00B7} Slope";

const MENU: OverlayId = OverlayId(1);
const TIP: OverlayId = OverlayId(2);
const PARAM_BOX: OverlayId = OverlayId(3);

/// The scene definition (the product's default window, 100 %, mouse outside).
#[must_use]
pub fn overlay_states() -> Scene {
    Scene {
        id: ID,
        size: PRODUCT_SIZE,
        scale: 1.0,
        state: SceneState::default(),
        demo: Some(Demo::OverlayStates),
        regions: &crate::regions::Regions::PRODUCT,
    }
}

/// Anchor of the placeholder parameter box: the vertical span between the
/// pointer tips above and below the node, so [`place`] puts the box above
/// (pointer tip at the span's top) or, flipped, below (tip at its bottom).
#[must_use]
pub fn param_box_anchor(node: Point) -> Anchor {
    let top = node.y - (GAP_ABOVE - POINTER);
    let bottom = node.y + (GAP_BELOW - POINTER);
    Anchor::Rect(Rectangle::new(
        Point::new(node.x, top),
        Size::new(0.0, bottom - top),
    ))
}

/// Size of the placeholder box including its pointer.
pub const PARAM_BOX_SIZE: Size = Size::new(BOX_W, BOX_H + POINTER);

/// The scene's demo menu (also the overlay host's tests' menu): the four window sizes
/// ([`SIZES`], ids 0 – 3, row `size` checked), a separator and a [`SCALING`] submenu of the eight
/// steps ([`Step::ALL`], id 1000 + the percentage, `scaling` % checked). Labels only: no system
/// tag (the light menu draws a label whole).
#[must_use]
pub fn demo_menu(size: Option<usize>, scaling: Option<u16>) -> Menu {
    let sizes = SIZES.iter().enumerate().map(|(i, &s)| MenuItem::Action {
        label: size_label(s),
        checked: size == Some(i),
        enabled: true,
        id: MenuActionId(u32::try_from(i).unwrap_or(u32::MAX)),
    });
    let steps = Step::ALL.iter().map(|s| MenuItem::Action {
        label: format!("{}%", s.percent()),
        checked: scaling == Some(s.percent()),
        enabled: true,
        id: MenuActionId(1000 + u32::from(s.percent())),
    });
    let mut items: Vec<MenuItem> = sizes.collect();
    items.push(MenuItem::Separator);
    items.push(MenuItem::Submenu {
        label: SCALING.to_owned(),
        items: steps.collect(),
    });
    Menu { items }
}

/// The scene's overlay stack.
#[must_use]
pub fn stack() -> OverlayStack {
    let mut s = OverlayStack::new(PRODUCT_SIZE);
    s.open(OverlayEntry {
        id: PARAM_BOX,
        kind: OverlayKind::ParamBox,
        anchor: param_box_anchor(NODE),
        prefer: Side::Above,
        policy: Policy::OWNER,
        size: PARAM_BOX_SIZE,
    });
    s.open(OverlayEntry {
        id: MENU,
        kind: OverlayKind::Menu,
        anchor: Anchor::Point(MENU_AT),
        prefer: Side::Below,
        policy: Policy::MENU,
        size: Size::ZERO,
    });
    s.open(tooltip::entry(TIP, TRIGGER, Size::ZERO));
    s
}

/// The scene's element: dark background with the trigger and the node, and
/// the stack drawn above it.
#[must_use]
pub fn widgets_demo() -> Element<'static, ()> {
    let stack = stack();
    let placement = place(
        param_box_anchor(NODE),
        PARAM_BOX_SIZE,
        PRODUCT_SIZE,
        Side::Above,
    );
    let base = Canvas::new(Base).width(Length::Fill).height(Length::Fill);
    OverlayHost::new(base, &stack, move |entry| match entry.id {
        MENU => MenuView::new(&demo_menu(Some(1), Some(100)))
            .open_submenu(SIZES.len() + 1)
            .into(),
        TIP => Tooltip::new(TIP_TITLE, "18 dB/oct").view(),
        _ => Canvas::new(ParamBoxPlaceholder { placement })
            .width(Length::Fixed(PARAM_BOX_SIZE.width))
            .height(Length::Fixed(PARAM_BOX_SIZE.height))
            .into(),
    })
    .into()
}

/// Background, trigger rectangle and node.
struct Base;

impl canvas::Program<()> for Base {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill_rectangle(
            Point::ORIGIN,
            bounds.size(),
            theme::palette().display_bg_mid,
        );
        frame.stroke(
            &Path::rectangle(
                Point::new(TRIGGER.x + 0.5, TRIGGER.y + 0.5),
                Size::new(TRIGGER.width - 1.0, TRIGGER.height - 1.0),
            ),
            Stroke::default()
                .with_color(theme::palette().label_dim)
                .with_width(1.0),
        );
        frame.fill(
            &Path::circle(NODE, NODE_D / 2.0),
            theme::palette().scene_node_mark_light,
        );
        frame.fill(
            &Path::circle(NODE, NODE_D / 2.0 - 3.0),
            theme::palette().label_dim,
        );
        vec![frame.into_geometry()]
    }
}

/// Plain rounded box with a pointer toward the node, drawn for a known placement.
struct ParamBoxPlaceholder {
    placement: Placement,
}

impl canvas::Program<()> for ParamBoxPlaceholder {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let below = self.placement.side == Side::Below;
        let body_y = if below { POINTER } else { 0.0 };
        frame.fill(
            &Path::rounded_rectangle(
                Point::new(0.0, body_y),
                Size::new(BOX_W, BOX_H),
                BOX_RADIUS.into(),
            ),
            theme::palette().param_box_bg,
        );
        let px = self
            .placement
            .pointer_x
            .map_or(BOX_W / 2.0, |x| x - self.placement.rect.x);
        let (tip, base) = if below {
            (0.0, POINTER + 0.5)
        } else {
            (BOX_H + POINTER, BOX_H - 0.5)
        };
        frame.fill(
            &Path::new(|p| {
                p.move_to(Point::new(px - POINTER, base));
                p.line_to(Point::new(px, tip));
                p.line_to(Point::new(px + POINTER, base));
                p.close();
            }),
            theme::palette().param_box_bg,
        );
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenes::by_id;

    #[test]
    fn registered_with_demo() {
        let s = by_id(ID).expect("registered");
        assert_eq!(s.demo, Some(Demo::OverlayStates));
        assert_eq!(s.size, PRODUCT_SIZE);
        assert_eq!(s.scale, 1.0);
    }

    #[test]
    fn scene_box_flips_below_with_pointer_on_node() {
        let p = stack().placement(PARAM_BOX).expect("open");
        assert!(p.flipped, "no room above a node 40 px from the top");
        assert_eq!(p.side, Side::Below);
        assert_eq!(p.pointer_x, Some(NODE.x));
        assert_eq!(p.rect.y, NODE.y + GAP_BELOW - POINTER, "pointer tip");
        assert_eq!(p.rect.center_x(), NODE.x);
        // The same node lower down keeps the box above, body bottom GAP_ABOVE over it.
        let low = Point::new(420.0, 300.0);
        let p = place(
            param_box_anchor(low),
            PARAM_BOX_SIZE,
            PRODUCT_SIZE,
            Side::Above,
        );
        assert!(!p.flipped);
        assert_eq!(p.rect.y + BOX_H, low.y - GAP_ABOVE);
    }

    #[cfg(feature = "render")]
    #[test]
    fn renders_deterministically_with_menu_and_box_colours() {
        use crate::scenes::render::render;
        use crate::theme::{MENU_BG, WELL};
        let scene = overlay_states();
        let a = render(&scene).expect("render a");
        let b = render(&scene).expect("render b");
        assert_eq!(a, b);
        let px = |p: Point| {
            let i = (p.y as usize * a.width as usize + p.x as usize) * 4;
            [a.rgba[i], a.rgba[i + 1], a.rgba[i + 2], a.rgba[i + 3]]
        };
        // The menu in the list form: the block
        // in its pad 3 px under its top edge, the well 5 px in from its left on the first row.
        let menu_px = Point::new(MENU_AT.x + 60.0, MENU_AT.y + 3.0);
        assert_eq!(px(menu_px), MENU_BG.into_rgba8(), "the block");
        let well_px = Point::new(MENU_AT.x + 5.0, MENU_AT.y + 16.0);
        assert_eq!(px(well_px), WELL.into_rgba8(), "the well");
        // Box body under the flipped pointer.
        let box_px = Point::new(NODE.x - 50.0, NODE.y + GAP_BELOW + 20.0);
        assert_eq!(
            px(box_px),
            PARAM_BOX_BG.into_rgba8(),
            "box flipped below the node"
        );
    }

    // The demo menu's ids (moved here with the menu's data from `widgets/menu.rs`): sizes by
    // index, steps 1000 + the percentage — the overlay host's tests click 1 and 1125.
    #[test]
    fn action_ids_are_distinct_and_decodable() {
        let menu = demo_menu(None, None);
        let MenuItem::Submenu { items: sub, .. } = &menu.items[SIZES.len() + 1] else {
            panic!("Scaling is a submenu");
        };
        let ids: Vec<u32> = menu
            .items
            .iter()
            .chain(sub)
            .filter_map(|i| match i {
                MenuItem::Action { id, .. } => Some(id.0),
                _ => None,
            })
            .collect();
        assert_eq!(
            ids,
            vec![0, 1, 2, 3, 1100, 1125, 1150, 1175, 1200, 1225, 1250, 1300]
        );
    }

    #[test]
    fn stack_layers_tooltip_on_top() {
        let s = stack();
        let ids: Vec<OverlayId> = s.z_order().iter().map(|e| e.id).collect();
        assert_eq!(ids, vec![PARAM_BOX, MENU, TIP]);
    }
}
