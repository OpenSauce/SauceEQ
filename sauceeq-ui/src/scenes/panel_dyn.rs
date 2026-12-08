//! The band controls of a dynamic band (`panel-dyn-*`): the section in each of its states, its
//! live line and bars with values reported, the shapes, the windows and the band menu's row.
//!
//! Band 2 is a Bell at 1 kHz, +3 dB, Q 1, selected, unless a scene names another; its live values
//! are what the backend would report for the state (the move computed by the law at Q 1).

use iced::{Point, Size};
use sauceeq_dsp::band::Shape;

use super::{PRODUCT_SIZE, SMALLEST_SIZE, Scene, SceneState, Step, band, band_id, on_dot_in};
use crate::backend::params::BandDynamics;
use crate::backend::{BandSlot, DynamicsLive, EqSnapshot};
use crate::panel::{Model, widget};
use crate::regions::Regions;

/// Live values: the move (dB), the detector's level and the threshold in use (dBFS).
const fn live(move_db: f64, level_dbfs: f64, threshold_dbfs: f64) -> Option<DynamicsLive> {
    Some(DynamicsLive {
        move_db,
        level_dbfs,
        threshold_dbfs,
    })
}

/// Auto on, level −20.5 over Auto's −24.15 (estimate −18): a move of −3.65 dB.
const MOVING: Option<DynamicsLive> = live(-3.65, -20.5, -24.15);

/// Made dynamic: Auto on, range −6 (the defaults).
fn auto() -> BandDynamics {
    BandDynamics {
        on: true,
        ..BandDynamics::default()
    }
}

/// Auto off, threshold −30.
fn manual() -> BandDynamics {
    BandDynamics {
        auto: false,
        ..auto()
    }
}

/// Free with corners `low_hz` / `high_hz`, Auto on.
fn free(low_hz: f64, high_hz: f64) -> BandDynamics {
    BandDynamics {
        free: true,
        low_hz,
        high_hz,
        ..auto()
    }
}

/// Band 2 (a `slot`, dynamic with `d`) selected, reporting `live`, in a `size` window.
fn build(
    id: &'static str,
    slot: BandSlot,
    d: BandDynamics,
    live: Option<DynamicsLive>,
    size: Size,
) -> Scene {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[1] = slot;
    snapshot.dynamics[1] = d;
    let state = SceneState {
        snapshot,
        live: live.map(|l| (band_id(1), l)).into_iter().collect(),
        selection: vec![band_id(1)],
        ..SceneState::default()
    };
    Scene {
        id,
        size,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// The scene `id` (one of [`IDS`]; an unknown id draws `moving`), the band controls of band 2:
///
/// - `moving`: Auto on, level −20.5, Auto's threshold −24.15, move −3.65 dB.
/// - `rest`: just made dynamic, nothing reported: `-INF dBFS`, Auto's floor `-46.0 dBFS`,
///   `0.00 dB`.
/// - `over`: Auto off, level −20 over −30: the range used up (move −6.00, the bar full).
/// - `knee`: Auto on, level −25 near Auto's −24.15: move −0.30 dB.
/// - `under`: Auto off, level −40 under −30: no move.
/// - `boost`: range +30, Auto off, level −27 over −30 in the knee: move +7.28 dB.
/// - `zero`: range 0: no move whatever the level.
/// - `free`, `crossed`, `low-corner`: the Free detector at 100 Hz … 10 kHz, 2400 Hz ≥ 900 Hz,
///   12 Hz … 3 kHz, moving.
/// - `gainless`: a Low Cut made dynamic: the section dimmed, no live line.
/// - `bypassed`: the band bypassed: the section dims with the knobs, no live line.
/// - `several`: bands 2 and 4 (3 kHz) dynamic and selected: the shown band's values.
/// - `low-shelf`, `high-shelf`, `tilt-shelf`, `even-tilt`: the section on each gain shape.
/// - `global-bypass`: the plug-in bypassed: nothing reported, the wells unchanged.
/// - `depth-0`: Depth 0: move 0 while the level and Auto's threshold stay live.
/// - `off`: Dynamic switched off with range 9 kept: the 441 block.
/// - `920x384`, `150`: `moving` in the smallest window and at 150 %.
/// - `band-menu`: `moving` with the band menu open on band 2's dot: its `Dynamic` row checked.
/// - `source-sidechain`: `moving` with the source on `Sidechain`, the host giving a key: the live
///   line is the key's level.
/// - `no-sidechain`: the source on `Sidechain`, the host giving no sidechain input, nothing
///   reported: the notice in the live line's place.
/// - `several-no-sidechain`: `no-sidechain` with band 4 (3 kHz, on `Input`) selected too: the
///   notice is the shown band's.
/// - `source-pointed`: `moving` with the pointer on the source's `Sidechain` cell (block-local
///   745, 52): the tint over the whole well.
/// - `no-sidechain-920x384`, `no-sidechain-150`: `no-sidechain` in the smallest window and at
///   150 %.
#[must_use]
pub fn scene(id: &'static str) -> Scene {
    let at = |shape: Shape, hz: f64, gain: f64, q: f64| band(shape, 12.0, hz, gain, q);
    let bell = at(Shape::Bell, 1000.0, 3.0, 1.0);
    let s = |slot: BandSlot, d: BandDynamics, l: Option<DynamicsLive>| {
        build(id, slot, d, l, PRODUCT_SIZE)
    };
    match id.trim_start_matches("panel-dyn-") {
        "rest" => s(bell, auto(), None),
        "over" => s(bell, manual(), live(-6.0, -20.0, -30.0)),
        "knee" => s(bell, auto(), live(-0.30, -25.0, -24.15)),
        "under" => s(bell, manual(), live(0.0, -40.0, -30.0)),
        "boost" => {
            let d = BandDynamics {
                range_db: 30.0,
                ..manual()
            };
            s(bell, d, live(7.28, -27.0, -30.0))
        }
        "zero" => {
            let d = BandDynamics {
                range_db: 0.0,
                ..manual()
            };
            s(bell, d, live(0.0, -20.0, -30.0))
        }
        "free" => s(bell, free(100.0, 10_000.0), MOVING),
        "crossed" => s(bell, free(2400.0, 900.0), MOVING),
        "low-corner" => s(bell, free(12.0, 3000.0), MOVING),
        "gainless" => s(at(Shape::LowCut, 1000.0, 0.0, 0.707), auto(), None),
        "bypassed" => {
            let mut off = bell;
            off.params.enabled = false;
            s(off, auto(), MOVING)
        }
        "several" => {
            let mut scene = s(bell, auto(), MOVING);
            let state = &mut scene.state;
            state.snapshot.bands[3] = at(Shape::Bell, 3000.0, -2.0, 1.0);
            state.snapshot.dynamics[3] = manual();
            state.selection.push(band_id(3));
            scene
        }
        "low-shelf" => s(at(Shape::LowShelf, 120.0, 3.0, 0.8), auto(), MOVING),
        "high-shelf" => s(at(Shape::HighShelf, 8000.0, -2.0, 0.7), auto(), MOVING),
        "tilt-shelf" => s(at(Shape::TiltShelf, 1000.0, 2.0, 0.7), auto(), MOVING),
        "even-tilt" => s(at(Shape::FlatTilt, 2000.0, 3.0, 0.707), auto(), MOVING),
        "global-bypass" => {
            let mut scene = s(bell, auto(), None);
            scene.state.snapshot.output.bypass = true;
            scene
        }
        "depth-0" => {
            let mut scene = s(bell, auto(), live(0.0, -20.5, -24.15));
            scene.state.snapshot.output.gain_scale = 0.0;
            scene
        }
        "off" => {
            let d = BandDynamics {
                on: false,
                range_db: 9.0,
                ..auto()
            };
            s(bell, d, None)
        }
        "920x384" => build(id, bell, auto(), MOVING, SMALLEST_SIZE),
        "150" => Scene {
            scale: 1.5,
            ..s(bell, auto(), MOVING)
        },
        "band-menu" => {
            let mut scene = s(bell, auto(), MOVING);
            let range = scene.state.snapshot.display_range;
            let dot = on_dot_in(&bell, range, scene.regions, scene.size);
            scene.state.steps = vec![Step::RightClick(dot)];
            scene
        }
        "source-sidechain" => s(bell, sidechain(), MOVING),
        "no-sidechain" => {
            let mut scene = s(bell, sidechain(), None);
            scene.state.no_sidechain = true;
            scene
        }
        "several-no-sidechain" => {
            let mut scene = s(bell, sidechain(), None);
            let state = &mut scene.state;
            state.snapshot.bands[3] = at(Shape::Bell, 3000.0, -2.0, 1.0);
            state.snapshot.dynamics[3] = manual();
            state.selection.push(band_id(3));
            state.no_sidechain = true;
            scene
        }
        "source-pointed" => {
            let mut scene = s(bell, auto(), MOVING);
            scene.state.cursor = Some(on_block(&scene, SOURCE_POINTED));
            scene
        }
        "no-sidechain-920x384" => {
            let mut scene = build(id, bell, sidechain(), None, SMALLEST_SIZE);
            scene.state.no_sidechain = true;
            scene
        }
        "no-sidechain-150" => {
            let mut scene = s(bell, sidechain(), None);
            scene.scale = 1.5;
            scene.state.no_sidechain = true;
            scene
        }
        _ => s(bell, auto(), MOVING),
    }
}

/// The pointer of `source-pointed`, block-local: the `Sidechain` cell's centre (709 + 74 / 2, 40
/// + 24 / 2).
const SOURCE_POINTED: (f32, f32) = (745.0, 52.0);

/// The window point of block-local `(x, y)` in `scene`'s block (the shown band's, as drawn).
fn on_block(scene: &Scene, (x, y): (f32, f32)) -> Point {
    let app = scene.app();
    let m = Model::of(app.state()).expect("a panel");
    let o = widget::origin(&m, scene.size, scene.regions).expect("the block fits");
    Point::new(o.x + x, o.y + y)
}

/// Auto on, the detector on the sidechain.
fn sidechain() -> BandDynamics {
    BandDynamics {
        sidechain: true,
        ..auto()
    }
}

/// Every `panel-dyn-*` id, in [`super::all`]'s order.
pub const IDS: [&str; 29] = [
    "panel-dyn-moving",
    "panel-dyn-rest",
    "panel-dyn-over",
    "panel-dyn-knee",
    "panel-dyn-under",
    "panel-dyn-boost",
    "panel-dyn-zero",
    "panel-dyn-free",
    "panel-dyn-crossed",
    "panel-dyn-low-corner",
    "panel-dyn-gainless",
    "panel-dyn-bypassed",
    "panel-dyn-several",
    "panel-dyn-low-shelf",
    "panel-dyn-high-shelf",
    "panel-dyn-tilt-shelf",
    "panel-dyn-even-tilt",
    "panel-dyn-global-bypass",
    "panel-dyn-depth-0",
    "panel-dyn-off",
    "panel-dyn-920x384",
    "panel-dyn-150",
    "panel-dyn-band-menu",
    "panel-dyn-source-sidechain",
    "panel-dyn-no-sidechain",
    "panel-dyn-several-no-sidechain",
    "panel-dyn-source-pointed",
    "panel-dyn-no-sidechain-920x384",
    "panel-dyn-no-sidechain-150",
];
