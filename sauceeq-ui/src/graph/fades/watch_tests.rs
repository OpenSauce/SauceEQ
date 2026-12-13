//! The watcher's zone rule by pointer event sequences on the product layout (its top bar 0 …
//! `rows` px is away) in the reference window size.

use iced::{Point, Size, mouse};

use super::{Pointer, zone_at};
use crate::bar::layout::Capture;
use crate::graph::fades::Zone;
use crate::regions::Regions;

const SIZE: Size = Size::new(1187.0, 712.0);

/// The product's top bar height.
fn rows() -> f32 {
    match Regions::PRODUCT.bar.capture {
        Capture::TopStrip { rows } => rows,
        Capture::BottomStrip { .. } => panic!("the product's bar is on top"),
    }
}

fn moved(x: f32, y: f32) -> mouse::Event {
    mouse::Event::CursorMoved {
        position: Point::new(x, y),
    }
}

const PRESS: mouse::Event = mouse::Event::ButtonPressed(mouse::Button::Left);
const RELEASE: mouse::Event = mouse::Event::ButtonReleased(mouse::Button::Left);

/// Each event in turn, what it publishes with a band selected (every change).
fn run(p: &mut Pointer, events: &[mouse::Event]) -> Vec<Option<Zone>> {
    let r = &Regions::PRODUCT;
    let mut publish = |e| {
        let seen = p.observe(e, None, r, SIZE);
        seen.changed.then(|| {
            p.published(seen.zone);
            seen.zone
        })
    };
    events.iter().map(&mut publish).collect()
}

#[test]
fn the_top_bar_and_outside_are_away() {
    let r = &Regions::PRODUCT;
    let top = rows();
    assert!(top > 1.0, "a top bar");
    let x = SIZE.width / 2.0;
    assert_eq!(zone_at(r, SIZE, Some(Point::new(x, top))), Zone::On);
    assert_eq!(zone_at(r, SIZE, Some(Point::new(x, top - 1.0))), Zone::Away);
    assert_eq!(
        zone_at(r, SIZE, Some(Point::new(x, SIZE.height))),
        Zone::Away
    );
    assert_eq!(zone_at(r, SIZE, None), Zone::Away);
    let mut p = Pointer::default();
    let got = run(
        &mut p,
        &[moved(600.0, 300.0), moved(600.0, 5.0), moved(600.0, 300.0)],
    );
    assert_eq!(got, [None, Some(Zone::Away), Some(Zone::On)]);
    assert_eq!(run(&mut p, &[mouse::Event::CursorLeft]), [Some(Zone::Away)]);
}

/// A left press made on the display holds "on" through the top bar and outside the window; the
/// release takes the zone of the pointer's place then.
#[test]
fn a_held_press_off_the_top_bar_stays_on_until_its_release() {
    let mut p = Pointer::default();
    let got = run(
        &mut p,
        &[
            moved(600.0, 500.0),
            PRESS,
            moved(600.0, 5.0),
            moved(600.0, 760.0),
            mouse::Event::CursorLeft,
            RELEASE,
        ],
    );
    assert_eq!(got, [None, None, None, None, None, Some(Zone::Away)]);
    // Back inside before the release: nothing to publish.
    let mut p = Pointer::default();
    let got = run(
        &mut p,
        &[
            moved(600.0, 500.0),
            PRESS,
            mouse::Event::CursorLeft,
            moved(600.0, 400.0),
            RELEASE,
        ],
    );
    assert_eq!(got, [None; 5]);
}

/// A press made on the top bar is the bar's: held there it stays away.
#[test]
fn a_press_on_the_top_bar_holds_nothing() {
    let mut p = Pointer::default();
    let got = run(
        &mut p,
        &[moved(600.0, 5.0), PRESS, moved(600.0, 6.0), RELEASE],
    );
    assert_eq!(got, [Some(Zone::Away), None, None, None]);
}
