//! Where a layout's press geometry sits and the type its text-sized press areas are measured with:
//! one value per layout, two of them.
//!
//! - [`Regions::REFERENCE`] is the second layout at 1187 × 712, the one the function evidence is
//!   judged at. Every field is a literal, in [`second_layout`] with every constant only it reads
//!   and never read from a constant a look or structure change may edit.
//! - [`Regions::PRODUCT`] is the layout the plug-in shows: the structure places it
//!   (part a1: the plot under a 25-row bar down to the window's bottom edge, the right column of
//!   its table R1; part a2: the bar's table B1 along the top strip, its capture, the grip's
//!   corner zone — no corner on the left); its [`TextMeasure`] reads the named
//!   constants the drawing reads, so a type slice re-points the drawing and the
//!   product's measure in one edit, and the reference keeps today's type.
//!
//! There is no `Default`: every layout names the regions it is built on.
//!
//! **Who reads it** (part B1-2): every `graph::layout::Layout` carries the `&'static Regions` it
//! was built on and reads the plot's top and bottom from [`Regions::plot_top`] and
//! [`Regions::plot_bottom_inset`]. The app holds one (`SauceApp::new`: the product;
//! `SauceApp::reference`: the reference) and hands it to its graph, layers and analyzer; a scene
//! names its own (`scenes::Scene::regions`). No other production site names a `Regions`
//! constant.
//!
//! **Who measures with it** (part B1-3): the four text measures that make press geometry or
//! decide what is hidden read their face and size from the layout's [`Regions::text`] — the
//! parameter box's width and its value fields' press rows (`param_display::draw::place_box`,
//! through `placement::Placement::field_cap_rows` to `input::target`), the light menus' widths
//! (`menus::context::Laid::measured`, which the context layer calls) and the hover readout's
//! plate (`graph::draw::readout::place`). The drawing keeps the theme's
//! constants, so in the product what is drawn is what is measured.
//!
//! **The band controls**: the band panel's place and press
//! geometry — the top border row, the left border column's clamps and the x it follows, the
//! body's press area, the buttons' cells, the knob centres, a bare body pixel for the look-free
//! checks, the shape and slope menus' anchors and the typed field. Parts a1 / a2 copy today's
//! values into both layouts (no pixel moves); the block's (top, clamps, x, body, bare point), the
//! cells' and the field's then move the product's.
//! Readers: `panel::widget::{centre, origin}`, the panel widget's layout, press routing and
//! drawing places, `menus::Model::{frame, place}`, `menus::Place::spot` and `entry::rect`.
//!
//! **The parameter box**: its interior, its layer in the window's
//! stack, where its slope menu opens and its hold ([`HoverBox`]), today's in both layouts but
//! the product's interior, its three rows ([`BoxInterior::Rows3`]).
//! Readers: `param_display::geometry` (the box's rectangle, press areas, empty point and laid
//! items, which `param_display::box_at`, the box layer and the smoke helpers read) and
//! `param_display::stack_index` (`SauceApp::view`).
//!
//! **The menus and lists**: the light lists' rows, pad, separators,
//! width rule and submenu gap, the right-click menus' offset and place, the range list and the
//! dark menus' frame sizes ([`Lists`]), today's in both layouts. Readers: `menus::context::Laid::on`
//! and `menus::context::Place` (the right-click and `?` menus' rows, sizes, opening and submenu,
//! through `widgets::menu`'s `*_on` functions), `menus::range::Place` (the range list's place,
//! size, rows, pad and press order) and `menus::frame_on` (the shape and slope menus' width and
//! pitch).

use iced::{Font, Point, Rectangle, Size, Vector};

use crate::bar::draw as bar_draw;
use crate::bar::layout::{self as bar, BarRegions, Capture};
use crate::chrome::constants::BAR_HEIGHT;
use crate::entry::constants as field;
use crate::graph::draw::{readout, scales};
use crate::graph::layout::constants as layout;
use crate::hoverpanel::constants as drawer;
use crate::menus::{context as context_menu, help, range as range_menu};
use crate::panel::buttons::{self as panel_buttons, Cells, PanelButton};
use crate::panel::constants as panel_constants;
use crate::panel::placement as panel_place;
use crate::param_display::constants as param_box;
use crate::theme;
use crate::widgets::{list, menu};

/// The type of every text-sized press area of a layout: one face and size per measuring
/// role. The low-level shapers keep taking `(face, size)`; a layout hands them its role's pair.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextMeasure {
    /// The parameter box's value text, which sizes the box's width (`param_display::draw`'s
    /// `place_box`): its face …
    pub box_face: Font,
    /// … and its size, px.
    pub box_px: f32,
    /// The box's value fields: the rows of one field's press area (its cap rows, before the pad;
    /// `param_display::input::target`).
    pub field_cap_rows: f32,
    /// The light menus' labels (Help, background, band and box menus), which size each menu's
    /// width (`menus::context::Laid`): their face …
    pub menu_face: Font,
    /// … and their size, px.
    pub menu_px: f32,
    /// The hover readout's text, which sizes its plate (`graph::draw::readout::place`): its
    /// face …
    pub readout_face: Font,
    /// … and its size, px.
    pub readout_px: f32,
    /// The frequency labels, whose widths decide how each gives way to the readout
    /// (`graph::draw::readout::LabelRamp`): their face …
    pub label_face: Font,
    /// … and their size, px.
    pub label_px: f32,
    /// The bar's preset name, whose drawn width takes presses where it reaches past its item's
    /// box (`bar::layout::on_preset_name`, `bar::draw::preset_name_width`): its face …
    pub preset_face: Font,
    /// … and its size, px.
    pub preset_px: f32,
}

/// Where a layout's press geometry sits (the fields structure slices move) and its text measure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Regions {
    /// The plot's top row, px below the window top.
    pub plot_top: f64,
    /// Rows from the plot's bottom edge to the window bottom.
    pub plot_bottom_inset: f64,
    /// The two sides over the plot: the level side (the meter's drawn tracks, its readout, the
    /// analyzer labels) and the gain side (the range button, the gain labels), and the readout's
    /// floor.
    pub sides: Sides,
    /// The type of the text-sized press areas.
    pub text: TextMeasure,
    /// The bars' item table and capture (part C): a structure slice moves an item by editing the
    /// product's table (`bar::layout::ITEMS`), never the reference's.
    pub bar: BarRegions,
    /// The window's corner zones: each takes every press before
    /// the display does (`graph::interaction::hit`). The product holds the grip's alone (the
    /// bottom-left one is gone); the reference has none.
    pub corners: &'static [Corner],
    /// Where the analyzer and output panels hang: the
    /// rectangle each is drawn on and takes presses on while it is open.
    pub panels: PanelPlace,
    /// Where the Help menu opens (its anchor only).
    pub help_menu: HelpMenuPlace,
    /// The band panel's top border row, px above the window's bottom edge: row
    /// `H − panel_top_up`. Every other band-controls field is panel-local:
    /// x from the left border column, y from this row (`panel::widget::origin`).
    pub panel_top_up: f32,
    /// The left border column's clamps: at least `.0`, at most `W − .1`.
    pub panel_x_clamps: (f32, f32),
    /// How much wider the block is while the shown band is dynamic: the right clamp moves left
    /// by it (at most `W − .1 − panel_wing`), so the whole block stays in the window.
    pub panel_wing: f32,
    /// The x the panel is centred on.
    pub panel_x_from: PanelXFrom,
    /// The body's press area.
    pub panel_body: PanelBody,
    /// The outline a [`PanelBody::Hump`] body takes presses inside (`panel::widget`'s
    /// `State::takes`): the reference's; `None` with a [`PanelBody::Block`] body.
    pub panel_outline: Option<PanelOutline>,
    /// The buttons' press cells, the first match taking a press (`panel::buttons::hit_in`).
    pub panel_cells: &'static [(PanelButton, Cells)],
    /// The knob centres in `panel::KnobId::ALL` order (Freq, Gain, Q), panel-local.
    /// Each knob's press disc is the knob widget's own, centred here.
    pub panel_knob_centres: [Vector; 3],
    /// A bare body pixel on the knob labels' rows, where no part is drawn in any state: the
    /// ground the look-free checks sample (Q-F2). Its top-left corner, panel-local.
    pub panel_bare_point: Vector,
    /// The shape menu's anchor.
    pub panel_shape_menu: MenuAnchor,
    /// The slope menu's anchor.
    pub panel_slope_menu: MenuAnchor,
    /// The typed-entry field on the band panel.
    pub panel_field: FieldPlace,
    /// The output gain's and Depth's typed fields.
    pub output_fields: OutputFields,
    /// The parameter box's interior, layer, slope menu and hold.
    pub hover_box: HoverBox,
    /// Every menu's and list's sizes and places.
    pub lists: Lists,
}

/// A layout's menus and lists ("The two layouts" point 2): the light lists'
/// rows, pad, separators, width rule and submenu gap, where the right-click layer opens its menus,
/// the range list and the dark menus' frames. Part a copies today's into both layouts (no pixel
/// moves); parts b, c, d1 and d2 give the product its own. The reference's are positions for
/// replaying recorded pointer traces in every part.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lists {
    /// A light list's row height, px (`widgets::menu::item_rects_on`).
    pub row: f32,
    /// What lies between a light list's outer edge and its rows.
    pub pad: ListPad,
    /// A light list's separator row height, px.
    pub separator: f32,
    /// How wide a light list is.
    pub width: ListWidth,
    /// Px to a submenu's outer edge, negative: they overlap (`menus::context::Place::around`):
    /// in today's box (a [`ListPad::Border`] pad, the reference) from the parent row's edge; in
    /// the list form (a [`ListPad::Wells`] pad, the product) from the parent block's
    /// outer edge.
    pub submenu_gap: f32,
    /// The right-click layer's menu: its top-left from the pressed pixel, px
    /// (`menus::context::Place::new`; [`BandMenuPlace::AwayFromBox`] mirrors it as today's does).
    pub context_offset: Vector,
    /// Where the right-click layer opens its menus.
    pub band_menu_place: BandMenuPlace,
    /// The range list (`menus::range::Place`): its own size, rows, pad, place and press order.
    pub range_list: RangeList,
    /// The shape and slope menus' frame sizes; their anchors are [`Regions::panel_shape_menu`]
    /// and [`Regions::panel_slope_menu`] (`menus::frame_on`).
    pub dark_frames: DarkFrames,
}

/// A light list's form, the part of [`Lists`] that lays out rows (`widgets::menu`'s `*_on`
/// functions): [`Lists::form`] for the right-click layer's lists, [`Lists::range_form`] for the
/// range list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ListForm {
    /// The row height, px.
    pub row: f32,
    /// Between the outer edge and the rows.
    pub pad: ListPad,
    /// The separator row height, px.
    pub separator: f32,
    /// The width rule.
    pub width: ListWidth,
    /// From a row's edge to its submenu's outer edge, px; negative: they overlap.
    pub submenu_gap: f32,
}

impl Lists {
    /// The right-click layer's lists' form.
    #[must_use]
    pub const fn form(&self) -> ListForm {
        ListForm {
            row: self.row,
            pad: self.pad,
            separator: self.separator,
            width: self.width,
            submenu_gap: self.submenu_gap,
        }
    }

    /// The range list's form: its own row and pad ([`RangeList`]), the rest the lists'.
    #[must_use]
    pub const fn range_form(&self) -> ListForm {
        ListForm {
            row: self.range_list.row,
            pad: self.range_list.pad,
            ..self.form()
        }
    }
}

/// What lies between a light list's outer edge and its rows ([`Lists::pad`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ListPad {
    /// Today's box (LM §1): a `border` px border on all four sides, then `padding` px to the rows'
    /// rects on all four sides.
    Border {
        /// The border's width, px.
        border: f32,
        /// From the border to the rows, px.
        padding: f32,
    },
    /// The list form: `block` px from the block's edge to
    /// its wells (`--sz-menu-pad`), `well` px from a well's edge to its rows (`--sz-well-pad`).
    Wells {
        /// From the block's outer edge to a well, px.
        block: f32,
        /// From a well's edge to its rows, px.
        well: f32,
    },
}

impl ListPad {
    /// Px from the outer edge to the rows' rects, on every side.
    #[must_use]
    pub const fn inset(self) -> f32 {
        match self {
            Self::Border { border, padding } => border + padding,
            Self::Wells { block, well } => block + well,
        }
    }

    /// Px from the outer edge to a well's edge, and from a well's edge to its rows: the list
    /// form's (`Wells`), or the whole inset and none for today's box (`Border`: one well per
    /// group, no well pad).
    #[must_use]
    pub const fn block_and_well(self) -> (f32, f32) {
        match self {
            Self::Border { .. } => (self.inset(), 0.0),
            Self::Wells { block, well } => (block, well),
        }
    }
}

/// How wide a light list is ([`Lists::width`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ListWidth {
    /// From its text, in the layout's menu type: `text_x` + the widest label +
    /// `right_pad`, rounded up to a whole px (LM §1).
    FromText {
        /// From the outer left edge to the labels' pen, px.
        text_x: f32,
        /// From the widest label's end to the outer right edge, px.
        right_pad: f32,
    },
    /// Each list its token width, whatever its
    /// text.
    Token(ListTokens),
}

impl ListWidth {
    /// The width of a `kind` list whose widest label is `widest` px.
    #[must_use]
    pub fn of(self, kind: ListKind, widest: f32) -> f32 {
        match self {
            Self::FromText { text_x, right_pad } => (text_x + widest + right_pad).ceil(),
            Self::Token(tokens) => tokens.of(kind),
        }
    }
}

/// Which light list a list is, for its token width ([`ListWidth::Token`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListKind {
    /// A band's right-click menu.
    Band,
    /// The background menu.
    Background,
    /// The band menu's shape submenu.
    ShapeSub,
    /// The band menu's slope submenu.
    SlopeSub,
    /// The `?` menu.
    Help,
    /// The window size list.
    Size,
    /// The scaling list.
    Scaling,
    /// An analyzer setting's choice list (the `?` menu's analyzer colours list).
    Choice,
}

/// The light lists' token widths, px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ListTokens {
    /// `--sz-mn-band-w`.
    pub band: f32,
    /// `--sz-mn-bg-w`.
    pub background: f32,
    /// `--sz-mn-shape-w` (the shape submenu).
    pub shape_sub: f32,
    /// `--sz-mn-slope-sub-w`.
    pub slope_sub: f32,
    /// `--sz-mn-help-w`.
    pub help: f32,
    /// `--sz-mn-size-w`.
    pub size: f32,
    /// `--sz-mn-scale-w`.
    pub scaling: f32,
    /// `--sz-mn-choice-w`.
    pub choice: f32,
}

impl ListTokens {
    /// The width of a `kind` list.
    #[must_use]
    pub const fn of(self, kind: ListKind) -> f32 {
        match kind {
            ListKind::Band => self.band,
            ListKind::Background => self.background,
            ListKind::ShapeSub => self.shape_sub,
            ListKind::SlopeSub => self.slope_sub,
            ListKind::Help => self.help,
            ListKind::Size => self.size,
            ListKind::Scaling => self.scaling,
            ListKind::Choice => self.choice,
        }
    }
}

/// Where the right-click layer opens its menus ([`Lists::band_menu_place`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BandMenuPlace {
    /// Today's: its top-left at the pressed pixel + [`Lists::context_offset`], mirrored or pushed
    /// to stay in the window (`widgets::menu::at_point`).
    AtPoint,
    /// The three rules (`menus::context::Place::opened`): the
    /// band menu from a right press on a dot grows away from its shown box (down when the box is
    /// above the node, up when below), beside the box `box_gap` px from it when that side has no
    /// room; from the box's band-menu button `button_gap` px under the box (over it when there is
    /// no room below); the background menu at the press, flipped at the window's edges; each kept
    /// 4 px inside the window.
    AwayFromBox {
        /// From the box's side edge to the menu beside it, px.
        box_gap: f32,
        /// From the box's bottom (or top) edge to the menu its band-menu button opens, px.
        button_gap: f32,
    },
}

/// The range list's size, rows and place ([`Lists::range_list`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RangeList {
    /// Its outer size, border included.
    pub size: Size,
    /// Its own row height, px.
    pub row: f32,
    /// Its own pad.
    pub pad: ListPad,
    /// Where it hangs.
    pub place: RangeListPlace,
    /// Which of the open list and its button a press on both reaches.
    pub press_order: RangePressOrder,
}

/// Where the range list hangs ([`RangeList::place`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RangeListPlace {
    /// Today's (LM §2, §6): its outer top-left on the left end of the line under the outline
    /// `outline` px outside the range button, flipped or shifted to stay in the window
    /// (`widgets::menu::anchored_below`).
    UnderButton {
        /// Px from the button's rect to the outline the list hangs from.
        outline: f32,
    },
    /// Its right edge on the range button's right edge,
    /// its top `overlap` px above the button's bottom edge, so it slides out from under the
    /// pressed button, which is drawn over its top rows (`menus::range::Place::new`).
    UnderButtonRight {
        /// Rows of the list's top the button covers, px.
        overlap: f32,
    },
}

/// Which of the open range list and its button a press on both reaches
/// ([`RangeList::press_order`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangePressOrder {
    /// Today's: the open list's box before the button (`menus::range::Place::spot`); with the
    /// list closed the button first (`menus::range::spot_in`).
    ListFirst,
    /// N1: what is drawn on top takes the press — the button
    /// before the open list where it covers the list's top rows, open or closed.
    ButtonFirst,
}

/// The shape and slope menus' frame sizes ([`Lists::dark_frames`]); each grows upward from its
/// anchor's bottom line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DarkFrames {
    /// The shape menu's width, its outline columns included, px.
    pub shape_width: f32,
    /// The slope menu's width, its outline columns included, px.
    pub slope_width: f32,
    /// From one row's top to the next one's (a row and the line above it), px.
    pub row_pitch: f32,
}

/// A layout's parameter box ("The box's geometry" point 1): what its inside
/// is, where it sits in the window's stack, where its slope menu opens and whether it holds while
/// things move. Part a copies today's into both layouts (no pixel moves); the product's
/// rows, over-the-controls place and hold give it its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HoverBox {
    /// Its rows, cells and press areas (`param_display::geometry`).
    pub interior: BoxInterior,
    /// Its place in `SauceApp::view`'s stack (`param_display::stack_index`).
    pub layer: BoxLayer,
    /// Where a click on its slope value or ⇕ opens the slope menu
    /// (`param_display::PlacedBox::slope_anchor`).
    pub slope_menu: BoxSlopeMenu,
    /// Whether it stays where it was at the press while one of its own values is pressed (its
    /// drag) or its solo is held, placed again by the rule at the release (
    /// "While things move"; `param_display::geometry_held`).
    pub hold_while_pressed: bool,
    /// Where a click on its shape button opens the shape picker
    /// (`param_display::picker::place`).
    pub picker: BoxPicker,
    /// Where its values' typed fields open (`entry::Place::Box`).
    pub field: BoxField,
}

/// Where a box value's typed field lies on the placed box ([`HoverBox::field`]): one size for every value, the frequency's and Q's top-left from the box's top-left,
/// the gain's (and a cut's slope, in the gain's place) from the box's top-right corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxField {
    /// Every field's size, px.
    pub size: Size,
    /// The frequency field's top-left from the box's top-left.
    pub freq: Vector,
    /// The gain or slope field's top-left from the box's top-right corner (x ≤ 0).
    pub gain: Vector,
    /// The Q field's top-left from the box's top-left.
    pub q: Vector,
    /// The corner radius of a field corner that meets the box's rounded outline (the field kept
    /// inside the outline there).
    pub outline_corner: f32,
}

/// The box fields' size, px: `--sz-field-w` × `--sz-box-field-h`.
pub const BOX_FIELD_SIZE: Size = Size::new(68.0, 17.0);
/// The frequency field at box 2, 1.
pub const BOX_FIELD_FREQ: Vector = Vector::new(2.0, 1.0);
/// The gain / slope field at box w − 70, 1 (56, 1 at w 126).
pub const BOX_FIELD_GAIN: Vector = Vector::new(-70.0, 1.0);
/// The Q field at box 2, 16.
pub const BOX_FIELD_Q: Vector = Vector::new(2.0, 16.0);
/// A row-1 field's corner at the box's outline: the smallest radius that keeps the field inside
/// the box's 12 px outline corner from its 2, 1 inset — the corner circle tangent to the
/// outline's, √((12 − 2 − r)² + (12 − 1 − r)²) = 12 − r → r = 7 — where its own 5 px corner
/// (`--r-box-btn`) would pass the outline by 0.81 px (provisional, the clip's look).
pub const BOX_FIELD_OUTLINE_CORNER: f32 = 7.0;
const _: () = assert!(BOX_FIELD_SIZE.width == 68.0 && BOX_FIELD_SIZE.height == 17.0);
const _: () = assert!(BOX_FIELD_FREQ.x == 2.0 && BOX_FIELD_FREQ.y == 1.0);
const _: () = assert!(BOX_FIELD_GAIN.x == -70.0 && BOX_FIELD_GAIN.y == 1.0);
const _: () = assert!(BOX_FIELD_Q.x == 2.0 && BOX_FIELD_Q.y == 16.0);
const _: () = assert!(BOX_FIELD_OUTLINE_CORNER == 7.0);

/// Where a layout's box opens its shape picker ([`HoverBox::picker`]): above the box only when
/// the box is above its node and the picker's top row there is ≥ `min_top`; otherwise
/// below it. Either way its near row is `rows_apart` rows from the box's near row (above: its
/// bottom row the box's top row − 5; below: its top row the box's bottom row + 5), its columns
/// the box's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxPicker {
    /// Rows from the box's near outline row to the picker's near row.
    pub rows_apart: f32,
    /// The smallest top row (window px) a picker above its box may have.
    pub min_top: f32,
}

/// The inside of a layout's parameter box ([`HoverBox::interior`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxInterior {
    /// Today's: `param_display::layout::{rows, items, height, width}` (3 rows 58 px high, the
    /// width 28 + w + 53), their cells, the recessed ✕ cell as a press area, the other cells
    /// grown by `BUTTON_HIT_PAD` 2 and the outline with the pointer's tail
    /// (`param_display::input::{contains, target}`).
    Tailed,
    /// The product's: three
    /// lines w × 54, w = max(126, ⌈t₁ + t₂ + 18⌉) in the layout's box type, placed by the same
    /// rule with h 54, the button row's wells and the slope control's two press rectangles as
    /// press areas (no pad), the w × 54 rectangle its outline (no pointer's tail), no note row
    /// (`param_display::rows3`).
    Rows3,
}

/// Where a layout's parameter box sits in the window's stack ([`HoverBox::layer`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxLayer {
    /// Today's: over the graph, under the menus' shields and the band controls.
    UnderBandControls,
    /// The product's: over the band controls
    /// and the menus' shields, under the top bar, the hover panels and every menu and list. A
    /// press on it that closes a menu only closes that menu, as the shields' rule has it (the
    /// box layer keeps it: `param_display::MenuCells`).
    OverBandControls,
}

/// Where a layout's box opens its slope menu ([`HoverBox::slope_menu`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BoxSlopeMenu {
    /// Today's: the menu outline's bottom-left corner `gap` px right of the box's right outline
    /// column, level with the row under ⇕ (`param_display::input::slope_anchor`).
    BesideBox {
        /// Px between the box's right outline column and the menu's outline.
        gap: f32,
    },
    /// The product's (the box half of the slope menu's rule): the first of three
    /// places that fits — under the slope value, over it, beside the box — from the slope value's
    /// right edge and the box's rectangle, the menu's size as `menus` builds it
    /// (`menus::MenuBox::from_box`).
    ThreePlaces,
}

/// The x a layout's band panel is centred on ([`Regions::panel_x_from`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelXFrom {
    /// The selected used bands' mean node x (`panel::Model::mean_hz`): the
    /// reference's.
    SelectionMean,
    /// The shown band's node x (`panel::Model::shown`, also with several bands selected): the
    /// product's.
    ShownBand,
}

/// A layout's band-panel body as a press area ([`Regions::panel_body`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelBody {
    /// Today's hump: the border centreline polygon of the layout's [`Regions::panel_outline`],
    /// its outer edge half a pixel outside it (`panel::widget`'s `within`): the reference's. A
    /// press in a button's cell outside the hump takes no button (`on.filter(|_| inside)`).
    Hump,
    /// The drawn block, `chrome::constants::BLOCK_SIZE` from the panel origin, less its corners
    /// of radius `chrome::constants::BLOCK_RADIUS`; a press in a button's cell takes its button
    /// before the corner test, also in a cut corner: the
    /// product's.
    Block,
}

/// The border centreline polygon of a [`PanelBody::Hump`] body in a window `h` tall, centred on
/// x 0.5 ([`Regions::panel_outline`]): its outer edge lies half a pixel outside it. Two are
/// equal when they are the same builder.
#[derive(Debug, Clone, Copy)]
pub struct PanelOutline(pub fn(f32) -> Vec<Point>);

impl PartialEq for PanelOutline {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::fn_addr_eq(self.0, other.0)
    }
}

impl Eq for PanelOutline {}

/// Where a band-panel menu hangs ([`Regions::panel_shape_menu`], [`Regions::panel_slope_menu`]):
/// panel-local, as `menus::MenuBox` takes them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MenuAnchor {
    /// The outline's first and last column.
    pub outline: (f32, f32),
    /// The line under the last row: the menu grows upward from it.
    pub bottom: f32,
    /// Where it opens instead when, hung from `bottom`, its outline's top row would come within
    /// `menus::WINDOW_MARGIN` of the window's top: its outline's first column and bottom row,
    /// panel-local, then moved up or down only as far as that margin needs
    /// (the beside place). `None`: it moves down to stay in the window
    /// (`menus::MenuBox::origin`), today's.
    pub beside: Option<(f32, f32)>,
}

/// Where and how large the band panel's typed-entry field opens ([`Regions::panel_field`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldPlace {
    /// Its size, px.
    pub size: Size,
    /// A knob's field: its centre from the knob's centre.
    pub knob_offset: Vector,
    /// The slope's field: its centre from the centre of the slope button's press cell.
    pub slope_offset: Vector,
    /// The slope's field's own rectangle, panel-local (the slope well);
    /// `None`: [`FieldPlace::size`] at [`FieldPlace::slope_offset`] (the reference's).
    pub slope_rect: Option<Rectangle>,
}

/// Where the output gain's and Depth's typed fields open in the output drawer
/// ([`Regions::output_fields`]): each the field's rectangle, drawer-local, which is also where a
/// double-click opens it (the number it edits lies under it). `None`: the layout gives that
/// field no place, so it never opens (from the drawer or from the bar).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutputFields {
    /// The gain field.
    pub drawer_gain: Option<Rectangle>,
    /// The Depth field.
    pub drawer_depth: Option<Rectangle>,
}

/// Where a layout's analyzer and output panels hang ([`Regions::panels`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PanelPlace {
    /// Standing on the bottom strip's top row, the analyzer panel from its label's left ink edge,
    /// the output panel to its output-gain text's right ink edge, at the placeholder sizes
    /// (`hoverpanel::layer::panel_rect`): the reference's.
    OnBottomBar,
    /// Drawers hung from row `top` under their buttons: the analyzer drawer's right
    /// edge on its button's right edge, the output drawer's left edge on its button's left edge;
    /// each `(width, height)` px.
    Drawers {
        /// The drawers' top row (the bar's lower edge).
        top: f32,
        /// The analyzer drawer's size.
        analyzer: (f32, f32),
        /// The output drawer's size.
        output: (f32, f32),
    },
}

/// Where a layout's Help menu opens ([`Regions::help_menu`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HelpMenuPlace {
    /// Its top-left under the Help item's press rect, `menus::help::DROP_PX` below it, kept in the
    /// window (`widgets::menu::anchored_below`): the reference's.
    UnderItem,
    /// Its right edge `right_inset` px from the window's right edge and its top on row `top`,
    /// whatever its size, then kept ≥ 4 px inside the window.
    RightEdge {
        /// Px from the menu's right edge to the window's.
        right_inset: f32,
        /// The menu's top row.
        top: f32,
    },
}

/// A corner zone: `width` × `height` px against the window corner `at`, at every
/// window size. The product holds one, the grip's (the bottom-left zone is gone; a
/// layout may still hold either corner).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    /// The window corner the zone sits in.
    pub at: WindowCorner,
    /// Its columns, px.
    pub width: f32,
    /// Its rows, px.
    pub height: f32,
}

/// The window corner a [`Corner`] sits in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowCorner {
    /// The bottom-left corner.
    BottomLeft,
    /// The bottom-right corner.
    BottomRight,
}

impl Corner {
    /// The zone in `window` (whole px of the rounded window).
    #[must_use]
    pub fn rect(&self, window: Size) -> Rectangle {
        let (w, h) = (window.width.round(), window.height.round());
        let x = match self.at {
            WindowCorner::BottomLeft => 0.0,
            WindowCorner::BottomRight => w - self.width,
        };
        Rectangle::new(
            Point::new(x, h - self.height),
            Size::new(self.width, self.height),
        )
    }

    /// Whether `p` lies in the zone in `window`: its left and top edges in, its right and bottom
    /// edges out (the grip at 1187 × 712 holds columns 1166 … 1186 × rows 690 … 711, so a press
    /// at x 1165 is the display's: the plot's on rows 690 … 697, the strip's on 698 … 711).
    #[must_use]
    pub fn holds(&self, window: Size, p: Point) -> bool {
        let r = self.rect(window);
        (r.x..r.x + r.width).contains(&p.x) && (r.y..r.y + r.height).contains(&p.y)
    }
}

impl Regions {
    /// The plug-in's layout: the
    /// plot 0, 25, W, H − 25 — under the top bar's 25 rows, down to the window's bottom edge
    /// — and the two sides over it (A2P-02): the level side at the left edge (the meter's tracks
    /// at x 6 and 15, rows 75 … H − 27; the readout block x 1 … 31 × 58 … 73 with its 18 × 7 press
    /// at 9, 61; the analyzer labels' edge x 59) and the gain side at the right edge (the range
    /// button from W − 53; the gain labels' right ink column W − 27, their edge W − 26, each label
    /// centred on its dB row); the readout's floor the reference tracks'. Part a2: the bar's table B1
    /// (`bar::layout::ITEMS`) on one strip of the window's top `BAR_HEIGHT` rows, which takes every
    /// press there (the bar's strip), its text caps from row 8 (provisional); the grip's
    /// corner zone: W − 21 … W − 1 × H − 22 … H − 1 (no corner on the left
    /// any more). The text from the constants the drawing reads. Part c:
    /// the analyzer and output drawers hung from the bar under their buttons and the
    /// Help menu's right edge W − 4, top row 27.
    pub const PRODUCT: Regions = Regions {
        plot_top: 25.0,
        plot_bottom_inset: 0.0,
        // A2P-02: the level side at the plot's left edge — the groove x 4 … 25,
        // the tracks x 6 … 14 and 15 … 23 (mono 10 … 18), rows 75 … H − 27; the readout block
        // 1, 58, 30 × 15 (drawn only) with the function's 18 × 7 press at 9, 61; the analyzer
        // labels' ink column 58 (edge 59) — and the gain side at its right edge: the range button
        // from W − 53, the gain labels' ink column W − 27 (edge W − 26). No meter strip: the
        // meter takes no press.
        sides: Sides {
            meter_x: 4.0,
            track_x: [6.0, 15.0],
            mono_track_x: 10.0,
            track_top: 50.0,
            track_bottom_above_plot_bottom: 26.0,
            readout_block: (1.0, 58.0, 30.0, 15.0),
            readout_press: (9.0, 61.0),
            anlz_label_right: 58.0,
            range_button_x_from_right: 53.0,
            db_label_right_from_right: 27.0,
            label_centre_above_line: 0.0,
            // The peak readout's floor, a behaviour value: the measured track rows (50 … 683 at
            // 1187 × 712: 50 below the plot's top, the bottom edge 3 above its bottom) on this
            // plot, which has the measured plot's height (H − 25) — the readings of the reference tracks'
            // floor at every window, range and view (`regions/isolate_product_tests.rs`).
            readout_floor: ReadoutFloor::TrackSpan {
                track_top: 50.0,
                track_bottom_above_plot_bottom: 3.0,
            },
        },
        text: TextMeasure {
            box_face: theme::PARAM_DISPLAY_FONT,
            box_px: theme::PARAM_DISPLAY_TEXT_PX,
            field_cap_rows: param_box::CAP_ROWS,
            menu_face: menu::TEXT_FONT,
            menu_px: menu::TEXT_SIZE,
            readout_face: readout::FACE,
            readout_px: readout::STYLE.size,
            label_face: readout::LABEL_FACE,
            label_px: scales::FREQ_LABEL.size,
            preset_face: bar_draw::TEXT_FACE,
            preset_px: bar_draw::TEXT_PX,
        },
        bar: BarRegions {
            items: &bar::ITEMS,
            capture: Capture::TopStrip { rows: BAR_HEIGHT },
            text_cap_top: 9.0,
        },
        corners: &[Corner {
            at: WindowCorner::BottomRight,
            width: 21.0,
            height: 22.0,
        }],
        panels: PanelPlace::Drawers {
            top: drawer::DRAWER_TOP,
            analyzer: drawer::ANALYZER_DRAWER_SIZE,
            output: drawer::OUTPUT_DRAWER_SIZE,
        },
        help_menu: HelpMenuPlace::RightEdge {
            right_inset: help::RIGHT_INSET_PX,
            top: help::TOP_PX,
        },
        // The band controls (a2): today's, from the constants today's code reads, so
        // nothing moves until the block (top, clamps, x, body), the cells (cells, knob centres,
        // menus) and the field give the product its own.
        // c1: the block's top H − 157, its left clamp(round(x_n − 220.5), 64, W − 487)
        // from the shown band's node x_n, its body the block less its r 18 corners; the left
        // clamp 64 keeps the block 2.5 px clear of the analyzer plates (A2P-02).
        panel_top_up: 157.0,
        panel_x_clamps: (64.0, 487.0),
        // The dynamics section: the block 793 wide, its left at most W − 46 − 793.
        panel_wing: crate::chrome::constants::DYN_WING_W,
        panel_x_from: PanelXFrom::ShownBand,
        panel_body: PanelBody::Block,
        panel_outline: None,
        // c2: the block's seven press cells; the knob centres on the 50 px discs
        // at (60, 56), (184, 56), (308, 56), on pixel corners (each press disc the knob widget's,
        // unchanged); the labels at the disc's origin + (57, 7).
        panel_cells: &panel_buttons::BLOCK_CELLS,
        panel_knob_centres: [
            Vector::new(85.0, 81.0),
            Vector::new(85.0 + panel_place::KNOB_DX, 81.0),
            Vector::new(85.0 + 2.0 * panel_place::KNOB_DX, 81.0),
        ],
        // The bare point (moved with the block): a bare
        // block pixel in the 8 px inset the block keeps free of every part, its centre 3.0 px
        // inside the edge stroke (x 439.5 … 441).
        panel_bare_point: Vector::new(436.0, 63.0),
        // c2: both menus open upward, their outline's bottom row on block y 3 (its lower
        // edge at y 4), the shape menu from block x 88, the slope menu from block x 219, at the
        // list form's widths (150, 120); where the slope menu's top
        // would pass the window's 4 px margin it opens beside its button instead — from block
        // x 320, its bottom row level with the button's, y 32 (its lower edge at y 33).
        panel_shape_menu: MenuAnchor {
            outline: (88.0, 237.0),
            bottom: 3.0,
            beside: None,
        },
        panel_slope_menu: MenuAnchor {
            outline: (219.0, 338.0),
            bottom: 3.0,
            beside: Some((320.0, 32.0)),
        },
        // c6 (the field's place): a knob's field 68 × 21 at the disc's origin + (52, 19)
        // — block 112, 75 · 236, 75 · 360, 75 —, over its value line; the slope's field the
        // slope well's rectangle, block 223, 9, 80, 24. The value lines' line boxes at
        // the disc's origin + (57, 23): block 117, 79 · 241, 79 · 365, 79.
        panel_field: FieldPlace {
            size: Size::new(field::BLOCK_FIELD_WIDTH, field::BLOCK_FIELD_HEIGHT),
            knob_offset: field::BLOCK_KNOB_FIELD_OFFSET,
            slope_offset: Vector::new(0.0, 0.0),
            slope_rect: Some(Rectangle {
                x: panel_constants::WELL_SLOPE[0],
                y: panel_constants::WELL_SLOPE[1],
                width: panel_constants::WELL_SLOPE[2],
                height: panel_constants::WELL_SLOPE[3],
            }),
        },
        // The output fields: the gain field at 60, 27, 68 × 21 (the drawers' design: its
        // typed field over the knob's value line); the Depth field at 65, 64, 68 × 17 over the
        // Depth value, clear of the slider (the user's call). The bar has no field: its
        // numbers open the drawer's.
        output_fields: OutputFields {
            drawer_gain: Some(Rectangle {
                x: drawer::GAIN_FIELD_AREA.0,
                y: drawer::GAIN_FIELD_AREA.1,
                width: drawer::GAIN_FIELD_AREA.2,
                height: drawer::GAIN_FIELD_AREA.3,
            }),
            drawer_depth: Some(Rectangle {
                x: drawer::DEPTH_FIELD_AREA.0,
                y: drawer::DEPTH_FIELD_AREA.1,
                width: drawer::DEPTH_FIELD_AREA.2,
                height: drawer::DEPTH_FIELD_AREA.3,
            }),
        },
        // The parameter box: the product's three rows, over the band controls (b2:
        // the box's rule), its slope menu in the three places and held while one of its
        // values is dragged or its solo held (b3: "While things move").
        hover_box: HoverBox {
            interior: BoxInterior::Rows3,
            layer: BoxLayer::OverBandControls,
            slope_menu: BoxSlopeMenu::ThreePlaces,
            hold_while_pressed: true,
            // The picker: `PICK_OFF` clear rows from the box, so rows t − 50 … t − 5 above,
            // else from the box's last row + 5; above only with its top row `PICK_OFF` under
            // the bar's (t ≥ 79).
            picker: BoxPicker {
                rows_apart: param_box::PICK_OFF + 1.0,
                min_top: BAR_HEIGHT + param_box::PICK_OFF,
            },
            // The box's typed fields: 68 × 17 at box 2, 1 · w − 70, 1 · 2, 16.
            field: BoxField {
                size: BOX_FIELD_SIZE,
                freq: BOX_FIELD_FREQ,
                gain: BOX_FIELD_GAIN,
                q: BOX_FIELD_Q,
                outline_corner: BOX_FIELD_OUTLINE_CORNER,
            },
        },
        // The menus and lists: part b gives the product the list form:
        // 21 px rows, a 4 px block pad and a 2 px well pad, wells 4 apart (a separator
        // spans a well's bottom pad, the gap and the next well's top pad), token widths; part c
        // their places (at the press with no offset, the box's three rules; a
        // submenu 2 px beside its parent block); part d1 the range list (`range_menu::LIST`);
        // d2 the shape and slope menus in the list form, 150 and 120 wide at the 21 px row
        // (`menus::frame_on`).
        lists: Lists {
            row: list::FORM.row,
            pad: list::FORM.pad,
            separator: list::FORM.separator,
            width: list::FORM.width,
            submenu_gap: list::FORM.submenu_gap,
            context_offset: Vector::ZERO,
            band_menu_place: BandMenuPlace::AwayFromBox {
                box_gap: context_menu::BOX_GAP_PX,
                button_gap: context_menu::BUTTON_GAP_PX,
            },
            range_list: range_menu::LIST,
            dark_frames: DarkFrames {
                shape_width: list::MN_SHAPE_W,
                slope_width: list::MN_SLOPE_W,
                row_pitch: list::LIST_ROW,
            },
        },
    };
}

const _: () = assert!(Regions::PRODUCT.plot_top + Regions::PRODUCT.plot_bottom_inset == 25.0);
// The picker 5 rows from its box and above it only from row 29 (the slice's numbers).
const _: () = assert!(
    Regions::PRODUCT.hover_box.picker.rows_apart == 5.0
        && Regions::PRODUCT.hover_box.picker.min_top == 29.0
);

// A dark menu's outline runs from its anchor's first column over its frame's width
// (`menus::frame_on`): in each layout the anchor's last column agrees with that width, so the
// anchor and the frame never disagree about where the outline ends.
const _: () = assert!(frames_meet_anchors(&Regions::PRODUCT));

// A hump body has its outline and a block body none, in each layout (the reference's in
// `second_layout`).
const _: () = assert!(body_has_its_outline(&Regions::PRODUCT));

/// Whether the band panel's body of `regions` has an outline exactly when it is a
/// [`PanelBody::Hump`].
pub(crate) const fn body_has_its_outline(regions: &Regions) -> bool {
    matches!(regions.panel_body, PanelBody::Hump) == regions.panel_outline.is_some()
}

/// Whether `regions`' dark frames end on their anchors' last columns.
pub(crate) const fn frames_meet_anchors(regions: &Regions) -> bool {
    let (shape, slope) = (regions.panel_shape_menu, regions.panel_slope_menu);
    let f = regions.lists.dark_frames;
    shape.outline.1 == shape.outline.0 + f.shape_width - 1.0
        && slope.outline.1 == slope.outline.0 + f.slope_width - 1.0
}

// Part c's anchors: the drawers hang from the bar's lower
// edge, 236 × 166 and 137 × 181; the Help menu's right edge W − 4, its top row 27 (2 px under the
// bar). Pinned so a change is a slice revision.
const _: () = assert!(matches!(
    Regions::PRODUCT.panels,
    PanelPlace::Drawers { top, analyzer, output }
        if top == 25.0 && top == BAR_HEIGHT
            && analyzer.0 == 236.0 && analyzer.1 == 166.0
            && output.0 == 137.0 && output.1 == 181.0
));
const _: () = assert!(matches!(
    Regions::PRODUCT.help_menu,
    HelpMenuPlace::RightEdge { right_inset, top } if right_inset == 4.0 && top == 27.0
));

// The product's strip is the plot's top (0, 0, W, 25 over the plot from row 25), and its
// text cap row and corner are the bar table's (the grip 21 × 22; the light / dark
// corner is gone): provisional look values of the slice, pinned so a change is a
// slice revision.
const _: () = assert!(
    matches!(Regions::PRODUCT.bar.capture, Capture::TopStrip { rows } if rows == 25.0)
        && Regions::PRODUCT.plot_top == 25.0
        && Regions::PRODUCT.bar.text_cap_top == 9.0
);
const _: () = assert!(
    Regions::PRODUCT.corners.len() == 1
        && matches!(Regions::PRODUCT.corners[0].at, WindowCorner::BottomRight)
        && Regions::PRODUCT.corners[0].width == 21.0
        && Regions::PRODUCT.corners[0].height == 22.0
);

// The product's two sides (A2P-02) — the level side: the groove x 4 … 25 (the
// tracks' span 6 … 23 outset by the 2 px pad), the tracks 8 wide at x 6 and 15 (gap 1), mono at
// x 10, rows 75 … H − 27; the readout block 1, 58, 30 × 15 and its press at 9, 61 (the block's
// + 8 / + 3); the analyzer labels' ink column 58 — and the gain side: the range button from
// W − 53, the gain labels' ink column W − 27, each on its dB row. Look values of the slice, pinned
// so a change is a slice revision, not a tweak (`level_side_and_gain_side` pins the
// places in px).
const _: () = {
    let s = Regions::PRODUCT.sides;
    assert!(s.meter_x == 4.0 && s.track_x[0] == 6.0 && s.track_x[1] == 15.0);
    assert!(s.meter_x == s.track_x[0] - layout::METER_GROOVE_PAD);
    assert!(s.mono_track_x == 10.0);
    assert!(Regions::PRODUCT.plot_top + s.track_top == 75.0);
    assert!(Regions::PRODUCT.plot_bottom_inset + s.track_bottom_above_plot_bottom == 26.0);
    assert!(s.readout_block.0 == 1.0 && s.readout_block.1 == 58.0);
    assert!(s.readout_block.2 == layout::METER_READOUT_BLOCK_W);
    assert!(s.readout_block.3 == layout::METER_READOUT_BLOCK_H);
    assert!(s.readout_press.0 == s.readout_block.0 + 8.0);
    assert!(s.readout_press.1 == s.readout_block.1 + 3.0);
    assert!(s.anlz_label_right == 58.0);
    assert!(s.range_button_x_from_right == 53.0 && s.db_label_right_from_right == 27.0);
    assert!(s.label_centre_above_line == 0.0);
};
// The band controls' clamps: the left 64, the right W − 487.
const _: () = assert!(
    Regions::PRODUCT.panel_x_clamps.0 == 64.0 && Regions::PRODUCT.panel_x_clamps.1 == 487.0
);
// While dynamic the right clamp is W − 46 − 793.
const _: () = assert!(Regions::PRODUCT.panel_x_clamps.1 + Regions::PRODUCT.panel_wing == 839.0);
// The box's `Limits` cast the plot's `f64` edges to `f32` (`param_display::draw::limits`): exact
// while each edge is an `f32` window size less whole px, so both layouts' placement fields are
// whole numbers (B0's diff review, item 4; `regions/tests.rs` holds the same for both).
const _: () = assert!(whole(Regions::PRODUCT.plot_top));
const _: () = assert!(whole(Regions::PRODUCT.plot_bottom_inset));
// `graph::interaction::lasso`'s clamp needs ordered bounds (`f64::clamp` panics otherwise): both
// layouts keep at least 1 plot row at the smallest window (B0's diff review, item 5; the plot's
// columns are the window's, `PLOT_LEFT` / `PLOT_RIGHT_FROM_RIGHT` 0).
const _: () = assert!(plot_rows_at_min(&Regions::PRODUCT) >= 1.0);

/// Whether `v` is a whole number of px (a `const` `fract() == 0.0` for the pins above).
pub(crate) const fn whole(v: f64) -> bool {
    v == (v as i64) as f64
}

/// The plot rows `regions` leave at the smallest window (`window::MIN_UI_SIZE`).
pub(crate) const fn plot_rows_at_min(regions: &Regions) -> f64 {
    crate::window::MIN_UI_SIZE.height - regions.plot_top - regions.plot_bottom_inset
}

/// The two sides over the plot (A2P-02): part a0 the readout's floor; the level side at the
/// plot's left edge — the meter's drawn tracks (what draws them, the meter's rows and floor and the
/// curves' edge fade read), its readout block and press, the analyzer labels — and the gain side at
/// its right edge — the range button and the gain labels. The meter takes no press.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sides {
    /// The meter groove's left column, px right of the plot's left edge (its tracks' span outset by
    /// [`graph::layout::constants::METER_GROOVE_PAD`]: `track_x[0]` − the pad).
    ///
    /// [`graph::layout::constants::METER_GROOVE_PAD`]: layout::METER_GROOVE_PAD
    pub meter_x: f64,
    /// The meter's two drawn tracks' left columns, left track then right, px right of the plot's
    /// left edge (each [`graph::layout::constants::METER_TRACK_WIDTH`] wide, border included).
    ///
    /// [`graph::layout::constants::METER_TRACK_WIDTH`]: layout::METER_TRACK_WIDTH
    pub track_x: [f64; 2],
    /// A mono instance's one track's left column, px right of the plot's left edge (the stereo
    /// tracks' rows and width).
    pub mono_track_x: f64,
    /// The tracks' top row, px below the plot's top.
    pub track_top: f64,
    /// The tracks' bottom edge (their last row + 1), px above the plot's bottom edge.
    pub track_bottom_above_plot_bottom: f64,
    /// The peak readout's drawn block (x, y, width, height), canvas px from the window's top-left
    /// corner: drawn only, it takes no press.
    pub readout_block: (f64, f64, f64, f64),
    /// The peak readout's press (the function's
    /// [`graph::layout::constants::METER_READOUT_SIZE`]): its top-left corner, canvas px.
    ///
    /// [`graph::layout::constants::METER_READOUT_SIZE`]: layout::METER_READOUT_SIZE
    pub readout_press: (f64, f64),
    /// The analyzer (gray) labels' right ink column, px right of the plot's left edge (their edge
    /// one column right of it).
    pub anlz_label_right: f64,
    /// The range button's left column, px left of the plot's right edge.
    pub range_button_x_from_right: f64,
    /// The gain (yellow) labels' right ink column, px left of the plot's right edge.
    pub db_label_right_from_right: f64,
    /// How far above its dB row each gain label's box is centred, px.
    pub label_centre_above_line: f64,
    /// Which floor the peak readout judges a level against ([`Regions::readout_floor_db`]).
    pub readout_floor: ReadoutFloor,
}

/// Which floor the peak readout keeps (the slice's section item 2): the floor is
/// a behaviour value, so a layout whose meter tracks are shorter than the measured ones keeps
/// the measured readout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReadoutFloor {
    /// The floor of this layout's own tracks: the bars' floor (the reference: today's).
    Tracks,
    /// The floor of a track on these regions' own plot, `track_top` px below its top to
    /// `track_bottom_above_plot_bottom` px above its bottom edge, never above the bars' floor
    /// (the product: the measured track rows on a plot of the measured height).
    TrackSpan {
        /// The span's top row (the track's border), px below the plot's top.
        track_top: f64,
        /// The span's bottom edge (its last row + 1), px above the plot's bottom edge.
        track_bottom_above_plot_bottom: f64,
    },
    /// The floor of `regions`' tracks at the same window, drawn range, view and analyzer range,
    /// never above this layout's bars' floor: for the tests that compare
    /// [`ReadoutFloor::TrackSpan`] with another layout's tracks.
    #[cfg(test)]
    TracksOf(&'static Regions),
}

impl Regions {
    /// The peak readout's floor, dBFS, in a `window`-sized display on these regions at the drawn
    /// `range`, `view` and `analyzer` range: a level at or below it leaves the
    /// readout as it is. [`ReadoutFloor::Tracks`]: the bars' floor (`crate::meter::floor_db` of
    /// these regions' layout); [`ReadoutFloor::TrackSpan`]: the lower of that and the floor of
    /// the span's track in the same display (`graph::geometry::track_span_floor_db`).
    #[must_use]
    pub fn readout_floor_db(
        &'static self,
        window: iced::Size,
        range: crate::backend::DisplayRange,
        view: crate::graph::layout::FreqView,
        analyzer: crate::backend::AnalyzerRange,
    ) -> f32 {
        let layout = crate::graph::layout::Layout::new(window, self, range, view)
            .with_analyzer_range(analyzer);
        let bars = crate::meter::floor_db(&layout);
        match self.sides.readout_floor {
            ReadoutFloor::Tracks => bars,
            ReadoutFloor::TrackSpan {
                track_top,
                track_bottom_above_plot_bottom,
            } => bars.min(crate::graph::geometry::track_span_floor_db(
                &layout,
                track_top,
                track_bottom_above_plot_bottom,
            ) as f32),
            #[cfg(test)]
            ReadoutFloor::TracksOf(regions) => {
                let other = crate::graph::layout::Layout::new(window, regions, range, view);
                bars.min(crate::meter::floor_db(&other.with_analyzer_range(analyzer)))
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod isolate_product_tests;
#[cfg(test)]
mod tests;
