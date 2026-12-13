//! The editor's CPU bench (#63): the cost of one editor frame while idle, while audio plays with
//! the analyzer on, during a band drag, and cold (every cache empty), at two window sizes and
//! two UI scales, on the software renderer (tiny-skia) and on the GPU renderer (wgpu). Headless:
//! no window and no surface are created, and pointer events go only into
//! `UserInterface::update`. No new dependency: `iced`, `iced_test` and `sauceeq-dsp`.
//!
//! ```text
//! cargo bench -p sauceeq-ui --bench editor                      all rows, printed
//! cargo bench -p sauceeq-ui --bench editor -- --save            … and written to editor-results.tsv
//! cargo bench -p sauceeq-ui --bench editor -- drag-sw --out target/editor-drag.tsv
//! ```
//!
//! `cargo bench` passes `--bench`: the full run (3 interleaved rounds per row, 64 frames of
//! warm-up untimed, 320 frames timed; `cold`: 20 fresh windows). Without it (as `cargo test`
//! runs this target) it is the smoke check: tiny-skia only, the four states at 1312 × 668 100 %
//! and 1920 × 1080 200 %, 1 round, 2 warm-up + 4 timed frames (`cold`: 2), every sanity check,
//! nothing written. Bare words run only the rows whose id starts with one of them (never with
//! `--save`). A relative `--out` path is taken from the workspace root. A debug build refuses
//! `--save` and `--out`.
//!
//! One frame is driven as `iced_baseview`'s loop drives the editor, on a kept UI cache (the model
//! is the crate's test window, `src/mode_cache_product_tests.rs:29-120`): (1) tick — the app's
//! `Tick` if it asks for frames, then the synthetic frame clock moves 1/64 s; (2) input — each
//! pointer event built, updated and its messages applied; (3) build — the UI tree built on the
//! kept cache and sent the redraw request (its messages applied); (4) draw — the widgets and
//! canvas programs draw, refilling the caches a change cleared; (5) raster — the headless
//! screenshot, then the cache is kept. Each phase is timed around its own calls.
//!
//! Headless caveats (in the results' header): tiny-skia rasterises the full frame every time (the
//! live window redraws damage only), and wgpu reads every frame back (a GPU sync and a copy the
//! live window does not make).
// A bench panics on a failed check by design, and indexes rows it built itself.
#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use iced::advanced::clipboard;
use iced::advanced::renderer::{Headless, Style};
use iced::futures::executor::block_on;
use iced::theme::Base;
use iced::{Event, Pixels, Point, Renderer, Size, Theme, mouse, wgpu, window};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;

use sauceeq_dsp::band::{BandId, BandParams, Shape, Slope};
use sauceeq_ui::analyzer_view::SampleSource;
use sauceeq_ui::app::{Message, SauceApp};
use sauceeq_ui::backend::{BandSlot, Call, EqSnapshot, MockBackend, ParamId};
use sauceeq_ui::graph::draw::nodes;
use sauceeq_ui::graph::layout::Layout;
use sauceeq_ui::theme;

/// The editor's frame ceiling (`sauceeq-plugin/src/editor.rs:140`, `POLL_HZ`).
const FRAME_HZ: f64 = 64.0;
const ROUNDS: usize = 3;
/// 1 s of the frame clock.
const WARMUP: usize = 64;
/// 5 s of the frame clock.
const TIMED: usize = 320;
const COLD_TIMED: usize = 20;
/// The `sw-1920-200` rows' timed frames (3840 × 2160 px on tiny-skia): the spec's cut for a run
/// over 15 min (the full 320 took ≈ 300 s a round, the build gate stops a command at 900 s).
const BIG_SW_TIMED: usize = 128;
const SMOKE_WARMUP: usize = 2;
const SMOKE_TIMED: usize = 4;
const SMOKE_COLD: usize = 2;
/// `idle` waits at most 4 s of the frame clock for the app to stop asking for frames.
const SETTLE_MAX: usize = 4 * 64;
/// A row whose round averages spread wider than this (% of its average) is listed as noisy.
const NOISY_PCT: f64 = 10.0;
/// The analyzer's host rate and the samples one frame brings (48 000 / 64).
const FS: f32 = 48_000.0;
const SAMPLES_PER_FRAME: usize = 750;
/// Samples per analysis step at 48 kHz: 48 000 / 30 steps per second
/// (`sauceeq-dsp/src/analyzer.rs:153`, `ANALYSIS_STEPS_PER_S`). The analyzer steps 30 times a
/// second, fewer than the 64 frames, so a frame brings 0.47 steps.
const ANALYSIS_STEP: usize = 1600;
/// The dragged band (Bell, 413.6 Hz, −3 dB in E24).
const DRAG_BAND: usize = 10;
/// The smoke check's `cold` / `idle` draw ratio floor: a cold frame fills every cache, an expose
/// fills none; a factor (not just ">") so timer noise cannot pass a cold frame drawn on a kept
/// cache.
const COLD_DRAW_FACTOR: f64 = 2.0;
const SIZES: [(u32, u32); 2] = [(1312, 668), (1920, 1080)];
const SCALES: [u32; 2] = [100, 200];
const RESULTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/benches/editor-results.tsv");

// --- the session ----------------------------------------------------------------------------

/// 30 Hz · 1.3^i, in `f32` as the stress set computes it (copied from
/// `sauceeq-dsp/benches/engine.rs:207`).
fn spread(i: usize) -> f64 {
    f64::from(30.0f32 * 1.3f32.powi(i as i32))
}

/// The stress set's gains: +3 dB for n = i + 1 even or n ∈ {1, 21}, else −3 (copied from
/// `sauceeq-dsp/benches/engine.rs:212`).
fn stress_gain(i: usize) -> f64 {
    let n = i + 1;
    if n.is_multiple_of(2) || n == 1 || n == 21 {
        3.0
    } else {
        -3.0
    }
}

/// E24's band `i`: the engine bench's S2 band (`engine.rs:263-271`).
fn e24_band(i: usize) -> BandParams {
    let shape = Shape::ALL[i % 10];
    let slope = if matches!(shape, Shape::LowCut | Shape::HighCut) {
        Slope::Brickwall
    } else {
        Slope::DbPerOct(96.0)
    };
    BandParams {
        shape,
        slope: shape.clamp_slope(slope),
        freq_hz: spread(i),
        gain_db: stress_gain(i),
        q: 1.0,
        enabled: true,
    }
}

/// Session E24: every slot used with its S2 band, dynamics off (the default).
fn e24() -> EqSnapshot {
    let mut snapshot = EqSnapshot::default();
    for (i, slot) in snapshot.bands.iter_mut().enumerate() {
        *slot = BandSlot {
            used: true,
            params: e24_band(i),
            solo: false,
        };
    }
    snapshot
}

/// The engine's LCG noise × 0.25 (copied from `sauceeq-dsp/benches/engine.rs:380`, the
/// rt_safety law).
fn noise(state: &mut u32, buf: &mut [f32]) {
    for x in buf {
        *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *x = ((*state >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * 0.25;
    }
}

/// A sample queue the bench feeds after the app took it (as the crate's test `SharedSource`,
/// `src/analyzer_view.rs:135-166`, which is `cfg(test)`).
#[derive(Clone, Default)]
struct Queue(Arc<Mutex<Vec<f32>>>);

impl Queue {
    fn push(&self, samples: &[f32]) {
        let mut queue = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        queue.extend_from_slice(samples);
    }
}

impl SampleSource for Queue {
    fn queued(&self) -> usize {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    fn drain_at_most(&mut self, max: usize, sink: &mut dyn FnMut(&[f32])) -> usize {
        let mut queue = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let n = queue.len().min(max);
        if n > 0 {
            sink(&queue[..n]);
            queue.drain(..n);
        }
        n
    }
}

// --- the window -----------------------------------------------------------------------------

/// The wall time of one frame's phases, ms.
#[derive(Clone, Copy, Default)]
struct Phases {
    tick: f64,
    input: f64,
    build: f64,
    draw: f64,
    raster: f64,
    /// The UI thread's CPU time over the frame's phases, ms (not part of the total).
    cpu: Option<f64>,
}

impl Phases {
    fn total(&self) -> f64 {
        self.tick + self.input + self.build + self.draw + self.raster
    }
}

fn ms_since(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

/// A running editor window of E24 on a kept UI cache, at a window `size` (UI units), `scale` and
/// pointer of its own, with a synthetic frame clock. The renderer is the caller's (reused).
struct Win {
    app: SauceApp,
    mock: MockBackend,
    cache: Cache,
    cursor: mouse::Cursor,
    size: Size,
    scale: f32,
    now: Instant,
    /// The audio thread notifies the window (analyzer rows): every poll brings a
    /// `HostChanged` before the frame, as the plug-in's poll does while audio flows.
    notified: bool,
}

impl Win {
    /// The product app on E24, told its size and scale as the editor tells it.
    fn new(size: Size, scale: f32, sources: Option<(Queue, Queue)>) -> Self {
        let mock = MockBackend::new(e24());
        let mut app = SauceApp::new(Arc::new(mock.clone()));
        app.update(Message::Resized(size));
        app.set_scale(scale);
        theme::load_fonts();
        let notified = sources.is_some();
        if let Some((pre, post)) = sources {
            app = app.with_analyzer_sources(Box::new(pre), Box::new(post), FS);
            app.update(Message::HostChanged);
        }
        Self {
            app,
            mock,
            cache: Cache::default(),
            cursor: mouse::Cursor::Unavailable,
            size,
            scale,
            now: Instant::now(),
            notified,
        }
    }

    /// The frame's pixel size: round(size × scale).
    fn device(&self) -> Size<u32> {
        let (w, h) = (self.size.width * self.scale, self.size.height * self.scale);
        Size::new(w.round() as u32, h.round() as u32)
    }

    /// One shell iteration for `event`: the pointer follows a move, the tree is built on the kept
    /// cache, takes the event, keeps its cache, and its messages are applied in order.
    fn send(&mut self, r: &mut Renderer, event: Event) {
        if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
            self.cursor = mouse::Cursor::Available(position);
        }
        let cache = std::mem::take(&mut self.cache);
        let mut ui = UserInterface::build(self.app.view(), self.size, cache, r);
        let mut messages: Vec<Message> = Vec::new();
        let _ = ui.update(
            &[event],
            self.cursor,
            r,
            &mut clipboard::Null,
            &mut messages,
        );
        self.cache = ui.into_cache();
        for message in messages {
            self.app.update(message);
        }
    }

    /// Phase 1: the poll's `HostChanged` where the audio thread notified (it drains the
    /// sources once and wakes the analyzer, `sauceeq-plugin/src/editor.rs:52-66`), then the
    /// app's `Tick` if it asks for frames; then the clock moves one frame.
    fn tick(&mut self) -> f64 {
        let t = Instant::now();
        if self.notified {
            self.app.update(Message::HostChanged);
        }
        if self.app.animating() {
            self.app.update(Message::Tick(self.now));
        }
        let ms = ms_since(t);
        self.now += Duration::from_secs_f64(1.0 / FRAME_HZ);
        ms
    }

    /// One frame: phase 1 if `tick`, phase 2 for `events`, phases 3–5. Returns the phases and
    /// the RGBA length of the frame.
    fn frame(&mut self, r: &mut Renderer, tick: bool, events: &[Event]) -> (Phases, usize) {
        let mut p = Phases::default();
        let cpu0 = thread_cpu_ns();
        if tick {
            p.tick = self.tick();
        }
        let t = Instant::now();
        for event in events {
            self.send(r, event.clone());
        }
        p.input = ms_since(t);

        let theme = Theme::Dark;
        let base = theme.base();
        let style = Style {
            text_color: base.text_color,
        };
        let t = Instant::now();
        let cache = std::mem::take(&mut self.cache);
        let mut ui = UserInterface::build(self.app.view(), self.size, cache, r);
        let redraw = Event::Window(window::Event::RedrawRequested(self.now));
        let mut messages: Vec<Message> = Vec::new();
        let _ = ui.update(
            &[redraw],
            self.cursor,
            r,
            &mut clipboard::Null,
            &mut messages,
        );
        p.build = ms_since(t);

        let t = Instant::now();
        ui.draw(r, &theme, &style, self.cursor);
        p.draw = ms_since(t);

        let t = Instant::now();
        let rgba = r.screenshot(self.device(), self.scale, base.background_color);
        self.cache = ui.into_cache();
        p.raster = ms_since(t);

        // The redraw's messages (if any) are applied as the shell applies them: part of build.
        let t = Instant::now();
        for message in messages {
            self.app.update(message);
        }
        p.build += ms_since(t);
        p.cpu = cpu0.zip(thread_cpu_ns()).map(|(a, b)| (b - a) as f64 / 1e6);
        (p, rgba.len())
    }

    /// The display's layout as the app builds it.
    fn layout(&self) -> Layout {
        let state = self.app.state();
        Layout::new(
            self.size,
            self.app.regions(),
            state.drawn_range(),
            state.view,
        )
    }

    fn band(&self, i: usize) -> BandParams {
        let id = BandId::try_from(i).expect("band id");
        self.app.state().snapshot.band(id).params
    }
}

/// Phases and frame lengths of the timed frames, checked against the window's device size.
fn check_len(win: &Win, len: usize, id: &str) {
    let d = win.device();
    let want = d.width as usize * d.height as usize * 4;
    assert_eq!(
        len, want,
        "{id}: RGBA length {len}, want {want} (size × scale)"
    );
}

/// UI-thread run time so far, ns (`/proc/thread-self/schedstat` field 1). Linux only.
fn thread_cpu_ns() -> Option<u64> {
    parse_schedstat(&std::fs::read_to_string("/proc/thread-self/schedstat").ok()?)
}

fn parse_schedstat(line: &str) -> Option<u64> {
    line.split_whitespace().next()?.parse().ok()
}

// --- the rows -------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    Idle,
    Analyzer,
    Drag,
    Cold,
}

impl State {
    const ALL: [State; 4] = [State::Idle, State::Analyzer, State::Drag, State::Cold];

    fn tag(self) -> &'static str {
        match self {
            State::Idle => "idle",
            State::Analyzer => "analyzer",
            State::Drag => "drag",
            State::Cold => "cold",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Sw,
    Gpu,
}

impl Kind {
    fn tag(self) -> &'static str {
        match self {
            Kind::Sw => "sw",
            Kind::Gpu => "gpu",
        }
    }
}

struct Row {
    id: String,
    kind: Kind,
    w: u32,
    h: u32,
    scale: u32,
    state: State,
}

/// Renderer-major, then size, scale, state.
fn rows() -> Vec<Row> {
    let mut rows = Vec::new();
    for kind in [Kind::Sw, Kind::Gpu] {
        for (w, h) in SIZES {
            for scale in SCALES {
                for state in State::ALL {
                    rows.push(Row {
                        id: format!("{}-{}-{w}-{scale}", state.tag(), kind.tag()),
                        kind,
                        w,
                        h,
                        scale,
                        state,
                    });
                }
            }
        }
    }
    rows
}

/// The window id the derived values are keyed by (`sw-1312-100`).
fn window_id(row: &Row) -> String {
    format!("{}-{}-{}", row.kind.tag(), row.w, row.scale)
}

/// One round of one row: its timed frames, and whether the app asked for frames on them.
struct Round {
    frames: Vec<Phases>,
    asks_frames: bool,
}

impl Round {
    /// The UI thread's CPU time per timed frame, ms (`None` off Linux).
    fn cpu_ms(&self) -> Option<f64> {
        let sum: Option<f64> = self.frames.iter().map(|p| p.cpu).sum();
        sum.map(|s| s / self.frames.len() as f64)
    }
}

/// Triangle of period 1: 0 at 0, +1 at ¼, −1 at ¾.
fn tri(u: f64) -> f64 {
    let f = (u + 0.25).rem_euclid(1.0);
    1.0 - 4.0 * (f - 0.5).abs()
}

fn run_row(row: &Row, r: &mut Renderer, warm: usize, timed: usize, cold: usize) -> Round {
    let size = Size::new(row.w as f32, row.h as f32);
    let scale = row.scale as f32 / 100.0;
    let id = row.id.as_str();
    let mut frames = Vec::with_capacity(timed.max(cold));
    match row.state {
        State::Idle => {
            let mut win = Win::new(size, scale, None);
            // Until the app stops asking for frames: full frames, as the shell draws them.
            let mut settle = 0;
            while win.app.animating() {
                assert!(
                    settle < SETTLE_MAX,
                    "{id}: `!animating()` not reached in 4 s"
                );
                let (_, len) = win.frame(r, true, &[]);
                check_len(&win, len, id);
                settle += 1;
            }
            // Exposes: phases 3–5 only.
            for _ in 0..warm {
                let (_, len) = win.frame(r, false, &[]);
                check_len(&win, len, id);
            }
            assert!(
                !win.app.animating(),
                "{id}: `!animating()` before the timed frames"
            );
            for _ in 0..timed {
                let (p, len) = win.frame(r, false, &[]);
                check_len(&win, len, id);
                frames.push(p);
            }
            assert!(
                !win.app.animating(),
                "{id}: `!animating()` after the timed frames"
            );
            Round {
                frames,
                asks_frames: false,
            }
        }
        State::Analyzer => {
            let (pre, post) = (Queue::default(), Queue::default());
            let mut win = Win::new(size, scale, Some((pre.clone(), post.clone())));
            let mut lcg = 1u32;
            let mut a = vec![0.0f32; SAMPLES_PER_FRAME];
            let mut b = vec![0.0f32; SAMPLES_PER_FRAME];
            // One frame's audio (the audio thread's work: outside the timed phases).
            let mut feed = || {
                noise(&mut lcg, &mut a);
                for (b, a) in b.iter_mut().zip(&a) {
                    *b = a * 0.5;
                }
                pre.push(&a);
                post.push(&b);
            };
            for _ in 0..warm {
                feed();
                let (_, len) = win.frame(r, true, &[]);
                check_len(&win, len, id);
            }
            let computed = |win: &Win| {
                let (p, q) = win.app.analyzer().expect("analyzer").frames_computed();
                p.min(q)
            };
            let start = computed(&win);
            let mut all_asked = true;
            for _ in 0..timed {
                feed();
                all_asked &= win.app.animating();
                let (p, len) = win.frame(r, true, &[]);
                check_len(&win, len, id);
                frames.push(p);
            }
            assert!(all_asked, "{id}: `animating()` on every timed frame");
            let rose = computed(&win) - start;
            // Every sample fed is analysed: one step per 1600 of them, at least.
            let want = timed * SAMPLES_PER_FRAME / ANALYSIS_STEP;
            assert!(
                rose as usize >= want,
                "{id}: frames_computed rose by {rose} over {timed} frames (want ≥ {want})"
            );
            Round {
                frames,
                asks_frames: all_asked,
            }
        }
        State::Drag => {
            let mut win = Win::new(size, scale, None);
            let start = win.band(DRAG_BAND);
            let layout = win.layout();
            let c = nodes::centre(&start, &layout);
            let plot = layout.plot();
            let (pw, ph) = (f64::from(plot.width), f64::from(plot.height));
            // The pointer at t s from the press: a triangle in x, a sine in y, from the dot.
            let at = |t: f64| {
                let x = f64::from(c.x) + 0.20 * pw * tri(t / 2.0);
                let y = f64::from(c.y) - 0.20 * ph * (std::f64::consts::TAU * t / 1.6).sin();
                Event::Mouse(mouse::Event::CursorMoved {
                    position: Point::new(x as f32, y as f32),
                })
            };
            win.send(r, at(0.0));
            win.send(
                r,
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            );
            let mut asked = false;
            for k in 0..warm + timed {
                let t = k as f64 / FRAME_HZ;
                let events = [at(t), at(t + 0.5 / FRAME_HZ)];
                let asks = win.app.animating();
                let (p, len) = win.frame(r, true, &events);
                check_len(&win, len, id);
                if k >= warm {
                    asked |= asks;
                    frames.push(p);
                }
            }
            win.send(
                r,
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            );
            let end = win.band(DRAG_BAND);
            assert!(
                end.freq_hz != start.freq_hz && end.gain_db != start.gain_db,
                "{id}: band 10 moved: freq {} → {}, gain {} → {}",
                start.freq_hz,
                end.freq_hz,
                start.gain_db,
                end.gain_db
            );
            let band = BandId::try_from(DRAG_BAND).expect("band id");
            let calls = win.mock.calls();
            let begun = calls
                .iter()
                .any(|c| matches!(c, Call::Begin(ParamId::Band(b, _)) if *b == band));
            let ended = calls
                .iter()
                .any(|c| matches!(c, Call::End(ParamId::Band(b, _)) if *b == band));
            assert!(
                begun && ended,
                "{id}: a Begin and an End for a band-10 parameter"
            );
            // Not asserted: a drag's frames come from its input (the shell redraws after every
            // event); the app asks for none of its own (`animating()` stays false on E24).
            Round {
                frames,
                asks_frames: asked,
            }
        }
        State::Cold => {
            let mut asked = false;
            for _ in 0..cold {
                // A fresh app and an empty cache (the renderer is reused); the app's
                // construction is not part of the frame.
                let mut win = Win::new(size, scale, None);
                asked |= win.app.animating();
                let (p, len) = win.frame(r, true, &[]);
                check_len(&win, len, id);
                frames.push(p);
            }
            Round {
                frames,
                asks_frames: asked,
            }
        }
    }
}

// --- statistics -----------------------------------------------------------------------------

/// avg, p50, p99, max; percentile index ⌊(len − 1)·p⌋ (as `sauceeq-dsp/benches/engine.rs:650`).
fn stats(times: &[f64]) -> (f64, f64, f64, f64) {
    let mut sorted = times.to_vec();
    sorted.sort_unstable_by(f64::total_cmp);
    let at = |p: f64| sorted[((sorted.len() - 1) as f64 * p) as usize];
    let avg = times.iter().sum::<f64>() / times.len() as f64;
    (avg, at(0.5), at(0.99), sorted[sorted.len() - 1])
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_unstable_by(f64::total_cmp);
    v[v.len() / 2]
}

/// The UI thread's share of one core at the 64 Hz frame ceiling, %.
fn core_pct_64(avg_ms: f64) -> f64 {
    avg_ms * FRAME_HZ / 10.0
}

/// The bench's own arithmetic, pinned to literals.
fn self_check() {
    let ramp: Vec<f64> = (1..=100).map(f64::from).collect();
    let (avg, p50, p99, max) = stats(&ramp);
    assert!((avg - 50.5).abs() < 1e-9, "stats avg {avg}");
    assert_eq!((p50, p99, max), (50.0, 99.0, 100.0), "stats percentiles");
    assert_eq!(parse_schedstat("123 456 7\n"), Some(123), "schedstat parse");
    assert!((core_pct_64(5.0) - 32.0).abs() < 1e-9, "core_pct_64");
    assert_eq!(
        [tri(0.0), tri(0.25), tri(0.5), tri(0.75)],
        [0.0, 1.0, 0.0, -1.0],
        "tri"
    );
}

struct Summary {
    frames: usize,
    avg: f64,
    p50: f64,
    p99: f64,
    max: f64,
    phases: Phases,
    cpu: Option<f64>,
    spread: f64,
    asks: bool,
}

fn summarise(rounds: &[Round]) -> Summary {
    let per: Vec<_> = rounds
        .iter()
        .map(|r| stats(&r.frames.iter().map(Phases::total).collect::<Vec<_>>()))
        .collect();
    let avgs: Vec<f64> = per.iter().map(|s| s.0).collect();
    let avg = median(avgs.clone());
    let lo = avgs.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = avgs.iter().copied().fold(0.0, f64::max);
    let phase = |f: fn(&Phases) -> f64| {
        median(
            rounds
                .iter()
                .map(|r| r.frames.iter().map(f).sum::<f64>() / r.frames.len() as f64)
                .collect(),
        )
    };
    let cpus: Option<Vec<f64>> = rounds.iter().map(Round::cpu_ms).collect();
    Summary {
        frames: rounds[0].frames.len(),
        avg,
        p50: median(per.iter().map(|s| s.1).collect()),
        p99: median(per.iter().map(|s| s.2).collect()),
        max: per.iter().map(|s| s.3).fold(0.0, f64::max),
        phases: Phases {
            tick: phase(|p| p.tick),
            input: phase(|p| p.input),
            build: phase(|p| p.build),
            draw: phase(|p| p.draw),
            raster: phase(|p| p.raster),
            cpu: None,
        },
        cpu: cpus.map(median),
        spread: (hi - lo) / avg * 100.0,
        asks: rounds.iter().any(|r| r.asks_frames),
    }
}

/// Per window: analyzer, curves and chrome by difference between its rows.
fn derived(rows: &[Row], summaries: &[Option<Summary>]) -> Vec<(String, Option<f64>)> {
    let mut out = Vec::new();
    let mut windows: Vec<String> = rows.iter().map(window_id).collect();
    windows.dedup();
    for w in windows {
        let get = |state: State| {
            rows.iter()
                .zip(summaries)
                .find(|(r, _)| window_id(r) == w && r.state == state)
                .and_then(|(_, s)| s.as_ref())
        };
        let idle = get(State::Idle).map(|s| s.avg);
        let analyzer = get(State::Analyzer).map(|s| s.avg);
        let drag = get(State::Drag);
        out.push((
            format!("analyzer_ms-{w}"),
            analyzer.zip(idle).map(|(a, i)| a - i),
        ));
        out.push((
            format!("curves_ms-{w}"),
            drag.zip(idle)
                .map(|(d, i)| d.avg - i - d.phases.tick - d.phases.input),
        ));
        out.push((format!("chrome_ms-{w}"), idle));
    }
    out
}

// --- the run's header -----------------------------------------------------------------------

fn read(path: &str) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

fn load() -> String {
    read("/proc/loadavg")
        .and_then(|s| s.split_whitespace().next().map(str::to_owned))
        .unwrap_or_else(|| "?".into())
}

fn command(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn commit() -> String {
    let dir = env!("CARGO_MANIFEST_DIR");
    let Some(sha) = command("git", &["-C", dir, "rev-parse", "--short", "HEAD"]) else {
        return "?".into();
    };
    match command("git", &["-C", dir, "status", "--porcelain"]) {
        Some(s) if s.is_empty() => sha,
        Some(_) => format!("{sha}-dirty"),
        None => format!("{sha}-?"),
    }
}

fn cpu() -> String {
    read("/proc/cpuinfo")
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("model name"))
                .and_then(|l| l.split_once(':'))
                .map(|(_, m)| m.trim().to_owned())
        })
        .unwrap_or_else(|| "?".into())
}

fn governor() -> String {
    read("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")
        .map(|s| s.trim().to_owned())
        .unwrap_or_else(|| "?".into())
}

/// The adapter iced's headless wgpu renderer asks for, with its options
/// (`iced_wgpu-0.14.0/src/lib.rs:922-935`): no surface, high performance.
fn adapter() -> Option<wgpu::AdapterInfo> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::from_env().unwrap_or(wgpu::Backends::PRIMARY),
        flags: wgpu::InstanceFlags::empty(),
        ..wgpu::InstanceDescriptor::default()
    });
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
    }))
    .ok()?;
    Some(adapter.get_info())
}

fn renderer(kind: Kind) -> Option<Renderer> {
    let backend = match kind {
        Kind::Sw => "tiny-skia",
        Kind::Gpu => "wgpu",
    };
    let r = block_on(<Renderer as Headless>::new(
        theme::FONT,
        Pixels(16.0),
        Some(backend),
    ))?;
    let primary = matches!(r, Renderer::Primary(_));
    (primary == (kind == Kind::Gpu)).then_some(r)
}

// --- main -----------------------------------------------------------------------------------

struct Args {
    full: bool,
    save: bool,
    out: Option<PathBuf>,
    /// Row-id prefixes (a row runs if any matches; none = every row).
    prefixes: Vec<String>,
}

fn args() -> Result<Args, String> {
    let mut args = Args {
        full: false,
        save: false,
        out: None,
        prefixes: Vec::new(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--bench" => args.full = true,
            "--save" => args.save = true,
            "--out" => {
                let path = PathBuf::from(it.next().ok_or("--out needs a path")?);
                let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
                args.out = Some(if path.is_relative() {
                    root.join(path)
                } else {
                    path
                });
            }
            flag if flag.starts_with('-') => eprintln!("editor bench: ignoring {flag}"),
            word => args.prefixes.push(word.to_owned()),
        }
    }
    if args.save && !args.prefixes.is_empty() {
        return Err("--save writes the whole file: no row prefix".into());
    }
    if (args.save || args.out.is_some()) && (cfg!(debug_assertions) || !args.full) {
        return Err("--save / --out need a full release run (cargo bench)".into());
    }
    Ok(args)
}

fn f3(v: f64) -> String {
    format!("{v:.3}")
}

fn main() {
    let args = args().unwrap_or_else(|e| {
        eprintln!("editor bench: {e}");
        std::process::exit(2);
    });
    self_check();
    let smoke_windows = [(1312, 100), (1920, 200)];
    let rows: Vec<Row> = rows()
        .into_iter()
        .filter(|r| args.full || (r.kind == Kind::Sw && smoke_windows.contains(&(r.w, r.scale))))
        .filter(|r| args.prefixes.is_empty() || args.prefixes.iter().any(|p| r.id.starts_with(p)))
        .collect();
    let (rounds, warm, timed, cold) = if args.full {
        (ROUNDS, WARMUP, TIMED, COLD_TIMED)
    } else {
        (1, SMOKE_WARMUP, SMOKE_TIMED, SMOKE_COLD)
    };
    let load_start = load();
    let started = Instant::now();
    let wants_gpu = rows.iter().any(|r| r.kind == Kind::Gpu);
    let info = if wants_gpu { adapter() } else { None };
    let adapter_line = info.as_ref().map_or_else(
        || "none".to_owned(),
        |i| format!("{} / {:?} / {:?}", i.name, i.backend, i.device_type),
    );
    let software_adapter = info
        .as_ref()
        .is_some_and(|i| i.device_type == wgpu::DeviceType::Cpu);
    let mut sw = renderer(Kind::Sw).expect("tiny-skia headless renderer");
    let mut gpu = if wants_gpu { renderer(Kind::Gpu) } else { None };
    if wants_gpu && gpu.is_none() {
        eprintln!("editor bench: no wgpu adapter: every gpu row is unavailable");
    }
    let mut runs: Vec<Vec<Round>> = rows.iter().map(|_| Vec::new()).collect();
    // Interleaved: round r runs every row once before round r + 1 starts.
    for r in 0..rounds {
        for (row, runs) in rows.iter().zip(&mut runs) {
            let renderer = match row.kind {
                Kind::Sw => &mut sw,
                Kind::Gpu => match gpu.as_mut() {
                    Some(g) => g,
                    None => continue,
                },
            };
            let big_sw = row.kind == Kind::Sw && row.w == 1920 && row.scale == 200;
            let timed = if args.full && big_sw {
                BIG_SW_TIMED
            } else {
                timed
            };
            let t = Instant::now();
            runs.push(run_row(row, renderer, warm, timed, cold));
            if args.full {
                eprintln!(
                    "editor bench: {} {:.1} s",
                    row.id,
                    t.elapsed().as_secs_f64()
                );
            }
        }
        if args.full {
            eprintln!(
                "editor bench: round {}/{rounds} done, {:.0} s",
                r + 1,
                started.elapsed().as_secs_f64()
            );
        }
    }
    let elapsed = started.elapsed().as_secs_f64();
    let load_end = load();
    let summaries: Vec<Option<Summary>> = runs
        .iter()
        .map(|x| (!x.is_empty()).then(|| summarise(x)))
        .collect();
    if !args.full {
        // A cold frame fills every cache; an expose of the same window fills none.
        for (row, s) in rows.iter().zip(&summaries) {
            let Some(s) = s else { continue };
            if row.state != State::Cold {
                continue;
            }
            let idle = rows
                .iter()
                .zip(&summaries)
                .find(|(r, _)| window_id(r) == window_id(row) && r.state == State::Idle)
                .and_then(|(_, s)| s.as_ref());
            if let Some(idle) = idle {
                assert!(
                    s.phases.draw > COLD_DRAW_FACTOR * idle.phases.draw,
                    "{}: cold draw {:.3} ms not > {COLD_DRAW_FACTOR} × idle draw {:.3} ms",
                    row.id,
                    s.phases.draw,
                    idle.phases.draw
                );
            }
        }
    }
    let noisy: Vec<&str> = rows
        .iter()
        .zip(&summaries)
        .filter(|(_, s)| s.as_ref().is_some_and(|s| s.spread > NOISY_PCT))
        .map(|(r, _)| r.id.as_str())
        .collect();

    let mut text = String::new();
    let _ = writeln!(
        text,
        "# SauceEQ editor bench (cargo bench -p sauceeq-ui --bench editor -- --save)"
    );
    let _ = writeln!(
        text,
        "# commit {}  date {}  cpu {}  governor {}  load {load_start}/{load_end}",
        commit(),
        command("date", &["-u", "+%FT%TZ"]).unwrap_or_else(|| "?".into()),
        cpu(),
        governor(),
    );
    let _ = writeln!(
        text,
        "# adapter {adapter_line}{}",
        if software_adapter {
            "  (software-adapter: the gpu rows are a CPU rasteriser)"
        } else {
            ""
        }
    );
    let _ = writeln!(
        text,
        "# session E24  rounds {rounds}  warm-up {warm} frames  timed {timed} frames ({}cold: \
         {cold} fresh windows)  frame clock 1/64 s",
        if args.full {
            format!("sw-1920-200 rows: {BIG_SW_TIMED}; ")
        } else {
            String::new()
        }
    );
    let _ = writeln!(
        text,
        "# headless: tiny-skia: full-frame raster every frame (the live window redraws damage \
         only); wgpu: every frame read back"
    );
    let _ = writeln!(
        text,
        "# noisy rows (spread > {NOISY_PCT} %): {}",
        if noisy.is_empty() {
            "none".to_owned()
        } else {
            noisy.join(" ")
        }
    );
    let _ = writeln!(
        text,
        "id\trenderer\tw\th\tscale\tstate\tasks_frames\tframes\tavg_ms\tp50_ms\tp99_ms\tmax_ms\t\
         tick_ms\tinput_ms\tbuild_ms\tdraw_ms\traster_ms\tcpu_ms\tcore_pct_64\tspread_pct"
    );
    for (row, s) in rows.iter().zip(&summaries) {
        let head = format!(
            "{}\t{}\t{}\t{}\t{}\t{}",
            row.id,
            row.kind.tag(),
            row.w,
            row.h,
            row.scale,
            row.state.tag()
        );
        let Some(s) = s else {
            let cells = vec!["unavailable"; 14].join("\t");
            let _ = writeln!(text, "{head}\t{cells}");
            continue;
        };
        let asks = if s.asks { "yes" } else { "no" };
        // `idle` asks for no frames: no share of a core (its expose cost stays in avg_ms).
        let core = if row.state == State::Idle && !s.asks {
            0.0
        } else {
            core_pct_64(s.avg)
        };
        let flag = if row.kind == Kind::Gpu && software_adapter {
            "\tsoftware-adapter"
        } else {
            ""
        };
        let p = s.phases;
        let _ = writeln!(
            text,
            "{head}\t{asks}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{core:.2}\t{:.2}{flag}",
            s.frames,
            f3(s.avg),
            f3(s.p50),
            f3(s.p99),
            f3(s.max),
            f3(p.tick),
            f3(p.input),
            f3(p.build),
            f3(p.draw),
            f3(p.raster),
            s.cpu.map_or_else(|| "?".into(), f3),
            s.spread,
        );
    }
    let _ = writeln!(
        text,
        "\n# derived (by difference between rows of the same window and run, not per cache: \
         analyzer = analyzer - idle; curves = drag - idle - drag.tick - drag.input; chrome = \
         idle)\nid\tvalue\tunit"
    );
    for (id, value) in derived(&rows, &summaries) {
        let value = value.map_or_else(|| "unavailable".into(), f3);
        let _ = writeln!(text, "{id}\t{value}\tms");
    }
    if args.full {
        print!("{text}");
    } else {
        println!(
            "editor bench smoke: {} rows, every check passed, {elapsed:.1} s",
            rows.len()
        );
    }
    let mut targets: Vec<PathBuf> = args.out.into_iter().collect();
    if args.save {
        targets.push(PathBuf::from(RESULTS));
    }
    for path in targets {
        std::fs::write(&path, &text)
            .unwrap_or_else(|e| panic!("editor bench: writing {}: {e}", path.display()));
        eprintln!("editor bench: wrote {}", path.display());
    }
    if !noisy.is_empty() {
        eprintln!("editor bench: noisy rows: {}", noisy.join(" "));
    }
    eprintln!("editor bench: {} rows in {elapsed:.1} s", rows.len());
}
