//! The help hints in the app (issue #33): which control the pointer is on, the rest on it, and
//! the hint shown.
//!
//! The control under the pointer is found from the same layouts the controls take their presses
//! from, the topmost layer first: a shown drawer, the hover box (over the band controls on the
//! product), the band controls, the bars and the resize grip, then the display's range button,
//! peak readout and frequency scale. A point on a layer but on none of its controls with a hint
//! has none (a hint never shows for what lies under a layer). A dimmed control has none. While a
//! menu, a list, a typed field, the delete confirm or the about view is open (the layers that
//! take the keyboard), no control has a hint.
//!
//! **The layer** ([`view`], L21: above the typed field, under the about view) takes no press, no
//! key and no pointer look, and publishes nothing: it watches every move, press, release and
//! leave pass, runs the rest ([`Rest`]) in its own state, and asks the shell for a frame when the
//! rest is due. The hint arrives in that frame and goes in the frame of the press or the leave.
//! The place is `bar::hint`'s, against the shown drawer.

use iced::widget::canvas::{self, Action, Canvas, Event as CanvasEvent, Frame, Geometry};
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme, mouse, window};

use super::{Message, SauceApp};
use crate::bar::hint::rest::{Next, Rest};
use crate::bar::hint::words::Hint;
use crate::bar::hint::{self, Shown};
use crate::bar::layout::{self as bar_layout, Content, Icon};
use crate::graph;
use crate::hoverpanel::controls::{Control, Setting, control_at};
use crate::hoverpanel::layer::panel_rect;
use crate::hoverpanel::{Phase, Which};
use crate::panel::{self, KnobId, PanelButton};
use crate::param_display::input::Target as BoxTarget;
use crate::param_display::layout::Field;
use crate::regions::{BoxLayer, Regions};

/// A control with a hint under the pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    /// Its hint.
    pub hint: Hint,
    /// Its rectangle, window px: the hint keeps 4 px off it.
    pub control: Rectangle,
    /// For a value of the hover box, the whole box: the hint goes beside it.
    pub beside_box: Option<Rectangle>,
}

impl Target {
    fn of(hint: Hint, control: Rectangle) -> Self {
        Self {
            hint,
            control,
            beside_box: None,
        }
    }
}

/// What a layer found under the pointer: `None` off the layer, `Some(None)` on it but on no
/// control with a hint (the layers beneath are not asked), `Some(Some(_))` on one.
type Found = Option<Option<Target>>;

/// The hint layer's own state: the rest, and where the pointer is (`None` once it left).
#[derive(Debug, Default)]
pub struct LayerState {
    rest: Rest,
    pointer: Option<Point>,
    /// The shown hint's size and lines, measured once when it shows.
    text: Option<(Hint, Size, Vec<String>)>,
}

/// The hint's layer over the app's controls (module text).
pub struct Layer<'a> {
    app: &'a SauceApp,
}

impl canvas::Program<Message> for Layer<'_> {
    type State = LayerState;

    /// Watches the event pass (never captures, publishes nothing); a frame when the hint comes or
    /// goes, and one at the instant the rest is due.
    fn update(
        &self,
        state: &mut LayerState,
        event: &CanvasEvent,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let window = bounds.size();
        let on_at = |p: Point| self.app.hint_target(p, window).map(|t| t.hint);
        let was = state.rest.shown();
        match event {
            CanvasEvent::Mouse(mouse::Event::CursorMoved { .. }) => {
                state.pointer = cursor.position_in(bounds);
                state.rest.moved(state.pointer.and_then(on_at));
            }
            CanvasEvent::Mouse(mouse::Event::ButtonPressed(_)) => state.rest.pressed(),
            CanvasEvent::Mouse(mouse::Event::ButtonReleased(_)) => {
                state.rest.released(state.pointer.and_then(on_at));
            }
            CanvasEvent::Mouse(mouse::Event::CursorLeft) => {
                state.pointer = None;
                state.rest.left();
            }
            CanvasEvent::Window(window::Event::RedrawRequested(now)) => {
                if state.rest.waiting() || was.is_some() {
                    // The control under the still pointer may have changed (a panel came or
                    // went, a menu opened): the rest starts again on it.
                    let on = state.pointer.and_then(on_at);
                    state.rest.moved(on);
                    state.rest.frame(*now);
                }
            }
            _ => return None,
        }
        if state.rest.shown() != was {
            state.text = state.rest.shown().map(|h| {
                let (size, lines) = hint::layout_hint(h);
                (h, size, lines)
            });
            return Some(Action::request_redraw());
        }
        match state.rest.next() {
            Next::Nothing => None,
            Next::Frame => Some(Action::request_redraw()),
            Next::FrameAt(at) => Some(Action::request_redraw_at(at)),
        }
    }

    /// No pointer look: the layers beneath keep theirs.
    fn mouse_interaction(
        &self,
        _state: &LayerState,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        mouse::Interaction::None
    }

    fn draw(
        &self,
        state: &LayerState,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let window = bounds.size();
        let shown = state.text.as_ref().and_then(|(h, size, lines)| {
            let target = self.app.hint_target(state.pointer?, window)?;
            let place = || self.app.hint_placed(target, *size, lines.clone(), window);
            (target.hint == *h).then(place)
        });
        let Some(shown) = shown else {
            return Vec::new();
        };
        let mut frame = Frame::new(renderer, window);
        hint::draw_block(&mut frame, &shown);
        vec![frame.into_geometry()]
    }
}

/// The hint's layer over `app`, filling the window.
pub(crate) fn view(app: &SauceApp) -> Element<'_, Message> {
    Canvas::new(Layer { app })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

impl SauceApp {
    /// The hint `target` shows in `window`: its lines and its place, against the shown drawer.
    #[must_use]
    pub fn hint_for(&self, target: Target, window: Size) -> Shown {
        let (size, lines) = hint::layout_hint(target.hint);
        self.hint_placed(target, size, lines, window)
    }

    /// The hint `target` shows in `window` with its measured `size` and `lines`, placed against
    /// the shown drawer.
    fn hint_placed(&self, target: Target, size: Size, lines: Vec<String>, window: Size) -> Shown {
        let drawer = self.shown_drawer(window);
        let rect = match target.beside_box {
            Some(b) => hint::place_beside_box(b, size, drawer, window),
            None => hint::place(target.control, size, drawer, window),
        };
        Shown { rect, lines }
    }

    /// The control with a hint at `at` in a `window` window, if any (module text); none anywhere
    /// while the `?` menu's `Hints` switch is off ("setting off": no rest starts,
    /// nothing drawn).
    #[must_use]
    pub fn hint_target(&self, at: Point, window: Size) -> Option<Target> {
        if !self.state.switches.hints {
            return None;
        }
        self.hint_control(at, window)
    }

    /// The control with a hint at `at`, whatever the `Hints` switch says: the value tooltip
    /// finds its labelled wells through it, and the switch turns off hints, not tooltips.
    #[must_use]
    pub(crate) fn hint_control(&self, at: Point, window: Size) -> Option<Target> {
        if self.keyboard_taken() {
            return None;
        }
        if let Some(found) = self.drawer_hint(at, window) {
            return found;
        }
        let box_over = self.regions.hover_box.layer == BoxLayer::OverBandControls;
        if box_over && let Some(found) = self.box_hint(at, window) {
            return found;
        }
        if let Some(found) = self.panel_hint(at, window) {
            return found;
        }
        if !box_over && let Some(found) = self.box_hint(at, window) {
            return found;
        }
        if let Some(found) = self.bar_hint(at, window) {
            return found;
        }
        self.display_hint(at, window)
    }

    /// The drawer shown (one at a time), as a rectangle in `window`: while one fades out as the
    /// other opens, the opening one.
    fn shown_drawer(&self, window: Size) -> Option<Rectangle> {
        let panels = self.hover.panels();
        let live = |w: &Which| matches!(panels.phase(*w), Phase::Appearing | Phase::Shown);
        let shown = |w: &Which| panels.shown(*w).is_some();
        let both = [Which::Analyzer, Which::Output];
        let which = both
            .into_iter()
            .find(live)
            .or(both.into_iter().find(shown))?;
        Some(panel_rect(which, self.regions, window))
    }

    /// A live drawer's control (the top drawer first).
    fn drawer_hint(&self, at: Point, window: Size) -> Found {
        let panels = self.hover.panels();
        let top = self.hover.top();
        let other = match top {
            Which::Analyzer => Which::Output,
            Which::Output => Which::Analyzer,
        };
        let live = |w: Which| matches!(panels.phase(w), Phase::Appearing | Phase::Shown);
        let which = [top, other]
            .into_iter()
            .find(|&w| live(w) && panel_rect(w, self.regions, window).contains(at))?;
        let control = control_at(which, self.regions, window, at);
        Some(control.and_then(|c| Some(Target::of(drawer_words(c), c.rect(self.regions, window)?))))
    }

    /// A value or the shape button of the hover box at full strength; beside the box.
    fn box_hint(&self, at: Point, window: Size) -> Found {
        let model = self.param_display().filter(|m| m.takes_pointer())?;
        let placed = crate::param_display::geometry(&model, window);
        let on = placed.target(at)?;
        let hint = match on {
            BoxTarget::Value(Field::Freq) => Hint::W133,
            BoxTarget::Value(Field::Gain) => Hint::W134,
            // Q takes nothing where the box's own drag skips it (`param_display::edit`: a
            // lone band whose panel Q is dimmed).
            BoxTarget::Value(Field::Q) => {
                let lone = crate::param_display::edit::bands(&self.state, model.band).len() == 1;
                if lone && panel::Dims::of(&model.params).q {
                    return Some(None);
                }
                Hint::W135
            }
            BoxTarget::Value(Field::Slope) => Hint::W167,
            BoxTarget::Icon => Hint::W168,
            _ => return Some(None),
        };
        let area = placed
            .targets
            .iter()
            .find(|a| a.target == on && a.holds(at));
        Some(area.map(|a| Target {
            beside_box: Some(placed.rect()),
            ..Target::of(hint, a.rect())
        }))
    }

    /// A knob or a button of the band controls; none where it is dimmed, none on the number.
    fn panel_hint(&self, at: Point, window: Size) -> Found {
        let m = panel::Model::of(&self.state)?;
        let o = panel::widget::origin(&m, window, self.regions)?;
        for id in KnobId::ALL {
            let (centre, r) = (id.centre_on(o, self.regions), id.geometry().radius);
            if at.distance(centre) > r {
                continue;
            }
            let (hint, dimmed) = match id {
                KnobId::Freq => (Hint::W126, false),
                KnobId::Gain => (Hint::W127, m.dims.gain),
                KnobId::Q => (Hint::W128, m.dims.q),
            };
            let disc = Rectangle::new(
                Point::new(centre.x - r, centre.y - r),
                Size::new(2.0 * r, 2.0 * r),
            );
            return Some((!dimmed).then(|| Target::of(hint, disc)));
        }
        // The block at its shown width: 793 while the dynamics section is open.
        if !panel::widget::body_takes(&m, window, self.regions, at) {
            return None;
        }
        if let Some(found) = dyn_well_hint(&m, self.regions, o, at) {
            return Some(found);
        }
        let cells = self.regions.panel_cells;
        let Some(button) = panel::widget::cell_at(&m, self.regions, at, o) else {
            return Some(None);
        };
        let link_dimmed = m.dims.gear || m.dims.bypassed;
        let dyn_dimmed = panel::dynamics::inactive(&m);
        let hint = match button {
            PanelButton::Bypass => Some(Hint::W123),
            PanelButton::Shape => Some(Hint::W124),
            PanelButton::Slope => (!m.dims.slope).then_some(Hint::W125),
            PanelButton::ProportionalQ => (!link_dimmed).then_some(Hint::W129),
            PanelButton::Previous => Some(Hint::W130),
            PanelButton::Next => Some(Hint::W131),
            PanelButton::Delete => Some(Hint::W132),
            PanelButton::Number | PanelButton::Stereo | PanelButton::Scissors => None,
            PanelButton::Dynamic => (!dyn_dimmed).then_some(Hint::W172),
            PanelButton::Auto => (!dyn_dimmed).then_some(Hint::W176),
            PanelButton::DetectorBand | PanelButton::DetectorFree => {
                (!dyn_dimmed).then_some(Hint::W184)
            }
            PanelButton::SourceInput | PanelButton::SourceSidechain => {
                (!dyn_dimmed).then_some(Hint::W193)
            }
        };
        let section = &panel::dynamics::CELLS;
        let cell = cells.iter().chain(section).find(|(b, _)| *b == button);
        let rect = |c: &panel::buttons::Cells| match button {
            // The detector's two cells are one control: its whole well.
            PanelButton::DetectorBand | PanelButton::DetectorFree => {
                part_rect(panel::dynamics::Part::Detector, o)
            }
            // So are the source's.
            PanelButton::SourceInput | PanelButton::SourceSidechain => {
                part_rect(panel::dynamics::Part::Source, o)
            }
            _ => c.rect(o.x, o.y),
        };
        Some(hint.zip(cell).map(|(h, (_, c))| Target::of(h, rect(c))))
    }

    /// A bar item or the resize grip; none on a dim item.
    fn bar_hint(&self, at: Point, window: Size) -> Found {
        let regions = self.regions;
        if crate::menus::window_size::on_grip(regions, window, at) {
            let grip = crate::menus::window_size::grip(regions, window)?;
            return Some(Some(Target::of(Hint::W120, grip)));
        }
        let name_width = crate::bar::draw::preset_name_width(&self.preset_label, regions, window);
        let content = crate::bar::press_at(regions, window, at, name_width)?;
        let state = self.bar_state();
        let dark = self.mode() == crate::theme::Mode::Dark;
        let hint = match content {
            Content::Icon(Icon::LightDark) if dark => Some(Hint::W121ToLight),
            Content::Icon(Icon::LightDark) => Some(Hint::W121ToDark),
            Content::Icon(Icon::Undo) => state.can_undo.then_some(Hint::W110),
            Content::Icon(Icon::Redo) => state.can_redo.then_some(Hint::W111),
            Content::Icon(Icon::Previous) => Some(Hint::W138),
            Content::Icon(Icon::Next) => Some(Hint::W139),
            Content::Icon(Icon::Bypass) => Some(Hint::W119),
            Content::Icon(Icon::Resize) => Some(Hint::W120),
            Content::PresetName => Some(Hint::W114),
            Content::AB => Some(Hint::W112),
            Content::Readout(_) => Some(Hint::W118),
            c if c == bar_layout::SAVE => Some(Hint::W115),
            c if c == bar_layout::HELP => Some(Hint::W116),
            c if c == bar_layout::ANALYZER_VALUE => Some(Hint::W117),
            Content::Text("Copy") => state.copy_lit.then_some(Hint::W113),
            _ => None,
        };
        let item = regions.bar.items.iter().find(|i| i.content == content);
        Some(
            hint.zip(item)
                .map(|(h, i)| Target::of(h, i.block_rect(window))),
        )
    }

    /// The display's range button, its peak readout (with metering on) and its frequency scale;
    /// none on a dot or on the range handle's grab.
    fn display_hint(&self, at: Point, window: Size) -> Option<Target> {
        use graph::interaction::Target as On;
        let range = self.state.snapshot.display_range;
        let layout = graph::layout::Layout::new(window, self.regions, range, self.state.view);
        let p = graph::geometry::Point::new(f64::from(at.x), f64::from(at.y));
        match graph::interaction::hit::hit(&self.state, &layout, p) {
            On::FreqScale => Some(Target::of(Hint::W170, layout.label_strip())),
            On::MeterReadout => Some(Target::of(Hint::W169, layout.meter_readout_block())),
            // The range handle drawn over the button takes its press there: no hint.
            On::Control
                if layout.range_button().contains(at)
                    && graph::interaction::pointed(&self.state, &layout, p).is_none() =>
            {
                Some(Target::of(Hint::W122, layout.range_button()))
            }
            _ => None,
        }
    }
}

/// The window rectangle of the dynamics section's `part` for the block at origin `o`.
fn part_rect(part: panel::dynamics::Part, o: Point) -> Rectangle {
    let [x, y, w, h] = part.rect();
    Rectangle::new(Point::new(o.x + x, o.y + y), Size::new(w, h))
}

/// A value well of `m`'s open dynamics section under `at` (the block at origin `o`) that takes
/// input — a dimmed one has no hint — with its words: the corners their crossed words while
/// low ≥ high.
fn dyn_well_hint(m: &panel::Model, regions: &Regions, o: Point, at: Point) -> Found {
    use panel::dynamics::wells::{Well, crossed};
    if !panel::dynamics::open_on(m, regions) {
        return None;
    }
    let well = Well::under(Point::new(at.x - o.x, at.y - o.y), m)?;
    let crossed = crossed(&m.dynamics);
    let hint = match well {
        Well::Range => Hint::W174,
        Well::Threshold => Hint::W178,
        Well::Attack => Hint::W180,
        Well::Release => Hint::W182,
        Well::Low if crossed => Hint::W189Low,
        Well::High if crossed => Hint::W189High,
        Well::Low => Hint::W185,
        Well::High => Hint::W186,
    };
    Some(Some(Target::of(hint, part_rect(well.part(), o))))
}

/// The value well a section hint names (the value tooltip's labelled wells).
#[must_use]
pub fn labelled_well(hint: Hint) -> Option<panel::dynamics::wells::Well> {
    use panel::dynamics::wells::Well;
    match hint {
        Hint::W174 => Some(Well::Range),
        Hint::W178 => Some(Well::Threshold),
        Hint::W180 => Some(Well::Attack),
        Hint::W182 => Some(Well::Release),
        _ => None,
    }
}

/// A drawer control's hint.
fn drawer_words(control: Control) -> Hint {
    match control {
        Control::Pre => Hint::W157,
        Control::Post => Hint::W158,
        Control::Freeze => Hint::W159,
        Control::Setting(Setting::Range) => Hint::W160,
        Control::Setting(Setting::Resolution) => Hint::W161,
        Control::Setting(Setting::Speed) => Hint::W162,
        Control::Setting(Setting::Tilt) => Hint::W163,
        // The numbers under the knob and the slider are part of them: the same words (#43).
        Control::OutputKnob | Control::GainValue => Hint::W136,
        Control::Depth | Control::DepthValue => Hint::W137,
        Control::PhaseInvert => Hint::W165,
        Control::AutoGain => Hint::W164,
        Control::Meter => Hint::W166,
    }
}

#[cfg(test)]
#[path = "help_switches_tests.rs"]
mod help_switches_tests;
