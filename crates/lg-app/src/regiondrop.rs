//! Material dragged into Quick Sampler's or Sampler's window from inside Studio, as Logic takes
//! it: a region from the Tracks area is bounced offline through its track first (a software
//! instrument region through the MIDI plug-ins, the instrument and the audio plug-ins; an audio
//! region through its audio plug-ins and Flex), and the bounce lands where it was dropped, the
//! same as a file from the file manager (Quick Sampler's Original / Optimized zones, Sampler's
//! Mapping / Zone pane zones). The region itself stays where it was. Audio files, Apple Loops
//! and one-shots dragged from the Browser (Apple Loops, Project Audio, All Files) are dropped the
//! same way.

use std::path::PathBuf;

use crate::app::{App, Drag};

/// A region drag noted while over the window: (track, region, its start, its id, pointer).
#[derive(Clone, Copy)]
struct Over {
    track: usize,
    region: usize,
    start: u32,
    id: u64,
    at: egui::Pos2,
}

/// Set while a region or Browser item is dragged over the window (instwin::dragging_files).
pub fn dragging_id() -> egui::Id {
    egui::Id::new("regiondrop-dragging")
}

fn over_window(app: &App, ctx: &egui::Context) -> Option<egui::Pos2> {
    let p = ctx.pointer_latest_pos()?;
    app.inst.rect.filter(|r| r.contains(p)).map(|_| p)
}

/// Each frame before the window draws (Quick Sampler, Sampler): a region or Browser drag that
/// ends over the window becomes the window's dropped file.
pub fn frame(app: &mut App, ctx: &egui::Context, t: usize) {
    let key = egui::Id::new(("regiondrop", t));
    let at = over_window(app, ctx);
    // (the window's drop zones show while something droppable is over it)
    let carrying = app.br.drag.is_some() || matches!(app.drag, Some(Drag::Region { .. }));
    ctx.data_mut(|d| d.insert_temp(dragging_id(), carrying && at.is_some()));
    // Browser drags (loops, Project Audio, All Files)
    if let (Some(items), Some(at)) = (app.br.drag.clone(), at) {
        let released = ctx.input(|i| i.pointer.any_released() || !i.pointer.any_down());
        if released {
            let files = crate::dropzones::files_of(&items);
            app.br.drag = None;
            if !files.is_empty() {
                app.inst.dropped = files;
                app.inst.drop_pos = Some(at);
            }
            return;
        }
    }
    match app.drag {
        Some(Drag::Region { track, region, start, .. }) => {
            let id = app.project.as_ref().and_then(|p| p.tracks.get(track)?.regions.get(region)).map_or(0, |r| r.ext.id);
            let o = at.map(|at| Over { track, region, start, id, at });
            ctx.data_mut(|d| d.insert_temp(key, o));
        }
        None => {
            if let Some(Some(o)) = ctx.data_mut(|d| d.remove_temp::<Option<Over>>(key)) {
                put_back(app, &o);
                if let Some(f) = bounce(app, o.track, o.region) {
                    app.inst.dropped = vec![f];
                    app.inst.drop_pos = Some(o.at);
                }
            }
        }
        _ => {}
    }
}

/// The Tracks area moved the region with the pointer: it goes back to its track and position.
fn put_back(app: &mut App, o: &Over) {
    let Some(p) = app.project.as_ref() else { return };
    let found = if o.id != 0 {
        p.tracks.iter().enumerate().find_map(|(t, tr)| tr.regions.iter().position(|r| r.ext.id == o.id).map(|r| (t, r)))
    } else {
        Some((o.track, o.region))
    };
    let Some((mut t, mut r)) = found else { return };
    if t != o.track
        && let Some(k) = crate::arranging::move_to_track(app, t, r, o.track)
    {
        (t, r) = (o.track, k);
    }
    if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
        rg.start = o.start;
    }
    if let Some(p) = app.project.as_mut()
        && let Some(tr) = p.tracks.get_mut(t)
    {
        tr.regions.sort_by_key(|r| r.start);
    }
    app.after_edit();
}

/// The region bounced offline through its track's plug-ins (fader and pan left out), into the
/// project's audio folder; its path.
pub fn bounce(app: &mut App, track: usize, region: usize) -> Option<PathBuf> {
    let (start, len, name) = {
        let rg = app.project.as_ref()?.tracks.get(track)?.regions.get(region)?;
        (rg.start, rg.length.max(1), rg.name.clone())
    };
    let what = what(track, start, len);
    // (with the track's MIDI plug-ins: the bounce plays what the track plays)
    let mut job = crate::freeze::job(app, &what);
    crate::midifx::to_engine(app, &mut job.engine);
    let samples = job.run();
    let base = if name.is_empty() { "Region".to_string() } else { name };
    crate::freeze::write_bounce(app, &format!("{base} (Sampler)"), &samples).map(|x| x.0)
}

/// What a region's bounce renders: only that track, only the region's span (its notes), through
/// the plug-ins.
pub fn what(track: usize, start: u32, len: u32) -> crate::freeze::What {
    crate::freeze::What { tracks: vec![track], only: vec![(track, start, start + len)], from: start, to: start + len, bypass_fx: false, fader: false, tail_secs: 0.0, until_silent: false, multi: Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_region_bounce_renders_only_its_track_and_span_through_the_plugins() {
        let w = what(3, 960, 1920);
        assert_eq!(w.tracks, vec![3]);
        assert_eq!(w.only, vec![(3, 960, 2880)]);
        assert_eq!((w.from, w.to), (960, 2880));
        assert!(!w.bypass_fx && !w.fader);
    }
}
