//! The section's six value wells — Range, Threshold, Attack, Release and the detector's Low and
//! High corners — and the order sign between the corners: what each shows, its law, where its
//! typed field lies, how a pointer gesture on it becomes [`Input`]s ([`Press`]) and how it is
//! drawn ([`draw`]). The gestures' host writes are `panel::gesture::well` / `well_typed`.
//!
//! A press drags a well vertically through the value field's machine (`widgets::drag_value`:
//! lazy begin past its threshold, Shift fine at a tenth), each well's law its own constants table
//! ([`Well::rates`]); the wheel steps it; a double-click on the value opens its typed field, a
//! double-click elsewhere on the well or a Ctrl+click resets it — the band knobs' rules.

use iced::alignment::Vertical;
use iced::widget::canvas::{Frame, Path, Text};
use iced::widget::text::{Alignment, LineHeight};
use iced::{Color, Font, Pixels, Point, Size, mouse};
use sauceeq_dsp::dynamics as law;
use sauceeq_dsp::units::format::{
    format_corner, format_range, format_threshold, format_time_percent,
};
use sauceeq_dsp::units::parse::{parse_corner, parse_range, parse_threshold, parse_time_percent};
use sauceeq_dsp::units::{freq, gain};

use super::{Part, active};
use crate::backend::BandParam;
use crate::backend::params::BandDynamics;
use crate::bar::draw::advance;
use crate::chrome::constants::DYN_WELL_PAD;
use crate::glyphs::{self, Glyph, StrokeRule};
use crate::graph::draw::scales::CAP_HEIGHT_EM;
use crate::knob::KnobConstants;
use crate::knob::widget::LABEL_PX;
use crate::model::EqState;
use crate::panel::Model;
use crate::panel::constants::{VALUE_TEXT_FACE, VALUE_TEXT_PX, WELL_RADIUS};
use crate::panel::fade;
use crate::panel::widget::{Tint, WellState, well_look};
use crate::theme;
use crate::widgets::drag_value::{self, Delta, DragInput, DragLogic, DragOutput};

/// Threshold's drag, dB per px (80 dB over 320 px).
pub const THRESHOLD_DB_PER_PX: f64 = 0.25;
/// Threshold's wheel, dB per notch.
pub const THRESHOLD_DB_PER_NOTCH: f64 = 1.0;
/// Attack's and Release's drag, per cent per px (200 px end to end).
pub const TIME_PCT_PER_PX: f64 = 0.5;
/// Attack's and Release's wheel, per cent per notch.
pub const TIME_PCT_PER_NOTCH: f64 = 5.0;
const _: () = assert!(THRESHOLD_DB_PER_PX == 0.25 && THRESHOLD_DB_PER_NOTCH == 1.0);
const _: () = assert!(TIME_PCT_PER_PX == 0.5 && TIME_PCT_PER_NOTCH == 5.0);

/// A labelled well's typed field: 4m's band-controls kind, w × h, its right edge
/// [`FIELD_INSET_R`] in from the well's, vertically centred.
pub const FIELD: (f32, f32) = (68.0, 21.0);
/// See [`FIELD`].
pub const FIELD_INSET_R: f32 = 3.0;
/// The order sign's glyph box, px (`--sz-glyph-sm`), centred in its part.
pub const ORDER_GLYPH_PX: f32 = 14.0;
/// The labels' face (`--fw-label`), as the knob labels'.
const LABEL_FACE: Font = theme::FONT_SEMIBOLD;

/// The order sign while low < high: `lt`, 16 units, stroked.
pub static LT: Glyph = Glyph::new(16.0, 16.0, &[stroke("M10 4.5 L5.5 8 L10 11.5")]);
/// The order sign while low ≥ high: `ge`, 16 units, stroked.
pub static GE: Glyph = Glyph::new(
    16.0,
    16.0,
    &[stroke("M6 3.5 L10.5 7 L6 10.5"), stroke("M6 13 L10.5 13")],
);

const fn stroke(data: &'static str) -> glyphs::Part {
    glyphs::Part {
        shape: glyphs::Shape::Path(data),
        paint: glyphs::Paint::Stroke,
    }
}

/// A value well of the section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Well {
    /// C4, dB, −30 … +30.
    Range,
    /// C3, dBFS, −80 … 0.
    Threshold,
    /// C5, per cent.
    Attack,
    /// C6, per cent.
    Release,
    /// C7a, the Free detector's low corner, Hz.
    Low,
    /// C7b, the Free detector's high corner, Hz.
    High,
}

impl Well {
    /// Reading order: the Tab order of their fields.
    pub const ALL: [Well; 6] = [
        Well::Range,
        Well::Threshold,
        Well::Attack,
        Well::Release,
        Well::Low,
        Well::High,
    ];

    /// Its part of the section (place, and whether it takes input: [`active`]).
    #[must_use]
    pub const fn part(self) -> Part {
        match self {
            Well::Range => Part::Range,
            Well::Threshold => Part::Threshold,
            Well::Attack => Part::Attack,
            Well::Release => Part::Release,
            Well::Low => Part::Low,
            Well::High => Part::High,
        }
    }

    /// The band parameter it sets.
    #[must_use]
    pub const fn param(self) -> BandParam {
        match self {
            Well::Range => BandParam::Range,
            Well::Threshold => BandParam::Threshold,
            Well::Attack => BandParam::Attack,
            Well::Release => BandParam::Release,
            Well::Low => BandParam::DetLow,
            Well::High => BandParam::DetHigh,
        }
    }

    /// Its label; the corners have none.
    #[must_use]
    pub const fn label(self) -> Option<&'static str> {
        match self {
            Well::Range => Some("Range"),
            Well::Threshold => Some("Threshold"),
            Well::Attack => Some("Attack"),
            Well::Release => Some("Release"),
            Well::Low | Well::High => None,
        }
    }

    /// Its value in `d`.
    #[must_use]
    pub fn get(self, d: &BandDynamics) -> f64 {
        match self {
            Well::Range => d.range_db,
            Well::Threshold => d.threshold_db,
            Well::Attack => d.attack_pct,
            Well::Release => d.release_pct,
            Well::Low => d.low_hz,
            Well::High => d.high_hz,
        }
    }

    /// `d` with its value `v`, unclamped.
    #[must_use]
    pub fn with(self, d: BandDynamics, v: f64) -> BandDynamics {
        let mut d = d;
        *match self {
            Well::Range => &mut d.range_db,
            Well::Threshold => &mut d.threshold_db,
            Well::Attack => &mut d.attack_pct,
            Well::Release => &mut d.release_pct,
            Well::Low => &mut d.low_hz,
            Well::High => &mut d.high_hz,
        } = v;
        d
    }

    /// Its reset target: the host default (Range −6, Threshold −30, Attack / Release 50, Low
    /// 100 Hz, High 10 kHz).
    #[must_use]
    pub fn default_value(self) -> f64 {
        self.get(&BandDynamics::default())
    }

    /// Its value's text: `-6.00 dB`, `-30.0 dBFS`, `50%`, `100.00 Hz`.
    #[must_use]
    pub fn text(self, v: f64) -> String {
        match self {
            Well::Range => format_range(v),
            Well::Threshold => format_threshold(v),
            Well::Attack | Well::Release => format_time_percent(v),
            Well::Low | Well::High => format_corner(v),
        }
    }

    /// Typed text, parsed by the units, not clamped.
    #[must_use]
    pub fn parse(self, s: &str) -> Option<f64> {
        match self {
            Well::Range => parse_range(s),
            Well::Threshold => parse_threshold(s),
            Well::Attack | Well::Release => parse_time_percent(s),
            Well::Low | Well::High => parse_corner(s),
        }
    }

    /// Its range of values.
    #[must_use]
    pub const fn bounds(self) -> (f64, f64) {
        match self {
            Well::Range => (law::RANGE_MIN_DB, law::RANGE_MAX_DB),
            Well::Threshold => (law::THRESHOLD_MIN_DBFS, law::THRESHOLD_MAX_DBFS),
            Well::Attack | Well::Release => (law::TIME_MIN_PCT, law::TIME_MAX_PCT),
            Well::Low | Well::High => (law::CORNER_MIN_HZ, law::CORNER_MAX_HZ),
        }
    }

    /// `v` on its law's normalised scale: Range the gain knob's (linear ±30 dB), the corners the
    /// frequency knob's (log, `units::freq`), the others linear over their range.
    #[must_use]
    pub fn norm(self, v: f64) -> f64 {
        let (lo, hi) = self.bounds();
        match self {
            Well::Range => gain::db_to_normalized(v),
            Well::Low | Well::High => freq::hz_to_normalized(v),
            Well::Threshold | Well::Attack | Well::Release => (v - lo) / (hi - lo),
        }
    }

    /// [`Well::norm`]'s inverse.
    #[must_use]
    pub fn denorm(self, n: f64) -> f64 {
        let (lo, hi) = self.bounds();
        match self {
            Well::Range => gain::normalized_to_db(n),
            Well::Low | Well::High => freq::normalized_to_hz(n),
            Well::Threshold | Well::Attack | Well::Release => lo + n * (hi - lo),
        }
    }

    /// `v` moved by `travel` on its normalised scale ([`Well::norm`]); the linear wells add in
    /// their own unit, so whole steps land on whole values (50 % + one notch is 55 %, exactly).
    #[must_use]
    pub fn offset(self, v: f64, travel: f64) -> f64 {
        let (lo, hi) = self.bounds();
        match self {
            Well::Low | Well::High => self.denorm(self.norm(v) + travel),
            Well::Range | Well::Threshold | Well::Attack | Well::Release => v + travel * (hi - lo),
        }
    }

    /// Its drag and wheel table for `drag_value::normalised_delta`: Range and the corners the
    /// knobs' own (the gain and frequency knobs' steps); Threshold 0.25 dB per px and 1 dB per
    /// notch; Attack and Release 0.5 % per px and 5 % per notch; the knobs' fine ratio for all.
    #[must_use]
    pub fn rates(self) -> KnobConstants {
        let k = KnobConstants::default();
        let (lo, hi) = self.bounds();
        let span = hi - lo;
        let (per_px, per_notch) = match self {
            Well::Range | Well::Low | Well::High => return k,
            Well::Threshold => (THRESHOLD_DB_PER_PX, THRESHOLD_DB_PER_NOTCH),
            Well::Attack | Well::Release => (TIME_PCT_PER_PX, TIME_PCT_PER_NOTCH),
        };
        KnobConstants {
            drag_px_full_range: span / per_px,
            wheel_notch: per_notch / span,
            ..k
        }
    }

    /// Its rectangle, block-local.
    #[must_use]
    pub fn rect(self) -> [f32; 4] {
        self.part().rect()
    }

    /// Where its typed field lies for the settings `d`, block-local: a labelled well's [`FIELD`]
    /// over the value, its right edge [`FIELD_INSET_R`] in, widened leftwards to the value's
    /// first glyph where the value drawn is longer (`-30.0 dBFS`); a corner's whole well. A
    /// double-click there opens the field.
    #[must_use]
    pub fn field(self, d: &BandDynamics) -> [f32; 4] {
        let [x, y, w, h] = self.rect();
        match self.label() {
            Some(_) => {
                let (fw, fh) = FIELD;
                let right = x + w - FIELD_INSET_R;
                let width = advance(&self.text(self.get(d)), VALUE_TEXT_FACE, VALUE_TEXT_PX);
                let value_left = (x + w - DYN_WELL_PAD - width).floor();
                let left = (right - fw).min(value_left);
                [left, y + (h - fh) / 2.0, right - left, fh]
            }
            None => [x, y, w, h],
        }
    }

    /// The well of `m`'s open section under block-local `p` that takes input.
    #[must_use]
    pub fn under(p: Point, m: &Model) -> Option<Well> {
        Well::ALL
            .into_iter()
            .find(|w| within(w.rect(), p) && active(w.part(), m))
    }
}

/// Whether `well` of `eq`'s shown band takes input: the band is dynamic and the well is active
/// ([`active`]: not under Auto for Threshold, Attack and Release, the corners only while Free,
/// nothing on a shape without gain or a bypassed band).
#[must_use]
pub fn takes(eq: &EqState, well: Well) -> bool {
    Model::of(eq).is_some_and(|m| m.dynamics.on && active(well.part(), &m))
}

/// Whether block-local `p` lies in `[x, y, w, h]`.
fn within([x, y, w, h]: [f32; 4], p: Point) -> bool {
    (x..x + w).contains(&p.x) && (y..y + h).contains(&p.y)
}

/// What a pointer gesture on a well asks for (`Message::PanelWell`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    /// A drag passed the threshold: open the host gesture.
    Begin,
    /// The drag moved by `delta`, Shift held iff `fine`.
    Drag {
        /// Raw amount.
        delta: Delta,
        /// Shift held.
        fine: bool,
    },
    /// The drag's release.
    End,
    /// A wheel turn of `notches` (up positive), Shift held iff `fine`: one gesture.
    Wheel {
        /// Notches.
        notches: f32,
        /// Shift held.
        fine: bool,
    },
    /// A double-click off the value, or a Ctrl+click: back to the default.
    Reset,
    /// A double-click on the value: open the typed field.
    Entry,
}

/// What the panel knows of an event besides the event itself.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Context {
    /// The pointer, block-local; `None` outside the window.
    pub at: Option<Point>,
    /// The press lands on the panel ([`crate::panel::widget`]'s `takes`).
    pub inside: bool,
    /// A wheel reaches the panel's controls (no press held).
    pub wheel_free: bool,
    /// Shift held.
    pub shift: bool,
    /// Ctrl (Cmd on macOS) held.
    pub command: bool,
    /// The event's time, ms on the panel's clock.
    pub t_ms: f64,
}

/// The wells' press: the value field's machine, the well it is on, and the well the last press
/// landed on (a second press on another well is no double-click).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Press {
    logic: DragLogic,
    well: Option<Well>,
    last: Option<Well>,
}

impl Press {
    /// The well a press holds.
    #[must_use]
    pub fn held(&self) -> Option<Well> {
        self.well.filter(|_| self.logic.is_pressed())
    }

    /// Feeds one mouse event with the section of `m` (`None`: closed); returns what the wells
    /// ask for, in order.
    pub fn on_mouse(
        &mut self,
        event: &mouse::Event,
        m: Option<&Model>,
        cx: Context,
    ) -> Vec<(Well, Input)> {
        use mouse::Event as E;
        let under = cx.at.zip(m).and_then(|(p, m)| Well::under(p, m));
        match *event {
            E::ButtonPressed(mouse::Button::Left) => {
                // A press still held means its release was lost: it ends first.
                let mut out = self.end();
                let (Some(well), Some(p)) = (under.filter(|_| cx.inside), cx.at) else {
                    self.last = None;
                    return out;
                };
                if cx.command {
                    self.last = None;
                    out.push((well, Input::Reset));
                    return out;
                }
                if self.last != Some(well) {
                    self.logic = DragLogic::default();
                }
                (self.last, self.well) = (Some(well), Some(well));
                let press = DragInput::Press {
                    y: p.y,
                    t_ms: cx.t_ms,
                };
                for o in self.logic.handle(press, &well.rates()) {
                    if o == DragOutput::RequestEntry {
                        let d = m.map(|m| m.dynamics).unwrap_or_default();
                        let on_value = within(well.field(&d), p);
                        out.push((well, if on_value { Input::Entry } else { Input::Reset }));
                    }
                }
                out
            }
            E::CursorMoved { .. } => {
                let (Some(well), Some(p)) = (self.held(), cx.at) else {
                    return Vec::new();
                };
                let moved = DragInput::Move {
                    y: p.y,
                    dt_s: 0.0,
                    fine: cx.shift,
                };
                let outs = self.logic.handle(moved, &well.rates());
                outs.into_iter().filter_map(|o| input(well, o)).collect()
            }
            E::ButtonReleased(mouse::Button::Left) => self.end(),
            E::WheelScrolled { delta } => {
                let Some(well) = under.filter(|_| cx.inside && cx.wheel_free) else {
                    return Vec::new();
                };
                let notches = drag_value::notches(delta, &well.rates());
                let wheel = Input::Wheel {
                    notches,
                    fine: cx.shift,
                };
                (notches != 0.0 && notches.is_finite())
                    .then_some((well, wheel))
                    .into_iter()
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// The held press released: its drag's end, if it dragged.
    fn end(&mut self) -> Vec<(Well, Input)> {
        let Some(well) = self.held() else {
            return Vec::new();
        };
        let outs = self.logic.handle(DragInput::Release, &well.rates());
        outs.into_iter().filter_map(|o| input(well, o)).collect()
    }
}

/// The input a drag output of `well` is; a click or an entry request is none here.
fn input(well: Well, o: DragOutput) -> Option<(Well, Input)> {
    match o {
        DragOutput::BeginEdit => Some((well, Input::Begin)),
        DragOutput::Set { delta, fine } => Some((well, Input::Drag { delta, fine })),
        DragOutput::EndEdit => Some((well, Input::End)),
        DragOutput::Clicked | DragOutput::RequestEntry => None,
    }
}

/// The value wells and the order sign of `m`'s open section, the block's top-left pixel at `o`:
/// each well `--bc-well`, r 8, by the wells' rule (dimmed while it takes no input, values kept;
/// `lit`'s tint — pointed at or pressed — in `pop`); a labelled well's label 8 in from its left
/// (`--fs-label` / `--fw-label`) and value right-aligned 8 in (`--fs-value`), a corner's value
/// centred, all in `--bc-text`, `--bc-ink-dim` dimmed; the order sign `lt`, or `ge` in
/// `--bc-text` while low ≥ high, 14 px centred in its part, `--bc-glyph`, dimmed with the corners.
pub fn draw(frame: &mut Frame, o: Point, m: &Model, lit: Option<(Well, Tint)>, pop: Color) {
    let palette = theme::palette();
    let ink = |dimmed: bool| {
        if dimmed {
            palette.panel_ink_dim
        } else {
            palette.panel_text
        }
    };
    for well in Well::ALL {
        let dimmed = !active(well.part(), m);
        let tint = lit.filter(|&(w, _)| w == well && !dimmed).map(|(_, t)| t);
        let state = WellState {
            engaged: false,
            dimmed,
            tint,
        };
        let look = well_look(state, palette.panel_text, pop);
        let [x, y, w, h] = well.rect();
        let at = Point::new(o.x + x, o.y + y);
        let shape = Path::rounded_rectangle(at, Size::new(w, h), WELL_RADIUS.into());
        frame.fill(&shape, fade::ink(look.fill));
        if let Some(t) = look.tint {
            frame.fill(&shape, fade::ink(t));
        }
        let mid = at.y + h / 2.0;
        let value = well.text(well.get(&m.dynamics));
        let on = (ink(dimmed), &crate::panel::widget::pad(m, &look)[..]);
        match well.label() {
            Some(label) => {
                let left = Point::new(at.x + DYN_WELL_PAD, mid);
                text(
                    frame,
                    label,
                    left,
                    Alignment::Left,
                    (LABEL_PX, LABEL_FACE),
                    on,
                );
                let right = Point::new(at.x + w - DYN_WELL_PAD, mid);
                let face = (VALUE_TEXT_PX, VALUE_TEXT_FACE);
                text(frame, &value, right, Alignment::Right, face, on);
            }
            None => {
                let centre = Point::new(at.x + w / 2.0, mid);
                let face = (VALUE_TEXT_PX, VALUE_TEXT_FACE);
                text(frame, &value, centre, Alignment::Center, face, on);
            }
        }
    }
    let crossed = crossed(&m.dynamics);
    let dimmed = !active(Part::Low, m);
    let colour = match (dimmed, crossed) {
        (true, _) => palette.panel_ink_dim,
        (false, true) => palette.panel_text,
        (false, false) => palette.ink_2,
    };
    let [x, y, w, h] = Part::Order.rect();
    let g = ORDER_GLYPH_PX;
    let at = Point::new(o.x + x + (w - g) / 2.0, o.y + y + (h - g) / 2.0);
    let glyph = if crossed { &GE } else { &LT };
    let rule = StrokeRule::PerUnits(glyphs::GLYPH_STROKE, glyphs::GLYPH_UNITS);
    // Strokes only: no part knocks out, so the ground is never painted.
    let ground = palette.panel_bg;
    let (colour, ground) = (fade::ink(colour), fade::ink(ground));
    glyphs::draw(frame, glyph, at, Size::new(g, g), rule, colour, ground);
}

/// Whether `d`'s corners cross (low ≥ high: allowed, it runs as given): the order sign is `ge`.
#[must_use]
pub fn crossed(d: &BandDynamics) -> bool {
    d.low_hz >= d.high_hz
}

/// `s` at `px` in `font`, one line, its cap box centred on `at.y`, aligned on `at.x` by `align`
/// (the block's well text rule), in `c.0` drawn solid on the pad `c.1` ([`fade::solid_ink`]).
fn text(
    frame: &mut Frame,
    s: &str,
    at: Point,
    align: Alignment,
    face: (f32, Font),
    c: (Color, &[Color]),
) {
    let (px, font) = face;
    frame.fill_text(Text {
        content: s.to_owned(),
        position: at,
        color: fade::solid_ink(c.0, c.1),
        size: Pixels(px),
        line_height: LineHeight::Absolute(Pixels(px * CAP_HEIGHT_EM)),
        font,
        align_x: align,
        align_y: Vertical::Center,
        ..Text::default()
    });
}

#[cfg(test)]
#[path = "wells_tests.rs"]
mod tests;
