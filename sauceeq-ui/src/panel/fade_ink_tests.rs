//! The ink on the band controls' pads fades as one layer (#85, part 1; `fade::solid`). Headless
//! tiny-skia renders of the panel alone over the flat plot ground B₀ (`display_bg_mid`) at
//! t 1 ("shown") and t 0.5 ("mid"), both modes, on three models: Bell 1 static (the number tile,
//! its steps, the knob heads), a dynamic Bell (the chosen chips, the engaged switch and Auto) and
//! bands 1 and 2 selected (the several-bands mark).
//!
//! - `block_ink_inside_is_one_layer`: inside each solid ink (a pixel of the ink's own 8-bit colour:
//!   full coverage; the 14 px chevrons have no pixel whose four neighbours are full too)
//!   mid = 0.5 · shown + 0.5 · B₀ ± 1; the negative control: today's
//!   per-part value 0.5 · T + 0.5 · M (M the mid render's pad next to the ink) misses it, by ≥ 30
//!   on the dark tile, the arcs and the chips.
//! - `block_ink_edges_mix_with_the_pad_as_drawn`: on the ink's edge ring (a pixel between full ink
//!   and the flat pad along a row or a column),
//!   c = (S − P)/(T − P): mid = c · (0.5 · T + 0.5 · B₀) + (1 − c) · M ± 2, and within
//!   (1 − c) · R + 2 of the one-layer pixel, R the pad's own residue (11; 20 under a step).
//! - `block_pads_stay_per_part`: a pixel of the tile, a step, a chip and an arc, clear of ink, is
//!   the per-part composite of its stack from the palette, each part at its α × t over B₀, ± 2
//!   (8-bit storage per part and the renderer's low-precision α; the spec's ± 1 holds for the
//!   tile, chip and arc).
//!
//! The checker ([`check`]) is shared with the drawers' test (`drawer_product_tests`).

use iced::advanced::renderer::{Headless, Style};
use iced::{Color, Pixels, Point, Renderer, Size, Theme, mouse};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;
use sauceeq_dsp::band::{BandId, BandParams, Shape};

use crate::model::EqState;
use crate::panel::constants as k;
use crate::panel::{KnobId, Model, Panel, dynamics, widget};
use crate::regions::Regions;
use crate::scenes::REFERENCE_SIZE;
use crate::theme::{self, Mode};

/// The fade value the mid renders are drawn at.
pub(crate) const T: f32 = 0.5;
/// The pad's residue bound on an ink's edge (the spec's table: ≤ 11), and under a step (≤ 20).
pub(crate) const R_PAD: f32 = 11.0;
const R_STEP: f32 = 20.0;
/// How far an edge pixel may lie from its ink mixed with its pad as drawn.
const EDGE_MIX: f32 = 2.0;
const MODES: [Mode; 2] = [Mode::Dark, Mode::Light];

pub(crate) fn rgb8(c: Color) -> [u8; 3] {
    let [r, g, b, _] = c.into_rgba8();
    [r, g, b]
}

/// A shown frame, its mid-fade frame and the flat ground they were drawn over.
pub(crate) struct Frames<'a> {
    pub shown: &'a [u8],
    pub mid: &'a [u8],
    pub width: i32,
    pub ground: [u8; 3],
}

impl Frames<'_> {
    fn at(rgba: &[u8], width: i32, (x, y): (i32, i32)) -> [f32; 3] {
        let i = ((y * width + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2]].map(f32::from)
    }
    fn shown(&self, p: (i32, i32)) -> [f32; 3] {
        Self::at(self.shown, self.width, p)
    }
    fn mid(&self, p: (i32, i32)) -> [f32; 3] {
        Self::at(self.mid, self.width, p)
    }
    /// The one-layer pixel at `t` of a shown pixel `s`.
    fn layer(&self, s: [f32; 3]) -> [f32; 3] {
        [0, 1, 2].map(|i| T * s[i] + (1.0 - T) * f32::from(self.ground[i]))
    }
}

/// One solid ink to check: in `rect` (x0, y0, x1, y1 exclusive), the ink `ink` (8-bit) on the pad
/// whose at-rest colour is `pad`; `residue` bounds the pad's own error on the edge ring;
/// `floor`: the negative control's least miss (the dark tile, arcs, chips: 30).
pub(crate) struct Ink {
    pub what: String,
    pub rect: (i32, i32, i32, i32),
    pub ink: [u8; 3],
    pub pad: [u8; 3],
    pub residue: f32,
    pub floor: Option<f32>,
}

/// What [`check`] measured: the interior and edge pixels, the worst one-layer error of each, and
/// the least miss of today's per-part value.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Measured {
    pub inside: usize,
    pub edges: usize,
    pub worst_inside: f32,
    pub worst_edge: f32,
    pub worst_mix: f32,
    pub least_today_miss: f32,
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).abs()).fold(0.0, f32::max)
}

fn is(f: &Frames, p: (i32, i32), c: [u8; 3]) -> bool {
    f.shown(p) == c.map(f32::from)
}

/// `c` at `p` with its four neighbours.
fn flat(f: &Frames, p: (i32, i32), c: [u8; 3]) -> bool {
    let (x, y) = p;
    [(x, y), (x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
        .into_iter()
        .all(|q| is(f, q, c))
}

/// The pad pixel nearest `p` inside `ink.rect` (the pad's colour with its four neighbours).
fn pad_near(f: &Frames, ink: &Ink, p: (i32, i32)) -> (i32, i32) {
    let (x0, y0, x1, y1) = ink.rect;
    (1i32..16)
        .find_map(|r: i32| {
            let ring = (-r..=r).flat_map(|dx| (-r..=r).map(move |dy| (dx, dy)));
            ring.filter(|&(dx, dy)| dx.abs().max(dy.abs()) == r)
                .map(|(dx, dy)| (p.0 + dx, p.1 + dy))
                .filter(|&(x, y)| x > x0 && x < x1 - 1 && y > y0 && y < y1 - 1)
                .find(|&q| flat(f, q, ink.pad))
        })
        .unwrap_or_else(|| panic!("{}: no pad near {p:?}", ink.what))
}

/// Which pixels of an ink [`check`] checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Check {
    /// Test 2: inside the ink, with the negative control.
    Inside,
    /// Test 3: the edge ring between the ink and its pad.
    Edges,
}

/// Test 2 or 3 on one ink (see the module doc); panics on a failure, else what it measured.
pub(crate) fn check(f: &Frames, ink: &Ink, which: Check) -> Measured {
    let (x0, y0, x1, y1) = ink.rect;
    let what = &ink.what;
    let mut m = Measured {
        least_today_miss: f32::MAX,
        ..Measured::default()
    };
    let (t, p) = (ink.ink.map(f32::from), ink.pad.map(f32::from));
    let pixels = (x0 + 1..x1 - 1).flat_map(|x| (y0 + 1..y1 - 1).map(move |y| (x, y)));
    for q in pixels {
        let s = f.shown(q);
        if is(f, q, ink.ink) {
            if which == Check::Edges {
                continue;
            }
            // Test 2: inside.
            let (got, want) = (f.mid(q), f.layer(s));
            let off = dist(got, want);
            assert!(off <= 1.0, "{what} {q:?}: mid {got:?}, one layer {want:?}");
            let near = f.mid(pad_near(f, ink, q));
            let today = [0, 1, 2].map(|i| T * t[i] + (1.0 - T) * near[i]);
            let miss = dist(today, got);
            assert!(miss > 1.0, "{what} {q:?}: today's {today:?} is mid {got:?}");
            m.inside += 1;
            m.worst_inside = m.worst_inside.max(off);
            m.least_today_miss = m.least_today_miss.min(miss);
            continue;
        }
        // Test 3: the ring between the ink and its pad.
        if which == Check::Inside {
            continue;
        }
        let (x, y) = q;
        // A clean step: full ink on one side, the pad flat on the other, along a row or a column
        // (an edge that also crosses another pad's edge is not this ink's).
        let sides = [((x - 1, y), (x + 1, y)), ((x, y - 1), (x, y + 1))];
        let pad_at = sides
            .into_iter()
            .flat_map(|(a, b)| [(a, b), (b, a)])
            .find_map(|(a, b)| {
                let beyond = (2 * b.0 - x, 2 * b.1 - y);
                let pad = is(f, b, ink.pad) && is(f, beyond, ink.pad);
                (is(f, a, ink.ink) && pad).then_some(b)
            });
        let Some(pad_at) = pad_at else { continue };
        let ch = (0..3)
            .max_by(|&a, &b| (t[a] - p[a]).abs().total_cmp(&(t[b] - p[b]).abs()))
            .expect("a channel");
        let c = (s[ch] - p[ch]) / (t[ch] - p[ch]);
        if !(0.0..=1.0).contains(&c) {
            continue;
        }
        // The pad as drawn: per part, or a knock-out (the several-bands mark's ring: solid).
        let solid = f.layer(t);
        let got = f.mid(q);
        let off = [f.mid(pad_at), f.layer(p)]
            .map(|pad| {
                let want = [0, 1, 2].map(|i| c * solid[i] + (1.0 - c) * pad[i]);
                dist(got, want)
            })
            .into_iter()
            .fold(f32::MAX, f32::min);
        let want = [0, 1, 2].map(|i| c * solid[i] + (1.0 - c) * f.mid(pad_at)[i]);
        m.worst_mix = m.worst_mix.max(off);
        assert!(
            off <= EDGE_MIX,
            "{what} edge {q:?} c {c:.2}: mid {got:?}, ink mixed with its pad {want:?}"
        );
        let layer = dist(got, f.layer(s));
        assert!(
            layer <= (1.0 - c) * ink.residue + 2.0,
            "{what} edge {q:?} c {c:.2}: {layer} from one layer"
        );
        m.edges += 1;
        m.worst_edge = m.worst_edge.max(layer);
    }
    if which == Check::Edges {
        assert!(m.edges >= 1, "{what}: {} edge pixels checked", m.edges);
        return m;
    }
    assert!(m.inside >= 3, "{what}: {} pixels inside the ink", m.inside);
    if let Some(floor) = ink.floor {
        assert!(
            m.least_today_miss >= floor,
            "{what}: today's per-part value misses by only {}",
            m.least_today_miss
        );
    }
    m
}

/// The panel showing `eq`'s selection at `fade` (`mode`'s palette) alone over the plot ground on
/// the product at 1187 × 712, the pointer outside: its RGBA.
fn shot(eq: &EqState, fade: f32, mode: Mode) -> Vec<u8> {
    theme::load_fonts();
    theme::in_mode(mode, || {
        let mut renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
            theme::FONT,
            Pixels(16.0),
            Some("tiny-skia"),
        ))
        .expect("headless renderer");
        let panel = Panel::new(Model::of(eq), &Regions::PRODUCT).faded(fade);
        let mut ui = UserInterface::build(panel, REFERENCE_SIZE, Cache::default(), &mut renderer);
        let style = Style {
            text_color: Color::WHITE,
        };
        ui.draw(
            &mut renderer,
            &Theme::Dark,
            &style,
            mouse::Cursor::Unavailable,
        );
        let ground = theme::palette().display_bg_mid;
        renderer.screenshot(Size::new(1187, 712), 1.0, ground)
    })
}

fn id(i: u8) -> BandId {
    BandId::new(i).expect("id")
}

fn bell(hz: f64, gain_db: f64, q: f64) -> BandParams {
    BandParams {
        freq_hz: hz,
        gain_db,
        q,
        ..BandParams::default_for(Shape::Bell)
    }
}

/// The three models: Bell 1 static (1 kHz, +15 dB, Q 4: each head on its arc), band 1 a dynamic
/// Bell (Auto on, Input and Band chosen), bands 1 and 2 selected.
pub(crate) fn models() -> [(&'static str, EqState); 3] {
    let one = |params: BandParams| {
        let mut eq = EqState::default();
        eq.snapshot.bands[0].used = true;
        eq.snapshot.bands[0].params = params;
        eq.select_only(id(0));
        eq
    };
    let fixed = one(bell(1000.0, 15.0, 4.0));
    let mut dynamic = one(bell(1000.0, 3.0, 1.0));
    dynamic.snapshot.dynamics[0].on = true;
    let mut multi = one(bell(1000.0, 6.0, 1.0));
    multi.snapshot.bands[1].used = true;
    multi.snapshot.bands[1].params = bell(4000.0, -4.0, 1.5);
    multi.toggle_select(id(1));
    [("static", fixed), ("dynamic", dynamic), ("several", multi)]
}

/// The inks of `name`'s model `m` drawn at `o` in `f`'s shown frame (the pads' colours read from
/// it at a probe clear of ink), in the palette in effect.
fn inks(name: &str, m: &Model, o: Point, f: &Frames, mode: Mode) -> Vec<Ink> {
    let palette = theme::palette();
    let (ox, oy) = (o.x as i32, o.y as i32);
    let dark = mode == Mode::Dark;
    let read = |x: i32, y: i32| f.shown((ox + x, oy + y)).map(|v| v as u8);
    let colours = palette.number_block(m.accent, palette.pop_of(m.accent));
    let mut out = Vec::new();
    let mut add = |what: String, rect: [i32; 4], ink: Color, pad: [u8; 3], residue, floor| {
        out.push(Ink {
            what: format!("{mode:?} {name} {what}"),
            rect: (ox + rect[0], oy + rect[1], ox + rect[2], oy + rect[3]),
            ink: rgb8(ink),
            pad,
            residue,
            floor,
        });
    };
    let [tx, ty, tw, _] = k::NUMBER_BLOCK.map(|v| v as i32);
    let step_top = ty + k::STEP_Y as i32;
    // The dark tile: ≥ 30; the several-bands tile: its pad is the grey multi pop (the spec's
    // table: 27 at worst), ≥ 25.
    let tile_floor = dark.then_some(if name == "several" { 25.0 } else { 30.0 });
    let (tile, number) = (read(tx + 4, ty + 60), colours.text);
    add(
        "tile".into(),
        [tx, ty, tx + tw, step_top],
        number,
        tile,
        R_PAD,
        tile_floor,
    );
    if name == "several" {
        return out;
    }
    let (sw, sh) = (k::STEP_SIZE.0 as i32, k::STEP_SIZE.1 as i32);
    for i in 0..2 {
        let sx = tx + k::STEP_X as i32 + i * (sw + k::STEP_GAP as i32);
        let pad = read(sx + sw / 2, step_top + 2);
        let rect = [sx, step_top, sx + sw, step_top + sh];
        add(format!("step {i}"), rect, colours.glyph, pad, R_STEP, None);
    }
    if name == "static" {
        for knob in KnobId::ALL {
            let c = knob.centre_on(o, &Regions::PRODUCT);
            let (cx, cy) = (c.x as i32 - ox, c.y as i32 - oy);
            let rect = [cx - 25, cy - 25, cx + 26, cy + 26];
            let arc_floor = Some(30.0);
            add(
                format!("{knob:?} head"),
                rect,
                palette.ink,
                rgb8(m.accent),
                R_PAD,
                arc_floor,
            );
        }
        return out;
    }
    // The dynamic model: the engaged switch and Auto, the two chosen chips.
    let (wx, wy) = (k::WELL_DYNAMIC.0 as i32, k::WELL_DYNAMIC.1 as i32);
    let s = k::WELL_SIZE as i32;
    let on = palette.bar_chip_on_text;
    add(
        "switch".into(),
        [wx, wy, wx + s, wy + s],
        on,
        read(wx + 3, wy + 13),
        R_PAD,
        None,
    );
    let [ax, ay, aw, ah] = dynamics::Part::Auto.rect().map(|v| v as i32);
    add(
        "Auto".into(),
        [ax, ay, ax + aw, ay + ah],
        on,
        read(ax + 3, ay + ah / 2),
        R_PAD,
        None,
    );
    let inset = crate::chrome::constants::DYN_SEG_INSET as i32;
    let chips = [
        (dynamics::Part::Source, dynamics::SOURCE_CELLS.0),
        (dynamics::Part::Detector, dynamics::DETECTOR_CELLS.0),
    ];
    for (part, cw) in chips {
        let [x, y, _, h] = part.rect().map(|v| v as i32);
        // The chip inset 3 more: clear of its r 6 corners (the dark well is the word's colour).
        let rect = [
            x + inset + 3,
            y + inset + 3,
            x + cw as i32 - inset - 3,
            y + h - inset - 3,
        ];
        let pad = read(rect[0] + 2, y + h / 2);
        add(format!("{part:?} chip"), rect, on, pad, R_PAD, Some(30.0));
    }
    out
}

/// A model's name, the model, its block's origin and its shown and mid frames.
type Shots = (&'static str, Model, Point, Vec<u8>, Vec<u8>);

/// Each model's shown and mid frames in `mode`, with its origin and model.
fn frames(mode: Mode) -> Vec<Shots> {
    models()
        .into_iter()
        .map(|(name, eq)| {
            // The model in `mode`'s palette (its accent is the palette's).
            let m = theme::in_mode(mode, || Model::of(&eq)).expect("a block");
            let o = widget::origin(&m, REFERENCE_SIZE, &Regions::PRODUCT).expect("placed");
            (name, m, o, shot(&eq, 1.0, mode), shot(&eq, T, mode))
        })
        .collect()
}

/// Test 2 or 3 over every model and mode: the measured worst errors, per ink.
fn run_checks(which: Check) -> Vec<(String, Measured)> {
    let mut out = Vec::new();
    for mode in MODES {
        let ground = theme::in_mode(mode, || rgb8(theme::palette().display_bg_mid));
        for (name, m, o, shown, mid) in frames(mode) {
            let f = Frames {
                shown: &shown,
                mid: &mid,
                width: REFERENCE_SIZE.width as i32,
                ground,
            };
            let inks = theme::in_mode(mode, || inks(name, &m, o, &f, mode));
            for ink in inks {
                let measured = check(&f, &ink, which);
                out.push((ink.what, measured));
            }
        }
    }
    out
}

#[test]
fn block_ink_inside_is_one_layer() {
    for (what, m) in run_checks(Check::Inside) {
        println!(
            "{what}: {} inside, worst {}, today misses ≥ {}",
            m.inside, m.worst_inside, m.least_today_miss
        );
    }
}

#[test]
fn block_ink_edges_mix_with_the_pad_as_drawn() {
    let measured = run_checks(Check::Edges);
    let total: usize = measured.iter().map(|(_, m)| m.edges).sum();
    assert!(total >= 40, "{total} edge pixels in all");
    for (what, m) in measured {
        println!(
            "{what}: {} edge pixels, worst {} from one layer, {} from the mix",
            m.edges, m.worst_edge, m.worst_mix
        );
    }
}

/// The per-part composite at `t` of `stack` (bottom first) over `ground`: each part at its own
/// α × t.
fn per_part(stack: &[Color], ground: Color, t: f32) -> [f32; 3] {
    // The frame holds 8-bit values: each part's composite is stored rounded.
    let start = [ground.r, ground.g, ground.b].map(|v| (v * 255.0).round());
    stack.iter().fold(start, |b, c| {
        let a = c.a * t;
        let c = [c.r, c.g, c.b].map(|v| v * 255.0);
        [0, 1, 2].map(|i| (a * c[i] + (1.0 - a) * b[i]).round())
    })
}

#[test]
fn block_pads_stay_per_part() {
    for mode in MODES {
        for (name, m, o, _, mid) in frames(mode) {
            if name == "several" {
                continue;
            }
            theme::in_mode(mode, || {
                let p = theme::palette();
                let plot = p.display_bg_mid;
                let base = widget::ground(&m);
                let colours = p.number_block(m.accent, p.pop_of(m.accent));
                let [tx, ty, ..] = k::NUMBER_BLOCK;
                let step = (tx + k::STEP_X + k::STEP_SIZE.0 / 2.0, ty + k::STEP_Y + 2.0);
                let mut probes = vec![
                    ("tile", (tx + 4.0, ty + 60.0), vec![base, colours.ground]),
                    ("step", step, vec![base, colours.ground, colours.step]),
                ];
                if name == "dynamic" {
                    let [x, y, _, h] = dynamics::Part::Source.rect();
                    let chip = (x + 4.0, y + h / 2.0);
                    probes.push(("chip", chip, vec![base, p.knob_body_top, p.bar_chip_on]));
                } else {
                    // The Gain knob's arc, 20° past 0 dB toward +15 dB, at the arc's radius.
                    let c = KnobId::Gain.centre_on(o, &Regions::PRODUCT);
                    let (s, co) = (20f32 - 90.0).to_radians().sin_cos();
                    let r = 25.0 * theme::KNOB_ARC_RADIUS_R;
                    let at = (c.x + r * co - o.x, c.y + r * s - o.y);
                    let stack = vec![base, p.knob_body_top, p.knob_track, m.accent];
                    probes.push(("arc", at, stack));
                }
                for (what, (x, y), stack) in probes {
                    let q = ((o.x + x) as i32, (o.y + y) as i32);
                    let got = Frames::at(&mid, REFERENCE_SIZE.width as i32, q);
                    let want = per_part(&stack, plot, T);
                    // ± 2: each part is stored in 8 bits and tiny-skia's low-precision
                    // pipeline rounds a light α (the step's 0.16 × t) up by about a level.
                    assert!(
                        dist(got, want) <= 2.0,
                        "{mode:?} {name} {what} {q:?}: {got:?}, per part {want:?}"
                    );
                }
            });
        }
    }
}

/// `solid_ink` (the spec's test 1, light): inside a draw at 0.5 an opaque ink (200, 100, 50) is
/// drawn half over the light plot ground #FFFFFF: (227.5, 177.5, 152.5).
#[test]
fn solid_ink_is_over_the_light_plot_ground() {
    let ink = Color::from_rgb8(200, 100, 50);
    theme::in_mode(Mode::Light, || {
        crate::panel::fade::drawn_at(T, || {
            let got = crate::panel::fade::solid_ink(ink, &[]);
            let got = [got.r, got.g, got.b].map(|v| v * 255.0);
            assert!(dist(got, [227.5, 177.5, 152.5]) < 0.01, "{got:?}");
        });
    });
}
