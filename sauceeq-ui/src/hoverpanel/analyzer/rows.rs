//! The analyzer drawer's four setting rows (part P2b-2; the drawer sheet's setting rows and
//! states, the drawer's inside; the design's texts): Range, Resolution, Speed and Tilt at the
//! rows' tops ([`super::super::constants::SETTING_ROWS`]), each a label on the block and a value
//! well ([`Control::area`]) holding the setting's current value and the `down` chevron.
//!
//! What is drawn is laid out first as plain parts ([`rows`]) so its geometry, texts and colours
//! are testable without a renderer; [`draw`] fills them, every colour at the machine's α. The
//! look values are this file's constants and palette roles (a re-design changes them there); the wells' places are the
//! layout's. A value well follows the drawer wells' one rule ([`super::well_colours`]): its rest
//! fill, the pop tint pointed at or pressed (A-10); while its list is open (P2b-1) the fill is
//! `--c-chip-press` and no tint shows. A press on a value opens its list (`menus::analyzer`).

use std::borrow::Cow;

use iced::alignment::Vertical;
use iced::widget::canvas::{Frame, Path, Text};
use iced::widget::text::{Alignment, LineHeight};
use iced::{Color, Pixels, Point, Rectangle, Size, Vector};

use super::{AnalyzerLook, well_colours};
use crate::glyphs::{self, StrokeRule};
use crate::graph::draw::scales::CAP_HEIGHT_EM;
use crate::hoverpanel::controls::{Control, Setting};
use crate::panel::constants::{VALUE_TEXT_FACE, VALUE_TEXT_PX};
use crate::panel::fade::solid_at;
use crate::theme;

/// The four rows, top to bottom (the design: "in the order Range, Resolution, Speed, Tilt").
pub const SETTINGS: [Setting; 4] = [
    Setting::Range,
    Setting::Resolution,
    Setting::Speed,
    Setting::Tilt,
];

/// The label's left from the drawer's left, px (the design: "a label at x 10").
pub const LABEL_X: f32 = 10.0;
/// The label's line box top below its row's top, px (`--sz-drawer-label-y` 8).
pub const LABEL_Y: f32 = 8.0;
/// The label's line box, px (the design: "its line box (12 px)").
pub const LABEL_LINE: f32 = 12.0;
/// The value well's corners, px (`--r-chip` 7, the token of "a drawer's setting row").
pub const VALUE_RADIUS: f32 = 7.0;
/// The value text's left inside its well, px (`--sz-vc-pad-l` 9).
pub const VALUE_PAD_LEFT: f32 = 9.0;
/// The chevron box's right end before the well's right end, px (`--sz-vc-pad-r` 5).
pub const VALUE_PAD_RIGHT: f32 = 5.0;
/// The chevron's box, px (glyph `down`, 4o, 14 px).
pub const CHEVRON_PX: f32 = 14.0;

const _: () = assert!(LABEL_X == 10.0 && LABEL_Y == 8.0 && LABEL_LINE == 12.0);
const _: () = assert!(VALUE_RADIUS == 7.0 && VALUE_PAD_LEFT == 9.0 && VALUE_PAD_RIGHT == 5.0);
const _: () = assert!(CHEVRON_PX == 14.0);

/// The labels.
pub const RANGE_TEXT: &str = "Range";
pub const RESOLUTION_TEXT: &str = "Resolution";
pub const SPEED_TEXT: &str = "Speed";
pub const TILT_TEXT: &str = "Tilt";

/// Range's values by the setting's index.
pub const RANGE_VALUES: [&str; 3] = ["60 dB", "90 dB", "120 dB"];
/// Resolution's values by index.
pub const RESOLUTION_VALUES: [&str; 4] = ["Low", "Medium", "High", "Maximum"];
/// Speed's values by index.
pub const SPEED_VALUES: [&str; 5] = ["Very slow", "Slow", "Medium", "Fast", "Very fast"];
/// Tilt's values (each followed by ` dB/oct`, `0` included — the design's note on Tilt's values).
pub const TILT_VALUES: [(f64, &str); 5] = [
    (0.0, "0 dB/oct"),
    (1.5, "1.5 dB/oct"),
    (3.0, "3 dB/oct"),
    (4.5, "4.5 dB/oct"),
    (6.0, "6 dB/oct"),
];

/// How far a stored tilt may lie from one of Tilt's values and still be that value: shown with
/// its text and its row checked (a stored session's number a hair off a listed one),
/// dB/oct.
pub const TILT_MATCH_DB_PER_OCT: f64 = 0.01;

const _: () = assert!(TILT_MATCH_DB_PER_OCT == 0.01);

/// The row of Tilt's values that `db_per_oct` is, within [`TILT_MATCH_DB_PER_OCT`]; none for a
/// tilt off them all.
#[must_use]
pub fn tilt_row(db_per_oct: f64) -> Option<usize> {
    TILT_VALUES
        .iter()
        .position(|&(v, _)| (v - db_per_oct).abs() <= TILT_MATCH_DB_PER_OCT)
}

/// `setting`'s label.
#[must_use]
pub const fn label(setting: Setting) -> &'static str {
    match setting {
        Setting::Range => RANGE_TEXT,
        Setting::Resolution => RESOLUTION_TEXT,
        Setting::Speed => SPEED_TEXT,
        Setting::Tilt => TILT_TEXT,
    }
}

/// The text of `setting`'s current value in `look`. A tilt off Tilt's five values (a stored
/// session's only; [`tilt_row`]) shows its stored number in the table's own pattern — at most one decimal, a
/// whole number with none — followed by ` dB/oct` ([`tilt_text`]).
#[must_use]
pub fn value_text(look: &AnalyzerLook, setting: Setting) -> Cow<'static, str> {
    // Each list has one text per variant of its enum (`ALL`), so the index is in range.
    fn pick(texts: &[&'static str], i: i32) -> Cow<'static, str> {
        let text = usize::try_from(i).ok().and_then(|i| texts.get(i));
        Cow::Borrowed(text.copied().unwrap_or(""))
    }
    match setting {
        Setting::Range => pick(&RANGE_VALUES, look.range.index()),
        Setting::Resolution => pick(&RESOLUTION_VALUES, look.resolution.index()),
        Setting::Speed => pick(&SPEED_VALUES, look.speed.index()),
        Setting::Tilt => tilt_row(look.tilt_db_per_oct).map_or_else(
            || Cow::Owned(tilt_text(look.tilt_db_per_oct)),
            |row| Cow::Borrowed(TILT_VALUES[row].1),
        ),
    }
}

/// A tilt of `db_per_oct` in the table's pattern: rounded to one decimal, a trailing `.0`
/// dropped (`2 dB/oct`, `2.3 dB/oct`, `-1.5 dB/oct`; a value rounding to zero is `0 dB/oct`).
#[must_use]
pub fn tilt_text(db_per_oct: f64) -> String {
    let tenths = (db_per_oct * 10.0).round();
    // `+ 0.0` turns a negative zero into zero, so -0.04 reads `0`, not `-0`.
    let v = tenths / 10.0 + 0.0;
    if tenths % 10.0 == 0.0 {
        format!("{v:.0} dB/oct")
    } else {
        format!("{v:.1} dB/oct")
    }
}

/// One row laid out, in window coordinates, its colours at α 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub setting: Setting,
    /// The label's text and its line box's top-left.
    pub label: &'static str,
    pub label_at: Point,
    /// `--c-ink-2`.
    pub label_ink: Color,
    /// The value well.
    pub well: Rectangle,
    /// Its fill: the well fill, or `--c-chip-press` while its list is open.
    pub fill: Color,
    /// The pop tint over the fill (pointed at, pressed), in the well's shape.
    pub tint: Option<Color>,
    /// The value's text ([`value_text`]), its left on the well's middle row.
    pub value: Cow<'static, str>,
    pub value_at: Point,
    /// `--c-ink`.
    pub value_ink: Color,
    /// The chevron's box.
    pub chevron: Rectangle,
    /// `--c-ink-2`.
    pub chevron_ink: Color,
}

/// The four rows of the drawer whose top-left is `origin`, with the pointed-at and pressed
/// controls (the setting rows and their pointed-at / pressed states).
#[must_use]
pub fn rows(
    origin: Point,
    look: &AnalyzerLook,
    pointed: Option<Control>,
    pressed: Option<Control>,
) -> [Row; 4] {
    let palette = theme::palette();
    SETTINGS.map(|setting| {
        let control = Control::Setting(setting);
        let area = control.area();
        let well = Rectangle::new(origin + Vector::new(area.x, area.y), area.size());
        let colours = well_colours(look, control, pointed, pressed);
        let open = look.list_open == Some(setting);
        let fill = if open {
            palette.bar_item_open_fill
        } else {
            colours.fill
        };
        let middle = well.center_y();
        let chevron_x = well.x + well.width - VALUE_PAD_RIGHT - CHEVRON_PX;
        Row {
            setting,
            label: label(setting),
            label_at: origin + Vector::new(LABEL_X, area.y + LABEL_Y),
            label_ink: palette.ink_2,
            well,
            fill,
            tint: colours.tint.filter(|_| !open),
            value: value_text(look, setting),
            value_at: Point::new(well.x + VALUE_PAD_LEFT, middle),
            value_ink: palette.ink,
            chevron: Rectangle::new(
                Point::new(chevron_x, middle - CHEVRON_PX / 2.0),
                Size::new(CHEVRON_PX, CHEVRON_PX),
            ),
            chevron_ink: palette.ink_2,
        }
    })
}

fn fade(c: Color, alpha: f32) -> Color {
    Color {
        a: c.a * alpha,
        ..c
    }
}

/// Draws the four rows of the drawer whose top-left is `origin` at `alpha`: per row the label,
/// the well, its tint, the value text, the chevron.
pub fn draw(
    frame: &mut Frame,
    origin: Point,
    look: &AnalyzerLook,
    alpha: f32,
    pointed: Option<Control>,
    pressed: Option<Control>,
) {
    let stroke = StrokeRule::PerUnits(glyphs::GLYPH_STROKE, glyphs::GLYPH_UNITS);
    // The value placed by its cap box (Nunito's cap height), centred on the well's middle row:
    // the band panel's text-in-a-well rule.
    let cap = VALUE_TEXT_PX * CAP_HEIGHT_EM;
    for row in rows(origin, look, pointed, pressed) {
        frame.fill_text(Text {
            content: row.label.to_owned(),
            position: row.label_at,
            color: fade(row.label_ink, alpha),
            size: Pixels(crate::bar::draw::TEXT_PX),
            line_height: LineHeight::Absolute(Pixels(LABEL_LINE)),
            font: crate::bar::draw::TEXT_FACE,
            align_x: Alignment::Left,
            align_y: Vertical::Top,
            ..Text::default()
        });
        let shape =
            Path::rounded_rectangle(row.well.position(), row.well.size(), VALUE_RADIUS.into());
        frame.fill(&shape, fade(row.fill, alpha));
        if let Some(tint) = row.tint {
            frame.fill(&shape, fade(tint, alpha));
        }
        frame.fill_text(Text {
            content: row.value.into_owned(),
            position: row.value_at,
            color: solid_at(row.value_ink, &[row.fill], alpha),
            size: Pixels(VALUE_TEXT_PX),
            line_height: LineHeight::Absolute(Pixels(cap)),
            font: VALUE_TEXT_FACE,
            align_x: Alignment::Left,
            align_y: Vertical::Center,
            ..Text::default()
        });
        glyphs::draw(
            frame,
            &glyphs::CHEVRON_DOWN,
            row.chevron.position(),
            row.chevron.size(),
            stroke,
            solid_at(row.chevron_ink, &[row.fill], alpha),
            solid_at(row.fill, &[], alpha),
        );
    }
}
