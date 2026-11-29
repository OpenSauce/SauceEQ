//! [`Store`]: the directory of preset files. One `<name>.json` per
//! preset ([`super::file`]); the default marker is the one-line text file `default-preset` beside
//! the directory. The store creates nothing until the first save. Every call does its file IO on
//! the calling thread: the editor's UI thread (`SauceApp::update`, the editor's construction),
//! never `process`.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use super::{BUILT_IN, Preset, PresetError, file};

/// Longest preset name, characters (after trimming).
pub const NAME_MAX_CHARS: usize = 64;
/// File name of the default marker, beside the presets directory.
pub const DEFAULT_MARKER: &str = "default-preset";
/// Extension of a preset file.
const EXTENSION: &str = "json";

/// What [`Store::list`] found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    /// [`BUILT_IN`] first, then every readable preset's name sorted without regard to case.
    pub names: Vec<String>,
    /// Preset files that could not be read, by name, with why (left untouched on disk).
    pub skipped: Vec<(String, PresetError)>,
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

/// `name` trimmed, if it is a valid preset name: 1–[`NAME_MAX_CHARS`] characters, no `/`, `\`,
/// NUL or control character, no leading `.`.
///
/// # Errors
/// [`PresetError::InvalidName`] otherwise.
pub fn valid_name(name: &str) -> Result<&str, PresetError> {
    let name = name.trim();
    let bad_char = |c: char| matches!(c, '/' | '\\') || c.is_control();
    let len = name.chars().count();
    if (1..=NAME_MAX_CHARS).contains(&len) && !name.starts_with('.') && !name.contains(bad_char) {
        Ok(name)
    } else {
        Err(PresetError::InvalidName)
    }
}

/// Whether `name` is the built-in entry's, in any case (no file may take it).
fn is_built_in(name: &str) -> bool {
    name.eq_ignore_ascii_case(BUILT_IN)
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

    /// [`BUILT_IN`], then the readable presets sorted without regard to case. A file that does
    /// not read is skipped and reported; a missing directory lists the built-in alone. Files
    /// without the `.json` extension, hidden files and names that are not valid are not presets.
    #[must_use]
    pub fn list(&self) -> Listing {
        let mut listing = Listing {
            names: vec![BUILT_IN.to_owned()],
            skipped: Vec::new(),
        };
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return listing,
            Err(e) => {
                let dir = self.dir.display().to_string();
                listing.skipped.push((dir, PresetError::from(e)));
                return listing;
            }
        };
        let mut names = Vec::new();
        for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
            if path.extension() != Some(OsStr::new(EXTENSION)) {
                continue;
            }
            let stem = path.file_stem().and_then(OsStr::to_str);
            let Some(name) = stem.filter(|s| valid_name(s) == Ok(s)) else {
                continue;
            };
            let read = if is_built_in(name) {
                Err(PresetError::BuiltIn)
            } else {
                self.load(name).map(|_| ())
            };
            match read {
                Ok(()) => names.push(name.to_owned()),
                Err(e) => listing.skipped.push((name.to_owned(), e)),
            }
        }
        names.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then(a.cmp(b)));
        listing.names.extend(names);
        listing.skipped.sort_by(|a, b| a.0.cmp(&b.0));
        listing
    }

    /// The preset `name`: [`Preset::default`] for [`BUILT_IN`], else its file read
    /// ([`file::read`]).
    ///
    /// # Errors
    /// [`PresetError::InvalidName`], [`PresetError::NotFound`], or the file's read error.
    pub fn load(&self, name: &str) -> Result<Preset, PresetError> {
        let name = valid_name(name)?;
        if is_built_in(name) {
            return Ok(Preset::default());
        }
        file::read(&std::fs::read_to_string(self.path_of(name))?)
    }

    /// Writes `preset` as `name` (over an existing file of that name): to a temporary file in the
    /// directory, then renamed over it, so a reader never sees half a file. Creates the
    /// directory on the first save.
    ///
    /// # Errors
    /// [`PresetError::InvalidName`], [`PresetError::BuiltIn`], or the file-system error.
    pub fn save(&self, name: &str, preset: &Preset) -> Result<(), PresetError> {
        let name = valid_name(name)?;
        if is_built_in(name) {
            return Err(PresetError::BuiltIn);
        }
        std::fs::create_dir_all(&self.dir)?;
        let temp = self.dir.join(format!(".{name}.{}.tmp", std::process::id()));
        let written = std::fs::write(&temp, file::write(preset))
            .and_then(|()| std::fs::rename(&temp, self.path_of(name)));
        if written.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        Ok(written?)
    }

    /// Deletes the preset file `name`.
    ///
    /// # Errors
    /// [`PresetError::InvalidName`], [`PresetError::BuiltIn`], [`PresetError::NotFound`], or the
    /// file-system error.
    pub fn delete(&self, name: &str) -> Result<(), PresetError> {
        let name = valid_name(name)?;
        if is_built_in(name) {
            return Err(PresetError::BuiltIn);
        }
        Ok(std::fs::remove_file(self.path_of(name))?)
    }

    /// The preset set as default: the marker's line, if it names [`BUILT_IN`] or a preset file
    /// that exists; `None` without a marker or when it names a missing preset.
    #[must_use]
    pub fn default_name(&self) -> Option<String> {
        let text = std::fs::read_to_string(self.marker()).ok()?;
        let name = valid_name(text.lines().next()?).ok()?;
        if is_built_in(name) {
            return Some(BUILT_IN.to_owned());
        }
        self.path_of(name).is_file().then(|| name.to_owned())
    }

    /// Sets the default preset to `name` (the marker written, its directory created), or clears
    /// it (`None`: the marker removed; no marker is fine).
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
        let name = valid_name(name)?;
        if let Some(parent) = marker.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        Ok(std::fs::write(&marker, format!("{name}\n"))?)
    }
}
