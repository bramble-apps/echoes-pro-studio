//! The Junction tool of the Tracks area: with the Pointer or Pencil tool, the upper edge where
//! two adjacent regions meet (no gap) shows the Junction tool instead of the Loop tool;
//! dragging it moves the meeting point, resizing both regions so no gap opens between them.
//! (With a gap the upper right corner stays the Loop tool: regionops.rs loop_handle.)

use crate::app::App;
use crate::edit::Tool;
use egui::{pos2, CursorIcon, Rect, Sense, Stroke};

/// The region on track `t` that starts where region `r` ends (Logic: adjacent, no gap).
pub fn next_adjacent(p: &lg_core::Project, t: usize, r: usize) -> Option<usize> {
    let tr = p.tracks.get(t)?;
    let a = tr.regions.get(r)?;
    let end = a.start + a.length;
    tr.regions.iter().enumerate().find(|(k, b)| *k != r && b.start == end && (b.audio.is_some()) == (a.audio.is_some())).map(|(k, _)| k)
}

/// Moves the junction of `a` and its adjacent `b` to `at`: `a` ends and `b` starts there. Audio
/// `b` keeps playing the same audio at the same times (its file offset follows: `frames` per
/// tick at the junction). Returns the junction actually used (clamped so both keep a tick and
/// `b` doesn't start before `min_b`, where its file begins).
pub fn move_junction(p: &mut lg_core::Project, t: usize, a: usize, b: usize, at: u32, min_b: u32) -> u32 {
    let tr = &mut p.tracks[t];
    let (a_start, b_end) = (tr.regions[a].start, tr.regions[b].start + tr.regions[b].length);
    let lo = (a_start + 1).max(min_b);
    let at = at.clamp(lo, b_end - 1);
    tr.regions[a].length = at - a_start;
    tr.regions[b].start = at;
    tr.regions[b].length = b_end - at;
    at
}

#[derive(Clone, Copy)]
struct Drag {
    t: usize,
    a: usize,
    b: usize,
    j0: u32,
    off0: usize,
}

fn drag_id() -> egui::Id {
    egui::Id::unique("junction-drag")
}

/// The Junction zone at region `r`'s upper right, when the next region touches it. Returns
/// whether it is there (the Loop handle is then not offered).
pub fn handle(app: &mut App, ui: &egui::Ui, rr: Rect, clip: Rect, t: usize, r: usize, tick_of: &dyn Fn(f32) -> f32) -> bool {
    let tool = if ui.input(|i| i.modifiers.command) { app.cmd_tool } else { app.tool };
    if !matches!(tool, Tool::Pointer | Tool::Pencil) || app.show_automation {
        return false;
    }
    let Some(b) = app.project.as_ref().and_then(|p| next_adjacent(p, t, r)) else { return false };
    let zone = Rect::from_min_max(pos2(rr.max.x - 6.0, rr.min.y), pos2(rr.max.x + 6.0, rr.min.y + (rr.height() * 0.3).clamp(6.0, 14.0))).intersect(clip);
    let resp = ui.interact(zone, ui.scope_id().with(("region-junction", t, r)), Sense::drag()).on_hover_text("Junction: resize both regions");
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeColumn);
        let x = rr.max.x;
        ui.painter().line_segment([pos2(x, rr.min.y + 1.0), pos2(x, rr.min.y + 12.0)], Stroke::new(1.4, egui::Color32::WHITE));
    }
    if resp.drag_started() {
        crate::audioedit::checkpoint(app, "Resize Regions");
        let j0 = app.project.as_ref().map_or(0, |p| p.tracks[t].regions[b].start);
        let off0 = crate::audioedit::extras(app, t, b).offset;
        ui.ctx().data_mut(|d| d.insert_temp(drag_id(), Some(Drag { t, a: r, b, j0, off0 })));
        app.selected_regions = vec![(t, r), (t, b)];
        app.selected_region = Some((t, r));
    }
    let drag: Option<Drag> = ui.ctx().data(|d| d.get_temp(drag_id())).flatten();
    if let (Some(d), true, Some(pp)) = (drag, resp.dragged(), resp.interact_pointer_pos()) {
        if (d.t, d.a) == (t, r) {
            let bar = app.bar_ticks();
            let div = (bar / app.project.as_ref().map_or(4, |p| p.signature.0.max(1) as u32) / 4).max(1);
            let mut to = tick_of(pp.x).max(0.0) as u32;
            if !ui.input(|i| i.modifiers.shift) {
                to = (to + div / 2) / div * div;
            }
            let is_audio = app.project.as_ref().is_some_and(|p| p.tracks[t].regions[d.b].audio.is_some());
            let rate = app.project.as_ref().and_then(|p| p.tracks[t].regions[d.b].audio.as_ref().map(|x| x.file.clone())).and_then(|f| crate::regionops::file_info_pub(app, &f)).map_or(44100, |x| x.0);
            // b may start earlier only as far as its file has audio before the region
            let room = is_audio.then(|| {
                let secs = d.off0 as f64 / rate as f64;
                let t0 = app.seconds_at(d.j0 as f64);
                let mut k = 0u32;
                while k < d.j0 && t0 - app.seconds_at((d.j0 - k - 1) as f64) <= secs {
                    k += 1;
                    if k > 1_000_000 {
                        break;
                    }
                }
                k
            });
            let Some(p) = app.project.as_mut() else { return true };
            let at = move_junction(p, t, d.a, d.b, to, room.map_or(0, |k| d.j0 - k));
            if is_audio {
                let ds = app.seconds_at(at as f64) - app.seconds_at(d.j0 as f64);
                let mut x = crate::audioedit::extras(app, t, d.b);
                x.offset = (d.off0 as i64 + (ds * rate as f64).round() as i64).max(0) as usize;
                crate::audioedit::set_extras(app, t, d.b, x);
            }
            let sig = app.project.as_ref().map_or((4, 4), |p| p.signature);
            app.help_tag = Some(vec![("Junction:".into(), crate::app::bbdt(at, sig))]);
        }
    }
    if resp.drag_stopped() {
        ui.ctx().data_mut(|d| d.insert_temp::<Option<Drag>>(drag_id(), None));
        app.after_edit();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proj() -> lg_core::Project {
        let mut p = lg_core::Project { tempo: 120.0, signature: (4, 4), tempo_map: vec![(0, 120.0)], ..Default::default() };
        let mut t = lg_core::Track::new("K", lg_core::TrackKind::Instrument);
        let rg = |s, l| lg_core::Region { name: "r".into(), start: s, length: l, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        t.regions = vec![rg(0, 3840), rg(3840, 3840), rg(9600, 960)];
        p.tracks.push(t);
        p
    }

    #[test]
    fn junction_only_between_touching_regions() {
        let p = proj();
        assert_eq!(next_adjacent(&p, 0, 0), Some(1));
        assert_eq!(next_adjacent(&p, 0, 1), None, "a gap: the Loop tool");
    }

    #[test]
    fn dragging_the_junction_resizes_both_without_a_gap() {
        let mut p = proj();
        assert_eq!(move_junction(&mut p, 0, 0, 1, 2880, 0), 2880);
        let r = &p.tracks[0].regions;
        assert_eq!((r[0].start, r[0].length, r[1].start, r[1].length), (0, 2880, 2880, 4800));
        assert_eq!(move_junction(&mut p, 0, 0, 1, 99999, 0), 7679, "the right region keeps a tick");
        // an audio region can't start before its file: 480 ticks of room before it
        let mut p = proj();
        assert_eq!(move_junction(&mut p, 0, 0, 1, 1000, 3840 - 480), 3360);
    }
}
