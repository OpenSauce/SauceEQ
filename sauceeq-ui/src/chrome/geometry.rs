//! Pure chrome geometry: window size in, shapes out. No drawing, no iced canvas
//! types. What is left: the pixel-snapping helpers every 1 px line uses, [`Outline`] and its
//! polygon helpers. The second layout's hump, logo tab and instance-tab axis, built on them,
//! live in `regions::second_layout`.
//!
//! Every shape is an [`Outline`] of the **centreline** of its 1 px edge line (border or
//! highlight), so an outline coordinate `y + 0.5` lights pixel row `y`. Numbers come from
//! [`super::constants`] (trial captures at 1187 × 712). Sizes are fixed UI units and
//! each shape is anchored to the window edge it belongs to.
//!
//! **Pixel snapping.** The functions snap their anchors to the logical pixel grid so 1 px
//! lines land on whole rows and columns: the window bottom is rounded, the panel centre goes
//! to the nearest pixel centre ([`snap_line`]), a rectangle edge to a whole pixel
//! ([`snap_edge`]). `graph/draw`'s `crisp()` maps a *boundary* coordinate to the centre of the
//! pixel right of it (`round + 0.5`); [`snap_line`] maps a coordinate to the *nearest* centre
//! and leaves centres where they are (the trial anchors 633.5 and 664.5 are centres). Snapping
//! is in logical px; at a non-integer scale factor the rasteriser's antialiasing applies.

use iced::{Point, Rectangle, Size, Vector};

/// Flattening tolerance (max distance between a cubic and its polyline), logical px.
pub const FLATTEN_TOLERANCE: f32 = 0.05;

/// The pixel centre nearest to `v` (idempotent on centres): where a 1 px line at `v` lights
/// exactly one row or column.
#[must_use]
pub fn snap_line(v: f32) -> f32 {
    (v - 0.5).round() + 0.5
}

/// The pixel boundary nearest to `v`.
#[must_use]
pub fn snap_edge(v: f32) -> f32 {
    v.round()
}

/// One segment of an [`Outline`], starting where the previous one ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seg {
    /// Straight line to the point.
    Line(Point),
    /// Cubic Bézier: first control, second control, end point.
    Cubic(Point, Point, Point),
}

impl Seg {
    /// End point of the segment.
    #[must_use]
    pub fn end(self) -> Point {
        match self {
            Self::Line(p) | Self::Cubic(_, _, p) => p,
        }
    }

    fn map(self, f: &impl Fn(Point) -> Point) -> Self {
        match self {
            Self::Line(p) => Self::Line(f(p)),
            Self::Cubic(a, b, p) => Self::Cubic(f(a), f(b), f(p)),
        }
    }
}

/// A path made of lines and cubics: an open edge or a closed region.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    /// First point.
    pub start: Point,
    /// Segments in order.
    pub segs: Vec<Seg>,
    /// Whether the last point joins back to `start`.
    pub closed: bool,
}

impl Outline {
    /// An empty open outline at `start`.
    #[must_use]
    pub fn new(start: Point) -> Self {
        Self {
            start,
            segs: Vec::new(),
            closed: false,
        }
    }

    /// Current end point.
    #[must_use]
    pub fn end(&self) -> Point {
        self.segs.last().map_or(self.start, |s| s.end())
    }

    /// Appends a line.
    pub fn line_to(&mut self, to: Point) {
        self.segs.push(Seg::Line(to));
    }

    /// Appends a cubic.
    pub fn cubic_to(&mut self, c1: Point, c2: Point, to: Point) {
        self.segs.push(Seg::Cubic(c1, c2, to));
    }

    /// Appends a quadratic, stored as its exact cubic elevation.
    pub fn quad_to(&mut self, c: Point, to: Point) {
        let p0 = self.end();
        let c1 = p0 + (c - p0) * (2.0 / 3.0);
        let c2 = to + (c - to) * (2.0 / 3.0);
        self.cubic_to(c1, c2, to);
    }

    /// Appends `other`, joined by a line from the current end to its start when they differ.
    pub fn append(&mut self, other: &Outline) {
        if self.end() != other.start {
            self.line_to(other.start);
        }
        self.segs.extend_from_slice(&other.segs);
    }

    /// Marks the outline closed.
    #[must_use]
    pub fn closed(mut self) -> Self {
        self.closed = true;
        self
    }

    /// The same path traversed backwards (open outlines only keep their shape exactly).
    #[must_use]
    pub fn reversed(&self) -> Self {
        let mut pts = vec![self.start];
        pts.extend(self.segs.iter().map(|s| s.end()));
        let mut out = Self::new(self.end());
        for (i, seg) in self.segs.iter().enumerate().rev() {
            let from = pts[i];
            match *seg {
                Seg::Line(_) => out.line_to(from),
                Seg::Cubic(c1, c2, _) => out.cubic_to(c2, c1, from),
            }
        }
        out.closed = self.closed;
        out
    }

    /// Every point mapped through `f`.
    #[must_use]
    pub fn map(&self, f: impl Fn(Point) -> Point) -> Self {
        Self {
            start: f(self.start),
            segs: self.segs.iter().map(|s| s.map(&f)).collect(),
            closed: self.closed,
        }
    }

    /// Mirror image about the vertical line `x = axis`.
    #[must_use]
    pub fn mirrored(&self, axis: f32) -> Self {
        self.map(|p| Point::new(2.0 * axis - p.x, p.y))
    }

    /// Translated by `v`.
    #[must_use]
    pub fn translated(&self, v: Vector) -> Self {
        self.map(|p| p + v)
    }

    /// Flattened polyline: line ends kept, each cubic split into the fewest equal-parameter
    /// steps that keep the polyline within `tolerance` px of it (Wang's bound). Includes
    /// `start`; a closed outline does not repeat it at the end.
    #[must_use]
    pub fn points(&self, tolerance: f32) -> Vec<Point> {
        let mut out = vec![self.start];
        let mut from = self.start;
        for seg in &self.segs {
            match *seg {
                Seg::Line(p) => out.push(p),
                Seg::Cubic(c1, c2, p) => {
                    let dd = |a: Point, b: Point, c: Point| {
                        (a.x - 2.0 * b.x + c.x).hypot(a.y - 2.0 * b.y + c.y)
                    };
                    let d = dd(from, c1, c2).max(dd(c1, c2, p));
                    let n = (0.75 * d / tolerance.max(1e-4)).sqrt().ceil().max(1.0) as usize;
                    for i in 1..=n {
                        out.push(cubic_point(from, c1, c2, p, i as f32 / n as f32));
                    }
                }
            }
            from = seg.end();
        }
        if self.closed && out.len() > 1 && out.last() == Some(&self.start) {
            out.pop();
        }
        out
    }

    /// Bounding box of the flattened outline (0.01 px tolerance).
    #[must_use]
    pub fn bounds(&self) -> Rectangle {
        bounds_of(&self.points(0.01))
    }

    /// For a closed outline: the region grown outward by `d` px (polyline offset of the
    /// [`FLATTEN_TOLERANCE`] flattening, mitre joins limited to `4·d`). Open outlines are
    /// returned flattened but unchanged.
    #[must_use]
    pub fn offset(&self, d: f32) -> Self {
        let pts = dedup(self.points(FLATTEN_TOLERANCE));
        if !self.closed || pts.len() < 3 {
            return polyline(&pts, self.closed);
        }
        let n = pts.len();
        let sign = if signed_area(&pts) >= 0.0 { 1.0 } else { -1.0 };
        let normal = |a: Point, b: Point| {
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let len = dx.hypot(dy).max(1e-6);
            Vector::new(sign * dy / len, -sign * dx / len)
        };
        let moved: Vec<Point> = (0..n)
            .map(|i| {
                let prev = pts[(i + n - 1) % n];
                let cur = pts[i];
                let next = pts[(i + 1) % n];
                let (n0, n1) = (normal(prev, cur), normal(cur, next));
                let m = Vector::new(n0.x + n1.x, n0.y + n1.y);
                let m_len = m.x.hypot(m.y);
                if m_len < 1e-6 {
                    return cur + n0 * d;
                }
                let m = Vector::new(m.x / m_len, m.y / m_len);
                let cos = (m.x * n0.x + m.y * n0.y).max(0.25);
                cur + m * (d / cos)
            })
            .collect();
        polyline(&moved, true)
    }
}

/// Point on a cubic Bézier at parameter `t`.
#[must_use]
pub fn cubic_point(p0: Point, c1: Point, c2: Point, p3: Point, t: f32) -> Point {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    Point::new(
        a * p0.x + b * c1.x + c * c2.x + d * p3.x,
        a * p0.y + b * c1.y + c * c2.y + d * p3.y,
    )
}

/// `y` of an x-monotone polyline at `x` (linear interpolation), `None` outside its span.
#[must_use]
pub fn y_at(points: &[Point], x: f32) -> Option<f32> {
    points.windows(2).find_map(|w| {
        let (a, b) = (w[0], w[1]);
        let (lo, hi) = if a.x <= b.x { (a, b) } else { (b, a) };
        if x < lo.x || x > hi.x {
            return None;
        }
        if (hi.x - lo.x).abs() < 1e-6 {
            return Some(lo.y.min(hi.y));
        }
        Some(lo.y + (hi.y - lo.y) * (x - lo.x) / (hi.x - lo.x))
    })
}

/// Horizontal extent of a closed polygon on the scanline `y` (outermost crossings), `None`
/// if the line misses it. Exact for shapes every scanline crosses once (all chrome shapes).
#[must_use]
pub fn span_at(polygon: &[Point], y: f32) -> Option<(f32, f32)> {
    let n = polygon.len();
    let mut span: Option<(f32, f32)> = None;
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        if (a.y <= y && b.y >= y) || (b.y <= y && a.y >= y) {
            let x = if (b.y - a.y).abs() < 1e-6 {
                a.x.min(b.x)
            } else {
                a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y)
            };
            let x_hi = if (b.y - a.y).abs() < 1e-6 {
                a.x.max(b.x)
            } else {
                x
            };
            span = Some(span.map_or((x, x_hi), |(lo, hi)| (lo.min(x), hi.max(x_hi))));
        }
    }
    span.filter(|(lo, hi)| hi > lo)
}

fn bounds_of(pts: &[Point]) -> Rectangle {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in pts {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    Rectangle::new(Point::new(x0, y0), Size::new(x1 - x0, y1 - y0))
}

fn dedup(pts: Vec<Point>) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(pts.len());
    for p in pts {
        if out.last().is_none_or(|q| q.distance(p) > 1e-3) {
            out.push(p);
        }
    }
    if out.len() > 1 && out[0].distance(out[out.len() - 1]) <= 1e-3 {
        out.pop();
    }
    out
}

fn polyline(pts: &[Point], closed: bool) -> Outline {
    let mut o = Outline::new(pts.first().copied().unwrap_or(Point::ORIGIN));
    for &p in pts.iter().skip(1) {
        o.line_to(p);
    }
    o.closed = closed;
    o
}

fn signed_area(pts: &[Point]) -> f32 {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum::<f32>()
        * 0.5
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn close(a: f32, b: f32, tol: f32) -> bool {
        (a - b).abs() <= tol
    }

    #[test]
    fn outline_reverse_mirror_and_offset() {
        let mut o = Outline::new(Point::new(0.0, 0.0));
        o.line_to(Point::new(10.0, 0.0));
        o.cubic_to(
            Point::new(12.0, 0.0),
            Point::new(12.0, 2.0),
            Point::new(12.0, 5.0),
        );
        let r = o.reversed();
        assert_eq!(r.start, o.end());
        assert_eq!(r.end(), o.start);
        assert_eq!(r.reversed(), o);
        let m = o.mirrored(20.0);
        assert_eq!(m.start, Point::new(40.0, 0.0));
        // Tolerance flattening stays within the tolerance of the cubic.
        let pts = o.points(0.05);
        for t in 0..=40 {
            let c = cubic_point(
                Point::new(10.0, 0.0),
                Point::new(12.0, 0.0),
                Point::new(12.0, 2.0),
                Point::new(12.0, 5.0),
                t as f32 / 40.0,
            );
            let d = pts
                .windows(2)
                .map(|w| {
                    let ab = w[1] - w[0];
                    let len2 = (ab.x * ab.x + ab.y * ab.y).max(1e-12);
                    let s =
                        (((c.x - w[0].x) * ab.x + (c.y - w[0].y) * ab.y) / len2).clamp(0.0, 1.0);
                    c.distance(w[0] + ab * s)
                })
                .fold(f32::MAX, f32::min);
            assert!(d <= 0.05 + 1e-4, "{d}");
        }
        // Offset of a square grows it uniformly in both orientations.
        let mut sq = Outline::new(Point::new(0.0, 0.0));
        sq.line_to(Point::new(10.0, 0.0));
        sq.line_to(Point::new(10.0, 10.0));
        sq.line_to(Point::new(0.0, 10.0));
        let sq = sq.closed();
        for shape in [sq.clone(), sq.reversed()] {
            let b = shape.offset(2.0).bounds();
            assert!(
                close(b.x, -2.0, 1e-3) && close(b.width, 14.0, 1e-3),
                "{b:?}"
            );
        }
        assert_eq!(
            (snap_line(633.5), snap_line(664.3), snap_line(600.0)),
            (633.5, 664.5, 600.5)
        );
    }
}
