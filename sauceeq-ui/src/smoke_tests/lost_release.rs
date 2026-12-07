//! Issue #32 through iced: a mouse release let go outside the window ends the press as a release
//! would.
//!
//! On X11 the shell (the baseview fork, patch 3) delivers a release the window never received as
//! soon as a later event shows the button up, before that event: at re-entry the window gets
//! `ButtonReleased`, `CursorEntered`, `CursorMoved` in that order, all queued before the next
//! frame. `iced_baseview` queues a frame's events and updates the interface at the frame. Before
//! its patch 3 it ran one `update` with the cursor after the last event, so the release was seen
//! where the pointer came back ([`Shell::Old`]); with patch 3 each event keeps the cursor it
//! arrived with and `update` runs once per run of equal cursor, in order ([`Shell::Fixed`]): the
//! release is seen with no cursor after a leave, at the last position otherwise.
//!
//! [`send_batch`] mirrors the shell's frame on the rig: one interface build, `update` once
//! ([`Shell::Old`]) or per run ([`Shell::Fixed`], [`runs`] as the fork's `cursor_runs::runs`),
//! every message through `SauceApp::update` after the frame. [`leave`] is a `CursorLeft` with
//! the cursor gone, as the shell's window state has it.

use std::ops::Range;

use iced::Event;
use sauceeq_dsp::band::{BandId, BandParams, Slope};

use super::context_menu::{dot, open};
use super::hoverpanel::{Clock, alpha, click};
use super::reset_and_slope_wheel::low_cut;
use super::typed_entry::open_knob;
use super::*;
use crate::app::Message;
use crate::bar::layout::{Content, Readout};
use crate::hoverpanel::layer::trigger_rect;
use crate::hoverpanel::{Control, Which};
use crate::menus::context::{self, Target as MenuTarget};
use crate::panel::{KnobId, Model, widget};
use crate::param_display::input::Target;
use crate::param_display::layout::Field;

/// Which `iced_baseview` frame [`send_batch`] runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shell {
    /// 0.6.0 before patch 3: one `update` with the cursor after the frame's last event.
    Old,
    /// Patch 3: one `update` per run of events that arrived with the same cursor, in order.
    Fixed,
}

/// The cursor after `event`, as the shell's window state keeps it (`update_cursor_position`):
/// a move sets it, a leave clears it, every other event keeps it.
fn cursor_after(cursor: mouse::Cursor, event: &Event) -> mouse::Cursor {
    match event {
        Event::Mouse(mouse::Event::CursorMoved { position }) => mouse::Cursor::Available(*position),
        Event::Mouse(mouse::Event::CursorLeft) => mouse::Cursor::Unavailable,
        _ => cursor,
    }
}

/// Maximal runs of consecutive equal cursors, in order: each run's index range and cursor (the
/// fork's `cursor_runs::runs`).
fn runs(cursors: &[mouse::Cursor]) -> Vec<(Range<usize>, mouse::Cursor)> {
    let mut start = 0;
    cursors
        .chunk_by(|a, b| a == b)
        .map(|run| {
            let range = start..start + run.len();
            start = range.end;
            (range, run[0])
        })
        .collect()
}

/// One shell frame holding `events`: the interface built once, `update` as `shell` runs it,
/// then every published message through `SauceApp::update`. Returns the messages.
fn send_batch(rig: &mut Rig, events: &[Event], shell: Shell) -> Vec<Message> {
    let mut cursor = rig.cursor;
    let cursors: Vec<_> = events
        .iter()
        .map(|e| {
            cursor = cursor_after(cursor, e);
            cursor
        })
        .collect();
    let cache = std::mem::take(&mut rig.cache);
    let mut ui = UserInterface::build(rig.app.view(), REFERENCE_SIZE, cache, &mut rig.renderer);
    let mut messages = Vec::new();
    let r = &mut rig.renderer;
    match shell {
        Shell::Old => {
            let _ = ui.update(events, cursor, r, &mut clipboard::Null, &mut messages);
        }
        Shell::Fixed => {
            for (range, at) in runs(&cursors) {
                let _ = ui.update(&events[range], at, r, &mut clipboard::Null, &mut messages);
            }
        }
    }
    rig.cache = ui.into_cache();
    rig.cursor = cursor;
    for m in messages.clone() {
        rig.app.update(m);
    }
    messages
}

/// The pointer leaves the window: `CursorLeft`, the cursor gone before its update.
fn leave(rig: &mut Rig) {
    rig.cursor = mouse::Cursor::Unavailable;
    rig.send_event(Event::Mouse(mouse::Event::CursorLeft));
}

fn moved((x, y): (f32, f32)) -> Event {
    Event::Mouse(mouse::Event::CursorMoved {
        position: Point::new(x, y),
    })
}

fn released(b: mouse::Button) -> Event {
    Event::Mouse(mouse::Event::ButtonReleased(b))
}

/// The re-entry after a release let go outside: the inferred release, `CursorEntered`, the move
/// to `at`, in one frame.
fn reveal(at: (f32, f32)) -> [Event; 3] {
    [
        released(mouse::Button::Left),
        Event::Mouse(mouse::Event::CursorEntered),
        moved(at),
    ]
}

/// A point at least 150 px from `(x, y)` inside the window, on the same row.
fn far((x, y): (f32, f32)) -> (f32, f32) {
    if x > W as f32 / 2.0 {
        (x - 200.0, y)
    } else {
        (x + 200.0, y)
    }
}

/// The parameter box's `target` cell centre on the box shown now.
fn box_cell(rig: &Rig, target: Target) -> (f32, f32) {
    let model = rig.app.param_display().expect("the box shown");
    let placed = crate::param_display::geometry(&model, REFERENCE_SIZE);
    let c = (placed.targets.iter())
        .find(|a| a.target == target)
        .unwrap_or_else(|| panic!("{target:?} on the box"))
        .rect()
        .center();
    (c.x, c.y)
}

/// `knob`'s centre on the panel shown now.
fn knob_at(rig: &Rig, knob: KnobId) -> (f32, f32) {
    let model = Model::of(rig.app.state()).expect("a panel");
    let regions = rig.app.regions();
    let o = widget::origin(&model, REFERENCE_SIZE, regions).expect("fits");
    let c = knob.centre_on(o, regions);
    (c.x, c.y)
}

fn band_param(rig: &Rig, p: BandParam) -> ParamId {
    ParamId::Band(rig.app.state().used_bands()[0], p)
}

/// Every `Begin` in `calls` has exactly one `End` of its parameter, before that parameter's next
/// `Begin` and after its last `Set` of the gesture; none is left open, and something began.
#[track_caller]
fn each_begun_ends_once(calls: &[Call], what: &str) {
    let mut open: Vec<ParamId> = Vec::new();
    let mut began = 0;
    for (i, c) in calls.iter().enumerate() {
        match c {
            Call::Begin(p) => {
                assert!(
                    !open.contains(p),
                    "{what}: {p:?} begun twice at {i}: {calls:?}"
                );
                open.push(*p);
                began += 1;
            }
            Call::Set(p, _) => {
                let held = open.contains(p);
                assert!(
                    held,
                    "{what}: {p:?} Set outside a gesture at {i}: {calls:?}"
                );
            }
            Call::End(p) => {
                let Some(at) = open.iter().position(|q| q == p) else {
                    panic!("{what}: {p:?} End with no Begin at {i}: {calls:?}");
                };
                open.remove(at);
            }
            _ => {}
        }
    }
    assert!(began > 0, "{what}: a gesture began: {calls:?}");
    assert!(open.is_empty(), "{what}: left open {open:?}: {calls:?}");
}

// ---- Batched reveal (review condition 2) ----

/// A Bell 1 kHz 0 dB hovered (its box shown), ✕ pressed, the pointer gone, then the re-entry
/// onto ✕ in one frame. Returns the rig after it.
fn delete_pressed_then_reveal_onto_it(shell: Shell) -> (Rig, Vec<Message>) {
    let (mut rig, _, at) = rig_with_bell_by(Rig::product_with, 0.0);
    rig.move_to(at.0, at.1);
    let x = box_cell(&rig, Target::Delete);
    rig.move_to(x.0, x.1);
    rig.press();
    assert_eq!(
        rig.app.state().used_bands().len(),
        1,
        "the press deletes nothing"
    );
    leave(&mut rig);
    let seen = send_batch(&mut rig, &reveal(x), shell);
    (rig, seen)
}

fn is_delete(m: &Message) -> bool {
    matches!(
        m,
        Message::ParamDisplay(crate::param_display::Event::Delete(_))
    )
}

/// With the patched shell the release runs with no cursor (after the leave): it is no click on
/// ✕, so the band stays.
#[test]
fn a_release_outside_after_a_press_on_delete_deletes_nothing() {
    let (rig, seen) = delete_pressed_then_reveal_onto_it(Shell::Fixed);
    assert!(!seen.iter().any(is_delete), "no Delete: {seen:?}");
    assert_eq!(rig.app.state().used_bands().len(), 1, "the band stays");
    assert!(rig.mock.calls().is_empty(), "{:?}", rig.mock.calls());
}

/// The old shell model (one `update` with the cursor after the frame): the release is seen on ✕,
/// where the pointer came back, and deletes the band. Kept as the record of what patch 3 fixes.
#[test]
fn old_shell_a_release_outside_after_a_press_on_delete_deleted_the_band() {
    let (rig, seen) = delete_pressed_then_reveal_onto_it(Shell::Old);
    assert!(seen.iter().any(is_delete), "Delete: {seen:?}");
    assert!(rig.app.state().used_bands().is_empty(), "the band deleted");
}

/// The bar's output-gain text pressed (no drag), the pointer gone, the re-entry onto the output
/// trigger: no click, so no drawer opens.
#[test]
fn a_release_outside_after_a_press_on_the_output_value_opens_no_drawer() {
    let mut rig = Rig::product();
    let mut c = Clock::start(&mut rig);
    let at = bar_point(&rig, Content::Readout(Readout::OutputGain));
    let r = trigger_rect(Which::Output, rig.app.regions(), REFERENCE_SIZE);
    let trigger = (r.center_x(), r.center_y());
    rig.move_to(at.0, at.1);
    rig.press();
    leave(&mut rig);
    send_batch(&mut rig, &reveal(trigger), Shell::Fixed);
    c.to(&mut rig, 20);
    assert_eq!(alpha(&rig, Which::Output), None, "no drawer");
    assert!(rig.mock.calls().is_empty(), "{:?}", rig.mock.calls());
    // The trigger still opens it with a click (the old shell model would have opened it above).
    click(&mut rig, trigger);
    c.to(&mut rig, 40);
    assert_eq!(alpha(&rig, Which::Output), Some(1.0), "a click opens");
}

/// A Bell 1 kHz 0 dB's dot dragged 20 px up, the pointer gone, the re-entry 200 px away: the
/// band keeps the last move's values.
#[test]
fn a_dot_drag_released_outside_keeps_the_last_moves_values() {
    let (mut rig, _, (x, y)) = rig_with_bell_by(Rig::product_with, 0.0);
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 10.0);
    rig.move_to(x, y - 20.0);
    let last = rig.only();
    leave(&mut rig);
    send_batch(&mut rig, &reveal(far((x, y))), Shell::Fixed);
    assert_eq!(rig.only(), last);
    // 20 px at the product layout's 2/37 dB per px.
    assert!((last.gain_db - 40.0 / 37.0).abs() < 1e-9, "{last:?}");
}

// ---- Per surface ----

/// A surface: its rig, where its press lands, the moves (offsets from the press) its drag makes.
struct Surface {
    name: &'static str,
    rig: fn() -> Rig,
    at: fn(&mut Rig) -> (f32, f32),
    moves: [(f32, f32); 2],
}

fn up_20() -> [(f32, f32); 2] {
    [(0.0, -10.0), (0.0, -20.0)]
}

fn bell_rig() -> Rig {
    rig_with_bell_by(Rig::product_with, 0.0).0
}

fn selected_bell_rig() -> Rig {
    rig_selected_by(Rig::product_with, &[BandParams::default()])
}

/// The output drawer opened by a click on its trigger and faded in.
fn drawer_rig() -> Rig {
    let mut rig = Rig::product();
    let mut c = Clock::start(&mut rig);
    let r = trigger_rect(Which::Output, rig.app.regions(), REFERENCE_SIZE);
    click(&mut rig, (r.center_x(), r.center_y()));
    c.to(&mut rig, 20);
    assert_eq!(alpha(&rig, Which::Output), Some(1.0), "open");
    rig
}

fn control_at(rig: &Rig, control: Control) -> (f32, f32) {
    let k = (control.rect(rig.app.regions(), REFERENCE_SIZE)).expect("the control");
    (k.center_x(), k.center_y())
}

fn surfaces() -> Vec<Surface> {
    vec![
        Surface {
            name: "dot drag",
            rig: bell_rig,
            at: |rig| {
                let (x, y) = rig.centre(&rig.only());
                (x as f32 + 0.5, y as f32 + 0.5)
            },
            moves: up_20(),
        },
        Surface {
            name: "creation drag from the summed curve",
            rig: Rig::product,
            at: |rig| rig.spot(1000.0, 0.0),
            moves: [(0.0, -30.0), (0.0, -60.0)],
        },
        Surface {
            name: "box gain value",
            rig: bell_rig,
            at: |rig| {
                let (x, y) = rig.centre(&rig.only());
                rig.move_to(x as f32 + 0.5, y as f32 + 0.5);
                box_cell(rig, Target::Value(Field::Gain))
            },
            moves: up_20(),
        },
        Surface {
            name: "band gain knob",
            rig: selected_bell_rig,
            at: |rig| knob_at(rig, KnobId::Gain),
            moves: up_20(),
        },
        Surface {
            name: "bar output gain",
            rig: Rig::product,
            at: |rig| bar_point(rig, Content::Readout(Readout::OutputGain)),
            moves: up_20(),
        },
        Surface {
            name: "bar Depth",
            rig: Rig::product,
            at: |rig| bar_point(rig, Content::Readout(Readout::GainScale)),
            moves: up_20(),
        },
        Surface {
            name: "drawer output knob",
            rig: drawer_rig,
            at: |rig| control_at(rig, Control::OutputKnob),
            moves: up_20(),
        },
        Surface {
            name: "drawer Depth",
            rig: drawer_rig,
            at: |rig| control_at(rig, Control::Depth),
            moves: [(-10.0, 0.0), (-20.0, 0.0)],
        },
    ]
}

/// `s` pressed and dragged, then the release: through `end` (the re-entry frame and whatever
/// precedes it). Checks the press's gesture ends once per parameter after its last `Set`, the
/// end frame writes nothing past the values the drag left, the calls are bracketed, one undo
/// state, and Undo gives back the values before the press.
fn released_in_one_frame(s: &Surface, end: impl Fn(&mut Rig, (f32, f32))) {
    let mut rig = (s.rig)();
    let at = (s.at)(&mut rig);
    rig.mock.clear_calls();
    let (before, depth) = (rig.app.state().snapshot.clone(), undo_depth(&rig));
    rig.move_to(at.0, at.1);
    rig.press();
    for (dx, dy) in s.moves {
        rig.move_to(at.0 + dx, at.1 + dy);
    }
    let dragged = rig.app.state().snapshot.clone();
    assert_ne!(dragged, before, "{}: the drag changed a value", s.name);
    end(&mut rig, at);
    let calls = rig.mock.calls();
    each_begun_ends_once(&calls, s.name);
    assert_eq!(
        rig.app.state().snapshot,
        dragged,
        "{}: no Set after the release",
        s.name
    );
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), depth + 1, "{}: one undo state", s.name);
    // Nothing more: a move back over the press point writes nothing.
    rig.move_to(at.0, at.1);
    assert_eq!(rig.mock.calls(), calls, "{}: nothing after", s.name);
    rig.app.update(Message::Undo);
    let back = &rig.app.state().snapshot;
    if s.name.starts_with("creation") {
        assert!(
            rig.app.state().used_bands().is_empty(),
            "{}: undone",
            s.name
        );
    } else {
        assert_eq!(*back, before, "{}: Undo gives the values back", s.name);
    }
}

/// Every surface: pressed, dragged, the pointer gone, the re-entry 200 px away in one frame
/// (as the patched shell runs it).
#[test]
fn every_surface_ends_its_drag_at_a_release_let_go_outside() {
    for s in surfaces() {
        released_in_one_frame(&s, |rig, at| {
            leave(rig);
            let back = far(at);
            send_batch(rig, &reveal(back), Shell::Fixed);
        });
    }
}

/// The no-leave reveal on the dot drag and the knob: the release and a far move in one frame (a
/// release taken by another client while the pointer stays inside, revealed by the next move).
#[test]
fn a_release_revealed_by_a_far_move_ends_the_drag_where_it_was() {
    for s in surfaces()
        .into_iter()
        .filter(|s| s.name == "dot drag" || s.name == "band gain knob")
    {
        released_in_one_frame(&s, |rig, at| {
            let events = [released(mouse::Button::Left), moved(far(at))];
            send_batch(rig, &events, Shell::Fixed);
        });
    }
}

// ---- 🎧 ----

/// 🎧 pressed on the box solos; the pointer leaving the window does not end it; the release
/// let go outside (seen with no cursor) does: `Set(solo, false)`, `End(solo)`, no undo state.
#[test]
fn the_solo_ends_at_its_release_let_go_outside() {
    let (mut rig, _, at) = rig_with_bell_by(Rig::product_with, 0.0);
    rig.move_to(at.0, at.1);
    let headphones = box_cell(&rig, Target::Solo);
    rig.move_to(headphones.0, headphones.1);
    rig.mock.clear_calls();
    let solo = band_param(&rig, BandParam::Solo);
    rig.press();
    let soloed = [Call::Begin(solo), Call::Set(solo, ParamValue::Bool(true))];
    assert_eq!(rig.mock.calls(), soloed, "the press solos");
    leave(&mut rig);
    assert_eq!(rig.mock.calls(), soloed, "the leave: no call");
    let events = [released(mouse::Button::Left)];
    send_batch(&mut rig, &events, Shell::Fixed);
    let calls = rig.mock.calls();
    let ended = [Call::Set(solo, ParamValue::Bool(false)), Call::End(solo)];
    assert_eq!(calls[soloed.len()..], ended, "the release ends it");
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 0, "no undo state");
}

// ---- A locked knob ----

/// A lone Low Cut at 12 dB/oct, its Q knob turned 20 px (Q begun); the host sets 6 dB/oct (Q
/// locked); the left release reaches the locked knob: `End(Q)` at that release, bracketed, one
/// undo state, and nothing more at the next press on the knob.
#[test]
fn a_knob_locked_mid_turn_ends_its_turn_at_the_release() {
    let mut rig = rig_selected_by(Rig::product_with, &[low_cut(Slope::DbPerOct(12.0))]);
    let q = band_param(&rig, BandParam::Q);
    let slope = band_param(&rig, BandParam::Slope);
    let (x, y) = knob_at(&rig, KnobId::Q);
    rig.mock.clear_calls();
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 10.0);
    rig.move_to(x, y - 20.0);
    assert!(rig.mock.calls().contains(&Call::Begin(q)), "Q begun");
    let six = ParamValue::Slope(Slope::DbPerOct(6.0));
    assert!(rig.mock.host_set(slope, six));
    rig.app.update(Message::HostChanged);
    // A frame, so the panel's knobs are built with the new lock.
    rig.send_event(Event::Window(
        window::Event::RedrawRequested(Instant::now()),
    ));
    let model = Model::of(rig.app.state()).expect("a panel");
    assert!(model.locked(KnobId::Q), "a 6 dB/oct Low Cut's Q is locked");
    let held = rig.mock.calls();
    assert!(!held.contains(&Call::End(q)), "still held");
    rig.release();
    let calls = rig.mock.calls();
    assert_eq!(calls[held.len()..], [Call::End(q)], "End(Q) at the release");
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1, "one undo state");
    rig.press();
    rig.release();
    assert_eq!(rig.mock.calls(), calls, "nothing more at the next press");
}

// ---- Menus ----

fn right(pressed: bool) -> mouse::Event {
    let b = mouse::Button::Right;
    match pressed {
        true => mouse::Event::ButtonPressed(b),
        false => mouse::Event::ButtonReleased(b),
    }
}

/// A bar output-gain drag released outside, then a right press on a band's dot: its menu opens.
#[test]
fn after_a_drag_released_outside_a_right_press_opens_the_menu() {
    let mut rig = bell1_rig_by(Rig::product_with);
    let (id, on_dot) = dot(&rig, 0);
    let at = bar_point(&rig, Content::Readout(Readout::OutputGain));
    rig.move_to(at.0, at.1);
    rig.press();
    rig.move_to(at.0, at.1 - 10.0);
    leave(&mut rig);
    send_batch(&mut rig, &reveal(on_dot), Shell::Fixed);
    rig.send(right(true));
    assert_eq!(open(&rig), Some(MenuTarget::Band(id)), "its menu");
}

fn is_choose(m: &Message) -> bool {
    matches!(m, Message::ContextMenu(context::Event::Choose(..)))
}

/// Condition 6: a right press on band A's dot opens its menu; the right release let go outside;
/// a right press on band B's dot opens B's menu, and no row is chosen.
#[test]
fn a_right_release_let_go_outside_chooses_nothing_and_the_next_menu_opens() {
    let mut rig = rig_two_bands_by(Rig::product_with);
    let ((a, on_a), (b, on_b)) = (dot(&rig, 0), dot(&rig, 1));
    rig.move_to(on_a.0, on_a.1);
    let mut seen = rig.send_seen(right(true));
    assert_eq!(open(&rig), Some(MenuTarget::Band(a)), "A's menu");
    leave(&mut rig);
    let events = [
        Event::Mouse(right(false)),
        Event::Mouse(mouse::Event::CursorEntered),
        moved(on_b),
    ];
    seen.extend(send_batch(&mut rig, &events, Shell::Fixed));
    seen.extend(rig.send_seen(right(true)));
    assert_eq!(open(&rig), Some(MenuTarget::Band(b)), "B's menu");
    assert!(!seen.iter().any(is_choose), "no Choose: {seen:?}");
}

// ---- A typed field ----

/// A dot drag on the selected band, released outside; a double-click on the gain knob's value
/// text opens its field, a click away closes it: no `Set` on the dragged band after the release,
/// one undo state for the drag.
#[test]
fn a_typed_field_after_a_drag_released_outside_writes_nothing() {
    let mut rig = selected_bell_rig();
    let band: BandId = rig.app.state().used_bands()[0];
    let (x, y) = rig.centre(&rig.only());
    let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
    rig.mock.clear_calls();
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 10.0);
    rig.move_to(x, y - 20.0);
    leave(&mut rig);
    send_batch(&mut rig, &reveal(far((x, y))), Shell::Fixed);
    let released = rig.mock.calls();
    each_begun_ends_once(&released, "dot drag");
    open_knob(&mut rig, KnobId::Gain);
    // A click away: on the display's empty top-left corner.
    let away = rig.spot(30.0, 20.0);
    click(&mut rig, away);
    assert!(rig.app.entry().is_none(), "the field closed");
    let after = &rig.mock.calls()[released.len()..];
    let on_band = |c: &&Call| matches!(c, Call::Set(ParamId::Band(b, _), _) if *b == band);
    assert_eq!(
        after.iter().filter(on_band).count(),
        0,
        "no Set on the dragged band: {after:?}"
    );
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1, "one undo state for the drag");
}

// ---- The helper ----

/// The rig's runs are the fork's: split wherever the cursor changes, in order.
#[test]
fn runs_split_where_the_cursor_changes() {
    let (u, a) = (
        mouse::Cursor::Unavailable,
        mouse::Cursor::Available(Point::new(1.0, 2.0)),
    );
    assert_eq!(runs(&[]), []);
    assert_eq!(runs(&[u, u, a]), [(0..2, u), (2..3, a)]);
    assert_eq!(runs(&[a, u, a]), [(0..1, a), (1..2, u), (2..3, a)]);
}
