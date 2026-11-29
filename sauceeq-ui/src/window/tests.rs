//! Tests for the window's size and scaling model. Every expected
//! number is a literal: the manual's step list, the note's minimum and the review's
//! ceiling, or a product worked out by hand in the comment beside it.

use std::collections::BTreeMap;

use super::*;

fn sys(s: f64) -> SystemScale {
    SystemScale::new(s)
}

fn ui(width: f64, height: f64) -> UiSize {
    UiSize { width, height }
}

fn px(width: f64, height: f64) -> PhysicalSize {
    PhysicalSize { width, height }
}

/// The window at the reference size 1187 × 712 (no longer the default since A2P-02): the
/// fixture the scaling arithmetic below is worked at, so its hand-worked numbers stay.
fn reference() -> WindowState {
    WindowState::default().resized(ui(1187.0, 712.0))
}

fn step(percent: u16) -> Scaling {
    Scaling::Step(Step::from_percent(percent).expect("a step on the list"))
}

/// The rows of `state` once the system scale is `s` (the state is clamped at it first).
fn rows(state: &WindowState, s: f64, monitor: Option<PhysicalSize>) -> Vec<ScalingRow> {
    scaling_rows(&state.rescaled(sys(s)), monitor).collect()
}

fn percents(rows: &[ScalingRow]) -> Vec<u16> {
    rows.iter().map(|r| r.percent).collect()
}

fn session(pairs: &[(&str, f64)]) -> Saved {
    let map: BTreeMap<String, f64> = pairs.iter().map(|&(k, v)| (k.to_owned(), v)).collect();
    Saved::from_session(|k| map.get(k).copied())
}

/// The new-instance defaults in `text`, the settings file's `window` field (text that is not
/// JSON is none: the settings file's own tests cover a file that does not parse).
fn parse_file(text: &str) -> WindowFile {
    WindowFile::from_value(&serde_json::from_str(text).unwrap_or(Value::Null))
}

/// The `window` field's text as the settings file writes it (pretty JSON).
fn file_text(file: &WindowFile) -> String {
    serde_json::to_string_pretty(&file.to_value()).expect("finite numbers")
}

const ALL_PERCENTS: [u16; 8] = [100, 125, 150, 175, 200, 225, 250, 300];

// ---------------------------------------------------------------------------------------------
// the steps, the zoom, the monitor's default.
// ---------------------------------------------------------------------------------------------

#[test]
fn the_eight_absolute_steps() {
    // The manual's picture: 100, 125, 150, 175, 200, 225, 250, 300 %.
    let listed: Vec<u16> = Step::ALL.iter().map(|s| s.percent()).collect();
    assert_eq!(listed, ALL_PERCENTS);
    let scales: Vec<f64> = Step::ALL.iter().map(|s| s.scale()).collect();
    assert_eq!(scales, [1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 3.0]);
    for p in [0, 50, 99, 110, 176, 275, 301, 400, u16::MAX] {
        assert_eq!(Step::from_percent(p), None, "{p} % is not a step");
    }
}

#[test]
fn effective_scale_and_zoom() {
    // (system, step %, effective scale, zoom = step ÷ system)
    let cases: [(f64, u16, f64, f64); 18] = [
        (1.0, 100, 1.0, 1.0),
        (1.0, 150, 1.5, 1.5),
        (1.0, 300, 3.0, 3.0),
        (1.25, 100, 1.0, 0.8),
        (1.25, 125, 1.25, 1.0),
        (1.25, 150, 1.5, 1.2),
        (1.25, 250, 2.5, 2.0),
        (1.5, 100, 1.0, 0.666_666_666_666_666_6),
        (1.5, 150, 1.5, 1.0),
        (1.5, 225, 2.25, 1.5),
        (1.5, 300, 3.0, 2.0),
        (2.0, 100, 1.0, 0.5),
        (2.0, 150, 1.5, 0.75),
        (2.0, 200, 2.0, 1.0),
        (2.0, 300, 3.0, 1.5),
        (1.1, 100, 1.0, 0.909_090_909_090_909),
        (1.1, 150, 1.5, 1.363_636_363_636_363_6),
        (1.1, 225, 2.25, 2.045_454_545_454_545_3),
    ];
    for (s, p, effective, zoom) in cases {
        let scaling = step(p);
        assert_eq!(scaling.effective_scale(sys(s)), effective, "{p} % on {s}");
        let z = scaling.zoom(sys(s));
        assert!(
            (z - zoom).abs() < 1e-12,
            "{p} % on {s}: zoom {z}, want {zoom}"
        );
        // The state computes the same from the system scale it was clamped at.
        let st = resolve(
            session(&[(KEY_SCALING, f64::from(p))]),
            Saved::default(),
            sys(s),
        );
        assert_eq!(st.effective_scale(), effective, "{p} % on {s}");
        assert!((st.zoom() - zoom).abs() < 1e-12, "{p} % on {s}");
    }
    // The monitor's default: the system's own scale, zoom 1 (what the build does today).
    for s in [1.0, 1.25, 1.5, 2.0, 1.1] {
        assert_eq!(Scaling::MonitorDefault.effective_scale(sys(s)), s);
        assert_eq!(Scaling::MonitorDefault.zoom(sys(s)), 1.0);
        let st = WindowState::default().rescaled(sys(s));
        assert_eq!((st.effective_scale(), st.zoom()), (s, 1.0), "on {s}");
    }
}

#[test]
fn physical_size_is_ui_size_times_step() {
    let d = WindowState::default();
    assert_eq!(
        d.size(),
        ui(1312.0, 668.0),
        "no saved size = the default window"
    );
    assert_eq!(
        d.scaling(),
        Scaling::MonitorDefault,
        "no saved choice = the System choice"
    );
    // The arithmetic below at the reference window.
    let d = reference();
    assert_eq!(d.scaling(), Scaling::MonitorDefault);
    // System scale: 1187 × 712 × 1.25 = 1483.75 × 890; × 2 = 2374 × 1424.
    assert_eq!(d.physical_size(), px(1187.0, 712.0));
    assert_eq!(d.rescaled(sys(1.25)).physical_size(), px(1483.75, 890.0));
    assert_eq!(d.rescaled(sys(2.0)).physical_size(), px(2374.0, 1424.0));
    // A step is absolute: 150 % is 1780.5 × 1068 whatever the system scale.
    let chosen = d
        .with_scaling(step(150))
        .expect("150 % of 1187 × 712 is allowed");
    assert_eq!(chosen.size(), ui(1187.0, 712.0), "a step keeps the UI size");
    for s in [1.0, 1.25, 1.5, 2.0, 1.1] {
        let at = chosen.rescaled(sys(s));
        assert_eq!(at.physical_size(), px(1780.5, 1068.0), "on {s}");
    }
}

#[test]
fn monitor_default_row_at_each_system_scale() {
    let d = WindowState::default();
    for (s, marked) in [(1.0, 100), (1.25, 125), (1.5, 150), (2.0, 200)] {
        let r = rows(&d, s, None);
        assert_eq!(percents(&r), ALL_PERCENTS, "eight rows on {s}");
        for row in &r {
            let is_default = row.percent == marked;
            assert_eq!(row.monitor_default, is_default, "{} % on {s}", row.percent);
            assert_eq!(
                row.checked, is_default,
                "no choice = the System choice ({s})"
            );
            assert!(row.enabled, "nothing greyed without a monitor ({s})");
            let want = if is_default {
                Scaling::MonitorDefault
            } else {
                step(row.percent)
            };
            assert_eq!(row.scaling, want, "{} % on {s}", row.percent);
        }
    }
    // Off the list: 1.1 is a ninth row of its own, in order between 100 and 125.
    let r = rows(&d, 1.1, None);
    assert_eq!(percents(&r), [100, 110, 125, 150, 175, 200, 225, 250, 300]);
    assert!(r[1].monitor_default && r[1].checked);
    assert_eq!(r[1].scaling, Scaling::MonitorDefault);
    assert_eq!(
        r.iter().filter(|r| r.monitor_default || r.checked).count(),
        1
    );
    // A chosen step is the checked row; the marked row stays the system's.
    let chosen = d
        .rescaled(sys(1.25))
        .with_scaling(step(150))
        .expect("allowed");
    let r = rows(&chosen, 1.25, None);
    let checked: Vec<u16> = r.iter().filter(|r| r.checked).map(|r| r.percent).collect();
    let marked: Vec<u16> = r
        .iter()
        .filter(|r| r.monitor_default)
        .map(|r| r.percent)
        .collect();
    assert_eq!((checked, marked), (vec![150], vec![125]));
}

#[test]
fn choosing_the_marked_row_is_the_monitor_default() {
    let d = WindowState::default();
    let r = rows(&d, 1.25, None);
    let marked = r.iter().find(|r| r.monitor_default).expect("a marked row");
    let picked = d
        .rescaled(sys(1.25))
        .with_scaling(marked.scaling)
        .expect("allowed");
    assert_eq!(picked.scaling(), Scaling::MonitorDefault);
}

// ---------------------------------------------------------------------------------------------
// The system scale is an input (review condition 3): changing it under a choice.
// ---------------------------------------------------------------------------------------------

#[test]
fn the_system_scale_changing_under_a_chosen_step() {
    let chosen = reference().with_scaling(step(200)).expect("allowed");
    // The zoom is recomputed from the chosen step, never stored: 2 ÷ 1, 2 ÷ 1.25, 2 ÷ 2, 2 ÷ 2.5.
    for (s, zoom) in [(1.0, 2.0), (1.25, 1.6), (2.0, 1.0), (2.5, 0.8)] {
        let st = chosen.rescaled(sys(s));
        assert_eq!(st.scaling(), step(200), "the choice survives on {s}");
        assert_eq!(st.zoom(), zoom, "on {s}");
        assert_eq!(st.physical_size(), px(2374.0, 1424.0), "on {s}");
    }
    // The checked row stays 200 %; the marked row follows the system.
    let r = rows(&chosen, 2.0, None);
    let row200 = r.iter().find(|r| r.percent == 200).expect("200 % row");
    assert!(row200.checked && row200.monitor_default);
    let r = rows(&chosen, 1.5, None);
    assert!(
        r.iter()
            .find(|r| r.percent == 200)
            .is_some_and(|r| r.checked)
    );
    assert!(
        r.iter()
            .find(|r| r.percent == 150)
            .is_some_and(|r| r.monitor_default)
    );

    // The system scale follows the system: 1187 × 712 physical on 1.0, 2374 × 1424 on 2.0.
    let d = reference();
    assert_eq!(d.rescaled(sys(2.0)).physical_size(), px(2374.0, 1424.0));
    // … and is clamped again when the effective scale grows: 7000 × 4000 on 2.0 → 4096 × 4000.
    let wide = d.resized(ui(7000.0, 4000.0));
    assert_eq!(wide.size(), ui(7000.0, 4000.0));
    assert_eq!(wide.rescaled(sys(2.0)).size(), ui(4096.0, 4000.0));
    // A chosen step's effective scale does not move with the system: no clamp.
    let big = d
        .resized(ui(4000.0, 2000.0))
        .with_scaling(step(200))
        .expect("8000 × 4000 is under the ceiling");
    assert_eq!(big.rescaled(sys(3.0)).size(), ui(4000.0, 2000.0));
}

#[test]
fn the_system_scale_input_is_sanitised() {
    // Unknown (non-finite, zero, negative) → 1.0, the note's last resort.
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -0.0, -1.25] {
        assert_eq!(sys(bad).get(), 1.0, "{bad}");
    }
    // Clamped to 0.25 … 16.0 (the review's M1: wide enough for any real display, so the scale
    // the model clamps at is the one the window gets).
    assert_eq!(sys(0.1).get(), 0.25);
    assert_eq!(sys(5e-324).get(), 0.25);
    assert_eq!(sys(0.5).get(), 0.5);
    assert_eq!(sys(4.0).get(), 4.0);
    assert_eq!(sys(4.5).get(), 4.5);
    assert_eq!(sys(5.0).get(), 5.0);
    assert_eq!(sys(16.0).get(), 16.0);
    assert_eq!(sys(16.5).get(), 16.0);
    assert_eq!(sys(1e300).get(), 16.0);
    // Its row: whole percent.
    assert_eq!(sys(1.1).percent(), 110);
    assert_eq!(sys(1.25).percent(), 125);
    assert_eq!(sys(100.0 / 96.0).percent(), 104, "Xft.dpi 100");
    assert_eq!(
        sys(1.250_000_1).percent(),
        125,
        "a host's 1.25 with float noise"
    );
}

/// Every invariant a state must keep (the review's M1 and M2, condition 5).
fn assert_sound(st: &WindowState, what: &str) {
    let (size, phys) = (st.size(), st.physical_size());
    let (system, eff, zoom) = (st.system().get(), st.effective_scale(), st.zoom());
    assert!(
        size.width.is_finite() && size.height.is_finite() && size.width > 0.0 && size.height > 0.0,
        "{what}: {size:?}"
    );
    assert!(
        phys.width.is_finite() && phys.height.is_finite() && phys.width > 0.0 && phys.height > 0.0,
        "{what}: {phys:?}"
    );
    assert!(
        phys.width <= 8192.0 && phys.height <= 8192.0,
        "{what}: {phys:?}"
    );
    // The minimum holds unless the ceiling is lower (an effective scale above 8192 ÷ 920
    // ≈ 8.904): then the side is the ceiling's. The height's minimum, 384 × 16 = 6144, is always
    // under it.
    assert!(
        size.width >= 920.0 || phys.width > 8191.999,
        "{what}: {size:?}"
    );
    assert!(size.height >= 384.0, "{what}: {size:?}");
    assert!((0.25..=16.0).contains(&system), "{what}: system {system}");
    assert!((0.25..=16.0).contains(&eff), "{what}: effective {eff}");
    assert!(zoom.is_finite() && zoom > 0.0, "{what}: zoom {zoom}");
    for (key, v) in st.session_values() {
        assert!(v.is_finite(), "{what}: {key} = {v}");
    }
}

// ---------------------------------------------------------------------------------------------
// The review's M1: the model's ceiling is the window's ceiling at every system scale.
// ---------------------------------------------------------------------------------------------

#[test]
fn m1_the_ceiling_holds_past_the_old_system_cap() {
    let huge = |p: Option<u16>| {
        let mut pairs = vec![(KEY_WIDTH, 1e5), (KEY_HEIGHT, 1e5)];
        pairs.extend(p.map(|p| (KEY_SCALING, f64::from(p))));
        session(&pairs)
    };
    for s in [4.5, 8.0, 16.0] {
        // The scale the model clamps at is the real one, so its product with the real scale is
        // under the ceiling (before the fix: 4.5 was clamped to 4.0, 2048 × 4.5 = 9216 px).
        let st = resolve(huge(None), Saved::default(), sys(s));
        assert_eq!(st.system().get(), s);
        assert!(
            st.size().width * s <= 8192.0 && st.size().width * s > 8191.999,
            "{s}: {:?}",
            st.size()
        );
        // The monitor's default, from every way in.
        let d = WindowState::default();
        let ways = [
            resolve(Saved::default(), Saved::default(), sys(s)),
            st,
            resolve(session(&[(KEY_WIDTH, 100.0)]), Saved::default(), sys(s)),
            d.resized(ui(1e5, 1e5)).rescaled(sys(s)),
            d.rescaled(sys(s)).resized(ui(1e5, 1e5)),
            d.rescaled(sys(s)).resized(ui(100.0, 50.0)),
            d.rescaled(sys(s)).resized_physical(px(1e6, 1e6)),
            d.rescaled(sys(s)).resized_physical(px(1.0, 1.0)),
        ];
        for (i, w) in ways.iter().enumerate() {
            assert_eq!(w.scaling(), Scaling::MonitorDefault);
            assert_sound(w, &format!("the System choice on {s}, way {i}"));
        }
        // Every step: the zoom is step ÷ the real scale, the size under the ceiling.
        for p in ALL_PERCENTS {
            let st = resolve(huge(Some(p)), Saved::default(), sys(s));
            assert_eq!(st.scaling(), step(p));
            assert_eq!(st.zoom(), f64::from(p) / 100.0 / s, "{p} % on {s}");
            assert_sound(&st, &format!("{p} % on {s}"));
            let chosen = d.rescaled(sys(s)).with_scaling(step(p)).expect("fits");
            assert_sound(&chosen.resized(ui(1e5, 1e5)), &format!("{p} % on {s}"));
            assert_sound(&chosen.rescaled(sys(1.0)), &format!("{p} % from {s}"));
            assert_sound(&chosen.rescaled(sys(16.0)), &format!("{p} % {s} → 16"));
        }
    }
    // Hand-worked sizes. 4.5: 1187 × 712 × 4.5 = 5341.5 × 3204 fits; the zoom of 225 % is 0.5.
    let on45 = reference().rescaled(sys(4.5));
    assert_eq!(
        (on45.size(), on45.physical_size()),
        (ui(1187.0, 712.0), px(5341.5, 3204.0))
    );
    // 8.0: the width stops at 8192 ÷ 8 = 1024.
    let on8 = reference().rescaled(sys(8.0));
    assert_eq!(
        (on8.size(), on8.physical_size()),
        (ui(1024.0, 712.0), px(8192.0, 5696.0))
    );
    // The crossing, 8192 ÷ 920 ≈ 8.904, lies between 8.0 and 9.0. On 8.0 a drag to 100 × 50
    // stops at the minimum, 920 × 384 = 7360 × 3072 px; on 9.0 the ceiling's side, 8192 ÷ 9
    // ≈ 910.22, is under the minimum and wins.
    let min8 = on8.resized(ui(100.0, 50.0));
    assert_eq!(
        (min8.size(), min8.physical_size()),
        (ui(920.0, 384.0), px(7360.0, 3072.0))
    );
    let min9 = reference().rescaled(sys(9.0)).resized(ui(100.0, 50.0));
    assert!(min9.size().width < MIN_UI_SIZE.width);
    assert!(
        (min9.size().width - 910.222_222).abs() < 1e-3,
        "{:?}",
        min9.size()
    );
    assert_eq!(min9.size().height, 384.0);
    // 16.0: 8192 ÷ 16 = 512 is under the 920-unit minimum — the ceiling wins.
    let on16 = resolve(Saved::default(), Saved::default(), sys(16.0));
    assert_eq!(
        (on16.size(), on16.physical_size()),
        (ui(512.0, 512.0), px(8192.0, 8192.0))
    );
    assert!(on16.size().width < MIN_UI_SIZE.width);
    let small = on16.resized(ui(100.0, 50.0));
    assert_eq!(
        (small.size(), small.physical_size()),
        (ui(512.0, 384.0), px(8192.0, 6144.0))
    );
    // A step holds the minimum (920 × 3 = 2760 fits), so a step's size is at least 920 wide and
    // its monitor's default at 16.0 is at least 920 × 16 = 14 720 px: refused (ruling 5, the
    // monitor-default row is refused past the ceiling). A saved 512 × 384 at 100 % opens 920 × 384.
    let at100 = resolve(
        session(&[
            (KEY_WIDTH, 512.0),
            (KEY_HEIGHT, 384.0),
            (KEY_SCALING, 100.0),
        ]),
        Saved::default(),
        sys(16.0),
    );
    assert_eq!(at100.size(), ui(920.0, 384.0));
    assert_eq!(at100.with_scaling(Scaling::MonitorDefault), None);
    // From the monitor's default at 16.0 (512 × 384), a step raises the side the ceiling held
    // under the minimum back to it: 920 × 384 at 175 % = 1610 × 672.
    let raised = small.with_scaling(step(175)).expect("fits");
    assert_eq!(
        (raised.size(), raised.physical_size()),
        (ui(920.0, 384.0), px(1610.0, 672.0))
    );
    let medium = reference()
        .with_scaling(step(100))
        .expect("allowed")
        .rescaled(sys(16.0));
    assert_eq!(medium.size(), ui(1187.0, 712.0));
    assert_eq!(medium.with_scaling(Scaling::MonitorDefault), None);
    // The zooms: 100 % on 16 = 0.0625, 300 % on 16 = 0.1875, 200 % on 8 = 0.25.
    assert_eq!(medium.zoom(), 0.0625);
    assert_eq!(on45.with_scaling(step(225)).expect("fits").zoom(), 0.5);
    assert_eq!(on8.with_scaling(step(200)).expect("fits").zoom(), 0.25);
    assert_eq!(
        resolve(huge(Some(300)), Saved::default(), sys(16.0)).zoom(),
        0.1875
    );
}

#[test]
fn m1_the_percent_cast_and_the_file_keys_at_both_ends() {
    // percent(): 25 … 1600, in range of the cast at both ends.
    for (raw, percent) in [
        (5e-324, 25),
        (0.1, 25),
        (0.25, 25),
        (4.0, 400),
        (4.5, 450),
        (12.8, 1280),
        (16.0, 1600),
        (1e300, 1600),
    ] {
        assert_eq!(sys(raw).percent(), percent, "{raw}");
    }
    // The rows: the system scale's own row sits first at 25 %, last at 1600 %.
    let d = WindowState::default();
    let low = rows(&d, 0.25, None);
    assert_eq!(percents(&low), [25, 100, 125, 150, 175, 200, 225, 250, 300]);
    assert!(low[0].monitor_default && low[0].checked && low[0].enabled);
    let high = rows(&d, 16.0, None);
    assert_eq!(
        percents(&high),
        [100, 125, 150, 175, 200, 225, 250, 300, 1600]
    );
    assert!(high[8].monitor_default && high[8].checked);
    // The file keys an entry by both ends and reads it back.
    let mut file = WindowFile::default();
    file.record(&d.rescaled(sys(0.25)).with_scaling(step(150)).expect("fits"));
    file.record(&d.rescaled(sys(16.0)));
    let text = file_text(&file);
    assert!(
        text.contains("\"25\": {") && text.contains("\"1600\": {"),
        "{text}"
    );
    let back = parse_file(&text);
    assert_eq!(back, file);
    assert_eq!(back.saved(sys(0.25)).scaling, Some(step(150)));
    assert_eq!(back.saved(sys(16.0)).scaling, Some(Scaling::MonitorDefault));
    // Keys past either end are not system percents.
    let f = parse_file(
        r#"{"24": {"scaling": 150}, "1601": {"scaling": 200}, "1600": {"scaling": 300}}"#,
    );
    assert_eq!(f.saved(sys(16.0)).scaling, Some(step(300)));
    assert_eq!(
        f.saved(sys(0.24)).scaling,
        None,
        "0.24 reads as 0.25, key 25"
    );
    // At 0.25 the largest UI side is 8192 ÷ 0.25 = 32 768: it is saved and reads back.
    let big = resolve(
        session(&[(KEY_WIDTH, 1e5), (KEY_HEIGHT, 1e5)]),
        Saved::default(),
        sys(0.25),
    );
    assert_eq!(big.size(), ui(32_768.0, 32_768.0));
    assert_eq!(big.physical_size(), px(8192.0, 8192.0));
    let back = resolve(session(&big.session_values()), Saved::default(), sys(0.25));
    assert_eq!(back, big);
}

// ---------------------------------------------------------------------------------------------
// The review's M2: the state keeps the system scale it was clamped at; the outputs take none.
// ---------------------------------------------------------------------------------------------

#[test]
fn m2_the_state_keeps_the_system_scale_it_was_clamped_at() {
    let d = WindowState::default();
    assert_eq!(d.system(), sys(1.0), "construction: the last resort, 1.0");
    // The review's example: 7000 × 4000 at 1.0 is a physical size at 1.0 only; the only way to
    // ask for 2.0 is through `rescaled`, which clamps (4096 × 2 = 8192).
    let wide = d.resized(ui(7000.0, 4000.0));
    assert_eq!(wide.physical_size(), px(7000.0, 4000.0));
    let on2 = wide.rescaled(sys(2.0));
    assert_eq!(on2.system(), sys(2.0));
    assert_eq!(on2.size(), ui(4096.0, 4000.0));
    assert_eq!(on2.physical_size(), px(8192.0, 8000.0));
    // Only `rescaled`, `resolve` and construction set it: the size and choice changes keep it.
    let on125 = d.rescaled(sys(1.25));
    assert_eq!(on125.resized(ui(900.0, 600.0)).system(), sys(1.25));
    assert_eq!(
        on125.resized_physical(px(2000.0, 1000.0)).system(),
        sys(1.25)
    );
    let at150 = on125.with_scaling(step(150)).expect("fits");
    assert_eq!(at150.system(), sys(1.25));
    assert_eq!(
        at150
            .with_scaling(Scaling::MonitorDefault)
            .map(|s| s.system()),
        Some(sys(1.25))
    );
    assert_eq!(
        resolve(Saved::default(), Saved::default(), sys(1.5)).system(),
        sys(1.5)
    );
    // It is the sanitised value — what part B hands baseview.
    assert_eq!(d.rescaled(sys(f64::NAN)).system().get(), 1.0);
    assert_eq!(d.rescaled(sys(40.0)).system().get(), 16.0);
    assert_eq!(
        resolve(Saved::default(), Saved::default(), sys(0.0))
            .system()
            .get(),
        1.0
    );
    // The rows read it too: at 1.25 the marked row is 125, at 2.0 it is 200.
    let marked = |st: &WindowState| {
        scaling_rows(st, None)
            .find(|r| r.monitor_default)
            .map(|r| r.percent)
    };
    assert_eq!(marked(&on125), Some(125));
    assert_eq!(marked(&on2), Some(200));
}

#[test]
fn m2_the_system_scale_is_not_saved() {
    let a = WindowState::default()
        .resized(ui(1400.0, 800.0))
        .with_scaling(step(150))
        .expect("fits");
    let b = a.rescaled(sys(2.0));
    assert_ne!(a, b, "the states differ in their system scale only");
    // The session values are the same at both scales: three keys, no system scale.
    assert_eq!(a.session_values(), b.session_values());
    assert_eq!(
        a.session_values().map(|(k, _)| k),
        ["window_w", "window_h", "window_scaling"]
    );
    // A session saved on 2.0 opens at the opening machine's scale.
    let reopened = resolve(session(&b.session_values()), Saved::default(), sys(1.25));
    assert_eq!(reopened.system(), sys(1.25));
    // The file: the system scale is only an entry's key; each entry holds three fields.
    let mut file = WindowFile::default();
    file.record(&a);
    file.record(&b);
    let value = file.to_value();
    let keys: Vec<&str> = value
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, ["100", "200"]);
    let fields: Vec<&str> = value["200"]
        .as_object()
        .expect("an entry")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(fields, ["height", "scaling", "width"]);
    assert_eq!(
        file_text(&file),
        "{\n  \"100\": {\n    \"height\": 800.0,\n    \"scaling\": 150,\n    \"width\": 1400.0\n  \
         },\n  \"200\": {\n    \"height\": 800.0,\n    \"scaling\": 150,\n    \"width\": 1400.0\n  \
         }\n}"
    );
}

#[test]
fn m2_generated_sequences_keep_the_physical_size_under_the_ceiling() {
    let mut rng = Rng(0x0B5E_55ED_2026_1115);
    for case in 0..2000 {
        let system = sys(rng.value());
        let mut st = resolve(Saved::default(), Saved::default(), system);
        let mut trail = format!("case {case}: resolve({})", system.get());
        assert_sound(&st, &trail);
        for _ in 0..rng.below(24) + 1 {
            match rng.below(4) {
                0 => {
                    let size = ui(rng.value(), rng.value());
                    trail.push_str(&format!(" → resized({size:?})"));
                    st = st.resized(size);
                }
                1 => {
                    let size = px(rng.value(), rng.value());
                    trail.push_str(&format!(" → resized_physical({size:?})"));
                    st = st.resized_physical(size);
                }
                2 => {
                    let choice = if rng.below(4) == 0 {
                        Scaling::MonitorDefault
                    } else {
                        Scaling::Step(Step::ALL[rng.below(8)])
                    };
                    trail.push_str(&format!(" → with_scaling({choice:?})"));
                    st = st.with_scaling(choice).unwrap_or(st);
                }
                _ => {
                    let raw = rng.value();
                    trail.push_str(&format!(" → rescaled({raw})"));
                    st = st.rescaled(sys(raw));
                    assert_eq!(st.system(), sys(raw), "{trail}");
                }
            }
            assert_sound(&st, &trail);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// which steps are offered.
// ---------------------------------------------------------------------------------------------

#[test]
fn fits_on_three_monitors_and_none() {
    let medium = ui(1187.0, 712.0);
    let offered = |monitor: Option<PhysicalSize>| -> Vec<u16> {
        Step::ALL
            .iter()
            .filter(|&&s| fits(medium, s, monitor))
            .map(|s| s.percent())
            .collect()
    };
    // 1920 × 1080: 150 % = 1780.5 × 1068 fits; 175 % = 2077.25 × 1246 does not.
    assert_eq!(offered(Some(px(1920.0, 1080.0))), [100, 125, 150]);
    // 2560 × 1440: 200 % = 2374 × 1424 fits; 225 % = 2670.75 × 1602 does not.
    // (The measured rule greys Medium at 225 % = 2137 × 1282 here, which a plain fit would
    // offer — UNVERIFIED, so the plain fit is what is built.)
    assert_eq!(offered(Some(px(2560.0, 1440.0))), [100, 125, 150, 175, 200]);
    // 3840 × 2160: 300 % = 3561 × 2136 fits.
    assert_eq!(offered(Some(px(3840.0, 2160.0))), ALL_PERCENTS);
    // None known: only the ceiling greys (3561 × 2136 is far below 8192).
    assert_eq!(offered(None), ALL_PERCENTS);
    // An unusable monitor (zero, negative, non-finite) counts as unknown.
    for m in [
        px(0.0, 0.0),
        px(-1920.0, 1080.0),
        px(f64::NAN, 1080.0),
        px(1920.0, f64::INFINITY),
    ] {
        assert_eq!(offered(Some(m)), ALL_PERCENTS, "{m:?}");
    }
    // Either side greys: 700 × 1000 at 150 % = 1050 × 1500 on 3840 × 1440.
    let tall = ui(700.0, 1000.0);
    let s150 = Step::from_percent(150).expect("step");
    let s250 = Step::from_percent(250).expect("step");
    let s300 = Step::from_percent(300).expect("step");
    assert!(!fits(tall, s150, Some(px(3840.0, 1440.0))));
    // Equal is a fit: 1280 × 720 at 150 % = 1920 × 1080 exactly.
    assert!(fits(ui(1280.0, 720.0), s150, Some(px(1920.0, 1080.0))));
    // The ceiling greys whatever the monitor: 3000 × 3000 at 300 % = 9000 > 8192.
    assert!(!fits(ui(3000.0, 3000.0), s300, None));
    assert!(!fits(
        ui(3000.0, 3000.0),
        s300,
        Some(px(20_000.0, 20_000.0))
    ));
    assert!(fits(ui(3000.0, 3000.0), s250, None), "7500 ≤ 8192");
    // A non-finite UI size never fits.
    assert!(!fits(ui(f64::NAN, 712.0), s150, None));
}

#[test]
fn a_size_that_is_not_a_size_never_fits() {
    // The review's minor: −1187 × −712 at 150 % is −1780.5 × −1068, under every bound.
    let bad = [
        ui(0.0, 712.0),
        ui(-0.0, 712.0),
        ui(-5.0, 712.0),
        ui(1187.0, 0.0),
        ui(1187.0, -1.0),
        ui(-1187.0, -712.0),
        ui(f64::NEG_INFINITY, 712.0),
        ui(1187.0, f64::NAN),
    ];
    for size in bad {
        for s in Step::ALL {
            for monitor in [None, Some(px(3840.0, 2160.0))] {
                assert!(!fits(size, s, monitor), "{size:?} at {} %", s.percent());
            }
        }
    }
    // The smallest positive side still fits (the check is validity, not a minimum).
    let s100 = Step::from_percent(100).expect("step");
    assert!(fits(ui(f64::MIN_POSITIVE, 1.0), s100, None));
}

#[test]
fn rows_carry_the_greying() {
    let d = reference();
    let r = rows(&d, 1.0, Some(px(1920.0, 1080.0)));
    let enabled: Vec<u16> = r.iter().filter(|r| r.enabled).map(|r| r.percent).collect();
    assert_eq!(enabled, [100, 125, 150]);
    // The off-list row is greyed by the same rule: 1187 × 712 at 110 % = 1305.7 × 783.2
    // fits 1366 × 768? No: 783.2 > 768.
    let r = rows(&d, 1.1, Some(px(1366.0, 768.0)));
    let enabled: Vec<u16> = r.iter().filter(|r| r.enabled).map(|r| r.percent).collect();
    assert_eq!(enabled, [100]);
}

// ---------------------------------------------------------------------------------------------
// Sizes: the minimum and the ceiling.
// ---------------------------------------------------------------------------------------------

#[test]
fn the_minimum_and_the_ceiling() {
    assert_eq!(MIN_UI_SIZE, ui(920.0, 384.0));
    assert_eq!(CEILING_PX, 8192.0);
    assert_eq!(DEFAULT_UI_SIZE, ui(1312.0, 668.0), "the default window");

    // 300 % of 3000 × 3000 UI units is refused; the state is unchanged.
    let big = WindowState::default().resized(ui(3000.0, 3000.0));
    assert_eq!(big.size(), ui(3000.0, 3000.0));
    assert_eq!(big.with_scaling(step(300)), None);
    assert_eq!(big.scaling(), Scaling::MonitorDefault);
    assert!(big.with_scaling(step(250)).is_some(), "7500 × 7500");
    // The System choice is refused by the same rule: 3000 × 4.0 = 12 000.
    let big_on_4 = resolve(
        session(&[
            (KEY_WIDTH, 3000.0),
            (KEY_HEIGHT, 3000.0),
            (KEY_SCALING, 100.0),
        ]),
        Saved::default(),
        sys(4.0),
    );
    assert_eq!(big_on_4.size(), ui(3000.0, 3000.0));
    assert_eq!(big_on_4.with_scaling(Scaling::MonitorDefault), None);

    // A saved 100 000 × 5 clamps: to 8192 × 384 at 100 %, 4096 × 384 at 200 %.
    let saved = session(&[(KEY_WIDTH, 100_000.0), (KEY_HEIGHT, 5.0)]);
    assert_eq!(
        resolve(saved, Saved::default(), sys(1.0)).size(),
        ui(8192.0, 384.0)
    );
    let saved200 = session(&[
        (KEY_WIDTH, 100_000.0),
        (KEY_HEIGHT, 5.0),
        (KEY_SCALING, 200.0),
    ]);
    assert_eq!(
        resolve(saved200, Saved::default(), sys(1.0)).size(),
        ui(4096.0, 384.0)
    );
    // At 300 % the side is the largest whose × 3 stays at or under 8192 (8192 ÷ 3 = 2730.67).
    let saved300 = session(&[(KEY_WIDTH, 100_000.0), (KEY_SCALING, 300.0)]);
    let st = resolve(saved300, Saved::default(), sys(1.0));
    let phys = st.physical_size().width;
    assert!(phys <= 8192.0 && phys > 8191.999, "{phys}");
    assert!((st.size().width - 2_730.666_666).abs() < 1e-3);

    // An edge drag (UI units) stops at the minimum and at the ceiling ÷ the effective scale.
    let d = reference();
    assert_eq!(d.resized(ui(100.0, 50.0)).size(), ui(920.0, 384.0));
    let on2 = d.rescaled(sys(2.0));
    assert_eq!(on2.resized(ui(9000.0, 9000.0)).size(), ui(4096.0, 4096.0));
    // A host's size (physical px) ÷ the effective scale: 3000 × 1800 at 150 % = 2000 × 1200.
    let at150 = d.with_scaling(step(150)).expect("allowed");
    assert_eq!(
        at150.resized_physical(px(3000.0, 1800.0)).size(),
        ui(2000.0, 1200.0)
    );
    // … clamped the same way: 600 × 300 px at the System choice on 2.0 = 300 × 150 → 920 × 384.
    assert_eq!(
        on2.resized_physical(px(600.0, 300.0)).size(),
        ui(920.0, 384.0)
    );
    // A size that is not a size keeps the side it had.
    let odd = d.resized(ui(f64::NAN, -5.0));
    assert_eq!(odd.size(), ui(1187.0, 712.0));
    let odd = d.resized_physical(px(f64::INFINITY, 0.0));
    assert_eq!(odd.size(), ui(1187.0, 712.0));
}

// ---------------------------------------------------------------------------------------------
// the text forms and the precedence.
// ---------------------------------------------------------------------------------------------

#[test]
fn window_session_values_round_trip() {
    let state = WindowState::default()
        .resized(ui(1600.5, 960.25))
        .with_scaling(step(150))
        .expect("allowed");
    let values = state.session_values();
    assert_eq!(
        values,
        [
            ("window_w", 1600.5),
            ("window_h", 960.25),
            ("window_scaling", 150.0)
        ]
    );
    let back = resolve(session(&values), Saved::default(), sys(1.0));
    assert_eq!(back, state);
    // The System choice is written as 0 and reads back as the System choice.
    let d = WindowState::default();
    assert_eq!(d.session_values()[2], ("window_scaling", 0.0));
    for s in [1.0, 1.25, 1.5, 2.0, 1.1] {
        let back = resolve(session(&d.session_values()), Saved::default(), sys(s));
        assert_eq!(back, d.rescaled(sys(s)), "on {s}");
    }
    // Every step round trips.
    for p in ALL_PERCENTS {
        let st = d.with_scaling(step(p)).expect("allowed");
        let back = resolve(session(&st.session_values()), Saved::default(), sys(1.0));
        assert_eq!(back.scaling(), step(p));
    }
}

#[test]
fn window_file_text_round_trip() {
    let mut file = WindowFile::default();
    assert_eq!(file_text(&file), "{}");
    let a = WindowState::default()
        .rescaled(sys(1.25))
        .resized(ui(1400.0, 800.0))
        .with_scaling(step(150))
        .expect("allowed");
    file.record(&a);
    let b = a
        .rescaled(sys(2.0))
        .resized(ui(1000.0, 600.0))
        .with_scaling(Scaling::MonitorDefault)
        .expect("allowed");
    file.record(&b);
    let text = file_text(&file);
    assert_eq!(
        text,
        "{\n  \"125\": {\n    \"height\": 800.0,\n    \"scaling\": 150,\n    \"width\": 1400.0\n  \
         },\n  \"200\": {\n    \"height\": 600.0,\n    \"scaling\": \"monitor_default\",\n    \
         \"width\": 1000.0\n  }\n}"
    );
    let back = parse_file(&text);
    assert_eq!(back, file);
    // One entry per system scale value: each scale opens at its own.
    assert_eq!(
        resolve(Saved::default(), back.saved(sys(1.25)), sys(1.25)),
        a
    );
    assert_eq!(resolve(Saved::default(), back.saved(sys(2.0)), sys(2.0)), b);
    // A scale with no entry: the default, 1187 × 712 at the monitor's default.
    let other = resolve(Saved::default(), back.saved(sys(1.0)), sys(1.0));
    assert_eq!(other, WindowState::default(), "no entry for 100 %");
    // A later choice at one scale replaces that scale's entry only.
    let c = a.resized(ui(1500.0, 900.0));
    file.record(&c);
    assert_eq!(file.saved(sys(1.25)).width, Some(1500.0));
    assert_eq!(file.saved(sys(2.0)).width, Some(1000.0));
}

#[test]
fn precedence_session_then_file_then_default() {
    let file = parse_file(
        r#"{"100": {"width": 1500, "height": 900, "scaling": 200},
            "125": {"width": 1250, "height": 750, "scaling": "monitor_default"}}"#,
    );
    let from_session = session(&[
        (KEY_WIDTH, 1300.0),
        (KEY_HEIGHT, 700.0),
        (KEY_SCALING, 150.0),
    ]);
    let s = resolve(from_session, file.saved(sys(1.0)), sys(1.0));
    assert_eq!((s.size(), s.scaling()), (ui(1300.0, 700.0), step(150)));
    // A session with no window keys (one saved by 1a6449f9): the file's entry for the scale.
    let s = resolve(Saved::default(), file.saved(sys(1.0)), sys(1.0));
    assert_eq!((s.size(), s.scaling()), (ui(1500.0, 900.0), step(200)));
    let s = resolve(Saved::default(), file.saved(sys(1.25)), sys(1.25));
    assert_eq!(
        (s.size(), s.scaling()),
        (ui(1250.0, 750.0), Scaling::MonitorDefault)
    );
    // The session's System choice (0) wins over the file's 200 %.
    let s = resolve(
        session(&[(KEY_SCALING, 0.0)]),
        file.saved(sys(1.0)),
        sys(1.0),
    );
    assert_eq!(
        (s.size(), s.scaling()),
        (ui(1500.0, 900.0), Scaling::MonitorDefault)
    );
    // Neither: the default 1312 × 668 at the monitor's default.
    let s = resolve(
        Saved::default(),
        WindowFile::default().saved(sys(1.5)),
        sys(1.5),
    );
    assert_eq!(s, WindowState::default().rescaled(sys(1.5)));
    // Per field: the session's width, the file's height.
    let s = resolve(
        session(&[(KEY_WIDTH, 1300.0)]),
        file.saved(sys(1.0)),
        sys(1.0),
    );
    assert_eq!(s.size(), ui(1300.0, 900.0));
}

#[test]
fn bad_session_values_read_as_missing() {
    let file = Saved {
        width: Some(1500.0),
        height: Some(900.0),
        scaling: Some(step(200)),
    };
    let bad_values = [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -1.0,
        -0.5,
        0.0,
        1e300,
        f64::MAX,
    ];
    for bad in bad_values {
        let s = session(&[(KEY_WIDTH, bad), (KEY_HEIGHT, bad), (KEY_SCALING, bad)]);
        if bad != 0.0 {
            assert_eq!(s, Saved::default(), "{bad}");
        }
        let r = resolve(s, file, sys(1.0));
        assert_eq!(r.size(), ui(1500.0, 900.0), "{bad} → the file's size");
        let r = resolve(s, Saved::default(), sys(1.0));
        assert_eq!(r.size(), ui(1312.0, 668.0), "{bad} → the default size");
    }
    // A scaling value not on the list is missing (0 is the System choice).
    for bad in [1.0, 99.0, 110.0, 137.5, 150.5, 301.0, -150.0, 1e9] {
        assert_eq!(session(&[(KEY_SCALING, bad)]).scaling, None, "{bad}");
    }
    // Missing keys: nothing.
    assert_eq!(session(&[("display_range", 3.0)]), Saved::default());
}

#[test]
fn bad_file_values_read_as_missing() {
    let empty = WindowFile::default();
    // Not an object: no entries.
    for text in ["null", "42", "[]", "\"window\"", "true", "[{\"100\": {}}]"] {
        assert_eq!(parse_file(text), empty, "{text:?}");
    }
    // One bad field leaves the others; a bad key or entry leaves the other entries.
    let f = parse_file(
        r#"{"100": {"width": "wide", "height": 900, "extra": true, "scaling": "big"},
            "125": {"scaling": 150}, "abc": {"scaling": 200}, "9999": {"scaling": 150},
            "150": {"scaling": 137}, "175": {"scaling": -175}, "200": {"scaling": null},
            "225": 150, "250": {"scaling": 300}, "300": {}}"#,
    );
    let saved = |s: f64| f.saved(sys(s));
    assert_eq!(
        saved(1.0),
        Saved {
            width: None,
            height: Some(900.0),
            scaling: None
        }
    );
    assert_eq!(saved(1.25).scaling, Some(step(150)));
    assert_eq!(saved(1.5), Saved::default());
    assert_eq!(saved(1.75), Saved::default());
    assert_eq!(saved(2.0), Saved::default());
    assert_eq!(
        saved(2.25),
        Saved::default(),
        "an entry that is not an object"
    );
    assert_eq!(saved(2.5).scaling, Some(step(300)));
    // Entries with nothing in them are not kept: writing back drops them.
    assert_eq!(
        f.to_value()
            .as_object()
            .map(|o| o.keys().cloned().collect::<Vec<_>>()),
        Some(vec!["100".to_owned(), "125".to_owned(), "250".to_owned()])
    );
    for (text, want) in [
        (r#"{"100": {"width": -5, "height": 0}}"#, (None, None)),
        (
            r#"{"100": {"width": 1e300, "height": 1e-300}}"#,
            (None, Some(1e-300)),
        ),
        (r#"{"100": {"width": 1200}}"#, (Some(1200.0), None)),
        (
            r#"{"100": {"width": [1200], "height": {"h": 1}}}"#,
            (None, None),
        ),
    ] {
        let s = parse_file(text).saved(sys(1.0));
        assert_eq!((s.width, s.height), want, "{text}");
    }
    // Clamped on resolve: a tiny height reads as the minimum.
    let s = resolve(
        Saved::default(),
        parse_file(r#"{"100": {"height": 1e-300}}"#).saved(sys(1.0)),
        sys(1.0),
    );
    assert_eq!(s.size(), ui(1312.0, 384.0), "the default width");
}

// ---------------------------------------------------------------------------------------------
// Generated inputs (review condition 5): nothing non-finite ever comes out.
// ---------------------------------------------------------------------------------------------

/// xorshift64*: deterministic, seeded, no dependency.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % n as u64).unwrap_or(0)
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A number from every kind there is: specials, edges, plausible values, raw bit patterns.
    fn value(&mut self) -> f64 {
        const POOL: [f64; 32] = [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            0.0,
            -0.0,
            -1.0,
            -1e6,
            f64::MIN_POSITIVE,
            5e-324,
            1e-3,
            0.5,
            1.0,
            1.1,
            1.25,
            // System scales past the old 4.0 cap and at the ends of the new range (M1); the
            // minimum's crossing with the ceiling, 8192 ÷ 920 ≈ 8.904, and 9.0 just past it.
            0.25,
            4.5,
            8.0,
            8192.0 / 920.0,
            9.0,
            13.0,
            16.0,
            20.0,
            150.0,
            300.0,
            920.0,
            1187.0,
            8192.0,
            8193.0,
            1e5,
            1e6,
            1e300,
            f64::MAX,
        ];
        match self.below(4) {
            0 => POOL[self.below(POOL.len())],
            1 => self.unit() * 20.0 - 10.0,
            2 => self.unit() * 12_000.0,
            _ => f64::from_bits(self.next()),
        }
    }

    fn scaling_value(&mut self) -> f64 {
        match self.below(3) {
            0 => f64::from(ALL_PERCENTS[self.below(8)]),
            1 => 0.0,
            _ => self.value(),
        }
    }
}

const TOKENS: [&str; 14] = [
    "NaN", "Infinity", "-1", "0", "1e999", "1e300", "\"x\"", "null", "[]", "{}", "true", "-0.0",
    "5e-324", "150",
];

fn generated_file_text(rng: &mut Rng) -> String {
    let mut file = WindowFile::default();
    let st = WindowState::default()
        .rescaled(sys(rng.value()))
        .resized(ui(rng.value(), rng.value()));
    file.record(&st);
    let mut text = file_text(&file);
    match rng.below(5) {
        0 => text,
        1 => {
            // Replace the value after a colon with a token.
            let colons: Vec<usize> = text.match_indices(':').map(|(i, _)| i).collect();
            let at = colons[rng.below(colons.len())] + 1;
            let end = text[at..]
                .find([',', '\n', '}'])
                .map_or(text.len(), |e| at + e);
            text.replace_range(at..end, &format!(" {}", TOKENS[rng.below(TOKENS.len())]));
            text
        }
        2 => {
            text.truncate(rng.below(text.len() + 1));
            text
        }
        3 => format!(
            r#"{{"{}": {{"width": {}, "height": {}, "scaling": {}}}}}"#,
            rng.below(500),
            TOKENS[rng.below(TOKENS.len())],
            TOKENS[rng.below(TOKENS.len())],
            TOKENS[rng.below(TOKENS.len())],
        ),
        _ => {
            let alphabet = b" {}[]\":,0123456789.eE-+abnulNI";
            (0..rng.below(40))
                .map(|_| char::from(alphabet[rng.below(alphabet.len())]))
                .collect()
        }
    }
}

#[test]
fn generated_inputs_never_produce_a_non_finite_value() {
    let mut rng = Rng(0x5CA1_E0E0_2026_1115);
    let mut cases = 0;
    for case in 0..4000 {
        let system = sys(rng.value());
        let mut map = BTreeMap::new();
        for key in [KEY_WIDTH, KEY_HEIGHT] {
            if rng.below(4) > 0 {
                map.insert(key.to_owned(), rng.value());
            }
        }
        if rng.below(4) > 0 {
            map.insert(KEY_SCALING.to_owned(), rng.scaling_value());
        }
        let text = generated_file_text(&mut rng);
        let file = parse_file(&text);
        let from_session = Saved::from_session(|k| map.get(k).copied());
        let what = format!("case {case}: {map:?} / {text:?} / {}", system.get());

        let state = resolve(from_session, file.saved(system), system);
        assert_eq!(state.system(), system, "{what}");
        assert_sound(&state, &what);
        let state = state.resized(ui(rng.value(), rng.value()));
        assert_sound(&state, &what);
        let state = state.resized_physical(px(rng.value(), rng.value()));
        assert_sound(&state, &what);
        let choice = if rng.below(9) == 0 {
            Scaling::MonitorDefault
        } else {
            Scaling::Step(Step::ALL[rng.below(8)])
        };
        let state = state.with_scaling(choice).unwrap_or(state);
        assert_sound(&state, &what);
        let later = sys(rng.value());
        let moved = state.rescaled(later);
        assert_eq!(moved.system(), later, "{what}");
        assert_sound(&moved, &what);

        let monitor = (rng.below(3) > 0).then(|| px(rng.value(), rng.value()));
        let r: Vec<ScalingRow> = scaling_rows(&state, monitor).collect();
        assert!(r.len() == 8 || r.len() == 9, "{what}");
        assert_eq!(r.iter().filter(|r| r.monitor_default).count(), 1, "{what}");
        assert_eq!(r.iter().filter(|r| r.checked).count(), 1, "{what}");
        assert!(r.windows(2).all(|w| w[0].percent < w[1].percent), "{what}");

        let mut out = file.clone();
        out.record(&state);
        let written = file_text(&out);
        for word in ["null", "NaN", "nan", "inf"] {
            assert!(!written.contains(word), "{what}: {written}");
        }
        assert_eq!(parse_file(&written), out, "{what}");
        cases += 1;
    }
    assert!(cases >= 2000);
}

/// A session saved at the reference window 1187 × 712, or at 920 × 552, reopens at that size
/// through `resolve` (the session's size wins over the default 1312 × 668), and none of the size
/// list's four rows is that size, so none is checked.
#[test]
fn a_session_saved_at_1187_by_712_reopens_at_it() {
    for (w, h) in [(1187.0, 712.0), (920.0, 552.0)] {
        let saved = session(&[(KEY_WIDTH, w), (KEY_HEIGHT, h)]);
        let s = resolve(saved, WindowFile::default().saved(sys(1.0)), sys(1.0));
        assert_eq!(s.size(), ui(w, h), "{w} × {h}");
        let listed = crate::menus::window_size::SIZES;
        assert!(!listed.contains(&s.size()), "{w} × {h} is no row");
    }
}
