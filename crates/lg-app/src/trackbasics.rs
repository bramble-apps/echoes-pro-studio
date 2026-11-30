//! Small rules of Logic's Tracks basics: which tracks count as unused, what Freeze refuses,
//! where time quantization is off (tracks that match the groove track) and the Track
//! inspector's Delay in ticks or milliseconds (each kept on its own).

use crate::app::{App, TrackProps};
use lg_core::Track;

/// The command names run here (build.rs and tool/checklist.py read this list).
#[allow(dead_code)]
pub const COMMANDS: &[&str] = &[];

/// A track nobody touched: no regions, no automation, and a strip still at its defaults
/// (Delete Unused Tracks keeps every other track).
pub fn is_unused(t: &Track) -> bool {
    t.regions.is_empty() && t.automation.is_empty() && t.volume_db == 0.0 && t.pan == 0.0 && !t.mute && !t.solo && t.plugins.is_empty()
}

/// The selected track is a folder stack's main track: no Smart Controls, no patches.
pub fn folder_main_selected(app: &App) -> bool {
    let Some(t) = app.selected_track.and_then(|t| app.project.as_ref()?.tracks.get(t)) else { return false };
    t.extra.stack.is_some_and(|s| s.kind == lg_core::arrange::StackKind::Folder)
}

/// Freeze does not work on a multi-output software instrument.
pub fn can_freeze(app: &App, t: usize) -> bool {
    crate::multiout::track_outputs(app, t).is_empty()
}

/// Time quantization is not available on a track set to match the groove track.
pub fn groove_blocks_quantize(app: &App, t: usize) -> bool {
    app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.extra.set.match_groove)
}

/// Whether any selected region sits on a track that matches the groove track.
pub fn selection_blocked(app: &App) -> bool {
    app.region_selection().iter().any(|(t, _)| groove_blocks_quantize(app, *t))
}

/// The track Delay in ticks: the tick value plus the millisecond value at the tempo.
pub fn delay_ticks(tp: &TrackProps, ms_per_tick: f32) -> i64 {
    tp.delay as i64 + if ms_per_tick > 0.0 { (tp.delay_ms / ms_per_tick).round() as i64 } else { 0 }
}

/// The Inspector's two channel strips for selected track `sel`: (left, right). A stack's
/// subtrack shows its main track on the right; a stack's main track with a single subtrack
/// shows that subtrack on the left and its destination (the main track) on the right; None on
/// the right is the Stereo Out.
pub fn inspector_pair(tracks: &[Track], sel: usize) -> (usize, Option<usize>) {
    use lg_core::arrange::{members, parent, StackKind};
    let m = members(tracks, sel);
    if tracks.get(sel).and_then(|t| t.extra.stack).is_some_and(|s| s.kind != StackKind::PackedFolder) && m.len() == 1 {
        return (m.start, Some(sel));
    }
    (sel, parent(tracks, sel))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_untouched_empty_tracks_are_unused() {
        let app = crate::tm::test_app();
        let p = app.project.as_ref().unwrap();
        let mut t = p.tracks[0].clone();
        t.regions.clear();
        t.automation.clear();
        t.plugins.clear();
        t.volume_db = 0.0;
        t.pan = 0.0;
        t.mute = false;
        t.solo = false;
        assert!(is_unused(&t));
        t.volume_db = -3.0;
        assert!(!is_unused(&t));
    }

    #[test]
    fn delay_in_ms_and_ticks_are_independent() {
        let tp = TrackProps { delay: 10, delay_ms: 5.0, ..Default::default() };
        assert_eq!(delay_ticks(&tp, 1.0), 15);
        assert_eq!(delay_ticks(&TrackProps { delay: 10, ..Default::default() }, 1.0), 10);
    }

    #[test]
    fn a_subtrack_shows_its_main_track_on_the_right() {
        let mut app = crate::tm::test_app();
        assert!(crate::trackarea::create_stack(&mut app, lg_core::arrange::StackKind::Summing, vec![0, 1]));
        let p = app.project.as_ref().unwrap();
        let main = p.tracks.iter().position(|t| t.extra.stack.is_some()).unwrap();
        assert_eq!(inspector_pair(&p.tracks, main + 1), (main + 1, Some(main)));
        assert_eq!(inspector_pair(&p.tracks, main), (main, None));
    }

    #[test]
    fn groove_matching_tracks_refuse_quantize() {
        let mut app = crate::tm::test_app();
        assert!(!groove_blocks_quantize(&app, 0));
        crate::tm::set_mut(&mut app, 0).unwrap().match_groove = true;
        assert!(groove_blocks_quantize(&app, 0));
    }
}
