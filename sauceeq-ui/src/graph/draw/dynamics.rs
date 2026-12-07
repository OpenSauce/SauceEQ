//! A dynamic band's pieces on the plot. In the band canvas: the Free detector's region and its
//! corner lines (under the band fills), the shown band's span and, while it moves, its static
//! curve (over the fills, under the band curves), then, in the nodes' layer (the marks canvas), the tabs, the range
//! handle and the beads (under the dots, over their label knock-outs). Places are `graph::dynamics`'; colours
//! the palette's `--dyn-*` roles ([`theme::Palette::dyn_roles`]); sizes the constants below. All
//! clipped to the plot; each α × the global bypass's factor `k`.

use iced::widget::canvas::path::Builder;
use iced::widget::canvas::{Frame, LineCap, LineJoin, Path, Stroke, Style};
use iced::{Color, Point, Size, border};

use super::Bands;
use super::curves::{self, CurveLook, Curves, EdgeFade, faded};
use super::solo;
use crate::graph::dynamics::{self as places, Edge, Notch};
use crate::graph::geometry::BandResponse;
use crate::graph::layout::Layout;
use crate::theme::{self, DynRoles};

/// The static reference's stroke, px (`--sw-dyn-static`).
pub const STATIC_PX: f32 = 1.5;
/// The span's far edge: stroke and dash `[on, off]`, px (`--sw-dyn-range`, `--dash-dyn-range`).
pub const RANGE_LINE: (f32, [f32; 2]) = (1.5, [2.0, 3.0]);
/// The handle's pill: width, height, radius, px (`--sz-dyn-handle-w`, `-h`, `--r-dyn-handle`).
pub const HANDLE: (f32, f32, f32) = (18.0, 8.0, 4.0);
/// The pill's knock-out edge, px (`--sw-dyn-handle-edge`).
pub const HANDLE_EDGE_PX: f32 = 1.5;
/// The ring while pointed at: its distance out from the pill, radius, stroke, px
/// (`--sz-dyn-handle-ring`, `--r-dyn-handle-ring`, `--sw-dyn-handle-ring`).
pub const HANDLE_RING: (f32, f32, f32) = (2.5, 6.5, 1.5);
/// A pinned handle's notch, a V inside the pill: width, height, stroke, px (`--sz-dyn-notch`).
/// Its arms start a third of the height off the pill's centre on the side away from its point;
/// the point lies two thirds of the height off it, toward the true place.
pub const NOTCH: (f32, f32, f32) = (6.0, 3.0, 1.5);
/// The bead: radius and stroke, px (`--sz-dyn-bead-r`, `--sw-dyn-bead`).
pub const BEAD: (f32, f32) = (3.0, 1.5);
/// The corner lines: stroke and dash `[on, off]`, px (`--sw-dyn-det`, `--dash-dyn-det`).
pub const DET_LINE: (f32, [f32; 2]) = (1.0, [3.0, 3.0]);
/// A tab: width, height, radius, px (`--sz-dyn-tab-w`, `-h`, `--r-dyn-tab`).
pub const TAB: (f32, f32, f32) = (14.0, 20.0, 4.0);
/// The tab's bracket or chevron stroke, px.
pub const TAB_GLYPH_PX: f32 = 1.8;
/// The low corner's bracket `[` in its tab: points `(dx, dy)` from the tab's centre column and
/// top row, px; the high corner's `]` mirrors it (dx negated).
pub const TAB_BRACKET: [(f32, f32); 4] = [(2.5, 5.0), (-1.5, 5.0), (-1.5, 15.0), (2.5, 15.0)];
/// A tab pinned at the left edge: its chevron `<` pointing out, as [`TAB_BRACKET`]; at the right
/// edge mirrored.
pub const TAB_CHEVRON: [(f32, f32); 3] = [(2.0, 6.0), (-2.0, 10.0), (2.0, 14.0)];

const _: () = assert!(STATIC_PX == 1.5 && RANGE_LINE.0 == 1.5);
const _: () = assert!(HANDLE.0 == 18.0 && HANDLE.1 == 8.0 && HANDLE.2 == 4.0);
const _: () = assert!(HANDLE_RING.0 == 2.5 && HANDLE_RING.1 == 6.5);
const _: () = assert!(NOTCH.0 == 6.0 && NOTCH.1 == 3.0 && NOTCH.2 == 1.5);
const _: () = assert!(TAB_BRACKET[0].0 == 2.5 && TAB_BRACKET[2].1 == 15.0);
const _: () = assert!(TAB_CHEVRON[1].0 == -2.0 && TAB_CHEVRON[2].1 == 14.0);
const _: () = assert!(BEAD.0 == 3.0 && BEAD.1 == 1.5 && DET_LINE.0 == 1.0);
const _: () = assert!(TAB.0 == 14.0 && TAB.1 == 20.0 && TAB.2 == 4.0);

/// How the handle is drawn: at rest, pointed at (a ring) or dragged (ring and pill filled).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HandleState {
    /// At rest.
    #[default]
    Rest,
    /// The pointer is on its grab.
    Pointed,
    /// Being dragged.
    Dragged,
}

/// How the pointer leaves the shown band's pieces: the handle's state and each tab's (low,
/// high), all at rest by default. A tab takes the handle's looks (pointed at: the ring; dragged:
/// ring and body filled).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PieceStates {
    /// The range handle.
    pub handle: HandleState,
    /// The low tab, then the high one.
    pub tabs: [HandleState; 2],
}

/// Band `index`'s `--dyn-*` roles in its own tones.
fn roles(index: usize) -> DynRoles {
    let p = theme::palette();
    p.dyn_roles(p.band_colour(index), p.band_pop(index))
}

/// A solid stroke of `width` in `colour`.
fn solid(colour: Color, width: f32) -> Stroke<'static> {
    Stroke {
        style: Style::Solid(colour),
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}

/// The Free region and its dashed corner lines (under the band fills).
pub fn region(frame: &mut Frame, layout: &Layout, bands: &Bands, k: f32) {
    let Some(d) = places::detector(layout, bands) else {
        return;
    };
    let r = roles(d.band);
    let p = theme::palette();
    let top = layout.plot_top() as f32;
    let bottom = layout.window().height - places::DET_BOTTOM_PX as f32;
    frame.with_clip(layout.plot(), |f| {
        let (x0, x1) = d.region;
        let fill = Color {
            a: p.dyn_det_op * k,
            ..r.det
        };
        f.fill_rectangle(Point::new(x0, top), Size::new(x1 - x0, bottom - top), fill);
        let line_top = top + places::DET_TOP_PX as f32;
        let mut b = Builder::new();
        for x in d.lines.into_iter().flatten() {
            let line = [
                (f64::from(x), f64::from(line_top)),
                (f64::from(x), f64::from(bottom)),
            ];
            curves::dashes(&line, DET_LINE.1.map(f64::from), |part| {
                if let [a, .., z] = part {
                    b.move_to(Point::new(a.0 as f32, a.1 as f32));
                    b.line_to(Point::new(z.0 as f32, z.1 as f32));
                }
            });
        }
        let stroke = Stroke {
            line_cap: LineCap::Butt,
            ..solid(curves::faded(r.det_line, f64::from(k)), DET_LINE.0)
        };
        f.stroke(&b.build(), stroke);
    });
}

/// The shown band's span between its static curve and its curve at static + range (both under
/// Depth), its dashed far edge, and — while the band moves — its static curve as a reference
/// (over the band fills, under the band curves). Nothing at range 0 or Depth 0 for the span.
pub fn span(frame: &mut Frame, layout: &Layout, (curves, bands): (&Curves, &Bands), k: f32) {
    let Some(index) = places::shown_dynamic(bands).or(bands.shown) else {
        return;
    };
    let params = bands.slots[index].params;
    let Some(drawn) = curves.bands.iter().find(|c| c.index == index) else {
        return;
    };
    if !params.shape.has_gain() {
        return;
    }
    let fixed = bands.drawn(&params);
    let range = bands.dynamics[index].range_db;
    let spans = places::shown_dynamic(bands) == Some(index) && range != 0.0;
    let spans = spans && bands.gain_scale != 0.0;
    let moves = drawn.params.gain_db != fixed.gain_db;
    if !spans && !moves {
        // Nothing to draw: nothing sampled, nothing allocated.
        return;
    }
    let r = roles(index);
    let dim = solo::Dim::of(solo::Solo::of(bands).as_ref()).band(index);
    let a = f64::from(k * dim);
    let freqs: Vec<f64> = curves.xs.iter().map(|&x| layout.freq_of_x(x)).collect();
    let sample = |p: &sauceeq_dsp::band::BandParams| {
        let response = BandResponse::new(p);
        let points = curves
            .xs
            .iter()
            .copied()
            .zip(freqs.iter().map(|&f| response.db(f)));
        curves::canvas(layout, points)
    };
    let near = sample(&fixed);
    let mask = EdgeFade::new(layout);
    frame.with_clip(layout.plot(), |f| {
        if spans {
            let reach = bands.drawn(&sauceeq_dsp::band::BandParams {
                gain_db: params.gain_db + range,
                ..params
            });
            let far = sample(&reach);
            let mut b = Builder::new();
            let mut all = near.iter().chain(far.iter().rev());
            if let Some(&(x, y)) = all.next() {
                b.move_to(Point::new(x as f32, y as f32));
                all.for_each(|&(x, y)| b.line_to(Point::new(x as f32, y as f32)));
                b.close();
            }
            let fill = Color {
                a: theme::palette().dyn_span_op * k * dim,
                ..r.span
            };
            f.fill(&b.build(), fill);
            let look = CurveLook {
                colour: faded(r.range_line, a),
                width: RANGE_LINE.0,
                dash: Some(RANGE_LINE.1),
            };
            curves::stroke_masked(f, &mask, &far, look);
        }
        if moves {
            let look = CurveLook {
                colour: faded(r.static_line, a),
                width: STATIC_PX,
                dash: None,
            };
            curves::stroke_masked(f, &mask, &near, look);
        }
    });
}

/// The disc each of [`marks`]' pieces knocks out of the scale labels under it, as the dots do:
/// `f(centre, radius)` per tab, the handle and each bead, the radius reaching the piece's
/// farthest edge.
pub fn discs(layout: &Layout, bands: &Bands, mut f: impl FnMut(Point, f32)) {
    if let Some(d) = places::detector(layout, bands) {
        let top = layout.plot_top() as f32 + places::DET_TOP_PX as f32;
        for t in d.tabs {
            f(Point::new(t.x, top + TAB.1 / 2.0), TAB.0.hypot(TAB.1) / 2.0);
        }
    }
    if let Some(h) = places::handle(layout, bands, places::block(layout, bands)) {
        f(h.at, HANDLE.0.hypot(HANDLE.1) / 2.0 + HANDLE_EDGE_PX / 2.0);
    }
    for i in 0..bands.slots.len() {
        if let Some(b) = places::bead(layout, bands, i) {
            f(b.at, BEAD.0 + BEAD.1 / 2.0);
        }
    }
}

/// The tabs and the range handle (each in its state of `states`) and every bead, in that order
/// (in the nodes' layer, under the dots).
pub fn marks(frame: &mut Frame, layout: &Layout, bands: &Bands, states: PieceStates, k: f32) {
    let dim = solo::Dim::of(solo::Solo::of(bands).as_ref());
    frame.with_clip(layout.plot(), |f| {
        if let Some(d) = places::detector(layout, bands) {
            let r = roles(d.band);
            let top = layout.plot_top() as f32 + places::DET_TOP_PX as f32;
            for (t, state) in d.tabs.into_iter().zip(states.tabs) {
                tab(f, (t, top, state), &r, k * dim.band(d.band));
            }
        }
        if let Some(h) = places::handle(layout, bands, places::block(layout, bands)) {
            handle(f, &h, states.handle, k * dim.band(h.band));
        }
        for i in 0..bands.slots.len() {
            if let Some(b) = places::bead(layout, bands, i) {
                let off = !bands.slots[i].params.enabled;
                let a = k * if off { theme::DIM } else { dim.band(i) };
                bead(f, &b, a);
            }
        }
    });
}

/// One tab at its column, rows `top` … `top` + its height, in `state`: a bracket, or a chevron
/// pointing out while pinned; pointed at, the handle's ring round it ([`HANDLE_RING`]'s offset,
/// radius and stroke: 19 × 25, cut by the plot's clip at a view edge); dragged, ring and body in
/// the ring's role.
fn tab(f: &mut Frame, (t, top, state): (places::Tab, f32, HandleState), r: &DynRoles, a: f32) {
    let (w, h, radius) = TAB;
    let fade = |colour| faded(colour, f64::from(a));
    if state != HandleState::Rest {
        let (out, rr, sw) = HANDLE_RING;
        let at = Point::new(t.x - w / 2.0 - out, top - out);
        let size = Size::new(w + 2.0 * out, h + 2.0 * out);
        let ring = Path::rounded_rectangle(at, size, border::Radius::from(rr));
        f.stroke(&ring, solid(fade(r.handle_ring), sw));
    }
    let at = Point::new(t.x - w / 2.0, top);
    let body = Path::rounded_rectangle(at, Size::new(w, h), border::Radius::from(radius));
    let fill = if state == HandleState::Dragged {
        r.handle_ring
    } else {
        r.tab
    };
    f.fill(&body, fade(fill));
    let (x, y) = (t.x, top);
    // The low bracket and the left chevron as drawn; the others mirrored.
    let (pts, mirror): (&[(f32, f32)], bool) = match (t.pinned, t.low) {
        (Some(edge), _) => (&TAB_CHEVRON, edge == Edge::Right),
        (None, low) => (&TAB_BRACKET, !low),
    };
    let side = if mirror { -1.0 } else { 1.0 };
    let glyph = Path::new(|b| {
        let mut pts = pts.iter().map(|p| Point::new(x + side * p.0, y + p.1));
        if let Some(first) = pts.next() {
            b.move_to(first);
            pts.for_each(|p| b.line_to(p));
        }
    });
    f.stroke(
        &glyph,
        solid(faded(r.tab_glyph, f64::from(a)), TAB_GLYPH_PX),
    );
}

/// The range handle at its place in `state`, with its notch while pinned.
fn handle(f: &mut Frame, h: &places::Handle, state: HandleState, a: f32) {
    let r = roles(h.band);
    let (w, ht, radius) = HANDLE;
    let c = h.at;
    let fade = |colour| faded(colour, f64::from(a));
    if state != HandleState::Rest {
        let (out, rr, sw) = HANDLE_RING;
        let at = Point::new(c.x - w / 2.0 - out, c.y - ht / 2.0 - out);
        let size = Size::new(w + 2.0 * out, ht + 2.0 * out);
        let ring = Path::rounded_rectangle(at, size, border::Radius::from(rr));
        f.stroke(&ring, solid(fade(r.handle_ring), sw));
    }
    let pill = Path::rounded_rectangle(
        Point::new(c.x - w / 2.0, c.y - ht / 2.0),
        Size::new(w, ht),
        border::Radius::from(radius),
    );
    let body = if state == HandleState::Dragged {
        r.handle_ring
    } else {
        r.handle
    };
    f.fill(&pill, fade(body));
    f.stroke(&pill, solid(fade(r.handle_edge), HANDLE_EDGE_PX));
    if let Some(n) = h.notch {
        let (half, height, sw) = (NOTCH.0 / 2.0, NOTCH.1, NOTCH.2);
        let dy = match n {
            Notch::Down => height,
            Notch::Up => -height,
        };
        // Arms a third of the height behind the centre, the point two thirds ahead of it.
        let (arms, point) = (c.y - dy / 3.0, c.y + dy * 2.0 / 3.0);
        let v = Path::new(|b| {
            b.move_to(Point::new(c.x - half, arms));
            b.line_to(Point::new(c.x, point));
            b.line_to(Point::new(c.x + half, arms));
        });
        f.stroke(&v, solid(fade(r.handle_edge), sw));
    }
}

/// One bead: hollow at rest, filled while moving.
fn bead(f: &mut Frame, b: &places::Bead, a: f32) {
    let r = roles(b.band);
    let (radius, sw) = BEAD;
    let circle = Path::circle(b.at, radius);
    let (fill, edge) = if b.moving {
        (r.bead, r.bead_edge)
    } else {
        // At rest the bead is filled with the plot's ground (`--c-plot`).
        (theme::palette().display_bg_mid, r.bead)
    };
    f.fill(&circle, faded(fill, f64::from(a)));
    f.stroke(&circle, solid(faded(edge, f64::from(a)), sw));
}
