//! The reference regions' listing (conditions B6, 1-1d and
//! 1-1e of the layout reviews).
//!
//! Every field of [`Regions::REFERENCE`] as a measured literal with its cite, then the press
//! geometry the reference layout derives at 1187 × 712, each value reached through the function
//! the app runs for that press (`box_at`, `panel::buttons::hit`, the knob widget's `hit`,
//! `range::Place`, `menus::context::Laid` with the measure the context layer hands it,
//! `entry::rect`, `bar::layout::in_logo_tab`, `graph::geometry::over_control`,
//! `graph::draw::readout`), never through a measure this test makes itself. Where the
//! measurement is a whole column, a fit or a rule, or the value is SauceEQ's own (its words, its
//! font), the digits were printed from the code at main `63137268` (before any edit of part
//! B1-1); INFERRED values are labelled and carry no capture cite. A look or structure slice that
//! moves one of these values fails here: it must first split the value into a reference copy.
//! The value fields' press rows join this listing with part B1-3 (condition 3c), through the
//! box widget's own press path (`param_display::draw::target_at`).

/// A [`Press::LogoTab`] item with no outline would take no
/// press at all (`Item::hit_in` reads `outline.is_some_and(..)`), so every one in the product's
/// item table carries its outline (the reference table's: a const check in `second_layout`). The
/// count is the table's today: none (the product's logo takes no press, `Press::None`).
///
/// [`Press::LogoTab`]: crate::bar::layout::Press::LogoTab
#[test]
fn product_logo_tab_items_carry_their_outline() {
    use crate::bar::layout::{ITEMS, Press};

    let tabs: Vec<_> = ITEMS.iter().filter(|i| i.press == Press::LogoTab).collect();
    for item in &tabs {
        assert!(item.outline.is_some(), "{:?} has no outline", item.content);
    }
    assert_eq!(tabs.len(), 0);
}
