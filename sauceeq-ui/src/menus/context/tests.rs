//! The right-click menus: rows, placement, routing and actions.
//! The range drop-down's measured popup rules (the close, press and wheel rules of
//! `crate::menus::range`) stand in for the band menu's unmeasured ones (INFERRED).

use sauceeq_dsp::band::Shape::*;

use super::*;

// ---- Rows ------------------------------------------------------------------------------------

// ---- Placement -------------------------------------------------------------------------------

// ---- Routing (`Core`) ------------------------------------------------------------------------
// ---- The parameter box's ⌄ ------------------------------------
// ---- ContextMenu -----------------------------------------------------------------------------

// ---- Actions ---------------------------------------------------------------------------------

// ---- Clipboard ------------------------------------------------------------

// ---- Depth 2: a submenu row in a submenu (WINDOW-SIZE-IN-HELP part A) ------------------------
//
// Test-only rows (no product menu is three boxes deep yet): the rules of the approach note §2 and
// a review's conditions. A third box has no measured counterpart: these
// generalise the depth-1 rules above, and the rules the review marks INFERRED say so.

/// An action row.
fn act(label: &str, command: Command, enabled: bool) -> Row {
    Row::Action {
        label: label.to_owned(),
        command,
        enabled,
        checked: false,
    }
}

/// A three-deep menu: `Outer ▸` (row 2) holds `Inner ▸` (its row 3), whose box holds an enabled
/// row, a separator, a greyed row, a ▸ row (a fourth box never opens) and another enabled row;
/// `Other ▸` (its row 4) and `Second ▸` (row 3) are ▸ rows beside them.
pub(crate) fn deep_rows() -> Vec<Row> {
    let sub = |label: &str, rows: Vec<Row>| Row::Submenu {
        label: label.to_owned(),
        rows,
    };
    let high_cut = || act("High Cut", Command::Shape(HighCut), true);
    let inner = vec![
        act("Bell", Command::Shape(Bell), true),
        Row::Separator,
        act("Notch", Command::Shape(Notch), false),
        sub("Deeper", vec![high_cut()]),
        act("Low Shelf", Command::Shape(LowShelf), true),
    ];
    let outer = vec![
        act("Cut", Command::Cut, true),
        Row::Separator,
        act("Copy", Command::Copy, false),
        sub("Inner", inner),
        sub("Other", vec![high_cut()]),
    ];
    vec![
        act("Select All", Command::SelectAll, true),
        Row::Separator,
        sub("Outer", outer),
        sub("Second", vec![act("Copy All", Command::CopyAll, true)]),
        act("Delete All", Command::DeleteAll, true),
    ]
}
pub(crate) const BELL: RowAt = RowAt::Third(2, 3, 0);

// A6: the routing row numbers and `command_at` are one pair: every row of the three-deep menu
// round-trips, no two share a number; depth 0 and 1 are `i` and `65 536 · (i + 1) + j`;
// at depth 2 a separator, a greyed row and a ▸ row are frame (rule 2).
#[test]
fn routing_rows_round_trip_every_row_of_a_three_deep_menu() {
    let rows = deep_rows();
    let mut every = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        every.push(RowAt::Main(i));
        for (j, sub) in row.submenu().unwrap_or_default().iter().enumerate() {
            every.push(RowAt::Sub(i, j));
            let deep = sub.submenu().unwrap_or_default();
            every.extend((0..deep.len()).map(|k| RowAt::Third(i, j, k)));
        }
    }
    assert_eq!(every.len(), 5 + 5 + 1 + 5 + 1, "every row of the menu");
    let mut numbers: Vec<usize> = every.iter().map(|&at| routing_row(at)).collect();
    for (&at, &n) in every.iter().zip(&numbers) {
        assert_eq!(row_at(n), at, "{at:?} round-trips");
        let command = row_of(&rows, at).and_then(Row::command);
        assert_eq!(command_at(&rows, n), command, "{at:?}");
    }
    numbers.sort_unstable();
    numbers.dedup();
    assert_eq!(numbers.len(), every.len(), "distinct");
    // Depth 0 and 1, as before; one depth-2 number pinned.
    assert_eq!(routing_row(RowAt::Main(4)), 4);
    assert_eq!(routing_row(RowAt::Sub(2, 3)), 65_536 * 3 + 3);
    assert_eq!(routing_row(RowAt::Sub(0, 0)), 65_536);
    assert_eq!(
        routing_row(RowAt::Third(2, 3, 4)),
        65_536 * (65_536 * 3 + 4) + 4
    );
    assert_eq!(row_at(65_536 * 3 + 3), RowAt::Sub(2, 3));
    // A menu row past 255 (the preset list's 300th row) stays a menu row.
    assert_eq!(routing_row(RowAt::Main(300)), 300);
    assert_eq!(row_at(300), RowAt::Main(300));
    assert_eq!(row_at(MENU_ROWS - 1), RowAt::Main(65_534));
    // Rule 2 at depth 2.
    let path = Some((2, Some(3)));
    let spots: Vec<Spot> = (0..5).map(|k| spot(&rows, path, Hit::Third(k))).collect();
    let bell = Spot::Row(routing_row(BELL));
    let low_shelf = Spot::Row(routing_row(RowAt::Third(2, 3, 4)));
    let frame = Spot::Frame;
    assert_eq!(spots, [bell, frame, frame, frame, low_shelf]);
    assert_eq!(
        spot(&rows, Some((2, None)), Hit::Third(0)),
        frame,
        "no third box"
    );
}

// A8 (the review's rule, missing from the note): the third box opens beside its parent box's
// block in the list form, first row level with its parent row, on the side its parent box opened
// toward, and flips only when that side passes the 4 px margin. The list form (`widgets::list::
// FORM`), test rows and measure. At the window's right edge: the submenu flipped left, the
// third box continues left.
