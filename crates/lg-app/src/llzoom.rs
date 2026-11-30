//! The Zoom tool over the Live Loops grid (Logic: hold Control-Option): dragging over the grid
//! zooms that area (the scenes and tracks it covers) to fill the grid, again and again; clicking
//! an empty part of the grid zooms back out one step (to the normal zoom at the end).

use egui::{Pos2, Rect, Stroke};

use crate::app::App;

/// The zooms before each Zoom tool drag: (cell zoom, vertical zoom, grid scroll, track scroll).
#[derive(Clone, Default)]
struct Undo(Vec<(f32, f32, f32, f32)>);

/// What a drag from `a` to `b` covers: (first scene, scenes, first track row, rows), given the
/// grid's cell pitch, its scroll and the rows' top on screen.
pub fn covered(a: Pos2, b: Pos2, left: f32, pitch: f32, scroll_x: f32, rows: &[(f32, f32)], rows_top: f32, scroll_y: f32) -> (usize, usize, usize, usize) {
    let r = Rect::from_two_pos(a, b);
    let c0 = ((r.min.x - left + scroll_x) / pitch).floor().max(0.0) as usize;
    let c1 = ((r.max.x - left + scroll_x) / pitch).floor().max(c0 as f32) as usize;
    let hit: Vec<usize> = rows.iter().enumerate().filter(|(_, (y, h))| {
        let top = rows_top + y - scroll_y;
        top < r.max.y && top + h > r.min.y
    }).map(|(k, _)| k).collect();
    let (r0, n) = match (hit.first(), hit.last()) {
        (Some(&f), Some(&l)) => (f, l - f + 1),
        _ => (0, 0),
    };
    (c0, c1 - c0 + 1, r0, n)
}

/// Runs the tool; true while it has the pointer (the grid then ignores the press).
pub fn tool(app: &mut App, ui: &egui::Ui, cells: Rect, pitch: f32, rows_top: f32) -> bool {
    let m = ui.input(|i| i.modifiers);
    let id = egui::Id::new("lg-ll-zoom");
    let start: Option<Pos2> = ui.data(|d| d.get_temp(id));
    if !(m.ctrl && m.alt) && start.is_none() {
        return false;
    }
    let pos = ui.input(|i| i.pointer.interact_pos());
    let over = pos.is_some_and(|p| cells.contains(p));
    if !over && start.is_none() {
        return false;
    }
    ui.ctx().set_cursor_icon(egui::CursorIcon::ZoomIn);
    let (pressed, down, released) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.primary_released()));
    if pressed && over {
        ui.data_mut(|d| d.insert_temp(id, pos.unwrap_or_default()));
        return true;
    }
    let Some(a) = start else { return over };
    let b = pos.unwrap_or(a);
    if down {
        ui.painter().rect_stroke(Rect::from_two_pos(a, b), 0.0, Stroke::new(1.0, egui::Color32::WHITE), egui::StrokeKind::Inside);
        return true;
    }
    if released || !down {
        ui.data_mut(|d| d.remove::<Pos2>(id));
        let rows: Vec<(f32, f32)> = crate::trackarea::rows(app).iter().map(|r| (r.y, r.h)).collect();
        let undo_id = id.with("undo");
        let mut undo: Undo = ui.data(|d| d.get_temp(undo_id)).unwrap_or_default();
        if a.distance(b) < 4.0 {
            // a click: one step back out
            let (hz, vz, sx, sy) = undo.0.pop().unwrap_or((0.0, 1.0, 0.0, 0.0));
            let s = &mut app.live_loops;
            s.h_zoom = hz;
            s.scroll_x = sx;
            app.ta.v_zoom = vz;
            app.scroll_y = sy;
        } else {
            let (c0, nc, r0, nr) = covered(a, b, cells.min.x, pitch, app.live_loops.scroll_x, &rows, rows_top, app.scroll_y);
            undo.0.push((app.live_loops.h_zoom, app.ta.v_zoom, app.live_loops.scroll_x, app.scroll_y));
            let zoom = crate::liveloops::zoom_of(&app.live_loops);
            let new_zoom = (zoom * cells.width() / (nc as f32 * pitch)).clamp(0.5, 4.0);
            app.live_loops.h_zoom = new_zoom;
            app.live_loops.scroll_x = c0 as f32 * pitch * new_zoom / zoom;
            if nr > 0 {
                let v0 = app.ta.v_zoom.max(0.01);
                let v = crate::barfit::v_fit(nr, cells.height());
                app.ta.v_zoom = v;
                app.scroll_y = rows.get(r0).map_or(0.0, |r| r.0) * v / v0;
            }
        }
        ui.data_mut(|d| d.insert_temp(undo_id, undo));
        return true;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn a_drag_covers_scenes_and_tracks() {
        let rows = [(0.0, 64.0), (64.0, 64.0), (128.0, 64.0)];
        // scenes 2-3 (pitch 67 from x 0), tracks 2-3
        let (c0, nc, r0, nr) = covered(pos2(140.0, 80.0), pos2(260.0, 150.0), 0.0, 67.0, 0.0, &rows, 0.0, 0.0);
        assert_eq!((c0, nc, r0, nr), (2, 2, 1, 2));
    }
}
