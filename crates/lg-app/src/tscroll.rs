//! The Tracks area's scroll bars (Logic Pro 13): macOS overlay bars along the bottom and the
//! right edge of the lanes. The horizontal one scrolls to earlier or later parts of the project;
//! the vertical one appears only when there are more tracks than fit. Drag a thumb to scroll,
//! click the trough to page.

use egui::{pos2, vec2, Color32, Rect, Sense};

use crate::app::App;

/// The bar's thickness and its inset from the edge (points, macOS overlay scrollers).
const THICK: f32 = 7.0;
const INSET: f32 = 2.0;

/// The thumb over a trough `len` long: its start and length for `visible` of `total`, scrolled
/// `pos` (all in content units).
pub fn thumb(len: f32, total: f32, visible: f32, pos: f32) -> (f32, f32) {
    if total <= 0.0 || visible >= total {
        return (0.0, len);
    }
    let l = (len * visible / total).clamp(24.0_f32.min(len), len);
    let room = len - l;
    let f = (pos / (total - visible)).clamp(0.0, 1.0);
    (room * f, l)
}

/// The scroll position for a thumb dragged to `at` (its start, trough units).
pub fn pos_for(len: f32, total: f32, visible: f32, at: f32) -> f32 {
    let (_, l) = thumb(len, total, visible, 0.0);
    let room = (len - l).max(1.0);
    (at / room).clamp(0.0, 1.0) * (total - visible).max(0.0)
}

pub fn bars(app: &mut App, ui: &mut egui::Ui, lanes: Rect) {
    let p = ui.painter_at(lanes);
    let id = ui.scope_id().with("ta-scrollbars");
    let fill = |hot: bool| if hot { Color32::from_white_alpha(120) } else { Color32::from_white_alpha(70) };
    // horizontal: the project's length (and past where it's scrolled to) in bars
    let bar_t = app.bar_ticks().max(1) as f32;
    let min = crate::projend::min_scroll(app);
    let vis = lanes.width() / app.bar_w.max(0.01);
    let total = (crate::projend::end(app) as f32 / bar_t - min).max(app.scroll_x - min + vis).max(vis);
    let trough = Rect::from_min_max(pos2(lanes.min.x + INSET, lanes.max.y - THICK - INSET), pos2(lanes.max.x - THICK - 2.0 * INSET, lanes.max.y - INSET));
    if total > vis + 0.01 {
        let (a, l) = thumb(trough.width(), total, vis, app.scroll_x - min);
        let tr = Rect::from_min_size(pos2(trough.min.x + a, trough.min.y), vec2(l, THICK));
        let resp = ui.interact(trough, id.with("h"), Sense::click_and_drag());
        if resp.drag_started() {
            let grab = resp.interact_pointer_pos().map_or(l / 2.0, |pp| if tr.contains(pp) { pp.x - tr.min.x } else { l / 2.0 });
            ui.data_mut(|d| d.insert_temp(id.with("hgrab"), grab));
        }
        if let (true, Some(pp)) = (resp.dragged(), resp.interact_pointer_pos()) {
            let grab: f32 = ui.data(|d| d.get_temp(id.with("hgrab"))).unwrap_or(l / 2.0);
            app.scroll_x = min + pos_for(trough.width(), total, vis, pp.x - trough.min.x - grab);
            if app.playing() {
                app.catch_off = true;
            }
        } else if let (true, Some(pp)) = (resp.clicked(), resp.interact_pointer_pos()) {
            // the trough: a page towards the click
            let page = if pp.x < tr.min.x { -vis } else if pp.x > tr.max.x { vis } else { 0.0 };
            app.scroll_x = (app.scroll_x + page * 0.9).clamp(min, min + (total - vis).max(0.0));
        }
        p.rect_filled(tr, THICK / 2.0, fill(resp.hovered() || resp.dragged()));
    }
    // vertical: only with more tracks than fit
    let rows_h = crate::trackarea::total_h(&crate::trackarea::rows(app)) + 40.0;
    let vh = lanes.height();
    if rows_h > vh + 0.5 {
        let trough = Rect::from_min_max(pos2(lanes.max.x - THICK - INSET, lanes.min.y + INSET), pos2(lanes.max.x - INSET, lanes.max.y - THICK - 2.0 * INSET));
        let (a, l) = thumb(trough.height(), rows_h, vh, app.scroll_y);
        let tr = Rect::from_min_size(pos2(trough.min.x, trough.min.y + a), vec2(THICK, l));
        let resp = ui.interact(trough, id.with("v"), Sense::click_and_drag());
        if resp.drag_started() {
            let grab = resp.interact_pointer_pos().map_or(l / 2.0, |pp| if tr.contains(pp) { pp.y - tr.min.y } else { l / 2.0 });
            ui.data_mut(|d| d.insert_temp(id.with("vgrab"), grab));
        }
        if let (true, Some(pp)) = (resp.dragged(), resp.interact_pointer_pos()) {
            let grab: f32 = ui.data(|d| d.get_temp(id.with("vgrab"))).unwrap_or(l / 2.0);
            app.scroll_y = pos_for(trough.height(), rows_h, vh, pp.y - trough.min.y - grab);
        } else if let (true, Some(pp)) = (resp.clicked(), resp.interact_pointer_pos()) {
            let page = if pp.y < tr.min.y { -vh } else if pp.y > tr.max.y { vh } else { 0.0 };
            app.scroll_y = (app.scroll_y + page * 0.9).clamp(0.0, (rows_h - vh).max(0.0));
        }
        p.rect_filled(tr, THICK / 2.0, fill(resp.hovered() || resp.dragged()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbs_follow_the_view() {
        // all visible: the thumb fills the trough
        assert_eq!(thumb(100.0, 10.0, 20.0, 0.0), (0.0, 100.0));
        // half visible, scrolled to the end: the thumb's at the far end
        let (a, l) = thumb(100.0, 20.0, 10.0, 10.0);
        assert_eq!((a, l), (50.0, 50.0));
        assert!((pos_for(100.0, 20.0, 10.0, 25.0) - 5.0).abs() < 1e-4);
        // never smaller than 24 points
        assert_eq!(thumb(200.0, 1000.0, 1.0, 0.0).1, 24.0);
    }
}
