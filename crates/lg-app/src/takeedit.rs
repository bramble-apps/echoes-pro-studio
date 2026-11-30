//! Tool edits on take folders (Logic's "Cut take folders and take regions", "Delete takes",
//! "Rename takes"): the Scissors on a take folder cuts the folder and all its takes at the click
//! (with several take folders selected, all of them at the same position); on a take lane the
//! Eraser deletes that take and the Text tool renames it.

use crate::app::App;
use crate::edit::Tool;

/// The take folders the Scissors cut: the clicked region's, and those of the other selected
/// regions (each once).
fn folders_for(app: &App, t: usize, r: usize) -> Vec<usize> {
    let mut sel = app.region_selection();
    if !sel.contains(&(t, r)) {
        sel = vec![(t, r)];
    }
    let mut out: Vec<usize> = sel.iter().filter_map(|&(t, r)| crate::takes::folder_index(app, t, r)).collect();
    out.sort();
    out.dedup();
    out
}

/// Scissors click at `at` on region (t, r): when it is a take folder's, the folder(s) are cut
/// (one undo step). False for other regions.
pub fn scissors(app: &mut App, t: usize, r: usize, at: u32) -> bool {
    let fs = folders_for(app, t, r);
    if fs.is_empty() {
        return false;
    }
    crate::audioedit::checkpoint(app, "Cut Take Folder");
    // (from the last, so the earlier indices stay put; the right halves go at the end)
    for fi in fs.into_iter().rev() {
        let Some(f) = app.project.as_ref().and_then(|p| p.takes.get(fi)).cloned() else { continue };
        let Some((left, right)) = lg_core::takes::split_folder(&f, at) else { continue };
        crate::takes::clear_pieces(app, fi);
        if let Some(p) = app.project.as_mut() {
            p.takes[fi] = left;
            p.takes.push(right);
        }
        let n = app.project.as_ref().map_or(0, |p| p.takes.len());
        crate::takes::sync(app, fi);
        crate::takes::sync(app, n - 1);
    }
    app.after_edit();
    true
}

/// A click with `tool` on take `k`'s lane of folder `fi`: Eraser deletes the take, Text renames
/// it. False for other tools.
pub fn lane_click(app: &mut App, tool: Tool, fi: usize, k: usize) -> bool {
    match tool {
        Tool::Eraser => {
            if let Some(f) = app.project.as_mut().and_then(|p| p.takes.get_mut(fi)) {
                f.select(lg_core::takes::Active::Take(k));
            }
            // (one undo step; the last take: the folder goes with its pieces)
            crate::takes::folder_cmd(app, fi, "Delete Take or Comp")
        }
        Tool::Text => {
            if let Some(f) = app.project.as_mut().and_then(|p| p.takes.get_mut(fi)) {
                f.select(lg_core::takes::Active::Take(k));
                let name = f.active_name();
                crate::takes::sync(app, fi);
                app.rec.takes.renaming = Some((fi, name));
            }
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_core::takes::TakeFolder;

    fn app_with_folder() -> App {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        p.tracks.push(lg_core::Track::new("Inst", lg_core::TrackKind::Instrument));
        let note = |pos: u32, pitch: u8| lg_core::events::Note { channel: 0, pitch, velocity: 90, pos, len: 100, muted: false };
        let r = |pitch: u8| lg_core::Region { name: String::new(), start: 0, length: 3840, notes: vec![note(0, pitch), note(2000, pitch)], audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        let mut f = TakeFolder::new(0, "Inst", r(60));
        f.add_take(r(62));
        p.takes = vec![f];
        crate::takes::sync(&mut app, 0);
        app.after_edit();
        app
    }

    #[test]
    fn pack_take_folder_from_two_tracks_and_from_regions_in_a_row() {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        let rg = |start: u32| lg_core::Region { name: String::new(), start, length: 3840, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        for n in ["A", "B"] {
            let mut t = lg_core::Track::new(n, lg_core::TrackKind::Instrument);
            t.regions.push(rg(0));
            p.tracks.push(t);
        }
        p.takes.clear();
        app.after_edit();
        app.select_regions(vec![(0, 0), (1, 0)]);
        assert!(crate::takes::command(&mut app, "Pack Take Folder"));
        let p = app.project.as_ref().unwrap();
        assert_eq!(p.takes.len(), 1);
        assert_eq!((p.takes[0].track, p.takes[0].takes.len()), (0, 2), "on the topmost track");
        assert!(p.tracks[1].regions.is_empty());
        // regions one after another on one track: one automatic comp
        let p = app.project.as_mut().unwrap();
        p.takes.clear();
        p.tracks[1].regions = vec![rg(0), rg(3840), rg(7680)];
        app.after_edit();
        app.select_regions(vec![(1, 0), (1, 1), (1, 2)]);
        assert!(crate::takes::command(&mut app, "Pack Take Folder"));
        let f = app.project.as_ref().unwrap().takes.last().unwrap().clone();
        assert_eq!(f.comps.len(), 1);
        assert_eq!(f.comps[0].name, "Comp A");
        assert_eq!(f.comps[0].sections.len(), 3);
    }

    #[test]
    fn unpack_to_tracks_with_same_channel() {
        let mut app = app_with_folder();
        app.select_regions(vec![(0, 0)]);
        let id = app.project.as_ref().unwrap().tracks[0].extra.id;
        assert!(crate::takes::command(&mut app, crate::takes::UNPACK_SAME));
        let p = app.project.as_ref().unwrap();
        assert!(p.takes.is_empty());
        assert_eq!(p.tracks.len(), 3);
        assert!(p.tracks[1..].iter().all(|t| t.extra.set.same_strip == Some(id) && t.regions.len() == 1));
    }

    #[test]
    fn delete_key_deletes_the_chosen_take() {
        let mut app = app_with_folder();
        let n0 = app.project.as_ref().unwrap().takes[0].takes.len();
        app.select_regions(vec![(0, 0)]);
        // nothing chosen: Delete isn't a take deletion
        assert!(!crate::takes::delete_chosen(&mut app));
        app.project.as_mut().unwrap().takes[0].select(lg_core::takes::Active::Take(0));
        app.rec.takes.chosen = Some(0);
        app.select_regions(vec![(0, 0)]);
        app.rec.takes.chosen = Some(0);
        app.kf.area = crate::focus::Area::Tracks;
        let ctx = app.ctx.clone();
        assert!(app.edit_command(&ctx, "Delete"));
        assert_eq!(app.project.as_ref().unwrap().takes[0].takes.len(), n0 - 1);
        assert!(app.rec.takes.chosen.is_none());
    }

    #[test]
    fn scissors_cut_the_folder_and_eraser_text_act_on_takes() {
        let mut app = app_with_folder();
        let r = (0..app.project.as_ref().unwrap().tracks[0].regions.len()).next().unwrap();
        assert!(scissors(&mut app, 0, r, 1920));
        let p = app.project.as_ref().unwrap();
        assert_eq!(p.takes.len(), 2);
        assert_eq!((p.takes[0].end(), p.takes[1].start), (1920, 1920));
        assert_eq!(p.takes[1].takes.len(), 2, "every take cut");
        assert_eq!(p.tracks[0].regions.len(), 2, "each half plays its piece");
        app.undo();
        assert_eq!(app.project.as_ref().unwrap().takes.len(), 1);
        assert!(lane_click(&mut app, Tool::Eraser, 0, 0));
        assert_eq!(app.project.as_ref().unwrap().takes[0].takes.len(), 1);
        assert!(lane_click(&mut app, Tool::Text, 0, 0));
        assert!(app.rec.takes.renaming.is_some());
        assert!(!lane_click(&mut app, Tool::Pointer, 0, 0));
    }
}
