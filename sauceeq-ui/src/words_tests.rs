//! The words' tests: every expected text is the words list's,
//! written here as a literal and
//! compared as a whole string with the constant the build draws. Measurements go through the
//! build's own `bar::draw::advance` and `widgets::menu::label_width` after
//! [`theme::load_fonts`]; no test builds a `SauceApp`. C1, C11 and C16 are withdrawn by the
//! slice (their texts are not built); the other numbers are the slice's.

use iced::Size;
use sauceeq_dsp::band::{BandId, BandParams, Shape};

use crate::backend::{DisplaySwitch, DisplaySwitches};
use crate::bar::draw::{advance, preset_name_text};
use crate::bar::layout::{ANALYZER_LABEL_TEXT, HELP_TEXT, TEXT_ROWS};
use crate::graph::draw::scales::text_size;
use crate::menus::context::Laid;
use crate::menus::context::items::{self, Command, Row};
use crate::menus::help;
use crate::menus::shape as shape_menu;
use crate::menus::window_size::Lists;
use crate::model::EqState;
use crate::panel::KnobId;
use crate::panel::constants::{VALUE_TEXT_FACE, VALUE_TEXT_PX};
use crate::panel::widget::LABEL_ROWS;
use crate::preset::{BUILT_IN, Preset, Store};
use crate::regions::Regions;
use crate::scenes::overlay_states::TIP_TITLE;
use crate::theme::{self, FONT, FONT_SEMIBOLD};
use crate::widgets::menu::label_width;

/// The reference window, 1187 × 712 (`bar/tests.rs` keeps its own private copy).
pub(crate) const REF: Size = Size::new(1187.0, 712.0);

/// An EQ holding `bands` (shape, frequency in Hz, gain in dB), each enabled.
fn eq_with(bands: &[(Shape, f64, f64)]) -> EqState {
    let mut eq = EqState::default();
    for &(shape, freq_hz, gain_db) in bands {
        eq.create_band(BandParams {
            freq_hz,
            gain_db,
            ..BandParams::default_for(shape)
        })
        .expect("a free band");
    }
    eq
}

/// Band `i` (0-based) bypassed.
fn bypass(eq: &mut EqState, i: u8) {
    let band = BandId::new(i).expect("band id");
    eq.snapshot.band_mut(band).params.enabled = false;
}

/// The rows' labels, `None` for a separator.
fn labels(rows: &[Row]) -> Vec<Option<&str>> {
    rows.iter().map(Row::label).collect()
}

/// A row's command, enabled or not (`Row::command` answers only for an enabled row).
fn command_of(row: &Row) -> Option<Command> {
    match row {
        Row::Action { command, .. } => Some(*command),
        _ => None,
    }
}

/// Whether no row of `rows` is drawn with a check.
fn none_checked(rows: &[Row]) -> bool {
    !rows
        .iter()
        .any(|r| matches!(r, Row::Action { checked: true, .. }))
}

/// The bar's text size and face ([`advance`] as the bars draw).
fn bar_advance(text: &str) -> f32 {
    advance(text, FONT, text_size(TEXT_ROWS))
}

// The built-in preset is `Flat`; it is the reserved name in any case.
#[test]
fn words_default_preset_is_flat() {
    assert_eq!(BUILT_IN, "Flat");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("words-tests-no-such-dir");
    assert!(!dir.exists(), "{} must not exist", dir.display());
    let store = Store::at(&dir);
    assert_eq!(store.list().names, ["Flat"]);
    assert_eq!(store.load("fLAT"), Ok(Preset::default()));
    assert!(!dir.exists(), "nothing is written");
}

// The knob labels.
#[test]
fn words_knob_labels() {
    assert_eq!(KnobId::ALL.map(KnobId::label), ["Freq", "Gain", "Q"]);
}

// The ten shape names in menu order; the ninth is `Even Tilt`.
#[test]
fn words_ninth_shape_is_even_tilt() {
    assert_eq!(
        Shape::ALL.map(Shape::name),
        [
            "Bell",
            "Low Shelf",
            "Low Cut",
            "High Shelf",
            "High Cut",
            "Notch",
            "Band Pass",
            "Tilt Shelf",
            "Even Tilt",
            "All Pass",
        ]
    );
}

// `Band`, a space, the number, " · " (U+00B7), the knob's label.
#[test]
fn words_tooltip_title_names_band_and_parameter() {
    assert_eq!(TIP_TITLE, "Band 1 \u{00B7} Slope");
}

// The band menu. A bypassed band's first row is held (§6 "Held"): its
// text is not asserted here (a reference test pins the build's).
#[test]
fn words_band_menu_texts() {
    let band = BandId::new(0).expect("band id");
    let mut eq = eq_with(&[(Shape::Bell, 1000.0, 6.0)]);
    let rows = items::band_rows(&eq, band, &[]);
    let want = [
        Some("Bypass"),
        Some("Dynamic"),
        Some("Flip gain"),
        None,
        Some("Shape"),
        Some("Slope"),
        None,
        Some("Cut"),
        Some("Copy"),
        Some("Paste"),
        None,
        Some("Delete"),
    ];
    assert_eq!(labels(&rows), want);
    assert!(none_checked(&rows), "no row checked at the top level");
    bypass(&mut eq, 0);
    let rows = items::band_rows(&eq, band, &[]);
    assert_eq!(rows[1].label(), Some("Dynamic"));
    assert_eq!(rows[2].label(), Some("Flip gain"));
    assert_eq!(command_of(&rows[0]), Some(Command::Bypass));
    let low_cut = eq_with(&[(Shape::LowCut, 50.0, 0.0)]);
    let rows = items::band_rows(&low_cut, band, &[]);
    assert!(!labels(&rows).contains(&Some("Flip gain")), "{rows:?}");
}

// The background menu (three rows built with
// `Flip all gains`, `Cut all bands`, `Copy all bands`; the band menu keeps
// `Flip gain`, `Cut`, `Copy`, `words_band_menu_texts`). Every band bypassed, row 2 is
// held: its text is not asserted here (a reference test pins the build's).
#[test]
fn words_background_menu_texts() {
    let mut eq = eq_with(&[(Shape::Bell, 1000.0, 6.0), (Shape::LowCut, 50.0, 0.0)]);
    let rows = items::background_rows(&eq, &[]);
    let want = [
        Some("Select all"),
        None,
        Some("Bypass all bands"),
        Some("Flip all gains"),
        None,
        Some("Cut all bands"),
        Some("Copy all bands"),
        Some("Paste"),
        None,
        Some("Delete all bands"),
    ];
    assert_eq!(labels(&rows), want);
    assert!(none_checked(&rows), "nothing checked");
    bypass(&mut eq, 0);
    let rows = items::background_rows(&eq, &[]);
    assert_eq!(rows[2].label(), Some("Bypass all bands"), "one bypassed");
    let rows = items::background_rows(&eq_with(&[]), &[]);
    assert_eq!(rows[2].label(), Some("Bypass all bands"), "no band");
    bypass(&mut eq, 1);
    let rows = items::background_rows(&eq, &[]);
    let read = [3, 5, 6, 9].map(|i| rows[i].label());
    let want = [
        "Flip all gains",
        "Cut all bands",
        "Copy all bands",
        "Delete all bands",
    ]
    .map(Some);
    assert_eq!(read, want, "both bypassed");
    assert_eq!(command_of(&rows[2]), Some(Command::BypassAll));
}

// The ? menu's five switch rows, found by command: `Hints` and `Frequency readout` (the
// menu's full form) beside the three before them.
#[test]
fn words_help_menu_texts() {
    let names: Vec<&str> = DisplaySwitch::ALL.iter().map(|&s| help::label(s)).collect();
    assert_eq!(
        names,
        [
            "Auto-expand range",
            "New-band preview",
            "Hover box",
            "Hints",
            "Frequency readout"
        ]
    );
    let rows = help::rows(DisplaySwitches::default(), None);
    for &s in DisplaySwitch::ALL {
        let row = rows
            .iter()
            .find(|r| command_of(r) == Some(Command::Switch(s)));
        let Some(Row::Action { label, checked, .. }) = row else {
            panic!("{s:?}: no row");
        };
        assert_eq!(label, help::label(s), "{s:?}");
        assert!(checked, "{s:?} is on by default");
    }
}

// The about view's texts (the version, licence, fonts and link rows) and the Help menu's row,
// letter for letter; each line in the face and size it is drawn in (`--fs-bar` / `--fw-bar`): the fonts line
// 263.63 and `MIT License` 66.44 (by advance sums), the link within the 270 column (about
// 190).
#[test]
fn words_about_texts() {
    use crate::about;
    use crate::bar::draw::{TEXT_FACE, TEXT_PX};
    assert_eq!(help::ABOUT, "About SauceEQ", "the Help menu's about row");
    assert_eq!(
        about::VERSION,
        env!("CARGO_PKG_VERSION"),
        "the version: the workspace's"
    );
    assert_eq!(about::LICENCE, "MIT License", "the licence row");
    assert_eq!(
        about::FONTS,
        "Nunito and Fredoka: SIL Open Font License 1.1",
        "the fonts row"
    );
    assert_eq!(about::LINK, "github.com/OpenSauce/SauceEQ", "the link row");
    theme::load_fonts();
    let line = |text| advance(text, TEXT_FACE, TEXT_PX);
    let (fonts, licence, link) = (line(about::FONTS), line(about::LICENCE), line(about::LINK));
    println!("about: fonts {fonts:.3}, licence {licence:.3}, link {link:.3}");
    assert!((fonts - 263.63).abs() <= 0.05, "fonts line {fonts}");
    assert!((licence - 66.44).abs() <= 0.05, "licence line {licence}");
    assert!(link + 6.0 <= 270.0, "the link in the column: {link}");
    let rows = help::rows(DisplaySwitches::default(), Some(&Lists::fresh()));
    let last = rows.last().expect("rows");
    assert_eq!(last.label(), Some("About SauceEQ"));
    assert_eq!(command_of(last), Some(Command::About));
}

// The `?` menu's `Analyzer colours ▸` row (its ▸ the submenu row's mark) and its list's four
// rows, letter for letter, in order; the row a submenu row of the third well, after `Window size`.
#[test]
fn words_analyzer_colours_texts() {
    use crate::graph::draw::analyzer::AnalyzerStyle;
    assert_eq!(help::ANALYZER_COLOURS, "Analyzer colours");
    let rows = help::rows(DisplaySwitches::default(), Some(&Lists::fresh()));
    let at = rows
        .iter()
        .position(|r| r.label() == Some("Analyzer colours"))
        .expect("the row");
    assert_eq!(rows[at - 1].label(), Some("Window size"));
    let list = rows[at].submenu().expect("a submenu row");
    let labels: Vec<_> = list.iter().filter_map(Row::label).collect();
    assert_eq!(labels, ["Grey", "Two-tone", "Prism", "Heat"]);
    let names: Vec<_> = AnalyzerStyle::ALL
        .iter()
        .map(|&s| items::style_label(s))
        .collect();
    assert_eq!(names, labels);
}

// Every new text fits its place's room whole. The test pins the inequalities and the
// menus' rooms on the product (re-stated by the list form); the measured values are printed.
#[test]
fn words_new_texts_fit_their_rooms() {
    theme::load_fonts();
    assert_eq!(preset_name_text("Flat", &Regions::PRODUCT, REF), "Flat");
    println!("Flat: advance {:.3}", bar_advance("Flat"));
    // Each text in the face and size it is drawn in: the shape well's name in
    // `VALUE_TEXT_FACE` (Nunito 850) at `VALUE_TEXT_PX` (`--fs-value` 12.5), every one of the ten
    // in the name room of 71 px — the longest `High Shelf`, 63.65 —;
    // the shape menu's rows in `FONT` at `menus::shape::NAME_ROWS`.
    let mut longest = ("", 0.0_f32);
    for shape in Shape::ALL {
        let name = shape.name();
        let width = advance(name, VALUE_TEXT_FACE, VALUE_TEXT_PX);
        println!("{name}: shape well's name {width:.3}");
        assert!(width <= 71.0, "shape well's name {name}: {width}");
        if width > longest.1 {
            longest = (name, width);
        }
    }
    assert_eq!(longest.0, "High Shelf");
    assert!(
        (longest.1 - 63.65).abs() <= 0.05,
        "High Shelf: {}",
        longest.1
    );
    let even_tilt = Shape::FlatTilt.name();
    let row = advance(even_tilt, FONT, text_size(shape_menu::NAME_ROWS));
    println!("{even_tilt}: menu row {row:.3}");
    assert!(row <= 58.0, "shape menu: {row}");
    for id in [KnobId::Freq, KnobId::Gain] {
        let width = advance(id.label(), FONT_SEMIBOLD, text_size(LABEL_ROWS));
        println!("{}: advance {width:.3}", id.label());
        assert!(width <= 56.0, "{}: {width}", id.label());
    }
    let band = BandId::new(0).expect("band id");
    let bell = eq_with(&[(Shape::Bell, 1000.0, 6.0)]);
    let mut bell_bypassed = bell.clone();
    bypass(&mut bell_bypassed, 0);
    let low_cut = eq_with(&[(Shape::LowCut, 50.0, 0.0)]);
    let two = eq_with(&[(Shape::Bell, 1000.0, 6.0), (Shape::LowCut, 50.0, 0.0)]);
    let mut one_bypassed = two.clone();
    bypass(&mut one_bypassed, 0);
    let mut both_bypassed = one_bypassed.clone();
    bypass(&mut both_bypassed, 1);
    let menus = [
        ("band, Bell", items::band_rows(&bell, band, &[])),
        (
            "band, Bell bypassed",
            items::band_rows(&bell_bypassed, band, &[]),
        ),
        ("band, Low Cut", items::band_rows(&low_cut, band, &[])),
        ("background, two", items::background_rows(&two, &[])),
        (
            "background, one bypassed",
            items::background_rows(&one_bypassed, &[]),
        ),
        (
            "background, none",
            items::background_rows(&eq_with(&[]), &[]),
        ),
        (
            "background, both bypassed",
            items::background_rows(&both_bypassed, &[]),
        ),
        (
            "help",
            help::rows(DisplaySwitches::default(), Some(&Lists::fresh())),
        ),
    ];
    // Re-stated by the list form: the product's rooms — at the token widths
    // (band 150, background 155, `?` 190, the shape submenu 150, the slope submenu
    // 124) a row's text has w − 46, 19 less on a submenu row, 26 less beside a shape mark
    // (78 at 150); each label measured as the list draws it.
    let product = &Regions::PRODUCT;
    let shape_rows = |rows: &[Row]| -> Vec<Row> {
        let sub = rows.iter().find(|r| r.label() == Some(items::SHAPE));
        sub.and_then(Row::submenu)
            .expect("the shape submenu")
            .to_vec()
    };
    let slope_rows = |rows: &[Row]| -> Vec<Row> {
        let sub = rows.iter().find(|r| r.label() == Some(items::SLOPE));
        sub.and_then(Row::submenu)
            .expect("the slope submenu")
            .to_vec()
    };
    let subs = [
        ("shape submenu", shape_rows(&menus[0].1), 150.0, 78.0),
        ("slope submenu, Bell", slope_rows(&menus[0].1), 124.0, 78.0),
        (
            "slope submenu, Low Cut",
            slope_rows(&menus[2].1),
            124.0,
            78.0,
        ),
    ];
    let tokens = [150.0, 150.0, 150.0, 155.0, 155.0, 155.0, 155.0, 190.0];
    assert_eq!(menus.len(), tokens.len(), "one width per menu");
    let tops = menus.iter().zip(tokens).map(|((menu, rows), w)| {
        let room = w - 46.0;
        (*menu, rows.clone(), w, room)
    });
    for (menu, rows, w, room) in tops.chain(subs) {
        let laid = Laid::on(&rows, product);
        assert_eq!(laid.size().width, w, "{menu}: the token width");
        for row in &rows {
            let Some(label) = row.label() else { continue };
            let room = match row {
                Row::Submenu { .. } => room - 19.0,
                _ => room,
            };
            let width = label_width(label);
            println!("{menu}: {label} {width:.3} in {room}");
            assert!(width <= room, "{menu}: {label} {width} in {room}");
        }
    }
    // `Copy all bands` in the background menu's 109.
    let copy_all = label_width(items::COPY_ALL);
    println!("Copy all bands: {copy_all:.3} in 109");
    assert!(copy_all <= 155.0 - 46.0, "{copy_all}");
}

// The voice's rules 2 and 3, their mechanical parts, on every text the words list changes (rows 6, 8, 11, 21,
// 22, 25, 34, 38, 40 – 42, 44 – 47, 53): no trailing ".", no two capitals in a row, no "!", no
// "…"; labels ≤ 12 characters, menu items ≤ 18, the tooltip title ≤ 16.
#[test]
fn words_new_texts_follow_the_voice() {
    let labels = [
        BUILT_IN,
        HELP_TEXT,
        ANALYZER_LABEL_TEXT,
        KnobId::Freq.label(),
        KnobId::Gain.label(),
        Shape::FlatTilt.name(),
    ];
    let menu_items = [
        items::INVERT_GAIN,
        items::BYPASS_ALL,
        items::INVERT_ALL,
        items::CUT_ALL,
        items::COPY_ALL,
        items::DELETE_ALL,
        help::label(DisplaySwitch::AutoRange),
        help::label(DisplaySwitch::Previews),
        help::label(DisplaySwitch::ParamBox),
        help::label(DisplaySwitch::Hints),
        help::label(DisplaySwitch::Readout),
    ];
    let groups = [
        ("label", &labels[..], 12),
        ("menu item", &menu_items[..], 18),
        ("tooltip title", &[TIP_TITLE][..], 16),
    ];
    for (kind, texts, most) in groups {
        for &text in texts {
            let chars: Vec<char> = text.chars().collect();
            assert!(!text.ends_with('.'), "{kind} {text:?}: trailing full stop");
            assert!(!text.contains('!'), "{kind} {text:?}: \"!\"");
            assert!(!text.contains('\u{2026}'), "{kind} {text:?}: \"…\"");
            let capitals = chars
                .windows(2)
                .any(|w| w[0].is_uppercase() && w[1].is_uppercase());
            assert!(!capitals, "{kind} {text:?}: two capitals in a row");
            assert!(chars.len() <= most, "{kind} {text:?}: over {most}");
        }
    }
}

/// L-8 (the failure message's texts 1 … 15 and the fallback): each case maps to its text letter for letter;
/// every text is ≤ 68 characters, ends with one full stop, holds no "!", "…", "you" or "please";
/// every block (the text's width + 41, `bar::message::size_of`) fits L-2's place at 920 × 384,
/// with and without the analyzer drawer: inside the window, under the name, clear of the drawer.
#[test]
fn ds_v02_l8_words() {
    use crate::bar::message::{Failure, Greyed, size_of, under_name};
    use crate::hoverpanel::Which;
    use crate::preset::PresetError as E;
    use crate::preset::store::NameRule as R;
    theme::load_fonts();
    let table: [(Failure, &str); 16] = [
        (
            Failure::Refused(Some(R::Empty)),
            "Not saved. The name is empty.",
        ),
        (
            Failure::Refused(Some(R::TooManyChars)),
            "Not saved. A name has 64 characters at most.",
        ),
        (
            Failure::Refused(Some(R::TooManyBytes)),
            "Not saved. The name is too long for a file.",
        ),
        (
            Failure::Refused(Some(R::ReservedChar)),
            "Not saved. No / \\ : * ? \" < > | in a name.",
        ),
        (
            Failure::Refused(Some(R::ControlChar)),
            "Not saved. No control characters in a name.",
        ),
        (
            Failure::Refused(Some(R::LeadingDot)),
            "Not saved. A name cannot start with a full stop.",
        ),
        (
            Failure::Refused(Some(R::TrailingDot)),
            "Not saved. A name cannot end with a full stop.",
        ),
        (
            Failure::Refused(Some(R::Flat)),
            "Not saved. Flat is the built-in preset\u{2019}s name.",
        ),
        (
            Failure::Refused(Some(R::DeviceName)),
            "Not saved. Windows keeps this name for itself.",
        ),
        (
            Failure::SaveFailed,
            "Not saved. The preset folder cannot be written to.",
        ),
        (
            Failure::LoadFailed,
            "Not loaded. The preset\u{2019}s file is gone or unreadable.",
        ),
        (
            Failure::Greyed(Greyed::Format),
            "Cannot load. A format this version does not read.",
        ),
        (
            Failure::Greyed(Greyed::NotPreset),
            "Cannot load. The file is not a readable preset.",
        ),
        (
            Failure::Greyed(Greyed::TooLarge),
            "Cannot load. The file is too large for a preset.",
        ),
        (
            Failure::DefaultFailed,
            "Not set as default. The preset folder cannot be written to.",
        ),
        (
            Failure::Refused(None),
            "Not saved. The name is not allowed.",
        ),
    ];
    // What the store reports maps to its case: the P-31 rule a name broke, a greyed file's error.
    assert_eq!(Failure::refused("Drums / room"), table[3].0);
    assert_eq!(Failure::refused(".x"), table[5].0);
    assert_eq!(Failure::refused("flat"), table[7].0);
    assert_eq!(Failure::refused("CON"), table[8].0);
    assert_eq!(Failure::refused("  "), table[0].0);
    assert_eq!(Failure::greyed(&E::Format(0)), table[11].0);
    assert_eq!(Failure::greyed(&E::Format(2)), table[11].0);
    assert_eq!(Failure::greyed(&E::Parse("x".to_owned())), table[12].0);
    assert_eq!(Failure::greyed(&E::TooLarge), table[13].0);

    let small = Size::new(920.0, 384.0);
    let regions = &Regions::PRODUCT;
    let drawer = crate::hoverpanel::layer::panel_rect(Which::Analyzer, regions, small);
    for (failure, want) in table {
        let text = failure.text();
        assert_eq!(text, want, "{failure:?}");
        let chars = text.chars().count();
        assert!(chars <= 68, "{text:?}: {chars} characters");
        assert!(
            text.ends_with('.') && !text.ends_with(".."),
            "{text:?}: one full stop"
        );
        let lower = text.to_lowercase();
        for banned in ["!", "\u{2026}", "please"] {
            assert!(!lower.contains(banned), "{text:?}: {banned:?}");
        }
        let words: Vec<&str> = lower
            .split(|c: char| !c.is_alphanumeric() && c != '\u{2019}')
            .collect();
        assert!(!words.contains(&"you"), "{text:?}: \"you\"");
        let size = size_of(text);
        assert!(size.width <= 371.0, "{text:?}: block {}", size.width);
        for drawers in [&[][..], &[drawer][..]] {
            let b = under_name(regions, small, size, drawers).expect("the name");
            assert!(
                b.x >= 4.0 && b.x + b.width <= small.width - 4.0,
                "{text:?}: {b:?}"
            );
            assert!(b.y > 22.0, "{text:?}");
            assert!(
                drawers.iter().all(|d| b.x + b.width <= d.x - 4.0),
                "{text:?}"
            );
        }
    }
}

/// The preset-edit design's E-11 (the first table and its two bullets): `Rename` and
/// `Delete` (the rows' constants: the action well's and the band menu's one word), the
/// question and `Cancel`, letter for letter; the quotes `“` U+201C and `”` U+201D by code
/// point; the question's fixed words ≤ 24 characters, no ellipsis but the cut; a long name cut at
/// 150 px with the ellipsis inside the quotes; the widths of the table at 13 / 750 (49, 40), and
/// at 12 / 750 the build's shaping, which binds (`Delete` 37, `Cancel` 38, the question 118 + the
/// name; the table's 39, 39, 120 + name, each within 2); the widest block fits E-7's place at
/// 920 × 384 with and without the analyzer drawer.
#[test]
fn ds_v03_e11_words() {
    use crate::bar::confirm::{self, CANCEL, DELETE, QUESTION, question};
    use crate::bar::message::text_width;
    use crate::hoverpanel::Which;
    use crate::menus::presets::RENAME;
    theme::load_fonts();
    assert_eq!(RENAME, "Rename", "the Rename row");
    assert_eq!(items::DELETE, "Delete", "the Delete row");
    // `confirm::DELETE` is `items::DELETE` re-exported (`pub use`): one constant, one id.
    assert_eq!(DELETE, items::DELETE);
    assert_eq!(QUESTION, "Delete the preset “{name}”?", "the question");
    assert_eq!(CANCEL, "Cancel", "the cancel button");
    let quotes: Vec<u32> = QUESTION
        .chars()
        .filter(|c| !c.is_ascii())
        .map(u32::from)
        .collect();
    assert_eq!(
        quotes,
        [0x201C, 0x201D],
        "the two quotes, nothing else outside ASCII"
    );
    let fixed = QUESTION.replace("{name}", "");
    assert_eq!(fixed.chars().count(), 21, "21 + name");
    assert!(fixed.chars().count() <= 24);
    for word in [RENAME, DELETE, CANCEL, QUESTION] {
        assert!(
            !word.contains('\u{2026}') && !word.contains("..."),
            "{word}: no ellipsis"
        );
        assert!(
            word.starts_with(char::is_uppercase),
            "{word}: sentence case"
        );
    }
    assert_eq!(question("Drum bus"), "Delete the preset “Drum bus”?");
    assert_eq!(question("Mix. Final"), "Delete the preset “Mix. Final”?");

    // The long name: cut at 150 px, the ellipsis inside the quotes.
    let long = "Lead vocal air and breath bus 2";
    let asked = question(long);
    let name = asked
        .strip_prefix("Delete the preset \u{201C}")
        .and_then(|s| s.strip_suffix("\u{201D}?"))
        .expect("the frame around the name");
    assert!(name.ends_with('\u{2026}'), "{asked}");
    assert!(
        long.starts_with(name.trim_end_matches('\u{2026}')),
        "{asked}"
    );
    let face = crate::bar::draw::TEXT_FACE;
    assert!(
        advance(name, face, text_size(TEXT_ROWS)) <= 150.0,
        "{asked}"
    );

    // The table's widths: the rows at 13 / 750, the buttons and the question at 12 / 750.
    assert_eq!(label_width(RENAME).round(), 49.0, "the Rename row");
    assert_eq!(label_width(DELETE).round(), 40.0, "the Delete row (13)");
    for (text, build, table) in [
        (DELETE, 37.0, 39.0),
        (CANCEL, 38.0, 39.0),
        (&fixed, 118.0, 120.0),
    ] {
        let w = text_width(text);
        assert_eq!(w, build, "{text}: the build's shaping");
        assert!(
            (w - table).abs() <= 2.0,
            "{text}: {w} vs the table's {table}"
        );
    }

    // The widest block in E-7's place at 920 × 384, with and without the analyzer drawer.
    let small = Size::new(920.0, 384.0);
    let regions = &Regions::PRODUCT;
    let drawer = crate::hoverpanel::layer::panel_rect(Which::Analyzer, regions, small);
    for drawers in [&[][..], &[drawer][..]] {
        let b = confirm::place(regions, small, long, drawers)
            .expect("the name")
            .block;
        assert!(b.width <= 407.0, "{b:?}");
        assert!(b.x >= 4.0 && b.x + b.width <= small.width - 4.0, "{b:?}");
        assert!(b.y > 22.0);
        assert!(drawers.iter().all(|d| b.x + b.width <= d.x - 4.0), "{b:?}");
    }
}
