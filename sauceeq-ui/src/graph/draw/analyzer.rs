//! The analyzer layer: the pre- and post-EQ spectra, drawn under the band
//! layers (the spectrum lies behind the curves).
//!
//! - **Horizontal** ([`Columns::fill`]): bins are mapped onto the log frequency axis of
//!   [`Layout`], one level per **device** pixel column (`round(plot width × scale)` of them at
//!   the UI scale, each vertex on its device column's centre: a trace as fine as the screen;
//!   at scale 1 one per pixel column). In the highs, where several bins share a column,
//!   the column takes their maximum; in the lows, where a column has no bin, it interpolates
//!   linearly (in dB along x) between the two bins around it — a smooth curve, no bars, with the
//!   fine detail of the highs kept. Only between two live bins: next to a bin resting
//!   on its silence floor (`DB_FLOOR`, −150 dB, 46 dB under the −104 dB floor) the columns are not
//!   drawn, so a release tail or a level near the floor never slopes toward −150 dB where the
//!   canvas bottom lies under −104 dB (Range 120, [`Columns::fill`]).
//! - **Tilt** ([`Columns::tilt`]): each column's level is raised by
//!   `tilt · log2(f / 1 kHz)` at the column's own frequency, after the mapping (so the held
//!   segment left of the first bin is tilted too); 4.5 dB/oct on a fresh instance (manual:
//!   "tilts the measured spectrum around 1 kHz … default 4.5 dB/oct"). Whether the tilt comes before
//!   or after its own smoothing is **UNVERIFIED**; nothing here smooths.
//! - **Vertical:** the analyzer's own range on the gray scale: tilted dBFS go
//!   through `Layout::y_of_analyzer_db`, the mapping the gray labels use, so 0 dBFS is the gray
//!   "0" at the top of the scale and −range its lowest label. The map continues linearly below
//!   −range and the spectrum is drawn down to the **canvas bottom** (`Layout::analyzer_bottom_db`,
//!   −103.7 dB at 1187 × 712 and 90 dB), where the fills close: 25 px below the plot's
//!   bottom edge (`Layout::analyzer_canvas_bottom`) — the window's bottom edge on
//!   the reference, where the bottom strip, drawn over the display, hides it except at its left
//!   shoulder; under the window on the product. Only columns at or below the
//!   canvas bottom split the curve into runs. Measured at the 90 dB range; the same rule at 60
//!   and 120 dB is **UNVERIFIED** (scenes `analyzer-range-60/120`).
//! - **Look** (in the Two-tone style, the default): the pre
//!   line [`theme::ANALYZER_PRE_LINE_PX`] wide, the post line [`theme::ANALYZER_POST_LINE_PX`]
//!   over it, round joins, opaque, no fade; S1 as three flat opaque layers under the grid — the
//!   pre area (cut fill), the post area (post fill), the added region (added fill, post > pre) —
//!   so what the EQ took away reads amber and what it added a brighter blue ([`build`]). The
//!   areas close at the plot's bottom edge and every shape is built inside the plot rectangle by
//!   geometry ([`Part`] gives the two backdrop layers).
//! - **Styles** ([`AnalyzerStyle`]): Grey draws the post area, the pre line through it and the
//!   post line, flat, no pre area; Prism and Heat draw the same shapes, each in one linear gradient
//!   of seven stops ([`gradient`]); Two-tone the three regions above.

use iced::widget::canvas::{Fill, Frame, LineCap, LineJoin, Path, Stroke, Style};
use iced::{Color, Point, Rectangle};
use sauceeq_dsp::analyzer::DB_FLOOR;

use crate::graph::draw::scales;
use crate::graph::layout::{Layout, PIXEL_CENTRE};
use crate::theme::{self, Palette};

#[path = "analyzer/gradient.rs"]
pub(crate) mod gradient;
pub use gradient::Paints;

/// The spectrum's colour style: what the traces and their areas are drawn in. Every style
/// keeps the spectrum's form, extent and layer places; nothing sets it but a scene's settings
/// until the style's selector is built.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AnalyzerStyle {
    /// A grey post area and post line, a grey pre line, no pre area (the default).
    #[default]
    Grey,
    /// Pre amber, post blue, and each region its own flat fill.
    TwoTone,
    /// Coloured by frequency: seven stops along x on the frequency map.
    Prism,
    /// Coloured by level: seven stops along y on the analyzer's map at the chosen range.
    Heat,
}

impl AnalyzerStyle {
    /// Every style, in the selector's order.
    pub const ALL: [Self; 4] = [Self::Grey, Self::TwoTone, Self::Prism, Self::Heat];

    /// Whether the style draws the three regions (pre area, post area, added region); the others
    /// draw the post area alone, read by their lines.
    fn regions(self) -> bool {
        self == Self::TwoTone
    }
}

/// Tilt offset in dB at `hz`: `tilt · log2(hz / 1 kHz)` (0 at the 1 kHz pivot).
#[must_use]
pub fn tilt_offset_db(tilt_db_per_oct: f32, hz: f64) -> f32 {
    (f64::from(tilt_db_per_oct) * (hz / 1000.0).log2()) as f32
}

/// What the analyzer layer draws in one frame. Bins are dBFS, DC … Nyquist inclusive
/// (`sauceeq_dsp::analyzer::Resolution::bin_count` long) at `sample_rate`; a `None` spectrum is
/// switched off (both on by default). `frame` counts the ticks that changed the
/// spectra visibly, so the layer's cache is cleared exactly when it has something new to draw.
/// The range comes from the layout (`graph::Display::analyzer_range`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spectra<'a> {
    /// Pre-EQ bins, if shown.
    pub pre: Option<&'a [f32]>,
    /// Post-EQ bins, if shown.
    pub post: Option<&'a [f32]>,
    /// Sample rate the bins were computed at.
    pub sample_rate: f32,
    /// Spectrum tilt in dB per octave about 1 kHz (the snapshot's `analyzer.tilt_db_per_oct`).
    pub tilt_db_per_oct: f32,
    /// Tick counter of the last change.
    pub frame: u64,
}

/// One level per device pixel column of the plot (module docs). Reused across frames so the draw
/// path allocates nothing per frame beyond the paths themselves.
#[derive(Debug, Default)]
pub struct Columns {
    /// dB per device column, `round(plot().width × scale)` long after [`Columns::fill`].
    pub db: Vec<f32>,
    /// The pre spectrum's columns while [`Part::Areas`] builds the regions from both.
    pub(crate) pre: Vec<f32>,
}

impl Columns {
    /// Maps `bins` (DC … Nyquist at `sample_rate`) onto the device columns of `layout`'s plot at
    /// UI `scale` (bin → column `round(x_of_freq(f) × scale)`): the max
    /// of the bins whose centre rounds to the column; linear interpolation between neighbouring
    /// bins where a column has none, **only when both are live** (above [`DB_FLOOR`]): between a
    /// live bin and one resting on its floor the columns are not drawn (`DB_FLOOR`), so no column
    /// slopes from a live level toward −150 dB (`Columns::span`).
    /// Columns left of the first non-DC bin hold its level, and columns right of Nyquist stay at
    /// `floor`.
    pub fn fill(
        &mut self,
        layout: &Layout,
        (bins, sample_rate): (&[f32], f32),
        floor: f32,
        scale: f64,
    ) {
        let width = device_columns(layout, scale);
        self.db.clear();
        self.db.resize(width, floor);
        if bins.len() < 2 || width == 0 || sample_rate <= 0.0 {
            return;
        }
        let bin_hz = f64::from(sample_rate) / (2 * (bins.len() - 1)) as f64;
        // (column, x of its first bin, its level so far) of the previous bin's column.
        let mut prev: Option<(i64, f64, f32)> = None;
        // The bin column before `prev`'s: when `prev`'s first bin rested, the gap between them
        // was left undrawn, and a later live bin in `prev`'s column draws it after all.
        let mut before: Option<(i64, f64, f32)> = None;
        let last = width as i64 - 1;
        for (i, &db) in bins.iter().enumerate().skip(1) {
            let x = layout.x_of_freq(i as f64 * bin_hz) * scale;
            let col = x.round() as i64;
            match prev {
                None => {
                    // Hold the first bin's level down to the left edge.
                    for c in 0..=col.min(last) {
                        self.db[c as usize] = db;
                    }
                }
                Some((pc, px, pdb)) if pc == col => {
                    if (0..=last).contains(&col) {
                        let slot = &mut self.db[col as usize];
                        *slot = slot.max(db);
                    }
                    if pdb <= DB_FLOOR
                        && db > DB_FLOOR
                        && let Some(from) = before
                    {
                        self.span(from, (col, px, db), last);
                    }
                    // Keep the previous x for the interpolation into the next column.
                    prev = Some((col, px, pdb.max(db)));
                    continue;
                }
                Some(from) => {
                    self.span(from, (col, x, db), last);
                    before = Some(from);
                    if (0..=last).contains(&col) {
                        self.db[col as usize] = db;
                    }
                }
            }
            prev = Some((col, x, db));
            if col > last {
                break;
            }
        }
    }

    /// The columns strictly between two bin columns `(column, x, dB)`, `from` left of `to`: when
    /// both levels are live, linear in dB along x from `from` to `to`; otherwise not
    /// drawn ([`DB_FLOOR`]).
    ///
    /// Why "not drawn" and not "the live side's level up to the midpoint"
    /// 1): a drawn column's level then depends only on the two live bins around it, by the
    /// formula used before, so a spectrum whose bins are all live is drawn exactly as before,
    /// and when a neighbouring bin comes to rest or comes back no drawn column changes level —
    /// columns between the live bin and that neighbour only appear or vanish. The midpoint rule
    /// would turn the live half of the gap from a slope into a flat step at the live level each
    /// time the neighbour flips, a vertical jump of up to half the live level's height above the
    /// floor, and would draw a single live bin as a flat-topped bar.
    fn span(&mut self, (pc, px, pdb): (i64, f64, f32), (col, x, db): (i64, f64, f32), last: i64) {
        let live = pdb > DB_FLOOR && db > DB_FLOOR;
        for c in (pc + 1).max(0)..col.min(last + 1) {
            self.db[c as usize] = if live {
                let t = ((c as f64 - px) / (x - px)).clamp(0.0, 1.0) as f32;
                pdb + (db - pdb) * t
            } else {
                DB_FLOOR
            };
        }
    }

    /// Adds the tilt to every column (module docs) at the column's own frequency.
    /// On the log axis `tilt · log2(f(x) / 1 kHz)` is linear in x, so the offset is the one at
    /// column 0 plus `tilt · log2(10) / (px per decade × scale)` per device column — no
    /// `powf`/`log2` per column ([`tilt_offset_db`] at `layout.freq_of_x(d / scale)` to within
    /// 1e-4 dB). Columns at or below the
    /// estimator floor (`DB_FLOOR`: no energy, e.g. right of Nyquist or silence) become −∞, so
    /// they are never drawn whatever the tilt and the range (at 120 dB the canvas bottom,
    /// −138.3 dB, lies under `DB_FLOOR` + the tilt at Nyquist).
    pub fn tilt(&mut self, layout: &Layout, tilt_db_per_oct: f32, scale: f64) {
        let tilt = f64::from(tilt_db_per_oct);
        let at_0 = tilt * (layout.freq_of_x(0.0) / 1000.0).log2();
        let per_column = tilt * std::f64::consts::LOG2_10 / (layout.px_per_decade() * scale);
        for (c, db) in self.db.iter_mut().enumerate() {
            *db = if *db <= DB_FLOOR {
                f32::NEG_INFINITY
            } else {
                *db + (at_0 + per_column * c as f64) as f32
            };
        }
    }
}

/// The plot's device pixel columns at UI `scale`: `round(plot width × scale)` (at scale 1 the
/// plot's whole logical columns).
pub(crate) fn device_columns(layout: &Layout, scale: f64) -> usize {
    (f64::from(layout.plot().width.max(0.0)) * scale).round() as usize
}

/// Runs of consecutive columns of `db` strictly above `floor`, as `start..end` column ranges.
pub(crate) fn runs(db: &[f32], floor: f32) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
    let n = db.len();
    let mut i = 0;
    std::iter::from_fn(move || {
        while i < n && db[i] <= floor {
            i += 1;
        }
        if i >= n {
            return None;
        }
        let start = i;
        while i < n && db[i] > floor {
            i += 1;
        }
        Some(start..i)
    })
}

/// Which part of the spectra a backdrop layer draws (in the plot's layer order S1 is L2, under the
/// grid L3; the two lines S2, S3 are L4a, L4b over it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// S1, the regions' fills, under the grid layer.
    Areas,
    /// The pre and the post line, over the grid layer.
    Lines,
}

/// One shape of the spectrum, in the order it is drawn (Two-tone).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    /// S1a, the pre area: from the pre line down to the plot's bottom edge (cut fill).
    PreArea,
    /// S1b, the post area over it: from the post line down to the plot's bottom edge (post fill).
    PostArea,
    /// S1c, the added region over both: between the post line above and the pre line below,
    /// where post > pre (added fill).
    Added,
    /// S2, the pre line.
    PreLine,
    /// S3, the post line, over the pre line.
    PostLine,
}

impl Shape {
    /// Number of shapes.
    pub(crate) const COUNT: usize = 5;
    /// Every shape, in drawing order ([`Self::index`]'s order).
    pub(crate) const ALL: [Self; Self::COUNT] = [
        Self::PreArea,
        Self::PostArea,
        Self::Added,
        Self::PreLine,
        Self::PostLine,
    ];

    /// The shape's place in [`Self::ALL`].
    pub(crate) fn index(self) -> usize {
        self as usize
    }

    /// The shape's colour in `p` (Two-tone's tokens).
    pub(crate) fn colour(self, p: &Palette) -> Color {
        match self {
            Self::PreArea => p.analyzer_twotone_cut_fill,
            Self::PostArea => p.analyzer_twotone_post_fill,
            Self::Added => p.analyzer_twotone_add_fill,
            Self::PreLine => p.analyzer_twotone_pre_line,
            Self::PostLine => p.analyzer_twotone_post_line,
        }
    }

    /// A line's stroke width (`--sw-anlz-pre`, `--sw-anlz-post`); `None` for an area.
    pub(crate) fn width(self) -> Option<f32> {
        match self {
            Self::PreLine => Some(theme::ANALYZER_PRE_LINE_PX),
            Self::PostLine => Some(theme::ANALYZER_POST_LINE_PX),
            Self::PreArea | Self::PostArea | Self::Added => None,
        }
    }
}

/// The plot rectangle every shape is built inside (x 0 … W, y 25 … H) — by geometry,
/// not by a clip: tiny-skia's `Frame::with_clip` does not clip.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bounds {
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
    /// The UI scale: device pixels per logical one.
    scale: f64,
}

impl Bounds {
    fn of(layout: &Layout, scale: f64) -> Self {
        Self {
            left: layout.plot_left() as f32,
            right: layout.plot_right() as f32,
            top: layout.plot_top() as f32,
            bottom: layout.plot_bottom() as f32,
            scale,
        }
    }

    /// x of device column `c`'s vertex among `n`: its device pixel's centre in logical units,
    /// `left + (c + ½) / scale`, except that the plot's first and last columns sit on the
    /// plot's edges (the first vertex on x 0; a trace reaching the last column runs to x W).
    fn x(&self, c: usize, n: usize) -> f32 {
        if c == 0 {
            self.left
        } else if c + 1 == n {
            self.right
        } else {
            (f64::from(self.left) + (c as f64 + PIXEL_CENTRE) / self.scale) as f32
        }
    }
}

/// y of `db` on the gray scale, at its pixel row's centre.
fn y_of(layout: &Layout, db: f32) -> f32 {
    (layout.y_of_analyzer_db(f64::from(db)) + PIXEL_CENTRE) as f32
}

/// Clips the closed polygon `points` to the band `top ≤ y ≤ bottom` (Sutherland–Hodgman on the
/// two horizontal edges) into `out`, through the scratch `tmp`.
fn clip_polygon(
    points: &[Point],
    (top, bottom): (f32, f32),
    tmp: &mut Vec<Point>,
    out: &mut Vec<Point>,
) {
    fn edge(input: &[Point], out: &mut Vec<Point>, limit: f32, inside: impl Fn(f32) -> bool) {
        out.clear();
        let Some(&last) = input.last() else { return };
        let mut prev = last;
        for &p in input {
            let (pi, qi) = (inside(p.y), inside(prev.y));
            if pi != qi {
                let t = (limit - prev.y) / (p.y - prev.y);
                out.push(Point::new(prev.x + t * (p.x - prev.x), limit));
            }
            if pi {
                out.push(p);
            }
            prev = p;
        }
    }
    edge(points, tmp, top, |y| y >= top);
    edge(tmp, out, bottom, |y| y <= bottom);
}

/// Splits the polyline `points` into the pieces inside the band `lo ≤ y ≤ hi` (each segment
/// cut where it crosses `lo` or `hi`), handing each piece of two or more points to `piece`.
fn clip_polyline(
    points: &[Point],
    (lo, hi): (f32, f32),
    buf: &mut Vec<Point>,
    piece: &mut dyn FnMut(&[Point]),
) {
    buf.clear();
    for pair in points.windows(2) {
        let (q, p) = (pair[0], pair[1]);
        let dy = p.y - q.y;
        let (mut t0, mut t1) = (0.0f32, 1.0f32);
        if dy == 0.0 {
            if q.y < lo || q.y > hi {
                t1 = -1.0;
            }
        } else {
            let (a, b) = ((lo - q.y) / dy, (hi - q.y) / dy);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
        if t0 > t1 {
            if buf.len() >= 2 {
                piece(buf);
            }
            buf.clear();
            continue;
        }
        let at = |t: f32| Point::new(q.x + t * (p.x - q.x), q.y + t * dy);
        if t0 > 0.0 || buf.is_empty() {
            if buf.len() >= 2 {
                piece(buf);
            }
            buf.clear();
            buf.push(at(t0));
        }
        buf.push(if t1 < 1.0 { at(t1) } else { p });
        if t1 < 1.0 {
            piece(buf);
            buf.clear();
        }
    }
    if buf.len() >= 2 {
        piece(buf);
    }
}

/// The knock-out boxes of the shown frequency labels, low to high (the one definition,
/// [`scales::knockout_box`], read here), into `out`. A label the function leaves out
/// has no box. They follow the view and the size alone, so the traces' cache clears where they
/// change (a new view: [`BackdropLayers`]' `sync`; a new size: the cache itself; rule C).
///
/// [`BackdropLayers`]: crate::graph::BackdropLayers
fn knockout_boxes(layout: &Layout, out: &mut Vec<Rectangle>) {
    out.clear();
    out.extend(
        layout
            .freq_labels()
            .map(|l| scales::knockout_box(layout, &l)),
    );
}

/// The part `t0 … t1` of the segment `q` → `p` inside `r` (its edges count as outside), if any.
fn span_inside(q: Point, p: Point, r: &Rectangle) -> Option<(f32, f32)> {
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (s, d, lo, hi) in [
        (q.x, p.x - q.x, r.x, r.x + r.width),
        (q.y, p.y - q.y, r.y, r.y + r.height),
    ] {
        if d == 0.0 {
            if s <= lo || s >= hi {
                return None;
            }
        } else {
            let (a, b) = ((lo - s) / d, (hi - s) / d);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
    }
    (t0 < t1).then_some((t0, t1))
}

/// Splits the polyline `points` (x rising) where it runs through any of `boxes` (left to right,
/// apart in x: the labels' plates never overlap): each segment is cut at a box's edges and the
/// part inside dropped (the line stops at the box's edge and resumes beyond). Each
/// piece of two or more points goes to `piece`, through the scratch `buf`.
fn knock_out(
    points: &[Point],
    boxes: &[Rectangle],
    buf: &mut Vec<Point>,
    piece: &mut dyn FnMut(&[Point]),
) {
    buf.clear();
    let mut flush = |buf: &mut Vec<Point>| {
        if buf.len() >= 2 {
            piece(buf);
        }
        buf.clear();
    };
    for pair in points.windows(2) {
        let (q, p) = (pair[0], pair[1]);
        let at = |t: f32| Point::new(q.x + t * (p.x - q.x), q.y + t * (p.y - q.y));
        // The segment's parts outside every box, in order: [from, to] before each box's span.
        let mut from = 0.0f32;
        let spans = boxes.iter().filter_map(|r| span_inside(q, p, r));
        for (to, next) in spans.chain(std::iter::once((1.0, 1.0))) {
            if to > from {
                if from > 0.0 {
                    flush(buf);
                }
                if buf.is_empty() {
                    buf.push(at(from));
                }
                buf.push(if to < 1.0 { at(to) } else { p });
            }
            from = from.max(next);
        }
        if from > 0.0 && buf.last() != Some(&p) {
            flush(buf);
        }
    }
    flush(buf);
}

/// [`build_in`] in Two-tone, the default style, at scale 1 (the tests' shapes).
#[cfg(test)]
pub(crate) fn build(
    layout: &Layout,
    spectra: &Spectra<'_>,
    columns: &mut Columns,
    part: Part,
    emit: &mut dyn FnMut(Shape, &[Point]),
) {
    let style = AnalyzerStyle::TwoTone;
    build_in((style, 1.0), layout, spectra, columns, part, emit);
}

/// Builds every shape of `part` in `style` at UI `scale` and hands each to `emit`
/// in drawing order: a closed polygon for an area, an open polyline for a line, each inside the
/// plot rectangle, with one vertex per device column (lines and the areas' top edges alike).
/// `columns` is the layer's scratch; the bins go through [`Columns::fill`] and
/// [`Columns::tilt`] (the function's levels), and a column is drawn when it lies above the
/// analyzer's canvas bottom ([`Layout::analyzer_bottom_db`]; the runs).
///
/// - [`Part::Areas`] — S1 as three opaque layers: [`Shape::PreArea`] over each pre run,
///   [`Shape::PostArea`] over each post run, then [`Shape::Added`] over each run of columns
///   where post > pre ([`added`]). Form Pre draws the pre area, Post the post area, Pre+Post
///   all three. The styles but Two-tone draw [`Shape::PostArea`] alone (no pre area, no added
///   region).
/// - [`Part::Lines`] — [`Shape::PreLine`], then [`Shape::PostLine`] over it; each run's line is
///   cut to y top + w/2 … H − w/2 (w its stroke width), so the stroke stays inside the plot,
///   and broken at each shown frequency label's knock-out box ([`knock_out`]).
///   S1 is drawn inside the boxes as elsewhere.
pub(crate) fn build_in(
    (style, scale): (AnalyzerStyle, f32),
    layout: &Layout,
    spectra: &Spectra<'_>,
    columns: &mut Columns,
    part: Part,
    emit: &mut dyn FnMut(Shape, &[Point]),
) {
    let regions = style.regions();
    let bottom_db = layout.analyzer_bottom_db() as f32;
    let scale = f64::from(scale);
    let bounds = Bounds::of(layout, scale);
    let band = (bounds.top, bounds.bottom);
    let (mut poly, mut tmp, mut out) = (Vec::new(), Vec::new(), Vec::new());
    let prepare = |columns: &mut Columns, bins: &[f32]| {
        columns.fill(layout, (bins, spectra.sample_rate), DB_FLOOR, scale);
        columns.tilt(layout, spectra.tilt_db_per_oct, scale);
    };
    match part {
        Part::Areas => {
            columns.pre.clear();
            if let Some(pre) = spectra.pre.filter(|_| regions) {
                prepare(columns, pre);
                std::mem::swap(&mut columns.db, &mut columns.pre);
            }
            columns.db.clear();
            if let Some(post) = spectra.post {
                prepare(columns, post);
            }
            let mut area = |shape: Shape, db: &[f32]| {
                let n = db.len();
                for run in runs(db, bottom_db) {
                    let at = |c: usize| Point::new(bounds.x(c, n), y_of(layout, db[c]));
                    poly.clear();
                    poly.push(Point::new(bounds.x(run.start, n), bounds.bottom));
                    poly.extend(run.clone().map(at));
                    poly.push(Point::new(bounds.x(run.end - 1, n), bounds.bottom));
                    clip_polygon(&poly, band, &mut tmp, &mut out);
                    if out.len() >= 3 {
                        emit(shape, &out);
                    }
                }
            };
            area(Shape::PreArea, &columns.pre);
            area(Shape::PostArea, &columns.db);
            if regions && spectra.pre.is_some() && spectra.post.is_some() {
                added(
                    layout,
                    bounds,
                    (&columns.pre, &columns.db),
                    bottom_db,
                    &mut |pts| {
                        clip_polygon(pts, band, &mut tmp, &mut out);
                        if out.len() >= 3 {
                            emit(Shape::Added, &out);
                        }
                    },
                );
            }
        }
        Part::Lines => {
            let (mut boxes, mut cut) = (Vec::new(), Vec::new());
            knockout_boxes(layout, &mut boxes);
            for (shape, bins) in [
                (Shape::PreLine, spectra.pre),
                (Shape::PostLine, spectra.post),
            ] {
                let Some(bins) = bins else { continue };
                prepare(columns, bins);
                let (db, n) = (&columns.db, columns.db.len());
                let half = shape.width().unwrap_or(0.0) / 2.0;
                let inside = (bounds.top + half, bounds.bottom - half);
                for run in runs(db, bottom_db) {
                    poly.clear();
                    poly.extend(run.map(|c| Point::new(bounds.x(c, n), y_of(layout, db[c]))));
                    clip_polyline(&poly, inside, &mut out, &mut |pts| {
                        knock_out(pts, &boxes, &mut cut, &mut |pts| emit(shape, pts));
                    });
                }
            }
        }
    }
}

/// The added region's polygons (S1c), unclipped, one per run of columns where post >
/// pre — the post line above the pre line, pre read at the plot's bottom edge (y H) where it
/// has no run — built in one pass over the columns: along the post line, then back along the
/// pre line. A run's end next to a column where post has a run is cut where the two lines cross
/// (linear between the two columns); otherwise it closes by a vertical edge on its column.
fn added(
    layout: &Layout,
    bounds: Bounds,
    (pre, post): (&[f32], &[f32]),
    bottom_db: f32,
    emit: &mut dyn FnMut(&[Point]),
) {
    let n = post.len().min(pre.len());
    let x = |c: usize| bounds.x(c, n);
    let y_post = |c: usize| (post[c] > bottom_db).then(|| y_of(layout, post[c]));
    let y_pre = |c: usize| {
        if pre[c] > bottom_db {
            y_of(layout, pre[c])
        } else {
            bounds.bottom
        }
    };
    // How far the pre line lies below the post line at `c`; `None` where post has no run.
    let gap = |c: usize| y_post(c).map(|y| y_pre(c) - y);
    let is_added = |c: usize| gap(c).is_some_and(|g| g > 0.0);
    let crossing = |a: usize, b: usize| {
        let (ga, gb) = (gap(a)?, gap(b)?);
        let t = ga / (ga - gb);
        let (ya, yb) = (y_post(a)?, y_post(b)?);
        Some(Point::new(x(a) + t * (x(b) - x(a)), ya + t * (yb - ya)))
    };
    let mut poly = Vec::new();
    let mut c = 0;
    while c < n {
        if !is_added(c) {
            c += 1;
            continue;
        }
        let start = c;
        while c < n && is_added(c) {
            c += 1;
        }
        poly.clear();
        poly.extend(start.checked_sub(1).and_then(|a| crossing(a, start)));
        poly.extend((start..c).filter_map(|i| Some(Point::new(x(i), y_post(i)?))));
        poly.extend((c < n).then(|| crossing(c - 1, c)).flatten());
        poly.extend((start..c).rev().map(|i| Point::new(x(i), y_pre(i))));
        emit(&poly);
    }
}

/// Draws `part` of `spectra` into `frame` in `style` at UI `scale` ([`build_in`]: one vertex per
/// device column): each area filled in its
/// paint, each line stroked at its width with round joins, all opaque, no fade — flat colours in
/// Grey and Two-tone, one gradient per shape in Prism and Heat, kept in `paints` across updates
/// ([`Paints::sync`]). Each part is a layer whose cache is cleared only when the spectra or the
/// style change, so its paths are built once per spectrum update. `bypassed`: the plug-in is
/// bypassed while the spectrum is still drawn through the analyzer's stages (what is drawn and
/// when stays the function's) — the bypassed look: S1 as **one** area at `--op-dim`
/// ([`theme::DIM`], both modes) over the ground ([`one_area`], per gradient stop too), and each
/// line, S2 and S3, at its own α × `--op-dim` over what lies under it.
pub fn draw(
    frame: &mut Frame,
    layout: &Layout,
    spectra: &Spectra<'_>,
    (columns, paints): (&mut Columns, &mut Paints),
    (part, style, bypassed): (Part, AnalyzerStyle, bool),
    scale: f32,
) {
    paint(
        frame,
        theme::palette(),
        layout,
        (spectra, columns, paints),
        (part, style, bypassed),
        scale,
    );
}

/// [`draw`] in the colours of `p`, in Two-tone, the plug-in not bypassed (the tests' palettes).
#[cfg(all(test, feature = "render"))]
pub(crate) fn draw_with(
    frame: &mut Frame,
    p: &Palette,
    layout: &Layout,
    spectra: &Spectra<'_>,
    columns: &mut Columns,
    part: Part,
) {
    let mut paints = Paints::default();
    let style = AnalyzerStyle::TwoTone;
    paint(
        frame,
        p,
        layout,
        (spectra, columns, &mut paints),
        (part, style, false),
        1.0,
    );
}

/// The colour an S1 shape of colour `c` is filled in while the plug-in is bypassed (S1
/// as one area at `--op-dim` over what lies under it): `c`'s channels at [`theme::DIM`] mixed
/// with `ground` (`--c-plot`, the palette's `display_bg_mid`), `c`'s α kept.
///
/// Why this is the one-area form, exactly: S1 lies on the ground alone (L2 over L1),
/// and the ground is one colour in both modes (`spectrum_dim`'s precondition). Source-over is
/// affine in the colour under it, and the map `x ↦ DIM · x + (1 − DIM) · ground` leaves the
/// ground fixed, so S1's three overlapping shapes drawn in their mapped colours, in the same
/// order, give at every pixel — inside one shape, where they overlap, at their antialiased
/// edges — `DIM · (S1 over the ground) + (1 − DIM) · ground`: S1 composited as one area. Both
/// renderers blend sRGB-coded channels (`web-colors`), the space of this mix. A gradient's
/// stops go through it one by one: the renderers mix stops in the same space, and the map is
/// affine, so the mapped stops' ramp is the mapped ramp.
fn one_area(c: Color, ground: Color) -> Color {
    let mix = |v: f32, g: f32| theme::DIM * v + (1.0 - theme::DIM) * g;
    Color {
        r: mix(c.r, ground.r),
        g: mix(c.g, ground.g),
        b: mix(c.b, ground.b),
        a: c.a,
    }
}

/// [`draw`] in `p`: each shape in its paint of `style` ([`gradient::Set::of`]; while
/// `bypassed`, S1's in [`one_area`]'s colours and each line at its α × [`theme::DIM`] — not
/// bypassed, every colour as `p` gives it, bit for bit).
fn paint(
    frame: &mut Frame,
    p: &Palette,
    layout: &Layout,
    (spectra, columns, paints): (&Spectra<'_>, &mut Columns, &mut Paints),
    (part, style, bypassed): (Part, AnalyzerStyle, bool),
    scale: f32,
) {
    let set = paints.sync(style, p, layout);
    build_in(
        (style, scale),
        layout,
        spectra,
        columns,
        part,
        &mut |shape, points| {
            let width = shape.width();
            let path = Path::new(|b| {
                b.move_to(points[0]);
                for &p in &points[1..] {
                    b.line_to(p);
                }
                if width.is_none() {
                    b.close();
                }
            });
            let style = set.of(shape, bypassed);
            if width.is_none() {
                let fill = Fill {
                    style,
                    ..Fill::default()
                };
                frame.fill(&path, fill);
            } else {
                frame.stroke(&path, stroke_of(shape, style));
            }
        },
    );
}

/// A line's stroke in `style`: its width, butt caps, round joins.
pub(crate) fn stroke_of(shape: Shape, style: Style) -> Stroke<'static> {
    Stroke {
        style,
        width: shape.width().unwrap_or(0.0),
        line_cap: LineCap::Butt,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}

// Its own helper users need `render`; without it only test code outside this crate's public tree reads them.
#[cfg(test)]
#[path = "analyzer/tests.rs"]
#[cfg_attr(not(feature = "render"), allow(dead_code))]
pub(crate) mod twotone_tests;

#[cfg(test)]
#[path = "analyzer/product_tests.rs"]
mod product_tests;

#[cfg(all(test, feature = "render"))]
#[path = "analyzer/bypass_tests.rs"]
mod one_area_tests;

#[cfg(test)]
#[path = "analyzer/style_tests.rs"]
mod style_tests;
