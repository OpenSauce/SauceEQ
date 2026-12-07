//! The machine's dynamic pieces ([`super::dynamics`]) on the product layout at display 12
//! (18.5 px per dB), event by event: what ends a handle drag, Shift, a tab over the handle, the
//! meter readout's press, the pointed piece and its cursor, a pinned tab's drag, the wheel.
// Tests may index and panic: a panic is a failed test.
#![allow(clippy::indexing_slicing, clippy::panic)]

use sauceeq_dsp::band::{BandId, BandParams, Shape};

use super::dynamics::{Cursor, Grab, Pointer, grab_at};
use super::{Action, Button, InputEvent, Interaction, Mode, Modifiers, apply, handle};
use crate::backend::{BandParam, BandSlot, DisplayRange, EqSnapshot, MockBackend, ParamId};
use crate::graph::dynamics as places;
use crate::graph::geometry::Point;
use crate::graph::layout::{FreqView, Layout};
use crate::model::EqState;
use crate::regions::Regions;
use crate::scenes::REFERENCE_SIZE;

const B1: BandId = match BandId::new(0) {
    Some(b) => b,
    None => panic!(),
};
const RANGE: ParamId = ParamId::Band(B1, BandParam::Range);
const SHIFT: Modifiers = Modifiers {
    shift: true,
    ctrl: false,
    alt: false,
};

fn bell(freq_hz: f64, gain_db: f64) -> BandParams {
    BandParams {
        freq_hz,
        gain_db,
        ..BandParams::default_for(Shape::Bell)
    }
}

/// The machine, the state it reads (band 1 shown) and a mock host.
struct M {
    m: Interaction,
    eq: EqState,
    mock: MockBackend,
    layout: Layout,
}

impl M {
    /// Band 1 = `band`, dynamic with `range_db`, after `more` changed the snapshot.
    fn new(band: BandParams, range_db: f64, more: impl FnOnce(&mut EqSnapshot)) -> Self {
        let mut s = EqSnapshot {
            display_range: DisplayRange::Db12,
            ..EqSnapshot::default()
        };
        s.bands[0] = BandSlot {
            used: true,
            params: band,
            solo: false,
        };
        s.dynamics[0].on = true;
        s.dynamics[0].range_db = range_db;
        more(&mut s);
        let mut eq = EqState::new(s.clone());
        eq.select_only(B1);
        let layout = Layout::new(
            REFERENCE_SIZE,
            &Regions::PRODUCT,
            DisplayRange::Db12,
            FreqView::full(),
        );
        let (m, mock) = (Interaction::default(), MockBackend::new(s));
        M {
            m,
            eq,
            mock,
            layout,
        }
    }

    fn send(&mut self, event: InputEvent) -> Vec<Action> {
        let actions = handle(&mut self.m, &self.eq, &self.layout, event);
        apply(&actions, &mut self.eq, &self.mock);
        actions
    }

    fn press(&mut self, pos: Point, mods: Modifiers) -> Vec<Action> {
        let (button, clicks, t_ms) = (Button::Left, 1, 0);
        self.send(InputEvent::Press {
            button,
            pos,
            mods,
            clicks,
            t_ms,
        })
    }

    fn to(&mut self, pos: Point, mods: Modifiers) -> Vec<Action> {
        self.send(InputEvent::Move { pos, mods, t_ms: 0 })
    }

    fn release(&mut self, pos: Point) -> Vec<Action> {
        let (button, mods) = (Button::Left, Modifiers::default());
        self.send(InputEvent::Release { button, pos, mods })
    }

    /// The handle's pill centre as a pointer point.
    fn on_handle(&self) -> Point {
        let bands = crate::graph::display_of(&self.eq).bands;
        let block = places::block(&self.layout, &bands);
        let h = places::handle(&self.layout, &bands, block).expect("a handle");
        Point::new(f64::from(h.at.x) - 0.5, f64::from(h.at.y) - 0.5)
    }

    fn range(&self) -> f64 {
        self.eq.snapshot.dynamics[0].range_db
    }
}

fn down(p: Point, dy: f64) -> Point {
    Point::new(p.x, p.y + dy)
}

/// A press while the drag is held (its release lost) ends the drag's gesture first; a leave
/// ends it; with the button held outside the window the drag goes on until the release.
#[test]
fn a_lost_release_a_leave_or_the_window_edge_and_the_handle_drag() {
    let mut t = M::new(bell(1000.0, 3.0), -6.0, |_| {});
    let at = t.on_handle();
    t.press(at, Modifiers::default());
    let began = t.to(down(at, 20.0), Modifiers::default());
    assert_eq!(began[0], Action::BeginGesture(vec![RANGE]));
    let again = t.press(at, Modifiers::default());
    assert_eq!(again[0], Action::EndGesture(vec![RANGE]), "{again:?}");
    t.mock.assert_bracketed();

    let mut t = M::new(bell(1000.0, 3.0), -6.0, |_| {});
    t.press(at, Modifiers::default());
    t.to(down(at, 20.0), Modifiers::default());
    let left = t.send(InputEvent::Leave);
    assert!(left.contains(&Action::EndGesture(vec![RANGE])), "{left:?}");
    assert_eq!(t.m.mode, Mode::Idle);

    let mut t = M::new(bell(1000.0, 3.0), -6.0, |_| {});
    t.press(at, Modifiers::default());
    t.to(down(at, 20.0), Modifiers::default());
    assert_eq!(t.send(InputEvent::LeaveHeld), Vec::new(), "goes on");
    let outside = t.to(Point::new(at.x, 2000.0), Modifiers::default());
    assert_eq!(outside[0], Action::ContinueGesture(vec![RANGE]));
    assert_eq!(t.range(), -30.0, "clamped");
    let up = t.release(Point::new(at.x, 2000.0));
    assert!(up.contains(&Action::EndGesture(vec![RANGE])), "{up:?}");
    t.mock.assert_bracketed();
}

/// Shift drags the range at the gain knob's fine factor (a tenth): 111 px down (six display dB)
/// → −0.6 dB; Shift let go, the next 111 px go on from there at the full rate (no jump).
#[test]
fn shift_drags_the_range_at_a_tenth_without_a_jump() {
    let mut t = M::new(bell(1000.0, 3.0), -6.0, |_| {});
    let at = t.on_handle();
    t.press(at, SHIFT);
    t.to(down(at, 111.0), SHIFT);
    assert!((t.range() + 6.6).abs() < 1e-9, "{}", t.range());
    t.to(down(at, 222.0), Modifiers::default());
    assert!((t.range() + 12.6).abs() < 1e-9, "{}", t.range());
}

/// A tab wins over the handle: band 1's handle pinned at the plot's top + 7 (range +20) on its
/// column, where a Free low corner at the band's frequency puts its tab.
#[test]
fn a_tab_wins_over_the_handle() {
    let corner = |free: bool| {
        M::new(bell(1000.0, 3.0), 20.0, |s| {
            let d = &mut s.dynamics[0];
            (d.free, d.low_hz) = (free, 1000.0);
        })
    };
    let t = corner(false);
    let at = t.on_handle();
    assert_eq!(at.y + 0.5, t.layout.plot_top() + 7.0, "pinned at the top");
    let got = grab_at(&t.eq, &t.layout, at);
    assert_eq!(got, Some(Grab::Range(B1)));
    let t = corner(true);
    let got = grab_at(&t.eq, &t.layout, at);
    assert_eq!(
        got,
        Some(Grab::Corner {
            band: B1,
            low: true
        })
    );
}

/// The meter readout keeps its press where the handle's grab meets it: band 1 at 10 Hz with its
/// handle on the readout's row resets the meter and starts no handle press.
#[test]
fn the_meter_readout_keeps_its_press_over_the_handle() {
    let probe = M::new(bell(10.0, 0.0), 0.0, |_| {});
    let r = probe.layout.meter_readout();
    let row = f64::from(r.y + r.height / 2.0);
    let range = probe.layout.db_of_y(row);
    let mut t = M::new(bell(10.0, 0.0), range, |_| {});
    let h = t.on_handle();
    let x =
        h.x.clamp(f64::from(r.x) + 1.0, f64::from(r.x + r.width) - 1.0);
    let at = Point::new(
        x,
        h.y.clamp(f64::from(r.y) + 1.0, f64::from(r.y + r.height) - 1.0),
    );
    assert_eq!(
        grab_at(&t.eq, &t.layout, at),
        Some(Grab::Range(B1)),
        "the grab meets it"
    );
    let actions = t.press(at, Modifiers::default());
    assert!(actions.contains(&Action::ResetMeter), "{actions:?}");
    assert!(!matches!(t.m.mode, Mode::Dynamics(_)));
}

/// The piece pointed at with no button held, and held: the handle asks for the vertical resize
/// cursor, a tab for the horizontal one; off them, or after a leave, none.
#[test]
fn the_pointed_piece_and_its_cursor() {
    let mut t = M::new(bell(1000.0, 3.0), -6.0, |s| {
        let d = &mut s.dynamics[0];
        (d.free, d.low_hz, d.high_hz) = (true, 300.0, 3000.0);
    });
    let at = t.on_handle();
    t.to(at, Modifiers::default());
    let pointed = Pointer {
        grab: Grab::Range(B1),
        held: false,
    };
    assert_eq!(t.m.dyn_pointer(), Some(pointed));
    assert_eq!(Grab::Range(B1).cursor(), Cursor::ResizeVertical);
    t.press(at, Modifiers::default());
    let held = t.m.dyn_pointer().expect("held");
    assert_eq!((held.grab, held.held), (Grab::Range(B1), true));
    t.release(at);
    t.to(down(at, 40.0), Modifiers::default());
    assert_eq!(t.m.dyn_pointer(), None, "off the handle");
    let x = t.layout.x_of_freq(3000.0);
    t.to(
        Point::new(x, t.layout.plot_top() + 14.0),
        Modifiers::default(),
    );
    let tab = t.m.dyn_pointer().expect("on the high tab").grab;
    assert_eq!(
        tab,
        Grab::Corner {
            band: B1,
            low: false
        }
    );
    assert_eq!(tab.cursor(), Cursor::ResizeHorizontal);
    t.send(InputEvent::Leave);
    assert_eq!(t.m.dyn_pointer(), None, "left");
}

/// A tab pinned at the view's edge drags its corner in from beyond the edge: 10 px left from the
/// high corner 10 kHz in a view zoomed on 1 kHz moves 10 kHz by 10 px of the pointer's map, so the
/// corner is still beyond the edge; the low corner stays.
#[test]
fn a_pinned_tab_drags_its_corner_from_beyond_the_edge() {
    let mut t = M::new(bell(1000.0, 3.0), -6.0, |s| s.dynamics[0].free = true);
    let view = t.layout.zoom_by_drag(t.layout.x_of_freq(1000.0), -150.0);
    t.eq.view = view;
    t.layout = t.layout.with_view(view);
    assert!(view.hi_hz() < 10_000.0 && view.lo_hz() > 100.0, "{view:?}");
    let at = Point::new(t.layout.plot_right() - 7.5, t.layout.plot_top() + 14.0);
    t.press(at, Modifiers::default());
    t.to(Point::new(at.x - 10.0, at.y), Modifiers::default());
    t.release(Point::new(at.x - 10.0, at.y));
    let d = t.eq.snapshot.dynamics[0];
    let want = 10_000.0 * 10f64.powf(-10.0 / t.layout.pointer_px_per_decade());
    assert!(
        (d.high_hz / want - 1.0).abs() < 1e-9,
        "{} vs {want}",
        d.high_hz
    );
    assert!(d.high_hz > view.hi_hz(), "still beyond the edge");
    assert_eq!(d.low_hz, 100.0);
}

/// The wheel during a handle drag does nothing.
#[test]
fn the_wheel_does_nothing_during_a_handle_drag() {
    let mut t = M::new(bell(1000.0, 3.0), -6.0, |_| {});
    let at = t.on_handle();
    t.press(at, Modifiers::default());
    t.to(down(at, 20.0), Modifiers::default());
    let (pos, notches, mods, t_ms) = (down(at, 20.0), 1.0, Modifiers::default(), 10);
    let wheel = InputEvent::Scroll {
        pos,
        notches,
        mods,
        t_ms,
    };
    assert_eq!(t.send(wheel), Vec::new());
}

/// The handle's grab wins over the frequency scale's rows where they overlap: band 1 at 10 Hz (left of the band controls' block),
/// −6 dB, range −30 pins its handle at the window's bottom − 18, its grab's lower rows on the
/// scale's rows; a press there takes the handle.
#[test]
fn the_handle_wins_over_the_scale_rows() {
    let mut t = M::new(bell(10.0, -6.0), -30.0, |_| {});
    let at = t.on_handle();
    let h = f64::from(REFERENCE_SIZE.height);
    assert_eq!(at.y + 0.5, h - 18.0, "pinned at the bottom");
    let low = down(at, 6.0);
    let under = super::hit::press_target(&t.eq, &t.layout, low, 1);
    assert_eq!(under, super::Target::FreqScale, "the scale's row");
    t.press(low, Modifiers::default());
    assert!(matches!(t.m.mode, Mode::Dynamics(_)), "{:?}", t.m.mode);
}

/// No creation preview (preview curve, ghost, creation mark) while the pointer rests on the
/// handle's or a tab's grab, where a press creates nothing; 40 px beside the handle the
/// background's preview shows.
#[test]
fn no_creation_preview_on_a_grab() {
    let mut t = M::new(bell(1000.0, 3.0), -6.0, |s| {
        let d = &mut s.dynamics[0];
        (d.free, d.low_hz, d.high_hz) = (true, 300.0, 3000.0);
    });
    let at = t.on_handle();
    let beside = Point::new(at.x + 40.0, at.y);
    t.to(beside, Modifiers::default());
    let preview = |t: &M| t.eq.hover.and_then(|h| h.preview);
    assert!(preview(&t).is_some(), "the background's preview beside it");
    t.to(at, Modifiers::default());
    assert_eq!(preview(&t), None, "on the handle");
    let tab = Point::new(t.layout.x_of_freq(300.0), t.layout.plot_top() + 14.0);
    t.to(tab, Modifiers::default());
    assert!(t.m.dyn_pointer().is_some(), "on the low tab");
    assert_eq!(preview(&t), None, "on a tab");
}

/// The grab's no-preview rule keeps the held-button rule: with a middle button held, the
/// pointer on the handle shows no readout, as anywhere else while a button is held.
#[test]
fn no_readout_on_a_grab_while_a_button_is_held() {
    let mut t = M::new(bell(1000.0, 3.0), -6.0, |_| {});
    let at = t.on_handle();
    t.to(at, Modifiers::default());
    let readout = |t: &M| t.eq.hover.and_then(|h| h.readout_x);
    assert!(readout(&t).is_some(), "the readout on the handle, idle");
    let (button, mods, clicks, t_ms) = (Button::Middle, Modifiers::default(), 1, 0);
    t.send(InputEvent::Press {
        button,
        pos: at,
        mods,
        clicks,
        t_ms,
    });
    assert_eq!(readout(&t), None, "a button held");
    t.to(Point::new(at.x + 1.0, at.y), Modifiers::default());
    assert_eq!(readout(&t), None, "moved, a button held");
}

/// The handle's grab wins over the range button where the handle is drawn over it: a node at
/// the button's column with range +6 puts the handle on the button; a press there starts the
/// handle's press, not the button's.
#[test]
fn the_handle_wins_over_the_range_button() {
    let probe = M::new(bell(1000.0, 0.0), 0.0, |_| {});
    let b = probe.layout.range_button();
    let (bx, by) = (
        f64::from(b.x + b.width / 2.0),
        f64::from(b.y + b.height / 2.0),
    );
    let hz = probe.layout.freq_of_x(bx);
    let gain = probe.layout.db_of_y(by) - 6.0;
    let mut t = M::new(bell(hz, gain), 6.0, |_| {});
    let at = t.on_handle();
    let on = |p: Point| b.contains(iced::Point::new(p.x as f32, p.y as f32));
    assert!(on(at), "the handle {at:?} on the button {b:?}");
    let under = super::hit::press_target(&t.eq, &t.layout, at, 1);
    assert_eq!(under, super::Target::Control, "the button's press");
    t.press(at, Modifiers::default());
    assert!(matches!(t.m.mode, Mode::Dynamics(_)), "{:?}", t.m.mode);
}
