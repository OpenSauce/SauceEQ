//! The kept settings' holder and the mode's field. Every
//! file test runs in a folder of its own under `std::env::temp_dir()`, removed at the end
//! ([`TempFolder`]); none touches `$HOME`, `$XDG_CONFIG_HOME` or the process's holder.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::settings::Settings;

/// A fresh folder under the system temp dir (`<root>/sauceeq`, created only by a write or
/// [`TempFolder::made`]), removed with everything in it on drop.
pub(crate) struct TempFolder {
    root: PathBuf,
    pub(crate) dir: PathBuf,
}

impl TempFolder {
    pub(crate) fn new(tag: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "sauceeq-mode-test-{}-{tag}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("sauceeq");
        TempFolder { root, dir }
    }

    /// The settings file in the folder.
    pub(crate) fn file(&self) -> SettingsFile {
        SettingsFile::in_folder(self.dir.clone())
    }

    /// A fresh holder on the folder's file, as a new process's.
    pub(crate) fn holder(&self) -> KeptHolder {
        KeptHolder::on_file(Some(self.file()))
    }

    /// The file's text with `mode` written in place of the field, as another process writes it.
    pub(crate) fn keep(&self, mode: Option<Mode>) {
        let file = self.file();
        file.update(|s| s.mode = mode).expect("write");
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        // A test that took permissions away gives them back first.
        let _ = set_mode(&self.dir.join(crate::settings::FILE_NAME), 0o644);
        let _ = set_mode(&self.dir, 0o755);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// `path`'s permission bits. Elsewhere than on unix only the owner's write bit is kept, as the
/// read-only attribute; the permission tests then find it not enforced and say they skip (as
/// they do for a user who can write anyway).
pub(crate) fn set_mode(path: &std::path::Path, bits: u32) -> io::Result<()> {
    #[cfg(unix)]
    let permissions = {
        use std::os::unix::fs::PermissionsExt;
        std::fs::Permissions::from_mode(bits)
    };
    #[cfg(not(unix))]
    let permissions = {
        let mut permissions = std::fs::metadata(path)?.permissions();
        permissions.set_readonly(bits & 0o200 == 0);
        permissions
    };
    std::fs::set_permissions(path, permissions)
}

/// The field: `"dark"` / `"light"` in the file, fields in name order; a missing field or any
/// other value reads as none kept; none kept writes no field (so the window-only text stays
/// byte-equal to the window file's pinned text).
#[test]
fn the_mode_field_reads_writes_and_ignores_other_values() {
    let light = Settings {
        mode: Some(Mode::Light),
        ..Settings::default()
    };
    assert_eq!(
        light.to_text(),
        "{\n  \"format\": 1,\n  \"mode\": \"light\",\n  \"window\": {}\n}\n"
    );
    assert_eq!(Settings::parse(&light.to_text()), light);
    let dark = Settings::parse("{\"format\": 1, \"mode\": \"dark\"}");
    assert_eq!(dark.mode, Some(Mode::Dark));
    for other in [
        "\"Light\"",
        "\"blue\"",
        "\"\"",
        "1",
        "true",
        "null",
        "[\"light\"]",
    ] {
        let text = format!("{{\"format\": 1, \"mode\": {other}}}");
        assert_eq!(Settings::parse(&text).mode, None, "{other}");
    }
    assert_eq!(Settings::parse("{\"format\": 1}").mode, None, "missing");
    assert_eq!(
        Settings::parse("{\"format\": 2, \"mode\": \"light\"}").mode,
        None,
        "another format"
    );
    assert_eq!(
        Settings::default().to_text(),
        "{\n  \"format\": 1,\n  \"window\": {}\n}\n"
    );
}

/// One value's write keeps the other (the file's read-modify-write).
#[test]
fn a_mode_write_keeps_the_window_and_a_window_write_keeps_the_mode() {
    let t = TempFolder::new("keeps");
    let file = t.file();
    let window = Settings::parse(
        "{\"format\": 1, \"window\": {\"100\": {\"height\": 800.0, \"scaling\": 150, \"width\": 1400.0}}}",
    )
    .window;
    assert_ne!(window, Settings::default().window, "the fixture parses");
    file.update(|s| s.window = window.clone()).expect("write");
    t.holder().set_mode(Mode::Light).expect("write");
    let read = file.read();
    assert_eq!((read.mode, &read.window), (Some(Mode::Light), &window));
    file.update(|s| s.window = Settings::default().window)
        .expect("write");
    assert_eq!(file.read().mode, Some(Mode::Light));
}

/// Item 3: the first opening takes the kept value (dark with none); a later opening takes it
/// only if another process changed it since this holder last read or wrote it.
#[test]
fn a_later_opening_takes_only_another_processs_change() {
    let t = TempFolder::new("later");
    let holder = t.holder();
    assert_eq!(holder.mode(), Mode::Dark, "before any opening");
    assert_eq!(holder.open().mode, Mode::Dark, "none kept");
    // Another process keeps light: the next opening here follows.
    t.keep(Some(Mode::Light));
    assert_eq!(holder.open().mode, Mode::Light);
    // This process flips to dark and keeps it; a later opening reads its own value back.
    holder.set_mode(Mode::Dark).expect("write");
    assert_eq!(holder.open().mode, Mode::Dark);
    // The kept value lost (a file removed): the process's value stays.
    holder.set_mode(Mode::Light).expect("write");
    std::fs::remove_file(t.file().path()).expect("remove");
    assert_eq!(holder.open().mode, Mode::Light);
    // Another process writes dark: followed.
    t.keep(Some(Mode::Dark));
    assert_eq!(holder.open().mode, Mode::Dark);
    // A first opening on a kept value takes it.
    assert_eq!(t.holder().open().mode, Mode::Dark);
    t.keep(Some(Mode::Light));
    assert_eq!(t.holder().open().mode, Mode::Light);
}

/// Wakers: each registered waker is called once per change (a flip, an opening that follows
/// another process), none for a mode already held, none after its guard dropped.
#[test]
fn every_registered_waker_is_called_once_per_change() {
    use std::sync::atomic::AtomicUsize;
    let t = TempFolder::new("wake");
    let holder = t.holder();
    holder.open();
    let counts = [Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0))];
    let count = |i: usize| counts[i].load(Ordering::Relaxed);
    let guards: Vec<KeptWake> = counts
        .iter()
        .map(|c| {
            let c = Arc::clone(c);
            holder.on_change(move || {
                c.fetch_add(1, Ordering::Relaxed);
            })
        })
        .collect();
    holder.set_mode(Mode::Light).expect("write");
    assert_eq!((count(0), count(1)), (1, 1));
    holder.set_mode(Mode::Light).expect("unchanged");
    assert_eq!((count(0), count(1)), (1, 1), "a mode already held");
    t.keep(Some(Mode::Dark));
    assert_eq!(holder.open().mode, Mode::Dark);
    assert_eq!((count(0), count(1)), (2, 2), "an opening that follows");
    assert_eq!(holder.open().mode, Mode::Dark);
    assert_eq!(
        (count(0), count(1)),
        (2, 2),
        "an opening that changes nothing"
    );
    let mut guards = guards;
    drop(guards.remove(0));
    holder.set_mode(Mode::Light).expect("write");
    assert_eq!(
        (count(0), count(1)),
        (2, 3),
        "a dropped guard's waker is gone"
    );
}

/// A private holder reads and writes nothing and shares with nothing.
#[test]
fn a_private_holder_keeps_nothing() {
    let a = KeptHolder::private(Kept { mode: Mode::Light });
    assert_eq!(a.open().mode, Mode::Light);
    a.set_mode(Mode::Dark).expect("no file");
    assert_eq!(a.mode(), Mode::Dark);
    assert!(a.shares(&a.clone()));
    assert!(!a.shares(&KeptHolder::private(Kept { mode: Mode::Dark })));
    assert_eq!(DEFAULT_MODE, Mode::Dark, "dark by default");
    assert_eq!(Kept::DEFAULT, Kept { mode: Mode::Dark });
}

/// One process: a mode change and a window-size default written at the same
/// moment from two threads (two windows) both survive, round after round — the holder's write
/// and `SettingsFile::update` share the file's write lock.
#[test]
fn fix_kept_lock_a_mode_change_and_a_size_default_both_survive() {
    use crate::window::{SystemScale, UiSize, WindowState};
    use std::sync::{Arc, Barrier};
    const ROUNDS: u32 = 150;
    let t = TempFolder::new("one-process");
    let holder = t.holder();
    let file = t.file();
    let state = |i: u32| {
        WindowState::default()
            .rescaled(SystemScale::new(1.0))
            .resized(UiSize {
                width: 1000.0 + f64::from(i),
                height: 700.0,
            })
    };
    let mode = |i: u32| {
        if i.is_multiple_of(2) {
            Mode::Light
        } else {
            Mode::Dark
        }
    };
    // Each round: all three start together, the two writers write, all three meet, the main
    // thread reads.
    let barrier = Arc::new(Barrier::new(3));
    let flipper = {
        let (holder, barrier) = (holder.clone(), Arc::clone(&barrier));
        std::thread::spawn(move || {
            for i in 0..ROUNDS {
                barrier.wait();
                holder.set_mode(mode(i)).expect("written");
                barrier.wait();
            }
        })
    };
    let sizer = {
        let (file, barrier) = (file.clone(), Arc::clone(&barrier));
        std::thread::spawn(move || {
            for i in 0..ROUNDS {
                barrier.wait();
                file.update(|s| s.window.record(&state(i)))
                    .expect("written");
                barrier.wait();
            }
        })
    };
    let mut lost = Vec::new();
    for i in 0..ROUNDS {
        barrier.wait();
        barrier.wait();
        let read = file.read();
        let mut want = Settings::default();
        want.window.record(&state(i));
        if read.mode != Some(mode(i)) || read.window != want.window {
            lost.push(i);
        }
    }
    flipper.join().expect("flipper");
    sizer.join().expect("sizer");
    assert_eq!(lost, Vec::<u32>::new(), "rounds that lost a field");
}
