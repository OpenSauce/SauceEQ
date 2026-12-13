//! The dot's forms on the product: one clause test each, its expected values the
//! clause's numbers (as revised for the
//! ring and the knockout). Every pixel is found through the product's layout (`nodes::centre` on
//! the scene's layout); a ground is the same scene rendered without the dot's band. The dot's
//! number is part d2's: since d2 no body sample lies on its place ([`on_number`]).
//! Part d3 adds the pointed-at, deselecting, away, range, size and selection clauses (the deselecting and
//! idle forms drawn from a fade value at 0, 0.5 and 1; "at once" while none is supplied), the
//! held set through the app (A-15) and the tilts' stems.
//!
//! Colour arithmetic (revision 5 §2): a translucent colour α over a ground g gives
//! α · c + (1 − α) · g a channel; a sampled pixel matches to ± 1 level a channel unless a line
//! says otherwise — the bypassed tint ± 2 ([`drawn`]'s `TRANSLUCENT`). Band 1's pop `--band-1-pop` = (91, 140, 255); its line tone (91, 140, 255) dark,
//! (47, 91, 216) light; `--c-plot` 11 dark, 255 light; `--c-ink` 242 dark,
//! (29, 21, 36) light.

use super::{Form, digits, form, form_held, number_baseline, number_run};
use crate::graph::interaction::constants::DOT_HIT_RADIUS;
use crate::theme;

/// The dot forms' sizes, radii and opacities, as the clauses write them.
#[test]
fn dot_form_tokens() {
    assert_eq!(theme::DOT_SIZE, 16.0, "--sz-dot");
    assert_eq!(theme::DOT_RADIUS, 6.0, "--r-dot");
    assert_eq!(theme::DOT_SELECTED_SIZE, 15.0, "--sz-dot-selected");
    assert_eq!(theme::DOT_SELECTED_RADIUS, 6.0, "--r-dot-selected");
    assert_eq!(theme::PLATE_SIZE, 20.0, "--sz-plate");
    assert_eq!(theme::PLATE_RADIUS, 10.0, "--r-plate");
    assert_eq!(theme::DOT_RING_RADIUS, 9.25, "--sz-ring-r");
    assert_eq!(theme::DOT_RING_WIDTH, 1.5, "--sw-ring");
    assert_eq!(theme::DIM, 0.38, "--op-dim");
    // Dark; the light palette's 0.54 and 0.14 are pinned by the light renders below
    // (`dot_selected_form`'s plate, `dot_bypassed_form`'s tint).
    assert_eq!(theme::PLATE_ALPHA, 0.40, "--op-plate, dark");
    assert_eq!(theme::DOT_BYPASSED_ALPHA, 0.16, "--op-dot-bypassed, dark");
    // The dot knock-out. The dark palette's field
    // has `DOT_KO_ALPHA`'s bits (its `pin_table!` row); the light 0.285 is pinned by the light
    // renders below (`dot_knockout`'s light figure) — this file may not read a palette by
    // name (`theme::tests::colour_literals_live_in_the_theme`).
    assert_eq!(theme::DOT_KO_ALPHA, 0.52, "--op-dot-ko, dark");
    assert_eq!(theme::DOT_KO_REACH, 1.5, "--sz-dot-ko");
}

/// Which form a state takes: at rest, selected, bypassed,
/// bypassed and selected; dimmed — another band soloed or the whole plug-in bypassed — whatever
/// else holds ("no plate, no ring — also a selected dot"; the global bypass too).
#[test]
fn dot_forms_by_state() {
    assert_eq!(form(false, true, false), Form::Rest);
    assert_eq!(form(true, true, false), Form::Selected);
    assert_eq!(form(false, false, false), Form::Bypassed);
    assert_eq!(form(true, false, false), Form::BypassedSelected);
    for selected in [false, true] {
        for enabled in [false, true] {
            assert_eq!(
                form(selected, enabled, true),
                Form::Dimmed,
                "{selected} {enabled}"
            );
        }
    }
}

/// The node's zones, never changed by the drawn size: the grab reach stays
/// `DOT_HIT_RADIUS` 10.5 (10.24 ≤ r < 10.76), and every mark of every form lies inside it: the
/// rest body's farthest point 8.83 px out (16 × 16, r 6: 2 · √2 + 6), the selected body's 8.12
/// (15 × 15, r 6), the plate and the knockout 10.00, the ring 8.50 … 10.00.
#[test]
fn zones_unchanged() {
    assert_eq!(DOT_HIT_RADIUS, 10.5);
    let farthest = |size: f32, r: f32| (size / 2.0 - r) * std::f32::consts::SQRT_2 + r;
    let rest = farthest(theme::DOT_SIZE, theme::DOT_RADIUS);
    let selected = farthest(theme::DOT_SELECTED_SIZE, theme::DOT_SELECTED_RADIUS);
    assert!((rest - 8.83).abs() < 0.005, "rest body {rest}");
    assert!((selected - 8.12).abs() < 0.005, "selected body {selected}");
    let ring = (
        theme::DOT_RING_RADIUS - theme::DOT_RING_WIDTH / 2.0,
        theme::DOT_RING_RADIUS + theme::DOT_RING_WIDTH / 2.0,
    );
    assert_eq!(ring, (8.50, 10.00), "the ring 8.50 … 10.00");
    for mark in [rest, selected, theme::PLATE_RADIUS, ring.1] {
        assert!(
            mark <= 10.0 && f64::from(mark) < 10.24,
            "{mark} inside the reach"
        );
    }
}

/// Part d2's sizes (as the clauses write them): the held ring
/// `--sz-ring-r-held` 8.0, `--sw-ring-held` 1.0 (7.50 … 8.50); the number `--fs-dot` 10 px,
/// `--fs-dot-selected` 12 px, `--ls-dot` −0.4 px, its digit box centred 0.5 px below the node's
/// centre; the stem `--sw-stem` 2 px, `--dash-bypassed` 5 on 4 off, `--op-stem` 0.63 dark (the
/// light 0.75 is pinned by `dot_stem`'s light render).
#[test]
fn dot_number_ring_and_stem_tokens() {
    assert_eq!(theme::DOT_RING_HELD_RADIUS, 8.0, "--sz-ring-r-held");
    assert_eq!(theme::DOT_RING_HELD_WIDTH, 1.0, "--sw-ring-held");
    let held = (
        theme::DOT_RING_HELD_RADIUS - theme::DOT_RING_HELD_WIDTH / 2.0,
        theme::DOT_RING_HELD_RADIUS + theme::DOT_RING_HELD_WIDTH / 2.0,
    );
    assert_eq!(held, (7.50, 8.50), "the held ring 7.50 … 8.50");
    assert_eq!(theme::DOT_NUMBER_PX, 10.0, "--fs-dot");
    assert_eq!(theme::DOT_NUMBER_SELECTED_PX, 12.0, "--fs-dot-selected");
    assert_eq!(theme::DOT_NUMBER_TRACKING, -0.4, "--ls-dot");
    assert_eq!(
        theme::DOT_NUMBER_BELOW_CENTRE,
        0.5,
        "the digit box on y + 0.5"
    );
    assert_eq!(super::STEM_PX, 2.0, "--sw-stem");
    assert_eq!(theme::DASH_BYPASSED_PX, [5.0, 4.0], "--dash-bypassed");
    assert_eq!(theme::NODE_STEM_ALPHA, 0.63, "--op-stem, dark");
    for (f, px) in [
        (Form::Rest, 10.0),
        (Form::Bypassed, 10.0),
        (Form::Dimmed, 10.0),
        (Form::Selected, 12.0),
        (Form::Held, 12.0),
        (Form::BypassedSelected, 12.0),
        (Form::BypassedHeld, 12.0),
    ] {
        assert_eq!(f.number_px(), px, "{f:?}'s number");
    }
}

/// Which dots take the held form: held is a dot a drag holds — selected or not,
/// every dot of a group drag (A-15) — in the held form, bypassed ones in the bypassed and held
/// form; dimmed wins (no ring); not held, the d1
/// forms.
#[test]
fn dot_held_forms_by_state() {
    for selected in [false, true] {
        assert_eq!(form_held(selected, true, true, false), Form::Held);
        assert_eq!(form_held(selected, true, false, false), Form::BypassedHeld);
        for enabled in [false, true] {
            assert_eq!(form_held(selected, true, enabled, true), Form::Dimmed);
            let unheld = form_held(selected, false, enabled, false);
            assert_eq!(unheld, form(selected, enabled, false), "not held: d1's");
        }
    }
}

/// The signed distance of `p` (px from the node's centre) inside a rounded square of side
/// `side`, corner radius `r`, centred on the node: positive inside.
fn inside(p: iced::Point, side: f32, r: f32) -> f32 {
    let (qx, qy) = (p.x.abs() - (side / 2.0 - r), p.y.abs() - (side / 2.0 - r));
    let out = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
    -out
}

/// How far band number `n`'s ink lies inside a body of side `side`, radius 6, at `size` px: the
/// least distance of its outline points (flattened) from the body's edge.
fn clearance(n: usize, size: f32, side: f32) -> f32 {
    let d = digits().expect("Nunito 900's digits");
    let baseline = number_baseline(size);
    number_run(d, n, size)
        .into_iter()
        .flatten()
        .flat_map(|(digit, x)| {
            d.0[digit]
                .points
                .iter()
                .map(move |p| iced::Point::new(x + p.x * size, baseline + p.y * size))
        })
        .map(|p| inside(p, side, 6.0))
        .fold(f32::INFINITY, f32::min)
}

/// Band n carries the number n (its hue slot drawn:
/// `drawn::dot_number_drawn`). **The number** is set from the outlines of the
/// static Nunito 900 file with `--ls-dot`, its ink centred on the node's x and its digit box on
/// y + 0.5: centred so, every number 1 … 24 keeps inside the 15 px selected body (r 6) at 12 px
/// by ≥ 0.22 px — "21" the tightest at 0.22, "22" 0.31, "24" 0.36, "11" 0.38 (the clause's figures,
/// computed from the outlines) — and inside the 16 px rest body at 10 px by ≥ 2.18 ("21"); ± 0.015
/// for the flattening. Centred on the advance box instead, "11" and "21" would cross the 15 px
/// body's corner (by 0.12 px), so a wrong centring fails here.
#[test]
fn dot_number_and_hue() {
    let near = |got: f32, want: f32, what: &str| {
        assert!((got - want).abs() <= 0.015, "{what}: {got:.3}, want {want}");
    };
    let selected: Vec<f32> = (1..=24).map(|n| clearance(n, 12.0, 15.0)).collect();
    let (tightest, least) =
        selected.iter().enumerate().fold(
            (0, f32::INFINITY),
            |a, (i, &c)| if c < a.1 { (i + 1, c) } else { a },
        );
    assert_eq!(
        tightest, 21,
        "the tightest number at 12 px ({least:.3}): {selected:?}"
    );
    near(least, 0.22, "\"21\" at 12 px");
    near(selected[21], 0.31, "\"22\" at 12 px");
    near(selected[23], 0.36, "\"24\" at 12 px");
    near(selected[10], 0.38, "\"11\" at 12 px");
    let rest = (1..=24).map(|n| clearance(n, 10.0, 16.0));
    near(
        rest.fold(f32::INFINITY, f32::min),
        2.18,
        "the least at 10 px (\"21\")",
    );
}

/// Held, arriving and leaving, through the
/// display's machine on the product layout: a press on band 1's dot and a move of 4 px hold
/// nothing (below the 5 px threshold the release would be a click); the move past it holds band
/// 1 at once ([`crate::graph::draw::held`] of the machine's mode); dragged far left (to the 10 Hz
/// limit) and out of the window (`LeaveHeld`) it stays held; the release ends it at once. With
/// bands 1 and 2 selected, a drag of band 2's dot holds both (every dot of a group drag, the
/// pressed one and the other alike).
#[test]
fn held_arrives_and_leaves() {
    use sauceeq_dsp::band::{BandId, BandParams, Shape, Slope};

    use crate::backend::{DisplayRange, MockBackend};
    use crate::graph::draw::held;
    use crate::graph::geometry::{Point, node_pos, product_layout};
    use crate::graph::interaction::{Button, InputEvent, Interaction, Modifiers, apply, handle};
    use crate::model::EqState;

    let mods = Modifiers::default();
    let layout = product_layout(DisplayRange::Db12);
    let mut eq = EqState::default();
    for freq_hz in [300.0, 3000.0] {
        eq.create_band(BandParams {
            shape: Shape::Bell,
            slope: Slope::DbPerOct(12.0),
            freq_hz,
            gain_db: 3.0,
            q: 1.0,
            enabled: true,
        });
    }
    let backend = MockBackend::new(eq.snapshot.clone());
    let id = |i: u8| BandId::new(i).expect("band");
    let mut m = Interaction::default();
    let send = |m: &mut Interaction, eq: &mut EqState, e: InputEvent| {
        let actions = handle(m, eq, &layout, e);
        apply(&actions, eq, &backend);
    };
    let at = |eq: &EqState, i: u8| node_pos(&eq.snapshot.band(id(i)).params, &layout);
    let (button, t_ms) = (Button::Left, 0);
    let mv = |pos: Point| InputEvent::Move { pos, mods, t_ms };
    let press = |pos: Point| InputEvent::Press {
        button,
        pos,
        mods,
        clicks: 1,
        t_ms,
    };

    let o = at(&eq, 0);
    send(&mut m, &mut eq, press(o));
    assert_eq!(held(&m.mode), 0, "pressed: nothing held");
    send(&mut m, &mut eq, mv(Point::new(o.x, o.y - 4.0)));
    assert_eq!(held(&m.mode), 0, "4 px: below the threshold");
    send(&mut m, &mut eq, mv(Point::new(o.x, o.y - 6.0)));
    assert_eq!(held(&m.mode), 0b1, "past the threshold: held at once");
    let far = Point::new(f64::from(layout.plot().x) - 50.0, o.y - 6.0);
    send(&mut m, &mut eq, mv(far));
    let f = eq.snapshot.band(id(0)).params.freq_hz;
    assert!((f - 10.0).abs() < 1e-9, "at the 10 Hz limit: {f}");
    assert_eq!(held(&m.mode), 0b1, "at a limit: still held");
    send(&mut m, &mut eq, InputEvent::LeaveHeld);
    assert_eq!(held(&m.mode), 0b1, "outside the window: still held");
    let release = InputEvent::Release {
        button,
        pos: far,
        mods,
    };
    send(&mut m, &mut eq, release);
    assert_eq!(held(&m.mode), 0, "released: at once");

    eq.select_only(id(0));
    eq.toggle_select(id(1));
    let o = at(&eq, 1);
    send(&mut m, &mut eq, press(o));
    send(&mut m, &mut eq, mv(Point::new(o.x, o.y - 10.0)));
    assert_eq!(held(&m.mode), 0b11, "a group drag holds every dot it drags");
}

/// Part d3, "The drawing caches a change must clear": the overlay layer is cleared when
/// the held set changes (a drag starting or ending, A-15) and when a fade value changes (the
/// mark's, the idle one), and by nothing else of theirs — the bands and dimming layers stay; the
/// fills (`hover_fill`) only for the mark's, whose band fill leaves with it (`graph::fades`);
/// the same display again clears nothing.
#[test]
fn d3_held_and_fades_clear_the_overlay() {
    use crate::graph::{Display, Layers};
    let layers = Layers::default();
    let mut d = Display::default();
    layers.sync(&d);
    let step = |d: &Display, fills: bool, what: &str| {
        let c = layers.sync(d);
        assert!(
            c.overlay && !c.bands && c.hover_fill == fills && !c.dim,
            "{what}: {c:?}"
        );
        assert!(!layers.sync(d).overlay, "{what}: the same display again");
    };
    d.held = 0b1;
    step(&d, false, "a drag starts");
    d.held = 0b11;
    step(&d, false, "a group drag");
    d.held = 0;
    step(&d, false, "the release");
    d.fades.leaving = 0b1;
    d.fades.mark = 0.5;
    step(&d, true, "a mark leaving");
    d.fades.mark = 0.25;
    step(&d, true, "the mark fading");
    d.fades.idle = 0.5;
    step(&d, false, "the idle fade");
}

/// Which look a band takes ([`super::Look::of`]): a selected band, not
/// held, takes the idle fade's value (clamped to 0 … 1) at full mark; a leaving band (not
/// selected) the mark's value while it is above 0 — the selected form until its end
/// ([`super::Fades::leaving`]), the rest form at 0 —; a held band always the full mark.
#[test]
fn d3_looks_by_state() {
    use super::{Fades, Look};
    let fades = Fades {
        leaving: 0b10,
        mark: 0.5,
        idle: 0.25,
    };
    let full = Look {
        mark: 1.0,
        idle: 0.0,
    };
    assert_eq!(Look::FULL, full);
    let idle = |idle: f32| Look { mark: 1.0, idle };
    assert_eq!(Look::of(&fades, 0, true, false), idle(0.25), "selected");
    assert_eq!(Look::of(&fades, 0, true, true), full, "held");
    let half = Look {
        mark: 0.5,
        idle: 0.0,
    };
    assert_eq!(Look::of(&fades, 1, false, false), half, "leaving");
    assert!(fades.leaving(1) && !fades.leaving(0), "band 2 leaving");
    let over = Fades { idle: 2.0, ..fades };
    assert_eq!(Look::of(&over, 0, true, false), idle(1.0), "clamped");
    let ended = Fades { mark: 0.0, ..fades };
    assert!(!ended.leaving(1), "at the mark's end: the rest form");
    assert_eq!(Fades::default().leaving, 0, "at once: none leaving");
    assert_eq!(Fades::default().idle, 0.0, "at once: none idle");
    assert_eq!(theme::PLATE_IDLE_ALPHA, 0.22, "--op-plate-idle");
}

/// The drawn forms (the render feature).
#[cfg(feature = "render")]
mod drawn {
    use sauceeq_dsp::band::{BandId, BandParams, Shape, Slope};

    use crate::backend::{BandSlot, EqSnapshot};
    use crate::graph::draw::nodes;
    use crate::graph::geometry::node_pos;
    use crate::graph::layout::{FreqView, Layout};
    use crate::regions::Regions;
    use crate::scenes::render::{Backend, Rendered, render_in};
    use crate::scenes::{REFERENCE_SIZE, Scene, SceneState, solo_bell_1k};
    use crate::theme::Mode;

    type Rgb = [f64; 3];

    /// The two modes with each mode's expected values.
    const MODES: [Mode; 2] = [Mode::Dark, Mode::Light];

    /// A used Bell slot (not `bell`: the layout guard resolves a call by name in the parent
    /// modules' files, and `graph/mod.rs` has a reference rig's `bell`), 12 dB/oct, Q 1, `enabled` or bypassed.
    fn bell_slot(freq_hz: f64, gain_db: f64, enabled: bool) -> BandSlot {
        let params = BandParams {
            shape: Shape::Bell,
            slope: Slope::DbPerOct(12.0),
            freq_hz,
            gain_db,
            q: 1.0,
            enabled,
        };
        BandSlot {
            used: true,
            params,
            solo: false,
        }
    }

    /// A product scene at the reference window with `bands` in slots 1, 2, … and `selected`
    /// (slot indices), mouse outside.
    fn scene(bands: &[BandSlot], selected: &[u8]) -> Scene {
        let mut snapshot = EqSnapshot::default();
        snapshot.bands[..bands.len()].copy_from_slice(bands);
        let selection = selected.iter().filter_map(|&i| BandId::new(i)).collect();
        Scene {
            id: "dots-d1-probe",
            size: REFERENCE_SIZE,
            scale: 1.0,
            state: SceneState {
                snapshot,
                selection,
                ..SceneState::default()
            },
            demo: None,
            regions: &Regions::PRODUCT,
        }
    }

    /// `scene` without slot `index`'s band (and without it in the selection): its ground.
    fn without(scene: &Scene, index: usize) -> Scene {
        let mut s = scene.clone();
        s.state.snapshot.bands[index].used = false;
        s.state.selection.retain(|b| b.index() != index);
        s
    }

    fn shot(scene: &Scene, mode: Mode) -> Rendered {
        render_in(scene, Backend::TinySkia, mode).expect("render")
    }

    /// The pixel `(dx, dy)` from `c`'s pixel.
    fn px(img: &Rendered, c: (i32, i32), (dx, dy): (i32, i32)) -> Rgb {
        let (x, y) = ((c.0 + dx) as u32, (c.1 + dy) as u32);
        let i = ((y * img.width + x) * 4) as usize;
        [0, 1, 2].map(|k| f64::from(img.rgba[i + k]))
    }

    /// Slot `index`'s node pixel in `scene` (`nodes::centre` on the scene's layout).
    fn centre(scene: &Scene, index: usize) -> (i32, i32) {
        let range = scene.state.snapshot.display_range;
        let layout = Layout::new(scene.size, scene.regions, range, FreqView::full());
        let c = nodes::centre(&scene.state.snapshot.bands[index].params, &layout);
        assert_eq!((c.x.fract(), c.y.fract()), (0.5, 0.5), "a pixel centre");
        (c.x.floor() as i32, c.y.floor() as i32)
    }

    /// α · c + (1 − α) · g a channel, `c` and `g` in levels.
    fn over(c: Rgb, a: f64, g: Rgb) -> Rgb {
        [0, 1, 2].map(|k| a * c[k] + (1.0 - a) * g[k])
    }

    /// Whether the pixel `(dx, dy)` from the node's pixel may hold ink of a one-digit number at
    /// `size` px: its digit box, centred 0.5 px below the node's centre, spans
    /// ± 0.3525 · size rows (rows − 3 … 4 at 10 px, − 4 … 5 at 12 px), and a digit's ink lies
    /// within ± 4 columns. Since d2 the forms' body samples skip these pixels; the number has its
    /// own test (`dot_number_and_hue`).
    pub(super) fn on_number((dx, dy): (i32, i32), size: f64) -> bool {
        let half = 0.3525 * size;
        let (top, bottom) = (0.5 - half, 0.5 + half);
        let row = (f64::from(dy) - 0.5, f64::from(dy) + 0.5);
        dx.abs() <= 4 && row.1 > top && row.0 < bottom
    }

    /// The tolerance of the bypassed tint (α 0.14 / 0.16): ± 1 level, plus 1 for the renderer's 8-bit
    /// opacity and premultiplied channel (each rounded once; tiny-skia), so ± 2.
    const TRANSLUCENT: f64 = 2.0;

    /// The tolerance of a translucent part over the dot knock-out: two
    /// translucent layers, each rounded once by the renderer ([`TRANSLUCENT`]'s one level a
    /// layer; tiny-skia's 8-bit blend rounds up — the knock-out over the plain plot `--c-plot`
    /// itself reads 12 for 11 dark), so ± 3.
    const OVER_KO: f64 = 3.0;

    /// How far the dot knock-out of a rest, bypassed or dimmed dot reaches: its 19 × 19
    /// square's corners, (9.5 − 7.5) · √2 + 7.5 = 10.33 px. A pixel reaching inside it may take the
    /// knock-out's renderer rounding over the plain plot ([`TRANSLUCENT`]).
    const KO_REACH: f64 = 10.33;

    fn assert_near(got: Rgb, want: Rgb, tol: f64, what: &str) {
        let ok = (0..3).all(|k| (got[k] - want[k]).abs() <= tol);
        assert!(ok, "{what}: {got:?}, want {want:?} ± {tol}");
    }

    /// Band 1's pop, the same in both modes.
    const POP_1: Rgb = [91.0, 140.0, 255.0];

    /// Band 1's line tone: dark = its pop, light `#2F5BD8`.
    fn line_1(mode: Mode) -> Rgb {
        match mode {
            Mode::Dark => POP_1,
            Mode::Light => [47.0, 91.0, 216.0],
        }
    }

    /// `--c-plot`.
    fn plot(mode: Mode) -> Rgb {
        match mode {
            Mode::Dark => [11.0; 3],
            Mode::Light => [255.0; 3],
        }
    }

    /// `--c-ring` = `--c-ink`.
    fn ink(mode: Mode) -> Rgb {
        match mode {
            Mode::Dark => [242.0; 3],
            Mode::Light => [29.0, 21.0, 36.0],
        }
    }

    /// The offsets of a 13 × 13 box's upper part that lie wholly beyond `r` px from the centre
    /// (the pixel's nearest point farther than `r`) and at least 3 rows above it: no curve, fill,
    /// number or other band reaches them in these scenes.
    fn beyond(r: f64) -> impl Iterator<Item = (i32, i32)> {
        (-13..=-3).flat_map(move |dy| {
            (-13..=13).map(move |dx| (dx, dy)).filter(move |&(dx, dy)| {
                let near = |d: i32| (f64::from(d.abs()) - 0.5).max(0.0);
                near(dx).hypot(near(dy)) > r
            })
        })
    }

    /// No pixel of `scene` beyond `r` px of slot `index`'s centre (upper part, [`beyond`])
    /// differs from the scene without that band: the dot draws nothing there.
    fn nothing_beyond(scene: &Scene, index: usize, r: f64, mode: Mode, what: &str) {
        let (img, ground) = (shot(scene, mode), shot(&without(scene, index), mode));
        let c = centre(scene, index);
        for d in beyond(r) {
            // The dot knock-out over the plain plot is the plot itself, to the renderer's
            // rounding of one translucent layer.
            let near = |v: i32| (f64::from(v.abs()) - 0.5).max(0.0);
            let tol = match near(d.0).hypot(near(d.1)) < KO_REACH {
                true => TRANSLUCENT,
                false => 1.0,
            };
            assert_near(
                px(&img, c, d),
                px(&ground, c, d),
                tol,
                &format!("{what} {d:?}"),
            );
        }
    }

    /// The rest form — a body 16 × 16, r 6, centred on the node, opaque
    /// `--band-m-line`, no outline, no plate. Band 1 (Bell 1.5 kHz +6 dB) unselected, both modes:
    /// every pixel of the body's 11 × 11 middle is the line tone (± 1); its top edge, 8 px up,
    /// lies on a pixel row's middle (the centre on a pixel centre), so the row − 8 is half covered
    /// where the edge is straight (columns − 1 … 1: 0.5 · line + 0.5 · ground, ± 3 for the edge's
    /// antialiasing) and the row − 9 at columns − 1 … 1, wholly inside the dot knock-out's 19 × 19
    /// square, is the plot at `--op-dot-ko` over the ground (the ground itself on the
    /// plain plot), (± 9, − 9) the ground (± 1); nothing but the dot knock-out (the plot over the
    /// plain plot) beyond 8.83 px (its corners).
    #[test]
    fn dot_rest_form() {
        let s = scene(&[bell_slot(1500.0, 6.0, true)], &[]);
        let c = centre(&s, 0);
        for mode in MODES {
            let (img, ground) = (shot(&s, mode), shot(&without(&s, 0), mode));
            let line = line_1(mode);
            for dy in -5..=5 {
                for dx in (-5..=5).filter(|&dx| !on_number((dx, dy), 10.0)) {
                    assert_near(px(&img, c, (dx, dy)), line, 1.0, &format!("{mode:?} body"));
                }
            }
            for d in [(-1, -8), (0, -8), (1, -8)] {
                let want = over(line, 0.5, px(&ground, c, d));
                assert_near(px(&img, c, d), want, 3.0, &format!("{mode:?} edge {d:?}"));
            }
            for d in [(-1, -9), (0, -9), (1, -9)] {
                let g = over(plot(mode), ko(mode), px(&ground, c, d));
                assert_near(px(&img, c, d), g, 1.0, &format!("{mode:?} knock-out {d:?}"));
            }
            for d in [(-9, -9), (9, -9)] {
                let g = px(&ground, c, d);
                assert_near(px(&img, c, d), g, 1.0, &format!("{mode:?} outside {d:?}"));
            }
            nothing_beyond(&s, 0, 8.83, mode, "rest");
        }
    }

    /// The selected form as revised for d1: band 1 (Bell 1.5 kHz +6 dB) selected, band 2 at rest
    /// 6 px to its right at the same gain (drawn under band 1). **The ring** r 9.25,
    /// 1.5 wide (8.50 … 10.00): the pixels at (± 9, 0) and (0, ± 9) are `--c-ring` = `--c-ink`,
    /// ± 2. **The knockout and the plate:** the pixel at (+ 8, 0) (7.50 … 8.50, between the
    /// 15 px body's side and the ring) is the pop at `--op-plate` over `--c-dot-knockout` =
    /// `--c-plot` — light 0.54 · pop + 0.46 · 255 = (166.44, 192.90, 255.00), dark 0.40 · pop +
    /// 0.60 · 11 = (43.00, 62.60, 108.60) — with band 2's body under it; the same at (− 8, 0) and
    /// (0, − 8). **The body** 15 × 15, r 6: the pixels at (± 7, 0), (± 7, − 1), (0, − 7) (6.50 …
    /// 7.50 out, on its straight sides), (0, − 5) and (0, 6) are the line tone; band 2's body shows at (+ 12, 0), beyond the knockout. **Every mark ≤ 10.00:**
    /// with band 1 alone, nothing beyond 10 px is drawn.
    #[test]
    fn dot_selected_form() {
        let one = scene(&[bell_slot(1500.0, 6.0, true)], &[0]);
        let c = centre(&one, 0);
        let range = one.state.snapshot.display_range;
        let layout = Layout::new(one.size, one.regions, range, FreqView::full());
        // Band 2's node 6 px right of band 1's: the frequency of that column's centre.
        let f2 = layout.freq_of_x(f64::from(c.0) + 6.25);
        let two = scene(
            &[bell_slot(1500.0, 6.0, true), bell_slot(f2, 6.0, true)],
            &[0],
        );
        assert_eq!(centre(&two, 1), (c.0 + 6, c.1), "band 2 six pixels right");
        for mode in MODES {
            let img = shot(&two, mode);
            for d in [(9, 0), (-9, 0), (0, 9), (0, -9)] {
                assert_near(
                    px(&img, c, d),
                    ink(mode),
                    2.0,
                    &format!("{mode:?} ring {d:?}"),
                );
            }
            let plate = match mode {
                Mode::Light => [166.44, 192.90, 255.00],
                Mode::Dark => [43.00, 62.60, 108.60],
            };
            assert_near(
                plate,
                over(POP_1, plate_alpha(mode), plot(mode)),
                0.01,
                "T1",
            );
            for d in [(8, 0), (-8, 0), (0, -8)] {
                assert_near(px(&img, c, d), plate, 1.0, &format!("{mode:?} plate {d:?}"));
            }
            for d in [(-7, 0), (7, 0), (-7, -1), (7, -1), (0, -7), (0, -5), (0, 6)] {
                let what = format!("{mode:?} body {d:?}");
                assert_near(px(&img, c, d), line_1(mode), 1.0, &what);
            }
            let band_2 = theme_line(mode, 1);
            assert_near(px(&img, c, (12, 0)), band_2, 1.0, "band 2's body beside");
            nothing_beyond(&one, 0, 10.0, mode, "selected");
        }
    }

    /// `--op-plate` (0.40 dark, 0.54 light).
    fn plate_alpha(mode: Mode) -> f64 {
        match mode {
            Mode::Dark => 0.40,
            Mode::Light => 0.54,
        }
    }

    /// Slot 1 … 2's line tone (the slot table: dark = the pop; light `#2F5BD8`,
    /// `#B84A00`), by 0-based band index.
    fn theme_line(mode: Mode, index: usize) -> Rgb {
        match (mode, index) {
            (Mode::Dark, 0) => POP_1,
            (Mode::Dark, 1) => [255.0, 138.0, 61.0],
            (Mode::Light, 0) => [47.0, 91.0, 216.0],
            (Mode::Light, 1) => [184.0, 74.0, 0.0],
            _ => unreachable!("slots 1 and 2 only"),
        }
    }

    /// Bypassed — body 16 × 16, r 6, `--band-m-pop` at `--op-dot-bypassed` (0.14 light,
    /// 0.16 dark) over what lies under it. Band 1 (Bell 1.5 kHz +6 dB) bypassed, unselected: the
    /// body's pixels 4 … 6 rows above the centre, columns − 5 … 5 (over the plot only) are 0.14 · pop + 0.86 ·
    /// the knock-out over the ground light, 0.16 · pop + 0.84 · that dark (the knock-out
    /// the plot at `--op-dot-ko`, 0.52 dark, 0 light; ± 1); no outline or plate: nothing but the
    /// dot knock-out (the plot over the plain plot) beyond 8.83 px.
    #[test]
    fn dot_bypassed_form() {
        let s = scene(&[bell_slot(1500.0, 6.0, false)], &[]);
        let c = centre(&s, 0);
        for mode in MODES {
            let a = match mode {
                Mode::Light => 0.14,
                Mode::Dark => 0.16,
            };
            let (img, ground) = (shot(&s, mode), shot(&without(&s, 0), mode));
            for dy in -6..=-4 {
                for dx in -5..=5 {
                    let under = over(plot(mode), ko(mode), px(&ground, c, (dx, dy)));
                    let want = over(POP_1, a, under);
                    let what = format!("{mode:?} tint ({dx}, {dy})");
                    assert_near(px(&img, c, (dx, dy)), want, OVER_KO, &what);
                }
            }
            nothing_beyond(&s, 0, 8.83, mode, "bypassed");
        }
    }

    /// Bypassed and selected — the knockout r 10; the plate at `--op-plate` ×
    /// `--op-dim` (0.54 · 0.38 = 0.2052 light, 0.40 · 0.38 = 0.152 dark) on it; the body 15 × 15,
    /// r 6, `--c-plot` under the bypassed tint; the ring as selected. Band 1 (Bell 1.5 kHz +6 dB)
    /// bypassed and selected: the body at (0, − 5), (± 5, − 5), (± 7, 0), (0, 6) is 0.14 · pop + 0.86 · 255 =
    /// (232.04, 238.90, 255.00) light, 0.16 · pop + 0.84 · 11 = (23.80, 31.64, 50.04) dark; the
    /// plate at (± 8, 0), (0, − 8) is 0.2052 · pop + 0.7948 · 255 = (221.35, 231.40, 255.00) light,
    /// 0.152 · pop + 0.848 · 11 = (23.16, 30.61, 48.09) dark; the ring at (± 9, 0), (0, ± 9) is
    /// `--c-ink` (± 2); nothing beyond 10 px is drawn.
    #[test]
    fn dot_bypassed_and_selected() {
        let s = scene(&[bell_slot(1500.0, 6.0, false)], &[0]);
        let c = centre(&s, 0);
        for mode in MODES {
            let (body, plate) = match mode {
                Mode::Light => ([232.04, 238.90, 255.00], [221.35, 231.40, 255.00]),
                Mode::Dark => ([23.80, 31.64, 50.04], [23.16, 30.61, 48.09]),
            };
            let img = shot(&s, mode);
            for d in [(0, -5), (-5, -5), (5, -5), (-7, 0), (7, 0), (0, 6)] {
                assert_near(
                    px(&img, c, d),
                    body,
                    TRANSLUCENT,
                    &format!("{mode:?} body {d:?}"),
                );
            }
            for d in [(8, 0), (-8, 0), (0, -8)] {
                assert_near(px(&img, c, d), plate, 1.0, &format!("{mode:?} plate {d:?}"));
            }
            for d in [(9, 0), (-9, 0), (0, 9), (0, -9)] {
                assert_near(
                    px(&img, c, d),
                    ink(mode),
                    2.0,
                    &format!("{mode:?} ring {d:?}"),
                );
            }
            nothing_beyond(&s, 0, 10.0, mode, "bypassed and selected");
        }
    }

    /// The dimmed form (A-07): another band soloed — body 16 × 16, r 6,
    /// `--band-m-line` at `--op-dim` 0.38 over what lies under it, no plate, no ring, a selected
    /// dot too; the soloed band's own dot keeps its form. In `solo-bell-1k` (B1 Bell 1 kHz +6 dB
    /// soloed and selected; B2 Bell 200 Hz −4 dB; B3 High Shelf 8 kHz) B2's body pixels 5 … 6 rows
    /// below its centre (away from the 0 dB line and every curve) are 0.38 · line(B2) + 0.62 ·
    /// ground (± 1), the ground the scene without B2; the same with B2 selected too, and the pixel
    /// at (0, + 9), where a selected ring would be, is the ground. B1's dot keeps the selected
    /// form (its ring at (0, − 9) is `--c-ink`, ± 2). The whole plug-in bypassed takes the same
    /// form ([`super::super::draw_in`], `dot_forms_by_state`).
    #[test]
    fn dot_dimmed_form() {
        let soloed = solo_bell_1k();
        let mut both = solo_bell_1k();
        both.state.selection.push(BandId::new(1).expect("band 2"));
        let c = centre(&soloed, 1);
        for mode in MODES {
            let line = theme_line(mode, 1);
            let ground = shot(&without(&soloed, 1), mode);
            for s in [&soloed, &both] {
                let img = shot(s, mode);
                for dy in 5..=6 {
                    for dx in -5..=5 {
                        let under = over(plot(mode), ko(mode), px(&ground, c, (dx, dy)));
                        let want = over(line, 0.38, under);
                        let what = format!("{mode:?} B2 dimmed ({dx}, {dy})");
                        assert_near(px(&img, c, (dx, dy)), want, OVER_KO, &what);
                    }
                }
                let g = px(&ground, c, (0, 9));
                // Light since the light knock-out: (0, 9) lies wholly inside the dimmed dot's
                // knock-out (reach 9.5), the plot at 0.285 over the ground.
                let g = match mode {
                    Mode::Dark => g,
                    Mode::Light => over(plot(mode), ko(mode), g),
                };
                assert_near(px(&img, c, (0, 9)), g, 1.0, &format!("{mode:?} no ring"));
                let b1 = centre(s, 0);
                assert_near(px(&img, b1, (0, -9)), ink(mode), 2.0, "B1 keeps its ring");
            }
        }
    }

    /// The dot's placement: the dot sits where the node map puts it — the drawn
    /// body is centred on `nodes::centre`, which is `node_pos` snapped to the nearest pixel
    /// centre, for a Bell at (f, gain), a Low Shelf at half its gain and a Low Cut on 0 dB: the
    /// body's columns ± 7 on its straight sides (rows ± 2) are its line tone on both sides.
    #[test]
    fn dot_placement_unchanged() {
        let shelf = BandSlot {
            params: BandParams {
                shape: Shape::LowShelf,
                ..bell_slot(300.0, 8.0, true).params
            },
            ..bell_slot(300.0, 8.0, true)
        };
        let cut = BandSlot {
            params: BandParams {
                shape: Shape::LowCut,
                ..bell_slot(150.0, 0.0, true).params
            },
            ..bell_slot(150.0, 0.0, true)
        };
        for slot in [bell_slot(1500.0, 6.0, true), shelf, cut] {
            let s = scene(&[slot], &[]);
            let range = s.state.snapshot.display_range;
            let layout = Layout::new(s.size, s.regions, range, FreqView::full());
            let p = node_pos(&slot.params, &layout);
            let c = centre(&s, 0);
            let snapped = (p.x.floor() as i32, p.y.floor() as i32);
            assert!(
                (c.0 - snapped.0).abs() <= 1 && (c.1 - snapped.1).abs() <= 1,
                "{:?}: centre {c:?} at node_pos {p:?}",
                slot.params.shape
            );
            let img = shot(&s, Mode::Dark);
            let line = theme_line(Mode::Dark, 0);
            for dy in [-2, 2] {
                let (l, r) = (px(&img, c, (-7, dy)), px(&img, c, (7, dy)));
                assert_near(l, line, 1.0, &format!("{:?} left {dy}", slot.params.shape));
                assert_near(r, line, 1.0, &format!("{:?} right {dy}", slot.params.shape));
            }
        }
    }

    /// The drawn marks inside the reach: in every form a single band takes (rest,
    /// selected, bypassed, bypassed and selected; Bell 1.5 kHz +6 dB), both modes, nothing is
    /// drawn wholly beyond 10.24 px of the node's centre (the grab reach's least radius).
    #[test]
    fn marks_inside_the_reach() {
        for (enabled, selected) in [(true, false), (true, true), (false, false), (false, true)] {
            let sel: &[u8] = if selected { &[0] } else { &[] };
            let s = scene(&[bell_slot(1500.0, 6.0, enabled)], sel);
            for mode in MODES {
                let what = format!("enabled {enabled}, selected {selected}");
                nothing_beyond(&s, 0, 10.24, mode, &what);
            }
        }
    }

    // ---- Part d2: the number, the held ring, the layers, the stem. ----

    /// The plot (`draw::display`, no curves) and the overlay layer (`draw::overlay`) of `slots`
    /// with `selected`, `held` and the global bypass flag, at the reference window on the
    /// product layout: the dots and stems alone over their ground, with the held set the app does
    /// not pass yet (the report's "Open issues"). Dark only: `render_element` draws in the dark
    /// palette, and no other render path takes an element (the light palette is the app's, which
    /// takes no held set yet); the light forms are read through the app where it can show them.
    struct Probe {
        bands: crate::graph::draw::Bands,
        held: u32,
        bypassed: bool,
        /// The dots' fade values.
        fades: nodes::Fades,
        /// `None`: the plot's own ground (`draw::display`) and the overlay layer
        /// (`draw::overlay`) in the dark palette. The light palette (d3, [`palette_in`]): the
        /// plot's colour as a flat ground and the dots in that palette, passed to
        /// [`nodes::draw_with`] (the harness's element path draws in the dark palette only, and
        /// no test may switch the thread's).
        light: Option<&'static crate::theme::Palette>,
        /// Flat areas drawn over the plot's ground, under the dots (another
        /// band's fill, a curve's row) — [`fill_ground`].
        under: Vec<(iced::Rectangle, iced::Color)>,
    }

    /// The palette an app in `mode` draws in: `theme::palette()` read right after that app's
    /// view (`SauceApp::view` sets this thread's palette, its first statement); a dark app's view
    /// then puts the dark one back.
    fn palette_in(mode: Mode) -> &'static crate::theme::Palette {
        let read = |mode: Mode| {
            let app = scene(&[], &[]).app().with_mode(mode);
            drop(app.view());
            crate::theme::palette()
        };
        let p = read(mode);
        read(Mode::Dark);
        p
    }

    impl iced::widget::canvas::Program<()> for Probe {
        type State = ();

        fn draw(
            &self,
            _state: &(),
            renderer: &iced::Renderer,
            _theme: &iced::Theme,
            bounds: iced::Rectangle,
            _cursor: iced::mouse::Cursor,
        ) -> Vec<iced::widget::canvas::Geometry> {
            let layout = probe_layout();
            let mut f = iced::widget::canvas::Frame::new(renderer, bounds.size());
            let (bands, marks, bypassed) = (&self.bands, (self.held, self.fades), self.bypassed);
            match self.light {
                None => {
                    crate::graph::draw::display(&mut f, &layout);
                    for (r, c) in &self.under {
                        f.fill_rectangle(r.position(), r.size(), *c);
                    }
                    crate::graph::draw::overlay(&mut f, &layout, bands, marks, bypassed);
                }
                Some(p) => {
                    f.fill_rectangle(iced::Point::ORIGIN, bounds.size(), p.display_bg_mid);
                    for (r, c) in &self.under {
                        f.fill_rectangle(r.position(), r.size(), *c);
                    }
                    f.with_clip(layout.plot(), |f| {
                        nodes::draw_with(f, p, &layout, bands, marks, bypassed);
                    });
                }
            }
            vec![f.into_geometry()]
        }
    }

    /// The probe's layout: the reference window, product regions, 12 dB.
    fn probe_layout() -> Layout {
        let range = crate::backend::DisplayRange::Db12;
        Layout::new(REFERENCE_SIZE, &Regions::PRODUCT, range, FreqView::full())
    }

    /// [`Probe`]'s frame of `slots` (slots 1, 2, …), `selected` and `held` (slot indices), no
    /// fade running, in the dark palette.
    fn probe(
        slots: &[BandSlot],
        selected: &[u8],
        held: &[u8],
        bypassed: bool,
        mode: Mode,
    ) -> Rendered {
        assert_eq!(
            mode,
            Mode::Dark,
            "d2's probe frames draw in the dark palette"
        );
        probe_with(
            slots,
            (selected, held),
            nodes::Fades::default(),
            bypassed,
            mode,
        )
    }

    /// [`Probe`]'s frame of `slots`, `selected` and `held` (slot indices) and `fades`, in `mode`.
    fn probe_with(
        slots: &[BandSlot],
        marks: (&[u8], &[u8]),
        fades: nodes::Fades,
        bypassed: bool,
        mode: Mode,
    ) -> Rendered {
        probe_on(slots, marks, fades, bypassed, mode, Vec::new())
    }

    /// [`probe_with`]'s frame with the flat areas `under` drawn over the plot's ground, under the
    /// dots.
    fn probe_on(
        slots: &[BandSlot],
        (selected, held): (&[u8], &[u8]),
        fades: nodes::Fades,
        bypassed: bool,
        mode: Mode,
        under: Vec<(iced::Rectangle, iced::Color)>,
    ) -> Rendered {
        let mut snapshot = EqSnapshot::default();
        snapshot.bands[..slots.len()].copy_from_slice(slots);
        let mut selection = crate::model::Selection::default();
        for b in selected.iter().filter_map(|&i| BandId::new(i)) {
            selection.toggle(b);
        }
        let bands = crate::graph::draw::Bands::new(&snapshot, &selection);
        let held = held.iter().fold(0, |m, &i| m | 1 << i);
        let p = Probe {
            bands,
            held,
            bypassed,
            fades,
            light: (mode == Mode::Light).then(|| palette_in(Mode::Light)),
            under,
        };
        let full = iced::Length::Fill;
        let root = iced::Element::from(iced::widget::Canvas::new(p).width(full).height(full));
        crate::scenes::render::render_element(root, REFERENCE_SIZE, 1.0, Backend::TinySkia)
            .expect("render")
    }

    /// Slot `index`'s node pixel on [`probe_layout`].
    fn probe_centre(slots: &[BandSlot], index: usize) -> (i32, i32) {
        let c = nodes::centre(&slots[index].params, &probe_layout());
        (c.x.floor() as i32, c.y.floor() as i32)
    }

    /// The modes a [`Probe`] draws in.
    const PROBE_MODES: [Mode; 1] = [Mode::Dark];

    /// `--c-dot-ink-dim`: `--c-ink` dark, `#584F64` light.
    fn dot_ink_dim(mode: Mode) -> Rgb {
        match mode {
            Mode::Dark => [242.0; 3],
            Mode::Light => [88.0, 79.0, 100.0],
        }
    }

    /// How much of `number`'s colour the pixel `d` from `c` holds over its body `body(d)`: the
    /// projection of pixel − body on number − body (0 the body, 1 the number).
    fn coverage(img: &Rendered, c: (i32, i32), body: Rgb, number: Rgb, d: (i32, i32)) -> f64 {
        let p = px(img, c, d);
        let n: f64 = (0..3).map(|k| (number[k] - body[k]).powi(2)).sum();
        let t: f64 = (0..3)
            .map(|k| (p[k] - body[k]) * (number[k] - body[k]))
            .sum();
        t / n
    }

    /// The pixels from the node's that lie wholly inside a body of side `side`, radius 6, by
    /// half a pixel (away from its antialiased edge): where the number is looked for.
    fn inner(side: f64) -> impl Iterator<Item = (i32, i32)> {
        let within = move |(dx, dy): (i32, i32)| {
            let k = side / 2.0 - 6.0;
            let q = (f64::from(dx.abs()) + 0.5 - k, f64::from(dy.abs()) + 0.5 - k);
            q.0.max(0.0).hypot(q.1.max(0.0)) + q.0.max(q.1).min(0.0) - 6.0 <= -0.5
        };
        (-8..=8).flat_map(move |dy| (-8..=8).map(move |dx| (dx, dy)).filter(move |&d| within(d)))
    }

    /// The number on the body `body(d)` of side `side`: its most covered pixel ([`coverage`],
    /// over [`inner`]) holds ≥ 0.7 of `number` and lies on the line from the body to `number`
    /// (± 3 a channel) — the number is drawn in that colour, not another.
    fn number_in(
        img: &Rendered,
        c: (i32, i32),
        (body, side): (&dyn Fn((i32, i32)) -> Rgb, f64),
        number: Rgb,
        what: &str,
    ) {
        let (t, d) = inner(side)
            .map(|d| (coverage(img, c, body(d), number, d), d))
            .fold((f64::MIN, (0, 0)), |a, b| if b.0 > a.0 { b } else { a });
        assert!(
            t >= 0.7,
            "{what}: the number's most covered pixel {d:?} only {t:.2}"
        );
        let want = over(number, t, body(d));
        let what = format!("{what}: number pixel {d:?} at {t:.2}");
        assert_near(px(img, c, d), want, 3.0, &what);
    }

    /// The columns (dx) and rows (dy) of the pixels inside the body ([`inner`]) holding over
    /// over 0.35 of `number`'s colour ([`coverage`]): the number's ink, (columns, rows).
    fn number_ink(
        img: &Rendered,
        c: (i32, i32),
        (body, side): (&dyn Fn((i32, i32)) -> Rgb, f64),
        number: Rgb,
    ) -> ((i32, i32), (i32, i32)) {
        let cells: Vec<(i32, i32)> = inner(side)
            .filter(|&d| coverage(img, c, body(d), number, d) > 0.35)
            .collect();
        let span = |v: Vec<i32>| {
            let lo = v.iter().copied().min().unwrap_or(99);
            (lo, v.iter().copied().max().unwrap_or(-99))
        };
        (
            span(cells.iter().map(|d| d.0).collect()),
            span(cells.iter().map(|d| d.1).collect()),
        )
    }

    /// The dot's number drawn (with the number lines of every form): band 1 (Bell
    /// 1.5 kHz +4 dB) carries "1" in each form, both modes — at rest 10 px in `--band-1-on` =
    /// `--c-plot` (11 dark, 255 light) on the line tone; selected and held 12 px in `--band-1-on`;
    /// bypassed 10 px and bypassed and selected 12 px in `--band-1-line`, on the tint (0.16 dark,
    /// 0.14 light over the ground; on the plot-coloured body); dimmed (the whole plug-in bypassed)
    /// 10 px in `--c-dot-ink-dim` (242 dark, (88, 79, 100) light) on the line at 0.38
    /// over the dot knock-out over the ground.
    /// **Its place:** the digit box (0 … 705 units) centred 0.5 px below the node's centre covers
    /// rows − 3 … 4 by over 0.35 at both sizes (10 px: − 3.03 … 4.03, rows − 3 and 4 by 0.475 and
    /// 0.525; 12 px: − 3.73 … 4.73, rows − 4 and 5 by 0.23 only), so the rows "1" inks by over
    /// 0.35 are exactly − 3 … 4 — centred on the node's y instead they would be − 3 … 3 at 10 px
    /// and − 4 … 4 at 12 px; its ink's columns lie symmetric about the node's column (± 1, the
    /// pixel's half on each side). Band 21 at rest (slot 5, `--band-5-line`
    /// dark (255, 210, 63), light (138, 99, 0)) carries "21" inside its body.
    #[test]
    fn dot_number_drawn() {
        let slot = bell_slot(1500.0, 4.0, true);
        let off = bell_slot(1500.0, 4.0, false);
        let c = probe_centre(&[slot], 0);
        for mode in PROBE_MODES {
            let ground = probe(&[], &[], &[], false, mode);
            let g = |d: (i32, i32)| px(&ground, c, d);
            let (line, on) = (line_1(mode), plot(mode));
            let a = match mode {
                Mode::Dark => 0.16,
                Mode::Light => 0.14,
            };
            // The body under the number: 0 the line tone, 1 the tint over the knock-out over the
            // ground, 2 the tint over the plot colour, 3 the line at 0.38 over the knock-out over
            // the ground (the plot itself over the plain plot).
            let k = move |d| over(on, ko(mode), g(d));
            let body_of = |k_: u8| -> Box<dyn Fn((i32, i32)) -> Rgb + '_> {
                match k_ {
                    0 => Box::new(move |_| line),
                    1 => Box::new(move |d| over(POP_1, a, k(d))),
                    2 => Box::new(move |_| over(POP_1, a, plot(mode))),
                    _ => Box::new(move |d| over(line, 0.38, k(d))),
                }
            };
            type Case<'a> = (
                &'a str,
                &'a [BandSlot],
                &'a [u8],
                &'a [u8],
                bool,
                f64,
                u8,
                Rgb,
            );
            let cases: [Case; 7] = [
                ("rest", &[slot], &[], &[], false, 10.0, 0, on),
                ("selected", &[slot], &[0], &[], false, 12.0, 0, on),
                ("held", &[slot], &[0], &[0], false, 12.0, 0, on),
                ("bypassed", &[off], &[], &[], false, 10.0, 1, line),
                (
                    "bypassed and selected",
                    &[off],
                    &[0],
                    &[],
                    false,
                    12.0,
                    2,
                    line,
                ),
                (
                    "bypassed and held",
                    &[off],
                    &[0],
                    &[0],
                    false,
                    12.0,
                    2,
                    line,
                ),
                (
                    "dimmed",
                    &[slot],
                    &[0],
                    &[],
                    true,
                    10.0,
                    3,
                    dot_ink_dim(mode),
                ),
            ];
            for (what, slots, sel, held, bypassed, size, kind, number) in cases {
                let img = probe(slots, sel, held, bypassed, mode);
                let what = format!("{mode:?} {what}");
                let body = body_of(kind);
                let side = if size == 10.0 { 16.0 } else { 15.0 };
                number_in(&img, c, (&body, side), number, &what);
                let ((x0, x1), rows) = number_ink(&img, c, (&body, side), number);
                assert_eq!(rows, (-3, 4), "{what}: the rows \"1\" inks ({size} px)");
                assert!(
                    (x0 + x1).abs() <= 1,
                    "{what}: ink columns {x0} … {x1} about the node's"
                );
            }
            let mut b21 = [BandSlot::default(); 21];
            b21[20] = bell_slot(1500.0, 4.0, true);
            let img = probe(&b21, &[], &[], false, mode);
            let slot_5 = match mode {
                Mode::Dark => [255.0, 210.0, 63.0],
                Mode::Light => [138.0, 99.0, 0.0],
            };
            for d in [(-7, 0), (7, 0), (0, -6), (0, 6)] {
                assert_near(
                    px(&img, c, d),
                    slot_5,
                    1.0,
                    &format!("{mode:?} band 21's body {d:?}"),
                );
            }
            let body21 = |_| slot_5;
            number_in(&img, c, (&body21, 16.0), on, &format!("{mode:?} \"21\""));
            let ((x0, x1), _) = number_ink(&img, c, (&body21, 16.0), on);
            assert!(
                x0 >= -6 && x1 <= 6 && x1 - x0 >= 6,
                "{mode:?} \"21\" ink {x0} … {x1}"
            );
        }
    }

    /// The dot's hue, drawn through the app in both modes: bands 1 … 24 at rest (Bells at +4 dB,
    /// 20 Hz × 1000^(k / 24)), each body's pixel at (− 7, 0) is its slot's line tone, slot m =
    /// ((n − 1) mod 8) + 1 (dark `#5B8CFF`, `#FF8A3D`, `#2FD27A`, `#B07CFF`, `#FFD23F`,
    /// `#2BD5E6`, `#FF5C64`, `#B6EE3C`; light `#2F5BD8`, `#B84A00`, `#127A40`, `#7A3CE0`,
    /// `#8A6300`, `#00748A`, `#C42B3A`, `#4C7800`), ± 1 — bands 9 … 24 repeat 1 … 8 with no tier;
    /// and each carries its number in `--band-m-on` = `--c-plot` (11 dark, 255 light).
    #[test]
    fn dot_hue_by_slot() {
        const DARK_LINES: [u32; 8] = [
            0x5B8CFF, 0xFF8A3D, 0x2FD27A, 0xB07CFF, 0xFFD23F, 0x2BD5E6, 0xFF5C64, 0xB6EE3C,
        ];
        const LIGHT_LINES: [u32; 8] = [
            0x2F5BD8, 0xB84A00, 0x127A40, 0x7A3CE0, 0x8A6300, 0x00748A, 0xC42B3A, 0x4C7800,
        ];
        let slots: Vec<BandSlot> = (0..24)
            .map(|k| bell_slot(20.0 * 1000f64.powf(f64::from(k) / 24.0), 4.0, true))
            .collect();
        let s = scene(&slots, &[]);
        for mode in MODES {
            let img = shot(&s, mode);
            let lines = match mode {
                Mode::Dark => DARK_LINES,
                Mode::Light => LIGHT_LINES,
            };
            for n in 1..=24 {
                let v = lines[(n - 1) % 8];
                let want = [v >> 16, v >> 8 & 0xFF, v & 0xFF].map(f64::from);
                let c = centre(&s, n - 1);
                assert_near(
                    px(&img, c, (-7, 0)),
                    want,
                    1.0,
                    &format!("{mode:?} band {n}"),
                );
                let body = |_| want;
                number_in(&img, c, (&body, 16.0), plot(mode), &format!("{mode:?} {n}"));
            }
        }
    }

    /// The held form (A-15): band 1 (Bell 1.5 kHz +4 dB) held — the ring
    /// closes in to r 8.0, 1.0 wide (7.50 … 8.50): the pixels at (± 8, 0), (0, − 8), (0, 8) are
    /// `--c-ink` (± 3); the plate shows outside it — at (± 9, 0) and (0, − 9) (8.50 … 9.50) the
    /// pop at `--op-plate` over the knockout: light (166.44, 192.90, 255.00), dark (43.00, 62.60,
    /// 108.60) (± 1, revision 5 T1's composite); the 15 px body at (± 7, 0) and (0, − 7) is the
    /// line tone; nothing beyond 10 px is drawn. **Every dot of a group drag:** bands 1 and 2
    /// (3 kHz) held together, both take it (band 2's ring at (8, 0) `--c-ink`). **Held while
    /// bypassed**: the ring the same; the plate at 0.2052 light / 0.152 dark: light
    /// (221.35, 231.40, 255.00), dark (23.16, 30.61, 48.09). **At a limit** (10 Hz, the plot's
    /// left edge) and **a shelf at half gain** (Low Shelf 300 Hz +8 dB, its dot at +4): the ring
    /// at (8, 0) is `--c-ink`.
    #[test]
    fn dot_held_form() {
        let one = bell_slot(1500.0, 4.0, true);
        let two = bell_slot(3000.0, 4.0, true);
        let c = probe_centre(&[one], 0);
        for mode in PROBE_MODES {
            let img = probe(&[one], &[0], &[0], false, mode);
            let ground = probe(&[], &[], &[], false, mode);
            for d in [(8, 0), (-8, 0), (0, -8), (0, 8)] {
                assert_near(
                    px(&img, c, d),
                    ink(mode),
                    3.0,
                    &format!("{mode:?} held ring {d:?}"),
                );
            }
            let plate = match mode {
                Mode::Light => [166.44, 192.90, 255.00],
                Mode::Dark => [43.00, 62.60, 108.60],
            };
            for d in [(9, 0), (-9, 0), (0, -9)] {
                assert_near(px(&img, c, d), plate, 1.0, &format!("{mode:?} plate {d:?}"));
            }
            for d in [(7, 0), (-7, 0), (0, -7)] {
                assert_near(
                    px(&img, c, d),
                    line_1(mode),
                    1.0,
                    &format!("{mode:?} body {d:?}"),
                );
            }
            for d in beyond(10.0) {
                let what = format!("{mode:?} beyond {d:?}");
                assert_near(px(&img, c, d), px(&ground, c, d), 1.0, &what);
            }
            let group = probe(&[one, two], &[0, 1], &[0, 1], false, mode);
            let c2 = probe_centre(&[one, two], 1);
            assert_near(px(&group, c, (8, 0)), ink(mode), 3.0, "group: band 1");
            assert_near(px(&group, c2, (8, 0)), ink(mode), 3.0, "group: band 2");
            let off = bell_slot(1500.0, 4.0, false);
            let img = probe(&[off], &[0], &[0], false, mode);
            assert_near(
                px(&img, c, (8, 0)),
                ink(mode),
                3.0,
                "held while bypassed: ring",
            );
            let dimmed = match mode {
                Mode::Light => [221.35, 231.40, 255.00],
                Mode::Dark => [23.16, 30.61, 48.09],
            };
            assert_near(
                px(&img, c, (9, 0)),
                dimmed,
                1.0,
                "held while bypassed: plate",
            );
            let limit = bell_slot(10.0, 4.0, true);
            let shelf = BandSlot {
                params: BandParams {
                    shape: Shape::LowShelf,
                    ..bell_slot(300.0, 8.0, true).params
                },
                ..bell_slot(300.0, 8.0, true)
            };
            for s in [limit, shelf] {
                let img = probe(&[s], &[0], &[0], false, mode);
                let at = probe_centre(&[s], 0);
                let what = format!("{mode:?} {:?} {} Hz held", s.params.shape, s.params.freq_hz);
                assert_near(px(&img, at, (8, 0)), ink(mode), 3.0, &what);
            }
        }
    }

    /// The dot layers (L9, L11a, L11b): **band order inside a class** — bands 1
    /// and 2 at rest, band 2 six pixels right of band 1: band 2 lies on top, its body at band 1's
    /// (1, − 6) (± 1); **a dot's parts stack with it** — band 1's number lies under band 2's
    /// body: band 1's pixels (− 1 … 1, − 2 … 3), where its "1" inks, are band 2's line tone
    /// (± 1); **held over unselected** — band 1 held (not selected) lies over band 2: its held
    /// ring at (8, 0) is `--c-ink`; **a dimmed dot keeps its band order** — band 1 soloed, band 2
    /// dimmed by it lies over band 1: at band 1's (1, − 6), band 2's line at 0.38 over its dot
    /// knock-out (the plot at `--op-dot-ko`) over band 1's line (± 1); **the stems under every dot** — a Notch at 1 kHz (its stem from 0 dB to the
    /// plot's bottom) under a Bell at 1 kHz −6 dB: the Bell's body over the stem's columns
    /// (− 1, − 6), (0, − 6) is the Bell's line tone (± 1).
    #[test]
    fn dot_layers_in_band_order() {
        let one = bell_slot(1500.0, 4.0, true);
        let c = probe_centre(&[one], 0);
        let f2 = probe_layout().freq_of_x(f64::from(c.0) + 6.25);
        let two = bell_slot(f2, 4.0, true);
        assert_eq!(
            probe_centre(&[one, two], 1),
            (c.0 + 6, c.1),
            "band 2 six pixels right"
        );
        for mode in PROBE_MODES {
            let (l1, l2) = (theme_line(mode, 0), theme_line(mode, 1));
            let img = probe(&[one, two], &[], &[], false, mode);
            assert_near(px(&img, c, (1, -6)), l2, 1.0, "band 2 over band 1");
            for dy in -2..=3 {
                for dx in -1..=1 {
                    let what = format!("{mode:?} band 1's number under band 2 ({dx}, {dy})");
                    assert_near(px(&img, c, (dx, dy)), l2, 1.0, &what);
                }
            }
            let img = probe(&[one, two], &[], &[0], false, mode);
            assert_near(
                px(&img, c, (8, 0)),
                ink(mode),
                3.0,
                "held band 1 over band 2",
            );
            let soloed = BandSlot { solo: true, ..one };
            let img = probe(&[soloed, two], &[], &[], false, mode);
            // Band 2's knock-out lies under its dimmed body, over band 1's.
            let want = over(l2, 0.38, over(plot(mode), ko(mode), l1));
            assert_near(px(&img, c, (1, -6)), want, 1.0, "dimmed band 2 over band 1");
            let notch = BandSlot {
                params: BandParams {
                    shape: Shape::Notch,
                    ..bell_slot(1000.0, 0.0, true).params
                },
                ..bell_slot(1000.0, 0.0, true)
            };
            let bell = bell_slot(1000.0, -6.0, true);
            let img = probe(&[notch, bell], &[], &[], false, mode);
            let b = probe_centre(&[notch, bell], 1);
            for d in [(-1, -6), (0, -6)] {
                let what = format!("{mode:?} the Bell over the Notch's stem {d:?}");
                assert_near(px(&img, b, d), l2, 1.0, &what);
            }
        }
    }

    /// Band 2's pop, the same in both modes (the slot table; dark line = the pop).
    const POP_2: Rgb = [255.0, 138.0, 61.0];

    /// The selected dot on top (L11b): **the
    /// selected dot is drawn above every dot it overlaps**, on the product, both modes, both
    /// orders of creation. Two Bells +4 dB, the right one's node 6 px right of the left one's
    /// (same row); the left one selected — first slot 1 (created first: band order alone would
    /// put it under slot 2), then slot 2 (created second). The selected dot's ring (r 9.25,
    /// 1.5 px) at its (6, − 7) — 9.22 px out, inside the other dot's body at its (0, − 7) — is
    /// `--c-ring` = `--c-ink` (± 3), and its plate at (8, 0) — at the other dot's (2, 0) — is
    /// `--op-plate` of its pop over `--c-dot-knockout` = `--c-plot` (dark 0.40 · pop + 0.60 · 11,
    /// light 0.54 · pop + 0.46 · 255; ± 1). The control: with nothing selected the same pixel
    /// (6, − 7) is slot 2's body, its line tone (± 1) — the pixel tells the two orders apart.
    #[test]
    fn selected_above() {
        let left = bell_slot(1500.0, 4.0, true);
        let s = scene(&[left], &[]);
        let c = centre(&s, 0);
        let range = s.state.snapshot.display_range;
        let layout = Layout::new(s.size, s.regions, range, FreqView::full());
        let right = bell_slot(layout.freq_of_x(f64::from(c.0) + 6.25), 4.0, true);
        assert_eq!(
            centre(&scene(&[left, right], &[]), 1),
            (c.0 + 6, c.1),
            "the right dot six pixels right"
        );
        for mode in MODES {
            let rest = shot(&scene(&[left, right], &[]), mode);
            let what = format!("{mode:?} nothing selected: slot 2 on top");
            assert_near(px(&rest, c, (6, -7)), theme_line(mode, 1), 1.0, &what);
            // (slots, the selected slot, its pop): the left dot is slot 1, then slot 2.
            let orders: [([BandSlot; 2], u8, Rgb); 2] =
                [([left, right], 0, POP_1), ([right, left], 1, POP_2)];
            for (slots, selected, pop) in orders {
                let s = scene(&slots, &[selected]);
                assert_eq!(
                    centre(&s, usize::from(selected)),
                    c,
                    "the selected dot left"
                );
                let img = shot(&s, mode);
                let what = format!("{mode:?} slot {} selected: its ring on top", selected + 1);
                assert_near(px(&img, c, (6, -7)), ink(mode), 3.0, &what);
                let plate = over(pop, plate_alpha(mode), plot(mode));
                let what = format!("{mode:?} slot {} selected: its plate on top", selected + 1);
                assert_near(px(&img, c, (8, 0)), plate, 1.0, &what);
            }
        }
    }

    /// A Low Cut at 1 kHz, 12 dB/oct, Q 0.5: its node on 0 dB, its curve at f at −6 dB, so a
    /// stem of ≈ 6 dB runs down from the node.
    fn cut_slot(enabled: bool) -> BandSlot {
        BandSlot {
            params: BandParams {
                shape: Shape::LowCut,
                q: 0.5,
                ..bell_slot(1000.0, 0.0, enabled).params
            },
            ..bell_slot(1000.0, 0.0, enabled)
        }
    }

    /// `--op-stem` (0.75 light, 0.63 dark).
    fn op_stem(mode: Mode) -> f64 {
        match mode {
            Mode::Dark => 0.63,
            Mode::Light => 0.75,
        }
    }

    /// The stem — 2 px (columns c − 1 and c of the node's column c), `--band-m-line` at
    /// `--op-stem` (0.75 light, 0.63 dark), round caps; its top end under its dot. A Low Cut
    /// ([`cut_slot`], band 1) at rest, both modes, against the plot without it: at every row 11
    /// … 40 below the node's centre (clear of the selected form's r 10 knockout) the columns − 1
    /// and 0 are the line tone at `--op-stem` over the ground (± 2, [`TRANSLUCENT`]) and the
    /// columns − 2 and + 1 the ground (± 1); its last row (`stem_rect`'s,
    /// the stem's end) is the round cap's — each of its two pixels covered π/4 (a quarter disc of
    /// r 1 in it): the line at 0.785 · `--op-stem` over the ground (± 6, the rasteriser's coverage
    /// of a curved edge inside a pixel, ≈ 0.04; a square cap would give the full opacity). **Unchanged when selected or held** (board 03): rows 11 … 40 the same.
    #[test]
    fn dot_stem() {
        let cut = cut_slot(true);
        let c = probe_centre(&[cut], 0);
        let r = nodes::stem_rect(&cut.params, &probe_layout()).expect("a stem");
        let last = (r.y + r.height) as i32 - 1 - c.1;
        assert!(last > 60, "a long stem ({last} rows)");
        for mode in PROBE_MODES {
            let ground = probe(&[], &[], &[], false, mode);
            let line = line_1(mode);
            for (sel, held) in [
                (&[][..], &[][..]),
                (&[0][..], &[][..]),
                (&[0][..], &[0][..]),
            ] {
                let img = probe(&[cut], sel, held, false, mode);
                for dy in 11..=40 {
                    for dx in [-1, 0] {
                        let want = over(line, op_stem(mode), px(&ground, c, (dx, dy)));
                        let what = format!("{mode:?} {sel:?} {held:?} stem ({dx}, {dy})");
                        assert_near(px(&img, c, (dx, dy)), want, TRANSLUCENT, &what);
                    }
                    for dx in [-2, 1] {
                        let what = format!("{mode:?} beside the stem ({dx}, {dy})");
                        assert_near(px(&img, c, (dx, dy)), px(&ground, c, (dx, dy)), 1.0, &what);
                    }
                }
            }
            let img = probe(&[cut], &[], &[], false, mode);
            for dx in [-1, 0] {
                let a = std::f64::consts::FRAC_PI_4 * op_stem(mode);
                let want = over(line, a, px(&ground, c, (dx, last)));
                assert_near(
                    px(&img, c, (dx, last)),
                    want,
                    6.0,
                    &format!("{mode:?} round cap {dx}"),
                );
            }
        }
    }

    /// The stem's other states, against the plot without it (columns − 1 and 0, ± 2 —
    /// [`TRANSLUCENT`]). **Bypassed:** `--band-m-line` at `--op-dim` 0.38, dashed
    /// `--dash-bypassed` 5 on, 4 off from the node's centre, each dash with the stem's round caps
    /// (on 9k − 1 … 9k + 6 px along the stem, off 9k + 6 … 9k + 8): a Low Cut at 1 kHz whose Q a
    /// drag raised (Q 2, its node above 0 dB), bypassed — its curve drawn flat (`BandResponse`),
    /// so its stem runs down to 0 dB: rows 10 … 13 and 19 … 22 below the centre are the line at
    /// 0.38 over the ground, rows 16 and 25 the ground. **Another band soloed** (a Bell at 3 kHz):
    /// at 0.38, solid — rows 10 … 30 of [`cut_slot`]'s stem the line at 0.38. **The whole plug-in
    /// bypassed:** at `--op-stem`, as at rest (the group's opacity over it is the bypass tests').
    #[test]
    fn dot_stem_states() {
        let raised = BandSlot {
            params: BandParams {
                q: 2.0,
                ..cut_slot(false).params
            },
            ..cut_slot(false)
        };
        let r = nodes::stem_rect(&raised.params, &probe_layout()).expect("a raised cut's stem");
        let cr = probe_centre(&[raised], 0);
        assert!(
            r.y >= cr.1 as f32 && r.height > 30.0,
            "down from the node: {r:?}"
        );
        let c = probe_centre(&[cut_slot(true)], 0);
        for mode in PROBE_MODES {
            let line = line_1(mode);
            let ground = probe(&[], &[], &[], false, mode);
            let at = |img: &Rendered, c: (i32, i32), a: f64, rows: &[i32], what: &str| {
                for &dy in rows {
                    for dx in [-1, 0] {
                        let want = over(line, a, px(&ground, c, (dx, dy)));
                        let what = format!("{mode:?} {what} ({dx}, {dy})");
                        assert_near(px(img, c, (dx, dy)), want, TRANSLUCENT, &what);
                    }
                }
            };
            let img = probe(&[raised], &[], &[], false, mode);
            at(&img, cr, 0.38, &[10, 11, 12, 13, 19, 20, 21, 22], "dash");
            at(&img, cr, 0.0, &[16, 25], "gap");
            let soloed = BandSlot {
                solo: true,
                ..bell_slot(3000.0, 4.0, true)
            };
            let solo_ground = probe(&[BandSlot::default(), soloed], &[], &[], false, mode);
            let img = probe(&[cut_slot(true), soloed], &[], &[], false, mode);
            for dy in 10..=30 {
                for dx in [-1, 0] {
                    let want = over(line, 0.38, px(&solo_ground, c, (dx, dy)));
                    let what = format!("{mode:?} dimmed by a solo ({dx}, {dy})");
                    assert_near(px(&img, c, (dx, dy)), want, TRANSLUCENT, &what);
                }
            }
            let img = probe(&[cut_slot(true)], &[], &[], true, mode);
            let rows: Vec<i32> = (10..=30).collect();
            at(&img, c, op_stem(mode), &rows, "global bypass");
        }
    }

    /// The dimmed form under the whole plug-in's bypass, through the app, both modes
    /// ("the dots take the dimmed
    /// form", no veil over the dot): in `bypassed-set5` (SET5, 12 dB, the plug-in bypassed) B2's
    /// dot (Bell 120 Hz +3 dB) takes the dimmed form **over** the display's dimming — at its body
    /// pixels 5 … 6 rows above its centre, columns − 5 … 5 (clear of its number, above its curve
    /// and the summed curve and fill), 0.38 · line(B2) + 0.62 · what lies under it (± 2), the
    /// ground the same bypassed frame without B2 (the dimmed display); its number "2" at full
    /// strength in `--c-dot-ink-dim` (242 dark, (88, 79, 100) light): the number's
    /// most covered pixel over that body ([`coverage`] over [`inner`] of the 16 px body) holds
    /// ≥ 0.95 of it and is `--c-dot-ink-dim` (± 3). Under the dimming (the build the built audit graded) the body was 0.5
    /// black over that and the number ≈ 88 dark: both fail. With Bypass off the same body pixels
    /// are B2's rest body, its line tone (± 1). That the frame after the flag clears is the frame
    /// before it, bit for bit, through one app's caches, is the bypass smoke test's
    /// (`smoke_tests::bypass_view`).
    #[test]
    fn global_bypass_dims_the_dots_through_the_app() {
        let on = crate::scenes::bypassed_set5();
        let mut off = on.clone();
        off.state.snapshot.output.bypass = false;
        let c = centre(&on, 1);
        for mode in MODES {
            let ground = shot(&without(&on, 1), mode);
            let (img, rest) = (shot(&on, mode), shot(&off, mode));
            let line = theme_line(mode, 1);
            for dy in -6..=-5 {
                for dx in -5..=5 {
                    let under = over(plot(mode), ko(mode), px(&ground, c, (dx, dy)));
                    let want = over(line, 0.38, under);
                    let what = format!("{mode:?} B2 dimmed over the bypass dimming ({dx}, {dy})");
                    assert_near(px(&img, c, (dx, dy)), want, OVER_KO, &what);
                    let what = format!("{mode:?} B2 at rest, Bypass off ({dx}, {dy})");
                    assert_near(px(&rest, c, (dx, dy)), line, 1.0, &what);
                }
            }
            let body = |d| over(line, 0.38, over(plot(mode), ko(mode), px(&ground, c, d)));
            let number = dot_ink_dim(mode);
            let (t, d) = inner(16.0)
                .map(|d| (coverage(&img, c, body(d), number, d), d))
                .fold((f64::MIN, (0, 0)), |a, b| if b.0 > a.0 { b } else { a });
            assert!(
                t >= 0.95,
                "{mode:?} B2's number at full strength: its most covered pixel {d:?} only {t:.2}"
            );
            let what = format!("{mode:?} B2's number pixel {d:?}");
            assert_near(px(&img, c, d), number, 3.0, &what);
        }
    }

    // ---- Part k1 (b, c, d): the dot knock-out, the dimmed number's ink. ----

    /// `--op-dot-ko`: 0.52 dark, 0.285 light.
    fn ko(mode: Mode) -> f64 {
        match mode {
            Mode::Dark => 0.52,
            Mode::Light => 0.285,
        }
    }

    /// The k1 tests' ground: another band's selected fill — band 2's pop at the palette's
    /// `--op-fill-selected` — over the whole plot, as one flat area (no curve or grid line in it).
    fn fill_ground(mode: Mode) -> Vec<(iced::Rectangle, iced::Color)> {
        let p = palette_in(mode);
        let fill = iced::Color {
            a: p.fill_selected,
            ..p.band_pop(1)
        };
        vec![(probe_layout().plot(), fill)]
    }

    /// [`Probe`]'s frames over [`fill_ground`]: `slots` with `selected`, at the pointer-away fade
    /// `t`, and the fill alone (the ground).
    fn over_fill(slots: &[BandSlot], selected: &[u8], t: f32, mode: Mode) -> (Rendered, Rendered) {
        let fades = Fades {
            leaving: 0,
            mark: 0.0,
            idle: t,
        };
        let img = probe_on(
            slots,
            (selected, &[]),
            fades,
            false,
            mode,
            fill_ground(mode),
        );
        let none = Fades::default();
        let ground = probe_on(&[], (&[], &[]), none, false, mode, fill_ground(mode));
        (img, ground)
    }

    /// The knock-out's two samples on the row of a rest, bypassed or dimmed dot over the ground:
    /// (+ 9, 0) — wholly inside the reach 8.5 … 9.5 of the 19 × 19 square — the plot at
    /// `--op-dot-ko` over the ground; (+ 11, 0) the ground (± 1).
    fn knockout_at(img: &Rendered, ground: &Rendered, c: (i32, i32), mode: Mode, what: &str) {
        let g = |d| px(ground, c, d);
        let want = over(plot(mode), ko(mode), g((9, 0)));
        assert_near(
            px(img, c, (9, 0)),
            want,
            1.0,
            &format!("{mode:?} {what} (9, 0)"),
        );
        let what = format!("{mode:?} {what} (11, 0)");
        assert_near(px(img, c, (11, 0)), g((11, 0)), 1.0, &what);
    }

    /// A selected dot's knock-out at the pointer-away fade `t`: at (+ 11, 0) — 10.5 … 11.5 out,
    /// inside the idle knock-out's disc r 11.5, outside the full knockout's r 10 — the plot at
    /// `--op-dot-ko` · `t` over the ground (± 2).
    fn away_knockout_at(img: &Rendered, ground: &Rendered, c: (i32, i32), t: f32, mode: Mode) {
        let want = over(plot(mode), ko(mode) * f64::from(t), px(ground, c, (11, 0)));
        let what = format!("{mode:?} t {t}: (11, 0)");
        assert_near(px(img, c, (11, 0)), want, 2.0, &what);
    }

    /// The rest form's knock-out (K1): a rest dot (band 1, Bell 1.5 kHz +6 dB) over another band's
    /// selected fill ([`fill_ground`]), both modes: (+ 9, 0) the plot at `--op-dot-ko` over the
    /// fill, (+ 11, 0) the fill ([`knockout_at`]; light: (+ 9, 0) **(255, 226, 208)**,
    /// the plot at 0.285 over the fill (255, 215, 189), (+ 11, 0) the fill); the body's (− 5, − 5)
    /// `--band-1-line` (± 1).
    #[test]
    fn dot_knockout() {
        let one = bell_slot(1500.0, 6.0, true);
        let c = probe_centre(&[one], 0);
        for mode in MODES {
            let (img, ground) = over_fill(&[one], &[], 0.0, mode);
            knockout_at(&img, &ground, c, mode, "rest");
            if mode == Mode::Light {
                let fill = [255.0, 215.0, 189.0];
                assert_near(px(&ground, c, (11, 0)), fill, 1.0, "light fill");
                let what = "light knock-out (9, 0)";
                assert_near(px(&img, c, (9, 0)), [255.0, 226.0, 208.0], 1.0, what);
            }
            let what = format!("{mode:?} body (-5, -5)");
            assert_near(px(&img, c, (-5, -5)), line_1(mode), 1.0, &what);
        }
    }

    /// The rest form's knock-out over the curve (K13), both modes: the summed curve
    /// (`--c-ink`, one row) run horizontally through a rest dot's row: at (+ 9, 0) the curve's
    /// pixel is the plot at `--op-dot-ko` over it — `#7A7A7A` dark, `#5D5862` light (row 15's
    /// masked curve); at (+ 11, 0) `--c-ink` (± 1).
    #[test]
    fn dot_knockout_masks_the_curve() {
        let one = bell_slot(1500.0, 6.0, true);
        let c = probe_centre(&[one], 0);
        let plot_area = probe_layout().plot();
        let row = iced::Rectangle {
            y: c.1 as f32,
            height: 1.0,
            ..plot_area
        };
        for mode in MODES {
            let under = vec![(row, palette_in(mode).sum_curve)];
            let img = probe_on(&[one], (&[], &[]), Fades::default(), false, mode, under);
            let masked = match mode {
                Mode::Dark => [122.0; 3],
                Mode::Light => [93.0, 88.0, 98.0],
            };
            let what = format!("{mode:?} the masked curve");
            assert_near(px(&img, c, (9, 0)), masked, 1.0, &what);
            let what = format!("{mode:?} the curve, --c-ink");
            assert_near(px(&img, c, (11, 0)), ink(mode), 1.0, &what);
        }
    }

    /// Two rest dots, band 2 (14 px right of band 1, drawn
    /// after it) with its knock-out over band 1's body, both modes: band 1's body pixel (+ 5, 0)
    /// — band 2's (− 9, 0), wholly inside band 2's knock-out and outside its body, clear of band
    /// 1's number — is the plot at `--op-dot-ko` over `--band-1-line` (light **(106, 138, 227)**,
    /// the plot at 0.285 over `#2F5BD8`); band 2's
    /// body pixels (− 5, ± 5) of it are `--band-2-line`: band 1's knock-out lies under band 2 (± 1).
    #[test]
    fn dot_knockout_order() {
        let one = bell_slot(1500.0, 6.0, true);
        let c = probe_centre(&[one], 0);
        let two = bell_slot(probe_layout().freq_of_x(f64::from(c.0) + 14.25), 6.0, true);
        let pair = [one, two];
        assert_eq!(
            probe_centre(&pair, 1),
            (c.0 + 14, c.1),
            "band 2 14 px right"
        );
        for mode in MODES {
            let img = probe_with(&pair, (&[], &[]), Fades::default(), false, mode);
            let want = over(plot(mode), ko(mode), line_1(mode));
            let what = format!("{mode:?} band 1 under band 2's knock-out");
            assert_near(px(&img, c, (5, 0)), want, 1.0, &what);
            if mode == Mode::Light {
                let what = "light band 1 under band 2's knock-out, the figure";
                assert_near(px(&img, c, (5, 0)), [106.0, 138.0, 227.0], 1.0, what);
            }
            for d in [(9, -5), (9, 5)] {
                let what = format!("{mode:?} band 2's body {d:?}");
                assert_near(px(&img, c, d), theme_line(mode, 1), 1.0, &what);
            }
        }
    }

    /// The bypassed form's knock-out (K4): a bypassed dot over another band's selected fill, both modes: a
    /// tint pixel clear of the number, (− 5, − 5), is the pop at `--op-dot-bypassed` (0.16 dark,
    /// 0.14 light) over the knock-out (0.52 dark, 0.285 light) over the fill (± 2);
    /// [`knockout_at`].
    #[test]
    fn dot_bypassed_knockout() {
        let one = bell_slot(1500.0, 6.0, false);
        let c = probe_centre(&[one], 0);
        for mode in MODES {
            let a = match mode {
                Mode::Dark => 0.16,
                Mode::Light => 0.14,
            };
            let (img, ground) = over_fill(&[one], &[], 0.0, mode);
            let under = over(plot(mode), ko(mode), px(&ground, c, (-5, -5)));
            let what = format!("{mode:?} tint (-5, -5)");
            assert_near(
                px(&img, c, (-5, -5)),
                over(POP_1, a, under),
                TRANSLUCENT,
                &what,
            );
            knockout_at(&img, &ground, c, mode, "bypassed");
        }
    }

    /// A selected dot (band 1) over another band's
    /// selected fill, the Probe at the pointer-away fade t 0, 0.5, 1, both modes: at
    /// (+ 11, 0) [`away_knockout_at`] — t 0 the fill, t 0.5 the plot at 0.26 dark / 0.1425 light
    /// ((255, 221, 198)), t 1 at 0.52 / 0.285 ((255, 226, 208)); at (+ 8, 0) (the plate between
    /// body and ring) the plate at `--op-plate` → `--op-plate-idle` by t over the plot at
    /// 1 − t · (1 − ko · t) over the fill — t 0.5 **0.63** dark, **0.571** light (± 2).
    #[test]
    fn idle_fade_knockout() {
        let one = bell_slot(1500.0, 6.0, true);
        let c = probe_centre(&[one], 0);
        let at_half = 1.0 - 0.5 * (1.0 - ko(Mode::Dark) * 0.5);
        assert!((at_half - 0.63).abs() < 0.005, "t 0.5: {at_half}");
        let at_half_light = 1.0 - 0.5 * (1.0 - ko(Mode::Light) * 0.5);
        let what = format!("light t 0.5: {at_half_light}");
        assert!((at_half_light - 0.571).abs() < 0.005, "{what}");
        for mode in MODES {
            for t in [0.0, 0.5, 1.0] {
                let (img, ground) = over_fill(&[one], &[0], t, mode);
                away_knockout_at(&img, &ground, c, t, mode);
                if mode == Mode::Light && t > 0.0 {
                    let fig = match t == 1.0 {
                        true => [255.0, 226.0, 208.0],
                        false => [255.0, 221.0, 198.0],
                    };
                    let what = format!("light t {t}: (11, 0), the figure");
                    assert_near(px(&img, c, (11, 0)), fig, 2.0, &what);
                }
                let t64 = f64::from(t);
                let plate = plate_alpha(mode) + (0.22 - plate_alpha(mode)) * t64;
                let k = 1.0 - t64 * (1.0 - ko(mode) * t64);
                let under = over(plot(mode), k, px(&ground, c, (8, 0)));
                let what = format!("{mode:?} t {t}: the plate (8, 0)");
                assert_near(px(&img, c, (8, 0)), over(POP_1, plate, under), 2.0, &what);
            }
        }
    }

    /// The bypassed and selected form's pointer-away variant (K5): a bypassed and selected dot over another
    /// band's selected fill at t 1, both modes: (+ 11, 0) the plot at `--op-dot-ko`
    /// over the fill ([`away_knockout_at`]).
    #[test]
    fn dot_pointer_away_knockout() {
        let one = bell_slot(1500.0, 6.0, false);
        let c = probe_centre(&[one], 0);
        for mode in MODES {
            let (img, ground) = over_fill(&[one], &[0], 1.0, mode);
            away_knockout_at(&img, &ground, c, 1.0, mode);
        }
    }

    /// The dimmed form's knock-out (K6, K11): band 1 dimmed by band 2's solo, both modes. On the plain
    /// plot its number's most covered pixel ([`coverage`] over [`inner`]`(16.0)`, ≥ 0.95, as
    /// in the global bypass's dimmed test) is `--c-dot-ink-dim` — `INK` `#F2F2F2` dark, `#584F64` light (± 3);
    /// over another band's selected fill, [`knockout_at`].
    #[test]
    fn dot_dimmed_number_ink() {
        let one = bell_slot(1500.0, 4.0, true);
        let soloed = BandSlot {
            solo: true,
            ..bell_slot(200.0, -4.0, true)
        };
        let (slots, alone) = ([one, soloed], [BandSlot::default(), soloed]);
        let c = probe_centre(&slots, 0);
        for mode in MODES {
            let img = probe_with(&slots, (&[], &[]), Fades::default(), false, mode);
            let ground = probe_with(&alone, (&[], &[]), Fades::default(), false, mode);
            let body = |d| {
                let under = over(plot(mode), ko(mode), px(&ground, c, d));
                over(line_1(mode), 0.38, under)
            };
            let number = dot_ink_dim(mode);
            let (t, d) = inner(16.0)
                .map(|d| (coverage(&img, c, body(d), number, d), d))
                .fold((f64::MIN, (0, 0)), |a, b| if b.0 > a.0 { b } else { a });
            assert!(
                t >= 0.95,
                "{mode:?}: the most covered pixel {d:?} only {t:.2}"
            );
            let what = format!("{mode:?} the dimmed number {d:?}");
            assert_near(px(&img, c, d), number, 3.0, &what);
            let none = Fades::default();
            let img = probe_on(&slots, (&[], &[]), none, false, mode, fill_ground(mode));
            let ground = probe_on(&alone, (&[], &[]), none, false, mode, fill_ground(mode));
            knockout_at(&img, &ground, c, mode, "dimmed");
        }
    }

    /// The node's zones (K39): a selected dot at idle 1 (Probe, both modes) over another band's
    /// selected fill — (+ 11, 0), wholly beyond the 10.24 px reach, is painted (the plot at
    /// `--op-dot-ko` over the fill, ± 2) and is no mark: through `interaction::hit::hit` on the same
    /// band and layout, a press 11 px right of the node takes no `Target::Node` (the reach:
    /// `DOT_HIT_RADIUS` 10.5), one 10 px right takes it. `hit` takes no look, so the two presses at
    /// idle 0 give the same targets: the knock-out changes no press.
    #[test]
    fn knockout_is_ground_paint() {
        use crate::graph::interaction::{Target, hit::hit};
        let one = bell_slot(1500.0, 6.0, true);
        let c = probe_centre(&[one], 0);
        for mode in MODES {
            let (img, ground) = over_fill(&[one], &[0], 1.0, mode);
            away_knockout_at(&img, &ground, c, 1.0, mode);
        }
        let layout = probe_layout();
        let mut eq = crate::model::EqState::default();
        eq.snapshot.bands[0] = one;
        eq.snapshot.display_range = crate::backend::DisplayRange::Db12;
        let band = BandId::new(0).expect("band 1");
        eq.selection.toggle(band);
        let n = node_pos(&one.params, &layout);
        let at = |dx: f64| crate::graph::geometry::Point::new(n.x + dx, n.y);
        assert_ne!(
            hit(&eq, &layout, at(11.0)),
            Target::Node(band),
            "11 px: not the dot"
        );
        assert_eq!(
            hit(&eq, &layout, at(10.0)),
            Target::Node(band),
            "10 px: the dot"
        );
    }

    /// Not a check: writes the k1 states as [`Probe`] frames — a rest, a bypassed and a
    /// dimmed dot over another band's selected fill and over the summed curve's row; two rest
    /// dots overlapping; a selected dot at idle 0, 0.5, 1 over the fill; bypassed and selected at
    /// idle 1 — in dark and light, to `$DOTS_K1_RENDERS/<mode>-<state>.png` (committed under
    /// the scene folder of the k1 states). By hand: `DOTS_K1_RENDERS=<dir> cargo test -p
    /// sauceeq-ui --features render -- --ignored k1_state_renders`.
    #[test]
    #[ignore = "writes the design audit's renders; run by hand"]
    fn k1_state_renders() {
        let Some(dir) = std::env::var_os("DOTS_K1_RENDERS") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let write = |img: &Rendered, mode: Mode, state: &str| {
            let png = crate::scenes::render::encode_png(img).expect("png");
            let name = format!("{}-{state}.png", format!("{mode:?}").to_lowercase());
            crate::scenes::render::write_png(&dir.join(name), &png).expect("write");
        };
        let rest = bell_slot(1500.0, 4.0, true);
        let c = probe_centre(&[rest], 0);
        let bypassed = bell_slot(1500.0, 4.0, false);
        let soloed = BandSlot {
            solo: true,
            ..bell_slot(200.0, -4.0, true)
        };
        let two = bell_slot(probe_layout().freq_of_x(f64::from(c.0) + 14.25), 4.0, true);
        let none = Fades::default();
        for mode in MODES {
            let row = iced::Rectangle {
                y: c.1 as f32,
                height: 1.0,
                ..probe_layout().plot()
            };
            let curve = vec![(row, palette_in(mode).sum_curve)];
            let dots: [(&str, &[BandSlot]); 3] = [
                ("rest", &[rest]),
                ("bypassed", &[bypassed]),
                ("dimmed", &[rest, soloed]),
            ];
            for (form, slots) in dots {
                let img = probe_on(slots, (&[], &[]), none, false, mode, fill_ground(mode));
                write(&img, mode, &format!("{form}-over-fill"));
                let img = probe_on(slots, (&[], &[]), none, false, mode, curve.clone());
                write(&img, mode, &format!("{form}-over-curve"));
            }
            let img = probe_on(
                &[rest, two],
                (&[], &[]),
                none,
                false,
                mode,
                fill_ground(mode),
            );
            write(&img, mode, "two-rest-overlapping");
            for (t, name) in [(0.0, "0"), (0.5, "05"), (1.0, "1")] {
                let (img, _) = over_fill(&[rest], &[0], t, mode);
                write(&img, mode, &format!("selected-idle-{name}-over-fill"));
            }
            let (img, _) = over_fill(&[bypassed], &[0], 1.0, mode);
            write(&img, mode, "bypassed-selected-idle-1-over-fill");
        }
    }

    /// Not a check: writes the k2 light app frames — the light knock-out over
    /// a dimmed light display (`solo-bell-1k`, `bypassed-set5`), a bypassed band
    /// (`band-bypassed`) and the light pre line (`analyzer-pre-post`, Two-tone: the one style the
    /// analyzer draws) — to `$DOTS_K2_RENDERS/light-<scene>.png` (committed under
    /// the scene folder of the k2 states; not hashed scenes). By hand:
    /// `DOTS_K2_RENDERS=<dir> cargo test -p sauceeq-ui --features render -- --ignored
    /// k2_light_scene_renders`.
    #[test]
    #[ignore = "writes the design audit's renders; run by hand"]
    fn k2_light_scene_renders() {
        let Some(dir) = std::env::var_os("DOTS_K2_RENDERS") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let scenes = [
            solo_bell_1k(),
            crate::scenes::bypassed_set5(),
            crate::scenes::band_bypassed(),
            crate::scenes::analyzer_form(true, true),
        ];
        for scene in &scenes {
            let img = shot(scene, Mode::Light);
            let png = crate::scenes::render::encode_png(&img).expect("png");
            let name = format!("light-{}-twotone.png", scene.id);
            let name = match scene.id {
                "analyzer-pre-post" => name,
                id => format!("light-{id}.png"),
            };
            crate::scenes::render::write_png(&dir.join(name), &png).expect("write");
        }
    }

    /// Not a check: writes the d2 states no scene shows — every form's number (bands 1 … 6, 11,
    /// 21: rest, selected, held, bypassed, bypassed and selected, bypassed and held), a group drag
    /// (three dots held), the stems (at rest, a bypassed raised cut's dashed stem, a stem under
    /// another band's solo, a Notch's) — as [`Probe`] frames — and the forms under the whole
    /// plug-in's bypass (through the app, the whole window: the dimming and the dots over it)
    /// to
    /// `$DOTS_D2_RENDERS/<mode>-<state>.png`, for the design audit (the d2 renders;
    /// committed under the scene folder of the d2 states). By hand:
    /// `DOTS_D2_RENDERS=<dir> cargo test -p sauceeq-ui --features render -- --ignored
    /// d2_state_renders`.
    #[test]
    #[ignore = "writes the design audit's renders; run by hand"]
    fn d2_state_renders() {
        let Some(dir) = std::env::var_os("DOTS_D2_RENDERS") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let mut forms = [BandSlot::default(); 21];
        let freqs = [60.0, 120.0, 240.0, 480.0, 960.0, 1920.0];
        for (i, f) in freqs.into_iter().enumerate() {
            forms[i] = bell_slot(f, 4.0, i < 3);
        }
        forms[10] = bell_slot(3840.0, 4.0, true);
        forms[20] = bell_slot(7680.0, 4.0, true);
        let sel: &[u8] = &[1, 2, 4, 5];
        let held: &[u8] = &[2, 5];
        let group = [
            bell_slot(300.0, 3.0, true),
            bell_slot(1000.0, -3.0, true),
            bell_slot(3000.0, 3.0, true),
        ];
        let raised = BandSlot {
            params: BandParams {
                q: 2.0,
                freq_hz: 300.0,
                ..cut_slot(false).params
            },
            ..cut_slot(false)
        };
        let notch = BandSlot {
            params: BandParams {
                shape: Shape::Notch,
                ..bell_slot(5000.0, 0.0, true).params
            },
            ..bell_slot(5000.0, 0.0, true)
        };
        let soloed = BandSlot {
            solo: true,
            ..bell_slot(3000.0, 6.0, true)
        };
        let stems = [raised, cut_slot(true), soloed, notch];
        type State<'a> = (&'a str, &'a [BandSlot], &'a [u8], &'a [u8], bool);
        let cases: [State; 3] = [
            ("forms", &forms, sel, held, false),
            ("group-drag", &group, &[0, 1, 2], &[0, 1, 2], false),
            ("stems", &stems, &[], &[], false),
        ];
        let write = |img: &Rendered, name: String| {
            let png = crate::scenes::render::encode_png(img).expect("png");
            crate::scenes::render::write_png(&dir.join(name), &png).expect("write");
        };
        for mode in PROBE_MODES {
            for (state, slots, sel, held, bypassed) in cases {
                let img = probe(slots, sel, held, bypassed, mode);
                write(
                    &img,
                    format!("{}-{state}.png", format!("{mode:?}").to_lowercase()),
                );
            }
            // The forms under the whole plug-in's bypass through the app (the
            // display's dimming and the dots over it), the selection as "forms"; a held mark
            // needs a drag, and under the bypass the dimmed form wins over it (`form_held`).
            let mut s = scene(&forms, sel);
            s.state.snapshot.output.bypass = true;
            let name = format!(
                "{}-forms-global-bypass.png",
                format!("{mode:?}").to_lowercase()
            );
            write(&shot(&s, mode), name);
        }
    }

    // ---- Part d3: pointed at, deselecting, away, range, size, the selection; d2's
    // held set through the app. ----

    use crate::graph::interaction::{Button, InputEvent, Modifiers};
    use nodes::Fades;

    /// The app on the product layout of a scene, drawn frame after frame through one
    /// interface's caches (the shell's loop, as `smoke_tests`' rig): what the app passes the
    /// overlay (the held set) and what one frame clears. The pointer events go to the display's
    /// machine as the widget publishes them (`Message::Interaction`), each at t 0 (as a scene's
    /// steps: a dot drag keeps its full travel). Its mode is the app's (`SauceApp::with_mode`):
    /// the light palette is reached through the app's own view.
    struct AppRig {
        app: crate::app::SauceApp,
        renderer: iced::Renderer,
        cache: iced_test::runtime::user_interface::Cache,
        size: iced::Size,
    }

    impl AppRig {
        fn new(scene: &Scene, mode: Mode) -> Self {
            use iced::advanced::renderer::Headless;
            crate::theme::load_fonts();
            let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
                crate::theme::FONT,
                iced::Pixels(16.0),
                Some("tiny-skia"),
            ))
            .expect("headless tiny-skia renderer");
            AppRig {
                app: scene.app().with_mode(mode),
                renderer,
                cache: iced_test::runtime::user_interface::Cache::default(),
                size: scene.size,
            }
        }

        fn input(&mut self, event: InputEvent) {
            let size = self.size;
            self.app
                .update(crate::app::Message::Interaction { event, size });
        }

        fn button_down(&mut self, (x, y): (f64, f64), mods: Modifiers) {
            let pos = crate::graph::geometry::Point::new(x, y);
            let (button, clicks, t_ms) = (Button::Left, 1, 0);
            self.input(InputEvent::Press {
                button,
                pos,
                mods,
                clicks,
                t_ms,
            });
        }

        fn move_to(&mut self, (x, y): (f64, f64)) {
            let pos = crate::graph::geometry::Point::new(x, y);
            let (mods, t_ms) = (Modifiers::default(), 0);
            self.input(InputEvent::Move { pos, mods, t_ms });
        }

        fn button_up(&mut self, (x, y): (f64, f64)) {
            let pos = crate::graph::geometry::Point::new(x, y);
            let (button, mods) = (Button::Left, Modifiers::default());
            self.input(InputEvent::Release { button, pos, mods });
        }

        /// One shell iteration for the iced mouse `event` at `cursor` (the window's pointer):
        /// build → update → cache → `SauceApp::update` each message the widgets publish — the
        /// band controls' buttons as the window delivers a press (`smoke_tests`' rig).
        fn pointer(&mut self, event: iced::mouse::Event, at: iced::Point) {
            let cache = std::mem::take(&mut self.cache);
            let r = &mut self.renderer;
            let mut ui =
                iced_test::runtime::UserInterface::build(self.app.view(), self.size, cache, r);
            let cursor = iced::mouse::Cursor::Available(at);
            let (events, mut messages) = ([iced::Event::Mouse(event)], Vec::new());
            let clip = &mut iced::advanced::clipboard::Null;
            let _ = ui.update(&events, cursor, r, clip, &mut messages);
            self.cache = ui.into_cache();
            for message in messages {
                self.app.update(message);
            }
        }

        /// A click (press and release) at `p` with `mods`.
        fn click(&mut self, p: (f64, f64), mods: Modifiers) {
            self.button_down(p, mods);
            self.button_up(p);
        }

        /// The app's layout: its regions, the drawn range, its frequency view.
        fn layout(&self) -> Layout {
            let state = self.app.state();
            let range = state.drawn_range();
            Layout::new(self.size, self.app.regions(), range, state.view)
        }

        /// Band `index`'s node pixel now.
        fn centre(&self, index: u8) -> (i32, i32) {
            let id = BandId::new(index).expect("band");
            let band = self.app.state().snapshot.band(id).params;
            let c = nodes::centre(&band, &self.layout());
            (c.x.floor() as i32, c.y.floor() as i32)
        }

        /// Band `index`'s node as a window point (its pixel's centre).
        fn at(&self, index: u8) -> (f64, f64) {
            let c = self.centre(index);
            (f64::from(c.0) + 0.5, f64::from(c.1) + 0.5)
        }

        /// The shell's draw: one `RedrawRequested` pass, `draw`, screenshot.
        fn frame(&mut self) -> Rendered {
            use iced::advanced::renderer::Headless;
            use iced::theme::Base;
            let cache = std::mem::take(&mut self.cache);
            let r = &mut self.renderer;
            let mut ui =
                iced_test::runtime::UserInterface::build(self.app.view(), self.size, cache, r);
            let redraw = [iced::Event::Window(iced::window::Event::RedrawRequested(
                std::time::Instant::now(),
            ))];
            let (cursor, mut messages) = (iced::mouse::Cursor::Unavailable, Vec::new());
            let clip = &mut iced::advanced::clipboard::Null;
            let _ = ui.update(&redraw, cursor, r, clip, &mut messages);
            let theme = iced::Theme::Dark;
            let base = theme.base();
            let style = iced::advanced::renderer::Style {
                text_color: base.text_color,
            };
            ui.draw(r, &theme, &style, cursor);
            let (width, height) = (self.size.width as u32, self.size.height as u32);
            let shot = iced::Size::new(width, height);
            let rgba = r.screenshot(shot, 1.0, base.background_color);
            self.cache = ui.into_cache();
            Rendered {
                width,
                height,
                rgba,
            }
        }
    }

    /// The plate of band 1 at `--op-plate` over `--c-dot-knockout` = `--c-plot` (revision 5 §2
    /// T1): light 0.54 · pop + 0.46 · 255, dark 0.40 · pop + 0.60 · 11.
    fn plate_1(mode: Mode) -> Rgb {
        match mode {
            Mode::Light => [166.44, 192.90, 255.00],
            Mode::Dark => [43.00, 62.60, 108.60],
        }
    }

    /// The offsets of the 25 × 25 box around a node.
    fn square() -> impl Iterator<Item = (i32, i32)> {
        (-12..=12).flat_map(|dy| (-12..=12).map(move |dx| (dx, dy)))
    }

    /// The pixels of the box around `c` in `a` and around `d` in `b` that differ.
    fn differ(a: &Rendered, c: (i32, i32), b: &Rendered, d: (i32, i32)) -> usize {
        square().filter(|&o| px(a, c, o) != px(b, d, o)).count()
    }

    /// The pixels wholly inside a drawn dot, from its node's: the r 10 disc of a marked dot
    /// (knockout, plate, ring: opaque over whatever lies under it), the 16 px body of a dot at
    /// rest ([`inner`]) — what does not depend on the ground (fills, curves, the band controls).
    fn dot_px(marked: bool) -> Vec<(i32, i32)> {
        let corner = |d: i32| f64::from(d.abs()) + 0.5;
        match marked {
            true => square()
                .filter(|&(dx, dy)| corner(dx).hypot(corner(dy)) <= 10.0)
                .collect(),
            false => inner(16.0).collect(),
        }
    }

    /// How many of the pixels `offsets` from `c` differ between `a` and `b`.
    fn differ_on(a: &Rendered, b: &Rendered, c: (i32, i32), offsets: &[(i32, i32)]) -> usize {
        offsets
            .iter()
            .filter(|&&d| px(a, c, d) != px(b, c, d))
            .count()
    }

    /// Whether `p` is `--c-ring` = `--c-ink` (± 3).
    fn is_ink(p: Rgb, mode: Mode) -> bool {
        (0..3).all(|k| (p[k] - ink(mode)[k]).abs() <= 3.0)
    }

    /// Whether the dot at `c` carries the selected form's ring: the pixels at (± 9, 0), (0, − 9)
    /// all `--c-ink` (± 3).
    fn marked(img: &Rendered, c: (i32, i32), mode: Mode) -> bool {
        [(9, 0), (-9, 0), (0, -9)]
            .into_iter()
            .all(|d| is_ink(px(img, c, d), mode))
    }

    /// Pointed at = rest. Band 1 (Bell 1.5 kHz +6 dB) unselected, both modes, with the
    /// pointer outside and on its node (the scene derives the hover through the machine): the
    /// hover shows elsewhere (its fill and box: the frames differ), and of the body's pixels
    /// that lie wholly inside its 16 × 16 (the number's among them) **0 differ** (the strict
    /// reading: 0 of 73 px); no ring pixel at (0, ± 9).
    #[test]
    fn pointed_at_dot_is_at_rest() {
        let s = scene(&[bell_slot(1500.0, 6.0, true)], &[]);
        let c = centre(&s, 0);
        let mut pointed = s.clone();
        let at = iced::Point::new(c.0 as f32 + 0.5, c.1 as f32 + 0.5);
        pointed.state.cursor = Some(at);
        for mode in MODES {
            let (rest, over_it) = (shot(&s, mode), shot(&pointed, mode));
            let elsewhere = rest
                .rgba
                .chunks(4)
                .zip(over_it.rgba.chunks(4))
                .filter(|(a, b)| a != b)
                .count();
            assert!(
                elsewhere > 100,
                "{mode:?}: the hover shows ({elsewhere} px)"
            );
            let body: Vec<(i32, i32)> = inner(16.0).collect();
            let n = body
                .iter()
                .filter(|&&d| px(&rest, c, d) != px(&over_it, c, d))
                .count();
            assert_eq!(n, 0, "{mode:?}: of {} body pixels", body.len());
            // Above and below the body: (± 9, 0) lie on the summed curve, which passes through
            // the node in the curves' ink.
            for d in [(0, 9), (0, -9)] {
                assert!(
                    !is_ink(px(&over_it, c, d), mode),
                    "{mode:?}: a ring at {d:?}"
                );
            }
        }
    }

    /// Deselecting — the mark (knockout, plate, ring) fades as one
    /// group from the fade value, body 15 px and number 12 px until its end, then the rest form
    /// in one step. Band 1 (Bell 1.5 kHz +4 dB) leaving (not selected; [`Fades`]), band 2 at
    /// rest 14 px right of it (its body, clear of its number, under band 1's right side at (8, 0)
    /// and (9, 0)), both modes: **at 1** the
    /// frame is the selected form's (0 px of the 25 × 25 box differ); **at 0** the rest form's
    /// (0 differ); **at 0.5** the ring at (± 9, 0), (0, − 9) is 0.5 · `--c-ink` + 0.5 · ground,
    /// the plate's pixels at (± 8, 0), (0, − 8) 0.5 · (the plate over the knockout,
    /// [`plate_1`]) + 0.5 · ground (± 2) — at (8, 0) and (9, 0) the ground is band 2's body, so
    /// the group's one opacity is told from knockout, plate and ring each at 0.5 (which would
    /// give the ring over a half-plate over a half-knockout there) —, the body's inner pixels
    /// (15 px, the 12 px number among them) as the selected form's (0 differ), and nothing
    /// beyond 10 px (± 1).
    #[test]
    fn dot_deselecting_fades_as_one() {
        let one = bell_slot(1500.0, 4.0, true);
        let c = probe_centre(&[one], 0);
        let two = bell_slot(probe_layout().freq_of_x(f64::from(c.0) + 14.25), 4.0, true);
        assert_eq!(
            probe_centre(&[one, two], 1),
            (c.0 + 14, c.1),
            "band 2 fourteen px right"
        );
        let leaving = |mark: f32| Fades {
            leaving: 1,
            mark,
            idle: 0.0,
        };
        for mode in MODES {
            let frame = |sel: &[u8], f: Fades| probe_with(&[one, two], (sel, &[]), f, false, mode);
            let (selected, rest) = (frame(&[0], Fades::default()), frame(&[], Fades::default()));
            let unused = BandSlot::default();
            let ground = probe_with(&[unused, two], (&[], &[]), Fades::default(), false, mode);
            assert_near(
                px(&ground, c, (8, 0)),
                theme_line(mode, 1),
                1.0,
                "band 2 under",
            );
            let full = frame(&[], leaving(1.0));
            assert_eq!(differ(&full, c, &selected, c), 0, "{mode:?}: at 1");
            assert_eq!(
                differ(&frame(&[], leaving(0.0)), c, &rest, c),
                0,
                "{mode:?}: at 0"
            );
            let half = frame(&[], leaving(0.5));
            for d in [(9, 0), (-9, 0), (0, -9)] {
                let want = over(ink(mode), 0.5, px(&ground, c, d));
                assert_near(px(&half, c, d), want, 2.0, &format!("{mode:?} ring {d:?}"));
            }
            for d in [(8, 0), (-8, 0), (0, -8)] {
                let want = over(plate_1(mode), 0.5, px(&ground, c, d));
                assert_near(px(&half, c, d), want, 2.0, &format!("{mode:?} plate {d:?}"));
            }
            let n = inner(15.0)
                .filter(|&d| px(&half, c, d) != px(&selected, c, d))
                .count();
            assert_eq!(
                n, 0,
                "{mode:?}: body 15 px and number 12 px through the fade"
            );
            for d in beyond(10.0) {
                let what = format!("{mode:?} beyond {d:?}");
                assert_near(px(&half, c, d), px(&ground, c, d), 1.0, &what);
            }
        }
    }

    /// Pointer away (A-08; a two-look fade on one t): band 1 (Bell 1.5 kHz
    /// +6 dB) selected, band 2 at rest 6 px right of it (its body under band 1's right side),
    /// both modes, the pointer-away fade value t: **at 0** the selected form (0 px of the box
    /// differ); **at 1** the idle form — no ring, no full knockout, the dot knock-out under the
    /// plate (the plot at `--op-dot-ko`, 0.52 dark, 0.285 light, a disc r 11.5), the plate
    /// `--band-1-pop` at `--op-plate-idle` 0.22 over what lies under it: at (− 8, 0), (− 9, 0),
    /// (0, − 8), (0, − 9) over the knock-out over the plot, at (8, 0), (9, 0) over it over band 2's
    /// body with its own knock-out (± 2); body 15 px (its sides at (± 7, 0), (0, − 7) the line
    /// tone, ± 1); beyond 11.5 px nothing, wholly between 10.5 and 11.5 px the knock-out over the
    /// ground; **at 0.5** (the sheet's picture D): the two plot-coloured discs at 1 − 0.5 ·
    /// (1 − 0.5 · `--op-dot-ko`) (0.63 dark, 0.571 light), the plate at 0.31 dark / 0.38 light
    /// over them, the ring at 0.5 over both — at (8, 0) the plate over (that over band 2), at
    /// (± 9, 0) the ring over that (± 2).
    #[test]
    fn dot_pointer_away() {
        let one = bell_slot(1500.0, 6.0, true);
        let c = probe_centre(&[one], 0);
        let two = bell_slot(probe_layout().freq_of_x(f64::from(c.0) + 6.25), 6.0, true);
        assert_eq!(
            probe_centre(&[one, two], 1),
            (c.0 + 6, c.1),
            "band 2 six px right"
        );
        let idle = |idle: f32| Fades {
            leaving: 0,
            mark: 0.0,
            idle,
        };
        for mode in MODES {
            let frame = |f: Fades| probe_with(&[one, two], (&[0], &[]), f, false, mode);
            let unused = BandSlot::default();
            let ground = probe_with(&[unused, two], (&[], &[]), Fades::default(), false, mode);
            let selected = frame(Fades::default());
            assert_eq!(
                differ(&frame(idle(0.0)), c, &selected, c),
                0,
                "{mode:?}: at 0"
            );
            let away = frame(idle(1.0));
            for d in [(-8, 0), (-9, 0), (0, -8), (0, -9), (8, 0), (9, 0)] {
                let under = over(plot(mode), ko(mode), px(&ground, c, d));
                let want = over(POP_1, 0.22, under);
                assert_near(px(&away, c, d), want, 2.0, &format!("{mode:?} idle {d:?}"));
            }
            for d in [(7, 0), (-7, 0), (0, -7)] {
                let what = format!("{mode:?} idle body {d:?}");
                assert_near(px(&away, c, d), line_1(mode), 1.0, &what);
            }
            for d in beyond(10.5) {
                let what = format!("{mode:?} idle beyond {d:?}");
                let far = |v: i32| f64::from(v.abs()) + 0.5;
                let want = match (
                    beyond(11.5).any(|b| b == d),
                    far(d.0).hypot(far(d.1)) <= 11.5,
                ) {
                    (true, _) => px(&ground, c, d),
                    (false, true) => over(plot(mode), ko(mode), px(&ground, c, d)),
                    (false, false) => continue,
                };
                assert_near(px(&away, c, d), want, 1.0, &what);
            }
            let mid = match mode {
                Mode::Dark => 0.31,
                Mode::Light => 0.38,
            };
            let half = frame(idle(0.5));
            let k = 1.0 - 0.5 * (1.0 - 0.5 * ko(mode));
            let under = |d: (i32, i32)| {
                let knockout = over(plot(mode), k, px(&ground, c, d));
                over(POP_1, mid, knockout)
            };
            assert_near(px(&half, c, (8, 0)), under((8, 0)), 2.0, "half: plate");
            for d in [(9, 0), (-9, 0)] {
                let want = over(ink(mode), 0.5, under(d));
                assert_near(
                    px(&half, c, d),
                    want,
                    2.0,
                    &format!("{mode:?} half ring {d:?}"),
                );
            }
        }
    }

    /// Deselecting (the deselect sequence, now timed by `graph::fades`), through the app, both
    /// modes: band 1 (Bell 1.5 kHz +6 dB) selected; a background press held changes nothing
    /// (the mark stays, 0 px of the box differ from the frame before the press); the frame right
    /// after the release still draws the mark (it holds until 74 ms after the first frame);
    /// once the fades have run out the box equals a fresh app's with nothing selected (0 differ).
    #[test]
    fn deselect_holds_the_mark_then_reaches_the_rest_form() {
        let s = scene(&[bell_slot(1500.0, 6.0, true)], &[0]);
        let unselected = scene(&[bell_slot(1500.0, 6.0, true)], &[]);
        for mode in MODES {
            let mut rig = AppRig::new(&s, mode);
            let c = rig.centre(0);
            let layout = rig.layout();
            let bg = (layout.x_of_freq(100.0), layout.y_of_db(-3.0));
            assert!(bg.1 < 540.0, "on the plot, above the band controls: {bg:?}");
            let before = rig.frame();
            assert!(marked(&before, c, mode), "{mode:?}: selected");
            rig.button_down(bg, Modifiers::default());
            let held = rig.frame();
            assert_eq!(
                differ(&held, c, &before, c),
                0,
                "{mode:?}: held: nothing changes"
            );
            rig.button_up(bg);
            assert!(rig.app.state().selection.is_empty(), "deselected");
            let released = rig.frame();
            assert!(marked(&released, c, mode), "{mode:?}: the mark holds");
            crate::graph::fades_product_tests::run_out(&mut rig.app);
            let after = rig.frame();
            let fresh = AppRig::new(&unselected, mode).frame();
            assert_eq!(
                differ(&after, c, &fresh, c),
                0,
                "{mode:?}: the rest form at once"
            );
        }
    }

    /// Pointer away at once (the idle plate, at once while no fade value is supplied), through the
    /// app, both modes: band 1 selected, the pointer over the plot and then away (`Leave`):
    /// the dot keeps the selected form — ring and plate ([`marked`], the plate [`plate_1`] at
    /// (8, 0), ± 1): nothing switches to the idle form until the function track's timer
    /// supplies the value (the display's fade values are the default, [`Fades::default`]).
    #[test]
    fn pointer_away_keeps_the_selected_form_without_a_fade_value() {
        let s = scene(&[bell_slot(1500.0, 6.0, true)], &[0]);
        for mode in MODES {
            let mut rig = AppRig::new(&s, mode);
            let c = rig.centre(0);
            let layout = rig.layout();
            rig.move_to((layout.x_of_freq(100.0), layout.y_of_db(-3.0)));
            rig.input(InputEvent::Leave);
            let away = rig.frame();
            assert!(marked(&away, c, mode), "{mode:?}: still the selected form");
            assert_near(px(&away, c, (8, 0)), plate_1(mode), 1.0, "the plate");
            let display = crate::graph::display_of(rig.app.state());
            assert_eq!(display.fades, Fades::default(), "no fade value supplied");
        }
    }

    /// The held form through the app (A-15; the app passes the held set to
    /// the overlay, `graph::view_held`), both modes, one app's caches frame after frame: band 1
    /// (Bell 1.5 kHz +4 dB) unselected; its dot pressed and moved 10 px up (past the 5 px
    /// threshold) shows the held ring at (± 8, 0), (0, − 8) `--c-ink` (± 3) and the plate at
    /// (9, 0) ([`plate_1`], ± 1); released, the next frame shows the selected form (the ring
    /// back at r 9.25, the plate at (8, 0)). Bands 1 and 2 selected, a drag of band 2's dot holds
    /// both: each shows the held ring; released, neither.
    #[test]
    fn held_shows_through_the_app() {
        let (one, two) = (bell_slot(1500.0, 4.0, true), bell_slot(4000.0, 4.0, true));
        let up = |(x, y): (f64, f64)| (x, y - 10.0);
        let held_ring = |img: &Rendered, c: (i32, i32), mode: Mode, what: &str| {
            for d in [(8, 0), (-8, 0), (0, -8)] {
                let what = format!("{mode:?} {what} held ring {d:?}");
                assert_near(px(img, c, d), ink(mode), 3.0, &what);
            }
            if what.ends_with("band 2") {
                return;
            }
            let what = format!("{mode:?} {what} plate (9, 0)");
            assert_near(px(img, c, (9, 0)), plate_1(mode), 1.0, &what);
        };
        for mode in MODES {
            let mut rig = AppRig::new(&scene(&[one, two], &[]), mode);
            let rest = rig.frame();
            assert!(!marked(&rest, rig.centre(0), mode), "{mode:?}: at rest");
            let from = rig.at(0);
            rig.button_down(from, Modifiers::default());
            rig.move_to(up(from));
            let c = rig.centre(0);
            assert!(f64::from(c.1) < from.1 - 5.0, "moved up");
            held_ring(&rig.frame(), c, mode, "dragged");
            rig.button_up(up(from));
            let after = rig.frame();
            assert!(marked(&after, c, mode), "{mode:?}: released: selected");
            assert_near(px(&after, c, (8, 0)), plate_1(mode), 1.0, "released: plate");

            let mut rig = AppRig::new(&scene(&[one, two], &[0, 1]), mode);
            let from = rig.at(1);
            rig.button_down(from, Modifiers::default());
            rig.move_to(up(from));
            let group = rig.frame();
            held_ring(&group, rig.centre(0), mode, "group: band 1");
            held_ring(&group, rig.centre(1), mode, "group: band 2");
            rig.button_up(up(from));
            let after = rig.frame();
            for i in [0, 1] {
                assert!(
                    marked(&after, rig.centre(i), mode),
                    "{mode:?}: {i} released"
                );
            }
        }
    }

    /// "Bypass previewed (the band's bypass button held)", through the app,
    /// both modes: band 1 (Bell 1.5 kHz +6 dB) selected, the pointer on the band controls' ⏻
    /// (the centre of the layout's `Bypass` cell at the controls' origin) and the left button
    /// **pressed and held**: the band is bypassed while held (the button acts on the press) and
    /// the next frame shows the dot bypassed and selected — its body at (0, − 5),
    /// (± 5, − 5), (± 7, 0), (0, 6) is `--c-plot` under the bypassed tint: 0.14 · pop + 0.86 ·
    /// 255 = (232.04, 238.90, 255.00) light, 0.16 · pop + 0.84 · 11 = (23.80, 31.64, 50.04) dark
    /// ([`TRANSLUCENT`]). Before the press the same pixels are the selected body, its line tone
    /// (± 1); released off the button (54 px below its centre, the button's release point), the band is enabled
    /// again and the next frame shows the line tone again (± 1).
    #[test]
    fn dot_bypass_previewed_while_held() {
        let body = [(0, -5), (-5, -5), (5, -5), (-7, 0), (7, 0), (0, 6)];
        for mode in MODES {
            let tint = match mode {
                Mode::Light => [232.04, 238.90, 255.00],
                Mode::Dark => [23.80, 31.64, 50.04],
            };
            let mut rig = AppRig::new(&scene(&[bell_slot(1500.0, 6.0, true)], &[0]), mode);
            let c = rig.centre(0);
            let model = crate::panel::Model::of(rig.app.state()).expect("the band controls");
            let regions = rig.app.regions();
            let o = crate::panel::widget::origin(&model, rig.size, regions).expect("fits");
            let (_, cell) = regions
                .panel_cells
                .iter()
                .find(|(b, _)| *b == crate::panel::PanelButton::Bypass)
                .expect("⏻");
            let r = cell.rect(o.x, o.y);
            let on = r.center();
            let off = iced::Point::new(on.x, on.y + 54.0);
            let before = rig.frame();
            for d in body {
                let what = format!("{mode:?} selected before the press {d:?}");
                assert_near(px(&before, c, d), line_1(mode), 1.0, &what);
            }
            let id = BandId::new(0).expect("band 1");
            let enabled = |rig: &AppRig| rig.app.state().snapshot.band(id).params.enabled;
            let position = on;
            rig.pointer(iced::mouse::Event::CursorMoved { position }, on);
            let left = iced::mouse::Button::Left;
            rig.pointer(iced::mouse::Event::ButtonPressed(left), on);
            assert!(!enabled(&rig), "{mode:?}: bypassed while ⏻ is held");
            let held = rig.frame();
            for d in body {
                let what = format!("{mode:?} ⏻ held: the bypassed tint {d:?}");
                assert_near(px(&held, c, d), tint, TRANSLUCENT, &what);
            }
            let position = off;
            rig.pointer(iced::mouse::Event::CursorMoved { position }, off);
            rig.pointer(iced::mouse::Event::ButtonReleased(left), off);
            assert!(enabled(&rig), "{mode:?}: released off ⏻, enabled again");
            let after = rig.frame();
            for d in body {
                let what = format!("{mode:?} released off ⏻ {d:?}");
                assert_near(px(&after, c, d), line_1(mode), 1.0, &what);
            }
        }
    }

    /// Beyond ±range — drawn at its true dB in its state's form, clipped only by the
    /// plot (y 25 … H on the product). At 12 dB, both modes: a Bell whose node is placed at y
    /// 28.5 (+ g dB, g between 12 and 30; its centre on the pixel row 29, its body reaching row
    /// 21 or above) shows nothing of itself on rows 21 … 24, above the plot (the frame without
    /// the band, exactly), and its line tone on rows 26 … 30, columns − 5 … 5 off the number
    /// (± 1); a Bell at −20 dB has its node on the row of −20 dB (± 1, not on −12 dB's) with its
    /// body there; a Bell placed at H − 4.5 (its centre on the last row but three) shows its body
    /// down to the window's last row.
    #[test]
    fn dot_beyond_range() {
        let probe = scene(&[], &[]);
        let range = probe.state.snapshot.display_range;
        let layout = Layout::new(probe.size, probe.regions, range, FreqView::full());
        let h = f64::from(probe.size.height);
        let top = layout.db_of_y(28.5);
        let bottom = layout.db_of_y(h - 4.5);
        assert!(top > 12.0 && top <= 30.0, "{top} dB");
        assert!((-30.0..-12.0).contains(&bottom), "{bottom} dB");
        for mode in MODES {
            for (gain, rows) in [(top, 26..=30), (-20.0, -5..=5), (bottom, -6..=3)] {
                let s = scene(&[bell_slot(1500.0, gain, true)], &[]);
                let c = centre(&s, 0);
                let img = shot(&s, mode);
                let what = format!("{mode:?} {gain:.2} dB");
                if gain == -20.0 {
                    let row = layout.y_of_db(-20.0);
                    assert!(
                        (f64::from(c.1) - row).abs() <= 1.0,
                        "{what}: at its true dB"
                    );
                    assert!(c.1 > layout.y_of_db(-12.0) as i32 + 20, "{what}");
                }
                if gain == top {
                    assert!(c.1 - 8 <= 21, "{what}: the body reaches above the plot");
                    // The ground: the same band far to the left (the bar shows whether a band
                    // exists, so a frame without it is not this frame's bar).
                    let ground = shot(&scene(&[bell_slot(30.0, gain, true)], &[]), mode);
                    for y in 21..=24 {
                        for dx in -5..=5 {
                            let d = (dx, y - c.1);
                            assert_eq!(px(&img, c, d), px(&ground, c, d), "{what} above {d:?}");
                        }
                    }
                }
                for y in rows {
                    let dy = if gain == top { y - c.1 } else { y };
                    for dx in (-5..=5).filter(|&dx| !on_number((dx, dy), 10.0)) {
                        let what = format!("{what} body ({dx}, {dy})");
                        assert_near(px(&img, c, (dx, dy)), line_1(mode), 1.0, &what);
                    }
                }
                if gain == bottom {
                    assert_eq!(c.1 + 3, probe.size.height as i32 - 1, "{what}: last row");
                }
            }
        }
    }

    /// The size clause's two other window sizes: the smallest (`window::MIN_UI_SIZE`) and 1899 × 1139.
    const SMALL_WINDOW: iced::Size = iced::Size::new(920.0, 384.0);
    const LARGE_WINDOW: iced::Size = iced::Size::new(1899.0, 1139.0);

    /// The first window's frame and its two dots' pixels ([`dot_size_at_every_window`]).
    type First = (Rendered, (i32, i32), (i32, i32));

    /// A product scene at window `size` with `bands` and `selected` ([`scene`]).
    fn scene_at(bands: &[BandSlot], selected: &[u8], size: iced::Size) -> Scene {
        Scene {
            size,
            ..scene(bands, selected)
        }
    }

    /// Every part the same size at 1187 × 712, 920 × 384 and 1899 × 1139, both modes;
    /// the centre a pixel centre (`centre` asserts it). Band 1 (Bell 300 Hz +4 dB) selected,
    /// band 2 (6 kHz +4 dB) at rest (apart, so that at 920 px the summed curve near each dot is
    /// its own band's). **Rest** (band 2): the row − 8 half covered at columns − 1
    /// … 1 (0.5 · line + 0.5 · the dot knock-out over the ground, ± 3), the row − 9 the knock-out
    /// over the ground (the plot at `--op-dot-ko`, ± 1). **Selected** (band 1):
    /// the 15 px body's sides on whole columns — (± 7, 0), (0, − 7) the line tone, (± 8, 0),
    /// (0, − 8) the plate ([`plate_1`], ± 1) —, the ring at (± 9, 0), (0, ± 9) `--c-ink` (± 2),
    /// nothing beyond 10 px. **Held** (band 1 dragged 10 px up through the app): the held ring
    /// at (± 8, 0) (± 3). And each dot's inner pixels (the 16 px and the 15 px body, the
    /// numbers) are the same at the three sizes, pixel for pixel.
    #[test]
    fn dot_size_at_every_window() {
        let bands = [bell_slot(300.0, 4.0, true), bell_slot(6000.0, 4.0, true)];
        let sizes = [REFERENCE_SIZE, SMALL_WINDOW, LARGE_WINDOW];
        for mode in MODES {
            let mut first: Option<First> = None;
            for size in sizes {
                let s = scene_at(&bands, &[0], size);
                let (c1, c2) = (centre(&s, 0), centre(&s, 1));
                let img = shot(&s, mode);
                let what = format!("{mode:?} {size:?}");
                let rest_ground = shot(&without(&s, 1), mode);
                // The dot knock-out (the plot at `--op-dot-ko`) under the edge's
                // other half and over the row − 9.
                let ko_on = |d| over(plot(mode), ko(mode), px(&rest_ground, c2, d));
                for d in [(-1, -8), (0, -8), (1, -8)] {
                    let want = over(theme_line(mode, 1), 0.5, ko_on(d));
                    assert_near(px(&img, c2, d), want, 3.0, &format!("{what} rest {d:?}"));
                }
                for d in [(-1, -9), (0, -9), (1, -9)] {
                    let g = ko_on(d);
                    assert_near(px(&img, c2, d), g, 1.0, &format!("{what} knock-out {d:?}"));
                }
                for d in [(7, 0), (-7, 0), (0, -7)] {
                    assert_near(px(&img, c1, d), line_1(mode), 1.0, &format!("{what} {d:?}"));
                }
                for d in [(8, 0), (-8, 0), (0, -8)] {
                    let w = format!("{what} plate {d:?}");
                    assert_near(px(&img, c1, d), plate_1(mode), 1.0, &w);
                }
                for d in [(9, 0), (-9, 0), (0, 9), (0, -9)] {
                    assert_near(
                        px(&img, c1, d),
                        ink(mode),
                        2.0,
                        &format!("{what} ring {d:?}"),
                    );
                }
                let ground = shot(&without(&s, 0), mode);
                for d in beyond(10.0) {
                    let w = format!("{what} beyond {d:?}");
                    assert_near(px(&img, c1, d), px(&ground, c1, d), 1.0, &w);
                }
                match &first {
                    None => first = Some((img, c1, c2)),
                    Some((img0, a1, a2)) => {
                        let same = |a: (i32, i32), b: (i32, i32), side: f64| {
                            inner(side)
                                .filter(|&d| px(img0, a, d) != px(&img, b, d))
                                .count()
                        };
                        assert_eq!(same(*a1, c1, 15.0), 0, "{what}: the selected dot");
                        assert_eq!(same(*a2, c2, 16.0), 0, "{what}: the dot at rest");
                    }
                }
                let mut rig = AppRig::new(&s, mode);
                let from = rig.at(0);
                rig.button_down(from, Modifiers::default());
                rig.move_to((from.0, from.1 - 10.0));
                let (held, c) = (rig.frame(), rig.centre(0));
                for d in [(8, 0), (-8, 0), (0, -8)] {
                    assert_near(
                        px(&held, c, d),
                        ink(mode),
                        3.0,
                        &format!("{what} held {d:?}"),
                    );
                }
            }
        }
    }

    /// The marks follow the selection ("a mark arrives at once"), through the app, both modes: Bells at
    /// 300 Hz, 1.5 kHz and 6 kHz (+4 dB). **None selected:** no dot carries a mark. **One or
    /// several:** a click on band 1 marks it alone; a Ctrl+click on band 3 adds its mark and
    /// changes no pixel of bands 1's and 2's dots ([`dot_px`]). **A modifier click on one dot of
    /// several:** an Alt+click on band 2 (bypassing it) changes its dot and no pixel of bands
    /// 1's and 3's. **Lasso live:** a background press dragged over band 2's node and held marks
    /// band 2 in the held frame (its ring's pixels outside the rectangle `--c-ink`), the others
    /// not; a lasso over band 3's curve below its dot (not its node) leaves it unmarked. Each
    /// frame outside a lasso: a dot is marked exactly when its band is selected.
    #[test]
    fn dot_marks_follow_the_selection() {
        let bands = [
            bell_slot(300.0, 4.0, true),
            bell_slot(1500.0, 4.0, true),
            bell_slot(6000.0, 4.0, true),
        ];
        let none = Modifiers::default();
        let follow = |rig: &AppRig, img: &Rendered, mode: Mode, what: &str| {
            for i in 0..3u8 {
                let id = BandId::new(i).expect("band");
                let selected = rig.app.state().selection.contains(id);
                let m = marked(img, rig.centre(i), mode);
                assert_eq!(m, selected, "{mode:?} {what}: band {i} marked {m}");
            }
        };
        for mode in MODES {
            let mut rig = AppRig::new(&scene(&bands, &[]), mode);
            let start = rig.frame();
            follow(&rig, &start, mode, "none selected");
            rig.click(rig.at(0), none);
            let one = rig.frame();
            follow(&rig, &one, mode, "a click on band 1");
            let ctrl = Modifiers { ctrl: true, ..none };
            rig.click(rig.at(2), ctrl);
            let two = rig.frame();
            follow(&rig, &two, mode, "Ctrl+click on band 3");
            assert_eq!(rig.app.state().selection.len(), 2, "1 and 3 selected");
            for (i, mark) in [(0, true), (1, false)] {
                let c = rig.centre(i);
                let n = differ_on(&one, &two, c, &dot_px(mark));
                assert_eq!(n, 0, "{mode:?}: band {i}'s dot unchanged");
            }
            let alt = Modifiers { alt: true, ..none };
            rig.click(rig.at(1), alt);
            let bypassed = rig.frame();
            let id = BandId::new(1).expect("band");
            assert!(
                !rig.app.state().snapshot.band(id).params.enabled,
                "bypassed"
            );
            let c = rig.centre(1);
            let n = differ_on(&two, &bypassed, c, &dot_px(false));
            assert!(n > 0, "{mode:?}: band 2's dot changed");
            for i in [0, 2] {
                let c = rig.centre(i);
                let n = differ_on(&two, &bypassed, c, &dot_px(true));
                assert_eq!(n, 0, "{mode:?}: band {i}'s dot kept");
            }

            let mut rig = AppRig::new(&scene(&bands, &[]), mode);
            // From above right (the background, well over the summed curve, which passes ≈ 20 px
            // over band 2's node) to just past the node: the rectangle (drawn over every layer)
            // covers the node but not the ring's left and bottom pixels, read through no veil.
            let (x, y) = rig.at(1);
            rig.button_down((x + 20.0, y - 60.0), none);
            rig.move_to((x + 10.0, y - 50.0));
            rig.move_to((x - 3.0, y + 3.0));
            let lasso = rig.frame();
            assert!(rig.app.state().lasso.is_some(), "lasso: held");
            assert_eq!(
                rig.app.state().used_bands().len(),
                3,
                "lasso: nothing created"
            );
            assert!(rig.app.state().selection.contains(id), "lasso: band 2 live");
            assert_eq!(rig.app.state().selection.len(), 1, "lasso: band 2 alone");
            for d in [(-9, 0), (0, 9)] {
                let p = px(&lasso, rig.centre(1), d);
                assert!(
                    is_ink(p, mode),
                    "{mode:?}: lasso: band 2's ring at {d:?}: {p:?}"
                );
            }
            for i in [0, 2] {
                let c = rig.centre(i);
                assert!(
                    !marked(&lasso, c, mode),
                    "{mode:?}: lasso: band {i} unmarked"
                );
            }
            rig.button_up((x - 3.0, y + 3.0));

            let mut rig = AppRig::new(&scene(&bands, &[]), mode);
            let (x, y) = rig.at(2);
            let zero = rig.layout().y_of_db(0.0);
            rig.button_down((x - 120.0, zero + 10.0), none);
            rig.move_to((x - 110.0, zero));
            rig.move_to((x + 120.0, y + 12.0));
            let curve = rig.frame();
            assert!(rig.app.state().lasso.is_some(), "a lasso held");
            assert_eq!(rig.app.state().used_bands().len(), 3, "nothing created");
            assert!(
                rig.app.state().selection.is_empty(),
                "the curve alone selects none"
            );
            follow(&rig, &curve, mode, "lasso over band 3's curve only");
            rig.button_up((x + 120.0, y + 12.0));
        }
    }

    /// At once, and "after Undo / Redo the marks follow", through
    /// the app, both modes: band 1 (Bell 1.5 kHz +4 dB) selected, band 2 (4 kHz) not; band 1's
    /// dot dragged 20 px up and released (one undo state); after Undo band 1 is back at its
    /// place and selected (the row's first case) and the next frame marks it there and not
    /// band 2; after Redo the same at its dragged place.
    #[test]
    fn marks_follow_undo_and_redo() {
        let bands = [bell_slot(1500.0, 4.0, true), bell_slot(4000.0, 4.0, true)];
        for mode in MODES {
            let mut rig = AppRig::new(&scene(&bands, &[0]), mode);
            let place = rig.centre(0);
            let from = rig.at(0);
            rig.button_down(from, Modifiers::default());
            rig.move_to((from.0, from.1 - 20.0));
            rig.button_up((from.0, from.1 - 20.0));
            let dragged = rig.centre(0);
            assert!(dragged.1 < place.1 - 10, "dragged up");
            rig.app.update(crate::app::Message::Undo);
            assert_eq!(rig.centre(0), place, "undone");
            let undone = rig.frame();
            assert!(
                marked(&undone, place, mode),
                "{mode:?}: Undo: band 1 marked"
            );
            assert!(
                !marked(&undone, rig.centre(1), mode),
                "{mode:?}: band 2 not"
            );
            rig.app.update(crate::app::Message::Redo);
            assert_eq!(rig.centre(0), dragged, "redone");
            let redone = rig.frame();
            assert!(
                marked(&redone, dragged, mode),
                "{mode:?}: Redo: band 1 marked"
            );
            assert!(
                !marked(&redone, rig.centre(1), mode),
                "{mode:?}: band 2 not"
            );
        }
    }

    /// The stem for the tilts ("from a Tilt Shelf's or an Even Tilt's node to
    /// its curve at f, the 0 dB row"; "on a band-colour stem"; before part d3 the tilts
    /// had none), both modes: a Tilt Shelf and an Even Tilt at 1 kHz +3 dB (node at (f, +3 dB)):
    /// the stem's rectangle ends on the row before the 0 dB row (`stem_rect`, as a cut's ends
    /// before its curve's) and its rows 11 … 30 below the centre, columns − 1 and 0, are the line
    /// at `--op-stem` over the ground (± 2); bypassed (its curve flat through 0 dB): dashed at
    /// `--op-dim` — rows 10 … 13 the line at 0.38, row 16 the ground.
    #[test]
    fn tilt_dot_stem() {
        let tilt = |shape: Shape, enabled: bool| BandSlot {
            params: BandParams {
                shape,
                ..bell_slot(1000.0, 3.0, enabled).params
            },
            ..bell_slot(1000.0, 3.0, enabled)
        };
        let layout = probe_layout();
        let zero = layout.y_of_db(0.0).round();
        for shape in [Shape::TiltShelf, Shape::FlatTilt] {
            let slot = tilt(shape, true);
            let r = nodes::stem_rect(&slot.params, &layout).expect("a tilt's stem");
            assert_eq!(
                f64::from(r.y + r.height),
                zero,
                "{shape:?}: to the 0 dB row"
            );
            let c = probe_centre(&[slot], 0);
            assert!(r.height > 40.0, "{shape:?}: {r:?}");
            for mode in MODES {
                let ground = probe_with(&[], (&[], &[]), Fades::default(), false, mode);
                let at = |img: &Rendered, a: f64, rows: &[i32], what: &str| {
                    for &dy in rows {
                        for dx in [-1, 0] {
                            let want = over(line_1(mode), a, px(&ground, c, (dx, dy)));
                            let what = format!("{mode:?} {shape:?} {what} ({dx}, {dy})");
                            assert_near(px(img, c, (dx, dy)), want, TRANSLUCENT, &what);
                        }
                    }
                };
                let img = probe_with(&[slot], (&[], &[]), Fades::default(), false, mode);
                let rows: Vec<i32> = (11..=30).collect();
                at(&img, op_stem(mode), &rows, "stem");
                let off = tilt(shape, false);
                let img = probe_with(&[off], (&[], &[]), Fades::default(), false, mode);
                at(&img, 0.38, &[10, 11, 12, 13], "dash");
                at(&img, 0.0, &[16], "gap");
            }
        }
    }

    /// Not a check: writes the d3 states for the design audit — the deselect fade at 1, 0.5, 0
    /// and the idle fade at 0, 0.5, 1 ([`Probe`] frames, band 1 Bell 1.5 kHz +6 dB with band 2 at
    /// rest beside it), the tilts' stems, the held ring and a group drag through the app, the
    /// dots beyond ±range, the dots at 920 × 384 and 1899 × 1139, a selection (1 and 3 of three)
    /// — each a 1:1 crop, to `$DOTS_D3_RENDERS/<mode>-<state>.png` (committed under
    /// the scene folder of the d3 states). By hand: `DOTS_D3_RENDERS=<dir> cargo test -p
    /// sauceeq-ui --features render -- --ignored d3_state_renders`.
    #[test]
    #[ignore = "writes the design audit's renders; run by hand"]
    fn d3_state_renders() {
        let Some(dir) = std::env::var_os("DOTS_D3_RENDERS") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let crop = |img: &Rendered, (x, y): (i32, i32), (w, h): (i32, i32)| {
            let x0 = (x - w / 2).clamp(0, img.width as i32 - w);
            let y0 = (y - h / 2).clamp(0, img.height as i32 - h);
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for row in y0..y0 + h {
                let i = ((row as u32 * img.width + x0 as u32) * 4) as usize;
                rgba.extend_from_slice(&img.rgba[i..i + (w * 4) as usize]);
            }
            let (width, height) = (w as u32, h as u32);
            Rendered {
                width,
                height,
                rgba,
            }
        };
        let write = |img: &Rendered, mode: Mode, state: &str| {
            let png = crate::scenes::render::encode_png(img).expect("png");
            let name = format!("{}-{state}.png", format!("{mode:?}").to_lowercase());
            crate::scenes::render::write_png(&dir.join(name), &png).expect("write");
        };
        let one = bell_slot(1500.0, 6.0, true);
        let c = probe_centre(&[one], 0);
        let two = bell_slot(probe_layout().freq_of_x(f64::from(c.0) + 30.0), 6.0, true);
        let pair = [one, two];
        let three = [
            bell_slot(300.0, 4.0, true),
            bell_slot(1500.0, 4.0, true),
            bell_slot(6000.0, 4.0, true),
        ];
        let tilt = |shape: Shape, f: f64, enabled: bool| BandSlot {
            params: BandParams {
                shape,
                ..bell_slot(f, 3.0, enabled).params
            },
            ..bell_slot(f, 3.0, enabled)
        };
        let tilts = [
            tilt(Shape::TiltShelf, 300.0, true),
            tilt(Shape::FlatTilt, 1000.0, true),
            tilt(Shape::TiltShelf, 3000.0, false),
        ];
        for mode in MODES {
            let small = (120, 60);
            for (state, f) in [
                ("deselect-1", (1u32, 1.0, 0.0)),
                ("deselect-0.5", (1, 0.5, 0.0)),
                ("deselect-0", (1, 0.0, 0.0)),
                ("idle-0", (0, 0.0, 0.0)),
                ("idle-0.5", (0, 0.0, 0.5)),
                ("idle-1", (0, 0.0, 1.0)),
            ] {
                let fades = Fades {
                    leaving: f.0,
                    mark: f.1,
                    idle: f.2,
                };
                let sel: &[u8] = if f.0 == 0 { &[0] } else { &[] };
                let img = probe_with(&pair, (sel, &[]), fades, false, mode);
                write(&crop(&img, (c.0 + 15, c.1), small), mode, state);
            }
            let img = probe_with(&tilts, (&[], &[]), Fades::default(), false, mode);
            let mid = probe_centre(&tilts, 1);
            write(
                &crop(&img, (mid.0, mid.1 + 60), (900, 200)),
                mode,
                "tilt-stems",
            );
            let mut rig = AppRig::new(&scene(&three, &[0, 1]), mode);
            let from = rig.at(1);
            rig.button_down(from, Modifiers::default());
            rig.move_to((from.0, from.1 - 10.0));
            let at = rig.centre(1);
            write(&crop(&rig.frame(), at, (700, 120)), mode, "group-drag-app");
            let mut rig = AppRig::new(&scene(&three, &[]), mode);
            let from = rig.at(2);
            rig.button_down(from, Modifiers::default());
            rig.move_to((from.0, from.1 - 10.0));
            let at = rig.centre(2);
            write(&crop(&rig.frame(), at, (120, 60)), mode, "held-app");
            let s = scene(&three, &[0, 2]);
            write(
                &crop(&shot(&s, mode), centre(&s, 1), (900, 120)),
                mode,
                "selection",
            );
            let probe = scene(&[], &[]);
            let range = probe.state.snapshot.display_range;
            let layout = Layout::new(probe.size, probe.regions, range, FreqView::full());
            let h = f64::from(probe.size.height);
            let beyond = [
                bell_slot(300.0, layout.db_of_y(28.5), true),
                bell_slot(1500.0, -20.0, true),
                bell_slot(6000.0, layout.db_of_y(h - 4.5), true),
            ];
            write(&shot(&scene(&beyond, &[1]), mode), mode, "beyond-range");
            let mut s = scene(&[one], &[]);
            let at = centre(&s, 0);
            s.state.cursor = Some(iced::Point::new(at.0 as f32 + 0.5, at.1 as f32 + 0.5));
            write(&crop(&shot(&s, mode), at, (240, 120)), mode, "pointed-at");
            for size in [SMALL_WINDOW, LARGE_WINDOW] {
                let s = scene_at(&three, &[1], size);
                let name = format!("size-{}x{}", size.width, size.height);
                write(
                    &crop(&shot(&s, mode), centre(&s, 1), (600, 120)),
                    mode,
                    &name,
                );
            }
        }
    }
}
