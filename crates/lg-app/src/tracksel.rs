//! Several tracks selected, as in Logic's Tracks area: a click selects one track, Ctrl-click
//! (Logic's Command-click) adds or removes one, Shift-click selects the range from the last
//! clicked track, Shift-Up / Shift-Down extend the selection. What is done to one selected
//! track (Mute, Solo, Record Enable, colour, icon, dragging it to a new place, Delete Track,
//! New Track With Duplicate Settings) is done to all of them, as one undo step.

use crate::app::App;

pub const COMMANDS: &[&str] = &[
    "Extend Track Selection Up",
    "Extend Track Selection Down",
    "Extend Track Selection to Top",
    "Extend Track Selection to Bottom",
    "Select Previous Track",
    "Select Next Track",
    "Delete Track",
];

fn id_of(app: &App, t: usize) -> Option<u64> {
    app.project.as_ref()?.tracks.get(t).map(|x| x.extra.id)
}

fn index_of(app: &App, id: u64) -> Option<usize> {
    app.project.as_ref()?.tracks.iter().position(|x| x.extra.id == id)
}

/// Each frame: a focused track outside the selection (set by a key command, a region click
/// …) makes it the selection, so what is drawn selected is what commands act on.
pub fn frame(app: &mut App) {
    let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
    app.ta.selected.retain(|&t| t < n);
    if let Some(t) = app.selected_track.filter(|&t| t < n) {
        if !app.ta.selected.contains(&t) {
            app.ta.selected = vec![t];
            app.ta.anchor = id_of(app, t);
            app.ta.sel_end = None;
        }
    }
}

/// A header click: plain selects the track alone, Ctrl (Command) toggles it, Shift selects
/// the visible rows from the last clicked track to it.
pub fn click(app: &mut App, t: usize, shift: bool, command: bool) {
    let rows = crate::trackarea::rows(app);
    let anchor = app.ta.anchor.and_then(|id| index_of(app, id)).filter(|a| rows.iter().any(|r| r.t == *a)).or(app.selected_track);
    if shift {
        if let Some(a) = anchor {
            let (pa, pb) = (rows.iter().position(|r| r.t == a), rows.iter().position(|r| r.t == t));
            if let (Some(pa), Some(pb)) = (pa, pb) {
                app.ta.selected = rows[pa.min(pb)..=pa.max(pb)].iter().map(|r| r.t).collect();
                app.ta.sel_end = id_of(app, t);
                // (the focused track stays the first one selected)
                if !app.selected_track.is_some_and(|f| app.ta.selected.contains(&f)) {
                    app.selected_track = Some(a);
                }
                return;
            }
        }
    } else if command {
        // (the selection as shown: the focused track when nothing else is)
        if app.ta.selected.is_empty() || app.selected_track.is_some_and(|f| !app.ta.selected.contains(&f)) {
            app.ta.selected = app.selected_track.into_iter().collect();
        }
        if let Some(k) = app.ta.selected.iter().position(|&x| x == t) {
            app.ta.selected.remove(k);
            if app.ta.selected.is_empty() {
                app.ta.selected = vec![t];
                app.selected_track = Some(t);
            } else if app.selected_track == Some(t) {
                // the focus goes to the first remaining track (in row order)
                app.selected_track = rows.iter().map(|r| r.t).find(|x| app.ta.selected.contains(x)).or(app.ta.selected.first().copied());
            }
        } else {
            app.ta.selected.push(t);
            if app.selected_track.is_none() {
                app.selected_track = Some(t);
            }
        }
        app.ta.anchor = id_of(app, t);
        app.ta.sel_end = None;
        return;
    }
    app.ta.selected = vec![t];
    app.selected_track = Some(t);
    app.ta.anchor = id_of(app, t);
    app.ta.sel_end = None;
}

/// With "Select regions on track selection" on: the regions of every selected track (only
/// those in the cycle when Cycle is on), as a plain click selects one track's.
pub fn select_regions_of_selection(app: &mut App) {
    if !app.logic_settings.on(crate::prefs::SELECT_REGIONS_ON_TRACK) {
        return;
    }
    let cycle = app.cycle_on().then_some(app.cycle);
    let sel = crate::trackarea::selection(app);
    let Some(p) = app.project.as_ref() else { return };
    let regs: Vec<(usize, usize)> = sel
        .iter()
        .filter_map(|&t| p.tracks.get(t).map(|tr| (t, tr)))
        .flat_map(|(t, tr)| tr.regions.iter().enumerate().filter(move |(_, r)| cycle.is_none_or(|(a, b)| r.start < b && r.start + r.length > a)).map(move |(k, _)| (t, k)))
        .collect();
    app.selected_regions = regs;
    app.selected_region = app.selected_regions.first().copied();
}

/// The tracks a header control on track `i` acts on: the whole selection when `i` is in a
/// selection of several, else `i` alone.
pub fn targets(app: &App, i: usize) -> Vec<usize> {
    let sel = crate::trackarea::selection(app);
    if sel.len() > 1 && sel.contains(&i) { sel } else { vec![i] }
}

/// A Mute or Solo button pressed on track `i` (no modifier): every selected track follows it.
pub fn spread_mute_solo(app: &mut App, i: usize, mute: Option<bool>, solo: Option<bool>) {
    let ts = targets(app, i);
    if let Some(p) = app.project.as_mut() {
        for t in ts {
            if let Some(tr) = p.tracks.get_mut(t) {
                if let Some(m) = mute {
                    tr.mute = m;
                }
                if let Some(s) = solo {
                    tr.solo = s;
                }
            }
        }
    }
}

/// Record Enable pressed on track `i`: every selected track (that can record) follows it.
pub fn spread_arm(app: &mut App, i: usize, on: bool) {
    for t in targets(app, i) {
        let locked = app.project.as_ref().and_then(|p| p.tracks.get(t)).is_none_or(|tr| tr.extra.set.protected || tr.extra.set.frozen);
        if on && !locked {
            app.armed.insert(t);
        } else if !on {
            app.armed.remove(&t);
        }
    }
}

/// A Track inspector parameter changed on the focused track `t`: the other selected tracks of
/// the same type take the parameters that changed (their others stay their own).
pub fn spread_props(app: &mut App, t: usize, before: crate::app::TrackProps, after: crate::app::TrackProps) {
    let kind = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|x| x.kind);
    for k in targets(app, t).into_iter().filter(|&k| k != t) {
        if app.project.as_ref().and_then(|p| p.tracks.get(k)).map(|x| x.kind) != kind {
            continue;
        }
        let mut o = app.track_props.get(&k).copied().unwrap_or_default();
        if before.transpose != after.transpose {
            o.transpose = after.transpose;
        }
        if before.velocity != after.velocity {
            o.velocity = after.velocity;
        }
        if before.delay != after.delay {
            o.delay = after.delay;
        }
        if before.delay_ms != after.delay_ms {
            o.delay_ms = after.delay_ms;
        }
        if before.key_limit != after.key_limit {
            o.key_limit = after.key_limit;
        }
        if before.vel_limit != after.vel_limit {
            o.vel_limit = after.vel_limit;
        }
        if before.no_transpose != after.no_transpose {
            o.no_transpose = after.no_transpose;
        }
        app.track_props.insert(k, o);
    }
}

/// Deletes the tracks (a stack's main track with its subtracks) as one undo step.
pub fn delete_tracks(app: &mut App, ts: &[usize]) -> bool {
    let Some(p) = app.project.as_ref() else { return false };
    let mut all: Vec<usize> = Vec::new();
    for &t in ts.iter().filter(|&&t| t < p.tracks.len()) {
        all.extend(lg_core::arrange::group(&p.tracks, t));
    }
    all.sort_unstable();
    all.dedup();
    if all.is_empty() {
        return false;
    }
    app.checkpoint(if all.len() > 1 { "Delete Tracks" } else { "Delete Track" });
    if let Some(p) = app.project.as_mut() {
        for &t in all.iter().rev() {
            p.tracks.remove(t);
            if t < app.programs.len() {
                app.programs.remove(t);
            }
        }
    }
    crate::mixmulti::tracks_removed(app, &all);
    app.selected_region = None;
    app.selected_regions.clear();
    app.selected_notes.clear();
    app.after_edit();
    // the track that took the first deleted one's place (or the last) is selected
    let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
    let focus = (n > 0).then(|| all[0].min(n - 1));
    app.selected_track = focus;
    app.ta.selected = focus.into_iter().collect();
    app.ta.anchor = focus.and_then(|t| id_of(app, t));
    app.ta.sel_end = None;
    true
}

/// The Delete key in the Tracks area with nothing else to delete: the selected tracks go.
pub fn delete_selected(app: &mut App) -> bool {
    let sel = crate::trackarea::selection(app);
    delete_tracks(app, &sel)
}

/// Moves the selected tracks (dragged by one of them) together before visible row
/// `before_row`, keeping their order; one undo step.
pub fn move_selected(app: &mut App, dragged: usize, before_row: usize) {
    let sel = targets(app, dragged);
    if sel.len() < 2 {
        crate::trackarea::move_track(app, dragged, before_row);
        return;
    }
    let rows = crate::trackarea::rows(app);
    let Some(p) = app.project.as_ref() else { return };
    // (the place: the first unselected row at or after the drop row)
    let target = rows.iter().skip(before_row).map(|r| r.t).find(|t| !sel.contains(t)).map(|t| p.tracks[t].extra.id);
    let ids: Vec<u64> = sel.iter().map(|&t| p.tracks[t].extra.id).collect();
    let mut tracks = p.tracks.clone();
    let mut order: Vec<usize> = (0..tracks.len()).collect();
    let mut moved = false;
    for id in &ids {
        let Some(from) = tracks.iter().position(|x| x.extra.id == *id) else { continue };
        let before = target.and_then(|tid| tracks.iter().position(|x| x.extra.id == tid)).unwrap_or(tracks.len());
        if let Some(step) = lg_core::arrange::move_group(&mut tracks, from, before) {
            order = step.iter().map(|&k| order[k]).collect();
            moved = true;
        }
    }
    if !moved {
        return;
    }
    app.checkpoint("Move Tracks");
    if let Some(p) = app.project.as_mut() {
        p.tracks = tracks;
    }
    let old = std::mem::take(&mut app.programs);
    app.programs = order.iter().map(|&k| old.get(k).copied().unwrap_or(0)).collect();
    app.after_edit();
    // (the moved tracks stay selected)
    let now: Vec<usize> = ids.iter().filter_map(|&id| index_of(app, id)).collect();
    if !now.is_empty() {
        let focus = app.selected_track.and_then(|f| id_of(app, f));
        app.ta.selected = now.clone();
        if focus.and_then(|id| index_of(app, id)).is_none_or(|f| !now.contains(&f)) {
            app.selected_track = now.first().copied();
        }
    }
}

/// Runs `name` once per selected track (each one focused in turn), as one undo step.
pub fn each_selected(app: &mut App, ctx: &egui::Context, name: &str, run: fn(&mut App, &egui::Context, &str) -> bool) -> bool {
    let sel = crate::trackarea::selection(app);
    if sel.len() < 2 {
        return false;
    }
    let ids: Vec<u64> = sel.iter().filter_map(|&t| id_of(app, t)).collect();
    let before = app.undo.len();
    let mut made: Vec<usize> = Vec::new();
    // (bottom first, so the new tracks below each one don't shift the ones still to do)
    for id in ids.iter().rev() {
        let Some(t) = index_of(app, *id) else { continue };
        app.selected_track = Some(t);
        app.ta.selected = vec![t];
        let n0 = app.project.as_ref().map_or(0, |p| p.tracks.len());
        run(app, ctx, name);
        let n1 = app.project.as_ref().map_or(0, |p| p.tracks.len());
        if let Some(nt) = app.selected_track.filter(|_| n1 > n0) {
            // (earlier made tracks below shift down)
            for m in &mut made {
                if *m >= nt {
                    *m += n1 - n0;
                }
            }
            made.push(nt);
        }
    }
    // (one undo step: the first checkpoint holds the state before)
    if app.undo.len() > before + 1 {
        app.undo.truncate(before + 1);
    }
    made.sort_unstable();
    if made.is_empty() {
        app.ta.selected = ids.iter().filter_map(|&id| index_of(app, id)).collect();
        app.selected_track = app.ta.selected.first().copied();
    } else {
        app.selected_track = made.first().copied();
        app.ta.selected = made;
    }
    true
}

fn extend_to(app: &mut App, end: usize) {
    let rows = crate::trackarea::rows(app);
    let a = app.ta.anchor.and_then(|id| index_of(app, id)).or(app.selected_track);
    let Some(a) = a else { return };
    let (pa, pb) = (rows.iter().position(|r| r.t == a), rows.iter().position(|r| r.t == end));
    if let (Some(pa), Some(pb)) = (pa, pb) {
        app.ta.selected = rows[pa.min(pb)..=pa.max(pb)].iter().map(|r| r.t).collect();
        app.ta.anchor = id_of(app, a);
        app.ta.sel_end = id_of(app, end);
        if !app.selected_track.is_some_and(|f| app.ta.selected.contains(&f)) {
            app.selected_track = Some(a);
        }
    }
}

pub fn command(app: &mut App, ctx: &egui::Context, name: &str) -> bool {
    if !COMMANDS.contains(&name) && !name.starts_with("New Track With Duplicate Settings") {
        return false;
    }
    let rows = crate::trackarea::rows(app);
    if rows.is_empty() && name != "Delete Track" {
        return false;
    }
    let pos_of = |t: Option<usize>| t.and_then(|t| rows.iter().position(|r| r.t == t));
    match name {
        "Extend Track Selection Up" | "Extend Track Selection Down" => {
            frame(app);
            let end = app.ta.sel_end.and_then(|id| index_of(app, id)).or(app.ta.anchor.and_then(|id| index_of(app, id))).or(app.selected_track);
            let Some(pe) = pos_of(end) else { return false };
            let to = if name.ends_with("Up") { pe.saturating_sub(1) } else { (pe + 1).min(rows.len() - 1) };
            extend_to(app, rows[to].t);
        }
        "Extend Track Selection to Top" => extend_to(app, rows[0].t),
        "Extend Track Selection to Bottom" => extend_to(app, rows[rows.len() - 1].t),
        "Select Previous Track" | "Select Next Track" => {
            let p = pos_of(app.selected_track);
            let to = match p {
                Some(p) if name.contains("Previous") => p.saturating_sub(1),
                Some(p) => (p + 1).min(rows.len() - 1),
                None => 0,
            };
            click(app, rows[to].t, false, false);
        }
        "Delete Track" => return delete_selected(app),
        "New Track With Duplicate Settings" | "New Track With Duplicate Settings and Content" => {
            return each_selected(app, ctx, name, crate::trackops::command);
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app4() -> App {
        let mut app = crate::tm::test_app();
        if let Some(p) = app.project.as_mut() {
            while p.tracks.len() < 5 {
                let n = p.tracks.len();
                p.tracks.push(lg_core::Track::new(&format!("T{n}"), lg_core::TrackKind::Instrument));
                app.programs.push(0);
            }
        }
        app.after_edit();
        click(&mut app, 0, false, false);
        app
    }

    #[test]
    fn ctrl_click_toggles_and_keeps_the_rest() {
        let mut app = app4();
        click(&mut app, 2, false, true);
        click(&mut app, 3, false, true);
        assert_eq!(crate::trackarea::selection(&app), vec![0, 2, 3]);
        assert_eq!(app.selected_track, Some(0));
        // removing one keeps the others
        click(&mut app, 2, false, true);
        assert_eq!(crate::trackarea::selection(&app), vec![0, 3]);
        // removing the focused one moves the focus to the first remaining
        click(&mut app, 0, false, true);
        assert_eq!(crate::trackarea::selection(&app), vec![3]);
        assert_eq!(app.selected_track, Some(3));
    }

    #[test]
    fn shift_click_and_shift_arrows_select_ranges() {
        let mut app = app4();
        click(&mut app, 1, false, false);
        click(&mut app, 3, true, false);
        assert_eq!(crate::trackarea::selection(&app), vec![1, 2, 3]);
        assert_eq!(app.selected_track, Some(1));
        let ctx = egui::Context::default();
        assert!(command(&mut app, &ctx, "Extend Track Selection Down"));
        assert_eq!(crate::trackarea::selection(&app), vec![1, 2, 3, 4]);
        command(&mut app, &ctx, "Extend Track Selection Up");
        command(&mut app, &ctx, "Extend Track Selection Up");
        command(&mut app, &ctx, "Extend Track Selection Up");
        assert_eq!(crate::trackarea::selection(&app), vec![1]);
        command(&mut app, &ctx, "Extend Track Selection Up");
        assert_eq!(crate::trackarea::selection(&app), vec![0, 1]);
        command(&mut app, &ctx, "Select Next Track");
        assert_eq!(crate::trackarea::selection(&app), vec![2]);
    }

    #[test]
    fn delete_removes_all_selected_in_one_undo_step() {
        let mut app = app4();
        let names: Vec<String> = app.project.as_ref().unwrap().tracks.iter().map(|t| t.name.clone()).collect();
        click(&mut app, 1, false, false);
        click(&mut app, 3, false, true);
        let undo0 = app.undo.len();
        let ctx = egui::Context::default();
        assert!(command(&mut app, &ctx, "Delete Track"));
        let now: Vec<String> = app.project.as_ref().unwrap().tracks.iter().map(|t| t.name.clone()).collect();
        assert_eq!(now, vec![names[0].clone(), names[2].clone(), names[4].clone()]);
        assert_eq!(app.undo.len(), undo0 + 1);
        assert_eq!(app.programs.len(), 3);
    }

    #[test]
    fn mute_solo_arm_follow_the_selection() {
        let mut app = app4();
        click(&mut app, 1, false, false);
        click(&mut app, 2, true, false);
        spread_mute_solo(&mut app, 2, Some(true), None);
        let p = app.project.as_ref().unwrap();
        assert!(p.tracks[1].mute && p.tracks[2].mute && !p.tracks[0].mute && !p.tracks[3].mute);
        spread_arm(&mut app, 1, true);
        assert!(app.armed.contains(&1) && app.armed.contains(&2) && !app.armed.contains(&0));
        // a track outside the selection: itself only
        spread_mute_solo(&mut app, 4, None, Some(true));
        assert_eq!(app.project.as_ref().unwrap().tracks.iter().filter(|t| t.solo).count(), 1);
    }

    #[test]
    fn inspector_parameters_go_to_selected_tracks_of_the_same_type() {
        let mut app = app4();
        // tracks 3 and 4 are instrument tracks
        click(&mut app, 3, false, false);
        click(&mut app, 4, false, true);
        app.track_props.insert(4, crate::app::TrackProps { velocity: 9, ..Default::default() });
        let before = crate::app::TrackProps::default();
        let after = crate::app::TrackProps { transpose: 5, ..Default::default() };
        app.track_props.insert(3, after);
        spread_props(&mut app, 3, before, after);
        let o = app.track_props[&4];
        assert_eq!((o.transpose, o.velocity), (5, 9));
        assert!(!app.track_props.contains_key(&0));
    }

    #[test]
    fn dragging_moves_the_selected_tracks_together() {
        let mut app = app4();
        let names: Vec<String> = app.project.as_ref().unwrap().tracks.iter().map(|t| t.name.clone()).collect();
        click(&mut app, 0, false, false);
        click(&mut app, 2, false, true);
        let undo0 = app.undo.len();
        // dropped before row 4 (the last track)
        move_selected(&mut app, 2, 4);
        let now: Vec<String> = app.project.as_ref().unwrap().tracks.iter().map(|t| t.name.clone()).collect();
        assert_eq!(now, vec![names[1].clone(), names[3].clone(), names[0].clone(), names[2].clone(), names[4].clone()]);
        assert_eq!(app.undo.len(), undo0 + 1);
        assert_eq!(crate::trackarea::selection(&app), vec![2, 3]);
    }

    #[test]
    fn duplicate_makes_one_per_selected_track() {
        let mut app = app4();
        click(&mut app, 0, false, false);
        click(&mut app, 2, false, true);
        let (n0, undo0) = (app.project.as_ref().unwrap().tracks.len(), app.undo.len());
        let ctx = egui::Context::default();
        assert!(command(&mut app, &ctx, "New Track With Duplicate Settings"));
        assert_eq!(app.project.as_ref().unwrap().tracks.len(), n0 + 2);
        assert_eq!(app.undo.len(), undo0 + 1);
        assert_eq!(crate::trackarea::selection(&app), vec![1, 4]);
    }
}
