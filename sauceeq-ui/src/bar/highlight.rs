//! The pointed-at highlight's clock:
//! which bar items are lit and how far, as pure state, one entry per item.
//!
//! - **One clock, from the frames.** The bars note the item the pointer is on at each event
//!   ([`Clock::point`]); time comes only from the `RedrawRequested` instants they are given
//!   ([`Clock::frame`]). A change is stamped by the first frame after it, at α as it stood (α 0 for
//!   an arrival), so a first frame never shows a highlight.
//! - **Closed form** (review condition A-1): each entry keeps its phase's start instant and α is
//!   computed from it — arriving α = from + (now − at) / [`IN`]; left, α held at its level for
//!   [`HOLD`] from the stamp, then level − (now − (since + [`HOLD`])) / [`OUT`] — clamped to
//!   0 … 1, never accumulated, so frame jitter and late wake-ups change no value.
//! - **A return** during the hold or the fade arrives again from the α reached (no jump; DESIGN.5
//!   Questions 1, as built); a second item arriving while the first fades is a second entry.
//! - **Rest is idle**: an entry faded to α 0 (or left at α 0) is freed; with no entry live
//!   [`Clock::wake`] asks for nothing.
//! - **Bounded**: [`CAPACITY`] entries, no allocation; a key beyond it is dropped.

use std::time::{Duration, Instant};

use super::layout::{Content, ITEMS};

/// The fade-in, linear ("≈ 0.10 s"). Provisional, to be measured.
pub const IN: Duration = Duration::from_millis(100);
/// How long a left item keeps its α before fading ("≈ 0.20 s hold"). Provisional.
pub const HOLD: Duration = Duration::from_millis(200);
/// The fade-out from full, linear ("≈ 0.20 s"). Provisional.
pub const OUT: Duration = Duration::from_millis(200);
const _: () = assert!(IN.as_millis() == 100 && HOLD.as_millis() == 200 && OUT.as_millis() == 200);

/// INFERRED: while a left press is held, an item other than the one that press
/// began on lights (a display drag crossing the bar, a press on one item dragged onto another).
/// Read at one site (`Bars::pointed`).
pub const LIGHT_UNDER_FOREIGN_PRESS: bool = false;
const _: () = assert!(!LIGHT_UNDER_FOREIGN_PRESS);

/// INFERRED: items light while a layer is open that consumes the press outside
/// it (a band panel's shape or slope menu, the typed-entry field: `BarLook::covered`). Read at one
/// site (`Bars::pointed`).
pub const LIGHT_UNDER_COVER: bool = false;
const _: () = assert!(!LIGHT_UNDER_COVER);

/// Entries the clock holds: every item of the larger layout plus the grip (checked against
/// the product's table here and the second layout's beside its table, the overflow by
/// `capacity_both_layouts`).
pub const CAPACITY: usize = 24;
const _: () = assert!(ITEMS.len() < CAPACITY);

/// One fixed frame instant for the test shells (review condition A-11: a harness line, never an
/// expected value): their frames all come at it, so no highlight moves from one to the next.
#[cfg(test)]
pub fn fixed_instant() -> Instant {
    static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *T0.get_or_init(Instant::now)
}

/// What an entry is doing.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    /// Pointed at: α rises from `from`, starting at `at` (`None` until a frame stamps it).
    Arrive { from: f32, at: Option<Instant> },
    /// Pointed at, full.
    On,
    /// No longer pointed at: α `level` held for [`HOLD`] from `since` (`None` until a frame
    /// stamps it), then falling over [`OUT`].
    Leave { level: f32, since: Option<Instant> },
}

/// One item's highlight: its key, α as of the last frame and its phase.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Entry {
    key: Content,
    alpha: f32,
    phase: Phase,
}

/// What the clock needs next ([`Clock::wake`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wake {
    /// Nothing: every entry is full or none is live.
    Idle,
    /// The next frame: a change to stamp, an arrival or a fade running.
    NextFrame,
    /// A frame at this instant: the earliest hold's end (only holds running).
    At(Instant),
}

/// The highlights' clock: up to [`CAPACITY`] entries and the last frame's instant.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Clock {
    entries: [Option<Entry>; CAPACITY],
    last: Option<Instant>,
}

impl Clock {
    /// Notes that the pointer is on `key` (`None`: on no item, off the window, or levitated by a
    /// layer above): it arrives (again, from its α, if it was left); every other live entry
    /// leaves, holding its α. α itself moves only on [`Clock::frame`].
    pub fn point(&mut self, key: Option<Content>) {
        self.point_keeping(key, |_| false);
    }

    /// [`Clock::point`], keeping every entry whose key is `open` as it stands: an item drawn open
    /// shows no highlight, so it neither leaves nor holds while open (review C2).
    pub fn point_keeping(&mut self, key: Option<Content>, open: impl Fn(Content) -> bool) {
        for slot in &mut self.entries {
            let Some(e) = slot else { continue };
            if open(e.key) {
                continue;
            }
            let here = Some(e.key) == key;
            match e.phase {
                Phase::Leave { .. } if here => {
                    e.phase = Phase::Arrive {
                        from: e.alpha,
                        at: None,
                    };
                }
                Phase::Arrive { .. } | Phase::On if !here => {
                    if e.alpha <= 0.0 {
                        // Nothing was drawn yet: nothing to hold.
                        *slot = None;
                    } else {
                        e.phase = Phase::Leave {
                            level: e.alpha,
                            since: None,
                        };
                    }
                }
                _ => {}
            }
        }
        let Some(key) = key else { return };
        if self.entries.iter().flatten().any(|e| e.key == key) {
            return;
        }
        // Beyond the capacity the key is dropped: no panic, no allocation.
        if let Some(free) = self.entries.iter_mut().find(|s| s.is_none()) {
            *free = Some(Entry {
                key,
                alpha: 0.0,
                phase: Phase::Arrive {
                    from: 0.0,
                    at: None,
                },
            });
        }
    }

    /// Advances every entry to the frame at `now`: a noted change is stamped at `now` (α as it
    /// stood), arrivals and fades are computed in closed form from their start, an arrival at
    /// α 1 is full, a fade at α 0 is freed.
    pub fn frame(&mut self, now: Instant) {
        let since = |start: Instant| now.saturating_duration_since(start);
        // A ratio of two `Duration`s: exactly 1 at the phase's full length.
        let share = |d: Duration, of: Duration| d.as_secs_f32() / of.as_secs_f32();
        for slot in &mut self.entries {
            let Some(e) = slot else { continue };
            match e.phase {
                Phase::Arrive { from, at: None } => {
                    e.phase = Phase::Arrive {
                        from,
                        at: Some(now),
                    };
                    e.alpha = from;
                }
                Phase::Arrive { from, at: Some(at) } => {
                    e.alpha = (from + share(since(at), IN)).clamp(0.0, 1.0);
                    if e.alpha >= 1.0 - f32::EPSILON {
                        (e.alpha, e.phase) = (1.0, Phase::On);
                    }
                }
                Phase::On => e.alpha = 1.0,
                Phase::Leave { level, since: None } => {
                    e.phase = Phase::Leave {
                        level,
                        since: Some(now),
                    };
                    e.alpha = level;
                }
                Phase::Leave {
                    level,
                    since: Some(start),
                } => {
                    let fading = since(start).saturating_sub(HOLD);
                    e.alpha = (level - share(fading, OUT)).clamp(0.0, 1.0);
                    if e.alpha <= f32::EPSILON {
                        *slot = None;
                    }
                }
            }
        }
        self.last = Some(now);
    }

    /// Frees `key`'s entry at once: an item that closed with the pointer elsewhere showed nothing
    /// to hold (review C2).
    pub fn free(&mut self, key: Content) {
        for slot in &mut self.entries {
            if slot.is_some_and(|e| e.key == key) {
                *slot = None;
            }
        }
    }

    /// The frame the clock needs after any event: the next one while a change is unstamped,
    /// an item arrives or a fade runs; else one at the earliest hold's end while a hold runs; else
    /// none.
    #[must_use]
    pub fn wake(&self) -> Wake {
        let mut at: Option<Instant> = None;
        for e in self.entries.iter().flatten() {
            match e.phase {
                Phase::On => {}
                Phase::Arrive { .. } | Phase::Leave { since: None, .. } => return Wake::NextFrame,
                Phase::Leave {
                    since: Some(since), ..
                } => match (since.checked_add(HOLD), self.last) {
                    (Some(end), Some(last)) if last < end => {
                        at = Some(at.map_or(end, |a| a.min(end)));
                    }
                    _ => return Wake::NextFrame,
                },
            }
        }
        at.map_or(Wake::Idle, Wake::At)
    }

    /// `key`'s α as of the last frame (0 with no entry).
    #[must_use]
    pub fn alpha(&self, key: Content) -> f32 {
        self.entries
            .iter()
            .flatten()
            .find(|e| e.key == key)
            .map_or(0.0, |e| e.alpha)
    }

    /// Every live entry's key and α as of the last frame, in entry order.
    pub fn lit(&self) -> impl Iterator<Item = (Content, f32)> + '_ {
        self.entries.iter().flatten().map(|e| (e.key, e.alpha))
    }
}

/// The highlights a frame draws: per block the α left after the
/// skip rules (dim, pressed, open → none), in [`Clock`]'s entry order. Part
/// of the bars' cache key, so it changes only when the pixels do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Highlights {
    entries: [Option<(Content, f32)>; CAPACITY],
}

impl Highlights {
    /// No highlight (the reference layout, a scene that shows none).
    pub const NONE: Highlights = Highlights {
        entries: [None; CAPACITY],
    };

    /// `lit`'s entries with α above 0 (the first [`CAPACITY`]).
    pub fn from_lit(lit: impl IntoIterator<Item = (Content, f32)>) -> Self {
        let mut h = Self::NONE;
        let shown = lit.into_iter().filter(|&(_, a)| a > 0.0);
        for (slot, entry) in h.entries.iter_mut().zip(shown) {
            *slot = Some(entry);
        }
        h
    }

    /// The α of the first entry `matches` accepts (0 with none).
    pub fn alpha(&self, matches: impl Fn(Content) -> bool) -> f32 {
        self.entries
            .iter()
            .flatten()
            .find(|&&(k, _)| matches(k))
            .map_or(0.0, |&(_, a)| a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bar::layout::{HELP, Icon};

    const UNDO: Content = Content::Icon(Icon::Undo);
    const REDO: Content = Content::Icon(Icon::Redo);
    const EPS: f32 = 1e-5;

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    fn close(got: f32, want: f32, what: &str) {
        assert!((got - want).abs() < EPS, "{what}: α {got}, want {want}");
    }

    /// Pointed at from `t0` (its first frame stamps it), frames every `step` ms to `to` ms.
    fn run(c: &mut Clock, t0: Instant, from: u64, to: u64, step: u64) {
        let mut t = from;
        while t <= to {
            c.frame(ms(t0, t));
            t += step;
        }
    }

    /// At the provisional times: α 0 on the stamping frame, 0.5 at 50 ms, full at 100 ms
    /// (and on); left at 300 ms: α 1 held to 500 ms (the hold's end), 0.5 at 600 ms, freed at
    /// 700 ms.
    #[test]
    fn arrive_hold_fade() {
        let t0 = Instant::now();
        let mut c = Clock::default();
        c.point(Some(UNDO));
        assert_eq!(c.wake(), Wake::NextFrame, "a change to stamp");
        c.frame(t0);
        close(c.alpha(UNDO), 0.0, "the stamping frame");
        c.frame(ms(t0, 50));
        close(c.alpha(UNDO), 0.5, "50 ms");
        c.frame(ms(t0, 100));
        close(c.alpha(UNDO), 1.0, "100 ms");
        assert_eq!(c.wake(), Wake::Idle, "full: no frame asked");
        c.frame(ms(t0, 300));
        close(c.alpha(UNDO), 1.0, "resting");
        c.point(None);
        assert_eq!(c.wake(), Wake::NextFrame, "the leave to stamp");
        c.frame(ms(t0, 300));
        assert_eq!(c.wake(), Wake::At(ms(t0, 500)), "only a hold: its end");
        c.frame(ms(t0, 499));
        close(c.alpha(UNDO), 1.0, "held at 199 ms");
        c.frame(ms(t0, 500));
        close(c.alpha(UNDO), 1.0, "the hold's end");
        assert_eq!(c.wake(), Wake::NextFrame, "fading");
        c.frame(ms(t0, 600));
        close(c.alpha(UNDO), 0.5, "half the fade");
        c.frame(ms(t0, 700));
        close(c.alpha(UNDO), 0.0, "faded");
        assert_eq!(c.lit().count(), 0, "freed");
    }

    /// A return during the hold arrives again from α 1: full at once, nothing faded.
    #[test]
    fn return_during_hold() {
        let t0 = Instant::now();
        let mut c = Clock::default();
        c.point(Some(UNDO));
        run(&mut c, t0, 0, 100, 10);
        c.point(None);
        c.frame(ms(t0, 120));
        c.frame(ms(t0, 200));
        close(c.alpha(UNDO), 1.0, "holding");
        c.point(Some(UNDO));
        c.frame(ms(t0, 210));
        close(c.alpha(UNDO), 1.0, "back: from α 1");
        c.frame(ms(t0, 400));
        close(c.alpha(UNDO), 1.0, "on, past the old hold's end");
        assert_eq!(c.wake(), Wake::Idle);
    }

    /// A return during the fade resumes from the α reached (no jump either way).
    #[test]
    fn return_during_fade() {
        let t0 = Instant::now();
        let mut c = Clock::default();
        c.point(Some(UNDO));
        run(&mut c, t0, 0, 100, 10);
        c.point(None);
        c.frame(ms(t0, 100));
        c.frame(ms(t0, 350));
        close(c.alpha(UNDO), 0.75, "a quarter faded");
        c.point(Some(UNDO));
        c.frame(ms(t0, 360));
        close(c.alpha(UNDO), 0.75, "stamped where it was");
        c.frame(ms(t0, 370));
        close(c.alpha(UNDO), 0.85, "rising at IN's rate");
        c.frame(ms(t0, 385));
        close(c.alpha(UNDO), 1.0, "full after 0.25 × IN");
    }

    /// A second item arriving while the first fades: two entries, A falling while B rises.
    #[test]
    fn second_item_while_first_fades() {
        let t0 = Instant::now();
        let mut c = Clock::default();
        c.point(Some(UNDO));
        run(&mut c, t0, 0, 100, 10);
        c.point(Some(REDO));
        c.frame(ms(t0, 100));
        c.frame(ms(t0, 350));
        close(c.alpha(UNDO), 0.75, "A fading");
        close(c.alpha(REDO), 1.0, "B full");
        assert_eq!(c.lit().count(), 2);
        c.frame(ms(t0, 450));
        close(c.alpha(UNDO), 0.25, "A still fading");
        c.frame(ms(t0, 500));
        assert_eq!(c.lit().collect::<Vec<_>>(), vec![(REDO, 1.0)]);
    }

    /// The pointer leaving the window (`CursorLeft`: no item) holds and fades as any leave.
    #[test]
    fn cursor_left() {
        let t0 = Instant::now();
        let mut c = Clock::default();
        c.point(Some(HELP));
        run(&mut c, t0, 0, 100, 50);
        c.point(None);
        c.frame(ms(t0, 100));
        c.frame(ms(t0, 300));
        close(c.alpha(HELP), 1.0, "held 0.20 s");
        c.frame(ms(t0, 400));
        close(c.alpha(HELP), 0.5, "fading");
        c.frame(ms(t0, 500));
        assert_eq!(c.lit().count(), 0);
    }

    /// A cursor levitated by a layer above has no position: the bars note no item, a leave.
    #[test]
    fn levitated_counts_as_left() {
        let cursor = iced::mouse::Cursor::Levitating(iced::Point::new(140.0, 12.0));
        assert_eq!(cursor.position(), None, "no position for the layers below");
        let t0 = Instant::now();
        let mut c = Clock::default();
        c.point(Some(UNDO));
        run(&mut c, t0, 0, 100, 50);
        c.point(cursor.position().map(|_| UNDO));
        assert_eq!(c.wake(), Wake::NextFrame, "a leave to stamp");
        c.frame(ms(t0, 100));
        assert_eq!(c.wake(), Wake::At(ms(t0, 300)), "holding");
    }

    /// Rest is idle: the fade's last frame frees the entry and asks for nothing; a further frame
    /// and a point at no item ask for nothing; a full item asks for nothing either.
    #[test]
    fn frames_stop() {
        let t0 = Instant::now();
        let mut c = Clock::default();
        assert_eq!(c.wake(), Wake::Idle, "fresh");
        c.point(Some(UNDO));
        run(&mut c, t0, 0, 100, 25);
        assert_eq!(c.wake(), Wake::Idle, "full");
        c.point(Some(UNDO));
        assert_eq!(c.wake(), Wake::Idle, "a move on the same item");
        c.point(None);
        c.frame(ms(t0, 100));
        c.frame(ms(t0, 300));
        assert_eq!(c.wake(), Wake::NextFrame, "fading");
        c.frame(ms(t0, 500));
        assert_eq!(c.wake(), Wake::Idle, "the fade's last frame");
        c.frame(ms(t0, 516));
        assert_eq!(c.wake(), Wake::Idle, "a further frame");
        c.point(None);
        assert_eq!(c.wake(), Wake::Idle, "a move on no item");
        // An arrival left before any frame drew it is freed at once.
        c.point(Some(REDO));
        c.point(None);
        assert_eq!((c.wake(), c.lit().count()), (Wake::Idle, 0));
    }

    /// Closed form: frames at irregular instants give the α regular frames give at 0.10 s
    /// (full), 0.30 s (the hold's end after a leave at 0.10 s) and 0.50 s (faded).
    #[test]
    fn exact_times_under_jitter() {
        let t0 = Instant::now();
        let alphas = |frames: &[u64]| {
            let mut c = Clock::default();
            c.point(Some(UNDO));
            c.frame(t0);
            let mut out = Vec::new();
            for &f in frames {
                c.frame(ms(t0, f));
                if f == 100 {
                    out.push(c.alpha(UNDO));
                    c.point(None);
                    c.frame(ms(t0, 100));
                }
                if f == 300 || f == 500 {
                    out.push(c.alpha(UNDO));
                }
            }
            out
        };
        // 60 fps (16 or 17 ms apart), 100, 300 and 500 among them.
        let regular: Vec<u64> = (1..=30).map(|k| k * 50 / 3).collect();
        let jitter = [3, 41, 42, 97, 100, 133, 260, 299, 300, 301, 377, 498, 500];
        assert_eq!(alphas(&regular), vec![1.0, 1.0, 0.0]);
        assert_eq!(alphas(&jitter), vec![1.0, 1.0, 0.0]);
    }

    /// Room for every item of either layout plus the grip (checked at compile time beside
    /// [`CAPACITY`]); a key beyond it is dropped, no panic.
    #[test]
    fn capacity_both_layouts() {
        const NAMES: [&str; CAPACITY + 1] = [
            "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q",
            "r", "s", "t", "u", "v", "w", "x", "y",
        ];
        let mut c = Clock::default();
        let t0 = Instant::now();
        for name in NAMES {
            c.point(Some(Content::Text(name)));
            c.frame(t0);
            c.frame(ms(t0, 50));
        }
        assert_eq!(c.lit().count(), CAPACITY, "the extra key dropped, no panic");
    }

    /// The drawn set keeps only α above 0, in entry order.
    #[test]
    fn highlights_keep_the_lit_entries() {
        let h = Highlights::from_lit([(UNDO, 0.0), (REDO, 0.5), (HELP, 1.0)]);
        assert_eq!(h.alpha(|k| k == UNDO), 0.0);
        assert_eq!(h.alpha(|k| k == REDO), 0.5);
        assert_eq!(h.alpha(|k| k == HELP), 1.0);
        assert_eq!(Highlights::from_lit([]), Highlights::NONE);
    }
}
