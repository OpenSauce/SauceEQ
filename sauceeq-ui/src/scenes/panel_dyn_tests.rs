//! Pixel tests on the `panel-dyn-*` scenes: the section's bars, tick, live line and wells as the
//! clauses place and colour them, both modes; and the design audit's crops (by hand).

use iced::{Color, Point};

use super::panel_dyn::{IDS, scene};
use super::render::{Backend, Rendered, encode_png, render_in, write_png};
use crate::panel::dynamics::Part;
use crate::panel::{Model, widget};
use crate::theme::{self, Mode};

/// The 8-bit channels of `c`.
fn rgb(c: Color) -> [i32; 3] {
    [c.r, c.g, c.b].map(|v| (v * 255.0).round() as i32)
}

/// The pixel of `img` at window column `x`, row `y`.
fn at(img: &Rendered, x: f32, y: f32) -> [i32; 3] {
    let i = ((y as u32 * img.width + x as u32) * 4) as usize;
    [0, 1, 2].map(|c| i32::from(img.rgba[i + c]))
}

/// Whether `got` is within 6 of `want` on every channel.
fn near(got: [i32; 3], want: Color) -> bool {
    let want = rgb(want);
    (0..3).all(|c| (got[c] - want[c]).abs() <= 6)
}

/// `id` rendered in `mode`, its block's origin and the shown band's model (read in `mode`).
fn rendered(id: &'static str, mode: Mode) -> (Rendered, Point, Model) {
    theme::load_fonts();
    let s = scene(id);
    let img = render_in(&s, Backend::TinySkia, mode).expect("render");
    let m = theme::in_mode(mode, || Model::of(s.app().state())).expect("a panel");
    let o = widget::origin(&m, s.size, s.regions).expect("fits");
    (img, o, m)
}

/// How many pixels of block-local `[x, y, w, h]` are within 6 of `c`.
fn count(img: &Rendered, o: Point, [x, y, w, h]: [f32; 4], c: Color) -> usize {
    let mut n = 0;
    for row in 0..h as u32 {
        for col in 0..w as u32 {
            let p = at(img, o.x + x + col as f32, o.y + y + row as f32);
            n += usize::from(near(p, c));
        }
    }
    n
}

/// The move bar, the level bar and the tick on `panel-dyn-over` (Auto off, level −20 over −30,
/// the range used up), centre row 29 of rows 28 … 31: the move bar `--b-line` over its whole
/// track x 457 … 561; the level bar `--dyn-bar-level` from 641 to the tick (722.5), `--b-line`
/// past it to the level's 740, the track after; the tick `--c-ink` on columns 722 … 724, rows
/// 26 … 33, standing over the well above the bar. Both modes.
#[test]
fn the_bars_and_the_tick_as_drawn() {
    for mode in [Mode::Dark, Mode::Light] {
        let (img, o, m) = rendered("panel-dyn-over", mode);
        let p = theme::in_mode(mode, theme::palette);
        let roles = p.dyn_roles(m.accent, p.band_multi_pop);
        let px = |x: f32, y: f32| at(&img, o.x + x, o.y + y);
        for x in [458.0, 500.0, 559.0] {
            assert!(
                near(px(x, 29.0), roles.bar_move),
                "{mode:?}: move bar at {x}"
            );
        }
        for x in [642.0, 680.0, 720.0] {
            assert!(near(px(x, 29.0), roles.bar_level), "{mode:?}: level at {x}");
        }
        for x in [726.0, 735.0, 738.0] {
            assert!(near(px(x, 29.0), roles.bar_over), "{mode:?}: over at {x}");
        }
        for x in [743.0, 760.0, 771.0] {
            assert!(near(px(x, 29.0), roles.bar_track), "{mode:?}: track at {x}");
        }
        for y in [26.0, 27.0, 32.0] {
            assert!(near(px(723.0, y), roles.tick), "{mode:?}: tick at row {y}");
        }
        assert!(
            !near(px(723.0, 34.0), roles.tick),
            "{mode:?}: the tick ends at 33"
        );
    }
}

/// The move bar's length at move −4 of range −6 would be 2/3 of 104; at `panel-dyn-moving`
/// (−3.65 of −6) the fill ends at 457 + 104 × 0.608 = 520.3: `--b-line` up to 519, the track
/// from 522. With nothing reported (`panel-dyn-rest`) the track only, and the tick at Auto's
/// floor −46 (x 641 + 132 × 34/80 = 697.1).
#[test]
fn the_move_bar_follows_the_move() {
    for mode in [Mode::Dark, Mode::Light] {
        let p = theme::in_mode(mode, theme::palette);
        let (img, o, m) = rendered("panel-dyn-moving", mode);
        let roles = p.dyn_roles(m.accent, p.band_multi_pop);
        let px = |x: f32| at(&img, o.x + x, o.y + 29.0);
        assert!(near(px(519.0), roles.bar_move), "{mode:?}: filled to 519");
        assert!(near(px(522.0), roles.bar_track), "{mode:?}: track from 522");
        let (img, o, _) = rendered("panel-dyn-rest", mode);
        let bar = [457.0, 28.0, 104.0, 3.0];
        assert_eq!(count(&img, o, bar, roles.bar_move), 0, "{mode:?}: no move");
        let level = [641.0, 28.0, 132.0, 3.0];
        assert_eq!(
            count(&img, o, level, roles.bar_level),
            0,
            "{mode:?}: no level"
        );
        assert!(
            near(at(&img, o.x + 697.0, o.y + 27.0), roles.tick),
            "{mode:?}"
        );
    }
}

/// The live line: values in `--bc-text` and labels in `--bc-text-2` on rows 100 … 118 from x
/// 449 while the section is active; nothing there on a shape without gain or bypassed.
#[test]
fn the_live_line_shows_only_while_active() {
    let line = [449.0, 100.0, 336.0, 18.0];
    for mode in [Mode::Dark, Mode::Light] {
        let p = theme::in_mode(mode, theme::palette);
        let (img, o, _) = rendered("panel-dyn-moving", mode);
        assert!(count(&img, o, line, p.panel_text) > 40, "{mode:?}: values");
        let labels = count(&img, o, line, p.panel_text_secondary);
        assert!(labels > 20, "{mode:?}: labels ({labels})");
        for id in ["panel-dyn-gainless", "panel-dyn-bypassed"] {
            let (img, o, _) = rendered(id, mode);
            assert_eq!(count(&img, o, line, p.panel_text), 0, "{mode:?}: {id}");
        }
    }
}

/// The source's segmented well: the chosen cell's chip `--c-chip-on` (inset 2) fills every pixel of
/// two rows above its word and none of the other cell's — `Input` on `panel-dyn-moving`, `Sidechain` on
/// `panel-dyn-source-sidechain`; on `panel-dyn-gainless` the chip is faded (no pixel at the full
/// chip colour). Both modes.
#[test]
fn row_c10_the_source_well_as_drawn() {
    // Rows 44 … 45 of each cell, above its word, inside the chip (rows 42 … 61, the radius 6 in).
    let input = [663.0 + 6.0, 44.0, 46.0 - 12.0, 2.0];
    let sidechain = [709.0 + 6.0, 44.0, 74.0 - 12.0, 2.0];
    for mode in [Mode::Dark, Mode::Light] {
        let chip = theme::in_mode(mode, theme::palette).bar_chip_on;
        for (id, on, off) in [
            ("panel-dyn-moving", input, sidechain),
            ("panel-dyn-source-sidechain", sidechain, input),
        ] {
            let (img, o, _) = rendered(id, mode);
            let n = count(&img, o, on, chip);
            assert_eq!(n, (on[2] * on[3]) as usize, "{mode:?} {id}: chip");
            assert_eq!(count(&img, o, off, chip), 0, "{mode:?} {id}: other cell");
        }
        let (img, o, _) = rendered("panel-dyn-gainless", mode);
        assert_eq!(count(&img, o, input, chip), 0, "{mode:?}: dimmed chip");
    }
}

/// The notice on `panel-dyn-no-sidechain` and `panel-dyn-several-no-sidechain`: the `key` glyph
/// in `--bc-text` on the live line's first 14 columns (where the line's `Level` label, in
/// `--bc-text-2`, stands otherwise), the words in `--bc-text` and the tail in `--bc-text-2` after
/// it. With a sidechain (`panel-dyn-source-sidechain`) no glyph there. Both modes.
#[test]
fn row_c11_the_notice_as_drawn() {
    let glyph = [449.0, 100.0, 14.0, 18.0];
    let rest = [469.0, 100.0, 300.0, 18.0];
    for mode in [Mode::Dark, Mode::Light] {
        let p = theme::in_mode(mode, theme::palette);
        for id in ["panel-dyn-no-sidechain", "panel-dyn-several-no-sidechain"] {
            let (img, o, _) = rendered(id, mode);
            let key = count(&img, o, glyph, p.panel_text);
            assert!(key > 8, "{mode:?} {id}: key ({key})");
            assert!(
                count(&img, o, rest, p.panel_text) > 40,
                "{mode:?} {id}: words"
            );
            let tail = count(&img, o, rest, p.panel_text_secondary);
            assert!(tail > 20, "{mode:?} {id}: tail ({tail})");
        }
        let (img, o, _) = rendered("panel-dyn-source-sidechain", mode);
        assert_eq!(count(&img, o, glyph, p.panel_text), 0, "{mode:?}: no key");
    }
}

/// The section's wells at their rectangles: each part but the order sign shows the well's fill
/// 2 px inside its left edge on its centre row (no text there), and the block's ground 1 px left
/// of it; the rule `--dyn-rule` between the two parts at x 441.
#[test]
fn the_wells_at_their_rectangles() {
    for mode in [Mode::Dark, Mode::Light] {
        let (img, o, _) = rendered("panel-dyn-free", mode);
        let ground = at(&img, o.x + 445.0, o.y + 60.0);
        for part in Part::ALL {
            if matches!(part, Part::Order) {
                continue;
            }
            let [x, y, _, h] = part.rect();
            let mid = y + (h / 2.0).floor();
            let inside = at(&img, o.x + x + 2.0, o.y + mid);
            let outside = at(&img, o.x + x - 1.0, o.y + mid);
            assert_ne!(inside, ground, "{mode:?}: {part:?} well inside");
            assert_eq!(outside, ground, "{mode:?}: {part:?} ground outside");
        }
    }
}

/// Every `panel-dyn-*` scene is listed in the library and renders.
#[test]
fn the_scenes_are_listed() {
    let ids: Vec<&str> = super::all().iter().map(|s| s.id).collect();
    for id in IDS {
        assert!(ids.contains(&id), "{id}");
        assert_eq!(scene(id).id, id);
    }
}

/// Each scene's block and 24 px round it (the whole frame for the band menu), both modes, to
/// `$PANEL_DYN_RENDERS/<mode>-<id>.png`, for the design audit. By hand:
/// `PANEL_DYN_RENDERS=<dir> cargo test -p sauceeq-ui --features render -- --ignored
/// panel_dyn_renders`.
#[test]
#[ignore = "writes the design audit's crops; run by hand"]
fn panel_dyn_renders() {
    let Some(dir) = std::env::var_os("PANEL_DYN_RENDERS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    for mode in [Mode::Dark, Mode::Light] {
        for id in IDS {
            let (img, o, m) = rendered(id, mode);
            let s = scene(id);
            let scale = s.scale;
            let w = if m.dynamics.on { 793.0 } else { 441.0 };
            let crop = if id.ends_with("band-menu") {
                img
            } else {
                let x0 = ((o.x - 24.0) * scale).max(0.0) as u32;
                let y0 = ((o.y - 24.0) * scale).max(0.0) as u32;
                let cw = ((w + 48.0) * scale) as u32;
                let ch = ((126.0 + 48.0) * scale) as u32;
                crop(&img, (x0, y0), cw, ch)
            };
            let png = encode_png(&crop).expect("png");
            let name = format!("{}-{}.png", format!("{mode:?}").to_lowercase(), id);
            write_png(&dir.join(name), &png).expect("write");
        }
    }
}

/// `w` × `h` of `img` from (`x0`, `y0`), kept inside the image.
fn crop(img: &Rendered, (x0, y0): (u32, u32), w: u32, h: u32) -> Rendered {
    let (w, h) = (w.min(img.width), h.min(img.height));
    let (x0, y0) = (x0.min(img.width - w), y0.min(img.height - h));
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for row in y0..y0 + h {
        let i = ((row * img.width + x0) * 4) as usize;
        rgba.extend_from_slice(&img.rgba[i..i + (w * 4) as usize]);
    }
    Rendered {
        width: w,
        height: h,
        rgba,
    }
}
