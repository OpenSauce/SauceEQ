//! The hover panels' layer: one
//! canvas in `SauceApp::view`'s `Stack` between the bars and the range list, so the lists, the
//! menus and the entry field stay above it. [`Hover`] is what `SauceApp`
//! owns: the machine ([`HoverPanels`]) and which panel opened last. The panels open and close by
//! the bars' clicks only; the layer publishes only its controls' [`Input`]s (`Message::Drawer`,
//! "Controls" below).
//!
//! **Phases** ([`Phase`]), for capture and levitation alike:
//! - `Hidden`: nothing drawn; no capture, no levitation.
//! - `Appearing` (any α > 0, low included) and `Shown`: drawn and **live** — a press, its release
//!   and the wheel on it are captured, the layers beneath get a levitated cursor over it
//!   (`Interaction::Idle`), so nothing beneath hovers there.
//! - `Disappearing` (a click closed it): drawn fading, not live — no capture, no levitation (the
//!   pointer on it reaches what lies beneath).
//!
//! **Presses** ([`Held`], mirroring `bar::Held`; condition 4): each button has its own slot. A
//! press on a live panel, while no other press passed beneath is held, is captured, and its
//! release is captured exactly once, wherever it lands, even after the panel has gone. Any other
//! press passes beneath, and while it is held the layer captures nothing (no press, release or
//! wheel) and levitates nothing, so a display drag or an output-gain drag runs
//! on across a panel. A new press of a button resets its slot (a lost release cannot leak), with
//! one exception (the review's M1): a left press while the left slot still holds a passed press,
//! its release lost, passes beneath too, wherever it lands, for the bars and the display end
//! their stuck press (an output-gain drag, a dot drag, a lasso) only on the next left press; a
//! right or middle press ends nothing beneath, so it is decided afresh. Over the band panel
//! that passed press goes to the band panel, not to the display (as with no hover panel). A
//! window leave forgets every slot but a passed left press, which the display and the bars hold
//! through the leave (X11's implicit grab): a captured press's later release then
//! reaches the layers beneath, which never saw its press, as the bars' do. Moves pass, but for a
//! held control press's.
//!
//! **Controls** ([`super::controls`]; the approach note's §2 and the review's C1 – C7). A left
//! press captured on a control's press area publishes `Input::Press` (with the modifiers, which
//! the layer tracks without capturing them and keeps through a leave, C3); a captured press off
//! every control, and any other button's, is inert (an open drawer takes every press, C5).
//! A held control press captures every move until its release and publishes `Input::Move` (the
//! pointer is `Idle` for everything beneath meanwhile), and its release publishes
//! `Input::Release` wherever it lands, also after the drawer closed. A window leave cancels it
//! (`Input::Cancel`, its slot freed) unless the control keeps its press through a leave (the
//! knob, Depth: C1). A new left press while it is held cancels it first (C2: `Input::Press`'s
//! `lost`, or `Input::Cancel` when the new press lands on no control). A wheel turn on the knob
//! or on Depth publishes `Input::Wheel`. The control under a live, unlevitated cursor (none
//! while a press passed beneath is held) is the pointed-at one: when it changes on a move the
//! layer asks for a frame without capturing the move (C7), and it is part of the draw key. Keys
//! other than the modifiers are not the layer's.
//!
//! **Z-order:** on the reference the two rects overlap at every window size (both anchor to the
//! bottom-right); the panel opened last (gone from nothing drawn to drawn) is drawn on top and
//! wins the overlap. The product's drawers never overlap (6 px apart at every width).

use std::cell::RefCell;
use std::time::Instant;

use iced::widget::canvas::{
    self, Action, Canvas, Event as CanvasEvent, Frame, Geometry, LineCap, Path, Stroke,
};
use iced::{
    Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, Vector, border, keyboard,
    mouse,
};

use super::analyzer::{self, AnalyzerLook};
use super::constants as k;
use super::controls::{Control, Input, control_at};
use super::output::{self, OutputLook};
use super::{Event, HoverPanels, Phase, Which};
use crate::app::Message;
use crate::bar::layout::{
    ANALYZER_LABEL, ANALYZER_VALUE, Content, Readout, analyzer_trigger, bar_top, output_trigger,
};
use crate::regions::{PanelPlace, Regions};
use crate::theme;

/// Both panels' machine as `SauceApp` owns it, starting closed (an editor reopened keeps nothing
/// open), with the panel opened last.
#[derive(Debug, Clone)]
pub struct Hover {
    machine: HoverPanels,
    top: Which,
}

impl Default for Hover {
    fn default() -> Self {
        Self {
            machine: HoverPanels::default(),
            top: Which::Output,
        }
    }
}

pub(crate) const BOTH: [Which; 2] = [Which::Analyzer, Which::Output];

impl Hover {
    /// Applies `event`; a panel that goes from nothing drawn to drawn becomes the top one.
    pub fn update(&mut self, event: Event) {
        let was = BOTH.map(|w| self.machine.shown(w).is_some());
        self.machine.update(event);
        for (w, was) in BOTH.into_iter().zip(was) {
            if !was && self.machine.shown(w).is_some() {
                self.top = w;
            }
        }
    }

    /// A frame at `now`.
    pub fn tick(&mut self, now: Instant) {
        self.update(Event::Tick { at: now });
    }

    /// Whether a panel fades in or out (frames must tick).
    #[must_use]
    pub fn animating(&self) -> bool {
        self.machine.animating()
    }

    /// The machine.
    #[must_use]
    pub fn panels(&self) -> &HoverPanels {
        &self.machine
    }

    /// The panel opened last: drawn on top where the two overlap.
    #[must_use]
    pub fn top(&self) -> Which {
        self.top
    }
}

/// The ink box of the first bar item of `regions` showing `content` in `window`.
fn item_rect(regions: &Regions, window: Size, content: Content) -> Rectangle {
    let item = regions.bar.items.iter().find(|i| i.content == content);
    item.map_or(Rectangle::default(), |i| i.rect(window))
}

/// The drawn rectangle (its block) of the first bar item of `regions` showing `content` in
/// `window`.
fn block_rect(regions: &Regions, window: Size, content: Content) -> Rectangle {
    let item = regions.bar.items.iter().find(|i| i.content == content);
    item.map_or(Rectangle::default(), |i| i.block_rect(window))
}

/// The panel's rect on `regions` in `window` — where it is drawn and, while it is live, takes
/// every press — by the layout's [`PanelPlace`]:
/// - `Drawers` (the product): hung from the bar's lower edge
///   under its button — the analyzer drawer's right edge on the analyzer button's right edge, the
///   output drawer's left edge on the output button's left edge (712, 25, 236, 166 and 954, 25,
///   137, 181 at 1187 × 712; 445 … 680 and 687 … 823 at W 920), kept ≥ 4 px inside the window.
///   The output button is the block both readouts sit on.
/// - `OnBottomBar` (the reference; SauceEQ's own placement, PROVISIONAL with its
///   constants): its bottom edge on the bar's top row (the plot's last row is its last), the
///   analyzer panel's left edge at the analyzer label's left ink edge, the output panel's right
///   edge at the output-gain text's right ink edge; moved inside the window where it would reach
///   past an edge. It never reaches the bar band, so it leaves both triggers clear.
#[must_use]
pub fn panel_rect(which: Which, regions: &Regions, window: Size) -> Rectangle {
    let PanelPlace::Drawers {
        top,
        analyzer,
        output,
    } = regions.panels
    else {
        return on_bottom_bar(which, regions, window);
    };
    let ((w, h), x) = match which {
        Which::Analyzer => {
            let button = block_rect(regions, window, ANALYZER_VALUE);
            (analyzer, button.x + button.width - analyzer.0)
        }
        Which::Output => {
            let button = block_rect(regions, window, Content::Readout(Readout::OutputGain));
            (output, button.x)
        }
    };
    let drawer = Rectangle::new(Point::new(x, top), Size::new(w, h));
    crate::bar::hint::keep_inside(drawer, window)
}

/// [`panel_rect`] on a layout whose panels stand on the bottom strip (`PanelPlace::OnBottomBar`).
fn on_bottom_bar(which: Which, regions: &Regions, window: Size) -> Rectangle {
    let ((w, h), x) = match which {
        Which::Analyzer => {
            let label = item_rect(regions, window, ANALYZER_LABEL);
            (k::ANALYZER_PANEL_SIZE, label.x)
        }
        Which::Output => {
            let value = item_rect(regions, window, Content::Readout(Readout::OutputGain));
            (
                k::OUTPUT_PANEL_SIZE,
                value.x + value.width - k::OUTPUT_PANEL_SIZE.0,
            )
        }
    };
    let x = x.min(window.width.round() - w).max(0.0);
    let bar = bar_top(regions, window);
    let y = (bar - h).max(0.0);
    let h = h.min(bar - y);
    Rectangle::new(Point::new(x, y), Size::new(w, h))
}

/// The panel's trigger on `regions` in `window` (a behaviour rect, not look: the bar value's hit
/// rect).
#[must_use]
pub fn trigger_rect(which: Which, regions: &Regions, window: Size) -> Rectangle {
    match which {
        Which::Analyzer => analyzer_trigger(regions, window),
        Which::Output => output_trigger(regions, window),
    }
}

/// One drawn panel as the layer sees it: its α and whether it is live (module text, "Phases").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drawn {
    pub(crate) which: Which,
    alpha: f32,
    pub(crate) live: bool,
}

/// What the layer's cache is drawn from: each drawn panel's (which, α), bottom first; both
/// insides' looks; the pointed-at and the pressed control.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Key {
    panels: [Option<(Which, f32)>; 2],
    analyzer: AnalyzerLook,
    output: OutputLook,
    pointed: Option<Control>,
    pressed: Option<Control>,
}

/// The layer's program: the drawn panels, bottom first, on the app's regions (where the bar items
/// the panels hang from sit), and what each drawer's inside is drawn from.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub(crate) panels: [Option<Drawn>; 2],
    regions: &'static Regions,
    analyzer: AnalyzerLook,
    output: OutputLook,
}

impl Layer {
    /// What `hover` draws on `regions`, the top panel last, with the analyzer drawer's inside
    /// drawn from `analyzer` and the output drawer's from `output`.
    #[must_use]
    pub fn of(
        hover: &Hover,
        regions: &'static Regions,
        analyzer: AnalyzerLook,
        output: OutputLook,
    ) -> Self {
        let m = &hover.machine;
        let drawn = |which: Which| {
            let live = matches!(m.phase(which), Phase::Appearing | Phase::Shown);
            m.shown(which).map(|alpha| Drawn { which, alpha, live })
        };
        let bottom = match hover.top {
            Which::Analyzer => Which::Output,
            Which::Output => Which::Analyzer,
        };
        Self {
            panels: [drawn(bottom), drawn(hover.top)],
            regions,
            analyzer,
            output,
        }
    }

    /// The live panel whose rect holds `p`, the top one first.
    pub(crate) fn panel_at(&self, window: Size, p: Point) -> Option<Which> {
        let mut live = self.panels.iter().rev().flatten().filter(|d| d.live);
        live.find(|d| panel_rect(d.which, self.regions, window).contains(p))
            .map(|d| d.which)
    }

    /// The control of the live panel under `p` whose press area holds it.
    pub(crate) fn control_at(&self, window: Size, p: Point) -> Option<Control> {
        let which = self.panel_at(window, p)?;
        control_at(which, self.regions, window, p)
    }

    /// What the cache is drawn from, with `held`'s pointed-at and pressed controls.
    fn key(&self, held: &Held) -> Key {
        Key {
            panels: self.panels.map(|d| d.map(|d| (d.which, d.alpha))),
            analyzer: self.analyzer.clone(),
            output: self.output.clone(),
            pointed: held.pointed,
            pressed: held.control(),
        }
    }
}

/// One button's press as the layer accounts for it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Press {
    /// Not held (or forgotten: a leave, a new press).
    #[default]
    Free,
    /// Pressed on a live panel and captured: its release is captured too. A left press on a
    /// control names it (only a left press does, C5).
    Captured(Option<Control>),
    /// Passed to the layers beneath.
    Passed,
}

/// The layer's presses, one slot per button (left, right, middle, back, forward, other), the
/// modifiers held (C3) and the pointed-at control (C7).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Held {
    presses: [Press; 6],
    mods: keyboard::Modifiers,
    pointed: Option<Control>,
}

const fn slot(button: mouse::Button) -> usize {
    match button {
        mouse::Button::Left => 0,
        mouse::Button::Right => 1,
        mouse::Button::Middle => 2,
        mouse::Button::Back => 3,
        mouse::Button::Forward => 4,
        mouse::Button::Other(_) => 5,
    }
}

impl Held {
    /// Whether a press that passed beneath is held: the layer is transparent then.
    fn passing(&self) -> bool {
        self.presses.iter().any(|p| matches!(p, Press::Passed))
    }

    /// The control whose left press is held (captured on it).
    #[must_use]
    pub fn control(&self) -> Option<Control> {
        match self.presses[0] {
            Press::Captured(control) => control,
            Press::Free | Press::Passed => None,
        }
    }

    /// The modifiers last reported (`ModifiersChanged`).
    #[must_use]
    pub fn mods(&self) -> keyboard::Modifiers {
        self.mods
    }

    /// The pointed-at control (module text, "Controls").
    #[must_use]
    pub fn pointed(&self) -> Option<Control> {
        self.pointed
    }
}

/// What the layer does with one event ([`route`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Routed {
    /// Nothing beneath sees the event.
    pub capture: bool,
    /// What the layer publishes (`Message::Drawer`).
    pub input: Option<Input>,
    /// The layer's look changed (the pointed-at control): it asks for a frame.
    pub redraw: bool,
}

/// What the layer does with mouse `event` (its positions the layer's, which fills `window`), the
/// pointer at `at` (`None`: no position, or levitated) at `now` (module text, "Presses" and
/// "Controls").
pub fn route(
    held: &mut Held,
    layer: &Layer,
    event: &mouse::Event,
    window: Size,
    at: Option<Point>,
    now: Instant,
) -> Routed {
    use mouse::Event::{ButtonPressed, ButtonReleased, CursorLeft, CursorMoved, WheelScrolled};
    let inside = at.filter(|p| Rectangle::with_size(window).contains(*p));
    let on_panel = inside.and_then(|p| layer.panel_at(window, p));
    let under = inside.and_then(|p| layer.control_at(window, p));
    let mut routed = Routed {
        capture: false,
        input: None,
        redraw: false,
    };
    let held_control = held.control();
    match *event {
        ButtonPressed(button) => {
            let i = slot(button);
            let left = button == mouse::Button::Left;
            // M1 (review of part B): a left press whose release was lost after it passed beneath
            // may still be held there (the bars' output-gain drag, the display's press), and only
            // the next left press ends it: that press passes beneath too.
            let lost = left && matches!(held.presses[i], Press::Passed);
            // C2: a control press still held, its release lost, ends before this left press acts.
            let lost_control = held_control.filter(|_| left);
            held.presses[i] = Press::Free;
            routed.capture = on_panel.is_some() && !lost && !held.passing();
            let control = under.filter(|_| left && routed.capture);
            held.presses[i] = if routed.capture {
                Press::Captured(control)
            } else {
                Press::Passed
            };
            routed.input = match (control, inside) {
                (Some(control), Some(pos)) => Some(Input::Press {
                    control,
                    lost: lost_control,
                    at: now,
                    pos,
                    mods: held.mods,
                }),
                _ => lost_control.map(|control| Input::Cancel { control }),
            };
        }
        ButtonReleased(button) => {
            let was = std::mem::take(&mut held.presses[slot(button)]);
            routed.capture = matches!(was, Press::Captured(_));
            routed.input = match was {
                Press::Captured(Some(control)) => Some(Input::Release {
                    control,
                    on: under,
                    at: now,
                    pos: inside,
                }),
                _ => None,
            };
        }
        CursorMoved { position } => {
            if let Some(control) = held_control {
                routed.capture = true;
                routed.input = Some(Input::Move {
                    control,
                    pos: position,
                    mods: held.mods,
                });
            }
        }
        CursorLeft => {
            let kept = held_control.filter(|c| c.keeps_through_leave());
            routed.input = match held_control {
                Some(control) if kept.is_none() => Some(Input::Cancel { control }),
                _ => None,
            };
            for (i, p) in held.presses.iter_mut().enumerate() {
                if !(i == 0 && (matches!(p, Press::Passed) || kept.is_some())) {
                    *p = Press::Free;
                }
            }
        }
        WheelScrolled { delta } => {
            routed.capture = on_panel.is_some() && !held.passing();
            let wheel = under.filter(|c| routed.capture && c.takes_wheel());
            routed.input = wheel.map(|control| Input::Wheel {
                control,
                delta,
                mods: held.mods,
            });
        }
        _ => {}
    }
    // C7: the pointed-at control: none while a press passed beneath is held, and while a
    // control press is held, that control only.
    let left = matches!(event, CursorLeft);
    let mine = |c: &Control| held.control().is_none_or(|h| h == *c);
    let pointed = under.filter(|c| !held.passing() && !left && mine(c));
    if pointed != held.pointed {
        held.pointed = pointed;
        routed.redraw = true;
    }
    routed
}

/// One drawer block as drawn — its fill `--c-drawer`, flat;
/// top corners square, the lower two [`BLOCK_RADIUS`]; its edge `--mn-edge`, [`theme::MENU_EDGE_W`]
/// wide, inside the block along the left side, the lower corners, the bottom and the right side,
/// none on top; no shadow — with every colour at the machine's one α. Nothing of it
/// lies outside its rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Block {
    /// The panel's rectangle ([`panel_rect`]).
    pub rect: Rectangle,
    /// The current mode's `hoverpanel_fill` (`--c-drawer`) at α.
    pub fill: Color,
    /// The current mode's `menu_border` (`--mn-edge`) at α.
    pub edge: Color,
}

/// The block's corners: the top two square (it hangs from the bar), the lower two
/// [`k::PANEL_RADIUS`].
pub const BLOCK_RADIUS: border::Radius = border::Radius {
    top_left: 0.0,
    top_right: 0.0,
    bottom_right: k::PANEL_RADIUS,
    bottom_left: k::PANEL_RADIUS,
};

impl Block {
    /// The block on `rect` at the machine's `alpha`, in the current mode's palette: one α on the
    /// fill and the edge alike.
    #[must_use]
    pub fn at(rect: Rectangle, alpha: f32) -> Self {
        let palette = theme::palette();
        let fade = |c: Color| Color {
            a: c.a * alpha,
            ..c
        };
        Self {
            rect,
            fill: fade(palette.hoverpanel_fill),
            edge: fade(palette.menu_border),
        }
    }

    /// The edge's centre line: half the edge's width inside the outline, from the top of the left
    /// side down, round the lower-left corner, along the bottom, round the lower-right corner
    /// and up the right side to the top — open, so stroked with butt ends it draws nothing along
    /// the top and lies inside the outline.
    fn edge_line(&self) -> Path {
        let half = theme::MENU_EDGE_W / 2.0;
        let r = self.rect;
        let (left, right) = (r.x + half, r.x + r.width - half);
        let bottom = r.y + r.height - half;
        let radius = (BLOCK_RADIUS.bottom_left - half).max(0.0);
        Path::new(|b| {
            b.move_to(Point::new(left, r.y));
            b.arc_to(Point::new(left, bottom), Point::new(right, bottom), radius);
            b.arc_to(Point::new(right, bottom), Point::new(right, r.y), radius);
            b.line_to(Point::new(right, r.y));
        })
    }

    /// Draws the block into `frame`: the fill over the whole rounded rectangle, the edge over it.
    pub fn draw(&self, frame: &mut Frame) {
        let outline = Path::rounded_rectangle(self.rect.position(), self.rect.size(), BLOCK_RADIUS);
        frame.fill(&outline, self.fill);
        let stroke = Stroke::default()
            .with_color(self.edge)
            .with_width(theme::MENU_EDGE_W)
            .with_line_cap(LineCap::Butt);
        frame.stroke(&self.edge_line(), stroke);
    }
}

/// [`Layer`]'s widget state: the drawing cache and what it was drawn from, and the presses.
#[derive(Debug, Default)]
pub struct LayerState {
    pub(crate) cache: canvas::Cache,
    /// What the cache was drawn from and the palette it was filled in.
    pub(crate) drawn: RefCell<Option<(Key, &'static theme::Palette)>>,
    pub(crate) held: Held,
}

impl canvas::Program<Message> for Layer {
    type State = LayerState;

    /// Routes mouse events ([`route`]): captures what it assigns to a live panel and publishes
    /// its controls' [`Input`]s; tracks the modifiers without capturing them (C3). Other
    /// keyboard and window events pass untouched.
    fn update(
        &self,
        state: &mut LayerState,
        event: &CanvasEvent,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let event = match event {
            CanvasEvent::Mouse(event) => *event,
            // A `ModifiersChanged` names the held modifiers, a focus change clears them.
            e if let Some(mods) = crate::keys::held_after(e) => {
                state.held.mods = mods;
                return None;
            }
            _ => return None,
        };
        // The layer's own positions: a held control's moves out of the window too.
        let origin = Vector::new(bounds.x, bounds.y);
        let event = match event {
            mouse::Event::CursorMoved { position } => mouse::Event::CursorMoved {
                position: position - origin,
            },
            other => other,
        };
        let at = cursor.position_from(bounds.position());
        let routed = route(
            &mut state.held,
            self,
            &event,
            bounds.size(),
            at,
            Instant::now(),
        );
        let action = match routed.input {
            Some(input) => Action::publish(Message::Drawer(input)),
            None if routed.redraw => Action::request_redraw(),
            None if routed.capture => Action::capture(),
            None => return None,
        };
        Some(if routed.capture {
            action.and_capture()
        } else {
            action
        })
    }

    /// `Idle` over the whole window while a control press is held, and over a live panel while
    /// no press passed beneath is held, so the layers beneath get a levitated cursor there;
    /// `None` elsewhere, keeping the cursor live beneath.
    fn mouse_interaction(
        &self,
        state: &LayerState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        let at = cursor.position_in(bounds);
        let over = at.and_then(|p| self.panel_at(bounds.size(), p));
        let held = state.held.control().is_some();
        if held || (over.is_some() && !state.held.passing()) {
            mouse::Interaction::Idle
        } else {
            mouse::Interaction::None
        }
    }

    /// The drawn panels, bottom first: one [`Block`] each at its α, its inside over it
    /// ([`analyzer::draw`], [`output::draw`]) with the pointed-at and pressed controls of a live
    /// drawer. The cache regenerates only when the key ([`Key`]), the palette (the mode) or the
    /// size changed.
    fn draw(
        &self,
        state: &LayerState,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let key = self.key(&state.held);
        let empty = key.panels == [None, None];
        {
            // The palette in effect is part of what the cache holds.
            let filled = (key, theme::palette());
            let mut drawn = state.drawn.borrow_mut();
            if drawn.as_ref() != Some(&filled) {
                *drawn = Some(filled);
                state.cache.clear();
            }
        }
        if empty {
            return Vec::new();
        }
        let size = bounds.size();
        let held = state.held;
        vec![state.cache.draw(renderer, size, |frame| {
            for d in self.panels.iter().flatten() {
                let rect = panel_rect(d.which, self.regions, size);
                Block::at(rect, d.alpha).draw(frame);
                let mine = |c: Option<Control>| c.filter(|c| d.live && c.drawer() == d.which);
                let (pointed, pressed) = (mine(held.pointed), mine(held.control()));
                match d.which {
                    Which::Analyzer => {
                        analyzer::draw(frame, rect, &self.analyzer, d.alpha, pointed, pressed);
                    }
                    Which::Output => {
                        output::draw(frame, rect, &self.output, d.alpha, pointed, pressed);
                    }
                }
            }
        })]
    }
}

/// The layer showing `hover`'s panels on `regions`, filling the window, each drawer's inside
/// drawn from its look (`app::analyzer_panel::look`, `app::output_panel::look`).
#[must_use]
pub fn view(
    hover: &Hover,
    regions: &'static Regions,
    analyzer: AnalyzerLook,
    output: OutputLook,
) -> Element<'static, Message> {
    Canvas::new(Layer::of(hover, regions, analyzer, output))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
