//! Regions dragged from the Tracks area onto the Browser, as Logic's: dropped on the All or the
//! Loops & One-Shots button, or into the results list in those views, they open Add Region to
//! Browser (the region stays where it was); dropped on a location, the dialog's Where pop-up
//! has that location's folder chosen.

use std::path::PathBuf;

use egui::Rect;

use crate::app::{App, Drag};

#[derive(Clone, Default)]
struct Store {
    /// The drop targets drawn last frame and this frame: where, and the folder they save to.
    targets: Vec<(Rect, Option<PathBuf>)>,
    next: Vec<(Rect, Option<PathBuf>)>,
    frame: u64,
    /// A region being dragged over a target: (track, region, its start before, the folder).
    over: Option<(usize, usize, u32, Option<PathBuf>)>,
}

fn with<R>(ctx: &egui::Context, f: impl FnOnce(&mut Store) -> R) -> R {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default::<Store>(egui::Id::new("lg-brdrop"))))
}

/// (`frame` is read before `with`: asking the context inside its own lock hangs the window)
fn roll(frame: u64, s: &mut Store) {
    if s.frame != frame {
        s.targets = std::mem::take(&mut s.next);
        s.frame = frame;
    }
}

/// A drop target drawn this frame (None: the user loops folder).
pub fn target(ctx: &egui::Context, r: Rect, folder: Option<PathBuf>) {
    let frame = ctx.cumulative_frame_nr();
    with(ctx, |s| {
        roll(frame, s);
        s.next.push((r, folder));
    });
}

/// The target under `pos`, if any (the last frame's targets).
fn target_at(s: &Store, pos: egui::Pos2) -> Option<Option<PathBuf>> {
    s.targets.iter().rev().find(|(r, _)| r.contains(pos)).map(|(_, f)| f.clone())
}

/// Whether a region drag is over the Browser's drop targets now (the Tracks area then neither
/// moves it to another track on release).
pub fn over_browser(ctx: &egui::Context) -> bool {
    let Some(pos) = ctx.pointer_latest_pos() else { return false };
    with(ctx, |s| target_at(s, pos).is_some())
}

/// Each frame (browser.rs): follows a region drag over the targets; when it ends there, the
/// region goes back to where it was and Add Region to Browser opens for it.
pub fn update(app: &mut App, ctx: &egui::Context) {
    let pos = ctx.pointer_latest_pos();
    let frame = ctx.cumulative_frame_nr();
    let hit = with(ctx, |s| {
        roll(frame, s);
        pos.and_then(|p| target_at(s, p))
    });
    match (app.drag, hit) {
        (Some(Drag::Region { track, region, start, .. }), Some(folder)) => with(ctx, |s| s.over = Some((track, region, start, folder))),
        (None, _) => {
            if let Some((t, r, start, folder)) = with(ctx, |s| s.over.take()) {
                dropped(app, t, r, start, folder);
            }
        }
        _ => with(ctx, |s| s.over = None),
    }
}

/// A region dropped on the Browser.
pub fn dropped(app: &mut App, t: usize, r: usize, start: u32, folder: Option<PathBuf>) {
    if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
        rg.start = start;
    }
    app.after_edit();
    if !app.selected_regions.contains(&(t, r)) {
        app.selected_regions = vec![(t, r)];
    }
    app.selected_region = Some((t, r));
    crate::browser::run(app, "Add to Browser…", true);
    if let Some(a) = app.br.add_to_browser.as_mut() {
        a.folder = folder;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_region_dropped_on_a_location_opens_add_to_browser_there() {
        let mut app = crate::tm::test_app();
        let ctx = app.ctx.clone();
        let (t, r) = app.project.as_ref().unwrap().tracks.iter().enumerate().find_map(|(t, tr)| (!tr.regions.is_empty()).then_some((t, 0))).unwrap();
        let start = app.project.as_ref().unwrap().tracks[t].regions[r].start;
        // (the drag had moved it)
        app.project.as_mut().unwrap().tracks[t].regions[r].start = start + 960;
        dropped(&mut app, t, r, start, Some(PathBuf::from("/tmp/my-loops")));
        assert_eq!(app.project.as_ref().unwrap().tracks[t].regions[r].start, start, "back where it was");
        let a = app.br.add_to_browser.as_ref().expect("Add Region to Browser opens");
        assert_eq!(a.regions, vec![(t, r)]);
        assert_eq!(a.folder, Some(PathBuf::from("/tmp/my-loops")));
        // targets: the last frame's are hit
        with(&ctx, |s| {
            s.targets = vec![(Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(10.0, 10.0)), None)];
            assert_eq!(target_at(s, egui::pos2(5.0, 5.0)), Some(None));
            assert_eq!(target_at(s, egui::pos2(50.0, 5.0)), None);
        });
    }
}
