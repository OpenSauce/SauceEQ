//! The display as a `canvas::Program` (`graph/widget`)
//! — spike generation.
//!
//! What is meant to survive the spike:
//! - [`Layers`]: the five layers of the spec in draw order (background, analyzer,
//!   unselected bands, composite, selected band + nodes) as `canvas::Cache`s.
//!   Deviation from the spec's single layer-3 cache: **one cache per band**, so
//!   a drag re-tessellates one band, the composite and the overlay — never the
//!   other 23 (measured: one shared cache cost 12–18 ms on every selection
//!   change at 1200–1920 px wide). The app clears exactly the caches a state
//!   change touches (see `app.rs`).
//! - The redraw policy: a frame-rate `Message::Tick` from `iced::window::frames()`
//!   drives the analyzer; the shell redraws only when something was invalidated.
//! - Cache invalidation is coalesced per frame by the shell, not per event:
//!   iced_baseview 0.6.0 processes input in `update_runtime(false)` (events are
//!   queued, nothing is drawn) and runs `Program::update` for the whole queue,
//!   the messages and then **one** `draw` at the next poll tick
//!   (`shell/window.rs: on_event / on_timer`, `shell/mod.rs: RuntimeEvent::Draw`).
//!   `Cache::clear` only swaps the state enum, so N drag events between two
//!   frames cost N clears and one regeneration of the composite. The log line's
//!   `composite rebuilds` (≤ `frames`) next to `motion events` is the evidence.
//! - [`Metrics`]: per-frame draw time, frames drawn while dragging, motion events,
//!   composite rebuilds, frame interval, UI-thread CPU per frame and resize→draw
//!   latency, aggregated per second and written from `draw` (pure core, tested).
//!   Nothing is written while no frame is drawn, so an idle window logs nothing
//!   and the first frame after an idle gap reports the gap as `interval max`.
//!   There is **no in-app cursor→node lag number**: the drag message moves the
//!   node in the same update that saw the cursor, so such a distance is 0 by
//!   construction. Lag is measured from a 60 fps capture of a
//!   synthetic drag.
//!
//! What is throwaway: [`SpikeScene`] (24 synthetic bells + a noise analyzer),
//! the drag stand-in ([`Interaction`] / [`handle`]: pressing a node and dragging
//! moves it, no parameter semantics, no thresholds) — `model::EqState` and
//! `graph/interaction` replace them.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::fs::File;
use std::io::Write as _;
use std::time::{Duration, Instant};

use iced::mouse;
use iced::widget::canvas::{self, Action, Cache, Canvas, Event, Geometry};
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme, Vector, window};

use super::draw::{self, Axes, Band, DB_RANGE, NODE_OUTER_PX};
use super::layout::{DisplayRange, FreqView, Layout};
use crate::app::Message;
use crate::regions::Regions;

/// Number of bands in the synthetic scene (the full band count).
pub const SPIKE_BANDS: usize = 24;
/// Analyzer bins across the log axis.
pub const ANALYZER_BINS: usize = 512;
/// Lowest / highest band centre of the synthetic spread.
const SPREAD_MIN_HZ: f32 = 20.0;
const SPREAD_MAX_HZ: f32 = 20_000.0;
/// Hit radius of a node: half the 14 px outer diameter (hit-test
/// priorities proper come with `graph/interaction`).
pub const NODE_HIT_RADIUS: f32 = NODE_OUTER_PX / 2.0;
/// Length of one metrics window: a `sauceeq-s2 …` line per second of frames.
pub const REPORT_EVERY: Duration = Duration::from_secs(1);

/// The synthetic scene the spike draws and drags.
#[derive(Debug, Clone, PartialEq)]
pub struct SpikeScene {
    /// Bands in display order; the index is the band's colour index.
    pub bands: Vec<Band>,
    /// Selected band, drawn in layer 5 with its fill.
    pub selected: Option<usize>,
    /// Analyzer placeholder: one dB value per bin.
    pub analyzer: Vec<f32>,
    /// Fill the unselected bands too (worst case) or only the selected one
    /// (only the selected band filled). Spike measurement switch.
    pub fill_unselected: bool,
    /// xorshift state for the analyzer noise.
    rng: u64,
    /// Slow phase for the analyzer's drifting humps.
    phase: f32,
}

impl SpikeScene {
    /// 24 bells spread 20 Hz–20 kHz with alternating ±6 dB, Q 1 (spec design).
    #[must_use]
    pub fn synthetic_24() -> Self {
        let bands = (0..SPIKE_BANDS)
            .map(|i| {
                let t = i as f32 / (SPIKE_BANDS - 1) as f32;
                Band {
                    freq_hz: SPREAD_MIN_HZ * (SPREAD_MAX_HZ / SPREAD_MIN_HZ).powf(t),
                    gain_db: if i % 2 == 0 { 6.0 } else { -6.0 },
                    q: 1.0,
                }
            })
            .collect();
        let mut scene = Self {
            bands,
            selected: None,
            analyzer: vec![-DB_RANGE * 1.5; ANALYZER_BINS],
            fill_unselected: true,
            rng: 0x9E37_79B9_7F4A_7C15,
            phase: 0.0,
        };
        for _ in 0..30 {
            scene.advance_analyzer();
        }
        scene
    }

    /// Next xorshift64 sample in 0..1.
    fn noise(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        (x >> 40) as f32 / (1u64 << 24) as f32
    }

    /// One frame of the analyzer placeholder: a pink-ish slope with three
    /// drifting humps and per-bin noise, smoothed towards the target.
    pub fn advance_analyzer(&mut self) {
        self.phase += 0.025;
        let phase = self.phase;
        for i in 0..self.analyzer.len() {
            let t = i as f32 / (self.analyzer.len() - 1) as f32;
            let humps = 4.0 * (t * 9.0 + phase).sin()
                + 3.0 * (t * 23.0 - phase * 1.7).sin()
                + 2.0 * (t * 51.0 + phase * 0.6).sin();
            let target = -4.0 - 14.0 * t + humps + 2.5 * (self.noise() - 0.5);
            let level = &mut self.analyzer[i];
            *level += (target - *level) * 0.35;
        }
    }

    /// Moves `band` to the given values, clamped to the spike display.
    pub fn move_band(&mut self, band: usize, freq_hz: f32, gain_db: f32) {
        if let Some(b) = self.bands.get_mut(band) {
            b.freq_hz = freq_hz.clamp(SPREAD_MIN_HZ, SPREAD_MAX_HZ);
            b.gain_db = gain_db.clamp(-DB_RANGE, DB_RANGE);
        }
    }
}

/// The geometry caches, in draw order (spec design; layer 3 split per band).
#[derive(Debug, Default)]
pub struct Layers {
    /// (1) background + grid + labels: invalidated on layout change only.
    pub background: Cache,
    /// (2) analyzer: every frame while running.
    pub analyzer: Cache,
    /// (3) one cache per band, curve + fill; the selected band's cache is not
    /// drawn (layer 5 draws it) and is cleared when the band changes.
    pub bands: Vec<Cache>,
    /// (4) composite curve: on any band change.
    pub composite: Cache,
    /// (5) selected band fill/curve + nodes + overlays: every event while dragging.
    pub selected: Cache,
    /// The palette the caches were last filled in ([`super::mode_changed`]).
    drawn_in: super::DrawnIn,
}

impl Layers {
    /// Empty caches for `bands` bands.
    #[must_use]
    pub fn new(bands: usize) -> Self {
        Self {
            bands: (0..bands).map(|_| Cache::new()).collect(),
            ..Self::default()
        }
    }

    /// Clears every cache when the mode changed since the last draw ([`super::mode_changed`]):
    /// a cache is never drawn from in another mode.
    fn sync_mode(&self) {
        if super::mode_changed(&self.drawn_in) {
            for cache in [
                &self.background,
                &self.analyzer,
                &self.composite,
                &self.selected,
            ] {
                cache.clear();
            }
            for cache in &self.bands {
                cache.clear();
            }
        }
    }

    /// Clears the cache of one band (no-op for an unknown index).
    pub fn clear_band(&self, band: usize) {
        if let Some(cache) = self.bands.get(band) {
            cache.clear();
        }
    }
}

/// What the graph reports to the app.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GraphEvent {
    /// A node was pressed (and becomes the selected band).
    Press { band: usize },
    /// The pressed node was dragged; values already mapped through the axes.
    Drag {
        band: usize,
        freq_hz: f32,
        gain_db: f32,
    },
    /// The drag ended.
    Release,
}

/// Pointer input the pure state machine understands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PointerEvent {
    /// Cursor moved to a display-relative position (may be outside the display while dragging).
    Moved(Point),
    /// Left button pressed at a display-relative position.
    Pressed(Point),
    /// Left button released.
    Released,
    /// Cursor left the window.
    Left,
}

/// An in-progress node drag.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drag {
    /// Dragged band.
    pub band: usize,
    /// Cursor minus node centre at press time, so the node does not jump.
    pub grab: Vector,
}

/// Canvas-local state (the `canvas::Program::State`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Interaction {
    /// Active drag, if any.
    pub drag: Option<Drag>,
    /// Hovered node, if any (not while dragging).
    pub hover: Option<usize>,
}

/// Outcome of one pointer event: what changed and what to tell the app.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Handled {
    /// Event for the app, if any.
    pub event: Option<GraphEvent>,
    /// Layer 5 must be redrawn (hover change).
    pub redraw_overlay: bool,
}

/// Index of the topmost node under `p` (last band wins, matching draw order).
#[must_use]
pub fn hit_test(bands: &[Band], axes: &Axes, p: Point) -> Option<usize> {
    bands
        .iter()
        .enumerate()
        .rev()
        .find(|(_, b)| axes.node_centre(b).distance(p) <= NODE_HIT_RADIUS)
        .map(|(i, _)| i)
}

/// The spike drag state machine. Pure: no iced event types, no drawing.
pub fn handle(
    state: &mut Interaction,
    scene: &SpikeScene,
    axes: &Axes,
    event: PointerEvent,
) -> Handled {
    match event {
        PointerEvent::Pressed(p) => {
            let Some(band) = hit_test(&scene.bands, axes, p) else {
                return Handled::default();
            };
            let centre = axes.node_centre(&scene.bands[band]);
            state.drag = Some(Drag {
                band,
                grab: p - centre,
            });
            state.hover = None;
            Handled {
                event: Some(GraphEvent::Press { band }),
                redraw_overlay: true,
            }
        }
        PointerEvent::Moved(p) => {
            if let Some(drag) = state.drag {
                let target = p - drag.grab;
                Handled {
                    event: Some(GraphEvent::Drag {
                        band: drag.band,
                        freq_hz: axes.hz_of_x(target.x),
                        gain_db: axes.db_of_y(target.y),
                    }),
                    redraw_overlay: false,
                }
            } else {
                let hover = hit_test(&scene.bands, axes, p);
                let changed = hover != state.hover;
                state.hover = hover;
                Handled {
                    event: None,
                    redraw_overlay: changed,
                }
            }
        }
        PointerEvent::Released => {
            if state.drag.take().is_some() {
                Handled {
                    event: Some(GraphEvent::Release),
                    redraw_overlay: false,
                }
            } else {
                Handled::default()
            }
        }
        PointerEvent::Left => {
            let changed = state.hover.is_some();
            state.hover = None;
            Handled {
                event: None,
                redraw_overlay: changed,
            }
        }
    }
}

/// One frame's measurements, recorded by the program's `draw`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameSample {
    /// When the frame was drawn.
    pub at: Instant,
    /// Wall time of `draw` (geometry generation, cache hits included).
    pub draw_time: Duration,
    /// Canvas size in logical px.
    pub size: Size,
    /// A node drag was in progress.
    pub dragging: bool,
    /// The composite layer's geometry was regenerated for this frame.
    pub composite_rebuilt: bool,
}

/// One second of aggregated measurements.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Report {
    /// Renderer name (`wgpu` / `tiny-skia`).
    pub renderer: &'static str,
    /// Frames drawn in the window.
    pub frames: u32,
    /// Window length.
    pub window: Duration,
    /// Average / max `draw` time.
    pub draw_avg: Duration,
    pub draw_max: Duration,
    /// Max interval between consecutive frames.
    pub interval_max: Duration,
    /// Frames drawn while dragging.
    pub drag_frames: u32,
    /// `CursorMoved` events the program saw (each may clear caches; the
    /// regeneration happens once per frame).
    pub motion_events: u32,
    /// Frames whose composite geometry was regenerated (≤ `frames`).
    pub composite_rebuilds: u32,
    /// Max resize-event → first-frame-at-new-size latency, if a resize happened.
    /// **Informational only**: iced_baseview's `resized()` handler sends the
    /// `Resized` event and runs `update_runtime(true)` (a `Draw`) in the same
    /// call (`shell/window.rs:268–286`), so this cannot exceed one draw; the
    /// "no stretched frame" part of the resize check remains a visual check.
    pub resize_max: Option<Duration>,
    /// UI-thread CPU time consumed per frame over the window (Linux only):
    /// geometry + rasterisation (tiny-skia) or command encoding + present
    /// (wgpu), everything the window thread does for a frame.
    pub cpu_per_frame: Option<Duration>,
    /// UI-thread CPU time as a fraction of the window (0..1).
    pub cpu_fraction: Option<f32>,
    /// Canvas size at the end of the window.
    pub size: Size,
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let secs = self.window.as_secs_f64().max(1e-9);
        write!(
            f,
            "sauceeq-s2 {renderer} {w}x{h} frames={n} window={secs:.2}s fps={fps:.1} \
             draw avg={avg:.2}ms max={max:.2}ms interval max={imax:.1}ms drag frames={df} \
             motion events={me} composite rebuilds={cr}",
            renderer = self.renderer,
            w = self.size.width,
            h = self.size.height,
            n = self.frames,
            fps = self.frames as f64 / secs,
            avg = self.draw_avg.as_secs_f64() * 1e3,
            max = self.draw_max.as_secs_f64() * 1e3,
            imax = self.interval_max.as_secs_f64() * 1e3,
            df = self.drag_frames,
            me = self.motion_events,
            cr = self.composite_rebuilds,
        )?;
        if let (Some(c), Some(p)) = (self.cpu_per_frame, self.cpu_fraction) {
            write!(
                f,
                " ui-cpu/frame={:.2}ms ({:.0}%)",
                c.as_secs_f64() * 1e3,
                p * 100.0
            )?;
        }
        if let Some(r) = self.resize_max {
            write!(f, " resize->draw max={:.1}ms", r.as_secs_f64() * 1e3)?;
        }
        Ok(())
    }
}

#[derive(Debug, Default)]
struct MetricsInner {
    renderer: &'static str,
    window_start: Option<Instant>,
    last_frame: Option<Instant>,
    last_size: Option<Size>,
    frames: u32,
    draw_sum: Duration,
    draw_max: Duration,
    interval_max: Duration,
    drag_frames: u32,
    motion_events: u32,
    composite_rebuilds: u32,
    pending_resize: Option<(Instant, Size)>,
    resize_max: Option<Duration>,
    /// Thread CPU time when the window started.
    cpu_start: Option<Duration>,
}

/// CPU time of the calling thread (user + system). Linux: `/proc/thread-self/stat`
/// fields 14/15 in clock ticks (`CLK_TCK` = 100 on every Linux we target, so the
/// resolution is 10 ms; per-second windows at 60 fps give ±0.2 ms per frame).
#[cfg(target_os = "linux")]
fn thread_cpu_time() -> Option<Duration> {
    const TICK: Duration = Duration::from_millis(10);
    let stat = std::fs::read_to_string("/proc/thread-self/stat").ok()?;
    // `comm` may contain spaces and parentheses; the fixed fields follow the last ')'.
    let rest = &stat[stat.rfind(')')? + 2..];
    let mut fields = rest.split_ascii_whitespace();
    // `rest` starts at field 3 (state); utime is field 14, stime field 15.
    let utime: u32 = fields.nth(11)?.parse().ok()?;
    let stime: u32 = fields.next()?.parse().ok()?;
    Some(TICK * (utime + stime))
}

#[cfg(not(target_os = "linux"))]
fn thread_cpu_time() -> Option<Duration> {
    None
}

/// Frame-time aggregator the canvas program records into and reports from
/// (`draw(&self)` and `update(&self)`, hence the `RefCell`s). The app only
/// owns it and may attach a log file.
#[derive(Debug, Default)]
pub struct Metrics {
    inner: RefCell<MetricsInner>,
    /// Sink besides stderr for the report lines (`SAUCEEQ_SPIKE_LOG`).
    log: RefCell<Option<File>>,
}

impl Metrics {
    /// Empty aggregator.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends every report line to `file` as well as stderr (hosts that
    /// swallow a plugin's stderr).
    pub fn set_log(&self, file: File) {
        *self.log.borrow_mut() = Some(file);
    }

    /// Records the renderer the frames are drawn with.
    pub fn set_renderer(&self, name: &'static str) {
        self.inner.borrow_mut().renderer = name;
    }

    /// Counts one `CursorMoved` event delivered to the program.
    pub fn note_motion(&self) {
        self.inner.borrow_mut().motion_events += 1;
    }

    /// Notes that a window resize event to `size` arrived (called from the
    /// program's `update` on `window::Event::Resized`, i.e. when the shell
    /// delivers the event, not from a later message); the first frame drawn at
    /// that size closes the measurement. Events that repeat the size already
    /// drawn are ignored (the shell emits duplicates). Informational, see
    /// [`Report::resize_max`].
    pub fn note_resize(&self, at: Instant, size: Size) {
        let mut m = self.inner.borrow_mut();
        if m.last_size == Some(size) {
            return;
        }
        m.pending_resize = Some((at, size));
    }

    /// Records one drawn frame.
    pub fn record(&self, sample: FrameSample) {
        let mut m = self.inner.borrow_mut();
        if m.window_start.is_none() {
            m.window_start = Some(sample.at);
            m.cpu_start = thread_cpu_time();
        }
        if let Some(last) = m.last_frame {
            let interval = sample.at.saturating_duration_since(last);
            m.interval_max = m.interval_max.max(interval);
        }
        m.last_frame = Some(sample.at);
        m.frames += 1;
        m.draw_sum += sample.draw_time;
        m.draw_max = m.draw_max.max(sample.draw_time);
        if sample.dragging {
            m.drag_frames += 1;
        }
        if sample.composite_rebuilt {
            m.composite_rebuilds += 1;
        }
        if m.last_size != Some(sample.size) {
            if let Some((started, size)) = m.pending_resize
                && size == sample.size
            {
                m.pending_resize = None;
                let latency = sample.at.saturating_duration_since(started);
                m.resize_max = Some(m.resize_max.map_or(latency, |r| r.max(latency)));
            }
            m.last_size = Some(sample.size);
        }
    }

    /// Returns the aggregated report and starts a new window when at least
    /// `every` has elapsed since the window started (the first recorded
    /// frame opens it). Called after [`Metrics::record`] from `draw`, so a
    /// window closes only when a frame is drawn: an idle gap is not reported
    /// while it lasts but shows up as `interval_max` of the next report.
    pub fn report_if_due(&self, now: Instant, every: Duration) -> Option<Report> {
        let mut m = self.inner.borrow_mut();
        let start = m.window_start?;
        let window = now.saturating_duration_since(start);
        if window < every || m.frames == 0 {
            return None;
        }
        let cpu = match (m.cpu_start, thread_cpu_time()) {
            (Some(a), Some(b)) => Some(b.saturating_sub(a)),
            _ => None,
        };
        let report = Report {
            renderer: m.renderer,
            frames: m.frames,
            window,
            draw_avg: m.draw_sum.checked_div(m.frames).unwrap_or_default(),
            draw_max: m.draw_max,
            interval_max: m.interval_max,
            drag_frames: m.drag_frames,
            motion_events: m.motion_events,
            composite_rebuilds: m.composite_rebuilds,
            resize_max: m.resize_max,
            cpu_per_frame: cpu.and_then(|c| c.checked_div(m.frames)),
            cpu_fraction: cpu.map(|c| (c.as_secs_f32() / window.as_secs_f32()).min(1.0)),
            size: m.last_size.unwrap_or(Size::ZERO),
        };
        *m = MetricsInner {
            renderer: m.renderer,
            window_start: Some(now),
            cpu_start: thread_cpu_time(),
            last_frame: m.last_frame,
            last_size: m.last_size,
            pending_resize: m.pending_resize,
            ..MetricsInner::default()
        };
        Some(report)
    }

    /// Writes the report line to stderr and the log file when a window is due.
    pub fn emit_if_due(&self, now: Instant, every: Duration) {
        if let Some(report) = self.report_if_due(now, every) {
            eprintln!("{report}");
            if let Some(log) = self.log.borrow_mut().as_mut() {
                // One `write` per line: the file is O_APPEND and a measuring
                // script appends its own marker lines to it, which
                // must never land inside a line (`writeln!` on an unbuffered
                // `File` issues one write per formatted piece). Best effort: a
                // failed write must not disturb the window.
                let _ = log.write_all(format!("{report}\n").as_bytes());
            }
        }
    }
}

/// The graph program: borrows the scene, the caches and the metrics from the app.
#[derive(Debug)]
pub struct Graph<'a> {
    scene: &'a SpikeScene,
    layers: &'a Layers,
    metrics: &'a Metrics,
    /// The app's layout: the display's grid and labels are drawn on it.
    regions: &'static Regions,
}

impl<'a> Graph<'a> {
    /// Program over the app's state, on the app's `regions`.
    #[must_use]
    pub fn new(
        scene: &'a SpikeScene,
        layers: &'a Layers,
        metrics: &'a Metrics,
        regions: &'static Regions,
    ) -> Self {
        Self {
            scene,
            layers,
            metrics,
            regions,
        }
    }
}

/// Name of the renderer backend a frame is drawn with.
fn renderer_name(renderer: &Renderer) -> &'static str {
    match renderer {
        Renderer::Primary(_) => "wgpu",
        Renderer::Secondary(_) => "tiny-skia",
    }
}

impl canvas::Program<Message> for Graph<'_> {
    type State = Interaction;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let mouse_event = match event {
            Event::Mouse(mouse_event) => mouse_event,
            Event::Window(window::Event::Resized(size)) => {
                // Timed from the event's delivery (the `Message::Resized`
                // subscription arrives up to one poll tick later).
                self.metrics.note_resize(Instant::now(), *size);
                return None;
            }
            _ => return None,
        };
        let pointer = match mouse_event {
            mouse::Event::CursorMoved { .. } => {
                self.metrics.note_motion();
                PointerEvent::Moved(cursor.position_from(bounds.position())?)
            }
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                PointerEvent::Pressed(cursor.position_in(bounds)?)
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => PointerEvent::Released,
            mouse::Event::CursorLeft => PointerEvent::Left,
            _ => return None,
        };
        let axes = Axes::new(bounds.size());
        let handled = handle(state, self.scene, &axes, pointer);
        if handled.redraw_overlay {
            self.layers.selected.clear();
        }
        match handled.event {
            Some(event) => Some(Action::publish(Message::Graph(event)).and_capture()),
            None if handled.redraw_overlay => Some(Action::request_redraw()),
            None => None,
        }
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let started = Instant::now();
        let size = bounds.size();
        let axes = Axes::new(size);
        let scene = self.scene;

        // The spike scene carries no display range: the default one, full view.
        let layout = Layout::new(
            size,
            self.regions,
            DisplayRange::default(),
            FreqView::full(),
        );
        self.layers.sync_mode();
        let background = self.layers.background.draw(renderer, size, |f| {
            draw::display(f, &layout);
            draw::labels(f, &layout);
        });
        let analyzer = self.layers.analyzer.draw(renderer, size, |f| {
            draw::draw_analyzer(f, &axes, &scene.analyzer)
        });
        let mut geometry = Vec::with_capacity(scene.bands.len() + 4);
        geometry.push(background);
        geometry.push(analyzer);
        for (i, (band, cache)) in scene.bands.iter().zip(&self.layers.bands).enumerate() {
            if scene.selected != Some(i) {
                geometry.push(cache.draw(renderer, size, |f| {
                    draw::draw_band(f, &axes, band, draw::band_colour(i), scene.fill_unselected);
                }));
            }
        }
        // The closure runs only when the cache was cleared since the last frame:
        // however many drag events cleared it, this is the one regeneration.
        let composite_rebuilt = Cell::new(false);
        let composite = self.layers.composite.draw(renderer, size, |f| {
            composite_rebuilt.set(true);
            draw::draw_composite(f, &axes, &scene.bands);
        });
        let selected = self.layers.selected.draw(renderer, size, |f| {
            draw::draw_selected(f, &axes, &scene.bands, scene.selected);
            draw::draw_nodes(f, &axes, &scene.bands, scene.selected, state.hover);
        });

        self.metrics.set_renderer(renderer_name(renderer));
        self.metrics.record(FrameSample {
            at: started,
            draw_time: started.elapsed(),
            size,
            dragging: state.drag.is_some(),
            composite_rebuilt: composite_rebuilt.get(),
        });
        self.metrics.emit_if_due(started, REPORT_EVERY);

        geometry.push(composite);
        geometry.push(selected);
        geometry
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.drag.is_some() {
            mouse::Interaction::Grabbing
        } else if state.hover.is_some() {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }
}

/// The graph on the app's `regions` as a fill-sized canvas element.
#[must_use]
pub fn view<'a>(
    scene: &'a SpikeScene,
    layers: &'a Layers,
    metrics: &'a Metrics,
    regions: &'static Regions,
) -> Element<'a, Message> {
    Canvas::new(Graph::new(scene, layers, metrics, regions))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn axes() -> Axes {
        Axes::new(Size::new(1187.0, 712.0))
    }

    #[test]
    fn synthetic_scene_has_24_alternating_bells() {
        let s = SpikeScene::synthetic_24();
        assert_eq!(s.bands.len(), 24);
        assert!((s.bands[0].freq_hz - 20.0).abs() < 1e-3);
        assert!((s.bands[23].freq_hz - 20_000.0).abs() < 0.5);
        assert!(s.bands.iter().all(|b| b.q == 1.0));
        assert!(
            s.bands
                .iter()
                .enumerate()
                .all(|(i, b)| b.gain_db == if i % 2 == 0 { 6.0 } else { -6.0 })
        );
        assert_eq!(s.analyzer.len(), ANALYZER_BINS);
    }

    #[test]
    fn analyzer_moves_every_frame_and_stays_in_range() {
        let mut s = SpikeScene::synthetic_24();
        let before = s.analyzer.clone();
        s.advance_analyzer();
        assert_ne!(before, s.analyzer);
        assert!(s.analyzer.iter().all(|v| (-40.0..=12.0).contains(v)));
    }

    #[test]
    fn hit_test_uses_node_outer_radius_and_prefers_topmost() {
        let s = SpikeScene::synthetic_24();
        let a = axes();
        let centre = a.node_centre(&s.bands[5]);
        assert_eq!(hit_test(&s.bands, &a, centre), Some(5));
        assert_eq!(
            hit_test(&s.bands, &a, centre + Vector::new(6.9, 0.0)),
            Some(5)
        );
        assert_eq!(hit_test(&s.bands, &a, centre + Vector::new(0.0, 7.5)), None);
        // Two bands on the same spot: the later (drawn on top) wins.
        let mut s2 = s.clone();
        s2.bands[7] = s2.bands[5];
        assert_eq!(hit_test(&s2.bands, &a, centre), Some(7));
    }

    #[test]
    fn press_drag_release_sequence_moves_the_pressed_band() {
        let s = SpikeScene::synthetic_24();
        let a = axes();
        let mut st = Interaction::default();
        let centre = a.node_centre(&s.bands[10]);
        let grab = Vector::new(3.0, -2.0);

        let h = handle(&mut st, &s, &a, PointerEvent::Pressed(centre + grab));
        assert_eq!(h.event, Some(GraphEvent::Press { band: 10 }));
        assert_eq!(st.drag, Some(Drag { band: 10, grab }));

        let to = centre + Vector::new(40.0, -30.0);
        let h = handle(&mut st, &s, &a, PointerEvent::Moved(to + grab));
        let Some(GraphEvent::Drag {
            band,
            freq_hz,
            gain_db,
        }) = h.event
        else {
            panic!("expected Drag, got {:?}", h.event);
        };
        assert_eq!(band, 10);
        assert!((freq_hz - a.hz_of_x(to.x)).abs() < 1e-2);
        assert!((gain_db - a.db_of_y(to.y)).abs() < 1e-4);
        assert!(!h.redraw_overlay);

        let h = handle(&mut st, &s, &a, PointerEvent::Released);
        assert_eq!(h.event, Some(GraphEvent::Release));
        assert_eq!(st.drag, None);
        // A release without a drag is silent.
        assert_eq!(
            handle(&mut st, &s, &a, PointerEvent::Released),
            Handled::default()
        );
    }

    #[test]
    fn press_on_empty_display_does_nothing() {
        let s = SpikeScene::synthetic_24();
        let a = axes();
        let mut st = Interaction::default();
        let h = handle(&mut st, &s, &a, PointerEvent::Pressed(Point::new(5.0, 5.0)));
        assert_eq!(h, Handled::default());
        assert_eq!(st, Interaction::default());
    }

    #[test]
    fn hover_changes_request_an_overlay_redraw_only_when_they_change() {
        let s = SpikeScene::synthetic_24();
        let a = axes();
        let mut st = Interaction::default();
        let centre = a.node_centre(&s.bands[3]);
        let h = handle(&mut st, &s, &a, PointerEvent::Moved(centre));
        assert!(h.redraw_overlay && h.event.is_none());
        assert_eq!(st.hover, Some(3));
        let h = handle(
            &mut st,
            &s,
            &a,
            PointerEvent::Moved(centre + Vector::new(1.0, 0.0)),
        );
        assert!(!h.redraw_overlay);
        let h = handle(&mut st, &s, &a, PointerEvent::Left);
        assert!(h.redraw_overlay);
        assert_eq!(st.hover, None);
    }

    #[test]
    fn move_band_clamps_to_the_display() {
        let mut s = SpikeScene::synthetic_24();
        s.move_band(0, 5.0, 40.0);
        assert_eq!(s.bands[0].freq_hz, SPREAD_MIN_HZ);
        assert_eq!(s.bands[0].gain_db, DB_RANGE);
        s.move_band(0, 1_000.0, -3.0);
        assert_eq!(s.bands[0].freq_hz, 1_000.0);
        assert_eq!(s.bands[0].gain_db, -3.0);
        s.move_band(99, 1.0, 1.0); // out of range index: ignored
    }

    #[test]
    fn metrics_aggregate_one_second_windows() {
        let m = Metrics::new();
        m.set_renderer("test");
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        let size = Size::new(1187.0, 712.0);
        assert_eq!(m.report_if_due(t0, ms(1000)), None, "nothing recorded yet");

        m.note_motion();
        m.note_motion();
        m.note_motion();
        for i in 0..4 {
            m.record(FrameSample {
                at: t0 + ms(16 * i),
                draw_time: ms(1 + i),
                size,
                dragging: i >= 2,
                composite_rebuilt: i % 2 == 0,
            });
        }
        assert_eq!(
            m.report_if_due(t0 + ms(500), ms(1000)),
            None,
            "window not over"
        );
        let r = m
            .report_if_due(t0 + ms(1000), ms(1000))
            .expect("report after 1 s");
        assert_eq!(r.renderer, "test");
        assert_eq!(r.frames, 4);
        assert_eq!(r.draw_avg, Duration::from_micros(2500)); // (1+2+3+4)/4
        assert_eq!(r.draw_max, ms(4));
        assert_eq!(r.interval_max, ms(16));
        assert_eq!(r.drag_frames, 2);
        assert_eq!(r.motion_events, 3);
        assert_eq!(r.composite_rebuilds, 2);
        assert_eq!(r.resize_max, None);
        assert_eq!(r.size, size);
        if cfg!(target_os = "linux") {
            assert!(r.cpu_per_frame.is_some() && r.cpu_fraction.is_some());
        }

        // The window restarted: a resize followed by a frame at the new size is measured.
        m.note_resize(t0 + ms(1050), size); // duplicate of the current size: ignored
        m.note_resize(t0 + ms(1100), Size::new(1920.0, 1080.0));
        m.record(FrameSample {
            at: t0 + ms(1130),
            draw_time: ms(2),
            size: Size::new(1920.0, 1080.0),
            dragging: false,
            composite_rebuilt: false,
        });
        let r = m
            .report_if_due(t0 + ms(2000), ms(1000))
            .expect("second report");
        assert_eq!(r.frames, 1);
        assert_eq!(r.interval_max, ms(1130 - 48));
        assert_eq!(r.resize_max, Some(ms(30)));
        assert_eq!(r.size, Size::new(1920.0, 1080.0));

        // A window with no frame is never reported: an idle gap surfaces as the
        // next frame's `interval max`, not as a line of its own.
        assert_eq!(m.report_if_due(t0 + ms(3000), ms(1000)), None);
        assert_eq!(m.report_if_due(t0 + ms(9000), ms(1000)), None);
        m.record(FrameSample {
            at: t0 + ms(9000),
            draw_time: ms(1),
            size: Size::new(1920.0, 1080.0),
            dragging: false,
            composite_rebuilt: false,
        });
        let r = m
            .report_if_due(t0 + ms(9000), ms(1000))
            .expect("report at the frame after the gap");
        assert_eq!(r.frames, 1);
        assert_eq!(r.window, ms(7000));
        assert_eq!(r.interval_max, ms(9000 - 1130));
        assert_eq!(r.composite_rebuilds, 0);
        assert_eq!(r.motion_events, 0);
    }

    #[test]
    fn report_display_lists_the_acceptance_numbers() {
        let r = Report {
            renderer: "wgpu",
            frames: 60,
            window: Duration::from_secs(1),
            draw_avg: Duration::from_micros(1500),
            draw_max: Duration::from_micros(4200),
            interval_max: Duration::from_millis(17),
            drag_frames: 10,
            motion_events: 180,
            composite_rebuilds: 9,
            resize_max: Some(Duration::from_millis(16)),
            cpu_per_frame: Some(Duration::from_micros(3200)),
            cpu_fraction: Some(0.19),
            size: Size::new(1187.0, 712.0),
        };
        let s = r.to_string();
        assert!(
            s.contains("wgpu 1187x712 frames=60 window=1.00s fps=60.0"),
            "{s}"
        );
        assert!(s.contains("draw avg=1.50ms max=4.20ms"), "{s}");
        assert!(
            s.contains("drag frames=10 motion events=180 composite rebuilds=9"),
            "{s}"
        );
        assert!(!s.contains("lag"), "no in-app lag number: {s}");
        assert!(s.contains("ui-cpu/frame=3.20ms (19%)"), "{s}");
        assert!(s.contains("resize->draw max=16.0ms"), "{s}");
    }

    #[test]
    fn emit_appends_whole_lines_next_to_foreign_markers() {
        // A measuring script appends its own marker lines to the same O_APPEND log;
        // every report must land as one complete line around them.
        let path =
            std::env::temp_dir().join(format!("sauceeq-metrics-log-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let open = || {
            std::fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(&path)
                .expect("temp log")
        };
        let m = Metrics::new();
        m.set_renderer("test");
        m.set_log(open());
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        let frame = |at| FrameSample {
            at,
            draw_time: ms(1),
            size: Size::new(1187.0, 712.0),
            dragging: false,
            composite_rebuilt: false,
        };
        m.record(frame(t0));
        m.emit_if_due(t0 + ms(1000), ms(1000));
        writeln!(open(), "marker rec-start 1.0").expect("marker");
        m.record(frame(t0 + ms(1500)));
        m.emit_if_due(t0 + ms(2000), ms(1000));
        let text = std::fs::read_to_string(&path).expect("read log");
        let _ = std::fs::remove_file(&path);
        let lines: Vec<&str> = text.lines().collect();
        assert!(text.ends_with('\n'), "{text:?}");
        assert_eq!(lines.len(), 3, "{text:?}");
        assert!(
            lines[0].starts_with("sauceeq-s2 test 1187x712 frames=1 "),
            "{text:?}"
        );
        assert_eq!(lines[1], "marker rec-start 1.0");
        assert!(
            lines[2].starts_with("sauceeq-s2 test 1187x712 frames=1 "),
            "{text:?}"
        );
    }
}
