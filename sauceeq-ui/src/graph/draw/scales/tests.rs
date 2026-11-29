//! Expected values are measured literals or the sizes derived
//! from them, never computed from the constant under test.
//!
//! The tests of Inter's label sizes and of the ink rows of 8-row caps were retired with the
//! designed type; the sizes are pinned by the theme's type-size test, the range value's text and
//! width by its drawn-widths test.
//!
//! The test of the two bordered meter tracks' 3-row corners (`METER_CORNER_RADIUS` 3) was
//! retired with them; the meter is one groove now, its radii and places pinned by the meter's own
//! tests.
//!
//! The label rows are kept here; the clause tests on the product layout are
//! `super::product_tests` (the layout guard's R2 keeps a pixel-free test that names the product in
//! a `*product_tests.rs` file). The reference layout's own label look has no test: it keeps no
//! look of its own.

/// The label rows: the frequency and gain labels (`--c-ink-2`) on their plates
/// (`--c-plot`) read 7.15 light / 9.18 dark (floor 4.5); the analyzer labels (`--c-anlz-label`)
/// on theirs meet 4.5 in both modes (the table gives no figure for that pair: printed).
#[test]
fn labels_on_their_plates() {
    use crate::theme::ds2_tests::contrast;
    use crate::theme::{DARK, LIGHT};
    for (mode, p, want) in [("light", LIGHT, 7.15), ("dark", DARK, 9.18)] {
        for (what, ink) in [("frequency", p.label_dim), ("gain", p.db_label)] {
            let c = contrast(ink, p.display_bg_mid);
            assert!((c - want).abs() < 0.01, "{mode} {what}: {c:.3}");
        }
        let c = contrast(p.scale_gray, p.display_bg_mid);
        println!("{mode}: anlz-label / plot {c:.2}");
        assert!(c >= 4.5, "{mode} analyzer: {c:.3}");
    }
}
