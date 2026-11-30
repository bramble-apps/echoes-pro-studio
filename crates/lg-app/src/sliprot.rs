//! Logic's Slip and Rotate tools and commands for every kind of region.
//!
//! - Slip: a region's content moves (by the nudge value for the commands, by Snap-value steps
//!   while the Slip tool drags) while its borders stay put. An audio region moves its place in
//!   the file, so it only slips as far as the file reaches past the region's borders (the
//!   source content must exceed the region by the slip amount). MIDI events move with it;
//!   events slipped out of the borders are dropped (as the existing Slip commands do).
//! - Rotate: as Slip, but what passes one border comes back in at the other. An audio region
//!   becomes a one-track folder of two regions (the tail of the audio, then its head), drawn
//!   as one region with a folder icon at its upper left; rotating again keeps the two regions
//!   and moves their junction. The folder icon's menu unpacks the folder (two plain regions)
//!   or unpacks and merges it into one region (a new file, as Join does).
//! - A Session Player region is first converted to a MIDI region.
//!
//! Each slip or rotation is one undo step. The folder is kept in `RegionExt::fold` and in the
//! Studio sidecar (`rfold` lines).

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use egui::{vec2, Color32, Rect, Sense};

use crate::app::App;
use crate::edit::Tool;

pub const COMMANDS: &[&str] = &["Slip Tool", "Rotate Tool", "Set Slip Tool", "Set Rotate Tool", "Unpack Folder", "Unpack and Merge Folder"];


/// A Slip / Rotate tool drag in progress.
#[derive(Clone, Debug)]
struct Drag {
    rotate: bool,
    /// Ticks the pointer has moved, and the step (the Snap value) the content moves by.
    moved: f32,
    step: f32,
    applied: i64,
}

thread_local! {
    static DRAG: std::cell::RefCell<Option<Drag>> = const { std::cell::RefCell::new(None) };
}

// ---- the pure parts ---------------------------------------------------------------------------

/// An audio region's new file offset when its content slips `by` frames to the right (negative:
/// left): None when the file doesn't reach that far past the region's borders.
pub fn slip_offset(offset: usize, region_frames: usize, file_frames: usize, by: i64) -> Option<usize> {
    let o = offset as i64 - by;
    (o >= 0 && o as usize + region_frames <= file_frames).then_some(o as usize)
}

/// The two parts of an audio region of `len` frames from file offset `base`, rotated right by
/// `by` frames: (frames of the first part, its file offset, the second part's file offset).
/// None when the rotation comes full circle (one region again).
pub fn rotate_parts(base: usize, len: usize, by: i64) -> Option<(usize, usize, usize)> {
    if len == 0 {
        return None;
    }
    let d = by.rem_euclid(len as i64) as usize;
    (d != 0).then_some((d, base + len - d, base))
}

/// MIDI notes slipped (or rotated within [start, end)) by `by` ticks.
pub fn move_notes(notes: &[lg_core::events::Note], start: u32, end: u32, by: i64, rotate: bool) -> Vec<lg_core::events::Note> {
    let (s, e) = (start as i64, end as i64);
    let mut out: Vec<lg_core::events::Note> = notes
        .iter()
        .filter_map(|n| {
            let mut p = n.pos as i64 + by;
            if rotate {
                p = s + (p - s).rem_euclid((e - s).max(1));
            } else if p < s || p >= e {
                return None;
            }
            Some(lg_core::events::Note { pos: p.max(0) as u32, ..*n })
        })
        .collect();
    out.sort_by_key(|n| n.pos);
    out
}

// ---- the app parts ----------------------------------------------------------------------------

fn frames_between(app: &App, a: u32, b: u32, rate: f64) -> i64 {
    ((app.seconds_at(b as f64) - app.seconds_at(a as f64)) * rate).round() as i64
}

/// A Session Player region is converted to a MIDI region before it is slipped or rotated.
fn convert_players(app: &mut App, sel: &[(usize, usize)]) {
    let players: Vec<(usize, usize)> = sel.iter().copied().filter(|x| app.players.contains_key(x)).collect();
    if players.is_empty() {
        return;
    }
    let keep = (app.selected_regions.clone(), app.selected_region);
    app.selected_regions = players;
    app.selected_region = app.selected_regions.first().copied();
    crate::spx::command(app, "Convert to MIDI Region");
    (app.selected_regions, app.selected_region) = keep;
}

/// The other regions of `(t, r)`'s rotation folder (empty: not in one).
pub fn fold_mates(app: &App, t: usize, r: usize) -> Vec<usize> {
    let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)) else { return Vec::new() };
    let id = tr.regions.get(r).map_or(0, |g| g.ext.fold);
    if id == 0 {
        return Vec::new();
    }
    (0..tr.regions.len()).filter(|&k| k != r && tr.regions[k].ext.fold == id).collect()
}

/// A click on a folder's region selects the whole folder.
pub fn select_fold(app: &mut App, t: usize, r: usize) {
    for k in fold_mates(app, t, r) {
        if !app.selected_regions.contains(&(t, k)) {
            app.selected_regions.push((t, k));
        }
    }
}

/// Slip (or rotate) the selected regions' content by `ticks` (one undo step). An audio region
/// slips only as far as its file reaches; rotating one makes (or re-rotates) its folder.
pub fn apply(app: &mut App, ticks: i64, rotate: bool) -> bool {
    let sel = app.region_selection();
    if sel.is_empty() || ticks == 0 {
        return false;
    }
    convert_players(app, &sel);
    let audio: Vec<(usize, usize)> = sel.iter().copied().filter(|&(t, r)| is_audio(app, t, r)).collect();
    let midi: Vec<(usize, usize)> = sel.iter().copied().filter(|x| !audio.contains(x)).collect();
    crate::audioedit::checkpoint(app, if rotate { "Rotate" } else { "Slip" });
    if let Some(p) = app.project.as_mut() {
        for &(t, r) in &midi {
            if let Some(rg) = p.tracks.get_mut(t).and_then(|tr| tr.regions.get_mut(r)) {
                rg.notes = move_notes(&rg.notes, rg.start, rg.start + rg.length, ticks, rotate);
            }
        }
    }
    if rotate {
        // (whole folders once each: the folder's first region stands for it)
        let mut seen = std::collections::HashSet::new();
        let mut todo = Vec::new();
        for &(t, r) in &audio {
            let id = app.project.as_ref().map_or(0, |p| p.tracks[t].regions[r].ext.fold);
            if id == 0 || seen.insert((t, id)) {
                todo.push((t, r));
            }
        }
        // (from the end, so the indices of the ones still to do don't move)
        todo.sort_by(|a, b| b.cmp(a));
        for (t, r) in todo {
            rotate_audio(app, t, r, ticks);
        }
    } else {
        for &(t, r) in &audio {
            slip_audio(app, t, r, ticks);
        }
    }
    app.after_edit();
    app.load_engine();
    true
}

fn is_audio(app: &App, t: usize, r: usize) -> bool {
    app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).is_some_and(|g| g.audio.is_some())
}

fn slip_audio(app: &mut App, t: usize, r: usize, ticks: i64) {
    let Some((rate, file_frames)) = crate::regiontrim::ensure_loaded(app, t, r) else { return };
    let Some((s, e)) = app.project.as_ref().map(|p| (p.tracks[t].regions[r].start, p.tracks[t].regions[r].start + p.tracks[t].regions[r].length)) else { return };
    let len = frames_between(app, s, e, rate).max(0) as usize;
    let by = if ticks >= 0 { frames_between(app, s, s + ticks as u32, rate) } else { -frames_between(app, s, s + (-ticks) as u32, rate) };
    let mut x = crate::audioedit::extras(app, t, r);
    // (as far as the file reaches: the slip stops at its start or end)
    let max_right = x.offset as i64;
    let max_left = file_frames as i64 - (x.offset + len) as i64;
    let by = by.clamp(-max_left.max(0), max_right.max(0));
    if let Some(o) = slip_offset(x.offset, len, file_frames, by) {
        x.offset = o;
        crate::audioedit::set_extras(app, t, r, x);
        if let Some(rg) = app.project.as_mut().map(|p| &mut p.tracks[t].regions[r]) {
            rg.props.audio_offset = o as u32;
        }
    }
}

/// Rotate audio region (t, r) (or the folder it is in) by `ticks`.
fn rotate_audio(app: &mut App, t: usize, r: usize, ticks: i64) {
    let Some((rate, _)) = crate::regiontrim::ensure_loaded(app, t, r) else { return };
    let mates = fold_mates(app, t, r);
    // the folder as one region: its span, and the audio from its base offset
    let mut parts: Vec<usize> = mates.clone();
    parts.push(r);
    let Some(p) = app.project.as_ref() else { return };
    parts.sort_by_key(|&k| p.tracks[t].regions[k].start);
    let first = parts[0];
    let last = *parts.last().unwrap_or(&r);
    let s = p.tracks[t].regions[first].start;
    let e = p.tracks[t].regions[last].start + p.tracks[t].regions[last].length;
    let len = frames_between(app, s, e, rate).max(0) as usize;
    // (a folder: its second part plays the audio from the base; the first part's length is how
    // far it is rotated)
    let (base, done) = if parts.len() == 2 {
        let j = app.project.as_ref().map_or(s, |p| p.tracks[t].regions[last].start);
        (crate::audioedit::extras(app, t, last).offset, frames_between(app, s, j, rate))
    } else {
        (crate::audioedit::extras(app, t, r).offset, 0)
    };
    let by = if ticks >= 0 { frames_between(app, s, s + ticks as u32, rate) } else { -frames_between(app, s, s + (-ticks) as u32, rate) };
    let id = match app.project.as_ref().map_or(0, |p| p.tracks[t].regions[first].ext.fold) {
        0 => new_fold_id(app),
        id => id,
    };
    let parts_now = rotate_parts(base, len, done + by);
    // the junction tick: where the first part's frames end
    let junction = parts_now.map(|(d, _, _)| crate::smarttempo::tick_at(app, app.seconds_at(s as f64) + d as f64 / rate).round().clamp(s as f64 + 1.0, e as f64 - 1.0) as u32);
    let first_x = crate::audioedit::extras(app, t, first);
    let (gain, file) = (first_x.gain_db, first_x.file.clone());
    let fades = (crate::audioedit::extras(app, t, first).fades, crate::audioedit::extras(app, t, last).fades);
    rekey(app, t, |tr| {
        let mut template = tr.regions[first].clone();
        template.ext.fold = 0;
        let mut del = parts.clone();
        del.sort_by(|a, b| b.cmp(a));
        for k in del {
            tr.regions.remove(k);
        }
        // (the tag 0: extras made afresh below, not carried from a stashed region)
        template.props.tag = 0;
        match (parts_now, junction) {
            (Some((_, off_a, off_b)), Some(j)) => {
                let mut a = template.clone();
                a.start = s;
                a.length = j - s;
                a.props.audio_offset = off_a as u32;
                a.ext.fold = id;
                let mut b = template;
                b.start = j;
                b.length = e - j;
                b.props.audio_offset = off_b as u32;
                b.ext.fold = id;
                tr.regions.push(a);
                tr.regions.push(b);
            }
            _ => {
                let mut one = template;
                one.start = s;
                one.length = e - s;
                one.props.audio_offset = base as u32;
                tr.regions.push(one);
            }
        }
    });
    // the new parts' extras: their offsets, the folder's gain, its outer fades
    let n = app.project.as_ref().map_or(0, |p| p.tracks[t].regions.len());
    let mut sel = Vec::new();
    for k in 0..n {
        let Some(g) = app.project.as_ref().map(|p| &p.tracks[t].regions[k]) else { continue };
        if g.start < s || g.start + g.length > e || g.audio.as_ref().map(|a| &a.file) != Some(&file) {
            continue;
        }
        let (gs, ge, off) = (g.start, g.start + g.length, g.props.audio_offset as usize);
        let mut x = crate::audioedit::extras(app, t, k);
        x.offset = off;
        x.gain_db = gain;
        x.fades.in_ms = if gs == s { fades.0.in_ms } else { 0 };
        x.fades.out_ms = if ge == e { fades.1.out_ms } else { 0 };
        crate::audioedit::set_extras(app, t, k, x);
        sel.push((t, k));
    }
    app.selected_regions = sel;
    app.selected_region = app.selected_regions.first().copied();
}

/// An edit of track `t`'s region list with every region's audio extras following it (they are
/// kept by region index); regions the edit makes get fresh extras (tag 0).
fn rekey(app: &mut App, t: usize, f: impl FnOnce(&mut lg_core::Track)) {
    let n = app.project.as_ref().and_then(|p| p.tracks.get(t)).map_or(0, |tr| tr.regions.len());
    let mut stash = Vec::new();
    for r in 0..n {
        stash.push(app.audio_edit.regions.remove(&(t, r)));
        if let Some(g) = app.project.as_mut().map(|p| &mut p.tracks[t].regions[r]) {
            g.props.tag = r as u32 + 1;
        }
    }
    if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
        f(tr);
        tr.regions.sort_by_key(|g| g.start);
    }
    let n = app.project.as_ref().map_or(0, |p| p.tracks[t].regions.len());
    for r in 0..n {
        let Some(g) = app.project.as_mut().map(|p| &mut p.tracks[t].regions[r]) else { continue };
        let tag = std::mem::take(&mut g.props.tag) as usize;
        if let Some(Some(x)) = stash.get(tag.wrapping_sub(1)).cloned() {
            app.audio_edit.regions.insert((t, r), x);
        }
    }
}

fn new_fold_id(app: &App) -> u64 {
    app.project.as_ref().map_or(0, |p| p.tracks.iter().flat_map(|t| t.regions.iter().map(|g| g.ext.fold)).max().unwrap_or(0)) + 1
}

/// The folder icon's commands.
pub fn unpack(app: &mut App, t: usize, r: usize, merge: bool) {
    let mut parts = fold_mates(app, t, r);
    parts.push(r);
    if parts.len() < 2 {
        return;
    }
    if merge {
        let sel: Vec<(usize, usize)> = parts.iter().map(|&k| (t, k)).collect();
        crate::joinaudio::join_audio(app, &sel);
        // (the joined region is a new one; any part left behind leaves the folder)
        clear_fold(app, t, &parts);
    } else {
        app.checkpoint("Unpack Folder");
        clear_fold(app, t, &parts);
        app.selected_regions = parts.iter().map(|&k| (t, k)).collect();
        app.after_edit();
    }
}

fn clear_fold(app: &mut App, t: usize, parts: &[usize]) {
    let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) else { return };
    let ids: Vec<u64> = parts.iter().filter_map(|&k| tr.regions.get(k).map(|g| g.ext.fold)).filter(|&i| i != 0).collect();
    for g in &mut tr.regions {
        if ids.contains(&g.ext.fold) {
            g.ext.fold = 0;
        }
    }
}

pub fn command(app: &mut App, name: &str) -> bool {
    match name {
        "Unpack Folder" | "Unpack and Merge Folder" => {
            let Some((t, r)) = app.selected_region else { return false };
            if fold_mates(app, t, r).is_empty() {
                return false;
            }
            unpack(app, t, r, name.contains("Merge"));
            true
        }
        _ => false,
    }
}

// ---- the tool -------------------------------------------------------------------------------

/// A Slip / Rotate tool press on a region: the selected regions (or this one) take part.
pub fn press(app: &mut App, tool: Tool, t: usize, r: usize, px_per_tick: f32) -> bool {
    if !matches!(tool, Tool::Slip | Tool::Rotate) {
        return false;
    }
    if !app.region_selection().contains(&(t, r)) {
        app.selected_regions = vec![(t, r)];
        app.selected_region = Some((t, r));
        select_fold(app, t, r);
    }
    let step = if app.snap_on { crate::arranging::snap_grid(app, px_per_tick).max(1.0) } else { 1.0 };
    DRAG.with(|d| *d.borrow_mut() = Some(Drag { rotate: tool == Tool::Rotate, moved: 0.0, step, applied: 0 }));
    true
}

/// While the tool drags: the content follows in Snap-value steps (shown in the help tag); the
/// edit is made on release. True while a Slip / Rotate drag runs.
pub fn drag(app: &mut App, dx_ticks: f32) -> bool {
    DRAG.with(|d| {
        let mut d = d.borrow_mut();
        let Some(g) = d.as_mut() else { return false };
        g.moved += dx_ticks;
        g.applied = ((g.moved / g.step).round() * g.step) as i64;
        let sig = app.project.as_ref().map_or((4, 4), |p| p.signature);
        let amount = crate::app::bbdt_len(g.applied.unsigned_abs() as u32, sig);
        app.help_tag = Some(vec![(if g.rotate { "Rotate:" } else { "Slip:" }.into(), format!("{}{amount}", if g.applied < 0 { "-" } else { "+" }))]);
        true
    })
}

/// Release: the content moves (one undo step).
pub fn release(app: &mut App) -> bool {
    let Some(g) = DRAG.with(|d| d.borrow_mut().take()) else { return false };
    app.help_tag = None;
    if g.applied != 0 {
        apply(app, g.applied, g.rotate);
    }
    true
}

// ---- the folder icon --------------------------------------------------------------------------

/// The folder icon at a rotated region's upper left (its first part), with its menu.
pub fn region_ui(app: &mut App, ui: &mut egui::Ui, rr: Rect, t: usize, r: usize) {
    let Some(g) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)) else { return };
    if g.ext.fold == 0 {
        return;
    }
    let mates = fold_mates(app, t, r);
    let first = app.project.as_ref().is_some_and(|p| mates.iter().all(|&k| p.tracks[t].regions[k].start > p.tracks[t].regions[r].start));
    // (the junction: a thin line at the start of the second part)
    if !first {
        ui.painter().vline(rr.min.x, rr.y_range(), egui::Stroke::new(1.0, Color32::from_black_alpha(140)));
        return;
    }
    let icon = Rect::from_min_size(rr.min + vec2(3.0, 2.0), vec2(14.0, 12.0));
    if rr.width() < 20.0 {
        return;
    }
    crate::glyphs::paint(ui.painter(), icon, crate::glyphs::ph_fill::FOLDER_SIMPLE, 11.0, Color32::from_black_alpha(200));
    let resp = ui.interact(icon, egui::Id::new(("lg-rfold", t, r)), Sense::click()).on_hover_text("Folder");
    egui::Popup::menu(&resp).show_fit(|ui| {
        if ui.button("Unpack Folder").clicked() {
            unpack(app, t, r, false);
            ui.close();
        }
        if ui.button("Unpack and Merge Folder").clicked() {
            unpack(app, t, r, true);
            ui.close();
        }
    });
}

// ---- the sidecar ------------------------------------------------------------------------------

pub fn sidecar_lines(app: &App) -> String {
    let mut out = String::new();
    let Some(p) = app.project.as_ref() else { return out };
    for (t, tr) in p.tracks.iter().enumerate() {
        for (r, g) in tr.regions.iter().enumerate() {
            if g.ext.fold != 0 {
                out += &format!("rfold\t{t}\t{r}\t{}\n", g.ext.fold);
            }
        }
    }
    out
}

pub fn apply_line(app: &mut App, t: &str, rest: &str) -> bool {
    let mut it = rest.split('\t');
    let (Ok(t), Some(Ok(r)), Some(Ok(id))) = (t.parse::<usize>(), it.next().map(str::parse::<usize>), it.next().map(str::parse::<u64>)) else { return false };
    let Some(g) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) else { return false };
    g.ext.fold = id;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_core::events::Note;

    fn n(pos: u32) -> Note {
        Note { channel: 0, pitch: 60, velocity: 90, pos, len: 10, muted: false }
    }

    #[test]
    fn slip_needs_audio_past_the_borders() {
        // a region of 100 frames from frame 50 of a 200-frame file
        assert_eq!(slip_offset(50, 100, 200, 20), Some(30), "right: the earlier audio comes in");
        assert_eq!(slip_offset(50, 100, 200, -50), Some(100));
        assert_eq!(slip_offset(50, 100, 200, 51), None, "not past the file's start");
        assert_eq!(slip_offset(50, 100, 200, -51), None, "not past its end");
    }

    #[test]
    fn rotation_wraps_and_comes_full_circle() {
        assert_eq!(rotate_parts(10, 100, 30), Some((30, 80, 10)));
        assert_eq!(rotate_parts(10, 100, -30), Some((70, 40, 10)));
        assert_eq!(rotate_parts(10, 100, 130), Some((30, 80, 10)));
        assert_eq!(rotate_parts(10, 100, 100), None);
    }

    #[test]
    fn notes_slip_and_rotate_inside_the_borders() {
        let v = vec![n(0), n(900)];
        let s: Vec<u32> = move_notes(&v, 0, 960, 100, false).iter().map(|n| n.pos).collect();
        assert_eq!(s, vec![100], "slipped out: dropped");
        let r: Vec<u32> = move_notes(&v, 0, 960, 100, true).iter().map(|n| n.pos).collect();
        assert_eq!(r, vec![40, 100], "rotated round");
    }

    #[test]
    fn tools_are_in_the_tracks_menu_without_keys() {
        assert!(Tool::TRACKS.contains(&Tool::Slip) && Tool::TRACKS.contains(&Tool::Rotate));
        assert_eq!((Tool::Slip.key(), Tool::Rotate.key()), ("", ""));
        assert_eq!((Tool::Slip.name(), Tool::Rotate.name()), ("Slip Tool", "Rotate Tool"));
        let mut app = crate::tm::test_app();
        let ctx = egui::Context::default();
        assert!(app.edit_command(&ctx, "Set Rotate Tool"));
        assert_eq!(app.tool, Tool::Rotate);
    }

    #[test]
    fn midi_tool_drag_moves_by_snap_steps_and_undoes() {
        let mut app = crate::tm::test_app();
        app.set_project(crate::demo::song(), true);
        let p = app.project.as_ref().unwrap();
        let (t, r) = p.tracks.iter().enumerate().find_map(|(t, tr)| tr.regions.iter().position(|g| g.notes.len() > 1 && g.audio.is_none()).map(|r| (t, r))).unwrap();
        let before: Vec<u32> = p.tracks[t].regions[r].notes.iter().map(|n| n.pos).collect();
        assert!(press(&mut app, Tool::Rotate, t, r, 0.05));
        let step = DRAG.with(|d| d.borrow().as_ref().unwrap().step);
        assert!(drag(&mut app, step * 1.2));
        assert!(release(&mut app));
        let after: Vec<u32> = app.project.as_ref().unwrap().tracks[t].regions[r].notes.iter().map(|n| n.pos).collect();
        assert_ne!(before, after);
        assert_eq!(after.len(), before.len(), "rotation keeps every note");
        app.undo();
        let back: Vec<u32> = app.project.as_ref().unwrap().tracks[t].regions[r].notes.iter().map(|n| n.pos).collect();
        assert_eq!(back, before);
    }

    #[test]
    fn folder_selects_as_one_unpacks_and_persists() {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        let mut tr = lg_core::Track::new("Audio", lg_core::TrackKind::Audio);
        for (s, len) in [(0, 960), (960, 2880)] {
            let mut g = lg_core::Region { name: "r".into(), start: s, length: len, notes: Vec::new(), audio: Some(lg_core::project::AudioRef { file: "x.wav".into(), seconds: 4.0 }), muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
            g.ext.fold = 7;
            tr.regions.push(g);
        }
        p.tracks.push(tr);
        app.after_edit();
        app.selected_regions = vec![(0, 1)];
        select_fold(&mut app, 0, 1);
        assert_eq!(app.selected_regions.len(), 2);
        let side = sidecar_lines(&app);
        assert_eq!(side.lines().count(), 2);
        app.selected_region = Some((0, 0));
        assert!(command(&mut app, "Unpack Folder"));
        assert!(fold_mates(&app, 0, 0).is_empty());
        for l in side.lines() {
            let v: Vec<&str> = l.splitn(3, '\t').collect();
            assert!(apply_line(&mut app, v[1], v[2]));
        }
        assert_eq!(fold_mates(&app, 0, 0), vec![1]);
    }
}
