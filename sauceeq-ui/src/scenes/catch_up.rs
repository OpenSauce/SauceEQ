//! Renders of built surfaces the design had not been checked against:
//!
//! - the analyzer and output drawers, the analyzer drawer's Range list, the preset list, the Help
//!   menu and the band controls' shape menu, each at the smallest window (920 × 384) and
//!   rasterised at 150 % — an existing scene with only its window size or scale changed (the Help
//!   menu's pointer re-stated on the smaller window's bar); what the product shows there is the
//!   scene, whether the surface fits or not;
//! - the drawers' controls pointed at and held pressed (the pointer, and a left press held there,
//!   reach the drawer layer's own state in the render pass);
//! - drawer states no scene showed: Pre off with Freeze on, the Tilt list, the output gain at its
//!   floor and at its top, Phase invert and Auto gain on;
//! - a selected Low Cut's band controls at a fractional slope and at Brickwall.
//!
//! Every pointer position is a named point measured from the product's layout at 1312 × 668
//! (`Control::rect`); the test pins each on its control.

use iced::Point;
use sauceeq_dsp::band::{Shape, Slope};

use super::{
    HELP_IN_ITEM, PRODUCT_SIZE, SMALLEST_SIZE, Scene, SceneState, Step, analyzer_list_open,
    analyzer_panel_open, band, band_id, help_menu_open, in_item, menu_scenes, output_panel_open,
    preset_list_open,
};
use crate::backend::params::OUTPUT_GAIN_MAX_DB;
use crate::hoverpanel::controls::Setting;
use crate::model::Hover;
use crate::regions::Regions;

/// The rasterising scale of the `…-150` scenes.
pub const SCALE_150: f32 = 1.5;

/// The centre of Range's value well in the open analyzer drawer at 1312 × 668 (its press area
/// 941 … 1065 × 67 … 93).
pub const RANGE_VALUE_AT: Point = Point::new(1003.0, 80.0);
/// The centre of Pre in the open analyzer drawer at 1312 × 668 (845 … 915 × 33 … 59).
pub const PRE_AT: Point = Point::new(880.0, 46.0);
/// The centre of the output knob in the open output drawer at 1312 × 668 (1087 … 1137 ×
/// 33 … 83).
pub const OUTPUT_KNOB_AT: Point = Point::new(1112.0, 58.0);
/// The centre of Phase invert in the open output drawer at 1312 × 668, rounded down to a whole
/// pixel (1087 … 1208 × 141 … 167).
pub const PHASE_INVERT_AT: Point = Point::new(1147.0, 154.0);

/// The fractional slope of `panel-slope-fractional`, dB/oct.
pub const FRACTIONAL_SLOPE: f32 = 21.7;

/// The analyzer drawer at 920 × 384.
#[must_use]
pub fn analyzer_panel_open_smallest() -> Scene {
    Scene {
        id: "analyzer-panel-open-920x384",
        size: SMALLEST_SIZE,
        ..analyzer_panel_open()
    }
}

/// The analyzer drawer at 150 %.
#[must_use]
pub fn analyzer_panel_open_150() -> Scene {
    Scene {
        id: "analyzer-panel-open-150",
        scale: SCALE_150,
        ..analyzer_panel_open()
    }
}

/// The analyzer drawer with Range's list open, at 920 × 384.
#[must_use]
pub fn analyzer_list_open_smallest() -> Scene {
    Scene {
        id: "analyzer-list-open-920x384",
        size: SMALLEST_SIZE,
        ..analyzer_list_open()
    }
}

/// The analyzer drawer with Range's list open, at 150 %.
#[must_use]
pub fn analyzer_list_open_150() -> Scene {
    Scene {
        id: "analyzer-list-open-150",
        scale: SCALE_150,
        ..analyzer_list_open()
    }
}

/// The output drawer (gain −12 dB) at 920 × 384.
#[must_use]
pub fn output_panel_open_smallest() -> Scene {
    Scene {
        id: "output-panel-open-920x384",
        size: SMALLEST_SIZE,
        ..output_panel_open()
    }
}

/// The output drawer (gain −12 dB) at 150 %.
#[must_use]
pub fn output_panel_open_150() -> Scene {
    Scene {
        id: "output-panel-open-150",
        scale: SCALE_150,
        ..output_panel_open()
    }
}

/// The preset list (three saved presets, `Flat` loaded) at 920 × 384.
#[must_use]
pub fn preset_list_open_smallest() -> Scene {
    Scene {
        id: "preset-list-open-920x384",
        size: SMALLEST_SIZE,
        ..preset_list_open()
    }
}

/// The preset list (three saved presets, `Flat` loaded) at 150 %.
#[must_use]
pub fn preset_list_open_150() -> Scene {
    Scene {
        id: "preset-list-open-150",
        scale: SCALE_150,
        ..preset_list_open()
    }
}

/// The Help menu (previews switched off, the menu opened again) at 920 × 384, the pointer on
/// the Help item where it stands in that window (the item is right-anchored).
#[must_use]
pub fn help_menu_open_smallest() -> Scene {
    let base = help_menu_open();
    let mut scene = Scene {
        id: "help-menu-open-920x384",
        size: SMALLEST_SIZE,
        ..base
    };
    let help = crate::bar::layout::HELP;
    scene.state.cursor = Some(in_item(scene.regions, help, HELP_IN_ITEM, SMALLEST_SIZE));
    scene
}

/// The Help menu (previews switched off, the menu opened again) at 150 %.
#[must_use]
pub fn help_menu_open_150() -> Scene {
    Scene {
        id: "help-menu-open-150",
        scale: SCALE_150,
        ..help_menu_open()
    }
}

/// The shape menu of a selected Bell at 1 kHz at 920 × 384.
#[must_use]
pub fn shape_menu_open_smallest() -> Scene {
    let [shape, ..] = menu_scenes();
    Scene {
        id: "shape-menu-open-920x384",
        size: SMALLEST_SIZE,
        ..shape
    }
}

/// The shape menu of a selected Bell at 1 kHz at 150 %.
#[must_use]
pub fn shape_menu_open_150() -> Scene {
    let [shape, ..] = menu_scenes();
    Scene {
        id: "shape-menu-open-150",
        scale: SCALE_150,
        ..shape
    }
}

/// `base` renamed `id`, the pointer at `at`, a left press held there when `pressed`. The display
/// beneath hovers nothing: a live drawer levitates the pointer for the layers beneath it
/// (`hoverpanel::layer`, its phases), so the display's hover is the cleared one, not the
/// creation preview a move sent straight to the display would make.
fn pointed(id: &'static str, base: Scene, at: Point, pressed: bool) -> Scene {
    let state = SceneState {
        cursor: Some(at),
        held_press: pressed.then_some(at),
        hover: Some(Hover::default()),
        ..base.state
    };
    Scene { id, state, ..base }
}

/// The analyzer drawer open, the pointer on Range's value well.
#[must_use]
pub fn analyzer_panel_value_pointed() -> Scene {
    let base = analyzer_panel_open();
    pointed("analyzer-panel-value-pointed", base, RANGE_VALUE_AT, false)
}

/// The analyzer drawer open, a left press held on Pre (the press reaches the drawer's look only;
/// Pre stays on).
#[must_use]
pub fn analyzer_panel_pre_pressed() -> Scene {
    let base = analyzer_panel_open();
    pointed("analyzer-panel-pre-pressed", base, PRE_AT, true)
}

/// The output drawer open (gain −12 dB), the pointer on the knob in the render's one frame: the
/// value tooltip's arrival is stamped, nothing of it drawn.
#[must_use]
pub fn output_panel_knob_pointed() -> Scene {
    let base = output_panel_open();
    pointed("output-panel-knob-pointed", base, OUTPUT_KNOB_AT, false)
}

/// The output drawer open (gain −12 dB), a left press held on Phase invert (the press reaches
/// the drawer's look only; Phase invert stays off).
#[must_use]
pub fn output_panel_phase_pressed() -> Scene {
    let base = output_panel_open();
    pointed("output-panel-phase-pressed", base, PHASE_INVERT_AT, true)
}

/// The analyzer drawer open with Pre off and Freeze on, Post on (the instance's analyzer
/// settings, as a click on each leaves them).
#[must_use]
pub fn analyzer_panel_pre_off_freeze_on() -> Scene {
    let mut scene = analyzer_panel_open();
    scene.id = "analyzer-panel-pre-off-freeze-on";
    scene.state.snapshot.analyzer.pre = false;
    scene.state.snapshot.analyzer.freeze = true;
    scene
}

/// The analyzer drawer open with Tilt's list open (the tallest list).
#[must_use]
pub fn analyzer_tilt_list_open() -> Scene {
    let mut scene = analyzer_panel_open();
    scene.id = "analyzer-tilt-list-open";
    scene.state.steps = vec![Step::AnalyzerPanel, Step::AnalyzerList(Setting::Tilt)];
    scene
}

/// The output drawer open with `gain_db`, renamed `id`.
fn output_at(id: &'static str, gain_db: f64) -> Scene {
    let mut scene = output_panel_open();
    scene.id = id;
    scene.state.snapshot.output.gain_db = gain_db;
    scene
}

/// The output drawer open, the gain at its floor (`-INF dB`).
#[must_use]
pub fn output_panel_gain_floor() -> Scene {
    output_at("output-panel-gain-floor", f64::NEG_INFINITY)
}

/// The output drawer open, the gain at its top (+36 dB).
#[must_use]
pub fn output_panel_gain_max() -> Scene {
    output_at("output-panel-gain-max", OUTPUT_GAIN_MAX_DB)
}

/// The output drawer open (gain −12 dB) with Phase invert and Auto gain on.
#[must_use]
pub fn output_panel_toggles_on() -> Scene {
    let mut scene = output_panel_open();
    scene.id = "output-panel-toggles-on";
    scene.state.snapshot.output.phase_invert = true;
    scene.state.snapshot.output.auto_gain = true;
    scene
}

/// Band 1 a Low Cut at 1 kHz, Q 1, at `slope`, selected: its band controls shown; renamed `id`.
fn low_cut_at(id: &'static str, slope: Slope) -> Scene {
    let mut slot = band(Shape::LowCut, 12.0, 1000.0, 0.0, 1.0);
    slot.params.slope = slope;
    let mut snapshot = SceneState::default().snapshot;
    snapshot.bands[0] = slot;
    let state = SceneState {
        snapshot,
        selection: vec![band_id(0)],
        ..SceneState::default()
    };
    Scene {
        id,
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

/// A selected Low Cut at 21.7 dB/oct: its slope text `21.7 dB/oct`.
#[must_use]
pub fn panel_slope_fractional() -> Scene {
    let slope = Slope::DbPerOct(FRACTIONAL_SLOPE);
    low_cut_at("panel-slope-fractional", slope)
}

/// A selected Low Cut at Brickwall: its slope text `Brickwall`.
#[must_use]
pub fn panel_slope_brickwall() -> Scene {
    low_cut_at("panel-slope-brickwall", Slope::Brickwall)
}

/// Every scene of this file, in the order `scenes::all` lists them.
#[must_use]
pub fn scenes() -> Vec<Scene> {
    vec![
        analyzer_panel_open_smallest(),
        analyzer_panel_open_150(),
        analyzer_list_open_smallest(),
        analyzer_list_open_150(),
        output_panel_open_smallest(),
        output_panel_open_150(),
        preset_list_open_smallest(),
        preset_list_open_150(),
        help_menu_open_smallest(),
        help_menu_open_150(),
        shape_menu_open_smallest(),
        shape_menu_open_150(),
        analyzer_panel_value_pointed(),
        analyzer_panel_pre_pressed(),
        output_panel_knob_pointed(),
        output_panel_phase_pressed(),
        analyzer_panel_pre_off_freeze_on(),
        analyzer_tilt_list_open(),
        output_panel_gain_floor(),
        output_panel_gain_max(),
        output_panel_toggles_on(),
        panel_slope_fractional(),
        panel_slope_brickwall(),
    ]
}

/// The scenes the light renders are written for: existing scenes and this file's, by id.
pub const LIGHT_IDS: [&str; 15] = [
    "preset-list-open",
    "preset-save-failed",
    "preset-delete-confirm",
    "analyzer-panel-open",
    "analyzer-list-open",
    "output-panel-open",
    "about-view",
    "panel-slope-fractional",
    "fade-block-mid",
    "fade-block-dyn-mid",
    "fade-block-multi-mid",
    "fade-block-curve-mid",
    "fade-block-curve-quarter",
    "fade-analyzer-panel-mid",
    "fade-output-panel-mid",
];

/// Writes `sauceeq-ui/scenes/<id>/light-sauceeq.png` for each of [`LIGHT_IDS`]: the scene drawn in
/// the light mode (not hashed; the README's `light-*` form). Run by hand with `--ignored`.
#[cfg(feature = "render")]
#[test]
#[ignore = "writes the light renders into the scene directories; run by hand"]
fn catch_up_light_renders() {
    use super::render::{Backend, encode_png, render_in, write_png};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenes");
    for id in LIGHT_IDS {
        let scene = super::by_id(id).expect("a registered scene");
        let img = render_in(&scene, Backend::TinySkia, crate::theme::Mode::Light).expect("render");
        let png = encode_png(&img).expect("encode");
        write_png(&dir.join(id).join("light-sauceeq.png"), &png).expect("write");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hoverpanel::controls::{Control, control_at};
    use crate::hoverpanel::{Phase, Which};
    use crate::menus::MenuKind;
    use crate::menus::context::Target;
    use sauceeq_dsp::units::format::format_slope;

    /// What a scene claims its app shows.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Shows {
        /// This drawer shown at rest (α 1), no other, no list open.
        Drawer(Which),
        /// The analyzer drawer at rest with this setting's list open.
        List(Setting),
        /// The preset list open.
        Presets,
        /// The Help menu open, its item drawn pressed.
        Help,
        /// The shape menu open on band 1's controls.
        ShapeMenu,
        /// Band 1 selected, nothing open, its slope text this.
        Slope(&'static str),
    }

    /// Where a scene's pointer is: on this drawer's control at this point, a press held there
    /// when `true`.
    type Pointer = Option<(Which, Control, Point, bool)>;

    /// The Help item's point at 920 × 384: the right-anchored item stands 392 px further left
    /// than at the default window ((1294, 12), `help_menu_open`'s pointer).
    const HELP_AT_SMALLEST: Point = Point::new(902.0, 12.0);

    /// Each scene shows the state its id names, at the size and scale it names.
    #[test]
    #[allow(clippy::too_many_lines)] // one table of 23 scenes and the checks they share
    fn catch_up_scenes_show_their_state() {
        use Shows::{Drawer, Help, List, Presets, ShapeMenu};
        crate::theme::load_fonts();
        let (an, out) = (Which::Analyzer, Which::Output);
        let range_pointed = Some((an, Control::Setting(Setting::Range), RANGE_VALUE_AT, false));
        let cases: [(&str, Shows, Pointer); 23] = [
            ("analyzer-panel-open-920x384", Drawer(an), None),
            ("analyzer-panel-open-150", Drawer(an), None),
            ("analyzer-list-open-920x384", List(Setting::Range), None),
            ("analyzer-list-open-150", List(Setting::Range), None),
            ("output-panel-open-920x384", Drawer(out), None),
            ("output-panel-open-150", Drawer(out), None),
            ("preset-list-open-920x384", Presets, None),
            ("preset-list-open-150", Presets, None),
            ("help-menu-open-920x384", Help, None),
            ("help-menu-open-150", Help, None),
            ("shape-menu-open-920x384", ShapeMenu, None),
            ("shape-menu-open-150", ShapeMenu, None),
            ("analyzer-panel-value-pointed", Drawer(an), range_pointed),
            (
                "analyzer-panel-pre-pressed",
                Drawer(an),
                Some((an, Control::Pre, PRE_AT, true)),
            ),
            (
                "output-panel-knob-pointed",
                Drawer(out),
                Some((out, Control::OutputKnob, OUTPUT_KNOB_AT, false)),
            ),
            (
                "output-panel-phase-pressed",
                Drawer(out),
                Some((out, Control::PhaseInvert, PHASE_INVERT_AT, true)),
            ),
            ("analyzer-panel-pre-off-freeze-on", Drawer(an), None),
            ("analyzer-tilt-list-open", List(Setting::Tilt), None),
            ("output-panel-gain-floor", Drawer(out), None),
            ("output-panel-gain-max", Drawer(out), None),
            ("output-panel-toggles-on", Drawer(out), None),
            ("panel-slope-fractional", Shows::Slope("21.7 dB/oct"), None),
            ("panel-slope-brickwall", Shows::Slope("Brickwall"), None),
        ];
        let scenes = scenes();
        let ids: Vec<&str> = scenes.iter().map(|s| s.id).collect();
        let named: Vec<&str> = cases.iter().map(|c| c.0).collect();
        assert_eq!(ids, named);
        let all = crate::scenes::all();
        for (scene, (id, shows, pointer)) in scenes.iter().zip(cases) {
            assert!(all.iter().any(|s| s == scene), "{id}: listed in `all`");
            let (size, scale) = if id.ends_with("-920x384") {
                (SMALLEST_SIZE, 1.0)
            } else if id.ends_with("-150") {
                (PRODUCT_SIZE, SCALE_150)
            } else {
                (PRODUCT_SIZE, 1.0)
            };
            assert_eq!((scene.size, scene.scale), (size, scale), "{id}");
            assert_eq!(scene.check(), Ok(()), "{id}");
            if let Some((which, control, at, pressed)) = pointer {
                assert_eq!(scene.state.cursor, Some(at), "{id}: the pointer");
                let on = control_at(which, scene.regions, scene.size, at);
                assert_eq!(on, Some(control), "{id}: the pointer's control");
                assert_eq!(scene.state.held_press, pressed.then_some(at), "{id}: press");
            } else if !matches!(shows, Help) {
                assert_eq!(scene.state.cursor, None, "{id}: no pointer");
                assert_eq!(scene.state.held_press, None, "{id}: no press");
            }
            let app = scene.app();
            // Nothing beneath an open drawer hovers: no creation preview, no band, no readout.
            let hover = app.state().hover.unwrap_or_default();
            assert_eq!(hover, Hover::default(), "{id}: no hover");
            let panels = app.hover.panels();
            let drawer = |w| (panels.phase(w), panels.shown(w));
            let rest = (Phase::Shown, Some(1.0));
            let hidden = (Phase::Hidden, None);
            let (analyzer, output) = match shows {
                Drawer(Which::Analyzer) | List(_) => (rest, hidden),
                Drawer(Which::Output) => (hidden, rest),
                _ => (hidden, hidden),
            };
            assert_eq!(drawer(Which::Analyzer), analyzer, "{id}: analyzer drawer");
            assert_eq!(drawer(Which::Output), output, "{id}: output drawer");
            let list = match shows {
                List(setting) => Some(setting),
                _ => None,
            };
            assert_eq!(app.analyzer_list_open(), list, "{id}: analyzer list");
            let menu = app.context_menu().current().map(|o| o.target);
            match shows {
                Presets => assert_eq!(menu, Some(Target::Presets), "{id}"),
                Help => {
                    assert!(
                        matches!(menu, Some(Target::Help(Some(_)))),
                        "{id}: {menu:?}"
                    );
                    assert!(app.bar_state().help_open, "{id}: Help drawn pressed");
                }
                _ => assert_eq!(menu, None, "{id}: no context menu"),
            }
            let band_menu = crate::menus::Model::of(app.state(), scene.regions, app.menus());
            let band_menu = band_menu.map(|m| (m.open.kind, m.open.band));
            let want = (shows == ShapeMenu).then_some((MenuKind::Shape, band_id(0)));
            assert_eq!(band_menu, want, "{id}: shape menu");
            assert!(app.param_display().is_none(), "{id}: no box");
            if let Shows::Slope(text) = shows {
                let state = app.state();
                assert_eq!(state.selection.len(), 1, "{id}: one band selected");
                assert!(
                    state.selection.contains(band_id(0)),
                    "{id}: band 1 selected"
                );
                let params = state.snapshot.bands[0].params;
                assert_eq!(params.shape, Shape::LowCut, "{id}");
                assert_eq!(format_slope(params.slope), text, "{id}: the slope text");
            }
        }
        let help = help_menu_open_smallest();
        assert_eq!(help.state.cursor, Some(HELP_AT_SMALLEST));
        assert_eq!(
            help_menu_open_150().state.cursor,
            help_menu_open().state.cursor
        );
    }

    /// The drawer states the snapshot sets reach the app: Pre off with Post on and Freeze on; the
    /// knob's value text at the gain's floor and top (the bar's form); Phase invert and Auto gain
    /// on. The pressed scenes' presses change nothing in the app (Pre on, Phase invert off).
    #[test]
    fn catch_up_drawer_states_reach_the_app() {
        use crate::hoverpanel::output::knob::dial;
        crate::theme::load_fonts();
        let analyzer = |s: Scene| s.app().state().snapshot.analyzer.clone();
        let a = analyzer(analyzer_panel_pre_off_freeze_on());
        assert_eq!((a.pre, a.post, a.freeze), (false, true, true));
        let a = analyzer(analyzer_panel_pre_pressed());
        assert_eq!((a.pre, a.post, a.freeze), (true, true, false));
        let output = |s: Scene| s.app().state().snapshot.output.clone();
        let knob_text = |s: Scene| dial(Point::ORIGIN, output(s).gain_db, None).value;
        assert_eq!(knob_text(output_panel_gain_floor()), "-INF dB");
        assert_eq!(knob_text(output_panel_gain_max()), "+36 dB");
        assert_eq!(knob_text(output_panel_toggles_on()), "-12 dB");
        let o = output(output_panel_toggles_on());
        assert_eq!(
            (o.phase_invert, o.auto_gain, o.metering),
            (true, true, true)
        );
        let o = output(output_panel_phase_pressed());
        assert_eq!((o.phase_invert, o.auto_gain), (false, false));
    }
}
