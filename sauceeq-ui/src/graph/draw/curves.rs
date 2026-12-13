//! Composite and band curves. Every used band's response is sampled once per
//! device pixel column ([`columns`]; at UI scale 1 the logical columns) through `geometry::BandResponse`, the one the hit test uses: the band's analog
//! prototype at every frequency (near fs/2 it is not the digital
//! response the processor runs). The composite is their sum in band
//! order, as `geometry::composite_db_at`. Curves sit at their true dB, also past ±range;
//! only the plot clips them. An All Pass band's curve is its phase trace
//! ([`super::allpass`]); the composite keeps its (flat) magnitude.
//!
//! Curves and fills run at full strength
//! to the plot's right edge, x W — the right-edge fade is
//! gone. What stays of it is the meter tracks' mask ([`EdgeFade`]): the curves
//! are hidden on the two track columns over the tracks' rows until the meter's groove retires it.
//! iced 0.14's tiny-skia `Frame::with_clip` does not clip (its `paste` drops the
//! draft's bounds), so the mask is drawn, not clipped: a stroke over the tracks' rows takes a
//! horizontal α gradient that is 0 on their columns. A bypassed band's curve is dashed
//! ([`dashes`]).

use std::iter::once;

use iced::widget::canvas::gradient::Linear;
use iced::widget::canvas::path::Builder;
use iced::widget::canvas::{Frame, Gradient, LineCap, LineJoin, Stroke, Style};
use iced::{Color, Point};
use sauceeq_dsp::band::{BandParams, Shape};

use super::Bands;
use super::allpass::{self, Trace};
use super::analyzer::device_columns;
use super::solo::Dim;
use crate::graph::geometry::BandResponse;
use crate::graph::layout::{Layout, PIXEL_CENTRE};
use crate::theme;
use crate::theme::BAND_CURVE_SELECTED_ALPHA as BAND_SELECTED_ALPHA;

/// The summed curve's stroke, px (`--sw-sum`).
pub const COMPOSITE_PX: f32 = 3.0;
/// A band curve's stroke, px (`--sw-band`, C1) …
pub const BAND_PX: f32 = 1.5;
/// … and while its band is selected (`--sw-band-selected`, C1, C4.1): selection widens a curve,
/// it does not raise it.
pub const BAND_SELECTED_PX: f32 = 2.0;
/// Curve rows are clamped this far outside the plot, so a −∞ dB stopband stays a finite path.
const ROW_MARGIN: f64 = 64.0;

/// One used band's curve.
#[derive(Debug, Clone, PartialEq)]
pub struct BandCurve {
    /// 0-based band index (colour and number).
    pub index: usize,
    /// The band's parameters.
    pub params: BandParams,
    /// Whether the band is selected.
    pub selected: bool,
    /// dB at every sample of [`Curves::xs`] (the magnitude, summed into the composite).
    pub db: Vec<f64>,
    /// An All Pass band's phase trace, drawn instead of its flat magnitude.
    pub trace: Option<Trace>,
}

impl BandCurve {
    /// The curve as drawn and filled, in canvas points ([`canvas`]): the magnitude at `xs`, or
    /// an All Pass band's trace.
    #[must_use]
    pub fn line(&self, layout: &Layout, xs: &[f64]) -> Vec<(f64, f64)> {
        match &self.trace {
            Some(t) => canvas(layout, t.points.iter().copied()),
            None => canvas(layout, xs.iter().copied().zip(self.db.iter().copied())),
        }
    }
}

/// The meter tracks' mask of one layout (the name is the right-edge fade's, whose ramp
/// is gone): curves are hidden on the two meter-track columns over the rows
/// the tracks span (50–683 at 712 px on the reference) and drawn at full strength everywhere
/// else — the gaps between and beside the tracks and the rows above and below them included
/// (on the empty display at range 12, row 276 is track interior at x 1164/1168/1176/1180). Fills are
/// not masked: they end at x W.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeFade {
    /// Meter-track columns `[first, end)`, left then right.
    tracks: [(f64, f64); 2],
    /// Canvas rows `[top, bottom)` the tracks span.
    pub(crate) rows: (f64, f64),
}

/// A stroke piece of [`EdgeFade::pieces`]: the canvas x range `[lo, hi]` of the line it draws
/// and its α stops `(canvas x, factor)` at pixel centres, ascending (none: solid).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Piece {
    pub(crate) lo: f64,
    pub(crate) hi: f64,
    pub(crate) stops: [(f64, f64); 4],
    pub(crate) n: usize,
}

impl Piece {
    fn new(lo: f64, hi: f64) -> Self {
        Piece {
            lo,
            hi,
            stops: [(0.0, 0.0); 4],
            n: 0,
        }
    }

    fn push(&mut self, x: f64, k: f64) {
        if self.n == 0 || x > self.stops[self.n - 1].0 {
            self.stops[self.n] = (x, k);
            self.n += 1;
        }
    }

    /// The piece's stroke style in `colour`: a horizontal gradient through its stops (padded by
    /// the end stops' colours beyond them), the solid colour when it has none.
    fn style(&self, colour: Color) -> Style {
        let stops = &self.stops[..self.n];
        match (stops.first(), stops.last()) {
            (Some(&(x0, _)), Some(&(x1, _))) if x1 > x0 => {
                let span = x1 - x0;
                let ramp = Linear::new(Point::new(x0 as f32, 0.0), Point::new(x1 as f32, 0.0));
                let ramp = stops.iter().fold(ramp, |g, &(x, k)| {
                    g.add_stop(((x - x0) / span) as f32, faded(colour, k))
                });
                Style::Gradient(Gradient::Linear(ramp))
            }
            _ => Style::Solid(colour),
        }
    }
}

impl EdgeFade {
    /// The mask of `layout`.
    #[must_use]
    pub fn new(layout: &Layout) -> Self {
        let meter = layout.meter_tracks();
        let tracks = meter.map(|r| (f64::from(r.x), f64::from(r.x + r.width)));
        let rows = (
            f64::from(meter[0].y),
            f64::from(meter[0].y + meter[0].height),
        );
        EdgeFade { tracks, rows }
    }

    /// α factor of pixel column `x` over the tracks' rows: 0 on a track column, else 1.
    #[must_use]
    pub fn at(&self, x: f64) -> f64 {
        if self.tracks.iter().any(|&(a, b)| (a..b).contains(&x)) {
            0.0
        } else {
            1.0
        }
    }

    /// The stroke pieces: `open` (rows outside the tracks') one solid piece over the whole line;
    /// over the tracks' rows one piece per run of visible columns, cut in the middle of the
    /// hidden runs (no pixel sees the cut), each at 1 on its own columns and 0 on the track
    /// columns beside them (stops at the pixel centres on either side of each track edge); a run
    /// without a visible column (tracks touching) has none.
    pub(crate) fn pieces(&self, open: bool) -> [Option<Piece>; 3] {
        let all = Piece::new(f64::NEG_INFINITY, f64::INFINITY);
        if open {
            return [Some(all), None, None];
        }
        // In whole columns, as [`EdgeFade::at`]: a track hides the columns from its first
        // whole column on (it may start mid-pixel at a fractional width).
        let [t0, t1] = self.tracks.map(|(a, b)| (a.ceil(), b.ceil()));
        let middle = |(a, b): (f64, f64)| (a + b) / 2.0;
        let runs = [
            (f64::NEG_INFINITY, Some(t0.0), middle(t0)),
            (t0.1, Some(t1.0), middle(t1)),
            (t1.1, None, f64::INFINITY),
        ];
        let mut out = [None; 3];
        let mut lo = f64::NEG_INFINITY;
        for (slot, (start, end, hi)) in out.iter_mut().zip(runs) {
            let mut piece = Piece::new(lo, hi);
            if start.is_finite() {
                piece.push(start - 0.5, 0.0);
                piece.push(start + 0.5, 1.0);
            }
            if let Some(end) = end {
                piece.push(end - 0.5, 1.0);
                piece.push(end + 0.5, 0.0);
            }
            if end.is_none_or(|end| end > start) {
                *slot = Some(piece);
            }
            lo = hi;
        }
        out
    }
}

/// Calls `f` with each dash of `line` (canvas points): [`theme::DASH_BYPASSED_PX`]'s `on` px of
/// path, then `off` px skipped, counted along the path from its first point (from x 0,
/// the line's left end). Each dash is passed as its points — its interpolated ends and every
/// vertex between; a dash cut short by the line's end is passed too.
pub fn dashes(line: &[(f64, f64)], [on, off]: [f64; 2], mut f: impl FnMut(&[(f64, f64)])) {
    let Some(&first) = line.first() else { return };
    let period = on + off;
    let mut dash = vec![first];
    // Position in the pattern: [0, on) drawn, [on, period) skipped.
    let mut s = 0.0;
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = (b.0 - a.0).hypot(b.1 - a.1);
        let at = |t: f64| (a.0 + (b.0 - a.0) * t / len, a.1 + (b.1 - a.1) * t / len);
        let mut t = 0.0;
        while len - t > 0.0 {
            let drawn = s < on;
            let to = if drawn { on } else { period };
            if to - s > len - t {
                // The segment ends inside this part of the pattern.
                s += len - t;
                if drawn {
                    dash.push(b);
                }
                break;
            }
            t += to - s;
            let p = at(t);
            if drawn {
                dash.push(p);
                f(&dash);
                dash.clear();
                s = on;
            } else {
                dash.push(p);
                s = 0.0;
            }
        }
    }
    if dash.len() > 1 {
        f(&dash);
    }
}

/// Calls `f` with each maximal run of `line` (canvas points, x ascending) inside the rows
/// `[top, bottom)` or outside them, cut at the interpolated crossings, and whether it is
/// inside. A line wholly inside (every curve within ±range) is passed as it is.
pub(crate) fn row_runs(
    line: &[(f64, f64)],
    (top, bottom): (f64, f64),
    mut f: impl FnMut(&[(f64, f64)], bool),
) {
    let inside = |y: f64| (top..bottom).contains(&y);
    let Some(&first) = line.first() else { return };
    if line.iter().all(|p| inside(p.1)) {
        f(line, true);
        return;
    }
    let mut run = vec![first];
    let mut state = inside(first.1);
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        let lerp = |t: f64| (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1));
        // The segment's crossings of both edges in (0, 1), ascending, then 1 (NaN: flat).
        let mut ts = [top, bottom].map(|e| (e - a.1) / (b.1 - a.1));
        if ts[0] > ts[1] {
            ts.swap(0, 1);
        }
        let mut cuts = [1.0; 3];
        let mut n = 0;
        for t in ts.into_iter().filter(|t| *t > 0.0 && *t < 1.0) {
            cuts[n] = t;
            n += 1;
        }
        for i in 0..n {
            let now = inside(lerp((cuts[i] + cuts[i + 1]) / 2.0).1);
            if now != state {
                let p = lerp(cuts[i]);
                run.push(p);
                f(&run, state);
                run.clear();
                run.push(p);
                state = now;
            }
        }
        run.push(b);
    }
    f(&run, state);
}

/// Every used band's dB at the sample columns, and the composite.
#[derive(Debug, Clone, PartialEq)]
pub struct Curves {
    /// Sample columns (pixel indices, [`columns`]): every device column's centre plus both
    /// edges of the plot.
    pub xs: Vec<f64>,
    /// Used bands, ascending.
    pub bands: Vec<BandCurve>,
    /// Composite dB at every sample.
    pub composite: Vec<f64>,
}

impl Curves {
    /// Samples `bands` across `layout`'s width, each band under the bands' Depth
    /// with its reported move ([`Bands::moving`]: as heard now; [`BandCurve::params`] holds the
    /// band so drawn), the composite their sum. Sampled on the device columns of UI `scale`
    /// ([`columns`]).
    #[must_use]
    pub fn new(layout: &Layout, bands: &Bands, scale: f64) -> Self {
        let xs = columns(layout, scale);
        let freqs: Vec<f64> = xs.iter().map(|&x| layout.freq_of_x(x)).collect();
        let mut composite = vec![0.0; xs.len()];
        let bands = bands
            .used()
            .map(|(index, params, selected)| {
                let params = &bands.moving(index, params);
                let response = BandResponse::new(params);
                let db: Vec<f64> = freqs.iter().map(|&f| response.db(f)).collect();
                composite.iter_mut().zip(&db).for_each(|(c, d)| *c += d);
                let trace = (params.shape == Shape::AllPass)
                    .then(|| allpass::trace(params, layout, &xs))
                    .flatten();
                let params = *params;
                BandCurve {
                    index,
                    params,
                    selected,
                    db,
                    trace,
                }
            })
            .collect();
        Curves {
            xs,
            bands,
            composite,
        }
    }
}

/// The sample columns at UI `scale`, in the pixel-index frame [`at`] reads: the plot's first
/// column's left edge, every device column's centre — `(d + 0.5) / scale − 0.5` for the
/// [`device_columns`] `d` — and the last column's right edge: one point per device
/// pixel column. At scale 1 the logical columns `0 … W − 1`; a scale that is not finite and
/// positive samples as 1.
#[must_use]
pub fn columns(layout: &Layout, scale: f64) -> Vec<f64> {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let width = f64::from(layout.plot().width);
    once(-PIXEL_CENTRE)
        .chain(
            (0..device_columns(layout, scale))
                .map(|d| (d as f64 + PIXEL_CENTRE) / scale - PIXEL_CENTRE),
        )
        .chain(once(width - PIXEL_CENTRE))
        .collect()
}

/// Canvas y of `db`, clamped [`ROW_MARGIN`] outside the plot.
#[must_use]
pub fn row(layout: &Layout, db: f64) -> f64 {
    let (top, bottom) = (layout.plot_top(), layout.plot_bottom());
    (layout.y_of_db(db) + PIXEL_CENTRE).clamp(top - ROW_MARGIN, bottom + ROW_MARGIN)
}

/// Canvas point of sample column `x` at canvas row `y`.
#[must_use]
pub fn at(x: f64, y: f64) -> Point {
    Point::new((x + PIXEL_CENTRE) as f32, y as f32)
}

/// Canvas points `(x, y)` of `(x, dB)` points: x at its pixel centre, y at [`row`].
#[must_use]
pub fn canvas(layout: &Layout, points: impl Iterator<Item = (f64, f64)>) -> Vec<(f64, f64)> {
    points
        .map(|(x, d)| (x + PIXEL_CENTRE, row(layout, d)))
        .collect()
}

/// The canvas y of `line` (canvas points, x ascending) at canvas `x`, interpolated; the end
/// point's beyond either end.
#[must_use]
pub fn y_at(line: &[(f64, f64)], x: f64) -> f64 {
    let i = line.partition_point(|p| p.0 <= x);
    match (i.checked_sub(1).map(|j| line[j]), line.get(i)) {
        (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0),
        (Some(a), None) => a.1,
        (None, Some(b)) => b.1,
        (None, None) => 0.0,
    }
}

/// `line`'s part over canvas `[a, b]`: every point strictly between, and at each end the
/// line's own points where `a` / `b` lies at or beyond that end, else the point interpolated
/// there. So a part that starts or ends on a vertical (an All Pass's jump; a dash on
/// it) keeps it, and a vertical line (no x extent) is passed whole when its x lies in `[a, b)`.
/// A cut at a vertical's own x is not met: the meter mask cuts at whole columns
/// ([`EdgeFade::pieces`]) and a jump stands at a column centre ([`stroked_line`]).
pub fn slice(line: &[(f64, f64)], a: f64, b: f64) -> impl Iterator<Item = (f64, f64)> + '_ {
    let (first, last) = match (line.first(), line.last()) {
        (Some(f), Some(l)) => (f.0, l.0),
        _ => (0.0, -1.0),
    };
    let (from_start, to_end) = (a <= first, b >= last);
    let shown = if first == last {
        (a..b).contains(&first)
    } else {
        a.max(first) < b.min(last)
    };
    let (i, j) = match (shown, from_start, to_end) {
        (false, ..) => (0, 0),
        (true, s, e) => (
            if s {
                0
            } else {
                line.partition_point(|p| p.0 <= a)
            },
            if e {
                line.len()
            } else {
                line.partition_point(|p| p.0 < b)
            },
        ),
    };
    let head = (shown && !from_start).then(|| (a, y_at(line, a)));
    let tail = (shown && !to_end).then(|| (b, y_at(line, b)));
    head.into_iter()
        .chain(line[i..j.max(i)].iter().copied())
        .chain(tail)
}

/// Canvas point of a canvas `(x, y)`.
fn point((x, y): (f64, f64)) -> Point {
    Point::new(x as f32, y as f32)
}

/// How a curve is stroked: its colour (α included), width and dash pattern (`None`: solid).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveLook {
    /// The stroke's colour, α included.
    pub colour: Color,
    /// The stroke's width, px.
    pub width: f32,
    /// `[on, off]` px along the path ([`dashes`]), or solid.
    pub dash: Option<[f32; 2]>,
}

impl CurveLook {
    /// The stroke: round joins; a dashed curve's dashes with round caps (drawn
    /// `on + width` long, `off − width` apart), a solid curve with butt caps — its only ends are
    /// the plot's edges and the meter tracks' cuts (hidden), where a round cap would be cut off.
    fn stroke(self, style: Style) -> Stroke<'static> {
        Stroke {
            style,
            width: self.width,
            line_cap: if self.dash.is_some() {
                LineCap::Round
            } else {
                LineCap::Butt
            },
            line_join: LineJoin::Round,
            ..Stroke::default()
        }
    }
}

/// Band `index`'s curve look: unselected [`BAND_PX`] at the palette's
/// `band_curve_alpha`, selected [`BAND_SELECTED_PX`] at [`BAND_SELECTED_ALPHA`]; bypassed
/// (`!params.enabled`) at [`theme::DIM`], dashed [`theme::DASH_BYPASSED_PX`], at its selection's
/// width; while another band is soloed (`dim`) at [`theme::DIM`] in place of its α,
/// width and dash as its own state.
#[must_use]
pub fn band_look(band: &BandCurve, dim: Dim) -> CurveLook {
    let p = theme::palette();
    let (a, width) = if band.selected {
        (BAND_SELECTED_ALPHA, BAND_SELECTED_PX)
    } else {
        (p.band_curve_alpha, BAND_PX)
    };
    let bypassed = !band.params.enabled;
    let a = if bypassed || dim.dims(band.index) {
        theme::DIM
    } else {
        a
    };
    CurveLook {
        colour: Color {
            a,
            ..p.band_colour(band.index)
        },
        width,
        dash: bypassed.then_some(theme::DASH_BYPASSED_PX),
    }
}

/// Strokes the polyline `line` (canvas points) in `look` under the meter tracks' `mask`.
///
/// At full strength (α 1): the line, or each of its dashes, cut into runs inside or outside the
/// tracks' rows ([`row_runs`]) and those into [`EdgeFade::pieces`]; the parts of one piece are
/// one path, stroked once with the piece's style. Two runs meet at a crossing, where both
/// strokes cover the pixels on the cut — invisible for an opaque colour, kept so every
/// full-strength render stays as it was.
///
/// Partly transparent, a pixel covered by two strokes would blend twice, so the line is not cut
/// at the rows ([`stroke_translucent`]).
pub fn stroke_masked(frame: &mut Frame, mask: &EdgeFade, line: &[(f64, f64)], look: CurveLook) {
    if look.colour.a < 1.0 {
        stroke_translucent(frame, mask, line, look);
        return;
    }
    // [outside the tracks' rows, inside them] × the pieces.
    let mut paths: [[Option<Builder>; 3]; 2] = Default::default();
    let mut add = |part: &[(f64, f64)]| {
        row_runs(part, mask.rows, |run, inside| {
            let pieces = mask.pieces(!inside);
            for (i, piece) in pieces.iter().enumerate() {
                let Some(piece) = piece else { continue };
                let mut pts = slice(run, piece.lo, piece.hi).map(point).peekable();
                let Some(first) = pts.next() else { continue };
                if pts.peek().is_none() {
                    continue;
                }
                let b = paths[usize::from(inside)][i].get_or_insert_with(Builder::new);
                b.move_to(first);
                pts.for_each(|p| b.line_to(p));
            }
        });
    };
    match look.dash {
        Some(d) => dashes(line, d.map(f64::from), add),
        None => add(line),
    }
    for (inside, row) in paths.into_iter().enumerate() {
        let pieces = mask.pieces(inside == 0);
        for (b, piece) in row.into_iter().zip(pieces) {
            if let (Some(b), Some(piece)) = (b, piece) {
                frame.stroke(&b.build(), look.stroke(piece.style(look.colour)));
            }
        }
    }
}

/// [`stroke_masked`] below α 1, every pixel blended once: the whole line (or each whole dash)
/// in the masked pieces (`pieces(false)`, 1 on the visible columns, 0 on the track columns) over
/// every row, and its runs outside the tracks' rows ([`row_runs`]) once more over each track,
/// in the complement — 1 on that track's columns, 0 beside them (the same stops). On a pixel
/// centre one of the two is 0, so where the line enters or leaves the rows no pixel sees two
/// strokes; the cut at a crossing lies only on the track columns, which the rows inside hide.
/// No clip: iced's tiny-skia `Frame::with_clip` does not clip.
///
/// Known differences from the cut path, accepted (#74): outside the rows the line is now painted
/// through the masked pieces' gradient, which tiny-skia rounds differently from a solid colour
/// (≤ 5 levels), and a whole path rasterises differently from its pieces (a dash end, ≤ 13
/// levels). At a fractional UI scale the two passes meet on a track's edge column outside the
/// rows at complementary ramp values, two partial blends — never brighter than one, at most α²/4
/// darker (≈ 9 levels at α 0.38).
pub(crate) fn stroke_translucent(
    frame: &mut Frame,
    mask: &EdgeFade,
    line: &[(f64, f64)],
    look: CurveLook,
) {
    let shown = mask.pieces(false);
    let tracks = mask.tracks.map(|(a, b)| {
        // 3 px beside the track: a cut there (≤ half a stroke across) stays where it is 0.
        let mut piece = Piece::new(a.ceil() - 3.0, b.ceil() + 3.0);
        for (x, k) in [(-0.5, 0.0), (0.5, 1.0)].map(|(d, k)| (a.ceil() + d, k)) {
            piece.push(x, k);
        }
        for (x, k) in [(-0.5, 1.0), (0.5, 0.0)].map(|(d, k)| (b.ceil() + d, k)) {
            piece.push(x, k);
        }
        piece
    });
    let put = |b: &mut Option<Builder>, run: &[(f64, f64)], piece: &Piece| {
        let mut pts = slice(run, piece.lo, piece.hi).map(point).peekable();
        if let Some(first) = pts.next().filter(|_| pts.peek().is_some()) {
            let b = b.get_or_insert_with(Builder::new);
            b.move_to(first);
            pts.for_each(|p| b.line_to(p));
        }
    };
    // [the masked pieces, the tracks (outside the rows)].
    let mut paths: [[Option<Builder>; 3]; 2] = Default::default();
    let mut add = |part: &[(f64, f64)]| {
        for (b, piece) in paths[0].iter_mut().zip(&shown) {
            piece.iter().for_each(|piece| put(b, part, piece));
        }
        row_runs(part, mask.rows, |run, inside| {
            for (b, piece) in paths[1].iter_mut().zip(&tracks).filter(|_| !inside) {
                put(b, run, piece);
            }
        });
    };
    match look.dash {
        Some(d) => dashes(line, d.map(f64::from), add),
        None => add(line),
    }
    let pieces = shown.into_iter().chain(tracks.map(Some));
    for (b, piece) in paths.into_iter().flatten().zip(pieces) {
        if let (Some(b), Some(piece)) = (b, piece) {
            frame.stroke(&b.build(), look.stroke(piece.style(look.colour)));
        }
    }
}

/// `colour` with α × `k` (`k` 1 keeps it bit for bit).
#[must_use]
pub fn faded(colour: Color, k: f64) -> Color {
    Color {
        a: (f64::from(colour.a) * k) as f32,
        ..colour
    }
}

/// The line [`draw_bands`] strokes for `band` (canvas points): [`BandCurve::line`], an All
/// Pass's jumps moved to their pixel column — the vertical of each jump (its −range and +range
/// points) at the centre of [`allpass::jump_line`]'s column, the snapped column its dot is drawn
/// in ("the vertical at f's column").
#[must_use]
pub fn stroked_line(layout: &Layout, curves: &Curves, band: &BandCurve) -> Vec<(f64, f64)> {
    let mut line = band.line(layout, &curves.xs);
    if let Some(trace) = &band.trace {
        for &j in &trace.jumps {
            let r = allpass::jump_line(layout, trace.points[j].0);
            let x = f64::from(r.x + r.width / 2.0);
            line[j - 1].0 = x;
            line[j].0 = x;
        }
    }
    line
}

/// Band curves, in band order (selection brightens a curve where it sits, it does
/// not raise it), each in its [`band_look`]. An All Pass's
/// trace and its jumps are one path ([`stroked_line`]), stroked as any band: a
/// bypassed one's dashes run on through the jump in one phase from x 0.
pub fn draw_bands(frame: &mut Frame, layout: &Layout, curves: &Curves, dim: Dim) {
    draw_bands_faded(frame, layout, curves, dim, 1.0);
}

/// [`draw_bands`] with each curve's α × `k`: the global bypass's factor (1, or [`theme::DIM`]
/// while the plug-in is bypassed — per item), on the curve's own
/// state's look ([`band_look`]).
pub fn draw_bands_faded(frame: &mut Frame, layout: &Layout, curves: &Curves, dim: Dim, k: f32) {
    let mask = EdgeFade::new(layout);
    for band in &curves.bands {
        let line = stroked_line(layout, curves, band);
        let look = band_look(band, dim);
        let look = CurveLook {
            colour: faded(look.colour, f64::from(k)),
            ..look
        };
        stroke_masked(frame, &mask, &line, look);
    }
}

/// The summed curve's look: [`COMPOSITE_PX`] solid in the palette's
/// `sum_curve`, × the overall curve's solo factor (`dim`: [`theme::DIM`] while a band
/// is soloed).
#[must_use]
pub fn composite_look(dim: Dim) -> CurveLook {
    CurveLook {
        colour: faded(theme::palette().sum_curve, f64::from(dim.overall())),
        width: COMPOSITE_PX,
        dash: None,
    }
}

/// The composite curve, above the band curves, in its [`composite_look`], its α × `k` (the global
/// bypass's factor, as [`draw_bands_faded`]'s): bypassed, it keeps its shape at that factor.
pub fn draw_composite(frame: &mut Frame, layout: &Layout, curves: &Curves, dim: Dim, k: f32) {
    let points = curves
        .xs
        .iter()
        .copied()
        .zip(curves.composite.iter().copied());
    stroke_composite(frame, layout, canvas(layout, points), dim, k);
}

/// The composite's flat form: on the 0 dB row at every sample of `curves` — what is heard while
/// the plug-in is bypassed, nothing applied — in [`draw_composite`]'s look and mask, its α × `k`.
pub fn draw_composite_flat(frame: &mut Frame, layout: &Layout, curves: &Curves, dim: Dim, k: f32) {
    let points = curves.xs.iter().map(|&x| (x, 0.0));
    stroke_composite(frame, layout, canvas(layout, points), dim, k);
}

/// The flat line while the plug-in is bypassed: [`draw_composite_flat`] at full
/// strength (k = 1, the composite's normal look with `bands`' solo factor), clipped to the plot —
/// drawn over L5 – L9 (after the stems, which hold the shaped summed curve's dimmed members
/// beneath it) and under the solo picture.
pub fn draw_bypass_flat(frame: &mut Frame, layout: &Layout, curves: &Curves, bands: &Bands) {
    let dim = Dim::of(super::solo::Solo::of(bands).as_ref());
    frame.with_clip(layout.plot(), |f| {
        draw_composite_flat(f, layout, curves, dim, 1.0);
    });
}

/// `line` (canvas points) in the composite's look ([`composite_look`] of `dim`), α × `k`, through
/// the edge mask.
fn stroke_composite(frame: &mut Frame, layout: &Layout, line: Vec<(f64, f64)>, dim: Dim, k: f32) {
    let look = composite_look(dim);
    let look = CurveLook {
        colour: faded(look.colour, f64::from(k)),
        ..look
    };
    stroke_masked(frame, &EdgeFade::new(layout), &line, look);
}

#[cfg(test)]
pub(crate) mod tests {
    use sauceeq_dsp::band::{Shape, Slope};

    use super::*;

    use crate::model::Selection;

    #[test]
    fn unsupported_and_disabled_bands_are_flat() {
        // Bell 9: below the Bell's 12 dB/oct, no design (every shape designs between the
        // 6 dB/oct steps).
        let mut notch = BandParams::default_for(Shape::Bell);
        notch.slope = Slope::DbPerOct(9.0);
        notch.gain_db = 6.0;
        let mut off = BandParams::default_for(Shape::Bell);
        off.gain_db = 6.0;
        off.enabled = false;
        for b in [notch, off] {
            let response = BandResponse::new(&b);
            for f in [1000.0, 30_000.0] {
                assert_eq!(response.db(f), 0.0, "{:?} at {f} Hz", b.shape);
            }
        }
    }

    /// A band curve of band `index`, `selected`, `enabled` (no samples: [`band_look`] reads the
    /// state only).
    pub(crate) fn curve(index: usize, selected: bool, enabled: bool) -> BandCurve {
        BandCurve {
            index,
            params: BandParams {
                enabled,
                ..BandParams::default_for(Shape::Bell)
            },
            selected,
            db: Vec::new(),
            trace: None,
        }
    }

    /// The solo picture of B1 soloed ([`Dim`]).
    fn b1_soloed() -> Dim {
        let mut snapshot = crate::backend::EqSnapshot::default();
        snapshot.bands[0].used = true;
        snapshot.bands[0].solo = true;
        snapshot.bands[0].params = BandParams::default_for(Shape::Bell);
        let bands = Bands::new(&snapshot, &Selection::default());
        Dim::of(super::super::solo::Solo::of(&bands).as_ref())
    }

    /// The curve table, per state, in both modes: unselected 1.5 px at 0.80 (light 0.80, not
    /// 0.75), solid; selected 2 px at 1, solid; bypassed 1.5 px at 0.38, dashed 5 4; bypassed and
    /// selected 2 px at 0.38, dashed 5 4; another band soloed: its own width and dash at 0.38 in
    /// place of its α (the bypassed one too); the soloed band itself as its own state. The
    /// stroke: round joins, round caps on dashes (drawn on + width, off − width: 6.5 / 2.5 and
    /// 7 / 2).
    #[test]
    fn band_curve_states() {
        let dash = Some([5.0, 4.0]);
        for (mode, idle) in [(theme::Mode::Dark, 0.80), (theme::Mode::Light, 0.80)] {
            theme::in_mode(mode, || {
                let solo = b1_soloed();
                // (band, selected, enabled, dim) → (α, width, dash)
                let cases = [
                    ((1, false, true, Dim::default()), (idle, 1.5, None)),
                    ((1, true, true, Dim::default()), (1.0, 2.0, None)),
                    ((1, false, false, Dim::default()), (0.38, 1.5, dash)),
                    ((1, true, false, Dim::default()), (0.38, 2.0, dash)),
                    ((1, false, true, solo), (0.38, 1.5, None)),
                    ((1, true, true, solo), (0.38, 2.0, None)),
                    ((1, true, false, solo), (0.38, 2.0, dash)),
                    ((0, false, true, solo), (idle, 1.5, None)),
                    ((0, true, true, solo), (1.0, 2.0, None)),
                ];
                for ((index, selected, enabled, dim), want) in cases {
                    let look = band_look(&curve(index, selected, enabled), dim);
                    let got = (look.colour.a, look.width, look.dash);
                    assert_eq!(got, want, "{mode:?} B{} {selected} {enabled}", index + 1);
                    let tone = theme::palette().band_colour(index);
                    assert_eq!([look.colour.r, look.colour.g, look.colour.b], {
                        [tone.r, tone.g, tone.b]
                    });
                    let stroke = look.stroke(Style::Solid(look.colour));
                    let round_cap = matches!(stroke.line_cap, LineCap::Round);
                    let butt_cap = matches!(stroke.line_cap, LineCap::Butt);
                    let cap = if want.2.is_some() {
                        round_cap
                    } else {
                        butt_cap
                    };
                    assert!(
                        cap && matches!(stroke.line_join, LineJoin::Round),
                        "{mode:?} B{} {selected} {enabled}: the stroke's caps and joins",
                        index + 1
                    );
                    assert_eq!(stroke.width, want.1);
                }
            });
        }
    }

    /// The dashes are counted along the path from its left end (x 0) — 5 px drawn, 4
    /// skipped — through the path's vertices: on a line of slope 3/4 (5 px of path per 4 px of
    /// x) the k-th dash runs x 9k · 4/5 … (9k + 5) · 4/5; a vertex inside a dash is kept.
    #[test]
    fn dashes_from_x_0() {
        let line = [(0.0, 100.0), (40.0, 130.0), (80.0, 160.0)];
        let mut got = Vec::new();
        dashes(&line, [5.0, 4.0], |d| got.push(d.to_vec()));
        // 100 px of path: dashes at 0, 9, …, 99 (the last cut to 1 px).
        assert_eq!(got.len(), 12);
        for (k, d) in got.iter().enumerate() {
            let s = 9.0 * k as f64;
            let e = (s + 5.0).min(100.0);
            let (first, last) = (d[0], d[d.len() - 1]);
            for (p, at) in [(first, s), (last, e)] {
                let want = (at * 0.8, 100.0 + at * 0.6);
                assert!(
                    (p.0 - want.0).abs() < 1e-9 && (p.1 - want.1).abs() < 1e-9,
                    "dash {k}: {p:?} vs {want:?}"
                );
            }
            // Dash 5 (45 … 50 px of path) contains the vertex at 50 px (x 40).
            let vertex = d.iter().any(|p| p.0 == 40.0);
            assert_eq!(vertex, k == 5, "dash {k}: {d:?}");
        }
    }
}

#[cfg(all(test, feature = "render"))]
mod ds_tests;

/// The summed curve flat at 0 dB under the global bypass.
#[cfg(all(test, feature = "render"))]
mod bypass_flat_tests;
