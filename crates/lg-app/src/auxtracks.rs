//! Aux and output tracks, as Logic's: aux and output channel strips have no track in the Tracks
//! area until one is made for them (Mixer: an aux strip's shortcut menu Create Track, or
//! Control-T, Create Tracks for Selected Channel Strips; the Stereo Out's Show Output Track, or
//! Show/Hide Output Track, Shift-Command-M). Such a track controls its strip: its volume, pan,
//! mute and solo (and so its volume / pan automation, which ateauto.rs plays into the track's
//! values) are the strip's, and a change on the strip shows on the track.
//!
//! The track is remembered by its track id (so moving or deleting other tracks keeps the link);
//! mixplus.rs's `aux_track` (strip -> track index) is kept current from it each frame.

use std::collections::BTreeMap;

use crate::app::App;
use crate::mixer::AUX;
use crate::mixstate::{self, MASTER, VCA};

pub const COMMANDS: &[&str] = &["Show/Hide Output Track", "Show Output Track"];

type Vals = (f32, f32, bool, bool);

#[derive(Clone, Debug, Default)]
pub struct State {
    /// Strip (AUX + n, or MASTER: the Stereo Out) -> its track's id.
    pub ids: BTreeMap<usize, u64>,
    /// The values last made equal on both sides.
    last: BTreeMap<usize, Vals>,
}

/// A strip's volume, pan, mute and solo (the Stereo Out has no solo).
pub fn strip_vals(app: &App, s: usize) -> Option<Vals> {
    if s == MASTER {
        let o = &app.mix.x.outs.stereo;
        return Some((o.volume_db, o.pan, o.mute, false));
    }
    if (AUX..VCA).contains(&s) {
        return mixstate::values(app, s);
    }
    None
}

fn set_strip_vals(app: &mut App, s: usize, v: Vals) {
    if s == MASTER {
        let o = &mut app.mix.x.outs.stereo;
        (o.volume_db, o.pan, o.mute) = (v.0, v.1, v.2);
    } else {
        mixstate::set_values(app, s, v);
    }
    app.dirty = true;
    app.load_engine();
}

/// The aux or output strip (AUX + n, or MASTER) a track controls, if it is an aux or output
/// track.
pub fn strip_of(app: &App, t: usize) -> Option<usize> {
    let id = app.project.as_ref()?.tracks.get(t)?.extra.id;
    if id == 0 {
        return None;
    }
    app.mix.x.aux_tracks.ids.iter().find(|(_, i)| **i == id).map(|(s, _)| *s)
}

fn track_index(app: &App, id: u64) -> Option<usize> {
    app.project.as_ref()?.tracks.iter().position(|t| t.extra.id == id && id != 0)
}

/// Which side changed since the last sync: the track's values win over the strip's.
pub fn merged(track: Vals, strip: Vals, last: Option<Vals>) -> (Vals, bool, bool) {
    match last {
        Some(l) if track != l => (track, false, strip != track),
        Some(l) if strip != l => (strip, track != strip, false),
        Some(_) => (track, false, false),
        // (just made: the track was made from the strip)
        None => (strip, track != strip, false),
    }
}

/// Each frame: links made by mixplus::create_tracks picked up, and both sides kept equal.
pub fn frame(app: &mut App) {
    // new links (track indices from mixplus) become ids
    let fresh: Vec<(usize, usize)> = app.mix.x.aux_track.iter().map(|(s, t)| (*s, *t)).filter(|(s, _)| !app.mix.x.aux_tracks.ids.contains_key(s)).collect();
    for (s, t) in fresh {
        if let Some(id) = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|tr| tr.extra.id).filter(|&id| id != 0) {
            app.mix.x.aux_tracks.ids.insert(s, id);
        }
    }
    let links: Vec<(usize, u64)> = app.mix.x.aux_tracks.ids.iter().map(|(s, id)| (*s, *id)).collect();
    let mut current = BTreeMap::new();
    for (s, id) in links {
        let (Some(t), Some(sv)) = (track_index(app, id), strip_vals(app, s)) else {
            // (the track or the strip is gone: no link)
            app.mix.x.aux_tracks.ids.remove(&s);
            app.mix.x.aux_tracks.last.remove(&s);
            continue;
        };
        current.insert(s, t);
        let Some(tv) = mixstate::values(app, t) else { continue };
        let last = app.mix.x.aux_tracks.last.get(&s).copied();
        let (v, to_track, to_strip) = merged(tv, sv, last);
        if to_track {
            mixstate::set_values(app, t, v);
        }
        if to_strip {
            set_strip_vals(app, s, v);
        }
        app.mix.x.aux_tracks.last.insert(s, v);
    }
    app.mix.x.aux_track = current;
}

/// The Stereo Out's track, if it has one.
pub fn output_track(app: &App) -> Option<usize> {
    app.mix.x.aux_tracks.ids.get(&MASTER).and_then(|id| track_index(app, *id))
}

/// Show Output Track (the Stereo Out's shortcut menu) and Show/Hide Output Track (⇧⌘M): the
/// output track made, or shown / hidden.
pub fn show_output_track(app: &mut App, toggle: bool) {
    match output_track(app) {
        Some(t) => {
            let hidden = app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.extra.hidden);
            let to = if toggle { !hidden } else { false };
            app.checkpoint(if to { "Hide Output Track" } else { "Show Output Track" });
            crate::trackhdr::set_hidden(app, t, to);
            app.selected_track = Some(t);
        }
        None => {
            let keep = app.mix.selected.clone();
            app.mix.selected = [MASTER].into_iter().collect();
            crate::mixplus::create_tracks(app, false);
            app.mix.selected = keep;
        }
    }
}

/// An aux strip's Create Track (its shortcut menu).
pub fn create_aux_track(app: &mut App, s: usize) {
    app.mix.selected = [s].into_iter().collect();
    crate::mixplus::create_tracks(app, false);
}

pub fn command(app: &mut App, name: &str) -> bool {
    match name {
        "Show/Hide Output Track" => show_output_track(app, true),
        "Show Output Track" => show_output_track(app, false),
        "Create Track" => {
            let Some(s) = app.mix.selected.iter().copied().find(|s| (AUX..VCA).contains(s)) else { return false };
            create_aux_track(app, s);
        }
        _ => return false,
    }
    true
}

/// The Mixer strip name's shortcut menu items for aux and output strips.
pub fn strip_menu(app: &mut App, ui: &mut egui::Ui, s: usize) {
    if s == MASTER {
        if ui.button("Show Output Track").clicked() {
            show_output_track(app, false);
            ui.close();
        }
    } else if (AUX..VCA).contains(&s) {
        let has = app.mix.x.aux_tracks.ids.contains_key(&s);
        if ui.add_enabled(!has, egui::Button::new("Create Track")).clicked() {
            create_aux_track(app, s);
            ui.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_and_strip_stay_equal() {
        let a = (-3.0, 0.0, false, false);
        let b = (-6.0, 0.2, false, false);
        // made from the strip: the track takes its values
        assert_eq!(merged(a, b, None), (b, true, false));
        // the track's fader moved (or its automation played): the strip follows
        assert_eq!(merged(a, b, Some(b)), (a, false, true));
        // the strip's fader moved: the track follows
        assert_eq!(merged(a, b, Some(a)), (b, true, false));
        assert_eq!(merged(a, a, Some(a)), (a, false, false));
    }

    #[test]
    fn aux_track_follows_its_strip_and_drives_it() {
        let mut app = crate::tm::test_app();
        app.add_send(0, 1);
        let s = AUX;
        create_aux_track(&mut app, s);
        let t = *app.mix.x.aux_track.get(&s).expect("a track made");
        crate::trackarea::sync(&mut app);
        frame(&mut app);
        assert!(app.mix.x.aux_tracks.ids.contains_key(&s));
        // the track's volume drives the aux
        let mut v = mixstate::values(&app, t).unwrap();
        v.0 = -12.0;
        mixstate::set_values(&mut app, t, v);
        frame(&mut app);
        assert_eq!(app.auxes[0].volume_db, -12.0);
        // the aux's fader shows on the track
        app.auxes[0].volume_db = -4.0;
        frame(&mut app);
        assert_eq!(mixstate::values(&app, t).unwrap().0, -4.0);
        // the output track: made, then hidden and shown
        show_output_track(&mut app, true);
        crate::trackarea::sync(&mut app);
        frame(&mut app);
        let o = output_track(&app).expect("output track");
        show_output_track(&mut app, true);
        assert!(app.project.as_ref().unwrap().tracks[o].extra.hidden);
        show_output_track(&mut app, true);
        assert!(!app.project.as_ref().unwrap().tracks[o].extra.hidden);
    }
}
