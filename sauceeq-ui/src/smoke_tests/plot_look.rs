//! The plot's look parts: the lines of the plot's function tests that pin
//! today's drawing (the lasso's lightening, the analyzer's top row, the all-bands fill's α, the
//! preview's levels), moved here word for word on their tests' setups.
//! Their function parts stay under the function tests' names in `smoke_tests.rs`; a slice that
//! redraws the plot retires these.

use super::*;
use crate::graph::draw::grid::line_pixel;

/// L-b2-2 (design): the look part of
/// `post_tone_draws_near_1k_and_the_loop_idles` (same setup to the tone's frame):
/// more than 40 pixels near 1 kHz, and the peak column's topmost changed row is the gray-scale row
/// of the peak bin's level (the spectrum lines up with the gray labels).
#[test]
fn the_post_tone_tops_at_the_gray_scale_row() {
    use crate::app::Message;
    let (mut rig, pre, post) = rig_with_analyzer();
    assert_eq!(
        rig.app.subscription().units(),
        1,
        "silent sources: resize only"
    );
    let before = rig.frame();

    // The view takes pre and post in step (issue #4): the pre side carries silence.
    pre.push(&[0.0; 4096]);
    post.push(&sine_48k(1000.0, -12.0, 4096));
    rig.app.update(Message::HostChanged);
    assert_eq!(
        rig.app.subscription().units(),
        2,
        "samples: frames + resize"
    );
    let t0 = Instant::now();
    rig.app.update(Message::Tick(t0));
    let tone = rig.frame();
    // The bin nearest 1 kHz at Medium resolution is 1007.8 Hz (column 666). The boxes were read
    // at the reference, whose plot starts at the window's (0, 0): here they are counted from the
    // rig's plot.
    let plot = rig.layout().plot();
    let (left, top) = (plot.x as u32, plot.y as u32);
    let near = changed_in_box(
        &before,
        &tone,
        left + 656..=left + 674,
        top + 54..=top + 244,
    );
    assert!(near > 40, "pixels near 1 kHz on the gray scale: {near}");
    // M4 (rev 1): the topmost changed row of the peak column is the gray-scale row of the peak
    // bin's level (the spectrum lines up with the gray labels).
    let view = rig.app.analyzer().expect("analyzer");
    let (peak_bin, peak_db) =
        (view.post_bins().iter().copied().enumerate()).fold((0, f32::MIN), |m, (i, db)| {
            if db > m.1 { (i, db) } else { m }
        });
    let layout = (rig.layout()).with_analyzer_range(rig.app.state().snapshot.analyzer.range);
    let column = layout.x_of_freq(f64::from(view.bin_frequency_hz(peak_bin)));
    let column = column.round() as u32;
    assert_eq!(
        column, 666,
        "the 1007.8 Hz bin's column (acceptance 1, Medium)"
    );
    let top = (0..H).find(|&y| rgb(&before, (column, y)) != rgb(&tone, (column, y)));
    let want = line_pixel(layout.y_of_analyzer_db(f64::from(peak_db)));
    let top = top.expect("the peak column is drawn") as f32;
    assert!(
        (top - want).abs() <= 1.0,
        "peak {peak_db:.2} dB: top row {top}, gray-scale row {want}"
    );
}

/// L-b2-3 (design): the look part of
/// `a_single_click_adds_an_unselected_band_through_the_app` (same setup): the undo
/// items peak at the one recorded change's tones, and under the cut at the all-bands fill's pixel
/// every channel rises over the same bands with B1 selected by one α of `SUM_FILL`, `FILL_SUM`
/// ± 0.01.
#[test]
fn the_all_bands_fill_is_one_fill_sum_alpha_through_the_app() {
    use sauceeq_dsp::band::BandId;
    let scene = crate::scenes::create_single_click_unselected();
    let mut before = scene.state.snapshot.clone();
    before.bands[1] = BandSlot::default();
    let mut rig = Rig::product_with(before);
    // The scene's click, on the plot of the rig's regions (`scenes::on_plot`).
    let at = crate::scenes::on_plot(rig.app.regions(), crate::scenes::SINGLE_CLICK_AT);
    rig.move_to(at.x, at.y);
    rig.press();
    rig.release();
    // The pointer leaves: the shell's window state drops the cursor.
    rig.send(mouse::Event::CursorLeft);
    rig.cursor = mouse::Cursor::Unavailable;
    // B2's parameter display (the pointer was on its curve) fades out first.
    run_out_fade(&mut rig);
    let after = rig.frame();
    use crate::bar::layout::Tone::{Disabled, Modified, Normal};
    assert!(
        near(
            top_bar_peaks(&rig, &after),
            tone_peaks([Normal, Disabled, Normal, Modified])
        ),
        "one change: Undo, Copy lit, Redo dim, name dimmed"
    );
    let mut selected = Rig::product_with(scene.state.snapshot.clone());
    let b1 = BandId::new(0).expect("id");
    selected.app.state_mut().select_only(b1);
    // In the sum fill: 153 Hz on the −9.4 dB row ((400, 450) at the reference).
    let fill_at = px(rig.spot(153.0, -9.4));
    let (w, s) = (rgb(&after, fill_at), rgb(&selected.frame(), fill_at));
    let rise = [w[0] - s[0], w[1] - s[1], w[2] - s[2]];
    let [fr, fg, fb, _] = theme::SUM_FILL.into_rgba8();
    let fill = [fr, fg, fb].map(i32::from);
    let alpha: [f64; 3] = std::array::from_fn(|c| f64::from(rise[c]) / f64::from(fill[c] - s[c]));
    let spread = alpha.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        - alpha.iter().copied().fold(f64::INFINITY, f64::min);
    assert!(
        rise.iter().all(|&r| r > 0) && spread <= 0.02,
        "rise {rise:?} at {fill_at:?}, α {alpha:?}"
    );
    // From part c that α is `FILL_SUM` ± 0.01 ("Function that must not change",
    // the row).
    let want = f64::from(theme::FILL_SUM);
    assert!(
        alpha.iter().all(|a| (a - want).abs() <= 0.01),
        "α {alpha:?}, FILL_SUM {want}"
    );
}
