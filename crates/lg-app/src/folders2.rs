//! Packed folders, second round: the folder's own MIDI region parameters (they apply to every
//! MIDI region inside, adding to the regions' own), folders played through a host track's
//! channel strip or instrument, a track reassigned to Folder, dragging regions into a folder,
//! Pack Folder from regions (or with nothing selected), and the window title inside a folder.
//!
//! A packed folder is a stack main track (`StackKind::PackedFolder`) whose subtracks hold the
//! content; the logic here is pure functions over `lg_core::Track`s, and thin App wrappers with
//! undo (`app.checkpoint`).

use lg_core::arrange::{self, StackKind};
use lg_core::project::RegionProps;
use lg_core::{Region, Track, TrackKind};

use crate::app::App;
use crate::audio::PlayTrack;

/// (no new Logic command names: Pack Folder and Go Out of Folder are trackarea.rs's)
#[allow(dead_code)]
pub const COMMANDS: &[&str] = &[];

pub(crate) fn is_folder(t: &Track) -> bool {
    t.extra.stack.is_some_and(|s| s.kind == StackKind::PackedFolder)
}

fn is_midi(t: &Track) -> bool {
    t.kind != TrackKind::Audio
}

/// The folder's parameters on top of a region's own: transposition, fine tune, velocity and delay
/// add; Dynamics and Gate Time multiply (0, Fixed, stays fixed); a quantize the region lacks is
/// the folder's.
pub fn combine(folder: &RegionProps, r: &RegionProps) -> RegionProps {
    let mut o = *r;
    o.transpose = (r.transpose as i16 + folder.transpose as i16).clamp(-127, 127) as i8;
    o.fine_tune = (r.fine_tune as i16 + folder.fine_tune as i16).clamp(-127, 127) as i8;
    o.velocity = (r.velocity as i16 + folder.velocity as i16).clamp(-99, 99) as i8;
    o.delay = r.delay.saturating_add(folder.delay);
    let mul = |a: u16, b: u16| if a == 0 || b == 0 { 0 } else { ((a as u32 * b as u32) / 100).min(u16::MAX as u32) as u16 };
    o.dynamics = mul(r.dynamics, folder.dynamics);
    o.gate_time = mul(r.gate_time, folder.gate_time);
    if r.quantize == 0 && folder.quantize != 0 {
        o.quantize = folder.quantize;
        o.swing = folder.swing;
        o.q_strength = folder.q_strength;
        o.q_range = folder.q_range;
        o.q_flam = folder.q_flam;
        o.smart_quantize = folder.smart_quantize;
    }
    o.clip_length = r.clip_length || folder.clip_length;
    o
}

/// Playback hook: track `i`'s region parameters with those of the folders it sits in (nearest
/// first) added. Audio tracks are left alone (MIDI region parameters).
pub fn apply_folders(tracks: &[Track], i: usize, props: &mut RegionProps) {
    if !tracks.get(i).is_some_and(is_midi) {
        return;
    }
    for a in arrange::ancestors(tracks, i) {
        if is_folder(&tracks[a]) {
            if let Some(fp) = tracks[a].extra.folder.props {
                *props = combine(&fp, props);
            }
        }
    }
}

/// The content tracks of a folder: its subtracks that are not stacks themselves.
pub fn content(tracks: &[Track], f: usize) -> Vec<usize> {
    arrange::members(tracks, f).filter(|&k| tracks[k].extra.stack.is_none()).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// Only the host's instrument (a folder dragged to a software instrument track).
    Instrument,
    /// The host's whole channel strip (a single content track, same type).
    Strip,
}

/// How a folder plays on `host` (None: it cannot). A software instrument track takes every MIDI
/// content track's instrument; a single content track of the host's type plays through its whole
/// channel strip.
pub fn route_mode(tracks: &[Track], f: usize, host: usize) -> Option<Route> {
    let h = tracks.get(host)?;
    if !tracks.get(f).is_some_and(is_folder) || h.extra.stack.is_some() || arrange::members(tracks, f).contains(&host) || host == f {
        return None;
    }
    let c = content(tracks, f);
    if c.len() == 1 && tracks[c[0]].kind == h.kind {
        return Some(Route::Strip);
    }
    (h.kind == TrackKind::Instrument && c.iter().any(|&k| is_midi(&tracks[k]))).then_some(Route::Instrument)
}

/// Playback hook: the folders' content takes the host track's sound (or strip), and a folder's
/// own track plays nothing (its regions are folder regions: the content plays).
pub fn route(tracks: &[Track], play: &mut [PlayTrack]) {
    if play.len() != tracks.len() {
        return;
    }
    for f in 0..tracks.len() {
        if !is_folder(&tracks[f]) {
            continue;
        }
        play[f].notes.clear();
        play[f].audio.clear();
        let Some(id) = tracks[f].extra.folder.host else { continue };
        let Some(h) = tracks.iter().position(|t| t.extra.id == id && id != 0) else { continue };
        let Some(mode) = route_mode(tracks, f, h) else { continue };
        let host = play[h].clone();
        for k in content(tracks, f).into_iter().filter(|&k| is_midi(&tracks[k])) {
            let t = &mut play[k];
            t.channel = host.channel;
            t.program = host.program;
            t.instrument = host.instrument.clone();
            t.instrument_floats = host.instrument_floats.clone();
            t.instrument_state = host.instrument_state.clone();
            if mode == Route::Strip {
                t.volume = host.volume;
                t.pan = host.pan;
                t.eq = host.eq;
                t.inserts = host.inserts.clone();
                t.sends = host.sends.clone();
                t.auto_volume = host.auto_volume.clone();
                t.auto_pan = host.auto_pan.clone();
            }
        }
    }
}

/// Sets the folder's own region parameters (applied to every MIDI region inside).
pub fn set_folder_props(app: &mut App, f: usize, edit: impl Fn(&mut RegionProps)) -> bool {
    if !app.project.as_ref().is_some_and(|p| p.tracks.get(f).is_some_and(is_folder)) {
        return false;
    }
    app.checkpoint("Folder Parameters");
    if let Some(t) = app.project.as_mut().and_then(|p| p.tracks.get_mut(f)) {
        let mut fp = t.extra.folder.props.unwrap_or_default();
        edit(&mut fp);
        t.extra.folder.props = (fp != RegionProps::default()).then_some(fp);
    }
    app.after_edit();
    app.load_engine();
    true
}

/// Drops folder `f` on track `host`: its content plays with that track's instrument (or strip).
/// `host: None` takes it off again.
pub fn drop_folder_on_track(app: &mut App, f: usize, host: Option<usize>) -> bool {
    let id = match host {
        Some(h) => {
            if !app.project.as_ref().is_some_and(|p| route_mode(&p.tracks, f, h).is_some()) {
                return false;
            }
            app.project.as_ref().map(|p| p.tracks[h].extra.id)
        }
        None => None,
    };
    app.checkpoint("Folder to Track");
    if let Some(t) = app.project.as_mut().and_then(|p| p.tracks.get_mut(f)) {
        t.extra.folder.host = id;
    }
    app.after_edit();
    app.load_engine();
    true
}

// ---- track and region moves (pure)

/// New tracks go in at `at`: the order (new index -> old index; None for the new ones).
fn insert_order(n: usize, at: usize, count: usize) -> Vec<Option<usize>> {
    (0..at).map(Some).chain((0..count).map(|_| None)).chain((at..n).map(Some)).collect()
}

fn blank_like(src: &Track, depth: u8) -> Track {
    let mut t = Track::new(&src.name, src.kind);
    t.channel = src.channel;
    t.extra.depth = depth;
    t
}

/// A track reassigned to Folder: it becomes the folder's own track and its regions move to a
/// subtrack, where they play as the folder's content. False if it is not a plain track.
pub fn reassign_to_folder(app: &mut App, t: usize) -> bool {
    let ok = app.project.as_ref().is_some_and(|p| p.tracks.get(t).is_some_and(|x| x.extra.stack.is_none()));
    if !ok {
        return false;
    }
    app.checkpoint("Reassign Track to Folder");
    let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
    let Some(p) = app.project.as_mut() else { return false };
    let mut sub = blank_like(&p.tracks[t], p.tracks[t].extra.depth + 1);
    sub.regions = std::mem::take(&mut p.tracks[t].regions);
    sub.plugins = std::mem::take(&mut p.tracks[t].plugins);
    p.tracks[t].extra.stack = Some(arrange::Stack { kind: StackKind::PackedFolder, open: false });
    p.tracks.insert(t + 1, sub);
    let order = insert_order(n, t + 1, 1);
    let old = std::mem::take(&mut app.programs);
    app.programs = order.iter().map(|o| o.and_then(|k| old.get(k).copied()).unwrap_or(0)).collect();
    if let Some(&pr) = old.get(t) {
        if let Some(x) = app.programs.get_mut(t + 1) {
            *x = pr;
        }
    }
    app.after_edit();
    if let Some(c) = app.instrument_choice.get(&t).cloned() {
        app.instrument_choice.insert(t + 1, c);
    }
    app.selected_track = Some(t);
    app.ta.selected = vec![t];
    app.load_engine();
    true
}

/// The folder's content track that takes a region from `src`: one with the same channel (and
/// kind), else None.
pub fn matching_track(tracks: &[Track], f: usize, src: &Track) -> Option<usize> {
    content(tracks, f).into_iter().find(|&k| tracks[k].channel == src.channel && tracks[k].kind == src.kind)
}

/// Where regions dropped with their first one's start at `drop_tick` land: the shift to apply.
pub fn drop_shift(starts: &[u32], drop_tick: u32) -> i64 {
    drop_tick as i64 - starts.iter().copied().min().unwrap_or(drop_tick) as i64
}

/// Takes regions `sel` (track, region) out of their tracks, highest index first.
fn take_regions(tracks: &mut [Track], sel: &[(usize, usize)]) -> Vec<(usize, Region)> {
    let mut v = sel.to_vec();
    v.sort_unstable();
    v.dedup();
    let mut out = Vec::new();
    for &(t, r) in v.iter().rev() {
        if let Some(x) = tracks.get_mut(t) {
            if r < x.regions.len() {
                out.push((t, x.regions.remove(r)));
            }
        }
    }
    out.reverse();
    out
}

/// A region drag released over track `to`: onto a folder track the dragged regions go into the
/// folder at their dragged position; a folder track's region onto another track: the folder plays
/// with that track's instrument (or through its strip). False: an ordinary move.
pub fn drop_dragged(app: &mut App, track: usize, region: usize, to: usize) -> bool {
    let Some(p) = app.project.as_ref() else { return false };
    let (Some(src), Some(dst)) = (p.tracks.get(track), p.tracks.get(to)) else { return false };
    if is_folder(dst) && !is_folder(src) {
        let Some(at) = src.regions.get(region).map(|r| r.start) else { return false };
        let mut sel = app.region_selection();
        if !sel.contains(&(track, region)) {
            sel = vec![(track, region)];
        }
        return drop_regions(app, to, &sel, at);
    }
    if is_folder(src) && !is_folder(dst) && route_mode(&p.tracks, track, to).is_some() {
        return drop_folder_on_track(app, track, Some(to));
    }
    false
}

/// Dragging regions onto folder `f` (at the top level, or into the open folder): they land with
/// the first one's start at `drop_tick`, on the content track with the same channel, or on one
/// made for them at the folder's end.
pub fn drop_regions(app: &mut App, f: usize, sel: &[(usize, usize)], drop_tick: u32) -> bool {
    let Some(p) = app.project.as_ref() else { return false };
    if !p.tracks.get(f).is_some_and(is_folder) {
        return false;
    }
    let inside = arrange::members(&p.tracks, f);
    let sel: Vec<(usize, usize)> = sel.iter().copied().filter(|&(t, r)| p.tracks.get(t).is_some_and(|x| r < x.regions.len()) && t != f && !inside.contains(&t)).collect();
    if sel.is_empty() {
        return false;
    }
    app.checkpoint("Move Regions into Folder");
    let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
    let Some(p) = app.project.as_mut() else { return false };
    let src_tracks: Vec<Track> = p.tracks.clone();
    let taken = take_regions(&mut p.tracks, &sel);
    let shift = drop_shift(&taken.iter().map(|(_, r)| r.start).collect::<Vec<_>>(), drop_tick);
    let end = arrange::members(&src_tracks, f).end;
    let depth = src_tracks[f].extra.depth + 1;
    let mut fresh: Vec<Track> = Vec::new();
    let mut fresh_key: Vec<(u32, TrackKind)> = Vec::new();
    for (st, mut r) in taken {
        r.start = (r.start as i64 + shift).max(0) as u32;
        let src = &src_tracks[st];
        if let Some(k) = matching_track(&p.tracks, f, src) {
            p.tracks[k].regions.push(r);
        } else {
            let j = match fresh_key.iter().position(|&(c, kd)| c == src.channel && kd == src.kind) {
                Some(j) => j,
                None => {
                    fresh.push(blank_like(src, depth));
                    fresh_key.push((src.channel, src.kind));
                    fresh.len() - 1
                }
            };
            fresh[j].regions.push(r);
        }
    }
    for t in p.tracks.iter_mut() {
        t.regions.sort_by_key(|r| r.start);
    }
    for t in fresh.iter_mut() {
        t.regions.sort_by_key(|r| r.start);
    }
    let count = fresh.len();
    for (j, t) in fresh.into_iter().enumerate() {
        p.tracks.insert(end + j, t);
    }
    let order = insert_order(n, end, count);
    let old = std::mem::take(&mut app.programs);
    app.programs = order.iter().map(|o| o.and_then(|k| old.get(k).copied()).unwrap_or(0)).collect();
    app.selected_region = None;
    app.selected_regions.clear();
    app.after_edit();
    app.load_engine();
    true
}

// ---- Pack Folder

/// Pack Folder from the selected regions, or with nothing selected an empty folder, else (tracks
/// selected) as before. One source track whose regions are all selected: the folder is made on
/// that track; otherwise a new folder track above the first source track, one subtrack per
/// source track holding its selected regions.
/// Pack Folder with some of track `t`'s regions: `t` becomes the folder track (its regions the
/// packed ones, inside), the rest move to a new track on the same channel strip after the folder.
pub fn pack_part_of_track(app: &mut App, t: usize, picked: Vec<usize>) -> bool {
    let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)) else { return false };
    if tr.extra.stack.is_some() || picked.is_empty() {
        return false;
    }
    let rest: Vec<lg_core::Region> = tr.regions.iter().enumerate().filter(|(i, _)| !picked.contains(i)).map(|(_, r)| r.clone()).collect();
    // (the leftovers first, on a same-strip track just below: then the track turns into the folder)
    app.checkpoint("Pack Folder");
    let Some(k) = crate::trackops::new_with_same_strip(app, t) else { return false };
    if let Some(p) = app.project.as_mut() {
        p.tracks[k].regions = rest;
        let mut i = 0;
        p.tracks[t].regions.retain(|_| {
            i += 1;
            picked.contains(&(i - 1))
        });
    }
    let undo_len = app.undo.len();
    let ok = reassign_to_folder(app, t);
    // (one undo step for the whole Pack Folder)
    if ok && app.undo.len() > undo_len {
        app.undo.truncate(undo_len);
    }
    ok
}

pub fn pack_folder(app: &mut App) -> bool {
    let regions: Vec<(usize, usize)> = app.region_selection();
    let sel = crate::trackarea::selection(app);
    if regions.is_empty() {
        return if sel.is_empty() { pack_empty(app) } else { crate::trackarea::create_stack(app, StackKind::PackedFolder, sel) };
    }
    let Some(p) = app.project.as_ref() else { return false };
    let regions: Vec<(usize, usize)> = regions.into_iter().filter(|&(t, r)| p.tracks.get(t).is_some_and(|x| r < x.regions.len() && x.extra.stack.is_none())).collect();
    let mut tracks: Vec<usize> = regions.iter().map(|x| x.0).collect();
    tracks.sort_unstable();
    tracks.dedup();
    match tracks.as_slice() {
        [] => false,
        [t] if regions.len() == p.tracks[*t].regions.len() => reassign_to_folder(app, *t),
        // part of one track's regions: the folder on that track; the others stay on a track of
        // the same channel strip below it
        [t] => pack_part_of_track(app, *t, regions.iter().map(|x| x.1).collect()),
        _ => pack_regions(app, &regions, &tracks),
    }
}

fn pack_regions(app: &mut App, regions: &[(usize, usize)], tracks: &[usize]) -> bool {
    app.checkpoint("Pack Folder");
    let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
    let name = crate::trackarea::stack_name(app, StackKind::PackedFolder);
    let Some(p) = app.project.as_mut() else { return false };
    let first = tracks[0];
    let depth = p.tracks[first].extra.depth;
    let src: Vec<Track> = tracks.iter().map(|&t| p.tracks[t].clone()).collect();
    let taken = take_regions(&mut p.tracks, regions);
    let mut main = Track::new(&name, if src[0].kind == TrackKind::Audio { TrackKind::Audio } else { TrackKind::Instrument });
    main.extra.stack = Some(arrange::Stack { kind: StackKind::PackedFolder, open: false });
    main.extra.depth = depth;
    let mut subs: Vec<Track> = src.iter().map(|s| blank_like(s, depth + 1)).collect();
    for (t, r) in taken {
        if let Some(k) = tracks.iter().position(|&x| x == t) {
            subs[k].regions.push(r);
        }
    }
    let count = 1 + subs.len();
    p.tracks.insert(first, main);
    for (j, s) in subs.into_iter().enumerate() {
        p.tracks.insert(first + 1 + j, s);
    }
    let order = insert_order(n, first, count);
    let old = std::mem::take(&mut app.programs);
    app.programs = order.iter().map(|o| o.and_then(|k| old.get(k).copied()).unwrap_or(0)).collect();
    app.selected_region = None;
    app.selected_regions.clear();
    app.after_edit();
    app.selected_track = Some(first);
    app.ta.selected = vec![first];
    app.load_engine();
    true
}

/// Pack Folder with nothing selected: an empty folder with a track for every channel strip of
/// the level shown (the top level, or the folder gone into), at the level's end.
pub fn pack_empty(app: &mut App) -> bool {
    let Some(p) = app.project.as_ref() else { return false };
    let level: Vec<usize> = crate::trackarea::rows(app).into_iter().map(|r| r.t).filter(|&t| p.tracks[t].extra.stack.is_none()).collect();
    if level.is_empty() {
        return false;
    }
    let (at, depth) = match crate::trackarea::inside(app) {
        Some(f) => (arrange::members(&p.tracks, f).end, p.tracks[f].extra.depth + 1),
        None => (p.tracks.len(), 0),
    };
    app.checkpoint("Pack Folder");
    let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
    let name = crate::trackarea::stack_name(app, StackKind::PackedFolder);
    let Some(p) = app.project.as_mut() else { return false };
    let mut main = Track::new(&name, TrackKind::Instrument);
    main.extra.stack = Some(arrange::Stack { kind: StackKind::PackedFolder, open: false });
    main.extra.depth = depth;
    let mut add = vec![main];
    add.extend(level.iter().map(|&t| blank_like(&p.tracks[t], depth + 1)));
    let count = add.len();
    for (j, t) in add.into_iter().enumerate() {
        p.tracks.insert(at + j, t);
    }
    let order = insert_order(n, at, count);
    let old = std::mem::take(&mut app.programs);
    app.programs = order.iter().map(|o| o.and_then(|k| old.get(k).copied()).unwrap_or(0)).collect();
    app.after_edit();
    app.selected_track = Some(at);
    app.ta.selected = vec![at];
    true
}

// ---- the window title inside a folder

/// The main window's title: Logic's "<project> - Tracks", and inside a folder the folder's name
/// after the project's (guide: "Inside a folder, the title bar shows project name followed by
/// folder name"; the Display Level button itself sits at the left of the Tracks area's local
/// menu bar, barfit.rs, as Logic 13's screenshots show — nothing over the track headers).
pub fn title(project: &str, folder: Option<&str>) -> String {
    match folder {
        Some(f) => format!("{project} - {f} - Tracks"),
        None => format!("{project} - Tracks"),
    }
}

/// [`title`] for the app's current project and display level.
pub fn window_title(app: &App) -> String {
    let folder = crate::trackarea::inside(app).and_then(|f| app.project.as_ref().and_then(|p| p.tracks.get(f)).map(|t| t.name.clone()));
    title(&app.project_title(), folder.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_core::events::Note;

    fn region(start: u32, len: u32) -> Region {
        let mut r = Region { name: "r".into(), start, length: len, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        r.notes.push(Note { channel: 0, pitch: 60, velocity: 100, pos: start, len: 100, muted: false });
        r
    }

    fn track(name: &str, id: u64, ch: u32) -> Track {
        let mut t = Track::new(name, TrackKind::Instrument);
        t.extra.id = id;
        t.channel = ch;
        t.regions.push(region(0, 960));
        t
    }

    fn app_with(tracks: Vec<Track>) -> App {
        let mut app = crate::tm::test_app();
        let n = tracks.len();
        app.project.as_mut().unwrap().tracks = tracks;
        app.programs = vec![0; n];
        app.after_edit();
        app
    }

    fn folder_main(name: &str, id: u64) -> Track {
        let mut m = Track::new(name, TrackKind::Instrument);
        m.extra.id = id;
        m.extra.stack = Some(arrange::Stack { kind: StackKind::PackedFolder, open: false });
        m
    }

    fn with_folder() -> Vec<Track> {
        let mut c = track("In", 11, 1);
        c.extra.depth = 1;
        c.regions[0].props.transpose = 2;
        vec![folder_main("F", 10), c, track("Host", 12, 5)]
    }

    #[test]
    fn folder_params_add_to_region_params() {
        let mut ts = with_folder();
        ts[0].extra.folder.props = Some(RegionProps { transpose: 5, velocity: 10, dynamics: 50, ..Default::default() });
        let mut rp = ts[1].regions[0].props;
        apply_folders(&ts, 1, &mut rp);
        assert_eq!(rp.transpose, 7, "folder transpose adds to the region's");
        assert_eq!(rp.velocity, 10);
        assert_eq!(rp.dynamics, 50);
        // outside the folder: untouched
        let mut other = RegionProps::default();
        apply_folders(&ts, 2, &mut other);
        assert_eq!(other, RegionProps::default());
        // audio regions are not MIDI regions
        ts[1].kind = TrackKind::Audio;
        let mut a = RegionProps::default();
        apply_folders(&ts, 1, &mut a);
        assert_eq!(a.transpose, 0);
    }

    #[test]
    fn folder_params_with_undo() {
        let mut app = app_with(with_folder());
        assert!(set_folder_props(&mut app, 0, |p| p.transpose = 3));
        assert_eq!(app.project.as_ref().unwrap().tracks[0].extra.folder.props.unwrap().transpose, 3);
        assert!(!set_folder_props(&mut app, 1, |p| p.transpose = 3), "only a folder takes them");
        app.undo();
        assert!(app.project.as_ref().unwrap().tracks[0].extra.folder.props.is_none());
    }

    fn play(ts: &[Track]) -> Vec<PlayTrack> {
        ts.iter().enumerate().map(|(i, _)| PlayTrack { channel: i as u8, program: i as u8 * 10, notes: vec![(0, 10, 60, 90)], audio: Vec::new(), volume: 1.0, pan: 0.0, mute: false, solo: false, eq: None, instrument: Some(format!("I{i}")), instrument_floats: vec![i as f32], instrument_state: None, inserts: Vec::new(), sends: Vec::new(), auto_volume: Vec::new(), auto_pan: Vec::new() }).collect()
    }

    #[test]
    fn folder_on_instrument_track_plays_with_its_instrument() {
        let mut ts = with_folder();
        let mut c2 = track("In2", 13, 2);
        c2.extra.depth = 1;
        ts.insert(2, c2);
        ts[0].extra.folder.host = Some(12);
        assert_eq!(route_mode(&ts, 0, 3), Some(Route::Instrument));
        let mut pl = play(&ts);
        pl[3].volume = 0.5;
        route(&ts, &mut pl);
        assert_eq!(pl[1].instrument.as_deref(), Some("I3"));
        assert_eq!(pl[2].instrument.as_deref(), Some("I3"));
        assert_eq!(pl[1].volume, 1.0, "the fader stays its own");
        assert!(pl[0].notes.is_empty(), "the folder's own track plays nothing");
    }

    #[test]
    fn single_content_folder_plays_through_host_strip() {
        let mut ts = with_folder();
        ts[0].extra.folder.host = Some(12);
        assert_eq!(route_mode(&ts, 0, 2), Some(Route::Strip));
        let mut pl = play(&ts);
        pl[2].volume = 0.5;
        pl[2].pan = -0.4;
        pl[2].inserts = vec![("Comp".into(), vec![1.0])];
        route(&ts, &mut pl);
        assert_eq!(pl[1].volume, 0.5);
        assert_eq!(pl[1].pan, -0.4);
        assert_eq!(pl[1].inserts.len(), 1);
        // not onto itself or its own content
        assert_eq!(route_mode(&ts, 0, 1), None);
        assert_eq!(route_mode(&ts, 0, 0), None);
    }

    #[test]
    fn drop_folder_on_track_undoable() {
        let mut app = app_with(with_folder());
        assert!(drop_folder_on_track(&mut app, 0, Some(2)));
        assert_eq!(app.project.as_ref().unwrap().tracks[0].extra.folder.host, Some(12));
        assert!(!drop_folder_on_track(&mut app, 0, Some(1)));
        app.undo();
        assert_eq!(app.project.as_ref().unwrap().tracks[0].extra.folder.host, None);
    }

    #[test]
    fn reassigned_track_plays_a_folder_region() {
        let mut app = app_with(vec![track("A", 1, 0), track("B", 2, 1)]);
        assert!(reassign_to_folder(&mut app, 0));
        let p = app.project.as_ref().unwrap();
        assert_eq!(p.tracks.len(), 3);
        assert!(is_folder(&p.tracks[0]) && p.tracks[0].regions.is_empty());
        assert_eq!(p.tracks[1].regions.len(), 1);
        assert_eq!(p.tracks[1].extra.depth, 1);
        assert_eq!(app.programs.len(), 3);
        // the folder's own track plays nothing, its content does
        let mut pl = play(&p.tracks);
        route(&p.tracks, &mut pl);
        assert!(pl[0].notes.is_empty() && !pl[1].notes.is_empty());
        app.undo();
        assert_eq!(app.project.as_ref().unwrap().tracks.len(), 2);
    }

    #[test]
    fn a_released_drag_onto_a_folder_drops_into_it() {
        let mut ts = with_folder();
        ts[2].regions[0] = region(1920, 480);
        let mut app = app_with(ts);
        app.select_regions(vec![(2, 0)]);
        // onto the folder track: into the folder at the dragged start
        assert!(drop_dragged(&mut app, 2, 0, 0));
        let p = app.project.as_ref().unwrap();
        assert!(p.tracks.iter().any(|t| t.extra.depth == 1 && t.regions.iter().any(|r| r.start == 1920)));
        // an ordinary track onto an ordinary track: not a folder drop
        let n = app.project.as_ref().unwrap().tracks.len();
        assert!(!drop_dragged(&mut app, n - 1, 0, n - 1));
    }

    #[test]
    fn dropped_regions_land_at_drop_position_on_matching_channel() {
        assert_eq!(drop_shift(&[960, 1920], 4000), 3040);
        let mut ts = with_folder();
        ts[2].regions[0] = region(960, 480);
        ts[2].regions.push(region(1920, 480));
        // Host (channel 5) has no match in the folder (channel 1): a track is made for it
        let mut app = app_with(ts);
        assert!(drop_regions(&mut app, 0, &[(2, 0), (2, 1)], 3840));
        let p = app.project.as_ref().unwrap();
        assert_eq!(p.tracks.len(), 4);
        let new = &p.tracks[2];
        assert_eq!(new.channel, 5);
        assert_eq!(new.extra.depth, 1);
        assert_eq!(new.regions.iter().map(|r| r.start).collect::<Vec<_>>(), vec![3840, 4800]);
        assert!(p.tracks[3].regions.is_empty(), "taken from the source");
        assert_eq!(app.programs.len(), 4);
        // a second drop of a same-channel region reuses it
        let mut t = track("Again", 20, 5);
        t.regions[0] = region(0, 480);
        app.project.as_mut().unwrap().tracks.push(t);
        app.programs.push(0);
        app.after_edit();
        assert!(drop_regions(&mut app, 0, &[(4, 0)], 9600));
        let p = app.project.as_ref().unwrap();
        assert_eq!(p.tracks.len(), 5, "no new track");
        assert_eq!(p.tracks[2].regions.len(), 3);
        // and into the same-channel track already there
        assert!(!drop_regions(&mut app, 0, &[(1, 0)], 0), "from inside the folder: nothing");
    }

    #[test]
    fn pack_one_whole_track_makes_the_folder_on_it_several_a_new_track() {
        let mut app = app_with(vec![track("A", 1, 0), track("B", 2, 1), track("C", 3, 2)]);
        app.selected_regions = vec![(0, 0)];
        assert!(pack_folder(&mut app));
        let p = app.project.as_ref().unwrap();
        assert!(is_folder(&p.tracks[0]) && p.tracks[0].name == "A", "folder on that track");
        assert_eq!(p.tracks.len(), 4);

        let mut app = app_with(vec![track("A", 1, 0), track("B", 2, 1), track("C", 3, 2)]);
        app.project.as_mut().unwrap().tracks[1].regions.push(region(960, 960));
        app.selected_regions = vec![(1, 0), (2, 0)];
        assert!(pack_folder(&mut app));
        let p = app.project.as_ref().unwrap();
        assert_eq!(p.tracks.len(), 6);
        assert!(is_folder(&p.tracks[1]), "a new folder track above the first source");
        assert_eq!(p.tracks[2].regions.len(), 1);
        assert_eq!(p.tracks[3].regions.len(), 1);
        assert_eq!(p.tracks[4].regions.len(), 1, "B keeps the region not packed");
        assert_eq!(app.programs.len(), 6);
        app.undo();
        assert_eq!(app.project.as_ref().unwrap().tracks.len(), 3);
    }

    #[test]
    fn packing_part_of_a_track_puts_the_folder_on_it() {
        let mut app = app_with(vec![track("A", 1, 0), track("B", 2, 1)]);
        app.project.as_mut().unwrap().tracks[0].regions.push(region(3840, 960));
        app.after_edit();
        app.selected_regions = vec![(0, 1)];
        assert!(pack_folder(&mut app));
        let p = app.project.as_ref().unwrap();
        assert!(is_folder(&p.tracks[0]) && p.tracks[0].name == "A", "the folder on that track");
        let inside: Vec<usize> = arrange::members(&p.tracks, 0).collect();
        assert_eq!(inside.iter().map(|&i| p.tracks[i].regions.len()).sum::<usize>(), 1);
        assert!(inside.iter().all(|&i| p.tracks[i].regions.iter().all(|r| r.start == 3840)));
        let rest = p.tracks.iter().position(|t| t.extra.set.same_strip.is_some() && t.regions.len() == 1).expect("the other region kept");
        assert!(!inside.contains(&rest));
        app.undo();
        assert_eq!(app.project.as_ref().unwrap().tracks.len(), 2, "one undo step");
        assert_eq!(app.project.as_ref().unwrap().tracks[0].regions.len(), 2);
        // Reassign Track > (Folder): the track becomes a folder track
        crate::trackops::reassign(&mut app, 1, crate::trackops::Reassign::Folder, false);
        assert!(is_folder(&app.project.as_ref().unwrap().tracks[1]));
    }

    #[test]
    fn pack_with_nothing_selected_makes_an_empty_folder_with_all_strips() {
        let mut app = app_with(vec![track("A", 1, 0), track("B", 2, 1)]);
        app.selected_regions.clear();
        app.selected_region = None;
        app.selected_track = None;
        app.ta.selected.clear();
        assert!(pack_folder(&mut app));
        let p = app.project.as_ref().unwrap();
        assert_eq!(p.tracks.len(), 5);
        assert!(is_folder(&p.tracks[2]));
        assert_eq!(p.tracks[3].name, "A");
        assert_eq!(p.tracks[4].channel, 1);
        assert!(p.tracks[3].regions.is_empty() && p.tracks[4].regions.is_empty());
        assert_eq!(p.tracks[3].extra.depth, 1);
        assert_eq!(app.programs.len(), 5);
    }

    #[test]
    fn title_shows_project_and_folder() {
        assert_eq!(title("Song.logicx", None), "Song.logicx - Tracks");
        assert_eq!(title("Song.logicx", Some("Drums")), "Song.logicx - Drums - Tracks");
    }
}
