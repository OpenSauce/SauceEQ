//! What the box shows and where each item sits.
//! Pure: the rows come from the band's parameters, the size from the rows and a text measure,
//! the items from the rows and the box's place. Pixel-index coordinates (`graph::layout`).

use sauceeq_dsp::band::{BandParams, Shape};
use sauceeq_dsp::units::format::{
    format_frequency, format_gain, format_note, format_q, format_slope,
};

use super::constants as k;
use crate::panel::icons::shape_width;

/// One row of the box, top to bottom.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    /// ⏻ · frequency · 🎧 · ✕ (always the first row).
    Frequency(String),
    /// The frequency as a note, with the piano display on.
    Note(String),
    /// Gain (shapes with gain).
    Gain(String),
    /// Q alone (shapes without gain).
    Q(String),
    /// Shape icon · Q · "Ctrl" · ⌄ (shapes with gain).
    QCtrl { shape: Shape, q: String },
    /// Shape icon · slope · ⇕ · ⌄ (shapes without gain).
    Slope { shape: Shape, slope: String },
}

/// Whether `shape`'s box shows gain + Q + "Ctrl"; the others show Q + the slope row.
// Bell, both shelves, Tilt Shelf, Even Tilt with gain (VERIFIED);
// both cuts and All Pass with the slope row (VERIFIED), Notch and Band Pass INFERRED.
#[must_use]
pub fn has_gain(shape: Shape) -> bool {
    use Shape::*;
    match shape {
        Bell | LowShelf | HighShelf | TiltShelf | FlatTilt => true,
        LowCut | HighCut | AllPass | Notch | BandPass => false,
    }
}

/// The rows of a band with `params`; with `piano` the note row follows the frequency
/// (INFERRED for every shape but the Bell). Strings are `units::format`'s.
#[must_use]
pub fn rows(params: &BandParams, piano: bool) -> Vec<Row> {
    let shape = params.shape;
    let mut rows = vec![Row::Frequency(format_frequency(params.freq_hz))];
    if piano {
        rows.push(Row::Note(format_note(params.freq_hz).unwrap_or_default()));
    }
    let q = format_q(params.q);
    if has_gain(shape) {
        rows.push(Row::Gain(format_gain(params.gain_db)));
        rows.push(Row::QCtrl { shape, q });
    } else {
        rows.push(Row::Q(q));
        let slope = format_slope(params.slope);
        rows.push(Row::Slope { shape, slope });
    }
    rows
}

/// Box height for `rows` rows: 58, or 75 with the note row.
#[must_use]
pub fn height(rows: usize) -> f32 {
    if rows > 3 {
        k::HEIGHT_4_ROWS
    } else {
        k::HEIGHT_3_ROWS
    }
}

/// Box width: `round(28 + w_col + 53)`, `w_col` the wider of the frequency and (slope rows) the
/// slope string as `measure` gives it in SauceEQ's font (never Wine's 126 / 129).
#[must_use]
pub fn width(rows: &[Row], measure: impl Fn(&str) -> f32) -> f32 {
    let w_col = rows
        .iter()
        .filter_map(|row| match row {
            Row::Frequency(s) | Row::Slope { slope: s, .. } => Some(measure(s)),
            _ => None,
        })
        .fold(0.0, f32::max);
    (k::WIDTH_LEFT + w_col + k::WIDTH_RIGHT).round()
}

/// Digit band top of row `index` (0 = the first) of a box whose top outline row is `top`.
#[must_use]
pub fn cap_top(top: f32, index: usize) -> f32 {
    top + (k::ROW1_CAP_TOP + index as f32 * k::ROW_PITCH).round()
}

/// An inclusive box of pixel columns and rows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cell {
    /// First and last column.
    pub x: (f32, f32),
    /// First and last row.
    pub y: (f32, f32),
}

/// Where a text's ink is anchored.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Anchor {
    /// Right-aligned: its last ink column.
    Right(f32),
    /// Left-aligned: its first ink column.
    Left(f32),
}

/// Which value a value text shows: what a drag or a wheel notch on it
/// changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// The frequency (also its note row).
    Freq,
    /// The gain.
    Gain,
    /// Q.
    Q,
    /// The slope.
    Slope,
}

/// A text's role (its colour; for a value, which one it is).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// A value: frequency, note, gain, Q, slope.
    Value(Field),
    /// The "Ctrl" hint.
    Ctrl,
}

/// One thing the box draws.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// ⏻.
    Power(Cell),
    /// 🎧.
    Solo(Cell),
    /// ✕.
    Delete(Cell),
    /// The shape icon.
    Icon { shape: Shape, cell: Cell },
    /// ⇕.
    UpDown(Cell),
    /// ⌄.
    Menu(Cell),
    /// A text, its cap box on `cap_top` … `cap_top + 7`.
    Text {
        text: String,
        anchor: Anchor,
        cap_top: f32,
        role: Role,
    },
}

/// The items of `rows` in a box at left outline column `x0`, top outline row `top`, `w` wide
/// (only ⏻ and the shape icon keep their distance from the left edge).
#[must_use]
pub fn items(rows: &[Row], x0: f32, top: f32, w: f32) -> Vec<Item> {
    let r = x0 + w - 1.0;
    let from_r = |(a, b): (f32, f32)| (r - a, r - b);
    let rows_at = |cap: f32, (dy, n): (f32, f32)| (cap + dy, cap + dy + n - 1.0);
    let value = |text: &String, right: f32, cap_top: f32, field: Field| Item::Text {
        text: text.clone(),
        anchor: Anchor::Right(r - right),
        cap_top,
        role: Role::Value(field),
    };
    let mut items = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let cap = cap_top(top, i);
        match row {
            Row::Frequency(s) => {
                let x = (x0 + k::POWER_X.0, x0 + k::POWER_X.1);
                items.push(Item::Power(Cell {
                    x,
                    y: rows_at(cap, k::POWER_Y),
                }));
                items.push(value(s, k::VALUE_RIGHT, cap, Field::Freq));
                let y = rows_at(cap, k::SOLO_Y);
                items.push(Item::Solo(Cell {
                    x: from_r(k::SOLO_X),
                    y,
                }));
                let y = (top + k::DELETE_Y.0, top + k::DELETE_Y.1);
                items.push(Item::Delete(Cell {
                    x: from_r(k::DELETE_X),
                    y,
                }));
            }
            // The note row is the frequency's: its drag and wheel change the frequency.
            Row::Note(s) => items.push(value(s, k::VALUE_RIGHT, cap, Field::Freq)),
            Row::Gain(s) => items.push(value(s, k::VALUE_RIGHT, cap, Field::Gain)),
            Row::Q(s) => items.push(value(s, k::VALUE_RIGHT, cap, Field::Q)),
            Row::QCtrl { shape, q } => {
                items.push(icon(*shape, x0, cap));
                items.push(value(q, k::VALUE_RIGHT, cap, Field::Q));
                items.push(Item::Text {
                    text: "Ctrl".to_owned(),
                    anchor: Anchor::Left(r - k::CTRL_LEFT),
                    cap_top: cap,
                    role: Role::Ctrl,
                });
                items.push(menu(r, cap));
            }
            Row::Slope { shape, slope } => {
                items.push(icon(*shape, x0, cap));
                items.push(value(slope, k::SLOPE_RIGHT, cap, Field::Slope));
                let y = rows_at(cap, k::UPDOWN_Y);
                items.push(Item::UpDown(Cell {
                    x: from_r(k::UPDOWN_X),
                    y,
                }));
                items.push(menu(r, cap));
            }
        }
    }
    items
}

/// The shape icon of a row whose digit band is at `cap`.
fn icon(shape: Shape, x0: f32, cap: f32) -> Item {
    let x = (x0 + k::ICON_X, x0 + k::ICON_X + shape_width(shape) - 1.0);
    let y = (cap + k::ICON_Y.0, cap + k::ICON_Y.0 + k::ICON_Y.1 - 1.0);
    Item::Icon {
        shape,
        cell: Cell { x, y },
    }
}

/// ⌄ in a row whose digit band is at `cap`, R being `r`.
fn menu(r: f32, cap: f32) -> Item {
    let x = (r - k::MENU_X.0, r - k::MENU_X.1);
    let y = (cap + k::MENU_Y.0, cap + k::MENU_Y.0 + k::MENU_Y.1 - 1.0);
    Item::Menu(Cell { x, y })
}

/// The box's rows against measured tables; expected values are the measured numbers, written out.
#[cfg(test)]
mod tests {
    use sauceeq_dsp::band::Slope;

    use super::*;

    fn params(shape: Shape, freq_hz: f64, gain_db: f64, q: f64, slope: f32) -> BandParams {
        BandParams {
            shape,
            slope: Slope::DbPerOct(slope),
            freq_hz,
            gain_db,
            q,
            enabled: true,
        }
    }

    fn s(v: &str) -> String {
        v.to_owned()
    }

    /// The rows of all ten shapes at 1 kHz +3 dB Q 1 12 dB/oct, piano off and on (the
    /// strings are the measured ones: "1000.0 Hz", "+3.00 dB", "Q: 1.000", "12 dB/oct").
    #[test]
    fn rows_for_every_shape() {
        use Shape::*;
        let gain = [Bell, LowShelf, HighShelf, TiltShelf, FlatTilt];
        let gainless = [LowCut, HighCut, AllPass, Notch, BandPass];
        for piano in [false, true] {
            // 1 kHz is B5 +21 (A4 = 440 Hz; 12·log2(1000/440) = 14.21 semitones).
            let note = piano.then(|| Row::Note(s("B5 +21")));
            for shape in gain {
                let mut want = vec![Row::Frequency(s("1000.0 Hz"))];
                want.extend(note.clone());
                want.push(Row::Gain(s("+3.00 dB")));
                want.push(Row::QCtrl {
                    shape,
                    q: s("Q: 1.000"),
                });
                let got = rows(&params(shape, 1000.0, 3.0, 1.0, 12.0), piano);
                assert_eq!(got, want, "{shape:?}, piano {piano}");
            }
            for shape in gainless {
                let mut want = vec![Row::Frequency(s("1000.0 Hz"))];
                want.extend(note.clone());
                want.push(Row::Q(s("Q: 1.000")));
                want.push(Row::Slope {
                    shape,
                    slope: s("12 dB/oct"),
                });
                let got = rows(&params(shape, 1000.0, 3.0, 1.0, 12.0), piano);
                assert_eq!(got, want, "{shape:?}, piano {piano}");
            }
        }
        // 800 Hz is "G5 +35" (piano-paramdisplay); hp-48db-80hz's cut box strings.
        let b3 = rows(&params(Bell, 800.0, -4.0, 2.5, 12.0), true);
        assert_eq!(
            b3[..3],
            [
                Row::Frequency(s("800.00 Hz")),
                Row::Note(s("G5 +35")),
                Row::Gain(s("-4.00 dB"))
            ]
        );
        let hp = rows(&params(LowCut, 80.0, 0.0, 1.0, 48.0), false);
        assert_eq!(
            hp,
            vec![
                Row::Frequency(s("80.000 Hz")),
                Row::Q(s("Q: 1.000")),
                Row::Slope {
                    shape: LowCut,
                    slope: s("48 dB/oct")
                },
            ]
        );
    }

    /// 58 / 75 px tall; W = 28 + w_col + 53 with w_col the wider of the
    /// frequency and the slope string (a 48-px column gives the trial's 129).
    #[test]
    fn size_rule() {
        let bell = rows(&params(Shape::Bell, 1000.0, 3.0, 1.0, 12.0), false);
        let cut = rows(&params(Shape::HighCut, 24940.0, 0.0, 1.0, 12.0), false);
        assert_eq!((height(bell.len()), height(4)), (58.0, 75.0));
        let measure = |t: &str| match t {
            "1000.0 Hz" => 48.0,
            "24940 Hz" => 44.0,
            "12 dB/oct" => 45.5,
            _ => 99.0,
        };
        assert_eq!(
            width(&bell, measure),
            129.0,
            "frequency only; Q never counts"
        );
        assert_eq!(
            width(&cut, measure),
            127.0,
            "the slope is wider: 28 + 45.5 + 53 rounded"
        );
    }

    /// Row 1 at top+10, pitch 16.8 → top+27, top+44, top+60.
    #[test]
    fn row_bands() {
        let tops: Vec<f32> = (0..4).map(|i| cap_top(100.0, i)).collect();
        assert_eq!(tops, [110.0, 127.0, 144.0, 160.0]);
    }

    fn text(t: &str, anchor: Anchor, cap_top: f32, role: Role) -> Item {
        let text = s(t);
        Item::Text {
            text,
            anchor,
            cap_top,
            role,
        }
    }

    fn cell(x: (f32, f32), y: (f32, f32)) -> Cell {
        Cell { x, y }
    }

    /// The measured cells for a gain shape in a box at x0 600, top 88, W 129 (R 728); digit bands
    /// 98 / 115 / 132.
    #[test]
    fn gain_shape_cells() {
        let rows = rows(&params(Shape::Bell, 1000.0, 6.0, 1.0, 12.0), false);
        let got = items(&rows, 600.0, 88.0, 129.0);
        let Item::Icon { shape, cell: icon } = got[5].clone() else {
            panic!("{:?}", got[5]);
        };
        assert_eq!(shape, Shape::Bell);
        assert_eq!(
            (icon.x.0, icon.y),
            (609.0, (130.0, 137.0)),
            "x0+9, band −2 … +5"
        );
        assert!((icon.x.1 - 621.0).abs() <= 1.3, "13 px ± 10 %: {icon:?}");
        let want = [
            Item::Power(cell((610.0, 619.0), (99.0, 109.0))),
            text(
                "1000.0 Hz",
                Anchor::Right(675.0),
                98.0,
                Role::Value(Field::Freq),
            ),
            Item::Solo(cell((687.0, 697.0), (99.0, 107.0))),
            Item::Delete(cell((714.0, 720.0), (96.0, 102.0))),
            text(
                "+6.00 dB",
                Anchor::Right(675.0),
                115.0,
                Role::Value(Field::Gain),
            ),
            got[5].clone(),
            text(
                "Q: 1.000",
                Anchor::Right(675.0),
                132.0,
                Role::Value(Field::Q),
            ),
            text("Ctrl", Anchor::Left(684.0), 132.0, Role::Ctrl),
            Item::Menu(cell((713.0, 720.0), (133.0, 137.0))),
        ];
        assert_eq!(got, want);
    }

    /// The measured cells for a slope shape in the same box: Q in row 2, slope right at R−55, ⇕.
    #[test]
    fn slope_shape_cells() {
        let rows = rows(&params(Shape::LowCut, 80.0, 0.0, 1.0, 48.0), false);
        let got = items(&rows, 600.0, 88.0, 129.0);
        let want = [
            Item::Power(cell((610.0, 619.0), (99.0, 109.0))),
            text(
                "80.000 Hz",
                Anchor::Right(675.0),
                98.0,
                Role::Value(Field::Freq),
            ),
            Item::Solo(cell((687.0, 697.0), (99.0, 107.0))),
            Item::Delete(cell((714.0, 720.0), (96.0, 102.0))),
            text(
                "Q: 1.000",
                Anchor::Right(675.0),
                115.0,
                Role::Value(Field::Q),
            ),
            Item::Icon {
                shape: Shape::LowCut,
                cell: cell((609.0, 620.0), (130.0, 137.0)),
            },
            text(
                "48 dB/oct",
                Anchor::Right(673.0),
                132.0,
                Role::Value(Field::Slope),
            ),
            Item::UpDown(cell((687.0, 694.0), (130.0, 141.0))),
            Item::Menu(cell((713.0, 720.0), (133.0, 137.0))),
        ];
        assert_eq!(got, want);
    }

    /// With the piano the note sits in row 2 and every later row moves one pitch down.
    #[test]
    fn note_row_moves_the_rest_down() {
        let rows = rows(&params(Shape::Bell, 800.0, -4.0, 2.5, 12.0), true);
        let got = items(&rows, 600.0, 88.0, 129.0);
        let caps: Vec<(String, f32)> = got
            .iter()
            .filter_map(|i| match i {
                Item::Text { text, cap_top, .. } => Some((text.clone(), *cap_top)),
                _ => None,
            })
            .collect();
        let want = [
            (s("800.00 Hz"), 98.0),
            (s("G5 +35"), 115.0),
            (s("-4.00 dB"), 132.0),
            (s("Q: 2.500"), 148.0),
            (s("Ctrl"), 148.0),
        ];
        assert_eq!(caps, want);
        assert!(got.contains(&Item::Menu(cell((713.0, 720.0), (149.0, 153.0)))));
    }
}
