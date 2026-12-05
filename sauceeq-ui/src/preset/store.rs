//! [`Store`]: the directory of preset files. One `<name>.json` per
//! preset ([`super::file`]); the default marker is the one-line text file `default-preset` beside
//! the directory. The store creates nothing until the first save. Every call does its file IO on
//! the calling thread: the editor's UI thread (`SauceApp::update`, the editor's construction),
//! never `process`.
//!
//! Two name rules: [`valid_name`], the one rule on every platform a save takes (so a preset
//! folder copies between machines), and the older, wider [`listed_name`] every other call takes
//! (so a file made by hand or by an older version is never hidden). Names equal ignoring case are
//! one preset: a save writes over the existing file under its spelling. Every write goes to a
//! temporary file renamed over its target. Only [`Store::delete`] and [`Store::remove`] remove a
//! preset file; [`Store::rename`] moves one without ever replacing another.

use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::{BUILT_IN, Preset, PresetError, file};

/// Longest preset name, characters (after trimming).
pub const NAME_MAX_CHARS: usize = 64;
/// Longest name a save takes, bytes of UTF-8: with the temporary file's dot, process id, counter
/// and extension it stays under the common 255-byte file-name limit.
pub const NAME_MAX_BYTES: usize = 200;
/// Largest preset file read, bytes (64 KiB; a full 24-band preset is about 5 KB).
pub const PRESET_MAX_BYTES: usize = 64 * 1024;
/// Largest default marker read, bytes (one name and a line end fit many times over).
pub const MARKER_MAX_BYTES: usize = 1024;
/// File name of the default marker, beside the presets directory.
pub const DEFAULT_MARKER: &str = "default-preset";
/// Extension of a preset file.
const EXTENSION: &str = "json";
/// Characters a save's name may not hold besides `/`, `\` and control characters: those Windows
/// file names cannot hold.
const WINDOWS_RESERVED_CHARS: [char; 7] = [':', '*', '?', '"', '<', '>', '|'];
/// Windows device names of three letters; `COM1`–`COM9` and `LPT1`–`LPT9` are matched apart.
const WINDOWS_DEVICES: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];

/// One preset file of [`Listing::entries`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The file's name without `.json`, as spelled on disk.
    pub name: String,
    /// Why the file does not read; `None` for a readable preset.
    pub unreadable: Option<PresetError>,
}

impl Entry {
    /// Whether the entry is shown greyed: it does not read, cannot be picked, and ‹ › skip it.
    #[must_use]
    pub fn is_greyed(&self) -> bool {
        self.unreadable.is_some()
    }
}

/// What [`Store::list`] found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    /// [`BUILT_IN`] first, then every readable preset's name sorted without regard to case.
    pub names: Vec<String>,
    /// What was not listed in `names`, by name, with why (left untouched on disk): every
    /// greyed entry, a `.json` entry that is not a file, a directory that does not read.
    pub skipped: Vec<(String, PresetError)>,
    /// Every preset file, readable or not, sorted as `names` (without regard to case, then by
    /// bytes): an unreadable one stands greyed in its place. [`BUILT_IN`] is not a file and is
    /// not here.
    pub entries: Vec<Entry>,
}

/// What a file act did with the default marker ([`Store::rename`], [`Store::remove`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Follow {
    /// The marker did not name the preset (or did not read): nothing written.
    NotDefault,
    /// The marker named the preset and now names it under its new name (rename; a rename to the
    /// same spelling writes nothing), or was removed (remove).
    Moved,
    /// The marker named the preset but could not be rewritten or removed: the file act stands.
    /// A marker naming a gone file reads as no default ([`Store::default_name`]).
    NotMoved(PresetError),
}

/// What [`Store::rename`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renamed {
    /// The preset's new name, as written on disk.
    pub name: String,
    /// What became of the default marker.
    pub default: Follow,
}

/// Why [`Store::rename`] did nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenameError {
    /// The new name breaks the save rule ([`name_rule`]).
    Refused(NameRule),
    /// Another preset has the new name, ignoring case.
    Clash,
    /// The preset's file is no longer there.
    Gone,
    /// The old name is the built-in or no listed name, or a file-system call failed. Both
    /// names are kept where the move did not complete.
    Failed(PresetError),
}

/// What [`Store::remove`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removed {
    /// The file was already gone (no failure, F-4).
    pub gone_before: bool,
    /// What became of the default marker.
    pub default: Follow,
}

/// A directory of preset files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Store {
    dir: PathBuf,
}

/// `$XDG_CONFIG_HOME/sauceeq/presets` from the two variables' values, else
/// `$HOME/.config/sauceeq/presets`; an empty or relative `XDG_CONFIG_HOME` is ignored (XDG base
/// directory rule), an empty `HOME` is none. Pure: [`Store::user`] passes the process
/// environment, tests pass values.
#[must_use]
pub fn user_dir(xdg_config_home: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
    let absolute = |v: &OsStr| Some(PathBuf::from(v)).filter(|p| p.is_absolute());
    let config = xdg_config_home.and_then(absolute).or_else(|| {
        let home = home.filter(|h| !h.is_empty())?;
        Some(Path::new(home).join(".config"))
    })?;
    Some(config.join("sauceeq").join("presets"))
}

/// What stands for `$XDG_CONFIG_HOME` in [`user_dir`]: `appdata` (`%APPDATA%`, passed on Windows
/// only, where a host started from the desktop has no `HOME`) if it is absolute, else `xdg`.
/// Pure; [`user_dir_of_env`] passes the process environment.
#[must_use]
pub fn config_base<'a>(appdata: Option<&'a OsStr>, xdg: Option<&'a OsStr>) -> Option<&'a OsStr> {
    appdata.filter(|a| Path::new(a).is_absolute()).or(xdg)
}

/// [`user_dir`] of the process environment: on Windows `%APPDATA%\sauceeq\presets`; elsewhere,
/// and on Windows without `%APPDATA%`, the XDG rule.
#[must_use]
pub fn user_dir_of_env() -> Option<PathBuf> {
    let var = std::env::var_os;
    let appdata = if cfg!(windows) { var("APPDATA") } else { None };
    let xdg = var("XDG_CONFIG_HOME");
    user_dir(
        config_base(appdata.as_deref(), xdg.as_deref()),
        var("HOME").as_deref(),
    )
}

/// `name` trimmed, if a preset may be read under it: 1–[`NAME_MAX_CHARS`] characters, no `/`,
/// `\`, `:`, NUL or control character, no leading `.`. The rule of listing, loading, the marker
/// and delete — wider than [`valid_name`], so no older or hand-made file is hidden. `:` is
/// refused on every OS: on Windows `dir.join("C:x.json")` leaves the folder and `a:b` names an
/// alternate data stream.
///
/// # Errors
/// [`PresetError::InvalidName`] otherwise.
pub fn listed_name(name: &str) -> Result<&str, PresetError> {
    let name = name.trim();
    let bad_char = |c: char| matches!(c, '/' | '\\' | ':') || c.is_control();
    let len = name.chars().count();
    if (1..=NAME_MAX_CHARS).contains(&len) && !name.starts_with('.') && !name.contains(bad_char) {
        Ok(name)
    } else {
        Err(PresetError::InvalidName)
    }
}

/// The rule of [`valid_name`] a refused name broke, in the order a name is tested (L-8: the
/// P-31 rules and their order; the failure message's texts 1 – 9): a name that breaks several
/// reports the first. Every rule is tested on the name trimmed, so P-31's "ends with a space"
/// can never be broken and has no rule here.
///
/// `Flat` is tested before `DeviceName`. No name breaks both (the built-in's name is no device
/// name), nor `Flat` and any earlier rule (it is four ASCII letters), so the order changes no
/// outcome of [`valid_name`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NameRule {
    /// Nothing is left after trimming (text 1).
    Empty,
    /// Over [`NAME_MAX_CHARS`] characters (text 2).
    TooManyChars,
    /// Over [`NAME_MAX_BYTES`] bytes of UTF-8 (text 3).
    TooManyBytes,
    /// One of `/ \ : * ? " < > |` (text 4).
    ReservedChar,
    /// NUL or another control character (text 5).
    ControlChar,
    /// Starts with `.` (text 6).
    LeadingDot,
    /// Ends with `.` (text 7).
    TrailingDot,
    /// [`BUILT_IN`] in any case (text 8; [`PresetError::BuiltIn`]).
    Flat,
    /// A Windows device name: `CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `COM¹`–`COM³`,
    /// `LPT1`–`LPT9`, `LPT¹`–`LPT³`, any case, with or without an extension (text 9).
    DeviceName,
}

/// The first [`NameRule`] `name` trimmed breaks, in [`NameRule`]'s order; `None` when a save
/// takes it ([`valid_name`]).
#[must_use]
pub fn name_rule(name: &str) -> Option<NameRule> {
    let name = name.trim();
    let reserved = |c: char| matches!(c, '/' | '\\') || WINDOWS_RESERVED_CHARS.contains(&c);
    let rule = if name.is_empty() {
        NameRule::Empty
    } else if name.chars().count() > NAME_MAX_CHARS {
        NameRule::TooManyChars
    } else if name.len() > NAME_MAX_BYTES {
        NameRule::TooManyBytes
    } else if name.contains(reserved) {
        NameRule::ReservedChar
    } else if name.contains(char::is_control) {
        NameRule::ControlChar
    } else if name.starts_with('.') {
        NameRule::LeadingDot
    } else if name.ends_with('.') {
        NameRule::TrailingDot
    } else if is_built_in(name) {
        NameRule::Flat
    } else if is_windows_device(name) {
        NameRule::DeviceName
    } else {
        return None;
    };
    Some(rule)
}

/// `name` trimmed, if a save takes it — one rule on every platform: [`listed_name`]'s, and at
/// most [`NAME_MAX_BYTES`] bytes, none of `: * ? " < > |`, no trailing `.`, not [`BUILT_IN`] in
/// any case, not a Windows device name (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`,
/// `COM¹`–`COM³`, `LPT1`–`LPT9`, `LPT¹`–`LPT³`, any case, with or without an extension).
/// [`name_rule`] names the rule a refused name broke.
///
/// # Errors
/// [`PresetError::BuiltIn`] for the built-in's name, [`PresetError::InvalidName`] otherwise.
pub fn valid_name(name: &str) -> Result<&str, PresetError> {
    match name_rule(name) {
        None => Ok(name.trim()),
        Some(NameRule::Flat) => Err(PresetError::BuiltIn),
        Some(_) => Err(PresetError::InvalidName),
    }
}

/// Whether Windows takes `name` for a device: its part before the first `.`, without trailing
/// spaces (Windows drops them), is a device name in any case. The numbered ones end in `1`–`9`
/// or a superscript `¹`, `²`, `³` (Windows reserves those too).
fn is_windows_device(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    let numbered = |prefix: &str| {
        let mut digit = base.get(3..).unwrap_or("").chars();
        base.get(..3)
            .is_some_and(|p| p.eq_ignore_ascii_case(prefix))
            && matches!(
                digit.next(),
                Some('1'..='9' | '\u{b9}' | '\u{b2}' | '\u{b3}')
            )
            && digit.next().is_none()
    };
    WINDOWS_DEVICES.iter().any(|d| base.eq_ignore_ascii_case(d))
        || numbered("COM")
        || numbered("LPT")
}

/// Whether `name` is the built-in entry's, in any case (no file may take it).
fn is_built_in(name: &str) -> bool {
    name.eq_ignore_ascii_case(BUILT_IN)
}

/// Whether `a` and `b` name one preset: equal ignoring case (P-32; a save writes over the file
/// under its spelling, [`Store::save_under`]).
#[must_use]
pub fn same_preset(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// The list's order: without regard to case, then by bytes.
fn list_order(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then(a.cmp(b))
}

/// A temporary file in `dir` for a write of `stem`: `.{stem}.{process id}.{counter}.tmp`, the
/// counter per process, so no two writes in one process — two instances in one host — share one.
pub(super) fn temp_path(dir: &Path, stem: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    dir.join(format!(".{stem}.{}.{n}.tmp", std::process::id()))
}

/// Writes `text` to `target` through a temporary file in `dir` renamed over it, so a reader
/// never sees half a file and a failed write leaves `target` as it was; the temporary file is
/// removed on failure.
///
/// The temporary file is always created new: a name that already exists — another process may
/// number its files the same way, or a link may sit there — is skipped, never opened or
/// truncated. Its bytes are synced before the rename, so a crash cannot leave an empty file
/// under `target`'s name.
fn replace(dir: &Path, stem: &str, target: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    const TRIES: usize = 32;
    for _ in 0..TRIES {
        let temp = temp_path(dir, stem);
        let mut file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
        {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let synced = file
            .write_all(text.as_bytes())
            .and_then(|()| file.sync_all());
        drop(file);
        let written = synced.and_then(|()| std::fs::rename(&temp, target));
        if written.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        return written;
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "no free temporary file name",
    ))
}

/// The text of `path` if it is at most `cap` bytes, read through a bounded reader.
///
/// # Errors
/// [`PresetError::TooLarge`] over `cap`, [`PresetError::Parse`] for bytes that are not UTF-8, or
/// the file-system error.
fn read_capped(path: &Path, cap: usize) -> Result<String, PresetError> {
    let mut bytes = Vec::new();
    let limit = u64::try_from(cap).unwrap_or(u64::MAX).saturating_add(1);
    std::fs::File::open(path)?
        .take(limit)
        .read_to_end(&mut bytes)?;
    if bytes.len() > cap {
        return Err(PresetError::TooLarge);
    }
    String::from_utf8(bytes).map_err(|_| PresetError::Parse("not UTF-8 text".to_owned()))
}

/// What `hard_link(old, new)` answered, as [`link_step`] reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Link {
    /// The second name was made.
    Done,
    /// `new` exists (or, on a case-blind file system, names `old` itself).
    AlreadyExists,
    /// `old` (or the folder) is missing.
    NotFound,
    /// Any other error: no hard links here (FAT / exFAT, some network shares), or another
    /// failure; the fallback decides.
    Other,
}

impl Link {
    fn of(result: &std::io::Result<()>) -> Self {
        match result {
            Ok(()) => Link::Done,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Link::AlreadyExists,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Link::NotFound,
            Err(_) => Link::Other,
        }
    }
}

/// What stands at `new`, looked up after a failed link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    /// Nothing.
    Missing,
    /// `old` itself (a case-blind file system resolving `new` to `old`).
    SameFile,
    /// Another file or folder.
    Other,
    /// The lookup failed.
    Unknown,
}

/// What the move does after the link step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// The link was made: remove `old` next ([`after_link`]).
    Linked,
    /// A plain `std::fs::rename(old, new)`: nothing but `old` itself stands at `new`, or nothing
    /// at all where links are missing.
    Rename,
    /// Another file has the new name.
    Clash,
    /// `old` is gone.
    Gone,
    /// `new` could not be looked up: nothing is touched.
    Failed,
}

/// The link step's choice (approach §2.1 step 4 with review B2 and N2): pure, over what the
/// file system answered. A plain rename — which replaces its target — runs only when `new` is
/// `old` itself, or, where links are missing, when nothing stands at `new`.
pub(super) fn link_step(link: Link, same_preset: bool, target: Target) -> Step {
    match (link, target) {
        (Link::Done, _) => Step::Linked,
        (Link::NotFound, _) => Step::Gone,
        (Link::AlreadyExists, Target::SameFile) if same_preset => Step::Rename,
        (Link::AlreadyExists, _) => Step::Clash,
        (Link::Other, Target::Missing) => Step::Rename,
        (Link::Other, Target::SameFile) if same_preset => Step::Rename,
        (Link::Other, Target::Unknown) => Step::Failed,
        (Link::Other, _) => Step::Clash,
    }
}

/// What the move does once `remove_file(old)` answered after a good link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AfterLink {
    /// `old` is gone (removed, or `NotFound`): the move is done.
    Moved,
    /// `old` is still there as the same file: remove `new` again and report the failure.
    RollBack,
    /// `old` is no longer there as that file: `new` may be the only copy; keep it and report
    /// the failure.
    KeepNew,
}

/// The choice after the link (review B1): pure over the remove's answer; `old_still_there` is
/// asked only when the remove failed with an error other than `NotFound`.
pub(super) fn after_link(
    remove: &std::io::Result<()>,
    old_still_there: impl FnOnce() -> bool,
) -> AfterLink {
    match remove {
        Ok(()) => AfterLink::Moved,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => AfterLink::Moved,
        Err(_) if old_still_there() => AfterLink::RollBack,
        Err(_) => AfterLink::KeepNew,
    }
}

/// Whether `a` and `b` are one file: on Unix equal `(dev, ino)` of what each path names
/// (symbolic links not followed); `false` when either lookup fails.
#[cfg(unix)]
fn same_file(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::symlink_metadata(a), std::fs::symlink_metadata(b)) {
        (Ok(a), Ok(b)) => (a.dev(), a.ino()) == (b.dev(), b.ino()),
        _ => false,
    }
}

/// Whether `a` and `b` hold the same bytes; `false` when either cannot be read. Where std has
/// no file identity (not Unix) it stands for "`old` is still the file `new` names" in the
/// move's rollback: removing `new` then loses nothing, whichever file `old` is by now.
#[cfg(any(not(unix), test))]
fn same_bytes(a: &Path, b: &Path) -> bool {
    match (std::fs::read(a), std::fs::read(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// What stands at `to`, looked up after a failed `hard_link(from, to)`.
fn target_of(from: &Path, to: &Path, same_preset: bool) -> Target {
    match std::fs::symlink_metadata(to) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Target::Missing,
        Err(_) => Target::Unknown,
        Ok(_) => {
            #[cfg(unix)]
            let same = {
                let _ = same_preset;
                same_file(from, to)
            };
            // Not Unix (Windows): std has no stable file identity without `unsafe`. The name
            // equal ignoring case stands for it: NTFS, FAT and exFAT hold no second case
            // variant, except in a per-directory case-sensitive folder (opted into by hand).
            #[cfg(not(unix))]
            let same = {
                let _ = from;
                same_preset
            };
            if same {
                Target::SameFile
            } else {
                Target::Other
            }
        }
    }
}

/// The file name of `path` as text, for [`same_preset`] (lossy: names the store makes are UTF-8).
fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Moves the file `from` to `to` without ever replacing a file at `to` ([`move_no_replace_with`]
/// with `std::fs::remove_file`).
///
/// # Errors
/// As [`move_no_replace_with`].
pub(super) fn move_no_replace(from: &Path, to: &Path) -> Result<(), RenameError> {
    move_no_replace_with(from, to, |p| std::fs::remove_file(p))
}

/// Moves `from` to `to`: `hard_link(from, to)`, then `remove_old(from)`; the choices by
/// [`link_step`] and [`after_link`]. `remove_old` is the step a test replaces.
///
/// # Errors
/// [`RenameError::Clash`], [`RenameError::Gone`], or [`RenameError::Failed`] with the
/// file-system error.
pub(super) fn move_no_replace_with(
    from: &Path,
    to: &Path,
    remove_old: impl FnOnce(&Path) -> std::io::Result<()>,
) -> Result<(), RenameError> {
    let failed = |e: std::io::Error| RenameError::Failed(PresetError::from(e));
    let link = std::fs::hard_link(from, to);
    let same_preset = same_preset(&file_name_of(from), &file_name_of(to));
    let step = match Link::of(&link) {
        Link::Done => Step::Linked,
        kind => link_step(kind, same_preset, target_of(from, to, same_preset)),
    };
    match step {
        Step::Linked => {}
        Step::Rename => return std::fs::rename(from, to).map_err(failed),
        Step::Clash => return Err(RenameError::Clash),
        Step::Gone => return Err(RenameError::Gone),
        Step::Failed => {
            let e = link.err().unwrap_or_else(|| std::io::Error::other("link"));
            return Err(failed(e));
        }
    }
    let removed = remove_old(from);
    #[cfg(unix)]
    let still_there = || same_file(from, to);
    #[cfg(not(unix))]
    let still_there = || same_bytes(from, to);
    match after_link(&removed, still_there) {
        AfterLink::Moved => Ok(()),
        AfterLink::RollBack => {
            if let Err(e) = std::fs::remove_file(to) {
                eprintln!(
                    "sauceeq: rename left both {} and {}: {e}",
                    from.display(),
                    to.display()
                );
            }
            Err(failed(
                removed
                    .err()
                    .unwrap_or_else(|| std::io::Error::other("remove")),
            ))
        }
        AfterLink::KeepNew => Err(failed(
            removed
                .err()
                .unwrap_or_else(|| std::io::Error::other("remove")),
        )),
    }
}

/// Whether the default marker's first line `marker` names the preset `old` (review N3, decided
/// before the move): letter for letter, or — a case-blind file system resolving `marker` to
/// `old`'s file — equal ignoring case, `marker`'s path a file, and no preset file spelled
/// `marker` exactly (`stems`, the folder's preset stems). Pure.
pub(super) fn marker_names(
    marker: &str,
    old: &str,
    marker_is_file: bool,
    stems: &[String],
) -> bool {
    marker == old
        || (same_preset(marker, old) && marker_is_file && !stems.iter().any(|s| s == marker))
}

impl Store {
    /// The store rooted at `dir` (every test and scene: a fresh directory of its own).
    #[must_use]
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Store { dir: dir.into() }
    }

    /// The user's store ([`user_dir_of_env`]); `None` when no variable gives a directory. Only
    /// the plug-in's editor calls it.
    #[must_use]
    pub fn user() -> Option<Self> {
        user_dir_of_env().map(Store::at)
    }

    /// The presets directory.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path_of(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.{EXTENSION}"))
    }

    fn marker(&self) -> PathBuf {
        self.dir.with_file_name(DEFAULT_MARKER)
    }

    /// The `.json` entries of the directory whose stem [`listed_name`] takes as it is, with
    /// whether each is a directory. Hidden files, other extensions and other names are not
    /// presets.
    fn preset_entries(&self) -> std::io::Result<Vec<(String, bool)>> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(&self.dir)?.flatten() {
            let path = entry.path();
            if path.extension() != Some(OsStr::new(EXTENSION)) {
                continue;
            }
            let stem = path.file_stem().and_then(OsStr::to_str);
            let Some(name) = stem.filter(|s| listed_name(s) == Ok(s)) else {
                continue;
            };
            let is_dir = std::fs::metadata(&path).is_ok_and(|m| m.is_dir());
            out.push((name.to_owned(), is_dir));
        }
        Ok(out)
    }

    /// [`BUILT_IN`], then the readable presets sorted without regard to case; beside them every
    /// preset file, an unreadable one greyed in its place with why ([`Listing::entries`]). A
    /// missing directory lists the built-in alone. Every file is read again on every call,
    /// through [`Store::load`] (so over [`PRESET_MAX_BYTES`] it is greyed); nothing is written.
    #[must_use]
    pub fn list(&self) -> Listing {
        let mut listing = Listing {
            names: vec![BUILT_IN.to_owned()],
            ..Listing::default()
        };
        let found = match self.preset_entries() {
            Ok(found) => found,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return listing,
            Err(e) => {
                let dir = self.dir.display().to_string();
                listing.skipped.push((dir, PresetError::from(e)));
                return listing;
            }
        };
        for (name, is_dir) in found {
            let read = if is_built_in(&name) {
                Err(PresetError::BuiltIn)
            } else {
                self.load(&name).map(|_| ())
            };
            if let Err(e) = &read {
                listing.skipped.push((name.clone(), e.clone()));
            }
            if !is_dir {
                listing.entries.push(Entry {
                    name,
                    unreadable: read.err(),
                });
            }
        }
        listing.entries.sort_by(|a, b| list_order(&a.name, &b.name));
        let readable = listing.entries.iter().filter(|e| !e.is_greyed());
        listing.names.extend(readable.map(|e| e.name.clone()));
        listing.skipped.sort_by(|a, b| a.0.cmp(&b.0));
        listing
    }

    /// The preset `name` ([`listed_name`]'s rule): [`Preset::default`] for [`BUILT_IN`], else
    /// its file read ([`file::read`]) if it is at most [`PRESET_MAX_BYTES`].
    ///
    /// # Errors
    /// [`PresetError::InvalidName`], [`PresetError::NotFound`], [`PresetError::TooLarge`], or
    /// the file's read error.
    pub fn load(&self, name: &str) -> Result<Preset, PresetError> {
        let name = listed_name(name)?;
        if is_built_in(name) {
            return Ok(Preset::default());
        }
        file::read(&read_capped(&self.path_of(name), PRESET_MAX_BYTES)?)
    }

    /// [`Store::save_under`], without the name written.
    ///
    /// # Errors
    /// As [`Store::save_under`].
    pub fn save(&self, name: &str, preset: &Preset) -> Result<(), PresetError> {
        self.save_under(name, preset).map(|_| ())
    }

    /// Writes `preset` as `name` ([`valid_name`]'s rule) and returns the name it was written
    /// under: over an existing file of that name ignoring case, under that file's spelling (an
    /// exact match first, else the first in the list's order), else `name` trimmed. Through a
    /// temporary file renamed over the target, so a reader never sees half a file; no file is
    /// removed. Creates the directory on the first save.
    ///
    /// # Errors
    /// [`PresetError::InvalidName`], [`PresetError::BuiltIn`], or the file-system error.
    pub fn save_under(&self, name: &str, preset: &Preset) -> Result<String, PresetError> {
        let name = valid_name(name)?;
        std::fs::create_dir_all(&self.dir)?;
        let spelled = self
            .spelling_on_disk(name)?
            .unwrap_or_else(|| name.to_owned());
        // The temporary file is named after `name`, whose length the save rule bounds.
        replace(
            &self.dir,
            name,
            &self.path_of(&spelled),
            &file::write(preset),
        )?;
        Ok(spelled)
    }

    /// The spelling of the file `name` is one preset with: an exact match first, else the first
    /// in the list's order of the files equal to it ignoring case; `None` for no such file.
    fn spelling_on_disk(&self, name: &str) -> std::io::Result<Option<String>> {
        let mut same: Vec<String> = self
            .preset_entries()?
            .into_iter()
            .filter(|(stem, is_dir)| !is_dir && same_preset(stem, name))
            .map(|(stem, _)| stem)
            .collect();
        if same.iter().any(|s| s == name) {
            return Ok(Some(name.to_owned()));
        }
        same.sort_by(|a, b| list_order(a, b));
        Ok(same.into_iter().next())
    }

    /// Deletes the preset file `name` ([`listed_name`]'s rule).
    ///
    /// # Errors
    /// [`PresetError::InvalidName`], [`PresetError::BuiltIn`], [`PresetError::NotFound`], or the
    /// file-system error.
    pub fn delete(&self, name: &str) -> Result<(), PresetError> {
        let name = listed_name(name)?;
        if is_built_in(name) {
            return Err(PresetError::BuiltIn);
        }
        Ok(std::fs::remove_file(self.path_of(name))?)
    }

    /// Renames the preset `old` ([`listed_name`]'s rule, so a hand-made file renames too) to
    /// `new` ([`valid_name`]'s rule, trimmed), never replacing a file: the file first, then the
    /// default marker. The file's bytes and mtime are untouched.
    ///
    /// 1. `old` the built-in or no listed name → `Failed`; `new` refused → `Refused(rule)`;
    ///    `new` equal to `old` letter for letter → `Ok`, nothing touched.
    /// 2. `old`'s file missing → `Gone`.
    /// 3. Any preset file or folder other than `old` named `new` ignoring case → `Clash` (a
    ///    case-only change of its own name passes); a folder that does not read → `Failed`.
    /// 4. [`move_no_replace`]: `hard_link(old, new)`, then `remove_file(old)`.
    /// 5. The marker, if it named `old` by [`marker_names`] (decided before the move; a marker
    ///    that does not read is no default and is never written), is rewritten to `new`.
    ///
    /// Cases left (review N1, PE-1 review C2): where a hard link cannot be made (no hard links,
    /// or refused — FAT / exFAT, some network shares, `fs.protected_hardlinks`) the move checks
    /// `new` and then renames, and another process creating `new` between the two is replaced
    /// (std has no rename that refuses a target without `unsafe`); another process replacing
    /// `old` between the hard link and the unlink (a save of the same preset in another
    /// instance) loses its write, as the unlink removes its new file (std has no
    /// unlink-if-same-file without `unsafe`); a crash between the link and the remove leaves
    /// two names of one file; the marker can fail to move after the file did
    /// (`Follow::NotMoved`, the default then reads as none).
    ///
    /// # Errors
    /// See [`RenameError`]; where the move does not complete, both names are kept.
    pub fn rename(&self, old: &str, new: &str) -> Result<Renamed, RenameError> {
        let old = listed_name(old).map_err(RenameError::Failed)?;
        if is_built_in(old) {
            return Err(RenameError::Failed(PresetError::BuiltIn));
        }
        if let Some(rule) = name_rule(new) {
            return Err(RenameError::Refused(rule));
        }
        let new = new.trim();
        let follows = self.marker_names(old);
        if new == old {
            let default = if follows {
                Follow::Moved
            } else {
                Follow::NotDefault
            };
            return Ok(Renamed {
                name: new.to_owned(),
                default,
            });
        }
        let from = self.path_of(old);
        match std::fs::symlink_metadata(&from) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(RenameError::Gone),
            Err(e) => return Err(RenameError::Failed(e.into())),
            Ok(_) => {}
        }
        let entries = self
            .preset_entries()
            .map_err(|e| RenameError::Failed(e.into()))?;
        if entries.iter().any(|(s, _)| s != old && same_preset(s, new)) {
            return Err(RenameError::Clash);
        }
        move_no_replace(&from, &self.path_of(new))?;
        let default = if follows {
            self.set_default(Some(new))
                .map_or_else(Follow::NotMoved, |()| Follow::Moved)
        } else {
            Follow::NotDefault
        };
        Ok(Renamed {
            name: new.to_owned(),
            default,
        })
    }

    /// Removes the preset file `name` ([`listed_name`]'s rule): the file first, then — if the
    /// marker named it ([`marker_names`], decided before the remove) — the marker. A file
    /// already gone is no failure (`gone_before`).
    ///
    /// # Errors
    /// [`PresetError::InvalidName`], [`PresetError::BuiltIn`], or the file-system error; the
    /// file and the marker are then as they were.
    pub fn remove(&self, name: &str) -> Result<Removed, PresetError> {
        let name = listed_name(name)?;
        if is_built_in(name) {
            return Err(PresetError::BuiltIn);
        }
        let follows = self.marker_names(name);
        let gone_before = match std::fs::remove_file(self.path_of(name)) {
            Ok(()) => false,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
            Err(e) => return Err(e.into()),
        };
        let default = if follows {
            self.set_default(None)
                .map_or_else(Follow::NotMoved, |()| Follow::Moved)
        } else {
            Follow::NotDefault
        };
        Ok(Removed {
            gone_before,
            default,
        })
    }

    /// Whether the default marker names the preset `name` ([`marker_names`] over the marker's
    /// first line, read raw: not [`Store::default_name`], which needs the file). A marker or a
    /// folder that does not read → `false`.
    fn marker_names(&self, name: &str) -> bool {
        let Ok(text) = read_capped(&self.marker(), MARKER_MAX_BYTES) else {
            return false;
        };
        let Some(marker) = text.lines().next().and_then(|l| listed_name(l).ok()) else {
            return false;
        };
        if marker == name {
            return true;
        }
        let Ok(entries) = self.preset_entries() else {
            return false;
        };
        let stems: Vec<String> = entries.into_iter().map(|(s, _)| s).collect();
        marker_names(marker, name, self.path_of(marker).is_file(), &stems)
    }

    /// The preset set as default: the marker's first line ([`listed_name`]'s rule), if it names
    /// [`BUILT_IN`] or a preset file that exists; `None` without a marker, with a marker over
    /// [`MARKER_MAX_BYTES`], or when it names a missing preset.
    #[must_use]
    pub fn default_name(&self) -> Option<String> {
        let text = read_capped(&self.marker(), MARKER_MAX_BYTES).ok()?;
        let name = listed_name(text.lines().next()?).ok()?;
        if is_built_in(name) {
            return Some(BUILT_IN.to_owned());
        }
        self.path_of(name).is_file().then(|| name.to_owned())
    }

    /// Sets the default preset to `name` ([`listed_name`]'s rule; the marker written through a
    /// temporary file renamed over it, its directory created), or clears it (`None`: the marker
    /// removed; no marker is fine). A failed write leaves the marker as it was.
    ///
    /// # Errors
    /// [`PresetError::InvalidName`] or the file-system error.
    pub fn set_default(&self, name: Option<&str>) -> Result<(), PresetError> {
        let marker = self.marker();
        let Some(name) = name else {
            return match std::fs::remove_file(&marker) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
                _ => Ok(()),
            };
        };
        let name = listed_name(name)?;
        let parent = marker
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent)?;
        Ok(replace(
            parent,
            DEFAULT_MARKER,
            &marker,
            &format!("{name}\n"),
        )?)
    }
}

#[cfg(test)]
mod name_rule_tests {
    //! [`name_rule`]: one test per rule, the order where several are broken (L-8,
    //! texts 1 – 9), and [`valid_name`] against the rule it had before [`NameRule`].

    use super::{NameRule, PresetError, name_rule, valid_name};
    use NameRule::{
        ControlChar, DeviceName, Empty, Flat, LeadingDot, ReservedChar, TooManyBytes, TooManyChars,
        TrailingDot,
    };

    /// `valid_name` as it stood before [`NameRule`] (`Flat` tested after the device name), copied
    /// with its literals so a change to the store's constants shows here.
    fn old_valid_name(name: &str) -> Result<&str, PresetError> {
        let name = name.trim();
        let bad_char = |c: char| matches!(c, '/' | '\\') || c.is_control();
        let len = name.chars().count();
        if !(1..=64).contains(&len) || name.starts_with('.') || name.contains(bad_char) {
            return Err(PresetError::InvalidName);
        }
        let base = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
        let numbered = |p: &str| {
            base.len() == 4
                && base.is_char_boundary(3)
                && base[..3].eq_ignore_ascii_case(p)
                && matches!(base.as_bytes()[3], b'1'..=b'9')
        };
        let device = ["CON", "PRN", "AUX", "NUL"]
            .iter()
            .any(|d| base.eq_ignore_ascii_case(d))
            || numbered("COM")
            || numbered("LPT");
        let portable = name.len() <= 200
            && !name.contains([':', '*', '?', '"', '<', '>', '|'])
            && !name.ends_with(['.', ' '])
            && !device;
        if !portable {
            return Err(PresetError::InvalidName);
        }
        if name.eq_ignore_ascii_case("Flat") {
            return Err(PresetError::BuiltIn);
        }
        Ok(name)
    }

    #[test]
    fn ds_v02_l8_rule_1_empty() {
        for name in ["", " ", "   ", "\t \n", "\u{3000}"] {
            assert_eq!(name_rule(name), Some(Empty), "{name:?}");
        }
    }

    #[test]
    fn ds_v02_l8_rule_2_over_64_characters() {
        assert_eq!(name_rule(&"a".repeat(65)), Some(TooManyChars));
        assert_eq!(name_rule(&"é".repeat(65)), Some(TooManyChars));
        assert_eq!(name_rule(&"a".repeat(64)), None, "64 is allowed");
        assert_eq!(name_rule(&format!("  {}  ", "a".repeat(64))), None);
    }

    #[test]
    fn ds_v02_l8_rule_3_over_200_bytes() {
        assert_eq!(name_rule(&"😀".repeat(51)), Some(TooManyBytes), "204 bytes");
        let at_201 = format!("{}a", "😀".repeat(50));
        assert_eq!(name_rule(&at_201), Some(TooManyBytes));
        assert_eq!(name_rule(&"😀".repeat(50)), None, "200 bytes");
    }

    #[test]
    fn ds_v02_l8_rule_4_reserved_character() {
        for c in ['/', '\\', ':', '*', '?', '"', '<', '>', '|'] {
            let name = format!("a{c}b");
            assert_eq!(name_rule(&name), Some(ReservedChar), "{name:?}");
        }
    }

    #[test]
    fn ds_v02_l8_rule_5_control_character() {
        for name in [
            "a\0b", "a\u{7}b", "a\u{1b}b", "a\u{7f}b", "a\u{9b}b", "a\nb",
        ] {
            assert_eq!(name_rule(name), Some(ControlChar), "{name:?}");
        }
    }

    #[test]
    fn ds_v02_l8_rule_6_leading_dot() {
        for name in [".hidden", " .x", "..x"] {
            assert_eq!(name_rule(name), Some(LeadingDot), "{name:?}");
        }
    }

    #[test]
    fn ds_v02_l8_rule_7_trailing_dot() {
        for name in ["ends.", "ends...", "flat.", "a. "] {
            assert_eq!(name_rule(name), Some(TrailingDot), "{name:?}");
        }
    }

    #[test]
    fn ds_v02_l8_rule_8_flat() {
        for name in ["Flat", "flat", "FLAT", " fLaT "] {
            assert_eq!(name_rule(name), Some(Flat), "{name:?}");
        }
        assert_eq!(name_rule("Flat 2"), None);
        assert_eq!(name_rule("Flat.json"), None);
    }

    #[test]
    fn ds_v02_l8_rule_9_device_name() {
        for name in [
            "CON",
            "prn",
            "Aux",
            "nul",
            "COM1",
            "com9",
            "LPT1",
            "lpt9",
            "nul.txt",
            "CON.tar.gz",
            "CON .txt",
        ] {
            assert_eq!(name_rule(name), Some(DeviceName), "{name:?}");
        }
        for name in ["CONSOLE", "COM10", "COM0", "LPT0", "Console.CON"] {
            assert_eq!(name_rule(name), None, "{name:?}");
        }
    }

    /// Two or more rules broken: the first in L-8's order is reported.
    #[test]
    fn ds_v02_l8_first_broken_rule_wins() {
        let long_hidden = format!(".{}", "x".repeat(70));
        let wide_slash = format!("{}/", "😀".repeat(51));
        for (name, rule) in [
            (long_hidden.as_str(), TooManyChars), // also LeadingDot
            (wide_slash.as_str(), TooManyBytes),  // also ReservedChar
            ("a/\0b", ReservedChar),              // also ControlChar
            ("CON|x", ReservedChar),              // also DeviceName
            (".\u{7}", ControlChar),              // also LeadingDot
            (".hidden.", LeadingDot),             // also TrailingDot
            ("CON.", TrailingDot),                // also DeviceName
            ("FLAT.", TrailingDot),               // Flat-like, but not the built-in's name
        ] {
            assert_eq!(name_rule(name), Some(rule), "{name:?}");
        }
    }

    /// Over a table of names, valid and refused: the rule reported, `name_rule` and `valid_name`
    /// agreeing, and `valid_name` returning what it returned before [`NameRule`].
    #[test]
    fn name_rule_agrees_with_valid_name() {
        let at_64 = "a".repeat(64);
        let at_65 = "a".repeat(65);
        let at_200_bytes = "😀".repeat(50);
        let at_204_bytes = "😀".repeat(51);
        let at_64_chars_128_bytes = "é".repeat(64);
        let table: [(&str, Option<NameRule>); 52] = [
            ("Vocal air", None),
            ("a", None),
            ("  padded  ", None),
            ("a.b", None),
            ("x.json", None),
            ("Mix (2) [final] #3 & more", None),
            ("CONSOLE", None),
            ("COM10", None),
            ("LPT0", None),
            ("Console.CON", None),
            ("Flat 2", None),
            ("Flatter", None),
            ("Été chaud", None),
            ("ベース", None),
            ("Ünïcödé — mix", None),
            ("😀 bright", None),
            (at_64.as_str(), None),
            (at_200_bytes.as_str(), None),
            (at_64_chars_128_bytes.as_str(), None),
            ("", Some(Empty)),
            ("   ", Some(Empty)),
            (at_65.as_str(), Some(TooManyChars)),
            (at_204_bytes.as_str(), Some(TooManyBytes)),
            ("a/b", Some(ReservedChar)),
            ("a\\b", Some(ReservedChar)),
            ("a:b", Some(ReservedChar)),
            ("a*b", Some(ReservedChar)),
            ("a?b", Some(ReservedChar)),
            ("a\"b", Some(ReservedChar)),
            ("a<b", Some(ReservedChar)),
            ("a>b", Some(ReservedChar)),
            ("a|b", Some(ReservedChar)),
            ("a\0b", Some(ControlChar)),
            ("a\u{7}b", Some(ControlChar)),
            ("a\u{9b}b", Some(ControlChar)),
            (".hidden", Some(LeadingDot)),
            ("ends.", Some(TrailingDot)),
            ("ends...", Some(TrailingDot)),
            ("flat.", Some(TrailingDot)),
            ("Flat", Some(Flat)),
            ("flat", Some(Flat)),
            (" FLAT ", Some(Flat)),
            ("fLaT", Some(Flat)),
            ("CON", Some(DeviceName)),
            ("con", Some(DeviceName)),
            ("Prn", Some(DeviceName)),
            ("aux", Some(DeviceName)),
            ("NUL", Some(DeviceName)),
            ("nul.txt", Some(DeviceName)),
            ("com9", Some(DeviceName)),
            ("lpt9.mix", Some(DeviceName)),
            ("CON .txt", Some(DeviceName)),
        ];
        for (name, rule) in table {
            assert_eq!(name_rule(name), rule, "{name:?}");
            assert_eq!(
                name_rule(name).is_none(),
                valid_name(name).is_ok(),
                "{name:?}"
            );
            assert_eq!(valid_name(name), old_valid_name(name), "{name:?}");
            let expected = match rule {
                None => Ok(name.trim()),
                Some(Flat) => Err(PresetError::BuiltIn),
                Some(_) => Err(PresetError::InvalidName),
            };
            assert_eq!(valid_name(name), expected, "{name:?}");
        }
    }
}

#[cfg(test)]
mod move_tests {
    //! [`move_no_replace_with`]'s rollback guard (PE-1 review C1).

    use super::{PresetError, RenameError, move_no_replace_with, same_bytes};
    use crate::preset::tests::TempStore;

    /// The rollback's guard where there is no file identity: equal bytes only, and never when
    /// a file cannot be read.
    #[test]
    fn same_bytes_is_true_only_for_two_readable_files_with_equal_bytes() {
        let t = TempStore::new("move-same-bytes");
        let a = t.put("a.json", "drum bytes");
        let b = t.put("b.json", "drum bytes");
        let c = t.put("c.json", "other bytes");
        let missing = t.store.dir().join("missing.json");
        assert!(same_bytes(&a, &b));
        assert!(same_bytes(&a, &a));
        assert!(!same_bytes(&a, &c));
        assert!(!same_bytes(&a, &missing));
        assert!(!same_bytes(&missing, &missing));
    }

    /// The remove step replaces `old` with another file and then fails: `old` is no longer the
    /// file `new` names, so the rollback must not run — `new` keeps the original bytes, `old`
    /// the other bytes, the result is `Failed`. (A guard that only asks "does `old` exist"
    /// would remove `new`, the only copy of the original.)
    #[test]
    fn rename_keeps_new_when_old_was_replaced_before_the_remove_failed() {
        let t = TempStore::new("move-old-replaced");
        let drum = t.put("drum.json", "drum bytes");
        let kick = t.store.dir().join("kick.json");
        let result = move_no_replace_with(&drum, &kick, |p| {
            std::fs::remove_file(p)?;
            std::fs::write(p, "other bytes")?;
            Err(std::io::Error::other("remove failed"))
        });
        assert!(
            matches!(result, Err(RenameError::Failed(PresetError::Io(..)))),
            "{result:?}"
        );
        assert_eq!(std::fs::read(&kick).expect("new"), b"drum bytes");
        assert_eq!(std::fs::read(&drum).expect("old"), b"other bytes");
    }
}
