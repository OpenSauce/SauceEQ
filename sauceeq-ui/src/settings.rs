//! The machine's own settings, one set for every instance (the
//! new-instance defaults per system scale): one small file, `settings.json`, in the preset store's
//! folder — `$XDG_CONFIG_HOME/sauceeq/`, else `$HOME/.config/sauceeq/`
//! (`crate::preset::store::user_dir`'s rule).
//!
//! ```json
//! {
//!   "analyzer_colours": "prism",
//!   "format": 1,
//!   "mode": "light",
//!   "window": { "100": { "height": 800.0, "scaling": 150, "width": 1400.0 } }
//! }
//! ```
//!
//! - **One format, one field per value** ([`Settings`]): the window's new-instance defaults
//!   ([`crate::window::WindowFile`]) and the kept UI settings ([`kept`]: the light /
//!   dark mode, the analyzer's colour style), each
//!   read in [`Settings::parse`] and written in [`Settings::to_text`] — not a second file. Every write is a read-modify-write of the whole
//!   file ([`SettingsFile::update`]), so one value's write keeps the others.
//! - **Reading never fails and never blocks** ([`SettingsFile::read`]):
//!   only a regular file is opened (a FIFO there would hang the host's GUI thread),
//!   at most [`MAX_BYTES`] are read, and anything that does not parse — a missing folder, a
//!   corrupt or oversized file, a `format` other than the integer 1 — reads as the defaults.
//!   Nothing is shown to the user.
//! - **Writing never leaves a torn file** ([`SettingsFile::update`]): the text goes to a temporary
//!   file in the folder whose name is unique per process *and* per write (the pid alone is not:
//!   a host runs every instance in one process), then is renamed over `settings.json`. Two
//!   writers: the file stays whole. An unwritable folder (a sandboxed host, a read-only disk) is
//!   an error the caller drops: the defaults stay in use.
//! - **One writer at a time** ([`SettingsFile::update`], [`Locked`]): every
//!   read-modify-write holds, from its read through its rename, (1) an advisory lock on the
//!   folder itself (`flock` of the open directory: every other writer waits for it, in this
//!   process or another; no side file, so the folder holds only `settings.json`), then (2) the
//!   process lock of that folder — every window and every [`SettingsFile`] value of the process
//!   on the same folder shares it. So one writer's field is never lost to another's write that
//!   read the file before it. The folder lock is tried for at most [`LOCK_WAIT`]; when it cannot
//!   be taken (a file system without locks, a folder not there yet, a process that holds it
//!   longer) the write goes ahead without it, as before this lock — still alone in its process
//!   by (2): it never fails and never waits without bound because of the lock. Readers
//!   ([`SettingsFile::read`]) take no lock: the rename makes every read a whole file.
//! - **Lock order:** the folder lock → the process lock → the kept holder's state ([`kept`]);
//!   nothing is locked in the reverse order, the process lock is never held while the folder
//!   lock is waited for, and the `change` given to an update takes no lock.
//!
//! The file I/O runs on the calling thread: the plug-in's editor (its GUI and window threads),
//! never the audio thread. A writer waits at most [`LOCK_WAIT`] for the folder lock, then for the
//! writes ahead of it in the process that went ahead without it (each one read, write, `fsync`
//! and rename).

use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use crate::graph::draw::analyzer::AnalyzerStyle;
use crate::theme::Mode;
use crate::window::WindowFile;

pub mod kept;
pub use kept::{Kept, KeptHolder, KeptWake};

/// The file's name in the folder.
pub const FILE_NAME: &str = "settings.json";
/// The most bytes read: a file larger than this is not one this version wrote (a few hundred
/// bytes per system scale) and reads as the defaults.
pub const MAX_BYTES: u64 = 64 * 1024;
/// The longest a writer waits for another process's lock on the folder before it writes without
/// it (module docs "One writer at a time"): far above one small write's `fsync`, short enough for
/// a UI thread.
pub const LOCK_WAIT: Duration = Duration::from_millis(200);
/// How often the folder lock is tried while another process holds it.
const LOCK_POLL: Duration = Duration::from_millis(2);
/// The file's format.
const FORMAT: u64 = 1;
/// The field names.
const FIELD_FORMAT: &str = "format";
/// See [`FIELD_FORMAT`].
const FIELD_WINDOW: &str = "window";
/// See [`FIELD_FORMAT`].
const FIELD_MODE: &str = "mode";
/// See [`FIELD_FORMAT`].
const FIELD_ANALYZER_COLOURS: &str = "analyzer_colours";

/// Every setting the machine keeps (module docs: one field per value).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Settings {
    /// The window's new-instance defaults, one entry per system scale.
    pub window: WindowFile,
    /// The kept light / dark mode: `"dark"` or `"light"` in the file; `None` — none
    /// kept — for a missing field or any other value, and then the field is not written.
    pub mode: Option<Mode>,
    /// The kept analyzer colour style: `"grey"`, `"two-tone"`, `"prism"` or `"heat"` in the
    /// file; `None` — none kept — for a missing field or any other value, and then the field is
    /// not written.
    pub analyzer_colours: Option<AnalyzerStyle>,
}

impl Settings {
    /// The settings in `text`. Never fails: text that does not parse as a JSON object, or a
    /// `format` other than the integer 1 (`1.0` included), is the defaults; a missing `format` is
    /// 1; an unknown field is ignored; each value is read by its own rules.
    #[must_use]
    pub fn parse(text: &str) -> Settings {
        let Ok(Value::Object(fields)) = serde_json::from_str::<Value>(text) else {
            return Settings::default();
        };
        let format = fields.get(FIELD_FORMAT).unwrap_or(&Value::Null);
        if !(format.is_null() || format.as_u64() == Some(FORMAT)) {
            return Settings::default();
        }
        Settings {
            window: WindowFile::from_value(fields.get(FIELD_WINDOW).unwrap_or(&Value::Null)),
            mode: fields
                .get(FIELD_MODE)
                .and_then(Value::as_str)
                .and_then(kept::mode_from_name),
            analyzer_colours: fields
                .get(FIELD_ANALYZER_COLOURS)
                .and_then(Value::as_str)
                .and_then(kept::analyzer_colours_from_name),
        }
    }

    /// The file's text: pretty-printed JSON with a final newline, fields in name order, every
    /// number finite.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut fields = Map::new();
        fields.insert(FIELD_FORMAT.to_owned(), Value::from(FORMAT));
        fields.insert(FIELD_WINDOW.to_owned(), self.window.to_value());
        if let Some(mode) = self.mode {
            fields.insert(FIELD_MODE.to_owned(), Value::from(kept::mode_name(mode)));
        }
        if let Some(style) = self.analyzer_colours {
            let name = kept::analyzer_colours_name(style);
            fields.insert(FIELD_ANALYZER_COLOURS.to_owned(), Value::from(name));
        }
        // A `Value` of finite numbers: serialisation cannot fail; an empty string would read
        // back as the defaults, never as wrong settings.
        let mut text = serde_json::to_string_pretty(&Value::Object(fields)).unwrap_or_default();
        text.push('\n');
        text
    }
}

/// `$XDG_CONFIG_HOME/sauceeq` from the two variables' values, else `$HOME/.config/sauceeq` — the
/// folder that holds `presets/` (the same rule, `crate::preset::store::user_dir`). Pure: tests
/// pass values.
#[must_use]
pub fn folder(xdg_config_home: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
    crate::preset::store::user_dir(xdg_config_home, home)?
        .parent()
        .map(Path::to_path_buf)
}

/// The settings file in one folder (module docs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsFile {
    dir: PathBuf,
}

impl SettingsFile {
    /// The user's file: the folder of the user's preset store
    /// (`crate::preset::store::user_dir_of_env`, `%APPDATA%\sauceeq` on Windows); `None` when no
    /// variable gives one: then nothing is read or written.
    #[must_use]
    pub fn user() -> Option<SettingsFile> {
        let presets = crate::preset::store::user_dir_of_env()?;
        presets
            .parent()
            .map(|dir| SettingsFile::in_folder(dir.to_path_buf()))
    }

    /// The file `<dir>/settings.json`. Nothing is created until the first write.
    #[must_use]
    pub fn in_folder(dir: PathBuf) -> SettingsFile {
        SettingsFile { dir }
    }

    /// The file's path.
    #[must_use]
    pub fn path(&self) -> PathBuf {
        self.dir.join(FILE_NAME)
    }

    /// The settings on disk, or the defaults (module docs: never fails, never blocks).
    #[must_use]
    pub fn read(&self) -> Settings {
        read_text(&self.path()).map_or_else(Settings::default, |text| Settings::parse(&text))
    }

    /// Reads the file afresh, applies `change` and writes the result (module docs: a temporary
    /// file, then a rename), creating the folder if needed.
    ///
    /// # Errors
    /// The file-system error of creating the folder, writing or renaming; the file on disk is
    /// then as it was.
    ///
    /// Holds the write lock ([`Self::locked`]) from the read through the rename.
    pub fn update(&self, change: impl FnOnce(&mut Settings)) -> io::Result<()> {
        self.locked(true).update(change)
    }

    /// The write lock (module docs "One writer at a time"): the folder's for at most
    /// [`LOCK_WAIT`] — creating the folder first when `create` (a write; an error is left to the
    /// write to return) — then the folder's process lock. Never fails: without the folder lock
    /// the guard holds the process lock alone. Released when the guard drops.
    pub(crate) fn locked(&self, create: bool) -> Locked<'_> {
        self.locked_within(create, LOCK_WAIT)
    }

    /// [`Self::locked`] with the folder lock tried for at most `wait` (the product always passes
    /// [`LOCK_WAIT`]; a test that must not depend on the machine's load passes a longer one).
    pub(crate) fn locked_within(&self, create: bool, wait: Duration) -> Locked<'_> {
        if create {
            let _ = std::fs::create_dir_all(&self.dir);
        }
        let folder = lock_folder_within(&self.dir, wait);
        Locked {
            file: self,
            _process: ProcessLock::take(&self.dir),
            _folder: folder,
        }
    }

    fn write(&self, text: &str) -> io::Result<()> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        std::fs::create_dir_all(&self.dir)?;
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let temp = self
            .dir
            .join(format!(".{FILE_NAME}.{}.{n}.tmp", std::process::id()));
        let written = write_new(&temp, text).and_then(|()| std::fs::rename(&temp, self.path()));
        if written.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        written
    }
}

/// A held write lock ([`SettingsFile::locked`]); dropping it releases the process lock, then the
/// folder lock (fields drop in order).
pub(crate) struct Locked<'a> {
    file: &'a SettingsFile,
    _process: ProcessLock<'a>,
    /// The open folder holding its `flock`; `None`: not taken (module docs).
    _folder: Option<File>,
}

/// The folders whose process lock a writer of this process holds ([`ProcessLock`]).
static BUSY: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// Signalled whenever a folder leaves [`BUSY`].
static FREED: Condvar = Condvar::new();

/// The process lock of one folder (module docs "One writer at a time", (2)): per folder, so
/// writers of different folders (tests' temp folders) never wait for each other. `BUSY` is held
/// only to look up, add or remove a path; nothing under it can panic, so poisoning is ignored.
struct ProcessLock<'a> {
    dir: &'a Path,
}

impl<'a> ProcessLock<'a> {
    /// Waits until no other writer of this process holds `dir`, then holds it.
    fn take(dir: &'a Path) -> Self {
        let mut busy = BUSY.lock().unwrap_or_else(PoisonError::into_inner);
        while busy.iter().any(|held| held == dir) {
            busy = FREED.wait(busy).unwrap_or_else(PoisonError::into_inner);
        }
        busy.push(dir.to_path_buf());
        ProcessLock { dir }
    }
}

impl Drop for ProcessLock<'_> {
    fn drop(&mut self) {
        let mut busy = BUSY.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(i) = busy.iter().position(|held| held == self.dir) {
            busy.swap_remove(i);
        }
        drop(busy);
        FREED.notify_all();
    }
}

impl Locked<'_> {
    /// The settings on disk, or the defaults ([`SettingsFile::read`]), with no writer between
    /// this read and the guard's drop.
    pub(crate) fn read(&self) -> Settings {
        self.file.read()
    }

    /// [`SettingsFile::update`] under this guard. `change` must take no lock.
    pub(crate) fn update(&self, change: impl FnOnce(&mut Settings)) -> io::Result<()> {
        let mut settings = self.read();
        change(&mut settings);
        self.file.write(&settings.to_text())
    }
}

/// The folder `dir` opened and locked exclusively, tried every [`LOCK_POLL`] for at most
/// [`LOCK_WAIT`]; `None` when it is not a folder (checked before the open, so nothing else is
/// ever opened), cannot be opened or locked, or stays locked.
#[cfg(test)]
fn lock_folder(dir: &Path) -> Option<File> {
    lock_folder_within(dir, LOCK_WAIT)
}

/// [`lock_folder`] with the wait given.
fn lock_folder_within(dir: &Path, wait: Duration) -> Option<File> {
    if !std::fs::metadata(dir).is_ok_and(|m| m.is_dir()) {
        return None;
    }
    let folder = File::open(dir).ok()?;
    let deadline = Instant::now() + wait;
    loop {
        match folder.try_lock() {
            Ok(()) => return Some(folder),
            Err(std::fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(LOCK_POLL);
            }
            Err(_) => return None,
        }
    }
}

/// `text` into a file that must not exist yet (a leftover of the same name is never written
/// through), flushed to disk before the rename makes it the settings.
fn write_new(path: &Path, text: &str) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

/// The text of `path` if it is a regular file (symlinks followed) of at most [`MAX_BYTES`] in
/// UTF-8; `None` otherwise. The type is checked before the open, so a FIFO, a socket or a device
/// is never opened, and again on the open file.
fn read_text(path: &Path) -> Option<String> {
    let regular = |m: &std::fs::Metadata| m.is_file() && m.len() <= MAX_BYTES;
    if !std::fs::metadata(path).is_ok_and(|m| regular(&m)) {
        return None;
    }
    let file = File::open(path).ok()?;
    if !file.metadata().is_ok_and(|m| regular(&m)) {
        return None;
    }
    let mut text = String::new();
    let read = file.take(MAX_BYTES + 1).read_to_string(&mut text).ok()?;
    (read as u64 <= MAX_BYTES).then_some(text)
}

#[cfg(test)]
mod tests;
