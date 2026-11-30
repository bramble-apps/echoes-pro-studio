//! Drags on the Tracks area's empty lanes (Logic Pro 13):
//! - the Pointer: a rubber band; the regions it touches (all regions it encloses) are
//!   selected, Shift adds them to the selection;
//! - the Zoom tool (also while Control-Option is held, or Option over an empty part of the
//!   Tracks area): drag a rectangle to zoom it to the whole area; a click on the background
//!   goes back a zoom step, and to the level before the first one.

use egui::{pos2, Color32, Rect, Stroke};

use crate::app::App;
use crate::edit::Tool;
use crate::trackarea::Row;

/// A zoom level to go back to: (bar width, scroll in bars, vertical zoom, scroll y).
pub type Level = (f32, f32, f32, f32);

thread_local! {
    static STACK: std::cell::RefCell<Vec<Level>> = const { std::cell::RefCell::new(Vec::new()) };
    static FROM: std::cell::Cell<Option<(egui::Pos2, bool)>> = const { std::cell::Cell::new(None) };
}

/// The tool a drag or click on the empty lanes has: Zoom with the Zoom tool, Control-Option
/// held, or Option alone (Logic's temporary Zoom tool); else the tool in hand.
pub fn tool_for(tool: Tool, m: egui::Modifiers) -> Tool {
    if tool == Tool::Zoom || m.ctrl && m.alt || m.alt && !m.command && !m.shift && !m.ctrl {
        Tool::Zoom
    } else {
        tool
    }
}

fn level(app: &App) -> Level {
    (app.bar_w, app.scroll_x, if app.ta.v_zoom > 0.0 { app.ta.v_zoom } else { 1.0 }, app.scroll_y)
}

fn set_level(app: &mut App, l: Level) {
    app.bar_w = l.0;
    app.scroll_x = l.1;
    app.ta.v_zoom = l.2;
    app.scroll_y = l.3;
}

/// The zoom that shows `r` (lanes coordinates) across `lanes`: the new level from `cur`.
pub fn zoom_to(cur: Level, lanes: Rect, r: Rect) -> Level {
    let (bw, sx, vz, sy) = cur;
    let w = r.width().max(4.0);
    let h = r.height().max(4.0);
    let fx = (lanes.width() / w).clamp(1.0, 64.0);
    let fy = (lanes.height() / h).clamp(1.0, 4.0 / vz.max(0.1));
    let bar_at = sx + (r.min.x - lanes.min.x) / bw;
    let y_at = sy + (r.min.y - lanes.min.y);
    (bw * fx, bar_at, (vz * fy).clamp(0.85, 4.0), y_at * fy)
}

/// Handles the empty lanes' drag and click; true when it took the click (zoom back).
pub fn handle(app: &mut App, ui: &egui::Ui, empty: &egui::Response, lanes: Rect, rows_top: f32, rows: &[Row], bar_t: f32) -> bool {
    let m = ui.input(|i| i.modifiers);
    let base = if m.command { app.cmd_tool } else { app.tool };
    let tool = tool_for(base, m);
    // (the temporary Zoom tool's pointer over the empty lanes)
    if tool == Tool::Zoom && base != Tool::Zoom && empty.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ZoomIn);
    }
    if empty.drag_started() {
        if let Some(p) = ui.input(|i| i.pointer.press_origin()) {
            FROM.with(|f| f.set(Some((p, tool == Tool::Zoom))));
        }
    }
    let Some((from, zoom)) = FROM.with(|f| f.get()) else {
        if empty.clicked() && tool == Tool::Zoom {
            // back a zoom step
            if let Some(l) = STACK.with(|s| s.borrow_mut().pop()) {
                set_level(app, l);
            }
            return true;
        }
        return false;
    };
    let to = ui.input(|i| i.pointer.hover_pos()).unwrap_or(from);
    let r = Rect::from_two_pos(from, to).intersect(lanes);
    if empty.dragged() {
        let p = ui.painter_at(lanes);
        if zoom {
            p.rect_stroke(r, 0.0, Stroke::new(1.0, Color32::from_white_alpha(200)), egui::StrokeKind::Inside);
        } else {
            p.rect_filled(r, 0.0, Color32::from_white_alpha(30));
            p.rect_stroke(r, 0.0, Stroke::new(1.0, Color32::from_white_alpha(160)), egui::StrokeKind::Inside);
        }
        ui.ctx().request_repaint();
    }
    if empty.drag_stopped() {
        FROM.with(|f| f.set(None));
        if zoom {
            if r.width() > 4.0 && r.height() > 4.0 {
                let cur = level(app);
                STACK.with(|s| s.borrow_mut().push(cur));
                set_level(app, zoom_to(cur, lanes, r));
            }
        } else if tool == Tool::Pointer {
            let picked = band(app, lanes, rows_top, rows, bar_t, r);
            let mut sel = if m.shift { app.region_selection() } else { Vec::new() };
            for x in picked {
                if !sel.contains(&x) {
                    sel.push(x);
                }
            }
            app.select_regions(sel);
            // (dragging down across tracks selects those tracks)
            let tracks: Vec<usize> = rows.iter().filter(|row| {
                let y0 = rows_top + row.y - app.scroll_y;
                y0 < r.max.y && y0 + row.h > r.min.y
            }).map(|row| row.t).collect();
            crate::settings11::select_band_tracks(app, tracks, m.shift);
        }
    }
    false
}

/// The regions a rubber band `r` touches (screen rect over the lanes).
pub fn band(app: &App, lanes: Rect, rows_top: f32, rows: &[Row], bar_t: f32, r: Rect) -> Vec<(usize, usize)> {
    let Some(p) = &app.project else { return Vec::new() };
    let x_of = |tick: f32| lanes.min.x + (tick / bar_t - app.scroll_x) * app.bar_w;
    let mut out = Vec::new();
    for row in rows {
        let y0 = rows_top + row.y - app.scroll_y;
        let rr = Rect::from_min_max(pos2(lanes.min.x, y0), pos2(lanes.max.x, y0 + row.h));
        if !rr.intersects(r) {
            continue;
        }
        let Some(tr) = p.tracks.get(row.t) else { continue };
        for (k, g) in tr.regions.iter().enumerate() {
            let gr = Rect::from_min_max(pos2(x_of(g.start as f32), y0), pos2(x_of((g.start + g.length) as f32), y0 + row.h));
            if gr.intersects(r) {
                out.push((row.t, k));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporary_zoom_tool() {
        let none = egui::Modifiers::NONE;
        assert_eq!(tool_for(Tool::Pointer, none), Tool::Pointer);
        assert_eq!(tool_for(Tool::Pointer, egui::Modifiers { ctrl: true, alt: true, ..none }), Tool::Zoom);
        assert_eq!(tool_for(Tool::Pointer, egui::Modifiers { alt: true, ..none }), Tool::Zoom);
        assert_eq!(tool_for(Tool::Zoom, none), Tool::Zoom);
    }

    #[test]
    fn zooms_the_rectangle_to_the_area() {
        let lanes = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(1000.0, 400.0));
        // bars 2..4 of a 100-pt-a-bar view, the top half
        let r = Rect::from_min_max(pos2(200.0, 0.0), pos2(400.0, 200.0));
        let (bw, sx, vz, _) = zoom_to((100.0, 0.0, 1.0, 0.0), lanes, r);
        assert_eq!(bw, 500.0);
        assert_eq!(sx, 2.0);
        assert_eq!(vz, 2.0);
    }

    #[test]
    fn the_band_picks_the_regions_it_touches() {
        let app = crate::tm::test_app();
        let rows = crate::trackarea::rows(&app);
        let lanes = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(2000.0, 2000.0));
        let all = band(&app, lanes, 0.0, &rows, app.bar_ticks() as f32, lanes);
        let n: usize = rows.iter().map(|r| app.project.as_ref().unwrap().tracks[r.t].regions.iter().filter(|g| (g.start as f32 / app.bar_ticks() as f32 - app.scroll_x) * app.bar_w < 2000.0).count()).sum();
        assert_eq!(all.len(), n);
        assert!(band(&app, lanes, 0.0, &rows, app.bar_ticks() as f32, Rect::from_min_size(pos2(-50.0, -50.0), egui::vec2(10.0, 10.0))).is_empty());
    }
}
