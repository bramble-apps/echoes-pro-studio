//! Regions copied (or cut) in the Tracks area pasted into the Live Loops grid, as Logic's
//! (apple-guide "Work with Live Loops cells", lgcp356cec04-01/02/08/10/13/14): Edit ▸ Paste on a
//! selected cell (filled or empty) makes the region that cell's loop. Regions go only into
//! cells of their type (audio regions into audio tracks' cells, MIDI and pattern regions into
//! software instrument tracks'); one region pastes into the selected cell when its track's type
//! fits (else nothing is pasted and Studio says why); several regions paste into the cells of
//! their own tracks in the selected cell's scene (more than one from the same track: the next
//! scenes to the right). A filled cell is replaced. The cell takes the region's notes (or
//! audio file), length, name, colour, transposition and kind (pattern, Session Player);
//! looping is on. One undo step (liveloops::command's).

use crate::app::App;
use crate::liveloops::{cell_of_region, Cell};
use crate::regionclip::Clip;

/// Where each copied region goes for a paste on cell `at` (track, scene): (cell, clip index),
/// or why nothing can be pasted. `audio_track[t]`: track `t` is an audio track.
pub fn targets(clip: &[Clip], at: (usize, usize), audio_track: &[bool]) -> Result<Vec<((usize, usize), usize)>, &'static str> {
    match clip {
        [] => Err("Nothing to paste"),
        [one] => {
            let fits = audio_track.get(at.0).is_some_and(|&a| a == one.region.audio.is_some());
            if fits { Ok(vec![(at, 0)]) } else { Err("A region can only be pasted into a cell of a track of the same type") }
        }
        _ => {
            // each on its own track, in time order; a track's later regions go right
            let mut order: Vec<usize> = (0..clip.len()).filter(|&i| clip[i].track < audio_track.len()).collect();
            order.sort_by_key(|&i| (clip[i].track, clip[i].region.start));
            let mut out = Vec::new();
            let mut prev: Option<(usize, usize)> = None;
            for i in order {
                let t = clip[i].track;
                let sc = match prev {
                    Some((pt, psc)) if pt == t => psc + 1,
                    _ => at.1,
                };
                prev = Some((t, sc));
                out.push(((t, sc), i));
            }
            if out.is_empty() { Err("The copied regions' tracks are gone") } else { Ok(out) }
        }
    }
}

/// A copied region as a cell: its notes (or audio), length, name, colour; looping on.
pub fn cell_of_clip(c: &Clip) -> Cell {
    Cell { color: c.region.props.color, ..cell_of_region(&c.region) }
}

/// Edit ▸ Paste on cell `at` with regions on the clipboard; false when nothing was pasted.
pub fn paste(app: &mut App, at: (usize, usize)) -> bool {
    let clip = if app.region_clip.is_empty() {
        app.clipboard.clone().map(|r| vec![Clip { dt: 0, track: at.0, region: r, audio: None }]).unwrap_or_default()
    } else {
        app.region_clip.clone()
    };
    let audio_track: Vec<bool> = app.project.as_ref().map_or(Vec::new(), |p| p.tracks.iter().map(|t| t.kind == lg_core::TrackKind::Audio).collect());
    let to = match targets(&clip, at, &audio_track) {
        Ok(v) => v,
        Err(why) => {
            app.tell(why);
            return false;
        }
    };
    let mut done = Vec::new();
    for (k, i) in to {
        app.live_loops.cells.insert(k, cell_of_clip(&clip[i]));
        // (a pattern or Session Player region still in the project: the cell keeps its kind)
        let c = &clip[i];
        let found = app.project.as_ref().and_then(|p| p.tracks.get(c.track)).and_then(|t| t.regions.iter().position(|r| r.start == c.region.start && r.length == c.region.length && r.name == c.region.name));
        if let Some(r) = found {
            crate::cellkinds::from_region(app, c.track, r, k);
        }
        done.push(k);
    }
    let s = &mut app.live_loops;
    s.scenes = s.scenes.max(done.iter().map(|k| k.1 + 1).max().unwrap_or(0));
    s.selected = done.into_iter().collect();
    app.dirty = true;
    true
}

/// The Edit menu's Cut / Copy / Paste / Delete while the Live Loops grid has the key focus go
/// to the grid (they reach the grid's own keys the same way, liveloops::key_press).
pub fn menu_command(app: &mut App, name: &str) -> bool {
    let grid = app.live_loops.view != crate::liveloops::View::TracksOnly && app.live_loops.focused;
    grid && matches!(name, "Cut" | "Copy" | "Paste" | "Delete") && crate::liveloops::command(app, name)
}

/// ⌘V (Ctrl+V) pressed while the system clipboard holds no text: egui-winit then sends no
/// Paste event and no key press, only the V key's release. Studio's own clipboard (regions,
/// cells) doesn't live on the system clipboard, so that release is the paste. True once per
/// such ⌘V.
pub fn lost_paste(ctx: &egui::Context) -> bool {
    let id = egui::Id::unique("llpaste-seen");
    let (pasted, released) = ctx.input(|i| {
        let pasted = i.events.iter().any(|e| matches!(e, egui::Event::Paste(_) | egui::Event::PasteImage(_)));
        let released = i.events.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::V, pressed: false, modifiers, .. } if modifiers.command && !modifiers.shift && !modifiers.alt));
        (pasted, released)
    });
    lost(ctx, id, pasted, released)
}

fn lost(ctx: &egui::Context, id: egui::Id, pasted: bool, released: bool) -> bool {
    let seen = pasted || ctx.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
    ctx.data_mut(|d| d.insert_temp(id, seen && !released));
    released && !seen
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_bare_release_is_the_paste() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("t");
        // a real Paste event, then its release: one paste (the event's), not two
        assert!(!super::lost(&ctx, id, true, false));
        assert!(!super::lost(&ctx, id, false, true));
        // only the release (empty system clipboard): the paste
        assert!(super::lost(&ctx, id, false, true));
        // both in one frame
        assert!(!super::lost(&ctx, id, true, true));
        assert!(super::lost(&ctx, id, false, true));
    }
}

#[cfg(test)]
mod grid_tests {
    use super::*;

    fn clip(track: usize, start: u32, audio: bool) -> Clip {
        let region = if audio {
            crate::freeze::audio_region("a", start, 3840, "a.wav".into(), 1.0)
        } else {
            lg_core::Region { name: format!("m{start}"), start, length: 7680, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() }
        };
        Clip { dt: 0, track, region, audio: None }
    }

    #[test]
    fn one_region_only_into_its_type() {
        let tracks = [false, true];
        assert_eq!(targets(&[clip(0, 0, false)], (0, 3), &tracks), Ok(vec![((0, 3), 0)]));
        // a MIDI region onto an audio track's cell: refused
        assert!(targets(&[clip(0, 0, false)], (1, 3), &tracks).is_err());
        // an audio region from track 1 onto the instrument track: refused; onto audio: fine
        assert!(targets(&[clip(1, 0, true)], (0, 0), &tracks).is_err());
        assert_eq!(targets(&[clip(1, 0, true)], (1, 0), &tracks), Ok(vec![((1, 0), 0)]));
        // a MIDI region from another instrument track goes into the selected cell
        assert_eq!(targets(&[clip(2, 0, false)], (0, 1), &[false, true, false]), Ok(vec![((0, 1), 0)]));
    }

    #[test]
    fn several_regions_to_their_own_tracks_then_right() {
        let tracks = [false, true, false];
        let c = [clip(2, 3840, false), clip(0, 7680, false), clip(0, 0, false), clip(1, 0, true)];
        let t = targets(&c, (1, 4), &tracks).unwrap();
        assert_eq!(t, vec![((0, 4), 2), ((0, 5), 1), ((1, 4), 3), ((2, 4), 0)]);
        // a track that is gone is skipped
        assert_eq!(targets(&[clip(0, 0, false), clip(9, 0, false)], (0, 0), &tracks).unwrap(), vec![((0, 0), 0)]);
    }

    #[test]
    fn cell_keeps_name_colour_length_and_loops() {
        let mut c = clip(0, 7680, false);
        c.region.props.color = Some(5);
        c.region.notes = vec![lg_core::events::Note { channel: 0, pitch: 60, velocity: 90, pos: 7680 + 960, len: 100, muted: false }];
        let cell = cell_of_clip(&c);
        assert_eq!((cell.name.as_str(), cell.color, cell.length, cell.looped), ("m7680", Some(5), 7680, true));
        assert_eq!(cell.notes[0].pos, 960);
    }

    #[test]
    fn paste_on_the_grid_and_undo() {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        p.tracks.push(lg_core::Track::new("Inst", lg_core::TrackKind::Instrument));
        p.tracks.push(lg_core::Track::new("Audio", lg_core::TrackKind::Audio));
        p.tracks[0].regions.push(clip(0, 3840, false).region);
        app.after_edit();
        crate::liveloops::sync(&mut app);
        app.engine.lock().unwrap().playing = true;
        // a stale copied cell must not win over the newer region copy
        app.live_loops.clipboard = Some(Cell { name: "old".into(), ..Default::default() });
        app.selected_region = Some((0, 0));
        app.selected_regions = vec![(0, 0)];
        assert!(app.key_command(&app.ctx.clone(), "Copy"));
        app.live_loops.selected = [(0, 2)].into();
        app.live_loops.focused = true;
        app.live_loops.view = crate::liveloops::View::Both;
        let undo0 = app.undo.len();
        assert!(menu_command(&mut app, "Paste"));
        let c = app.live_loops.cells.get(&(0, 2)).expect("pasted");
        assert_eq!((c.name.as_str(), c.length, c.looped), ("m3840", 7680, true));
        assert_eq!(app.undo.len(), undo0 + 1, "one undo step");
        // onto the audio track's cell: refused
        app.live_loops.selected = [(1, 0)].into();
        assert!(menu_command(&mut app, "Paste"));
        assert!(!app.live_loops.cells.contains_key(&(1, 0)));
        app.undo();
        assert!(!app.live_loops.cells.contains_key(&(0, 2)), "undone");
    }
}
