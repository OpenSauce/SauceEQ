//! The scale labels on their plates, on the product layout (the clauses'
//! numbers at 1187 × 712 and 920 × 384).
//! Every row and column a label sits on is the layout's (the function's maps). Advances are the
//! shipped type's, measured (`1k` 13.191, `-100` 25.691 at 11.5 px; the clauses list the boards'
//! and the shipped widths). Expected values are the clauses' literals, never the constants under
//! test (`theme::LABEL_RADIUS`, `LABEL_PAD`, `LABEL_H`).

use iced::Size;

use super::*;
use crate::graph::layout::{AnalyzerRange, DisplayRange, FreqView};
use crate::regions::Regions;

/// The reference window and the smallest.
const DEFAULT: Size = Size::new(1187.0, 712.0);
const SMALLEST: Size = Size::new(920.0, 384.0);

/// The product layout at `size` and `range`.
fn product(size: Size, range: DisplayRange) -> Layout {
    theme::load_fonts();
    Layout::new(size, &Regions::PRODUCT, range, FreqView::full())
}

/// A plate's (left, top, right, bottom).
fn edges(p: Plate) -> (f32, f32, f32, f32) {
    let r = p.rect;
    (r.x, r.y, r.x + r.width, r.y + r.height)
}

/// Whether `a` and `b` agree to 0.01 px.
fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

/// The texts of `labels`.
fn texts(labels: impl Iterator<Item = Placed>) -> Vec<&'static str> {
    labels.map(|l| l.text).collect()
}

/// The ten labels of the full view, each centred on its line's x (`1k` at 664.4) on a plate
/// the advance + 2 × 2.5 wide, rows H − 15 … H (697 … 712; 369 … 384 at 920 × 384); `1k`'s plate
/// 655.30 … 673.50 (the shipped advance 13.191; the boards' 13 give 655.4 … 673.4); the 90 Hz
/// and 9 kHz lines 14.83 px off `100`'s and `10k`'s centres at 1187, outside the plates (± 12.85,
/// ± 12.55 in the shipped type), and 11.32 px off at W 920, inside them. At 920 × 384 the
/// function's label rule (`Layout::freq_labels`: no label past W − 93) leaves `20k`
/// out — nine plates, not the clause's ten (reported).
#[test]
fn scale_label_plates() {
    let ten = [
        "20", "50", "100", "200", "500", "1k", "2k", "5k", "10k", "20k",
    ];
    for (size, top, n) in [(DEFAULT, 697.0, 10), (SMALLEST, 369.0, 9)] {
        let l = product(size, DisplayRange::Db12);
        let placed: Vec<Placed> = freq_labels(&l, None).collect();
        assert_eq!(texts(placed.iter().copied()), ten[..n], "{size:?}");
        for (p, line) in placed.iter().zip(l.freq_labels()) {
            let plate = p.plate;
            let a = advance(p.text, FREQ_LABEL.font, FREQ_LABEL.size);
            let (left, t, right, bottom) = edges(plate);
            assert!(close(p.x, line.x as f32), "{}: centred on its line", p.text);
            assert!(close((left + right) / 2.0, p.x), "{}", p.text);
            assert!(
                close(right - left, a + 5.0),
                "{}: advance + 2 × 2.5",
                p.text
            );
            assert_eq!(
                (t, bottom),
                (top, size.height),
                "{}: rows H − 15 … H",
                p.text
            );
            assert_eq!(p.alpha, 1.0);
        }
        let plate_of = |text: &str| {
            let p = placed.iter().find(|p| p.text == text).expect(text);
            (p.x, edges(p.plate))
        };
        let (c100, (l100, _, r100, _)) = plate_of("100");
        let (c10k, (l10k, _, r10k, _)) = plate_of("10k");
        let (x90, x9k) = (l.x_of_freq(90.0) as f32, l.x_of_freq(9000.0) as f32);
        if size == DEFAULT {
            assert!(close(c100 - x90, 14.83), "{}", c100 - x90);
            assert!(close(c10k - x9k, 14.83), "{}", c10k - x9k);
            assert!(x90 < l100 && x9k < l10k, "outside the plates at 1187");
            let (c1k, (left, _, right, _)) = plate_of("1k");
            assert!((c1k - 664.4).abs() < 0.05, "1 kHz at x 664.4: {c1k}");
            assert!(
                (left - 655.30).abs() < 0.05 && (right - 673.50).abs() < 0.05,
                "1k's plate {left} … {right}"
            );
        } else {
            assert!(close(c100 - x90, 11.32), "{}", c100 - x90);
            assert!(x90 > l100 && x90 < r100, "inside `100`'s plate at 920");
            assert!(x9k > l10k && x9k < r10k, "inside `10k`'s plate at 920");
        }
    }
}

/// The plates on a render of the product's stack: a plate pixel over a selected Bell's fill (1 kHz,
/// −24 dB at range 12: its fill crosses the label strip) reads `--c-plot` (± 1), while the pixel
/// 2 columns left of the plate is the fill's; the 1 kHz line, with no band, lights row H − 16
/// (696) and stops at the plate's top row H − 15 (697 holds the plot's colour).
#[test]
fn scale_label_plates_on_the_render() {
    use crate::backend::{BandSlot, EqSnapshot};
    use crate::graph::draw::grid::line_pixel;
    use crate::model::Selection;
    use sauceeq_dsp::band::{BandParams, Shape};

    let l = product(DEFAULT, DisplayRange::Db12);
    let one_k = freq_labels(&l, None).find(|p| p.text == "1k").expect("1k");
    let (left, _, _, _) = edges(one_k.plate);
    let plot = rgb(theme::palette().display_bg_mid);

    let mut snapshot = EqSnapshot {
        display_range: DisplayRange::Db12,
        ..EqSnapshot::default()
    };
    snapshot.bands[0] = BandSlot {
        used: true,
        params: BandParams {
            freq_hz: 1000.0,
            gain_db: -24.0,
            ..BandParams::default_for(Shape::Bell)
        },
        solo: false,
    };
    let mut bands = crate::graph::draw::Bands::new(&snapshot, &Selection::default());
    bands.selected = 1;
    let filled = crate::graph::Display {
        range: DisplayRange::Db12,
        bands,
        ..crate::graph::Display::default()
    };
    let img = render(filled);
    let inside = (left.ceil() as i32, 704);
    let outside = (left.floor() as i32 - 2, 704);
    let (p_in, p_out) = (px(&img, inside), px(&img, outside));
    assert!(
        near(p_in, plot, 1),
        "plate pixel {inside:?} {p_in:?} vs plot {plot:?}"
    );
    assert!(!near(p_out, plot, 2), "the fill at {outside:?}: {p_out:?}");

    let empty = render(crate::graph::Display {
        range: DisplayRange::Db12,
        ..crate::graph::Display::default()
    });
    let column = line_pixel(l.x_of_freq(1000.0)) as i32;
    assert!(
        !near(px(&empty, (column, 696)), plot, 1),
        "the line on row H − 16"
    );
    assert!(
        near(px(&empty, (column, 697)), plot, 1),
        "the plate from row H − 15"
    );
}

/// The three plate sets — frequency, gain, analyzer — share their radius (4), pad (2.5
/// a side) and height (15), at every display range and both analyzer ranges with labels.
#[test]
fn plate_sets_share_radius_pad_and_height() {
    for range in [
        DisplayRange::Db3,
        DisplayRange::Db6,
        DisplayRange::Db12,
        DisplayRange::Db30,
    ] {
        for analyzer in [AnalyzerRange::Db90, AnalyzerRange::Db120] {
            let l = product(DEFAULT, range).with_analyzer_range(analyzer);
            let sets: [(Vec<Placed>, TextStyle); 3] = [
                (freq_labels(&l, None).collect(), FREQ_LABEL),
                (gain_labels(&l).collect(), DB_LABEL),
                (gray_labels(&l).collect(), GRAY_LABEL),
            ];
            for (set, style) in sets {
                assert!(!set.is_empty());
                for p in set {
                    let plate = p.plate;
                    let a = advance(p.text, style.font, style.size);
                    assert_eq!(plate.radius, 4.0, "{}", p.text);
                    assert_eq!(plate.rect.height, 15.0, "{}", p.text);
                    assert!(close(plate.rect.width - a, 5.0), "{}", p.text);
                }
            }
        }
    }
}

/// Per display range at 1187 × 712 the drawn set is the range's gain set without +range, right
/// edge x W − 26 (1161, the range button's x W − 53 + 27, A2P-02), the digits centred on the dB
/// row (cap top row − 4.05375), each plate right edge W − 23.5 (1163.5), 15 high centred on the
/// row (`+9` at range 12: row 134.5, plate 127 … 142); at 920 × 384 the edges 894 / 896.5.
#[test]
fn gain_scale_labels() {
    let sets: [(DisplayRange, &[&str]); 4] = [
        (
            DisplayRange::Db12,
            &["+9", "+6", "+3", "0", "-3", "-6", "-9", "-12"],
        ),
        (
            DisplayRange::Db30,
            &["+20", "+10", "0", "-10", "-20", "-30"],
        ),
        (
            DisplayRange::Db6,
            &[
                "+5", "+4", "+3", "+2", "+1", "0", "-1", "-2", "-3", "-4", "-5", "-6",
            ],
        ),
        (DisplayRange::Db3, &["+2", "+1", "0", "-1", "-2", "-3"]),
    ];
    for (range, want) in sets {
        let l = product(DEFAULT, range);
        let placed: Vec<Placed> = gain_labels(&l).collect();
        assert_eq!(texts(placed.iter().copied()), want, "{range:?}");
        for (p, line) in placed.iter().zip(l.db_labels()) {
            let (_, top, right, bottom) = edges(p.plate);
            let row = line.centre_y as f32;
            assert_eq!(p.x, 1161.0, "{}", p.text);
            assert_eq!(right, 1163.5, "{}", p.text);
            assert!(
                close(top, row - 7.5) && close(bottom, row + 7.5),
                "{}",
                p.text
            );
            assert!(close(p.top, row - 4.05375), "{}: digits on the row", p.text);
        }
    }
    let l = product(DEFAULT, DisplayRange::Db12);
    let nine = gain_labels(&l).find(|p| p.text == "+9").expect("+9");
    assert_eq!(edges(nine.plate).1, 127.0, "row 134.5 − 7.5");
    let small = product(SMALLEST, DisplayRange::Db12);
    for p in gain_labels(&small) {
        assert_eq!((p.x, edges(p.plate).2), (894.0, 896.5));
    }
}

/// At range 6, `+5` is not drawn below H 436.645 — absent at
/// 1187 × 436, drawn at 1187 × 437 — while its grid line stays and `+4` is drawn at both; at
/// 920 × 384 it is the one label any range loses.
#[test]
fn plus5_label_rule_at_range_6() {
    for (h, drawn) in [(436.0, false), (437.0, true)] {
        let l = product(Size::new(1187.0, h), DisplayRange::Db6);
        let set = texts(gain_labels(&l));
        assert_eq!(set.contains(&"+5"), drawn, "H {h}: {set:?}");
        assert!(set.contains(&"+4"), "H {h}");
        assert!(l.db_lines().any(|line| line.db == 5.0), "the +5 line stays");
    }
    for range in [
        DisplayRange::Db3,
        DisplayRange::Db6,
        DisplayRange::Db12,
        DisplayRange::Db30,
    ] {
        let l = product(SMALLEST, range);
        let lost: Vec<_> = l
            .db_labels()
            .map(|lb| lb.text)
            .filter(|t| !texts(gain_labels(&l)).contains(t))
            .collect();
        let want: &[&str] = if range == DisplayRange::Db6 {
            &["+5"]
        } else {
            &[]
        };
        assert_eq!(lost, want, "{range:?} at 920 × 384");
    }
}

/// The analyzer labels at Range 90 (`0 … -90`) and Range 120 (`0 … -120`), right edge
/// x 59 from the left (A2P-02's level side), plates right edge 61.5, the digits centred on the
/// level's row; at Range 90 `0`'s plate reaches row 71.5 and `-90`'s row 657.5; at Range 120
/// `-100`'s plate starts at 30.81 (59 − the shipped 25.691 − 2.5).
#[test]
fn analyzer_scale_labels() {
    let r90 = [
        "0", "-10", "-20", "-30", "-40", "-50", "-60", "-70", "-80", "-90",
    ];
    let r120 = [
        "0", "-10", "-20", "-30", "-40", "-50", "-60", "-70", "-80", "-90", "-100", "-110", "-120",
    ];
    for (analyzer, want) in [
        (AnalyzerRange::Db90, &r90[..]),
        (AnalyzerRange::Db120, &r120[..]),
    ] {
        let l = product(DEFAULT, DisplayRange::Db12).with_analyzer_range(analyzer);
        let placed: Vec<Placed> = gray_labels(&l).collect();
        assert_eq!(texts(placed.iter().copied()), want);
        for p in &placed {
            let (_, top, right, bottom) = edges(p.plate);
            assert_eq!(p.x, 59.0, "{}", p.text);
            assert_eq!(right, 61.5, "{}", p.text);
            assert!(close(p.top + 4.05375, (top + bottom) / 2.0), "{}", p.text);
        }
        let plate = |t: &str| {
            edges(
                placed
                    .iter()
                    .find(|p| p.text == t)
                    .map(|p| p.plate)
                    .expect(t),
            )
        };
        if analyzer == AnalyzerRange::Db90 {
            assert_eq!(plate("0").1, 71.5);
            assert_eq!(plate("-90").3, 657.5);
        } else {
            assert!(close(plate("-100").0, 30.81), "{}", plate("-100").0);
        }
    }
}

/// Each of the ten labels' knock-out box (x c ± (advance / 2 + 2), rows H − 14 … H − 3,
/// edges 698 … 710 at 712) lies inside its plate (± (advance / 2 + 2.5), rows H − 15 … H), at
/// 1187 × 712 and 920 × 384 (nine labels there: `20k` is the function's to drop, see
/// `scale_label_plates`).
#[test]
fn analyzer_box_inside_plate() {
    for (size, n) in [(DEFAULT, 10), (SMALLEST, 9)] {
        let l = product(size, DisplayRange::Db12);
        let placed: Vec<Placed> = freq_labels(&l, None).collect();
        assert_eq!(placed.len(), n);
        for (p, line) in placed.iter().zip(l.freq_labels()) {
            let b = knockout_box(&l, &line);
            let (pl, pt, pr, pb) = edges(p.plate);
            let a = advance(p.text, FREQ_LABEL.font, FREQ_LABEL.size);
            assert!(close(b.width, a + 4.0), "{}", p.text);
            assert!(close(b.x + b.width / 2.0, p.x), "{}", p.text);
            assert_eq!(
                (b.y, b.y + b.height),
                (size.height - 14.0, size.height - 2.0)
            );
            assert!(b.x > pl && b.x + b.width < pr, "{}: inside in x", p.text);
            assert!(b.y > pt && b.y + b.height < pb, "{}: inside in y", p.text);
        }
    }
    let l = product(DEFAULT, DisplayRange::Db12);
    let one_k = l.freq_labels().find(|lb| lb.text == "1k").expect("1k");
    let b = knockout_box(&l, &one_k);
    assert_eq!((b.y, b.height), (698.0, 12.0));
}

/// The scales' texts as built and drawn — the full view, × 2.83 about 1 kHz (the drag of 150 px
/// up), the readout's formats, each range's gain set, Range 90 and 120, and the range button.
#[test]
fn scale_texts() {
    use sauceeq_dsp::units::format::format_frequency_short;

    let l = product(DEFAULT, DisplayRange::Db12);
    assert_eq!(
        texts(freq_labels(&l, None)),
        [
            "20", "50", "100", "200", "500", "1k", "2k", "5k", "10k", "20k"
        ]
    );
    let zoomed = Layout::new(
        DEFAULT,
        &Regions::PRODUCT,
        DisplayRange::Db12,
        l.zoom_by_drag(l.x_of_freq(1000.0), -150.0),
    );
    assert_eq!(
        texts(freq_labels(&zoomed, None)),
        ["300", "400", "500", "600", "700", "800", "900", "1k", "2k"]
    );
    assert_eq!(format_frequency_short(49.81), "49.81 Hz");
    assert_eq!(format_frequency_short(1227.0), "1227 Hz");
    for (range, set, button) in [
        (DisplayRange::Db12, "+9 +6 +3 0 -3 -6 -9 -12", "12 dB"),
        (DisplayRange::Db30, "+20 +10 0 -10 -20 -30", "30 dB"),
        (
            DisplayRange::Db6,
            "+5 +4 +3 +2 +1 0 -1 -2 -3 -4 -5 -6",
            "6 dB",
        ),
        (DisplayRange::Db3, "+2 +1 0 -1 -2 -3", "3 dB"),
    ] {
        let l = product(DEFAULT, range);
        assert_eq!(texts(gain_labels(&l)).join(" "), set);
        assert_eq!(range_text(&l), button);
    }
    for (analyzer, set) in [
        (AnalyzerRange::Db90, "0 -10 -20 -30 -40 -50 -60 -70 -80 -90"),
        (
            AnalyzerRange::Db120,
            "0 -10 -20 -30 -40 -50 -60 -70 -80 -90 -100 -110 -120",
        ),
    ] {
        let l = product(DEFAULT, DisplayRange::Db12).with_analyzer_range(analyzer);
        assert_eq!(texts(gray_labels(&l)).join(" "), set);
    }
}
/// A headless tiny-skia renderer (as `smoke_tests`).
fn renderer() -> iced::Renderer {
    use iced::advanced::renderer::Headless;
    theme::load_fonts();
    let new = <iced::Renderer as Headless>::new(theme::FONT, iced::Pixels(16.0), Some("tiny-skia"));
    iced::futures::executor::block_on(new).expect("headless tiny-skia renderer")
}

/// One fresh frame of `display` through the product's canvases (`graph::element`) at the
/// reference window.
fn render(display: crate::graph::Display) -> Vec<u8> {
    render_at(display, crate::scenes::REFERENCE_SIZE)
}

/// One fresh frame of `display` through the product's canvases at `size`, RGBA rows of
/// `size.width` pixels.
fn render_at(display: crate::graph::Display, size: Size) -> Vec<u8> {
    use iced::advanced::clipboard;
    use iced::advanced::renderer::{Headless, Style};
    use iced::{mouse, window};
    use iced_test::runtime::UserInterface;
    use iced_test::runtime::user_interface::Cache;

    let mut r = renderer();
    let root = crate::graph::element(crate::graph::Graph {
        display,
        spectra: None,
        regions: &Regions::PRODUCT,
    });
    let mut ui = UserInterface::build(root, size, Cache::default(), &mut r);
    let redraw = [iced::Event::Window(window::Event::RedrawRequested(
        std::time::Instant::now(),
    ))];
    let none = mouse::Cursor::Unavailable;
    let _ = ui.update(&redraw, none, &mut r, &mut clipboard::Null, &mut Vec::new());
    let style = Style {
        text_color: Color::WHITE,
    };
    ui.draw(&mut r, &iced::Theme::Dark, &style, none);
    let pixels = Size::new(size.width as u32, size.height as u32);
    r.screenshot(pixels, 1.0, Color::BLACK)
}

/// RGB at pixel (`x`, `y`) of a frame at the reference window.
fn px(rgba: &[u8], (x, y): (i32, i32)) -> [i32; 3] {
    let w = crate::scenes::REFERENCE_SIZE.width as i32;
    let i = ((y * w + x) * 4) as usize;
    [rgba[i], rgba[i + 1], rgba[i + 2]].map(i32::from)
}

/// `c` in 8-bit channels.
fn rgb(c: Color) -> [i32; 3] {
    let [r, g, b, _] = c.into_rgba8();
    [r, g, b].map(i32::from)
}

/// Whether `a` and `b` differ by at most `tol` on every channel.
fn near(a: [i32; 3], b: [i32; 3], tol: i32) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= tol)
}

/// A label's drawn ink on a frame of `width` px: per row, the largest coverage over the columns of
/// its advance box (`left` … `right`, canvas x) — (pixel − `bg`) / (`ink` − `bg`) on the channel
/// where the two differ most — over the rows `rows`; the ink's top is the first row with coverage
/// ≥ 1/32 plus its uncovered part, its bottom the last such row plus its coverage (the built
/// audit's reading, session 46, l. 32 – 34). Returns (top, bottom, peak coverage).
fn ink(
    img: &[u8],
    width: f32,
    (left, right): (f32, f32),
    rows: std::ops::Range<i32>,
    (bg, ink): ([i32; 3], [i32; 3]),
) -> (f32, f32, f32) {
    let channel = (0..3)
        .max_by_key(|&i| (ink[i] - bg[i]).abs())
        .expect("three channels");
    let span = (ink[channel] - bg[channel]) as f32;
    let w = width as i32;
    let coverage = |y: i32| {
        (left.floor() as i32..right.ceil() as i32)
            .map(|x| {
                let i = ((y * w + x) * 4) as usize + channel;
                (f32::from(img[i]) - bg[channel] as f32) / span
            })
            .fold(0.0, f32::max)
    };
    let covered: Vec<(i32, f32)> = rows
        .map(|y| (y, coverage(y)))
        .filter(|&(_, c)| c >= 1.0 / 32.0)
        .collect();
    let (first, last) = (covered[0], covered[covered.len() - 1]);
    let peak = covered.iter().map(|&(_, c)| c).fold(0.0, f32::max);
    (
        first.0 as f32 + 1.0 - first.1.min(1.0),
        last.0 as f32 + last.1.min(1.0),
        peak,
    )
}

/// One label's drawn ink beside the centre its clause asks for (canvas px).
#[derive(Debug, Clone, Copy)]
struct Measured {
    kind: char,
    text: &'static str,
    want: f32,
    top: f32,
    bottom: f32,
}

impl Measured {
    fn centre(&self) -> f32 {
        (self.top + self.bottom) / 2.0
    }
}

/// Every product scale label at `size` (range 12, Range 90) in `mode`, its drawn ink measured on
/// a render: the frequency labels (`f`) against the centre of their cap box on baseline H − 4.5
/// (11.5 × 0.705 rows high), the gain (`g`) and analyzer (`a`) labels against their row
/// (the label's dB row; the level's row of the analyzer map) — the
/// function's maps, not the placement under test.
fn measured_labels(size: Size, mode: theme::Mode) -> Vec<Measured> {
    theme::in_mode(mode, || {
        let l = product(size, DisplayRange::Db12);
        let img = render_at(
            crate::graph::Display {
                range: DisplayRange::Db12,
                ..crate::graph::Display::default()
            },
            size,
        );
        let palette = theme::palette();
        let bg = rgb(palette.display_bg_mid);
        let h = size.height;
        let mut out = Vec::new();
        for p in freq_labels(&l, None) {
            let a = advance(p.text, FREQ_LABEL.font, FREQ_LABEL.size);
            let (top, bottom, _) = ink(
                &img,
                size.width,
                (p.x - a / 2.0, p.x + a / 2.0),
                (h - 15.0) as i32..h as i32,
                (bg, rgb(palette.label_dim)),
            );
            let want = h - 4.5 - 11.5 * 0.705 / 2.0;
            out.push(Measured {
                kind: 'f',
                text: p.text,
                want,
                top,
                bottom,
            });
        }
        let gain = gain_labels(&l).map(|p| {
            let row = l
                .db_labels()
                .find(|lb| lb.text == p.text)
                .map(|lb| lb.centre_y);
            ('g', p, DB_LABEL, palette.label_dim, row)
        });
        let gray = gray_labels(&l).map(|p| {
            let row = l
                .gray_labels()
                .find(|lb| lb.text == p.text)
                .map(|lb| lb.centre_y + k::LABEL_CENTRE_ABOVE_LINE);
            ('a', p, GRAY_LABEL, palette.scale_gray, row)
        });
        // The range button is drawn over the gain column: a plate reaching under it is read from
        // the button's last row down (`+9` at 920 × 384).
        let button = l.range_button();
        let under_button =
            |r: Rectangle| r.x < button.x + button.width && r.y < button.y + button.height;
        for (kind, p, style, colour, row) in gain.chain(gray) {
            let plate = p.plate.rect;
            let mut first = plate.y.floor() as i32 + 1;
            if kind == 'g' && under_button(plate) {
                first = first.max((button.y + button.height).ceil() as i32);
            }
            let rows = first..((plate.y + plate.height).ceil() as i32 - 1);
            let a = advance(p.text, style.font, style.size);
            let (top, bottom, _) = ink(&img, size.width, (p.x - a, p.x), rows, (bg, rgb(colour)));
            out.push(Measured {
                kind,
                text: p.text,
                want: row.expect("its row") as f32,
                top,
                bottom,
            });
        }
        out
    })
}

/// The clause's rows at 1187 × 712 and 920 × 384 (range 12, Range 90), canvas px — the gain rows
/// (`+9 … -12`) and the analyzer levels' rows (`0 … -90`), as the built audit
/// lists them (session 46, l. 34) and the grid's 920 × 384 rows (14.5 and 27 px apart from 79).
const GAIN_ROWS_712: [f32; 8] = [134.5, 190.0, 245.5, 301.0, 356.5, 412.0, 467.5, 523.0];
const GRAY_ROWS_712: [f32; 10] = [
    79.0, 142.44, 205.89, 269.33, 332.78, 396.22, 459.67, 523.11, 586.56, 650.0,
];
const GAIN_ROWS_384: [f32; 8] = [93.5, 108.0, 122.5, 137.0, 151.5, 166.0, 180.5, 195.0];
const GRAY_ROWS_384: [f32; 10] = [
    79.0, 106.0, 133.0, 160.0, 187.0, 214.0, 241.0, 268.0, 295.0, 322.0,
];

/// The label rows on the drawn pixels, at 1187 × 712 and 920 × 384, dark and light: every gain
/// and analyzer label's ink (first / last row by coverage) is centred within ± 0.5 px of its row
/// (canvas coordinates) — the renderer's whole-pixel baseline the
/// nearest, not the one below (the audit's 0.16 – 1.05 px up); every frequency label's ink rows
/// are H − 12 … H − 5 (baseline H − 4.5 — the rows above and below at under
/// half coverage); `+9` at 920 × 384 starts inside row 89, clear of the button's row 88.
#[test]
fn fix_label_snap_ink_on_the_rows() {
    for (size, gain, gray) in [
        (DEFAULT, &GAIN_ROWS_712, &GRAY_ROWS_712),
        (SMALLEST, &GAIN_ROWS_384, &GRAY_ROWS_384),
    ] {
        let h = size.height;
        for mode in [theme::Mode::Dark, theme::Mode::Light] {
            let all = measured_labels(size, mode);
            let of = |kind: char| all.iter().filter(move |m| m.kind == kind);
            let wants: Vec<f32> = of('g').map(|m| m.want).collect();
            assert_eq!(wants.len(), 8, "{size:?}");
            assert!(
                wants.iter().zip(gain).all(|(a, b)| (a - b).abs() < 0.01),
                "{wants:?}"
            );
            let wants: Vec<f32> = of('a').map(|m| m.want).collect();
            assert_eq!(wants.len(), 10, "{size:?}");
            assert!(
                wants.iter().zip(gray).all(|(a, b)| (a - b).abs() < 0.01),
                "{wants:?}"
            );
            for m in of('g').chain(of('a')) {
                assert!(
                    (m.centre() - m.want).abs() <= 0.5,
                    "{size:?} {mode:?} {}: ink {} … {}, centre {} vs row {}",
                    m.text,
                    m.top,
                    m.bottom,
                    m.centre(),
                    m.want
                );
            }
            assert_eq!(of('f').count(), if size == DEFAULT { 10 } else { 9 });
            // Rows H − 12 … H − 5 at ≥ ½ coverage, H − 13 and H − 4 under ½: the top in
            // (H − 12.5, H − 11.5], the bottom in [H − 4.5, H − 3.5).
            for m in of('f') {
                assert!(
                    m.top > h - 12.5
                        && m.top <= h - 11.5
                        && m.bottom >= h - 4.5
                        && m.bottom < h - 3.5,
                    "{size:?} {mode:?} {}: ink {} … {} vs rows H − 12 … H − 5",
                    m.text,
                    m.top,
                    m.bottom
                );
            }
            if size == SMALLEST {
                let nine = of('g').find(|m| m.text == "+9").expect("+9");
                assert!(
                    nine.top > 89.0 && nine.top < 90.0,
                    "{mode:?} `+9` from {}: inside row 89, clear of row 88",
                    nine.top
                );
            }
        }
    }
}

/// The ramp drawn (the built audit's "Could not verify"): with the pointer where `500`'s
/// distance to the readout's centre is (d₀ + 97) / 2 (d₀ 43 beside a `xxx.x Hz` readout at the
/// readout pad 5, the clause's own example; canvas coordinates), `500` is drawn at α 0.5 — its peak ink, over
/// its plate, half the peak it has with no readout (± 0.04: 8-bit levels and the glyph's own
/// coverage), dark and light.
#[test]
fn label_mid_ramp_drawn_at_half() {
    let l = product(DEFAULT, DisplayRange::Db12);
    let x500 = l.x_of_freq(500.0) as f32;
    // The readout's centre is 1.25 px left of the pointer: d = 70 to its right.
    let pointer = f64::from(x500 + (43.0 + 97.0) / 2.0) + 1.25;
    let p = freq_labels(&l, Some(pointer))
        .find(|p| p.text == "500")
        .expect("500 drawn");
    assert!((p.alpha - 0.5).abs() < 0.01, "α {}", p.alpha);
    let a = advance("500", FREQ_LABEL.font, FREQ_LABEL.size);
    for mode in [theme::Mode::Dark, theme::Mode::Light] {
        let peak = |readout_x: Option<f64>| {
            theme::in_mode(mode, || {
                let display = crate::graph::Display {
                    range: DisplayRange::Db12,
                    hover: readout_x.map(|x| crate::model::Hover {
                        readout_x: Some(x),
                        ..crate::model::Hover::default()
                    }),
                    ..crate::graph::Display::default()
                };
                let img = render_at(display, DEFAULT);
                let palette = theme::palette();
                let colours = (rgb(palette.display_bg_mid), rgb(palette.label_dim));
                ink(
                    &img,
                    DEFAULT.width,
                    (x500 - a / 2.0, x500 + a / 2.0),
                    697..712,
                    colours,
                )
                .2
            })
        };
        let (full, mid) = (peak(None), peak(Some(pointer)));
        assert!(full > 0.95, "{mode:?}: full peak {full}");
        assert!(
            (mid / full - 0.5).abs() <= 0.04,
            "{mode:?}: mid-ramp peak {mid} vs full {full}"
        );
    }
}

/// The built audit's missing renders for the scale labels ("Could not verify"),
/// dark and light, to `$FIX_LABEL_SNAP_RENDERS/<mode>-<state>.png` (committed under
/// the scene folder of the b1 states; not hashed scenes): range 6 at 1187 × 436 and 437
/// (the `+5` rule), the hover readout with `500` mid-ramp (d = (41 + 97) / 2),
/// the range list open at 920 × 384. By hand: `FIX_LABEL_SNAP_RENDERS=<dir> cargo test
/// -p sauceeq-ui --features render -- --ignored fix_label_snap_audit_renders`.
#[cfg(feature = "render")]
#[test]
#[ignore = "writes the design audit's renders; run by hand"]
fn fix_label_snap_audit_renders() {
    use crate::scenes::render::{Backend, encode_png, render_in, write_png};
    use crate::scenes::{Scene, SceneState, range_dropdown_scenes, range_empty};

    let Some(dir) = std::env::var_os("FIX_LABEL_SNAP_RENDERS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let range6 = |h: f32| Scene {
        size: Size::new(1187.0, h),
        ..range_empty(DisplayRange::Db6)
    };
    let l = product(DEFAULT, DisplayRange::Db12);
    let pointer = l.x_of_freq(500.0) as f32 + (41.0 + 97.0) / 2.0 - 0.5;
    let fresh = range_empty(DisplayRange::Db12);
    let mid_ramp = Scene {
        state: SceneState {
            cursor: Some(Point::new(pointer, 165.0)),
            ..fresh.state.clone()
        },
        ..fresh
    };
    let [open, _] = range_dropdown_scenes();
    let button = product(SMALLEST, DisplayRange::Db12).range_button();
    let list_small = Scene {
        size: SMALLEST,
        state: SceneState {
            cursor: Some(button.center()),
            ..open.state.clone()
        },
        ..open
    };
    let states = [
        ("range-6db-1187x436", range6(436.0)),
        ("range-6db-1187x437", range6(437.0)),
        ("hover-500-mid-ramp", mid_ramp),
        ("range-dropdown-open-920x384", list_small),
    ];
    for mode in [theme::Mode::Dark, theme::Mode::Light] {
        for (state, scene) in &states {
            let img = render_in(scene, Backend::TinySkia, mode).expect("render");
            let png = encode_png(&img).expect("png");
            let name = format!("{}-{state}.png", format!("{mode:?}").to_lowercase());
            write_png(&dir.join(name), &png).expect("write");
        }
    }
}
