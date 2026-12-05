//! The analyzer drawer's setting rows (part P2b-2): their parts against the design's
//! numbers (the setting rows, the drawer's inside), their texts and their pointed-at / pressed tint on the
//! product rig (A-10, the drawer's states). Every expected number is the design's literal.

use iced::{Color, Point, Rectangle, Size};

use super::rows::{rows, tilt_row, value_text};
use super::{AnalyzerLook, well_colours};
use crate::backend::AnalyzerRange;
use crate::backend::{AnalyzerResolution, AnalyzerSettings, AnalyzerSpeed};
use crate::hoverpanel::Which;
use crate::hoverpanel::controls::{Control, Setting};
use crate::hoverpanel::layer::{panel_rect, trigger_rect};
use crate::regions::Regions;
use crate::theme;

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle::new(Point::new(x, y), Size::new(w, h))
}

/// A fresh instance's look (`AnalyzerSettings::default`).
fn fresh() -> AnalyzerLook {
    let a = AnalyzerSettings::default();
    AnalyzerLook {
        pre: a.pre,
        post: a.post,
        freeze: a.freeze,
        range: a.range,
        resolution: a.resolution,
        speed: a.speed,
        tilt_db_per_oct: a.tilt_db_per_oct,
        list_open: None,
    }
}

// The setting rows: four rows at y 42, 72, 102, 132 in the order Range, Resolution, Speed, Tilt; the
// label at x 10, its 12 px line box from row top + 8; the value well 124 × 26 at (104, row top);
// the value text from 9 px in, on the well's middle row; the chevron's 14 px box ending 5 px
// before the well's right end, centred on its middle row; the label and chevron in `--c-ink-2`,
// the value in `--c-ink`, the well in its fill.
#[test]
fn setting_rows_parts_places_and_colours() {
    let p = theme::palette();
    let r = rows(Point::ORIGIN, &fresh(), None, None);
    let order = r.each_ref().map(|row| (row.setting, row.label));
    assert_eq!(
        order,
        [
            (Setting::Range, "Range"),
            (Setting::Resolution, "Resolution"),
            (Setting::Speed, "Speed"),
            (Setting::Tilt, "Tilt"),
        ]
    );
    for (row, top) in r.iter().zip([42.0, 72.0, 102.0, 132.0]) {
        let what = format!("{:?}", row.setting);
        assert_eq!(row.label_at, Point::new(10.0, top + 8.0), "{what} label");
        assert_eq!(row.well, rect(104.0, top, 124.0, 26.0), "{what} well");
        assert_eq!(row.value_at, Point::new(113.0, top + 13.0), "{what} value");
        assert_eq!(
            row.chevron,
            rect(209.0, top + 6.0, 14.0, 14.0),
            "{what} chevron"
        );
        assert_eq!(row.label_ink, p.ink_2, "{what} label ink");
        assert_eq!(row.value_ink, p.ink, "{what} value ink");
        assert_eq!(row.chevron_ink, p.ink_2, "{what} chevron ink");
        assert_eq!(row.fill, p.knob_body_top, "{what} at rest: the well fill");
        assert_eq!(row.tint, None, "{what} at rest: no tint");
    }
    // List open (P2b-1 sets it): `--c-chip-press`, text and chevron unchanged, no tint even
    // pointed at or pressed — on any well of the drawer.
    let open = AnalyzerLook {
        list_open: Some(Setting::Speed),
        ..fresh()
    };
    let speed = Control::Setting(Setting::Speed);
    for (pointed, pressed) in [(Some(speed), None), (Some(speed), Some(speed))] {
        let r = rows(Point::ORIGIN, &open, pointed, pressed);
        assert_eq!(r[2].fill, p.bar_item_open_fill, "list open");
        assert_eq!(r[2].tint, None, "list open: no tint");
        assert_eq!((&*r[2].value, r[2].value_ink), ("Medium", p.ink));
        assert_eq!(r[2].chevron_ink, p.ink_2);
        assert!(r.iter().all(|row| row.tint.is_none()));
        let pre = well_colours(&open, Control::Pre, Some(Control::Pre), None);
        assert_eq!(pre.tint, None, "no tint on Pre while a list is open");
    }
}

// The drawer's inside: inside the analyzer drawer 712, 25, 236, 166 at 1187 wide (445 at 920), the four
// values at 104, y, 124, 26 from its top-left — window x 816 (549 at 920), y 67, 97, 127, 157;
// each wholly inside the drawer, clear of the top row (Pre, Post, Freeze end at y 34) and of
// each other.
#[test]
fn setting_values_lie_inside_the_analyzer_drawer() {
    let regions = &Regions::PRODUCT;
    for (window, x0) in [
        (Size::new(1187.0, 712.0), 712.0),
        (Size::new(920.0, 384.0), 445.0),
    ] {
        let drawer = panel_rect(Which::Analyzer, regions, window);
        assert_eq!(
            drawer,
            rect(x0, 25.0, 236.0, 166.0),
            "the drawer at {window:?}"
        );
        let r = rows(drawer.position(), &fresh(), None, None);
        for (row, y) in r.iter().zip([67.0, 97.0, 127.0, 157.0]) {
            let want = rect(x0 + 104.0, y, 124.0, 26.0);
            assert_eq!(row.well, want, "{:?} at {window:?}", row.setting);
            let control = Control::Setting(row.setting);
            assert_eq!(control.rect(regions, window), Some(want), "its press area");
            assert_eq!(row.label_at, Point::new(x0 + 10.0, y + 8.0));
            let inside = drawer.x <= want.x
                && want.x + want.width <= drawer.x + drawer.width
                && want.y + want.height <= drawer.y + drawer.height;
            assert!(inside, "{:?} inside the drawer", row.setting);
            assert!(want.y >= drawer.y + 34.0, "below the top row");
        }
        for pair in r.windows(2) {
            assert!(pair[0].well.y + pair[0].well.height < pair[1].well.y);
        }
        // The rows sit under the analyzer button's drawer, not the output's.
        let trigger = trigger_rect(Which::Analyzer, regions, window);
        assert_eq!(trigger.x + trigger.width, drawer.x + drawer.width);
    }
}

// The texts: the labels `Range`, `Resolution`, `Speed`, `Tilt` and each value's text for each setting
// (the design's value lists); fresh `90 dB`, `High`, `Medium`, `4.5 dB/oct`. A tilt
// off Tilt's five values (a stored session's) shows its number in the table's pattern, at most
// one decimal, then ` dB/oct` (P2b-1's brief: `2 dB/oct`, `-1.5 dB/oct`, `2.3 dB/oct`).
#[test]
fn analyzer_row_labels_and_value_texts() {
    let r = rows(Point::ORIGIN, &fresh(), None, None);
    let shown = r.each_ref().map(|row| (row.label, &*row.value));
    assert_eq!(
        shown,
        [
            ("Range", "90 dB"),
            ("Resolution", "High"),
            ("Speed", "Medium"),
            ("Tilt", "4.5 dB/oct"),
        ]
    );
    let text = |look: AnalyzerLook, s| value_text(&look, s).into_owned();
    let ranges = [
        (AnalyzerRange::Db60, "60 dB"),
        (AnalyzerRange::Db90, "90 dB"),
        (AnalyzerRange::Db120, "120 dB"),
    ];
    for (range, want) in ranges {
        let look = AnalyzerLook { range, ..fresh() };
        assert_eq!(text(look, Setting::Range), want);
    }
    let resolutions = [
        (AnalyzerResolution::Low, "Low"),
        (AnalyzerResolution::Medium, "Medium"),
        (AnalyzerResolution::High, "High"),
        (AnalyzerResolution::Maximum, "Maximum"),
    ];
    for (resolution, want) in resolutions {
        let look = AnalyzerLook {
            resolution,
            ..fresh()
        };
        assert_eq!(text(look, Setting::Resolution), want);
    }
    let speeds = [
        (AnalyzerSpeed::VerySlow, "Very slow"),
        (AnalyzerSpeed::Slow, "Slow"),
        (AnalyzerSpeed::Medium, "Medium"),
        (AnalyzerSpeed::Fast, "Fast"),
        (AnalyzerSpeed::VeryFast, "Very fast"),
    ];
    for (speed, want) in speeds {
        let look = AnalyzerLook { speed, ..fresh() };
        assert_eq!(text(look, Setting::Speed), want);
    }
    let tilts = [
        (0.0, "0 dB/oct"),
        (1.5, "1.5 dB/oct"),
        (3.0, "3 dB/oct"),
        (4.5, "4.5 dB/oct"),
        (6.0, "6 dB/oct"),
        (2.0, "2 dB/oct"),
        (-1.5, "-1.5 dB/oct"),
        (2.25, "2.3 dB/oct"),
        (7.0, "7 dB/oct"),
        (-0.04, "0 dB/oct"),
        // Within 0.01 dB/oct of a listed value it is that value (its row checked:
        // `analyzer_tilt_rows_within_a_hundredth`).
        (4.505, "4.5 dB/oct"),
        (0.009, "0 dB/oct"),
        (5.991, "6 dB/oct"),
    ];
    for (tilt_db_per_oct, want) in tilts {
        let look = AnalyzerLook {
            tilt_db_per_oct,
            ..fresh()
        };
        assert_eq!(text(look, Setting::Tilt), want, "tilt {tilt_db_per_oct}");
    }
}

// A-10, the drawer's states on the product rig: the drawer open by a click on its trigger, the pointer on
// a setting value lays the pop tint over its well fill at `--op-well-hover`, only on that well.
// The press opens its list (P2b-1): from that press the well takes the list-open fill
// `--c-chip-press` with no tint (the list-open state), through the release; Escape closes the list and the
// pointed-at tint is back. No setting changes.
mod tint {
    use super::*;
    use crate::chrome::draw::mix;
    use crate::scenes::REFERENCE_SIZE;
    use crate::smoke_tests::hoverpanel::{Clock, alpha, click};
    use crate::smoke_tests::{Px, Rig, rgb};

    fn open() -> Rig {
        let mut rig = Rig::product();
        let mut c = Clock::start(&mut rig);
        let r = trigger_rect(Which::Analyzer, rig.app.regions(), REFERENCE_SIZE);
        click(&mut rig, (r.center_x(), r.center_y()));
        c.to(&mut rig, 20);
        assert_eq!(alpha(&rig, Which::Analyzer), Some(1.0), "open");
        rig
    }

    fn well(rig: &Rig, s: Setting) -> Rectangle {
        let c = Control::Setting(s);
        c.rect(rig.app.regions(), REFERENCE_SIZE).expect("a value")
    }

    /// 5 px in from the well's left edge on its centre row: clear of the text (9 px in).
    fn sample(rig: &Rig, s: Setting) -> Px {
        let r = well(rig, s);
        ((r.x + 5.0) as u32, r.center_y() as u32)
    }

    #[track_caller]
    fn assert_px(img: &[u8], at: Px, want: Color, what: &str) {
        let want = [want.r, want.g, want.b].map(|v| (v * 255.0).round() as i32);
        let got = rgb(img, at);
        let near = got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 2);
        assert!(near, "{what} at {at:?}: {got:?}, want {want:?}");
    }

    #[test]
    fn a_10_setting_value_pointed_at_and_pressed() {
        let mut rig = open();
        let p = theme::palette();
        let (fill, pop) = (p.knob_body_top, p.band_multi_pop);
        let before = rig.app.state().snapshot.analyzer.clone();
        rig.move_to(300.0, 300.0);
        let img = rig.frame();
        for s in [Setting::Range, Setting::Tilt] {
            assert_px(&img, sample(&rig, s), fill, &format!("{s:?} at rest"));
        }
        let r = well(&rig, Setting::Range);
        rig.move_to(r.center_x(), r.center_y());
        let img = rig.frame();
        let range = sample(&rig, Setting::Range);
        assert_px(&img, range, mix(fill, pop, p.well_hover), "Range pointed");
        let tilt = sample(&rig, Setting::Tilt);
        assert_px(&img, tilt, fill, "Tilt untinted");
        rig.press();
        let img = rig.frame();
        let open = p.bar_item_open_fill;
        assert_px(&img, range, open, "Range pressed: its list open");
        assert_px(&img, tilt, fill, "Tilt untinted while Range is held");
        rig.release();
        let img = rig.frame();
        assert_px(&img, range, open, "released: the list still open");
        let escape = iced::keyboard::key::Named::Escape;
        crate::smoke_tests::key_press(&mut rig, escape);
        let img = rig.frame();
        assert_px(&img, range, mix(fill, pop, p.well_hover), "closed: pointed");
        assert_eq!(
            rig.app.state().snapshot.analyzer,
            before,
            "no setting changed"
        );
    }
}

// A stored tilt within 0.01 dB/oct of one of Tilt's five values is that value — its row
// (0 … 4 for 0, 1.5, 3, 4.5, 6) — and further off none: 4.5 ± 0.009 → row 3, 4.52 and 4.48 →
// none, 2 (between rows) → none.
#[test]
fn analyzer_tilt_rows_within_a_hundredth() {
    let cases = [
        (0.0, Some(0)),
        (1.5, Some(1)),
        (3.0, Some(2)),
        (4.5, Some(3)),
        (6.0, Some(4)),
        (4.509, Some(3)),
        (4.491, Some(3)),
        (4.5 + 1e-12, Some(3)),
        (-0.009, Some(0)),
        (6.009, Some(4)),
        (4.52, None),
        (4.48, None),
        (2.0, None),
        (-0.04, None),
        (f64::NAN, None),
    ];
    for (db_per_oct, want) in cases {
        assert_eq!(tilt_row(db_per_oct), want, "tilt {db_per_oct}");
    }
}
