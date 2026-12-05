//! The kept UI settings, one holder per host process.
//! The light / dark mode is its first field, the analyzer's colour style its second. A later kept setting
//! (one value per user on this computer, never in a session or a preset) joins as one more field
//! of [`Kept`] and [`Seen`] (and of [`super::Settings`]), one more line in [`Kept::first`],
//! [`Kept::write_changed`], [`Seen::of`], [`Seen::wrote_changed`] and [`KeptHolder::open`], and a
//! getter and setter here — not a second holder. A change writes only the field it changed, so it
//! never puts back an older value of another field that a second process wrote since.
//!
//! - **One holder per process** ([`KeptHolder::process`]): the plug-in's editor hands it to each
//!   app it builds, beside `BandClipboard::process()`; every window applies its values in its own
//!   `view`. Tests and scenes never touch it: `SauceApp::new` and `SauceApp::with_mode` hold one
//!   of their own app's ([`KeptHolder::private`]), and a test that needs the file builds one on a
//!   folder of its own ([`KeptHolder::on_file`]).
//! - **Kept per user on this computer** in the settings file ([`super::Settings`]), outside the
//!   host's project and every preset: read when an editor opens ([`KeptHolder::open`]), on the
//!   editor's UI thread, and written on each change ([`KeptHolder::set_mode`],
//!   [`KeptHolder::set_analyzer_colours`]).
//! - **At the first opening in a process** each field takes its kept value, or its default with
//!   none kept or none readable (the mode: dark; the colour style: Two-tone); nothing is shown, nothing fails. **At a
//!   later opening** a field takes its kept value only if another process changed it since this
//!   holder last read or wrote it; otherwise the process's value stays.
//! - **A write that fails** (L-a) changes nothing on disk ([`super::SettingsFile::
//!   update`]: a temporary file renamed over the old one): the open windows keep the new value,
//!   the older value stays whole on disk, and a later process opens in it.
//! - **Open windows follow** on their next frame: every change calls each waker registered on the
//!   holder ([`KeptHolder::on_change`]; the plug-in editor's: its poll notifier, which becomes a
//!   message, an update and a redraw of an idle window).
//!
//! **Threads.** Every window of a process has its own UI thread on Linux, so the holder is
//! `Send + Sync`: its state is a `Mutex` held only to copy or assign a few bytes, and the wakers
//! sit in a second. The file's read and write hold the settings file's write lock
//! ([`SettingsFile::locked`]: the folder's lock, which other processes' writers take too, then
//! the folder's process lock every writer of the file in this process shares — the window
//! defaults' too), taken never while the state is locked. **Lock order:** the write lock → the state; never the reverse; the wakers' lock is
//! never held with another and the wakers run outside every lock. The audio thread never touches
//! it.

use std::fmt;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use super::{Settings, SettingsFile};
use crate::graph::draw::analyzer::AnalyzerStyle;
use crate::theme::Mode;

/// The mode with none kept (dark is the default).
pub const DEFAULT_MODE: Mode = Mode::Dark;

/// The analyzer's colour style with none kept (Two-tone is the default).
pub const DEFAULT_ANALYZER_COLOURS: AnalyzerStyle = AnalyzerStyle::TwoTone;

/// The file's name of `mode`.
#[must_use]
pub const fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Dark => "dark",
        Mode::Light => "light",
    }
}

/// The mode the file's `name` stands for; `None` for any other text (read as none kept).
#[must_use]
pub fn mode_from_name(name: &str) -> Option<Mode> {
    match name {
        "dark" => Some(Mode::Dark),
        "light" => Some(Mode::Light),
        _ => None,
    }
}

/// The file's name of the analyzer colour style `style`.
#[must_use]
pub const fn analyzer_colours_name(style: AnalyzerStyle) -> &'static str {
    match style {
        AnalyzerStyle::Grey => "grey",
        AnalyzerStyle::TwoTone => "two-tone",
        AnalyzerStyle::Prism => "prism",
        AnalyzerStyle::Heat => "heat",
    }
}

/// The analyzer colour style the file's `name` stands for; `None` for any other text (read as
/// none kept).
#[must_use]
pub fn analyzer_colours_from_name(name: &str) -> Option<AnalyzerStyle> {
    match name {
        "grey" => Some(AnalyzerStyle::Grey),
        "two-tone" => Some(AnalyzerStyle::TwoTone),
        "prism" => Some(AnalyzerStyle::Prism),
        "heat" => Some(AnalyzerStyle::Heat),
        _ => None,
    }
}

/// The kept settings' values in force: one field per kept setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept {
    /// The colour mode every window on the holder applies.
    pub mode: Mode,
    /// The colour style every window on the holder draws the spectrum in.
    pub analyzer_colours: AnalyzerStyle,
}

impl Kept {
    /// Every field at its default: a holder before its first opening.
    pub const DEFAULT: Kept = Kept {
        mode: DEFAULT_MODE,
        analyzer_colours: DEFAULT_ANALYZER_COLOURS,
    };

    /// The values of a first opening: each kept value in `read`, else the field's default.
    fn first(read: &Settings) -> Kept {
        Kept {
            mode: read.mode.unwrap_or(DEFAULT_MODE),
            analyzer_colours: read.analyzer_colours.unwrap_or(DEFAULT_ANALYZER_COLOURS),
        }
    }

    /// The fields that differ from `before` into `settings`; every other field keeps what the
    /// file holds (another process may have written it since this holder read it).
    fn write_changed(self, before: Kept, settings: &mut Settings) {
        if self.mode != before.mode {
            settings.mode = Some(self.mode);
        }
        if self.analyzer_colours != before.analyzer_colours {
            settings.analyzer_colours = Some(self.analyzer_colours);
        }
    }
}

/// Per field: the kept value this holder last read or wrote successfully (`None`: none kept).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Seen {
    mode: Option<Mode>,
    analyzer_colours: Option<AnalyzerStyle>,
}

impl Seen {
    /// What a read found.
    fn of(read: &Settings) -> Seen {
        Seen {
            mode: read.mode,
            analyzer_colours: read.analyzer_colours,
        }
    }

    /// What a successful [`Kept::write_changed`] of `values` over `before` left on disk: the
    /// changed fields; the others as this holder last saw them.
    fn wrote_changed(&mut self, values: Kept, before: Kept) {
        if values.mode != before.mode {
            self.mode = Some(values.mode);
        }
        if values.analyzer_colours != before.analyzer_colours {
            self.analyzer_colours = Some(values.analyzer_colours);
        }
    }
}

/// A later opening's rule for one field: take `kept` only if it is a value and differs from what
/// this holder last saw.
fn follow<T: Copy + PartialEq>(value: &mut T, seen: &mut Option<T>, kept: Option<T>) {
    if let Some(other) = kept
        && kept != *seen
    {
        *value = other;
        *seen = kept;
    }
}

/// A window's wake: called on the thread that changed a value; it must only signal its window
/// (it must not lock the holder).
type Waker = Arc<dyn Fn() + Send + Sync>;

/// A handle to a holder of the kept settings; its clones share the holder (module docs).
#[derive(Clone)]
pub struct KeptHolder {
    inner: Arc<Inner>,
}

struct Inner {
    /// The settings file the values are kept in; `None`: nothing is read or written.
    file: Option<SettingsFile>,
    state: Mutex<State>,
    wakers: Mutex<Vec<(u64, Waker)>>,
    next_waker: AtomicU64,
}

#[derive(Clone, Copy, Debug)]
struct State {
    values: Kept,
    /// Whether an opening has read the file (or a change has chosen) yet.
    opened: bool,
    seen: Seen,
}

impl KeptHolder {
    /// The process's holder (the plug-in editor's), on the user's settings file
    /// ([`SettingsFile::user`], resolved at the first call).
    #[must_use]
    pub fn process() -> Self {
        static HOLDER: OnceLock<KeptHolder> = OnceLock::new();
        HOLDER
            .get_or_init(|| KeptHolder::on_file(SettingsFile::user()))
            .clone()
    }

    /// A holder of its own holding `values` that reads and writes no file (`SauceApp::new`,
    /// `SauceApp::with_mode`: tests and scenes).
    #[must_use]
    pub fn private(values: Kept) -> Self {
        Self::build(
            None,
            State {
                values,
                opened: true,
                seen: Seen::default(),
            },
        )
    }

    /// A fresh holder on `file`, not opened yet: [`Kept::DEFAULT`] until [`Self::open`] reads the
    /// file.
    #[must_use]
    pub fn on_file(file: Option<SettingsFile>) -> Self {
        Self::build(
            file,
            State {
                values: Kept::DEFAULT,
                opened: false,
                seen: Seen::default(),
            },
        )
    }

    fn build(file: Option<SettingsFile>, state: State) -> Self {
        Self {
            inner: Arc::new(Inner {
                file,
                state: Mutex::new(state),
                wakers: Mutex::new(Vec::new()),
                next_waker: AtomicU64::new(0),
            }),
        }
    }

    /// The values every window on the holder applies now.
    #[must_use]
    pub fn values(&self) -> Kept {
        lock(&self.inner.state).values
    }

    /// The colour mode every window on the holder applies now.
    #[must_use]
    pub fn mode(&self) -> Mode {
        self.values().mode
    }

    /// The colour style every window on the holder draws the spectrum in now.
    #[must_use]
    pub fn analyzer_colours(&self) -> AnalyzerStyle {
        self.values().analyzer_colours
    }

    /// The read when an editor opens (module docs: the first opening takes each kept value or
    /// its default; a later one a kept value only if another process changed it). Returns the
    /// values the new window opens with. A change wakes the windows already open. Runs on the
    /// calling (editor UI) thread; never fails.
    pub fn open(&self) -> Kept {
        let Some(file) = &self.inner.file else {
            return self.values();
        };
        // The write lock is held through the state update (lock order write lock → state, as in
        // `change`): a flip on another window cannot write and record what it saw between this
        // read and its use, which would apply a stale read over the flip.
        let (values, changed) = {
            let locked = file.locked(false);
            let read = locked.read();
            let mut state = lock(&self.inner.state);
            let before = state.values;
            if state.opened {
                let State { values, seen, .. } = &mut *state;
                follow(&mut values.mode, &mut seen.mode, read.mode);
                follow(
                    &mut values.analyzer_colours,
                    &mut seen.analyzer_colours,
                    read.analyzer_colours,
                );
            } else {
                state.opened = true;
                state.values = Kept::first(&read);
                state.seen = Seen::of(&read);
            }
            (state.values, state.values != before)
        };
        if changed {
            self.wake();
        }
        values
    }

    /// The flip (the one mode-change point's work, `SauceApp::set_mode`): the holder takes
    /// `mode`, every window on it is woken, then the file is written. A `mode` already held
    /// changes nothing.
    ///
    /// # Errors
    /// The file-system error of the write. The holder and the open windows keep `mode`; the file
    /// on disk is as it was (module docs, L-a).
    pub fn set_mode(&self, mode: Mode) -> io::Result<()> {
        self.change(|values| values.mode = mode)
    }

    /// The analyzer colours list's choice (`SauceApp`'s one point that changes the style): the
    /// holder takes `style`, every window on it is woken, then the file is written, as
    /// [`Self::set_mode`]. A `style` already held changes nothing.
    ///
    /// # Errors
    /// The file-system error of the write. The holder and the open windows keep `style`; the
    /// file on disk is as it was (module docs, L-a).
    pub fn set_analyzer_colours(&self, style: AnalyzerStyle) -> io::Result<()> {
        self.change(|values| values.analyzer_colours = style)
    }

    /// Applies `edit` to the values; on a change wakes every window, then writes the file.
    fn change(&self, edit: impl FnOnce(&mut Kept)) -> io::Result<()> {
        let before;
        {
            let mut state = lock(&self.inner.state);
            before = state.values;
            edit(&mut state.values);
            if state.values == before {
                return Ok(());
            }
            state.opened = true;
        }
        self.wake();
        let Some(file) = &self.inner.file else {
            return Ok(());
        };
        let locked = file.locked(true);
        // The holder's values now, not the edit's: a change on another window that wrote first
        // and a change that waited here both leave the file at the newest values.
        let current = self.values();
        locked.update(|settings| current.write_changed(before, settings))?;
        lock(&self.inner.state).seen.wrote_changed(current, before);
        Ok(())
    }

    /// Registers `wake`, called on every change of the holder's values until the returned guard
    /// drops (the plug-in editor: one per open window).
    #[must_use = "the waker is removed when the guard drops"]
    pub fn on_change(&self, wake: impl Fn() + Send + Sync + 'static) -> KeptWake {
        let id = self.inner.next_waker.fetch_add(1, Ordering::Relaxed);
        lock(&self.inner.wakers).push((id, Arc::new(wake)));
        KeptWake {
            inner: Arc::clone(&self.inner),
            id,
        }
    }

    /// Whether `other` is a handle to the same holder (tests only).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn shares(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }

    /// Calls every registered waker, outside the wakers' lock.
    fn wake(&self) {
        let wakers: Vec<Waker> = lock(&self.inner.wakers)
            .iter()
            .map(|(_, wake)| Arc::clone(wake))
            .collect();
        for wake in wakers {
            wake();
        }
    }
}

impl fmt::Debug for KeptHolder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeptHolder")
            .field("file", &self.inner.file)
            .field("state", &*lock(&self.inner.state))
            .finish_non_exhaustive()
    }
}

/// A registered waker ([`KeptHolder::on_change`]); dropping it removes the waker.
pub struct KeptWake {
    inner: Arc<Inner>,
    id: u64,
}

impl fmt::Debug for KeptWake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeptWake").field("id", &self.id).finish()
    }
}

impl Drop for KeptWake {
    fn drop(&mut self) {
        lock(&self.inner.wakers).retain(|(id, _)| *id != self.id);
    }
}

/// `mutex`, locked. Nothing run while one of the holder's locks is held can panic (a copy, an
/// assignment, a file read or write that returns its errors), so a poisoned lock is taken as is.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
pub(crate) mod tests;
