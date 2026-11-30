//! The Layout tool in the Score's Page view: dragging bars between systems (line breaks, with
//! the later systems reflowed, or kept with Option) and the local left / right margins of
//! individual staff systems. Breaks and margins are kept per score set and per extracted part
//! (lg_core::setlayout) and saved with the project.

use crate::app::App;
use eframe::egui::{self, pos2, Color32, Id, Pos2, Stroke};

/// Systems with their own line width: `line_w(first bar)` is the room for the bars of a system
/// that starts at that bar (the local margins take from it). Like `lg_notation::systems_breaks`.
pub fn systems(widths: &[f32], line_w: &dyn Fn(usize) -> f32, max_bars: usize, justify_last: bool, brk: &dyn Fn(usize) -> i8) -> Vec<(usize, usize, f32)> {
    let max_bars = max_bars.max(1);
    let mut out = Vec::new();
    let mut k = 0;
    while k < widths.len() {
        let room = line_w(k);
        let (mut w, mut n) = (0.0, 0);
        while k + n < widths.len() {
            let at = k + n;
            if n > 0 && brk(at) > 0 {
                break;
            }
            let fits = n == 0 || (n < max_bars && w + widths[at] <= room);
            if !fits && brk(at) >= 0 {
                break;
            }
            w += widths[at];
            n += 1;
        }
        let last = k + n == widths.len();
        let scale = if w > 0.0 { (room / w).min(if last && !justify_last { 1.5 } else { f32::MAX }) } else { 1.0 };
        out.push((k, n, scale));
        k += n;
    }
    out
}

/// A shown system, as the Layout tool sees it (screen units).
#[derive(Clone, Debug)]
pub struct Sys {
    pub b0: u32,
    pub b1: u32,
    /// Bar lines' x (first = where the bars start, after the clef / key / time header).
    pub xs: Vec<f32>,
    pub top: f32,
    pub bottom: f32,
    /// The page margins' left x, and the right x, the system's own margins are measured from.
    pub base_l: f32,
    pub base_r: f32,
    /// The page's left edge (for the value shown) and the header width.
    pub page_x: f32,
    pub hw: f32,
    /// The system's margin offsets now, in staff spaces.
    pub lo: f32,
    pub ro: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Grab {
    Bar { li: usize, bar: u32 },
    Margin { li: usize, right: bool },
}

/// Which part of which system a point is on: its start or end (just inside the staff) for a
/// margin, else a bar.
fn hit(systems: &[Sys], p: Pos2, sp: f32) -> Option<Grab> {
    let li = systems.iter().position(|s| p.y >= s.top - 3.0 * sp && p.y <= s.bottom + 1.0 * sp)?;
    let s = &systems[li];
    let (x0, x1) = (s.base_l + s.lo * sp, *s.xs.last()?);
    if (p.x - x0).abs() <= 1.2 * sp {
        return Some(Grab::Margin { li, right: false });
    }
    if (p.x - x1).abs() <= 1.2 * sp {
        return Some(Grab::Margin { li, right: true });
    }
    let k = s.xs.windows(2).position(|w| p.x >= w[0] && p.x < w[1])?;
    Some(Grab::Bar { li, bar: s.b0 + k as u32 })
}

fn grab_id() -> Id {
    Id::new("score-layout-tool-grab")
}

/// A margin offset (staff spaces) from the pointer's x, kept so the system stays wide enough.
fn margin_from(s: &Sys, right: bool, x: f32, sp: f32) -> f32 {
    if right {
        let v = (s.base_r - x) / sp;
        v.clamp(-(s.base_r - s.page_x) / sp + 0.5, (s.base_r - s.base_l - s.hw) / sp - s.lo - 20.0)
    } else {
        let v = (x - s.base_l) / sp;
        v.clamp(-(s.base_l - s.page_x) / sp + 0.5, (s.base_r - s.base_l - s.hw) / sp - s.ro - 20.0)
    }
}

/// Sets one side of a system's local margin (undoable); an offset near 0 removes it.
pub fn set_margin(app: &mut App, bar: u32, right: bool, v: f32) {
    app.checkpoint(if right { "Move Right Staff Margin" } else { "Move Left Staff Margin" });
    if let Some(p) = app.project.as_mut() {
        let m = p.score.margins_edit();
        let e = m.entry(bar).or_insert((0.0, 0.0));
        if right {
            e.1 = if v.abs() < 0.05 { 0.0 } else { v };
        } else {
            e.0 = if v.abs() < 0.05 { 0.0 } else { v };
        }
        if *e == (0.0, 0.0) {
            m.remove(&bar);
        }
    }
    app.after_edit();
}

/// Moves a bar with the Layout tool (undoable): see `lg_core::setlayout::move_bar`.
pub fn move_bar(app: &mut App, starts: &[u32], li: usize, bar: u32, down: bool, keep_later: bool) -> bool {
    let mut probe = app.project.as_ref().map(|p| p.score.breaks_view().clone()).unwrap_or_default();
    if !lg_core::setlayout::move_bar(&mut probe, starts, li, bar, down, keep_later) {
        return false;
    }
    app.checkpoint("Layout Tool: Move Bars");
    if let Some(p) = app.project.as_mut() {
        *p.score.breaks_edit() = probe;
    }
    app.after_edit();
    true
}

/// Handles the Layout tool's gestures on the Page view's background (`sp`: the staff space in
/// pixels). Call every frame while the Layout tool is chosen.
pub fn layout_tool(app: &mut App, ui: &egui::Ui, bg: &egui::Response, painter: &egui::Painter, systems: &[Sys], sp: f32) {
    let ctx = ui.ctx().clone();
    let pointer = ctx.input(|i| i.pointer.interact_pos());
    // double-click a margin end: realign it with the other staffs
    if bg.double_clicked() {
        if let Some(Grab::Margin { li, right }) = pointer.and_then(|p| hit(systems, p, sp)) {
            let s = &systems[li];
            if (right && s.ro != 0.0) || (!right && s.lo != 0.0) {
                set_margin(app, s.b0, right, 0.0);
            }
        }
        return;
    }
    if bg.drag_started() {
        let g = ctx.input(|i| i.pointer.press_origin()).and_then(|p| hit(systems, p, sp));
        ctx.data_mut(|d| d.insert_temp(grab_id(), g));
    }
    let Some(g) = ctx.data(|d| d.get_temp::<Option<Grab>>(grab_id())).flatten() else { return };
    let Some(pos) = pointer else { return };
    let origin = ctx.input(|i| i.pointer.press_origin()).unwrap_or(pos);
    let dragging = bg.dragged();
    let purple = Color32::from_rgb(0x90, 0x40, 0xd0);
    match g {
        Grab::Margin { li, right } => {
            let Some(s) = systems.get(li) else { return };
            let v = margin_from(s, right, pos.x, sp);
            let x = if right { s.base_r - v * sp } else { s.base_l + v * sp };
            if dragging || bg.drag_stopped() {
                painter.vline(x, s.top - 2.0 * sp..=s.bottom, Stroke::new(1.5, purple));
                let cm = if right { (s.base_r - s.page_x) / sp - v } else { (s.base_l - s.page_x) / sp + v } / crate::scoreset::SP_PER_CM;
                app.help_tag = Some(vec![(if right { "Right Staff Margin:" } else { "Left Staff Margin:" }.into(), format!("{cm:.2} cm"))]);
            }
            if bg.drag_stopped() {
                set_margin(app, s.b0, right, v);
            }
        }
        Grab::Bar { li, bar } => {
            let dy = pos.y - origin.y;
            let down = dy > 0.0;
            if dragging {
                // (the pointer: a hand with its thumb down while bars go down)
                ctx.set_cursor_icon(egui::CursorIcon::None);
                let icon = if down { crate::glyphs::ph::THUMBS_DOWN } else { crate::glyphs::ph::THUMBS_UP };
                let r = egui::Rect::from_center_size(pos + egui::vec2(0.0, 0.0), egui::vec2(20.0, 20.0));
                crate::glyphs::paint(&ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("layout-hand"))), r, icon, 20.0, Color32::from_rgb(0x20, 0x20, 0x20));
                if let Some(s) = systems.get(li) {
                    if let Some(k) = bar.checked_sub(s.b0).map(|k| k as usize).filter(|&k| k + 1 < s.xs.len()) {
                        painter.rect_stroke(egui::Rect::from_min_max(pos2(s.xs[k], s.top - 2.0 * sp), pos2(s.xs[k + 1], s.bottom)), 0.0, Stroke::new(1.5, purple), egui::StrokeKind::Inside);
                    }
                }
            }
            if bg.drag_stopped() && dy.abs() >= 2.0 * sp {
                let starts: Vec<u32> = systems.iter().map(|s| s.b0).collect();
                let alt = ctx.input(|i| i.modifiers.alt);
                move_bar(app, &starts, li, bar, down, alt);
            }
        }
    }
    if bg.drag_stopped() {
        ctx.data_mut(|d| d.insert_temp::<Option<Grab>>(grab_id(), None));
    }
}

/// Dragging a staff at its clef (`above_r`) changes the space above it in the score; the strip
/// under its bottom line (`below_r`, given for the bottom or a single staff only) the space
/// below. Both are the Staff Style window's Staff values, in half staff spaces (`sp` is the
/// score's staff space in pixels). One undo step per drag.
pub fn staff_space_drag(app: &mut App, ui: &egui::Ui, id: Id, above_r: egui::Rect, below_r: Option<egui::Rect>, def: &lg_core::staffstyle::StaffStyleDef, staff: usize, sp: f32) {
    let Some(sd) = def.staffs.get(staff) else { return };
    for (below, r) in [(false, Some(above_r)), (true, below_r)] {
        let Some(r) = r.filter(|r| r.is_positive()) else { continue };
        let resp = ui.interact(r, id.with(below), egui::Sense::drag());
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        if !(resp.dragged() || resp.drag_stopped()) {
            continue;
        }
        let (Some(a), Some(b)) = (ui.ctx().input(|i| i.pointer.press_origin()), ui.ctx().input(|i| i.pointer.interact_pos())) else { continue };
        let cur = if below { sd.below } else { sd.above };
        let now = space_after_drag(cur, b.y - a.y, sp);
        app.help_tag = Some(vec![(if below { "Space Below:" } else { "Space Above:" }.into(), format!("{now}"))]);
        if resp.drag_stopped() && now != cur {
            let name = def.name.clone();
            crate::scorestyle::edit(app, &name, if below { "Staff Style Space Below" } else { "Staff Style Space Above" }, |d| {
                if let Some(s) = d.staffs.get_mut(staff) {
                    if below {
                        s.below = now;
                    } else {
                        s.above = now;
                    }
                }
            });
        }
    }
}

/// A staff space value (half staff spaces) after a vertical drag of `dy` pixels.
pub fn space_after_drag(cur: i8, dy: f32, sp: f32) -> i8 {
    (cur as i32 + (dy / (sp / 2.0)).round() as i32).clamp(-20, 60) as i8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_widths_change_bars_per_line() {
        let w = [10.0; 8];
        let same = systems(&w, &|_| 35.0, 99, true, &|_| 0);
        assert_eq!(same.iter().map(|s| s.1).collect::<Vec<_>>(), vec![3, 3, 2]);
        // the first system's margin takes room: two bars; the rest reflow with the full width
        let narrow = systems(&w, &|k| if k == 0 { 25.0 } else { 35.0 }, 99, true, &|_| 0);
        assert_eq!(narrow.iter().map(|s| s.1).collect::<Vec<_>>(), vec![2, 3, 3]);
        // a manual line break wins over the width
        let manual = systems(&w, &|_| 35.0, 99, true, &|k| (k == 2) as i8);
        assert_eq!(manual[0].1, 2);
    }

    #[test]
    fn space_follows_the_drag() {
        assert_eq!(space_after_drag(0, 10.0, 10.0), 2);
        assert_eq!(space_after_drag(3, -20.0, 10.0), -1);
        assert_eq!(space_after_drag(0, -1000.0, 10.0), -20);
    }

    #[test]
    fn layout_gestures_edit_the_active_view() {
        let mut app = crate::tm::test_app();
        set_margin(&mut app, 4, false, 1.5);
        set_margin(&mut app, 4, true, -0.5);
        assert_eq!(app.project.as_ref().unwrap().score.margins_view().get(&4), Some(&(1.5, -0.5)));
        // double-click realign: both back to 0 removes the entry
        set_margin(&mut app, 4, false, 0.0);
        set_margin(&mut app, 4, true, 0.0);
        assert!(app.project.as_ref().unwrap().score.margins_view().is_empty());
        assert!(move_bar(&mut app, &[0, 4], 0, 3, true, false));
        assert_eq!(app.project.as_ref().unwrap().score.breaks_view().get(&3), Some(&lg_core::score::Break::Line));
        app.undo();
        assert!(app.project.as_ref().unwrap().score.breaks_view().is_empty());
        assert!(!move_bar(&mut app, &[0, 4], 0, 0, true, false));
    }
}
