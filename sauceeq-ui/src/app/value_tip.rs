//! The value tooltip in the app (issue #36): the output drawer's knob and its Depth slider show
//! their name over their exact value; the band knobs keep their value lines and show none. The
//! band controls' dynamics section shows it over a labelled value well pointed at (Range,
//! Threshold, Attack, Release) while that well has its help hint — so never over a dimmed one:
//! Range and Threshold their value, Attack and Release their setting in the title over the time
//! to 90 % of a −12 dB move for the band's shape, frequency and Q (`t90_ms`).
//!
//! **Which control** ([`SauceApp::value_tip_control`]): only while the output drawer is live
//! (Appearing or Shown, as the hints read it) and no layer takes the keyboard (`keyboard_taken`:
//! a menu, a list, a typed field, the delete confirm, About). The drawer control whose press is
//! held wins, also with the pointer off it or out of the window (a knob turn or a Depth drag held
//! through a leave); else the knob's disc or Depth's well under the pointer, where the output
//! drawer is the topmost live drawer.
//!
//! **When** ([`Arrival`]): the first frame after the pointer reaches the control stamps the
//! arrival `t`; nothing is drawn before `t + DELAY_MS`, then the whole block at
//! α = (now − t − [`DELAY_MS`]) / [`FADE_MS`], clamped to 0 … 1 (linear). A press does not
//! restart it. It goes at once (the next frame) when the control changes or none is left: a leave
//! or a release off the control, the drawer no longer live, a layer that takes the keyboard. One
//! clock: the frame instants (`RedrawRequested(now)`), as the hints; an instant earlier than one
//! already seen reads as that one.
//!
//! **The layer** ([`view`], L20: above the typed field, under the help hint) takes no press, no
//! key and no pointer look, and publishes nothing: it watches the moves, presses, releases,
//! leaves and frames pass, runs [`Arrival`] in its own state and asks the shell for the frames
//! the arrival and the fade need. The value is read from the snapshot at each draw, so a drag, a
//! wheel notch, a reset, a typed value or host automation shows in the next frame. The block is
//! `widgets::tooltip`'s, drawn by its own widget at `tooltip::place`.

use std::time::{Duration, Instant};

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, renderer};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, mouse, window};
use sauceeq_dsp::band::{Dynamics, Shape};
use sauceeq_dsp::dynamics::time::{T90, t90_ms};
use sauceeq_dsp::units::format::{format_depth_tooltip, format_gain};
use std::cell::RefCell;

use super::{Message, SauceApp};
use crate::bar::hint::rest::Next;
use crate::bar::output::OUTPUT_GAIN_FLOOR_DB;
use crate::hoverpanel::controls::{Control, control_at};
use crate::hoverpanel::layer::panel_rect;
use crate::hoverpanel::{Phase, Which};
use crate::panel::dynamics::live::t90_text;
use crate::panel::dynamics::wells::Well;
use crate::widgets::tooltip::{self, Target, Tooltip};

/// What the value tooltip is for: a drawer control, or a value well of the band controls'
/// dynamics section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipOn {
    /// The output knob or the Depth slider.
    Drawer(Control),
    /// Range, Threshold, Attack or Release.
    Well(Well),
}

/// From the arrival's frame to the first drawn frame, ms (our number).
pub const DELAY_MS: u64 = 50;
/// The fade-in after [`DELAY_MS`], linear, ms (our number).
pub const FADE_MS: u64 = 100;
const _: () = assert!(DELAY_MS == 50 && FADE_MS == 100);

/// The knob's title.
pub const GAIN_TITLE: &str = "Output gain";
/// The slider's title.
pub const DEPTH_TITLE: &str = "Depth";
/// A band control's title: this word, the band's number, " · ", the control's label (the band
/// knobs' form).
pub const BAND_TITLE: &str = "Band";
/// The output gain at or below its floor and at −∞.
pub const GAIN_INF_TEXT: &str = "-INF dB";

/// The output gain in the tooltip: two decimals, signed, ` dB` (`+36.00 dB`,
/// `-9.72 dB`, `0.00 dB`); `-INF dB` at or below [`OUTPUT_GAIN_FLOOR_DB`] and at −∞.
#[must_use]
pub fn gain_text(db: f64) -> String {
    if db <= OUTPUT_GAIN_FLOOR_DB {
        GAIN_INF_TEXT.to_owned()
    } else {
        format_gain(db)
    }
}

/// The Depth in the tooltip: the scale × 100 to four significant digits, `%`
/// (`200.0%`, `50.50%`, `0.000%`).
#[must_use]
pub fn depth_text(scale: f64) -> String {
    format_depth_tooltip(scale)
}

/// Where the arrival's wait stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Since {
    /// No control.
    #[default]
    None,
    /// On a control, waiting for the frame that stamps the arrival.
    Unstamped,
    /// Arrived at this frame instant.
    At(Instant),
}

/// The arrival and the fade (module text): which control the tooltip is for (`K`), since when,
/// and the latest frame instant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arrival<K = Control> {
    on: Option<K>,
    since: Since,
    now: Option<Instant>,
}

impl<K> Default for Arrival<K> {
    fn default() -> Self {
        Self {
            on: None,
            since: Since::None,
            now: None,
        }
    }
}

impl<K: Copy + PartialEq> Arrival<K> {
    /// The control the tooltip belongs to now (`None`: none). Another control, or none, starts
    /// again: the old tooltip goes at once. Returns whether it changed.
    pub fn set(&mut self, on: Option<K>) -> bool {
        if on == self.on {
            return false;
        }
        self.on = on;
        self.since = if on.is_some() {
            Since::Unstamped
        } else {
            Since::None
        };
        true
    }

    /// A frame at `now`: the first one on a control stamps its arrival.
    pub fn frame(&mut self, now: Instant) {
        let now = self.now.map_or(now, |seen| seen.max(now));
        self.now = Some(now);
        if self.since == Since::Unstamped {
            self.since = Since::At(now);
        }
    }

    /// The control it is for.
    #[must_use]
    pub fn on(&self) -> Option<K> {
        self.on
    }

    /// The block's group opacity at the latest frame: `None` before [`DELAY_MS`] have passed
    /// (or with no control), then the linear fade, 0 … 1.
    #[must_use]
    pub fn alpha(&self) -> Option<f32> {
        let elapsed = self.elapsed()?;
        let past = elapsed.checked_sub(delay())?;
        Some((past.as_secs_f32() / fade().as_secs_f32()).clamp(0.0, 1.0))
    }

    /// The frame it needs next: one to stamp the arrival, one at the end of the delay, then
    /// every frame until the block is opaque.
    #[must_use]
    pub fn next(&self) -> Next {
        match self.since {
            Since::None => Next::Nothing,
            Since::Unstamped => Next::Frame,
            Since::At(t) => match self.alpha() {
                None => Next::FrameAt(t + delay()),
                Some(a) if a < 1.0 => Next::Frame,
                Some(_) => Next::Nothing,
            },
        }
    }

    /// From the arrival to the latest frame.
    fn elapsed(&self) -> Option<Duration> {
        match (self.since, self.now) {
            (Since::At(t), Some(now)) => Some(now.saturating_duration_since(t)),
            _ => None,
        }
    }
}

fn delay() -> Duration {
    Duration::from_millis(DELAY_MS)
}

fn fade() -> Duration {
    Duration::from_millis(FADE_MS)
}

/// The layer's own state: the arrival and where the pointer is (`None` once it left).
#[derive(Debug, Default)]
struct LayerState {
    arrival: Arrival<TipOn>,
    pointer: Option<Point>,
}

/// The value tooltip's layer over the app (module text).
struct Layer<'a> {
    app: &'a SauceApp,
}

impl Widget<Message, Theme, Renderer> for Layer<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<LayerState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(LayerState::default())
    }

    /// Watches the event pass (never captures, publishes nothing); asks for the frames the
    /// arrival and the fade need, and one when the tooltip goes.
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<LayerState>();
        let bounds = layout.bounds();
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                state.pointer = cursor.position_in(bounds);
            }
            Event::Mouse(mouse::Event::CursorLeft) => state.pointer = None,
            Event::Mouse(mouse::Event::ButtonPressed(_) | mouse::Event::ButtonReleased(_))
            | Event::Window(window::Event::RedrawRequested(_)) => {}
            _ => return,
        }
        // The control is read again at every frame: a press or a release the app has taken
        // since, a drawer or a field that came or went under a still pointer.
        let on = self.app.value_tip_control(state.pointer, bounds.size());
        if state.arrival.set(on) {
            shell.request_redraw();
        }
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            state.arrival.frame(*now);
        }
        match state.arrival.next() {
            Next::Nothing => {}
            Next::Frame => shell.request_redraw(),
            Next::FrameAt(at) => shell.request_redraw_at(at),
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<LayerState>();
        let window = layout.bounds().size();
        let Some(alpha) = state.arrival.alpha() else {
            return;
        };
        // Drawn only for the control the arrival ran on.
        let control = self.app.value_tip_control(state.pointer, window);
        let Some(control) = control.filter(|c| Some(*c) == state.arrival.on()) else {
            return;
        };
        let Some((tip, rect)) = self.app.value_tip_on(control, window) else {
            return;
        };
        let block: Element<'_, Message> = tip.with_alpha(alpha).view();
        let node = layout::Node::new(rect.size()).move_to(rect.position());
        let child = Tree::new(&block);
        let at = Layout::new(&node);
        (block.as_widget()).draw(&child, renderer, theme, style, at, cursor, viewport);
    }
}

/// The value tooltip's layer over `app`, filling the window.
pub(crate) fn view(app: &SauceApp) -> Element<'_, Message> {
    Element::new(Layer { app })
}

impl SauceApp {
    /// The value tooltip with the pointer at `at` (`None`: out of the window) in a `window`
    /// window, opaque, and its rectangle: the control's title over its value, placed by
    /// `tooltip::place` (module text: which control). `None` where no tooltip belongs.
    #[must_use]
    pub fn value_tip(&self, at: Option<Point>, window: Size) -> Option<(Tooltip, Rectangle)> {
        let control = self.value_tip_control(at, window)?;
        self.value_tip_on(control, window)
    }

    /// The control the value tooltip belongs to (module text), if any.
    pub(crate) fn value_tip_control(&self, at: Option<Point>, window: Size) -> Option<TipOn> {
        if self.keyboard_taken() {
            return None;
        }
        let panels = self.hover.panels();
        let live = |w: Which| matches!(panels.phase(w), Phase::Appearing | Phase::Shown);
        if live(Which::Output)
            && let Some(held) = self.drawer_held_control()
        {
            return Some(TipOn::Drawer(held));
        }
        let at = at?;
        let top = self.hover.top();
        let other = match top {
            Which::Analyzer => Which::Output,
            Which::Output => Which::Analyzer,
        };
        let under = [top, other]
            .into_iter()
            .find(|&w| live(w) && panel_rect(w, self.regions, window).contains(at));
        match under {
            // A labelled value well that has its hint (the hints' layers and dimmed rule).
            None => {
                let hint = self.hint_control(at, window)?.hint;
                super::hints::labelled_well(hint).map(TipOn::Well)
            }
            Some(Which::Output) => control_at(Which::Output, self.regions, window, at)
                .filter(|c| matches!(c, Control::OutputKnob | Control::Depth))
                .map(TipOn::Drawer),
            Some(Which::Analyzer) => None,
        }
    }

    /// `on`'s tooltip and its place in `window`, read from the snapshot now.
    fn value_tip_on(&self, on: TipOn, window: Size) -> Option<(Tooltip, Rectangle)> {
        let control = match on {
            TipOn::Drawer(control) => control,
            TipOn::Well(well) => return self.well_tip(well, window),
        };
        let o = &self.state.snapshot.output;
        let tip = match control {
            Control::OutputKnob => Tooltip::new(GAIN_TITLE, gain_text(o.gain_db)),
            Control::Depth => Tooltip::new(DEPTH_TITLE, depth_text(o.gain_scale)),
            _ => return None,
        };
        let rect = control.rect(self.regions, window)?;
        Some((tip, tooltip::place(Target::Control(rect), window)))
    }

    /// The shown band's `well` tooltip (module text) and its place above the well in `window`.
    fn well_tip(&self, well: Well, window: Size) -> Option<(Tooltip, Rectangle)> {
        let m = crate::panel::Model::of(&self.state)?;
        let o = crate::panel::widget::origin(&m, window, self.regions)?;
        let d = m.dynamics;
        let label = well.label()?;
        let value = well.text(well.get(&d));
        let tip = match well {
            Well::Range | Well::Threshold => {
                let n = m.band.index() + 1;
                Tooltip::new(format!("{BAND_TITLE} {n} \u{b7} {label}"), value)
            }
            Well::Attack | Well::Release => {
                let p = m.shown;
                let dsp = crate::backend::params::BandDynamics { on: true, ..d }.to_dsp()?;
                let (attack, release) = t90_cached(&dsp, p.shape, p.freq_hz, p.q)?;
                let ms = if well == Well::Attack {
                    attack
                } else {
                    release
                };
                // The setting in the title over its time; the setting alone when the move
                // never reaches 90 % (crossed corners).
                let title = format!("{label} \u{b7} {value}");
                match ms {
                    Some(ms) => Tooltip::new(title, t90_text(ms)),
                    None => Tooltip::title_only(title),
                }
            }
            Well::Low | Well::High => return None,
        };
        let [x, y, w, h] = well.rect();
        let rect = Rectangle::new(Point::new(o.x + x, o.y + y), Size::new(w, h));
        let size = tip.size();
        Some((
            tip,
            tooltip::place_sized(Target::Control(rect), window, size),
        ))
    }
}

/// The inputs t90 was last computed for and its result.
type T90Entry = ((u64, u64, Option<(u64, u64)>, Shape, u64, u64), Option<T90>);

thread_local! {
    /// The last t90 computed (it runs seconds of audio): the tooltip draws every frame.
    static T90_LAST: RefCell<Option<T90Entry>> = const { RefCell::new(None) };
}

/// [`t90_ms`] for these inputs, computed once per change of them (about 3.4 ms in a release
/// build: per frame only while the frequency or Q is automated under a pointed Attack or
/// Release).
fn t90_cached(d: &Dynamics, shape: Shape, freq_hz: f64, q: f64) -> Option<T90> {
    let bits = |v: f64| v.to_bits();
    let free = d.free.map(|(l, h)| (bits(l), bits(h)));
    let key = (
        bits(d.attack_pct),
        bits(d.release_pct),
        free,
        shape,
        bits(freq_hz),
        bits(q),
    );
    T90_LAST.with(|cell| {
        let mut cached = cell.borrow_mut();
        match *cached {
            Some((k, t)) if k == key => t,
            _ => {
                let t = t90_ms(d, shape, freq_hz, q);
                *cached = Some((key, t));
                t
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t0: Instant, ms: u64) -> Instant {
        t0 + Duration::from_millis(ms)
    }

    /// α: none at 49 ms, 0.5 at 100 ms, 1.0 at 150 ms and after; the frames asked for.
    #[test]
    fn arrival_alpha_none_at_49_half_at_100_full_at_150() {
        let t0 = Instant::now();
        let mut a = Arrival::default();
        assert!(a.set(Some(Control::OutputKnob)));
        assert_eq!(a.next(), Next::Frame, "the next frame stamps the arrival");
        a.frame(t0);
        assert_eq!(a.alpha(), None);
        assert_eq!(a.next(), Next::FrameAt(at(t0, 50)));
        a.frame(at(t0, 49));
        assert_eq!(a.alpha(), None, "49 ms");
        a.frame(at(t0, 100));
        assert_eq!(a.alpha(), Some(0.5), "100 ms");
        assert_eq!(a.next(), Next::Frame, "every frame while it fades in");
        a.frame(at(t0, 150));
        assert_eq!(a.alpha(), Some(1.0), "150 ms");
        assert_eq!(a.next(), Next::Nothing);
        a.frame(at(t0, 900));
        assert_eq!(a.alpha(), Some(1.0), "after");
        // An earlier instant reads as the latest one.
        a.frame(t0);
        assert_eq!(a.alpha(), Some(1.0), "one clock, never back");
    }

    /// The same control keeps the arrival; another, or none, ends it at once.
    #[test]
    fn arrival_restarts_on_another_control_and_goes_with_none() {
        let t0 = Instant::now();
        let mut a = Arrival::default();
        a.set(Some(Control::Depth));
        a.frame(t0);
        assert!(!a.set(Some(Control::Depth)), "same control");
        a.frame(at(t0, 150));
        assert_eq!(a.alpha(), Some(1.0));
        assert!(a.set(Some(Control::OutputKnob)));
        assert_eq!(a.alpha(), None, "the old one gone at once");
        a.frame(at(t0, 160));
        a.frame(at(t0, 260));
        assert_eq!(a.alpha(), Some(0.5), "from its own arrival at 160 ms");
        assert!(a.set(None));
        assert_eq!((a.alpha(), a.next()), (None, Next::Nothing), "gone");
    }

    /// The two texts, the design's literals.
    #[test]
    fn the_two_texts() {
        let gains = [
            (36.0, "+36.00 dB"),
            (-9.72, "-9.72 dB"),
            (-10.08, "-10.08 dB"),
            (-21.6, "-21.60 dB"),
            (0.0, "0.00 dB"),
            (-100.0, "-INF dB"),
            (-130.0, "-INF dB"),
            (f64::NEG_INFINITY, "-INF dB"),
        ];
        for (db, want) in gains {
            assert_eq!(gain_text(db), want, "{db}");
        }
        let depths = [
            (2.0, "200.0%"),
            (1.3333, "133.3%"),
            (1.0, "100.0%"),
            (0.505, "50.50%"),
            (0.0, "0.000%"),
        ];
        for (scale, want) in depths {
            assert_eq!(depth_text(scale), want, "{scale}");
        }
    }
}
