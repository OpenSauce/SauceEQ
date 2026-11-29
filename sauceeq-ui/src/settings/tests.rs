//! Settings file tests. Every
//! file test runs in a folder of its own under `std::env::temp_dir()`, removed at the end
//! ([`TempFolder`]); none touches `$HOME` or `$XDG_CONFIG_HOME` or sets an environment variable.

use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::*;
use crate::window::{Saved, Scaling, Step, SystemScale, UiSize, WindowState};

/// A fresh folder under the system temp dir, removed with everything in it on drop. The folder
/// itself is created only by a write (or by [`TempFolder::made`]).
struct TempFolder {
    root: PathBuf,
    file: SettingsFile,
}

impl TempFolder {
    fn new(tag: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "sauceeq-settings-test-{}-{tag}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let file = SettingsFile::in_folder(root.join("sauceeq"));
        TempFolder { root, file }
    }

    /// The folder, created.
    fn made(&self) -> PathBuf {
        let dir = self.file.dir.clone();
        std::fs::create_dir_all(&dir).expect("folder");
        dir
    }

    /// The names in the folder, sorted.
    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.file.dir)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        // A test that made the folder read-only gives it back first.
        let _ = set_mode(&self.file.dir, 0o755);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn set_mode(path: &std::path::Path, mode: u32) -> io::Result<()> {
    crate::settings::kept::tests::set_mode(path, mode)
}

fn sys(s: f64) -> SystemScale {
    SystemScale::new(s)
}

fn step(percent: u16) -> Scaling {
    Scaling::Step(Step::from_percent(percent).expect("a step on the list"))
}

/// The state a user left at `size` and `scaling` on a system scale of `s`.
fn chosen(s: f64, width: f64, height: f64, scaling: Scaling) -> WindowState {
    WindowState::default()
        .rescaled(sys(s))
        .with_scaling(scaling)
        .expect("fits")
        .resized(UiSize { width, height })
}

/// Settings holding the defaults of `states`.
fn holding(states: &[WindowState]) -> Settings {
    let mut settings = Settings::default();
    for st in states {
        settings.window.record(st);
    }
    settings
}

#[test]
fn the_text_is_pinned_and_round_trips() {
    assert_eq!(
        Settings::default().to_text(),
        "{\n  \"format\": 1,\n  \"window\": {}\n}\n"
    );
    let settings = holding(&[
        chosen(1.0, 1400.0, 800.0, step(150)),
        chosen(2.0, 1187.0, 712.0, Scaling::MonitorDefault),
    ]);
    let text = settings.to_text();
    assert_eq!(
        text,
        "{\n  \"format\": 1,\n  \"window\": {\n    \"100\": {\n      \"height\": 800.0,\n      \
         \"scaling\": 150,\n      \"width\": 1400.0\n    },\n    \"200\": {\n      \"height\": \
         712.0,\n      \"scaling\": \"monitor_default\",\n      \"width\": 1187.0\n    }\n  }\n}\n"
    );
    assert_eq!(Settings::parse(&text), settings);
}

#[test]
fn a_bad_whole_file_reads_as_the_defaults() {
    for text in [
        "",
        "   \n",
        "{not json",
        "null",
        "42",
        "[]",
        "\"window\"",
        r#"{"format": 1, "window": {"100": {"width": NaN}}}"#,
        r#"{"format": 1, "window": {"100": {"width": Infinity}}}"#,
        r#"{"format": 2, "window": {"100": {"width": 1500}}}"#,
        r#"{"format": "one", "window": {"100": {"width": 1500}}}"#,
        r#"{"format": 1.0, "window": {"100": {"width": 1500}}}"#,
        r#"{"format": 1, "window": {"100": {"width": 1500}}"#,
        // Out of range for the parser: the whole file fails.
        r#"{"window": {"100": {"width": 1e999, "height": 800}}}"#,
    ] {
        assert_eq!(Settings::parse(text), Settings::default(), "{text:?}");
    }
    // The integer 1 and a missing format read; an unknown field is ignored.
    for text in [
        r#"{"format": 1, "window": {"100": {"width": 1500}}}"#,
        r#"{"window": {"100": {"width": 1500}}, "later": {"mode": "light"}}"#,
    ] {
        let saved = Settings::parse(text).window.saved(sys(1.0));
        assert_eq!(saved.width, Some(1500.0), "{text}");
    }
    // A `window` field that is not an object: no defaults, the rest of the file still reads.
    let s = Settings::parse(r#"{"format": 1, "window": [1, 2]}"#);
    assert_eq!(s, Settings::default());
}

#[test]
fn the_folder_is_the_preset_stores_parent() {
    let os = |s: &str| Some(OsStr::new(s).to_owned());
    let at = |xdg: Option<std::ffi::OsString>, home: Option<std::ffi::OsString>| {
        folder(xdg.as_deref(), home.as_deref())
    };
    // An absolute XDG_CONFIG_HOME on this platform (Windows needs a drive).
    let x = if cfg!(windows) {
        "C:/x/config"
    } else {
        "/x/config"
    };
    assert_eq!(
        at(os(x), os("/home/u")),
        Some(PathBuf::from(format!("{x}/sauceeq")))
    );
    assert_eq!(
        at(os("relative"), os("/home/u")),
        Some(PathBuf::from("/home/u/.config/sauceeq"))
    );
    assert_eq!(
        at(os(""), os("/home/u")),
        Some(PathBuf::from("/home/u/.config/sauceeq"))
    );
    assert_eq!(at(None, os("")), None);
    assert_eq!(at(None, None), None);
    let file = SettingsFile::in_folder(PathBuf::from("/x/config/sauceeq"));
    assert_eq!(
        file.path(),
        PathBuf::from("/x/config/sauceeq/settings.json")
    );
}

#[test]
fn a_write_reads_back_and_leaves_no_temporary_file() {
    let t = TempFolder::new("roundtrip");
    assert_eq!(t.file.read(), Settings::default(), "no folder yet");
    let a = chosen(1.0, 1400.0, 800.0, step(150));
    t.file
        .update(|s| s.window.record(&a))
        .expect("the folder is made and written");
    assert_eq!(t.names(), ["settings.json"]);
    assert_eq!(t.file.read(), holding(&[a]));
    // Read-modify-write: a second value keeps the first.
    let b = chosen(2.0, 1000.0, 600.0, Scaling::MonitorDefault);
    t.file.update(|s| s.window.record(&b)).expect("written");
    assert_eq!(t.file.read(), holding(&[a, b]));
    assert_eq!(t.names(), ["settings.json"]);
}

#[test]
fn a_corrupt_oversized_or_wrong_typed_file_reads_as_the_defaults() {
    let t = TempFolder::new("corrupt");
    let dir = t.made();
    let path = dir.join(FILE_NAME);
    for bytes in [
        b"{\"format\": 1, \"window\": {\"100\": {\"wid".to_vec(),
        vec![0xFF, 0xFE, 0x00, 0x7B],
        b"\0\0\0\0".to_vec(),
    ] {
        std::fs::write(&path, &bytes).expect("write");
        assert_eq!(t.file.read(), Settings::default(), "{bytes:?}");
    }
    // Over the cap: a valid file padded past MAX_BYTES is not read.
    let valid = holding(&[chosen(1.0, 1400.0, 800.0, step(150))]).to_text();
    let mut big = valid.clone();
    big.push_str(&" ".repeat(usize::try_from(MAX_BYTES).expect("small")));
    std::fs::write(&path, big).expect("write");
    assert_eq!(t.file.read(), Settings::default(), "oversized");
    // At the cap it is read.
    let mut at_cap = valid.clone();
    at_cap.push_str(&" ".repeat(usize::try_from(MAX_BYTES).expect("small") - valid.len()));
    std::fs::write(&path, &at_cap).expect("write");
    assert_eq!(at_cap.len() as u64, MAX_BYTES);
    assert_ne!(t.file.read(), Settings::default(), "at the cap");
    // A folder in the file's place.
    std::fs::remove_file(&path).expect("remove");
    std::fs::create_dir(&path).expect("a folder named settings.json");
    assert_eq!(t.file.read(), Settings::default(), "a folder");
    // …and a write over it fails without a panic and without a leftover.
    assert!(t.file.update(|_| ()).is_err());
    assert_eq!(t.names(), ["settings.json"]);
}

// Unix only: a FIFO (`mkfifo`) is a unix file type.
#[cfg(unix)]
#[test]
fn a_fifo_in_the_files_place_reads_as_the_defaults_without_blocking() {
    let t = TempFolder::new("fifo");
    let path = t.made().join(FILE_NAME);
    let made = std::process::Command::new("mkfifo")
        .arg(&path)
        .status()
        .expect("mkfifo runs");
    assert!(made.success(), "mkfifo");
    // Opening a FIFO for reading blocks until a writer comes: run the read on a thread and
    // give it a deadline, so a regression fails here instead of hanging the test run.
    let file = t.file.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(file.read());
    });
    let read = rx.recv_timeout(std::time::Duration::from_secs(5));
    if read.is_err() {
        // Unblock the reader before failing, so the thread ends.
        let _ = std::fs::OpenOptions::new().write(true).open(&path);
    }
    assert_eq!(read, Ok(Settings::default()), "the FIFO is never opened");
}

// Unix only: a symlink on Windows needs a privilege a test runner may not hold.
#[cfg(unix)]
#[test]
fn a_symlink_to_a_regular_file_is_followed() {
    let t = TempFolder::new("symlink");
    let dir = t.made();
    let target = dir.join("elsewhere.json");
    let settings = holding(&[chosen(1.25, 1300.0, 700.0, step(200))]);
    std::fs::write(&target, settings.to_text()).expect("write");
    std::os::unix::fs::symlink(&target, dir.join(FILE_NAME)).expect("symlink");
    assert_eq!(t.file.read(), settings);
}

#[test]
fn a_read_only_folder_keeps_the_defaults_without_a_panic() {
    let t = TempFolder::new("readonly");
    let dir = t.made();
    set_mode(&dir, 0o555).expect("read-only");
    // A user that can write anyway (root) cannot test this: say so instead of passing silently.
    if std::fs::write(dir.join("probe"), b"").is_ok() {
        let _ = std::fs::remove_file(dir.join("probe"));
        eprintln!("read-only folder not enforced for this user: case skipped");
        return;
    }
    let a = chosen(1.0, 1400.0, 800.0, step(150));
    assert!(t.file.update(|s| s.window.record(&a)).is_err());
    assert_eq!(t.file.read(), Settings::default());
    set_mode(&dir, 0o755).expect("writable again");
    assert!(t.names().is_empty(), "no temporary file left");
}

#[test]
fn two_writers_leave_a_whole_file() {
    let t = TempFolder::new("writers");
    let file = t.file.clone();
    // Each writer records its own system scale over and over; a reader checks every read is a
    // whole file (one of the writers' texts, never a torn one).
    let writers: Vec<_> = [1.0, 2.0, 1.5, 1.25]
        .into_iter()
        .enumerate()
        .map(|(w, s)| {
            let file = file.clone();
            std::thread::spawn(move || {
                for i in 0..60 {
                    let st = chosen(s, 1000.0 + f64::from(i), 600.0 + w as f64, step(150));
                    file.update(|set| set.window.record(&st)).expect("written");
                }
            })
        })
        .collect();
    let path = file.path();
    // The reader reads until the writers are done (one more read after it sees the flag), so a
    // slow first write (an fsync on a disk) cannot leave it with no read of the file; the cap
    // ends it even if a writer hangs.
    let done = Arc::new(AtomicBool::new(false));
    let reader_done = Arc::clone(&done);
    let reader = std::thread::spawn(move || {
        let cap = Instant::now() + Duration::from_secs(60);
        let mut whole = 0;
        loop {
            let finished = reader_done.load(Ordering::Acquire);
            if let Ok(text) = std::fs::read_to_string(&path) {
                let parsed: Value = serde_json::from_str(&text).expect("never torn");
                assert_eq!(parsed["format"], 1, "{text}");
                whole += 1;
            }
            if finished || Instant::now() >= cap {
                break;
            }
            std::thread::yield_now();
        }
        whole
    });
    for w in writers {
        w.join().expect("writer");
    }
    done.store(true, Ordering::Release);
    let whole = reader.join().expect("reader");
    assert!(whole > 0, "the reader saw the file");
    // The file is whole and each writer's last value is one of its own.
    let last = t.file.read();
    for (w, s) in [1.0, 2.0, 1.5, 1.25].into_iter().enumerate() {
        let saved = last.window.saved(sys(s));
        if let Some(h) = saved.height {
            assert_eq!(h, 600.0 + w as f64, "writer {w}'s own entry");
        }
    }
    assert_eq!(t.names(), ["settings.json"], "no temporary file left");
}

#[test]
fn nothing_non_finite_is_written() {
    let t = TempFolder::new("finite");
    // The model's state cannot hold a non-finite size (window tests); the writer drops one
    // anyway: a NaN in a `Saved` the file holds is left out, never written as `null`.
    let mut settings =
        Settings::parse(r#"{"window": {"100": {"width": 1400, "height": 800, "scaling": 150}}}"#);
    settings
        .window
        .record(&WindowState::default().rescaled(sys(2.0)).resized(UiSize {
            width: f64::NAN,
            height: f64::INFINITY,
        }));
    let text = settings.to_text();
    for word in ["null", "NaN", "nan", "inf"] {
        assert!(!text.contains(word), "{text}");
    }
    t.file.update(|s| *s = settings.clone()).expect("written");
    assert_eq!(t.file.read(), settings);
    assert_eq!(
        t.file.read().window.saved(sys(1.0)),
        Saved {
            width: Some(1400.0),
            height: Some(800.0),
            scaling: Some(step(150)),
        }
    );
}

/// Two processes: a writer waits while another process holds the folder lock
/// between its read and its rename, then reads the other's write: both fields survive.
#[test]
// Unix only: on Windows a folder cannot be opened as a file, so there is no folder lock and
// writers rely on the process lock alone (the test below).
#[cfg(unix)]
fn fix_kept_lock_a_writer_waits_for_another_processs_write() {
    let t = TempFolder::new("other-process");
    let dir = t.made();
    let a = chosen(1.0, 1400.0, 800.0, step(150));
    let b = chosen(2.0, 1200.0, 700.0, step(100));
    // The other process: its own file value on the same path, the folder locked, the file read.
    let other = SettingsFile::in_folder(dir.clone());
    let held = lock_folder(&dir).expect("the temp file system takes locks");
    let mut theirs = other.read();
    let writer = {
        let file = t.file.clone();
        // A 10 s wait, not `LOCK_WAIT`: the test's margin must not depend on the machine's load
        // (review C1); the product's wait is pinned by the test below.
        std::thread::spawn(move || {
            file.locked_within(true, Duration::from_secs(10))
                .update(|s| s.window.record(&a))
        })
    };
    std::thread::sleep(Duration::from_millis(50));
    assert!(
        !writer.is_finished(),
        "the writer waits for the other process"
    );
    assert_eq!(
        t.file.read(),
        Settings::default(),
        "nothing written meanwhile"
    );
    theirs.window.record(&b);
    other.write(&theirs.to_text()).expect("written");
    drop(held);
    writer.join().expect("writer").expect("written");
    assert_eq!(t.file.read(), holding(&[a, b]), "both fields");
    assert_eq!(t.names(), ["settings.json"], "no side or temporary file");
}

/// A folder lock that cannot be taken — held past [`LOCK_WAIT`] by another
/// process, or not a folder at all — never fails the write: it lands, unlocked, after at most
/// the wait.
#[test]
// Unix only: on Windows a folder cannot be opened as a file, so there is no folder lock and
// writers rely on the process lock alone (the test below).
#[cfg(unix)]
fn fix_kept_lock_an_unavailable_lock_still_lets_the_write_land() {
    assert_eq!(LOCK_WAIT, Duration::from_millis(200), "the pinned wait");
    let t = TempFolder::new("unlocked");
    let dir = t.made();
    let a = chosen(1.0, 1400.0, 800.0, step(150));
    let held = lock_folder(&dir).expect("the temp file system takes locks");
    let start = Instant::now();
    t.file
        .update(|s| s.window.record(&a))
        .expect("written without the lock");
    let waited = start.elapsed();
    drop(held);
    assert!(
        waited >= LOCK_WAIT && waited < LOCK_WAIT + Duration::from_secs(2),
        "{waited:?}"
    );
    assert_eq!(t.file.read(), holding(&[a]));
    // A path that is not a folder is never opened: no lock, at once.
    let start = Instant::now();
    assert!(lock_folder(&t.file.path()).is_none());
    assert!(lock_folder(&dir.join("missing")).is_none());
    assert!(start.elapsed() < LOCK_WAIT, "no wait without a folder");
    assert_eq!(t.names(), ["settings.json"]);
}

/// Without the folder lock, two writers of one process still take turns (the
/// process lock): the later one reads the earlier one's write, so both fields survive.
#[test]
fn fix_kept_lock_without_the_folder_lock_one_process_still_takes_turns() {
    let t = TempFolder::new("no-folder-lock");
    let dir = t.made();
    let a = chosen(1.0, 1400.0, 800.0, step(150));
    let b = chosen(2.0, 1200.0, 700.0, step(100));
    // Another process keeps the folder locked: both writers go ahead without it after the wait.
    // On Windows there is no folder lock at all (above), so the writers have only the process lock.
    let held = lock_folder(&dir);
    assert!(
        held.is_some() || cfg!(windows),
        "the temp file system takes locks"
    );
    let first = {
        let file = t.file.clone();
        std::thread::spawn(move || {
            file.update(|s| {
                // Between its read and its write; a second writer that read now would lose this.
                std::thread::sleep(Duration::from_millis(100));
                s.window.record(&a);
            })
        })
    };
    std::thread::sleep(Duration::from_millis(20));
    let second = {
        let file = t.file.clone();
        std::thread::spawn(move || file.update(|s| s.window.record(&b)))
    };
    first.join().expect("first").expect("written");
    second.join().expect("second").expect("written");
    drop(held);
    assert_eq!(t.file.read(), holding(&[a, b]), "both fields");
}
