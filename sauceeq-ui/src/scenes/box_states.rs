//! Scene `box-states` ("The scene `box-states`"):
//! a board of the product's hover box in its states, drawn by the box layer's own drawing
//! ([`draw::draw_placed`]). Each board's [`Live`] and model come from a **real pointer sequence**
//! routed through the box's own [`Pointer`] at the place the box is laid in the product window
//! ([`param_display::target_at`], the layer's hit test), the app's answer to what the box
//! publishes applied to the model as the app applies it (⏻'s click toggles the band's bypass, 🎧's
//! press solos it, ⌄'s press and the slope well's click open their menus). No field is set for
//! the scene. In order, left to right, top to bottom:
//!
//! 1. band 3's Bell box (1 kHz, +6 dB) at rest (no sequence: the pointer on its dot);
//! 2. the gain value pointed at (a value has no well: drawn as at rest);
//! 3. bypass pointed at; 4. delete pressed (the press held); 5. solo held (the press held);
//! 6. bypassed (⏻ clicked, the pointer then on the box's empty point);
//! 7. bypassed and pointed at (⏻ clicked, the pointer left on it);
//! 8. the band-menu button engaged (⌄ pressed and released: the band menu open);
//! 9. – 11. a 1 kHz Low Cut at 12 dB/oct (w 127): the slope well pointed at, pressed, engaged
//!    (clicked: its slope menu open, drawn in its steady state — the well engaged, as it is from
//!    the menu's first drawn frame to its fade-out's end; the menu's timing
//!    left this board's pixels as they were);
//! 12. a `1000.0 Hz` + `21.7 dB/oct` Low Cut (w 137) at rest;
//! 13. band 3's Bell box at α 0.5 (a frame of the fade; the box takes no pointer then).
//!
//! The menus themselves are not drawn: a board is the box only. The scene renders dark; its light
//! twin is a render-pass output (`render-scenes --mode light --out-dir …`) until the harness gives
//! a scene its own mode.

use iced::mouse::{self, Button};
use iced::widget::canvas::{self, Canvas, Frame, Geometry};
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme, Vector};
use sauceeq_dsp::band::{BandId, BandParams, Shape, Slope};

use super::{Demo, Scene, SceneState};
use crate::backend::DisplayRange;
use crate::graph::layout::FreqView;
use crate::param_display::draw::{self, Live};
use crate::param_display::input::{Context, Pointer, Target};
use crate::param_display::{self, BoxOpen, Event, Field, Model, PlacedBox};
use crate::regions::Regions;
use crate::theme;

/// Scene id (directory under `sauceeq-ui/scenes/`).
pub const ID: &str = "box-states";

/// The product window each box is laid in (the product's default window and layout).
const WINDOW: Size = super::PRODUCT_SIZE;
/// The board's margin, and the pitch of its cells: the widest box (137) and the box's height (54)
/// with a gap (the scene's own layout, not the product's).
const MARGIN: f32 = 16.0;
const PITCH: (f32, f32) = (156.0, 74.0);
/// Boards per row.
const COLUMNS: usize = 4;
/// The number of boards.
pub const BOARDS: usize = 13;
/// The scene's window: four columns of the widest box, four rows.
pub const SIZE: Size = Size::new(
    2.0 * MARGIN + 3.0 * PITCH.0 + 137.0,
    2.0 * MARGIN + 3.0 * PITCH.1 + 54.0,
);

/// The scene definition (no cursor: the boards carry their own pointer states).
#[must_use]
pub fn box_states() -> Scene {
    Scene {
        id: ID,
        size: SIZE,
        scale: 1.0,
        state: SceneState::default(),
        demo: Some(Demo::BoxStates),
        regions: &Regions::PRODUCT,
    }
}

/// One step of a board's pointer sequence.
#[derive(Debug, Clone, Copy)]
enum Step {
    /// A move to the middle of the target's press area.
    To(Target),
    /// A move to the box's point on no target ([`PlacedBox::empty`]).
    ToEmpty,
    /// A left press where the pointer is.
    Press,
    /// Its release.
    Release,
}

/// A board: the box's model and its wells' live states.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Board {
    /// The model as the app holds it after the sequence.
    pub model: Model,
    /// The wells' states the layer draws after it.
    pub live: Live,
}

/// Band 3's box with `params` at full strength in the product's layout.
fn model(params: BandParams) -> Model {
    Model {
        band: BandId::new(2).expect("band 3"),
        params,
        solo: false,
        alpha: 1.0,
        piano: false,
        range: DisplayRange::Db12,
        view: FreqView::full(),
        regions: &Regions::PRODUCT,
    }
}

/// A Bell at 1 kHz, +6 dB.
fn bell() -> BandParams {
    BandParams {
        freq_hz: 1000.0,
        gain_db: 6.0,
        ..BandParams::default_for(Shape::Bell)
    }
}

/// A Low Cut at 1 kHz with `slope` dB/oct.
fn cut(slope: f32) -> BandParams {
    BandParams {
        freq_hz: 1000.0,
        slope: Slope::DbPerOct(slope),
        ..BandParams::default_for(Shape::LowCut)
    }
}

/// The middle of `target`'s press area on `placed`.
fn middle(placed: &PlacedBox, target: Target) -> Point {
    let area = placed.targets.iter().find(|a| a.target == target);
    let area = area.expect("the box has the target");
    Point::new((area.x.0 + area.x.1) / 2.0, (area.y.0 + area.y.1) / 2.0)
}

/// Routes `steps` through a fresh [`Pointer`] on `start`'s box as the layer routes them (its hit
/// test, its context), applies what the box publishes to the model as the app does, and reads the
/// wells' live states the layer would draw after the last step.
fn replay(start: Model, steps: &[Step]) -> Board {
    let placed = param_display::geometry(&start, WINDOW);
    let mut model = start;
    let mut pointer = Pointer::default();
    let mut open = None;
    let mut at = None;
    for (i, step) in steps.iter().enumerate() {
        let event = match *step {
            Step::To(target) => {
                let p = middle(&placed, target);
                at = Some(p);
                mouse::Event::CursorMoved { position: p }
            }
            Step::ToEmpty => {
                at = Some(placed.empty);
                mouse::Event::CursorMoved {
                    position: placed.empty,
                }
            }
            Step::Press => mouse::Event::ButtonPressed(Button::Left),
            Step::Release => mouse::Event::ButtonReleased(Button::Left),
        };
        let p = at.unwrap_or(Point::ORIGIN);
        let on = at.and_then(|p| param_display::target_at(Some(&model), WINDOW, p));
        let ctx = Context {
            y: p.y,
            t_ms: i as f64 * 100.0,
            fine: false,
            menu_at: placed.menu_anchor().unwrap_or(p),
            slope_at: placed.slope_anchor().unwrap_or(p),
            size: WINDOW,
        };
        match pointer.route(&event, on, ctx).1 {
            Some(Event::Bypass(_)) => model.params.enabled = !model.params.enabled,
            Some(Event::SoloPress(_)) => model.solo = true,
            Some(Event::SoloRelease) => model.solo = false,
            Some(Event::Menu { .. }) => open = Some(BoxOpen::BandMenu),
            Some(Event::SlopeMenu { .. }) => open = Some(BoxOpen::SlopeMenu),
            _ => {}
        }
    }
    let on = at.and_then(|p| param_display::target_at(Some(&model), WINDOW, p));
    let live = Live {
        pointed: pointer.pointed(on.map(|(_, t)| t)),
        pressed: pointer.pressed(),
        open,
    };
    Board { model, live }
}

/// The scene's boards, in the module's order.
#[must_use]
pub fn boards() -> [Board; BOARDS] {
    use Step::{Press, Release, To, ToEmpty};
    let (bell, low_cut, wide) = (model(bell()), model(cut(12.0)), model(cut(21.7)));
    let click = |t| [To(t), Press, Release];
    let [p, r] = [Target::Power, Target::UpDown];
    [
        replay(bell, &[]),
        replay(bell, &[To(Target::Value(Field::Gain))]),
        replay(bell, &[To(p)]),
        replay(bell, &[To(Target::Delete), Press]),
        replay(bell, &[To(Target::Solo), Press]),
        replay(bell, &[To(p), Press, Release, ToEmpty]),
        replay(bell, &click(p)),
        replay(bell, &click(Target::Menu)),
        replay(low_cut, &[To(r)]),
        replay(low_cut, &[To(r), Press]),
        replay(low_cut, &click(r)),
        replay(wide, &[]),
        Board {
            model: Model { alpha: 0.5, ..bell },
            live: Live::default(),
        },
    ]
}

/// The top-left corner of board `i`'s cell.
#[must_use]
pub fn cell(i: usize) -> Point {
    let (col, row) = ((i % COLUMNS) as f32, (i / COLUMNS) as f32);
    Point::new(MARGIN + col * PITCH.0, MARGIN + row * PITCH.1)
}

/// The board's canvas program.
#[derive(Debug, Clone)]
struct BoxBoards([Board; BOARDS]);

impl canvas::Program<()> for BoxBoards {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill_rectangle(
            Point::ORIGIN,
            bounds.size(),
            theme::palette().display_bg_top,
        );
        for (i, board) in self.0.iter().enumerate() {
            let placed = param_display::geometry(&board.model, WINDOW);
            let (to, from) = (cell(i), placed.rect());
            // Whole px: the box keeps the sub-pixel phase it has in the product window.
            let shift = Vector::new((to.x - from.x).round(), (to.y - from.y).round());
            frame.with_save(|f| {
                f.translate(shift);
                draw::draw_placed(f, &placed, &board.model, board.live);
            });
        }
        vec![frame.into_geometry()]
    }
}

/// The scene's element: the boards on the plot's ground.
#[must_use]
pub fn widgets_demo() -> Element<'static, ()> {
    Canvas::new(BoxBoards(boards()))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registered_with_demo() {
        let s = super::super::by_id(ID).expect("registered");
        assert_eq!(s, box_states());
        assert_eq!(s.demo, Some(Demo::BoxStates));
    }

    /// Each board's state as its sequence reaches it (the boards' rows).
    #[test]
    fn the_sequences_reach_the_states() {
        let b = boards();
        let live = |pointed, pressed, open| Live {
            pointed,
            pressed,
            open,
        };
        let (p, r) = (Some(Target::Power), Some(Target::UpDown));
        let want = [
            live(None, None, None),
            live(Some(Target::Value(Field::Gain)), None, None),
            live(p, None, None),
            live(None, Some(Target::Delete), None),
            live(None, Some(Target::Solo), None),
            live(Some(Target::Empty), None, None),
            live(p, None, None),
            live(Some(Target::Menu), None, Some(BoxOpen::BandMenu)),
            live(r, None, None),
            live(None, r, None),
            live(r, None, Some(BoxOpen::SlopeMenu)),
            live(None, None, None),
            live(None, None, None),
        ];
        for (i, (board, want)) in b.iter().zip(want).enumerate() {
            assert_eq!(board.live, want, "board {}", i + 1);
        }
        let enabled: Vec<bool> = b.iter().map(|b| b.model.params.enabled).collect();
        let bypassed = [5, 6];
        for (i, on) in enabled.iter().enumerate() {
            assert_eq!(*on, !bypassed.contains(&i), "board {} bypass", i + 1);
        }
        let soloed: Vec<usize> = (0..BOARDS).filter(|&i| b[i].model.solo).collect();
        assert_eq!(soloed, [4], "solo held on board 5 only");
        assert_eq!(b[12].model.alpha, 0.5);
    }

    /// The boards' widths (a 1 kHz cut at 12 dB/oct 127, `21.7 dB/oct` 137) and each box
    /// inside its cell and the window.
    #[test]
    fn the_boards_fit() {
        let b = boards();
        let w = |i: usize| param_display::geometry(&b[i].model, WINDOW).rect().width;
        assert_eq!((w(8), w(11)), (127.0, 137.0));
        for (i, board) in b.iter().enumerate() {
            let r = param_display::geometry(&board.model, WINDOW).rect();
            let c = cell(i);
            assert_eq!(r.height, 54.0, "board {}", i + 1);
            assert!(r.width <= 137.0, "board {}", i + 1);
            assert!(c.x + r.width <= SIZE.width && c.y + r.height <= SIZE.height);
        }
    }
}
