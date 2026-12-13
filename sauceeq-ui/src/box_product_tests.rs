//! The box design slice's product tests (revision 3). Part a —
//! the box's reference copies and its locator: `Regions.hover_box` holds today's box in both
//! layouts, and `param_display::geometry` lays today's box (its rectangle, press areas, empty point
//! and items) on each. No render changes. Expected values are today's, measured where cited: BELL1
//! (Bell 1 kHz +6 dB) on the reference at 1187 × 712 is x 598 … 731, rows 88 … 145 (W 134 for
//! "1000.0 Hz" in Inter 11, H 58; the box's outline test
//! and `smoke_tests::bell1_rig`), the width rule 28 + w + 53, the
//! cells grown by 2 (`BUTTON_HIT_PAD`), the recessed ✕ cell 22 columns by 21 rows, the slope menu
//! 4 px right of the box.

use iced::{Point, Size};
use sauceeq_dsp::band::{BandId, BandParams, Shape};

use crate::backend::DisplayRange;
use crate::graph::layout::FreqView;
use crate::param_display::input::{self, Target};
use crate::param_display::layout::{self, Item};
use crate::param_display::placement::Side;
use crate::param_display::{self, Model, PlacedBox, draw, geometry};
use crate::regions::{BoxInterior, Regions};

pub(crate) const WINDOW: Size = Size::new(1187.0, 712.0);

/// Band 1's box with `params` at full strength on `regions` at the 12 dB range in the full view.
pub(crate) fn model(regions: &'static Regions, params: BandParams) -> Model {
    Model {
        band: BandId::new(0).expect("band 1"),
        params,
        solo: false,
        alpha: 1.0,
        piano: false,
        range: DisplayRange::Db12,
        view: FreqView::full(),
        regions,
    }
}

/// BELL1: Bell 1 kHz +6 dB Q 1.
pub(crate) fn bell1() -> BandParams {
    BandParams {
        gain_db: 6.0,
        ..BandParams::default_for(Shape::Bell)
    }
}

/// A lone 1 kHz Low Cut at 12 dB/oct (the slope row and ⇕).
pub(crate) fn low_cut() -> BandParams {
    BandParams {
        freq_hz: 1000.0,
        ..BandParams::default_for(Shape::LowCut)
    }
}

/// SET5's B3: Bell 800 Hz −4 dB (its box below its node, `paramdisplay-below`).
// Read by tests without pixel reads and by `render`-gated tests here; a build without `render` and the private tree has no reader.
#[cfg_attr(not(feature = "render"), allow(dead_code))]
pub(crate) fn below() -> BandParams {
    BandParams {
        freq_hz: 800.0,
        gain_db: -4.0,
        ..BandParams::default_for(Shape::Bell)
    }
}

/// The press area of `target` in `placed`.
pub(crate) fn area(placed: &PlacedBox, target: Target) -> input::PressArea {
    let found = placed.targets.iter().find(|a| a.target == target);
    *found.expect("the target's area")
}

/// Part b1 — the product's box: place, width, cells (`BoxInterior::Rows3`). Expected values are
/// the clause numbers of the slice's table,
/// written out; the four widths are the for the shipped type.
mod b1 {
    use sauceeq_dsp::band::Slope;

    use super::*;
    use crate::graph::layout::Layout;
    use crate::param_display::constants as k;
    use crate::param_display::placement;

    /// A box's rectangle as (x0, top, w, h).
    fn rect(p: &PlacedBox) -> (f32, f32, f32, f32) {
        let r = p.rect();
        (r.x, r.y, r.width, r.height)
    }

    /// The product's box for band 1 with `params` in a `size` window.
    pub(super) fn product(params: BandParams, size: Size) -> PlacedBox {
        geometry(&model(&Regions::PRODUCT, params), size)
    }

    /// A band of `shape` at `hz`, `db` and `slope` dB/oct.
    pub(super) fn band(shape: Shape, hz: f64, db: f64, slope: f32) -> BandParams {
        BandParams {
            freq_hz: hz,
            gain_db: db,
            slope: Slope::DbPerOct(slope),
            ..BandParams::default_for(shape)
        }
    }

    /// The `20000 Hz` + `12 dB/oct` → 126 (a 1 kHz cut at 12 dB/oct is 127: `1000.0 Hz` is
    /// 55.37 px wide, every five-digit frequency with a decimal point).
    pub(super) fn cut_126() -> BandParams {
        band(Shape::LowCut, 20000.0, 0.0, 12.0)
    }

    /// The widest case: 1000 Hz with `21.7 dB/oct` → 137.
    pub(super) fn wide_cut() -> BandParams {
        band(Shape::LowCut, 1000.0, 0.0, 21.7)
    }

    /// Columns or rows, half-open.
    type Span = (f32, f32);

    /// Each target's press area relative to the box's top-left: (target, x, y) half-open.
    fn areas(p: &PlacedBox) -> Vec<(Target, Span, Span)> {
        let (x0, top) = (p.placement.x0, p.placement.top);
        // To 1/1000 px: a text's advance box ends where the shaper puts it, whose sum with a
        // whole x0 rounds in the last bits.
        let rel = |(a, b): (f32, f32), o: f32| {
            let r = |v: f32| ((v - o) * 1000.0).round() / 1000.0;
            (r(a), r(b))
        };
        (p.targets.iter())
            .map(|a| (a.target, rel(a.x, x0), rel(a.y, top)))
            .collect()
    }

    /// The press area of the `n`th `target` relative to the box's top-left.
    fn rel_area(p: &PlacedBox, target: Target, n: usize) -> (Span, Span) {
        let mut found = (areas(p).into_iter())
            .filter(|a| a.0 == target)
            .map(|a| (a.1, a.2));
        found.nth(n).expect("the target")
    }

    /// R7 is the box, w × 54 by the box rule, inside the plot's rows 50 … H − 21. BELL1 at
    /// 1187 × 712: columns 602 … 727, rows 117 … 170, above its node (the worked example).
    #[test]
    fn box_region() {
        crate::theme::load_fonts();
        let p = product(bell1(), WINDOW);
        assert_eq!(p.interior, BoxInterior::Rows3);
        assert_eq!(rect(&p), (602.0, 117.0, 126.0, 54.0));
        assert_eq!(p.placement.side, Side::Above);
        assert!(p.placement.top >= 50.0 && p.placement.bottom() <= 712.0 - 21.0);
        assert_eq!(p.placement.pointer, None, "no pointer");
    }

    /// The box rule with h 54 on the product's plot (range 12): the 0 dB and −range rows of the
    /// clause's table at 712, 500, 420 and 384, its side thresholds on both sides of each (above
    /// fits from y_n 135.5; below fits under H − 261.5; preferred above on or above 0 dB), the
    /// neither-fits case (node 122.5 at H 384 → rows 50 … 103, above), the columns' clamp
    /// 10 … W − 61 and BELL1's worked example (602, rows 117 … 170).
    #[test]
    fn place_at_712_500_420_384() {
        use Side::{Above, Below};
        let range = DisplayRange::Db12;
        let limits = |h: f32| {
            let size = Size::new(1187.0, h);
            let layout = Layout::new(size, &Regions::PRODUCT, range, FreqView::full());
            draw::limits(&layout, range)
        };
        let place = |h: f32, x: f32, y: f32| placement::place(x, y, 126.0, 54.0, 8.0, limits(h));
        // (H, 0 dB row, −range row, [(y_n, side)]): above 0 dB above from 135.5 (and the
        // neither-fits case at 384); under it below while it fits (y_n < H − 261.5).
        type Row<'a> = (f32, f32, f32, &'a [(f32, Side)]);
        let table: [Row; 4] = [
            (
                712.0,
                301.0,
                523.0,
                &[
                    (135.0, Below),
                    (135.5, Above),
                    (301.0, Above),
                    (301.5, Below),
                    (450.0, Below),
                    (450.5, Above),
                ],
            ),
            (
                500.0,
                195.0,
                311.0,
                &[
                    (135.0, Below),
                    (135.5, Above),
                    (195.0, Above),
                    (195.5, Below),
                    (238.0, Below),
                    (238.5, Above),
                ],
            ),
            (
                420.0,
                155.0,
                231.0,
                &[
                    (135.0, Below),
                    (135.5, Above),
                    (155.0, Above),
                    (155.5, Below),
                    (158.0, Below),
                    (158.5, Above),
                ],
            ),
            (
                384.0,
                137.0,
                195.0,
                &[
                    (122.0, Below),
                    (122.5, Above),
                    (135.5, Above),
                    (137.5, Above),
                    (180.0, Above),
                ],
            ),
        ];
        for (h, zero, bottom, cases) in table {
            let l = limits(h);
            assert_eq!((l.zero_db_y, l.bottom_y), (zero, bottom), "H {h}");
            for &(y, want) in cases {
                assert_eq!(place(h, 600.0, y).side, want, "H {h}, y_n {y}");
            }
        }
        let p = place(384.0, 600.0, 122.5);
        assert_eq!(
            (p.side, p.top, p.bottom()),
            (Above, 50.0, 103.0),
            "neither fits"
        );
        assert_eq!(place(712.0, 20.0, 300.0).x0, 10.0, "left clamp");
        assert_eq!(
            place(712.0, 1180.0, 300.0).right(),
            1126.0,
            "right clamp W − 61"
        );
        let bell = place(712.0, 664.43, 190.0);
        assert_eq!((bell.x0, bell.top, bell.bottom()), (602.0, 117.0, 170.0));
    }

    /// The width rule in the product's box type (Nunito 850 at 11.5 px): 126 for
    /// `3000.0 Hz` + `+2.00 dB` and for `20000 Hz` + `12 dB/oct`, 127 for `80.000 Hz` +
    /// `48 dB/oct`, 130 for `1000.0 Hz` + `+30.00 dB`, 137 for `1000.0 Hz` + `21.7 dB/oct`; the box
    /// 54 high in every case.
    #[test]
    fn width_rule() {
        crate::theme::load_fonts();
        let cases = [
            (
                band(Shape::Bell, 3000.0, 2.0, 12.0),
                ["3000.0 Hz", "+2.00 dB"],
                126.0,
            ),
            (
                band(Shape::LowCut, 80.0, 0.0, 48.0),
                ["80.000 Hz", "48 dB/oct"],
                127.0,
            ),
            (
                band(Shape::Bell, 1000.0, 30.0, 12.0),
                ["1000.0 Hz", "+30.00 dB"],
                130.0,
            ),
            (wide_cut(), ["1000.0 Hz", "21.7 dB/oct"], 137.0),
            (
                band(Shape::LowCut, 20000.0, 0.0, 12.0),
                ["20000 Hz", "12 dB/oct"],
                126.0,
            ),
        ];
        for (params, texts, w) in cases {
            let p = product(params, WINDOW);
            let shown: Vec<&str> = (p.items.iter())
                .filter_map(|i| match i {
                    Item::Text { text, .. } => Some(text.as_str()),
                    _ => None,
                })
                .collect();
            assert_eq!(&shown[..2], &texts[..], "the first line's texts");
            assert_eq!((p.placement.w, p.placement.h), (w, 54.0), "{texts:?}");
        }
    }

    /// The cells and press areas at w 126 (`20000 Hz` + `12 dB/oct`, BELL1) and 137 (`21.7
    /// dB/oct`), box px, half-open: bypass 27 … 42, solo 45 … 60, delete 63 … 78, shape 84 …
    /// 104, band menu 106 … 121, rows 34 … 50; the slope control w − 39 … w − 24 and w − 21 …
    /// w − 6, rows 17 … 31; frequency from 6 and the gain or slope to w − 6 on rows 3 … 16, Q from
    /// 6 on rows 18 … 31; `Ctrl` at 60 on gain shapes, no slope control there.
    #[test]
    fn cells_at_126_and_137() {
        use layout::Field::{Freq, Gain, Q, Slope as SlopeField};
        crate::theme::load_fonts();
        let row = (34.0, 50.0);
        for (params, w) in [(cut_126(), 126.0), (wide_cut(), 137.0)] {
            let p = product(params, WINDOW);
            assert_eq!(p.placement.w, w);
            assert_eq!(rel_area(&p, Target::Power, 0), ((27.0, 42.0), row));
            assert_eq!(rel_area(&p, Target::Solo, 0), ((45.0, 60.0), row));
            assert_eq!(rel_area(&p, Target::Delete, 0), ((63.0, 78.0), row));
            assert_eq!(rel_area(&p, Target::Icon, 0), ((84.0, 104.0), row));
            assert_eq!(rel_area(&p, Target::Menu, 0), ((106.0, 121.0), row));
            let steps = (17.0, 31.0);
            let left = ((w - 39.0, w - 24.0), steps);
            assert_eq!(rel_area(&p, Target::UpDown, 0), left);
            assert_eq!(
                rel_area(&p, Target::UpDown, 1),
                ((w - 21.0, w - 6.0), steps)
            );
            let (fx, fy) = rel_area(&p, Target::Value(Freq), 0);
            assert_eq!((fx.0, fy), (6.0, (3.0, 16.0)));
            let (sx, sy) = rel_area(&p, Target::Value(SlopeField), 0);
            assert_eq!((sx.1, sy), (w - 6.0, (3.0, 16.0)));
            let (qx, qy) = rel_area(&p, Target::Value(Q), 0);
            assert_eq!((qx.0, qy), (6.0, (18.0, 31.0)));
            assert!(sx.0 - fx.1 >= 6.0, "6 px between the first line's texts");
        }
        let p = product(bell1(), WINDOW);
        let (gx, _) = rel_area(&p, Target::Value(Gain), 0);
        assert_eq!(gx.1, 126.0 - 6.0, "the gain right-aligned to w − 6");
        let ctrl = p.items.iter().find_map(|i| match i {
            Item::Text {
                anchor: layout::Anchor::Left(x),
                role: layout::Role::Ctrl,
                ..
            } => Some(*x),
            _ => None,
        });
        assert_eq!(ctrl, Some(602.0 + 60.0), "Ctrl at 60");
        let updown = p.targets.iter().any(|a| a.target == Target::UpDown);
        assert!(!updown, "no slope control on a gain shape");
    }

    /// The box's press area is its w × 54 (no tail) — every pixel of BELL1's rectangle
    /// is the box's, the ring 1 px outside it and the old tail's rows under it (171 … 176 at the
    /// node's column 664) are not.
    #[test]
    fn box_press_area() {
        crate::theme::load_fonts();
        let m = model(&Regions::PRODUCT, bell1());
        let p = geometry(&m, WINDOW);
        let at = |x: i32, y: i32| Point::new(x as f32 + 0.5, y as f32 + 0.5);
        for y in 116..=171 {
            for x in 601..=728 {
                let inside = (602..=727).contains(&x) && (117..=170).contains(&y);
                assert_eq!(p.contains(at(x, y)), inside, "({x}, {y})");
                let band = param_display::box_at(Some(&m), WINDOW, at(x, y));
                assert_eq!(band.is_some(), inside, "box_at ({x}, {y})");
            }
        }
        for y in 171..=176 {
            assert_eq!(p.target(at(664, y)), None, "the tail's row {y}");
        }
    }

    /// Each target at its rectangle's corners and nothing of it 1 px outside (the
    /// targets lie apart); columns w − 24 … w − 22 on rows 17 … 30 `Empty`; the chip and the empty
    /// point (4.5, 38.5) `Empty`. Cuts at w 126 and 127 and BELL1.
    #[test]
    fn box_cells() {
        crate::theme::load_fonts();
        for params in [cut_126(), low_cut(), bell1()] {
            let p = product(params, WINDOW);
            let (x0, top, w) = (p.placement.x0, p.placement.top, p.placement.w);
            for a in &p.targets {
                // The first and last pixel whose centre lies in the half-open area.
                let (l, r) = ((a.x.0 - 0.5).ceil(), (a.x.1 - 0.5).ceil() - 1.0);
                let (t, b) = (a.y.0, a.y.1 - 1.0);
                for (x, y) in [(l, t), (r, t), (l, b), (r, b)] {
                    let c = Point::new(x + 0.5, y + 0.5);
                    assert_eq!(p.target(c), Some(a.target), "{:?} at {c:?}", a.target);
                }
                let outside = [(l - 1.0, t), (r + 1.0, b), (l, t - 1.0), (r, b + 1.0)];
                for (x, y) in outside {
                    let c = Point::new(x + 0.5, y + 0.5);
                    let got = p.target(c);
                    assert_ne!(got, Some(a.target), "{:?} 1 px out at {c:?}", a.target);
                }
            }
            let at = |x: f32, y: f32| p.target(Point::new(x0 + x + 0.5, top + y + 0.5));
            if !layout::has_gain(params.shape) {
                for y in 17..=30 {
                    for x in [w - 24.0, w - 23.0, w - 22.0] {
                        assert_eq!(at(x, y as f32), Some(Target::Empty), "({x}, {y})");
                    }
                }
            }
            for (x, y) in [(5.0, 34.0), (22.0, 49.0), (13.0, 41.0)] {
                assert_eq!(at(x, y), Some(Target::Empty), "the chip ({x}, {y})");
            }
            assert_eq!(p.empty, Point::new(x0 + 4.5, top + 38.5));
            assert_eq!(p.target(p.empty), Some(Target::Empty));
        }
    }

    /// The width follows its text; the button row keeps its distance to the left edge
    /// (the band-menu button ends 5 px before the right edge at w 126, 16 at 137); the slope
    /// control keeps its distance to the right edge (its right rectangle ends 6 px before it).
    #[test]
    fn width_follows_its_text() {
        crate::theme::load_fonts();
        for (params, w, gap) in [(cut_126(), 126.0, 5.0), (wide_cut(), 137.0, 16.0)] {
            let p = product(params, WINDOW);
            let right = w - 1.0;
            assert_eq!(p.placement.w, w);
            let (menu, _) = rel_area(&p, Target::Menu, 0);
            assert_eq!(right - (menu.1 - 1.0), gap, "band menu at w {w}");
            let (step, _) = rel_area(&p, Target::UpDown, 1);
            assert_eq!(right - (step.1 - 1.0), 6.0, "slope control at w {w}");
        }
    }

    /// The box and everything in it keep their size at every window size — BELL1's box
    /// at 920 × 384 and 1400 × 800 is 126 × 54 with the same cells as at 1187 × 712.
    #[test]
    fn same_box_at_920_384_and_1400_800() {
        crate::theme::load_fonts();
        let at_ref = product(bell1(), WINDOW);
        for size in [Size::new(920.0, 384.0), Size::new(1400.0, 800.0)] {
            let p = product(bell1(), size);
            assert_eq!((p.placement.w, p.placement.h), (126.0, 54.0), "{size:?}");
            assert_eq!(areas(&p), areas(&at_ref), "{size:?}");
        }
    }

    /// The box's sizes part b1 lays it by, written out.
    #[test]
    fn box_sizes() {
        let sizes = [
            (k::BOX_MIN_W, 126.0),
            (k::BOX_H, 54.0),
            (k::BOX_INSET, 6.0),
            (k::BOX_LINE, 13.0),
            (k::BOX_HINT_LINE, 10.0),
            (k::BOX_BTN_W, 15.0),
            (k::BOX_BTN_H, 16.0),
            (k::BOX_SHAPE_W, 20.0),
            (k::BOX_CHIP_W, 18.0),
            (k::BOX_STEP_W, 15.0),
            (k::BOX_STEP_H, 14.0),
            (k::CORNER_RADIUS, 12.0),
        ];
        for (i, (got, want)) in sizes.into_iter().enumerate() {
            assert_eq!(got, want, "size {i}");
        }
    }
}

/// Part b1′ — the function checks on the product's box ("Function that must not change"): what a
/// press, a release, a wheel notch and a double-click on it reach, through the box layer's own
/// routing (`draw::ParamDisplay` driven one event at a time, the cursor following the moves as
/// the shell's). Each well does today's action, on today's trigger,
/// each value today's drag, wheel and double-click, every
/// event inside the rectangle is captured, kept from the plot, and the box follows
/// the drawn dot in a zoomed view.
mod b1_function {
    use iced::mouse::{Button, ScrollDelta};
    use iced::widget::canvas::Program;
    use iced::{Event, Rectangle, event, mouse};

    use super::b1::{cut_126, product};
    use super::*;
    use crate::app::Message;
    use crate::graph::geometry::node_pos;
    use crate::graph::layout::Layout;
    use crate::param_display::Event as BoxEvent;
    use crate::param_display::layout::Field;

    /// What one event gave: the box's event, and whether the box captured it (the plot beneath
    /// does not see it).
    type Got = (Option<BoxEvent>, bool);

    /// The box layer of `model` driven one event at a time.
    struct Drive {
        program: draw::ParamDisplay,
        state: draw::DrawState,
        cursor: mouse::Cursor,
    }

    impl Drive {
        fn new(model: Model) -> Self {
            Drive {
                program: draw::ParamDisplay(Some(model), None, None),
                state: draw::DrawState::default(),
                cursor: mouse::Cursor::Unavailable,
            }
        }

        fn send(&mut self, e: mouse::Event) -> Got {
            if let mouse::Event::CursorMoved { position } = e {
                self.cursor = mouse::Cursor::Available(position);
            }
            let bounds = Rectangle::with_size(WINDOW);
            let action =
                (self.program).update(&mut self.state, &Event::Mouse(e), bounds, self.cursor);
            action.map_or((None, false), |a| {
                let (message, _, status) = a.into_inner();
                let event = message.and_then(|m| match m {
                    Message::ParamDisplay(e) => Some(e),
                    _ => None,
                });
                (event, status == event::Status::Captured)
            })
        }

        fn to(&mut self, p: Point) -> Got {
            self.send(mouse::Event::CursorMoved { position: p })
        }

        fn press(&mut self) -> Got {
            self.send(mouse::Event::ButtonPressed(Button::Left))
        }

        fn release(&mut self) -> Got {
            self.send(mouse::Event::ButtonReleased(Button::Left))
        }

        fn wheel(&mut self) -> Got {
            let delta = ScrollDelta::Lines { x: 0.0, y: 1.0 };
            self.send(mouse::Event::WheelScrolled { delta })
        }

        /// A move to `p`, a press and a release: what the press and the release gave.
        fn click(&mut self, p: Point) -> [Got; 2] {
            self.to(p);
            [self.press(), self.release()]
        }
    }

    /// The centre of the `n`th press area of `target`.
    fn centre(p: &PlacedBox, target: Target, n: usize) -> Point {
        let mut areas = p.targets.iter().filter(|a| a.target == target);
        areas.nth(n).expect("the target").rect().center()
    }

    /// BELL1's and a cut's product box at full strength.
    fn boxes() -> [(Model, PlacedBox); 2] {
        [bell1(), cut_126()].map(|params| {
            let m = model(&Regions::PRODUCT, params);
            (m, geometry(&m, WINDOW))
        })
    }

    /// A move, a press, its release, a double-click and a wheel notch inside the
    /// rectangle — on the empty point, a corner pixel, each target — are all captured (none
    /// reaches the plot); a press in the old tail's place under BELL1's box is not the box's;
    /// at α 0.99 the box takes nothing.
    #[test]
    fn box_takes_its_presses() {
        crate::theme::load_fonts();
        for (m, p) in boxes() {
            let r = p.rect();
            let corners = [
                Point::new(r.x + 0.5, r.y + 0.5),
                Point::new(r.x + r.width - 0.5, r.y + r.height - 0.5),
            ];
            let targets = p.targets.iter().map(|a| a.rect().center());
            for at in [p.empty].into_iter().chain(corners).chain(targets) {
                let mut d = Drive::new(m);
                assert!(d.to(at).1, "the move at {at:?}");
                for (i, got) in [d.press(), d.release(), d.press(), d.release(), d.wheel()]
                    .into_iter()
                    .enumerate()
                {
                    assert!(got.1, "event {i} at {at:?}: {got:?}");
                }
            }
            let mut faded = Drive::new(Model { alpha: 0.99, ..m });
            assert_eq!(faded.to(p.empty), (None, false), "α 0.99");
            assert_eq!(faded.press(), (None, false), "α 0.99");
        }
        let (m, p) = &boxes()[0];
        let tail = Point::new(664.5, p.placement.bottom() + 2.5);
        let mut d = Drive::new(*m);
        assert_eq!(d.to(tail), (None, false), "the old tail");
        assert_eq!(d.press(), (None, false), "the old tail");
    }

    /// Bypass and delete act on the release on their
    /// well; solo while the press is held; the band-menu well opens the band menu on the press at
    /// its anchor (the well's bottom-left, box (106, 50)); the shape button keeps the band hovered
    /// on the press and opens its shape picker on the release;
    /// either rectangle of the slope control and the slope value open the slope menu on the
    /// release; the three columns between the rectangles open nothing.
    #[test]
    fn box_targets() {
        crate::theme::load_fonts();
        let [(bell, pb), (cut, pc)] = boxes();
        let band = bell.band;
        let over = (Some(BoxEvent::Over(band)), true);
        let click = |m: Model, at: Point| Drive::new(m).click(at);
        let on_release = |e: BoxEvent| [over, (Some(e), true)];
        assert_eq!(
            click(bell, centre(&pb, Target::Power, 0)),
            on_release(BoxEvent::Bypass(band))
        );
        assert_eq!(
            click(bell, centre(&pb, Target::Delete, 0)),
            on_release(BoxEvent::Delete(band))
        );
        let solo = click(bell, centre(&pb, Target::Solo, 0));
        let held = (Some(BoxEvent::SoloPress(band)), true);
        assert_eq!(solo, [held, (Some(BoxEvent::SoloRelease), true)]);
        let at = pb.menu_anchor().expect("the band-menu well");
        assert_eq!(
            at,
            Point::new(pb.placement.x0 + 106.0, pb.placement.top + 50.0)
        );
        let menu = click(bell, centre(&pb, Target::Menu, 0));
        assert_eq!(
            menu,
            [(Some(BoxEvent::Menu { band, at }), true), (None, true)]
        );
        assert_eq!(
            click(bell, centre(&pb, Target::Icon, 0)),
            on_release(BoxEvent::Picker { band, size: WINDOW })
        );

        let at = pc.slope_anchor().expect("the slope control");
        let size = WINDOW;
        let slope_menu = on_release(BoxEvent::SlopeMenu { band, at, size });
        assert_eq!(click(cut, centre(&pc, Target::UpDown, 0)), slope_menu);
        assert_eq!(click(cut, centre(&pc, Target::UpDown, 1)), slope_menu);
        let value = centre(&pc, Target::Value(Field::Slope), 0);
        assert_eq!(click(cut, value), slope_menu);
        let (x0, top, w) = (pc.placement.x0, pc.placement.top, pc.placement.w);
        for x in [w - 24.0, w - 23.0, w - 22.0] {
            let between = Point::new(x0 + x + 0.5, top + 24.5);
            assert_eq!(
                click(cut, between),
                [over, (None, true)],
                "column w − {}",
                w - x
            );
        }
    }

    /// On each value of BELL1's and a cut's box, a press dragged 40 px up drags that
    /// value (its first step starts the gesture) and its release ends it; a wheel notch steps that
    /// value; a double-click asks for its typed entry.
    #[test]
    fn box_value_targets() {
        crate::theme::load_fonts();
        for (m, p) in boxes() {
            let band = m.band;
            let fields = (p.targets.iter()).filter_map(|a| match a.target {
                Target::Value(f) => Some(f),
                _ => None,
            });
            let fields: Vec<Field> = fields.collect();
            assert_eq!(fields.len(), 3, "frequency, gain or slope, Q");
            for field in fields {
                let at = centre(&p, Target::Value(field), 0);
                let mut d = Drive::new(m);
                d.to(at);
                assert_eq!(d.press(), (Some(BoxEvent::Over(band)), true), "{field:?}");
                let step = d.to(Point::new(at.x, at.y - 40.0));
                let dragged = matches!(
                    step,
                    (Some(BoxEvent::Drag { field: f, start: true, .. }), true) if f == field
                );
                assert!(dragged, "{field:?}: {step:?}");
                assert_eq!(d.release(), (Some(BoxEvent::DragEnd), true), "{field:?}");

                let mut d = Drive::new(m);
                d.to(at);
                let notch = d.wheel();
                let stepped = matches!(
                    notch,
                    (Some(BoxEvent::Wheel { field: f, notches, .. }), true)
                        if f == field && notches == 1.0
                );
                assert!(stepped, "{field:?}: {notch:?}");

                let mut d = Drive::new(m);
                d.click(at);
                let entry = (Some(BoxEvent::Entry { band, field }), true);
                assert_eq!(d.press(), entry, "{field:?}: the double-click");
            }
        }
    }

    /// In a zoomed view the box stands beside the dot as drawn in that view — its place
    /// is the function's rule at the node of the zoomed layout, away from the full view's — and
    /// takes its presses there.
    #[test]
    fn box_follows_the_drawn_dot_in_a_zoomed_view() {
        crate::theme::load_fonts();
        let full = model(&Regions::PRODUCT, bell1());
        let range = DisplayRange::Db12;
        let layout = Layout::new(WINDOW, &Regions::PRODUCT, range, FreqView::full());
        let view = layout.zoom_by_drag(500.0, -150.0);
        assert!(!view.is_full());
        let zoomed = Model { view, ..full };
        let p = geometry(&zoomed, WINDOW);
        let node = node_pos(
            &zoomed.params,
            &Layout::new(WINDOW, &Regions::PRODUCT, range, view),
        );
        let (x, y) = (node.x as f32, node.y as f32);
        assert_eq!(
            p.placement.x0,
            (x - 62.5).round(),
            "centred on the drawn dot"
        );
        assert_eq!(p.placement.bottom(), (y - 20.0).round(), "20 px above it");
        let before = product(bell1(), WINDOW);
        assert!(
            (p.placement.x0 - before.placement.x0).abs() >= 126.0,
            "moved with the dot: {} vs {}",
            p.placement.x0,
            before.placement.x0
        );
        assert!(Drive::new(zoomed).to(p.empty).1, "its presses there");
        assert_eq!(
            Drive::new(zoomed).to(before.empty),
            (None, false),
            "none at the old place"
        );
    }
}

/// The slice's "Scene hashes that change" (point 5): the hashed scenes whose app shows a box at
/// the render (`SauceApp::param_display` is `Some`) — the scenes parts b1, b2, c1, c2 and c3
/// re-hash, and no other.
#[test]
fn scenes_with_a_box() {
    crate::theme::load_fonts();
    let with_box: Vec<&str> = (crate::scenes::all().into_iter())
        .filter(|s| s.demo.is_none() && s.app().param_display().is_some())
        .map(|s| s.id)
        .collect();
    let expected = [
        "bell-1k-plus6-selected",
        "bell-1k-hover",
        // The band menu opened on a dynamic band's dot: the band is hovered.
        "panel-dyn-band-menu",
        "hp-48db-80hz",
        "paramdisplay-below",
        "paramdisplay-clamped-right",
        // Part d1's new scene: the box with its shape picker open.
        "box-picker-open",
        // The box with its gain's typed field open.
        "box-field-open",
        // The pointer on `BELL1`'s dot, its hover fill half way in.
        "fade-hover-fill-mid",
    ];
    assert_eq!(with_box, expected);
}

/// Part b1's review renders beside the hashed scenes (not hashed, not committed): the product's
/// box for a gain shape, a cut, the wider values (127, 130, 137), a box below its node, and BELL1
/// at 920 × 384 and 1400 × 800, each in the dark and the light mode, the pointer on the dot.
/// Writes `<dir>/<case>-<mode>.png` for the directory in `BOX_RENDERS`; run by hand with
/// `--ignored`.
#[cfg(feature = "render")]
#[test]
#[ignore = "writes review renders to $BOX_RENDERS"]
fn box_b1_review_renders() {
    use crate::backend::{BandSlot, EqSnapshot};
    use crate::graph::geometry::node_pos;
    use crate::graph::layout::Layout;
    use crate::scenes::render::{self, Backend};
    use crate::scenes::{Scene, SceneState};
    use crate::theme::Mode;
    use b1::{band, wide_cut};

    let dir = std::env::var("BOX_RENDERS").expect("BOX_RENDERS names the output directory");
    let dir = std::path::Path::new(&dir);
    // `+30.00 dB` at the 30 dB range, where its node is on the plot.
    let (db12, db30) = (DisplayRange::Db12, DisplayRange::Db30);
    let cases: [(&'static str, BandParams, Size, DisplayRange); 7] = [
        ("gain-126", bell1(), WINDOW, db12),
        (
            "cut-127",
            band(Shape::LowCut, 80.0, 0.0, 48.0),
            WINDOW,
            db12,
        ),
        (
            "gain-130",
            band(Shape::Bell, 1000.0, 30.0, 12.0),
            WINDOW,
            db30,
        ),
        ("cut-137", wide_cut(), WINDOW, db12),
        ("below", below(), WINDOW, db12),
        ("gain-920x384", bell1(), Size::new(920.0, 384.0), db12),
        ("gain-1400x800", bell1(), Size::new(1400.0, 800.0), db12),
    ];
    crate::theme::load_fonts();
    for (name, params, size, range) in cases {
        let mut snapshot = EqSnapshot::default();
        let (used, solo) = (true, false);
        snapshot.bands[0] = BandSlot { used, params, solo };
        snapshot.display_range = range;
        let layout = Layout::new(size, &Regions::PRODUCT, range, FreqView::full());
        let node = node_pos(&params, &layout);
        let at = Point::new(node.x.round() as f32, node.y.round() as f32);
        let state = SceneState {
            cursor: Some(at),
            snapshot,
            selection: vec![BandId::new(0).expect("band 1")],
            ..SceneState::default()
        };
        let scene = Scene {
            id: name,
            size,
            scale: 1.0,
            state,
            demo: None,
            regions: &Regions::PRODUCT,
        };
        let m = Model {
            range,
            ..model(&Regions::PRODUCT, params)
        };
        let r = geometry(&m, size).rect();
        let rect = format!("{} {} {} {}\n", r.x, r.y, r.width, r.height);
        std::fs::write(dir.join(format!("{name}.txt")), rect).expect("written");
        for (mode, tag) in [(Mode::Dark, "dark"), (Mode::Light, "light")] {
            let image = render::render_in(&scene, Backend::TinySkia, mode).expect("rendered");
            let png = render::encode_png(&image).expect("encoded");
            let path = dir.join(format!("{name}-{tag}.png"));
            render::write_png(&path, &png).expect("written");
        }
    }
}

/// Part b2 — the box's block and its layer (the b2
/// halves): the block's ground, tint and edge read in both modes, the box over the band controls
/// and under the menus, and the menus' rule kept for a press on it — through the
/// product app driven as the shell drives it. Expected values are the clause numbers, written
/// out: `--bc-bg` L `#DFD9E7` / D `#151515`, `--bc-box-tint-op` L 0 / D 0.14, `--mn-edge` L
/// `#BDB3CA` / D `#3E3E3E` 1.5 px inside the outline, `--r-box` 12.
pub(crate) mod b2 {
    use std::sync::Arc;
    use std::time::Instant;

    use iced::advanced::clipboard;
    use iced::advanced::renderer::{Headless, Style};
    use iced::mouse::Button;
    use iced::theme::Base;
    use iced::{Event, Pixels, Renderer, Theme, mouse, window};
    use iced_test::runtime::UserInterface;
    use iced_test::runtime::user_interface::Cache;

    use super::*;
    use crate::app::{Message, SauceApp};
    use crate::backend::{BandSlot, Call, EqSnapshot, MockBackend};
    use crate::param_display::constants as k;
    use crate::theme::{self, Mode};

    /// The product app on a mock backend in a window of its own size and colour mode, driven one
    /// event at a time as the shell drives it (build the interface from `view` with the last
    /// cache, update it with the event and the cursor, hand each message to `update`).
    pub(crate) struct Rig {
        pub(super) app: SauceApp,
        pub(super) mock: MockBackend,
        renderer: Renderer,
        cache: Cache,
        cursor: mouse::Cursor,
        size: Size,
        mode: Mode,
    }

    impl Rig {
        /// The product app holding `snapshot` in a `size` window in `mode`.
        pub(super) fn product(snapshot: EqSnapshot, size: Size, mode: Mode) -> Self {
            let mock = MockBackend::new(snapshot);
            let app = SauceApp::with_regions(Arc::new(mock.clone()), &Regions::PRODUCT);
            let mut app = app.with_mode(mode);
            app.update(Message::Resized(size));
            let renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
                theme::FONT,
                Pixels(16.0),
                Some("tiny-skia"),
            ))
            .expect("headless renderer");
            Rig {
                app,
                mock,
                renderer,
                cache: Cache::default(),
                cursor: mouse::Cursor::Unavailable,
                size,
                mode,
            }
        }

        /// One shell iteration for `event` (the cursor follows a move first): the messages.
        pub(super) fn send(&mut self, event: mouse::Event) -> Vec<Message> {
            if let mouse::Event::CursorMoved { position } = event {
                self.cursor = mouse::Cursor::Available(position);
            }
            let cache = std::mem::take(&mut self.cache);
            let (size, cursor) = (self.size, self.cursor);
            let mut messages = Vec::new();
            theme::in_mode(self.mode, || {
                let r = &mut self.renderer;
                let mut ui = UserInterface::build(self.app.view(), size, cache, r);
                let events = [Event::Mouse(event)];
                let _ = ui.update(&events, cursor, r, &mut clipboard::Null, &mut messages);
                self.cache = ui.into_cache();
            });
            for m in &messages {
                self.app.update(m.clone());
            }
            messages
        }

        /// One shell iteration for `events` in one batch: the interface gets them together at the
        /// cursor the batch leaves (the shell hands it one cursor per batch), and `update` gets
        /// their messages only afterwards (the app's view is not rebuilt between them).
        pub(super) fn batch(&mut self, events: &[Event]) -> Vec<Message> {
            for e in events {
                if let Event::Mouse(mouse::Event::CursorMoved { position }) = e {
                    self.cursor = mouse::Cursor::Available(*position);
                }
            }
            let cursor = self.cursor;
            self.on_one_view(&[(cursor, events)])
        }

        /// `events` on one interface built once, each at its own pointer, before any message
        /// reaches `update` — the app's view as stale as in one batch, but with the pointer
        /// moving between the events (the shell's one cursor per batch cannot put a release on a
        /// menu row and a press on the box in one batch).
        pub(super) fn on_one_view(&mut self, steps: &[(mouse::Cursor, &[Event])]) -> Vec<Message> {
            if let Some((cursor, _)) = steps.last() {
                self.cursor = *cursor;
            }
            let cache = std::mem::take(&mut self.cache);
            let size = self.size;
            let mut messages = Vec::new();
            theme::in_mode(self.mode, || {
                let r = &mut self.renderer;
                let mut ui = UserInterface::build(self.app.view(), size, cache, r);
                for (cursor, events) in steps {
                    let _ = ui.update(events, *cursor, r, &mut clipboard::Null, &mut messages);
                }
                self.cache = ui.into_cache();
            });
            for m in &messages {
                self.app.update(m.clone());
            }
            messages
        }

        pub(super) fn to(&mut self, p: Point) -> Vec<Message> {
            self.send(mouse::Event::CursorMoved { position: p })
        }

        pub(super) fn press(&mut self, b: Button) -> Vec<Message> {
            self.send(mouse::Event::ButtonPressed(b))
        }

        pub(super) fn release(&mut self, b: Button) -> Vec<Message> {
            self.send(mouse::Event::ButtonReleased(b))
        }

        /// A move to `p`, a left press and its release: what the press and the release gave.
        pub(super) fn click(&mut self, p: Point) -> [Vec<Message>; 2] {
            self.to(p);
            [self.press(Button::Left), self.release(Button::Left)]
        }

        /// The shell's draw: a redraw pass on the live interface, `draw`, its RGBA rows.
        pub(super) fn frame(&mut self) -> Vec<u8> {
            let cache = std::mem::take(&mut self.cache);
            let (size, cursor) = (self.size, self.cursor);
            let shot = Size::new(size.width as u32, size.height as u32);
            theme::in_mode(self.mode, || {
                let r = &mut self.renderer;
                let mut ui = UserInterface::build(self.app.view(), size, cache, r);
                let redraw = [Event::Window(
                    window::Event::RedrawRequested(Instant::now()),
                )];
                let mut messages = Vec::new();
                let _ = ui.update(&redraw, cursor, r, &mut clipboard::Null, &mut messages);
                assert!(
                    messages.is_empty(),
                    "a redraw publishes nothing: {messages:?}"
                );
                let theme = Theme::Dark;
                let base = theme.base();
                let style = Style {
                    text_color: base.text_color,
                };
                ui.draw(r, &theme, &style, cursor);
                let rgba = r.screenshot(shot, 1.0, base.background_color);
                self.cache = ui.into_cache();
                rgba
            })
        }

        /// The same moment drawn with the parameter box switched off on the state, on a fresh
        /// widget tree (a box that took the pointer would hand it back on the live one).
        pub(super) fn frame_without_the_box(&mut self) -> Vec<u8> {
            let switches = self.app.state().switches;
            let mut off = switches;
            off.param_box = false;
            self.app.state_mut().switches = off;
            let live = std::mem::take(&mut self.cache);
            let img = self.frame();
            self.cache = live;
            self.app.state_mut().switches = switches;
            img
        }

        /// The window resized to `size` as the interface sees it (laid out and drawn at it), the
        /// app not told yet: the shell's resize message reaches `update` a poll tick later.
        pub(super) fn resize_view(&mut self, size: Size) {
            self.size = size;
        }

        /// The box the app shows, placed in its window.
        pub(super) fn placed(&self) -> PlacedBox {
            let m = self.app.param_display().expect("a box is shown");
            geometry(&m, self.size)
        }

        /// The pixel at `p` (whole px) of `img`, RGB.
        pub(super) fn px(&self, img: &[u8], (x, y): (f32, f32)) -> [i32; 3] {
            let i = ((y as usize) * (self.size.width as usize) + x as usize) * 4;
            [img[i], img[i + 1], img[i + 2]].map(i32::from)
        }
    }

    /// A snapshot holding band 1 with `params`.
    pub(super) fn one_band(params: BandParams) -> EqSnapshot {
        let mut snapshot = EqSnapshot::default();
        let (used, solo) = (true, false);
        snapshot.bands[0] = BandSlot { used, params, solo };
        snapshot
    }

    /// The product rig with band 1 `params` (selected when `selected`) hovered on its dot.
    pub(crate) fn hovered(params: BandParams, size: Size, mode: Mode, selected: bool) -> Rig {
        let mut rig = Rig::product(one_band(params), size, mode);
        let band = BandId::new(0).expect("band 1");
        if selected {
            rig.app.state_mut().select_only(band);
        }
        let layout = crate::graph::layout::Layout::new(
            size,
            &Regions::PRODUCT,
            DisplayRange::Db12,
            FreqView::full(),
        );
        let node = crate::graph::geometry::node_pos(&params, &layout);
        rig.to(Point::new(node.x as f32, node.y as f32));
        assert!(rig.app.param_display().is_some(), "the box shows");
        rig
    }

    /// `colour` (0 … 1 per channel) at α `a` over the opaque `ground`, in 8-bit levels.
    fn over(colour: iced::Color, a: f32, ground: [i32; 3]) -> [f32; 3] {
        let c = [colour.r, colour.g, colour.b].map(|v| v * 255.0);
        std::array::from_fn(|i| ground[i] as f32 * (1.0 - a) + c[i] * a)
    }

    /// Whether `got` is `want` within `tol` levels on each channel.
    fn near(got: [i32; 3], want: [f32; 3], tol: f32) -> bool {
        (0..3).all(|i| (got[i] as f32 - want[i]).abs() <= tol)
    }

    /// The modes and the clause's values in each: `--bc-bg`, `--bc-box-tint-op`, `--mn-edge`.
    const MODES: [(Mode, [i32; 3], f32, [i32; 3]); 2] = [
        (Mode::Dark, [0x15, 0x15, 0x15], 0.14, [0x3E, 0x3E, 0x3E]),
        (Mode::Light, [0xDF, 0xD9, 0xE7], 0.0, [0xBD, 0xB3, 0xCA]),
    ];

    /// A box's (x0, top, w, h).
    type BoxRect = (f32, f32, f32, f32);

    /// BELL1's box shown in `mode` at 1187 × 712: the rig, its frame, the frame without the box,
    /// and the box's rectangle.
    fn bell1_frames(mode: Mode) -> (Rig, Vec<u8>, Vec<u8>, BoxRect) {
        let mut rig = hovered(bell1(), WINDOW, mode, false);
        let (img, without) = (rig.frame(), rig.frame_without_the_box());
        let r = rig.placed().rect();
        (rig, img, without, (r.x, r.y, r.width, r.height))
    }

    /// The block w × 54 in `--bc-bg` with the band's pop at `--bc-box-tint-op` over it
    /// (dark: band 1's pop at 0.14 over `#151515`; light: `#DFD9E7`, no tint), the edge `--mn-edge`
    /// on the outline's first column and row on each side (0.75 px inside it lies the edge's
    /// middle: the outline's pixel is the edge's whole), and the ground unchanged 1 px outside.
    #[test]
    fn block_tint_and_edge() {
        theme::load_fonts();
        for (mode, bg, tint, edge) in MODES {
            let (rig, img, without, (x0, top, w, h)) = bell1_frames(mode);
            let pop = theme::in_mode(mode, || theme::palette().band_pop(0));
            let body = over(pop, tint, bg);
            // Flat body points: the empty point's pixel (box (4, 38)) and box (63, 32), between the
            // second line and the button row.
            for (dx, dy) in [(4.0, 38.0), (63.0, 32.0)] {
                let got = rig.px(&img, (x0 + dx, top + dy));
                assert!(
                    near(got, body, 1.0),
                    "{mode:?} body ({dx}, {dy}): {got:?} vs {body:?}"
                );
            }
            let edge = edge.map(|v| v as f32);
            let (mid_x, mid_y) = (x0 + 63.0, top + 27.0);
            for p in [
                (x0, mid_y),
                (x0 + w - 1.0, mid_y),
                (mid_x, top),
                (mid_x, top + h - 1.0),
            ] {
                let got = rig.px(&img, p);
                assert!(near(got, edge, 1.0), "{mode:?} edge at {p:?}: {got:?}");
            }
            for p in [
                (x0 - 1.0, mid_y),
                (x0 + w, mid_y),
                (mid_x, top - 1.0),
                (mid_x, top + h),
            ] {
                assert_eq!(
                    rig.px(&img, p),
                    rig.px(&without, p),
                    "{mode:?} outside at {p:?}"
                );
            }
        }
    }

    /// `--r-box` 12 — the outline's corner pixels and the next one in are
    /// the ground, and the top row is the edge's from column 12 on.
    #[test]
    fn box_radii() {
        theme::load_fonts();
        assert_eq!(k::CORNER_RADIUS, 12.0, "--r-box");
        for (mode, .., edge) in MODES {
            let (rig, img, without, (x0, top, w, h)) = bell1_frames(mode);
            let (right, bottom) = (x0 + w - 1.0, top + h - 1.0);
            for p in [
                (x0, top),
                (x0 + 1.0, top + 1.0),
                (right, top),
                (right - 1.0, top + 1.0),
                (x0, bottom),
                (right, bottom),
            ] {
                assert_eq!(
                    rig.px(&img, p),
                    rig.px(&without, p),
                    "{mode:?} corner {p:?}"
                );
            }
            let edge = edge.map(|v| v as f32);
            for p in [(x0 + 12.0, top), (right - 12.0, top), (x0, top + 12.0)] {
                let got = rig.px(&img, p);
                assert!(
                    near(got, edge, 1.0),
                    "{mode:?} straight edge at {p:?}: {got:?}"
                );
            }
        }
    }

    /// `--sw-mn-edge` 1.5 — inside the outline the first column and row
    /// are the edge's, the second half edge and half body, the third body.
    #[test]
    fn box_strokes() {
        theme::load_fonts();
        assert_eq!(crate::theme::MENU_EDGE_W, 1.5, "--sw-mn-edge");
        // Part c2: the glyph strokes, `--sw-glyph` × 13 / 16 = 1.79 in the wells and × 12 / 16 =
        // 1.65 in the slope well; drawn, delete's arms 2.53 px of ink a row
        // (`c2::box_glyphs`) holds only at 1.79.
        let glyph = |px: f32| draw::BOX_GLYPH_STROKE.width(px / 16.0);
        assert!((glyph(k::BOX_GLYPH_PX) - 1.79).abs() <= 0.005, "13 px");
        assert!(
            (glyph(k::BOX_STEP_GLYPH_PX) - 1.65).abs() <= 0.000_1,
            "12 px"
        );
        for (mode, bg, tint, edge) in MODES {
            let (rig, img, _, (x0, top, ..)) = bell1_frames(mode);
            let pop = theme::in_mode(mode, || theme::palette().band_pop(0));
            let body = over(pop, tint, bg);
            let half: [f32; 3] = std::array::from_fn(|i| (edge[i] as f32 + body[i]) / 2.0);
            let edge = edge.map(|v| v as f32);
            // Down the left side on row 27, across the top on column 63.
            let left = |d: f32| (x0 + d, top + 27.0);
            let down = |d: f32| (x0 + 63.0, top + d);
            for side in [0, 1] {
                let at = |d: f32| if side == 0 { left(d) } else { down(d) };
                let (e, m, b) = (
                    rig.px(&img, at(0.0)),
                    rig.px(&img, at(1.0)),
                    rig.px(&img, at(2.0)),
                );
                assert!(near(e, edge, 1.0), "{mode:?} edge {e:?}");
                assert!(near(m, half, 1.5), "{mode:?} half {m:?} vs {half:?}");
                assert!(near(b, body, 1.0), "{mode:?} body {b:?}");
            }
        }
    }

    /// `--bc-box-tint-op` L 0, D 0.14 — the palette's box tint in each
    /// mode, and in the dark the drawn body follows the band (bands 1 and 2 differ), in the light
    /// it does not.
    #[test]
    fn box_opacities() {
        theme::load_fonts();
        for (mode, _, tint, _) in MODES {
            let got = theme::in_mode(mode, || theme::palette().param_display_tint);
            assert_eq!(got, tint, "{mode:?}");
        }
        assert_eq!(theme::PARAM_DISPLAY_TINT, 0.14, "the dark constant");
        for (mode, ..) in MODES {
            let body = |band: usize| {
                let mut snapshot = EqSnapshot::default();
                let (used, solo) = (true, false);
                snapshot.bands[band] = BandSlot {
                    used,
                    params: bell1(),
                    solo,
                };
                let mut rig = Rig::product(snapshot, WINDOW, mode);
                let id = BandId::new(band as u8).expect("a band");
                rig.app.state_mut().hover = Some(crate::model::Hover::band(id));
                let img = rig.frame();
                let r = rig.placed().rect();
                rig.px(&img, (r.x + 4.0, r.y + 38.0))
            };
            let (one, two) = (body(0), body(1));
            match mode {
                Mode::Dark => assert_ne!(one, two, "the tint is the band's"),
                Mode::Light => assert_eq!(one, two, "no tint"),
            }
        }
        // Part c3: the two well opacities.
        super::c3::well_opacities();
    }

    /// The setup of the box rule's (c) example at 1187 × 712: band 1 (a 100 Hz Bell, 0 dB) selected,
    /// so the band controls lie at x 120 … 560 from row 554; band 2, a Bell whose node lies under
    /// their right end (x 575.5, row 600: −16.2 dB), hovered — its box above the node, columns
    /// 513 … 638, rows 527 … 580, over the block's columns 513 … 560 and rows 554 … 580, its
    /// bypass well on the block's delete button (the example's "delete button's top rows").
    pub(super) fn over_the_band_controls(mode: Mode) -> Rig {
        let layout = crate::graph::layout::Layout::new(
            WINDOW,
            &Regions::PRODUCT,
            DisplayRange::Db12,
            FreqView::full(),
        );
        let mut snapshot = EqSnapshot::default();
        let (used, solo) = (true, false);
        let a = BandParams {
            freq_hz: 100.0,
            gain_db: 0.0,
            ..bell1()
        };
        let b = BandParams {
            freq_hz: layout.freq_of_x(575.5),
            gain_db: layout.db_of_y(600.0),
            ..bell1()
        };
        snapshot.bands[0] = BandSlot {
            used,
            params: a,
            solo,
        };
        snapshot.bands[1] = BandSlot {
            used,
            params: b,
            solo,
        };
        let mut rig = Rig::product(snapshot, WINDOW, mode);
        let (one, two) = (BandId::new(0), BandId::new(1));
        let (one, two) = (one.expect("band 1"), two.expect("band 2"));
        rig.app.state_mut().select_only(one);
        rig.app.state_mut().hover = Some(crate::model::Hover::band(two));
        // The pointer onto the box (its node lies under the block): the box takes it, its band
        // stays hovered and the box's visibility follows it.
        let empty = rig.placed().empty;
        rig.to(empty);
        rig
    }

    /// The band controls' block in `rig`'s window: from its origin (left border column, top border
    /// row) to the right border column and the window's last row.
    fn block(rig: &Rig) -> iced::Rectangle {
        let m = crate::panel::Model::of(rig.app.state()).expect("the band controls show");
        let o = crate::panel::widget::origin(&m, WINDOW, &Regions::PRODUCT).expect("they fit");
        let c = o.x + 0.5 + crate::chrome::constants::PANEL_HALF_WIDTH;
        let right = crate::panel::placement::border_columns(c).1;
        iced::Rectangle::new(o, Size::new(right - o.x + 1.0, WINDOW.height - o.y))
    }

    /// Over the band
    /// controls the box's block shows where the two share pixels (the block drawn there without
    /// the box); the band menu from its band-menu well opens clear of it (the menus'
    /// part c; until then it opened over the box and this test read the menu's pixels there).
    /// The menus over the box: `menus_over_the_box`.
    #[test]
    fn layer_cases() {
        theme::load_fonts();
        for (mode, bg, tint, edge) in MODES {
            let mut rig = over_the_band_controls(mode);
            let placed = rig.placed();
            let r = placed.rect();
            let b = block(&rig);
            assert!(
                r.y + r.height > b.y && r.y < b.y,
                "the box reaches the block: {r:?} {b:?}"
            );
            let (img, without) = (rig.frame(), rig.frame_without_the_box());
            let pop = theme::in_mode(mode, || theme::palette().band_pop(1));
            let body = over(pop, tint, bg);
            // The empty point's pixel and the box's left edge on its row lie on the block: the
            // box's body and edge show there, not the block (drawn there without the box).
            let e = (placed.empty.x, placed.empty.y);
            assert!(b.contains(placed.empty), "{e:?} on the block {b:?}");
            assert!(
                near(rig.px(&img, e), body, 1.0),
                "{mode:?} box body over the block"
            );
            let left = (r.x, e.1);
            let edge = edge.map(|v| v as f32);
            assert!(near(rig.px(&img, left), edge, 1.0), "{mode:?} box edge");
            assert!(
                !near(rig.px(&without, left), edge, 1.0),
                "{mode:?}: the block is drawn there"
            );
            // The band menu from the box's band-menu well, over the box.
            let well = (placed.targets.iter())
                .find(|a| a.target == Target::Menu)
                .expect("the band-menu well")
                .rect()
                .center();
            rig.to(well);
            let closed = rig.frame_without_the_box();
            rig.press(Button::Left);
            rig.release(Button::Left);
            assert!(
                rig.app.context_menu().is_open(),
                "{mode:?}: the band menu opened"
            );
            let open = rig.frame_without_the_box();
            // The menu's outer rect from its own layer (`menus::context::place_in_app`). By
            // the menus' part c ("It never covers the box") the menu the well opens lies under,
            // over or beside the box, never on it: it shares no pixel with the box's rectangle,
            // and draws (a menu over the box: `menus_over_the_box`).
            let current = rig.app.context_menu().current().expect("open");
            let rows = crate::menus::context::items::rows(rig.app.state(), current.target);
            let laid = crate::menus::context::Laid::on(&rows, &Regions::PRODUCT);
            let place = crate::menus::context::place_in_app(&rig.app, &laid, None, WINDOW);
            let o = place.outer;
            let apart = o.x >= r.x + r.width
                || o.x + o.width <= r.x
                || o.y >= r.y + r.height
                || o.y + o.height <= r.y;
            assert!(apart, "{mode:?}: the menu {o:?} clear of the box {r:?}");
            let pad = (o.center_x(), o.y + 2.0);
            assert_ne!(rig.px(&open, pad), rig.px(&closed, pad), "{mode:?}: drawn");
        }
    }

    /// The case a menu reaches the box: band 2's box
    /// shown (`over_the_band_controls`), the pointer moved to the plot ground left of it (the box
    /// holds at full strength, no tick), a right press there opens the background menu at the
    /// press, flipped up over the box's rectangle; on every pixel the two share (the block's
    /// rounded corners left out) the frame is the frame drawn without the box — the menu over it.
    #[test]
    fn menus_over_the_box() {
        theme::load_fonts();
        for (mode, ..) in MODES {
            let mut rig = over_the_band_controls(mode);
            let r = rig.placed().rect();
            // Left of the box, level with its top rows, above the band controls (row 554).
            let press = Point::new(r.x - 13.5, r.y + 13.5);
            rig.to(press);
            let shown = rig.app.param_display().expect("the box holds");
            assert!(shown.takes_pointer(), "{mode:?}: at full strength");
            assert_eq!(rig.placed().rect(), r, "{mode:?}: the box in its place");
            let (boxed, closed) = (rig.frame(), rig.frame_without_the_box());
            rig.press(Button::Right);
            rig.release(Button::Right);
            let current = rig.app.context_menu().current().expect("the menu opened");
            assert_eq!(current.target, crate::menus::context::Target::Background);
            assert!(
                rig.app.param_display().is_some(),
                "{mode:?}: the box still shows"
            );
            assert_eq!(
                rig.placed().rect(),
                r,
                "{mode:?}: the box in its place after the press"
            );
            let (s, open) = (rig.frame(), rig.frame_without_the_box());
            let rows = crate::menus::context::items::rows(rig.app.state(), current.target);
            let laid = crate::menus::context::Laid::on(&rows, &Regions::PRODUCT);
            let place = crate::menus::context::place_in_app(&rig.app, &laid, None, WINDOW);
            let shared = (place.outer.intersection(&r)).expect("the menu reaches the box");
            let ys = (shared.y as u32)..(shared.y + shared.height) as u32;
            let xs = (shared.x as u32)..(shared.x + shared.width) as u32;
            let pixels = ys.flat_map(|y| xs.clone().map(move |x| (x, y)));
            let menu: Vec<(f32, f32)> = pixels.map(|(x, y)| (x as f32, y as f32)).collect();
            let drawn = (menu.iter()).filter(|&&p| rig.px(&open, p) != rig.px(&closed, p));
            assert!(drawn.count() >= 20, "{mode:?}: the menu draws there");
            // The box draws there while the menu is closed: the equality below is not vacuous.
            let under = (menu.iter()).filter(|&&p| rig.px(&boxed, p) != rig.px(&closed, p));
            assert!(under.count() >= 20, "{mode:?}: the box draws there");
            let (o, k) = (place.outer, crate::widgets::list::BLOCK_RADIUS);
            let in_corner = |&(x, y): &(f32, f32)| {
                (x < o.x + k || x >= o.x + o.width - k) && (y < o.y + k || y >= o.y + o.height - k)
            };
            for &p in menu.iter().filter(|p| !in_corner(p)) {
                assert_eq!(
                    rig.px(&s, p),
                    rig.px(&open, p),
                    "{mode:?}: the menu over the box at {p:?}"
                );
            }
        }
    }

    /// The centre of `target`'s press area in `placed`.
    pub(crate) fn centre_of(placed: &PlacedBox, target: Target) -> Point {
        (placed.targets.iter())
            .find(|a| a.target == target)
            .expect("the target")
            .rect()
            .center()
    }

    /// Whether `messages` hold a band-controls message.
    fn panel_message(messages: &[Message]) -> bool {
        messages.iter().any(|m| {
            matches!(
                m,
                Message::PanelButton { .. }
                    | Message::PanelPress { .. }
                    | Message::PanelCancel { .. }
                    | Message::PanelSlopeWheel { .. }
                    | Message::Panel { .. }
            )
        })
    }

    /// Over the band controls the box takes the presses on
    /// its rectangle while it shows. The bypass well lies on the block's delete button, where,
    /// with the box switched off, a click is the band controls' (it deletes band 1, the selected
    /// band); with the box shown, the same click bypasses band 2 through the box (its `Over` on
    /// the press, its `Bypass` on the release) and band 1 stays; a click on the empty point, also
    /// on the block, is only the box's `Over`.
    #[test]
    fn the_box_over_the_band_controls_takes_its_presses() {
        use crate::param_display::Event as BoxEvent;
        theme::load_fonts();
        let two = BandId::new(1).expect("band 2");
        let mut rig = over_the_band_controls(Mode::Dark);
        let placed = rig.placed();
        let (power, empty) = (centre_of(&placed, Target::Power), placed.empty);
        let b = block(&rig);
        assert!(
            b.contains(power) && b.contains(empty),
            "{power:?} {empty:?} on {b:?}"
        );
        // The control: the box switched off, a press there is the band controls'.
        let mut off = over_the_band_controls(Mode::Dark);
        off.app.state_mut().switches.param_box = false;
        let cells = Regions::PRODUCT.panel_cells;
        let on = crate::panel::buttons::hit_in(cells, power, b.x, b.y);
        assert_eq!(on, Some(crate::panel::buttons::PanelButton::Delete));
        let [pressed, released] = off.click(power);
        assert!(
            panel_message(&pressed) || panel_message(&released),
            "the band controls' click: {pressed:?} {released:?}"
        );
        assert!(
            !off.app.state().is_used(BandId::new(0).expect("band 1")),
            "band 1 deleted"
        );
        // The box shown: its own.
        rig.to(power);
        let [press, release] = rig.click(power);
        assert_eq!(press, [Message::ParamDisplay(BoxEvent::Over(two))]);
        assert_eq!(release, [Message::ParamDisplay(BoxEvent::Bypass(two))]);
        let enabled = |rig: &Rig, i: usize| rig.app.state().snapshot.bands[i].params.enabled;
        assert!(
            !enabled(&rig, 1) && enabled(&rig, 0),
            "band 2 bypassed, band 1 not"
        );
        assert!(
            rig.app.state().is_used(BandId::new(0).expect("band 1")),
            "band 1 stays"
        );
        let [press, release] = rig.click(empty);
        assert_eq!(press, [Message::ParamDisplay(BoxEvent::Over(two))]);
        assert!(
            release.is_empty() && !panel_message(&release),
            "{release:?}"
        );
    }

    /// One case of the menus' rule: `open` opens a menu on `rig`; a click on the box's `target`
    /// (its bypass well, or a place the open menu leaves free) then only closes it — what its
    /// press and release published, the band still enabled, no host call, the menu closed, the
    /// box still shown — and the next click on the bypass well bypasses.
    fn only_closes(
        rig: &mut Rig,
        band: usize,
        target: Target,
        open: impl Fn(&mut Rig),
        is_open: fn(&Rig) -> bool,
    ) -> [Vec<Message>; 2] {
        let power = centre_of(&rig.placed(), Target::Power);
        let at = centre_of(&rig.placed(), target);
        open(rig);
        assert!(is_open(rig), "the menu opened");
        assert!(
            rig.app.param_display().is_some_and(|m| m.alpha == 1.0),
            "the box at full strength"
        );
        let calls = rig.mock.calls().len();
        let got = rig.click(at);
        assert!(!is_open(rig), "the press closed the menu");
        assert!(
            rig.app.state().snapshot.bands[band].params.enabled,
            "not bypassed: {got:?}"
        );
        let set: Vec<Call> = rig.mock.calls().split_off(calls);
        assert!(set.is_empty(), "no host call: {set:?}");
        assert!(rig.app.param_display().is_some(), "the box still shows");
        rig.click(power);
        assert!(
            !rig.app.state().snapshot.bands[band].params.enabled,
            "then the well works"
        );
        got
    }

    /// With the
    /// range drop-down, the band menu, the background menu or a slope menu open, a press on the
    /// box only closes the menu — over the plot (BELL1's box; a cut's for its slope menu) and over
    /// the band controls (the box rule's (c) box). The drop-down's and the right-click menus' closing
    /// press publishes their dismiss and the box's `Over` only, its release nothing; the slope
    /// menu takes its own.
    #[test]
    fn a_press_on_the_box_with_a_menu_open_only_closes_it() {
        use crate::menus::range;
        use crate::param_display::Event as BoxEvent;
        theme::load_fonts();
        let range_button = range::Place::new(WINDOW, &Regions::PRODUCT).button.center();
        let open_range = move |rig: &mut Rig| {
            rig.click(range_button);
        };
        let range_open: fn(&Rig) -> bool = |rig| rig.app.range_menu().is_open();
        let context_open: fn(&Rig) -> bool = |rig| rig.app.context_menu().is_open();
        let band_menu = |rig: &mut Rig| {
            let well = centre_of(&rig.placed(), Target::Menu);
            rig.click(well);
        };
        let empty_plot = Point::new(300.0, 420.0);
        let background_menu = move |rig: &mut Rig| {
            rig.to(empty_plot);
            rig.press(Button::Right);
            rig.release(Button::Right);
        };
        let one = BandId::new(0).expect("band 1");
        let over = |b: BandId| Message::ParamDisplay(BoxEvent::Over(b));
        let dismissed = |m: &Message| {
            matches!(
                m,
                Message::RangeMenu(range::Event::Dismiss) | Message::ContextMenu(_)
            )
        };

        // Over the plot: BELL1's box.
        for (case, open, is_open) in [
            ("range", &open_range as &dyn Fn(&mut Rig), range_open),
            ("band menu", &band_menu, context_open),
            ("background menu", &background_menu, context_open),
        ] {
            let mut rig = hovered(bell1(), WINDOW, Mode::Dark, false);
            let [press, release] = only_closes(&mut rig, 0, Target::Power, open, is_open);
            assert_eq!(press.len(), 2, "{case}: {press:?}");
            assert!(
                dismissed(&press[0]) && press[1] == over(one),
                "{case}: {press:?}"
            );
            assert!(release.is_empty(), "{case}: {release:?}");
        }
        // A slope menu from a cut's box: the menu takes the press itself. (the
        // menu opens under the slope value, over the bypass well — the place 1 — so the
        // press is on the slope value, which it leaves free.)
        let mut rig = hovered(b1::cut_126(), WINDOW, Mode::Dark, false);
        let slope = centre_of(&rig.placed(), Target::UpDown);
        let open_slope = move |rig: &mut Rig| {
            rig.click(slope);
        };
        let slope_open: fn(&Rig) -> bool = |rig| rig.app.menus().kind().is_some();
        let value = Target::Value(crate::param_display::Field::Slope);
        let [press, _] = only_closes(&mut rig, 0, value, open_slope, slope_open);
        assert!(
            !press.iter().any(|m| matches!(m, Message::ParamDisplay(_))),
            "{press:?}"
        );

        // Over the band controls: band 2's box, its bypass well on the block.
        let two = BandId::new(1).expect("band 2");
        for (case, open, is_open) in [
            ("range", &open_range as &dyn Fn(&mut Rig), range_open),
            ("band menu", &band_menu, context_open),
        ] {
            let mut rig = over_the_band_controls(Mode::Dark);
            assert!(block(&rig).contains(centre_of(&rig.placed(), Target::Power)));
            let [press, release] = only_closes(&mut rig, 1, Target::Power, open, is_open);
            assert!(
                !panel_message(&press) && !panel_message(&release),
                "{case}: {press:?}"
            );
            assert_eq!(press.len(), 2, "{case}: {press:?}");
            assert!(
                dismissed(&press[0]) && press[1] == over(two),
                "{case}: {press:?}"
            );
            assert!(release.is_empty(), "{case}: {release:?}");
        }
    }

    /// The Escape key as the shell sends it.
    pub(crate) fn escape() -> Event {
        use iced::keyboard::{self, key};
        let k = keyboard::Key::Named(key::Named::Escape);
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: k.clone(),
            modified_key: k,
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        })
    }

    /// The b2 review's condition 1: with the range
    /// drop-down, the band menu or the background menu open over BELL1's box, the pointer on its
    /// bypass well, Escape closes the menu, so the next press there is the box's own — its `Over`,
    /// its release `Bypass`, band 1 bypassed — whether the press comes in the Escape's batch (the
    /// app's view not rebuilt in between) or in a later one; likewise after a row of the band menu
    /// is chosen (Copy: the clipboard only) and the pointer goes on to the well before the view
    /// is rebuilt. A press the menu's layer does not send on as a closing one is not one.
    #[test]
    fn a_press_after_the_menu_closed_in_the_same_batch_is_the_boxs() {
        use crate::menus::context::{Laid, Place, items};
        use crate::menus::range;
        use crate::param_display::Event as BoxEvent;
        theme::load_fonts();
        let one = BandId::new(0).expect("band 1");
        let range_button = range::Place::new(WINDOW, &Regions::PRODUCT).button.center();
        let open_range = move |rig: &mut Rig| {
            rig.click(range_button);
        };
        let band_menu = |rig: &mut Rig| {
            let well = centre_of(&rig.placed(), Target::Menu);
            rig.click(well);
        };
        let empty_plot = Point::new(300.0, 420.0);
        let background_menu = move |rig: &mut Rig| {
            rig.to(empty_plot);
            rig.press(Button::Right);
            rig.release(Button::Right);
        };
        let is_open =
            |rig: &Rig| rig.app.range_menu().is_open() || rig.app.context_menu().is_open();
        let boxed = |got: &[Message]| -> Vec<BoxEvent> {
            (got.iter())
                .filter_map(|m| match m {
                    Message::ParamDisplay(e) => Some(*e),
                    _ => None,
                })
                .collect()
        };
        let own = [BoxEvent::Over(one), BoxEvent::Bypass(one)];
        let (press, release) = (
            Event::Mouse(mouse::Event::ButtonPressed(Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(Button::Left)),
        );
        let bypassed = |rig: &Rig| !rig.app.state().snapshot.bands[0].params.enabled;
        // Escape, then a click on the well.
        for (case, open) in [
            ("range", &open_range as &dyn Fn(&mut Rig)),
            ("band menu", &band_menu),
            ("background menu", &background_menu),
        ] {
            for together in [true, false] {
                let mut rig = hovered(bell1(), WINDOW, Mode::Dark, false);
                let power = centre_of(&rig.placed(), Target::Power);
                open(&mut rig);
                rig.to(power);
                assert!(is_open(&rig), "{case}: the menu opened");
                let got = match together {
                    true => rig.batch(&[escape(), press.clone(), release.clone()]),
                    false => [
                        rig.batch(&[escape()]),
                        rig.batch(std::slice::from_ref(&press)),
                        rig.batch(std::slice::from_ref(&release)),
                    ]
                    .concat(),
                };
                let what = format!("{case}, one batch {together}: {got:?}");
                assert!(!is_open(&rig), "{what}: closed");
                assert_eq!(boxed(&got), own, "{what}");
                assert!(bypassed(&rig), "{what}: band 1 bypassed");
            }
        }
        // The band menu's Copy chosen, then a click on the well.
        for together in [true, false] {
            let mut rig = hovered(bell1(), WINDOW, Mode::Dark, false);
            let power = centre_of(&rig.placed(), Target::Power);
            band_menu(&mut rig);
            let open = rig.app.context_menu().current().expect("the band menu");
            let rows = items::rows(rig.app.state(), open.target);
            let laid = Laid::on(&rows, rig.app.regions());
            let place = Place::new(open.at, &laid, None, WINDOW);
            let i = rows.iter().position(|r| r.label() == Some("Copy"));
            let copy = place.rows(&laid)[i.expect("a Copy row")].center();
            rig.to(copy);
            rig.batch(std::slice::from_ref(&press));
            let (at_copy, at_power) = (
                mouse::Cursor::Available(copy),
                mouse::Cursor::Available(power),
            );
            let moved = Event::Mouse(mouse::Event::CursorMoved { position: power });
            let got = match together {
                true => rig.on_one_view(&[
                    (at_copy, std::slice::from_ref(&release)),
                    (at_power, &[moved, press.clone(), release.clone()]),
                ]),
                false => [
                    rig.batch(std::slice::from_ref(&release)),
                    rig.batch(&[moved]),
                    rig.batch(std::slice::from_ref(&press)),
                    rig.batch(std::slice::from_ref(&release)),
                ]
                .concat(),
            };
            let what = format!("Copy, one view {together}: {got:?}");
            let chose = |m: &Message| matches!(m, Message::ContextMenu(_));
            assert!(got.iter().any(chose), "{what}: chosen");
            assert!(!is_open(&rig), "{what}: closed");
            // The move onto the well may give the box's `Over` too; the click gives `own`.
            let b = boxed(&got);
            let (moved, clicked) = b.split_at(b.len().saturating_sub(2));
            assert_eq!(clicked, own, "{what}");
            assert!(moved.iter().all(|e| *e == own[0]), "{what}");
            assert!(bypassed(&rig), "{what}: band 1 bypassed");
        }
    }

    /// The menus' rule on the box layer alone (`draw::ParamDisplay` with the menus' per-press
    /// cells), one event at a time: a press a menu layer marked closing (either cell set) is the
    /// box's `Over`, captured with its release; a press neither marked (the layers' value for a
    /// press after the menu closed, or a right press under a right-click menu) is the box's own;
    /// the cells are read, never spent — a second press with a cell still set is closing again;
    /// the box under the shields (no cells) is always its own.
    #[test]
    fn the_menus_rule_on_the_box_layers_cells() {
        use std::cell::Cell;
        use std::rc::Rc;

        use iced::widget::canvas::Program;
        use iced::{Rectangle, event};

        use crate::menus::range::Passed;
        use crate::param_display::Event as BoxEvent;
        theme::load_fonts();
        let m = model(&Regions::PRODUCT, bell1());
        let placed = geometry(&m, WINDOW);
        let power = centre_of(&placed, Target::Power);
        let band = m.band;
        let (range_cell, context_cell) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(false)));
        // The analyzer lists' cell, never marked here (`smoke_tests::analyzer_panel` presses
        // with a list open).
        let list_cell = Rc::new(Cell::new(false));
        let cells = Some((
            Passed::new(&range_cell),
            Passed::new(&context_cell),
            Passed::new(&list_cell),
        ));
        // The cells as the layers leave them for every press: (range, context).
        let run = |menus: &Option<crate::param_display::MenuCells>,
                   marks: (bool, bool),
                   events: &[mouse::Event]| {
            range_cell.set(marks.0);
            context_cell.set(marks.1);
            let program = draw::ParamDisplay(Some(m), menus.clone(), None);
            let mut state = draw::DrawState::default();
            let cursor = mouse::Cursor::Available(power);
            let bounds = Rectangle::with_size(WINDOW);
            (events.iter())
                .map(|e| {
                    let action = program.update(&mut state, &Event::Mouse(*e), bounds, cursor);
                    action.map_or((None, false), |a| {
                        let (message, _, status) = a.into_inner();
                        let e = message.and_then(|m| match m {
                            Message::ParamDisplay(e) => Some(e),
                            _ => None,
                        });
                        (e, status == event::Status::Captured)
                    })
                })
                .collect::<Vec<_>>()
        };
        let (l, r) = (Button::Left, Button::Right);
        let click = |b| {
            [
                mouse::Event::ButtonPressed(b),
                mouse::Event::ButtonReleased(b),
            ]
        };
        let twice = [click(l), click(l)].concat();
        let over = (Some(BoxEvent::Over(band)), true);
        let bypass = (Some(BoxEvent::Bypass(band)), true);
        let swallowed = (None, true);
        let closing = [over, swallowed, over, swallowed];
        let own = [over, bypass, over, bypass];
        assert_eq!(run(&cells, (true, false), &twice), closing, "range");
        assert_eq!(run(&cells, (false, true), &twice), closing, "context");
        assert_eq!(run(&cells, (true, true), &twice), closing, "both");
        assert_eq!(run(&cells, (false, false), &twice), own, "neither");
        // The right-click menus' layer never marks a right press: the box's own right click.
        let (right, own_right) = (
            run(&cells, (false, false), &click(r)),
            run(&None, (false, false), &click(r)),
        );
        assert_eq!(right, own_right, "a right press the layer left unmarked");
        assert_eq!(run(&None, (true, true), &twice), own, "under the shields");
    }

    /// Part b2's review renders beside the hashed scenes (not hashed, not committed), each in
    /// the dark and the light mode: BELL1's box over the plot, a cut's, a lone selected band's box
    /// over its own band controls, the box rule's (c) box over another band's controls, the band menu
    /// open over BELL1's box, and BELL1 at 920 × 384 and 1400 × 800. Writes
    /// `<dir>/b2-<case>-<mode>.png` for the directory in `BOX_RENDERS`; run by hand with
    /// `--ignored`.
    #[cfg(feature = "render")]
    #[test]
    #[ignore = "writes review renders to $BOX_RENDERS"]
    fn box_b2_review_renders() {
        use crate::scenes::render::{self, Rendered};
        let dir = std::env::var("BOX_RENDERS").expect("BOX_RENDERS names the output directory");
        let dir = std::path::Path::new(&dir);
        theme::load_fonts();
        let layout = crate::graph::layout::Layout::new(
            WINDOW,
            &Regions::PRODUCT,
            DisplayRange::Db12,
            FreqView::full(),
        );
        // A lone band whose node lies under its own band controls (x 575.5, row 600), selected.
        let lone = BandParams {
            freq_hz: layout.freq_of_x(575.5),
            gain_db: layout.db_of_y(600.0),
            ..bell1()
        };
        let one = BandId::new(0).expect("band 1");
        for (mode, tag) in [(Mode::Dark, "dark"), (Mode::Light, "light")] {
            let mut shots: Vec<(&str, Rig)> = vec![
                ("gain", hovered(bell1(), WINDOW, mode, false)),
                ("cut", hovered(b1::cut_126(), WINDOW, mode, false)),
                (
                    "gain-920x384",
                    hovered(bell1(), Size::new(920.0, 384.0), mode, false),
                ),
                (
                    "gain-1400x800",
                    hovered(bell1(), Size::new(1400.0, 800.0), mode, false),
                ),
                ("over-controls-several", over_the_band_controls(mode)),
            ];
            let mut alone = Rig::product(one_band(lone), WINDOW, mode);
            alone.app.state_mut().select_only(one);
            alone.app.state_mut().hover = Some(crate::model::Hover::band(one));
            let empty = alone.placed().empty;
            alone.to(empty);
            shots.push(("over-controls-one", alone));
            let mut menu = hovered(bell1(), WINDOW, mode, false);
            let well = centre_of(&menu.placed(), Target::Menu);
            menu.click(well);
            assert!(menu.app.context_menu().is_open(), "the band menu");
            shots.push(("menu-over-box", menu));
            for (case, mut rig) in shots {
                let r = rig.placed().rect();
                let (width, height) = (rig.size.width as u32, rig.size.height as u32);
                let rgba = rig.frame();
                let png = render::encode_png(&Rendered {
                    width,
                    height,
                    rgba,
                })
                .expect("encoded");
                render::write_png(&dir.join(format!("b2-{case}-{tag}.png")), &png)
                    .expect("written");
                let rect = format!("{} {} {} {}\n", r.x, r.y, r.width, r.height);
                std::fs::write(dir.join(format!("b2-{case}.txt")), rect).expect("written");
            }
        }
    }
}

/// Part b3 — while things move, the slope menu's places (the box rule's "While things move", the menu places' box
/// half). Expected values are the clauses' numbers; the menu's height
/// h_m and width are the slope menu's as built (`menus::frame_on` on the product), read
/// as inputs.
mod b3 {
    use iced::Rectangle;
    use iced::mouse::Button;

    use super::b2::{Rig, centre_of, escape, hovered};
    use super::*;
    use crate::app::Message;
    use crate::graph::layout::Layout;
    use crate::menus::{self, BoxAnchor, FromBox, MenuBox, MenuKind};
    use crate::param_display::Field;
    use crate::param_display::placement::{self};
    use crate::theme::{self, Mode};

    const SMALL: Size = Size::new(920.0, 384.0);
    /// A point of the empty plot at 1187 × 712, away from BELL1's node and both its boxes.
    const AWAY: Point = Point::new(200.0, 250.0);

    /// The product's slope menu frame for a band with `params`.
    fn frame(params: &BandParams) -> MenuBox {
        let rows = menus::rows(MenuKind::Slope, params).expect("a slope menu");
        menus::frame_on(MenuKind::Slope, rows.len(), &Regions::PRODUCT)
    }

    /// The menu's extent at `origin`: left, top, right and bottom edges (the edge after the last
    /// column / row).
    fn extent(f: MenuBox, origin: Point) -> (f32, f32, f32, f32) {
        let b = f.outline_box();
        (
            origin.x + b.dx.0,
            origin.y + b.dy.0,
            origin.x + b.dx.1 + 1.0,
            origin.y + b.dy.1 + 1.0,
        )
    }

    /// The menu's width and height (h_m).
    fn size_of(f: MenuBox) -> (f32, f32) {
        let b = f.outline_box();
        (b.dx.1 - b.dx.0 + 1.0, b.dy.1 - b.dy.0 + 1.0)
    }

    /// The box a cut's slope menu opens from: its rectangle and the slope value's right edge.
    fn from_box(placed: &PlacedBox) -> FromBox {
        match placed.slope_from() {
            Some(BoxAnchor::Places(from)) => from,
            other => panic!("the three places: {other:?}"),
        }
    }

    /// A w × 54 box at (x0, top) for the places, its slope value right-aligned to w − 6.
    fn a_box(x0: f32, top: f32, w: f32) -> FromBox {
        FromBox {
            rect: Rectangle::new(Point::new(x0, top), Size::new(w, 54.0)),
            value_right: x0 + w - 6.0,
        }
    }

    /// A Low Cut at `hz` and 12 dB/oct whose node lies on row `y` of a `size` window (its Q
    /// raises the node: `graph::geometry::node_db`).
    fn cut_at(hz: f64, y: f32, size: Size) -> BandParams {
        let layout = Layout::new(
            size,
            &Regions::PRODUCT,
            DisplayRange::Db12,
            FreqView::full(),
        );
        let db = layout.db_of_y(f64::from(y)).max(0.0);
        let q = 10f64.powf(db / crate::graph::geometry::GAINLESS_Q_DB_PER_DECADE);
        let p = BandParams {
            q,
            ..b1::band(Shape::LowCut, hz, 0.0, 12.0)
        };
        let node = crate::graph::geometry::node_pos(&p, &layout);
        assert!((node.y - f64::from(y)).abs() < 0.01, "node {node:?}");
        p
    }

    /// From the box's slope value the first that fits — 1 down (right edge
    /// at box x w − 6, top = box top + 18, while bottom ≤ H − 4), 2 up (bottom = box top + 1,
    /// while top ≥ 4), 3 beside (left = box right + 17, or right edge = box left − 4 when the
    /// menu with its row tooltip, 8 + 92 px, would pass W − 4; top level with the box's top,
    /// moved up only as far as H − 4 needs). At 1187 × 712 a cut's box opens it in place 1; at
    /// 384 in place 3 for box tops in (H − 22 − h_m, h_m + 3) (the clause's 120 … 245 for
    /// its 120 × 243 menu, 11 rows — the layout's size); the drag tab rule: its left
    /// edge ≥ 19 (the dragged tab inside).
    #[test]
    fn box_slope_menu_places() {
        theme::load_fonts();
        let cut = b1::cut_126();
        let f = frame(&cut);
        let (w_m, h_m) = size_of(f);
        assert_eq!(
            (w_m, h_m, f.rows),
            (120.0, 243.0, 11),
            "the layout's size (120 × (21 · 11 + 12))"
        );
        // At 712: a cut's box, place 1, from the slope value's right edge (w − 6: 120 at w 126).
        let placed = b1::product(cut, WINDOW);
        let r = placed.rect();
        assert_eq!(r.width, 126.0);
        let from = from_box(&placed);
        assert_eq!((from.rect, from.value_right), (r, r.x + 120.0));
        let (left, top, right, bottom) = extent(f, f.from_box(from, WINDOW));
        assert_eq!((right, top), (r.x + 120.0, r.y + 18.0), "place 1");
        assert_eq!((right - left, bottom - top), (w_m, h_m), "as built");
        assert!(bottom <= WINDOW.height - 4.0);

        // Place 1 while box top ≤ H − 22 − h_m; then place 2 while box top ≥ h_m + 3; else 3.
        let tall = Size::new(1187.0, 2.0 * h_m + 60.0);
        let last_down = tall.height - 22.0 - h_m;
        let at = |b: FromBox, size: Size| extent(f, f.from_box(b, size));
        let b = a_box(500.0, last_down, 126.0);
        assert_eq!(at(b, tall).1, last_down + 18.0, "place 1 at its last top");
        let b = a_box(500.0, last_down + 1.0, 126.0);
        let (_, top, right, bottom) = at(b, tall);
        assert!(last_down + 1.0 >= h_m + 3.0, "place 2 fits there");
        assert_eq!((right, bottom), (500.0 + 120.0, last_down + 2.0), "place 2");
        assert_eq!(top, last_down + 2.0 - h_m);

        // At 384: place 3 for every box top between the two.
        let (first, last) = (SMALL.height - 22.0 - h_m + 1.0, h_m + 2.0);
        assert_eq!((first, last), (120.0, 245.0), "H − 22 − h_m + 1 … h_m + 2");
        assert_eq!(at(a_box(400.0, first - 1.0, 126.0), SMALL).1, first + 17.0);
        for t in [first, (first + last) / 2.0, last] {
            let (left, top, right, bottom) = at(a_box(400.0, t, 126.0), SMALL);
            assert_eq!(
                left,
                400.0 + 126.0 + 17.0,
                "beside, right of the box, top {t}"
            );
            assert_eq!(top, t.min(SMALL.height - 4.0 - h_m), "top {t}");
            assert!(bottom <= SMALL.height - 4.0 && right <= SMALL.width - 4.0);
        }
        // Beside on the box's left once the menu and its tooltip would pass W − 4.
        let room = 17.0 + w_m + 8.0 + 92.0 + 4.0;
        assert_eq!(room, 241.0, "W − 241 for the clause's 120-wide menu");
        let t = first;
        let x0 = SMALL.width - room - 126.0;
        assert_eq!(at(a_box(x0, t, 126.0), SMALL).0, x0 + 126.0 + 17.0);
        let (_, _, right, _) = at(a_box(x0 + 1.0, t, 126.0), SMALL);
        assert_eq!(right, x0 + 1.0 - 4.0, "beside, left of the box");

        // The left edge ≥ 19. At the box's left clamp (x0 10, w 126) the 120-wide menu
        // would start at 10 (the rule alone): moved to 19; a slope value right edge at 104 would
        // start it at −16: moved right to 19, below the value's line.
        let (left, ..) = at(a_box(10.0, 100.0, 126.0), WINDOW);
        assert_eq!(left, 19.0);
        let (left, top, ..) = at(a_box(-16.0, 100.0, 126.0), WINDOW);
        assert_eq!((left, top), (19.0, 118.0), "moved right by 35 px");
    }

    /// The box inside the limits (columns 10 … W − 61, rows 50 … H − 21) and its
    /// slope menu ≥ 4 px inside the window, its left edge ≥ 19 (the dragged tab 15 px left of it
    /// inside too), never over the slope value it opens from — for cut boxes over the plot at
    /// four window sizes, every frequency band and node height.
    #[test]
    fn box_and_its_menu_inside() {
        theme::load_fonts();
        for size in [
            SMALL,
            WINDOW,
            Size::new(920.0, 712.0),
            Size::new(1400.0, 800.0),
        ] {
            let layout = Layout::new(
                size,
                &Regions::PRODUCT,
                DisplayRange::Db12,
                FreqView::full(),
            );
            let top_row = layout.y_of_db(13.2) as f32;
            let zero = layout.y_of_db(0.0) as f32;
            for hz in [20.0, 45.0, 200.0, 1000.0, 5000.0, 12000.0, 20000.0] {
                for k in 0..=8 {
                    let y = zero - (zero - top_row) * k as f32 / 8.0;
                    let p = cut_at(hz, y, size);
                    let placed = b1::product(p, size);
                    let pl = placed.placement;
                    let what = format!("{size:?} {hz} Hz y_n {y}");
                    assert!(pl.x0 >= 10.0 && pl.right() <= size.width - 61.0, "{what}");
                    assert!(
                        pl.top >= 50.0 && pl.bottom() <= size.height - 21.0,
                        "{what}"
                    );
                    let f = frame(&p);
                    let origin = f.from_box(from_box(&placed), size);
                    let (left, top, right, bottom) = extent(f, origin);
                    assert!(left - 15.0 >= 4.0 && top >= 4.0, "{what}: {left} {top}");
                    assert!(
                        right <= size.width - 4.0 && bottom <= size.height - 4.0,
                        "{what}: {right} {bottom}"
                    );
                    let value = area(&placed, Target::Value(Field::Slope));
                    let apart = value.x.1 <= left
                        || value.x.0 >= right
                        || value.y.1 <= top
                        || value.y.0 >= bottom;
                    assert!(apart, "{what}: the menu over its value");
                }
            }
        }
    }

    /// The small window at 920 × 384 (the table, the places): a cut node at 122.5 ≤ y_n <
    /// 135.5 has its box above (neither side fits), rows round(y_n − 20) − 53 …; a node at
    /// 99.5 ≤ y_n < 122.5 its box below, top round(y_n + 20) (120 … 142); the slope menu at the
    /// first of the places that fits — beside the box for a box top past H − 22 − h_m.
    #[test]
    fn box_at_920_384() {
        theme::load_fonts();
        let f = frame(&b1::cut_126());
        let (_, h_m) = size_of(f);
        for y in [122.5, 130.0, 135.0] {
            let placed = b1::product(cut_at(1000.0, y, SMALL), SMALL);
            let pl = placed.placement;
            let top = (y - 20.0f32).round() - 53.0;
            assert_eq!((pl.side, pl.top), (Side::Above, top), "y_n {y}: above");
            let (_, menu_top, ..) = extent(f, f.from_box(from_box(&placed), SMALL));
            assert_eq!(
                menu_top,
                top + 18.0,
                "y_n {y}: place 1 (top ≤ H − 22 − h_m)"
            );
        }
        let mut beside = 0;
        for y in [99.5, 110.0, 118.0, 122.0] {
            let placed = b1::product(cut_at(1000.0, y, SMALL), SMALL);
            let pl = placed.placement;
            let top = (y + 20.0f32).round();
            assert_eq!((pl.side, pl.top), (Side::Below, top), "y_n {y}: below");
            let (left, menu_top, ..) = extent(f, f.from_box(from_box(&placed), SMALL));
            if top > SMALL.height - 22.0 - h_m {
                let r = placed.rect();
                assert_eq!(left, r.x + r.width + 17.0, "y_n {y}: beside the box");
                assert_eq!(menu_top, top.min(SMALL.height - 4.0 - h_m));
                beside += 1;
            } else {
                assert_eq!(menu_top, top + 18.0, "y_n {y}: place 1");
            }
        }
        assert!(beside > 0, "some box below opens it beside");
    }

    /// Covers nothing, through the box rule (h 54, w 126 and 137): at H 712, 500, 420 and 384 the box never
    /// covers the node and its reach (10.76 px), the ghost point (29 – 30 px right of the
    /// node, 2 below) and its pointer (9 below that), the points on row y_n + 13, the top
    /// bar (top row ≥ 50), the analyzer's labels (last column ≤ W − 61), the label strip (last row
    /// ≤ H − 21), and from below the −range row's band (a box below ends ≥ 32 rows above the
    /// band controls at H − 157) — for nodes across the plot from +13.2 to −13.2 dB.
    #[test]
    fn box_covers_nothing_verified() {
        for h in [712.0, 500.0, 420.0, 384.0] {
            let size = Size::new(1187.0, h);
            let range = DisplayRange::Db12;
            let layout = Layout::new(size, &Regions::PRODUCT, range, FreqView::full());
            let limits = draw::limits(&layout, range);
            let (y_hi, y_lo) = (layout.y_of_db(13.2) as f32, layout.y_of_db(-13.2) as f32);
            let span = limits.plot_right - limits.plot_left;
            for w in [126.0, 137.0] {
                for i in 0..=40 {
                    let x = limits.plot_left + span * i as f32 / 40.0;
                    for j in 0..=60 {
                        let y = y_hi + (y_lo - y_hi) * j as f32 / 60.0;
                        let p = placement::place(x, y, w, 54.0, 8.0, limits);
                        let (l, r, t, b) = (p.x0, p.x0 + p.w, p.top, p.top + p.h);
                        let what = format!("H {h} w {w} node ({x}, {y}): {p:?}");
                        let inside = |px: f32, py: f32| px >= l && px < r && py >= t && py < b;
                        let dx = (l - x).max(x - r).max(0.0);
                        let dy = (t - y).max(y - b).max(0.0);
                        assert!(dx.hypot(dy) > 10.76, "{what}: the reach");
                        for gx in [x + 29.0, x + 30.0] {
                            assert!(!inside(gx, y + 2.0), "{what}: the ghost");
                            assert!(!inside(gx, y + 11.0), "{what}: its pointer");
                        }
                        assert!(
                            !(t..b).contains(&(y + 13.0)),
                            "{what}: the node's reach row"
                        );
                        assert!(p.top >= 50.0, "{what}: the top bar");
                        assert!(p.right() <= 1187.0 - 61.0, "{what}: the labels");
                        assert!(p.bottom() <= h - 21.0, "{what}: the label strip");
                        if p.side == Side::Below {
                            assert!(p.bottom() <= h - 157.0 - 32.0, "{what}: from below");
                        }
                    }
                }
            }
        }
    }

    /// Whether `rig`'s frame draws the box at `at`: its pixel there differs from the same moment
    /// drawn with the box switched off.
    fn drawn(rig: &mut Rig, at: Point) -> bool {
        let (img, bare) = (rig.frame(), rig.frame_without_the_box());
        let p = (at.x.floor(), at.y.floor());
        rig.px(&img, p) != rig.px(&bare, p)
    }

    /// A press on BELL1's gain value, then a drag of the pointer down in 4 px steps until the
    /// gain is below −2 dB (its node under the 0 dB row, its box by the rule below it).
    fn drag_gain_down(rig: &mut Rig) {
        let at = centre_of(&rig.placed(), Target::Value(Field::Gain));
        rig.to(at);
        rig.press(Button::Left);
        for k in 1..=200 {
            if rig.app.state().snapshot.bands[0].params.gain_db < -2.0 {
                return;
            }
            rig.to(Point::new(at.x, at.y + 4.0 * k as f32));
        }
        panic!("the gain did not follow the drag");
    }

    /// The box rule's "While things move": BELL1's box stays where it was at the
    /// press while its gain value is dragged — drawn there, the rule's new place empty — and is
    /// placed by the rule again at the release; the same while its solo is held and its band
    /// changes. During a dot drag it follows its node on every frame. A held box that grew is
    /// moved left only as far as the right clamp needs.
    #[test]
    fn held_while_its_value_is_dragged() {
        theme::load_fonts();
        let mut rig = hovered(bell1(), WINDOW, Mode::Dark, false);
        let at_press = rig.placed();
        let r = at_press.rect();
        assert_eq!((r.x, r.y), (602.0, 117.0), "BELL1");
        drag_gain_down(&mut rig);
        let rule = rig.placed();
        let moved = rule.rect();
        assert!(moved.y > r.y + 54.0, "the rule moves it: {moved:?}");
        assert!(moved.y + moved.height < WINDOW.height, "{moved:?}");
        assert!(drawn(&mut rig, at_press.empty), "held where it was");
        assert!(!drawn(&mut rig, rule.empty), "not at the rule's place");
        rig.release(Button::Left);
        // The box left the pointer behind: the pointer goes on, over the empty plot.
        rig.to(AWAY);
        assert!(
            drawn(&mut rig, rule.empty),
            "placed by the rule at the release"
        );
        assert!(
            !drawn(&mut rig, at_press.empty),
            "gone from the press's place"
        );

        // The solo held: a change of the band (a host's) does not move the box.
        let mut rig = hovered(bell1(), WINDOW, Mode::Dark, false);
        let at_press = rig.placed();
        rig.to(centre_of(&at_press, Target::Solo));
        rig.press(Button::Left);
        rig.app.state_mut().snapshot.bands[0].params.gain_db = -6.0;
        let rule = rig.placed();
        assert!(rule.rect().y > r.y + 54.0, "{:?}", rule.rect());
        assert!(drawn(&mut rig, at_press.empty), "held under the solo");
        assert!(!drawn(&mut rig, rule.empty));
        rig.release(Button::Left);
        rig.to(AWAY);
        let rule = rig.placed();
        assert!(
            drawn(&mut rig, rule.empty),
            "placed by the rule at the release"
        );

        // A dot drag is not the box's press: the box follows its node on every frame (the b3
        // review's probe: 16 steps of 4 px down take it from row 117 to row 181, drawn there).
        let mut rig = hovered(bell1(), WINDOW, Mode::Dark, false);
        let at_press = rig.placed();
        let layout = Layout::new(
            WINDOW,
            &Regions::PRODUCT,
            DisplayRange::Db12,
            FreqView::full(),
        );
        let node = crate::graph::geometry::node_pos(&bell1(), &layout);
        let node = Point::new(node.x as f32, node.y as f32);
        rig.to(node);
        rig.press(Button::Left);
        let mut top = at_press.rect().y;
        for k in 1..=16 {
            rig.to(Point::new(node.x, node.y + 4.0 * k as f32));
            let now = rig.placed();
            assert!(now.rect().y >= top, "step {k}: follows the node down");
            top = now.rect().y;
            assert!(
                drawn(&mut rig, now.empty),
                "step {k}: drawn where the rule puts it"
            );
        }
        assert_eq!(top, 181.0, "row 117 → 181");
        assert!(
            !drawn(&mut rig, at_press.empty),
            "not held at the press's place"
        );
        rig.release(Button::Left);
    }

    /// The product rig with a cut's box shown (20 kHz, 12 dB/oct: w 126, clamped right).
    fn cut_rig() -> Rig {
        hovered(b1::cut_126(), WINDOW, Mode::Dark, false)
    }

    /// The slope menu on the product: a click on the slope value or on either of the slope
    /// control's two rectangles opens the band's slope menu at the place (place 1 at 712:
    /// right edge at box x w − 6, top = box top + 18), its current row marked, nothing changed (no
    /// host call, the band and the selection as they were); Escape closes it. With it open, a
    /// press on the box only closes it and its release on the slope value chooses
    /// nothing and opens nothing.
    #[test]
    fn the_slope_menu_from_the_box() {
        theme::load_fonts();
        let one = BandId::new(0).expect("band 1");
        let placed = cut_rig().placed();
        let r = placed.rect();
        let value = centre_of(&placed, Target::Value(Field::Slope));
        let updown: Vec<Point> = (placed.targets.iter())
            .filter(|a| a.target == Target::UpDown)
            .map(|a| a.rect().center())
            .collect();
        assert_eq!(updown.len(), 2, "two press rectangles");
        for click in [value, updown[0], updown[1]] {
            let mut rig = cut_rig();
            let state = |rig: &Rig| {
                let s = rig.app.state();
                (s.snapshot.bands[0], s.selection.clone())
            };
            let before = state(&rig);
            let calls = rig.mock.calls().len();
            rig.click(click);
            let menus = rig.app.menus();
            let open = menus.open().expect("the slope menu");
            assert_eq!((open.kind, open.band), (MenuKind::Slope, one), "{click:?}");
            let m = menus::Model::of(rig.app.state(), &Regions::PRODUCT, menus).expect("shown");
            let place = m.place(WINDOW).expect("placed");
            let (_, top, right, _) = extent(m.frame(), place.origin);
            assert_eq!(
                (right, top),
                (r.x + 120.0, r.y + 18.0),
                "{click:?}: place 1"
            );
            let current: Vec<_> = m.rows.iter().filter(|row| row.current).collect();
            assert_eq!(current.len(), 1, "its current row marked");
            let twelve = sauceeq_dsp::band::Slope::DbPerOct(12.0);
            assert_eq!(current[0].item, menus::Item::Slope(twelve));
            assert_eq!(state(&rig), before, "{click:?}: nothing changed");
            assert_eq!(rig.mock.calls().len(), calls, "{click:?}: no host call");
            rig.batch(&[escape()]);
            assert_eq!(rig.app.menus().open(), None, "{click:?}: Escape closes it");
        }

        // Open, a click on the slope value (not under the menu: its line ends above box y 18)
        // only closes it; its release opens nothing and chooses nothing.
        let mut rig = cut_rig();
        rig.click(value);
        assert!(rig.app.menus().open().is_some());
        let slope = rig.app.state().snapshot.bands[0].params.slope;
        let calls = rig.mock.calls().len();
        // A separate click, not the second of a double-click (which opens the slope's field).
        crate::smoke_tests::past_double_click_window();
        let [press, release] = rig.click(value);
        assert_eq!(
            rig.app.menus().open(),
            None,
            "closed: {press:?} {release:?}"
        );
        let boxed = |m: &[Message]| m.iter().any(|m| matches!(m, Message::ParamDisplay(_)));
        assert!(!boxed(&press) && !boxed(&release), "{press:?} {release:?}");
        assert_eq!(rig.app.state().snapshot.bands[0].params.slope, slope);
        assert_eq!(rig.mock.calls().len(), calls, "no host call");
        rig.click(value);
        assert!(rig.app.menus().open().is_some(), "the next click opens it");
    }

    /// The b3 review's minor (c): the window resized and the box's slope value clicked before the
    /// app hears of the new size (its resize message comes a poll tick later, and a move on the
    /// box is the box's, so no display event brings the size): the slope menu opens at the menu places'
    /// place 1 for the box as the canvas placed it in the new size — right edge at box x w − 6,
    /// top at box top + 18.
    #[test]
    fn the_slope_menu_from_a_box_in_a_resized_window() {
        theme::load_fonts();
        let big = Size::new(1400.0, 800.0);
        let mut rig = cut_rig();
        let before = rig.placed().rect();
        rig.resize_view(big);
        let placed = rig.placed();
        let r = placed.rect();
        assert_ne!(
            (r.x, r.y),
            (before.x, before.y),
            "the box moved with the window"
        );
        let [press, _] = rig.click(centre_of(&placed, Target::Value(Field::Slope)));
        assert!(
            press.iter().all(|m| !matches!(m, Message::Resized(_))),
            "no size reached the app: {press:?}"
        );
        let menus = rig.app.menus();
        assert!(menus.open().is_some(), "the slope menu: {press:?}");
        let m = menus::Model::of(rig.app.state(), &Regions::PRODUCT, menus).expect("shown");
        let place = m.place(big).expect("placed");
        let (_, top, right, _) = extent(m.frame(), place.origin);
        assert_eq!((right, top), (r.x + r.width - 6.0, r.y + 18.0), "place 1");
    }

    /// The b3 review renders, both modes (`BOX_RENDERS`): a cut's slope menu in place 1 at
    /// 1187 × 712, beside the box at 920 × 384 (a box below its node, top past H − 22 − h_m), and
    /// BELL1's box held during a gain drag. Place 2 cannot arise from a box.
    /// Writes `<dir>/b3-<case>-<mode>.png`; run by hand with `--ignored`.
    #[cfg(feature = "render")]
    #[test]
    #[ignore = "writes review renders to $BOX_RENDERS"]
    fn box_b3_review_renders() {
        use crate::scenes::render::{self, Rendered};
        let dir = std::env::var("BOX_RENDERS").expect("BOX_RENDERS names the output directory");
        let dir = std::path::Path::new(&dir);
        theme::load_fonts();
        for (mode, tag) in [(Mode::Dark, "dark"), (Mode::Light, "light")] {
            let mut shots: Vec<(&str, Size, Rig)> = Vec::new();
            let mut down = hovered(b1::cut_126(), WINDOW, mode, false);
            let value = centre_of(&down.placed(), Target::Value(Field::Slope));
            down.click(value);
            assert!(down.app.menus().open().is_some());
            shots.push(("menu-place1", WINDOW, down));
            let mut beside = hovered(cut_at(1000.0, 118.0, SMALL), SMALL, mode, false);
            let value = centre_of(&beside.placed(), Target::Value(Field::Slope));
            beside.click(value);
            assert!(beside.app.menus().open().is_some());
            shots.push(("menu-beside-920x384", SMALL, beside));
            let mut held = hovered(bell1(), WINDOW, mode, false);
            drag_gain_down(&mut held);
            shots.push(("held-gain-drag", WINDOW, held));
            for (case, size, mut rig) in shots {
                let (width, height) = (size.width as u32, size.height as u32);
                let rgba = rig.frame();
                let png = render::encode_png(&Rendered {
                    width,
                    height,
                    rgba,
                })
                .expect("encoded");
                render::write_png(&dir.join(format!("b3-{case}-{tag}.png")), &png)
                    .expect("written");
            }
        }
    }
}

/// Part c1 — values, `Ctrl`, chip (the
/// A-03, the box type). Expected values are the clauses' numbers and sheet 4d's colours
/// (`--bc-text` `#F2F2F2` / `#1D1524`, `--bc-text-2` `#B1B1B1` / `#5D5469`, `--band-pop-text`
/// `#0B0B0B` / `#1D1524`, the pops `--band-1-pop` `#5B8CFF`, `--band-3-pop` `#2FD27A`,
/// `--band-8-pop` `#B6EE3C`), written out; pixels are read on the product's frame, the box found
/// through `param_display::geometry` (`Rig::placed`).
mod c1 {
    use iced::Font;
    use iced::font::{Family, Weight};

    use super::b2::{Rig, hovered};
    use super::*;
    use crate::backend::{BandSlot, EqSnapshot};
    use crate::bar::draw::advance;
    use crate::graph::geometry::node_pos;
    use crate::graph::layout::Layout;
    use crate::param_display::constants as k;
    use crate::param_display::layout::{Anchor, Field, Role};
    use crate::param_display::rows3::CELLS;
    use crate::regions::BoxInterior;
    use crate::theme::{self, Mode};

    /// A pixel counts as ink when it differs from its ground by more than this on a channel.
    pub(super) const INK_LEVELS: i32 = 8;

    /// An 8-bit colour.
    type Rgb = [i32; 3];

    /// `--bc-text`, `--bc-text-2` and `--band-pop-text` in each mode (sheet 4d), 8-bit.
    const TEXTS: [(Mode, Rgb, Rgb, Rgb); 2] = [
        (
            Mode::Dark,
            [0xF2, 0xF2, 0xF2],
            [0xB1, 0xB1, 0xB1],
            [0x0B, 0x0B, 0x0B],
        ),
        (
            Mode::Light,
            [0x1D, 0x15, 0x24],
            [0x5D, 0x54, 0x69],
            [0x1D, 0x15, 0x24],
        ),
    ];

    /// `--band-1-pop` (bands 1, 9, 17), `--band-3-pop`, `--band-8-pop` (bands 8, 16, 24): the
    /// same in both modes.
    const POP_1: [i32; 3] = [0x5B, 0x8C, 0xFF];
    const POP_3: [i32; 3] = [0x2F, 0xD2, 0x7A];
    const POP_8: [i32; 3] = [0xB6, 0xEE, 0x3C];

    /// One ink pixel: its column, row and colour.
    pub(super) type Ink = (i32, i32, [i32; 3]);

    /// The ink pixels of `img` (a `rig` frame) in columns `xs` and rows `ys` (whole px,
    /// half-open): each pixel more than [`INK_LEVELS`] from `ground` on a channel.
    pub(super) fn ink(
        rig: &Rig,
        img: &[u8],
        xs: (i32, i32),
        ys: (i32, i32),
        ground: [i32; 3],
    ) -> Vec<Ink> {
        let mut out = Vec::new();
        for y in ys.0..ys.1 {
            for x in xs.0..xs.1 {
                let c = rig.px(img, (x as f32, y as f32));
                if (0..3).any(|i| (c[i] - ground[i]).abs() > INK_LEVELS) {
                    out.push((x, y, c));
                }
            }
        }
        out
    }

    /// How far `c` lies from `ground` toward `colour` (0 … 1 for a coverage mix), on the channel
    /// where the two differ most, and how far off that line it is (levels, worst channel).
    pub(super) fn mix(c: [i32; 3], ground: [i32; 3], colour: [i32; 3]) -> (f32, f32) {
        let i = (0..3)
            .max_by_key(|&i| (colour[i] - ground[i]).abs())
            .expect("three channels");
        let t = (c[i] - ground[i]) as f32 / (colour[i] - ground[i]) as f32;
        let off = (0..3)
            .map(|j| (c[j] as f32 - (ground[j] as f32 + t * (colour[j] - ground[j]) as f32)).abs())
            .fold(0.0, f32::max);
        (t, off)
    }

    /// Every pixel of `inks` is a coverage mix of `ground` and `colour` (t ≤ 1.03, within 4
    /// levels of the line) and the strongest has t ≥ `full`: the text is drawn in `colour`.
    pub(super) fn drawn_in(
        inks: &[Ink],
        ground: [i32; 3],
        colour: [i32; 3],
        full: f32,
        what: &str,
    ) {
        assert!(!inks.is_empty(), "{what}: ink");
        let mut strongest: f32 = 0.0;
        for &(x, y, c) in inks {
            let (t, off) = mix(c, ground, colour);
            assert!(
                t <= 1.03 && off <= 4.0,
                "{what}: ({x}, {y}) {c:?} is no mix of {ground:?} and {colour:?} (t {t}, off {off})"
            );
            strongest = strongest.max(t);
        }
        assert!(strongest >= full, "{what}: strongest t {strongest}");
    }

    /// The columns and rows `inks` take: (first, last) of each.
    pub(super) fn extent(inks: &[Ink]) -> ((i32, i32), (i32, i32)) {
        let xs = inks.iter().map(|i| i.0);
        let ys = inks.iter().map(|i| i.1);
        let x = (xs.clone().min().expect("ink"), xs.max().expect("ink"));
        let y = (ys.clone().min().expect("ink"), ys.max().expect("ink"));
        (x, y)
    }

    /// The product rig with `bands` (0-based index, params) in a 1187 × 712 window in `mode`,
    /// `selected` selected, the pointer on band `hover`'s dot.
    pub(super) fn shown(
        bands: &[(usize, BandParams)],
        hover: usize,
        selected: &[usize],
        mode: Mode,
    ) -> Rig {
        let mut snapshot = EqSnapshot::default();
        for &(i, params) in bands {
            snapshot.bands[i] = BandSlot {
                used: true,
                params,
                solo: false,
            };
        }
        let mut rig = Rig::product(snapshot, WINDOW, mode);
        for &i in selected {
            rig.app
                .state_mut()
                .toggle_select(BandId::new(i as u8).expect("a band"));
        }
        let layout = Layout::new(
            WINDOW,
            &Regions::PRODUCT,
            DisplayRange::Db12,
            FreqView::full(),
        );
        let params = bands.iter().find(|b| b.0 == hover).expect("hovered").1;
        let node = node_pos(&params, &layout);
        rig.to(Point::new(node.x as f32, node.y as f32));
        let m = rig.app.param_display().expect("the box shows");
        assert_eq!(m.band.index(), hover, "the hovered band's box");
        rig
    }

    /// The box's flat ground in `img`: the pixel at its empty point (box (4, 38)).
    pub(super) fn ground(rig: &Rig, img: &[u8], placed: &PlacedBox) -> [i32; 3] {
        rig.px(img, (placed.empty.x.floor(), placed.empty.y.floor()))
    }

    /// The product box's texts: (text, anchor and cap top relative to the box, role).
    fn texts(placed: &PlacedBox) -> Vec<(String, Anchor, f32, Role)> {
        let (x0, top) = (placed.placement.x0, placed.placement.top);
        (placed.items.iter())
            .filter_map(|i| match i {
                Item::Text {
                    text,
                    anchor,
                    cap_top,
                    role,
                } => {
                    let anchor = match *anchor {
                        Anchor::Left(c) => Anchor::Left(c - x0),
                        Anchor::Right(c) => Anchor::Right(c - x0),
                    };
                    Some((text.clone(), anchor, cap_top - top, *role))
                }
                _ => None,
            })
            .collect()
    }

    /// Frequency from (6, 3) left-aligned, gain right-aligned to w − 6 on the same 13-row
    /// line (rows 3 … 16), Q from (6, 18) (rows 18 … 31), in Nunito 850 at 11.5 px (digit height
    /// 8.11) in `--bc-text` (`#F2F2F2` dark, `#1D1524` light). BELL1's box (w 126): each value's ink
    /// inside its advance box on its line, every ink pixel a mix of the box's ground and
    /// `--bc-text`.
    #[test]
    fn box_values() {
        theme::load_fonts();
        for (mode, text, ..) in TEXTS {
            let mut rig = hovered(bell1(), WINDOW, mode, false);
            let img = rig.frame();
            let placed = rig.placed();
            let (x0, top, w) = (
                placed.placement.x0,
                placed.placement.top,
                placed.placement.w,
            );
            assert_eq!((x0, top, w), (602.0, 117.0, 126.0), "BELL1");
            let g = ground(&rig, &img, &placed);
            let measure = |s: &str| advance(s, theme::FONT_VALUE, 11.5);
            let (t1, t2, tq) = (
                measure("1000.0 Hz"),
                measure("+6.00 dB"),
                measure("Q: 1.000"),
            );
            let lines = [
                ("1000.0 Hz", 6.0, 6.0 + t1, 3.0),
                ("+6.00 dB", w - 6.0 - t2, w - 6.0, 3.0),
                ("Q: 1.000", 6.0, 6.0 + tq, 18.0),
            ];
            for (s, left, right, y) in lines {
                // Its advance box's columns (the box's rounded edge lies left and right of them).
                let xs = ((x0 + left).floor() as i32, (x0 + right).ceil() as i32);
                // The line's rows but its first, on which the box's rounded edge reaches the
                // gain's last column (the cap top is 2 rows below it).
                let ys = ((top + y) as i32 + 1, (top + y + 13.0) as i32);
                let inks = ink(&rig, &img, xs, ys, g);
                drawn_in(&inks, g, text, 0.9, &format!("{mode:?} {s}"));
                let ((c0, c1), (r0, r1)) = extent(&inks);
                assert!(
                    c0 >= (x0 + left).floor() as i32 && c1 < (x0 + right).ceil() as i32,
                    "{mode:?} {s}: columns {c0} … {c1} in its advance box"
                );
                // The digit box 8.11 rows on the line: 9 or 10 rows of ink, 12 with Q's tail.
                assert!(
                    (8..=11).contains(&(r1 - r0)),
                    "{mode:?} {s}: rows {r0} … {r1}"
                );
                assert!(
                    r0 >= ys.0 && r1 < ys.1,
                    "{mode:?} {s}: inside its line: {:?}",
                    inks.iter().filter(|p| p.1 == r0).collect::<Vec<_>>()
                );
            }
            // Nothing else between the insets in the two lines' rows but `Ctrl`.
            let all = ink(
                &rig,
                &img,
                (x0 as i32 + 6, (x0 + w) as i32 - 6),
                (top as i32 + 2, top as i32 + 32),
                g,
            );
            let inside =
                |x: f32, a: f32, b: f32| x >= (x0 + a).floor() - 1.0 && x <= (x0 + b).ceil();
            for &(x, y, _) in &all {
                let (x, y) = (x as f32, y as f32);
                let line1 = y < top + 16.0
                    && (inside(x, 6.0, 6.0 + t1) || inside(x, w - 6.0 - t2, w - 6.0));
                let line2 = y >= top + 18.0 && (inside(x, 6.0, 6.0 + tq) || inside(x, 60.0, 79.0));
                assert!(line1 || line2, "{mode:?}: stray ink at ({x}, {y})");
            }
        }
        // The type: `--fs-box` 11.5, `--fw-box` 850, the 13-row lines, the 6 px inset.
        let look = draw::box_text(BoxInterior::Rows3, Role::Value(Field::Freq));
        assert_eq!(look.font, Font::with_name("Nunito 850"));
        assert_eq!((look.px, look.rows), (11.5, 11.5 * 0.705));
        assert_eq!((k::BOX_LINE, k::BOX_INSET), (13.0, 6.0));
        assert_eq!((k::BOX_LINE1_Y, k::BOX_LINE2_Y), (3.0, 18.0));
    }

    /// `Ctrl` as plain text from (60, 19.5) on a 10-row line, Nunito 750 at
    /// 10 px (18.04 px wide, digit height 7.05), in `--bc-text-2` (`#B1B1B1` dark, `#5D5469`
    /// light); gain shapes only — a cut's box has no `Ctrl` and no ink where it would be.
    #[test]
    fn ctrl_on_gain_shapes_only() {
        theme::load_fonts();
        let w = advance("Ctrl", theme::FONT, 10.0);
        assert!((w - 18.04).abs() < 0.01, "18.04 px wide: {w}");
        let look = draw::box_text(BoxInterior::Rows3, Role::Ctrl);
        assert_eq!(look.font, Font::with_name("Nunito 750"));
        assert_eq!((look.px, look.rows), (10.0, 10.0 * 0.705));
        assert_eq!(theme::HINT_TEXT_PX, 10.0, "--fs-hint");
        assert_eq!((k::BOX_CTRL, k::BOX_HINT_LINE), ((60.0, 19.5), 10.0));
        for (mode, _, text_2, _) in TEXTS {
            let mut rig = hovered(bell1(), WINDOW, mode, false);
            let img = rig.frame();
            let placed = rig.placed();
            let (x0, top) = (placed.placement.x0, placed.placement.top);
            let ctrl: Vec<_> = (texts(&placed).into_iter())
                .filter(|t| t.3 == Role::Ctrl)
                .collect();
            // The digit box (7.05 rows) centred on the line 19.5 … 29.5, on a whole row.
            assert_eq!(
                ctrl,
                [("Ctrl".to_owned(), Anchor::Left(60.0), 21.0, Role::Ctrl)]
            );
            let g = ground(&rig, &img, &placed);
            let xs = (x0 as i32 + 58, x0 as i32 + 84);
            let ys = (top as i32 + 17, top as i32 + 32);
            let inks = ink(&rig, &img, xs, ys, g);
            drawn_in(&inks, g, text_2, 0.75, &format!("{mode:?} Ctrl"));
            let ((c0, c1), (r0, r1)) = extent(&inks);
            // Inside its 18.04 advance from column 60 and its line's rows (cap 21 … 28.05; the
            // `l` reaches a little above the cap height): at 11.5 px it would reach column 80 and
            // row 19.
            assert!(
                c0 >= x0 as i32 + 60 && c1 <= x0 as i32 + 78,
                "{mode:?}: {c0} … {c1}"
            );
            assert!(
                r0 >= top as i32 + 20 && r1 <= top as i32 + 28,
                "{mode:?}: {r0} … {r1}"
            );

            // A cut: no `Ctrl`, its place the box's ground.
            let mut rig = hovered(b1::cut_126(), WINDOW, mode, false);
            let img = rig.frame();
            let placed = rig.placed();
            assert!(
                texts(&placed).iter().all(|t| t.3 != Role::Ctrl),
                "{mode:?}: a cut has no Ctrl"
            );
            let (x0, top) = (placed.placement.x0, placed.placement.top);
            let g = ground(&rig, &img, &placed);
            let xs = (x0 as i32 + 60, x0 as i32 + 79);
            let ys = (top as i32 + 19, top as i32 + 30);
            assert_eq!(ink(&rig, &img, xs, ys, g), [], "{mode:?}: no Ctrl on a cut");
        }
    }

    /// The chip 18 × 16 at (5, 34), r 5, in the band's pop (both modes), the band's
    /// number in `--band-pop-text` (`#0B0B0B` dark, `#1D1524` light), Nunito 900 at 10 px, no
    /// tracking, centred on its ink across (`1`: ink 6.43 … 11.57 in the chip; `24`: 3.23 …
    /// 14.77 — sheet 4d's "Chip" table) and on its digit box down (chip y 8: the digit box 4.475
    /// … 11.525); bands 9 … 24 take the pops of 1 … 8; with bands 1 and 3 selected the hovered
    /// band's chip.
    #[test]
    fn box_chip() {
        theme::load_fonts();
        // The ink across, from the static file's outlines.
        // The run's ink middle on the chip's (x 9): the left margin is 9 + the first pen + its
        // glyph's left ink edge.
        let margin = |n: usize| {
            let run = draw::chip_run(n, 10.0).expect("the digits");
            let (d, pen) = run[0].expect("a first digit");
            let digits = crate::graph::draw::nodes::digits().expect("the digits");
            9.0 + pen + digits.0[d].ink.0 * 10.0
        };
        assert_eq!(draw::chip_run(24, 10.0).map(|r| r[1].is_some()), Some(true));
        assert_eq!(draw::chip_run(9, 10.0).map(|r| r[1].is_none()), Some(true));
        // To 0.025 px: the digits' ink is their outline flattened in 16 steps a curve
        // (`nodes::digits`), the sheet's the exact outline's.
        assert!((margin(1) - 6.43).abs() < 0.025, "`1`: {}", margin(1));
        assert!((margin(24) - 3.23).abs() < 0.025, "`24`: {}", margin(24));
        let look = draw::chip_text();
        assert_eq!(
            (look.font.family, look.font.weight),
            (Family::Name("Nunito"), Weight::Black)
        );
        assert_eq!((look.px, look.rows), (10.0, 10.0 * 0.705));
        assert_eq!(
            (CELLS.chip.w, CELLS.chip.h, k::CELL_CORNER_RADIUS),
            (18.0, 16.0, 5.0)
        );

        let bell = |hz: f64| BandParams {
            freq_hz: hz,
            gain_db: 6.0,
            ..BandParams::default_for(Shape::Bell)
        };
        // (band index, its pop, the number's ink columns and rows in the chip, inclusive).
        let cases: [(usize, [i32; 3], (i32, i32)); 4] = [
            (0, POP_1, (6, 11)),
            (7, POP_8, (6, 11)),
            (8, POP_1, (6, 11)),
            (23, POP_8, (3, 14)),
        ];
        for (mode, .., pop_text) in TEXTS {
            for (i, pop, cols) in cases {
                let mut rig = shown(&[(i, bell(1000.0))], i, &[], mode);
                let img = rig.frame();
                let placed = rig.placed();
                let (x0, top) = (placed.placement.x0 as i32, placed.placement.top as i32);
                let (cx, cy) = (x0 + 5, top + 34);
                let what = format!("{mode:?} band {}", i + 1);
                // The block: its edges' middles in the pop; the corner pixel outside r 5.
                for (dx, dy) in [(0, 8), (17, 8), (9, 0), (9, 15)] {
                    let got = rig.px(&img, ((cx + dx) as f32, (cy + dy) as f32));
                    let near = (0..3).all(|c| (got[c] - pop[c]).abs() <= 1);
                    assert!(near, "{what}: chip ({dx}, {dy}) {got:?} vs {pop:?}");
                }
                let g = ground(&rig, &img, &placed);
                let corner = rig.px(&img, (cx as f32, cy as f32));
                assert!(
                    (0..3).all(|c| (corner[c] - g[c]).abs() <= 1),
                    "{what}: the corner {corner:?} is the box's {g:?} (r 5)"
                );
                // The number.
                // Inside the chip's corners (r 5): columns 2 … 15, rows 2 … 13.
                let inks = ink(&rig, &img, (cx + 2, cx + 16), (cy + 2, cy + 14), pop);
                drawn_in(&inks, pop, pop_text, 0.9, &what);
                let ((c0, c1), (r0, r1)) = extent(&inks);
                assert_eq!((c0 - cx, c1 - cx), cols, "{what}: columns");
                // The digit box's edges, from the strongest pixel on its first and last rows.
                let strongest = |row: i32| {
                    (inks.iter().filter(|p| p.1 == row))
                        .map(|p| mix(p.2, pop, pop_text).0.clamp(0.0, 1.0))
                        .fold(0.0, f32::max)
                };
                let (top_edge, bottom_edge) =
                    ((r0 + 1) as f32 - strongest(r0), r1 as f32 + strongest(r1));
                let centre = (top_edge + bottom_edge) / 2.0 - cy as f32;
                assert!((centre - 8.0).abs() <= 0.1, "{what}: digit centre {centre}");
                let height = bottom_edge - top_edge;
                assert!(
                    (height - 7.05).abs() <= 0.15,
                    "{what}: digit height {height}"
                );
            }
            // Bands 1 and 3 selected: each hovered shows its own chip.
            for (hover, pop) in [(0, POP_1), (2, POP_3)] {
                let bands = [(0, bell(300.0)), (2, bell(3000.0))];
                let mut rig = shown(&bands, hover, &[0, 2], mode);
                let img = rig.frame();
                let placed = rig.placed();
                let (x0, top) = (placed.placement.x0, placed.placement.top);
                let got = rig.px(&img, (x0 + 5.0, top + 42.0));
                assert!(
                    (0..3).all(|c| (got[c] - pop[c]).abs() <= 1),
                    "{mode:?}: band {}'s chip with 1, 3 selected: {got:?}",
                    hover + 1
                );
            }
        }
    }

    /// A Bell at `hz`, `db` and Q `q`.
    fn bell(hz: f64, db: f64, q: f64) -> BandParams {
        BandParams {
            freq_hz: hz,
            gain_db: db,
            q,
            ..BandParams::default_for(Shape::Bell)
        }
    }

    /// The product box's value strings for band 1 with `params` at 1187 × 712, in their order
    /// (frequency, gain or slope, Q).
    fn values(params: BandParams) -> Vec<String> {
        let placed = b1::product(params, WINDOW);
        (texts(&placed).into_iter())
            .filter(|t| matches!(t.3, Role::Value(_)))
            .map(|t| t.0)
            .collect()
    }

    /// The box's values in the rows' formats (`units::format`'s, kept): frequency to 5
    /// significant digits, a whole number without "k" from 10 kHz
    /// (`24940 Hz`); gain signed with 2 decimals, zero unsigned `0.00 dB`, the minus the
    /// ASCII hyphen-minus (`-4.00 dB`); Q as `Q: ` and 3 decimals (`Q: 0.025` the range's
    /// low end, `Q: 0.707`), `Q: 40.000` at its high end until the open question is answered; a cut's slope
    /// `48 dB/oct` — and changing at once: a host change of Q is the next frame's text.
    #[test]
    fn box_values_in_the_formats() {
        theme::load_fonts();
        assert_eq!(values(bell1()), ["1000.0 Hz", "+6.00 dB", "Q: 1.000"]);
        assert_eq!(
            values(bell(24940.0, 0.0, 0.707)),
            ["24940 Hz", "0.00 dB", "Q: 0.707"]
        );
        assert_eq!(
            values(bell(800.0, -4.0, 0.025)),
            ["800.00 Hz", "-4.00 dB", "Q: 0.025"]
        );
        assert!(
            values(bell(800.0, -4.0, 1.0))[1].starts_with('\u{2D}'),
            "ASCII hyphen-minus"
        );
        assert_eq!(
            values(bell(1000.0, 6.0, 40.0)),
            ["1000.0 Hz", "+6.00 dB", "Q: 40.000"]
        );
        let cut = values(b1::band(Shape::LowCut, 80.0, 0.0, 48.0));
        assert_eq!(&cut[..2], ["80.000 Hz", "48 dB/oct"]);

        // At once: Q 1 → 2 by the host (the node stays where it is, and so does the box); the next
        // frame draws `Q: 2.000` where `Q: 1.000` was.
        for (mode, ..) in TEXTS {
            let mut rig = hovered(bell1(), WINDOW, mode, false);
            let before = rig.frame();
            let placed = rig.placed();
            rig.app.state_mut().snapshot.bands[0].params.q = 2.0;
            let q_now = |p: &PlacedBox| -> Vec<String> {
                (texts(p).into_iter())
                    .filter(|t| t.3 == Role::Value(Field::Q))
                    .map(|t| t.0)
                    .collect()
            };
            assert_eq!(
                q_now(&rig.placed()),
                ["Q: 2.000"],
                "{mode:?}: before any event"
            );
            // The display re-reads its hover under the resting pointer after a host change (a
            // move at the pointer, as a redraw would replay it): no box message.
            let layout = Layout::new(
                WINDOW,
                &Regions::PRODUCT,
                DisplayRange::Db12,
                FreqView::full(),
            );
            let node = node_pos(&bell1(), &layout);
            let moved = rig.to(Point::new(node.x as f32, node.y as f32));
            assert!(
                moved
                    .iter()
                    .all(|m| !matches!(m, crate::app::Message::ParamDisplay(_))),
                "{moved:?}"
            );
            let after = rig.frame();
            let now = rig.placed();
            assert_eq!(now.placement, placed.placement, "{mode:?}: the box stays");
            assert_eq!(q_now(&now), ["Q: 2.000"], "{mode:?}");
            let (x0, top) = (placed.placement.x0, placed.placement.top);
            let changed = (18..31)
                .flat_map(|y| (6..56).map(move |x| (x0 + x as f32, top + y as f32)))
                .filter(|&p| rig.px(&before, p) != rig.px(&after, p))
                .count();
            assert!(changed > 10, "{mode:?}: the Q line redrawn ({changed} px)");
        }
    }

    /// The box's words, written out.
    const W_043: [&str; 24] = [
        "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16",
        "17", "18", "19", "20", "21", "22", "23", "24",
    ];

    /// The box shows exactly its words — `3000.0 Hz` · `+2.00 dB` · `Q: 1.000` and
    /// `Ctrl` on a gain shape; on a cut its frequency, `48 dB/oct` and its Q (no gain, no `Ctrl`);
    /// the chip's `1` … `24`, the band's number.
    #[test]
    fn box_texts() {
        theme::load_fonts();
        let all = |params: BandParams| -> Vec<String> {
            let placed = b1::product(params, WINDOW);
            texts(&placed).into_iter().map(|t| t.0).collect()
        };
        assert_eq!(
            all(b1::band(Shape::Bell, 3000.0, 2.0, 12.0)),
            ["3000.0 Hz", "+2.00 dB", "Q: 1.000", "Ctrl"]
        );
        let cut = all(b1::band(Shape::LowCut, 80.0, 0.0, 48.0));
        assert_eq!(cut.len(), 3, "{cut:?}");
        assert_eq!(&cut[..2], ["80.000 Hz", "48 dB/oct"]);
        assert!(cut[2].starts_with("Q: "), "{cut:?}");
        for (n, want) in (1..=24).zip(W_043) {
            let run = draw::chip_run(n, 10.0).expect("the digits");
            let drawn: String = (run.iter().flatten())
                .map(|&(d, _)| char::from(b'0' + d as u8))
                .collect();
            assert_eq!(drawn, want, "band {n}");
        }
    }

    /// A-03 lives in the box — the chip at (5, 34), 18 × 16 (the cells), at w 126
    /// and 137, drawn there in the band's pop with the box's ground beside it; a press on it is
    /// the box's (`Empty`: nothing gives it an action).
    #[test]
    fn press_in_the_box_is_empty() {
        theme::load_fonts();
        for (params, w) in [(bell1(), 126.0), (b1::wide_cut(), 137.0)] {
            let placed = b1::product(params, WINDOW);
            let (x0, top) = (placed.placement.x0, placed.placement.top);
            assert_eq!(placed.placement.w, w);
            let chip = CELLS.chip.cell(x0, top, w);
            assert_eq!(
                (chip.x, chip.y),
                ((x0 + 5.0, x0 + 22.0), (top + 34.0, top + 49.0))
            );
            for (dx, dy) in [(5.5, 34.5), (22.5, 49.5), (14.0, 42.0), (5.5, 49.5)] {
                let at = Point::new(x0 + dx, top + dy);
                assert_eq!(placed.target(at), Some(Target::Empty), "w {w} ({dx}, {dy})");
            }
        }
        for (mode, ..) in TEXTS {
            let mut rig = hovered(bell1(), WINDOW, mode, false);
            let img = rig.frame();
            let placed = rig.placed();
            let (x0, top) = (placed.placement.x0, placed.placement.top);
            let g = ground(&rig, &img, &placed);
            let near = |a: [i32; 3], b: [i32; 3]| (0..3).all(|c| (a[c] - b[c]).abs() <= 1);
            assert!(
                near(rig.px(&img, (x0 + 5.0, top + 42.0)), POP_1),
                "{mode:?} chip"
            );
            assert!(
                near(rig.px(&img, (x0 + 4.0, top + 42.0)), g),
                "{mode:?} beside"
            );
        }
    }

    /// The rows for the box: the values 11.5 px at 850, `Ctrl` 10 px at 750, the chip's
    /// number 10 px at 900, each with its digit height (× 0.705: 8.11, 7.05, 7.05). The
    /// reference's box keeps one size for its values and its `Ctrl`.
    #[test]
    fn box_type() {
        let value = draw::box_text(BoxInterior::Rows3, Role::Value(Field::Gain));
        let ctrl = draw::box_text(BoxInterior::Rows3, Role::Ctrl);
        let chip = draw::chip_text();
        assert_eq!(
            (value.font, value.px),
            (Font::with_name("Nunito 850"), 11.5)
        );
        assert_eq!((ctrl.font, ctrl.px), (Font::with_name("Nunito 750"), 10.0));
        assert_eq!(
            (chip.font.family, chip.font.weight, chip.px),
            (Family::Name("Nunito"), Weight::Black, 10.0)
        );
        for (t, digit) in [(value, 8.11), (ctrl, 7.05), (chip, 7.05)] {
            assert!((t.rows - digit).abs() < 0.005, "{t:?}");
        }
        let reference = draw::box_text(BoxInterior::Tailed, Role::Ctrl);
        let reference_value = draw::box_text(BoxInterior::Tailed, Role::Value(Field::Q));
        assert_eq!(reference.px, reference_value.px, "the reference's one size");
    }

    /// The c1 review renders, both modes (`BOX_RENDERS`): BELL1 (a gain shape, `Ctrl`, chip
    /// `1`), the 80 Hz 48 dB/oct cut (no `Ctrl`), bands 8, 9 and 24 (their chips), band 1 hovered
    /// with bands 1 and 3 selected. Writes `<dir>/c1-<case>-<mode>.png`; run by hand with
    /// `--ignored`.
    #[cfg(feature = "render")]
    #[test]
    #[ignore = "writes review renders to $BOX_RENDERS"]
    fn box_c1_review_renders() {
        use crate::scenes::render::{self, Rendered};
        let dir = std::env::var("BOX_RENDERS").expect("BOX_RENDERS names the output directory");
        let dir = std::path::Path::new(&dir);
        theme::load_fonts();
        for (mode, tag) in [(Mode::Dark, "dark"), (Mode::Light, "light")] {
            let cut = b1::band(Shape::LowCut, 80.0, 0.0, 48.0);
            let shots: [(&str, Rig); 6] = [
                ("gain-ctrl-band-1", hovered(bell1(), WINDOW, mode, false)),
                ("cut-band-1", hovered(cut, WINDOW, mode, false)),
                ("band-8", shown(&[(7, bell1())], 7, &[], mode)),
                ("band-9", shown(&[(8, bell1())], 8, &[], mode)),
                ("band-24", shown(&[(23, bell1())], 23, &[], mode)),
                (
                    "several-band-1-of-1-3",
                    shown(
                        &[(0, bell(300.0, 6.0, 1.0)), (2, bell(3000.0, 6.0, 1.0))],
                        0,
                        &[0, 2],
                        mode,
                    ),
                ),
            ];
            for (case, mut rig) in shots {
                let rgba = rig.frame();
                let png = render::encode_png(&Rendered {
                    width: WINDOW.width as u32,
                    height: WINDOW.height as u32,
                    rgba,
                })
                .expect("encoded");
                render::write_png(&dir.join(format!("c1-{case}-{tag}.png")), &png)
                    .expect("written");
            }
        }
    }
}

/// Part c2 — the wells, their glyphs and the engaged wells (the rest and engaged rows,
/// -08; the box rows). Expected
/// values are sheet 4d's and 4o's numbers: the wells' places (box px), the colours of each role
/// in each mode, the glyphs' path data, sizes and strokes, the pairs P07 … P15. The glyphs'
/// boxes lie on whole pixels, centred in their wells and rounded as the box sheet rounds
/// the slope well's mark (to the right, and down).
mod c2 {
    use super::b2::{Rig, one_band};
    use super::c1::{Ink, drawn_in, extent, ink, shown};
    use super::*;
    use crate::backend::EqSnapshot;
    use crate::glyphs;
    use crate::graph::geometry::node_pos;
    use crate::graph::layout::Layout;
    use crate::param_display::constants as k;
    use crate::theme::{self, Mode};

    /// An 8-bit colour.
    pub(super) type Rgb = [i32; 3];

    /// Sheet 4d's colour roles in each mode: `--bc-well` (`--c-well`), `--bc-glyph`
    /// (`--c-ink-2`), `--c-chip-on`, `--c-chip-on-text`, and band 1's `--bc-mark` (its line tone).
    pub(super) const ROLES: [(Mode, Rgb, Rgb, Rgb, Rgb, Rgb); 2] = [
        (
            Mode::Dark,
            [0x0B, 0x0B, 0x0B],
            [0xB1, 0xB1, 0xB1],
            [0xF2, 0xF2, 0xF2],
            [0x0B, 0x0B, 0x0B],
            [0x5B, 0x8C, 0xFF],
        ),
        (
            Mode::Light,
            [0xFF, 0xFF, 0xFF],
            [0x5D, 0x54, 0x69],
            [0x1D, 0x15, 0x24],
            [0xFF, 0xFF, 0xFF],
            [0x2F, 0x5B, 0xD8],
        ),
    ];

    /// The five wells on rows 34 … 49: (name, left column, width), box px.
    pub(super) const WELLS: [(&str, f32, f32); 5] = [
        ("bypass", 27.0, 15.0),
        ("solo", 45.0, 15.0),
        ("delete", 63.0, 15.0),
        ("shape", 84.0, 20.0),
        ("menu", 106.0, 15.0),
    ];
    /// The button row's first and last rows, box px.
    pub(super) const ROW: (f32, f32) = (34.0, 49.0);
    /// The ink at 13 px, its box at (46, 36): the dot's left 2.8 units (5.2 − 2.4), the
    /// outer arc's right 13.77 (its centre 11.6 − √(6.4² − 4.8²) = 7.37, + 6.4) + the stroke's
    /// half 1.1, its caps' top 3.2 − 1.1 and bottom 12.8 + 1.1: 2.8 … 14.87 × 2.1 … 13.9 units,
    /// × 13 / 16 = 48.28 … 58.08 × 37.71 … 47.29. Column 58 stays clear: the rasteriser
    /// (tiny-skia, `SUPERSAMPLE_SHIFT` 2) puts edges on quarter pixels, and 58.08 rounds to 58.
    const SOLO_INK: ((i32, i32), (i32, i32)) = ((48, 57), (37, 47));
    /// The ink at 13 px, its box at (107, 36): the dots 3.6 − 1.6 … 12.4 + 1.6 × 8 ± 1.6
    /// units, × 13 / 16 = 108.63 … 118.38 × 41.2 … 43.8.
    const MENU_INK: ((i32, i32), (i32, i32)) = ((108, 118), (41, 43));

    /// The inside of the well at box column `x`, `w` wide, clear of its r 5 corners (each pixel
    /// whole inside the well): columns x + 1 … x + w − 2, rows 36 … 47. Its glyph's ink lies here.
    fn inner(x: f32, w: f32) -> ((f32, f32), (f32, f32)) {
        ((x + 1.0, x + w - 2.0), (36.0, 47.0))
    }

    /// Whether `got` is `want` within `tol` levels on every channel.
    pub(super) fn near(got: Rgb, want: Rgb, tol: i32) -> bool {
        (0..3).all(|i| (got[i] - want[i]).abs() <= tol)
    }

    /// How far `c` lies from `ground` toward `colour`, 0 … 1 (the channel where they differ most).
    fn toward(c: Rgb, ground: Rgb, colour: Rgb) -> f32 {
        let i = (0..3)
            .max_by_key(|&i| (colour[i] - ground[i]).abs())
            .expect("three channels");
        ((c[i] - ground[i]) as f32 / (colour[i] - ground[i]) as f32).clamp(0.0, 1.0)
    }

    /// The window pixel of box px (`bx`, `by`).
    pub(super) fn at(p: &PlacedBox, bx: f32, by: f32) -> (f32, f32) {
        (p.placement.x0 + bx, p.placement.top + by)
    }

    /// The ink of `img` in box columns `xs` and rows `ys` (inclusive) against `ground`, in box px.
    fn inks(
        rig: &Rig,
        img: &[u8],
        p: &PlacedBox,
        xs: (f32, f32),
        ys: (f32, f32),
        ground: Rgb,
    ) -> Vec<Ink> {
        let (x0, top) = (p.placement.x0 as i32, p.placement.top as i32);
        let cols = (x0 + xs.0 as i32, x0 + xs.1 as i32 + 1);
        let rows = (top + ys.0 as i32, top + ys.1 as i32 + 1);
        (ink(rig, img, cols, rows, ground).into_iter())
            .map(|(x, y, c)| (x - x0, y - top, c))
            .collect()
    }

    /// Box columns and rows, inclusive.
    type Span2 = ((f32, f32), (f32, f32));

    /// The coverage of `colour` over `ground` in the box columns and rows `span`: its sum (px²)
    /// and its centroid (box px, pixel centres at + 0.5).
    fn coverage(
        rig: &Rig,
        img: &[u8],
        p: &PlacedBox,
        (xs, ys): Span2,
        ground: Rgb,
        colour: Rgb,
    ) -> (f32, f32, f32) {
        let (mut sum, mut sx, mut sy) = (0.0, 0.0, 0.0);
        for y in ys.0 as i32..=ys.1 as i32 {
            for x in xs.0 as i32..=xs.1 as i32 {
                let t = toward(rig.px(img, at(p, x as f32, y as f32)), ground, colour);
                sum += t;
                sx += t * (x as f32 + 0.5);
                sy += t * (y as f32 + 0.5);
            }
        }
        (sum, sx / sum, sy / sum)
    }

    /// The product rig in `mode` with band 1 `params`, its solo `solo`, the pointer on its dot.
    pub(super) fn rig_with(params: BandParams, solo: bool, mode: Mode) -> Rig {
        let mut snapshot: EqSnapshot = one_band(params);
        snapshot.bands[0].solo = solo;
        let mut rig = Rig::product(snapshot, WINDOW, mode);
        let layout = Layout::new(
            WINDOW,
            &Regions::PRODUCT,
            DisplayRange::Db12,
            FreqView::full(),
        );
        let node = node_pos(&params, &layout);
        rig.to(Point::new(node.x as f32, node.y as f32));
        assert!(rig.app.param_display().is_some(), "the box shows");
        rig
    }

    /// The Low Cut the slope well is shown on: 80 Hz at 48 dB/oct (w 127).
    pub(super) fn cut() -> BandParams {
        b1::band(Shape::LowCut, 80.0, 0.0, 48.0)
    }

    /// BELL1 bypassed.
    pub(super) fn bypassed() -> BandParams {
        BandParams {
            enabled: false,
            ..bell1()
        }
    }

    /// The box's pixels that differ in `a` and `b`, inside the box 3 px clear of its outline (its
    /// edge and corners lie over what the plot draws) and outside `except`.
    pub(super) fn changed(
        rig: &Rig,
        a: &[u8],
        b: &[u8],
        p: &PlacedBox,
        except: Option<Span2>,
    ) -> Vec<(i32, i32)> {
        let (w, h) = (p.placement.w as i32, p.placement.h as i32);
        let inside = |(lo, hi): (f32, f32), v: i32| (lo as i32..=hi as i32).contains(&v);
        let mut out = Vec::new();
        for y in 3..h - 3 {
            for x in 3..w - 3 {
                let skip = except.is_some_and(|(xs, ys)| inside(xs, x) && inside(ys, y));
                let q = at(p, x as f32, y as f32);
                if !skip && !near(rig.px(a, q), rig.px(b, q), 1) {
                    out.push((x, y));
                }
            }
        }
        out
    }

    /// A glyph's parts' shapes.
    fn data(g: &glyphs::Glyph) -> Vec<glyphs::Shape> {
        g.paths.iter().map(|p| p.shape).collect()
    }

    /// Five wells on rows 34 … 49, r 5, `--bc-well` (D `#0B0B0B`, L `#FFFFFF`) at
    /// bypass 27, solo 45, delete 63 (15 wide), shape 84 (20), band menu 106 (15); in each its
    /// glyph in `--bc-glyph` (D `#B1B1B1`, L `#5D5469`), in the shape button Bell's mark 14 × 9 in
    /// band 1's line tone (D `#5B8CFF`, L `#2F5BD8`), its box at (87, 38) — ink columns 87 …
    /// 100, rows 39 … 46 (Bell's 1.5 … 12 of 12 units at 0.7 px a unit, 0.3 down), its axis on
    /// x 94; solo's and band menu's glyphs by their ink's extent
    /// ([`SOLO_INK`], [`MENU_INK`]).
    #[test]
    fn button_row() {
        theme::load_fonts();
        for (mode, well, glyph, _, _, mark) in ROLES {
            let mut rig = rig_with(bell1(), false, mode);
            let (img, p) = (rig.frame(), rig.placed());
            assert_eq!(p.placement.w, 126.0, "BELL1's box");
            let ground = rig.px(&img, at(&p, 4.0, 38.0));
            for (name, x, w) in WELLS {
                let mid = x + (w / 2.0).floor();
                // Its two side columns on its straight rows, its top and bottom rows on its
                // middle column: the well; one past each side: the box's ground.
                for y in ROW.0 as i32 + 5..=ROW.1 as i32 - 5 {
                    for c in [x, x + w - 1.0] {
                        let got = rig.px(&img, at(&p, c, y as f32));
                        assert!(near(got, well, 1), "{mode:?} {name} ({c}, {y}): {got:?}");
                    }
                }
                for y in [ROW.0, ROW.1] {
                    let got = rig.px(&img, at(&p, mid, y));
                    assert!(near(got, well, 1), "{mode:?} {name} row {y}: {got:?}");
                }
                let outside = [
                    (x - 1.0, 41.0),
                    (x + w, 41.0),
                    (mid, ROW.0 - 1.0),
                    (mid, ROW.1 + 1.0),
                ];
                for q in outside {
                    let got = rig.px(&img, at(&p, q.0, q.1));
                    assert!(
                        near(got, ground, 1),
                        "{mode:?} {name} outside {q:?}: {got:?}"
                    );
                }
                // r 5: the corner pixel is mostly the box's.
                let corner = rig.px(&img, at(&p, x, ROW.0));
                assert!(
                    toward(corner, ground, well) < 0.5,
                    "{mode:?} {name} corner {corner:?}"
                );
                let (xs, ys) = inner(x, w);
                let found = inks(&rig, &img, &p, xs, ys, well);
                let colour = if name == "shape" { mark } else { glyph };
                drawn_in(&found, well, colour, 0.85, &format!("{mode:?} {name}"));
                let want = match name {
                    "solo" => Some(SOLO_INK),
                    "menu" => Some(MENU_INK),
                    _ => None,
                };
                if let Some(want) = want {
                    assert_eq!(extent(&found), want, "{mode:?} {name}'s glyph");
                }
            }
            let shape = inner(84.0, 20.0);
            let found = inks(&rig, &img, &p, shape.0, shape.1, well);
            assert_eq!(extent(&found), ((87, 100), (39, 46)), "{mode:?} the mark");
            let (_, cx, _) = coverage(&rig, &img, &p, shape, well, mark);
            assert!((cx - 94.0).abs() <= 0.1, "{mode:?} the mark's axis {cx}");
        }
    }

    /// The four box glyphs at 13 px in their wells (stroke 2.2 × 13 / 16 = 1.79 px, round caps and
    /// joins): the path data is the clauses'; bypass's box at (28, 36) — ink columns 29 … 40,
    /// rows 39 … 47 (the path's extent with its stroke, 1.5 … 15.7 × 4.37 … 14.3 units, × 13 /
    /// 16); delete's at (64, 36) — its cross centred on (70.5, 42.5), each arm 1.79 px wide;
    /// solo's at (46, 36) — ink [`SOLO_INK`], centred on row 42.5, its dot (r 2.4 × 13 / 16 =
    /// 1.95 px) alone in columns 48 … 51 (the inner arc's caps start at 9.2 − 1.1 units = 52.58
    /// px), 11.75 px² there (π 1.95² less the 0.19 past x 52), centred on (50.23, 42.5); band
    /// menu's at (107, 36) — ink [`MENU_INK`], three dots r 1.3 px, 5.31 px² each, centred on
    /// x 109.93, 113.5, 117.08 (107 + 3.6, 8, 12.4 × 13 / 16), row 42.5.
    #[test]
    fn box_glyphs() {
        assert_eq!(
            data(&glyphs::BYPASS),
            [
                glyphs::Shape::Path("M2.6 11 C3.6 4.2 11.6 3.6 13.2 9.6"),
                glyphs::Shape::Path("M10.4 9.2 L13.3 10.2 L14.6 7.4"),
                glyphs::Shape::Circle {
                    cx: 8.0,
                    cy: 12.4,
                    r: 1.9
                },
            ]
        );
        assert_eq!(
            data(&glyphs::DELETE),
            [glyphs::Shape::Path(
                "M4.6 4.6 L11.4 11.4 M11.4 4.6 L4.6 11.4"
            )]
        );
        let dot = |cx, cy, r| glyphs::Shape::Circle { cx, cy, r };
        assert_eq!(
            data(&glyphs::SOLO),
            [
                dot(5.2, 8.0, 2.4),
                glyphs::Shape::Path("M9.2 5.2 A3.6 3.6 0 0 1 9.2 10.8"),
                glyphs::Shape::Path("M11.6 3.2 A6.4 6.4 0 0 1 11.6 12.8"),
            ]
        );
        assert_eq!(
            data(&glyphs::BAND_MENU),
            [dot(3.6, 8.0, 1.6), dot(8.0, 8.0, 1.6), dot(12.4, 8.0, 1.6)]
        );
        theme::load_fonts();
        for (mode, well, glyph, ..) in ROLES {
            let mut rig = rig_with(bell1(), false, mode);
            let (img, p) = (rig.frame(), rig.placed());
            let (xs, ys) = inner(27.0, 15.0);
            let bypass = inks(&rig, &img, &p, xs, ys, well);
            assert_eq!(extent(&bypass), ((29, 40), (39, 47)), "{mode:?} bypass");
            let delete = inner(63.0, 15.0);
            let (_, cx, cy) = coverage(&rig, &img, &p, delete, well, glyph);
            assert!(
                (cx - 70.5).abs() <= 0.08 && (cy - 42.5).abs() <= 0.08,
                "{mode:?} delete centred at ({cx}, {cy})"
            );
            let solo = inner(45.0, 15.0);
            let found = inks(&rig, &img, &p, solo.0, solo.1, well);
            assert_eq!(extent(&found), SOLO_INK, "{mode:?} solo");
            let (_, _, cy) = coverage(&rig, &img, &p, solo, well, glyph);
            assert!((cy - 42.5).abs() <= 0.08, "{mode:?} solo's row {cy}");
            let (sum, cx, cy) = coverage(&rig, &img, &p, ((48.0, 51.0), solo.1), well, glyph);
            assert!(
                (sum - 11.75).abs() <= 0.3
                    && (cx - 50.23).abs() <= 0.08
                    && (cy - 42.5).abs() <= 0.08,
                "{mode:?} solo's dot: {sum} px² at ({cx}, {cy})"
            );
            let menu = inner(106.0, 15.0);
            let found = inks(&rig, &img, &p, menu.0, menu.1, well);
            assert_eq!(extent(&found), MENU_INK, "{mode:?} band menu");
            for (xs, want) in [
                ((108.0, 111.0), 109.93),
                ((112.0, 114.0), 113.5),
                ((115.0, 118.0), 117.08),
            ] {
                let (sum, cx, cy) = coverage(&rig, &img, &p, (xs, menu.1), well, glyph);
                assert!(
                    (sum - 5.31).abs() <= 0.25
                        && (cx - want).abs() <= 0.08
                        && (cy - 42.5).abs() <= 0.08,
                    "{mode:?} band menu's dot at {want}: {sum} px² at ({cx}, {cy})"
                );
            }
            // The stroke across one arm on rows 40 and 44, clear of the caps and the crossing:
            // w / sin 45° = 1.79 × √2 = 2.53 px of ink a row (2.12 at 1.5 px, 3.11 at 2.2).
            for row in [40.0, 44.0] {
                let (sum, ..) = coverage(&rig, &img, &p, ((64.0, 70.0), (row, row)), well, glyph);
                assert!(
                    (sum - 2.53).abs() <= 0.25,
                    "{mode:?} row {row}: {sum} px of ink"
                );
            }
        }
    }

    /// The chevrons' path data, drawn as the up-and-down mark at 12 px
    /// in one box at (w − 28, 18), each 4 units off its middle, stroke 1.65: ink columns w − 25.08
    /// … w − 18.93, rows 19.05 … 22.95 and 25.05 … 28.95 (rows 23, 24 clear), its axis x w − 22,
    /// its middle y 24; 25.0 px² of ink — at w 127 and at w 137 (it keeps its distance to the
    /// right edge).
    #[test]
    fn the_up_and_down_mark() {
        let down = glyphs::Shape::Path("M5 6.5 L8 9.5 L11 6.5");
        let up = glyphs::Shape::Path("M5 9.5 L8 6.5 L11 9.5");
        assert_eq!(data(&glyphs::CHEVRON_DOWN), [down]);
        assert_eq!(data(&glyphs::CHEVRON_UP), [up]);
        theme::load_fonts();
        for (mode, well, glyph, ..) in ROLES {
            for (params, width) in [(cut(), 127.0), (b1::wide_cut(), 137.0)] {
                let mut rig = rig_with(params, false, mode);
                let (img, p) = (rig.frame(), rig.placed());
                let w = p.placement.w;
                assert_eq!(w, width, "the box's width");
                // The well's straight part, clear of its r 5 corners.
                let (xs, ys) = ((w - 34.0, w - 12.0), (17.0, 30.0));
                let found = inks(&rig, &img, &p, xs, ys, well);
                drawn_in(&found, well, glyph, 0.75, &format!("{mode:?} the mark"));
                let ((x0, x1), rows) = extent(&found);
                let wi = w as i32;
                assert!(
                    (wi - 26..=wi - 25).contains(&x0) && (wi - 20..=wi - 19).contains(&x1),
                    "{mode:?} w {w}: columns {x0} … {x1}"
                );
                assert_eq!(rows, (19, 28), "{mode:?} w {w}: rows");
                assert!(
                    found.iter().all(|&(_, y, _)| y != 23 && y != 24),
                    "{mode:?} w {w}: rows 23, 24 clear between the chevrons"
                );
                let (sum, cx, cy) = coverage(&rig, &img, &p, (xs, ys), well, glyph);
                assert!((cx - (w - 22.0)).abs() <= 0.08, "{mode:?} w {w}: axis {cx}");
                assert!((cy - 24.0).abs() <= 0.08, "{mode:?} w {w}: middle {cy}");
                assert!((sum - 25.0).abs() <= 1.5, "{mode:?} w {w}: ink {sum} px²");
            }
        }
    }

    /// The slope well 33 × 14 at (w − 39, 17), r 5, `--bc-well` — columns 87 … 119 at
    /// w 126, 88 … 120 at w 127, rows 17 … 30; both press rectangles (w − 39, 17, 15, 14), (w − 21,
    /// 17, 15, 14) `UpDown`, the three columns w − 24 … w − 22 between them `Empty`; with the
    /// pointer on those columns the well is drawn at rest.
    #[test]
    fn slope_well() {
        theme::load_fonts();
        for (mode, well, ..) in ROLES {
            for (params, cols) in [(b1::cut_126(), (87.0, 119.0)), (cut(), (88.0, 120.0))] {
                let mut rig = rig_with(params, false, mode);
                let p = rig.placed();
                let w = p.placement.w;
                assert_eq!((w - 39.0, w - 7.0), cols, "the well's columns at w {w}");
                let check = |rig: &Rig, img: &[u8], what: &str| {
                    let ground = rig.px(img, at(&p, 4.0, 38.0));
                    // Rows 22 … 25: the sides' straight part (r 5 on a 14-row well).
                    for y in 22..=25 {
                        let y = y as f32;
                        for x in [cols.0, cols.1] {
                            let got = rig.px(img, at(&p, x, y));
                            assert!(near(got, well, 1), "{mode:?} {what} ({x}, {y}) {got:?}");
                        }
                        for x in [cols.0 - 1.0, cols.1 + 1.0] {
                            let got = rig.px(img, at(&p, x, y));
                            assert!(near(got, ground, 1), "{mode:?} {what} ({x}, {y}) {got:?}");
                        }
                    }
                    for y in [17.0, 30.0] {
                        let got = rig.px(img, at(&p, w - 30.0, y));
                        assert!(near(got, well, 1), "{mode:?} {what} row {y} {got:?}");
                    }
                    for y in [16.0, 31.0] {
                        let got = rig.px(img, at(&p, w - 30.0, y));
                        let t = toward(got, ground, well);
                        assert!(t < 0.5, "{mode:?} {what} row {y} {got:?}");
                    }
                };
                let img = rig.frame();
                check(&rig, &img, "shown");
                let window = |bx: f32, by: f32| {
                    let (x, y) = at(&p, bx, by);
                    Point::new(x + 0.5, y + 0.5)
                };
                let corners = [
                    (w - 39.0, 17.0),
                    (w - 25.0, 30.0),
                    (w - 21.0, 17.0),
                    (w - 7.0, 30.0),
                ];
                for (bx, by) in corners {
                    let got = p.target(window(bx, by));
                    assert_eq!(got, Some(Target::UpDown), "w {w}: ({bx}, {by})");
                }
                for bx in [w - 24.0, w - 23.0, w - 22.0] {
                    let got = p.target(window(bx, 24.0));
                    assert_eq!(got, Some(Target::Empty), "w {w}: column {bx}");
                }
                rig.to(window(w - 23.0, 24.0));
                let img = rig.frame();
                check(&rig, &img, "the pointer between the rectangles");
            }
        }
    }

    /// Its rest and engaged rows (c2; the pointed-at, pressed and open-menu rows are
    /// c3's): at rest every well `--bc-well`; bypassed, the bypass well `--c-chip-on` (D
    /// `#F2F2F2`, L `#1D1524`) with its glyph `--c-chip-on-text` (D `#0B0B0B`, L `#FFFFFF`), and
    /// nothing else of the box changes; solo held, the solo well the same. (The
    /// solo cell's colour test L-c5 is retired: these rows re-state it.)
    #[test]
    fn well_states() {
        theme::load_fonts();
        for (mode, well, _, on, on_text, _) in ROLES {
            let mut rest = rig_with(bell1(), false, mode);
            let (rest_img, p) = (rest.frame(), rest.placed());
            for (_, x, _) in WELLS {
                let got = rest.px(&rest_img, at(&p, x, 41.0));
                assert!(near(got, well, 1), "{mode:?} rest at {x}: {got:?}");
            }
            let cases = [
                ("bypassed", bypassed(), false, 27.0),
                ("solo held", bell1(), true, 45.0),
            ];
            for (what, params, solo, x) in cases {
                let mut rig = rig_with(params, solo, mode);
                let (img, q) = (rig.frame(), rig.placed());
                assert_eq!(q.rect(), p.rect(), "{mode:?} {what}: the box stays");
                for y in 40..=43 {
                    let got = rig.px(&img, at(&q, x, y as f32));
                    assert!(
                        near(got, on, 1),
                        "{mode:?} {what}: its well row {y} {got:?}"
                    );
                }
                let span = ((x, x + 14.0), ROW);
                let (xs, ys) = inner(x, 15.0);
                let found = inks(&rig, &img, &q, xs, ys, on);
                drawn_in(&found, on, on_text, 0.85, &format!("{mode:?} {what}"));
                let others = changed(&rig, &rest_img, &img, &q, Some(span));
                assert!(others.is_empty(), "{mode:?} {what}: changed at {others:?}");
            }
            // Part c3: the pointed-at, pressed and open-menu rows.
            super::c3::box_well_rows(mode);
        }
    }

    /// The solo well engaged from the press, at once, until the release
    /// — through the app: a press on the well's middle, a frame, the release, a frame.
    #[test]
    fn box_solo_engaged_while_held() {
        theme::load_fonts();
        for (mode, well, _, on, ..) in ROLES {
            let mut rig = rig_with(bell1(), false, mode);
            let p = rig.placed();
            let (x, y) = at(&p, 52.0, 41.0);
            rig.to(Point::new(x + 0.5, y + 0.5));
            rig.press(iced::mouse::Button::Left);
            let held = rig.frame();
            assert!(rig.app.param_display().expect("shown").solo, "solo held");
            let got = rig.px(&held, at(&p, 45.0, 41.0));
            assert!(near(got, on, 1), "{mode:?} held: {got:?}");
            rig.release(iced::mouse::Button::Left);
            let after = rig.frame();
            let got = rig.px(&after, at(&p, 45.0, 41.0));
            // Released with the pointer still on it: at rest, pointed at (part c3).
            let want = tint(well, POP_1, hover_op(mode));
            assert!(near(got, want, 1), "{mode:?} released: {got:?}");
        }
    }

    /// `--band-1-pop` (`#5B8CFF`, both modes): `--bc-hover` on band 1's box.
    pub(super) const POP_1: Rgb = [0x5B, 0x8C, 0xFF];

    /// The well opacities: `--op-well-hover` 0.18 D / 0.22 L.
    pub(super) fn hover_op(mode: Mode) -> f32 {
        match mode {
            Mode::Dark => 0.18,
            Mode::Light => 0.22,
        }
    }

    /// The well opacities: `--op-well-press` 0.32 D / 0.40 L.
    pub(super) fn press_op(mode: Mode) -> f32 {
        match mode {
            Mode::Dark => 0.32,
            Mode::Light => 0.40,
        }
    }

    /// `pop` at opacity `op` over the opaque `fill`, in whole levels.
    pub(super) fn tint(fill: Rgb, pop: Rgb, op: f32) -> Rgb {
        std::array::from_fn(|i| (fill[i] as f32 + op * (pop[i] - fill[i]) as f32).round() as i32)
    }

    /// The box never draws the several-bands mark — band 1's box with bands 1 and 3
    /// selected is drawn as with band 1 alone selected.
    #[test]
    fn no_several_bands_mark_in_the_box() {
        theme::load_fonts();
        let bell = |hz: f64| BandParams {
            freq_hz: hz,
            gain_db: 6.0,
            ..BandParams::default_for(Shape::Bell)
        };
        let bands = [(0, bell(300.0)), (2, bell(3000.0))];
        for (mode, ..) in ROLES {
            let mut one = shown(&bands, 0, &[0], mode);
            let mut two = shown(&bands, 0, &[0, 2], mode);
            let (a, b, p) = (one.frame(), two.frame(), one.placed());
            assert_eq!(p.rect(), two.placed().rect());
            let diff = changed(&one, &a, &b, &p, None);
            assert!(diff.is_empty(), "{mode:?}: the box differs at {diff:?}");
        }
    }

    /// `--bc-well` = the palette's `well`, `--bc-glyph` =
    /// `ink_2`, `--c-chip-on` / `--c-chip-on-text` = `bar_chip_on` / `bar_chip_on_text`,
    /// `--bc-mark` = `band_colour(i)` — each at sheet 4d's value in each mode — and the wells'
    /// two looks are made of them.
    #[test]
    fn box_roles() {
        let rgb = |c: iced::Color| [c.r, c.g, c.b].map(|v| (v * 255.0).round() as i32);
        for (mode, well, glyph, on, on_text, mark) in ROLES {
            theme::in_mode(mode, || {
                let pal = theme::palette();
                assert_eq!(rgb(pal.well), well, "{mode:?} --bc-well");
                assert_eq!(rgb(pal.ink_2), glyph, "{mode:?} --bc-glyph");
                assert_eq!(rgb(pal.bar_chip_on), on, "{mode:?} --c-chip-on");
                assert_eq!(
                    rgb(pal.bar_chip_on_text),
                    on_text,
                    "{mode:?} --c-chip-on-text"
                );
                assert_eq!(rgb(pal.band_colour(0)), mark, "{mode:?} --bc-mark band 1");
                let rest = draw::well_look(draw::Well::Rest, 0);
                let rest = [rest.fill, rest.glyph, rest.mark].map(rgb);
                assert_eq!(rest, [well, glyph, mark], "{mode:?} rest");
                let engaged = draw::well_look(draw::Well::Engaged, 0);
                let engaged = [engaged.fill, engaged.glyph, engaged.mark].map(rgb);
                assert_eq!(engaged, [on, on_text, on_text], "{mode:?} engaged");
            });
        }
    }

    /// WCAG 2 contrast of two colours.
    fn contrast(a: iced::Color, b: iced::Color) -> f32 {
        let lum = |c: iced::Color| {
            let ch = |v: f32| {
                if v <= 0.040_45 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * ch(c.r) + 0.7152 * ch(c.g) + 0.0722 * ch(c.b)
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// Sheet 4d's table, bands 1 … 8: P07 glyph / well 9.18 D,
    /// 7.15 L; P08 mark / well; P13 engaged glyph / engaged fill 17.58 D, 17.72 L; P14 engaged fill
    /// / box; P15 well / box (information) — each within 0.02 of the sheet's figure.
    #[test]
    fn box_pairs() {
        const P08: [[f32; 8]; 2] = [
            [6.22, 8.39, 9.95, 6.72, 13.63, 11.03, 6.53, 14.33],
            // Band 8's light line is `#4C7800` since §2 revision 3b: its pair on the
            // light plot (`#FFFFFF`, the light well) 5.11 → 5.26 (DESIGN.2 §2, "Rev 3b"); sheet 4d's
            // 5.11 is the old line's.
            [5.82, 5.23, 5.41, 5.92, 5.43, 5.43, 5.59, 5.26],
        ];
        const P14: [[f32; 8]; 2] = [
            [13.56, 13.02, 12.68, 13.40, 11.83, 12.45, 13.67, 11.72],
            [12.84; 8],
        ];
        const P15: [[f32; 8]; 2] = [[1.30, 1.35, 1.39, 1.31, 1.49, 1.41, 1.29, 1.50], [1.38; 8]];
        let modes = [(Mode::Dark, 9.18, 17.58), (Mode::Light, 7.15, 17.72)];
        for (m, (mode, p07, p13)) in modes.into_iter().enumerate() {
            theme::in_mode(mode, || {
                let pal = theme::palette();
                let close = |got: f32, want: f32, what: &str| {
                    assert!(
                        (got - want).abs() <= 0.02,
                        "{mode:?} {what}: {got} vs {want}"
                    );
                };
                close(contrast(pal.ink_2, pal.well), p07, "P07");
                close(contrast(pal.bar_chip_on_text, pal.bar_chip_on), p13, "P13");
                let (bg, t) = (pal.param_box_bg, pal.param_display_tint);
                for i in 0..8 {
                    let pop = pal.band_pop(i);
                    let mix = |a: f32, b: f32| a * (1.0 - t) + b * t;
                    let boxed =
                        iced::Color::from_rgb(mix(bg.r, pop.r), mix(bg.g, pop.g), mix(bg.b, pop.b));
                    let n = i + 1;
                    let mark = contrast(pal.band_colour(i), pal.well);
                    close(mark, P08[m][i], &format!("P08 band {n}"));
                    close(
                        contrast(pal.bar_chip_on, boxed),
                        P14[m][i],
                        &format!("P14 band {n}"),
                    );
                    close(
                        contrast(pal.well, boxed),
                        P15[m][i],
                        &format!("P15 band {n}"),
                    );
                }
            });
        }
    }

    /// `--sz-box-glyph` 13 → `BOX_GLYPH_PX`,
    /// `--sz-box-step-glyph` 12 → `BOX_STEP_GLYPH_PX`, `--sz-box-mark-w/h` 14 × 9 →
    /// `BOX_MARK_SIZE`, `--r-box-btn` 5 → `CELL_CORNER_RADIUS`, `--sz-box-step-h` 14 →
    /// `BOX_STEP_H`, `--sz-box-in` 6 → `BOX_INSET`, `--sw-glyph` → the glyph module's 2.2 per 16
    /// units; the up-and-down mark's halves 4 units off its middle.
    #[test]
    fn box_tokens_name_constants() {
        assert_eq!(k::BOX_GLYPH_PX, 13.0);
        assert_eq!(k::BOX_STEP_GLYPH_PX, 12.0);
        assert_eq!(k::BOX_MARK_SIZE, (14.0, 9.0));
        assert_eq!(k::CELL_CORNER_RADIUS, 5.0);
        assert_eq!(k::BOX_STEP_H, 14.0);
        assert_eq!(k::BOX_INSET, 6.0);
        assert_eq!(k::BOX_STEP_MARK_SHIFT, 4.0);
        assert_eq!((glyphs::GLYPH_STROKE, glyphs::GLYPH_UNITS), (2.2, 16.0));
        let rule = glyphs::StrokeRule::PerUnits(2.2, 16.0);
        assert_eq!(draw::BOX_GLYPH_STROKE, rule);
    }

    /// The wells' states, dark and light, as review renders (not hashed): BELL1 at rest, bypassed
    /// and with solo held; the Low Cut's slope well at w 127.
    #[cfg(feature = "render")]
    #[test]
    #[ignore = "writes review renders to $BOX_RENDERS"]
    fn box_c2_review_renders() {
        use crate::scenes::render::{self, Rendered};
        let dir = std::env::var("BOX_RENDERS").expect("BOX_RENDERS names the output directory");
        let dir = std::path::Path::new(&dir);
        theme::load_fonts();
        for (mode, tag) in [(Mode::Dark, "dark"), (Mode::Light, "light")] {
            let shots = [
                ("rest", rig_with(bell1(), false, mode)),
                ("bypassed", rig_with(bypassed(), false, mode)),
                ("solo-held", rig_with(bell1(), true, mode)),
                ("slope-well", rig_with(cut(), false, mode)),
            ];
            for (case, mut rig) in shots {
                let rgba = rig.frame();
                let png = render::encode_png(&Rendered {
                    width: WINDOW.width as u32,
                    height: WINDOW.height as u32,
                    rgba,
                })
                .expect("encoded");
                render::write_png(&dir.join(format!("c2-{case}-{tag}.png")), &png)
                    .expect("written");
            }
        }
    }
}

/// Part c3 — the wells' pointed-at, pressed and open-menu states, the fade as one opacity, the
/// timing (the well opacities). Expected levels are the
/// clauses' literals (`c2::ROLES`, `c2::POP_1`, `c2::hover_op`, `c2::press_op`).
mod c3 {
    use std::time::{Duration, Instant};

    use iced::mouse::Button;

    use super::b2::{Rig, escape};
    use super::c2::{
        POP_1, ROLES, ROW, Rgb, WELLS, at, bypassed, changed, cut, hover_op, near, press_op,
        rig_with, tint,
    };
    use super::*;
    use crate::app::Message;
    use crate::param_display::draw::{Live, ParamDisplay};
    use crate::param_display::{BoxOpen, Event as BoxEvent, Field, rows3};
    use crate::theme::{self, Mode};

    /// The window point at the centre of box px (`bx`, `by`).
    fn win(p: &PlacedBox, bx: f32, by: f32) -> Point {
        let (x, y) = at(p, bx, by);
        Point::new(x + 0.5, y + 0.5)
    }

    /// The middle of the well at box column `x`, `w` wide, on the button row.
    fn mid(p: &PlacedBox, x: f32, w: f32) -> Point {
        win(p, x + (w / 2.0).floor(), 41.0)
    }

    /// The point in the middle of `target`'s press area.
    fn on(p: &PlacedBox, target: Target) -> Point {
        let r = area(p, target).rect();
        Point::new(r.center_x(), r.center_y())
    }

    /// A point in the window clear of the box and of band 1's dot (no band hovered there).
    const AWAY: Point = Point::new(150.0, 420.0);

    /// `mode`'s roles: `--bc-well` and `--c-chip-on`.
    fn roles(mode: Mode) -> (Rgb, Rgb) {
        let r = ROLES.iter().find(|r| r.0 == mode).expect("the mode");
        (r.1, r.3)
    }

    /// The pixel of `img` at box px (`bx`, `by`) of `p` is `want` within one level.
    fn is(rig: &Rig, img: &[u8], p: &PlacedBox, (bx, by): (f32, f32), want: Rgb, what: &str) {
        let got = rig.px(img, at(p, bx, by));
        assert!(
            near(got, want, 1),
            "{what}: ({bx}, {by}) {got:?}, want {want:?}"
        );
    }

    /// Whether the right-click menu is open for band 1.
    fn band_menu_open(rig: &Rig) -> bool {
        let b = BandId::new(0).expect("band 1");
        rig.app
            .context_menu()
            .current()
            .is_some_and(|o| o.target == crate::menus::context::Target::Band(b))
    }

    /// The c3 rows in `mode` (joined to `c2::well_states`), through the app:
    /// pointed at, each of the five wells takes `--bc-hover` (band 1's pop) at `--op-well-hover`
    /// and nothing else of the box changes; the gain value pointed at changes nothing (no well);
    /// bypassed and pointed at, the tint over `--c-chip-on`; delete and the shape button pressed,
    /// the tint at `--op-well-press`, delete's while held off it too; bypass pressed, engaged at
    /// once with no tint, released off it the state before; the band-menu well pressed, its menu
    /// opens on the press and the well is engaged, untinted; the slope well pointed at, pressed,
    /// and engaged once its menu is open.
    pub(super) fn box_well_rows(mode: Mode) {
        let (well, on_fill) = roles(mode);
        let (hover, press) = (hover_op(mode), press_op(mode));
        let mut rig = rig_with(bell1(), false, mode);
        let (rest, p) = (rig.frame(), rig.placed());
        for (name, x, w) in WELLS {
            rig.to(mid(&p, x, w));
            let img = rig.frame();
            is(&rig, &img, &p, (x, 41.0), tint(well, POP_1, hover), name);
            let span = ((x, x + w - 1.0), ROW);
            let others = changed(&rig, &rest, &img, &p, Some(span));
            assert!(others.is_empty(), "{mode:?} {name} pointed: {others:?}");
        }
        rig.to(on(&p, Target::Value(Field::Gain)));
        let img = rig.frame();
        let others = changed(&rig, &rest, &img, &p, None);
        assert!(others.is_empty(), "{mode:?} the gain value: {others:?}");

        // Delete pressed: the press tint, held off it too; released off it, at rest, no delete.
        rig.to(mid(&p, 63.0, 15.0));
        rig.press(Button::Left);
        let img = rig.frame();
        is(
            &rig,
            &img,
            &p,
            (63.0, 41.0),
            tint(well, POP_1, press),
            "delete",
        );
        rig.to(p.empty);
        let img = rig.frame();
        is(
            &rig,
            &img,
            &p,
            (63.0, 41.0),
            tint(well, POP_1, press),
            "held off",
        );
        rig.release(Button::Left);
        let img = rig.frame();
        is(&rig, &img, &p, (63.0, 41.0), well, "released off");
        assert!(rig.app.param_display().is_some(), "{mode:?}: not deleted");

        // The shape button pressed: the press tint; released on it, its picker opens and the
        // button is engaged, untinted; Escape closes the picker.
        rig.to(mid(&p, 84.0, 20.0));
        rig.press(Button::Left);
        let img = rig.frame();
        is(
            &rig,
            &img,
            &p,
            (84.0, 41.0),
            tint(well, POP_1, press),
            "shape",
        );
        rig.release(Button::Left);
        let band = BandId::new(0).expect("band 1");
        assert!(rig.app.menus().picker_open(band), "{mode:?}: the picker");
        let img = rig.frame();
        is(&rig, &img, &p, (84.0, 41.0), on_fill, "shape engaged");
        rig.batch(&[escape()]);
        assert_eq!(rig.app.menus().open(), None, "{mode:?}: Escape closes it");

        // Bypass pressed: engaged at once, no tint; released off it, the state before.
        rig.to(mid(&p, 27.0, 15.0));
        rig.press(Button::Left);
        let img = rig.frame();
        is(&rig, &img, &p, (27.0, 41.0), on_fill, "bypass pressed");
        rig.to(p.empty);
        let img = rig.frame();
        is(&rig, &img, &p, (27.0, 41.0), on_fill, "bypass held off");
        rig.release(Button::Left);
        let img = rig.frame();
        is(&rig, &img, &p, (27.0, 41.0), well, "bypass released off");
        let shown = rig.app.param_display().expect("shown");
        assert!(shown.params.enabled, "{mode:?}: released off, not bypassed");

        // Bypassed and pointed at: the tint over the engaged fill.
        let mut off = rig_with(bypassed(), false, mode);
        off.to(mid(&p, 27.0, 15.0));
        let img = off.frame();
        let want = tint(on_fill, POP_1, hover);
        is(&off, &img, &p, (27.0, 41.0), want, "bypassed, pointed at");

        // The band-menu well: its press opens the menu, the well engaged and untinted; at
        // Escape it is at rest again (pointed at: the pointer is still on it).
        rig.to(mid(&p, 106.0, 15.0));
        rig.press(Button::Left);
        assert!(
            band_menu_open(&rig),
            "{mode:?}: the band menu opens on the press"
        );
        let img = rig.frame();
        is(&rig, &img, &p, (106.0, 41.0), on_fill, "the band menu open");
        rig.release(Button::Left);
        let img = rig.frame();
        is(&rig, &img, &p, (106.0, 41.0), on_fill, "released, open");
        rig.batch(&[escape()]);
        assert!(!band_menu_open(&rig), "{mode:?}: Escape");
        let img = rig.frame();
        let want = tint(well, POP_1, hover);
        is(&rig, &img, &p, (106.0, 41.0), want, "closed, pointed at");

        // The slope well (Low Cut, w 127): pointed at, pressed, open — engaged, untinted.
        let mut lc = rig_with(cut(), false, mode);
        let q = lc.placed();
        let x = q.placement.w - 39.0;
        lc.to(win(&q, x + 2.0, 23.0));
        let img = lc.frame();
        is(
            &lc,
            &img,
            &q,
            (x, 23.0),
            tint(well, POP_1, hover),
            "slope pointed",
        );
        lc.press(Button::Left);
        let img = lc.frame();
        is(
            &lc,
            &img,
            &q,
            (x, 23.0),
            tint(well, POP_1, press),
            "slope pressed",
        );
        lc.release(Button::Left);
        let opened = Instant::now();
        assert!(
            lc.app.menus().beside_box(),
            "{mode:?}: the slope menu opens"
        );
        // The press tint until the menu's first drawn frame (`box_additions`).
        let img = lc.frame();
        let want = tint(well, POP_1, press);
        is(&lc, &img, &q, (x, 23.0), want, "slope menu coming");
        until(opened, 120);
        let img = lc.frame();
        // Drawn, the menu covers the well from box y 18: its top row (17) shows it engaged.
        is(&lc, &img, &q, (x + 7.0, 17.0), on_fill, "slope menu open");
        lc.batch(&[escape()]);
        assert!(lc.app.menus().open().is_none(), "{mode:?}: Escape");
    }

    /// The two well opacities (joined to `b2::box_opacities`): the palette's
    /// `well_hover` 0.18 D / 0.22 L and `well_press` 0.32 D / 0.40 L.
    pub(super) fn well_opacities() {
        for mode in [Mode::Dark, Mode::Light] {
            let got = theme::in_mode(mode, || {
                let p = theme::palette();
                (p.well_hover, p.well_press)
            });
            assert_eq!(got, (hover_op(mode), press_op(mode)), "{mode:?}");
        }
    }

    /// The pure rule behind the rows (`draw::well_state`): a bypassed band changes only its
    /// bypass well, every well takes the hover tint pointed at, and a menu of the box open takes
    /// every hover tint away.
    #[test]
    fn box_well_state_rule() {
        use crate::param_display::draw::{Tint, Well, well_state};
        let m = model(&Regions::PRODUCT, bell1());
        let off = Model {
            params: bypassed(),
            ..m
        };
        let targets = [
            Target::Power,
            Target::Solo,
            Target::Delete,
            Target::Icon,
            Target::Menu,
            Target::UpDown,
        ];
        for t in targets {
            let rest = well_state(t, &m, Live::default());
            assert_eq!(rest, (Well::Rest, None), "{t:?}");
            let bypassed = well_state(t, &off, Live::default());
            match t {
                Target::Power => assert_eq!(bypassed, (Well::Engaged, None)),
                _ => assert_eq!(bypassed, rest, "{t:?}"),
            }
            let pointed = Live {
                pointed: Some(t),
                ..Live::default()
            };
            assert_eq!(well_state(t, &m, pointed).1, Some(Tint::Hover), "{t:?}");
            for open in [
                BoxOpen::BandMenu,
                BoxOpen::SlopeMenu,
                BoxOpen::SlopeMenuComing,
            ] {
                let open = Live {
                    open: Some(open),
                    ..pointed
                };
                assert_eq!(well_state(t, &m, open).1, None, "{t:?} {open:?}");
            }
        }
        // The c3 review's condition 3: a bypassed band, bypass pressed →
        // at rest while held (bypass engages from its press; no press tint, it acts at once).
        let held = Live {
            pressed: Some(Target::Power),
            ..Live::default()
        };
        assert_eq!(well_state(Target::Power, &off, held), (Well::Rest, None));
        // The A-13 entry and the slope timing rule: the box's slope menu coming
        // (open, not drawn yet) — every well at rest, untinted, pointed at too; the slope well's
        // click held over it (`Live::pressed`, `DrawState::live`) — at rest, the press tint; the
        // menu drawn — engaged, untinted, pointed at too.
        let coming = Live {
            open: Some(BoxOpen::SlopeMenuComing),
            ..Live::default()
        };
        for t in targets {
            let pointed = Live {
                pointed: Some(t),
                ..coming
            };
            assert_eq!(
                well_state(t, &m, pointed),
                (Well::Rest, None),
                "{t:?} coming"
            );
        }
        let clicked = Live {
            pressed: Some(Target::UpDown),
            ..coming
        };
        let want = (Well::Rest, Some(Tint::Press));
        assert_eq!(
            well_state(Target::UpDown, &m, clicked),
            want,
            "held to the menu"
        );
        let drawn = Live {
            pointed: Some(Target::UpDown),
            open: Some(BoxOpen::SlopeMenu),
            ..Live::default()
        };
        let want = (Well::Engaged, None);
        assert_eq!(
            well_state(Target::UpDown, &m, drawn),
            want,
            "the menu drawn"
        );
    }

    /// The function check: the drawn state follows the routing — a move onto each well and off,
    /// a held press, its release — each frame drawn the moment the event is routed, and every
    /// event routed as b1's checks have it (`Over` on the box, the display's own messages off
    /// it, `Delete` on the click); the pointer leaving the box with nothing published asks the
    /// layer for a redraw.
    #[test]
    fn box_well_states_follow_the_routing() {
        theme::load_fonts();
        let mode = Mode::Dark;
        let (well, _) = roles(mode);
        let mut rig = rig_with(bell1(), false, mode);
        let p = rig.placed();
        let b = BandId::new(0).expect("band 1");
        let over = vec![Message::ParamDisplay(BoxEvent::Over(b))];
        let tinted = tint(well, POP_1, hover_op(mode));
        for (name, x, w) in WELLS {
            assert_eq!(rig.to(mid(&p, x, w)), over, "{name}");
            let img = rig.frame();
            is(&rig, &img, &p, (x, 41.0), tinted, name);
            for (other, ox, _) in WELLS.iter().filter(|(n, ..)| *n != name) {
                is(&rig, &img, &p, (*ox, 41.0), well, other);
            }
        }
        let moved = rig.to(AWAY);
        let display = |m: &Message| matches!(m, Message::Interaction { .. });
        assert!(moved.iter().all(display), "off the box: {moved:?}");
        let img = rig.frame();
        for (name, x, _) in WELLS {
            is(&rig, &img, &p, (x, 41.0), well, name);
        }
        // A held press and its release on the same well: a click on delete.
        rig.to(mid(&p, 63.0, 15.0));
        assert_eq!(rig.press(Button::Left), over, "the press");
        let img = rig.frame();
        let held = tint(well, POP_1, press_op(mode));
        is(&rig, &img, &p, (63.0, 41.0), held, "held");
        let released = rig.release(Button::Left);
        assert_eq!(released, vec![Message::ParamDisplay(BoxEvent::Delete(b))]);
        assert!(rig.app.param_display().is_none(), "deleted");

        // The layer alone: the pointer leaves the box, nothing is published, a redraw is asked.
        use iced::widget::canvas::Program;
        let m = model(&Regions::PRODUCT, bell1());
        let placed = geometry(&m, WINDOW);
        let program = ParamDisplay(Some(m), None, None);
        let mut state = crate::param_display::draw::DrawState::default();
        let bounds = iced::Rectangle::new(Point::ORIGIN, WINDOW);
        let mut route = |to: Point| {
            let event = iced::Event::Mouse(iced::mouse::Event::CursorMoved { position: to });
            let cursor = iced::mouse::Cursor::Available(to);
            program
                .update(&mut state, &event, bounds, cursor)
                .map(iced::widget::Action::into_inner)
        };
        let onto = route(mid(&placed, 27.0, 15.0)).expect("taken");
        assert_eq!(onto.0, Some(Message::ParamDisplay(BoxEvent::Over(b))));
        let (message, redraw, _) = route(AWAY).expect("a redraw");
        assert_eq!(message, None, "nothing published");
        assert_eq!(redraw, iced::window::RedrawRequest::NextFrame);
        let still = route(Point::new(AWAY.x + 5.0, AWAY.y));
        assert!(still.is_none(), "no change, nothing asked");
    }

    /// The band-menu well is engaged while the band's
    /// menu is open however it opened — by a right press on the band's dot and from
    /// the well's press — and at rest again at Escape.
    #[test]
    fn the_band_menu_well_is_engaged_however_the_menu_opened() {
        theme::load_fonts();
        for (mode, well, _, on_fill, ..) in ROLES {
            let mut rig = rig_with(bell1(), false, mode);
            let p = rig.placed();
            let shown = rig.app.param_display().expect("shown");
            let layout = crate::graph::layout::Layout::new(
                WINDOW,
                &Regions::PRODUCT,
                shown.range,
                shown.view,
            );
            let dot = crate::graph::geometry::node_pos(&shown.params, &layout);
            let dot = Point::new(dot.x as f32, dot.y as f32);
            // By a right press on the dot.
            rig.to(dot);
            rig.press(Button::Right);
            rig.release(Button::Right);
            assert!(band_menu_open(&rig), "{mode:?}: by the dot");
            let img = rig.frame();
            is(&rig, &img, &p, (106.0, 41.0), on_fill, "by the dot");
            rig.batch(&[escape()]);
            assert!(!band_menu_open(&rig), "{mode:?}: Escape");
            let img = rig.frame();
            is(&rig, &img, &p, (106.0, 41.0), well, "Escape after the dot");
            // From the well.
            rig.to(mid(&p, 106.0, 15.0));
            rig.press(Button::Left);
            rig.release(Button::Left);
            assert!(band_menu_open(&rig), "{mode:?}: from the well");
            let img = rig.frame();
            is(&rig, &img, &p, (106.0, 41.0), on_fill, "from the well");
            rig.batch(&[escape()]);
            assert!(!band_menu_open(&rig), "{mode:?}: Escape");
            let img = rig.frame();
            let want = tint(well, POP_1, hover_op(mode));
            is(
                &rig,
                &img,
                &p,
                (106.0, 41.0),
                want,
                "Escape after the well (pointed at)",
            );
        }
    }

    /// The box layer alone at `m` in `mode`, no pointer, over the theme's background: its RGBA
    /// rows.
    fn layer(m: Model, mode: Mode) -> Vec<u8> {
        layer_over(m, mode, false)
    }

    /// [`layer`] over the plot's ground in `mode` (`display_bg_top`) when `plot`, else over the
    /// theme's background.
    fn layer_over(m: Model, mode: Mode, plot: bool) -> Vec<u8> {
        use iced::advanced::clipboard;
        use iced::advanced::renderer::{Headless, Style};
        use iced::theme::Base;
        use iced::widget::Canvas;
        use iced::{Length, Pixels, Renderer, mouse, window};
        use iced_test::runtime::UserInterface;
        use iced_test::runtime::user_interface::Cache;
        theme::in_mode(mode, || {
            let mut renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
                theme::FONT,
                Pixels(16.0),
                Some("tiny-skia"),
            ))
            .expect("headless renderer");
            let root: iced::Element<'_, Message> = Canvas::new(ParamDisplay(Some(m), None, None))
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
            let mut ui = UserInterface::build(root, WINDOW, Cache::default(), &mut renderer);
            let redraw = [iced::Event::Window(window::Event::RedrawRequested(
                Instant::now(),
            ))];
            let (cursor, mut messages) = (mouse::Cursor::Unavailable, Vec::new());
            let r = &mut renderer;
            let _ = ui.update(&redraw, cursor, r, &mut clipboard::Null, &mut messages);
            let theme = iced::Theme::Dark;
            let base = theme.base();
            let text_color = base.text_color;
            ui.draw(&mut renderer, &theme, &Style { text_color }, cursor);
            let ground = if plot {
                theme::palette().display_bg_top
            } else {
                base.background_color
            };
            renderer.screenshot(iced::Size::new(1187, 712), 1.0, ground)
        })
    }

    /// The RGB at window pixel (`x`, `y`) of a 1187-wide frame.
    fn px(img: &[u8], (x, y): (f32, f32)) -> Rgb {
        let i = ((y as usize) * 1187 + x as usize) * 4;
        [img[i], img[i + 1], img[i + 2]].map(i32::from)
    }

    /// `ground` + `a` × (`colour` − `ground`), whole levels.
    fn faded(ground: Rgb, colour: Rgb, a: f32) -> Rgb {
        std::array::from_fn(|i| {
            (ground[i] as f32 + a * (colour[i] - ground[i]) as f32).round() as i32
        })
    }

    /// The points the contrast clause reads on a placed box, window px: the block (4, 38), the edge (the
    /// outline's first column on the middle row), the bypass well (27, 41) and the chip's second
    /// column on its middle row (clear of the digits).
    fn points(p: &PlacedBox) -> [(&'static str, (f32, f32)); 4] {
        let pl = &p.placement;
        let chip = rows3::CELLS.chip.cell(pl.x0, pl.top, pl.w);
        [
            ("block", at(p, 4.0, 38.0)),
            ("edge", at(p, 0.0, (pl.h / 2.0).floor())),
            ("well", at(p, 27.0, 41.0)),
            ("chip", (chip.x.0 + 1.0, chip.y.0 + 8.0)),
        ]
    }

    /// One opacity on the whole box — at α 0.5 the block, the edge, a well (at rest and
    /// engaged) and the chip each = ground + 0.5 × (its colour at α 1 − ground) ± 1 level: no fill
    /// shows double.
    #[test]
    fn box_one_opacity() {
        theme::load_fonts();
        for mode in [Mode::Dark, Mode::Light] {
            for params in [bell1(), bypassed()] {
                let m = model(&Regions::PRODUCT, params);
                let p = geometry(&m, WINDOW);
                let (full, half) = (layer(m, mode), layer(Model { alpha: 0.5, ..m }, mode));
                let ground = px(&full, (p.placement.x0 - 4.0, p.placement.top + 20.0));
                for (name, q) in points(&p) {
                    let want = faded(ground, px(&full, q), 0.5);
                    let got = px(&half, q);
                    assert!(
                        near(got, want, 1),
                        "{mode:?} {name}: {got:?}, want {want:?}"
                    );
                }
            }
        }
    }

    /// The app's box after the pointer left band 1's dot, its hold over and `into` ms into its
    /// fade: the rig and its α.
    fn fading(mode: Mode, into: u64) -> (Rig, f32) {
        let mut rig = rig_with(bell1(), false, mode);
        rig.to(AWAY);
        let t0 = Instant::now();
        let hold = Duration::from_millis(crate::param_display::constants::HOLD_MS + into);
        for now in [t0, t0 + hold] {
            rig.app.update(Message::Tick(now));
        }
        let a = rig.app.param_display().expect("fading").alpha;
        (rig, a)
    }

    /// The box's α is the visibility machine's (100 ms into the 200 ms fade: 0.5),
    /// and the chip shares it — the chip, the block, the edge and a well each at ground + α ×
    /// (colour − ground). Values changing at once while shown is `c1::box_values_in_the_
    /// formats`' "at once" row (a host Q change drawn in the next frame).
    #[test]
    fn box_timing_shares_the_machine() {
        theme::load_fonts();
        for mode in [Mode::Dark, Mode::Light] {
            let mut shown = rig_with(bell1(), false, mode);
            let (full, p) = (shown.frame(), shown.placed());
            let (mut rig, a) = fading(mode, 100);
            assert!((a - 0.5).abs() < 1e-3, "{mode:?}: α {a}");
            let (img, ground) = (rig.frame(), rig.frame_without_the_box());
            for (name, q) in points(&p) {
                let want = faded(px(&ground, q), px(&full, q), a);
                let got = px(&img, q);
                assert!(
                    near(got, want, 1),
                    "{mode:?} {name}: {got:?}, want {want:?}"
                );
            }
        }
    }

    /// A first and a last column or row, box px.
    type Ends = (i32, i32);

    /// The ink of each of `p`'s texts in `img` (a frame 1187 wide): its text and its ink's first
    /// and last column and row, box px. A text's region: its advance box's columns, one more on
    /// the left (clear of the edge's corner on the right), and its cap box's rows from two above
    /// to three below. A pixel's coverage is its deviation from the box's ground (its empty point,
    /// at the frame's α) on its worst channel over the region's strongest — the same at any α, the
    /// text and the block faded alike; an ink row or column is one whose coverage sums to at least
    /// [`INK_SUM`] px (a sum, so that 8-bit steps at α 0.25 do not decide it).
    fn text_ink(img: &[u8], p: &PlacedBox) -> Vec<(String, Ends, Ends)> {
        use crate::param_display::layout::Anchor;
        let (x0, top) = (p.placement.x0 as i32, p.placement.top as i32);
        let ground = px(img, (p.empty.x.floor(), p.empty.y.floor()));
        let dev = |x: i32, y: i32| {
            let c = px(img, (x as f32, y as f32));
            (0..3).map(|i| (c[i] - ground[i]).abs()).max().unwrap_or(0)
        };
        let mut out = Vec::new();
        for item in &p.items {
            let Item::Text {
                text,
                anchor,
                cap_top,
                role,
            } = item
            else {
                continue;
            };
            let look = draw::box_text(BoxInterior::Rows3, *role);
            let adv = crate::bar::draw::advance(text, look.font, look.px);
            let (c0, c1) = match *anchor {
                Anchor::Right(c) => (c + 1.0 - adv, c + 1.0),
                Anchor::Left(c) => (c, c + adv),
            };
            let (cols, rows) = (
                c0.floor() as i32 - 1..=c1.ceil() as i32,
                *cap_top as i32 - 2..=(cap_top + look.rows).ceil() as i32 + 3,
            );
            let strongest = (rows.clone())
                .flat_map(|y| cols.clone().map(move |x| dev(x, y)))
                .max()
                .unwrap_or(1)
                .max(1) as f32;
            let cover = |x: i32, y: i32| dev(x, y) as f32 / strongest;
            let ink = |sums: Vec<(i32, f32)>, from: i32| {
                let mut on = sums.iter().filter(|s| s.1 >= INK_SUM).map(|s| s.0 - from);
                let first = on.next().expect("ink");
                (first, on.next_back().unwrap_or(first))
            };
            let row_sums = (rows.clone())
                .map(|y| (y, cols.clone().map(|x| cover(x, y)).sum()))
                .collect();
            let col_sums = (cols.clone())
                .map(|x| (x, rows.clone().map(|y| cover(x, y)).sum()))
                .collect();
            out.push((text.clone(), ink(col_sums, x0), ink(row_sums, top)));
        }
        out
    }

    /// The coverage (px) a row or column of a text sums to for [`text_ink`] to count it as ink:
    /// measured on band 1's Bell box, both modes, α 1 … 0.25, the rows and columns at its ink's
    /// ends sum to 1.03 … 2.8 (the faintest `Ctrl`'s last column) and those just outside to 0.20 …
    /// 0.65 (the value line's row 13), each within 0.04 across α — 0.8 sits clear of both.
    const INK_SUM: f32 = 0.8;

    /// Band 1's Bell box (`bell1`) at α 1 in a 1187 × 712 window: each text's ink, box px
    /// (measured, both modes): the value line on rows 4 … 12 (cap box 5 … 13,
    /// the digits' overshoot a row above), `Q: 1.000` on 19 … 29 (cap box 20 … 28, its tail
    /// below), `Ctrl` on 21 … 27 (cap box 21 … 28).
    const TEXT_INK_AT_1: [(&str, Ends, Ends); 4] = [
        ("1000.0 Hz", (7, 60), (4, 12)),
        ("+6.00 dB", (72, 119), (4, 12)),
        ("Q: 1.000", (6, 51), (19, 29)),
        ("Ctrl", (60, 77), (21, 27)),
    ];

    /// Band 1's Bell
    /// box at α 0.75, 0.5 and 0.25 over the plot's ground — the value line's, the `Q` line's and
    /// `Ctrl`'s ink take the columns and rows they take at α 1, the measured [`TEXT_INK_AT_1`],
    /// both modes.
    #[test]
    fn text_does_not_move() {
        theme::load_fonts();
        for mode in [Mode::Dark, Mode::Light] {
            let m = model(&Regions::PRODUCT, bell1());
            let p = geometry(&m, WINDOW);
            for a in [1.0, 0.75, 0.5, 0.25] {
                let ink = text_ink(&layer_over(Model { alpha: a, ..m }, mode, true), &p);
                let got: Vec<_> = (ink.iter()).map(|(t, x, y)| (t.as_str(), *x, *y)).collect();
                assert_eq!(got, TEXT_INK_AT_1, "{mode:?} α {a}");
            }
        }
    }

    /// The cause: the texts' rows follow the box wherever it is placed. Band 1's
    /// Bell at every box top its gain reaches (−12 … +12 dB in 0.05 dB steps): each text's first
    /// and last ink row are [`TEXT_INK_AT_1`]'s. Drawn as a centre the renderer halved back (its
    /// glyph rows truncated), `Ctrl` sat a row higher at box tops 104 … 107 — and a whole-pixel
    /// frame translation moved the value line or `Ctrl` too (`box-states` board 13).
    #[test]
    fn text_rows_follow_the_box() {
        theme::load_fonts();
        let want: Vec<_> = TEXT_INK_AT_1.iter().map(|t| t.2).collect();
        let mut tops = Vec::new();
        for step in -240..=240 {
            let params = BandParams {
                gain_db: f64::from(step) * 0.05,
                ..bell1()
            };
            let m = model(&Regions::PRODUCT, params);
            let p = geometry(&m, WINDOW);
            if tops.contains(&p.placement.top) {
                continue;
            }
            tops.push(p.placement.top);
            let rows: Vec<_> = (text_ink(&layer_over(m, Mode::Dark, true), &p).iter())
                .map(|t| t.2)
                .collect();
            assert_eq!(rows, want, "box top {}", p.placement.top);
        }
        assert!(
            tops.contains(&104.0) && tops.contains(&107.0) && tops.len() > 300,
            "the tops reached: {} ({:?} …)",
            tops.len(),
            tops.first()
        );
    }

    /// Band 1.
    fn one() -> BandId {
        BandId::new(0).expect("band 1")
    }

    /// Where a test opens the box's slope menu beside it (the place is not read here).
    const BESIDE: crate::menus::BoxAnchor =
        crate::menus::BoxAnchor::Beside(Point::new(700.0, 300.0));

    /// The slope row a test chooses: the Low Cut's current 48 dB/oct (a click on it changes
    /// nothing and still closes the menu with its fade-out).
    const ROW_48: crate::menus::Item =
        crate::menus::Item::Slope(sauceeq_dsp::band::Slope::DbPerOct(48.0));

    /// The slope timing rule (the c3 review's condition 2; the A-13
    /// entry): `Menus::slope_shown_beside_box` on its clock. Open: false at +75 and +76 ms (the
    /// fade-in's delay, 76 ms: α 0), true past it, the frames running across that edge;
    /// closed by a row's click: true to +268 ms and false from 69 + 200 = 269 ms (its fade-out's
    /// end), the frames running to that edge; Escape or a press outside (`Event::Dismiss`): false
    /// at once, also past the delay; another menu opening during the fade-out: false at once;
    /// another band and the panel's slope menu: never.
    #[test]
    fn slope_timing_the_query() {
        use crate::menus::{Event as MenuEvent, MenuKind, Menus};
        let rig = super::b2::hovered(cut(), WINDOW, Mode::Dark, true);
        let eq = rig.app.state();
        let two = BandId::new(1).expect("band 2");
        let ms = Duration::from_millis;
        let shown = |m: &Menus, at| m.slope_shown_beside_box_at(one(), at);
        let mut menus = Menus::default();
        let t0 = Instant::now();
        menus.open_from_box(eq, one(), BESIDE);
        let t1 = Instant::now();
        assert!(menus.open().is_some(), "opened");
        assert!(!shown(&menus, t0), "at the opening");
        assert!(!shown(&menus, t0 + ms(75)), "+75 ms");
        assert!(!shown(&menus, t0 + ms(76)), "+76 ms: the delay's end, α 0");
        assert!(shown(&menus, t1 + ms(77)), "+77 ms: drawn");
        assert!(shown(&menus, t1 + ms(10_000)), "open, drawn");
        assert!(
            menus.animating_at(t1 + ms(77)),
            "the frames run across the arrival"
        );
        let other = menus.slope_shown_beside_box_at(two, t1 + ms(100));
        assert!(!other, "another band");

        // A click on a row: drawn to its fade-out's end, the frames running to it.
        let c0 = Instant::now();
        menus.on_event(eq, MenuEvent::Choose(ROW_48));
        let c1 = Instant::now();
        assert_eq!(menus.open(), None, "closed by the row");
        assert!(shown(&menus, c1), "the click's frame: still drawn");
        assert!(
            shown(&menus, c0 + ms(268)),
            "+268 ms: the fade's last opacity"
        );
        assert!(
            menus.animating_at(c0 + ms(268)),
            "the frames run to the edge"
        );
        assert!(!shown(&menus, c1 + ms(269)), "+269 ms: gone");
        assert!(!menus.slope_shown_beside_box_at(two, c1), "another band");

        // Escape or a press outside (both `Dismiss`): false at once, before and past the delay.
        for wait in [0, 100] {
            menus.open_from_box(eq, one(), BESIDE);
            let t = Instant::now() + ms(wait);
            assert_eq!(shown(&menus, t), wait > 76, "before the close, +{wait} ms");
            menus.on_event(eq, MenuEvent::Dismiss);
            for d in [0, 100, 200] {
                assert!(!shown(&menus, t + ms(d)), "dismissed at +{wait}, +{d} ms");
            }
        }

        // Another menu opening during the fade-out cuts it (the layer draws one menu).
        menus.open_from_box(eq, one(), BESIDE);
        menus.on_event(eq, MenuEvent::Choose(ROW_48));
        menus.toggle(eq, MenuKind::Shape);
        assert_eq!(
            menus.kind(),
            Some(MenuKind::Shape),
            "the panel's shape menu"
        );
        let t = Instant::now();
        assert!(!shown(&menus, t), "the shape menu open");
        menus.on_event(eq, MenuEvent::Dismiss);
        assert!(!shown(&menus, t), "and closed");

        // The panel's slope menu is not the box's.
        menus.toggle(eq, MenuKind::Slope);
        let panel = menus.panel_kind();
        assert_eq!(panel, Some(MenuKind::Slope), "the panel's slope menu");
        assert!(
            !shown(&menus, Instant::now() + ms(200)),
            "open on the panel"
        );
        menus.on_event(eq, MenuEvent::Choose(ROW_48));
        assert!(!shown(&menus, Instant::now()), "its row clicked");
    }

    /// The query against the menu layer's own drawing (`menus::Fade`, the frame clock), frames at
    /// 60 Hz from the first after the opening: in every frame the query is true exactly when the
    /// layer draws the box's slope menu — first at frame 5 (83.3 ms, the first past 76 ms), last
    /// after a row's click at frame 16 (266.7 ms, the last before 269 ms).
    #[test]
    fn slope_timing_follows_the_fade() {
        use crate::menus::{Event as MenuEvent, Fade, Menus};
        let rig = rig_with(cut(), false, Mode::Dark);
        let eq = rig.app.state();
        let frame = Duration::from_micros(16_667);
        let (mut menus, mut fade) = (Menus::default(), Fade::default());
        fade.see(None);
        // The opening click (its press reaches the layer) and the frame of its own pass.
        fade.pressed();
        menus.open_from_box(eq, one(), BESIDE);
        fade.see(menus.open().map(|o| o.serial));
        let f0 = Instant::now();
        let mut first = None;
        for k in 0..30 {
            let at = f0 + frame * k;
            fade.frame(at);
            let drawn = fade.opening() > 0.0;
            let got = menus.slope_shown_beside_box_at(one(), at);
            assert_eq!(got, drawn, "opening, frame {k}");
            first = first.or(drawn.then_some(k));
        }
        assert_eq!(first, Some(5), "the menu's first drawn frame");
        // A click on a row: the layer fades the menu out from the next frame.
        fade.pressed();
        fade.clicked();
        menus.on_event(eq, MenuEvent::Choose(ROW_48));
        fade.see(None);
        let c0 = Instant::now();
        let mut last = None;
        for k in 0..30 {
            let at = c0 + frame * k;
            fade.frame(at);
            let drawn = fade.closing().is_some();
            let got = menus.slope_shown_beside_box_at(one(), at);
            assert_eq!(got, drawn, "closing, frame {k}");
            last = if drawn { Some(k) } else { last };
        }
        assert_eq!(last, Some(16), "the fade-out's last drawn frame");
    }

    /// `box_open_at` reads the query (the A-13 entry): the box's slope menu open and
    /// not drawn yet is `SlopeMenuComing`, drawn `SlopeMenu`, through a row click's fade-out
    /// `SlopeMenu`, after it and after Escape `None`; another band's box shows none of it.
    #[test]
    fn slope_timing_box_open() {
        use crate::menus::{Event as MenuEvent, Menus};
        use crate::param_display::box_open_at;
        let rig = rig_with(cut(), false, Mode::Dark);
        let (eq, context) = (rig.app.state(), rig.app.context_menu());
        let shown = rig.app.param_display().expect("the box");
        let other = Model {
            band: BandId::new(1).expect("band 2"),
            ..shown
        };
        let ms = Duration::from_millis;
        let mut menus = Menus::default();
        let t0 = Instant::now();
        menus.open_from_box(eq, one(), BESIDE);
        let t1 = Instant::now();
        let open = |m: &Menus, b: &Model, at| box_open_at(Some(b), context, m, at);
        let coming = Some(BoxOpen::SlopeMenuComing);
        assert_eq!(open(&menus, &shown, t0 + ms(75)), coming, "+75 ms");
        let drawn = Some(BoxOpen::SlopeMenu);
        assert_eq!(open(&menus, &shown, t1 + ms(77)), drawn, "+77 ms");
        assert_eq!(
            open(&menus, &other, t1 + ms(77)),
            None,
            "another band's box"
        );
        assert_eq!(box_open_at(None, context, &menus, t1), None, "no box");
        let c0 = Instant::now();
        menus.on_event(eq, MenuEvent::Choose(ROW_48));
        let c1 = Instant::now();
        assert_eq!(open(&menus, &shown, c0 + ms(268)), drawn, "the fade-out");
        assert_eq!(open(&menus, &shown, c1 + ms(269)), None, "the fade's end");
        menus.open_from_box(eq, one(), BESIDE);
        let t = Instant::now();
        menus.on_event(eq, MenuEvent::Dismiss);
        assert_eq!(open(&menus, &shown, t), None, "Escape: at once");
    }

    /// Waits until `ms` milliseconds have passed since `since` (the rig's frames read the clock).
    fn until(since: Instant, ms: u64) {
        let at = since + Duration::from_millis(ms);
        std::thread::sleep(at.saturating_duration_since(Instant::now()));
    }

    /// A pixel inside the box's slope menu open on `rig`: its first row, 2 px in.
    fn menu_px(rig: &Rig) -> (f32, f32) {
        let menus = rig.app.menus();
        let m = crate::menus::Model::of(rig.app.state(), &Regions::PRODUCT, menus);
        let m = m.expect("the menu");
        let place = m.place(WINDOW).expect("placed");
        let r = crate::menus::row_rect(m.frame(), place.origin, 0);
        (r.x + 2.0, r.center_y())
    }

    /// A-03 with the box (the chip in its fade: `box_timing_shares_the_machine`), A-13's slope-well entry
    /// and the slope timing rule, through the app, from the well and from the slope value: the frame after the
    /// opening click (the menu not drawn yet, `menus::FADE_IN_DELAY_MS`) shows the well in its
    /// press tint when the well was clicked, at rest when the value was; a frame 120 ms later
    /// (the menu drawn, α (120 − 76) / 180) shows it engaged; Escape and a press outside: at rest
    /// in the next frame, Escape also before the menu is drawn; a click on a row: engaged in the
    /// frames of its fade-out (the click's, +150 ms) and at rest once it has ended (+300 ms, past
    /// 69 + 200). The exact edges are the query's (`slope_timing_the_query`,
    /// `slope_timing_follows_the_fade`).
    #[test]
    fn box_additions() {
        theme::load_fonts();
        for (mode, well, _, on_fill, ..) in ROLES {
            let pressed = tint(well, POP_1, press_op(mode));
            let pointed = tint(well, POP_1, hover_op(mode));
            let mut rig = rig_with(cut(), false, mode);
            let p = rig.placed();
            let x = p.placement.w - 39.0;
            // The slope well's top row (box y 17), the one the drawn menu leaves
            // uncovered: its top lies at box y 18 (place 1, `menus::BOX_MENU_BELOW`).
            let top = (x + 7.0, 17.0);
            let from_well = win(&p, x + 2.0, 23.0);
            let from_value = on(&p, Target::Value(Field::Slope));
            for (from, coming, closed, name) in [
                (from_well, pressed, pointed, "from the well"),
                (from_value, well, well, "from the value"),
            ] {
                // Escape before the menu is drawn: at rest at once (pointed at on the well).
                rig.click(from);
                assert!(rig.app.menus().beside_box(), "{mode:?}: {name}");
                let img = rig.frame();
                is(&rig, &img, &p, top, coming, "the menu not drawn yet");
                rig.batch(&[escape()]);
                assert!(rig.app.menus().open().is_none(), "{mode:?}: Escape");
                let img = rig.frame();
                is(&rig, &img, &p, top, closed, "Escape before it is drawn");

                // Open: the press tint (from the well) until the menu is drawn, then engaged.
                // A separate click, not the second of a double-click (which opens a field).
                crate::smoke_tests::past_double_click_window();
                rig.click(from);
                let opened = Instant::now();
                let spot = menu_px(&rig);
                let img = rig.frame();
                let ground = rig.px(&img, spot);
                is(&rig, &img, &p, top, coming, "the menu not drawn yet");
                until(opened, 120);
                let img = rig.frame();
                assert_ne!(
                    rig.px(&img, spot),
                    ground,
                    "{mode:?} {name}: the menu drawn"
                );
                is(&rig, &img, &p, top, on_fill, "the menu drawn");
                rig.to(AWAY);
                rig.batch(&[escape()]);
                assert!(rig.app.menus().open().is_none(), "{mode:?}: Escape");
                let img = rig.frame();
                is(&rig, &img, &p, top, well, "Escape");
            }

            // A press outside: at rest at once.
            rig.click(from_well);
            let opened = Instant::now();
            rig.frame();
            until(opened, 120);
            let img = rig.frame();
            is(
                &rig,
                &img,
                &p,
                top,
                on_fill,
                "drawn, before the press outside",
            );
            rig.click(AWAY);
            assert!(
                rig.app.menus().open().is_none(),
                "{mode:?}: a press outside"
            );
            let img = rig.frame();
            is(&rig, &img, &p, top, well, "a press outside");

            // A click on a row: engaged until the menu's fade-out has ended.
            rig.click(from_well);
            let opened = Instant::now();
            let spot = menu_px(&rig);
            rig.frame();
            until(opened, 120);
            rig.frame();
            let [_, release] = rig.click(Point::new(spot.0, spot.1));
            let clicked = Instant::now();
            let chose = |m: &Message| matches!(m, Message::Menu(crate::menus::Event::Choose(_)));
            assert!(release.iter().any(chose), "{mode:?}: a row: {release:?}");
            assert!(
                rig.app.menus().open().is_none(),
                "{mode:?}: closed by the row"
            );
            let img = rig.frame();
            is(&rig, &img, &p, top, on_fill, "the row's click");
            until(clicked, 150);
            // A slow machine (a CI runner) can be past the fade-out (+268 ms) by now: the
            // pixel is checked only while the frame is drawn inside it.
            let inside = clicked.elapsed() < Duration::from_millis(240);
            let img = rig.frame();
            if inside {
                is(&rig, &img, &p, top, on_fill, "the menu fading out");
            }
            until(clicked, 300);
            let img = rig.frame();
            is(&rig, &img, &p, top, well, "the fade-out has ended");
        }
    }

    /// The box's slope menu opened from the well on `rig` and drawn (+120 ms), then a click on
    /// its first row: the click's start (before its press) and the slope its release chose.
    fn choose_first_row(rig: &mut Rig, p: &PlacedBox) -> (Instant, sauceeq_dsp::band::Slope) {
        let x = p.placement.w - 39.0;
        rig.click(win(p, x + 2.0, 23.0));
        let opened = Instant::now();
        let spot = menu_px(rig);
        rig.frame();
        until(opened, 120);
        rig.frame();
        let row = Point::new(spot.0, spot.1);
        let c0 = Instant::now();
        let [_, release] = rig.click(row);
        let chosen = release.iter().find_map(|m| match m {
            Message::Menu(crate::menus::Event::Choose(crate::menus::Item::Slope(s))) => Some(*s),
            _ => None,
        });
        let chosen = chosen.expect("the row's click chooses a slope");
        (c0, chosen)
    }

    /// The slope band 1 holds on `rig`.
    fn slope(rig: &Rig) -> sauceeq_dsp::band::Slope {
        rig.app.state().snapshot.band(one()).params.slope
    }

    /// The slope well after a double click (a built audit's finding; the A-13 entry: the well at rest "at
    /// once, in the frame the slope menu is gone"), through the app in both modes: a click on a
    /// row of the box's slope menu, then the second press of the double-click on the same row at
    /// +100 ms and at +250 ms (inside the 69 + 200 ms fade-out): that press publishes
    /// `Event::FadeCut` and nothing else, opens nothing, ends the query and the menus' frames,
    /// and the well is at rest in its frame and after its release; the band's slope is the
    /// first click's choice, set once (the second press and release send the host nothing).
    #[test]
    fn fix_slope_doubleclick_well_at_rest_with_the_cut() {
        use crate::menus::Event as MenuEvent;
        theme::load_fonts();
        for (mode, well, _, on_fill, ..) in ROLES {
            for second in [100, 250] {
                let what = format!("{mode:?} +{second} ms");
                let mut rig = rig_with(cut(), false, mode);
                let p = rig.placed();
                let top = (p.placement.w - 39.0 + 7.0, 17.0);
                assert_eq!(slope(&rig), sauceeq_dsp::band::Slope::DbPerOct(48.0));
                let calls = rig.mock.calls().len();
                let (c0, chosen) = choose_first_row(&mut rig, &p);
                assert_ne!(chosen, sauceeq_dsp::band::Slope::DbPerOct(48.0), "{what}");
                assert_eq!(
                    slope(&rig),
                    chosen,
                    "{what}: the first click sets the slope"
                );
                let after_click = rig.mock.calls();
                assert!(after_click.len() > calls, "{what}: the host told");
                let img = rig.frame();
                is(&rig, &img, &p, top, on_fill, "the row's click");
                assert!(rig.app.menus().slope_shown_beside_box(one()), "{what}");

                until(c0, second);
                let got = rig.press(Button::Left);
                assert_eq!(got, vec![Message::Menu(MenuEvent::FadeCut)], "{what}");
                let menus = rig.app.menus();
                assert_eq!(menus.open(), None, "{what}: the press opens nothing");
                assert!(!menus.slope_shown_beside_box(one()), "{what}: the cut");
                assert!(!menus.animating(), "{what}: no frames owed for the fade");
                let img = rig.frame();
                is(&rig, &img, &p, top, well, "the second press's frame");
                assert!(rig.release(Button::Left).is_empty(), "{what}: its release");
                let img = rig.frame();
                is(&rig, &img, &p, top, well, "after its release");
                assert!(!rig.app.menus().slope_shown_beside_box(one()), "{what}");
                assert_eq!(rig.mock.calls(), after_click, "{what}: nothing more set");
                assert_eq!(slope(&rig), chosen, "{what}: the first click's choice");
            }
        }
    }

    /// The control: a single click on a row keeps the well engaged through
    /// the fade-out as before — the query true at +268 ms from before the click (the fade's
    /// last opacity, `slope_timing_the_query`), the frames running to it, the well
    /// engaged in a frame at +150 ms, at rest once the fade has ended (+300 ms).
    #[test]
    fn fix_slope_doubleclick_single_click_keeps_the_fade() {
        theme::load_fonts();
        for (mode, well, _, on_fill, ..) in ROLES {
            let mut rig = rig_with(cut(), false, mode);
            let p = rig.placed();
            let top = (p.placement.w - 39.0 + 7.0, 17.0);
            let (c0, chosen) = choose_first_row(&mut rig, &p);
            let at = c0 + Duration::from_millis(268);
            let menus = rig.app.menus();
            assert!(
                menus.slope_shown_beside_box_at(one(), at),
                "{mode:?}: +268 ms"
            );
            assert!(
                menus.animating_at(at),
                "{mode:?}: the frames run to +268 ms"
            );
            until(c0, 150);
            // A slow machine (a CI runner) can be past the fade-out (+268 ms) by now: the
            // pixel is checked only while the frame is drawn inside it.
            let inside = c0.elapsed() < Duration::from_millis(240);
            let img = rig.frame();
            if inside {
                is(&rig, &img, &p, top, on_fill, "the menu fading out");
            }
            until(c0, 300);
            let img = rig.frame();
            is(&rig, &img, &p, top, well, "the fade-out has ended");
            assert_eq!(slope(&rig), chosen, "{mode:?}");
        }
    }
}

/// The box's shape picker: a click on the shape button opens it above or below the box; a click on
/// a cell sets that shape (one undo state, one host gesture) and closes it; Escape, a press outside
/// it and a second click on the shape button close it with no change; the shape button is engaged
/// while it is open. Expected values are the picker's own numbers, written out: 126 × 46, cells
/// 22 × 18 at x 4 + 24 (k mod 5), y 4 + 20 ⌊k / 5⌋, the shapes in menu order with Bell first; above
/// its box (rows t − 50 … t − 5) only for a box above its node with t ≥ 79, else from the box's
/// last row + 5.
mod d1 {
    use std::time::{Duration, Instant};

    use iced::Rectangle;
    use iced::mouse::Button;

    use super::b2::{Rig, centre_of, escape};
    use super::c1::{INK_LEVELS, drawn_in, extent};
    use super::c2::{POP_1, ROLES, Rgb, at, hover_op, near, press_op, rig_with, tint};
    use super::*;
    use crate::app::Message;
    use crate::backend::{BandParam, Call, ParamId};
    use crate::menus::{self, Item as MenuItem, MenuKind, Spot};
    use crate::param_display::BoxOpen;
    use crate::param_display::constants as k;
    use crate::param_display::draw::{Tint, Well};
    use crate::param_display::picker::{self, PickerFrom};
    use crate::param_display::placement::{self, Placement, Side};
    use crate::theme::{self, Mode};

    /// Band 1.
    fn one() -> BandId {
        BandId::new(0).expect("band 1")
    }

    /// A box w 126 at column 500, top row `top`, on `side` of its node.
    fn a_box(top: f32, side: Side) -> Placement {
        Placement {
            x0: 500.0,
            top,
            w: 126.0,
            h: 54.0,
            side,
            pointer: None,
            field_cap_rows: 8.0,
        }
    }

    /// The picker of `p` on the product layout in the 1187 × 712 window: its first and last rows.
    fn rows_of(p: &Placement) -> (f32, f32) {
        let r = picker::place(p, Regions::PRODUCT.hover_box.picker, WINDOW);
        (r.y, r.y + r.height - 1.0)
    }

    /// The picker the app has open, as placed.
    fn open_picker(rig: &Rig) -> PickerFrom {
        let open = rig.app.menus().open().expect("a menu open");
        match open.anchor {
            menus::Anchor::Picker(from) => from,
            other => panic!("not the picker: {other:?}"),
        }
    }

    /// The window point in the middle of cell `n` of the picker `from`.
    fn cell_mid(from: PickerFrom, n: usize) -> Point {
        picker::cell(from.rect.position(), n).center()
    }

    /// The picker's size, its ten cells' places and size, their order (the shapes' menu order,
    /// Bell first), the current shape's cell engaged, each cell's states and what a point is on.
    #[test]
    fn picker_cells() {
        assert_eq!(k::PICK_SIZE, (126.0, 46.0));
        let o = Point::new(300.0, 100.0);
        let cells: Vec<(f32, f32, f32, f32)> = (0..10)
            .map(|n| picker::cell(o, n))
            .map(|r| (r.x - o.x, r.y - o.y, r.width, r.height))
            .collect();
        let want: Vec<(f32, f32, f32, f32)> = [4.0, 24.0]
            .into_iter()
            .flat_map(|y| [4.0, 28.0, 52.0, 76.0, 100.0].map(|x| (x, y, 22.0, 18.0)))
            .collect();
        assert_eq!(cells, want);
        assert_eq!(Shape::ALL.len(), 10, "ten cells");
        // Order and the current cell: the shape menu's rows for a Low Cut.
        let rows = menus::rows(MenuKind::Shape, &low_cut()).expect("rows");
        let order: Vec<MenuItem> = rows.iter().map(|r| r.item).collect();
        let want = [
            Shape::Bell,
            Shape::LowShelf,
            Shape::LowCut,
            Shape::HighShelf,
            Shape::HighCut,
            Shape::Notch,
            Shape::BandPass,
            Shape::TiltShelf,
            Shape::FlatTilt,
            Shape::AllPass,
        ]
        .map(MenuItem::Shape);
        assert_eq!(order, want);
        let current: Vec<usize> = (rows.iter().enumerate())
            .filter(|(_, r)| r.current)
            .map(|(n, _)| n)
            .collect();
        assert_eq!(current, [2], "the Low Cut's cell");
        // The states: engaged for the current shape, the hover tint with no press held, the press
        // tint on the held cell (none elsewhere while a press is held), over the engaged fill too.
        assert_eq!(
            picker::cell_state(true, 2, None, None),
            (Well::Engaged, None)
        );
        assert_eq!(picker::cell_state(false, 3, None, None), (Well::Rest, None));
        let hover = Some(Tint::Hover);
        assert_eq!(
            picker::cell_state(false, 3, Some(3), None),
            (Well::Rest, hover)
        );
        assert_eq!(
            picker::cell_state(true, 2, Some(2), None),
            (Well::Engaged, hover)
        );
        let press = Some(Tint::Press);
        assert_eq!(
            picker::cell_state(false, 3, Some(3), Some(3)),
            (Well::Rest, press)
        );
        assert_eq!(
            picker::cell_state(false, 3, Some(3), Some(4)),
            (Well::Rest, None)
        );
        // What a point is on: a cell, the block between the cells, the shape button, outside.
        let from = PickerFrom {
            rect: Rectangle::new(o, Size::new(126.0, 46.0)),
            button: Rectangle::new(Point::new(584.0, 234.0), Size::new(20.0, 16.0)),
        };
        let spot = |x: f32, y: f32| picker::spot(from, 10, Point::new(o.x + x, o.y + y));
        assert_eq!(spot(4.0, 4.0), Spot::Row(0));
        assert_eq!(spot(25.9, 21.9), Spot::Row(0));
        assert_eq!(spot(26.0, 10.0), Spot::Frame, "the 2 px between cells");
        assert_eq!(spot(100.0, 24.0), Spot::Row(9));
        assert_eq!(spot(121.5, 41.5), Spot::Row(9));
        assert_eq!(spot(1.0, 1.0), Spot::Frame, "the pad");
        assert_eq!(spot(126.0, 10.0), Spot::Outside);
        let on_button = picker::spot(from, 10, Point::new(590.0, 240.0));
        assert_eq!(on_button, Spot::Control);
    }

    /// The picker's place: above a box above its node only for a top row ≥ 29 (t ≥ 79; a node at
    /// y 151.5 gives t 79), else below — t + 58 … t + 103 under a box above, from the last row + 5
    /// under a box below; its columns the box's.
    #[test]
    fn picker_places() {
        assert_eq!(
            rows_of(&a_box(79.0, Side::Above)),
            (29.0, 74.0),
            "t 79: above"
        );
        assert_eq!(
            rows_of(&a_box(200.0, Side::Above)),
            (150.0, 195.0),
            "t 200: above"
        );
        assert_eq!(
            rows_of(&a_box(78.0, Side::Above)),
            (136.0, 181.0),
            "t 78: below"
        );
        assert_eq!(
            rows_of(&a_box(50.0, Side::Above)),
            (108.0, 153.0),
            "t 50: below"
        );
        assert_eq!(
            rows_of(&a_box(80.0, Side::Below)),
            (138.0, 183.0),
            "a box below"
        );
        assert_eq!(
            rows_of(&a_box(300.0, Side::Below)),
            (358.0, 403.0),
            "a box below"
        );
        let rule = Regions::PRODUCT.hover_box.picker;
        let r = picker::place(&a_box(200.0, Side::Above), rule, WINDOW);
        assert_eq!(
            (r.x, r.width, r.height),
            (500.0, 126.0, 46.0),
            "the box's columns"
        );
        // The node boundary: y_n 151.5 → t 79 (above), 151.4 → t 78 (below).
        let limits = placement::Limits {
            plot_top: 25.0,
            plot_left: 0.0,
            plot_right: 1187.0,
            zero_db_y: 300.0,
            bottom_y: 600.0,
        };
        for (y_n, t, rows) in [(151.5, 79.0, (29.0, 74.0)), (151.4, 78.0, (136.0, 181.0))] {
            let p = placement::place(600.0, y_n, 126.0, 54.0, 8.0, limits);
            assert_eq!((p.top, p.side), (t, Side::Above), "y_n {y_n}");
            assert_eq!(rows_of(&p), rows, "y_n {y_n}");
        }
        // The product's boxes: BELL1's above its node, the picker above it; `below()`'s box below
        // its node, the picker under it. Neither covers its box.
        for (params, above) in [(bell1(), true), (below(), false)] {
            let m = model(&Regions::PRODUCT, params);
            let placed = geometry(&m, WINDOW);
            let side = if above { Side::Above } else { Side::Below };
            assert_eq!(placed.placement.side, side, "{params:?}");
            let from = param_display::picker_from(&Regions::PRODUCT, Some(&m), WINDOW, m.band)
                .expect("a picker");
            let (b, r) = (placed.rect(), from.rect);
            assert_eq!(r.x, b.x, "{params:?}: the box's left");
            let want = if above {
                b.y - 50.0
            } else {
                b.y + b.height - 1.0 + 5.0
            };
            assert_eq!(r.y, want, "{params:?}");
            assert!(
                r.intersection(&b).is_none(),
                "{params:?}: it covers its box"
            );
            assert_eq!(from.button, area(&placed, Target::Icon).rect());
        }
        // A wider box (137): the picker keeps its 126, left-aligned to the box, either side.
        for side in [Side::Above, Side::Below] {
            let wide = Placement {
                w: 137.0,
                ..a_box(200.0, side)
            };
            let r = picker::place(&wide, rule, WINDOW);
            assert_eq!((r.x, r.width), (500.0, 126.0), "w 137, {side:?}");
        }
        // At 712: below a box above for +8.1 … +8.9 dB, above for every lower node with its box
        // above.
        for gain in [8.9, 8.5, 8.1] {
            let got = picker_side(gain, WINDOW);
            assert_eq!(got, (Side::Above, Side::Below), "712, {gain} dB");
        }
        assert_eq!(picker_side(8.0, WINDOW), (Side::Above, Side::Above), "712");
        every_lower_node_above(8.0, WINDOW);
        // At 384: below for every node at 122.5 ≤ y_n < 151.5, above for lower ones. +3.0 dB lies
        // on y_n 122.5 and −3.0 dB on y_n 151.5, the rule's boundary (above): below for +3.0 …
        // −2.9 dB.
        let low = Size::new(WINDOW.width, 384.0);
        for gain in [3.0, 1.5, 0.0, -1.5, -2.9] {
            let got = picker_side(gain, low);
            assert_eq!(got, (Side::Above, Side::Below), "384, {gain} dB");
        }
        assert_eq!(picker_side(-3.0, low), (Side::Above, Side::Above), "384");
        every_lower_node_above(-3.0, low);
    }

    /// BELL1 at `gain_db` on the product layout in a `size` window: the side of its node its box
    /// is on and the side of its box the picker is on (above: rows t − 50 … t − 5; below a box
    /// above: t + 58 … t + 103; below a box below: from its last row + 5); it never covers it.
    fn picker_side(gain_db: f64, size: Size) -> (Side, Side) {
        let m = model(&Regions::PRODUCT, BandParams { gain_db, ..bell1() });
        let placed = geometry(&m, size);
        let from = param_display::picker_from(&Regions::PRODUCT, Some(&m), size, m.band)
            .expect("a picker");
        let (b, r) = (placed.rect(), from.rect);
        assert!(
            r.intersection(&b).is_none(),
            "{gain_db} dB: it covers its box"
        );
        let (t, last) = (b.y, b.y + b.height - 1.0);
        let side = if r.y < t {
            assert_eq!((r.y, r.y + 45.0), (t - 50.0, t - 5.0), "{gain_db} dB");
            Side::Above
        } else {
            assert_eq!(r.y, last + 5.0, "{gain_db} dB");
            Side::Below
        };
        (placed.placement.side, side)
    }

    /// Every node from `from` dB down to −12 dB in 0.1 dB steps whose box is above it has the
    /// picker above its box in a `size` window.
    fn every_lower_node_above(from: f64, size: Size) {
        for step in 0..=((from + 12.0) * 10.0).round() as i32 {
            let gain = from - f64::from(step) / 10.0;
            let (boxed, side) = picker_side(gain, size);
            if boxed == Side::Above {
                assert_eq!(
                    side,
                    Side::Above,
                    "{} × {}, {gain} dB",
                    size.width,
                    size.height
                );
            }
        }
    }

    /// The pixel of `img` at (`dx`, `dy`) inside cell `n` of the picker `from`.
    fn cell_px(rig: &Rig, img: &[u8], from: PickerFrom, n: usize, (dx, dy): (f32, f32)) -> Rgb {
        let c = picker::cell(from.rect.position(), n);
        rig.px(img, (c.x + dx, c.y + dy))
    }

    /// The picker drawn through the app, both modes: opened by a click on BELL1's shape button,
    /// drawn whole and the shape button engaged (`--c-chip-on`) on the first frame after the
    /// click (no fade-in, no frames left to run); the block r 12, filled and edged as the box; the
    /// Bell cell engaged, the others `--bc-well`, each mark 14 × 9 in the band's mark colour; the
    /// box still shown with the pointer on a cell; the cell under the pointer takes the hover
    /// tint, a held one the press tint, over the engaged fill too; Escape closes it, the shape
    /// button at rest and the picker gone on the next frame.
    #[test]
    fn the_picker_drawn_and_the_shape_button_engaged() {
        theme::load_fonts();
        for (mode, well, _, on_fill, _, mark) in ROLES {
            let mut rig = rig_with(bell1(), false, mode);
            let p = rig.placed();
            let shape = centre_of(&p, Target::Icon);
            let at_shape = |rig: &Rig, img: &[u8]| rig.px(img, at(&p, 85.0, 41.0));
            let under = rig.frame();
            assert!(near(at_shape(&rig, &under), well, 1), "{mode:?}: at rest");
            rig.click(shape);
            let from = open_picker(&rig);
            let now = Instant::now();
            assert_eq!(box_open(&rig, now), Some(BoxOpen::Picker), "{mode:?}");
            assert!(!rig.app.menus().animating_at(now), "{mode:?}: no fade-in");
            // The first frame after the click: engaged, the picker whole.
            let img = rig.frame();
            assert!(near(at_shape(&rig, &img), on_fill, 1), "{mode:?}: engaged");
            // Inside a cell, left of its mark (the mark 14 × 9 centred: columns 4 … 17).
            let inside = (2.0, 9.0);
            let bell = cell_px(&rig, &img, from, 0, inside);
            assert!(near(bell, on_fill, 1), "{mode:?} Bell: {bell:?}");
            for n in 1..10 {
                let got = cell_px(&rig, &img, from, n, inside);
                assert!(near(got, well, 1), "{mode:?} cell {n}: {got:?}");
            }
            block_as_the_box(&rig, (&img, &under), &p, from, mode);
            marks(&rig, &img, &p, from, (well, on_fill, mark), mode);
            // The pointer on a cell: the box still shown, its shape button engaged.
            rig.to(cell_mid(from, 3));
            let img = rig.frame();
            assert!(rig.app.param_display().is_some(), "{mode:?}: the box shown");
            assert!(near(at_shape(&rig, &img), on_fill, 1), "{mode:?}: engaged");
            let lit = tint(well, POP_1, hover_op(mode));
            let got = cell_px(&rig, &img, from, 3, inside);
            assert!(near(got, lit, 1), "{mode:?} pointed: {got:?}");
            let got = cell_px(&rig, &img, from, 4, inside);
            assert!(near(got, well, 1), "{mode:?}: {got:?}");
            rig.press(Button::Left);
            let img = rig.frame();
            let held = tint(well, POP_1, press_op(mode));
            let got = cell_px(&rig, &img, from, 3, inside);
            assert!(near(got, held, 1), "{mode:?} pressed: {got:?}");
            // Released off every cell (on the block's pad): nothing chosen, still open.
            let pad = Point::new(from.rect.x + 1.5, from.rect.y + 1.5);
            rig.to(pad);
            rig.release(Button::Left);
            assert_eq!(rig.app.state().snapshot.bands[0].params.shape, Shape::Bell);
            assert!(rig.app.menus().picker_open(one()), "{mode:?}: still open");
            // The current (engaged) cell pointed at, then pressed: the tints over its fill.
            rig.to(cell_mid(from, 0));
            let img = rig.frame();
            let lit = tint(on_fill, POP_1, hover_op(mode));
            let got = cell_px(&rig, &img, from, 0, inside);
            assert!(near(got, lit, 1), "{mode:?} current pointed: {got:?}");
            rig.press(Button::Left);
            let img = rig.frame();
            let held = tint(on_fill, POP_1, press_op(mode));
            let got = cell_px(&rig, &img, from, 0, inside);
            assert!(near(got, held, 1), "{mode:?} current pressed: {got:?}");
            rig.to(pad);
            rig.release(Button::Left);
            assert!(rig.app.menus().picker_open(one()), "{mode:?}: still open");
            rig.batch(&[escape()]);
            assert_eq!(rig.app.menus().open(), None, "{mode:?}: Escape closes it");
            let img = rig.frame();
            assert!(near(at_shape(&rig, &img), well, 1), "{mode:?}: at rest");
            let gone = cell_px(&rig, &img, from, 9, inside);
            let was = cell_px(&rig, &under, from, 9, inside);
            assert!(near(gone, was, 1), "{mode:?}: the picker gone");
        }
    }

    /// What the app's box reads at `now` for its band (`param_display::box_open_at`).
    fn box_open(rig: &Rig, now: Instant) -> Option<BoxOpen> {
        let shown = rig.app.param_display();
        let (context, menus) = (rig.app.context_menu(), rig.app.menus());
        param_display::box_open_at(shown.as_ref(), context, menus, now)
    }

    /// The picker's block in `img` (`under`: the same moment with it closed): r 12 — its corner
    /// pixel (2, 2) what lies beneath, its arc and edge in the top-left corner the box's own
    /// corner's —, its ground the box's flat ground and its edge rows and column the box's.
    fn block_as_the_box(
        rig: &Rig,
        (img, under): (&[u8], &[u8]),
        p: &PlacedBox,
        from: PickerFrom,
        mode: Mode,
    ) {
        let o = from.rect.position();
        let pk = |img: &[u8], x: f32, y: f32| rig.px(img, (o.x + x, o.y + y));
        let bx = |x: f32, y: f32| rig.px(img, at(p, x, y));
        let fill = pk(img, 60.0, 22.0);
        assert!(near(fill, bx(4.0, 38.0), 1), "{mode:?}: the box's ground");
        for (x, y) in [(63.0, 0.0), (63.0, 1.0), (0.0, 23.0), (1.0, 23.0)] {
            let got = pk(img, x, y);
            assert!(near(got, bx(x, y), 1), "{mode:?} edge ({x}, {y}): {got:?}");
        }
        assert!(!near(pk(img, 63.0, 0.0), fill, 8), "{mode:?}: an edge");
        let beneath = pk(under, 2.0, 2.0);
        assert!(
            near(pk(img, 2.0, 2.0), beneath, 1),
            "{mode:?}: outside r 12"
        );
        // The corner's arc and edge, in the pad clear of the cells (and of the box's texts):
        // the r 12 arc crosses (3, 3), (2, 4), (0, 8); the edge's ring holds the others.
        let ring = [
            (3, 3),
            (2, 4),
            (4, 2),
            (0, 8),
            (8, 0),
            (3, 4),
            (4, 3),
            (1, 6),
            (6, 1),
        ];
        for (x, y) in ring.into_iter().chain([(0, 10), (10, 0), (2, 5), (5, 2)]) {
            let (x, y) = (x as f32, y as f32);
            let got = pk(img, x, y);
            assert!(
                near(got, bx(x, y), 1),
                "{mode:?} corner ({x}, {y}): {got:?}"
            );
        }
    }

    /// The cells' marks in `img`: every rest cell's ink a mix of `--bc-well` and the band's mark
    /// colour (reaching it), inside the 14 × 9 box at cell px (4, 5) (scanned 2 px around it,
    /// clear of the cell's r 5 corners); the engaged Bell cell's mark pixel for pixel the box's
    /// engaged shape button's (its 14 × 9 box at box px (87, 38)).
    fn marks(
        rig: &Rig,
        img: &[u8],
        p: &PlacedBox,
        from: PickerFrom,
        (well, on_fill, mark): (Rgb, Rgb, Rgb),
        mode: Mode,
    ) {
        for n in 1..10 {
            let c = picker::cell(from.rect.position(), n);
            let mut inks = Vec::new();
            for y in 2..16 {
                for x in 2..20 {
                    let got = rig.px(img, (c.x + x as f32, c.y + y as f32));
                    if !near(got, well, INK_LEVELS) {
                        inks.push((x, y, got));
                    }
                }
            }
            let what = format!("{mode:?} cell {n}");
            drawn_in(&inks, well, mark, 0.97, &what);
            let ((x0, x1), (y0, y1)) = extent(&inks);
            assert!(
                x0 >= 4 && x1 <= 17 && y0 >= 5 && y1 <= 13,
                "{what}: {inks:?}"
            );
        }
        let c = picker::cell(from.rect.position(), 0);
        for dy in -1..10 {
            for dx in -1..15 {
                let (dx, dy) = (dx as f32, dy as f32);
                let got = rig.px(img, (c.x + 4.0 + dx, c.y + 5.0 + dy));
                let want = rig.px(img, at(p, 87.0 + dx, 38.0 + dy));
                assert!(near(got, want, 1), "{mode:?} Bell ({dx}, {dy}): {got:?}");
            }
        }
        let inked = (0..9).any(|y| {
            let got = rig.px(img, (c.x + 11.0, c.y + 5.0 + y as f32));
            !near(got, on_fill, INK_LEVELS)
        });
        assert!(inked, "{mode:?}: the Bell's mark drawn");
    }

    /// One way to close the open picker (the rig, the picker, the shape button's centre) and
    /// whether it leaves the pointer on the shape button.
    type Closing = (&'static str, fn(&mut Rig, PickerFrom, Point), bool);

    /// The picker closes at once, each way: on the first frame after a cell's click, Escape, a
    /// press outside and a second click on the shape button, the shape button is no longer
    /// engaged — at rest, or pointed at with the pointer left on it — and nothing of the picker
    /// is drawn (no fade-out), nor are frames left to run.
    #[test]
    fn the_picker_closes_at_once() {
        theme::load_fonts();
        let (mode, well) = (Mode::Dark, ROLES[0].1);
        let closings: [Closing; 4] = [
            (
                "a cell",
                |rig, from, _| {
                    rig.click(cell_mid(from, 1));
                },
                false,
            ),
            (
                "Escape",
                |rig, _, _| {
                    rig.batch(&[escape()]);
                },
                true,
            ),
            (
                "a press outside",
                |rig, _, _| {
                    rig.click(Point::new(150.0, 420.0));
                },
                false,
            ),
            (
                "a second click",
                |rig, _, shape| {
                    rig.click(shape);
                },
                true,
            ),
        ];
        for (how, close, on_button) in closings {
            let mut rig = rig_with(bell1(), false, mode);
            let p = rig.placed();
            let shape = centre_of(&p, Target::Icon);
            let under = rig.frame();
            rig.click(shape);
            let from = open_picker(&rig);
            let _ = rig.frame();
            close(&mut rig, from, shape);
            assert_eq!(rig.app.menus().open(), None, "{how}: closed");
            let now = Instant::now();
            assert_eq!(box_open(&rig, now), None, "{how}");
            assert!(!rig.app.menus().animating_at(now), "{how}: no fade-out");
            let img = rig.frame();
            let rest = rig.px(&img, at(&p, 85.0, 41.0));
            let want = if on_button {
                tint(well, POP_1, hover_op(mode))
            } else {
                well
            };
            assert!(near(rest, want, 1), "{how}: not engaged: {rest:?}");
            let inside = (2.0, 9.0);
            let gone = cell_px(&rig, &img, from, 9, inside);
            let was = cell_px(&rig, &under, from, 9, inside);
            assert!(
                near(gone, was, 1),
                "{how}: the picker gone: {gone:?} {was:?}"
            );
        }
        // The cell chose its shape (the Low Shelf).
        let mut rig = rig_with(bell1(), false, mode);
        rig.click(centre_of(&rig.placed(), Target::Icon));
        let from = open_picker(&rig);
        rig.click(cell_mid(from, 1));
        let shape = rig.app.state().snapshot.bands[0].params.shape;
        assert_eq!(shape, Shape::LowShelf);
    }

    /// The menus' clock for the picker, on `_at` readers: opened, no fade runs; a chosen cell
    /// closes it with no fade-out to run frames for, and nothing reads it shown after.
    #[test]
    fn the_picker_on_the_menus_clock() {
        use crate::menus::Menus;
        let rig = rig_with(bell1(), false, Mode::Dark);
        let eq = rig.app.state();
        let from = PickerFrom {
            rect: Rectangle::new(Point::new(300.0, 100.0), Size::new(126.0, 46.0)),
            button: Rectangle::new(Point::new(384.0, 184.0), Size::new(20.0, 16.0)),
        };
        let mut menus = Menus::default();
        menus.open_picker(eq, one(), from);
        let t0 = Instant::now();
        assert!(menus.picker_open(one()));
        for ms in [0, 1, 76, 77, 256, 300] {
            let at = t0 + Duration::from_millis(ms);
            assert!(!menus.animating_at(at), "+{ms} ms: no fade-in");
        }
        let _ = menus.on_event(eq, menus::Event::Choose(MenuItem::Shape(Shape::Notch)));
        let c0 = Instant::now();
        assert!(!menus.picker_open(one()), "closed at once");
        for ms in [0, 1, 69, 70, 268, 269] {
            let at = c0 + Duration::from_millis(ms);
            assert!(!menus.animating_at(at), "+{ms} ms: no fade-out");
            assert!(!menus.slope_shown_beside_box_at(one(), at), "+{ms} ms");
        }
    }

    /// Whether `messages` hold a box or display message (what a consumed press never reaches).
    fn reached_below(messages: &[Message]) -> bool {
        messages.iter().any(|m| {
            matches!(
                m,
                Message::ParamDisplay(_) | Message::Interaction { .. } | Message::Graph(_)
            )
        })
    }

    /// Whether `messages` hold the box's picker event.
    fn picker_event(messages: &[Message]) -> bool {
        let picker = |m: &Message| {
            matches!(
                m,
                Message::ParamDisplay(param_display::Event::Picker { .. })
            )
        };
        messages.iter().any(picker)
    }

    /// The picker's function through the app as the shell drives it: a click on the shape button
    /// opens it on the release with nothing changed (no host call, no undo state); a second click
    /// on the button, Escape and a press outside it each close it with no change, the press and
    /// its release reaching nothing beneath (the dark menus' rule); a click on a cell sets that
    /// shape on the band — one undo state, one begin / set / end — and closes it; the current
    /// shape's cell records nothing.
    #[test]
    fn the_picker_opens_chooses_and_closes() {
        theme::load_fonts();
        let mut rig = rig_with(bell1(), false, Mode::Dark);
        let shape = centre_of(&rig.placed(), Target::Icon);
        let state = |rig: &Rig| rig.app.state().snapshot.bands[0];
        let undo = |rig: &Rig| rig.app.state().undo.past.len();
        let (before, depth, calls) = (state(&rig), undo(&rig), rig.mock.calls().len());

        // Open: the shape menu of band 1 at the picker's place; nothing changed.
        let [press, release] = rig.click(shape);
        assert!(!picker_event(&press), "not on the press: {press:?}");
        assert!(picker_event(&release), "on the release: {release:?}");
        let open = rig.app.menus().open().expect("open");
        assert_eq!((open.kind, open.band), (MenuKind::Shape, one()));
        assert!(rig.app.menus().beside_box(), "the box's band kept hovered");
        let _ = open_picker(&rig);
        assert_eq!((state(&rig), undo(&rig)), (before, depth));
        assert_eq!(rig.mock.calls().len(), calls, "no host call");

        // A second click on the shape button closes it; neither half reaches the box.
        let [press, release] = rig.click(shape);
        assert_eq!(rig.app.menus().open(), None, "closed by the second click");
        assert!(!reached_below(&press), "{press:?}");
        assert!(!reached_below(&release), "{release:?}");
        assert!(rig.app.param_display().is_some(), "the box still shows");

        // Escape.
        rig.click(shape);
        assert!(rig.app.menus().picker_open(one()));
        rig.batch(&[escape()]);
        assert_eq!(rig.app.menus().open(), None, "Escape closes it");

        // A press outside, on the empty plot: closes it, consumed with its release.
        rig.click(shape);
        let from = open_picker(&rig);
        let away = Point::new(150.0, 420.0);
        assert!(!from.rect.contains(away));
        let [press, release] = rig.click(away);
        assert_eq!(rig.app.menus().open(), None, "a press outside closes it");
        assert!(!reached_below(&press), "{press:?}");
        assert!(!reached_below(&release), "{release:?}");
        assert_eq!((state(&rig), undo(&rig)), (before, depth), "no change");
        assert_eq!(rig.mock.calls().len(), calls, "no host call");

        // A cell: the Notch (cell 5), one gesture, one undo state; the picker closed.
        let mut rig = rig_with(bell1(), false, Mode::Dark);
        rig.click(shape);
        let from = open_picker(&rig);
        rig.mock.clear_calls();
        let depth = undo(&rig);
        rig.click(cell_mid(from, 5));
        assert_eq!(rig.app.menus().open(), None, "a chosen cell closes it");
        assert_eq!(state(&rig).params.shape, Shape::Notch);
        assert_eq!(undo(&rig), depth + 1, "one undo state");
        let id = ParamId::Band(one(), BandParam::Shape);
        let calls = rig.mock.calls();
        let count = |f: fn(&Call) -> bool| calls.iter().filter(|c| f(c)).count();
        let begins = count(|c| matches!(c, Call::Begin(_)));
        assert_eq!(calls.first(), Some(&Call::Begin(id)), "{calls:?}");
        assert_eq!(calls.last(), Some(&Call::End(id)), "{calls:?}");
        assert!(
            calls
                .iter()
                .any(|c| matches!(c, Call::Set(p, _) if *p == id)),
            "{calls:?}"
        );
        assert_eq!(count(|c| matches!(c, Call::End(_))), begins, "{calls:?}");
        rig.mock.assert_bracketed();

        // The current shape's cell: nothing changes, nothing recorded; the picker closes.
        let notch = BandParams {
            shape: Shape::Notch,
            ..bell1()
        };
        let mut rig = rig_with(notch, false, Mode::Dark);
        let shape = centre_of(&rig.placed(), Target::Icon);
        rig.click(shape);
        let from = open_picker(&rig);
        let (depth, calls) = (undo(&rig), rig.mock.calls().len());
        rig.click(cell_mid(from, 5));
        assert_eq!(rig.app.menus().open(), None);
        let now = (undo(&rig), rig.mock.calls().len());
        assert_eq!(now, (depth, calls), "nothing recorded");
    }

    /// The same through `SauceApp`'s messages alone: the box's picker event opens band 1's shape
    /// picker; a chosen cell (`Message::Menu`) is one undo state and one gesture, the picker
    /// closed; undo puts the shape back.
    #[test]
    fn the_picker_through_the_app() {
        use std::sync::Arc;

        use crate::app::SauceApp;
        use crate::backend::MockBackend;

        let mock = MockBackend::new(super::b2::one_band(bell1()));
        let mut app = SauceApp::with_regions(Arc::new(mock.clone()), &Regions::PRODUCT);
        app.update(Message::Resized(WINDOW));
        app.state_mut().hover = Some(crate::model::Hover::band(one()));
        let event = param_display::Event::Picker {
            band: one(),
            size: WINDOW,
        };
        app.update(Message::ParamDisplay(event));
        assert!(app.menus().picker_open(one()), "opened");
        let depth = app.state().undo.past.len();
        let choose = menus::Event::Choose(MenuItem::Shape(Shape::HighShelf));
        app.update(Message::Menu(choose));
        assert_eq!(app.menus().open(), None, "closed");
        assert_eq!(app.state().snapshot.bands[0].params.shape, Shape::HighShelf);
        assert_eq!(app.state().undo.past.len(), depth + 1, "one undo state");
        let id = ParamId::Band(one(), BandParam::Shape);
        assert_eq!(mock.calls().first(), Some(&Call::Begin(id)));
        assert_eq!(mock.calls().last(), Some(&Call::End(id)));
        mock.assert_bracketed();
        app.update(Message::Undo);
        assert_eq!(
            app.state().snapshot.bands[0].params.shape,
            Shape::Bell,
            "undone"
        );
    }
}
