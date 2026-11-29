//! With the window size list open every dot draws as if not
//! selected, the selection and the panel unchanged.
//!
//! Measured: with B1 selected and its Resize menu open the display draws no ring on B1 (the
//! ring's pixels read as the unselected dot's) and the panel pixel-identical to the selected
//! state's, both repeats, on two separate runs.
//!
//! UNVERIFIED: B1 was a 0 dB Bell, which has no fill to see — whether the selected band's fill and
//! curve highlight also change with the list open is unmeasured. They are kept as with the list
//! closed; these tests probe only the dot.

use std::sync::Arc;

use iced::Point;
use sauceeq_dsp::band::BandId;

use super::{Fades, Form, Look, centre, dot_form};
use crate::app::{Message, SauceApp};
use crate::backend::{DisplayRange, MockBackend};
use crate::graph::layout::{FreqView, Layout};
use crate::layout_product_tests::{bell, with_bands};
use crate::menus::context::Event;
use crate::menus::window_size::Opener;
use crate::mode_cache_product_tests::Window;
use crate::regions::Regions;
use crate::scenes::REFERENCE_SIZE;
use crate::theme::{self, Mode};

/// Every dot state with the list open and closed: `(selected, held, enabled, dimmed, leaving)` →
/// the form with the list closed, the form with it open. Open: never a selected form (the ring
/// is the selected form's, `node`); held and dimmed as closed. The form does not read the palette,
/// so it is one table for both themes.
#[test]
fn row_fix_resize_ring_dot_form_with_the_list_open() {
    let cases = [
        // (selected, held, enabled, dimmed, leaving), closed, open
        (
            (true, false, true, false, false),
            Form::Selected,
            Form::Rest,
        ),
        (
            (true, false, false, false, false),
            Form::BypassedSelected,
            Form::Bypassed,
        ),
        ((false, false, true, false, false), Form::Rest, Form::Rest),
        (
            (false, false, false, false, false),
            Form::Bypassed,
            Form::Bypassed,
        ),
        (
            (false, false, true, false, true),
            Form::Selected,
            Form::Rest,
        ),
        ((true, true, true, false, false), Form::Held, Form::Held),
        (
            (true, true, false, false, false),
            Form::BypassedHeld,
            Form::BypassedHeld,
        ),
        ((true, false, true, true, false), Form::Dimmed, Form::Dimmed),
        (
            (false, false, true, true, false),
            Form::Dimmed,
            Form::Dimmed,
        ),
    ];
    for ((selected, held, enabled, dimmed, leaving), closed, open) in cases {
        let fades = Fades {
            leaving: u32::from(leaving) << 2,
            mark: 0.5,
            idle: 0.25,
        };
        let dot = (2, selected, held);
        let what = format!("{:?}", (selected, held, enabled, dimmed, leaving));
        let (form, _) = dot_form(&fades, dot, (enabled, dimmed), false);
        assert_eq!(form, closed, "{what}: list closed");
        let (form, look) = dot_form(&fades, dot, (enabled, dimmed), true);
        assert_eq!(form, open, "{what}: list open");
        // The unselected look: the mark full, not idle — not the selected dot's idle fade.
        assert_eq!(
            look,
            Look {
                mark: 1.0,
                idle: 0.0
            },
            "{what}: list open, look"
        );
    }
    // Closed, the selected dot keeps its idle fade (the look the open list drops).
    let fades = Fades {
        idle: 0.25,
        ..Fades::default()
    };
    let (_, look) = dot_form(&fades, (0, true, false), (true, false), false);
    assert_eq!(
        look,
        Look {
            mark: 1.0,
            idle: 0.25
        }
    );
}

/// The backend of B1 (Bell 1 kHz 0 dB Q 1, as the measured B1) used.
pub(crate) fn b1_backend() -> Arc<MockBackend> {
    Arc::new(MockBackend::new(with_bands(&[bell(0.0)])))
}

/// `app` in `mode` at the reference window size with B1 selected.
pub(crate) fn app_with_b1(app: SauceApp, mode: Mode) -> (SauceApp, BandId) {
    let mut app = app.with_mode(mode);
    app.update(Message::Resized(REFERENCE_SIZE));
    let b1 = BandId::new(0).expect("B1");
    app.state_mut().select_only(b1);
    (app, b1)
}

/// The window's pixels around B1's dot: `(dx, dy, rgb)` for every pixel within `reach` px of its
/// centre, in a `REFERENCE_SIZE` window.
type Crop = Vec<(i32, i32, [u8; 3])>;

fn crop(rgba: &[u8], at: Point, reach: i32) -> Crop {
    let width = REFERENCE_SIZE.width as i32;
    let (cx, cy) = (at.x.floor() as i32, at.y.floor() as i32);
    let mut out = Vec::new();
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let i = (((cy + dy) * width + cx + dx) * 4) as usize;
            out.push((dx, dy, [rgba[i], rgba[i + 1], rgba[i + 2]]));
        }
    }
    out
}

/// The pixels of `a` and `b` that differ, off B1's 0 dB curve (the rows within 2 px of the
/// centre row: the selected band's curve is drawn as selected with the list open, UNVERIFIED
/// above), within `ring` px of the centre (the ring's outer edge and its antialiasing).
fn differing(a: &Crop, b: &Crop, ring: i32) -> Vec<(i32, i32)> {
    a.iter()
        .zip(b)
        .filter(|((dx, dy, _), _)| dy.abs() > 2 && dx * dx + dy * dy <= ring * ring)
        .filter(|((_, _, pa), (_, _, pb))| pa != pb)
        .map(|((dx, dy, _), _)| (*dx, *dy))
        .collect()
}

/// End to end through `SauceApp::view` (the marks canvas's `dots` cache): B1 selected, the list
/// opened from the grip → the pixels around its dot (off its curve's rows) equal the unselected
/// dot's — no ring; closed again → equal to before the opening, the ring back. Both themes. The
/// crops go to `$SAUCEEQ_CROP_DIR` when set (the report's crops; `render` feature).
#[test]
fn row_fix_resize_ring_drawn_dot_with_the_list_open() {
    let layout = Layout::new(
        REFERENCE_SIZE,
        &Regions::PRODUCT,
        DisplayRange::Db12,
        FreqView::full(),
    );
    let at = centre(&bell(0.0), &layout);
    // The ring's outer edge, rounded up, and one px of antialiasing.
    let ring = (theme::DOT_RING_RADIUS + theme::DOT_RING_WIDTH / 2.0).ceil() as i32 + 1;
    const _: () = assert!(theme::DOT_RING_RADIUS + theme::DOT_RING_WIDTH / 2.0 < 12.0);
    let reach = 14;
    for mode in [Mode::Dark, Mode::Light] {
        let (app, b1) = app_with_b1(SauceApp::new(b1_backend()), mode);
        assert_eq!(app.regions(), &Regions::PRODUCT);
        let mut w = Window::new(app, REFERENCE_SIZE, 1.0, None);
        let selected = crop(&w.screenshot(), at, reach);
        w.app.update(Message::OpenWindowSize(Opener::Grip));
        let open = crop(&w.screenshot(), at, reach);
        let serial = w.app.context_menu().current().expect("open").serial;
        w.app.update(Message::ContextMenu(Event::Dismiss(serial)));
        let closed = crop(&w.screenshot(), at, reach);
        w.app.state_mut().clear_selection();
        assert!(!w.app.state().selection.bands().contains(&b1));
        let unselected = crop(&w.screenshot(), at, reach);

        assert!(
            !differing(&selected, &unselected, ring).is_empty(),
            "{mode:?}: the ring shows when selected"
        );
        assert_eq!(
            differing(&open, &unselected, ring),
            [],
            "{mode:?}: list open = the unselected dot"
        );
        assert_eq!(
            differing(&closed, &selected, ring),
            [],
            "{mode:?}: list closed = selected again"
        );
        #[cfg(feature = "render")]
        if let Some(dir) = std::env::var_os("SAUCEEQ_CROP_DIR") {
            write_crops(
                std::path::Path::new(&dir),
                mode,
                reach,
                [
                    ("selected", &selected),
                    ("list-open", &open),
                    ("list-closed", &closed),
                ],
            );
        }
    }
}

/// Writes each crop to `dir/<mode>-<name>.png`, scaled × 8 (nearest).
#[cfg(feature = "render")]
fn write_crops(dir: &std::path::Path, mode: Mode, reach: i32, crops: [(&str, &Crop); 3]) {
    use crate::scenes::render::{Rendered, encode_png, write_png};
    let (side, k) = ((2 * reach + 1) as u32, 8u32);
    for (name, crop) in crops {
        let mut rgba = vec![0u8; (side * k * side * k * 4) as usize];
        for (dx, dy, rgb) in crop {
            let (x0, y0) = ((dx + reach) as u32 * k, (dy + reach) as u32 * k);
            for (y, x) in (y0..y0 + k).flat_map(|y| (x0..x0 + k).map(move |x| (y, x))) {
                let i = ((y * side * k + x) * 4) as usize;
                rgba[i..i + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
        }
        let image = Rendered {
            width: side * k,
            height: side * k,
            rgba,
        };
        let png = encode_png(&image).expect("png");
        let path = dir.join(format!("{}-{name}.png", format!("{mode:?}").to_lowercase()));
        write_png(&path, &png).expect("write");
    }
}
