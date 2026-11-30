//! Quantize-locked (phase-locked) groups, as Logic's: the tracks of an enabled group with
//! Quantize-Locked (Audio) on (Group Settings, mixplus.rs) quantize together. Quantizing a region
//! of one of them (the Region inspector's Quantize, Q, the Audio Track Editor) quantizes the
//! regions of every track in the group that overlap it, and all of them get the same flex
//! markers moved by the same amounts, so the multitrack recording stays phase coherent. The
//! timing reference is the transients of the group's Q-Reference tracks (the Track inspector's
//! Q-Reference, or the Q button in the track header, shown for tracks in such a group); with no
//! Q-Reference track, every track's transients count. Turning the group off (or Groups off)
//! leaves each track to be corrected on its own.

use std::collections::HashMap;

use egui::{Color32, Rect, Sense};

use crate::app::App;

/// The tracks quantize-locked with track `t` (itself included), else empty.
pub fn members(app: &App, t: usize) -> Vec<usize> {
    if !app.mix.groups_enabled {
        return Vec::new();
    }
    let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
    let mut v = Vec::new();
    for g in crate::mixext::groups_of(app, t) {
        if !app.mix.groups.get(g).is_some_and(|gr| gr.on && gr.links(crate::mixplus::L_QLOCK)) {
            continue;
        }
        for o in 0..n {
            if !v.contains(&o) && crate::mixext::groups_of(app, o).contains(&g) {
                v.push(o);
            }
        }
    }
    v.sort_unstable();
    v
}

pub fn is_q_reference(app: &App, t: usize) -> bool {
    crate::tm::set(app, t).is_some_and(|s| s.q_reference)
}

/// Transient times (seconds) of several tracks merged into one reference list: times within
/// `tol` seconds of an earlier one count as the same hit.
pub fn merge(lists: &[Vec<f64>], tol: f64) -> Vec<f64> {
    let mut all: Vec<f64> = lists.iter().flatten().copied().collect();
    all.sort_by(|a, b| a.total_cmp(b));
    let mut out: Vec<f64> = Vec::new();
    for s in all {
        if out.last().is_none_or(|l| s - l > tol) {
            out.push(s);
        }
    }
    out
}

/// The quantize targets with the quantize-locked groups filled in: every region on a locked
/// track that overlaps a target there. Also each locked track's reference transients (seconds).
pub fn expand(app: &mut App, ts: Vec<(usize, usize)>) -> (Vec<(usize, usize)>, HashMap<usize, Vec<f64>>) {
    let mut out = ts.clone();
    let mut refs = HashMap::new();
    let Some(p) = app.project.as_ref() else { return (out, refs) };
    let spans: Vec<(usize, u32, u32)> = ts.iter().filter_map(|&(t, r)| p.tracks.get(t)?.regions.get(r).map(|g| (t, g.start, g.start + g.length))).collect();
    let mut sets: Vec<Vec<usize>> = Vec::new();
    for &(t, a, b) in &spans {
        let m = members(app, t);
        if m.len() < 2 {
            continue;
        }
        let p = app.project.as_ref().unwrap();
        for &o in &m {
            for (r, g) in p.tracks.get(o).map(|tr| tr.regions.as_slice()).unwrap_or(&[]).iter().enumerate() {
                if g.audio.is_some() && g.start < b && g.start + g.length > a && !out.contains(&(o, r)) {
                    out.push((o, r));
                }
            }
        }
        if !sets.contains(&m) {
            sets.push(m);
        }
    }
    out.sort_unstable();
    for m in sets {
        let qref: Vec<usize> = m.iter().copied().filter(|&o| is_q_reference(app, o)).collect();
        let from = if qref.is_empty() { m.clone() } else { qref };
        let lists: Vec<Vec<f64>> = out.clone().into_iter().filter(|(o, _)| from.contains(o)).map(|(o, r)| crate::flex::transient_secs(app, o, r)).collect();
        let merged = merge(&lists, 0.03);
        for &o in &m {
            refs.insert(o, merged.clone());
        }
    }
    (out, refs)
}

/// The track header's Q-Reference button (tracks in a quantize-locked group): `r` is where it
/// may go. Returns the width it took.
pub fn header_button(app: &mut App, ui: &mut egui::Ui, r: Rect, t: usize) -> f32 {
    if members(app, t).len() < 2 {
        return 0.0;
    }
    let on = is_q_reference(app, t);
    let br = Rect::from_min_size(egui::pos2(r.max.x - 22.0, r.min.y), egui::vec2(22.0, r.height()));
    let resp = ui.interact(br, ui.scope_id().with(("qref", t)), Sense::click()).on_hover_text("Q-Reference");
    let p = ui.painter();
    p.rect_filled(br, 4.0, if on { Color32::from_rgb(0x9b, 0x6b, 0xe8) } else { crate::look::group_bg() });
    p.text(br.center(), egui::Align2::CENTER_CENTER, "Q", crate::look::semibold(11.0), if on { Color32::WHITE } else { crate::look::text_dim() });
    if resp.clicked() {
        app.checkpoint("Q-Reference");
        if let Some(s) = crate::tm::set_mut(app, t) {
            s.q_reference = !on;
        }
        app.after_edit();
    }
    26.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_hits_merge_across_tracks() {
        // kick mic and overhead hear the same hits a few ms apart: one reference each
        let kick = vec![1.0, 2.0, 3.0];
        let oh = vec![1.004, 2.006, 2.5, 3.002];
        assert_eq!(merge(&[kick, oh], 0.03), vec![1.0, 2.0, 2.5, 3.0]);
        assert!(merge(&[], 0.03).is_empty());
    }
}

#[cfg(test)]
mod group_tests {
    use super::*;

    #[test]
    fn locked_group_quantizes_its_overlapping_regions() {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        for k in 0..3 {
            let mut tr = lg_core::Track::new(&format!("A{k}"), lg_core::TrackKind::Audio);
            tr.regions.push(lg_core::Region { name: "r".into(), start: 0, length: 3840, notes: Vec::new(), audio: Some(lg_core::project::AudioRef { file: "x.wav".into(), seconds: 4.0 }), muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
            tr.regions.push(lg_core::Region { name: "later".into(), start: 20_000, length: 3840, notes: Vec::new(), audio: Some(lg_core::project::AudioRef { file: "x.wav".into(), seconds: 4.0 }), muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
            p.tracks.push(tr);
        }
        app.after_edit();
        let mut g = crate::mixstate::Group::new();
        g.set(crate::mixplus::L_QLOCK, true);
        app.mix.groups = vec![g];
        app.mix.group_of.insert(0, 0);
        app.mix.group_of.insert(1, 0);
        assert_eq!(members(&app, 0), vec![0, 1]);
        assert!(members(&app, 2).is_empty());
        let (ts, refs) = expand(&mut app, vec![(0, 0)]);
        // the other locked track's overlapping region, not the later ones or the unlocked track
        assert_eq!(ts, vec![(0, 0), (1, 0)]);
        assert!(refs.contains_key(&0) && refs.contains_key(&1) && !refs.contains_key(&2));
        // the group off (or Groups off): each track on its own
        app.mix.groups[0].on = false;
        assert_eq!(expand(&mut app, vec![(0, 0)]).0, vec![(0, 0)]);
        app.mix.groups[0].on = true;
        app.mix.groups_enabled = false;
        assert!(members(&app, 0).is_empty());
    }
}
