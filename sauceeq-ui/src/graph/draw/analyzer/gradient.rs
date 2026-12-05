//! The spectrum's paints in each colour style: a flat colour per shape (Grey, Two-tone) or one
//! linear gradient of seven stops per shape (Prism along x on the frequency map, Heat along y on
//! the analyzer's map at the chosen range), each in its plain and its bypassed form.
//!
//! The paints are a cache value keyed on the style, the palette and the maps (the plot
//! rectangle: width and height; the analyzer range; the frequency view: the zoom), so a spectrum
//! update that changes none of them rebuilds no gradient ([`Paints::sync`]).
//!
//! Between two stops both renderers mix the stops' sRGB-coded channels (`web-colors`): tiny-skia
//! interpolates the colours it is given, wgpu's gradient shader `mix`es the packed (unconverted)
//! channels. Outside the outer stops the outer stop's colour continues (tiny-skia's pad mode;
//! wgpu clamps to the first and last offset).

use iced::widget::canvas::{Gradient, Style, gradient::Linear};
use iced::{Color, Point, Rectangle};

use super::{AnalyzerStyle, Shape, one_area};
use crate::graph::layout::{FreqView, Layout};
use crate::theme::{self, Palette};

/// Number of stops of a gradient style's ramp.
pub(crate) const STOPS: usize = 7;
const _: () = assert!(STOPS <= 8, "iced's gradients take at most 8 stops");
const _: () = assert!(theme::ANALYZER_PRISM_HZ.len() == STOPS);
const _: () = assert!(theme::ANALYZER_HEAT_DB.len() == STOPS);

/// What a paint set is built for. The palette is keyed by value, as the canvases' caches key it
/// ([`crate::graph::mode_changed`]: two equal palettes draw the same pixels).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Key {
    style: AnalyzerStyle,
    palette: Palette,
    plot: Rectangle,
    /// The analyzer range, as its floor in dB.
    range: f64,
    view: FreqView,
}

/// One paint per [`Shape`] (by [`Shape::index`]), plain and bypassed.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Set {
    plain: [Style; Shape::COUNT],
    bypassed: [Style; Shape::COUNT],
}

impl Set {
    /// `shape`'s paint, in the bypassed form while `bypassed`.
    pub(crate) fn of(&self, shape: Shape, bypassed: bool) -> Style {
        match bypassed {
            false => self.plain[shape.index()],
            true => self.bypassed[shape.index()],
        }
    }
}

/// The paints the spectrum was last drawn with and what they were built for: the backdrop's
/// gradient cache.
#[derive(Debug, Default)]
pub struct Paints {
    key: Option<Key>,
    set: Option<Set>,
    /// How many times a set was built (the cache's own test reads it).
    builds: u64,
}

impl Paints {
    /// The paints of `style` in `p` on `layout`'s maps: the kept set when none of them changed,
    /// else a new one.
    pub(crate) fn sync(&mut self, style: AnalyzerStyle, p: &Palette, layout: &Layout) -> Set {
        let key = Key {
            style,
            palette: *p,
            plot: layout.plot(),
            range: layout.analyzer_floor_db(),
            view: layout.view(),
        };
        match self.set {
            Some(set) if self.key == Some(key) => set,
            _ => {
                let set = build(style, p, layout);
                self.key = Some(key);
                self.set = Some(set);
                self.builds += 1;
                set
            }
        }
    }

    /// How many sets [`Self::sync`] has built.
    #[cfg(test)]
    pub(crate) fn builds(&self) -> u64 {
        self.builds
    }
}

/// A shape's colours in a style: one flat colour, or the seven stops of a ramp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Colours {
    /// One colour (Grey, Two-tone).
    Flat(Color),
    /// Seven stops, low → high frequency (Prism) or 0 dB → −90 dB (Heat).
    Ramp([Color; STOPS]),
}

/// `shape`'s colours in `style` from `p`. The styles but Two-tone draw no pre area and no added
/// region; those two shapes take the area's colours there.
pub(crate) fn colours(style: AnalyzerStyle, shape: Shape, p: &Palette) -> Colours {
    let ramp = |fill, line, pre| match shape {
        Shape::PreLine => Colours::Ramp(pre),
        Shape::PostLine => Colours::Ramp(line),
        Shape::PreArea | Shape::PostArea | Shape::Added => Colours::Ramp(fill),
    };
    match style {
        AnalyzerStyle::TwoTone => Colours::Flat(shape.colour(p)),
        AnalyzerStyle::Grey => Colours::Flat(match shape {
            Shape::PreLine => p.analyzer_pre_line,
            Shape::PostLine => p.analyzer_post_line,
            Shape::PreArea | Shape::PostArea | Shape::Added => p.analyzer_fill,
        }),
        AnalyzerStyle::Prism => ramp(
            p.analyzer_prism_fill,
            p.analyzer_prism_line,
            p.analyzer_prism_pre,
        ),
        AnalyzerStyle::Heat => ramp(
            p.analyzer_heat_fill,
            p.analyzer_heat_line,
            p.analyzer_heat_pre,
        ),
    }
}

/// Where a gradient style's stops lie on `layout`: (start, end) of the gradient and each stop's
/// offset between them — Prism's at its frequencies on the frequency map (x), Heat's at its levels
/// on the analyzer's map at the chosen range (y). `None` for a flat style.
pub(crate) fn stops_on(
    style: AnalyzerStyle,
    layout: &Layout,
) -> Option<(Point, Point, [f32; STOPS])> {
    let (at, along_x): ([f64; STOPS], bool) = match style {
        AnalyzerStyle::Grey | AnalyzerStyle::TwoTone => return None,
        AnalyzerStyle::Prism => (
            theme::ANALYZER_PRISM_HZ.map(|hz| layout.x_of_freq(hz)),
            true,
        ),
        AnalyzerStyle::Heat => (
            theme::ANALYZER_HEAT_DB.map(|db| layout.y_of_analyzer_db(db)),
            false,
        ),
    };
    let (first, last) = (at[0], at[STOPS - 1]);
    let point = |v: f64| match along_x {
        true => Point::new(v as f32, 0.0),
        false => Point::new(0.0, v as f32),
    };
    let offsets = at.map(|v| ((v - first) / (last - first)) as f32);
    Some((point(first), point(last), offsets))
}

/// Every shape's paint of `style` in `p` on `layout`, plain and bypassed: the bypassed form of an
/// area takes each colour (each stop) through [`one_area`] over the plot's ground, of a line each
/// colour at its α × [`theme::DIM`].
fn build(style: AnalyzerStyle, p: &Palette, layout: &Layout) -> Set {
    let map = stops_on(style, layout);
    let paint = |shape: Shape, bypassed: bool| {
        let tone = |c: Color| match (bypassed, shape.width()) {
            (false, _) => c,
            (true, None) => one_area(c, p.display_bg_mid),
            (true, Some(_)) => Color {
                a: c.a * theme::DIM,
                ..c
            },
        };
        match (colours(style, shape, p), map) {
            (Colours::Ramp(ramp), Some((start, end, offsets))) => {
                let linear = (0..STOPS).fold(Linear::new(start, end), |g, k| {
                    g.add_stop(offsets[k], tone(ramp[k]))
                });
                Style::Gradient(Gradient::Linear(linear))
            }
            (Colours::Flat(c), _) => Style::Solid(tone(c)),
            (Colours::Ramp(ramp), None) => Style::Solid(tone(ramp[0])),
        }
    };
    Set {
        plain: Shape::ALL.map(|s| paint(s, false)),
        bypassed: Shape::ALL.map(|s| paint(s, true)),
    }
}
