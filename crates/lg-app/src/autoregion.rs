//! Which regions live region automation (Read mode, Record Automation with Regions) writes
//! into when several tracks play through one channel strip (New Track With Same Channel):
//! the selected regions under the playhead on those tracks when there are any, else the
//! region under the playhead on the selected one of those tracks; with a strip of its own,
//! the moved track's region under the playhead.

use crate::app::App;

/// (track, region) pairs the move at `tick` on track `t`'s strip writes into.
pub fn targets(app: &App, t: usize, tick: u32) -> Vec<(usize, usize)> {
    let Some(p) = app.project.as_ref() else { return Vec::new() };
    let under = |tr: usize| -> Option<usize> { p.tracks.get(tr)?.regions.iter().position(|r| tick >= r.start && tick < r.start + r.length) };
    let owner = crate::tm::strip_owner(app, t);
    let group: Vec<usize> = (0..p.tracks.len()).filter(|&k| crate::tm::strip_owner(app, k) == owner).collect();
    if group.len() > 1 {
        let sel: Vec<(usize, usize)> = app.region_selection().into_iter().filter(|(tr, r)| group.contains(tr) && p.tracks[*tr].regions.get(*r).is_some_and(|x| tick >= x.start && tick < x.start + x.length)).collect();
        if !sel.is_empty() {
            return sel;
        }
        if let Some(s) = app.selected_track.filter(|s| group.contains(s)) {
            return under(s).map(|r| vec![(s, r)]).unwrap_or_default();
        }
    }
    under(t).map(|r| vec![(t, r)]).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_strip_writes_the_selected_track_or_regions() {
        let mut app = crate::tm::test_app();
        let ctx = egui::Context::default();
        let t = app.project.as_ref().unwrap().tracks.iter().position(|x| x.kind != lg_core::TrackKind::Audio && !x.regions.is_empty()).unwrap();
        app.selected_track = Some(t);
        assert!(crate::trackops::command(&mut app, &ctx, "New Track With Same Channel"));
        // a region on the new track at the same place as one on the first
        let r0 = app.project.as_ref().unwrap().tracks[t].regions[0].clone();
        app.project.as_mut().unwrap().tracks[t + 1].regions.push(r0.clone());
        let tick = r0.start + 1;
        // the second track selected: its region
        app.selected_track = Some(t + 1);
        app.select_regions(Vec::new());
        assert_eq!(targets(&app, t, tick), vec![(t + 1, 0)]);
        // a selected region there: that one
        app.select_regions(vec![(t, 0)]);
        assert_eq!(targets(&app, t, tick), vec![(t, 0)]);
        // a track of its own: the region under the playhead
        let other = app.project.as_ref().unwrap().tracks.iter().enumerate().position(|(k, x)| k != t && k != t + 1 && !x.regions.is_empty()).unwrap();
        let s = app.project.as_ref().unwrap().tracks[other].regions[0].start;
        assert_eq!(targets(&app, other, s), vec![(other, 0)]);
    }
}
