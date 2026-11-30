//! Where a zoom of the Tracks area keeps the view: the top-left selected region stays where it
//! is on screen; with none selected in view the playhead stays, and with the playhead out of
//! view too the window's centre.

use std::sync::atomic::{AtomicU32, Ordering};

use crate::app::App;

/// The command names run here (build.rs and tool/checklist.py read this list).
#[allow(dead_code)]
pub const COMMANDS: &[&str] = &[];

static WIDTH: AtomicU32 = AtomicU32::new(0);

/// The Tracks area's lane width in points (tracks.rs, each frame).
pub fn note_width(px: f32) {
    WIDTH.store(px.to_bits(), Ordering::Relaxed);
}

fn width() -> f32 {
    f32::from_bits(WIDTH.load(Ordering::Relaxed))
}

/// The bar position (in bars) the zoom keeps still, given the view `[scroll, scroll + vis)`,
/// the selected regions as (start, end) in bars, and the playhead.
pub fn anchor(scroll: f32, vis: f32, selected: &[(f32, f32)], playhead: f32) -> f32 {
    let hi = scroll + vis;
    let top_left = selected.iter().filter(|(s, e)| *s < hi && *e > scroll).map(|(s, _)| *s).fold(f32::INFINITY, f32::min);
    if top_left.is_finite() {
        return top_left.max(scroll);
    }
    if playhead >= scroll && playhead <= hi {
        playhead
    } else {
        scroll + vis / 2.0
    }
}

/// The scroll that keeps `keep` at the same place on screen when the bar width goes from
/// `old_w` to `new_w`.
pub fn scroll_after(scroll: f32, old_w: f32, new_w: f32, keep: f32) -> f32 {
    keep - (keep - scroll) * old_w / new_w
}

/// Zooms the Tracks area by `factor` (> 1 in) with the anchor rules.
pub fn zoom(app: &mut App, factor: f32) {
    let old = app.bar_w;
    let new = (old * factor).clamp(8.0, 1200.0);
    let w = width();
    if w <= 0.0 || app.project.is_none() {
        app.bar_w = new;
        return;
    }
    let bt = app.bar_ticks().max(1) as f32;
    let sel: Vec<(f32, f32)> = app
        .region_selection()
        .iter()
        .filter_map(|(t, r)| app.project.as_ref()?.tracks.get(*t)?.regions.get(*r).map(|x| (x.start as f32 / bt, (x.start + x.length) as f32 / bt)))
        .collect();
    let keep = anchor(app.scroll_x, w / old, &sel, app.position() as f32 / bt);
    app.bar_w = new;
    app.scroll_x = scroll_after(app.scroll_x, old, new, keep).max(crate::projend::min_scroll(app));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_left_selected_region_is_kept() {
        assert_eq!(anchor(0.0, 20.0, &[(8.0, 12.0), (4.0, 6.0)], 1.0), 4.0);
        // one scrolled out to the left of the view: the view's edge
        assert_eq!(anchor(5.0, 20.0, &[(2.0, 8.0)], 1.0), 5.0);
    }

    #[test]
    fn without_a_selection_in_view_the_playhead_then_the_centre() {
        assert_eq!(anchor(0.0, 20.0, &[(30.0, 32.0)], 7.0), 7.0);
        assert_eq!(anchor(0.0, 20.0, &[], 50.0), 10.0);
    }

    #[test]
    fn the_kept_point_stays_on_screen() {
        let s = scroll_after(2.0, 40.0, 80.0, 6.0);
        assert_eq!((6.0 - s) * 80.0, (6.0 - 2.0) * 40.0);
    }
}
