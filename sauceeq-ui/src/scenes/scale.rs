//! Renders at 200 % and 300 %: the main view, an open drawer (the analyzer's), a band menu (the
//! shape menu, with a curve and the band controls) and a context-layer menu (`?`), each an
//! existing scene with only its id and scale changed, so each stands beside its base's 100 % and
//! 150 % renders.

use super::{Scene, analyzer_panel_open, default_empty, help_menu_open, menu_scenes};

/// The rasterising scale of the `…-200` scenes.
pub const SCALE_200: f32 = 2.0;
/// The rasterising scale of the `…-300` scenes.
pub const SCALE_300: f32 = 3.0;

/// `base` renamed `id`, rasterised at `scale`.
fn at(id: &'static str, scale: f32, base: Scene) -> Scene {
    Scene { id, scale, ..base }
}

/// The shape menu of a selected Bell at 1 kHz (`shape-menu-open`).
fn shape_menu_open() -> Scene {
    let [shape, ..] = menu_scenes();
    shape
}

/// This file's scenes, in order.
#[must_use]
pub fn scenes() -> Vec<Scene> {
    vec![
        at("default-empty-200", SCALE_200, default_empty()),
        at("default-empty-300", SCALE_300, default_empty()),
        at("analyzer-panel-open-200", SCALE_200, analyzer_panel_open()),
        at("analyzer-panel-open-300", SCALE_300, analyzer_panel_open()),
        at("shape-menu-open-200", SCALE_200, shape_menu_open()),
        at("shape-menu-open-300", SCALE_300, shape_menu_open()),
        at("help-menu-open-200", SCALE_200, help_menu_open()),
        at("help-menu-open-300", SCALE_300, help_menu_open()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hoverpanel::{Phase, Which};
    use crate::menus::MenuKind;
    use crate::menus::context::Target;
    use crate::scenes::{PRODUCT_SIZE, band_id};

    /// What a scene's base shows.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Shows {
        /// Nothing open.
        Nothing,
        /// The analyzer drawer shown at rest (α 1), no list open.
        Drawer,
        /// The shape menu open on band 1's controls.
        ShapeMenu,
        /// The Help menu open, its item drawn pressed.
        Help,
    }

    /// Each scene is its base at 1312 × 668 with only its id and scale changed (2 or 3 by its
    /// suffix), listed in `all`, and its app shows the base's state.
    #[test]
    fn scale_scenes_show_their_state() {
        use Shows::{Drawer, Help, Nothing, ShapeMenu};
        crate::theme::load_fonts();
        let cases: [(&str, Shows, Scene); 8] = [
            ("default-empty-200", Nothing, default_empty()),
            ("default-empty-300", Nothing, default_empty()),
            ("analyzer-panel-open-200", Drawer, analyzer_panel_open()),
            ("analyzer-panel-open-300", Drawer, analyzer_panel_open()),
            ("shape-menu-open-200", ShapeMenu, shape_menu_open()),
            ("shape-menu-open-300", ShapeMenu, shape_menu_open()),
            ("help-menu-open-200", Help, help_menu_open()),
            ("help-menu-open-300", Help, help_menu_open()),
        ];
        let scenes = scenes();
        let ids: Vec<&str> = scenes.iter().map(|s| s.id).collect();
        let named: Vec<&str> = cases.iter().map(|c| c.0).collect();
        assert_eq!(ids, named);
        let all = crate::scenes::all();
        for (scene, (id, shows, base)) in scenes.iter().zip(cases) {
            assert!(all.iter().any(|s| s == scene), "{id}: listed in `all`");
            let scale = if id.ends_with("-200") {
                2.0
            } else if id.ends_with("-300") {
                3.0
            } else {
                panic!("{id}: no scale suffix")
            };
            assert_eq!((scene.size, scene.scale), (PRODUCT_SIZE, scale), "{id}");
            assert_eq!(base.scale, 1.0, "{id}: the base is the 100 % scene");
            let renamed = Scene {
                id: base.id,
                scale: base.scale,
                ..scene.clone()
            };
            assert_eq!(renamed, base, "{id}: its base but for id and scale");
            assert_eq!(scene.check(), Ok(()), "{id}");
            let app = scene.app();
            let panels = app.hover.panels();
            let analyzer = (panels.phase(Which::Analyzer), panels.shown(Which::Analyzer));
            let want = if shows == Drawer {
                (Phase::Shown, Some(1.0))
            } else {
                (Phase::Hidden, None)
            };
            assert_eq!(analyzer, want, "{id}: analyzer drawer");
            assert_eq!(app.analyzer_list_open(), None, "{id}: no analyzer list");
            let menu = app.context_menu().current().map(|o| o.target);
            if shows == Help {
                assert!(
                    matches!(menu, Some(Target::Help(Some(_)))),
                    "{id}: {menu:?}"
                );
                assert!(app.bar_state().help_open, "{id}: Help drawn pressed");
            } else {
                assert_eq!(menu, None, "{id}: no context menu");
            }
            let band_menu = crate::menus::Model::of(app.state(), scene.regions, app.menus());
            let band_menu = band_menu.map(|m| (m.open.kind, m.open.band));
            let want = (shows == ShapeMenu).then_some((MenuKind::Shape, band_id(0)));
            assert_eq!(band_menu, want, "{id}: shape menu");
        }
    }
}
