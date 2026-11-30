//! Opening a Standard MIDI file (File ▸ Open…, its file picker mode), as Logic's: the file
//! becomes a new project, one track per MIDI track with its region, tempo changes and markers.
//! With a project already open Logic asks whether the new project copies the current
//! environment (its aux and output channel strips and project settings) or starts with a new,
//! default one. Holding Option while opening makes external MIDI tracks (each on its MIDI
//! channel, to Bramble Studio Virtual Out) instead of software instrument tracks.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use lg_core::trackmix::External;
use lg_core::{Project, Region, Track, TrackKind};

use crate::app::App;

pub const COMMANDS: &[&str] = &[];

/// A MIDI file waiting for the Copy / New answer: (the file, Option held).
static ASK: Mutex<Option<(PathBuf, bool)>> = Mutex::new(None);

fn ask() -> std::sync::MutexGuard<'static, Option<(PathBuf, bool)>> {
    ASK.lock().unwrap_or_else(|e| e.into_inner())
}

/// File ▸ Open of a MIDI file. `external`: Option was held.
pub fn open(app: &mut App, path: &Path, external: bool) {
    if app.project.is_some() && !app.automated {
        *ask() = Some((path.to_path_buf(), external));
        app.ctx.request_repaint();
    } else {
        finish(app, path, external, false);
    }
}

/// The tracks a MIDI file makes in a new project (`external`: external MIDI tracks on the
/// file's channels; else software instrument tracks, channel 10 a Drummer-kind drum track).
pub fn project_from(m: &lg_core::midi::Imported, name: &str, external: bool, bar: u32) -> Project {
    let mut p = crate::demo::empty();
    p.name = name.to_string();
    p.tracks.clear();
    let n = m.tracks.len();
    for (i, (tname, ch, notes)) in m.tracks.iter().enumerate() {
        let end = notes.iter().map(|x| x.pos + x.len).max().unwrap_or(bar);
        let length = end.div_ceil(bar.max(1)).max(1) * bar;
        let title = if tname.is_empty() { if n > 1 { format!("{name} {}", i + 1) } else { name.to_string() } } else { tname.clone() };
        let kind = if !external && *ch == 9 { TrackKind::Drummer } else { TrackKind::Instrument };
        let mut t = Track::new(&title, kind);
        t.row = i as u32 + 1;
        if external {
            t.extra.set.external = Some(External { channel: ch + 1, ..Default::default() });
        }
        t.regions.push(Region { name: title.clone(), start: 0, length, notes: notes.clone(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        p.tracks.push(t);
    }
    let mut next = 0;
    lg_core::arrange::assign_ids(&mut p.tracks, &mut next);
    for (i, x) in m.extras.iter().enumerate() {
        attach(&mut p, i, 0, x);
    }
    if let Some(t) = m.tempo {
        p.tempo = t;
        if m.tempos.len() > 1 {
            p.tempo_map = m.tempos.clone();
            if p.tempo_map.first().is_none_or(|x| x.0 != 0) {
                p.tempo_map.insert(0, (0, t));
            }
        }
    }
    p
}

/// A MIDI file track's controllers and SysEx into track `t`'s last region (which starts at the
/// file's start, `at`), its lyrics into the track's Score as lyric symbols.
pub fn attach(p: &mut Project, t: usize, at: u32, x: &lg_core::midi::TrackExtras) {
    let Some(tr) = p.tracks.get_mut(t) else { return };
    let id = tr.extra.id;
    if let Some(r) = tr.regions.last_mut() {
        r.ext.events.extend(x.controls.iter().copied());
        r.ext.events.sort_by_key(|c| c.pos);
        r.ext.sysex.extend(x.sysex.iter().cloned());
        // (release velocities: MPE lift)
        r.ext.release.extend(x.release.iter().copied());
        let end = x.controls.iter().map(|c| c.pos).chain(x.sysex.iter().map(|s| s.0)).max().unwrap_or(0) + 1;
        let bar = lg_core::events::PPQ * 4;
        r.length = r.length.max(end.div_ceil(bar) * bar);
    }
    if id != 0 {
        for (tick, text) in &x.lyrics {
            p.score.track_mut(id).symbols.push(lg_core::score::Symbol { tick: at + tick, kind: lg_core::score::SymbolKind::Lyric, text: text.trim().to_string(), ..Default::default() });
        }
    }
}

/// Makes the new project: `copy` keeps the current environment.
pub fn finish(app: &mut App, path: &Path, external: bool, copy: bool) {
    let Some(m) = std::fs::read(path).ok().and_then(|d| lg_core::midi::read(&d)) else {
        app.tell("Couldn't read that MIDI file");
        return;
    };
    let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Untitled".into());
    let sig = m.signature.unwrap_or((4, 4));
    let bar = lg_core::events::PPQ * 4 * sig.0.max(1) as u32 / sig.1.max(1) as u32;
    let mut p = project_from(&m, &name, external, bar);
    p.signature = sig;
    let n = p.tracks.len();
    let kept = copy.then(|| (app.auxes.clone(), app.proj.clone()));
    app.stop();
    app.set_project(p, true);
    app.file = None;
    app.pf.band = None;
    if let Some((auxes, proj)) = kept {
        app.auxes = auxes;
        app.proj = proj;
        crate::projsettings::apply(app);
    }
    app.markers = m.markers.iter().map(|(tk, text)| lg_core::markers::Marker::new(*tk, text.clone())).collect();
    app.markers.sort_by_key(|mk| mk.0);
    app.selected_track = (n > 0).then_some(0);
    app.dirty = true;
    app.tell(format!("Opened {name}: {n} {} track{}", if external { "external MIDI" } else { "software instrument" }, if n == 1 { "" } else { "s" }));
}

/// The Copy / New question (each frame).
pub fn window(app: &mut App, ctx: &egui::Context) {
    let Some((path, external)) = ask().clone() else { return };
    let mut answer: Option<Option<bool>> = None;
    egui::Window::new("Open MIDI File").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
        ui.label("Copy the current environment into the new project, or use a new environment?");
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                answer = Some(None);
            }
            if ui.button("New").clicked() {
                answer = Some(Some(false));
            }
            if ui.button("Copy").clicked() {
                answer = Some(Some(true));
            }
        });
    });
    match answer {
        Some(Some(copy)) => {
            *ask() = None;
            finish(app, &path, external, copy);
        }
        Some(None) => *ask() = None,
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn import() -> lg_core::midi::Imported {
        let note = |pitch: u8, pos: u32| lg_core::events::Note { channel: 0, pitch, velocity: 90, pos, len: 480, muted: false };
        lg_core::midi::Imported {
            tracks: vec![("Piano".into(), 0, vec![note(60, 0), note(64, 1920)]), ("Drums".into(), 9, vec![note(36, 0)])],
            extras: vec![
                lg_core::midi::TrackExtras { controls: vec![lg_core::events::Control { kind: 0xB0, channel: 0, pos: 480, number: 64, value: 127 }], lyrics: vec![(0, "La".into())], ..Default::default() },
                Default::default(),
            ],
            tempo: Some(98.0),
            ..Default::default()
        }
    }

    #[test]
    fn a_midi_file_opens_as_instrument_tracks_or_with_option_as_external_midi_tracks() {
        let m = import();
        let p = project_from(&m, "Song", false, 1920);
        assert_eq!(p.tracks.len(), 2);
        assert_eq!((p.tracks[0].kind, p.tracks[1].kind), (TrackKind::Instrument, TrackKind::Drummer));
        assert!(p.tracks.iter().all(|t| t.extra.set.external.is_none()));
        assert_eq!(p.tracks[0].regions[0].length, 2 * 1920);
        assert_eq!(p.tempo, 98.0);
        // (controllers on the region, lyrics in the Score)
        assert_eq!(p.tracks[0].regions[0].ext.events.len(), 1);
        let id = p.tracks[0].extra.id;
        assert_eq!(p.score.track(id).map(|t| t.symbols.iter().map(|s| s.text.clone()).collect::<Vec<_>>()), Some(vec!["La".to_string()]));
        let x = project_from(&m, "Song", true, 1920);
        assert_eq!(x.tracks.iter().map(|t| t.extra.set.external.as_ref().map(|e| e.channel)).collect::<Vec<_>>(), [Some(1), Some(10)]);
        assert!(x.tracks.iter().all(|t| t.kind == TrackKind::Instrument));
    }
}
