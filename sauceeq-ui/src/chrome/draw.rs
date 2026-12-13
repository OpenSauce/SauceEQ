//! Canvas drawing for the chrome shapes: the colour helpers ([`mix`], [`alpha`]) and
//! the band controls' block ([`draw_block`]). No text, no icons, no layout decisions. The old bar
//! outlines, status lines and parameter box (with their tints and emulated shadows, the level
//! shade and the outline path they used) are gone.

use iced::widget::canvas::{Frame, Path, Stroke};
use iced::{Color, Point, Rectangle, Size};

use super::constants as k;
use crate::theme;

/// Linear mix: `a` at `t` = 0, `b` at `t` = 1 (alpha mixed too).
#[must_use]
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

/// `c` with alpha `a`.
#[must_use]
pub fn alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

/// The band controls' block:
/// `rect` (`BLOCK_SIZE` on whole pixels) with corners of `BLOCK_RADIUS`, opaque and
/// flat in `face` (the block's one colour: the palette's `panel_bg` — `--bc-bg`, dark
/// `--c-surface`, light `--c-drawer` — with the accent's pop at the block's tint α over it, the
/// caller's), and its edge in `edge` (the caller's: `--mn-edge`, the palette's `menu_border`, at
/// the block's fade), [`theme::MENU_EDGE_W`]
/// wide — inside the outline on its four sides (the outline inset by half that width, stroked),
/// in every state. No shadow, gradient, border tint or second layer.
pub fn draw_block(frame: &mut Frame, rect: Rectangle, face: Color, edge: Color) {
    let block = Path::rounded_rectangle(rect.position(), rect.size(), k::BLOCK_RADIUS.into());
    frame.fill(&block, face);
    let (w, half) = (theme::MENU_EDGE_W, theme::MENU_EDGE_W / 2.0);
    let outline = Path::rounded_rectangle(
        Point::new(rect.x + half, rect.y + half),
        Size::new(rect.width - w, rect.height - w),
        (k::BLOCK_RADIUS - half).into(),
    );
    frame.stroke(&outline, Stroke::default().with_color(edge).with_width(w));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channels(c: Color) -> [u8; 4] {
        c.into_rgba8()
    }

    #[test]
    fn mix_endpoints_and_midpoint() {
        let (a, b) = (Color::BLACK, Color::WHITE);
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
        assert_eq!(channels(mix(a, b, 0.5))[0], 128);
        assert_eq!(alpha(a, 0.25).a, 0.25);
    }
}
