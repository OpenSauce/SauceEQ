//! The main display (`graph/*`).
//!
//! - [`widget`]: the layered `canvas::Program` the spike app embeds —
//!   five `canvas::Cache` layers, the drag stand-in and the frame metrics.
//! - [`Display`] / [`view`]: what `SauceApp::view`
//!   returns when the spike is off, so the plugin window and every scene draw it:
//!   [`draw::display`] under the band layers [`draw::bands`] and [`draw::overlay`], one
//!   `canvas::Cache` each ([`Layers`]); the hover: every pointer move goes
//!   to the machine, which sets `EqState::hover`, drawn on two layers of its own;
//!   [`Graph`]: the display plus the analyzer spectra of the frame,
//!   drawn on a layer of their own between the background and the band fills.
//!   The background and analyzer layers are a canvas of their own
//!   ([`Backdrop`]) under the band layers' ([`element`]), so the frequency and gray labels lie
//!   under the curves and fills; the yellow dB labels, the range-button text and the meter
//!   readout are the band canvas's labels layer, over them (rev 1 item 3).
//! - [`layout`]: pure display geometry — axes, ranges, grid,
//!   labels, rects, fades, zoom/pan.
//! - [`interaction`]: the pure state machine [`Display`] feeds pointer events
//!   to; [`geometry`]: node positions and the composite curve, shared by hit-testing and drawing.

pub mod draw;
pub mod dynamics;
pub mod fades;
#[cfg(test)]
pub(crate) mod fades_product_tests;
pub mod geometry;
pub mod interaction;
pub mod layout;
pub mod plot_layers;
pub mod solo_region;
pub mod widget;

use std::cell::{Cell, OnceCell, RefCell};
use std::time::Instant;

use iced::advanced::Layout as WidgetLayout;
use iced::advanced::widget::{Tree, Widget, tree};
use iced::mouse;
use iced::widget::Stack;
use iced::widget::canvas::{self, Action, Canvas, Event, Geometry};
use iced::{Element, Length, Rectangle, Renderer, Size, Theme, keyboard, window};

use crate::app::Message;
use crate::model::{EqState, Hover};
use crate::regions::Regions;
use crate::theme::{self, Palette};
use crate::widgets::pairing::Pairing;
use draw::analyzer::Spectra;
use layout::{AnalyzerRange, DisplayRange, FreqView, Layout};

/// The display at one display range and frequency view, over its whole bounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Display {
    /// Display range of the dB scale.
    pub range: DisplayRange,
    /// Frequency view: the scale's zoom and pan (`EqState::view`); full by default.
    pub view: FreqView,
    /// Analyzer range: the gray scale and the analyzer's floor.
    pub analyzer_range: AnalyzerRange,
    /// The bands and selection to draw.
    pub bands: draw::Bands,
    /// What the pointer is over.
    pub hover: Option<Hover>,
    /// The lasso being drawn: over every layer, uncached ([`draw::lasso`]).
    pub lasso: Option<crate::model::state::LassoRect>,
    /// Whether the plug-in is bypassed (global Bypass): the members of
    /// L5 – L9 each at its own α × `--op-dim`, the dots in their dimmed form and the spectrum at
    /// `--op-dim` (per item).
    pub bypassed: bool,
    /// The bands a dot drag holds, bit `i` band index `i` (the app's [`draw::held`] of its
    /// machine's mode: every dot of a group drag, A-15): drawn in the
    /// held form; a change redraws the overlay (a drag starting or ending).
    pub held: u32,
    /// The dots' fade values ([`draw::nodes::Fades`]): the app's fade clock's
    /// ([`fades::Clock::fades`], through [`view_held`]); the default — none leaving, none idle — in
    /// [`display_of`]. A change redraws the overlay, and the fills while a band's fill leaves
    /// with its mark ([`Display::fill_look`]).
    pub fades: draw::nodes::Fades,
    /// The fills' fade values ([`fades::Fills`]): the app's fade clock's ([`fades::Clock::fills`],
    /// through [`view_held`]); the default — the hover fill at once, the summed fill full — in
    /// [`display_of`]. A change redraws the fills ([`Cleared::hover_fill`]).
    pub fills: fades::Fills,
    /// The band whose hover box the app draws now at any strength, its hold and fade-out
    /// included (`SauceApp::param_display`, through [`view_held`]); `None` from [`display_of`],
    /// where the marks canvas takes the hovered band ([`plot_layers::drawn_box`]).
    pub shown_box: Option<sauceeq_dsp::band::BandId>,
    /// The output meter's rows, flags and readout; the default is the idle
    /// meter ("-INF", empty tracks).
    pub meter: crate::meter::MeterDraw,
    /// Whether the range button's list is open (the app's `range_menu`):
    /// canvas 4 then draws no button — the list's layer draws it pressed, over the
    /// list. Read by no [`Cleared`] condition (rule C).
    pub range_open: bool,
    /// The band a curve drag is drawing out of the summed curve:
    /// while set, that band is drawn as the selection stands — its
    /// curve and fills as selected, its dot as [`Self::held`] has it — and the creation-shape
    /// mark beside its dot ([`plot_layers::box_above`],
    /// [`draw::preview::drag_mark`]). Its fills are not held back (as measured: the fills
    /// show during the held drag as after the release). It is cleared at the drawn-out
    /// moment, the function's: as built the drag's release (the band is the only selection from
    /// the drag's start; no timer). The app's machine, not the state's; read by no [`Cleared`]
    /// condition (rule C) — the mark's own key ([`plot_layers::MarkLayers::sync_drag_mark`]).
    pub drawn_out: Option<sauceeq_dsp::band::BandId>,
    /// Whether the Help menu's parameter box is switched on (the state's
    /// `switches.param_box`, which `param_display::model` gates the box on); on by default, as
    /// the switch. Read by [`plot_layers::box_above`] (the creation drag's mark goes above the
    /// node with the box off) and by no [`Cleared`] condition (rule C) — the mark's own key.
    pub param_box: bool,
    /// Whether the window size list is open (the app's right-click layer on
    /// `menus::context::Target::WindowSize`): every dot then draws as if not
    /// selected ([`draw::nodes::dot_form`]), the selection and every other layer as they are; a
    /// change redraws the overlay.
    pub size_list: bool,
    /// The spectrum's colour style (the app's: [`view_held`] sets it; Two-tone by default).
    /// Part of the backdrop's spectrum key ([`BackdropLayers::sync`]): a change redraws the
    /// spectrum's layers, read by no [`Cleared`] condition of the other canvases.
    pub analyzer_style: draw::analyzer::AnalyzerStyle,
    /// The dynamic piece pointed at or held (the app's machine: `Interaction::dyn_pointer`): the
    /// plot's cursor ([`Graph`]'s `mouse_interaction`) and the range handle's pointed and dragged
    /// looks (the marks canvas).
    pub dyn_pointer: Option<interaction::dynamics::Pointer>,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            range: DisplayRange::default(),
            view: FreqView::default(),
            analyzer_range: AnalyzerRange::default(),
            bands: draw::Bands::default(),
            hover: None,
            lasso: None,
            bypassed: false,
            held: 0,
            fades: draw::nodes::Fades::default(),
            fills: fades::Fills::default(),
            shown_box: None,
            meter: crate::meter::MeterDraw::default(),
            range_open: false,
            drawn_out: None,
            param_box: true,
            size_list: false,
            analyzer_style: draw::analyzer::AnalyzerStyle::TwoTone,
            dyn_pointer: None,
        }
    }
}

impl Display {
    /// Index of the band whose hover fill shows ([`draw::hover_fill_band`]: not for a curve
    /// hover with nothing selected).
    pub(crate) fn hovered(&self) -> Option<usize> {
        draw::hover_fill_band(&self.bands, self.hover)
    }

    /// The fills' strengths this display draws ([`draw::fills`]): the hover fill
    /// [`fades::Fills::hover`] names (at once: [`Self::hovered`]'s at full strength), the
    /// leaving bands' selected fills at the mark's strength ([`Self::fades`]), the summed fill at
    /// [`fades::Fills::sum`].
    pub(crate) fn fill_look(&self) -> draw::FillLook {
        let hover = match self.fills.hover {
            fades::HoverFill::AtOnce => self.hovered().map(|b| (b, 1.0)),
            fades::HoverFill::Shown(shown) => shown,
        };
        let (leaving, mark) = match self.fades {
            f if f.leaving != 0 && f.mark > 0.0 => (f.leaving, f.mark),
            _ => (0, 0.0),
        };
        draw::FillLook {
            hover,
            leaving,
            mark,
            sum: self.fills.sum,
        }
    }

    /// Whether the bands layer draws the warm fill ([`draw::warm`]).
    pub(crate) fn warm(&self) -> bool {
        draw::warm(&self.bands, &self.fill_look())
    }
}

/// The display plus the analyzer spectra of this frame: the band canvas's `canvas::Program`
/// ([`element`]). [`Display`] stays the `Copy` key the layers diff against; the spectra are
/// borrowed from the app's `AnalyzerView` for the frame and drawn on their own layer,
/// in the [`Backdrop`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Graph<'a> {
    /// Range, bands, selection, hover.
    pub display: Display,
    /// The spectra to draw under the bands, if the app has an analyzer.
    pub spectra: Option<Spectra<'a>>,
    /// The layout the display is drawn on (the app's: `SauceApp::regions`). Not in [`Display`],
    /// which derives `Default`: a layout always names its regions.
    pub regions: &'static Regions,
}

/// The backdrop canvas of a [`Graph`]: its background and analyzer layers,
/// under the band canvas ([`element`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Backdrop<'a>(pub Graph<'a>);

/// The backdrop canvas's `canvas::Cache` layers, bottom to top — the ground, the post area, the
/// grid and scales, the two traces (soft's order.5) — and what they last drew.
#[derive(Debug, Default)]
pub struct BackdropLayers {
    /// The ground ([`draw::display`]'s first step): cleared on a display or analyzer range or
    /// frequency view change, as [`Self::grid`].
    background: canvas::Cache,
    /// The post area ([`draw::analyzer`], `Part::Areas`): cleared when the spectra's frame
    /// counter moves, one of them is switched on or off, the style changes, or the analyzer
    /// range or the frequency view changes; [`Self::traces`] likewise.
    analyzer: canvas::Cache,
    /// The grid lines but the 0 dB line ([`draw::grid::lines_at`], L3), over the post area; the
    /// scale labels, the range button and the meter tracks are the upper canvases'.
    grid: canvas::Cache,
    /// The near tint over the minor vertical lines ([`draw::grid::near_tint`], L3a),
    /// over [`Self::grid`]: cleared when the pointer's column changes ([`Self::near_drawn`]) or
    /// the lines move (with [`Self::grid`]); reported by no [`Cleared`] field.
    /// Drawn only while [`Self::pointer`] holds a column.
    near: canvas::Cache,
    /// The pointer's column while the band canvas's [`DisplayState`] counts it over the display
    /// (`inside`, at `seen_at`) and [`Plot::live`] holds, else `None`: the near tint's source
    /// (K4), set by [`Plot`] before each draw — its column never read from the draw cursor.
    pointer: Cell<Option<f32>>,
    /// The column [`Self::near`] last drew for (`None`: nothing drawn).
    near_drawn: Cell<Option<f32>>,
    /// The pre and post traces (`Part::Lines`), over the grid.
    traces: canvas::Cache,
    /// [`Self::analyzer`] and [`Self::traces`] while the plug-in is bypassed, S1 as one area and
    /// each line at `--op-dim` ([`draw::analyzer::draw`]): cleared with their twins, so
    /// the bypass flag picks a pair and clears none (the dots' pattern).
    analyzer_bypassed: canvas::Cache,
    /// See [`Self::analyzer_bypassed`].
    traces_bypassed: canvas::Cache,
    /// (`Spectra::frame`, pre on, post on, the style) last drawn; `None` = no spectra.
    analyzer_drawn: Cell<Option<(u64, bool, bool, draw::analyzer::AnalyzerStyle)>>,
    /// Per-column scratch of the analyzer layer, reused across frames.
    columns: RefCell<draw::analyzer::Columns>,
    /// The spectrum's paints, kept while the style, the palette and the maps stay
    /// ([`draw::analyzer::Paints`]: the gradients are not rebuilt per spectrum update).
    paints: RefCell<draw::analyzer::Paints>,
    /// The (display range, analyzer range, frequency view) last drawn.
    ranges: Cell<Option<(DisplayRange, AnalyzerRange, FreqView)>>,
    /// The palette the layers were last filled in ([`mode_changed`]).
    drawn_in: DrawnIn,
    /// The UI scale [`Self::grid`], [`Self::near`] and the spectrum are drawn for ([`Scaled`]).
    scale: Scaled,
}

/// The band canvas's `canvas::Cache` layers (canvas 2 of the plot's layer order), bottom
/// to top, and what they last drew. A cache also redraws by itself when the bounds change size.
/// The hovered band's fill lies among the band fills in band order (L5b), under
/// the curves. While the plug-in is bypassed each member of L5 – L9 is drawn
/// at its own α × [`theme::DIM`] (per item; [`bypass_factor`]), the summed curve with its shape,
/// and the summed curve's flat form on 0 dB over them at full strength (in [`Self::stems`]). The dots, the ghost and the dots' numbers
/// are the marks canvas's ([`plot_layers::Marks`]); the range button and the meter the edges canvas's
/// under it ([`plot_layers::Edges`]), the hover readout the readouts canvas's ([`plot_layers::Readouts`]).
#[derive(Debug, Default)]
pub struct Layers {
    /// The warm fill, then the selected and hovered bands' fills in band order ([`draw::fills`],
    /// L5a, L5b): cleared under [`Cleared::bands`] and [`Cleared::hover_fill`] (the hovered fill
    /// changes), and on a change of UI scale ([`Self::sync_scale`]).
    fills: canvas::Cache,
    /// The band curves in band order ([`draw::band_curves`], L6a): cleared under
    /// [`Cleared::bands`] and on a change of UI scale ([`Self::sync_scale`]).
    curves: canvas::Cache,
    /// The no-selection creation preview's fill ([`draw::preview::draw_fill`], L5c):
    /// cleared under [`Cleared::preview`] and on a change of UI scale ([`Self::sync_scale`]).
    preview_fill: canvas::Cache,
    /// The creation preview's curve ([`draw::preview::draw_curve`], L6b): cleared under
    /// [`Cleared::preview`] and on a change of UI scale ([`Self::sync_scale`]).
    preview_curve: canvas::Cache,
    /// The 0 dB line and the composite ([`draw::top_at`], L7, L8): cleared under
    /// [`Cleared::bands`] and on a change of UI scale ([`Self::sync_scale`]).
    top: canvas::Cache,
    /// The stems, while bypassed the flat line, and while a band is soloed the solo picture
    /// ([`draw::stems`], [`draw::curves::draw_bypass_flat`], [`draw::solo_picture`]; L9, the flat
    /// line, L10a, L10b): cleared under [`Cleared::overlay`] (the bands, range and view, so the
    /// solo factor too), on a flip of the flag ([`Self::sync_dimmed`]) and on a change of UI scale
    /// ([`Self::sync_scale`]). While bypassed the
    /// stems take the global bypass's factor (L9 is in the bypass group's L5 – L9); the flat line
    /// (full strength, over the group) and the solo picture (L10 is outside them) do not.
    stems: canvas::Cache,
    /// The bypass flag the six L5 – L9 caches (`fills`, `preview_fill`, `curves`,
    /// `preview_curve`, `top`, `stems`) were last drawn with ([`Self::sync_dimmed`]): reported by
    /// no [`Cleared`] field.
    dimmed: Cell<Option<bool>>,
    /// The yellow dB labels ([`draw::labels_with`], L12d): cleared under [`Cleared::labels`].
    /// Text, so iced draws it after every geometry of this canvas.
    labels: canvas::Cache,
    /// The frequency and gray labels with their plates ([`draw::scales::draw_scale_labels_near`],
    /// L12a, L12c, L12e): cleared when the display range, the analyzer range or the frequency view
    /// changes ([`scales_moved`]) and, under the readout's condition, when the hover readout's
    /// reach over the frequency labels changes ([`Self::sync_ramp`], rule
    /// C); reported by no [`Cleared`] field.
    scales: canvas::Cache,
    /// The `scales` cache's ramp key at the last draw ([`draw::readout::ramp_key`]).
    ramp: Cell<Option<f64>>,
    /// The display last drawn.
    drawn: Cell<Option<Display>>,
    /// The palette the layers were last filled in ([`mode_changed`]).
    drawn_in: DrawnIn,
    /// The UI scale [`Self::top`]'s 0 dB line is snapped for ([`Scaled`]).
    scale: Scaled,
}

/// The UI scale a canvas's snapped caches were drawn at: the
/// grid's lines lie on whole device pixels of one scale, which iced's caches do not know. [`Plot`]
/// hands the app's scale over before each draw (`given`, as it hands the pointer's column); the
/// scale is a "last drawn" value of the layers, as the mode is ([`mode_changed`]), reported by no
/// [`Cleared`] field.
#[derive(Debug, Default)]
struct Scaled {
    /// The app's UI scale, set by [`Plot`] before each draw; `None` (1) outside a [`Plot`].
    given: Cell<Option<f32>>,
    /// The scale last drawn at (`None`: nothing drawn yet).
    drawn: Cell<Option<f32>>,
}

impl Scaled {
    /// The scale to draw at now, recorded as the one last drawn at, and whether it differs from
    /// the one before (the first draw is no change: every cache is empty then).
    fn sync(&self) -> (f32, bool) {
        let now = self.given.get().unwrap_or(1.0);
        let changed = self
            .drawn
            .replace(Some(now))
            .is_some_and(|last| last != now);
        (now, changed)
    }
}

/// Which layers [`Layers::sync`] (band canvas) or [`BackdropLayers::sync`] (background,
/// analyzer) cleared.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cleared {
    /// Background layer.
    pub background: bool,
    /// Analyzer layer.
    pub analyzer: bool,
    /// A fill strength changed: the hover fill (its band or strength), a leaving selected fill,
    /// the summed fill (clears the fills layer, which draws them in band order).
    pub hover_fill: bool,
    /// Bands layer.
    pub bands: bool,
    /// Labels layer.
    pub labels: bool,
    /// Overlay layer.
    pub overlay: bool,
    /// Preview layer.
    pub preview: bool,
    /// Hover readout layer.
    pub readout: bool,
    /// The bypass flag changed. No cache clears under it: the band
    /// canvas's L5 – L9 caches follow the flag through [`Layers::sync_dimmed`], the dots and the
    /// spectrum through cache twins picked by it.
    pub dim: bool,
    /// Output meter layer: its bars, hold marks and clip marks.
    pub meter: bool,
}

impl Cleared {
    /// Every field set: what a change of mode reports. [`conditions`]
    /// never sets `background` or `analyzer`, so no change of the display alone returns it.
    pub const ALL: Self = Self {
        background: true,
        analyzer: true,
        hover_fill: true,
        bands: true,
        labels: true,
        overlay: true,
        preview: true,
        readout: true,
        dim: true,
        meter: true,
    };
}

/// The palette a canvas's caches were last filled in: the colour mode's "last drawn" value.
/// A palette rather than a `theme::Mode`: it is what every colour baked into
/// the caches was read from ([`theme::palette`], the mode the window's last `view` applied on this
/// thread), so a cache is never drawn from in another one, whatever changed the mode.
pub(crate) type DrawnIn = Cell<Option<&'static Palette>>;

/// Records the palette in effect now ([`theme::palette`]) in `drawn_in` and returns whether it
/// differs from the one recorded before: a change of mode since the canvas last drew.
/// The first draw is none (every cache is empty then). Palettes compare by value: two equal
/// ones draw the same pixels.
pub(crate) fn mode_changed(drawn_in: &DrawnIn) -> bool {
    let now = theme::palette();
    drawn_in.replace(Some(now)).is_some_and(|last| last != now)
}

/// Clears each cache whose flag is set.
fn clear_where(layers: &[(&canvas::Cache, bool)]) {
    for (cache, clear) in layers {
        if *clear {
            cache.clear();
        }
    }
}

impl BackdropLayers {
    /// Clears the layers `display`'s ranges and `spectra` change against the last drawn ones,
    /// and returns them.
    /// A change of mode since the last draw ([`mode_changed`]) clears every layer and returns
    /// [`Cleared::ALL`].
    pub fn sync(&self, display: &Display, spectra: Option<&Spectra<'_>>) -> Cleared {
        let moded = mode_changed(&self.drawn_in);
        let style = display.analyzer_style;
        let analyzer = spectra.map(|s| (s.frame, s.pre.is_some(), s.post.is_some(), style));
        let last_analyzer = self.analyzer_drawn.replace(analyzer);
        let ranges = (display.range, display.analyzer_range, display.view);
        let Some(last) = self.ranges.replace(Some(ranges)) else {
            return Cleared::default();
        };
        if moded {
            clear_where(&[
                (&self.background, true),
                (&self.grid, true),
                (&self.near, true),
                (&self.analyzer, true),
                (&self.traces, true),
                (&self.analyzer_bypassed, true),
                (&self.traces_bypassed, true),
            ]);
            return Cleared::ALL;
        }
        // The spectra are drawn on the frequency axis: a new view redraws them.
        let gray = last.1 != ranges.1 || last.2 != ranges.2;
        let cleared = Cleared {
            background: last != ranges,
            analyzer: gray || last_analyzer != analyzer,
            ..Cleared::default()
        };
        clear_where(&[
            (&self.background, cleared.background),
            (&self.grid, cleared.background),
            (&self.near, cleared.background),
            (&self.analyzer, cleared.analyzer),
            (&self.traces, cleared.analyzer),
            (&self.analyzer_bypassed, cleared.analyzer),
            (&self.traces_bypassed, cleared.analyzer),
        ]);
        cleared
    }

    /// Clears the near tint's cache when the pointer's column ([`Self::pointer`]) is not the one
    /// it last drew for, and returns that column (`None`: no tint). A pointer move within one
    /// column clears nothing (no redraw of the grid per move).
    fn sync_near(&self) -> Option<f32> {
        let now = self.pointer.get();
        if self.near_drawn.replace(now) != now {
            self.near.clear();
        }
        now
    }

    /// The UI scale to draw at ([`Scaled`]); a change since the last draw clears the caches
    /// snapped for the old one: the grid, the near tint and the four spectrum layers.
    fn sync_scale(&self) -> f32 {
        let (scale, changed) = self.scale.sync();
        if changed {
            self.grid.clear();
            self.near.clear();
            // The spectrum's vertices lie on the device columns of one scale.
            self.analyzer.clear();
            self.traces.clear();
            self.analyzer_bypassed.clear();
            self.traces_bypassed.clear();
        }
        scale
    }
}

/// The band conditions of [`Cleared`] between the display `last` drawn and the display `now`
/// (every field but the backdrop's `background` and `analyzer`): what [`Layers::sync`] returns.
/// A field names a condition, not one cache: every canvas whose caches
/// hold its content clears them from this one function ([`step`]), so the canvases cannot drift.
pub(crate) fn conditions(last: &Display, now: &Display) -> Cleared {
    let range = last.range != now.range;
    // A new frequency view moves everything on the frequency axis: the
    // curves, fills, dots, preview and the readout's frequency; not the dB labels.
    let view = last.view != now.view;
    // A change of the moves alone is no band change ([`draw::Bands::still`], [`moved_only`]).
    let bands = range || view || last.bands.still() != now.bands.still();
    let preview = |d: &Display| d.hover.and_then(|h| h.preview);
    // The ghost's centre is the summed curve's row, flat on 0 dB while bypassed:
    // a flip under a preview moves it, the preview unchanged.
    let flipped = last.bypassed != now.bypassed && preview(now).is_some();
    let readout = |d: &Display| d.hover.and_then(|h| h.readout_x);
    // The meter's readout text and metering flag are the labels condition's; its rows and flags
    // the meter's.
    let meter_text = |d: &Display| (d.meter.off, d.meter.readout);
    let level = |d: &Display| crate::meter::MeterDraw {
        readout: None,
        ..d.meter
    };
    Cleared {
        hover_fill: bands || last.fill_look() != now.fill_look(),
        bands: bands || last.warm() != now.warm(),
        labels: range || meter_text(last) != meter_text(now),
        overlay: bands
            || last.held != now.held
            || last.fades != now.fades
            || last.size_list != now.size_list,
        preview: bands || preview(last) != preview(now) || flipped,
        readout: view || readout(last) != readout(now),
        dim: last.bypassed != now.bypassed,
        meter: level(last) != level(now),
        ..Cleared::default()
    }
}

/// Records `now` as the display `drawn` last and the palette in effect as the one `drawn_in`
/// last drew in ([`mode_changed`]), and returns the display it replaces with the [`conditions`]
/// between them — [`Cleared::ALL`] after a change of mode; `None` on the first
/// frame (every cache is empty).
pub(crate) fn step(
    drawn: &Cell<Option<Display>>,
    drawn_in: &DrawnIn,
    now: &Display,
) -> Option<(Display, Cleared)> {
    let moded = mode_changed(drawn_in);
    let last = drawn.replace(Some(*now))?;
    Some((
        last,
        if moded {
            Cleared::ALL
        } else {
            conditions(&last, now)
        },
    ))
}

/// Whether only the bands' moves changed between `last` and `now` (no band condition in
/// `cleared`): the caches that draw a moving curve or a dynamic mark redraw, nothing else.
pub(crate) fn moved_only(last: &Display, now: &Display, cleared: &Cleared) -> bool {
    !cleared.bands && last.bands.moves != now.bands.moves
}

/// Whether the frequency and gray labels move between `last` and `now`: the display range, the
/// analyzer range or the frequency view changed (the band canvas's `scales` cache).
pub(crate) fn scales_moved(last: &Display, now: &Display) -> bool {
    (last.range, last.analyzer_range, last.view) != (now.range, now.analyzer_range, now.view)
}

/// Clears each named cache whose flag is set.
pub(crate) fn clear_named(caches: &[(&'static str, &canvas::Cache, bool)]) {
    for (_, cache, clear) in caches {
        if *clear {
            cache.clear();
        }
    }
}

impl Layers {
    /// Clears the layers `display` changes against the last drawn one, and returns the
    /// [`conditions`] it cleared them under.
    pub fn sync(&self, display: &Display) -> Cleared {
        let Some((last, cleared)) = step(&self.drawn, &self.drawn_in, display) else {
            return Cleared::default();
        };
        // Only a change of mode returns `ALL` ([`Cleared::ALL`]): it clears the scale texts too.
        let scales = scales_moved(&last, display) || cleared == Cleared::ALL;
        clear_named(&self.caches(&cleared, scales));
        if moved_only(&last, display, &cleared) {
            // A move alone: only what draws a band's moving curve redraws (its curve, its fill,
            // the summed curve); the stems, the preview and the dots stay.
            for cache in [&self.fills, &self.curves, &self.top] {
                cache.clear();
            }
        }
        cleared
    }

    /// Every cache of this canvas, by name, with whether `cleared` (and `scales`: the scale
    /// labels moved) clears it — rule C's map. One trigger lies outside this map:
    /// on the product `scales` also clears under `readout`'s condition, narrowed to the columns
    /// where the readout reaches a label — [`Layers::sync_ramp`] with `draw::readout::ramp_key`
    /// (pinned by `scales_clear_with_the_ramp`). Another: the six L5 – L9
    /// caches also clear when the bypass flag they were drawn with changes ([`Layers::sync_dimmed`]).
    pub(crate) fn caches(
        &self,
        cleared: &Cleared,
        scales: bool,
    ) -> [(&'static str, &canvas::Cache, bool); 8] {
        [
            ("fills", &self.fills, cleared.bands || cleared.hover_fill),
            ("preview_fill", &self.preview_fill, cleared.preview),
            ("curves", &self.curves, cleared.bands),
            ("preview_curve", &self.preview_curve, cleared.preview),
            ("top", &self.top, cleared.bands),
            ("stems", &self.stems, cleared.overlay),
            ("labels", &self.labels, cleared.labels),
            // Also cleared by `sync_ramp` (the labels' ramp beside the readout), outside this map.
            ("scales", &self.scales, scales),
        ]
    }

    /// Records the frequency labels' ramp key of this draw ([`draw::readout::ramp_key`]: the
    /// readout's x while it reaches a label, else `None`) and clears the `scales` cache when it
    /// differs from the last one — the readout's condition narrowed to the moves that change a
    /// label. Returns whether it cleared.
    fn sync_ramp(&self, key: Option<f64>) -> bool {
        let changed = self.ramp.replace(key) != key;
        if changed {
            self.scales.clear();
        }
        changed
    }

    /// The UI scale to draw at ([`Scaled`]); a change since the last draw clears the six caches
    /// built for the old one: the curves, fills and creation preview sampled on its device
    /// columns (`draw::curves::columns`) — `fills`, `preview_fill`, `curves`, `preview_curve`,
    /// `top` (also the 0 dB line's snap), `stems` (the bypassed flat line).
    fn sync_scale(&self) -> f32 {
        let (scale, changed) = self.scale.sync();
        if changed {
            for cache in [
                &self.fills,
                &self.preview_fill,
                &self.curves,
                &self.preview_curve,
                &self.top,
                &self.stems,
            ] {
                cache.clear();
            }
        }
        scale
    }

    /// Records the bypass flag of this draw and, when it differs from the one the L5 – L9 caches
    /// were last drawn with, clears those six — `fills`, `preview_fill`, `curves`, `preview_curve`,
    /// `top`, `stems` — which then redraw at the flag's factor ([`bypass_factor`],
    /// per item). Not a [`Cleared`] condition (rule C: [`conditions`] and
    /// [`Self::sync`]'s return stay as they were). The first draw clears nothing (every cache is
    /// empty). Returns whether it cleared.
    fn sync_dimmed(&self, bypassed: bool) -> bool {
        let changed = self
            .dimmed
            .replace(Some(bypassed))
            .is_some_and(|last| last != bypassed);
        if changed {
            for cache in [
                &self.fills,
                &self.preview_fill,
                &self.curves,
                &self.preview_curve,
                &self.top,
                &self.stems,
            ] {
                cache.clear();
            }
        }
        changed
    }
}

/// The global bypass's factor on the α of every member of L5 – L9 (per item:
/// form: each member at its own α × `--op-dim`): [`theme::DIM`] while the plug-in is `bypassed`,
/// else exactly 1, so a frame with Bypass off is drawn bit for bit as without the flag.
fn bypass_factor(bypassed: bool) -> f32 {
    if bypassed { theme::DIM } else { 1.0 }
}

/// [`Display`]'s widget state: the double-click pairing ([`Pairing`]; iced's `ButtonPressed`
/// has no click count), the modifiers (pointer events carry none), which buttons pressed on the
/// display are down (one bit each, [`DisplayState::bit`]), whether the pointer was last over the
/// display and where it last saw it, the bands at the last redraw and whether a pointer event
/// came since (to refresh the hover after band changes the pointer did not make), the cache
/// layers.
#[derive(Debug, Default)]
pub struct DisplayState {
    pairing: Pairing,
    modifiers: keyboard::Modifiers,
    held: u8,
    pub(crate) inside: bool,
    seen_at: Option<iced::Point>,
    seen_bands: Option<draw::Bands>,
    pointer_event: bool,
    layers: Layers,
    /// Which key presses are auto-repeats.
    keys: crate::keys::Repeats,
    /// The physical key of the last arrow press that nudged, and its arrow: a release is matched
    /// to it by the physical key, as a keypad key's logical key follows Shift and NumLock at each
    /// event (KP8 is ArrowUp at the press and "8" at a release with Shift down).
    arrow_key: Option<(keyboard::key::Physical, crate::keys::Arrow)>,
    /// When the display saw its first event: the clock of a wheel event's `t_ms`.
    pub(crate) epoch: Option<Instant>,
}

/// The display's reading of iced's modifier keys (Ctrl is the platform's command key).
#[must_use]
pub fn modifiers(m: keyboard::Modifiers) -> interaction::Modifiers {
    interaction::Modifiers {
        shift: m.shift(),
        ctrl: m.command(),
        alt: m.alt(),
    }
}

impl DisplayState {
    /// Whole milliseconds (truncated) from the display's first event to `now`: a wheel event's
    /// `t_ms`, the interval [`interaction::wheel::accel`] reads.
    pub(crate) fn t_ms(&self, now: Instant) -> u64 {
        let since = self.epoch.map(|e| now.saturating_duration_since(e));
        u64::try_from(since.unwrap_or_default().as_millis()).unwrap_or(u64::MAX)
    }

    fn mods(&self) -> interaction::Modifiers {
        modifiers(self.modifiers)
    }

    fn button(button: mouse::Button) -> Option<interaction::Button> {
        match button {
            mouse::Button::Left => Some(interaction::Button::Left),
            mouse::Button::Right => Some(interaction::Button::Right),
            mouse::Button::Middle => Some(interaction::Button::Middle),
            _ => None,
        }
    }

    /// `button`'s bit in [`DisplayState::held`].
    const fn bit(button: interaction::Button) -> u8 {
        match button {
            interaction::Button::Left => 1,
            interaction::Button::Right => 2,
            interaction::Button::Middle => 4,
        }
    }
}

impl canvas::Program<Message> for Graph<'_> {
    type State = DisplayState;

    /// Press, release, wheel, leave and every move become `Message::Interaction`. Moves with
    /// no button down (hover) are not captured; a move off the display ends the hover as a
    /// leave does. With the left button held the pointer leaving the window is a
    /// [`LeaveHeld`](interaction::InputEvent::LeaveHeld) and the moves and the release that
    /// follow are forwarded wherever the pointer is. A redraw after the bands changed
    /// with no pointer event since the last one (host automation, knobs) replays the pointer's
    /// position as a move if the display last saw it there, so the hover follows the new bands
    /// (rev 2 item 4; a wheel step refreshes it in the machine).
    fn update(
        &self,
        state: &mut DisplayState,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        use interaction::InputEvent;
        let at = |p: iced::Point| geometry::Point::new(f64::from(p.x), f64::from(p.y));
        let mods = state.mods();
        let size = bounds.size();
        state.epoch.get_or_insert_with(Instant::now);
        // The press's and the moves' time (the dot drag's time rule), on the wheel's clock.
        let t_ms = state.t_ms(Instant::now());
        // The held modifiers: a `ModifiersChanged` names them, a focus change clears them.
        if let Some(m) = crate::keys::held_after(event) {
            state.modifiers = m;
            return None;
        }
        let event = match event {
            // A shortcut no layer above took (they take only the keys they use)
            // is the app's `Message::Key`, which the app gates on its own open layers. Never
            // pointer input.
            // An arrow's press and release go to the app as `Message::Arrow`, each at its
            // instant: the app holds a release back (`keys::ArrowHold`), so an X11 release / press
            // pair inside a hold does not end it. A release of the last nudging press's physical
            // key is that arrow's, whatever its logical key now.
            Event::Keyboard(keyboard::Event::KeyReleased {
                key, physical_key, ..
            }) => {
                let at = Instant::now();
                state.keys.release(key, at);
                let same =
                    |(p, a): &(keyboard::key::Physical, _)| (p == physical_key).then_some(*a);
                let held = state.arrow_key.as_ref().and_then(same);
                let arrow = held.or_else(|| crate::keys::Arrow::of(key))?;
                let event = crate::keys::ArrowEvent::Release { arrow, at };
                return Some(Action::publish(Message::Arrow(event)));
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                modifiers,
                repeat,
                physical_key,
                ..
            }) => {
                let at = Instant::now();
                let repeat = state.keys.press(key, *repeat, at);
                if let Some(nudge) = crate::keys::nudge(key, *modifiers) {
                    // Only a key the shell identified: every unidentified key compares equal.
                    let known = matches!(physical_key, keyboard::key::Physical::Code(_));
                    state.arrow_key = known.then_some((*physical_key, nudge.arrow));
                    let event = crate::keys::ArrowEvent::Press { nudge, repeat, at };
                    // Not captured: the app decides whether the arrow acts (nothing selected, a
                    // layer owning the keyboard), and with no layer open the key goes past every
                    // layer as before.
                    return Some(Action::publish(Message::Arrow(event)));
                }
                let command = crate::keys::command(key, *physical_key, *modifiers, repeat)?;
                return Some(Action::publish(Message::Key(command)).and_capture());
            }
            Event::Window(window::Event::RedrawRequested(_)) => {
                // The moves feed no hover, preview, ghost or readout: a change of them alone
                // replays nothing.
                let still = self.display.bands.still();
                let last = state.seen_bands.replace(still);
                let changed = last.is_some_and(|b| b != still);
                let pointer = std::mem::take(&mut state.pointer_event);
                let idle = state.inside && state.held == 0;
                // Only where the display last saw the pointer: a pointer that moved onto a layer
                // above (the panel, the bars) took its events there, and nothing is replayed.
                let seen = cursor.position().is_some() && cursor.position() == state.seen_at;
                let replay = changed && !pointer && idle && seen;
                let pos = cursor.position_in(bounds).filter(|_| replay)?;
                let event = InputEvent::Move {
                    pos: at(pos),
                    mods,
                    t_ms,
                };
                return Some(Action::publish(Message::Interaction { event, size }));
            }
            Event::Mouse(mouse::Event::ButtonPressed(b)) => {
                // Taken at every press, so it lives for this one (`range::take_closing_press`).
                let closing = crate::menus::range::take_closing_press();
                let button = DisplayState::button(*b)?;
                let pos = cursor.position_in(bounds)?;
                // A press that closed a light menu
                // and went on to the display starts a new pair (the press that opened the menu came
                // between it and any earlier one).
                if closing {
                    state.pairing = Pairing::default();
                }
                // The shared rule (`widgets::pairing`); a third quick press starts a
                // new pair.
                let double = state.pairing.press(*b, pos, Instant::now());
                // A press of a button already held means its release was lost (the machine ends
                // that press first, `interaction::handle`): it is held once, so the lost release
                // cannot keep moves forwarded as held ones after this press's release.
                state.held |= DisplayState::bit(button);
                let clicks = if double { 2 } else { 1 };
                InputEvent::Press {
                    button,
                    pos: at(pos),
                    mods,
                    clicks,
                    t_ms,
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(b)) => {
                // Unmapped buttons (Back/Forward) and buttons not pressed on the display were
                // never held.
                let button = DisplayState::button(*b)?;
                let bit = DisplayState::bit(button);
                if state.held & bit == 0 {
                    return None;
                }
                state.held &= !bit;
                // The release ends a press wherever the pointer is, outside the window
                // included. With no position (the shell has none after `CursorLeft` until the
                // next move; a layer above took the cursor back, as the panel does on the release
                // of a press that went past it) a left release is a Leave: a dot drag ends with
                // its last move's values, no jump.
                match cursor.position_from(bounds.position()) {
                    Some(pos) => {
                        if state.held == 0 {
                            // Whether the next idle move off the display is a Leave: the
                            // pointer may have left and come back during the press.
                            state.inside = cursor.position_in(bounds).is_some();
                        }
                        InputEvent::Release {
                            button,
                            pos: at(pos),
                            mods,
                        }
                    }
                    None if button == interaction::Button::Left => {
                        state.inside = false;
                        InputEvent::Leave
                    }
                    // A Right / Middle one ends its press here too: a menu above may take every
                    // move until it closes, so no later move would. With no button left held it
                    // is the Leave the next move on the layer
                    // above would be; `inside` stays as the last move left it, so that move is a
                    // Leave again (an open right-click menu keeps the hover through this one).
                    None if state.held == 0 => InputEvent::Leave,
                    // With a button still held a Leave would end the left button's drag (rev 1
                    // item 2): a release at the last point the display saw.
                    None => {
                        let seen = state.seen_at?;
                        let pos = iced::Point::new(seen.x - bounds.x, seen.y - bounds.y);
                        InputEvent::Release {
                            button,
                            pos: at(pos),
                            mods,
                        }
                    }
                }
            }
            // While a button is held a move is forwarded wherever the pointer is, outside the
            // display (negative positions included) too, and `inside` follows the
            // pointer (rev 1 item 3).
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.held != 0 => {
                state.inside = cursor.position_in(bounds).is_some();
                let pos = at(cursor.position_from(bounds.position())?);
                InputEvent::Move { pos, mods, t_ms }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let event = match cursor.position_in(bounds) {
                    Some(p) => {
                        state.inside = true;
                        InputEvent::Move {
                            pos: at(p),
                            mods,
                            t_ms,
                        }
                    }
                    None if std::mem::take(&mut state.inside) => InputEvent::Leave,
                    None => return None,
                };
                state.pointer_event = true;
                state.seen_at = cursor.position();
                return Some(Action::publish(Message::Interaction { event, size }));
            }
            // With the left button held the host keeps sending the window the moves and
            // the release (X11's implicit pointer grab), so the left button stays held and the
            // machine decides what goes on (`LeaveHeld`: a dot drag). Right / Middle presses end
            // here, as before; with no left button held it is a Leave.
            Event::Mouse(mouse::Event::CursorLeft) => {
                state.inside = false;
                state.held &= DisplayState::bit(interaction::Button::Left);
                if state.held == 0 {
                    InputEvent::Leave
                } else {
                    InputEvent::LeaveHeld
                }
            }
            // With the left button held the wheel is forwarded wherever the pointer is,
            // outside the window too (the host keeps sending it during the grab, as the moves):
            // during a dot drag it belongs to the drag. The machine ignores it off the window
            // otherwise. With no button held only over the display.
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let left = DisplayState::bit(interaction::Button::Left);
                let pos = if state.held & left != 0 {
                    cursor.position_from(bounds.position())
                } else {
                    cursor.position_in(bounds)
                };
                let pos = at(pos?);
                let notches = match *delta {
                    mouse::ScrollDelta::Lines { y, .. } => f64::from(y),
                    mouse::ScrollDelta::Pixels { y, .. } => {
                        f64::from(y) / interaction::constants::WHEEL_PX_PER_NOTCH
                    }
                };
                InputEvent::Scroll {
                    pos,
                    notches,
                    mods,
                    t_ms,
                }
            }
            _ => return None,
        };
        state.pointer_event = true;
        state.seen_at = cursor.position();
        Some(Action::publish(Message::Interaction { event, size }).and_capture())
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let size = bounds.size();
        let display = &self.display;
        let layout = Layout::new(size, self.regions, display.range, display.view)
            .with_analyzer_range(display.analyzer_range);
        let layers = &state.layers;
        layers.sync(display);
        let readout_x = display.hover.and_then(|h| h.readout_x);
        layers.sync_ramp(draw::readout::ramp_key(&layout, readout_x));
        layers.sync_dimmed(display.bypassed);
        let scale = layers.sync_scale();
        let fill_look = display.fill_look();
        // L5 – L9 each at its own α × this; the solo picture, the
        // lasso and the scale texts never take it.
        let k = bypass_factor(display.bypassed);
        // The fills, band curves and composite share one sampling of the bands per redraw.
        let sampled = OnceCell::new();
        let curves = || {
            sampled.get_or_init(|| {
                draw::curves::Curves::new(&layout, &display.bands, f64::from(scale))
            })
        };
        let bands = &display.bands;
        let ground = [
            layers.fills.draw(renderer, size, |f| {
                draw::dynamics::region(f, &layout, bands, k);
                draw::fills(f, &layout, (curves(), bands), &fill_look, k);
            }),
            layers.preview_fill.draw(renderer, size, |f| {
                let look = preview_look(display, &layout, false);
                draw::preview::draw_fill_faded(f, &layout, (look, k), bands, f64::from(scale));
            }),
            layers.curves.draw(renderer, size, |f| {
                draw::dynamics::span(f, &layout, (curves(), bands), k);
                draw::band_curves(f, &layout, (curves(), bands), k);
            }),
            layers.preview_curve.draw(renderer, size, |f| {
                let look = preview_look(display, &layout, false);
                draw::preview::draw_curve_faded(f, &layout, (look, k), bands, f64::from(scale));
            }),
            layers.top.draw(renderer, size, |f| {
                draw::top_at(f, &layout, (curves(), bands), scale, k);
            }),
            layers.stems.draw(renderer, size, |f| {
                draw::stems(f, &layout, bands, k);
                // Bypassed, the flat line over L5 – L9 at full strength. It depends on
                // the layout, the flag and the solo factor: this cache clears on each.
                if display.bypassed {
                    draw::curves::draw_bypass_flat(f, &layout, curves(), bands);
                }
                draw::solo_picture(f, &layout, bands);
            }),
        ];
        #[cfg(test)]
        let ground = members::kept(ground);
        ground
            .into_iter()
            .chain(
                display
                    .lasso
                    .map(|r| draw::lasso::geometry(renderer, size, &layout, r)),
            )
            .chain([
                layers.scales.draw(renderer, size, |f| {
                    draw::scales::draw_scale_labels_near(f, &layout, readout_x);
                }),
                layers.labels.draw(renderer, size, |f| {
                    draw::labels_with(f, &layout, (false, true));
                }),
            ])
            .collect()
    }

    /// The dynamic piece's cursor while it is pointed at or held (held: wherever the pointer
    /// is): vertical resize for the range handle, horizontal resize for a corner tab; else
    /// none, so the layers above decide.
    fn mouse_interaction(
        &self,
        state: &DisplayState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        use interaction::dynamics::Cursor;
        let Some(p) = self.display.dyn_pointer else {
            return mouse::Interaction::default();
        };
        if !(p.held || state.held != 0 || cursor.is_over(bounds)) {
            return mouse::Interaction::default();
        }
        match p.grab.cursor() {
            Cursor::ResizeVertical => mouse::Interaction::ResizingVertically,
            Cursor::ResizeHorizontal => mouse::Interaction::ResizingHorizontally,
        }
    }
}

/// The creation preview of `display` on `layout` ([`interaction::hover::look_on`] with its bypass
/// flag: the ghost on the flat summed curve while bypassed): its curve
/// (`ghost` false: the band canvas's L6b) or its ghost (`ghost` true: the marks canvas's L11c).
pub(crate) fn preview_look(
    display: &Display,
    layout: &Layout,
    ghost: bool,
) -> Option<draw::preview::Look> {
    let (bands, hover) = (&display.bands, display.hover);
    let look = interaction::hover::look_on(bands, layout, hover, display.bypassed)?;
    let is_ghost = matches!(look, draw::preview::Look::Ghost { .. });
    (is_ghost == ghost).then_some(look)
}

impl canvas::Program<Message> for Backdrop<'_> {
    type State = BackdropLayers;

    fn draw(
        &self,
        layers: &BackdropLayers,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let size = bounds.size();
        let Graph {
            display,
            spectra,
            regions,
        } = &self.0;
        let layout = Layout::new(size, regions, display.range, display.view)
            .with_analyzer_range(display.analyzer_range);
        layers.sync(display, spectra.as_ref());
        let scale = layers.sync_scale();
        let near = layers.sync_near();
        // While bypassed the spectrum's twins (S1 as one area, each line at `--op-dim`).
        let bypassed = display.bypassed;
        let (areas, lines) = match bypassed {
            false => (&layers.analyzer, &layers.traces),
            true => (&layers.analyzer_bypassed, &layers.traces_bypassed),
        };
        let spectra_part = |cache: &canvas::Cache, part| {
            cache.draw(renderer, size, |f| {
                if let Some(spectra) = spectra {
                    let mut columns = layers.columns.borrow_mut();
                    let mut paints = layers.paints.borrow_mut();
                    let style = display.analyzer_style;
                    let scratch = (&mut *columns, &mut *paints);
                    let how = (part, style, bypassed);
                    draw::analyzer::draw(f, &layout, spectra, scratch, how, scale);
                }
            })
        };
        let tint = near.map(|column| {
            layers.near.draw(renderer, size, |f| {
                draw::grid::near_tint_at(f, &layout, column, scale);
            })
        });
        [
            layers
                .background
                .draw(renderer, size, |f| draw::grid::background(f, &layout)),
            spectra_part(areas, draw::analyzer::Part::Areas),
            layers
                .grid
                .draw(renderer, size, |f| draw::grid::lines_at(f, &layout, scale)),
        ]
        .into_iter()
        .chain(tint)
        .chain([spectra_part(lines, draw::analyzer::Part::Lines)])
        .collect()
    }
}

/// `graph` as the plot's five canvases in a `Stack` (the plot's layer order), filling
/// its container: the [`Backdrop`] (ground, post area, grid, traces), the band canvas (fills,
/// curves, 0 dB line, composite, stems, solo picture, lasso, then the scale texts), the edges
/// ([`plot_layers::Edges`]: the range button, the meter and its readout), the marks
/// ([`plot_layers::Marks`]: the dots, the ghost, the dots' numbers — over the edges)
/// and the readouts ([`plot_layers::Readouts`]: the hover readout). iced draws a
/// canvas's text after all of its geometry, and a `Stack` draws each child after the first in a
/// layer of its own, so a layer that must lie over another's text is in a later canvas. The band
/// canvas keeps every event: the three above it override neither `Program::update` nor
/// `Program::mouse_interaction`, so the `Stack` never levitates the cursor for it; its own
/// `mouse_interaction` is the dynamic pieces' cursor ([`Display::dyn_pointer`]).
#[must_use]
pub fn element(graph: Graph<'_>) -> Element<'_, Message> {
    plot(graph, false, 1.0)
}

/// [`element`], with whether a layer that takes every move is open (`menu_open`: the app's
/// right-click menu or the range drop-down): the near tint's source reads it ([`Plot::live`]).
/// `scale`: the app's UI scale, which [`Plot`] hands the grid's layers ([`Scaled`]).
fn plot(graph: Graph<'_>, menu_open: bool, scale: f32) -> Element<'_, Message> {
    let backdrop = Canvas::new(Backdrop(graph))
        .width(Length::Fill)
        .height(Length::Fill);
    let bands = Canvas::new(graph).width(Length::Fill).height(Length::Fill);
    let edges = Canvas::new(plot_layers::Edges(graph))
        .width(Length::Fill)
        .height(Length::Fill);
    let marks = Canvas::new(plot_layers::Marks(graph))
        .width(Length::Fill)
        .height(Length::Fill);
    let readouts = Canvas::new(plot_layers::Readouts(graph))
        .width(Length::Fill)
        .height(Length::Fill);
    let stack = Stack::with_children([
        backdrop.into(),
        bands.into(),
        edges.into(),
        marks.into(),
        readouts.into(),
    ])
    .width(Length::Fill)
    .height(Length::Fill);
    Element::new(Plot {
        stack: stack.into(),
        graph,
        live: Plot::live(menu_open),
        scale,
    })
}

/// The plot's `Stack` ([`element`]) with the near tint's source:
/// before each draw it copies the band canvas's own input state — [`DisplayState`]'s `inside`
/// and `seen_at`, which a move inside sets and a `CursorLeft` or a levitated move clears — into
/// the backdrop's [`BackdropLayers::pointer`] as the pointer's column, so the tint follows the
/// display's view of the pointer and never the draw cursor. Every other call goes to the `Stack`
/// unchanged, with the `Stack`'s own tree (this widget's tag, state and children are its): no
/// event, capture, cursor or hover changes.
struct Plot<'a> {
    stack: Element<'a, Message>,
    /// The display this plot draws: its [`Layout`] names the plot rectangle the tint keeps to.
    graph: Graph<'a>,
    /// [`Plot::live`] for the display this plot draws.
    live: bool,
    /// The app's UI scale: handed to the backdrop's and the band canvas's layers before each
    /// draw ([`Plot::copy_scale`].a1 item B).
    scale: f32,
}

impl Plot<'_> {
    /// Whether the display's own view of the pointer (`DisplayState::inside`, at `seen_at`) may
    /// name where the tint stands (over the plot rectangle, label strip and corners
    /// included; not over a block above it). Over the plot the tint shows whatever the machine
    /// shows there — no hover, a held lasso or scale drag, the strip or the last row alike.
    /// A layer above the plot that takes a move from it leaves
    /// `seen_at` behind the draw cursor, and [`Plot::copy_pointer`]'s freshness test drops it. An
    /// open layer that takes every move — the right-click menu or the range drop-down
    /// (`menu_open`) — leaves the plot without moves, so a tint there could not follow the pointer:
    /// none while one is open. `menu_open` is
    /// defence in depth: through the app the context menu also leaves the plot's draw cursor
    /// unavailable and the range drop-down clears the hover, so no app-level test separates it
    /// from those effects — it is pinned only by `grid_tint_source_rule`; keep it.
    fn live(menu_open: bool) -> bool {
        !menu_open
    }

    /// The pointer's column the band canvas's state names (`None`: not over the display, outside
    /// the plot rectangle — the top bar the canvas spans beneath, say —, not [`Plot::live`], or
    /// not where the draw `cursor` is now), and where the backdrop's state
    /// takes it: children 0 and 1 of the `Stack`'s tree. The column is always `seen_at`'s; the
    /// cursor only tells whether that move is still the pointer's last one, as the band canvas's
    /// replay asks (`seen`): after a layer that took the moves closes (Escape on the right-click
    /// menu), the display last saw the pointer where that layer opened, and the tint
    /// waits for the next move instead of standing there.
    fn copy_pointer(&self, tree: &Tree, bounds: Rectangle, cursor: mouse::Cursor) {
        let [backdrop, bands, ..] = tree.children.as_slice() else {
            return;
        };
        // Invariant: `plot` builds the `Stack` with the band canvas (`Graph`, state
        // `DisplayState`) as child 1 and the backdrop (state `BackdropLayers`) as child 0.
        let display = bands.state.downcast_ref::<DisplayState>();
        let Display { range, view, .. } = self.graph.display;
        let plot = Layout::new(bounds.size(), self.graph.regions, range, view).plot();
        let over_plot =
            |p: iced::Point| plot.contains(p - (bounds.position() - iced::Point::ORIGIN));
        let seen = display.seen_at.filter(|&p| {
            display.inside && self.live && cursor.position() == Some(p) && over_plot(p)
        });
        let column = seen.map(|p| draw::grid::pointer_column(p.x - bounds.x));
        // Invariant: child 0 is the `Backdrop` canvas (see above).
        let layers = backdrop.state.downcast_ref::<BackdropLayers>();
        layers.pointer.set(column);
    }

    /// Hands the app's UI scale to the layers snapped for it:
    /// B): the backdrop's (the grid, the near tint, the spectrum) and the band canvas's (the 0 dB
    /// line) — children 0 and 1 of the `Stack`'s tree, as [`Plot::copy_pointer`] reads them.
    fn copy_scale(&self, tree: &Tree) {
        let [backdrop, bands, ..] = tree.children.as_slice() else {
            return;
        };
        // Invariant: `plot` builds the `Stack` with the backdrop (state `BackdropLayers`) as
        // child 0 and the band canvas (state `DisplayState`) as child 1.
        let backdrop = backdrop.state.downcast_ref::<BackdropLayers>();
        backdrop.scale.given.set(Some(self.scale));
        let bands = bands.state.downcast_ref::<DisplayState>();
        bands.layers.scale.given.set(Some(self.scale));
    }
}

impl Widget<Message, Theme, Renderer> for Plot<'_> {
    fn size(&self) -> Size<Length> {
        self.stack.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.stack.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        self.stack.as_widget_mut().layout(tree, renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &iced::advanced::renderer::Style,
        layout: WidgetLayout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.copy_pointer(tree, layout.bounds(), cursor);
        self.copy_scale(tree);
        self.stack
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn tag(&self) -> tree::Tag {
        self.stack.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.stack.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.stack.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.stack.as_widget().diff(tree);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: WidgetLayout<'_>,
        renderer: &Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        self.stack
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: WidgetLayout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.stack.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: WidgetLayout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.stack
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: WidgetLayout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, Message, Theme, Renderer>> {
        self.stack
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}

/// The bands of `state` as the display draws them and places the dynamic pieces (the range
/// handle, its pins, the tabs): one input for the drawing ([`display_of`]) and the press areas
/// (`interaction::dynamics`), so the two cannot drift.
#[must_use]
pub(crate) fn placed_bands(state: &EqState) -> draw::Bands {
    draw::Bands {
        panel: crate::panel::Model::of(state).map(draw::PanelPlace),
        ..draw::Bands::new(&state.snapshot, &state.selection)
    }
}

/// The [`Display`] [`view`] draws for `state`: its drawn range, frequency view, bands, selection,
/// hover, lasso, and whether the plug-in is bypassed (the snapshot's `output.bypass`, which a Bypass click and
/// a host change both set: shown on the next frame). With the Help menu's previews off
/// the hover carries no creation preview, so neither the preview curve nor the ghost node is drawn.
#[must_use]
pub fn display_of(state: &EqState) -> Display {
    // Auto-EQ Sketch off → no hover / creation
    // preview. The one gate: the hover's band, fill and readout stay, and a
    // click still creates (`graph::interaction` never reads the drawn preview). INFERRED: creation
    // unchanged with previews off (the off state is not measured).
    let previews = state.switches.previews;
    let hover = state.hover.map(|h| match previews {
        true => h,
        false => crate::model::Hover { preview: None, ..h },
    });
    // `Frequency readout` off: the drawn hover has no readout (labels, plates as with none); the
    // state's hover keeps it, so the hover itself is unchanged.
    let readout = state.switches.readout;
    let hover = hover.map(|h| crate::model::Hover {
        readout_x: h.readout_x.filter(|_| readout),
        ..h
    });
    Display {
        range: state.drawn_range(),
        view: state.view,
        analyzer_range: state.snapshot.analyzer.range,
        bands: placed_bands(state),
        hover,
        lasso: state.lasso,
        bypassed: state.snapshot.output.bypass,
        // The app's drag, not the state's: [`view_held`] sets it.
        held: 0,
        // The app's fade clock, not the state's: [`view_held`] sets them; every form at once.
        fades: draw::nodes::Fades::default(),
        fills: fades::Fills::default(),
        shown_box: None,
        // The app's meter, not the state's: [`view`] sets it.
        meter: crate::meter::MeterDraw::default(),
        // The app's drop-down, not the state's: [`view_held`] sets it.
        range_open: false,
        // The app's machine, not the state's: [`view_held`] sets it.
        drawn_out: None,
        param_box: state.switches.param_box,
        // The app's right-click layer, not the state's: [`view_held`] sets it.
        size_list: false,
        // The app's, not the state's: [`view_held`] sets it.
        analyzer_style: draw::analyzer::AnalyzerStyle::TwoTone,
        // The app's machine, not the state's: [`view_held`] sets it.
        dyn_pointer: None,
    }
}

/// The display of `state` on `regions` ([`display_of`]) with `spectra` under the bands and the
/// output meter drawn as `meter`, filling its container ([`element`]): what
/// `SauceApp::view` shows when the spike is off.
#[must_use]
pub fn view<'a>(
    state: &'a EqState,
    regions: &'static Regions,
    spectra: Option<Spectra<'a>>,
    meter: crate::meter::MeterDraw,
) -> Element<'a, Message> {
    view_held(
        state,
        regions,
        spectra,
        (meter, 0, false, 1.0, false, None),
        (
            false,
            draw::analyzer::AnalyzerStyle::TwoTone,
            [None; sauceeq_dsp::band::MAX_BANDS],
            None,
        ),
        (draw::nodes::Fades::default(), fades::Fills::default(), None),
    )
}

/// [`view`] with the bands a dot drag holds (`held`, bit `i` band index `i`: the app's
/// [`draw::held`] of its machine's mode) drawn in the held form, and whether the
/// app's right-click menu or range drop-down is open (`menu_open`, which hides the near tint:
/// [`Plot::live`]), at the app's UI `scale` (the grid's device pixels, [`Scaled`];
/// [`view`] draws at 1), whether the range drop-down is open ([`Display::range_open`]), and
/// the band a held curve drag is drawing out (`drawn_out`: the app's
/// `Interaction::drawing_out`, [`Display::drawn_out`]), and whether the
/// window size list is open (`size_list`, [`Display::size_list`]) with the spectrum's colour
/// style (`analyzer_style`, [`Display::analyzer_style`]), and the fade clock's values for the
/// dots and the fills (`fades`, `fills`: the app's [`fades::Clock`]; [`Display::fades`],
/// [`Display::fills`]).
#[must_use]
pub fn view_held<'a>(
    state: &'a EqState,
    regions: &'static Regions,
    spectra: Option<Spectra<'a>>,
    (meter, held, menu_open, scale, range_open, drawn_out): (
        crate::meter::MeterDraw,
        u32,
        bool,
        f32,
        bool,
        Option<sauceeq_dsp::band::BandId>,
    ),
    (size_list, analyzer_style, live, dyn_pointer): (
        bool,
        draw::analyzer::AnalyzerStyle,
        [Option<crate::backend::DynamicsLive>; sauceeq_dsp::band::MAX_BANDS],
        Option<interaction::dynamics::Pointer>,
    ),
    (fades, fills, shown_box): (
        draw::nodes::Fades,
        fades::Fills,
        Option<sauceeq_dsp::band::BandId>,
    ),
) -> Element<'a, Message> {
    let base = display_of(state);
    let display = Display {
        bands: base.bands.with_live(&live, base.bypassed),
        meter,
        held,
        range_open,
        drawn_out,
        size_list,
        analyzer_style,
        dyn_pointer,
        fades,
        fills,
        shown_box,
        ..base
    };
    let graph = Graph {
        display,
        spectra,
        regions,
    };
    plot(graph, menu_open, scale)
}

/// Test equipment (the bypass group test's "the frame without L5 – L9"), kept out of
/// the product's draw path but for [`Graph`]'s one `cfg(test)` call of [`members::kept`].
#[cfg(test)]
mod members {
    use std::cell::Cell;

    use super::Geometry;

    thread_local! {
        /// Which of the band canvas's six L5 – L9 geometries a draw on this thread pushes, bit
        /// `i` the `i`-th of `fills`, `preview_fill`, `curves`, `preview_curve`, `top`, `stems`
        /// (the last with the solo picture it shares a cache with). All six unless a test says
        /// otherwise.
        pub(crate) static MEMBERS: Cell<u8> = const { Cell::new(0b11_1111) };
    }

    /// The geometries of `ground` (the six, in [`MEMBERS`]' order) whose bit is set.
    pub(super) fn kept(ground: [Geometry; 6]) -> impl Iterator<Item = Geometry> {
        ground
            .into_iter()
            .zip(0u8..)
            .filter_map(|(g, i)| (MEMBERS.get() & (1 << i) != 0).then_some(g))
    }
}

#[cfg(all(test, feature = "render"))]
use members::MEMBERS;

/// The global bypass's render tests, per item.
#[cfg(all(test, feature = "render"))]
mod bypass_ds_tests;

/// Layer invalidation.
#[cfg(test)]
pub(crate) mod layer_tests {
    use iced::advanced::clipboard;
    use iced::advanced::renderer::{Headless, Style};
    use iced::{Color, Size, window};
    use iced_test::runtime::UserInterface;
    use iced_test::runtime::user_interface::Cache;

    use super::*;
    use crate::backend::{BandSlot, EqSnapshot};
    use crate::model::Selection;
    use crate::regions::Regions;
    use crate::scenes::set5_snapshot;

    /// The tint's source rule: the tint does not
    /// depend on what the machine shows over the plot, and never shows while the right-click menu
    /// or the range drop-down is open — the open layer hides it even where the hover is kept
    /// beneath it. Through the app the open layer also leaves the plot's draw cursor
    /// unavailable, so this rule is pinned here on its own.
    #[test]
    fn grid_tint_source_rule() {
        assert!(Plot::live(false), "no layer open: the tint may show");
        assert!(
            !Plot::live(true),
            "a layer that takes every move is open: no tint"
        );
    }

    /// Rule C: the near cache clears only when the pointer's column
    /// changes — the same column twice clears nothing, a new column clears, and `None` draws
    /// nothing (and clears what was drawn).
    #[test]
    fn sync_near_clears_on_a_new_column_only() {
        let layers = BackdropLayers::default();
        let size = Size::new(40.0, 40.0);
        let draws = Cell::new(0_u32);
        let r = renderer();
        // `Cache::draw` by its path: the layout guard (`regions::guard_tests`) resolves a
        // `.draw(` call by name and would take it for the test `Program::draw` in this file.
        let draw = || {
            let _ = canvas::Cache::draw(&layers.near, &r, size, |_| {
                draws.set(draws.get() + 1);
            });
        };
        layers.pointer.set(Some(10.5));
        assert_eq!(layers.sync_near(), Some(10.5));
        draw();
        assert_eq!(draws.get(), 1, "first column: drawn once");
        assert_eq!(layers.sync_near(), Some(10.5));
        draw();
        assert_eq!(draws.get(), 1, "the same column again: no clear, no redraw");
        layers.pointer.set(Some(11.5));
        assert_eq!(layers.sync_near(), Some(11.5));
        draw();
        assert_eq!(draws.get(), 2, "a new column: cleared and redrawn");
        layers.pointer.set(None);
        assert_eq!(layers.sync_near(), None, "no column: nothing to draw");
        assert_eq!(layers.near_drawn.get(), None);
        layers.pointer.set(Some(11.5));
        assert_eq!(layers.sync_near(), Some(11.5));
        draw();
        assert_eq!(draws.get(), 3, "back from `None`: cleared and redrawn");
    }

    /// Both canvases' layers, synced together: what one frame clears.
    #[derive(Debug, Default)]
    pub(crate) struct Both {
        bands: Layers,
        backdrop: BackdropLayers,
    }

    impl Both {
        pub(crate) fn sync(&self, d: &Display, spectra: Option<&Spectra<'_>>) -> Cleared {
            let (a, b) = (self.bands.sync(d), self.backdrop.sync(d, spectra));
            Cleared {
                background: b.background,
                analyzer: b.analyzer,
                ..a
            }
        }
    }

    /// The yellow labels' layer is cleared by a display range change only: band and
    /// selection changes redraw the bands, not the labels, nor the backdrop.
    #[test]
    fn band_or_selection_change_clears_bands_not_background() {
        let layers = Both::default();
        let snapshot = set5_snapshot(DisplayRange::Db12);
        let bands = draw::Bands::new(&snapshot, &Selection::default());
        let mut d = Display {
            range: DisplayRange::Db12,
            bands,
            ..Display::default()
        };
        assert_eq!(layers.sync(&d, None), Cleared::default(), "first draw");
        assert_eq!(layers.sync(&d, None), Cleared::default(), "unchanged");
        d.bands.slots[1].params.gain_db = 4.0;
        let band_change = Cleared {
            background: false,
            analyzer: false,
            hover_fill: true,
            bands: true,
            labels: false,
            overlay: true,
            preview: true,
            // The readout is the pointer's, not the bands'.
            readout: false,
            // The dimming is the bypass flag's.
            dim: false,
            // The meter is its rows' and flags'.
            meter: false,
        };
        assert_eq!(layers.sync(&d, None), band_change, "gain change");
        d.bands.selected = 1;
        assert_eq!(layers.sync(&d, None), band_change, "selection change");
        d.range = DisplayRange::Db30;
        let all = Cleared {
            background: true,
            labels: true,
            ..band_change
        };
        assert_eq!(layers.sync(&d, None), all, "range change");
    }

    /// The stale-cache guard for the view. Frames drawn one after another on the
    /// same widget state (full, ×2 about 1 kHz, that view panned, full again) each equal a fresh
    /// render of their display, and each differs from the one before.
    #[test]
    fn redraw_after_a_view_change_draws_the_new_view() {
        let snapshot = set5_snapshot(DisplayRange::Db12);
        let bands = draw::Bands::new(&snapshot, &Selection::default());
        let full = Layout::new(
            crate::scenes::REFERENCE_SIZE,
            &Regions::PRODUCT,
            DisplayRange::Db12,
            FreqView::full(),
        );
        let zoomed = full.zoom_by_drag(full.x_of_freq(1000.0), -100.0);
        let panned = full.with_view(zoomed).pan_by_drag(-60.0);
        let views = [FreqView::full(), zoomed, panned, FreqView::full()];
        let mut r = renderer();
        let mut cache = Cache::default();
        let mut frames: Vec<Vec<u8>> = Vec::new();
        for view in views {
            let d = Display {
                range: DisplayRange::Db12,
                view,
                bands,
                ..Display::default()
            };
            let (shot, next) = frame(&mut r, cache, d);
            cache = next;
            let (fresh, _) = frame(&mut r, Cache::default(), d);
            assert!(shot == fresh, "{view:?}: frame equals a fresh render");
            if let Some(last) = frames.last() {
                let changed = last.iter().zip(&shot).filter(|(a, b)| a != b).count();
                assert!(changed > 20_000, "{view:?}: {changed} channels changed");
            }
            frames.push(shot);
        }
        assert!(
            frames[0] == frames[3],
            "the reset draws the full view again"
        );
    }

    /// The bypass flag going on or off clears the dimming layer and
    /// nothing else; with it on, band, selection and range changes clear what they cleared before
    /// and leave the dimming (it covers the plot, which no band or range moves).
    /// The "dimming layer" is the six caches [`Layers::sync_dimmed`] clears.
    #[test]
    fn the_bypass_flag_clears_only_the_dimming_layer() {
        let layers = Both::default();
        let snapshot = set5_snapshot(DisplayRange::Db12);
        let mut d = Display {
            range: DisplayRange::Db12,
            bands: draw::Bands::new(&snapshot, &Selection::default()),
            ..Display::default()
        };
        let none = Cleared::default();
        let dim = Cleared { dim: true, ..none };
        assert_eq!(layers.sync(&d, None), none, "first draw");
        d.bypassed = true;
        assert_eq!(layers.sync(&d, None), dim, "bypass on");
        assert_eq!(layers.sync(&d, None), none, "still on");
        d.bands.slots[1].params.gain_db = 4.0;
        let c = layers.sync(&d, None);
        assert!(c.bands && c.overlay && !c.dim, "gain change: {c:?}");
        d.bands.selected = 1;
        let c = layers.sync(&d, None);
        assert!(c.bands && !c.dim, "selection change: {c:?}");
        d.range = DisplayRange::Db30;
        let c = layers.sync(&d, None);
        assert!(c.background && c.labels && !c.dim, "range change: {c:?}");
        d.bypassed = false;
        assert_eq!(layers.sync(&d, None), dim, "bypass off");
        assert_eq!(layers.sync(&d, None), none, "still off");
    }

    /// A new analyzer frame clears only the analyzer layer; band,
    /// selection and display-range changes leave it; switching a spectrum off or the spectra
    /// going clear it; an analyzer range change clears background + analyzer (the gray labels
    /// and the spectrum's y mapping both move).
    #[test]
    fn analyzer_frames_clear_only_the_analyzer_layer() {
        let layers = Both::default();
        let snapshot = set5_snapshot(DisplayRange::Db12);
        let mut d = Display {
            range: DisplayRange::Db12,
            bands: draw::Bands::new(&snapshot, &Selection::default()),
            ..Display::default()
        };
        let bins = [-20.0f32; 3];
        let spectra = |frame, post: bool| Spectra {
            pre: Some(&bins[..]),
            post: post.then_some(&bins[..]),
            sample_rate: 48_000.0,
            tilt_db_per_oct: 4.5,
            frame,
        };
        let none = Cleared::default();
        let analyzer = Cleared {
            analyzer: true,
            ..none
        };
        assert_eq!(layers.sync(&d, Some(&spectra(1, true))), none, "first draw");
        assert_eq!(layers.sync(&d, Some(&spectra(2, true))), analyzer, "frame");
        assert_eq!(layers.sync(&d, Some(&spectra(2, true))), none, "same frame");
        d.bands.slots[1].params.gain_db = 4.0;
        assert!(
            !layers.sync(&d, Some(&spectra(2, true))).analyzer,
            "band change"
        );
        d.bands.selected = 1;
        assert!(
            !layers.sync(&d, Some(&spectra(2, true))).analyzer,
            "selection"
        );
        d.range = DisplayRange::Db30;
        let c = layers.sync(&d, Some(&spectra(2, true)));
        assert!(c.background && !c.analyzer, "display range: {c:?}");
        assert_eq!(
            layers.sync(&d, Some(&spectra(2, false))),
            analyzer,
            "post off"
        );
        d.analyzer_range = AnalyzerRange::Db120;
        let gray = Cleared {
            background: true,
            ..analyzer
        };
        assert_eq!(
            layers.sync(&d, Some(&spectra(2, false))),
            gray,
            "analyzer range"
        );
        assert_eq!(layers.sync(&d, None), analyzer, "spectra gone");
    }

    /// A headless tiny-skia renderer (as `smoke_tests`).
    fn renderer() -> Renderer {
        crate::theme::load_fonts();
        let font = crate::theme::FONT;
        let new = <Renderer as Headless>::new(font, iced::Pixels(16.0), Some("tiny-skia"));
        iced::futures::executor::block_on(new).expect("headless tiny-skia renderer")
    }

    /// One frame of `display` through iced: build the widget tree ([`element`]) on `cache`
    /// (which keeps both canvases' states, i.e. their layers, across frames as the shell does),
    /// a redraw pass, `Program::draw`, a screenshot. Returns the pixels and the cache for the
    /// next frame.
    fn frame(r: &mut Renderer, cache: Cache, display: Display) -> (Vec<u8>, Cache) {
        frame_at(r, cache, display, crate::scenes::REFERENCE_SIZE)
    }

    /// [`frame`] at window `size`.
    fn frame_at(r: &mut Renderer, cache: Cache, display: Display, size: Size) -> (Vec<u8>, Cache) {
        let spectra = None;
        let root = element(Graph {
            display,
            spectra,
            regions: &Regions::PRODUCT,
        });
        let mut ui = UserInterface::build(root, size, cache, r);
        let redraw = [iced::Event::Window(window::Event::RedrawRequested(
            std::time::Instant::now(),
        ))];
        let none = mouse::Cursor::Unavailable;
        let _ = ui.update(&redraw, none, r, &mut clipboard::Null, &mut Vec::new());
        let style = Style {
            text_color: Color::WHITE,
        };
        ui.draw(r, &Theme::Dark, &style, none);
        let pixels = Size::new(size.width as u32, size.height as u32);
        let shot = r.screenshot(pixels, 1.0, Color::BLACK);
        (shot, ui.into_cache())
    }

    /// RGB at pixel (`x`, `y`) of a 1187-wide frame.
    fn px(rgba: &[u8], (x, y): (usize, usize)) -> [u8; 3] {
        let i = (y * 1187 + x) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2]]
    }

    /// Pixel (`x`, `y`) counted from the top-left corner of `layout`'s plot: the sample points
    /// here were read at the reference window, whose plot starts at the window's (0, 0) (a
    /// pixel test finds its points through its own layout).
    fn plot_px(layout: &Layout, (x, y): (usize, usize)) -> (usize, usize) {
        let plot = layout.plot();
        (plot.x as usize + x, plot.y as usize + y)
    }

    /// The dot's body pixel nearest `centre` in a 1187-wide frame (F-b3): in the
    /// ±8 px box around the pixel under `centre`, the nearest one (ties: smaller row, then
    /// smaller column) whose every channel lies in the dot finder's window for the band colour
    /// `colour`: [`colour` − 10, `colour` halfway to white + 10] (the window of
    /// `smoke_tests::node_pixels`). `None` when no pixel of the box does.
    fn body_pixel(rgba: &[u8], centre: iced::Point, colour: Color) -> Option<(usize, usize)> {
        let ch = |k: Color| {
            let [r, g, b, _] = k.into_rgba8();
            [r, g, b].map(i32::from)
        };
        let half = |v: f32| v + (1.0 - v) * 0.5;
        let lo = ch(colour);
        let hi = ch(Color::from_rgb(
            half(colour.r),
            half(colour.g),
            half(colour.b),
        ));
        let (cx, cy) = (centre.x.floor() as i32, centre.y.floor() as i32);
        (-8..=8i32)
            .flat_map(|dy| (-8..=8i32).map(move |dx| (dx, dy)))
            .map(|(dx, dy)| ((cx + dx) as usize, (cy + dy) as usize))
            .filter(|&p| {
                let q = px(rgba, p).map(i32::from);
                (0..3).all(|i| q[i] >= lo[i] - 10 && q[i] <= hi[i] + 10)
            })
            .min_by_key(|&(x, y)| {
                let (dx, dy) = (x as i32 - cx, y as i32 - cy);
                (dx * dx + dy * dy, y, x)
            })
    }

    /// Stale-cache guard (rev2 item 3), which single-render scene hashes cannot give: frames
    /// drawn one after another through `Program::draw` on the same widget state equal a fresh
    /// render of each display, and differ from the previous frame where the band moved. One
    /// Bell +6 dB Q1, selected: 1 kHz, then 3 kHz (bands and overlay layers), then the 30 dB
    /// range (background layer too).
    #[test]
    fn redraw_after_a_change_draws_the_new_state() {
        let mut snapshot = EqSnapshot::default();
        snapshot.bands[0].used = true;
        snapshot.bands[0].params.enabled = true;
        snapshot.bands[0].params.gain_db = 6.0;
        let id = sauceeq_dsp::band::BandId::new(0).expect("id");
        let mut selection = Selection::default();
        selection.set_only(id);
        let at = |freq_hz: f64, range| {
            let mut s = snapshot.clone();
            s.bands[0].params.freq_hz = freq_hz;
            let bands = draw::Bands::new(&s, &selection);
            let hover = None;
            Display {
                range,
                bands,
                hover,
                ..Display::default()
            }
        };
        let displays = [
            at(1000.0, DisplayRange::Db12),
            at(3000.0, DisplayRange::Db12),
            at(3000.0, DisplayRange::Db30),
        ];
        let mut r = renderer();
        let mut cache = Cache::default();
        let mut frames = Vec::new();
        for d in displays {
            let (shot, next) = frame(&mut r, cache, d);
            cache = next;
            let (fresh, _) = frame(&mut r, Cache::default(), d);
            assert!(shot == fresh, "{:?}: frame equals a fresh render", d.range);
            frames.push(shot);
        }
        // Where the band moved: the node centres (overlay layer) at 1 kHz (664, 165) and 3 kHz
        // (819, 165), and the fill 46 px above 0 dB in those columns (bands layer: inside the
        // +6 dB bell's fill at its own frequency, outside the other's, ≈ +1.4 dB there).
        let layout = Layout::new(
            crate::scenes::REFERENCE_SIZE,
            &Regions::PRODUCT,
            DisplayRange::Db12,
            FreqView::full(),
        );
        let node = |d: &Display| {
            let p = geometry::node_pos(&d.bands.slots[0].params, &layout);
            (p.x.round() as usize, p.y.round() as usize)
        };
        let (n1, n2) = (node(&displays[0]), node(&displays[1]));
        let want = (plot_px(&layout, (664, 165)), plot_px(&layout, (819, 165)));
        assert_eq!((n1, n2), want);
        let fill = layout.y_of_db(0.0).round() as usize - 46;
        for p in [n1, n2, (n1.0, fill), (n2.0, fill)] {
            assert_ne!(px(&frames[0], p), px(&frames[1], p), "{p:?} changed");
        }
        let changed = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(a, b)| a != b).count();
        assert!(
            changed(&frames[0], &frames[1]) > 20_000,
            "the curve and fill moved"
        );
        assert!(
            changed(&frames[1], &frames[2]) > 20_000,
            "the range changed"
        );
    }

    /// The stale-cache guard for the dimming: SET5 at 12 dB, nothing
    /// selected, drawn one frame after another on the same widget state — bypass off, on, on with
    /// B2 moved to +6 dB, off. Each frame equals a fresh render of its display; the dimming
    /// comes on the frame the flag does (B2's dot and the composite at column 900 darker; plot
    /// points, found on the layout), stays over the moved band, and the frame after it goes
    /// off is the first one again, bit for bit. B2's dot is read at its
    /// body pixel nearest its centre in the first frame ([`body_pixel`]; today the
    /// centre (366, 221)). The grid stays as it is while bypassed (`bypass_ds_tests`, (iii)).
    #[test]
    fn the_dimming_comes_and_goes_on_the_next_frame() {
        let snapshot = set5_snapshot(DisplayRange::Db12);
        let off = Display {
            range: DisplayRange::Db12,
            bands: draw::Bands::new(&snapshot, &Selection::default()),
            ..Display::default()
        };
        let on = Display {
            bypassed: true,
            ..off
        };
        let mut moved = on;
        moved.bands.slots[1].params.gain_db = 6.0;
        let mut r = renderer();
        let mut cache = Cache::default();
        let mut frames = Vec::new();
        for d in [off, on, moved, off] {
            let (shot, next) = frame(&mut r, cache, d);
            cache = next;
            let (fresh, _) = frame(&mut r, Cache::default(), d);
            assert!(
                shot == fresh,
                "bypassed {}: equals a fresh render",
                d.bypassed
            );
            frames.push(shot);
        }
        let layout = geometry::product_layout(DisplayRange::Db12);
        let column = plot_px(&layout, (900, 0)).0;
        let composite = geometry::composite_db_at(&snapshot, &layout, column as f64);
        let row = (layout.y_of_db(composite) + 0.5).floor() as usize;
        let luma = |img: &[u8], p| {
            let [r, g, b] = px(img, p).map(f64::from);
            0.299 * r + 0.587 * g + 0.114 * b
        };
        let b2_centre = draw::nodes::centre(&snapshot.bands[1].params, &layout);
        let b2_colour = crate::theme::palette().band_colour(1);
        let b2 = body_pixel(&frames[0], b2_centre, b2_colour)
            .expect("B2's dot in the frame without the dimming");
        for p in [b2, (column, row)] {
            let (a, b) = (luma(&frames[1], p), luma(&frames[0], p));
            assert!(a < b - 2.0, "{p:?}: luma {a:.1} bypassed, {b:.1} not");
        }
        assert!(
            frames[2] != frames[1],
            "the moved band is drawn under the dimming"
        );
        assert!(
            frames[3] == frames[0],
            "off again: the first frame, bit for bit"
        );
    }

    /// The display dims at once with the flag and undims at once —
    /// SET5 at 12 dB on one widget state, Bypass off, on, on, off. The frame the flag comes on is
    /// already the bypassed look: it equals a fresh render of that display and the next frame
    /// (nothing fades in), and differs from the first; the frame it goes off is the first one, bit
    /// for bit. The amounts are `bypass_group_opacity`'s.
    #[test]
    fn bypass_dims_and_undims_at_once() {
        let snapshot = set5_snapshot(DisplayRange::Db12);
        let off = Display {
            range: DisplayRange::Db12,
            bands: draw::Bands::new(&snapshot, &Selection::default()),
            ..Display::default()
        };
        let on = Display {
            bypassed: true,
            ..off
        };
        let mut r = renderer();
        let mut cache = Cache::default();
        let mut frames = Vec::new();
        for d in [off, on, on, off] {
            let (shot, next) = frame(&mut r, cache, d);
            cache = next;
            frames.push(shot);
        }
        let (fresh, _) = frame(&mut r, Cache::default(), on);
        assert!(frames[1] == fresh, "the flag's frame is the bypassed look");
        assert!(frames[2] == frames[1], "and stays it: nothing fades in");
        assert!(frames[1] != frames[0], "the flag's frame is dimmed");
        assert!(frames[3] == frames[0], "off: the first frame at once");
    }

    /// The same with a creation preview on screen:
    /// [`bypass_dims_and_undims_at_once`]'s Bypass off, on, on, off on one widget state,
    /// on the displays of `hover-preview` and `hover-preview-dashed` — the hover unchanged, as
    /// when host automation or the Bypass key flips the flag while the pointer rests on the plot.
    /// The preview's fill and curve are two of the six caches [`Layers::sync_dimmed`] clears on a
    /// flip: each kept frame equals a fresh frame of its display, and the preview is drawn.
    #[test]
    fn bypass_dims_at_once_with_a_preview() {
        for dashed in [false, true] {
            let scene = crate::scenes::hover_preview(dashed);
            let off = display_of(scene.app().state());
            let shows = off.hover.and_then(|h| h.preview).is_some();
            assert!(
                shows,
                "dashed {dashed}: the scene's display shows a preview"
            );
            let on = Display {
                bypassed: true,
                ..off
            };
            let mut r = renderer();
            let mut cache = Cache::default();
            let mut frames = Vec::new();
            for (i, d) in [off, on, on, off].into_iter().enumerate() {
                let (shot, next) = frame(&mut r, cache, d);
                cache = next;
                let (fresh, _) = frame(&mut r, Cache::default(), d);
                assert!(
                    shot == fresh,
                    "dashed {dashed}, frame {i}: equals a fresh frame"
                );
                frames.push(shot);
            }
            let bare = Display { hover: None, ..on };
            let (bare, _) = frame(&mut r, Cache::default(), bare);
            assert!(frames[1] != bare, "dashed {dashed}: the preview is drawn");
            assert!(
                frames[1] != frames[0],
                "dashed {dashed}: the flag's frame dims"
            );
            assert!(
                frames[3] == frames[0],
                "dashed {dashed}: off, the first frame"
            );
        }
    }

    /// BELL1 (Bell 1 kHz +6 dB Q1) on an [`EqState`] and the machine that moves the pointer over
    /// `layout`.
    pub(crate) struct Bell1 {
        pub(crate) eq: crate::model::EqState,
        m: interaction::Interaction,
        backend: crate::backend::MockBackend,
        pub(crate) layout: Layout,
    }

    impl Bell1 {
        pub(crate) fn on_layout(layout: Layout) -> Self {
            let mut eq = crate::model::EqState::default();
            let mut bell =
                sauceeq_dsp::band::BandParams::default_for(sauceeq_dsp::band::Shape::Bell);
            bell.gain_db = 6.0;
            eq.create_band(bell);
            let (m, backend) = (Default::default(), Default::default());
            Bell1 {
                eq,
                m,
                backend,
                layout,
            }
        }

        /// A `Move` to (`x`, `y`) through the machine; the display it leaves.
        pub(crate) fn pointer_to(&mut self, x: f64, y: f64) -> Display {
            let pos = geometry::Point::new(x, y);
            let mods = interaction::Modifiers::default();
            let event = interaction::InputEvent::Move { pos, mods, t_ms: 0 };
            let actions = interaction::handle(&mut self.m, &self.eq, &self.layout, event);
            interaction::apply(&actions, &mut self.eq, &self.backend);
            display_of(&self.eq)
        }
    }

    /// The creation preview `display` shows.
    fn preview_of(display: &Display) -> Option<crate::model::state::Preview> {
        display.hover.and_then(|h| h.preview)
    }

    /// Through the frames the window draws:
    /// BELL1 on the product layout, Bypass off, the pointer on its shaped curve at
    /// 550 Hz (the ghost there). Bypass flips as from the host (the snapshot's flag, no pointer
    /// event); then a move at the same x onto the 0 dB row, which keeps the same preview
    /// (`Curve { x }`). That frame, drawn on the kept caches, equals a fresh frame of its display
    /// (the ghost's cache cleared on the flip, C1), and its ghost is on the 0 dB row, none on the
    /// shaped row (C2): the pixels within one ghost size of each, against the same display with
    /// no preview.
    #[test]
    fn the_drawn_ghost_follows_a_host_bypass_flip() {
        let mut rig = Bell1::on_layout(geometry::product_layout(DisplayRange::Db12));
        let x = rig.layout.x_of_freq(550.0).round();
        let shaped = interaction::hit::composite_y(&rig.eq, &rig.layout, x).round();
        let flat = rig.layout.y_of_db(0.0);
        let off = rig.pointer_to(x, shaped);
        let ghost = Some(crate::model::state::Preview::Curve { x });
        assert_eq!(preview_of(&off), ghost, "off: the ghost at ({x}, {shaped})");
        rig.eq.snapshot.output.bypass = true;
        let on = rig.pointer_to(x, flat);
        assert!(on.bypassed, "on: the display carries the flag");
        assert_eq!(
            preview_of(&on),
            ghost,
            "on: the same preview at ({x}, {flat})"
        );
        assert!(
            flat - shaped > 4.0 * f64::from(crate::theme::GHOST_SIZE),
            "rows apart"
        );
        let mut r = renderer();
        let (_, cache) = frame(&mut r, Cache::default(), off);
        let (kept, _) = frame(&mut r, cache, on);
        let (fresh, _) = frame(&mut r, Cache::default(), on);
        assert!(
            kept == fresh,
            "the frame after the flip equals a fresh frame"
        );
        let hover = on.hover.map(|h| crate::model::Hover { preview: None, ..h });
        let (bare, _) = frame(&mut r, Cache::default(), Display { hover, ..on });
        let reach = crate::theme::GHOST_SIZE as i64;
        let drawn = |row: f64| {
            let (cx, cy) = (x as i64, row as i64);
            (-reach..=reach)
                .flat_map(|dy| (-reach..=reach).map(move |dx| (cx + dx, cy + dy)))
                .map(|(px_x, px_y)| (px_x as usize, px_y as usize))
                .filter(|&p| px(&fresh, p) != px(&bare, p))
                .count()
        };
        assert!(drawn(flat) > 0, "the ghost on the 0 dB row ({x}, {flat})");
        assert_eq!(
            drawn(shaped),
            0,
            "no ghost on the shaped row ({x}, {shaped})"
        );
    }

    /// One fresh frame of `snapshot`'s bands at its range, bit `i` of `selected` selecting
    /// band index `i`.
    fn shot(r: &mut Renderer, snapshot: &EqSnapshot, selected: u32) -> Vec<u8> {
        let bands = draw::Bands {
            slots: snapshot.bands,
            selected,
            ..draw::Bands::default()
        };
        let display = Display {
            range: snapshot.display_range,
            bands,
            ..Display::default()
        };
        frame(r, Cache::default(), display).0
    }

    /// A used slot of `shape` at `freq_hz`, `gain_db`, otherwise its defaults.
    fn slot(shape: sauceeq_dsp::band::Shape, freq_hz: f64, gain_db: f64) -> BandSlot {
        let params = sauceeq_dsp::band::BandParams {
            freq_hz,
            gain_db,
            ..sauceeq_dsp::band::BandParams::default_for(shape)
        };
        BandSlot {
            used: true,
            params,
            solo: false,
        }
    }

    /// Band
    /// curves are stacked in band order and selection does not raise a curve. B1 and B2 are the
    /// same Bell 1 kHz +6 dB Q1 (B3, Bell 1 kHz −12 dB Q1, keeps the overall curve off their row)
    /// and B1 is selected: where the two curves coincide (x 600), B2's line lies over B1's —
    /// against the frame without B2, each channel on which B2's line and that frame differ by
    /// 40 levels or more moves toward B2's line by B2's rest α (the palette's
    /// `band_curve_alpha`, ± 0.03) of the gap. Selected on top, B1 (α 1, 2 px) would cover it:
    /// the change would be ≈ 0. The
    /// expected change comes from the palette, not from the old hues' signs.
    #[test]
    fn band_curves_stack_in_band_order() {
        let bell = |gain_db| slot(sauceeq_dsp::band::Shape::Bell, 1000.0, gain_db);
        let mut both = EqSnapshot {
            display_range: DisplayRange::Db12,
            ..EqSnapshot::default()
        };
        both.bands[..3].copy_from_slice(&[bell(6.0), bell(6.0), bell(-12.0)]);
        let mut without = both.clone();
        without.bands[1].used = false;
        let mut r = renderer();
        let (a, b) = (shot(&mut r, &both, 1), shot(&mut r, &without, 1));
        // B1's core row in column 600: the greenest pixel within ±4 rows of its curve.
        let layout = geometry::product_layout(DisplayRange::Db12);
        let x = plot_px(&layout, (600, 0)).0;
        let p = geometry::band_db(&both.bands[0].params, layout.freq_of_x(x as f64));
        let y = layout.y_of_db(p).round() as usize;
        let row = (y - 4..=y + 4)
            .max_by_key(|&r| px(&b, (x, r))[1])
            .expect("rows");
        let (pa, pb) = (px(&a, (x, row)), px(&b, (x, row)));
        let d = |i: usize| i32::from(pa[i]) - i32::from(pb[i]);
        let palette = crate::theme::palette();
        let line = palette.band_colour(1).into_rgba8();
        let alpha = f64::from(palette.band_curve_alpha);
        let gaps: Vec<(usize, i32)> = (0..3)
            .map(|i| (i, i32::from(line[i]) - i32::from(pb[i])))
            .filter(|&(_, gap)| gap.abs() >= 40)
            .collect();
        assert!(gaps.len() >= 2, "B2's line {line:?} against {pb:?}");
        for (i, gap) in gaps {
            let share = f64::from(d(i)) / f64::from(gap);
            assert!(
                (share - alpha).abs() <= 0.03,
                "row {row} channel {i}: {pb:?} → {pa:?}, share {share:.3}, α {alpha}"
            );
        }
    }

    /// INFERRED (what shows in the track columns outside
    /// rows 50–683 is uncaptured): the meter tracks hide the curves only over their rows. B1 Low
    /// Shelf 40 Hz +13.5 dB runs, with the overall curve, above the tracks' top across the track
    /// columns (x 9 and 18, the level side's tracks since A2P-02; the High Shelf at 12 kHz did
    /// this over the old right-hand tracks): drawn there at the fade's factor. B2 Bell 1 kHz
    /// +6 dB sits at 0 dB there, over the tracks' rows: hidden, as in the empty display. The columns are 3 px into
    /// each track and "above" 2 rows over the tracks' top (`meter_tracks`), the 0 dB row
    /// `y_of_db(0)` (276 at the reference window).
    #[test]
    fn curves_show_above_the_meter_tracks() {
        use sauceeq_dsp::band::Shape;
        let empty = EqSnapshot {
            display_range: DisplayRange::Db12,
            ..EqSnapshot::default()
        };
        let mut shelf = empty.clone();
        shelf.bands[..2].copy_from_slice(&[
            slot(Shape::LowShelf, 40.0, 13.5),
            slot(Shape::Bell, 1000.0, 6.0),
        ]);
        let mut r = renderer();
        let (bare, img) = (shot(&mut r, &empty, 0), shot(&mut r, &shelf, 0));
        let layout = geometry::product_layout(DisplayRange::Db12);
        let zero = layout.y_of_db(0.0).round() as usize;
        for track in layout.meter_tracks() {
            let x = track.x as usize + 3;
            let above = track.y as usize - 2;
            let db = geometry::composite_db_at(&shelf, &layout, x as f64);
            let y = layout.y_of_db(db).round() as usize;
            assert!(
                y < above,
                "x {x}: the curves run above the tracks (row {y})"
            );
            assert_ne!(px(&img, (x, y)), px(&bare, (x, y)), "({x}, {y}) drawn");
            assert_eq!(
                px(&img, (x, zero)),
                px(&bare, (x, zero)),
                "({x}, {zero}) hidden"
            );
        }
    }

    /// Through both canvases, on the
    /// `create-single-click-unselected` bands (B1 Bell 1 kHz 0 dB, B2 the Low Cut a single click
    /// at (487, 628) creates), nothing selected. The hover that click leaves under the still
    /// pointer (B2's curve, no preview) draws the frame with no hover at all: the warm fill, no B2
    /// fill, no ghost (`slope-menu-open-lowshelf`: warm (+18, +14, +2) at (400, 450), nothing of
    /// B2 at (800, 450)). With B2's dot hovered instead, B2's fill shows at (800, 450) and the
    /// warm fill is gone at (400, 450) (`bell-1k-hover`).
    #[test]
    fn a_curve_hover_draws_the_warm_fill_and_no_ghost() {
        use crate::model::state::BandPart;
        let snapshot = crate::scenes::create_single_click_unselected()
            .state
            .snapshot;
        let b2 = sauceeq_dsp::band::BandId::new(1).expect("id");
        let display = |hover| Display {
            range: snapshot.display_range,
            bands: draw::Bands::new(&snapshot, &Selection::default()),
            hover,
            ..Display::default()
        };
        let mut r = renderer();
        let mut shot = |hover| frame(&mut r, Cache::default(), display(hover)).0;
        let (none, curve) = (shot(None), shot(Some(Hover::on(b2, BandPart::Curve))));
        let dot = shot(Some(Hover::band(b2)));
        assert!(curve == none, "a curve hover draws the frame with no hover");
        // Plot points.
        let layout = geometry::product_layout(snapshot.display_range);
        let (b2_area, warm_area) = (plot_px(&layout, (800, 450)), plot_px(&layout, (400, 450)));
        for p in [b2_area, warm_area] {
            assert_ne!(px(&dot, p), px(&none, p), "{p:?}: a dot hover differs");
        }
        // At the fill's pixel the dot hover takes the warm fill away
        // — nearer the same display with B1 selected and no hover (no fill of its own there at
        // 0 dB) than the frame with no hover is. Its red is today's look
        // (`the_warm_fill_is_red_at_400_450`).
        let mut b1 = Selection::default();
        b1.set_only(sauceeq_dsp::band::BandId::new(0).expect("id"));
        let reference = frame(
            &mut r,
            Cache::default(),
            Display {
                range: snapshot.display_range,
                bands: draw::Bands::new(&snapshot, &b1),
                ..Display::default()
            },
        )
        .0;
        let luma = |img: &[u8]| {
            let [red, green, blue] = px(img, warm_area).map(f64::from);
            0.299 * red + 0.587 * green + 0.114 * blue
        };
        let (l_dot, l_none, l_ref) = (luma(&dot), luma(&none), luma(&reference));
        println!(
            "F-b2-9 at {warm_area:?}: dot {:?}, none {:?}, B1 selected {:?}",
            px(&dot, warm_area),
            px(&none, warm_area),
            px(&reference, warm_area)
        );
        assert!(
            (l_dot - l_ref).abs() < (l_none - l_ref).abs(),
            "the dot hover keeps the warm fill: {l_dot:.1} / {l_none:.1} / {l_ref:.1}"
        );
    }

    /// L-b2-9 (design): the look part of
    /// [`a_curve_hover_draws_the_warm_fill_and_no_ghost`] (same setup): the warm
    /// fill's red channel at (400, 450) on the plot is lower with B2's dot hovered.
    #[test]
    fn the_warm_fill_is_red_at_400_450() {
        use crate::model::state::BandPart;
        let snapshot = crate::scenes::create_single_click_unselected()
            .state
            .snapshot;
        let b2 = sauceeq_dsp::band::BandId::new(1).expect("id");
        let display = |hover| Display {
            range: snapshot.display_range,
            bands: draw::Bands::new(&snapshot, &Selection::default()),
            hover,
            ..Display::default()
        };
        let mut r = renderer();
        let mut shot = |hover| frame(&mut r, Cache::default(), display(hover)).0;
        let (none, curve) = (shot(None), shot(Some(Hover::on(b2, BandPart::Curve))));
        let dot = shot(Some(Hover::band(b2)));
        assert!(curve == none, "a curve hover draws the frame with no hover");
        // Plot points.
        let layout = geometry::product_layout(snapshot.display_range);
        let warm_area = plot_px(&layout, (400, 450));
        let warm = |img: &[u8]| px(img, warm_area)[0];
        assert!(warm(&none) > warm(&dot), "the warm fill at {warm_area:?}");
    }

    /// Through both canvases: B1 Bell 1 kHz +6 dB and B2 Bell 100 Hz +6 dB,
    /// the pointer at x 760 1 px and 3 px above the overall curve (outside B1's area, within 4 px
    /// of its own curve), the hover `interaction::hover::at` gives there. With B1 selected, and
    /// with B2 selected, the frame equals main's (the same ghost, no band hovered) but for the
    /// ghost's mark: B1's box shows under the near-curve hover, so the mark stands below the ghost
    /// there and above it in main's frame. The frames differ only in the mark's two block places:
    /// the frame's below block holds the mark main's above block holds, and each frame's other
    /// place is the frame with no preview there. B1's area (x 620–700, y 200–260) equals the
    /// no-hover render; a hover fill there would differ.
    #[test]
    fn rev1_near_curve_outside_the_area_draws_no_hover_fill() {
        use crate::model::state::BandPart;
        use sauceeq_dsp::band::{BandId, BandParams, Shape};
        let layout = geometry::product_layout(DisplayRange::Db12);
        let mut r = renderer();
        for selected in [0, 1] {
            let mut eq = EqState::default();
            for (freq_hz, gain_db) in [(1000.0, 6.0), (100.0, 6.0)] {
                let params = BandParams {
                    freq_hz,
                    gain_db,
                    ..BandParams::default_for(Shape::Bell)
                };
                eq.create_band(params).expect("band");
            }
            eq.select_only(BandId::new(selected).expect("id"));
            let display = |hover| Display {
                range: eq.snapshot.display_range,
                bands: draw::Bands::new(&eq.snapshot, &eq.selection),
                hover,
                ..Display::default()
            };
            // Plot column 760 and B1's area, plot points.
            let x = layout.plot_left() + 760.0;
            let corner = plot_px(&layout, (620, 200));
            let curve = layout.y_of_db(geometry::composite_db_at(&eq.snapshot, &layout, x));
            for above in [1.0, 3.0] {
                let p = geometry::Point::new(x, curve - above);
                let near = interaction::hover::at(&eq, &layout, p).expect("hover");
                let at = format!("band {} selected, {above} px out", selected + 1);
                assert_eq!(near.band, BandId::new(0), "{at}");
                let main = Hover {
                    band: None,
                    part: BandPart::default(),
                    ..near
                };
                let as_curve = Hover {
                    part: BandPart::Curve,
                    ..near
                };
                let mut shot = |hover| frame(&mut r, Cache::default(), display(hover)).0;
                let bare = shot(Some(Hover {
                    preview: None,
                    ..main
                }));
                let (img, main, none) = (shot(Some(near)), shot(Some(main)), shot(None));
                let curve_fill = shot(Some(as_curve));
                // The same frame but for the ghost's mark: B1's box shows under the near-curve
                // hover, so the mark sits below the ghost there and above it in main's frame.
                let bands = draw::Bands::new(&eq.snapshot, &eq.selection);
                let Some(draw::preview::Look::Ghost { centre, .. }) =
                    interaction::hover::look(&bands, &layout, Some(near))
                else {
                    panic!("{at}: a ghost");
                };
                let g = draw::preview::ghost_centre(centre);
                let size = layout.window();
                let blocks = [false, true]
                    .map(|below| draw::preview::ghost_mark_block(g.x, g.y, size, below));
                let in_block = |(x, y): (usize, usize)| {
                    let q = iced::Point::new(x as f32 + 0.5, y as f32 + 0.5);
                    blocks.iter().any(|b| b.contains(q))
                };
                let (w, h) = (size.width as usize, size.height as usize);
                for q in (0..w).flat_map(|x| (0..h).map(move |y| (x, y))) {
                    if !in_block(q) {
                        assert_eq!(px(&img, q), px(&main, q), "{at}: {q:?} equals main's");
                    }
                }
                // The mark moved below the ghost: each frame's place without the mark is the
                // frame with no preview, and the frame's below block holds main's above block
                // (its 4 × 4 corners aside, where the rounded block shows what lies under it),
                // the mark's 20 × 12 box inked.
                let [above, below] = blocks;
                let at_px = |b: iced::Rectangle| (b.x as usize, b.y as usize);
                let ((ax, ay), (bx, by)) = (at_px(above), at_px(below));
                let rounded =
                    |dx: usize, dy: usize| !(4..24).contains(&dx) && !(4..14).contains(&dy);
                let mut inked = 0;
                for (dx, dy) in (0..28).flat_map(|dx| (0..18).map(move |dy| (dx, dy))) {
                    let (qa, qb) = ((ax + dx, ay + dy), (bx + dx, by + dy));
                    assert_eq!(px(&img, qa), px(&bare, qa), "{at}: nothing above, {qa:?}");
                    assert_eq!(px(&main, qb), px(&bare, qb), "{at}: nothing below, {qb:?}");
                    if !rounded(dx, dy) {
                        assert_eq!(px(&img, qb), px(&main, qa), "{at}: the mark below, {qb:?}");
                    }
                    let in_mark = (4..24).contains(&dx) && (3..15).contains(&dy);
                    inked += usize::from(in_mark && px(&img, qb) != px(&img, (bx + 1, by + 9)));
                }
                assert!(inked > 20, "{at}: the mark drawn below ({inked} px)");
                let (x0, y0) = corner;
                let area = (x0..=x0 + 80).flat_map(|x| (y0..=y0 + 60).map(move |y| (x, y)));
                for q in area.clone() {
                    assert_eq!(px(&img, q), px(&none, q), "{at}: {q:?}");
                }
                assert!(
                    area.clone().any(|q| px(&curve_fill, q) != px(&none, q)),
                    "{at}: a hover fill shows in the box"
                );
            }
        }
    }

    /// `slot` as band 1 at `range`, selected and hovered: its hover-layer fill under its
    /// selected fill (`fills::hover_alpha`).
    fn selected_and_hovered(slot: BandSlot, range: DisplayRange) -> Display {
        let mut slots = EqSnapshot::default().bands;
        slots[0] = slot;
        let id = sauceeq_dsp::band::BandId::new(0).expect("id");
        Display {
            range,
            bands: draw::Bands {
                slots,
                selected: 1,
                ..draw::Bands::default()
            },
            hover: Some(crate::model::Hover::band(id)),
            ..Display::default()
        }
    }

    /// The empty display at `range`, `size`.
    fn bare_at(r: &mut Renderer, range: DisplayRange, size: Size) -> Vec<u8> {
        let display = Display {
            range,
            ..Display::default()
        };
        frame_at(r, Cache::default(), display, size).0
    }

    /// Band 1's fill α in `img` against `bare` (the empty display) over the pixels between its
    /// drawn line and its fill's base (0 dB; a cut's: the plot bottom) in plot columns 40 … 1090
    /// (left of the yellow labels and the fade), at least 4 rows from its curve and the overall
    /// curve over three columns and from the 0 dB row (the empty display's overall curve), 12 px
    /// from its node, in no column where a curve jumps; on the fill colour's channel farthest
    /// from the backdrop, where that is ≥ 60 levels. Returns the strongest `(α, x, y)` and α on
    /// the plot's top row in each column where it is filled.
    fn fill_alpha(
        img: &[u8],
        bare: &[u8],
        d: &Display,
        layout: &Layout,
    ) -> ((f64, usize, usize), Vec<f64>) {
        use draw::curves::{Curves, canvas, row, y_at};
        use draw::fills::{SelectedFill, selected_fill};
        assert_eq!(layout.plot().width, 1187.0, "px() reads 1187-wide frames");
        let curves = Curves::new(layout, &d.bands, 1.0);
        let band = &curves.bands[0];
        let line = band.line(layout, &curves.xs);
        let points = curves
            .xs
            .iter()
            .copied()
            .zip(curves.composite.iter().copied());
        let composite = canvas(layout, points);
        let kind = selected_fill(&band.params, layout);
        let colour = match kind {
            Some(SelectedFill::AllPass) => crate::theme::ACCENT,
            _ => crate::theme::band_colour(0),
        };
        let rgb = [colour.r, colour.g, colour.b].map(|v| f64::from(v) * 255.0);
        let node = geometry::node_pos(&band.params, layout);
        // The plot's rows and columns from the layout.
        let (top, bottom) = (layout.plot_top(), layout.plot_bottom());
        let (first, last) = (plot_px(layout, (40, 0)).0, plot_px(layout, (1090, 0)).0);
        let y0 = row(layout, 0.0);
        let base = match kind {
            Some(SelectedFill::Cut) => bottom,
            _ => y0,
        };
        let (mut best, mut top_row) = ((0.0, 0, 0), Vec::new());
        for x in (first..=last).filter(|&x| (x as f64 + 0.5 - node.x).abs() >= 12.0) {
            let cx = x as f64 + 0.5;
            let span = |l: &[(f64, f64)]| {
                let ys = [cx - 1.0, cx, cx + 1.0].map(|c| y_at(l, c));
                (
                    ys.iter().copied().fold(f64::MAX, f64::min),
                    ys.iter().copied().fold(f64::MIN, f64::max),
                )
            };
            // The empty display's overall curve lies on the 0 dB row.
            let zero = (y0, y0);
            let (spans, yl) = ([span(&line), span(&composite), zero], y_at(&line, cx));
            if spans.iter().any(|(lo, hi)| hi - lo > 20.0) {
                continue;
            }
            let near = |y: f64| spans.iter().any(|(lo, hi)| y > lo - 4.0 && y < hi + 4.0);
            let (lo, hi) = (yl.min(base).max(top), yl.max(base).min(bottom));
            for y in (lo as usize..hi as usize).filter(|&y| !near(y as f64 + 0.5)) {
                let (b, i) = (px(bare, (x, y)), px(img, (x, y)));
                let gap = |c: usize| rgb[c] - f64::from(b[c]);
                let c = (0..3).max_by(|&p, &q| gap(p).abs().total_cmp(&gap(q).abs()));
                let c = c.expect("three channels");
                if gap(c).abs() >= 60.0 {
                    let a = (f64::from(i[c]) - f64::from(b[c])) / gap(c);
                    if y as f64 == top {
                        top_row.push(a);
                    }
                    if a > best.0 {
                        best = (a, x, y);
                    }
                }
            }
        }
        (best, top_row)
    }

    /// Rev 1 item 2: every shape with a fill, at its gain extremes (±30 dB) where it has a gain,
    /// on the 3 dB and 30 dB ranges, selected and hovered, renders; its strongest fill α (the
    /// hover layer under the selected fill) stays ≤ 2.5 × the 0.35 profile cap = 0.875, under 1,
    /// within 8-bit rounding (0.03), and > 0.02 (the fill is drawn).
    #[test]
    fn rev1_every_fill_at_its_extremes_renders_selected_and_hovered() {
        use sauceeq_dsp::band::Shape;
        let mut r = renderer();
        let size = crate::scenes::REFERENCE_SIZE;
        let gained = [
            Shape::Bell,
            Shape::LowShelf,
            Shape::HighShelf,
            Shape::TiltShelf,
            Shape::FlatTilt,
        ];
        let plain = [
            Shape::LowCut,
            Shape::HighCut,
            Shape::BandPass,
            Shape::Notch,
            Shape::AllPass,
        ];
        let cases: Vec<(Shape, f64)> = gained
            .iter()
            .flat_map(|&s| [(s, 30.0), (s, -30.0)])
            .chain(plain.iter().map(|&s| (s, 0.0)))
            .collect();
        for range in [DisplayRange::Db3, DisplayRange::Db30] {
            let bare = bare_at(&mut r, range, size);
            let layout = geometry::product_layout(range);
            for &(shape, gain_db) in &cases {
                let d = selected_and_hovered(slot(shape, 1000.0, gain_db), range);
                let img = frame(&mut r, Cache::default(), d).0;
                let ((a, x, y), _) = fill_alpha(&img, &bare, &d, &layout);
                let case = format!("{shape:?} {gain_db} dB at {range:?}: α {a:.3} at ({x}, {y})");
                assert!(a > 0.02 && a <= 0.875 + 0.03, "{case}");
            }
        }
    }

    /// The two-canvas split:
    /// the range-button text and the "-INF" readout lie above the curves and fills, with the
    /// yellow labels. B1 / B2 High Shelf 1 kHz ±12 dB and B3 / B4 Low Shelf 1 kHz ±12.8 dB (B1,
    /// B3 selected; the overall curve stays at 0 dB on both sides): B1's curve runs through the
    /// "12 dB" text on the gain side with B1's fill over its box, B3's through "-INF" on the
    /// level side (A2P-02: the readout moved left, so B3 / B4 mirror to Low Shelves to reach it)
    /// at the fade's factor. With the texts not drawn (the bands layer alone over the backdrop), the
    /// curves and fills change each text's box by up to E levels; an ink pixel changes by at most
    /// its uncovered share of E (+3 for rounding), as only what its edge lets through shows.
    /// Drawn under them (the backdrop), "-INF" ink at (1171, 39) changed 27 levels
    /// where 15 pass, and "12 dB" ink at (1102, 49) 19 where 3 pass. Earlier,
    /// E was the largest change among the box's uninked pixels: the selected curve
    /// (α 1.0, 2 px) runs through the "12 dB" rows under ink only (224 there, 82 elsewhere).
    /// Now the readout's ink lies on its opaque plot-coloured block,
    /// so the curves change no pixel of the "-INF" box.
    #[test]
    fn rev1_range_text_and_readout_over_curves_and_fills() {
        use sauceeq_dsp::band::Shape;
        let mut snapshot = EqSnapshot {
            display_range: DisplayRange::Db12,
            ..EqSnapshot::default()
        };
        let shelf = |gain_db| slot(Shape::HighShelf, 1000.0, gain_db);
        let low = |gain_db| slot(Shape::LowShelf, 1000.0, gain_db);
        snapshot.bands[..4].copy_from_slice(&[shelf(12.0), shelf(-12.0), low(12.8), low(-12.8)]);
        let mut r = renderer();
        let img = shot(&mut r, &snapshot, 0b101);
        let bare = bare_at(&mut r, DisplayRange::Db12, crate::scenes::REFERENCE_SIZE);
        // The same bands with no text over them: the bands layer over the backdrop.
        let graph = Graph {
            display: Display {
                range: DisplayRange::Db12,
                ..Display::default()
            },
            spectra: None,
            regions: &Regions::PRODUCT,
        };
        let full = Length::Fill;
        let backdrop = || Canvas::new(Backdrop(graph)).width(full).height(full);
        let bands = draw::Bands {
            slots: snapshot.bands,
            selected: 0b101,
            ..draw::Bands::default()
        };
        let over = Canvas::new(BandsOnly(bands)).width(full).height(full);
        let stack = Stack::with_children([backdrop().into(), over.into()]);
        let untexted = shot_of(&mut r, stack.width(full).height(full).into());
        let ground = shot_of(&mut r, backdrop().into());
        let layout = geometry::product_layout(DisplayRange::Db12);
        // (text, its box, the ink's channel: each text style's own colour).
        use draw::scales::{RANGE_TEXT, READOUT};
        let texts = [
            ("12 dB", layout.range_button(), 0, RANGE_TEXT.colour.r),
            ("-INF", layout.meter_readout(), 1, READOUT.colour.g),
        ];
        for (name, b, c, ink) in texts {
            let pixels: Vec<(usize, usize)> = (b.y as usize..(b.y + b.height) as usize)
                .flat_map(|y| (b.x as usize..(b.x + b.width) as usize).map(move |x| (x, y)))
                .collect();
            let change = |one: &[u8], other: &[u8], p: (usize, usize)| {
                let (a, b) = (px(one, p), px(other, p));
                let d = (0..3).map(|i| (i32::from(a[i]) - i32::from(b[i])).abs());
                d.max().unwrap_or(0)
            };
            let delta = |p: (usize, usize)| change(&img, &bare, p);
            // A pixel's uncovered share: 0 at full ink, 1 on the level the ink sits on — the
            // box's most frequent level, its uninked face. (The darkest level, taken before, is
            // the plot behind the range button's round corners: 11 against the face's 31, which read
            // every ink pixel's share too small.)
            let full = f64::from(ink) * 255.0;
            let mut counts = [0usize; 256];
            for &p in &pixels {
                counts[usize::from(px(&bare, p)[c])] += 1;
            }
            let dark = (0..=255u8)
                .max_by_key(|&v| counts[usize::from(v)])
                .map_or(0.0, f64::from);
            let share = |p| ((full - f64::from(px(&bare, p)[c])) / (full - dark)).clamp(0.0, 1.0);
            let e = pixels
                .iter()
                .map(|&p| change(&untexted, &ground, p))
                .max()
                .unwrap_or(0);
            assert!(e >= 20, "\"{name}\": the curves change its box by {e} only");
            let ink: Vec<_> = pixels.iter().filter(|&&p| share(p) <= 0.25).collect();
            assert!(ink.len() >= 10, "\"{name}\": {} ink pixels", ink.len());
            // The readout's ink lies on its opaque block, so the
            // curves change no pixel of its box at all.
            if name == "-INF" {
                for &p in &pixels {
                    assert_eq!(
                        delta(p),
                        0,
                        "\"-INF\" box at {p:?}: the block covers the curves"
                    );
                }
            }
            for &&p in &ink {
                let limit = (share(p) * f64::from(e)).ceil() as i32 + 3;
                let d = delta(p);
                assert!(d <= limit, "\"{name}\" ink at {p:?}: {d} > {limit} (E {e})");
            }
            // The test's teeth (D44 "Could not verify"): a fully inked
            // pixel (share ≤ 0.05) of "12 dB" lies on a row B1's curve crosses — the rows its
            // selected stroke (`BAND_SELECTED_PX` about the curve at the column's centre) covers
            // any part of — so a curve drawn over the text would move it by about E.
            if name == "12 dB" {
                let half = f64::from(draw::curves::BAND_SELECTED_PX) / 2.0;
                let crosses = |(x, y): (usize, usize)| {
                    let f = layout.freq_of_x(x as f64 + 0.5);
                    let yc = layout.y_of_db(geometry::band_db(&snapshot.bands[0].params, f));
                    yc + half > y as f64 && yc - half < (y + 1) as f64
                };
                let full_ink: Vec<_> = pixels.iter().filter(|&&p| share(p) <= 0.05).collect();
                let mut rows: Vec<(usize, usize, bool)> = Vec::new();
                for &&(x, y) in &full_ink {
                    match rows.iter_mut().find(|r| r.0 == y) {
                        Some(r) => r.1 += 1,
                        None => rows.push((y, 1, false)),
                    }
                    if crosses((x, y)) {
                        rows.iter_mut().for_each(|r| r.2 |= r.0 == y);
                    }
                }
                rows.sort_unstable();
                println!(
                    "\"12 dB\" share ≤ 0.05 pixels per row (row, count, B1 crosses): {rows:?}"
                );
                let on_curve = full_ink.iter().filter(|&&&p| crosses(p)).count();
                assert!(on_curve >= 1, "no fully inked pixel on B1's rows: {rows:?}");
            }
        }
    }

    /// A canvas that draws the band layer of its bands (fills and curves, nothing hovered) over
    /// the reference layout at the 12 dB range: the graph without its texts.
    struct BandsOnly(draw::Bands);

    impl canvas::Program<Message> for BandsOnly {
        type State = ();

        fn draw(
            &self,
            _state: &(),
            renderer: &Renderer,
            _theme: &Theme,
            bounds: Rectangle,
            _cursor: mouse::Cursor,
        ) -> Vec<Geometry> {
            let layout = Layout::new(
                bounds.size(),
                &Regions::PRODUCT,
                DisplayRange::Db12,
                FreqView::full(),
            );
            let mut frame = canvas::Frame::new(renderer, bounds.size());
            draw::bands(&mut frame, &layout, &self.0, None);
            vec![frame.into_geometry()]
        }
    }

    /// One frame of `root` at the reference window (as [`frame_at`], for any element).
    fn shot_of(r: &mut Renderer, root: Element<'_, Message>) -> Vec<u8> {
        let size = crate::scenes::REFERENCE_SIZE;
        let mut ui = UserInterface::build(root, size, Cache::default(), r);
        let redraw = [iced::Event::Window(window::Event::RedrawRequested(
            std::time::Instant::now(),
        ))];
        let none = mouse::Cursor::Unavailable;
        let _ = ui.update(&redraw, none, r, &mut clipboard::Null, &mut Vec::new());
        let style = Style {
            text_color: Color::WHITE,
        };
        ui.draw(r, &Theme::Dark, &style, none);
        r.screenshot(Size::new(1187, 712), 1.0, Color::BLACK)
    }

    /// The pointer column over 1 kHz on `layout` (x 664 at the reference window).
    fn pointer_over_1k(layout: &Layout) -> f64 {
        layout.x_of_freq(1000.0).floor()
    }

    /// The readout's backing at pointer x 664 is drawn — the plot's
    /// stack with the readout differs from the same stack without it inside the readout's box at
    /// the pointer's x. The stack is the product's ([`element`]: the frequency labels in the band
    /// canvas, the readout in [`plot_layers::Readouts`], revision 1).
    #[test]
    fn the_readout_backing_hides_the_label_it_crosses() {
        let mut r = renderer();
        let layout = geometry::product_layout(DisplayRange::Db12);
        let at = pointer_over_1k(&layout);
        let display = Display::default();
        let graph = Graph {
            display,
            spectra: None,
            regions: &Regions::PRODUCT,
        };
        let hovered = Graph {
            display: Display {
                hover: Some(Hover {
                    readout_x: Some(at),
                    ..Hover::default()
                }),
                ..display
            },
            ..graph
        };
        let covered = shot_of(&mut r, element(hovered));
        let bare = shot_of(&mut r, element(graph));
        let (_, _, b) = draw::readout::place(&layout, at).expect("shown at x 664");
        let pixels: Vec<(usize, usize)> = (b.y as usize..(b.y + b.height) as usize)
            .flat_map(|y| (b.x as usize..(b.x + b.width) as usize).map(move |x| (x, y)))
            .collect();
        let drawn = pixels.iter().filter(|&&p| px(&covered, p) != px(&bare, p));
        let n = drawn.count();
        println!("F-b2-10: {n} of {} px of {b:?} differ", pixels.len());
        assert!(n > 0, "the backing is not drawn in its box {b:?}");
    }
}
