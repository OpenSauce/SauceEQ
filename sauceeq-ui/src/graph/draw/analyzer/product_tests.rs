//! The spectrum's lines and the labels' knock-out boxes:
//! the spectrum's lines break at each shown frequency label's knock-out box, on the product
//! layout (the box is the product's: the labels' plates, b's [`knockout_box`]). Every expected
//! number is the clause's literal or b's box, read, never copied.

use super::*;
use crate::backend::{AnalyzerRange, DisplayRange};
use crate::graph::layout::FreqView;
use crate::regions::Regions;
use iced::Size;
use sauceeq_dsp::analyzer::Resolution;

const RATE: f32 = 48_000.0;

/// The layout on `regions` at `w × h`, 12 dB, analyzer Range 90 (the scenes' state).
fn layout_on(regions: &'static Regions, w: f32, h: f32) -> Layout {
    Layout::new(
        Size::new(w, h),
        regions,
        DisplayRange::Db12,
        FreqView::full(),
    )
    .with_analyzer_range(AnalyzerRange::Db90)
}

/// Medium bins at `db`, flat.
fn flat(db: f32) -> Vec<f32> {
    vec![db; Resolution::Medium.bin_count()]
}

/// Spectra of `pre` and `post` at `rate`, tilt 0 (each column the bins' own level).
fn spectra<'a>(pre: Option<&'a [f32]>, post: Option<&'a [f32]>, rate: f32) -> Spectra<'a> {
    Spectra {
        pre,
        post,
        sample_rate: rate,
        tilt_db_per_oct: 0.0,
        frame: 1,
    }
}

/// Every shape of both parts, in drawing order.
fn shapes(layout: &Layout, s: &Spectra<'_>) -> Vec<(Shape, Vec<Point>)> {
    let mut out = Vec::new();
    let mut columns = Columns::default();
    for part in [Part::Areas, Part::Lines] {
        build(layout, s, &mut columns, part, &mut |shape, pts| {
            out.push((shape, pts.to_vec()));
        });
    }
    out
}
use crate::graph::draw::scales::knockout_box;
use crate::graph::layout::Label;
use iced::Rectangle;

/// The level whose gray-scale line runs on `y` ([`y_of`] adds the half pixel).
fn level_at(layout: &Layout, y: f64) -> f32 {
    let (y0, y90) = (layout.y_of_analyzer_db(0.0), layout.y_of_analyzer_db(-90.0));
    (-90.0 * (y - PIXEL_CENTRE - y0) / (y90 - y0)) as f32
}

/// Whether `p` lies inside `r` by more than 1/1000 px.
fn within(p: Point, r: &Rectangle) -> bool {
    const E: f32 = 1e-3;
    p.x > r.x + E && p.x < r.x + r.width - E && p.y > r.y + E && p.y < r.y + r.height - E
}

/// Whether the segment `q` → `p` runs through `r` shrunk by 1/1000 px a side.
fn crosses(q: Point, p: Point, r: &Rectangle) -> bool {
    const E: f32 = 1e-3;
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (s, d, lo, hi) in [
        (q.x, p.x - q.x, r.x + E, r.x + r.width - E),
        (q.y, p.y - q.y, r.y + E, r.y + r.height - E),
    ] {
        if d == 0.0 {
            if s <= lo || s >= hi {
                return false;
            }
        } else {
            let (a, b) = ((lo - s) / d, (hi - s) / d);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
    }
    t0 < t1
}

/// The pieces of `shape` among `shapes`.
fn pieces(shapes: &[(Shape, Vec<Point>)], shape: Shape) -> Vec<&[Point]> {
    shapes
        .iter()
        .filter(|(k, _)| *k == shape)
        .map(|(_, pts)| pts.as_slice())
        .collect()
}

/// Whether any line piece of `shapes` has a vertex or a segment inside `r`.
fn any_line_in(shapes: &[(Shape, Vec<Point>)], r: &Rectangle) -> bool {
    [Shape::PreLine, Shape::PostLine]
        .into_iter()
        .flat_map(|k| pieces(shapes, k))
        .any(|pts| {
            pts.iter().any(|&p| within(p, r)) || pts.windows(2).any(|w| crosses(w[0], w[1], r))
        })
}

/// The four layouts the part names: 1187 × 712 and 920 × 384 (Range 90), each at the full
/// view and zoomed × 2 about 1 kHz (the strip drag of 100 px up).
fn layouts() -> Vec<(&'static str, Layout)> {
    theme::load_fonts();
    let mut out = Vec::new();
    for (name, w, h) in [("1187", 1187.0, 712.0), ("920", 920.0, 384.0)] {
        let full = layout_on(&Regions::PRODUCT, w, h);
        let view = full.zoom_by_drag(full.x_of_freq(1000.0), -100.0);
        assert!((view.zoom() - 2.0).abs() < 1e-9, "{name}: × 2");
        let zoomed = Layout::new(Size::new(w, h), &Regions::PRODUCT, DisplayRange::Db12, view)
            .with_analyzer_range(AnalyzerRange::Db90);
        out.push((name, full));
        out.push((name, zoomed));
    }
    out
}

/// The knock-out drawn (its 2 px at every size; the boxes follow the
/// labels): at 1187 × 712 and 920 × 384, full and zoomed × 2, flat pre and post lines on the
/// boxes' top, middle and bottom rows (H − 13.5, H − 8, H − 2.5) have no vertex and no
/// segment inside any shown label's box (b's [`knockout_box`]); each line stops at a box's
/// left edge and resumes at its right edge (`1k`'s at 1187: x 664.43 ∓ (13.191 / 2 + 2) =
/// 655.83 … 673.03); S1 is drawn inside the boxes as elsewhere; a hidden label's box (`20k`
/// at 920 × 384, which the function leaves out) is crossed. Every style built:
/// Two-tone only. (The reference layout draws the same: it keeps
/// no look of its own.)
#[test]
fn analyzer_knockout() {
    for (name, layout) in layouts() {
        let boxes: Vec<Rectangle> = layout
            .freq_labels()
            .map(|l| knockout_box(&layout, &l))
            .collect();
        assert!(boxes.len() >= 4, "{name}: {} boxes", boxes.len());
        let h = layout.plot_bottom();
        for above in [13.5, 8.0, 2.5] {
            let pre = flat(level_at(&layout, h - above));
            let post = flat(level_at(&layout, h - above + 0.25));
            let all = shapes(&layout, &spectra(Some(&pre), Some(&post), RATE));
            for b in &boxes {
                assert!(!any_line_in(&all, b), "{name} {above}: a line in {b:?}");
                for shape in [Shape::PreLine, Shape::PostLine] {
                    let ps = pieces(&all, shape);
                    let stops = ps
                        .iter()
                        .any(|l| l.last().is_some_and(|p| (p.x - b.x).abs() < 1e-3));
                    let resumes = ps.iter().any(|l| {
                        l.first()
                            .is_some_and(|p| (p.x - (b.x + b.width)).abs() < 1e-3)
                    });
                    assert!(
                        stops && resumes,
                        "{name} {above} {shape:?}: breaks at {b:?}"
                    );
                }
            }
            let area_in = pieces(&all, Shape::PostArea)
                .iter()
                .any(|pts| pts.iter().any(|&p| boxes.iter().any(|b| within(p, b))));
            assert!(area_in, "{name} {above}: S1 inside the boxes");
        }
    }
    // The clause's numbers: `1k` (its line at 664.43, the clause's 664.4) at 1187 × 712
    // breaks the middle line at 664.43 ∓ (13.191 / 2 + 2) = 655.83 … 673.03.
    let layout = layout_on(&Regions::PRODUCT, 1187.0, 712.0);
    let level = flat(level_at(&layout, 712.0 - 8.0));
    let all = shapes(&layout, &spectra(Some(&level), None, RATE));
    let line = pieces(&all, Shape::PreLine);
    assert!(
        line.iter()
            .any(|l| (l[l.len() - 1].x - 655.83).abs() < 0.01)
    );
    assert!(line.iter().any(|l| (l[0].x - 673.03).abs() < 0.01));
    // A hidden label knocks out nothing: `20k` at 920 × 384.
    let small = layout_on(&Regions::PRODUCT, 920.0, 384.0);
    assert!(small.freq_labels().all(|l| l.text != "20k"));
    let hidden = knockout_box(
        &small,
        &Label {
            text: "20k",
            x: small.x_of_freq(20_000.0),
            centre_y: 0.0,
        },
    );
    let level = flat(level_at(&small, 384.0 - 8.0));
    let all = shapes(&small, &spectra(Some(&level), Some(&level), RATE));
    assert!(
        any_line_in(&all, &hidden),
        "the hidden 20k's box is crossed"
    );
}
