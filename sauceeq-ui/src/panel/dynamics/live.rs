//! The section's live state while audio plays: the live line under the wells (`Level` ·
//! `Threshold` · `Move`), the move bar inside Range and the level bar with the threshold's tick
//! inside Threshold. Pure but for [`draw`].
//!
//! The values are the backend's (`ParamBackend::dynamics_live`, read by the app on every frame).
//! The bars show the latest values every frame; the numbers refresh on a 100 ms clock
//! ([`NumberClock`]), each the latest value at its tick, no averaging, no hold. With nothing
//! reported the line reads `-INF dBFS` · the threshold in use at rest · `0.00 dB`. On a shape
//! without gain and while the band is bypassed the line is empty and the bars show no level and
//! no move. While the shown band listens to the sidechain and the host gives none, the line is
//! the no-sidechain notice instead ([`Line::Notice`]).

use std::cell::Cell;
use std::time::{Duration, Instant};

use iced::alignment::Vertical;
use iced::widget::canvas::{Frame, Path, Text};
use iced::widget::text::{Alignment, LineHeight};
use iced::{Color, Font, Pixels, Point, Size};
use sauceeq_dsp::band::{BandId, MAX_BANDS};
use sauceeq_dsp::dynamics::auto::{AutoThreshold, effective_threshold_db};
use sauceeq_dsp::dynamics::detector::LEVEL_FLOOR_DB;
use sauceeq_dsp::units::format::{format_range, format_threshold};

use super::wells::Well;
use super::{LIVE_LINE, Part, inactive};
use crate::backend::DynamicsLive;
use crate::backend::params::BandDynamics;
use crate::bar::draw::advance;
use crate::chrome::constants::{DYN_BAR, DYN_LIVE_GAPS, DYN_TICK, DYN_WELL_PAD};
use crate::glyphs::{self, Glyph, StrokeRule};
use crate::graph::draw::scales::CAP_HEIGHT_EM;
use crate::knob::widget::LABEL_PX;
use crate::panel::Dims;
use crate::panel::Model;
use crate::panel::fade;
use crate::theme::{self, DynRoles, Palette};

/// The live numbers' clock, ms: a legibility time.
pub const NUMBER_CLOCK_MS: u64 = 100;
const _: () = assert!(NUMBER_CLOCK_MS == 100);

/// The level with none (nothing reported, or the detector at its floor).
pub const LEVEL_NONE: &str = "-INF dBFS";
/// The live line's labels, left to right.
pub const LABELS: [&str; 3] = ["Level", "Threshold", "Move"];
/// The no-sidechain notice's two texts: its words, then its tail after ` · `.
pub const NOTICE: [&str; 2] = ["No sidechain from the host", "\u{b7} the band stays static"];
/// The notice's glyph box, px (`--sz-glyph-sm`), before its words.
pub const NOTICE_GLYPH_PX: f32 = 14.0;
const _: () = assert!(NOTICE_GLYPH_PX == 14.0);
/// The notice's glyph: `key`.
pub static NOTICE_GLYPH: &Glyph = &glyphs::KEY;
/// The values' size, px (`--fs-box`); their face is [`theme::FONT_VALUE`] (`--fw-box` 850).
pub const VALUE_PX: f32 = theme::PARAM_DISPLAY_TEXT_PX;
const LABEL_FACE: Font = theme::FONT_SEMIBOLD;
const VALUE_FACE: Font = theme::FONT_VALUE;
/// How far the tick reaches past the bar's bottom edge, px (its 7 px stand 2 px past either
/// edge of the 3 px bar).
const TICK_PAST_BAR: f32 = 2.0;

/// What the section shows live for the shown band: the latest values (the bars, every frame)
/// and the values at the last number tick (the line). `None`: nothing reported.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Live {
    /// The latest values.
    pub bars: Option<DynamicsLive>,
    /// The values at the last tick of the [`NumberClock`].
    pub numbers: Option<DynamicsLive>,
    /// The host gives no sidechain input at all (`ParamBackend::sidechain_present` false).
    pub no_sidechain: bool,
}

/// What the live line shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    /// Level · Threshold · Move: the three values ([`values`]).
    Values([String; 3]),
    /// The no-sidechain notice ([`NOTICE`]).
    Notice,
}

impl Line {
    /// The texts the line draws, left to right.
    #[must_use]
    pub fn texts(&self) -> Vec<String> {
        match self {
            Line::Values(values) => LABELS
                .iter()
                .zip(values)
                .flat_map(|(l, v)| [(*l).to_owned(), v.clone()])
                .collect(),
            Line::Notice => NOTICE.map(str::to_owned).to_vec(),
        }
    }
}

/// The live line of `m` with the values at the last tick `numbers`: none while the section is
/// inactive; the notice while the shown band listens to the sidechain and the host gives none
/// (`no_sidechain`); else the values.
#[must_use]
pub fn line(m: &Model, numbers: Option<DynamicsLive>, no_sidechain: bool) -> Option<Line> {
    if inactive(m) {
        None
    } else if m.dynamics.sidechain && no_sidechain {
        Some(Line::Notice)
    } else {
        Some(Line::Values(values(&m.dynamics, numbers)))
    }
}

/// The live numbers' 100 ms clock on the frame instants: every band's latest values are taken
/// at a tick and held until the next; a tick is due [`NUMBER_CLOCK_MS`] after the one before
/// (the first frame, or a frame after a pause in the frames, ticks at once).
#[derive(Debug, Clone, Default)]
pub struct NumberClock {
    next: Option<Instant>,
    shown: [Option<DynamicsLive>; MAX_BANDS],
}

impl NumberClock {
    /// A frame at `now` with every band's `latest` values: at a due tick they become the shown
    /// numbers. Returns whether it ticked.
    pub fn frame(&mut self, now: Instant, latest: &[Option<DynamicsLive>; MAX_BANDS]) -> bool {
        let period = Duration::from_millis(NUMBER_CLOCK_MS);
        if self.next.is_some_and(|due| now < due) {
            return false;
        }
        self.shown = *latest;
        // On the beat while frames run; from `now` after a pause.
        self.next = Some(match self.next {
            Some(due) if now < due + period => due + period,
            _ => now + period,
        });
        true
    }

    /// `band`'s numbers at the last tick.
    #[must_use]
    pub fn shown(&self, band: BandId) -> Option<DynamicsLive> {
        self.shown.get(band.index()).copied().flatten()
    }
}

/// The threshold in use with nothing reported (dBFS): the manual one, or under Auto the Auto
/// threshold at rest — its floor for the band's range, as the audio thread reads it before any
/// signal (`effective_threshold_db` on a fresh estimate).
#[must_use]
pub fn resting_threshold(d: &BandDynamics) -> f64 {
    let Some(dsp) = BandDynamics { on: true, ..*d }.to_dsp() else {
        return d.threshold_db;
    };
    let mut fresh = AutoThreshold::new();
    fresh.step(LEVEL_FLOOR_DB, dsp.range_db, 0.0);
    effective_threshold_db(&dsp, &fresh)
}

/// The threshold in use (dBFS): the reported one, else [`resting_threshold`].
#[must_use]
pub fn threshold_in_use(d: &BandDynamics, live: Option<DynamicsLive>) -> f64 {
    live.map_or_else(|| resting_threshold(d), |l| l.threshold_dbfs)
}

/// The level's text: [`LEVEL_NONE`] with none or below the level bar's floor (−80 dBFS, where
/// the bar ends), else the threshold's format (`-22.0 dBFS`).
#[must_use]
pub fn level_text(level: Option<f64>) -> String {
    let (floor, _) = Well::Threshold.bounds();
    match level.filter(|l| l.is_finite() && *l >= floor) {
        Some(l) => format_threshold(l),
        None => LEVEL_NONE.to_owned(),
    }
}

/// The live line's three values for settings `d` and the `numbers`: the level, the threshold
/// in use, the move in the range's format (`0.00 dB` with nothing reported).
#[must_use]
pub fn values(d: &BandDynamics, numbers: Option<DynamicsLive>) -> [String; 3] {
    [
        level_text(numbers.map(|n| n.level_dbfs)),
        format_threshold(threshold_in_use(d, numbers)),
        format_range(numbers.map_or(0.0, |n| n.move_db)),
    ]
}

/// The move bar's filled part, 0 … 1: |move| / |range|, full when the range is used up, empty
/// at range 0 or with nothing reported.
#[must_use]
pub fn move_fraction(d: &BandDynamics, bars: Option<DynamicsLive>) -> f32 {
    let Some(live) = bars else { return 0.0 };
    if d.range_db == 0.0 || !live.move_db.is_finite() {
        return 0.0;
    }
    ((live.move_db / d.range_db).abs().min(1.0)) as f32
}

/// Where `dbfs` lies on the level bar, 0 … 1: −80 … 0 dBFS linear, clamped.
#[must_use]
pub fn level_fraction(dbfs: f64) -> f32 {
    let (lo, hi) = Well::Threshold.bounds();
    if dbfs.is_nan() {
        return 0.0;
    }
    ((dbfs.clamp(lo, hi) - lo) / (hi - lo)) as f32
}

/// A bar's track inside `well`, block-local `[x, y, w, h]`: x 8 … w − 8, its bottom
/// `--sz-dyn-bar-b` above the well's bottom.
#[must_use]
pub fn track(well: Well) -> [f32; 4] {
    let [x, y, w, h] = well.rect();
    let (bar_h, bar_b, _) = DYN_BAR;
    let pad = DYN_WELL_PAD;
    [x + pad, y + h - bar_b - bar_h, w - 2.0 * pad, bar_h]
}

/// The threshold's tick on the level bar at `dbfs`, block-local `[x, y, w, h]`: centred on
/// its place, its bottom `--sz-dyn-bar-b` − 2 above the well's bottom.
#[must_use]
pub fn tick(dbfs: f64) -> [f32; 4] {
    let [x, _, w, _] = track(Well::Threshold);
    let [_, well_y, _, well_h] = Well::Threshold.rect();
    let (tick_w, tick_h, _) = DYN_TICK;
    let centre = x + w * level_fraction(dbfs);
    let bottom = well_y + well_h - (DYN_BAR.1 - TICK_PAST_BAR);
    [centre - tick_w / 2.0, bottom - tick_h, tick_w, tick_h]
}

/// What the bars draw from besides geometry: the band's settings, dims, the roles' tones, the
/// latest values and the palette.
pub type BarsFace = (
    BandDynamics,
    Dims,
    (Color, Color),
    Option<DynamicsLive>,
    &'static Palette,
);

/// What the live line draws from: the band's settings, dims, the values at the last number
/// tick, whether the host gives no sidechain and the palette — not the latest values, so it is
/// laid out on the 100 ms clock only.
pub type LineFace = (
    BandDynamics,
    Dims,
    Option<DynamicsLive>,
    bool,
    &'static Palette,
);

/// What the bars' and the line's caches last drew, so each is redrawn only when its own face
/// changes.
#[derive(Debug, Default)]
pub struct Faces {
    bars: Cell<Option<BarsFace>>,
    line: Cell<Option<LineFace>>,
}

impl Faces {
    /// Records this frame's faces for `m` with `live` and the roles' `tones`; whether the bars'
    /// and the line's caches must be cleared.
    pub fn changed(&self, m: &Model, live: Live, tones: (Color, Color)) -> (bool, bool) {
        let palette = theme::palette();
        let bars = (m.dynamics, m.dims, tones, live.bars, palette);
        let line = (m.dynamics, m.dims, live.numbers, live.no_sidechain, palette);
        (
            self.bars.replace(Some(bars)) != Some(bars),
            self.line.replace(Some(line)) != Some(line),
        )
    }
}

/// The move bar, the level bar and the tick for the latest values `bars`.
pub fn draw_bars(
    frame: &mut Frame,
    o: Point,
    m: &Model,
    bars: Option<DynamicsLive>,
    roles: &DynRoles,
) {
    let d = m.dynamics;
    let still = inactive(m);
    let bars = bars.filter(|_| !still);
    let rounded = |frame: &mut Frame, [x, y, w, h]: [f32; 4], r: f32, c: Color| {
        if w > 0.0 {
            let at = Point::new(o.x + x, o.y + y);
            let shape = Path::rounded_rectangle(at, Size::new(w, h), r.min(w / 2.0).into());
            frame.fill(&shape, fade::ink(c));
        }
    };
    let r = DYN_BAR.2;
    // The move bar.
    let [x, y, w, h] = track(Well::Range);
    rounded(frame, [x, y, w, h], r, roles.bar_track);
    let fill = w * move_fraction(&d, bars);
    rounded(frame, [x, y, fill, h], r, roles.bar_move);
    // The level bar and the tick.
    let [x, y, w, h] = track(Well::Threshold);
    rounded(frame, [x, y, w, h], r, roles.bar_track);
    let threshold = threshold_in_use(&d, bars);
    let at = w * level_fraction(threshold);
    if let Some(level) = bars.map(|b| b.level_dbfs).filter(|l| *l > LEVEL_FLOOR_DB) {
        let lx = w * level_fraction(level);
        rounded(frame, [x, y, lx.min(at), h], r, roles.bar_level);
        if lx > at {
            rounded(frame, [x + at, y, lx - at, h], r, roles.bar_over);
        }
    }
    rounded(frame, tick(threshold), DYN_TICK.2, roles.tick);
}

/// The live line ([`line`]) for the values at the last number tick, `numbers`, and whether the
/// host gives no sidechain; none while inactive. The notice: its glyph (14 px, `--bc-text`), 6 px,
/// its words (`--fs-box`, `--bc-text`), 6 px, its tail (`--fs-label`, `--bc-text-2`).
pub fn draw_line(frame: &mut Frame, o: Point, m: &Model, live: Live) {
    let Some(line) = line(m, live.numbers, live.no_sidechain) else {
        return;
    };
    let palette = theme::palette();
    let (pair_gap, label_gap, notice_gap) = DYN_LIVE_GAPS;
    let (x0, top, bottom) = LIVE_LINE;
    let mid = o.y + (top + bottom) / 2.0;
    let mut x = o.x + x0;
    let label = (LABEL_PX, LABEL_FACE, palette.panel_text_secondary);
    let value = (VALUE_PX, VALUE_FACE, palette.panel_text);
    let (faces, gaps) = match line {
        Line::Values(_) => ([label, value], [pair_gap, label_gap]),
        Line::Notice => {
            let g = NOTICE_GLYPH_PX;
            let at = Point::new(x, mid - g / 2.0);
            let rule = StrokeRule::PerUnits(glyphs::GLYPH_STROKE, glyphs::GLYPH_UNITS);
            // Strokes only: no part knocks out, so the ground is never painted.
            let (ink, ground) = (fade::ink(palette.panel_text), fade::ink(palette.panel_bg));
            glyphs::draw(frame, NOTICE_GLYPH, at, Size::new(g, g), rule, ink, ground);
            x += g + notice_gap;
            ([value, label], [notice_gap, notice_gap])
        }
    };
    for (i, s) in line.texts().iter().enumerate() {
        let (px, face, colour) = faces[i % 2];
        if i > 0 {
            x += gaps[i % 2];
        }
        text(frame, s, Point::new(x, mid), (px, face), colour);
        x += advance(s, face, px);
    }
}

/// The live line's right end for `values`, block-local: its words and gaps from x 449.
#[must_use]
pub fn line_end(values: &[String; 3]) -> f32 {
    let (pair_gap, label_gap) = (DYN_LIVE_GAPS.0, DYN_LIVE_GAPS.1);
    let words: f32 = LABELS
        .iter()
        .zip(values)
        .map(|(l, v)| {
            advance(l, LABEL_FACE, LABEL_PX) + label_gap + advance(v, VALUE_FACE, VALUE_PX)
        })
        .sum();
    LIVE_LINE.0 + words + 2.0 * pair_gap
}

/// `s` at `px` in `font`, left-aligned on `at.x`, its cap box centred on `at.y` (the section's
/// text rule).
fn text(frame: &mut Frame, s: &str, at: Point, (px, font): (f32, Font), c: Color) {
    frame.fill_text(Text {
        content: s.to_owned(),
        position: at,
        color: fade::ink(c),
        size: Pixels(px),
        line_height: LineHeight::Absolute(Pixels(px * CAP_HEIGHT_EM)),
        font,
        align_x: Alignment::Left,
        align_y: Vertical::Center,
        ..Text::default()
    });
}

/// t90 in the value tooltip: below 10 ms one decimal (`7.9 ms`), from 10 ms whole ms
/// (`622 ms`).
#[must_use]
pub fn t90_text(ms: f64) -> String {
    let tenths = (ms * 10.0).round() / 10.0;
    if tenths < 10.0 {
        format!("{tenths:.1} ms")
    } else {
        format!("{:.0} ms", ms.round())
    }
}

// The live line starts on the section's first column, under Range.
const _: () = assert!(LIVE_LINE.0 == Part::Range.rect()[0]);
