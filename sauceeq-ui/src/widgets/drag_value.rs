//! Drag-value field: a value string
//! that can be click-dragged vertically, wheeled, clicked, or double-clicked
//! to type.
//!
//! Generic over the owner's field key `K` (the band fields'
//! [`FieldId`](super::entry_logic::FieldId), the box's slope value,
//! the output gain button): every output comes with the key.
//!
//! The widget reports raw gestures, never values: the owner formats the
//! string (for the band fields `sauceeq_dsp::units::format`, see
//! [`entry_logic::format_field`](super::entry_logic::format_field)) and maps
//! [`Delta`]s to parameter changes with the knob's constants table through
//! [`normalised_delta`] (pixels → normalised via `drag_px_full_range` and the
//! drag-speed curve `speed_gain`, notches via `wheel_notch`, × `fine_ratio`
//! when the `fine` flag of [`DragOutput::Set`] is set), applying the change
//! to the band or the whole selection, inside the
//! [`DragOutput::BeginEdit`] … [`DragOutput::EndEdit`] bracket so every
//! gesture is one begin/set/end. The
//! table is the [`KnobConstants`] the owner passes ([`DragValue::constants`];
//! default: the `knob::constants` table), which also supplies the
//! double-click interval and the smooth-scroll notch size.
//!
//! The gesture logic is [`DragLogic`], a pure state machine with no iced
//! types and no clock (times arrive in its inputs); [`DragValue`] only
//! translates iced events into [`DragInput`]s, timing them with
//! `Instant::now()` the way the knob widget does.

use std::time::Instant;

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse, renderer};
use iced::keyboard;
use iced::widget::text;
use iced::widget::text::LineHeight;
use iced::{Element, Event, Length, Pixels, Rectangle, Renderer, Size, Theme};

use super::constants::{
    DOUBLE_CLICK_STARTS_DRAG, DRAG_THRESHOLD_PX_PLACEHOLDER, HOVER_SHOWS_RESIZE_CURSOR,
};
use crate::knob::KnobConstants;
use crate::theme;

/// Parameter-display value text size in logical px: the Inter size whose digit height
/// (cap height 1490/2048 em) equals the measured value digits, 8 px → 8 / 0.7275 = 11 px.
// Measured (create-dbl-1k-top): value digits rows 98–105
// ("998.31", x 627–660) and 113–120 ("+11.14", x 632–660): 8 px each; cross-check
// typed-entry-freq-open gain digits rows 226–233 (x 640–660): 8 px.
pub const VALUE_TEXT_SIZE: f32 = 11.0;

/// Height of a value's text box in logical px, shared with the open text
/// entry ([`super::text_entry`]) so opening the entry covers exactly the
/// value's text and leaves its baseline where it was.
// (Entry look) — measured on the trial captures
// `typed-entry-freq-open.png` / `reset-after-all.png` (1187×712 @ 100 %): the
// open field is 13 px tall (y 208–220) and the value glyphs occupy rows
// 211–218 both before and after it opens.
pub const VALUE_LINE_HEIGHT: f32 = 13.0;

/// Raw amount of a [`DragOutput::Set`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Delta {
    /// Vertical drag since the previous `Set`.
    Pixels {
        /// Logical px; positive = the cursor moved **up** (value increases).
        px: f32,
        /// Seconds the movement took (since the previous `Set`, or since the
        /// press for the first), for the drag-speed curve.
        /// 0 when unknown.
        dt_s: f64,
    },
    /// Wheel notches; positive = wheel up (value increases). Smooth scrolling
    /// arrives as fractional notches (`wheel_px_per_notch`).
    Notches(f32),
}

/// What a [`DragValue`] reports. The owner gets it together with the
/// field's key.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DragOutput {
    /// A drag or wheel gesture starts: open the host gesture (begin edit) for
    /// the field on every band it applies to.
    BeginEdit,
    /// Change the value by `delta`; `fine` = Shift was held (the knob's fine
    /// ratio, applied by [`normalised_delta`]).
    Set {
        /// Raw amount.
        delta: Delta,
        /// Shift held.
        fine: bool,
    },
    /// The gesture ends (end edit).
    EndEdit,
    /// Press and release without passing the drag threshold (no gesture
    /// reached the host). The slope value opens its menu on it;
    /// the band values ignore it.
    Clicked,
    /// Double-click: open typed entry on this field.
    RequestEntry,
}

/// Input to [`DragLogic::handle`], in logical px, milliseconds and seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DragInput {
    /// Left button pressed over the value at height `y`, at time `t_ms`
    /// (any monotonic clock; only differences matter).
    Press {
        /// Cursor y.
        y: f32,
        /// Press time in ms.
        t_ms: f64,
    },
    /// Cursor moved (anywhere in the window) to height `y`.
    Move {
        /// Cursor y.
        y: f32,
        /// Seconds since the previous move or the press (as the knob's
        /// `KnobEvent::Move`).
        dt_s: f64,
        /// Shift held.
        fine: bool,
    },
    /// Left button released (anywhere).
    Release,
    /// Wheel over the value.
    Wheel {
        /// Notches, positive = up.
        notches: f32,
        /// Shift held.
        fine: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Mode {
    #[default]
    Idle,
    /// Pressed, below the drag threshold; `dt_s` accumulates since the press.
    Pending { origin_y: f32, dt_s: f64 },
    /// Dragging; `last_y` is where the previous `Set` was measured to and
    /// `dt_s` the time since it.
    Dragging { last_y: f32, dt_s: f64 },
    /// The press completed a double-click: ignore it until release.
    Swallow,
}

/// Pure gesture state machine of a value field.
///
/// - press + release without passing [`DRAG_THRESHOLD_PX_PLACEHOLDER`] →
///   `Clicked` (no gesture reaches the host);
/// - press + vertical move past the threshold → `BeginEdit`, then one `Set`
///   per move (the first carries the whole distance and time from the press,
///   so the sum of the `Set`s is the net movement), `EndEdit` on release;
/// - wheel → `BeginEdit`, `Set(Notches)`, `EndEdit`; ignored while the button
///   is down (the drag owns the gesture, as on the knob);
/// - a second press within `double_click_ms` → `RequestEntry` (and, while
///   `!DOUBLE_CLICK_STARTS_DRAG`, nothing else from that press).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DragLogic {
    mode: Mode,
    /// Time of the last press that can start a double-click.
    last_press_ms: Option<f64>,
}

impl DragLogic {
    /// Whether a press is in progress (the widget then follows the cursor
    /// outside its bounds).
    #[must_use]
    pub fn is_pressed(&self) -> bool {
        self.mode != Mode::Idle
    }

    /// Whether a drag gesture is open (between `BeginEdit` and `EndEdit`).
    #[must_use]
    pub fn is_dragging(&self) -> bool {
        matches!(self.mode, Mode::Dragging { .. })
    }

    /// Feeds one input; returns the outputs in order (at most three). Reads
    /// the double-click interval from `consts`.
    pub fn handle(&mut self, input: DragInput, consts: &KnobConstants) -> Vec<DragOutput> {
        match input {
            DragInput::Press { y, t_ms } => self.press(y, t_ms, consts),
            DragInput::Move { y, dt_s, fine } => self.moved(y, dt_s, fine),
            DragInput::Release => match std::mem::take(&mut self.mode) {
                Mode::Dragging { .. } => vec![DragOutput::EndEdit],
                Mode::Pending { .. } => vec![DragOutput::Clicked],
                Mode::Idle | Mode::Swallow => Vec::new(),
            },
            DragInput::Wheel { notches, fine } => {
                if self.is_pressed() || notches == 0.0 || !notches.is_finite() {
                    return Vec::new();
                }
                vec![
                    DragOutput::BeginEdit,
                    DragOutput::Set {
                        delta: Delta::Notches(notches),
                        fine,
                    },
                    DragOutput::EndEdit,
                ]
            }
        }
    }

    fn press(&mut self, y: f32, t_ms: f64, consts: &KnobConstants) -> Vec<DragOutput> {
        if self.mode != Mode::Idle {
            return Vec::new();
        }
        let double = self
            .last_press_ms
            .is_some_and(|t0| t_ms >= t0 && t_ms - t0 <= consts.double_click_ms);
        if double {
            self.last_press_ms = None;
            self.mode = if DOUBLE_CLICK_STARTS_DRAG {
                Mode::Pending {
                    origin_y: y,
                    dt_s: 0.0,
                }
            } else {
                Mode::Swallow
            };
            vec![DragOutput::RequestEntry]
        } else {
            self.last_press_ms = Some(t_ms);
            self.mode = Mode::Pending {
                origin_y: y,
                dt_s: 0.0,
            };
            Vec::new()
        }
    }

    fn moved(&mut self, y: f32, dt_s: f64, fine: bool) -> Vec<DragOutput> {
        let dt_s = if dt_s.is_finite() { dt_s.max(0.0) } else { 0.0 };
        match self.mode {
            Mode::Pending { origin_y, dt_s: t } => {
                let t = t + dt_s;
                if f64::from((y - origin_y).abs()) < DRAG_THRESHOLD_PX_PLACEHOLDER {
                    self.mode = Mode::Pending { origin_y, dt_s: t };
                    return Vec::new();
                }
                // A drag is not the first click of a double-click.
                self.last_press_ms = None;
                self.mode = Mode::Dragging {
                    last_y: y,
                    dt_s: 0.0,
                };
                vec![
                    DragOutput::BeginEdit,
                    DragOutput::Set {
                        delta: Delta::Pixels {
                            px: origin_y - y,
                            dt_s: t,
                        },
                        fine,
                    },
                ]
            }
            Mode::Dragging { last_y, dt_s: t } => {
                let t = t + dt_s;
                if y == last_y {
                    self.mode = Mode::Dragging { last_y, dt_s: t };
                    return Vec::new();
                }
                self.mode = Mode::Dragging {
                    last_y: y,
                    dt_s: 0.0,
                };
                vec![DragOutput::Set {
                    delta: Delta::Pixels {
                        px: last_y - y,
                        dt_s: t,
                    },
                    fine,
                }]
            }
            Mode::Idle | Mode::Swallow => Vec::new(),
        }
    }
}

/// Converts an iced wheel delta to notches (positive = up), smooth scrolling
/// through `consts.wheel_px_per_notch`. Horizontal scrolling gives 0.
#[must_use]
pub fn notches(delta: mouse::ScrollDelta, consts: &KnobConstants) -> f32 {
    match delta {
        mouse::ScrollDelta::Lines { y, .. } => y,
        mouse::ScrollDelta::Pixels { y, .. } => (f64::from(y) / consts.wheel_px_per_notch) as f32,
    }
}

/// Change in normalised parameter position (0..=1 spans the range) for one
/// [`DragOutput::Set`], through the knob's constants table so a value field
/// and a knob move a parameter alike (the knob's `interaction::handle`
/// arithmetic): pixels / `drag_px_full_range` × `speed_gain(|px| / dt_s)`,
/// notches × `wheel_notch`, × `fine_ratio` with Shift. Positive = increase.
/// The owner adds it to the parameter's normalised position (its own skew:
/// log for frequency and Q, linear for gain) and clamps.
///
/// `speed_gain` is the identity until the curve is measured; whether
/// value fields should be speed-sensitive like knobs is unknown, so
/// they share the knob's curve until a capture says otherwise.
// Rates UNVERIFIED
// placeholders owned by `knob::constants`.
#[must_use]
pub fn normalised_delta(delta: Delta, fine: bool, consts: &KnobConstants) -> f64 {
    let raw = match delta {
        Delta::Pixels { px, dt_s } => {
            let px = f64::from(px);
            let speed = if dt_s > 0.0 { px.abs() / dt_s } else { 0.0 };
            px / consts.drag_px_full_range * (consts.speed_gain)(speed)
        }
        Delta::Notches(n) => f64::from(n) * consts.wheel_notch,
    };
    if fine { raw * consts.fine_ratio } else { raw }
}

/// Widget state.
#[derive(Debug, Default)]
struct State {
    logic: DragLogic,
    /// Origin of the millisecond clock fed to [`DragLogic`].
    epoch: Option<Instant>,
    /// Time of the previous drag event (press or move).
    last_drag_event: Option<Instant>,
    modifiers: keyboard::Modifiers,
}

impl State {
    fn ms_since_epoch(&mut self, now: Instant) -> f64 {
        let epoch = *self.epoch.get_or_insert(now);
        now.saturating_duration_since(epoch).as_secs_f64() * 1000.0
    }
}

type OnOutput<'a, K, Message> = Box<dyn Fn(K, DragOutput) -> Message + 'a>;

/// A draggable value string for the owner's field key `K` (see the module
/// docs).
pub struct DragValue<'a, K, Message> {
    content: Element<'a, Message>,
    field: K,
    consts: KnobConstants,
    on_output: Option<OnOutput<'a, K, Message>>,
}

impl<'a, K: Copy + 'a, Message: 'a> DragValue<'a, K, Message> {
    /// A value field showing `label` (already formatted by the owner) in the
    /// parameter-display value style: [`VALUE_TEXT_SIZE`] on a
    /// [`VALUE_LINE_HEIGHT`] line, [`PARAM_BOX_VALUE`].
    pub fn new(field: K, label: impl Into<String>) -> Self {
        Self::with_content(
            field,
            text(label.into())
                .size(VALUE_TEXT_SIZE)
                .line_height(LineHeight::Absolute(Pixels(VALUE_LINE_HEIGHT)))
                .color(theme::palette().param_box_value),
        )
    }

    /// A value field around arbitrary content (e.g. a styled text).
    pub fn with_content(field: K, content: impl Into<Element<'a, Message>>) -> Self {
        Self {
            content: content.into(),
            field,
            consts: KnobConstants::default(),
            on_output: None,
        }
    }

    /// The rate table (default: `knob::constants`). The owner passes the
    /// same table it gives its knobs and uses for [`normalised_delta`].
    #[must_use]
    pub fn constants(mut self, consts: KnobConstants) -> Self {
        self.consts = consts;
        self
    }

    /// Reports gestures. Without it the field only draws.
    #[must_use]
    pub fn on_output(mut self, f: impl Fn(K, DragOutput) -> Message + 'a) -> Self {
        self.on_output = Some(Box::new(f));
        self
    }
}

impl<'a, K: Copy + 'a, Message: 'a> Widget<Message, Theme, Renderer> for DragValue<'a, K, Message> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        // Made while a key is held, it knows it from its first event (issue #38).
        tree::State::new(State {
            modifiers: crate::keys::held_now(),
            ..State::default()
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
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
        let over = cursor.is_over(layout.bounds());
        let fine = state.modifiers.shift();
        let now = Instant::now();
        let input = match event {
            // A `ModifiersChanged` names the held modifiers, a focus change clears them.
            e if let Some(m) = crate::keys::held_after(e) => {
                state.modifiers = m;
                None
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if over => {
                let t_ms = state.ms_since_epoch(now);
                state.last_drag_event = Some(now);
                cursor.position().map(|p| DragInput::Press { y: p.y, t_ms })
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if state.logic.is_pressed() => {
                let dt_s = state
                    .last_drag_event
                    .map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f64());
                state.last_drag_event = Some(now);
                Some(DragInput::Move {
                    y: position.y,
                    dt_s,
                    fine,
                })
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.logic.is_pressed() =>
            {
                Some(DragInput::Release)
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if over => Some(DragInput::Wheel {
                notches: notches(*delta, &self.consts),
                fine,
            }),
            _ => None,
        };
        let Some(input) = input else {
            return;
        };
        let outputs = state.logic.handle(input, &self.consts);
        // The press owns the mouse until release, so press / move / release
        // are captured even when they produce nothing; a wheel event is
        // captured only when it adjusts something (a zero or horizontal-only
        // scroll, or one during a drag, passes on).
        if outputs.is_empty() && matches!(input, DragInput::Wheel { .. }) {
            return;
        }
        shell.capture_event();
        if let Some(on_output) = &self.on_output {
            for out in outputs {
                shell.publish(on_output(self.field, out));
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if HOVER_SHOWS_RESIZE_CURSOR
            && (state.logic.is_dragging() || cursor.is_over(layout.bounds()))
        {
            return mouse::Interaction::ResizingVertically;
        }
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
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
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }
}

impl<'a, K: Copy + 'a, Message: 'a> From<DragValue<'a, K, Message>> for Element<'a, Message> {
    fn from(w: DragValue<'a, K, Message>) -> Self {
        Element::new(w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Provisional choices, pinned so that flipping one
    // is a deliberate act: change the pin and the tests that assert it.
    const _: () = assert!(!DOUBLE_CLICK_STARTS_DRAG);
    const _: () = assert!(HOVER_SHOWS_RESIZE_CURSOR);
    const _: () = assert!(DRAG_THRESHOLD_PX_PLACEHOLDER == 3.0);

    const T: f32 = DRAG_THRESHOLD_PX_PLACEHOLDER as f32;

    fn k() -> KnobConstants {
        KnobConstants::default()
    }

    fn press(y: f32, t_ms: f64) -> DragInput {
        DragInput::Press { y, t_ms }
    }

    /// A move 10 ms after the previous event.
    fn mv(y: f32) -> DragInput {
        DragInput::Move {
            y,
            dt_s: 0.01,
            fine: false,
        }
    }

    fn wheel(notches: f32, fine: bool) -> DragInput {
        DragInput::Wheel { notches, fine }
    }

    fn run(logic: &mut DragLogic, inputs: &[DragInput]) -> Vec<DragOutput> {
        inputs.iter().flat_map(|&i| logic.handle(i, &k())).collect()
    }

    fn px(px: f32, dt_s: f64, fine: bool) -> DragOutput {
        DragOutput::Set {
            delta: Delta::Pixels { px, dt_s },
            fine,
        }
    }

    fn bracketed_notches(n: f32, fine: bool) -> Vec<DragOutput> {
        vec![
            DragOutput::BeginEdit,
            DragOutput::Set {
                delta: Delta::Notches(n),
                fine,
            },
            DragOutput::EndEdit,
        ]
    }

    #[test]
    fn click_without_movement_is_a_click_not_a_gesture() {
        let mut l = DragLogic::default();
        let out = run(
            &mut l,
            &[press(100.0, 0.0), mv(100.0 - (T - 1.0)), DragInput::Release],
        );
        assert_eq!(
            out,
            vec![DragOutput::Clicked],
            "no Begin, no Set below the threshold; Clicked on release"
        );
        assert!(!l.is_pressed());
    }

    #[test]
    fn drag_past_threshold_is_bracketed() {
        let mut l = DragLogic::default();
        let out = run(
            &mut l,
            &[
                press(100.0, 0.0),
                mv(100.0 - T),
                mv(90.0),
                mv(95.0),
                mv(95.0),
                mv(93.0),
                DragInput::Release,
            ],
        );
        assert_eq!(
            out,
            vec![
                DragOutput::BeginEdit,
                px(T, 0.01, false),
                px(100.0 - T - 90.0, 0.01, false),
                px(-5.0, 0.01, false),
                // The still move's 10 ms joins the next Set's interval.
                px(2.0, 0.02, false),
                DragOutput::EndEdit,
            ]
        );
        // Net movement = sum of the Sets (7 px up).
        let sum: f32 = out
            .iter()
            .filter_map(|o| match o {
                DragOutput::Set {
                    delta: Delta::Pixels { px, .. },
                    ..
                } => Some(*px),
                _ => None,
            })
            .sum();
        assert_eq!(sum, 7.0);
    }

    #[test]
    fn first_set_carries_the_time_since_the_press() {
        let mut l = DragLogic::default();
        let out = run(&mut l, &[press(100.0, 0.0), mv(99.0), mv(98.0), mv(90.0)]);
        assert_eq!(out, vec![DragOutput::BeginEdit, px(10.0, 0.03, false)]);
    }

    #[test]
    fn drag_down_is_negative() {
        let mut l = DragLogic::default();
        let out = run(&mut l, &[press(100.0, 0.0), mv(110.0)]);
        assert_eq!(out, vec![DragOutput::BeginEdit, px(-10.0, 0.01, false)]);
    }

    #[test]
    fn shift_sets_fine_flag() {
        let mut l = DragLogic::default();
        let fine = |y| DragInput::Move {
            y,
            dt_s: 0.01,
            fine: true,
        };
        let out = run(
            &mut l,
            &[press(100.0, 0.0), fine(90.0), mv(85.0), fine(80.0)],
        );
        assert_eq!(
            out,
            vec![
                DragOutput::BeginEdit,
                px(10.0, 0.01, true),
                px(5.0, 0.01, false),
                px(5.0, 0.01, true)
            ]
        );
        let mut l = DragLogic::default();
        assert_eq!(
            l.handle(wheel(1.0, true), &k()),
            bracketed_notches(1.0, true)
        );
    }

    #[test]
    fn wheel_is_one_bracketed_set() {
        for n in [1.0, -1.0, 0.5] {
            let mut l = DragLogic::default();
            assert_eq!(l.handle(wheel(n, false), &k()), bracketed_notches(n, false));
        }
        let mut l = DragLogic::default();
        assert_eq!(l.handle(wheel(0.0, false), &k()), vec![]);
        assert_eq!(l.handle(wheel(f32::NAN, false), &k()), vec![]);
    }

    #[test]
    fn wheel_while_the_button_is_down_is_ignored() {
        // As the knob (knob::interaction, Wheel "ignored during a drag").
        let mut l = DragLogic::default();
        let _ = run(&mut l, &[press(100.0, 0.0), mv(90.0)]);
        assert!(l.is_dragging());
        assert_eq!(l.handle(wheel(1.0, false), &k()), vec![]);
        let mut l = DragLogic::default();
        let _ = run(&mut l, &[press(100.0, 0.0)]);
        assert_eq!(l.handle(wheel(1.0, false), &k()), vec![], "pending press");
    }

    #[test]
    fn double_click_requests_entry() {
        let mut l = DragLogic::default();
        let t2 = k().double_click_ms - 1.0;
        let out = run(
            &mut l,
            &[
                press(100.0, 0.0),
                DragInput::Release,
                press(100.0, t2),
                mv(80.0),
                DragInput::Release,
            ],
        );
        assert_eq!(
            out,
            vec![DragOutput::Clicked, DragOutput::RequestEntry],
            "the second press opens entry and starts no drag and no click"
        );
    }

    #[test]
    fn double_click_interval_comes_from_the_owners_table() {
        let fast = KnobConstants {
            double_click_ms: 100.0,
            ..KnobConstants::default()
        };
        let mut l = DragLogic::default();
        let mut out = Vec::new();
        for i in [press(100.0, 0.0), DragInput::Release, press(100.0, 150.0)] {
            out.extend(l.handle(i, &fast));
        }
        assert_eq!(
            out,
            vec![DragOutput::Clicked],
            "150 ms > 100 ms: two single clicks"
        );
    }

    #[test]
    fn slow_second_click_is_not_a_double_click() {
        let mut l = DragLogic::default();
        let out = run(
            &mut l,
            &[
                press(100.0, 0.0),
                DragInput::Release,
                press(100.0, k().double_click_ms + 1.0),
                DragInput::Release,
            ],
        );
        assert_eq!(out, vec![DragOutput::Clicked, DragOutput::Clicked]);
    }

    #[test]
    fn drag_then_quick_click_is_not_a_double_click() {
        let mut l = DragLogic::default();
        let out = run(
            &mut l,
            &[
                press(100.0, 0.0),
                mv(90.0),
                DragInput::Release,
                press(90.0, 100.0),
                DragInput::Release,
            ],
        );
        assert!(!out.contains(&DragOutput::RequestEntry), "{out:?}");
        assert_eq!(out.last(), Some(&DragOutput::Clicked));
    }

    #[test]
    fn deltas_map_through_the_knob_table() {
        use crate::knob::constants::{
            DRAG_PX_FULL_RANGE_PLACEHOLDER, FINE_RATIO_PLACEHOLDER, WHEEL_NOTCH_PLACEHOLDER,
        };
        let k = KnobConstants::default();
        let eps = 1e-12;
        let pixels = |px: f32| Delta::Pixels { px, dt_s: 0.1 };
        // A drag over the knob's full-range distance moves the whole range.
        let full = DRAG_PX_FULL_RANGE_PLACEHOLDER as f32;
        assert!((normalised_delta(pixels(full), false, &k) - 1.0).abs() < eps);
        assert!((normalised_delta(pixels(-full / 2.0), false, &k) + 0.5).abs() < eps);
        // Shift: the knob's fine ratio.
        assert!((normalised_delta(pixels(full), true, &k) - FINE_RATIO_PLACEHOLDER).abs() < eps);
        // One wheel notch: the knob's notch step, fine-scaled with Shift.
        assert!(
            (normalised_delta(Delta::Notches(1.0), false, &k) - WHEEL_NOTCH_PLACEHOLDER).abs()
                < eps
        );
        assert!(
            (normalised_delta(Delta::Notches(-1.0), true, &k)
                + WHEEL_NOTCH_PLACEHOLDER * FINE_RATIO_PLACEHOLDER)
                .abs()
                < eps
        );
    }

    #[test]
    fn pixel_deltas_pass_through_the_speed_curve() {
        // A table whose curve doubles above 500 px/s: 10 px in 10 ms
        // (1000 px/s) counts double, 10 px in 1 s (10 px/s) single, unknown
        // time (0) as speed 0.
        fn doubled_when_fast(px_per_s: f64) -> f64 {
            if px_per_s > 500.0 { 2.0 } else { 1.0 }
        }
        let k = KnobConstants {
            speed_gain: doubled_when_fast,
            drag_px_full_range: 100.0,
            ..KnobConstants::default()
        };
        let d = |dt_s| normalised_delta(Delta::Pixels { px: -10.0, dt_s }, false, &k);
        assert!((d(0.01) + 0.2).abs() < 1e-12);
        assert!((d(1.0) + 0.1).abs() < 1e-12);
        assert!((d(0.0) + 0.1).abs() < 1e-12);
    }

    #[test]
    fn scroll_converts_to_notches_through_the_owners_table() {
        let k = k();
        assert_eq!(
            notches(mouse::ScrollDelta::Lines { x: 0.0, y: -2.0 }, &k),
            -2.0
        );
        assert_eq!(
            notches(
                mouse::ScrollDelta::Pixels {
                    x: 0.0,
                    y: k.wheel_px_per_notch as f32
                },
                &k
            ),
            1.0
        );
        let coarse = KnobConstants {
            wheel_px_per_notch: 40.0,
            ..KnobConstants::default()
        };
        assert_eq!(
            notches(mouse::ScrollDelta::Pixels { x: 0.0, y: 20.0 }, &coarse),
            0.5
        );
        assert_eq!(
            notches(mouse::ScrollDelta::Lines { x: 3.0, y: 0.0 }, &k),
            0.0,
            "horizontal only"
        );
    }

    mod widget {
        use super::super::*;
        use crate::widgets::entry_logic::FieldId;
        use iced::widget::{column, container};
        use iced::{Point, Settings};
        use iced_test::simulator::Simulator;

        type Msg = (FieldId, DragOutput);

        const WINDOW: Size = Size::new(400.0, 200.0);

        fn ui() -> Simulator<'static, Msg> {
            let field = DragValue::new(FieldId::Gain, "+6.00 dB").on_output(|f, o| (f, o));
            let root: Element<'static, Msg> = container(column![field]).padding(50).into();
            Simulator::with_size(Settings::default(), WINDOW, root)
        }

        fn moved(p: Point) -> Event {
            Event::Mouse(mouse::Event::CursorMoved { position: p })
        }

        fn scrolled(delta: mouse::ScrollDelta) -> Event {
            Event::Mouse(mouse::Event::WheelScrolled { delta })
        }

        /// The outputs with drag times replaced by 0 (wall-clock dependent).
        fn untimed(msgs: Vec<Msg>) -> Vec<Msg> {
            msgs.into_iter()
                .map(|(f, o)| match o {
                    DragOutput::Set {
                        delta: Delta::Pixels { px, dt_s },
                        fine,
                    } => {
                        assert!(dt_s >= 0.0 && dt_s.is_finite(), "dt {dt_s}");
                        (
                            f,
                            DragOutput::Set {
                                delta: Delta::Pixels { px, dt_s: 0.0 },
                                fine,
                            },
                        )
                    }
                    other => (f, other),
                })
                .collect()
        }

        const ON: Point = Point::new(60.0, 56.0);

        #[test]
        fn iced_drag_reports_bracketed_pixels() {
            let mut ui = ui();
            ui.point_at(ON);
            let _ = ui.simulate([
                moved(ON),
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                moved(Point::new(ON.x, ON.y - 10.0)),
                // Leaving the value keeps the drag.
                moved(Point::new(300.0, ON.y - 30.0)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ]);
            let msgs = untimed(ui.into_messages().collect());
            assert_eq!(
                msgs,
                vec![
                    (FieldId::Gain, DragOutput::BeginEdit),
                    (FieldId::Gain, super::px(10.0, 0.0, false)),
                    (FieldId::Gain, super::px(20.0, 0.0, false)),
                    (FieldId::Gain, DragOutput::EndEdit),
                ]
            );
        }

        #[test]
        fn iced_wheel_and_shift() {
            let mut ui = ui();
            ui.point_at(ON);
            let status = ui.simulate([
                moved(ON),
                Event::Keyboard(keyboard::Event::ModifiersChanged(
                    keyboard::Modifiers::SHIFT,
                )),
                scrolled(mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 }),
            ]);
            assert_eq!(status[2], iced::event::Status::Captured);
            let msgs: Vec<Msg> = ui.into_messages().collect();
            let want: Vec<Msg> = super::bracketed_notches(1.0, true)
                .into_iter()
                .map(|o| (FieldId::Gain, o))
                .collect();
            assert_eq!(msgs, want);
        }

        /// Issue #16: Shift held, the focus lost and back with no release seen (the shell empties
        /// its modifiers on either focus event and reports no change) — the notch is not fine;
        /// Shift reported again after the focus came back — fine.
        #[test]
        fn iced_wheel_after_focus_back_reads_shift_fresh() {
            let shift = Event::Keyboard(keyboard::Event::ModifiersChanged(
                keyboard::Modifiers::SHIFT,
            ));
            let lost = Event::Window(iced::window::Event::Unfocused);
            let back = Event::Window(iced::window::Event::Focused);
            let notch = scrolled(mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 });
            for (script, fine) in [
                (vec![shift.clone(), lost.clone(), back.clone()], false),
                (vec![shift.clone(), lost.clone()], false),
                (vec![shift.clone(), lost, back, shift], true),
            ] {
                let mut ui = ui();
                ui.point_at(ON);
                let events = [moved(ON)].into_iter().chain(script).chain([notch.clone()]);
                let _ = ui.simulate(events.collect::<Vec<_>>());
                let msgs: Vec<Msg> = ui.into_messages().collect();
                let want: Vec<Msg> = super::bracketed_notches(1.0, fine)
                    .into_iter()
                    .map(|o| (FieldId::Gain, o))
                    .collect();
                assert_eq!(msgs, want, "fine {fine}");
            }
        }

        #[test]
        fn zero_and_horizontal_wheel_events_are_not_captured() {
            let mut ui = ui();
            ui.point_at(ON);
            let status = ui.simulate([
                moved(ON),
                scrolled(mouse::ScrollDelta::Lines { x: 2.0, y: 0.0 }),
                scrolled(mouse::ScrollDelta::Pixels { x: 0.0, y: 0.0 }),
            ]);
            assert_eq!(status[1..], [iced::event::Status::Ignored; 2]);
            assert_eq!(ui.into_messages().count(), 0);
        }

        #[test]
        fn iced_click_and_double_click() {
            let mut ui = ui();
            ui.point_at(ON);
            let click = [
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ];
            let _ = ui.simulate([moved(ON)]);
            let _ = ui.simulate(click.clone());
            let _ = ui.simulate(click);
            let msgs: Vec<Msg> = ui.into_messages().collect();
            assert_eq!(
                msgs,
                vec![
                    (FieldId::Gain, DragOutput::Clicked),
                    (FieldId::Gain, DragOutput::RequestEntry)
                ]
            );
        }

        #[test]
        fn wheel_away_from_the_value_is_ignored() {
            let mut ui = ui();
            let away = Point::new(300.0, 150.0);
            ui.point_at(away);
            let _ = ui.simulate([
                moved(away),
                scrolled(mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 }),
            ]);
            assert_eq!(ui.into_messages().count(), 0);
        }

        #[test]
        fn owner_keys_are_generic() {
            // E.g. the slope value: its own key type, a click opens its menu.
            #[derive(Debug, Clone, Copy, PartialEq)]
            struct Slope;
            let field = DragValue::new(Slope, "12 dB/oct").on_output(|k, o| (k, o));
            let root: Element<'static, (Slope, DragOutput)> =
                container(column![field]).padding(50).into();
            let mut ui = Simulator::with_size(Settings::default(), WINDOW, root);
            ui.point_at(ON);
            let _ = ui.simulate([
                moved(ON),
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ]);
            let msgs: Vec<(Slope, DragOutput)> = ui.into_messages().collect();
            assert_eq!(msgs, vec![(Slope, DragOutput::Clicked)]);
        }
    }
}
