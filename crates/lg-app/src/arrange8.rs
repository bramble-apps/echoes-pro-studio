//! Smaller Tracks-area behaviours of Logic's region edits:
//! - Remove Overlaps with only the earlier region of an overlapping pair selected shortens the
//!   later region (its start trimmed to the earlier one's end) instead.
//! - Set Region Start to Playhead Position on an audio region keeps its audio in place (the file
//!   offset follows) and moves its anchor to the playhead (the new start).
//! - The Gain tool on a marquee selection splits the region at the marquee borders first.

use crate::app::App;

/// Remove Overlaps on the later region: for each selected region whose overlapping successor
/// is not selected, the successor starts where the selected one ends. Returns the regions it
/// did this for (the caller trims the rest as usual).
pub fn trim_later(app: &mut App, sel: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut done = Vec::new();
    for &(t, r) in sel {
        let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)) else { continue };
        let Some(a) = tr.regions.get(r) else { continue };
        let end = a.start + a.length;
        let Some(k) = tr.regions.iter().enumerate().filter(|(k, o)| *k != r && o.start > a.start && o.start < end).min_by_key(|(_, o)| o.start).map(|(k, _)| k) else { continue };
        if sel.contains(&(t, k)) {
            continue;
        }
        let b = &tr.regions[k];
        if b.start + b.length <= end {
            // (entirely covered: nothing of it would be left)
            continue;
        }
        let audio = b.audio.is_some();
        let rate = if audio { crate::regiontrim::ensure_loaded(app, t, k).map_or(0.0, |x| x.0) } else { 0.0 };
        let Some(b) = app.project.as_ref().map(|p| p.tracks[t].regions[k].clone()) else { continue };
        let x = crate::audioedit::extras(app, t, k);
        let (ns, nl, off) = crate::regiontrim::trim_start(b.start, b.length, x.offset, rate, end as f64, &|q| app.seconds_at(q), &|s| crate::smarttempo::tick_at(app, s));
        if let Some(rg) = app.project.as_mut().map(|p| &mut p.tracks[t].regions[k]) {
            rg.start = ns;
            rg.length = nl;
            rg.notes.retain(|n| n.pos >= ns);
        }
        if audio {
            let mut x = x;
            x.offset = off;
            crate::audioedit::set_extras(app, t, k, x);
        }
        done.push((t, r));
    }
    done
}

/// Set Region/Event/Marquee Start to Playhead Position when audio regions are selected: every
/// selected region starts at `pos` (if it's inside it); audio keeps playing at the same times and
/// its anchor goes to the playhead. False with no audio region selected (the caller does MIDI).
pub fn start_to_playhead(app: &mut App, pos: u32) -> bool {
    let sel = app.region_selection();
    if !sel.iter().any(|&(t, r)| app.project.as_ref().is_some_and(|p| p.tracks[t].regions.get(r).is_some_and(|x| x.audio.is_some()))) {
        return false;
    }
    crate::audioedit::checkpoint(app, "Trim Region Start");
    for (t, r) in sel {
        let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).cloned() else { continue };
        if pos <= rg.start || pos >= rg.start + rg.length {
            continue;
        }
        if rg.audio.is_none() {
            if let Some(x) = app.project.as_mut().map(|p| &mut p.tracks[t].regions[r]) {
                x.length = rg.start + rg.length - pos;
                x.start = pos;
                x.notes.retain(|n| n.pos >= pos);
            }
            continue;
        }
        let rate = crate::regiontrim::ensure_loaded(app, t, r).map_or(0.0, |x| x.0);
        let mut x = crate::audioedit::extras(app, t, r);
        let (ns, nl, off) = crate::regiontrim::trim_start(rg.start, rg.length, x.offset, rate, pos as f64, &|q| app.seconds_at(q), &|s| crate::smarttempo::tick_at(app, s));
        if let Some(y) = app.project.as_mut().map(|p| &mut p.tracks[t].regions[r]) {
            y.start = ns;
            y.length = nl;
        }
        x.offset = off;
        // (the anchor: frames from the region start; at the playhead it is the new start)
        x.anchor = 0;
        crate::audioedit::set_extras(app, t, r, x);
    }
    app.after_edit();
    true
}

/// The Gain tool pressed at `tick` on track `t` inside the marquee: the track's regions are
/// split at the marquee's borders (its own undo step, Split) and the piece under the press is
/// selected and returned. None without a marquee there.
pub fn gain_marquee_split(app: &mut App, t: usize, tick: u32) -> Option<usize> {
    let m = app.ta.regions.marquee.clone()?;
    if !m.tracks.contains(&t) || tick < m.from || tick >= m.to {
        return None;
    }
    let keep = std::mem::replace(&mut app.ta.regions.marquee, Some(crate::regionops::Marquee { from: m.from, to: m.to, tracks: vec![t] }));
    crate::regionops::apply_marquee(app, crate::regionops::Cut::Split);
    app.ta.regions.marquee = keep;
    let tr = app.project.as_ref()?.tracks.get(t)?;
    let k = tr.regions.iter().position(|x| x.audio.is_some() && x.start <= tick && tick < x.start + x.length)?;
    app.selected_region = Some((t, k));
    app.selected_regions = vec![(t, k)];
    Some(k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remove_overlaps_with_only_the_earlier_region_selected_trims_the_later() {
        let ctx = egui::Context::default();
        let mut a = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None);
        a.set_project(crate::demo::song(), true);
        let t = a.project.as_ref().unwrap().tracks.iter().position(|t| t.kind != lg_core::TrackKind::Audio).unwrap();
        let mk = |s: u32, l: u32| lg_core::Region { name: "r".into(), start: s, length: l, notes: vec![lg_core::events::Note { channel: 0, pitch: 60, velocity: 90, pos: s + 10, len: 100, muted: false }], audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        a.project.as_mut().unwrap().tracks[t].regions = vec![mk(0, 3840), mk(1920, 3840)];
        a.selected_region = Some((t, 0));
        a.selected_regions = vec![(t, 0)];
        a.command(&ctx, "Remove Overlaps");
        let r = &a.project.as_ref().unwrap().tracks[t].regions;
        assert_eq!((r[0].start, r[0].length), (0, 3840), "the selected earlier region keeps its length");
        assert_eq!((r[1].start, r[1].length), (3840, 1920), "the later one starts at its end");
        assert!(r[1].notes.is_empty(), "its notes before the new start are gone");
        // both selected: the earlier one is shortened (as before)
        a.project.as_mut().unwrap().tracks[t].regions = vec![mk(0, 3840), mk(1920, 3840)];
        a.selected_regions = vec![(t, 0), (t, 1)];
        a.command(&ctx, "Remove Overlaps");
        let r = &a.project.as_ref().unwrap().tracks[t].regions;
        assert_eq!((r[0].length, r[1].start), (1920, 1920));
    }

    #[test]
    fn gain_tool_on_a_marquee_splits_first() {
        let ctx = egui::Context::default();
        let mut a = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None);
        a.set_project(crate::demo::song(), true);
        let mut t = lg_core::Track::new("A", lg_core::TrackKind::Audio);
        t.regions.push(lg_core::Region { name: "a".into(), start: 0, length: 7680, notes: Vec::new(), audio: Some(lg_core::project::AudioRef { file: "/nonexistent/x.wav".into(), seconds: 4.0 }), muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        a.project.as_mut().unwrap().tracks.push(t);
        let t = a.project.as_ref().unwrap().tracks.len() - 1;
        a.ta.regions.marquee = Some(crate::regionops::Marquee { from: 1920, to: 3840, tracks: vec![t] });
        assert_eq!(gain_marquee_split(&mut a, t, 100), None, "outside the marquee: no split");
        let k = gain_marquee_split(&mut a, t, 2000).expect("the piece inside");
        let r = &a.project.as_ref().unwrap().tracks[t].regions;
        assert_eq!((r[k].start, r[k].length), (1920, 1920));
        assert_eq!(r.len(), 3);
    }
}
