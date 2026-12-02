//! The window's own title bar (the suite's: Letters' and Notes' chrome.rs): the menus, a drag
//! area with the project's name and the desktop's window buttons; and the window's edges for
//! resizing without system decorations.

use egui::{pos2, vec2, Rect, Sense};
use kn_ui::theme;

use crate::app::App;

pub const TITLE_H: f32 = 30.0;

pub fn title_bar(app: &mut App, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let row = ui.available_rect_before_wrap();
    let row = Rect::from_min_size(row.min, vec2(row.width(), TITLE_H));
    // (Alt-click on the close button: all of the project's windows close, i.e. the project,
    // asking to save, while the app stays open)
    let close_all = std::cell::Cell::new(false);
    let draw_button = |ui: &mut egui::Ui, what: &str, r: Rect| {
        if paint_button(ui, what, r).clicked() {
            match what {
                "minimize" => minimize(&ctx),
                "maximize" => ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized)),
                _ if ui.input(|i| i.modifiers.alt) => close_all.set(true),
                _ => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
    };
    let layout = app.buttons.clone();
    let mut x = row.max.x - 4.0;
    for what in layout.right.iter().rev() {
        draw_button(ui, what, Rect::from_min_max(pos2(x - 30.0, row.min.y), pos2(x, row.max.y)));
        x -= 32.0;
    }
    let buttons_left = x + 2.0;
    let mut lx = row.min.x + 2.0;
    for what in &layout.left {
        draw_button(ui, what, Rect::from_min_max(pos2(lx, row.min.y), pos2(lx + 30.0, row.max.y)));
        lx += 32.0;
    }
    if close_all.get() {
        crate::projfile::close_asking(app);
    }
    let row = Rect::from_min_max(pos2(if layout.left.is_empty() { row.min.x } else { lx + 6.0 }, row.min.y), row.max);
    let menus_w = app.menu_bar_width.unwrap_or(620.0).min(buttons_left - row.min.x);
    let menus_rect = Rect::from_min_max(row.min, pos2(row.min.x + menus_w, row.max.y));
    let used = ui.scope_builder(egui::UiBuilder::new().max_rect(menus_rect).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| crate::menus::menu_bar(app, ui)).inner;
    app.menu_bar_width = Some(used - row.min.x + 4.0);
    // the project's name in the middle, as Logic's window title ("Untitled.logicx - Tracks")
    let title = crate::folders2::window_title(app);
    // centred in the window, but never over the menus or the window buttons: moved right, then
    // shortened with "…" when there's no room
    let (lo, hi) = (used + 24.0, buttons_left - 24.0);
    let font = crate::look::semibold(13.0);
    let mut text = title.clone();
    let mut galley = ui.painter().layout_no_wrap(text.clone(), font.clone(), theme::TEXT_DIM());
    while galley.size().x > (hi - lo).max(0.0) && text.chars().count() > 1 {
        let n = text.trim_end_matches('…').chars().count();
        text = title.chars().take(n.saturating_sub(1)).collect::<String>() + "…";
        galley = ui.painter().layout_no_wrap(text.clone(), font.clone(), theme::TEXT_DIM());
    }
    if hi - lo > 20.0 {
        let w = galley.size().x;
        let left = (row.center().x - w / 2.0).max(lo).min(hi - w);
        ui.painter().galley(pos2(left, row.center().y - galley.size().y / 2.0), galley, theme::TEXT_DIM());
    }
    let drag_rect = Rect::from_min_max(pos2(used.min(buttons_left) + 8.0, row.min.y), pos2(buttons_left - 8.0, row.max.y));
    if drag_rect.width() > 10.0 {
        // (a double-click maximizes, a drag moves the window: the desktop's own move, so GNOME
        // snaps it to the screen's edges. The move starts once the pointer moves with the button
        // down, not on the press: a touchpad tap sends its press and release together, and a
        // move asked for after the release took the second tap of a double-tap; issue 8)
        let drag = ui.interact(drag_rect, ui.scope_id().with("titlebar-drag"), Sense::click_and_drag());
        if drag.double_clicked() {
            app.title_press_at = -1.0;
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        } else if drag.drag_started_by(egui::PointerButton::Primary) {
            app.title_press_at = ui.input(|i| i.time);
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
    }
    ui.expand_to_include_rect(row);
}

/// One window button ("close", "minimize", "maximize") as the main window draws it (Keydeck's
/// thin GNOME-style strokes on a grey circle).
pub fn paint_button(ui: &mut egui::Ui, what: &str, r: Rect) -> egui::Response {
    let resp = ui.interact(r, ui.scope_id().with(("winbtn", what.to_string())), Sense::click());
    let c = r.center();
    let bg = if resp.hovered() { theme::gray(0x55) } else { theme::gray(0x3c) };
    ui.painter().circle_filled(c, 11.0, bg);
    let st = egui::Stroke::new(1.3, theme::TEXT());
    match what {
        "minimize" => {
            ui.painter().line_segment([c + vec2(-4.0, 0.0), c + vec2(4.0, 0.0)], st);
        }
        "maximize" => {
            ui.painter().rect_stroke(Rect::from_center_size(c, vec2(8.0, 8.0)), 1.0, st, egui::StrokeKind::Middle);
        }
        _ => {
            ui.painter().line_segment([c + vec2(-3.5, -3.5), c + vec2(3.5, 3.5)], st);
            ui.painter().line_segment([c + vec2(-3.5, 3.5), c + vec2(3.5, -3.5)], st);
        }
    }
    resp
}

/// A floating window's close button (Settings, Project Settings): the main window's close
/// button, on the side the desktop puts it (`layout`), centred on `y`. True when clicked.
pub fn dialog_close(ui: &mut egui::Ui, layout: &kn_ui::winframe::ButtonLayout, band: Rect, y: f32) -> bool {
    let left = layout.left.iter().any(|w| w == "close");
    let cx = if left { band.min.x + 6.0 + 15.0 } else { band.max.x - 6.0 - 15.0 };
    paint_button(ui, "close", Rect::from_center_size(pos2(cx, y), vec2(30.0, 30.0))).clicked()
}

/// Without system decorations the window's edges are ours: resize cursors near them, and the
/// press goes to the compositor to resize.
pub fn window_edges(ctx: &egui::Context, r: Rect) {
    use egui::viewport::ResizeDirection as D;
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)) {
        return;
    }
    let Some(p) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let m = 6.0;
    if !r.expand(12.0).contains(p) {
        return;
    }
    let (l, rt, t, b) = (p.x - r.min.x < m, r.max.x - p.x < m, p.y - r.min.y < m, r.max.y - p.y < m);
    let dir = match (l, rt, t, b) {
        (true, _, true, _) => Some(D::NorthWest),
        (_, true, true, _) => Some(D::NorthEast),
        (true, _, _, true) => Some(D::SouthWest),
        (_, true, _, true) => Some(D::SouthEast),
        (true, ..) => Some(D::West),
        (_, true, ..) => Some(D::East),
        (_, _, true, _) => Some(D::North),
        (_, _, _, true) => Some(D::South),
        _ => None,
    };
    let Some(dir) = dir else { return };
    ctx.set_cursor_icon(match dir {
        D::North | D::South => egui::CursorIcon::ResizeVertical,
        D::East | D::West => egui::CursorIcon::ResizeHorizontal,
        D::NorthWest | D::SouthEast => egui::CursorIcon::ResizeNwSe,
        _ => egui::CursorIcon::ResizeNeSw,
    });
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
    }
}

pub fn minimize(ctx: &egui::Context) {
    if std::env::var_os("LG_SCRIPT").is_none() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    }
}

/// Where the vertical 2 pt pane seams (Browser | Inspector | Tracks | right pane) start, for the
/// T-junctions with the control bar's seam: the 0.5 pt highlight line is broken there so the black
/// runs through (CHROME-STROKES.txt: both seams #000000).
pub fn junction_seams(seams: [Option<f32>; 3]) -> Vec<f32> {
    seams.into_iter().flatten().collect()
}

#[cfg(test)]
mod junction_tests {
    #[test]
    fn every_shown_seam_meets_the_bar_seam() {
        assert_eq!(super::junction_seams([Some(300.0), None, Some(1200.0)]), vec![300.0, 1200.0]);
    }
}
