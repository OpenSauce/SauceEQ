//! The drawers' routing (part P1; issues #13, #14; the review's C1 – C7): what the
//! drawers' layer publishes for its controls and what it lets through, on the product layout.
//!
//! Two levels. The layer's own program (`canvas::Program::update` on [`Layer`], one
//! [`LayerState`] across events, as iced keeps it across rebuilds) at any window size, for what
//! it publishes, captures and asks to redraw. The rig (`SauceApp::view`'s live tree at 1187 × 712)
//! for what reaches the app and the layers beneath. Expected rects are the drawers' design
//! literals; the drawer controls' handlers are stubs until P2a / P4a, so the gestures' undo and
//! host lines are those parts' tests.

use iced::event::Status;
use iced::keyboard::{self, Modifiers};
use iced::widget::canvas::{Event as CanvasEvent, Program};
use iced::{Rectangle, Vector, window};

use super::hoverpanel::{Clock, alpha, click};
use super::*;
use crate::app::Message;
use crate::bar::OutputEvent;
use crate::bar::layout::{Content, Readout};
use crate::hoverpanel::analyzer::AnalyzerLook;
use crate::hoverpanel::controls::{Acts, Setting};
use crate::hoverpanel::layer::{Layer, LayerState, panel_rect, trigger_rect};
use crate::hoverpanel::output::OutputLook;
use crate::hoverpanel::{Control, Event as Panel, Hover, Input, Which};

/// The three window sizes: the reference, the smallest, the default.
const SIZES: [Size; 3] = [
    Size::new(1187.0, 712.0),
    Size::new(920.0, 384.0),
    Size::new(1312.0, 668.0),
];

/// `which` open and at rest.
fn open(which: Which) -> Hover {
    let t = Instant::now();
    let mut hover = Hover::default();
    hover.update(Panel::Click { which, at: t });
    for ms in [16, 1000, 2000] {
        hover.tick(t + Duration::from_millis(ms));
    }
    hover
}

/// The layer's program on the product layout in `size`, its state and cursor.
struct Pure {
    layer: Layer,
    state: LayerState,
    size: Size,
    cursor: mouse::Cursor,
}

/// What one event did: the published message, a frame asked for, captured.
type Done = (Option<Message>, bool, bool);

impl Pure {
    fn new(hover: &Hover, size: Size) -> Self {
        let (a, o) = (AnalyzerLook::default(), OutputLook::default());
        Pure {
            layer: Layer::of(hover, &Regions::PRODUCT, a, o),
            state: LayerState::default(),
            size,
            cursor: mouse::Cursor::Unavailable,
        }
    }

    fn event(&mut self, event: CanvasEvent) -> Done {
        let bounds = Rectangle::with_size(self.size);
        let action = self
            .layer
            .update(&mut self.state, &event, bounds, self.cursor);
        action.map_or((None, false, false), |a| {
            let (message, redraw, status) = a.into_inner();
            let redraw = redraw != window::RedrawRequest::Wait;
            (message, redraw, status == Status::Captured)
        })
    }

    fn mouse(&mut self, event: mouse::Event) -> Done {
        self.event(CanvasEvent::Mouse(event))
    }

    fn to(&mut self, p: Point) -> Done {
        self.cursor = mouse::Cursor::Available(p);
        self.mouse(mouse::Event::CursorMoved { position: p })
    }

    fn press(&mut self, button: mouse::Button) -> Done {
        self.mouse(mouse::Event::ButtonPressed(button))
    }

    fn release(&mut self) -> Done {
        self.mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
    }

    /// The centre of `control`'s press area.
    fn on(&self, control: Control) -> Point {
        let r = control
            .rect(&Regions::PRODUCT, self.size)
            .expect("a drawer");
        r.center()
    }
}

/// The input a done event published (`None`: no message).
fn input(done: &Done) -> Option<Input> {
    match done.0 {
        Some(Message::Drawer(input)) => Some(input),
        Some(ref m) => panic!("not a drawer input: {m:?}"),
        None => None,
    }
}

const LEFT: mouse::Button = mouse::Button::Left;

// C6, C1, the wheel and the drawers' press areas (origin the drawer's top-left).
#[test]
fn every_control_has_its_rule() {
    use Acts::{OnClick, OnDrag, OnPress};
    use Which::{Analyzer as A, Output as O};
    let s = |s| Control::Setting(s);
    #[rustfmt::skip]
    let table = [
        (Control::Pre, A, OnClick, (8.0, 8.0, 70.0, 26.0)),
        (Control::Post, A, OnClick, (82.0, 8.0, 70.0, 26.0)),
        (Control::Freeze, A, OnPress, (160.0, 8.0, 68.0, 26.0)),
        (s(Setting::Range), A, OnPress, (104.0, 42.0, 124.0, 26.0)),
        (s(Setting::Resolution), A, OnPress, (104.0, 72.0, 124.0, 26.0)),
        (s(Setting::Speed), A, OnPress, (104.0, 102.0, 124.0, 26.0)),
        (s(Setting::Tilt), A, OnPress, (104.0, 132.0, 124.0, 26.0)),
        (Control::OutputKnob, O, OnDrag, (8.0, 8.0, 50.0, 50.0)),
        (Control::Depth, O, OnDrag, (8.0, 82.0, 121.0, 26.0)),
        (Control::PhaseInvert, O, OnClick, (8.0, 116.0, 121.0, 26.0)),
        (Control::AutoGain, O, OnClick, (8.0, 147.0, 66.0, 26.0)),
        (Control::Meter, O, OnClick, (79.0, 147.0, 50.0, 26.0)),
    ];
    let all: Vec<_> = Control::ANALYZER
        .into_iter()
        .chain(Control::OUTPUT)
        .collect();
    assert_eq!(all, table.map(|t| t.0), "every control, in order");
    for (c, drawer, acts, (x, y, w, h)) in table {
        let area = Rectangle::new(Point::new(x, y), Size::new(w, h));
        assert_eq!(
            (c.drawer(), c.acts(), c.area()),
            (drawer, acts, area),
            "{c:?}"
        );
        let drags = acts == OnDrag;
        assert_eq!(
            (c.keeps_through_leave(), c.takes_wheel()),
            (drags, drags),
            "{c:?}"
        );
    }
    // At the reference: the analyzer drawer 712, 25; the output drawer 954, 25.
    let at = |c: Control| c.rect(&Regions::PRODUCT, REFERENCE_SIZE);
    let pre = Rectangle::new(Point::new(720.0, 33.0), Size::new(70.0, 26.0));
    let knob = Rectangle::new(Point::new(962.0, 33.0), Size::new(50.0, 50.0));
    assert_eq!(
        (at(Control::Pre), at(Control::OutputKnob)),
        (Some(pre), Some(knob))
    );
    // A layout whose panels stand on the bottom strip (the reference's) holds no control.
    let bottom = Regions {
        panels: crate::regions::PanelPlace::OnBottomBar,
        ..Regions::PRODUCT
    };
    assert_eq!(Control::Pre.rect(&bottom, REFERENCE_SIZE), None);
}

/// Each control of `which` at `size`: a left press publishes its press, captured, with no lost
/// press; its release on it publishes its release with `on` itself.
fn presses_publish(which: Which, size: Size) {
    let controls: &[Control] = match which {
        Which::Analyzer => &Control::ANALYZER,
        Which::Output => &Control::OUTPUT,
    };
    let mut pure = Pure::new(&open(which), size);
    let drawer = panel_rect(which, &Regions::PRODUCT, size);
    for &c in controls {
        let p = pure.on(c);
        assert!(drawer.contains(p), "{c:?} at {size:?} inside its drawer");
        pure.to(p);
        let pressed = pure.press(LEFT);
        assert!(pressed.2, "{c:?} at {size:?}: captured");
        assert!(
            matches!(input(&pressed), Some(Input::Press { control, lost: None, pos, .. })
                if control == c && pos == p),
            "{c:?} at {size:?}: {pressed:?}"
        );
        let released = pure.release();
        assert!(
            matches!(input(&released), Some(Input::Release { control, on: Some(on), .. })
                if control == c && on == c),
            "{c:?} at {size:?}: {released:?}"
        );
    }
}

#[test]
fn a_press_on_each_control_publishes_its_control() {
    for size in SIZES {
        presses_publish(Which::Analyzer, size);
        presses_publish(Which::Output, size);
    }
    // Through the app at 1187 × 712: a real press publishes the press, stamped.
    let mut rig = Rig::product();
    for which in [Which::Analyzer, Which::Output] {
        let mut c = Clock::start(&mut rig);
        let at = trigger_at(&rig, which);
        click(&mut rig, at);
        c.to(&mut rig, 20);
        let controls = if which == Which::Analyzer {
            &Control::ANALYZER[..]
        } else {
            &Control::OUTPUT[..]
        };
        for &control in controls {
            let p = control
                .rect(rig.app.regions(), REFERENCE_SIZE)
                .expect("rect");
            rig.move_to(p.center_x(), p.center_y());
            let before = Instant::now();
            let seen = rig.send_seen(mouse::Event::ButtonPressed(LEFT));
            let ok = matches!(seen[..], [Message::Drawer(Input::Press { control: c, at, .. })]
                if c == control && at >= before);
            assert!(ok, "{control:?}: {seen:?}");
            rig.release();
            // A setting's press opens its list over the values below it: closed before the next.
            if matches!(control, Control::Setting(_)) {
                super::key_press(&mut rig, iced::keyboard::key::Named::Escape);
            }
        }
    }
}

/// The trigger's centre of `which` on the rig.
fn trigger_at(rig: &Rig, which: Which) -> (f32, f32) {
    let r = trigger_rect(which, rig.app.regions(), REFERENCE_SIZE);
    (r.center_x(), r.center_y())
}

/// The rig with `which` open by a click on its trigger, at rest.
fn rig_open(which: Which) -> Rig {
    let mut rig = Rig::product();
    let mut c = Clock::start(&mut rig);
    let at = trigger_at(&rig, which);
    click(&mut rig, at);
    c.to(&mut rig, 20);
    assert_eq!(alpha(&rig, which), Some(1.0), "{which:?} open");
    rig
}

#[test]
fn a_control_drag_captures_moves_until_release() {
    let mut rig = rig_open(Which::Output);
    let depth = Control::Depth
        .rect(rig.app.regions(), REFERENCE_SIZE)
        .expect("rect");
    rig.move_to(depth.center_x(), depth.center_y());
    rig.press();
    // Across the drawer, onto the plot and the bar: every move is the drawer's alone.
    for (x, y) in [(1000.0, 150.0), (600.0, 300.0), (300.0, 12.0)] {
        let seen = rig.send_seen(mouse::Event::CursorMoved {
            position: Point::new(x, y),
        });
        let ok = matches!(seen[..], [Message::Drawer(Input::Move { control: Control::Depth, pos, .. })]
            if pos == Point::new(x, y));
        assert!(ok, "({x}, {y}): {seen:?}");
    }
    let seen = rig.send_seen(mouse::Event::ButtonReleased(LEFT));
    let ok = matches!(
        seen[..],
        [Message::Drawer(Input::Release {
            control: Control::Depth,
            on: None,
            ..
        })]
    );
    assert!(ok, "released on the bar: {seen:?}");
    let mut pure = Pure::new(&open(Which::Output), REFERENCE_SIZE);
    pure.to(pure.on(Control::Depth));
    pure.press(LEFT);
    let bounds = Rectangle::with_size(REFERENCE_SIZE);
    let far = mouse::Cursor::Available(Point::new(100.0, 600.0));
    let idle = pure.layer.mouse_interaction(&pure.state, bounds, far);
    assert_eq!(
        idle,
        mouse::Interaction::Idle,
        "nothing beneath hovers while held"
    );
    pure.release();
    let free = pure.layer.mouse_interaction(&pure.state, bounds, far);
    assert_eq!(free, mouse::Interaction::None, "released");
}

// C1: the knob's and Depth's press goes on through a window leave; Freeze's is cancelled.
#[test]
fn a_knob_drag_goes_on_through_a_window_leave() {
    for drag in [Control::OutputKnob, Control::Depth] {
        let mut pure = Pure::new(&open(Which::Output), REFERENCE_SIZE);
        pure.to(pure.on(drag));
        pure.press(LEFT);
        let left = pure.mouse(mouse::Event::CursorLeft);
        assert_eq!(input(&left), None, "{drag:?}: no cancel at the leave");
        pure.cursor = mouse::Cursor::Unavailable;
        let out = Point::new(1300.0, -40.0);
        let moved = pure.mouse(mouse::Event::CursorMoved { position: out });
        let ok = matches!(input(&moved), Some(Input::Move { control, pos, .. })
            if control == drag && pos == out);
        assert!(
            ok && moved.2,
            "{drag:?}: the move out of the window: {moved:?}"
        );
        let released = pure.release();
        let ok = matches!(input(&released), Some(Input::Release { control, on: None, pos: None, .. })
            if control == drag);
        assert!(ok && released.2, "{drag:?}: {released:?}");
        assert_eq!(pure.release(), (None, false, false), "captured once");
    }
    let mut pure = Pure::new(&open(Which::Analyzer), REFERENCE_SIZE);
    pure.to(pure.on(Control::Freeze));
    pure.press(LEFT);
    let left = pure.mouse(mouse::Event::CursorLeft);
    let cancel = Input::Cancel {
        control: Control::Freeze,
    };
    assert_eq!(
        (input(&left), left.2),
        (Some(cancel), false),
        "Freeze: cancelled"
    );
    pure.cursor = mouse::Cursor::Unavailable;
    assert_eq!(pure.release(), (None, false, false), "its slot freed");
}

// C2: a held control press whose release was lost is cancelled by the next left press.
#[test]
fn a_lost_control_release_is_ended_by_the_next_press() {
    let mut pure = Pure::new(&open(Which::Output), REFERENCE_SIZE);
    let depth = Some(Control::Depth);
    // A new press on a control names the lost one.
    pure.to(pure.on(Control::Depth));
    pure.press(LEFT);
    pure.to(pure.on(Control::PhaseInvert));
    let pressed = pure.press(LEFT);
    let ok = matches!(input(&pressed), Some(Input::Press { control: Control::PhaseInvert, lost, .. })
        if lost == depth);
    assert!(ok && pressed.2, "{pressed:?}");
    // A new press on the drawer off every control: a cancel, captured.
    pure.to(pure.on(Control::Depth));
    pure.press(LEFT);
    let drawer = panel_rect(Which::Output, &Regions::PRODUCT, REFERENCE_SIZE);
    // Under the gain number's press area (its typed field, `Regions::output_fields`).
    let number = (Regions::PRODUCT.output_fields.drawer_gain).expect("the gain field's place");
    let p = Point::new(drawer.x + 100.0, drawer.y + number.y + number.height + 2.0);
    let none = crate::hoverpanel::controls::control_at(
        Which::Output,
        &Regions::PRODUCT,
        REFERENCE_SIZE,
        p,
    );
    assert_eq!(none, None, "off every control");
    pure.to(p);
    let off = pure.press(LEFT);
    let cancel = Some(Input::Cancel {
        control: Control::Depth,
    });
    assert_eq!((input(&off), off.2), (cancel, true), "off the controls");
    pure.release();
    // A new press off the drawer: a cancel, and the press passes beneath.
    pure.to(pure.on(Control::Depth));
    pure.press(LEFT);
    pure.to(Point::new(300.0, 300.0));
    let away = pure.press(LEFT);
    assert_eq!((input(&away), away.2), (cancel, false), "off the drawer");
    // A right press ends nothing.
    pure.release();
    pure.to(pure.on(Control::Depth));
    pure.press(LEFT);
    let right = pure.press(mouse::Button::Right);
    assert_eq!(input(&right), None, "a right press");
}

// C3: the modifiers are tracked, not captured, ride in the press and each move, and outlive a
// leave.
#[test]
fn modifiers_ride_in_the_press_and_moves_through_a_leave() {
    let mut pure = Pure::new(&open(Which::Output), REFERENCE_SIZE);
    let ctrl = keyboard::Event::ModifiersChanged(Modifiers::CTRL);
    assert_eq!(
        pure.event(CanvasEvent::Keyboard(ctrl)),
        (None, false, false)
    );
    pure.mouse(mouse::Event::CursorLeft);
    pure.to(pure.on(Control::OutputKnob));
    let pressed = pure.press(LEFT);
    let ok = matches!(input(&pressed), Some(Input::Press { mods, .. }) if mods == Modifiers::CTRL);
    assert!(ok, "{pressed:?}");
    let moved = pure.to(pure.on(Control::OutputKnob) + Vector::new(0.0, 10.0));
    let ok = matches!(input(&moved), Some(Input::Move { mods, .. }) if mods == Modifiers::CTRL);
    assert!(ok, "{moved:?}");
}

// C7: a change of the pointed-at control asks for a frame and captures nothing.
#[test]
fn the_pointed_control_asks_for_a_frame_without_capturing() {
    let mut pure = Pure::new(&open(Which::Analyzer), REFERENCE_SIZE);
    let pre = pure.on(Control::Pre);
    assert_eq!(pure.to(pre), (None, true, false), "onto Pre");
    assert_eq!(pure.state.held.pointed(), Some(Control::Pre));
    assert_eq!(
        pure.to(pre + Vector::new(2.0, 0.0)),
        (None, false, false),
        "on Pre"
    );
    let post = pure.on(Control::Post);
    assert_eq!(pure.to(post), (None, true, false), "onto Post");
    assert_eq!(
        pure.to(Point::new(300.0, 300.0)),
        (None, true, false),
        "off"
    );
    assert_eq!(pure.state.held.pointed(), None);
    // A control press held: no other control is pointed at.
    pure.to(pre);
    pure.press(LEFT);
    // (A published message redraws by itself.)
    let moved = pure.to(post);
    let ok = matches!(
        input(&moved),
        Some(Input::Move {
            control: Control::Pre,
            ..
        })
    );
    assert!(ok && moved.2, "{moved:?}");
    assert_eq!(pure.state.held.pointed(), None, "Post while Pre is held");
    pure.release();
    // A press passed beneath and held: nothing is pointed at.
    pure.to(Point::new(300.0, 300.0));
    pure.press(LEFT);
    assert_eq!(pure.to(pre), (None, false, false), "a passed press held");
    assert_eq!(pure.state.held.pointed(), None);
}

#[test]
fn a_captured_press_released_after_the_drawer_closed_is_captured_once() {
    for (at, want) in [(Some(Control::Pre), true), (None, false)] {
        let mut pure = Pure::new(&open(Which::Analyzer), REFERENCE_SIZE);
        let drawer = panel_rect(Which::Analyzer, &Regions::PRODUCT, REFERENCE_SIZE);
        let p = at.map_or(Point::new(drawer.x + 20.0, drawer.y + 60.0), |c| pure.on(c));
        pure.to(p);
        assert!(pure.press(LEFT).2, "{at:?}: captured");
        // The drawer closes (its trigger clicked: the layer's program is rebuilt).
        pure.layer = Pure::new(&Hover::default(), REFERENCE_SIZE).layer;
        let released = pure.release();
        let published = matches!(input(&released), Some(Input::Release { on: None, .. }));
        assert_eq!(
            (released.2, published),
            (true, want),
            "{at:?}: {released:?}"
        );
        assert_eq!(pure.release(), (None, false, false), "{at:?}: once");
    }
}

// C5 and the wheel: a right press on a drawer, on a control too, and a wheel turn off the knob
// and Depth reach nothing beneath and publish nothing; the wheel on the knob is the knob's.
#[test]
fn right_press_and_wheel_on_a_drawer_reach_nothing_beneath() {
    let wheel = mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
    };
    let right = mouse::Event::ButtonPressed(mouse::Button::Right);
    let drawer = |rig: &Rig| panel_rect(Which::Output, rig.app.regions(), REFERENCE_SIZE);
    // With no drawer open, the same right press on the plot reaches the display.
    let mut bare = Rig::product();
    let d = drawer(&bare);
    bare.move_to(d.x + 20.0, d.y + 70.0);
    assert!(
        !bare.send_seen(right).is_empty(),
        "the display takes it bare"
    );
    let mut rig = rig_open(Which::Output);
    for c in [None, Some(Control::PhaseInvert), Some(Control::Meter)] {
        let r = c.map_or(
            Rectangle::new(Point::new(d.x + 20.0, d.y + 70.0), Size::ZERO),
            |c| c.rect(rig.app.regions(), REFERENCE_SIZE).expect("rect"),
        );
        rig.move_to(r.center_x(), r.center_y());
        assert_eq!(rig.send_seen(right), [], "{c:?}: right press");
        let up = rig.send_seen(mouse::Event::ButtonReleased(mouse::Button::Right));
        assert_eq!(up, [], "{c:?}: its release");
        assert_eq!(rig.send_seen(wheel), [], "{c:?}: wheel");
    }
    let knob = Control::OutputKnob
        .rect(rig.app.regions(), REFERENCE_SIZE)
        .expect("rect");
    rig.move_to(knob.center_x(), knob.center_y());
    assert_eq!(rig.send_seen(right), [], "a right press on the knob");
    rig.send(mouse::Event::ButtonReleased(mouse::Button::Right));
    let seen = rig.send_seen(wheel);
    let ok = matches!(
        seen[..],
        [Message::Drawer(Input::Wheel {
            control: Control::OutputKnob,
            ..
        })]
    );
    assert!(ok, "the wheel on the knob: {seen:?}");
    assert_eq!(alpha(&rig, Which::Output), Some(1.0), "still open");
    // The notch is the knob's own (P4b: one gesture on the output gain); nothing beneath is written.
    let gain = crate::backend::ParamId::Output(crate::backend::OutputParam::Gain);
    let calls = rig.mock.calls();
    let on_gain = |c: &crate::backend::Call| {
        use crate::backend::Call::{Begin, End, Set};
        matches!(*c, Begin(p) | Set(p, _) | End(p) if p == gain)
    };
    assert!(
        !calls.is_empty() && calls.iter().all(on_gain),
        "only the knob's gain is written: {calls:?}"
    );
}

/// No drawer input among `seen`.
fn no_drawer_input(seen: &[Message], what: &str) {
    let any = seen.iter().any(|m| matches!(m, Message::Drawer(_)));
    assert!(!any, "{what}: {seen:?}");
}

// #13: the output value's drag runs on over the open drawer (H-PANELS 9).
#[test]
fn i13_output_drag_runs_over_the_open_drawer() {
    let mut rig = rig_open(Which::Output);
    let gain = bar_point(&rig, Content::Readout(Readout::OutputGain));
    let d = panel_rect(Which::Output, rig.app.regions(), REFERENCE_SIZE);
    rig.move_to(gain.0, gain.1);
    no_drawer_input(&rig.send_seen(mouse::Event::ButtonPressed(LEFT)), "press");
    let drag = |m: &Message| {
        matches!(
            m,
            Message::Output(OutputEvent::DragStart(_) | OutputEvent::DragTo(_))
        )
    };
    // From the move that passes the threshold on, one value per move.
    let mut moves = 0;
    for k in 1..=30 {
        let y = gain.1 + 10.0 * k as f32;
        let seen = rig.send_seen(mouse::Event::CursorMoved {
            position: Point::new(gain.0, y),
        });
        no_drawer_input(&seen, "move");
        let values = seen.iter().filter(|m| drag(m)).count();
        if moves > 0 || values > 0 {
            assert_eq!(values, 1, "y {y}: {seen:?}");
            moves += 1;
        }
    }
    assert!(
        gain.1 + 300.0 > d.y + d.height,
        "the drag crossed the drawer"
    );
    assert!(moves > 20, "values on {moves} moves");
    let seen = rig.send_seen(mouse::Event::ButtonReleased(LEFT));
    assert!(
        matches!(seen[..], [Message::Output(OutputEvent::DragEnd)]),
        "{seen:?}"
    );
    assert!(
        rig.app.hover.panels().sticky(Which::Output),
        "the drawer stays"
    );
    assert_eq!(rig.app.state().undo.past.len(), 1, "one undo state");
    rig.mock.assert_bracketed();
}

// A display drag that starts beside a drawer runs across it and ends on it.
#[test]
fn display_drag_across_a_drawer_stays_balanced() {
    let mut rig = rig_open(Which::Analyzer);
    let d = panel_rect(Which::Analyzer, rig.app.regions(), REFERENCE_SIZE);
    // A press on the flat curve beside the drawer, dragged onto the drawer's centre.
    let (x, y) = (d.x - 80.0, rig.layout().y_of_db(0.0).round() as f32);
    let end = d.center();
    rig.move_to(x, y);
    no_drawer_input(&rig.send_seen(mouse::Event::ButtonPressed(LEFT)), "press");
    for k in 1..=10 {
        let t = k as f32 / 10.0;
        let p = Point::new(x + (end.x - x) * t, y + (end.y - y) * t);
        let seen = rig.send_seen(mouse::Event::CursorMoved { position: p });
        no_drawer_input(&seen, "move");
    }
    no_drawer_input(
        &rig.send_seen(mouse::Event::ButtonReleased(LEFT)),
        "release",
    );
    assert_eq!(rig.app.state().used_bands().len(), 1, "the drag's band");
    assert_eq!(rig.app.state().undo.past.len(), 1, "one undo state");
    rig.mock.assert_bracketed();
    assert!(
        rig.app.hover.panels().sticky(Which::Analyzer),
        "the drawer stays"
    );
}

// #14 (H-PANELS 2): Escape does nothing to an open panel and writes nothing.
#[test]
fn i14_escape_leaves_a_kept_panel_open() {
    for which in [Which::Analyzer, Which::Output] {
        let mut rig = rig_open(which);
        let mut c = Clock::start(&mut rig);
        let undo = rig.app.state().undo.past.len();
        rig.mock.clear_calls();
        key_press(&mut rig, iced::keyboard::key::Named::Escape);
        c.to(&mut rig, 30);
        assert_eq!(alpha(&rig, which), Some(1.0), "{which:?} stays open");
        assert!(rig.app.hover.panels().sticky(which), "{which:?} sticky");
        assert_eq!(rig.mock.calls(), [], "{which:?}: nothing written");
        assert_eq!(
            rig.app.state().undo.past.len(),
            undo,
            "{which:?}: no undo state"
        );
    }
}

// #14 (H-PANELS 2, its control trace): a click in the empty display with a panel open adds the
// band the same click adds with no panel, and the panel stays.
#[test]
fn i14_empty_display_click_adds_a_band_and_keeps_the_panel() {
    for which in [Which::Analyzer, Which::Output] {
        let mut bare = Rig::product();
        let mut rig = rig_open(which);
        for r in [&mut bare, &mut rig] {
            let at = crate::scenes::on_plot(r.app.regions(), crate::scenes::SINGLE_CLICK_AT);
            r.move_to(at.x, at.y);
            r.press();
            r.release();
        }
        assert_eq!(
            bare.app.state().used_bands().len(),
            1,
            "the bare click adds one"
        );
        assert_eq!(
            rig.mock.snapshot(),
            bare.mock.snapshot(),
            "{which:?}: the same band"
        );
        assert_eq!(
            rig.app.state().undo.past.len(),
            1,
            "{which:?}: one undo state"
        );
        assert!(rig.app.hover.panels().sticky(which), "{which:?} stays");
        assert_eq!(alpha(&rig, which), Some(1.0));
    }
}
