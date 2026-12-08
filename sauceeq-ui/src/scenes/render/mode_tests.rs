//! The mode test: the harness's
//! mode parameter reaches the display background, the app's own `view` applies its mode, and
//! nothing the test sets outlives it. Part (b), the demo scenes, is checked below too.

use std::panic::{AssertUnwindSafe, catch_unwind};

use iced::Color;

use super::{Backend, Rendered, render, render_in};
use crate::scenes::{by_id, default_empty};
use crate::theme::{self, DARK, LIGHT, Mode, Palette};

/// Opaque `#FF00FF`, the test palette's background (a sentinel, not a look value).
const MAGENTA: Color = Color::from_rgb8(0xFF, 0x00, 0xFF);

/// `stops` with every colour [`MAGENTA`], the positions kept.
const fn magenta(mut stops: [(f32, Color); 9]) -> [(f32, Color); 9] {
    let mut i = 0;
    while i < stops.len() {
        stops[i].1 = MAGENTA;
        i += 1;
    }
    stops
}

/// Criterion 5 (a)'s test palette: the light palette with the nine colours of
/// `display_bg_stops` opaque `#FF00FF`, the positions kept.
static SENTINEL: Palette = Palette {
    display_bg_stops: magenta(LIGHT.display_bg_stops),
    ..LIGHT
};

/// At least one pixel within 1 of `#FF00FF` in each 8-bit colour channel.
fn has_magenta(r: &Rendered) -> bool {
    r.rgba
        .as_chunks::<4>()
        .0
        .iter()
        .any(|p| p[0] >= 254 && p[1] <= 1 && p[2] >= 254)
}

fn tiny_skia(mode: Mode) -> Rendered {
    render_in(&default_empty(), Backend::TinySkia, mode).expect("render default-empty")
}

/// Criterion 5 (a): `default-empty` rendered light, then dark, with the test palette in place of
/// the light one; the dark render is the harness's dark path's, the light one shows the sentinel.
#[test]
fn mode_test_a_the_background_reads_the_current_modes_palette() {
    let (light, dark) = theme::with_light_palette(&SENTINEL, || {
        (tiny_skia(Mode::Light), tiny_skia(Mode::Dark))
    });
    let reference = render(&default_empty()).expect("render default-empty");
    assert!(dark == reference, "the dark render is `render`'s");
    assert!(
        light != reference,
        "the light render differs from the dark one"
    );
    assert!(
        has_magenta(&light),
        "the light render shows the test palette"
    );
    assert!(!has_magenta(&dark), "the dark render does not");
}

/// Criterion 5 (c): the test palette ends with its scope — after a panic inside it, and for a
/// thread started while it is live — so a light render gives the real light palette's pixels,
/// those of a light render taken before the override.
#[test]
fn mode_test_c_the_test_palette_does_not_outlive_its_scope() {
    // The real light palette's render, taken before any override: the comparison must hold
    // whatever the light values are (the diff review's condition 1).
    let light_reference = tiny_skia(Mode::Light);
    assert!(
        !has_magenta(&light_reference),
        "the real light palette has no sentinel"
    );
    let caught = catch_unwind(AssertUnwindSafe(|| {
        theme::with_light_palette(&SENTINEL, || {
            assert!(has_magenta(&tiny_skia(Mode::Light)));
            panic!("a test failing inside the override");
        })
    }));
    assert!(caught.is_err());
    assert!(tiny_skia(Mode::Light) == light_reference, "after the panic");
    let spawned = theme::with_light_palette(&SENTINEL, || {
        std::thread::spawn(|| tiny_skia(Mode::Light))
            .join()
            .expect("render thread")
    });
    assert!(
        spawned == light_reference,
        "on a thread started inside the scope"
    );
}

/// `Palette { display_bg_stops: …, band_hues: …, band_pops: …, the analyzer's stops: …,
/// <each opacity>: the light one's, <each other field>: MAGENTA }`, no `..`: a field added to
/// the palette fails to compile until it is listed. The seventeen opacities (b2, b3, g2) are not
/// colours: they keep `LIGHT`'s.
macro_rules! all_magenta {
    ($($field:ident),* $(,)?) => {
        Palette {
            display_bg_stops: magenta(LIGHT.display_bg_stops),
            band_hues: [MAGENTA; 8],
            band_pops: [MAGENTA; 8],
            analyzer_prism_fill: [MAGENTA; 7],
            analyzer_prism_line: [MAGENTA; 7],
            analyzer_prism_pre: [MAGENTA; 7],
            analyzer_heat_fill: [MAGENTA; 7],
            analyzer_heat_line: [MAGENTA; 7],
            analyzer_heat_pre: [MAGENTA; 7],
            band_curve_alpha: LIGHT.band_curve_alpha,
            node_stem_alpha: LIGHT.node_stem_alpha,
            fill_selected: LIGHT.fill_selected,
            fill_hover: LIGHT.fill_hover,
            fill_bypassed: LIGHT.fill_bypassed,
            fill_sum: LIGHT.fill_sum,
            panel_tint: LIGHT.panel_tint,
            param_display_tint: LIGHT.param_display_tint,
            plate_alpha: LIGHT.plate_alpha,
            dot_bypassed_alpha: LIGHT.dot_bypassed_alpha,
            dot_ko_alpha: LIGHT.dot_ko_alpha,
            dim_text_alpha: LIGHT.dim_text_alpha,
            well_hover: LIGHT.well_hover,
            well_press: LIGHT.well_press,
            lasso_fill_op: LIGHT.lasso_fill_op,
            solo_veil: LIGHT.solo_veil,
            dyn_span_op: LIGHT.dyn_span_op,
            dyn_det_op: LIGHT.dyn_det_op,
            $($field: MAGENTA,)*
        }
    };
}

/// Criterion 5 (b)'s test palette: the light palette with every colour opaque
/// `#FF00FF`, the background stops' positions kept.
static ALL_MAGENTA: Palette = all_magenta! {
    display_bg_top, display_bg_mid, display_bg_bottom, accent, label_dim, scale_gray, bypass_on,
    meter_bar, meter_hold, meter_clip, curve_edge, node_selected_ring,
    hover_readout_text,
    menu_bg, menu_text, menu_highlight,
    menu_highlight_text, tooltip_bg_bottom, tooltip_shadow, menu_border, bar_item_open_fill,
    param_box_bg, panel_bg, panel_text, panel_text_secondary, knob_body_top, knob_track,
    panel_ink_dim,
    knob_outline, param_box_value, param_display_body, param_display_outline,
    param_display_inner_border, param_display_sheen, param_display_cell_shade,
    param_display_cell_edge, param_display_value, param_display_solo, param_display_solo_on,
    param_display_delete, param_display_updown, param_display_icon, param_display_ctrl,
    param_display_menu, param_display_power_on, param_display_power_bypassed_placeholder,
    analyzer_fill, spike_analyzer_line, analyzer_post_line, bar_bg, bar_text,
    bar_text_dim, bar_text_disabled, bar_text_modified, status_bypass, status_blue, status_yellow,
    status_neutral, scene_node_mark_light,
    panel_menu_shadow,
    db_label, range_text, entry_caret, entry_selection,
    hoverpanel_fill, grid_minor, grid_decade, grid_zero_db, grid_near, bar_chip,
    ink,
    ink_2, dot_ink_dim, ink_3, sum_curve, sum_fill, meter_track, analyzer_pre_line, band_multi_pop,
    analyzer_twotone_pre_line, analyzer_twotone_post_line, analyzer_twotone_post_fill,
    analyzer_twotone_add_fill, analyzer_twotone_cut_fill,
    band_pop_text, panel_step_fill,
    menu_text_disabled, tooltip_text, tooltip_title, chip_hover, bar_chip_on, bar_chip_on_text,
    brand, brand_on, brand_hover, brand_press, well, bc_dyn_dim_on,
};

/// Criterion 5 (b): each of the three demo scenes and `default-empty`, rendered
/// light, then dark, with [`ALL_MAGENTA`] in place of the light palette: the light render differs
/// from the dark one (the mode reaches the scene), the dark one is `render`'s (no mode is left
/// over from the light render before it).
#[test]
fn mode_test_b_the_demo_scenes_read_the_current_modes_palette() {
    for id in [
        "entry-states",
        "knob-states",
        "overlay-states",
        "default-empty",
    ] {
        let scene = by_id(id).expect("a hashed scene");
        let in_mode = |mode| render_in(&scene, Backend::TinySkia, mode).expect("render");
        let (light, dark) =
            theme::with_light_palette(&ALL_MAGENTA, || (in_mode(Mode::Light), in_mode(Mode::Dark)));
        assert!(
            light != dark,
            "{id}: the light render differs from the dark one"
        );
        let reference = render(&scene).expect("render");
        assert!(dark == reference, "{id}: the dark render is `render`'s");
    }
}

/// Review condition 4 (the plug-in's path): `SauceApp::view` applies the app's own mode, so 5 (a)
/// does not pass on the harness's scope alone.
#[test]
fn the_apps_view_applies_its_mode() {
    let scene = default_empty();
    theme::with_light_palette(&SENTINEL, || {
        theme::in_mode(Mode::Dark, || {
            let _ = scene.app().with_mode(Mode::Light).view();
            assert!(
                *theme::palette() == SENTINEL,
                "a light app's view applies light"
            );
            let _ = scene.app().with_mode(Mode::Dark).view();
            assert!(*theme::palette() == DARK, "a dark app's view applies dark");
        });
    });
}
