//! The kept light / dark mode through `SauceApp`: dark by default, kept in the settings file,
//! the older value kept after a failed write. Each app is built as the plug-in editor builds it
//! (`with_kept`), on [`Regions::REFERENCE`](crate::regions::Regions::REFERENCE) (these tests
//! read no pixels) but on a holder of the test's own over a temporary folder
//! ([`TempFolder`]); no test touches the process's holder or the user's folder.

use std::sync::Arc;

use super::SauceApp;
use crate::backend::{EqSnapshot, MockBackend};
use crate::settings::KeptHolder;
use crate::settings::kept::tests::TempFolder;
use crate::theme::Mode;

/// A bell at 1 kHz +6 dB in slot 1, the rest default.
pub(crate) fn one_bell() -> EqSnapshot {
    let mut s = EqSnapshot::default();
    s.bands[0].used = true;
    s.bands[0].params = sauceeq_dsp::band::BandParams {
        freq_hz: 1000.0,
        gain_db: 6.0,
        ..sauceeq_dsp::band::BandParams::default_for(sauceeq_dsp::band::Shape::Bell)
    };
    s
}

/// Two windows on one holder; B drawn twice in
/// dark on a renderer that keeps its tree's caches, a flip in A, then B's next frame equals byte
/// for byte a fresh B in light — and after A's flip back, a fresh B in dark.
#[test]
fn open_windows_next_frame() {
    use crate::mode_cache_product_tests::Window;
    let t = TempFolder::new("frame");
    let holder = t.holder();
    let product = |holder: Option<&KeptHolder>, mode: Mode| {
        let app = SauceApp::new(Arc::new(MockBackend::new(one_bell())));
        match holder {
            Some(h) => app.with_kept(h.clone()),
            None => app.with_mode(mode),
        }
    };
    let size = crate::scenes::REFERENCE_SIZE;
    let window = |app| Window::new(app, size, 1.0, None);
    let mut a = product(Some(&holder), Mode::Dark);
    let mut b = window(product(Some(&holder), Mode::Dark));
    let _ = b.screenshot();
    let dark = b.screenshot();
    assert!(
        dark == window(product(None, Mode::Dark)).screenshot(),
        "B dark"
    );
    a.set_mode(Mode::Light);
    let flipped = b.screenshot();
    assert!(flipped != dark, "B changed with no input to B");
    let light = window(product(None, Mode::Light)).screenshot();
    assert!(flipped == light, "B's next frame is a fresh B in light");
    a.set_mode(Mode::Dark);
    assert!(b.screenshot() == dark, "and back: a fresh B in dark");
}

/// Tests and scenes never touch the process's holder: outside its definition no file of this
/// crate calls it (the plug-in editor is its one caller).
#[test]
fn nothing_here_takes_the_process_holder() {
    // Spelled in two parts so this file is not a caller itself.
    let needle = ["KeptHolder", "::process()"].concat();
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut stack = vec![src.clone()];
    let mut callers = Vec::new();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("src").flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).expect("read");
                let code = text.lines().filter(|l| !l.trim_start().starts_with("//"));
                if code.filter(|l| l.contains(&needle)).count() > 0 {
                    callers.push(path.strip_prefix(&src).expect("in src").to_owned());
                }
            }
        }
    }
    assert_eq!(callers, Vec::<std::path::PathBuf>::new());
}
