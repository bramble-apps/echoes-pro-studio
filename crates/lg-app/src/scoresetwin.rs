//! The Score Sets window's instrument table gestures: the narrow left column's insert marks
//! (click, or drag down for several), bracket and bar line connections dragged vertically (their
//! bottom ends dragged up to shorten or remove them), a double-click below the last entry to add
//! one, click-and-hold on an entry or its instrument name for an instrument pop-up, and
//! cut / copy / paste of selected entries at the insert marks. Also the automatic score set the
//! Score Editor makes when it opens with several regions selected.

use crate::app::App;
use eframe::egui::{self, pos2, vec2, Color32, Id, Sense, Stroke};
use lg_core::score::{ScoreSet, SetEntry};

/// Which connection a column sets: 0 bracket, 1 bar lines at line starts only, 2 bar lines at
/// every bar.
pub const COLUMNS: [&str; 3] = ["Bracket", "Bar Line (starts)", "Bar Line (every bar)"];

fn get(e: &SetEntry, col: usize) -> bool {
    match col {
        0 => e.bracket,
        1 => e.barline_start,
        _ => e.barline,
    }
}

fn put(e: &mut SetEntry, col: usize, v: bool) {
    match col {
        0 => e.bracket = v,
        1 => e.barline_start = v,
        _ => e.barline = v,
    }
}

/// A vertical drag from row `start` to row `end` in a connection column. `flags[i]` says entry
/// `i` is joined to the one below it. A drag starting at a line's bottom end (the row where a run
/// stops) moves that end: upward it shortens the line, down to its top removes it, downward it
/// lengthens it; anywhere else it draws a new connection over the rows crossed.
pub fn drag_connect(flags: &mut [bool], start: usize, end: usize) {
    let n = flags.len();
    if n == 0 || start == end {
        return;
    }
    let (start, end) = (start.min(n - 1), end.min(n - 1));
    let bottom_end = start > 0 && flags[start - 1] && !flags[start];
    if bottom_end {
        if end < start {
            let mut top = start - 1;
            while top > 0 && flags[top - 1] {
                top -= 1;
            }
            for f in &mut flags[end.max(top)..start] {
                *f = false;
            }
        } else {
            for f in &mut flags[start..end] {
                *f = true;
            }
        }
    } else {
        let (lo, hi) = (start.min(end), start.max(end));
        for f in &mut flags[lo..hi] {
            *f = true;
        }
    }
    flags[n - 1] = false;
}

/// The entries at `rows` (ascending) removed from the set; returns them, and moves the insert
/// marks so they keep their places among the entries left.
pub fn cut(entries: &mut Vec<SetEntry>, rows: &[usize], marks: &mut [usize]) -> Vec<SetEntry> {
    let mut out = Vec::new();
    for &r in rows.iter().rev() {
        if r < entries.len() {
            out.push(entries.remove(r));
        }
    }
    out.reverse();
    for m in marks.iter_mut() {
        *m -= rows.iter().filter(|&&r| r < *m).count();
    }
    out
}

/// `clip` pasted above each insert mark (marks are entry positions, `entries.len()` = after the
/// last; none = at the end). Returns the rows the pasted entries now have.
pub fn paste(entries: &mut Vec<SetEntry>, marks: &[usize], clip: &[SetEntry]) -> Vec<usize> {
    let mut at: Vec<usize> = marks.iter().map(|&m| m.min(entries.len())).collect();
    if at.is_empty() {
        at.push(entries.len());
    }
    at.sort_unstable();
    at.dedup();
    let mut rows = Vec::new();
    for (j, &m) in at.iter().enumerate() {
        let base = m + j * clip.len();
        for (k, e) in clip.iter().enumerate() {
            entries.insert(base + k, e.clone());
            rows.push(base + k);
        }
    }
    rows
}

#[derive(Clone, Default)]
struct Win {
    marks: Vec<usize>,
    sel: Vec<usize>,
    drag: Option<(usize, usize)>,
    mark_drag: Option<usize>,
    hold: Option<(usize, egui::Pos2)>,
    hold_released: bool,
}

fn clip_id() -> Id {
    Id::new("score-sets-clipboard")
}

fn edit_set(app: &mut App, what: &str, k: usize, f: &mut dyn FnMut(&mut ScoreSet)) {
    app.checkpoint(what);
    if let Some(s) = app.project.as_mut().and_then(|p| p.score.sets.get_mut(k)) {
        f(s);
    }
    app.after_edit();
}

/// Draws the instrument table of score set `k` (its entries in `set`); `tracks`: id and name of
/// every instrument that can be added.
pub fn entries_table(app: &mut App, ui: &mut egui::Ui, k: usize, set: &ScoreSet, tracks: &[(u64, String)]) {
    let ctx = ui.ctx().clone();
    let id = Id::new(("score-sets-win", k));
    let mut w: Win = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    let n = set.entries.len();
    w.marks.retain(|&m| m <= n);
    w.sel.retain(|&r| r < n);
    let row_h = 22.0;
    let purple = Color32::from_rgb(0x90, 0x40, 0xd0);
    let ink = ui.visuals().text_color();
    let hover = ui.rect_contains_pointer(ui.max_rect());
    // Cut / Copy / Paste of the selected entries (select in the number column)
    let mut do_cut = false;
    let mut do_copy = false;
    let mut do_paste = false;
    ui.horizontal(|ui| {
        do_cut = ui.add_enabled(!w.sel.is_empty(), egui::Button::new("Cut")).clicked();
        do_copy = ui.add_enabled(!w.sel.is_empty(), egui::Button::new("Copy")).clicked();
        let has_clip = ctx.data(|d| d.get_temp::<Vec<SetEntry>>(clip_id())).is_some_and(|c| !c.is_empty());
        do_paste = ui.add_enabled(has_clip, egui::Button::new("Paste")).clicked();
        ui.label(egui::RichText::new("Click the left margin for an insert mark (drag for several); select in the # column").small().color(ui.visuals().weak_text_color()));
    });
    if hover {
        ui.input_mut(|i| {
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::X) {
                do_cut = !w.sel.is_empty();
            }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::C) {
                do_copy = !w.sel.is_empty();
            }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::V) {
                do_paste = true;
            }
        });
    }
    let mut rects: Vec<egui::Rect> = Vec::new();
    let mut conn_x = [0.0f32; 3];
    let mut changed: Option<(String, Vec<SetEntry>)> = None;
    let mut new_track: Option<(usize, u64)> = None;
    egui::Grid::new(("sets-grid", k)).num_columns(9).spacing(vec2(8.0, 0.0)).striped(true).show(ui, |ui| {
        for (c, h) in ["", "#", "Instrument", "Full Name", "Short Name"].iter().enumerate() {
            let _ = c;
            ui.label(egui::RichText::new(*h).strong());
        }
        for h in COLUMNS {
            ui.label(egui::RichText::new(h).strong());
        }
        ui.label("");
        ui.end_row();
        for (i, e) in set.entries.iter().enumerate() {
            // the narrow left column: insert marks
            let (mr, mresp) = {
                let (r, resp) = ui.allocate_exact_size(vec2(8.0, row_h), Sense::click_and_drag());
                (r, resp)
            };
            rects.push(mr);
            if w.marks.contains(&i) {
                ui.painter().hline(mr.x_range().expand(60.0), mr.min.y, Stroke::new(2.0, purple));
                ui.painter().rect_filled(mr, 0.0, purple.gamma_multiply(0.5));
            }
            if mresp.drag_started() {
                w.mark_drag = Some(i);
                w.marks = vec![i];
            } else if mresp.clicked() {
                w.marks = vec![i];
            }
            // the number: select
            let sel = w.sel.contains(&i);
            let nr = ui.add(egui::Button::selectable(sel, format!("{}", i + 1)).min_size(vec2(22.0, row_h - 4.0)));
            if nr.clicked() {
                let (shift, cmd) = ui.input(|i| (i.modifiers.shift, i.modifiers.command));
                if shift && !w.sel.is_empty() {
                    let a = *w.sel.iter().min().unwrap_or(&i);
                    let b = *w.sel.iter().max().unwrap_or(&i);
                    w.sel = (a.min(i)..=b.max(i)).collect();
                } else if cmd {
                    if sel {
                        w.sel.retain(|&r| r != i);
                    } else {
                        w.sel.push(i);
                    }
                } else {
                    w.sel = vec![i];
                }
            }
            // click-and-hold on the entry opens the instrument pop-up
            hold_check(ui, &nr, i, &mut w);
            let tname = tracks.iter().find(|t| t.0 == e.track).map_or("(deleted)".to_string(), |t| t.1.clone());
            let lr = ui.add(egui::Label::new(&tname).sense(Sense::click_and_drag()));
            hold_check(ui, &lr, i, &mut w);
            let mut full = e.full.clone();
            if ui.add(egui::TextEdit::singleline(&mut full).hint_text(&tname).desired_width(100.0)).lost_focus() && full != e.full {
                let mut v = set.entries.clone();
                v[i].full = full;
                changed = Some(("Full Name".into(), v));
            }
            let mut short = e.short.clone();
            if ui.add(egui::TextEdit::singleline(&mut short).hint_text(crate::scoreset::short_name(&tname)).desired_width(60.0)).lost_focus() && short != e.short {
                let mut v = set.entries.clone();
                v[i].short = short;
                changed = Some(("Short Name".into(), v));
            }
            // the connection columns: a vertical line to the entry below
            for col in 0..3 {
                let (r, resp) = ui.allocate_exact_size(vec2(60.0, row_h), Sense::click_and_drag());
                conn_x[col] = r.center().x;
                let joined = get(e, col);
                let above = i > 0 && get(&set.entries[i - 1], col);
                let c = r.center();
                let stroke = Stroke::new(2.0, if resp.hovered() { purple } else { ink });
                if joined {
                    ui.painter().line_segment([c, pos2(c.x, r.max.y + 2.0)], stroke);
                }
                if above {
                    ui.painter().line_segment([pos2(c.x, r.min.y - 2.0), c], stroke);
                }
                if joined != above {
                    ui.painter().circle_filled(c, 3.0, stroke.color);
                }
                if resp.drag_started() {
                    w.drag = Some((col, i));
                } else if resp.clicked() {
                    // (a click toggles the join with the next entry)
                    let mut v = set.entries.clone();
                    put(&mut v[i], col, !joined);
                    changed = Some((COLUMNS[col].to_string(), v));
                }
            }
            ui.horizontal(|ui| {
                if ui.small_button("✕").on_hover_text("Leave out of the set").clicked() {
                    let mut v = set.entries.clone();
                    v.remove(i);
                    changed = Some(("Remove Instrument".into(), v));
                }
            });
            ui.end_row();
        }
    });
    // the area below the last entry: a click puts the insert mark there, a double-click adds an entry
    let (below, bresp) = ui.allocate_exact_size(vec2(ui.available_width().max(200.0), 36.0), Sense::click());
    if w.marks.contains(&n) {
        ui.painter().hline(below.x_range(), below.min.y, Stroke::new(2.0, purple));
    }
    if bresp.double_clicked() {
        let free = tracks.iter().find(|t| set.entry(t.0).is_none()).or(tracks.first()).map(|t| t.0);
        if let Some(t) = free {
            let mut v = set.entries.clone();
            v.push(SetEntry { track: t, ..Default::default() });
            changed = Some(("Add Instrument".into(), v));
        }
    } else if bresp.clicked() {
        w.marks = vec![n];
    }
    // rows under the pointer
    let row_at = |y: f32| -> usize { rects.iter().position(|r| y < r.max.y + 2.0).unwrap_or(n.saturating_sub(1)) };
    let pointer = ctx.input(|i| i.pointer.interact_pos());
    if let (Some(start), Some(p)) = (w.mark_drag, pointer) {
        let cur = row_at(p.y);
        w.marks = (start.min(cur)..=start.max(cur)).collect();
    }
    if let (Some((col, start)), Some(p)) = (w.drag, pointer) {
        ui.painter().line_segment([pos2(conn_x[col], rects.get(start).map_or(p.y, |r| r.center().y)), pos2(conn_x[col], p.y)], Stroke::new(2.0, purple));
    }
    if ctx.input(|i| i.pointer.any_released()) {
        w.mark_drag = None;
        if let (Some((col, start)), Some(p)) = (w.drag.take(), pointer) {
            let end = row_at(p.y);
            let mut flags: Vec<bool> = set.entries.iter().map(|e| get(e, col)).collect();
            let before = flags.clone();
            drag_connect(&mut flags, start, end);
            if flags != before {
                let mut v = set.entries.clone();
                for (e, f) in v.iter_mut().zip(&flags) {
                    put(e, col, *f);
                }
                changed = Some((COLUMNS[col].to_string(), v));
            }
        }
    }
    // the instrument pop-up
    if let Some((row, pos)) = w.hold {
        if !ctx.input(|i| i.pointer.primary_down()) {
            w.hold_released = true;
        }
        let mut close = false;
        let area = egui::Area::new(Id::new("ss-hold-popup")).order(egui::Order::Foreground).fixed_pos(pos).show(&ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(egui::RichText::new("Instrument").small());
                for (tid, name) in tracks {
                    if ui.selectable_label(set.entries.get(row).is_some_and(|e| e.track == *tid), name).clicked() {
                        new_track = Some((row, *tid));
                        close = true;
                    }
                }
            });
        });
        if w.hold_released && ctx.input(|i| i.pointer.any_pressed()) && !ctx.input(|i| i.pointer.interact_pos().is_some_and(|p| area.response.rect.contains(p))) {
            close = true;
        }
        if close {
            w.hold = None;
        }
    }
    if let Some((row, tid)) = new_track {
        let mut v = set.entries.clone();
        if let Some(e) = v.get_mut(row) {
            e.track = tid;
        }
        changed = Some(("Change Instrument".into(), v));
    }
    // cut / copy / paste
    if do_cut || do_copy {
        let mut rows = w.sel.clone();
        rows.sort_unstable();
        let clip: Vec<SetEntry> = rows.iter().filter_map(|&r| set.entries.get(r).cloned()).collect();
        ctx.data_mut(|d| d.insert_temp(clip_id(), clip));
        if do_cut {
            let mut v = set.entries.clone();
            cut(&mut v, &rows, &mut w.marks);
            w.sel.clear();
            changed = Some(("Cut Instruments".into(), v));
        }
    }
    if do_paste {
        let clip = ctx.data(|d| d.get_temp::<Vec<SetEntry>>(clip_id())).unwrap_or_default();
        if !clip.is_empty() {
            let mut v = changed.take().map_or_else(|| set.entries.clone(), |c| c.1);
            w.sel = paste(&mut v, &w.marks, &clip);
            w.marks.clear();
            changed = Some(("Paste Instruments".into(), v));
        }
    }
    if let Some((what, v)) = changed {
        edit_set(app, &what, k, &mut |s| s.entries = v.clone());
    }
    ctx.data_mut(|d| d.insert_temp(id, w));
}

/// Click-and-hold on `resp`: after 0.45 s without moving, the instrument pop-up for `row`.
fn hold_check(ui: &egui::Ui, resp: &egui::Response, row: usize, w: &mut Win) {
    if !resp.is_pointer_button_down_on() {
        return;
    }
    let held = ui.input(|i| i.pointer.press_start_time().is_some_and(|t0| i.time - t0 > 0.45) && !i.pointer.is_decidedly_dragging());
    if held && w.hold.is_none() {
        w.hold = ui.input(|i| i.pointer.interact_pos()).map(|p| (row, p));
        w.hold_released = false;
    } else if w.hold.is_none() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
    }
}

/// Opening the Score Editor with regions of several instruments selected makes a score set of
/// those instruments (one that already holds exactly them is shown instead). Returns its index
/// when the set to show changed. `ids`: the selected instruments' track ids in track order.
pub fn auto_set(app: &mut App, ids: &[u64]) -> Option<usize> {
    if ids.len() < 2 {
        return None;
    }
    let p = app.project.as_ref()?;
    let same = |s: &ScoreSet| s.entries.len() == ids.len() && ids.iter().all(|i| s.entry(*i).is_some());
    if let Some(k) = p.score.sets.iter().position(same) {
        return Some(k);
    }
    let name = format!("Score Set {}", p.score.sets.len() + 1);
    Some(crate::scoreinsp::new_set(app, &name, ids))
}

/// A click on the upper end of a bar line in the Score: the bar lines of set `k`'s instrument
/// `track` (the staff above) join the next instrument; again, they stop (undoable).
pub fn toggle_barline(app: &mut App, k: usize, track: u64) {
    app.checkpoint("Connect Bar Lines");
    if let Some(e) = app.project.as_mut().and_then(|p| p.score.sets.get_mut(k)).and_then(|s| s.entries.iter_mut().find(|e| e.track == track)) {
        e.barline = !e.barline;
    }
    app.after_edit();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(t: u64) -> SetEntry {
        SetEntry { track: t, ..Default::default() }
    }

    #[test]
    fn dragging_connections() {
        let mut f = vec![false; 5];
        // a new connection over rows 1..3 joins 1-2 and 2-3
        drag_connect(&mut f, 1, 3);
        assert_eq!(f, vec![false, true, true, false, false]);
        // dragging the bottom end (row 3) up one row shortens it
        drag_connect(&mut f, 3, 2);
        assert_eq!(f, vec![false, true, false, false, false]);
        // up past the top removes it
        drag_connect(&mut f, 2, 0);
        assert_eq!(f, vec![false; 5]);
        // downward from the bottom end lengthens it; the last entry has nothing below
        let mut f = vec![false, true, false, false];
        drag_connect(&mut f, 2, 9);
        assert_eq!(f, vec![false, true, true, false]);
    }

    #[test]
    fn cut_and_paste_reorders_at_the_insert_mark() {
        let mut v: Vec<SetEntry> = (1..=4).map(e).collect();
        // move entry 4 above entry 2 (mark at row 1)
        let mut marks = vec![1usize];
        let clip = cut(&mut v, &[3], &mut marks);
        assert_eq!(marks, vec![1]);
        let rows = paste(&mut v, &marks, &clip);
        assert_eq!(v.iter().map(|x| x.track).collect::<Vec<_>>(), vec![1, 4, 2, 3]);
        assert_eq!(rows, vec![1]);
        // cutting rows above the mark shifts it; several marks paste several copies
        let mut marks = vec![3usize];
        let clip = cut(&mut v, &[0], &mut marks);
        assert_eq!(marks, vec![2]);
        let rows = paste(&mut v, &[0, 3], &clip);
        assert_eq!(v.iter().map(|x| x.track).collect::<Vec<_>>(), vec![1, 4, 2, 3, 1]);
        assert_eq!(rows, vec![0, 4]);
        // no mark: at the end
        paste(&mut v, &[], &clip);
        assert_eq!(v.len(), 6);
    }

    #[test]
    fn bar_line_top_click_toggles() {
        let mut app = crate::tm::test_app();
        let Some(id) = app.project.as_ref().and_then(|p| p.tracks.first()).map(|t| t.extra.id) else { return };
        let k = crate::scoreinsp::new_set(&mut app, "S", &[id]);
        toggle_barline(&mut app, k, id);
        assert!(app.project.as_ref().unwrap().score.sets[k].entries[0].barline);
        toggle_barline(&mut app, k, id);
        assert!(!app.project.as_ref().unwrap().score.sets[k].entries[0].barline);
    }

    #[test]
    fn opening_with_several_regions_makes_a_set() {
        let mut app = crate::tm::test_app();
        let ids: Vec<u64> = app.project.as_ref().unwrap().tracks.iter().take(2).map(|t| t.extra.id).collect();
        if ids.len() < 2 {
            return;
        }
        assert_eq!(auto_set(&mut app, &ids[..1]), None);
        let k = auto_set(&mut app, &ids).unwrap();
        assert_eq!(app.project.as_ref().unwrap().score.sets[k].entries.len(), 2);
        // the same instruments again: no second set
        assert_eq!(auto_set(&mut app, &ids), Some(k));
        assert_eq!(app.project.as_ref().unwrap().score.sets.len(), k + 1);
    }
}
