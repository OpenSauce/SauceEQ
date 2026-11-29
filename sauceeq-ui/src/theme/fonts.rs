//! SauceEQ's type: Nunito for every text and Fredoka for the marks,
//! both SIL OFL 1.1 with no Reserved Font Name (`assets/fonts/OFL-Nunito.txt`,
//! `assets/fonts/OFL-Fredoka.txt`), as six **static** instances, one per weight soft uses
//! (Nunito 700 / 750 / 850 / 900, Fredoka 600 / 700; made by the design track's
//! `make_static.py`), compiled into the binary. A test build also loads the faces a test-only
//! tree hands it first, through `TestFaces`; no other build holds any.
//!
//! Mechanism: [`load_fonts`] loads the faces into iced's global font system
//! (`iced_graphics::text::font_system`, which every iced renderer, tiny-skia and wgpu, shapes
//! text with). iced asks for a face by family and one of the nine CSS weight steps, and
//! cosmic-text takes a family's face at the weight fontdb's query picks, so 700, 900 and the two
//! Fredoka weights are asked for by weight; 750 and 850 are no step, so each of those two files is
//! also entered under a family of its own ("Nunito 750", "Nunito 850") at weight Normal — a
//! copy of its face record that shares the file's bytes. The generic sans-serif family is
//! "Nunito 750": [`Font::DEFAULT`] (`Family::SansSerif`), the default font of every canvas `Text`
//! and of iced's widgets, is soft's plain-text face (the type rule 2) without naming it at the
//! call site. Every text is drawn from the static file of its weight, spaced with that weight's
//! own advances (the type rule 1).

use std::borrow::Cow;
use std::sync::{Once, PoisonError};

use iced::Font;
use iced::advanced::graphics::text::cosmic_text::fontdb;
use iced::advanced::graphics::text::font_system;
use iced::font::Weight;

/// The text family, `--font-ui` (typographic family, OpenType name ID 16, of the four Nunito
/// files).
pub const FAMILY: &str = "Nunito";
/// The marks' family, `--font-mark` (name ID 16 of the two Fredoka files).
pub(crate) const MARK_FAMILY: &str = "Fredoka";
/// Nunito 750 entered under a family of its own at weight Normal (iced has no 750 step).
pub(super) const FAMILY_750: &str = "Nunito 750";
/// Nunito 850 entered under a family of its own at weight Normal (iced has no 850 step).
pub(super) const FAMILY_850: &str = "Nunito 850";

/// Nunito 750 — `--fw-bar`, `--fw-scale`, `--fw-hint`, `--fw-menu`: bar text, scale labels, the
/// menus' rows, the typed-entry field, every site that names no other role.
pub const FONT: Font = Font::with_name(FAMILY_750);
/// Nunito 750 — `--fw-label`: knob labels, the value tooltip's title.
pub const FONT_SEMIBOLD: Font = Font::with_name(FAMILY_750);
/// Nunito 850 — `--fw-value`, `--fw-box`, `--fw-readout`: the box's values, the meter readout,
/// the range value, the hover readout, the shape button's name, the slope button's text, the
/// tooltip's value line.
pub const FONT_VALUE: Font = Font::with_name(FAMILY_850);
/// Nunito 700 — `--fw-anlz-scale`: the analyzer's level scale.
pub const FONT_ANALYZER_SCALE: Font = Font {
    weight: Weight::Bold,
    ..Font::with_name(FAMILY)
};
/// Nunito 900 — `--fw-dot`: the dots' numbers (no site until the dots' slice).
pub const FONT_DOT: Font = Font {
    weight: Weight::Black,
    ..Font::with_name(FAMILY)
};
/// Fredoka 600 — `--fw-mark`, `--fw-number`: the wordmark.
pub const FONT_MARK: Font = Font {
    weight: Weight::Semibold,
    ..Font::with_name(MARK_FAMILY)
};
/// Fredoka 700 — `--fw-help`: the bar's "?" (no site until the bar's slice).
pub const FONT_HELP: Font = Font {
    weight: Weight::Bold,
    ..Font::with_name(MARK_FAMILY)
};

/// The families [`load_fonts`] removes and the faces it loads before the product's, as
/// (families, faces).
type Faces = (&'static [&'static str], &'static [&'static [u8]]);

/// The test build's hook: a test-only tree may give this type an inherent
/// `FACES`, which a path names ahead of [`NoTestFaces`]' default; without one (any other build,
/// and the test build without the private test tree) the default holds: none. This file names
/// no such tree.
#[cfg(test)]
pub(crate) struct TestFaces;

/// [`TestFaces`]' fallback: no family and no face.
#[cfg(test)]
// Read only where no test-only tree gives `TestFaces` its own `FACES` (a public clone's test build).
#[allow(dead_code)]
trait NoTestFaces {
    const FACES: Faces = (&[], &[]);
}

#[cfg(test)]
impl NoTestFaces for TestFaces {}

#[cfg(test)]
const TEST_FACES: Faces = TestFaces::FACES;
#[cfg(not(test))]
const TEST_FACES: Faces = (&[], &[]);
/// The six static instances (their sha256 recorded with the font files), with the PostScript name each carries
/// (name ID 6) and, for the two no weight step reaches, the family it is also entered under.
pub(crate) const STATIC_FACES: [(&str, &[u8], Option<&str>); 6] = [
    (
        "Nunito-700",
        include_bytes!("../../../assets/fonts/Nunito-700.ttf"),
        None,
    ),
    (
        "Nunito-750",
        include_bytes!("../../../assets/fonts/Nunito-750.ttf"),
        Some(FAMILY_750),
    ),
    (
        "Nunito-850",
        include_bytes!("../../../assets/fonts/Nunito-850.ttf"),
        Some(FAMILY_850),
    ),
    (
        "Nunito-900",
        include_bytes!("../../../assets/fonts/Nunito-900.ttf"),
        None,
    ),
    (
        "Fredoka-600",
        include_bytes!("../../../assets/fonts/Fredoka-600.ttf"),
        None,
    ),
    (
        "Fredoka-700",
        include_bytes!("../../../assets/fonts/Fredoka-700.ttf"),
        None,
    ),
];

/// Installs SauceEQ's type. Call before the first frame (the plugin through `SauceApp::new`, the
/// render harness before it builds a renderer).
///
/// The first call removes any installed face of a family this module names — [`TEST_FACES`]'
/// in a test build, "Nunito", "Fredoka" and the two per-weight families — so a system copy of
/// another version can never win the family match and the output does not depend on the
/// machine; loads [`TEST_FACES`]' faces and the six static files (which bumps the font system's
/// version, so text iced already laid out is reshaped); enters Nunito 750 and 850 under their own
/// families; and sets the generic sans-serif family to "Nunito 750". Later calls return at once.
pub fn load_fonts() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let mut system = font_system()
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let (test_families, test_faces) = TEST_FACES;
        let families = [FAMILY, MARK_FAMILY, FAMILY_750, FAMILY_850];
        for family in test_families.iter().chain(&families) {
            remove_family(system.raw().db_mut(), family);
        }
        for &bytes in test_faces {
            system.load_font(Cow::Borrowed(bytes));
        }
        for (_, bytes, _) in STATIC_FACES {
            system.load_font(Cow::Borrowed(bytes));
        }
        let db = system.raw().db_mut();
        for (post_script_name, _, own) in STATIC_FACES {
            if let Some(family) = own {
                push_as_family(db, post_script_name, family);
            }
        }
        db.set_sans_serif_family(FAMILY_750);
    });
}

/// Enters the loaded face whose PostScript name is `post_script_name` once more, under `family`
/// alone at weight Normal: a copy of its record (`Source::Binary` is an `Arc`, so the copy
/// shares the file's bytes; the PostScript name stays the file's).
fn push_as_family(db: &mut fontdb::Database, post_script_name: &str, family: &str) {
    let Some(base) = db
        .faces()
        .find(|face| face.post_script_name == post_script_name)
        .cloned()
    else {
        return;
    };
    let mut info = base;
    info.id = fontdb::ID::dummy();
    info.families = vec![(family.to_owned(), fontdb::Language::English_UnitedStates)];
    info.weight = fontdb::Weight::NORMAL;
    db.push_face_info(info);
}

/// Removes every face of `db` whose family list contains `family`.
pub(crate) fn remove_family(db: &mut fontdb::Database, family: &str) {
    let ids: Vec<fontdb::ID> = db
        .faces()
        .filter(|face| face.families.iter().any(|(name, _)| name == family))
        .map(|face| face.id)
        .collect();
    for id in ids {
        db.remove_face(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::canvas;

    #[test]
    fn iced_and_canvas_text_default_to_font_default() {
        // The chain load_fonts relies on: no call site names a font.
        assert_eq!(Font::default(), Font::DEFAULT);
        assert_eq!(canvas::Text::default().font, Font::DEFAULT);
    }
}
