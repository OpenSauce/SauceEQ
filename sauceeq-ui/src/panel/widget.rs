//! The panel layer: body, labels and the buttons (one `canvas::Cache`) and the three [`Knob`]s at
//! their [`placement`] centres, each drawing its own dimmed or bypassed form.
//! The cache is drawn at a fixed anchor and translated to the panel centre,
//! so a panel following a dragged node regenerates nothing; it clears when what the buttons show,
//! the accent or the dims change (and by itself on a resize).
//!
//! **Events** ([`Buttons::route`]): presses, wheel and moves inside the body + hump outline
//! are captured (a click on the panel never reaches the display), and so is the release of a
//! captured press; the rest passes through. While a press that began outside is held the panel
//! is transparent, so a node drag passes over it. [`Buttons::route_button`] pairs the buttons'
//! presses and releases: a press in a button's hit rect ([`b::hit`]) goes to no knob; a left
//! release in the rect the left press landed in is a click, [`Message::PanelButton`]; ⏻ acts on
//! its press, [`Message::PanelPress`], and a press of it ending off it is [`Message::PanelCancel`]
//! ([`ButtonEvent`]). A wheel on the slope text reaches no knob: it is
//! [`Message::PanelSlopeWheel`] ([`Buttons::slope_notches`], [`slope_wheel`]). The
//! knobs see the other events; their messages become [`Message::Panel`] with the window size.
//! The mouse interaction stays `None`, so iced's `Stack` keeps the cursor live for the display
//! beneath.

use std::cell::Cell;
use std::time::Instant;

use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell};
use iced::alignment::Vertical;
use iced::widget::canvas::{self, Frame, Path, Text};
use iced::widget::text::{Alignment, LineHeight};
use iced::{Color, Element, Event, Length, Pixels, Point, Rectangle, Renderer, Size};
use iced::{Theme, Vector, mouse};
use sauceeq_dsp::band::{BandId, BandParams, Shape, Slope};
use sauceeq_dsp::units::format::{format_frequency, format_gain, format_q, format_slope};
use sauceeq_dsp::units::{gain, q};

use super::buttons::{self as b, PanelButton};
use super::constants as k;
use super::dynamics::wells;
use super::fade::{ink, solid_ink};
use super::placement::{self, BASE_DIAMETER};
use super::{Dims, KnobId, Model, dynamics, gesture};
use crate::app::Message;
use crate::chrome::constants::{BLOCK_RADIUS, BLOCK_SIZE};
use crate::chrome::draw::{alpha, mix};
use crate::chrome::{self, geometry as cg};
use crate::glyphs::{self, StrokeRule};
use crate::graph::draw::scales::CAP_HEIGHT_EM;
use crate::graph::interaction::Action;
use crate::graph::layout::Layout as DisplayLayout;
use crate::knob::widget::{Dimmed, LABEL_PX, label_colour};
use crate::knob::{ArcOrigin, Knob, KnobAction, KnobOutput};
use crate::menus::MenuKind;
use crate::model::EqState;
use crate::param_display::edit;
use crate::regions::{PanelBody, PanelOutline, PanelXFrom, Regions};
use crate::theme;
use crate::theme::panel::TEXT_KEEP;
use crate::widgets::drag_value;

/// Knob label cap height, rows: `--fs-label` 10.5 px.
pub const LABEL_ROWS: f32 = 10.5 * CAP_HEIGHT_EM;
/// Marker ("0 dB", "1") cap height, rows: 10.5 px. No marker is drawn
/// now (the knob's default dot); the theme's type-size test
/// still pins it.
pub const MARKER_ROWS: f32 = 10.5 * CAP_HEIGHT_EM;

const _: () = assert!(TEXT_KEEP == 0.51);

type KnobMsg = (KnobId, KnobOutput);

/// The panel layer; without a model it draws and captures nothing.
pub struct Panel {
    model: Option<Model>,
    knobs: Vec<Element<'static, KnobMsg>>,
    /// The app's layout: the display the panel's centre is read on.
    regions: &'static Regions,
    /// The fade value the block is drawn at: 0 gone … 1 shown ([`Panel::faded`]).
    fade: f32,
    /// The block is drawn only: it takes no input ([`Panel::drawn_only`]).
    drawn_only: bool,
    /// The block widened or narrowed a moment ago ([`Panel::settling`]).
    settling: bool,
    /// The shown band's live dynamics values ([`Panel::live`]).
    live: dynamics::live::Live,
}

impl Panel {
    /// The panel showing `model` on `regions`.
    #[must_use]
    pub fn new(model: Option<Model>, regions: &'static Regions) -> Self {
        let knobs = model.map_or_else(Vec::new, |m| {
            KnobId::ALL.map(|k| knob(k, &m, regions, 1.0)).into()
        });
        Self {
            model,
            knobs,
            regions,
            fade: 1.0,
            drawn_only: false,
            settling: false,
            live: dynamics::live::Live::default(),
        }
    }

    /// The panel with the shown band's live dynamics values: the section's bars and live line.
    #[must_use]
    pub fn live(mut self, live: dynamics::live::Live) -> Self {
        self.live = live;
        self
    }

    /// The panel while its block settles after widening or narrowing under the pointer
    /// (`settling`, timed by the app on its frame clock): a press on the block is taken and does
    /// nothing; presses elsewhere pass as ever.
    #[must_use]
    pub fn settling(mut self, settling: bool) -> Self {
        self.settling = settling;
        self
    }

    /// The panel drawn at the fade value `fade` (`super::fade`): every pad of the block — the
    /// ground and its edge, the wells, number block and chips, the knobs' discs and arcs, the
    /// dynamics section's live bars — and the ink straight on the ground (labels, value lines,
    /// the live line) at its own alpha × `fade`, one part at a time (no group-opacity layer); the
    /// ink on a pad (number, glyphs, words, knob marks) solid, in the colour one layer fading
    /// over the plot ground gives it (`super::fade::solid`). At 0 (or below) nothing of the
    /// block is drawn; at 1 (or above) the block exactly as unfaded.
    /// Drawing only: what the block takes is [`Panel::drawn_only`]'s.
    #[must_use]
    pub fn faded(mut self, fade: f32) -> Self {
        self.fade = fade;
        if let Some(m) = self.model {
            let regions = self.regions;
            self.knobs = KnobId::ALL.map(|k| knob(k, &m, regions, fade)).into();
        }
        self
    }

    /// The panel drawn only (`drawn_only`: a leaving block, holding or fading out): it takes no
    /// press, release, wheel or pointer tint, and every event passes to the display beneath; it
    /// keeps track of the buttons held, so a press made meanwhile passes on through it as one
    /// that began outside.
    #[must_use]
    pub fn drawn_only(mut self, drawn_only: bool) -> Self {
        self.drawn_only = drawn_only;
        self
    }

    /// Panel centre x in a `size` window, if shown.
    fn centre(&self, size: Size) -> Option<f32> {
        centre(&self.model?, size, self.regions)
    }

    /// The panel button under `at` ([`cell_at`]) for the panel centred on `centre` in a window
    /// `h` tall, and the block's width.
    fn cell_under(
        &self,
        centre: Option<f32>,
        at: Option<Point>,
        h: f32,
    ) -> (Option<PanelButton>, f32) {
        let Some(m) = self.model else {
            return (None, BLOCK_SIZE.0);
        };
        let on = centre
            .zip(at)
            .and_then(|(c, p)| cell_at(&m, self.regions, p, origin_at(c, h, self.regions)));
        (on, dynamics::block_width(&m, self.regions))
    }

    /// The steps' and wells' pointer look ([`button_lit`]) with `buttons` and the pointer on the
    /// button `on`, on a layout that draws them (the block body; none on the reference's hump);
    /// none on the slope well while it is dimmed (Even Tilt).
    fn lit(&self, buttons: &Buttons, on: Option<PanelButton>) -> Option<Lit> {
        let m = self.model?;
        let slope = m.dims.slope;
        // The Dynamic switch and the section's switches dim while the section is inactive.
        let dyn_dimmed = |b: PanelButton| {
            dynamics::inactive(&m)
                && matches!(
                    b,
                    PanelButton::Dynamic
                        | PanelButton::Auto
                        | PanelButton::DetectorBand
                        | PanelButton::DetectorFree
                        | PanelButton::SourceInput
                        | PanelButton::SourceSidechain
                )
        };
        (self.regions.panel_body == PanelBody::Block)
            .then(|| button_lit(buttons, m.menu, on, link_dimmed(&m)))
            .flatten()
            .filter(|l| !(slope && l.button() == PanelButton::Slope) && !dyn_dimmed(l.button()))
    }
}

/// Centre x of the panel showing `m` in a `size` window on `regions`, if it fits: the x its
/// [`Regions::panel_x_from`] names, snapped and clamped by its [`Regions::panel_x_clamps`].
#[must_use]
pub fn centre(m: &Model, size: Size, regions: &'static Regions) -> Option<f32> {
    if !placement::fits(size) {
        return None;
    }
    let hz = match regions.panel_x_from {
        PanelXFrom::SelectionMean => m.mean_hz,
        PanelXFrom::ShownBand => m.shown.freq_hz,
    };
    let x = DisplayLayout::new(size, regions, m.range, m.view).x_of_freq(hz);
    // The wider block keeps its right edge W − clamp: the right clamp moves left by the wing
    // of the width it is placed by (held at the switch's press: the width before it).
    let (lo, hi) = regions.panel_x_clamps;
    let wing = dynamics::place_width(m, regions) - BLOCK_SIZE.0;
    Some(placement::centre_x_in(x, size.width, (lo, hi + wing)))
}

/// The panel button under `p` for the panel showing `m` at origin `o` on `regions`: the
/// layout's cells ([`Regions::panel_cells`]), then the dynamics section's while it is open.
#[must_use]
pub fn cell_at(m: &Model, regions: &Regions, p: Point, o: Point) -> Option<PanelButton> {
    b::hit_in(regions.panel_cells, p, o.x, o.y).or_else(|| {
        dynamics::open_on(m, regions)
            .then(|| dynamics::hit(p, o))
            .flatten()
    })
}

/// Whether the product's block of the panel showing `m` in a `size` window on `regions` takes a
/// press at `p` ([`block_takes_within`] at the block's width, [`dynamics::block_width`]).
#[must_use]
pub fn body_takes(m: &Model, size: Size, regions: &'static Regions, p: Point) -> bool {
    let Some(o) = origin(m, size, regions) else {
        return false;
    };
    let w = dynamics::block_width(m, regions);
    block_takes_within(o, p, cell_at(m, regions, p, o), w)
}

/// The panel origin P in a `size` window on `regions`: its left border column (x) and top border
/// row (y), the cell every button and menu offset is measured from.
#[must_use]
pub fn origin(m: &Model, size: Size, regions: &'static Regions) -> Option<Point> {
    Some(origin_at(centre(m, size, regions)?, size.height, regions))
}

/// The panel origin P for the panel centred on `c` in a window `h` tall on `regions`.
fn origin_at(c: f32, h: f32, regions: &Regions) -> Point {
    let left = placement::border_columns(c).0;
    Point::new(left, b::top_row_on(h, regions))
}

/// One knob; its label is the panel's (SemiBold, measured rows, dimming). The hover readout
///  is not wired yet, so no value format is set. Its value area is where its typed field opens
/// on `regions` (`entry::value_area`), from the knob's top-left.
fn knob(id: KnobId, m: &Model, regions: &Regions, fade: f32) -> Element<'static, KnobMsg> {
    let value = gesture::normalised(id, &m.shown);
    let origin = match id {
        KnobId::Freq => ArcOrigin::Min,
        KnobId::Gain => ArcOrigin::Default(gain::db_to_normalized(0.0)),
        KnobId::Q => ArcOrigin::Default(q::q_to_normalized(q::Q_DEFAULT)),
    };
    Knob::new("", value, move |o| (id, o))
        .size(id.size(), BASE_DIAMETER)
        .accent(m.accent)
        .dimmed(dimmed(id, m))
        .bypassed(m.dims.bypassed)
        .ground(ground(m))
        .arc_origin(origin)
        .faded(fade)
        .value_area(crate::entry::value_area(regions, id) + (id.geometry().centre - Point::ORIGIN))
        .into()
}

/// How knob `id` shows it is unavailable: *which* knob dims is `Dims::of`'s
/// (function); the form the dimmed rule gives each case — (a) a gainless
/// shape's gain, (b) Q at 0 or 6 dB/oct, (c) Q of Brickwall and Even Tilt.
fn dimmed(id: KnobId, m: &Model) -> Dimmed {
    match id {
        KnobId::Gain if m.dims.gain => Dimmed::NoValue,
        KnobId::Q if m.dims.q => {
            let whole =
                m.shown.shape == Shape::FlatTilt || m.shown.slope.quantised() == Slope::Brickwall;
            if whole { Dimmed::Whole } else { Dimmed::Marks }
        }
        KnobId::Freq | KnobId::Gain | KnobId::Q => Dimmed::No,
    }
}

/// The block's accent for `m`: the shown band's pop, `BAND_MULTI_POP` for a
/// multi-selection, read from the palette while drawing.
fn tint(m: &Model) -> Color {
    let palette = theme::palette();
    if m.multi {
        palette.band_multi_pop
    } else {
        palette.band_pop(m.band.index())
    }
}

/// The block's one flat colour: the palette's `panel_bg` (`--bc-bg`) with
/// [`tint`] at the palette's `panel_tint` (`--bc-tint-op`: dark 0.14, light 0), that α ×
/// `--op-dim` ([`theme::DIM`]) while the shown band is bypassed. The block is filled with it
/// (`chrome::draw_block`) and a dimmed knob's faded ground is drawn over it.
pub(crate) fn ground(m: &Model) -> Color {
    let palette = theme::palette();
    let a = palette.panel_tint * if m.dims.bypassed { theme::DIM } else { 1.0 };
    mix(palette.panel_bg, tint(m), a)
}

/// Whether the product's block body takes a press at `p`,
/// the block's top-left pixel at `o` and `on` the button cell under `p`: inside the
/// block's rectangle (`BLOCK_SIZE`) and either in a cell — the cells are routed before the
/// corner test, so a press in a cell takes its button also in the block's cut corner — or inside
/// the corners of radius `BLOCK_RADIUS`.
#[must_use]
pub fn block_takes(o: Point, p: Point, on: Option<PanelButton>) -> bool {
    block_takes_within(o, p, on, BLOCK_SIZE.0)
}

/// [`block_takes`] for a block `w` wide (793 while the shown band is dynamic).
#[must_use]
pub fn block_takes_within(o: Point, p: Point, on: Option<PanelButton>, w: f32) -> bool {
    let (h, r) = (BLOCK_SIZE.1, BLOCK_RADIUS);
    let (x, y) = (p.x - o.x, p.y - o.y);
    if !((0.0..w).contains(&x) && (0.0..h).contains(&y)) {
        return false;
    }
    let (cx, cy) = (x.clamp(r, w - r), y.clamp(r, h - r));
    on.is_some() || (x - cx).hypot(y - cy) <= r
}

/// The mouse buttons the panel captured (and owes the release of), those that went past it,
/// and the panel button the left press landed on; the slope text's wheel remainder
/// ([`Buttons::slope_steps`]).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Buttons {
    taken: u8,
    passed: u8,
    pressed: Option<PanelButton>,
    slope_carry: edit::SlopeCarry<BandId>,
}

/// A step's or well's pointer look (one rule for the steps and wells): the tint over it at `--op-well-hover` while pointed at, at `--op-well-press` while
/// pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lit {
    /// The pointer on the button, no menu open and no press held.
    Pointed(PanelButton),
    /// The left press that landed on the button held, the pointer on it.
    Pressed(PanelButton),
}

impl Lit {
    /// The button it lights.
    #[must_use]
    pub fn button(self) -> PanelButton {
        match self {
            Lit::Pointed(b) | Lit::Pressed(b) => b,
        }
    }
}

/// The look with `buttons` (the press state), `menu` open and the pointer on the panel button
/// `on` (`None` off the buttons), the Proportional Q well dimmed iff `link_dimmed`:
/// for the steps, ⏻, the shape and slope wells, the link and ✕. Pointed at only with no press
/// held — the panel's or one passing over it — and no menu open, also on an engaged
/// well (⏻ after its click). A press that does not act at once (the steps, the link, ✕)
/// shows pressed while the pointer is on its button (off it and back: pressed again, the release
/// there still clicks); a press that acts at once ([`press_acts_at_once`]: ⏻, the shape
/// and slope wells) shows no tint — the state it made (⏻ engaged; the menu open, engaged) is the
/// look. A dimmed well has no pointer look (the slope well's: [`Panel::lit`]).
#[must_use]
pub fn button_lit(
    buttons: &Buttons,
    menu: Option<MenuKind>,
    on: Option<PanelButton>,
    link_dimmed: bool,
) -> Option<Lit> {
    use PanelButton as B;
    let wells = |b: &B| {
        matches!(
            b,
            B::Previous
                | B::Next
                | B::Bypass
                | B::Shape
                | B::Slope
                | B::ProportionalQ
                | B::Delete
                | B::Dynamic
                | B::Auto
                | B::DetectorBand
                | B::DetectorFree
                | B::SourceInput
                | B::SourceSidechain
        )
    };
    let b = on.filter(wells)?;
    if b == B::ProportionalQ && link_dimmed {
        None
    } else if buttons.pressed == Some(b) && !press_acts_at_once(b) {
        Some(Lit::Pressed(b))
    } else if buttons.taken == 0 && buttons.passed == 0 && menu.is_none() {
        Some(Lit::Pointed(b))
    } else {
        None
    }
}

/// Whether a press on `b` acts at once by sheet 4c's rule: ⏻
/// ([`PanelButton::acts_on_press`]) and the shape and slope wells, whose menus open on the press.
/// Their held press shows no tint. (Both menus open on the release,
/// so until that changes a held press on them shows the well as it
/// was.)
#[must_use]
pub fn press_acts_at_once(b: PanelButton) -> bool {
    b.acts_on_press() || matches!(b, PanelButton::Shape | PanelButton::Slope)
}

/// Whether the Proportional Q well of `m` is dimmed: it is available for a Bell
/// only (`Dims::gear`, every slope), and dims with the knob group while the band is bypassed.
fn link_dimmed(m: &Model) -> bool {
    m.dims.gear || m.dims.bypassed
}

/// A square well of the block's top row: bypass, Proportional Q, delete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Well {
    /// ⏻.
    Bypass,
    /// The Proportional Q toggle, the gear's cell.
    Link,
    /// ✕.
    Delete,
}

impl Well {
    /// Left to right.
    pub const ALL: [Well; 3] = [Well::Bypass, Well::Link, Well::Delete];

    /// The panel button whose cell it fills.
    #[must_use]
    pub fn button(self) -> PanelButton {
        match self {
            Self::Bypass => PanelButton::Bypass,
            Self::Link => PanelButton::ProportionalQ,
            Self::Delete => PanelButton::Delete,
        }
    }

    /// Its top-left, block-local.
    #[must_use]
    pub fn at(self) -> (f32, f32) {
        match self {
            Self::Bypass => k::WELL_BYPASS,
            Self::Link => k::WELL_LINK,
            Self::Delete => k::WELL_DELETE,
        }
    }

    /// Its glyph.
    #[must_use]
    pub fn glyph(self) -> &'static glyphs::Glyph {
        match self {
            Self::Bypass => &glyphs::BYPASS,
            Self::Link => &glyphs::LINK,
            Self::Delete => &glyphs::DELETE,
        }
    }
}

/// The tint a well's pointer look lays over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tint {
    /// Pointed at: `--op-well-hover`.
    Pointed,
    /// Pressed, on a well whose press does not act at once: `--op-well-press`.
    Pressed,
}

/// The state a well is drawn in (the wells' one rule).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WellState {
    /// Engaged: ⏻ with the shown band bypassed (also while held), the link on.
    pub engaged: bool,
    /// Dimmed: the link off a Bell or with the band bypassed.
    pub dimmed: bool,
    /// The pointer look; never on a dimmed well.
    pub tint: Option<Tint>,
}

/// The state of `well` for `m`, the pointer look `lit` and Proportional Q on iff `link_on`.
#[must_use]
pub fn well_state(well: Well, m: &Model, lit: Option<Lit>, link_on: bool) -> WellState {
    let (engaged, dimmed) = match well {
        Well::Bypass => (m.dims.bypassed, false),
        Well::Link => (link_on, link_dimmed(m)),
        Well::Delete => (false, false),
    };
    let tint = match lit {
        Some(Lit::Pointed(b)) if b == well.button() => Some(Tint::Pointed),
        Some(Lit::Pressed(b)) if b == well.button() => Some(Tint::Pressed),
        _ => None,
    };
    WellState {
        engaged,
        dimmed,
        tint: tint.filter(|_| !dimmed),
    }
}

/// The colours a well draws: its fill (with the opacity it is laid on the block at), the tint
/// laid over it, and its glyph's ink.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WellLook {
    /// `--bc-well`, or `--c-chip-on` when engaged; at `--op-dim` when dimmed.
    pub fill: Color,
    /// `--bc-hover` (the band's pop) at `--op-well-hover` / `--op-well-press`.
    pub tint: Option<Color>,
    /// The glyph: its rest ink (`--bc-glyph`, the link's `--bc-glyph-on`), `--c-chip-on-text`
    /// when engaged (dimmed too), `--bc-ink-dim` on a dimmed rest fill.
    pub glyph: Color,
}

/// The look of a well in `state`: `rest` its glyph's ink at rest, `pop` the
/// band's pop its tint is (`--band-multi-pop` for several bands). The well's fill is the
/// palette's `knob_body_top`, the interim field for `--c-well`.
#[must_use]
pub fn well_look(state: WellState, rest: Color, pop: Color) -> WellLook {
    let palette = theme::palette();
    let (fill, glyph) = match (state.engaged, state.dimmed) {
        (true, _) => (palette.bar_chip_on, palette.bar_chip_on_text),
        (false, true) => (palette.knob_body_top, palette.panel_ink_dim),
        (false, false) => (palette.knob_body_top, rest),
    };
    let fill = if state.dimmed {
        alpha(fill, theme::DIM)
    } else {
        fill
    };
    let tint = state.tint.map(|t| match t {
        Tint::Pointed => alpha(pop, palette.well_hover),
        Tint::Pressed => alpha(pop, palette.well_press),
    });
    WellLook { fill, tint, glyph }
}

/// A wide well of the block's top row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WideWell {
    /// The shape well: the shape's mark, its name and a down chevron.
    Shape,
    /// The slope well: the slope's text.
    Slope,
}

impl WideWell {
    /// Left to right.
    pub const ALL: [WideWell; 2] = [WideWell::Shape, WideWell::Slope];

    /// The panel button whose cell it fills.
    #[must_use]
    pub fn button(self) -> PanelButton {
        match self {
            Self::Shape => PanelButton::Shape,
            Self::Slope => PanelButton::Slope,
        }
    }

    /// The menu it opens.
    #[must_use]
    pub fn menu(self) -> MenuKind {
        match self {
            Self::Shape => MenuKind::Shape,
            Self::Slope => MenuKind::Slope,
        }
    }

    /// Its rectangle, block-local: x, y, width, height.
    #[must_use]
    pub fn rect(self) -> [f32; 4] {
        match self {
            Self::Shape => k::WELL_SHAPE,
            Self::Slope => k::WELL_SLOPE,
        }
    }
}

/// The state of `well` for `m` and the pointer look `lit`: engaged
/// while its menu is open (the pointer on a menu row, the slope tab dragged or wheeled included);
/// the slope well dimmed for Even Tilt (`Dims::slope`), keeping its slope; pointed at by `lit`
/// (never while a menu is open or a press is held: [`button_lit`]), never on a dimmed well. The
/// bypassed band leaves both unchanged.
#[must_use]
pub fn wide_state(well: WideWell, m: &Model, lit: Option<Lit>) -> WellState {
    let dimmed = well == WideWell::Slope && m.dims.slope;
    let tint = match lit {
        Some(Lit::Pointed(b)) if b == well.button() => Some(Tint::Pointed),
        Some(Lit::Pressed(b)) if b == well.button() => Some(Tint::Pressed),
        _ => None,
    };
    WellState {
        engaged: m.menu == Some(well.menu()),
        dimmed,
        tint: tint.filter(|_| !dimmed),
    }
}

/// What happens to one event: the knobs see it; the panel captures it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Route {
    /// The knobs see it.
    pub knobs: bool,
    /// The display beneath does not.
    pub capture: bool,
}

const fn bit(b: mouse::Button) -> u8 {
    match b {
        mouse::Button::Left => 1,
        mouse::Button::Right => 2,
        mouse::Button::Middle => 4,
        _ => 0,
    }
}

impl Buttons {
    /// Routes `event`, the pointer inside the panel outline iff `inside`.
    pub fn route(&mut self, event: &mouse::Event, inside: bool) -> Route {
        use mouse::Event as E;
        let (knobs, capture) = match *event {
            E::ButtonPressed(b) => {
                // A new press of a button means its earlier release was lost.
                (self.taken, self.passed) = (self.taken & !bit(b), self.passed & !bit(b));
                *(if inside {
                    &mut self.taken
                } else {
                    &mut self.passed
                }) |= bit(b);
                (inside, inside)
            }
            E::ButtonReleased(b) => {
                let taken = self.taken & bit(b) != 0;
                (self.taken, self.passed) = (self.taken & !bit(b), self.passed & !bit(b));
                (true, taken)
            }
            E::CursorMoved { .. } if self.taken != 0 => (true, true),
            // While a panel press is held a wheel goes nowhere (as on the display during its
            // drags): neither another knob nor the display may start a gesture.
            E::WheelScrolled { .. } if self.taken != 0 => (false, true),
            E::CursorMoved { .. } | E::WheelScrolled { .. } if self.passed != 0 => (false, false),
            // A move with no button held reaches the knobs (their hover) and goes on to the
            // display, which loses the pointer to the panel through `mouse_interaction` (its
            // Leave clears the hover).
            E::CursorMoved { .. } => (inside, false),
            E::WheelScrolled { .. } => (inside, inside),
            // A knob turn goes on until its release. A left press that went past the panel goes
            // on too: the display keeps a dot drag through the leave,
            // so its moves and its release over the panel still pass to it and reach no knob.
            // Right / Middle presses end here, as the display's do.
            E::CursorLeft => {
                self.passed &= bit(mouse::Button::Left);
                (true, false)
            }
            E::CursorEntered => (true, false),
        };
        Route { knobs, capture }
    }

    /// [`Buttons::route`] with `on`, the panel button under the pointer (`None` off the buttons;
    /// ignored outside the outline), and what it does to the buttons (rule 1): a press on any
    /// button, functional or not, reaches no knob (and, captured, nothing beneath); a left release
    /// on the button the left press landed on is its click. A release anywhere else (another
    /// button, a knob, the display, outside the window) clicks nothing. Moving off and back before
    /// the release still clicks (› dragged off and back steps). A button that acts on
    /// its press (⏻, [`PanelButton::acts_on_press`]) also reports the press, and the end of a press
    /// off it is its cancel: a release elsewhere, the pointer leaving the window, or a new left
    /// press elsewhere (its release was lost). A new press on ⏻ itself, or on another button
    /// acting on its press, reports only that press; the receiver takes back a press still held
    /// first.
    pub fn route_button(
        &mut self,
        event: &mouse::Event,
        inside: bool,
        on: Option<PanelButton>,
    ) -> (Route, Option<ButtonEvent>) {
        let on = on.filter(|_| inside);
        let mut route = self.route(event, inside);
        let held = self.pressed.filter(|p| p.acts_on_press());
        let event = match *event {
            mouse::Event::ButtonPressed(b) => {
                route.knobs &= on.is_none();
                if b == mouse::Button::Left {
                    self.pressed = on;
                    match on.filter(|p| p.acts_on_press()) {
                        Some(p) => Some(ButtonEvent::Press(p)),
                        None => held.map(ButtonEvent::Cancel),
                    }
                } else {
                    None
                }
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => match self.pressed.take() {
                Some(p) if on == Some(p) => Some(ButtonEvent::Click(p)),
                _ => held.map(ButtonEvent::Cancel),
            },
            mouse::Event::CursorLeft if held.is_some() => {
                self.pressed = None;
                held.map(ButtonEvent::Cancel)
            }
            // The wheel on the slope text is its own ([`Buttons::slope_notches`]), no knob's.
            mouse::Event::WheelScrolled { .. } => {
                route.knobs &= on != Some(PanelButton::Slope);
                None
            }
            _ => None,
        };
        (route, event)
    }

    /// A wheel `event` on the slope text (`on`, the pointer `inside` the outline) with no press
    /// held — one held on the panel takes every wheel, one from the display lets it through
    /// ([`Buttons::route`]): its notches, by the parameter box's conversion
    /// (`drag_value::notches` with `param_display::edit::rates`: a line is a notch, 20 px of
    /// touchpad scroll one notch). `None` for any other event.
    #[must_use]
    pub fn slope_notches(
        &self,
        event: &mouse::Event,
        inside: bool,
        on: Option<PanelButton>,
    ) -> Option<f32> {
        let free = (self.taken | self.passed) == 0;
        match *event {
            mouse::Event::WheelScrolled { delta }
                if inside && free && on == Some(PanelButton::Slope) =>
            {
                Some(drag_value::notches(delta, &edit::rates()))
            }
            _ => None,
        }
    }

    /// The whole steps the slope text's wheel makes on `band` (the shown band) from
    /// `notches` ([`Buttons::slope_notches`] of `event`; `fine` with Shift) and the remainder
    /// carried so far ([`edit::SlopeCarry`]: a touchpad's fractions add up, per band and per plain
    /// / Shift, kept with their sign); `None` when they make none, so the turn sends nothing. A
    /// wheel `event` that is not the slope text's (elsewhere on the panel, off it, during a
    /// press) drops the remainder, as another target.
    pub fn slope_steps(
        &mut self,
        event: &mouse::Event,
        notches: Option<f32>,
        band: BandId,
        fine: bool,
    ) -> Option<f32> {
        match notches {
            Some(n) => Some(self.slope_carry.steps(band, n, fine)).filter(|&s| s != 0.0),
            None => {
                if matches!(event, mouse::Event::WheelScrolled { .. }) {
                    self.slope_carry.clear();
                }
                None
            }
        }
    }
}

/// A wheel turn of `notches` (up positive, `fine` with Shift) on the panel's slope text, the
/// menu `menu` open: the slope steps exactly as the parameter box's slope value does
/// ([`edit::step_slopes`]: the shape's fixed list, up steeper, stopping at both ends, one host
/// gesture per event; Shift the fine step; a touchpad's fractions arrive here added up into
/// whole steps, [`Buttons::slope_steps`]) on the shown band and
/// every other selected used band — the bands a slope-menu choice takes (`menus::choose`).
/// Nothing when no band is shown, when the shown band's slope text is dimmed (no slope: Flat
/// Tilt), or with the slope menu open.
// VERIFIED: the wheel over the panel's slope text steps a Low Cut
// through 0, 6, 12, 18, 24, 30, 36, 48, 72, 96, Brickwall, up steeper, stopping at both ends.
// INFERRED: the bands a slope-menu choice takes (`menus::choose`), nothing with the
// slope menu open (its rows own the slope; with the slope menu open it is unmeasured).
// SauceEQ's own (#31): a touchpad's fractions of a notch add up into whole steps, as on the box's
// slope value and a cut's dot (`param_display::edit::SlopeCarry`).
#[must_use]
pub fn slope_wheel(eq: &EqState, menu: Option<MenuKind>, notches: f32, fine: bool) -> Vec<Action> {
    let Some(band) = gesture::shown_band(eq) else {
        return Vec::new();
    };
    if menu == Some(MenuKind::Slope) || Dims::of(&eq.snapshot.band(band).params).slope {
        return Vec::new();
    }
    // `menus::choose`'s bands: the menu's (here the shown) band first, then every other selected
    // used band.
    let others = eq.selection.bands().iter().copied();
    let others = others.filter(|&b| b != band && eq.is_used(b));
    let bands: Vec<BandId> = std::iter::once(band).chain(others).collect();
    edit::step_slopes(eq, &bands, notches, fine)
}

/// What a mouse event does to the panel buttons ([`Buttons::route_button`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonEvent {
    /// A left press on a button that acts on its press (⏻): [`Message::PanelPress`].
    Press(PanelButton),
    /// A left release on the button the left press landed on: its click (⏻: the end of its
    /// press), [`Message::PanelButton`].
    Click(PanelButton),
    /// A press on a button that acts on its press ended off it: [`Message::PanelCancel`].
    Cancel(PanelButton),
}

impl ButtonEvent {
    /// The message it publishes, with the window size.
    #[must_use]
    pub fn message(self, size: Size) -> Message {
        match self {
            Self::Press(button) => Message::PanelPress { button, size },
            Self::Click(button) => Message::PanelButton { button, size },
            Self::Cancel(button) => Message::PanelCancel { button },
        }
    }
}

/// What the caches show besides geometry: they clear when it changes (the steps'
/// pointed-at and pressed tints; c4: the wells' — the pointed-at and pressed well — and
/// Proportional Q's on state; the shown band's bypass, also while ⏻ is held, is in `Dims`) and
/// the palette they were filled in.
type Face = (
    Color,
    Dims,
    Shape,
    Slope,
    BandId,
    bool,
    Option<MenuKind>,
    Option<Lit>,
    bool,
    (bool, bool, bool, bool),
    &'static theme::Palette,
);

/// What the value lines show besides geometry: the shown band's
/// frequency, gain and Q, the gain and Q knobs' dimmed forms and the two inks they are drawn in.
/// They clear when it changes — on every set of a knob turn (live) — and on a change of
/// mode (the palette they were filled in).
type Values = (
    f64,
    f64,
    f64,
    Dimmed,
    Dimmed,
    Color,
    Color,
    &'static theme::Palette,
);

/// Widget state: routing and button pairing, the outline for hit tests, the caches and what
/// they drew.
#[derive(Default)]
pub(crate) struct State {
    buttons: Buttons,
    /// Shift held (the slope-text wheel's `fine`), from the modifier events.
    shift: bool,
    /// When the panel saw its first slope-text notch: the clock of the notches' `t_ms`.
    epoch: Option<Instant>,
    /// The hump's border centreline polygon centred on x 0.5, the window height and the
    /// outline it is for (the reference layout's body, [`PanelBody::Hump`]).
    outline: Option<(f32, PanelOutline, Vec<Point>)>,
    under: canvas::Cache,
    drawn: Cell<Option<Face>>,
    /// The knobs' value lines, apart from `under` so a knob turn redraws three
    /// lines, not the block; and what they drew.
    values: canvas::Cache,
    valued: Cell<Option<Values>>,
    /// The pointer look the last event left ([`button_lit`]): a change requests a redraw.
    lit: Option<Lit>,
    /// Ctrl (Cmd on macOS) held: a press on a value well resets it.
    command: bool,
    /// The dynamics section's value wells: their press, their own cache (a drag redraws them,
    /// not the block), what it drew, and the pointer look the last event left.
    wells: wells::Press,
    wells_cache: canvas::Cache,
    welled: Cell<Option<WellFace>>,
    well_lit: Option<(wells::Well, Tint)>,
    /// The section's bars (every frame) and live line (on its clock): a cache each, and what
    /// each drew.
    bars_cache: canvas::Cache,
    line_cache: canvas::Cache,
    lived: dynamics::live::Faces,
    /// The fade value the caches were filled at (`None`: never filled): a change clears them.
    faded: Cell<Option<f32>>,
}

/// What the value wells show besides geometry: the shown band's settings and dims, their
/// pointer look, the band's pop and the palette.
type WellFace = (
    crate::backend::params::BandDynamics,
    Dims,
    Option<(wells::Well, Tint)>,
    Color,
    &'static theme::Palette,
);

/// The value well lit for `m`'s open section: the one a press holds (pressed), else the one
/// under block-local `at` with no press held and no menu open (pointed at).
fn well_lit(state: &State, m: &Model, at: Option<Point>) -> Option<(wells::Well, Tint)> {
    if let Some(w) = state.wells.held() {
        return Some((w, Tint::Pressed));
    }
    let free = state.buttons.taken == 0 && state.buttons.passed == 0 && m.menu.is_none();
    let w = at.and_then(|p| wells::Well::under(p, m)).filter(|_| free)?;
    Some((w, Tint::Pointed))
}

impl State {
    /// Whole milliseconds (truncated) from the panel's first slope-text notch to `now`: a notch's
    /// `t_ms` (the undo gate joins notches up to 525 ms apart).
    fn wheel_ms(&mut self, now: Instant) -> u64 {
        let since = now.saturating_duration_since(*self.epoch.get_or_insert(now));
        u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
    }

    /// Whether `p` is inside the hump `outline` centred on `c` in a window `h` tall.
    pub(crate) fn hit_hump(&mut self, h: f32, outline: PanelOutline, c: f32, p: Point) -> bool {
        let (_, _, polygon) = self
            .outline
            .take()
            .filter(|(at, of, _)| *at == h && *of == outline)
            .unwrap_or_else(|| (h, outline, (outline.0)(h)));
        let inside = within(&polygon, c, p);
        self.outline = Some((h, outline, polygon));
        inside
    }

    /// [`State::hit_hump`] without caching (for `mouse_interaction`, which has no `&mut`).
    fn in_hump(&self, h: f32, outline: PanelOutline, c: f32, p: Point) -> bool {
        match &self.outline {
            Some((at, of, polygon)) if *at == h && *of == outline => within(polygon, c, p),
            _ => within(&(outline.0)(h), c, p),
        }
    }

    /// Whether the body of `regions` ([`Regions::panel_body`]) of the panel centred on `c` in a
    /// window `h` tall takes a press at `p`, `on` the button cell under it: inside the hump's
    /// outline ([`Regions::panel_outline`]; a hump without one takes nothing; a cell outside it
    /// takes nothing, [`Buttons::route_button`]), or the block
    /// with its cells routed before the corner test ([`block_takes`]).
    fn takes(
        &mut self,
        (h, w): (f32, f32),
        regions: &Regions,
        c: f32,
        p: Point,
        on: Option<PanelButton>,
    ) -> bool {
        match regions.panel_body {
            PanelBody::Hump => regions
                .panel_outline
                .is_some_and(|outline| self.hit_hump(h, outline, c, p)),
            PanelBody::Block => block_takes_within(origin_at(c, h, regions), p, on, w),
        }
    }

    /// [`State::takes`] without caching.
    fn holds(
        &self,
        (h, w): (f32, f32),
        regions: &Regions,
        c: f32,
        p: Point,
        on: Option<PanelButton>,
    ) -> bool {
        match regions.panel_body {
            PanelBody::Hump => regions
                .panel_outline
                .is_some_and(|outline| self.in_hump(h, outline, c, p)),
            PanelBody::Block => block_takes_within(origin_at(c, h, regions), p, on, w),
        }
    }
}

/// Whether `p` is inside `polygon` moved to centre `c`: the outer edge is half a pixel outside
/// the border centreline.
fn within(polygon: &[Point], c: f32, p: Point) -> bool {
    let x = p.x - (c - 0.5);
    cg::span_at(polygon, p.y).is_some_and(|(l, r)| x >= l - 0.5 && x <= r + 0.5)
}

impl Widget<Message, Theme, Renderer> for Panel {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.knobs.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.knobs);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, tree: &mut Tree, r: &Renderer, limits: &layout::Limits) -> layout::Node {
        let size = limits.max();
        let Some(c) = self.centre(size) else {
            return layout::Node::new(size);
        };
        let (o, regions) = (origin_at(c, size.height, self.regions), self.regions);
        let knobs = self
            .knobs
            .iter_mut()
            .zip(&mut tree.children)
            .zip(KnobId::ALL);
        let children = knobs.map(|((knob, tree), id)| {
            let limits = layout::Limits::new(Size::ZERO, size);
            let node = knob.as_widget_mut().layout(tree, r, &limits);
            node.move_to(id.centre_on(o, regions) - (id.geometry().centre - Point::ORIGIN))
        });
        layout::Node::with_children(size, children.collect())
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let size = layout.bounds().size();
        let centre = self.centre(size);
        // A `ModifiersChanged` names the held modifiers, a focus change clears them.
        let held = crate::keys::held_after(event);
        // A block drawn only takes nothing: the buttons held are tracked (a press made now passes
        // through as one from outside), the modifiers too; no tint, nothing reaches a knob.
        if self.drawn_only {
            if let Event::Mouse(e) = event {
                let _ = state.buttons.route_button(e, false, None);
            }
            if let Some(m) = held {
                state.shift = m.shift();
                state.command = m.command();
            }
            if state.lit.take().is_some() | state.well_lit.take().is_some() {
                shell.request_redraw();
            }
            return;
        }
        let route = match event {
            Event::Mouse(e) => {
                let at = cursor.position_in(layout.bounds());
                let (h, regions) = (size.height, self.regions);
                let (on, w) = self.cell_under(centre, at, h);
                let inside = centre
                    .zip(at)
                    .is_some_and(|(c, p)| state.takes((h, w), regions, c, p, on));
                // The block held at a press of the Dynamic switch and the pointer off
                // the switch's cell or out of the window: the hold ends, and a press in this same
                // pass, on the block as it is drawn now, is taken and does nothing too.
                let holding = self.model.is_some_and(|m| m.held_was_on.is_some());
                let off_switch = holding && on != Some(PanelButton::Dynamic);
                if off_switch {
                    shell.publish(Message::PanelSwitchLeft);
                }
                // The block just widened or narrowed: a press on it is taken and does nothing. It
                // is still the panel's press, on no button: its moves and release stay here, a
                // button left pressed by a lost release is cleared, and a held ⏻ whose release
                // was lost is taken back (routing rule 1), and so is a value well's press (its drag
                // ends: with no section the wells only end a held press).
                if (self.settling || off_switch)
                    && inside
                    && matches!(e, mouse::Event::ButtonPressed(_))
                {
                    let (_, button) = state.buttons.route_button(e, inside, None);
                    if let Some(button) = button {
                        shell.publish(button.message(size));
                    }
                    let cx = wells::Context::default();
                    for (well, input) in state.wells.on_mouse(e, None, cx) {
                        shell.publish(Message::PanelWell { well, input, size });
                    }
                    shell.capture_event();
                    return;
                }
                let notches = state.buttons.slope_notches(e, inside, on);
                let (route, button) = state.buttons.route_button(e, inside, on);
                if let Some(button) = button {
                    shell.publish(button.message(size));
                }
                // The dynamics section's value wells: drag, wheel, reset, typed entry.
                let section = self.model.filter(|m| dynamics::open_on(m, regions));
                let local = centre.zip(at).map(|(c, p)| {
                    let o = origin_at(c, h, regions);
                    Point::new(p.x - o.x, p.y - o.y)
                });
                let cx = wells::Context {
                    at: local,
                    inside,
                    wheel_free: route.knobs,
                    shift: state.shift,
                    command: state.command,
                    t_ms: state.wheel_ms(Instant::now()) as f64,
                };
                for (well, input) in state.wells.on_mouse(e, section.as_ref(), cx) {
                    shell.publish(Message::PanelWell { well, input, size });
                }
                let lit = section.and_then(|m| well_lit(state, &m, local));
                if lit != state.well_lit {
                    state.well_lit = lit;
                    shell.request_redraw();
                }
                // The steps' and wells' pointed-at and pressed tints are drawn
                // from the pointer and the press: a change redraws.
                let lit = self.lit(&state.buttons, on);
                if lit != state.lit {
                    state.lit = lit;
                    shell.request_redraw();
                }
                let band = self.model.as_ref().map(|m| m.band);
                let notches =
                    band.and_then(|b| state.buttons.slope_steps(e, notches, b, state.shift));
                if let Some(notches) = notches {
                    let (fine, t_ms) = (state.shift, state.wheel_ms(Instant::now()));
                    shell.publish(Message::PanelSlopeWheel {
                        notches,
                        fine,
                        t_ms,
                    });
                }
                route
            }
            // Modifiers reach the knobs and pass on.
            _ => {
                if let Some(m) = held {
                    state.shift = m.shift();
                    state.command = m.command();
                }
                Route {
                    knobs: true,
                    capture: false,
                }
            }
        };
        // The held modifiers reach a locked knob too, so it keeps no key released while it was
        // locked; so does a left release, so a turn the host locked mid-drag still ends (its
        // `EndEdit`) at the release. Presses, moves and the wheel skip it, so a locked knob never
        // writes. (With no room for the panel the knobs are laid out nowhere and get nothing; with
        // no band selected there are no knobs, and a new one starts with none held.)
        let reaches_locked = held.is_some()
            || matches!(
                event,
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            );
        if route.knobs && centre.is_some() {
            let mut messages = Vec::new();
            let mut local = Shell::new(&mut messages);
            let knobs = self
                .knobs
                .iter_mut()
                .zip(&mut tree.children)
                .zip(KnobId::ALL);
            for (((knob, tree), id), layout) in knobs.zip(layout.children()) {
                if !reaches_locked && self.model.is_some_and(|m| m.locked(id)) {
                    continue;
                }
                let w = knob.as_widget_mut();
                w.update(
                    tree, event, layout, cursor, renderer, clipboard, &mut local, viewport,
                );
                if local.is_event_captured() {
                    break;
                }
            }
            shell.merge(local, |(knob, output)| {
                let action = match output {
                    KnobOutput::Action(a) => a,
                    KnobOutput::Hover(readout) => KnobAction::Hover(readout.is_some()),
                };
                Message::Panel { knob, action, size }
            });
        }
        if route.capture {
            shell.capture_event();
        }
    }

    /// `Idle` over the body and hump, so iced's `Stack` takes the cursor from the display
    /// below (it then ends its hover); `None` elsewhere, and while a display press
    /// is held through the panel (a left one also after the pointer left the window and came
    /// back).
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if self.drawn_only {
            return mouse::Interaction::None;
        }
        let size = layout.bounds().size();
        let at = cursor.position_in(layout.bounds());
        let (h, regions) = (size.height, self.regions);
        let centre = self.centre(size);
        let (on, w) = self.cell_under(centre, at, h);
        let inside = centre
            .zip(at)
            .is_some_and(|(c, p)| state.holds((h, w), regions, c, p, on));
        // A press that began on the display and is held through the panel keeps the cursor
        // there, so its drag moves and release reach the display.
        if inside && state.buttons.passed == 0 {
            mouse::Interaction::Idle
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let size = bounds.size();
        let (Some(m), Some(c)) = (self.model, self.centre(size)) else {
            return;
        };
        // At fade 0 no part of it, knobs and value lines included, is drawn; between 0 and 1
        // every part at its own alpha × the fade ([`super::fade::ink`]).
        if self.fade <= 0.0 {
            return;
        }
        let _faded = super::fade::DrawnAt::set(self.fade);
        let state = tree.state.downcast_ref::<State>();
        // Every cache was filled at one fade value.
        if state.faded.replace(Some(self.fade)) != Some(self.fade) {
            for cache in [
                &state.under,
                &state.values,
                &state.wells_cache,
                &state.bars_cache,
                &state.line_cache,
            ] {
                cache.clear();
            }
        }
        // A block drawn only shows no pointer tint.
        let cursor = if self.drawn_only {
            mouse::Cursor::Unavailable
        } else {
            cursor
        };
        // The steps' and wells' tints from the pointer (so a scene's cursor shows them) and the
        // press.
        let (h, regions) = (size.height, self.regions);
        let (on, _) = self.cell_under(Some(c), cursor.position_in(bounds), h);
        let lit = self.lit(&state.buttons, on);
        let face = (
            m.accent,
            m.dims,
            m.shown.shape,
            m.shown.slope,
            m.band,
            m.multi,
            m.menu,
            lit,
            m.gain_q,
            (
                m.dynamics.on,
                dynamics::open_on(&m, regions),
                m.dynamics.auto,
                m.dynamics.free,
            ),
            theme::palette(),
        );
        if state.drawn.replace(Some(face)) != Some(face) {
            state.under.clear();
        }
        // The caches' anchor: a pixel centre, so the translation is whole pixels.
        let a0 = chrome::snap_line(size.width / 2.0);
        let shift = Vector::new(bounds.x + c - a0, bounds.y);
        // The caches keep no key for the regions: a panel's are its app's, the same for the
        // state's whole life.
        // The frame reaches past the window by the wing, so a 793 block drawn at the anchor
        // is never cut before it is moved to its place.
        let frame = Size::new(size.width + regions.panel_wing, size.height);
        let under = state.under.draw(renderer, frame, |f| {
            draw_under(f, size, a0, (&m, lit), regions)
        });
        renderer.with_translation(shift, |r| r.draw_geometry(under));
        // The section's value wells, live: their own cache, so a drag redraws them only.
        if dynamics::open_on(&m, regions) && regions.panel_body == PanelBody::Block {
            let local = cursor.position_in(bounds).map(|p| {
                let o = origin_at(c, h, regions);
                Point::new(p.x - o.x, p.y - o.y)
            });
            let lit = well_lit(state, &m, local);
            let face = (m.dynamics, m.dims, lit, tint(&m), theme::palette());
            if state.welled.replace(Some(face)) != Some(face) {
                state.wells_cache.clear();
            }
            let drawn = state.wells_cache.draw(renderer, frame, |f| {
                wells::draw(f, origin_at(a0, h, regions), &m, lit, tint(&m));
            });
            renderer.with_translation(shift, |r| r.draw_geometry(drawn));
            // The bars every frame and the live line on its clock: a cache each.
            let tones = (m.accent, tint(&m));
            let (bars, line) = state.lived.changed(&m, self.live, tones);
            if bars {
                state.bars_cache.clear();
            }
            if line {
                state.line_cache.clear();
            }
            let o = origin_at(a0, h, regions);
            let drawn = state.bars_cache.draw(renderer, frame, |f| {
                let roles = theme::palette().dyn_roles(tones.0, tones.1);
                dynamics::live::draw_bars(f, o, &m, self.live.bars, &roles);
            });
            renderer.with_translation(shift, |r| r.draw_geometry(drawn));
            let drawn = state.line_cache.draw(renderer, frame, |f| {
                dynamics::live::draw_line(f, o, &m, self.live);
            });
            renderer.with_translation(shift, |r| r.draw_geometry(drawn));
        }
        // The value lines, live: from the shown band's values, which a knob
        // turn sets on each move.
        let palette = theme::palette();
        let (gain, q) = (dimmed(KnobId::Gain, &m), dimmed(KnobId::Q, &m));
        let values = (
            m.shown.freq_hz,
            m.shown.gain_db,
            m.shown.q,
            gain,
            q,
            palette.panel_text,
            palette.panel_ink_dim,
            palette,
        );
        if state.valued.replace(Some(values)) != Some(values) {
            state.values.clear();
        }
        let lines = state.values.draw(renderer, size, |f| {
            draw_value_lines(f, origin_at(a0, h, regions), &m, regions);
        });
        renderer.with_translation(shift, |r| r.draw_geometry(lines));
        let knobs = self.knobs.iter().zip(&tree.children);
        for ((knob, tree), layout) in knobs.zip(layout.children()) {
            // A dimmed knob lights under the pointer whatever its gestures do;
            // a locked knob gets no press (`update` skips it), so no pressed look.
            let w = knob.as_widget();
            w.draw(tree, renderer, theme, style, layout, cursor, viewport);
        }
    }
}

impl From<Panel> for Element<'static, Message> {
    fn from(panel: Panel) -> Self {
        Element::new(panel)
    }
}

/// Block, labels and buttons of a panel centred on `c`, the steps and wells lit by `lit`. The
/// block is one flat colour with its edge ([`ground`], `chrome::draw_block`), its
/// tint × `--op-dim` while the band is bypassed (no wash, c4); on the block body the
/// square wells ([`draw_wells`]; c4), the shape and slope wells ([`draw_wide_wells`]; c5), the
/// number block and its steps ([`draw_number_block`]; c3); the knobs draw their own dimmed and
/// bypassed forms. The reference layout's hump draws no button.
fn draw_under(
    frame: &mut Frame,
    size: Size,
    c: f32,
    (m, lit): (&Model, Option<Lit>),
    regions: &Regions,
) {
    let (h, byp) = (size.height, m.dims.bypassed);
    let o = origin_at(c, h, regions);
    let w = dynamics::block_width(m, regions);
    let block = Rectangle::new(o, Size::new(w, BLOCK_SIZE.1));
    let edge = ink(theme::palette().menu_border);
    chrome::draw_block(frame, block, ink(ground(m)), edge);
    // The knob labels: at rest in `--bc-text-2`; a dimmed knob's in the block's dim
    // ink at full strength; a bypassed band's in `--c-ink-2` at
    // `--op-dim-text`.
    for k in KnobId::ALL {
        let colour = label_ink(dimmed(k, m), byp);
        label(frame, k.label(), k.label_line(o, regions), colour);
    }
    if regions.panel_body == PanelBody::Block {
        draw_wells(frame, o, m, lit, m.gain_q);
        draw_wide_wells(frame, o, m, lit);
        draw_number_block(frame, o, m, lit);
        draw_switch(frame, o, m, lit);
        if dynamics::open_on(m, regions) {
            draw_section(frame, o, m, lit);
        }
    }
}

/// The number block of the block whose top-left pixel is `o`,
/// in the colours of [`theme::Palette::number_block`] for the shown band — its line
/// (`m.accent`) and pop ([`tint`]; several bands: `--c-ink-2`, `--band-multi-pop`): the 46 × 110
/// tile; the band's own number (`nav_text`: not its frequency rank) in Fredoka 28 / 600,
/// its line box's top at block y 24, centred on x 31 — with several bands selected the
/// several-bands mark (`glyphs::MULTI`) in its place; the two steps laid over the tile, each its
/// chevron at 14 px centred in it, the pointed-at or pressed one under the pop at
/// `--op-well-hover` / `--op-well-press` (the wells' rule; the chevron unchanged over it).
/// Unchanged while the shown band is bypassed; no pointed-at look on the number.
fn draw_number_block(frame: &mut Frame, o: Point, m: &Model, lit: Option<Lit>) {
    let palette = theme::palette();
    let pop = tint(m);
    let colours = palette.number_block(m.accent, pop);
    // Ink on the tile and on the steps drawn solid ([`solid_ink`]), the knock-out with it.
    let (base, knock) = (ground(m), solid_ink(colours.ground, &[ground(m)]));
    let on_tile = [base, colours.ground];
    let [x, y, w, h] = k::NUMBER_BLOCK;
    let tile = Point::new(o.x + x, o.y + y);
    let rounded = |at: Point, size: Size, r: f32| Path::rounded_rectangle(at, size, r.into());
    frame.fill(
        &rounded(tile, Size::new(w, h), k::NUMBER_BLOCK_RADIUS),
        ink(colours.ground),
    );
    let stroke = StrokeRule::PerUnits(glyphs::GLYPH_STROKE, glyphs::GLYPH_UNITS);
    if m.multi {
        let (mw, mh) = k::MULTI_MARK;
        let at = Point::new(tile.x + (w - mw) / 2.0, tile.y + k::MULTI_MARK_Y);
        let size = Size::new(mw, mh);
        glyphs::draw(
            frame,
            &glyphs::MULTI,
            at,
            size,
            stroke,
            solid_ink(colours.text, &on_tile),
            knock,
        );
    } else {
        frame.fill_text(Text {
            content: b::nav_text(m.band, false),
            position: Point::new(tile.x + w / 2.0, tile.y + k::NUMBER_TEXT_TOP),
            color: solid_ink(colours.text, &on_tile),
            size: Pixels(k::NUMBER_TEXT_PX),
            line_height: LineHeight::Absolute(Pixels(k::NUMBER_TEXT_PX)),
            font: k::NUMBER_FACE,
            align_x: Alignment::Center,
            align_y: Vertical::Top,
            ..Text::default()
        });
    }
    let (sw, sh) = k::STEP_SIZE;
    let steps = [
        (PanelButton::Previous, &glyphs::CHEVRON_LEFT),
        (PanelButton::Next, &glyphs::CHEVRON_RIGHT),
    ];
    for (i, (button, glyph)) in steps.into_iter().enumerate() {
        let left = tile.x + k::STEP_X + i as f32 * (sw + k::STEP_GAP);
        let at = Point::new(left, tile.y + k::STEP_Y);
        let shape = rounded(at, Size::new(sw, sh), k::STEP_RADIUS);
        frame.fill(&shape, ink(colours.step));
        let tinted = match lit {
            Some(Lit::Pointed(b)) if b == button => Some(palette.well_hover),
            Some(Lit::Pressed(b)) if b == button => Some(palette.well_press),
            _ => None,
        };
        let tint = alpha(pop, tinted.unwrap_or(0.0));
        if tinted.is_some() {
            frame.fill(&shape, ink(tint));
        }
        let g = k::STEP_GLYPH_PX;
        let box_at = Point::new(at.x + (sw - g) / 2.0, at.y + (sh - g) / 2.0);
        let size = Size::new(g, g);
        glyphs::draw(
            frame,
            glyph,
            box_at,
            size,
            stroke,
            solid_ink(colours.glyph, &[base, colours.ground, colours.step, tint]),
            knock,
        );
    }
}

/// The square wells of the block whose top-left pixel is `o`:
/// each 26 × 26, r 8, its fill and glyph by [`well_look`] — ⏻ engaged while
/// the shown band is bypassed (also while held: the press bypasses at once), the link
/// dimmed off a Bell and with the band bypassed, ✕ unchanged — the pointed-at or pressed one
/// under the band's pop ([`tint`]), each glyph at 16 px centred in its well. Proportional Q is on
/// iff `link_on`. Nothing in the room between the link and ✕.
fn draw_wells(frame: &mut Frame, o: Point, m: &Model, lit: Option<Lit>, link_on: bool) {
    let palette = theme::palette();
    let pop = tint(m);
    let stroke = StrokeRule::PerUnits(glyphs::GLYPH_STROKE, glyphs::GLYPH_UNITS);
    let (s, g) = (k::WELL_SIZE, k::WELL_GLYPH_PX);
    for well in Well::ALL {
        // `--bc-glyph` (`--c-ink-2`); the link's `--bc-glyph-on` (`--c-ink`) when available.
        let rest = if well == Well::Link {
            palette.ink
        } else {
            palette.ink_2
        };
        let look = well_look(well_state(well, m, lit, link_on), rest, pop);
        let (x, y) = well.at();
        let at = Point::new(o.x + x, o.y + y);
        let shape = Path::rounded_rectangle(at, Size::new(s, s), k::WELL_RADIUS.into());
        frame.fill(&shape, ink(look.fill));
        if let Some(t) = look.tint {
            frame.fill(&shape, ink(t));
        }
        let box_at = Point::new(at.x + (s - g) / 2.0, at.y + (s - g) / 2.0);
        let size = Size::new(g, g);
        glyphs::draw(
            frame,
            well.glyph(),
            box_at,
            size,
            stroke,
            solid_ink(look.glyph, &pad(m, &look)),
            solid_ink(look.fill, &[ground(m)]),
        );
    }
}

/// The at-rest colours under ink on a well of `m`'s block drawn in `look`, bottom first: the
/// block's ground, the well's fill, its tint (transparent: none).
pub(crate) fn pad(m: &Model, look: &WellLook) -> [Color; 3] {
    [
        ground(m),
        look.fill,
        look.tint.unwrap_or(alpha(look.fill, 0.0)),
    ]
}

/// The state of a toggle or segmented well of the dynamics (the switch, Auto, the detector):
/// engaged iff `engaged`, dimmed iff `dimmed`, pointed at or pressed while `lit` names one of
/// `buttons` (a segmented well's tint covers the whole well), never tinted dimmed.
fn dyn_state(buttons: &[PanelButton], engaged: bool, dimmed: bool, lit: Option<Lit>) -> WellState {
    let tint = match lit {
        Some(Lit::Pointed(b)) if buttons.contains(&b) => Some(Tint::Pointed),
        Some(Lit::Pressed(b)) if buttons.contains(&b) => Some(Tint::Pressed),
        _ => None,
    };
    WellState {
        engaged,
        dimmed,
        tint: tint.filter(|_| !dimmed),
    }
}

/// [`well_look`] for a dynamics well; on and dimmed, its glyph or word `--bc-dyn-dim-on` over
/// the faded engaged fill.
fn dyn_look(state: WellState, rest: Color, m: &Model) -> WellLook {
    let look = well_look(state, rest, tint(m));
    if state.engaged && state.dimmed {
        let dim_on = theme::palette().bc_dyn_dim_on;
        WellLook {
            glyph: dim_on,
            ..look
        }
    } else {
        look
    }
}

/// The Dynamic switch of the block whose top-left pixel is `o`: a 26 × 26 well at
/// [`k::WELL_DYNAMIC`], r 8, its glyph `dyn` ([`super::icons::DYN`]) at 16 px centred — off in
/// `--bc-glyph-on`, on engaged; dimmed while the shown band has no gain or is bypassed
/// ([`dynamics::inactive`]), keeping its state; pointed at by `lit` (no tint while pressed: the
/// press acts at once).
fn draw_switch(frame: &mut Frame, o: Point, m: &Model, lit: Option<Lit>) {
    let palette = theme::palette();
    let state = dyn_state(
        &[PanelButton::Dynamic],
        m.dynamics.on,
        dynamics::inactive(m),
        lit,
    );
    let look = dyn_look(state, palette.ink, m);
    let (x, y) = k::WELL_DYNAMIC;
    let (s, g) = (k::WELL_SIZE, k::WELL_GLYPH_PX);
    let at = Point::new(o.x + x, o.y + y);
    let shape = Path::rounded_rectangle(at, Size::new(s, s), k::WELL_RADIUS.into());
    frame.fill(&shape, ink(look.fill));
    if let Some(t) = look.tint {
        frame.fill(&shape, ink(t));
    }
    let box_at = Point::new(at.x + (s - g) / 2.0, at.y + (s - g) / 2.0);
    let stroke = StrokeRule::PerUnits(glyphs::GLYPH_STROKE, glyphs::GLYPH_UNITS);
    let glyph = &super::icons::DYN;
    glyphs::draw(
        frame,
        glyph,
        box_at,
        Size::new(g, g),
        stroke,
        solid_ink(look.glyph, &pad(m, &look)),
        solid_ink(look.fill, &[ground(m)]),
    );
}

/// The dynamics section of the block whose top-left pixel is `o` (its 352 px right of the 4c
/// part): the rule at x 441 on rows 16 … 110 in `--dyn-rule`, 1 px, snapped; the Auto toggle
/// (`Auto` centred, engaged while on); the source's segmented well (`Input` 46 · `Sidechain` 74)
/// and the detector's (`Band` 52 · `Free` 48), each the chosen cell a `--c-chip-on` block inset
/// 2, r 6, its word `--c-chip-on-text`, the other `--bc-text`; pointed at, the tint over the
/// whole well ([`draw_segmented`]). Inactive ([`dynamics::inactive`]),
/// every well dims (the block's dimmed rule) and a chosen cell's chip fades, its word `--bc-dyn-dim-on`.
fn draw_section(frame: &mut Frame, o: Point, m: &Model, lit: Option<Lit>) {
    let palette = theme::palette();
    let roles = palette.dyn_roles(m.accent, tint(m));
    let x = chrome::snap_line(o.x + dynamics::RULE_X);
    let (y0, y1) = dynamics::RULE_Y;
    let rule = Path::line(Point::new(x, o.y + y0), Point::new(x, o.y + y1));
    let width = crate::chrome::constants::DYN_RULE.0;
    frame.stroke(
        &rule,
        canvas::Stroke::default()
            .with_color(ink(roles.rule))
            .with_width(width),
    );
    let dimmed = dynamics::inactive(m);
    let well = |frame: &mut Frame, part: dynamics::Part, look: WellLook| {
        let [x, y, w, h] = part.rect();
        let at = Point::new(o.x + x, o.y + y);
        let shape = Path::rounded_rectangle(at, Size::new(w, h), k::WELL_RADIUS.into());
        frame.fill(&shape, ink(look.fill));
        if let Some(t) = look.tint {
            frame.fill(&shape, ink(t));
        }
        (at, Size::new(w, h))
    };
    // Auto.
    let state = dyn_state(&[PanelButton::Auto], m.dynamics.auto, dimmed, lit);
    let look = dyn_look(state, palette.ink, m);
    let (at, size) = well(frame, dynamics::Part::Auto, look);
    let centre = Point::new(at.x + size.width / 2.0, at.y + size.height / 2.0);
    let under = pad(m, &look);
    well_text(
        frame,
        k::DYN_AUTO,
        centre,
        Alignment::Center,
        (look.glyph, &under),
    );
    // The source and the detector.
    let source = [PanelButton::SourceInput, PanelButton::SourceSidechain];
    let look = dyn_look(dyn_state(&source, false, dimmed, lit), palette.ink, m);
    let (at, size) = well(frame, dynamics::Part::Source, look);
    let [input, sidechain] = dynamics::SOURCE_WORDS;
    let (input_w, sidechain_w) = dynamics::SOURCE_CELLS;
    let words = [(input, input_w), (sidechain, sidechain_w)];
    let chosen = usize::from(m.dynamics.sidechain);
    let dim = (dimmed, roles.dim_on);
    draw_segmented(frame, (at, size, pad(m, &look)), words, chosen, dim);
    let detector = [PanelButton::DetectorBand, PanelButton::DetectorFree];
    let look = dyn_look(dyn_state(&detector, false, dimmed, lit), palette.ink, m);
    let (at, size) = well(frame, dynamics::Part::Detector, look);
    let (band_w, free_w) = dynamics::DETECTOR_CELLS;
    let words = [(k::DYN_BAND, band_w), (k::DYN_FREE, free_w)];
    let chosen = usize::from(m.dynamics.free);
    let dim = (dimmed, roles.dim_on);
    draw_segmented(frame, (at, size, pad(m, &look)), words, chosen, dim);
}

/// A segmented well's cells inside its drawn well `(at, size)`: `words` with their cells'
/// widths left to right; the `chosen` one a `--c-chip-on` chip inset 2, r 6, its word
/// `--c-chip-on-text`, the other `--bc-text`. Dimmed (`dim.0`), the chip at `--op-dim`, its word
/// `dim.1` (`--bc-dyn-dim-on`), the other `--bc-ink-dim`. `under`: the well's pad ([`pad`]).
fn draw_segmented(
    frame: &mut Frame,
    (at, size, under): (Point, Size, [Color; 3]),
    words: [(&str, f32); 2],
    chosen: usize,
    (dimmed, dim_on): (bool, Color),
) {
    let palette = theme::palette();
    let inset = crate::chrome::constants::DYN_SEG_INSET;
    let mut dx = 0.0;
    for (i, (word, cw)) in words.into_iter().enumerate() {
        let chosen = i == chosen;
        if chosen {
            let chip_at = Point::new(at.x + dx + inset, at.y + inset);
            let chip_size = Size::new(cw - 2.0 * inset, size.height - 2.0 * inset);
            let radius = crate::chrome::constants::DYN_SEG_RADIUS;
            let chip = Path::rounded_rectangle(chip_at, chip_size, radius.into());
            let fill = palette.bar_chip_on;
            frame.fill(&chip, ink(chip_fill(fill, dimmed)));
        }
        let chip = if chosen {
            chip_fill(palette.bar_chip_on, dimmed)
        } else {
            alpha(palette.bar_chip_on, 0.0)
        };
        let ink = match (chosen, dimmed) {
            (true, false) => palette.bar_chip_on_text,
            (true, true) => dim_on,
            (false, false) => palette.ink,
            (false, true) => palette.panel_ink_dim,
        };
        let centre = Point::new(at.x + dx + cw / 2.0, at.y + size.height / 2.0);
        let stack = [under[0], under[1], under[2], chip];
        well_text(frame, word, centre, Alignment::Center, (ink, &stack));
        dx += cw;
    }
}

/// The chosen cell's chip fill: `fill`, at `--op-dim` dimmed.
fn chip_fill(fill: Color, dimmed: bool) -> Color {
    if dimmed {
        alpha(fill, theme::DIM)
    } else {
        fill
    }
}

/// The shape and slope wells of the block whose top-left pixel is `o`,
/// each in [`wide_state`]'s look by [`well_look`]: the fill r 8 with its
/// tint (the band's pop, [`tint`]); on the shape well the shown band's mark (20 × 12 at
/// +8 on rows 15 … 27) in `--bc-mark` (the band's line, `m.accent`; several bands `--c-ink-2`),
/// its name at +34 in `--bc-text`, its cap centre on the centre line, and the down chevron
/// (14 px, ending 4 px from the right) in `--bc-glyph`; on the slope well the slope's text
/// centred, its cap centre 1 px below the well's centre, in `--bc-text`. Engaged, every content takes `--c-chip-on-text`; the dimmed slope well its text
/// `--bc-ink-dim` over the fill at `--op-dim`.
fn draw_wide_wells(frame: &mut Frame, o: Point, m: &Model, lit: Option<Lit>) {
    let palette = theme::palette();
    let pop = tint(m);
    let stroke = StrokeRule::PerUnits(glyphs::GLYPH_STROKE, glyphs::GLYPH_UNITS);
    for well in WideWell::ALL {
        let state = wide_state(well, m, lit);
        let look = |rest| well_look(state, rest, pop);
        let text = look(palette.ink);
        let [x, y, w, h] = well.rect();
        let at = Point::new(o.x + x, o.y + y);
        let shape = Path::rounded_rectangle(at, Size::new(w, h), k::WELL_RADIUS.into());
        frame.fill(&shape, ink(text.fill));
        if let Some(t) = text.tint {
            frame.fill(&shape, ink(t));
        }
        let centre = o.y + k::WELL_CENTRE_Y;
        let under = pad(m, &text);
        match well {
            WideWell::Shape => {
                let (mw, mh) = k::SHAPE_MARK;
                let mark_at = Point::new(at.x + k::SHAPE_MARK_DX, centre - mh / 2.0);
                let mark = glyphs::shape_mark(m.shown.shape.index());
                let mark_ink = look(m.accent).glyph;
                glyphs::draw(
                    frame,
                    mark,
                    mark_at,
                    Size::new(mw, mh),
                    stroke,
                    solid_ink(mark_ink, &under),
                    solid_ink(text.fill, &[ground(m)]),
                );
                let name_at = Point::new(at.x + k::SHAPE_NAME_DX, centre);
                let name = m.shown.shape.name();
                well_text(frame, name, name_at, Alignment::Left, (text.glyph, &under));
                let g = k::SHAPE_CHEVRON_PX;
                let box_at = Point::new(at.x + w - k::SHAPE_CHEVRON_PAD_R - g, centre - g / 2.0);
                let chevron_ink = look(palette.ink_2).glyph;
                let chevron = &glyphs::CHEVRON_DOWN;
                glyphs::draw(
                    frame,
                    chevron,
                    box_at,
                    Size::new(g, g),
                    stroke,
                    solid_ink(chevron_ink, &under),
                    solid_ink(text.fill, &[ground(m)]),
                );
            }
            WideWell::Slope => {
                let line = Point::new(at.x + w / 2.0, at.y + h / 2.0 + k::SLOPE_TEXT_DROP);
                let label = format_slope(m.shown.slope);
                well_text(frame, &label, line, Alignment::Center, (text.glyph, &under));
            }
        }
    }
}

/// Text in a well: `s` in [`k::VALUE_TEXT_FACE`] at [`k::VALUE_TEXT_PX`], one line,
/// its cap box (Nunito's cap height, [`CAP_HEIGHT_EM`]) centred on `at.y` — the clause places the
/// shape name by its cap centre (y 21 ± 0.5) and the slope text by its ink (7 rows above, 6
/// below), not by the line box — aligned on `at.x` by `align`; not snapped. `(colour, under)`:
/// the text's at-rest colour and the pad under it, the ink drawn solid ([`solid_ink`]).
fn well_text(frame: &mut Frame, s: &str, at: Point, align: Alignment, ink: (Color, &[Color])) {
    let cap = k::VALUE_TEXT_PX * CAP_HEIGHT_EM;
    frame.fill_text(Text {
        content: s.to_owned(),
        position: at,
        color: solid_ink(ink.0, ink.1),
        size: Pixels(k::VALUE_TEXT_PX),
        line_height: LineHeight::Absolute(Pixels(cap)),
        font: k::VALUE_TEXT_FACE,
        align_x: align,
        align_y: Vertical::Center,
        ..Text::default()
    });
}

/// Each knob's value line for the panel showing `m` whose top-left pixel is `o`:
/// [`value_text`] in [`value_ink`], one left-aligned line in
/// [`k::VALUE_TEXT_FACE`] at [`k::VALUE_TEXT_PX`], line height 1, its line box's
/// top-left at [`KnobId::value_line`]; none where the line is empty (a gainless shape's
/// gain). An open typed field lies over its
/// line (the entry layer, above the panel).
fn draw_value_lines(frame: &mut Frame, o: Point, m: &Model, regions: &Regions) {
    for knob in KnobId::ALL {
        let Some((content, colour)) = value_line(knob, m) else {
            continue;
        };
        let at = knob.value_line(o, regions);
        frame.fill_text(Text {
            content,
            position: at,
            color: ink(colour),
            size: Pixels(k::VALUE_TEXT_PX),
            line_height: LineHeight::Absolute(Pixels(k::VALUE_TEXT_PX)),
            font: k::VALUE_TEXT_FACE,
            align_x: Alignment::Left,
            align_y: Vertical::Top,
            ..Text::default()
        });
    }
}

/// What knob `k`'s value line shows for the panel showing `m`: its text
/// ([`value_text`]) and ink ([`value_ink`] for its dimmed form); `None` where the line is empty.
#[must_use]
pub(crate) fn value_line(k: KnobId, m: &Model) -> Option<(String, Color)> {
    Some((value_text(k, &m.shown), value_ink(dimmed(k, m))?))
}

/// Knob `k`'s value line text for the shown band's values `p`: the knob's
/// value in the format its typed field opens with (`units::format`: `800.00 Hz`, `-4.00 dB`,
/// `Q: 2.500`).
#[must_use]
pub(crate) fn value_text(k: KnobId, p: &BandParams) -> String {
    match k {
        KnobId::Freq => format_frequency(p.freq_hz),
        KnobId::Gain => format_gain(p.gain_db),
        KnobId::Q => format_q(p.q),
    }
}

/// A value line's ink for a knob dimmed as `d`: `--bc-text` (the palette's
/// `panel_text`, `--c-ink`) in every state that shows it — bypassed and Q at 0 / 6 dB/oct
/// included —, the block's dim ink `--bc-ink-dim` at full strength on the whole dimmed Q
/// (Brickwall, Even Tilt); `None` on a gainless shape's gain (the line is empty).
#[must_use]
pub(crate) fn value_ink(d: Dimmed) -> Option<Color> {
    let palette = theme::palette();
    match d {
        Dimmed::NoValue => None,
        Dimmed::Whole => Some(palette.panel_ink_dim),
        Dimmed::No | Dimmed::Marks => Some(palette.panel_text),
    }
}

/// A knob label's colour on the block: [`label_colour`] — `--bc-text-2` (the
/// palette's `ink_2`) at rest; a dimmed or bypassed knob's by the dimmed rule or the bypassed form.
pub(crate) fn label_ink(d: Dimmed, bypassed: bool) -> Color {
    label_colour(d, bypassed)
}

/// Knob label `s` in `--fw-label` at `--fs-label` (`theme::FONT_SEMIBOLD`, `LABEL_PX`), one
/// left-aligned line, line height 1, its line box's top-left at `at`.
fn label(frame: &mut Frame, s: &str, at: Point, colour: Color) {
    frame.fill_text(Text {
        content: s.to_owned(),
        position: at,
        color: ink(colour),
        size: Pixels(LABEL_PX),
        line_height: LineHeight::Absolute(Pixels(LABEL_PX)),
        font: theme::FONT_SEMIBOLD,
        align_x: Alignment::Left,
        align_y: Vertical::Top,
        ..Text::default()
    });
}
