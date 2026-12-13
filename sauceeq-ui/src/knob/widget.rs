//! The knob as an iced widget (`iced::advanced::Widget`, canvas geometry).
//!
//! Look (SauceEQ's own): one flat disc 50 across
//! (`theme::KNOB_DISC_DIAMETER`) with no edge, a 6 px track with round caps over the 280° sweep,
//! the value arc over it from its origin in the injected accent colour, and a small ink head on
//! the value — bottom to top; on the gain and Q knobs a small default dot at the
//! default's angle under the head. A dimmed knob ([`Dimmed`]) fades
//! its ground and draws its marks in the block's dim ink; a bypassed band's knob ([`Knob::bypassed`])
//! lays its arc, dot and head as one faded layer over the disc and track. Under the
//! pointer the disc takes the band's pop at `--op-well-hover`, from the press to the release at
//! `--op-well-press` ([`Lit`]). Until part c2 the label below stays.
//!
//! Sizes: [`KnobSize`] scales the **press disc** the owner passes by 1: 1.16:
//! 1.56 — the function's hit area, [`KnobGeometry::radius`]; the drawn disc
//! ([`KnobGeometry::dial_radius`]) is the same at every size, inside it. Arcs:
//! [`ArcOrigin::Min`] draws from the sweep start, [`ArcOrigin::Default`] from the default's angle.
//!
//! The drawn sizes are the theme's knob constants; gesture rates live in [`super::constants`]. Gesture logic lives in
//! [`super::interaction`]; this file only translates iced events into
//! [`KnobEvent`]s and actions into the owner's messages, and takes the presses on the owner's
//! value text ([`Knob::value_area`]): their double-click is [`KnobAction::RequestTextEntry`].
//! A press is the second of a double-click by the app's one rule (`widgets::pairing`: the same
//! button, under 500 ms and at most 1 px from the first on each axis); a press whose turn changed
//! the value never starts a pair, so a quick press after a drag is a fresh press.

use std::time::Instant;

use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::text::Alignment;
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell};
use iced::alignment::Vertical;
use iced::widget::canvas::path::Arc;
use iced::widget::canvas::{Frame, LineCap, Path, Stroke, Text};
use iced::{
    Color, Element, Event, Length, Pixels, Point, Radians, Rectangle, Renderer, Size, Theme,
    Vector, mouse,
};

use super::constants::{
    KnobConstants, NORMALISED_MAX, NORMALISED_MIN, SWEEP_END_DEG, SWEEP_START_DEG,
};
use super::interaction::{self, KnobAction, KnobEvent, KnobState, Modifiers};
use crate::theme;
use crate::theme::{
    KNOB_ARC_MIN_DEG, KNOB_ARC_RADIUS_R, KNOB_ARC_WIDTH_R, KNOB_DEFAULT_DOT_AT_R,
    KNOB_DEFAULT_DOT_PX, KNOB_DISC_DIAMETER, KNOB_HEAD_PX,
};
use crate::widgets::pairing::Pairing;

// ---------------------------------------------------------------------------
// Geometry (pure, tested)
// ---------------------------------------------------------------------------

/// Knob size class (FREQ x 244–354 = 110 px, GAIN 128 px,
/// dynamic-range ring 172 px → 1 : 1.16 : 1.56).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum KnobSize {
    /// FREQ and Q (base diameter).
    #[default]
    Normal,
    /// GAIN: 1.16 × base.
    Gain,
    /// Ring around GAIN: 1.56 × base. Only the diameter is provided; the
    /// dynamic-range ring's own look is extended scope (not drawn
    /// differently here).
    Ring,
}

impl KnobSize {
    /// Diameter ratio to the base (FREQ) diameter.
    // 128 / 110 = 1.164, 172 / 110 = 1.564
    #[must_use]
    pub const fn ratio(self) -> f32 {
        match self {
            Self::Normal => 1.0,
            Self::Gain => 1.16,
            Self::Ring => 1.56,
        }
    }

    /// Label centre below the knob centre, in outer radii.
    // ("FREQ" rows 293–309 → centre 78 px below the
    // FREQ centre y 223, R 55 → 1.418; "GAIN" rows 303–315 → 92 px below the
    // GAIN centre y 217, R 64 → 1.4375). Ring reuses GAIN's (no label of its own).
    #[must_use]
    pub const fn label_offset_r(self) -> f32 {
        match self {
            Self::Normal => 78.0 / 55.0,
            Self::Gain | Self::Ring => 92.0 / 64.0,
        }
    }
}

/// Where the value arc starts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ArcOrigin {
    /// From the sweep start (FREQ).
    Min,
    /// From the default's normalised position (GAIN 0 dB, Q 1), where the knob draws its default
    /// dot.
    Default(f64),
}

/// Angle of a normalised value, degrees clockwise from 12 o'clock
/// (clamped to the sweep).
#[must_use]
pub fn angle_deg(normalised: f64) -> f64 {
    let v = if normalised.is_nan() {
        NORMALISED_MIN
    } else {
        normalised.clamp(NORMALISED_MIN, NORMALISED_MAX)
    };
    SWEEP_START_DEG + (SWEEP_END_DEG - SWEEP_START_DEG) * v
}

/// Value arc as (origin angle, value angle), degrees clockwise from 12 o'clock.
#[must_use]
pub fn arc_angles(origin: ArcOrigin, normalised: f64) -> (f64, f64) {
    let start = match origin {
        ArcOrigin::Min => SWEEP_START_DEG,
        ArcOrigin::Default(d) => angle_deg(d),
    };
    (start, angle_deg(normalised))
}

/// The value arc drawn, as (low angle, high angle) in degrees clockwise from 12 o'clock: from the
/// origin's angle to the value's, either way round; `None` when it is shorter than
/// [`KNOB_ARC_MIN_DEG`] of sweep (a value on its origin shows the head alone).
#[must_use]
pub fn value_arc(origin: ArcOrigin, normalised: f64) -> Option<(f64, f64)> {
    let (from, to) = arc_angles(origin, normalised);
    ((to - from).abs() >= KNOB_ARC_MIN_DEG).then(|| (from.min(to), from.max(to)))
}

/// The drawn disc's radius (`--sz-dial` / 2), the same for every [`KnobSize`].
pub const DIAL_RADIUS: f32 = KNOB_DISC_DIAMETER / 2.0;

/// Outer knob diameter for `size` at `base` (logical px).
#[must_use]
pub fn diameter(size: KnobSize, base: f32) -> f32 {
    base * size.ratio()
}

/// The default-marker row above the knob centre, in outer radii ("1" rows 144–155 over
/// the Q centre 223 → 73.5 px): no text is drawn there since part b2 (the default dot),
/// but [`KnobGeometry::marker_label`] keeps the row — `panel::placement::marker`
/// and the widget box's height read it.
const MARKER_LABEL_R: f32 = 73.5 / 55.0;
/// The widget box's half width, in press-disc radii: the room the hover glow had (the manual image
/// `knobs@2x.jpg`: ≈ 76 px at R 55). No glow is drawn; the box keeps this size so it
/// holds the press disc and today's label and marker rows.
const GLOW_EXTENT_R: f32 = 76.0 / 55.0;
/// Knob label size, logical px: `--fs-label` 10.5.
pub(crate) const LABEL_PX: f32 = 10.5;
/// Knob label face: Nunito 750 (`--fw-label`).
const LABEL_FACE: iced::Font = theme::FONT_SEMIBOLD;
/// Default-marker text size, logical px: 10.5. No text is drawn since
/// part b2 (the default dot); the theme's type-size test still pins it.
pub const MARKER_PX: f32 = 10.5;
/// Space kept below the label centre / above the marker centre, logical px.
const TEXT_HALF_EXTENT_PX: f32 = 7.0;

/// Every position the drawing needs, relative to the widget's top-left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KnobGeometry {
    /// Widget box size.
    pub size: Size,
    /// Knob centre.
    pub centre: Point,
    /// The press disc's radius (half the diameter [`KnobSize`] scales): the hit area, the
    /// function's.
    pub radius: f32,
    /// The drawn disc's radius, [`DIAL_RADIUS`] at every size.
    pub dial_radius: f32,
    /// Label centre.
    pub label: Point,
    /// Default-marker text centre.
    pub marker_label: Point,
}

impl KnobGeometry {
    /// Geometry for `size` at base diameter `base`.
    #[must_use]
    pub fn new(size: KnobSize, base: f32) -> Self {
        let r = diameter(size, base) / 2.0;
        let half_w = r * GLOW_EXTENT_R;
        let above = (r * GLOW_EXTENT_R).max(r * MARKER_LABEL_R + TEXT_HALF_EXTENT_PX);
        let label_dy = r * size.label_offset_r();
        let below = (r * GLOW_EXTENT_R).max(label_dy + TEXT_HALF_EXTENT_PX);
        let centre = Point::new(half_w, above);
        Self {
            size: Size::new(2.0 * half_w, above + below),
            centre,
            radius: r,
            dial_radius: DIAL_RADIUS,
            label: Point::new(centre.x, centre.y + label_dy),
            marker_label: Point::new(centre.x, centre.y - r * MARKER_LABEL_R),
        }
    }

    /// Whether `p` (widget-relative) is over the knob disc (hover/press hit area).
    #[must_use]
    pub fn hit(&self, p: Point) -> bool {
        p.distance(self.centre) <= self.radius
    }
}

/// Screen angle (radians clockwise from +x) of a clock angle in degrees.
fn screen_angle(clock_deg: f64) -> Radians {
    Radians((clock_deg as f32 - 90.0).to_radians())
}

/// `c` at opacity `a` over the opaque `under`, as one opaque colour (exact over a flat ground).
fn over(under: Color, c: Color, a: f32) -> Color {
    let ch = |u: f32, v: f32| u + a * (v - u);
    Color::from_rgb(ch(under.r, c.r), ch(under.g, c.g), ch(under.b, c.b))
}

/// How a knob shows that it is unavailable (the one dimmed rule): *which* knob
/// dims and for which state is the owner's (the panel's `Dims`, function); how it is drawn is
/// here. What dims is the ground — disc, track and arc as one layer at `--op-dim` over the block —
/// and every mark on it takes the block's dim ink `--bc-ink-dim` at full strength.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Dimmed {
    /// Not dimmed.
    #[default]
    No,
    /// Case (b) of the dimmed rule, Q at 0 and 6 dB/oct: only the label and the default dot take the dim ink;
    /// disc, track, arc and head as at rest.
    Marks,
    /// Case (c) of the dimmed rule, Q of Brickwall and Even Tilt: the ground faded with its arc; the head, the
    /// default dot and the label in the dim ink.
    Whole,
    /// Case (a) of the dimmed rule, gain of a shape without gain: the ground faded with no arc and no head; the
    /// default dot and the label in the dim ink.
    NoValue,
}

impl Dimmed {
    /// Whether the ground (disc, track, arc) is faded.
    const fn faded(self) -> bool {
        matches!(self, Self::Whole | Self::NoValue)
    }

    /// Whether the marks (label, default dot) take the dim ink.
    const fn marks(self) -> bool {
        !matches!(self, Self::No)
    }
}

/// What the pointer shows on a knob: the disc's tint.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Lit {
    /// No tint.
    #[default]
    Rest,
    /// The pointer in the press disc: the pop at `--op-well-hover`, at once on
    /// entering and gone at once on leaving.
    Hover,
    /// From a left press on the knob to its release, wherever the pointer goes — a drag, a
    /// Ctrl+click, either press of a double-click: the pop at `--op-well-press`.
    Press,
}

impl Lit {
    /// The knob's look with the pointer `over` its press disc and a left press on it `held`
    /// (from the press to the release). A dimmed knob lights under the pointer like any knob and
    /// takes no pressed look: pressed, it stays as pointed at (every case of it).
    #[must_use]
    pub const fn of(over: bool, held: bool, dimmed: Dimmed) -> Self {
        let pressed = held && matches!(dimmed, Dimmed::No);
        if pressed {
            Self::Press
        } else if over {
            Self::Hover
        } else {
            Self::Rest
        }
    }
}

/// The point of the track's band (centre radius `arc_r`, half width `half_w`, round caps, over
/// the sweep around `c`) nearest to `p`, or `p` itself inside it: the head and the default dot of
/// a bypassed knob find the part of them that lies over the track by mapping their outline onto
/// it ("the head's middle, r 16 … 22, over the track").
fn onto_track(c: Point, arc_r: f32, half_w: f32, p: Point) -> Point {
    let (dx, dy) = (p.x - c.x, p.y - c.y);
    let clock = f64::from(dx.atan2(-dy).to_degrees());
    let on_line = if (SWEEP_START_DEG..=SWEEP_END_DEG).contains(&clock) {
        let r = dx.hypot(dy).max(f32::EPSILON);
        Point::new(c.x + dx / r * arc_r, c.y + dy / r * arc_r)
    } else {
        let end = |deg: f64| {
            let (sin, cos) = screen_angle(deg).0.sin_cos();
            Point::new(c.x + arc_r * cos, c.y + arc_r * sin)
        };
        let (a, b) = (end(SWEEP_START_DEG), end(SWEEP_END_DEG));
        if p.distance(a) <= p.distance(b) { a } else { b }
    };
    let d = p.distance(on_line);
    if d <= half_w {
        p
    } else {
        let k = half_w / d;
        Point::new(
            on_line.x + (p.x - on_line.x) * k,
            on_line.y + (p.y - on_line.y) * k,
        )
    }
}

/// Points around the circle `at` / `r` for the bypassed group's track part.
const GROUP_OUTLINE_POINTS: usize = 48;

// ---------------------------------------------------------------------------
// Widget
// ---------------------------------------------------------------------------

/// The hover readout the knob asks the overlay manager to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoverReadout {
    /// Parameter name (the knob label).
    pub name: String,
    /// Formatted value.
    pub value: String,
}

/// What the knob reports to its owner.
#[derive(Debug, Clone, PartialEq)]
pub enum KnobOutput {
    /// A gesture action ([`KnobAction::Hover`] is never sent here; it
    /// becomes [`KnobOutput::Hover`]).
    Action(KnobAction),
    /// Show (`Some`) or hide (`None`) the name/value readout.
    /// Re-sent with the new value after every `Set` while it is shown.
    Hover(Option<HoverReadout>),
}

/// A knob. The owner holds the parameter; the knob reports gestures through
/// `on_output` in normalised units (0..=1) and the owner maps them to
/// Hz/dB/Q with `sauceeq_dsp::units`.
pub struct Knob<'a, Message> {
    label: &'a str,
    normalised: f64,
    on_output: Box<dyn Fn(KnobOutput) -> Message + 'a>,
    format: Box<dyn Fn(f64) -> String + 'a>,
    size: KnobSize,
    base_diameter: f32,
    origin: ArcOrigin,
    accent: Color,
    dimmed: Dimmed,
    bypassed: bool,
    ground: Color,
    /// The band controls' fade value the knob is drawn at ([`Knob::faded`]).
    fade: f32,
    consts: KnobConstants,
    value_area: Option<Rectangle>,
}

impl<'a, Message> Knob<'a, Message> {
    /// A knob labelled `label` at `normalised`, reporting through `on_output`.
    /// Defaults: [`KnobSize::Normal`], base diameter 57.6 px (the manual image's 110 px at
    /// 2× scaled to the 1200 × 720 reference panel width 462 / 441),
    /// [`ArcOrigin::Min`], accent `theme::ACCENT`, value shown as a percentage.
    pub fn new(
        label: &'a str,
        normalised: f64,
        on_output: impl Fn(KnobOutput) -> Message + 'a,
    ) -> Self {
        Self {
            label,
            normalised,
            on_output: Box::new(on_output),
            format: Box::new(sauceeq_dsp::units::format::format_percent),
            size: KnobSize::Normal,
            base_diameter: REFERENCE_BASE_DIAMETER,
            origin: ArcOrigin::Min,
            accent: theme::palette().accent,
            dimmed: Dimmed::No,
            bypassed: false,
            ground: theme::palette().panel_bg,
            fade: 1.0,
            consts: KnobConstants::default(),
            value_area: None,
        }
    }

    /// Size class and the base (FREQ) diameter it scales.
    #[must_use]
    pub fn size(mut self, size: KnobSize, base_diameter: f32) -> Self {
        self.size = size;
        self.base_diameter = base_diameter;
        self
    }

    /// Arc origin.
    #[must_use]
    pub fn arc_origin(mut self, origin: ArcOrigin) -> Self {
        self.origin = origin;
        self
    }

    /// Arc colour (`--bc-dial-arc` = `--b-line`): the band's line tone, `--c-ink-2` for several
    /// bands. The hover and press tints take the pop that goes with it (`--bc-hover` = `--b-pop`,
    /// [`theme::Palette::pop_of`]).
    #[must_use]
    pub fn accent(mut self, colour: Color) -> Self {
        self.accent = colour;
        self
    }

    /// How the knob shows that it is unavailable (default [`Dimmed::No`]).
    #[must_use]
    pub fn dimmed(mut self, dimmed: Dimmed) -> Self {
        self.dimmed = dimmed;
        self
    }

    /// The shown band is bypassed: the value arc, the default dot and the
    /// head as one layer at `--op-dim` over the disc and the track (each part at rest inside
    /// it); the label at `--op-dim-text`. A part [`Dimmed`] names keeps its dimmed form.
    #[must_use]
    pub fn bypassed(mut self, on: bool) -> Self {
        self.bypassed = on;
        self
    }

    /// The flat ground the knob sits on (default the palette's `panel_bg`): a dimmed knob's faded
    /// ground is each part at `--op-dim` over it.
    #[must_use]
    pub fn ground(mut self, colour: Color) -> Self {
        self.ground = colour;
        self
    }

    /// The knob drawn at the band controls' fade value `fade` (`crate::panel::fade`): the disc,
    /// track, arc and label — the disc and track pre-composited over the ground included — at
    /// their own alpha × `fade`; the marks (default dot, head) solid, in the colour one layer
    /// fading over the plot ground gives them (`crate::panel::fade::solid`); at 1 (the default)
    /// exactly as unfaded. Drawing only.
    #[must_use]
    pub fn faded(mut self, fade: f32) -> Self {
        self.fade = fade;
        self
    }

    /// Normalised value → readout text (e.g. via `units::format`).
    #[must_use]
    pub fn format(mut self, f: impl Fn(f64) -> String + 'a) -> Self {
        self.format = Box::new(f);
        self
    }

    /// Gesture rates (defaults to [`KnobConstants::default`]).
    #[must_use]
    pub fn constants(mut self, consts: KnobConstants) -> Self {
        self.consts = consts;
        self
    }

    /// Where the owner draws the knob's value text, from the knob's top-left (it may lie outside
    /// the knob's bounds): a left press there is the knob's and turns nothing; the second press
    /// of a double-click there is [`KnobAction::RequestTextEntry`]; a Ctrl+press there (Cmd on
    /// macOS) is [`KnobAction::ResetToDefault`], as on the disc, and opens no field. The disc and
    /// the value text pair their presses apart (a press on one breaks a double-click on the
    /// other). No hover look. Default none.
    #[must_use]
    pub fn value_area(mut self, area: Rectangle) -> Self {
        self.value_area = Some(area);
        self
    }

    fn geometry(&self) -> KnobGeometry {
        KnobGeometry::new(self.size, self.base_diameter)
    }

    fn readout(&self, normalised: f64) -> HoverReadout {
        HoverReadout {
            name: self.label.to_owned(),
            value: (self.format)(normalised),
        }
    }
}

/// Base (FREQ/Q) diameter at the 1200 × 720 reference window: the manual image's 110 px at
/// 2× = 55 logical px in a 441 px panel; the reference panel is 462 px.
pub const REFERENCE_BASE_DIAMETER: f32 = 55.0 * 462.0 / 441.0;

/// Widget tree state.
#[derive(Debug, Clone)]
struct State {
    knob: KnobState,
    /// The disc's presses (`widgets::pairing`).
    clicks: Pairing,
    /// The presses on the value text ([`Knob::value_area`]).
    value_clicks: Pairing,
    mods: Modifiers,
    /// Time of the previous drag event (press or move).
    last_drag_event: Option<Instant>,
    /// A left press on the knob is held (any modifiers, any click count) until the left release:
    /// the press tint's state. Drawing only; routes nothing.
    held: bool,
}

impl State {
    fn new(normalised: f64) -> Self {
        // A knob made while a key is held (a band's knobs at a Shift click on its dot) knows it
        // from its first event (issue #38).
        let held = crate::keys::held_now();
        Self {
            knob: KnobState::new(normalised),
            clicks: Pairing::default(),
            value_clicks: Pairing::default(),
            mods: Modifiers {
                shift: held.shift(),
                command: held.command(),
            },
            last_drag_event: None,
            held: false,
        }
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Knob<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::new(self.normalised))
    }

    fn size(&self) -> Size<Length> {
        let s = self.geometry().size;
        Size::new(Length::Fixed(s.width), Length::Fixed(s.height))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let s = self.geometry().size;
        layout::atomic(limits, s.width, s.height)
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
        let state = tree.state.downcast_mut::<State>();
        if state.knob.dragging.is_none() {
            // Between gestures the owner's value is the truth.
            state.knob.normalised = interaction::KnobState::new(self.normalised).normalised;
        }
        let bounds = layout.bounds();
        let geometry = self.geometry();
        let over = cursor.position_in(bounds).is_some_and(|p| geometry.hit(p));
        let on_value = !over
            && cursor.position().is_some_and(|p| {
                let p = Point::new(p.x - bounds.x, p.y - bounds.y);
                self.value_area.is_some_and(|a| a.contains(p))
            });
        let now = Instant::now();

        let mut events: Vec<KnobEvent> = Vec::new();
        let mut capture = false;
        match event {
            // A `ModifiersChanged` names the held modifiers, a focus change clears them.
            e if let Some(m) = crate::keys::held_after(e) => {
                state.mods = Modifiers {
                    shift: m.shift(),
                    command: m.command(),
                };
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if over != state.knob.hovered {
                    events.push(if over {
                        KnobEvent::Enter
                    } else {
                        KnobEvent::Leave
                    });
                }
                if state.knob.dragging.is_some() {
                    let dt_s = state
                        .last_drag_event
                        .map_or(0.0, |t| now.duration_since(t).as_secs_f64());
                    state.last_drag_event = Some(now);
                    events.push(KnobEvent::Move {
                        y: position.y,
                        dt_s,
                        mods: state.mods,
                    });
                    capture = true;
                }
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                if state.knob.hovered {
                    events.push(KnobEvent::Leave);
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if over => {
                if let Some(p) = cursor.position() {
                    let clicks = if state.clicks.press(mouse::Button::Left, p, now) {
                        2
                    } else {
                        1
                    };
                    state.value_clicks = Pairing::default();
                    state.last_drag_event = Some(now);
                    state.held = true;
                    if !state.knob.hovered {
                        events.push(KnobEvent::Enter);
                    }
                    events.push(KnobEvent::Press {
                        y: p.y,
                        mods: state.mods,
                        clicks,
                    });
                    capture = true;
                }
            }
            // A press on the value text while no turn is held: Ctrl resets, a double-click asks
            // for entry.
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if on_value && state.knob.dragging.is_none() =>
            {
                state.clicks = Pairing::default();
                let p = cursor.position().unwrap_or(Point::ORIGIN);
                let paired = state.value_clicks.press(mouse::Button::Left, p, now);
                let action = if state.mods.command {
                    state.value_clicks = Pairing::default();
                    Some(KnobAction::ResetToDefault)
                } else {
                    paired.then_some(KnobAction::RequestTextEntry)
                };
                if let Some(action) = action {
                    shell.publish((self.on_output)(KnobOutput::Action(action)));
                }
                capture = true;
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.held {
                    state.held = false;
                    shell.request_redraw();
                }
                if let Some(drag) = state.knob.dragging {
                    // A press that turned the knob is no first click of a double-click.
                    if drag.began {
                        state.clicks = Pairing::default();
                    }
                    events.push(KnobEvent::Release);
                    capture = true;
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if over => {
                let notches = match *delta {
                    mouse::ScrollDelta::Lines { y, .. } => f64::from(y),
                    mouse::ScrollDelta::Pixels { y, .. } => {
                        f64::from(y) / self.consts.wheel_px_per_notch
                    }
                };
                events.push(KnobEvent::Wheel {
                    notches,
                    mods: state.mods,
                });
                capture = true;
            }
            _ => {}
        }

        let before = (
            state.knob.hovered,
            state.knob.dragging.is_some(),
            state.held,
        );
        for e in events {
            let (next, actions) = interaction::handle(state.knob, e, &self.consts);
            state.knob = next;
            for action in actions {
                match action {
                    KnobAction::Hover(on) => {
                        let readout = on.then(|| self.readout(state.knob.normalised));
                        shell.publish((self.on_output)(KnobOutput::Hover(readout)));
                    }
                    KnobAction::Set(v) => {
                        shell.publish((self.on_output)(KnobOutput::Action(action)));
                        if state.knob.hovered || state.knob.dragging.is_some() {
                            let readout = self.readout(v);
                            shell.publish((self.on_output)(KnobOutput::Hover(Some(readout))));
                        }
                    }
                    other => shell.publish((self.on_output)(KnobOutput::Action(other))),
                }
            }
        }
        if (
            state.knob.hovered,
            state.knob.dragging.is_some(),
            state.held,
        ) != before
        {
            shell.request_redraw();
        }
        if capture {
            shell.capture_event();
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let geometry = self.geometry();
        // The hover is drawn from the cursor (so a scene's cursor shows it), the press from the
        // held press or an active drag.
        let over = cursor.position_in(bounds).is_some_and(|p| geometry.hit(p));
        let held = state.held || state.knob.dragging.is_some();
        let lit = Lit::of(over, held, self.dimmed);
        let value = if state.knob.dragging.is_some() {
            state.knob.normalised
        } else {
            self.normalised
        };
        let mut frame = Frame::new(renderer, bounds.size());
        draw_knob(
            &mut frame,
            &geometry,
            &Look {
                label: self.label,
                origin: self.origin,
                accent: self.accent,
                dimmed: self.dimmed,
                bypassed: self.bypassed,
                ground: self.ground,
                fade: self.fade,
                lit,
            },
            value,
        );
        let geometry_out = frame.into_geometry();
        renderer.with_translation(Vector::new(bounds.x, bounds.y), |r| {
            r.draw_geometry(geometry_out);
        });
    }
}

impl<'a, Message: 'a> From<Knob<'a, Message>> for Element<'a, Message> {
    fn from(knob: Knob<'a, Message>) -> Self {
        Element::new(knob)
    }
}

/// A knob label's colour (the panel's labels and the knob's own): the block's dim ink at full
/// strength when the knob is dimmed, `--c-ink-2` at `--op-dim-text` when the
/// shown band is bypassed (the dimmed rule wins: a text is never faded twice), else
/// `--bc-text-2`, the palette's `ink_2`.
#[must_use]
pub fn label_colour(dimmed: Dimmed, bypassed: bool) -> Color {
    let palette = theme::palette();
    if dimmed.marks() {
        palette.panel_ink_dim
    } else if bypassed {
        Color {
            a: palette.dim_text_alpha,
            ..palette.ink_2
        }
    } else {
        palette.ink_2
    }
}

/// Drawing inputs besides geometry and value.
struct Look<'a> {
    label: &'a str,
    origin: ArcOrigin,
    accent: Color,
    dimmed: Dimmed,
    bypassed: bool,
    ground: Color,
    fade: f32,
    lit: Lit,
}

/// Paints one knob into `frame` (widget-relative coordinates): disc, track, value arc, default
/// dot, head, bottom to top; a dimmed knob by the dimmed rule, a
/// bypassed band's by the bypassed form. The label is today's until part c2.
fn draw_knob(frame: &mut Frame, g: &KnobGeometry, look: &Look<'_>, value: f64) {
    let c = g.centre;
    let palette = theme::palette();
    let dim = look.dimmed;
    // Every colour painted, at its own alpha × the band controls' fade value; the marks solid
    // over the plot ground (`solid`).
    let ink = |colour: Color| crate::panel::fade::faded(colour, look.fade);
    let solid = |c: Color, under: &[Color]| crate::panel::fade::solid_at(c, under, look.fade);
    // The faded ground: each part at `--op-dim` over the flat block (the layer is
    // opaque inside, so each part's own colour over the block is exact).
    let ground = |colour: Color| {
        if dim.faded() {
            over(look.ground, colour, theme::DIM)
        } else {
            colour
        }
    };
    // The bypassed group: the arc, the dot and the head each at `--op-dim` over what lies under
    // it, the track or the disc — a part the dimmed rule names keeps its own form.
    let group = look.bypassed && !dim.faded();

    // The disc: one flat fill of r 25, no edge, under the pointer or pressed tinted
    // by the arc's pop over the well, under the track; a dimmed knob's tint
    // is ground and fades with it.
    let well = palette.knob_body_top;
    let pop = palette.pop_of(look.accent);
    let disc = match look.lit {
        Lit::Rest => well,
        Lit::Hover => over(well, pop, palette.well_hover),
        Lit::Press => over(well, pop, palette.well_press),
    };
    frame.fill(&Path::circle(c, g.dial_radius), ink(ground(disc)));

    // The track over the whole sweep and the value arc over it: centre radius 19, 6 wide, round
    // caps; no arc shorter than 0.05° of sweep, none on a knob with no value.
    let arc_r = g.dial_radius * KNOB_ARC_RADIUS_R;
    let half_w = g.dial_radius * KNOB_ARC_WIDTH_R / 2.0;
    let ring = |lo: f64, hi: f64| {
        Path::new(|b| {
            b.arc(Arc {
                center: c,
                radius: arc_r,
                start_angle: screen_angle(lo),
                end_angle: screen_angle(hi),
            });
        })
    };
    let stroke = |colour: Color| {
        Stroke::default()
            .with_color(ink(colour))
            .with_width(2.0 * half_w)
            .with_line_cap(LineCap::Round)
    };
    let track = palette.knob_track;
    frame.stroke(&ring(SWEEP_START_DEG, SWEEP_END_DEG), stroke(ground(track)));
    let shows_value = dim != Dimmed::NoValue;
    if let Some((lo, hi)) = value_arc(look.origin, value).filter(|_| shows_value) {
        let arc = if group {
            over(track, look.accent, theme::DIM)
        } else {
            ground(look.accent)
        };
        frame.stroke(&ring(lo, hi), stroke(arc));
    }

    // A mark (default dot, head) of radius `r` at `at`: in the dim ink at full strength when the
    // dimmed rule names it; in the bypassed group over the disc, and over the track where its
    // outline mapped onto the track's band lies; else in its own colour.
    let mark = |frame: &mut Frame, at: Point, r: f32, colour: Color, dimmed: bool| {
        let on_disc = [look.ground, ground(disc)];
        if dimmed {
            frame.fill(&Path::circle(at, r), solid(palette.panel_ink_dim, &on_disc));
        } else if group {
            let on = over(disc, colour, theme::DIM);
            frame.fill(&Path::circle(at, r), solid(on, &on_disc));
            let on_track = Path::new(|b| {
                for i in 0..GROUP_OUTLINE_POINTS {
                    let t = i as f32 / GROUP_OUTLINE_POINTS as f32 * std::f32::consts::TAU;
                    let p = Point::new(at.x + r * t.cos(), at.y + r * t.sin());
                    let q = onto_track(c, arc_r, half_w, p);
                    if i == 0 {
                        b.move_to(q);
                    } else {
                        b.line_to(q);
                    }
                }
                b.close();
            });
            let on = over(track, colour, theme::DIM);
            frame.fill(&on_track, solid(on, &[look.ground, disc, track]));
        } else {
            frame.fill(&Path::circle(at, r), solid(colour, &on_disc));
        }
    };
    let polar = |deg: f64, radius: f32| {
        let (sin, cos) = screen_angle(deg).0.sin_cos();
        Point::new(c.x + radius * cos, c.y + radius * sin)
    };

    // The default dot: r 1.8 at r 23.6 on the default's angle, gain and Q only, under
    // the head.
    if let ArcOrigin::Default(d) = look.origin {
        let at = polar(angle_deg(d), g.dial_radius * KNOB_DEFAULT_DOT_AT_R);
        mark(frame, at, KNOB_DEFAULT_DOT_PX, palette.ink_2, dim.marks());
    }

    // The head: r 4.5 in ink on the value's angle at the arc's radius, drawn last;
    // none on a knob with no value.
    if shows_value {
        let at = polar(angle_deg(value), arc_r);
        mark(frame, at, KNOB_HEAD_PX, palette.ink, dim == Dimmed::Whole);
    }

    // Label below.
    frame.fill_text(Text {
        content: look.label.to_owned(),
        position: g.label,
        color: ink(label_colour(dim, look.bypassed)),
        size: Pixels(LABEL_PX),
        font: LABEL_FACE,
        align_x: Alignment::Center,
        align_y: Vertical::Center,
        ..Text::default()
    });
}

#[cfg(test)]
#[path = "knob_product_tests.rs"]
mod knob_product_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diameters_at_100_px_base() {
        for (size, expected) in [
            (KnobSize::Normal, 100.0),
            (KnobSize::Gain, 116.0),
            (KnobSize::Ring, 156.0),
        ] {
            let d = diameter(size, 100.0);
            assert!((d - expected).abs() <= 0.5, "{size:?}: {d}");
            let g = KnobGeometry::new(size, 100.0);
            assert!(
                (2.0 * g.radius - expected).abs() <= 0.5,
                "{size:?}: {}",
                g.radius
            );
        }
    }

    #[test]
    fn arc_start_for_min_and_default() {
        // Min: from the sweep start whatever the value.
        assert_eq!(arc_angles(ArcOrigin::Min, 0.7).0, SWEEP_START_DEG);
        assert_eq!(
            arc_angles(ArcOrigin::Min, 0.0),
            (SWEEP_START_DEG, SWEEP_START_DEG)
        );
        // Default at mid-range (GAIN 0 dB, Q 1 on the provisional range): 12 o'clock.
        let gain_default = sauceeq_dsp::units::gain::db_to_normalized(0.0);
        assert_eq!(arc_angles(ArcOrigin::Default(gain_default), 0.2).0, 0.0);
        let q_default = sauceeq_dsp::units::q::q_to_normalized(1.0);
        assert!(arc_angles(ArcOrigin::Default(q_default), 0.2).0.abs() < 1e-9);
        // The arc end is the value's angle.
        assert_eq!(arc_angles(ArcOrigin::Min, 1.0).1, SWEEP_END_DEG);
        assert_eq!(arc_angles(ArcOrigin::Default(0.5), 0.5), (0.0, 0.0));
    }

    #[test]
    fn angles_clamp_and_are_linear() {
        assert_eq!(angle_deg(-1.0), SWEEP_START_DEG);
        assert_eq!(angle_deg(2.0), SWEEP_END_DEG);
        assert_eq!(angle_deg(f64::NAN), SWEEP_START_DEG);
        assert!((angle_deg(0.25) - (SWEEP_START_DEG + 0.25 * 280.0)).abs() < 1e-9);
    }

    #[test]
    fn screen_angle_maps_clock_to_canvas() {
        use std::f32::consts::PI;
        // 12 o'clock is -90° on the canvas (y down, clockwise from +x).
        assert!((screen_angle(0.0).0 + PI / 2.0).abs() < 1e-6);
        assert!((screen_angle(90.0).0).abs() < 1e-6);
    }

    #[test]
    fn hit_area_is_the_disc() {
        let g = KnobGeometry::new(KnobSize::Normal, 100.0);
        assert!(g.hit(g.centre));
        assert!(g.hit(Point::new(g.centre.x + 49.9, g.centre.y)));
        assert!(!g.hit(Point::new(g.centre.x + 50.1, g.centre.y)));
    }

    #[test]
    fn label_sits_below_and_marker_above() {
        let g = KnobGeometry::new(KnobSize::Normal, 110.0);
        assert!((g.label.y - g.centre.y - 78.0).abs() < 1e-3);
        assert!((g.centre.y - g.marker_label.y - 73.5).abs() < 1e-3);
        assert!(g.label.y + TEXT_HALF_EXTENT_PX <= g.size.height + 1e-3);
        assert!(g.marker_label.y - TEXT_HALF_EXTENT_PX >= -1e-3);
    }

    // --- Event wiring (iced events → KnobOutput), through iced_test's simulator.

    use iced::keyboard::{self, Modifiers as IcedModifiers};
    use iced::mouse::{Button, ScrollDelta};
    use iced_test::simulator;

    fn knob_element(value: f64) -> Element<'static, KnobOutput> {
        Knob::new("GAIN", value, |o| o)
            .size(KnobSize::Normal, 100.0)
            .format(|v| format!("{v:.2}"))
            .into()
    }

    fn moved(p: Point) -> Event {
        Event::Mouse(mouse::Event::CursorMoved { position: p })
    }

    fn pressed() -> Event {
        Event::Mouse(mouse::Event::ButtonPressed(Button::Left))
    }

    fn released() -> Event {
        Event::Mouse(mouse::Event::ButtonReleased(Button::Left))
    }

    fn readout(value: &str) -> KnobOutput {
        KnobOutput::Hover(Some(HoverReadout {
            name: "GAIN".to_owned(),
            value: value.to_owned(),
        }))
    }

    #[test]
    fn widget_hover_requests_readout_and_hides_it() {
        let centre = KnobGeometry::new(KnobSize::Normal, 100.0).centre;
        let mut ui = simulator(knob_element(0.5));
        ui.point_at(centre);
        let _ = ui.simulate([moved(centre)]);
        let outside = Point::new(1.0, 1.0);
        ui.point_at(outside);
        let _ = ui.simulate([moved(outside)]);
        let got: Vec<KnobOutput> = ui.into_messages().collect();
        assert_eq!(got, vec![readout("0.50"), KnobOutput::Hover(None)]);
    }

    #[test]
    fn widget_drag_up_is_one_bracketed_gesture() {
        let centre = KnobGeometry::new(KnobSize::Normal, 100.0).centre;
        let up = Point::new(centre.x, centre.y - 20.0);
        let mut ui = simulator(knob_element(0.5));
        ui.point_at(centre);
        let _ = ui.simulate([moved(centre), pressed()]);
        ui.point_at(up);
        let _ = ui.simulate([moved(up), released()]);
        let got: Vec<KnobOutput> = ui.into_messages().collect();
        let v = 0.5 + 20.0 / crate::knob::constants::DRAG_PX_FULL_RANGE_PLACEHOLDER;
        assert_eq!(
            got,
            vec![
                readout("0.50"),
                KnobOutput::Action(KnobAction::BeginEdit),
                KnobOutput::Action(KnobAction::Set(v)),
                readout(&format!("{v:.2}")),
                KnobOutput::Action(KnobAction::EndEdit),
            ]
        );
    }

    #[test]
    fn widget_double_click_resets() {
        let centre = KnobGeometry::new(KnobSize::Normal, 100.0).centre;
        let mut ui = simulator(knob_element(0.5));
        ui.point_at(centre);
        let _ = ui.simulate([moved(centre), pressed(), released(), pressed(), released()]);
        let got: Vec<KnobOutput> = ui.into_messages().collect();
        assert_eq!(
            got,
            vec![
                readout("0.50"),
                KnobOutput::Action(KnobAction::ResetToDefault)
            ]
        );
    }

    /// The value text's area for these tests: 60 × 20 to the right of a 100 px knob, outside
    /// its bounds.
    const VALUE_AREA: Rectangle = Rectangle {
        x: 120.0,
        y: 40.0,
        width: 60.0,
        height: 20.0,
    };

    fn knob_with_value(value: f64) -> Element<'static, KnobOutput> {
        Knob::new("GAIN", value, |o| o)
            .size(KnobSize::Normal, 100.0)
            .format(|v| format!("{v:.2}"))
            .value_area(VALUE_AREA)
            .into()
    }

    /// Runs `events` with the pointer at each given point, returning every action published.
    fn actions_of(
        element: Element<'static, KnobOutput>,
        steps: &[(Point, Event)],
    ) -> Vec<KnobAction> {
        let mut ui = simulator(element);
        for (p, e) in steps {
            ui.point_at(*p);
            let _ = ui.simulate([moved(*p), e.clone()]);
        }
        ui.into_messages()
            .filter_map(|m| match m {
                KnobOutput::Action(a) => Some(a),
                KnobOutput::Hover(_) => None,
            })
            .collect()
    }

    #[test]
    fn double_click_on_the_value_text_asks_for_entry() {
        let v = VALUE_AREA.center();
        let got = actions_of(
            knob_with_value(0.5),
            &[
                (v, pressed()),
                (v, released()),
                (v, pressed()),
                (v, released()),
            ],
        );
        assert_eq!(got, vec![KnobAction::RequestTextEntry]);
    }

    #[test]
    fn a_click_or_drag_on_the_value_text_changes_nothing() {
        let v = VALUE_AREA.center();
        let up = Point::new(v.x, v.y - 30.0);
        let got = actions_of(knob_with_value(0.5), &[(v, pressed()), (up, released())]);
        assert_eq!(got, vec![], "no turn, no entry, no reset");
        // Without a value area the same double-click is nobody's.
        let got = actions_of(
            knob_element(0.5),
            &[
                (v, pressed()),
                (v, released()),
                (v, pressed()),
                (v, released()),
            ],
        );
        assert_eq!(got, vec![]);
    }

    #[test]
    fn disc_and_value_text_count_their_presses_apart() {
        let centre = KnobGeometry::new(KnobSize::Normal, 100.0).centre;
        let v = VALUE_AREA.center();
        // Disc, then value text: no double-click on either.
        let got = actions_of(
            knob_with_value(0.5),
            &[
                (centre, pressed()),
                (centre, released()),
                (v, pressed()),
                (v, released()),
            ],
        );
        assert_eq!(got, vec![]);
        // Value text, then disc: no reset.
        let got = actions_of(
            knob_with_value(0.5),
            &[
                (v, pressed()),
                (v, released()),
                (centre, pressed()),
                (centre, released()),
            ],
        );
        assert_eq!(got, vec![]);
    }

    /// A drag (30 px up and back to the press row, the turn begun), then a press at once on the
    /// same spot: a fresh press that turns, never a reset (a press that turned the knob starts
    /// no double-click). A second press 2 px from the first is a fresh press too
    /// (`widgets::pairing`: at most 1 px on each axis).
    #[test]
    fn a_press_after_a_drag_or_2_px_away_is_no_double_click() {
        let c = KnobGeometry::new(KnobSize::Normal, 100.0).centre;
        let up = |d: f32| Point::new(c.x, c.y - d);
        let got = actions_of(
            knob_with_value(0.5),
            &[
                (c, pressed()),
                (up(30.0), moved(up(30.0))),
                (c, released()),
                (c, pressed()),
                (up(10.0), released()),
            ],
        );
        assert!(!got.contains(&KnobAction::ResetToDefault), "{got:?}");
        let ends = got.iter().filter(|a| **a == KnobAction::EndEdit).count();
        assert_eq!(ends, 2, "two turns: {got:?}");
        let off = Point::new(c.x + 2.0, c.y);
        let got = actions_of(
            knob_with_value(0.5),
            &[
                (c, pressed()),
                (c, released()),
                (off, pressed()),
                (off, released()),
            ],
        );
        assert_eq!(got, vec![], "2 px apart: two single clicks");
        let near = Point::new(c.x + 1.0, c.y + 1.0);
        let got = actions_of(
            knob_with_value(0.5),
            &[
                (c, pressed()),
                (c, released()),
                (near, pressed()),
                (near, released()),
            ],
        );
        assert_eq!(
            got,
            vec![KnobAction::ResetToDefault],
            "1 px apart: a double-click"
        );
    }

    /// Ctrl+click on the value text resets, as on the disc, and a Ctrl+double-click there is
    /// two resets (the owner does nothing for the second at the default), never typed entry.
    #[test]
    fn ctrl_click_on_the_value_text_resets() {
        let v = VALUE_AREA.center();
        let ctrl = Event::Keyboard(keyboard::Event::ModifiersChanged(IcedModifiers::COMMAND));
        let mut ui = simulator(knob_with_value(0.3));
        ui.point_at(v);
        let _ = ui.simulate([ctrl, moved(v), pressed(), released(), pressed(), released()]);
        let got: Vec<KnobOutput> = ui.into_messages().collect();
        let reset = KnobOutput::Action(KnobAction::ResetToDefault);
        assert_eq!(got, vec![reset.clone(), reset]);
    }

    #[test]
    fn widget_ctrl_click_resets() {
        let centre = KnobGeometry::new(KnobSize::Normal, 100.0).centre;
        let mut ui = simulator(knob_element(0.3));
        ui.point_at(centre);
        let _ = ui.simulate([
            Event::Keyboard(keyboard::Event::ModifiersChanged(IcedModifiers::COMMAND)),
            moved(centre),
            pressed(),
            released(),
        ]);
        let got: Vec<KnobOutput> = ui.into_messages().collect();
        assert_eq!(
            got,
            vec![
                readout("0.30"),
                KnobOutput::Action(KnobAction::ResetToDefault)
            ]
        );
    }

    #[test]
    fn widget_wheel_and_shift_wheel() {
        let centre = KnobGeometry::new(KnobSize::Normal, 100.0).centre;
        let notch = crate::knob::constants::WHEEL_NOTCH_PLACEHOLDER;
        let fine = crate::knob::constants::FINE_RATIO_PLACEHOLDER;
        let wheel = Event::Mouse(mouse::Event::WheelScrolled {
            delta: ScrollDelta::Lines { x: 0.0, y: 1.0 },
        });
        let mut ui = simulator(knob_element(0.5));
        ui.point_at(centre);
        let _ = ui.simulate([wheel.clone()]);
        let plain: Vec<f64> = ui
            .into_messages()
            .filter_map(|m| match m {
                KnobOutput::Action(KnobAction::Set(v)) => Some(v),
                _ => None,
            })
            .collect();
        assert_eq!(plain, vec![0.5 + notch]);

        let mut ui = simulator(knob_element(0.5));
        ui.point_at(centre);
        let _ = ui.simulate([
            Event::Keyboard(keyboard::Event::ModifiersChanged(IcedModifiers::SHIFT)),
            wheel,
        ]);
        let got: Vec<KnobOutput> = ui.into_messages().collect();
        let v = 0.5 + notch * fine;
        assert_eq!(
            got,
            vec![
                KnobOutput::Action(KnobAction::BeginEdit),
                KnobOutput::Action(KnobAction::Set(v)),
                KnobOutput::Action(KnobAction::EndEdit),
            ]
        );
    }

    #[test]
    fn press_outside_the_disc_is_ignored() {
        let mut ui = simulator(knob_element(0.5));
        let corner = Point::new(1.0, 1.0);
        ui.point_at(corner);
        let _ = ui.simulate([moved(corner), pressed(), released()]);
        assert_eq!(ui.into_messages().count(), 0);
    }
}
