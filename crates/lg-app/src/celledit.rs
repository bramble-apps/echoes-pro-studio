//! The Cell Editor (Logic Pro 13: the editor below the Live Loops grid while a cell is selected:
//! E, the Editors button, View ▸ Show Editor, or a double-click on the cell). Its ruler shows
//! the cell's start marker, its loop (the yellow cycle area: loop start and end) and its end
//! marker, each dragged to change it (the middle of the loop moves the whole loop; a click in it
//! turns looping off or on); the ruler's shortcut menu has Set Start Position Here, Set Loop Start
//! Here and Set Loop End Here. Below: a MIDI cell's notes (drag to move, double-click to add or
//! remove) or an audio cell's waveform.
//!
//! The Cell inspector (cellinsp.rs) shows the same values as numbers; both edit the same cell.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use egui::{pos2, vec2, Align2, Color32, CursorIcon, Rect, Sense, Stroke};
use lg_core::events::Note;

use crate::app::App;
use crate::liveloops::Cell;
use crate::look;

/// The commands this file runs (build.rs and tool/checklist.py read the list).
pub const COMMANDS: &[&str] = &[
    "Move Locators Forward by Cycle Length / Loop Forward by Loop Length",
    "Move Locators Backwards by Cycle Length / Loop Backwards by Loop Length",
    "Double Cycle/Loop Length",
    "Halve Cycle/Loop Length",
    "Set Start Position Here",
    "Set Loop Start Here",
    "Set Loop End Here",
];

/// The Cell Editor's edit level for an audio cell: the region (the waveform), or Edit ▸ Edit
/// Smart Tempo / Edit Transients; the Display Level button goes back to the region.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Level {
    #[default]
    Region,
    SmartTempo,
    Transients,
}

fn level_id() -> egui::Id {
    egui::Id::new("cell-editor-level")
}

pub fn level(app: &App) -> Level {
    app.ctx.data(|d| d.get_temp(level_id())).unwrap_or_default()
}

pub fn set_level(app: &App, l: Level) {
    app.ctx.data_mut(|d| d.insert_temp(level_id(), l));
}

/// The menu bar's Edit menu items (audio cells), the level each one opens.
pub const EDIT_MENU: [(&str, Level); 2] = [("Edit Smart Tempo", Level::SmartTempo), ("Edit Transients", Level::Transients)];

/// Runs the Cell Editor's Edit menu and Display Level button for the shown audio cell.
pub fn level_command(app: &mut App, name: &str) -> bool {
    let audio = current(app).and_then(|k| app.live_loops.cells.get(&k)).is_some_and(|c| c.audio.is_some());
    match name {
        "Display Level" if level(app) != Level::Region => set_level(app, Level::Region),
        _ => match EDIT_MENU.iter().find(|m| m.0 == name) {
            Some(&(_, l)) if audio => set_level(app, if level(app) == l { Level::Region } else { l }),
            _ => return false,
        },
    }
    true
}

/// The beats of an audio cell's file at its tempo (frames at the engine rate), up to `frames`.
pub fn beat_frames(tempo: f64, frames: usize) -> Vec<usize> {
    if tempo <= 0.0 {
        return Vec::new();
    }
    let per = crate::audio::rate() as f64 * 60.0 / tempo;
    (0..).map(|k| (k as f64 * per) as usize).take_while(|&f| f < frames).collect()
}

/// Editing transient markers: a click adds one at `at`; on an existing marker (within `tol`
/// frames) a double-click removes it. Kept sorted.
pub fn edit_marker(list: &mut Vec<u32>, at: u32, tol: u32, remove: bool) -> bool {
    if let Some(i) = list.iter().position(|&m| m.abs_diff(at) <= tol) {
        if remove {
            list.remove(i);
            return true;
        }
        return false;
    }
    if remove {
        return false;
    }
    let i = list.partition_point(|&m| m < at);
    list.insert(i, at);
    true
}

const RULER_H: f32 = 26.0;
const HEAD_H: f32 = 40.0;
const KEYS_W: f32 = 54.0;
const SNAP: u32 = 240;

/// The cell the editor shows: the selected cell (the first of several).
pub fn current(app: &App) -> Option<(usize, usize)> {
    if !crate::cellinsp::active(app) {
        return None;
    }
    app.live_loops.selected.iter().copied().find(|k| app.live_loops.cells.contains_key(k))
}

pub fn active(app: &App) -> bool {
    app.bottom == crate::app::Bottom::PianoRoll && current(app).is_some()
}

/// Ruler markers (also the values the drags change).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    Start,
    LoopStart,
    LoopEnd,
    End,
    LoopMove,
}

/// A marker set to `at` (cell ticks); the others kept consistent.
pub fn set_marker(c: &mut Cell, m: Marker, at: u32) {
    let len = c.length.max(1);
    match m {
        Marker::Start => c.start = Some(at.min(len - 1)).filter(|s| *s != c.loop_start),
        Marker::LoopStart => {
            let end = c.loop_end();
            let s = at.min(end.saturating_sub(1)).min(len - 1);
            c.loop_start = s;
            c.loop_len = Some(end - s).filter(|l| s + l != len);
        }
        Marker::LoopEnd => {
            let e = at.clamp(c.loop_start + 1, len);
            c.loop_len = Some(e - c.loop_start).filter(|_| e != len);
        }
        Marker::End => crate::cellinsp::set_length(c, at.max(1)),
        Marker::LoopMove => {
            let l = c.loop_len();
            let s = at.min(len.saturating_sub(l));
            let start = c.start;
            c.loop_start = s;
            c.loop_len = Some(l).filter(|l| s + l != len);
            c.start = start;
        }
    }
}

/// Moves the loop by its length forward (true) or back; it stays inside the cell.
pub fn move_loop(c: &mut Cell, forward: bool) -> bool {
    let l = c.loop_len();
    let s = if forward { c.loop_start + l } else { c.loop_start.saturating_sub(l) };
    if s + l > c.length || (!forward && c.loop_start == 0) {
        return false;
    }
    let start = c.start;
    c.loop_start = s;
    c.loop_len = Some(l).filter(|l| s + l != c.length);
    c.start = start;
    true
}

/// The editor's loop commands (when the Cell Editor shows a cell).
pub fn command(app: &mut App, name: &str) -> bool {
    let Some(k) = current(app).filter(|_| active(app)) else { return false };
    if level_command(app, name) {
        return true;
    }
    let Some(mut c) = app.live_loops.cells.get(&k).cloned() else { return false };
    let ok = match name {
        "Move Locators Forward by Cycle Length / Loop Forward by Loop Length" => move_loop(&mut c, true),
        "Move Locators Backwards by Cycle Length / Loop Backwards by Loop Length" => move_loop(&mut c, false),
        "Double Cycle/Loop Length" => {
            let l = (c.loop_len() * 2).min(c.length - c.loop_start);
            let at = c.loop_start + l;
            set_marker(&mut c, Marker::LoopEnd, at);
            true
        }
        "Halve Cycle/Loop Length" => {
            let at = c.loop_start + (c.loop_len() / 2).max(1);
            set_marker(&mut c, Marker::LoopEnd, at);
            true
        }
        _ => return false,
    };
    if ok && app.live_loops.cells.get(&k) != Some(&c) {
        crate::cellinsp::checkpoint(app, name);
        app.live_loops.cells.insert(k, c);
    }
    true
}

pub fn show(app: &mut App, ui: &mut egui::Ui, area: Rect) {
    let Some(key) = current(app) else { return };
    if crate::cellkinds::show(app, ui, area, key) {
        return;
    }
    let Some(cell) = app.live_loops.cells.get(&key).cloned() else { return };
    let p = ui.painter_at(area);
    p.rect_filled(area, 0.0, look::header_bg());
    p.hline(area.x_range(), area.min.y, Stroke::new(1.0, look::line()));
    let id = ui.scope_id().with(("cell-editor", key));
    // header: the cell's name and its kind
    let head = Rect::from_min_size(area.min, vec2(area.width(), HEAD_H));
    let track_name = app.project.as_ref().and_then(|p| p.tracks.get(key.0)).map(|t| t.name.clone()).unwrap_or_default();
    let name = if cell.name.is_empty() { track_name.clone() } else { cell.name.clone() };
    p.text(pos2(head.min.x + 14.0, head.center().y - 7.0), Align2::LEFT_CENTER, &name, look::semibold(13.0), look::text());
    let kind = if cell.audio.is_some() { "Audio Cell" } else { "MIDI Cell" };
    p.text(pos2(head.min.x + 14.0, head.center().y + 8.0), Align2::LEFT_CENTER, format!("{kind} · {track_name}"), look::regular(11.0), look::text_dim());
    p.hline(head.x_range(), head.max.y, Stroke::new(1.0, look::line()));
    let lvl = if cell.audio.is_some() { level(app) } else { Level::Region };
    if cell.audio.is_some() {
        header_level(app, ui, head, key, &cell, lvl);
    }
    header_auto(app, ui, head, &cell);
    // the time axis: the whole cell (a little more) across the width
    let body = Rect::from_min_max(pos2(area.min.x + KEYS_W, head.max.y + RULER_H), area.max);
    let ruler = Rect::from_min_max(pos2(body.min.x, head.max.y), pos2(body.max.x, body.min.y));
    let bar = app.bar_ticks().max(1);
    let span = (cell.length.max(cell.notes.iter().map(|n| n.pos + n.len).max().unwrap_or(0)).div_ceil(bar) * bar + bar).max(bar * 2);
    // (the scale holds still while a marker is dragged)
    let span_id = id.with("span");
    let span = if app.live_loops.marker_drag.is_some() { ui.data(|d| d.get_temp(span_id)).unwrap_or(span) } else {
        ui.data_mut(|d| d.insert_temp(span_id, span));
        span
    };
    let px = (body.width() - 12.0).max(50.0) / span as f32;
    let x_of = |t: u32| body.min.x + 6.0 + t as f32 * px;
    let t_of = |x: f32| (((x - body.min.x - 6.0) / px).max(0.0) as u32 + SNAP / 2) / SNAP * SNAP;
    // ruler
    p.rect_filled(ruler, 0.0, look::pane_bg());
    p.hline(ruler.x_range(), ruler.max.y, Stroke::new(1.0, look::line()));
    // the loop: the cycle area in the track's colour (light), as Logic's Cell Editor ruler
    let (ls, le) = (cell.loop_start, cell.loop_end());
    let band = Rect::from_min_max(pos2(x_of(ls), ruler.min.y + 3.0), pos2(x_of(le), ruler.max.y - 3.0));
    let tcol = crate::liveloops::track_color(app, key.0);
    p.rect_filled(band, 2.0, if cell.looped { look::mix(tcol, Color32::WHITE, 0.45) } else { Color32::from_gray(0x5a) });
    let mut b = 0;
    while b <= span {
        let x = x_of(b);
        let inside = cell.looped && band.x_range().contains(x + 3.0);
        p.vline(x, (ruler.max.y - 8.0)..=ruler.max.y, Stroke::new(1.0, if inside { Color32::from_gray(0x30) } else { look::text_dim() }));
        p.text(pos2(x + 3.0, ruler.center().y), Align2::LEFT_CENTER, format!("{}", b / bar + 1), look::regular(11.0), if inside { Color32::from_gray(0x20) } else { look::text_dim() });
        b += bar;
    }
    // markers: start (a flag), end (a line with a handle)
    let start_x = x_of(cell.start_pos());
    p.add(egui::Shape::convex_polygon(vec![pos2(start_x, ruler.min.y + 2.0), pos2(start_x + 9.0, ruler.min.y + 7.0), pos2(start_x, ruler.min.y + 12.0)], look::accent(), Stroke::NONE));
    p.vline(start_x, ruler.min.y + 2.0..=area.max.y, Stroke::new(1.0, look::accent().gamma_multiply(0.7)));
    let end_x = x_of(cell.length);
    p.rect_filled(Rect::from_min_size(pos2(end_x - 4.0, ruler.min.y + 2.0), vec2(8.0, 10.0)), 2.0, Color32::from_gray(0xd0));
    p.vline(end_x, ruler.min.y + 2.0..=area.max.y, Stroke::new(1.0, Color32::from_gray(0xd0)));
    // ruler interaction: which marker is under the pointer
    let resp = ui.interact(ruler, id.with("ruler"), Sense::click_and_drag());
    let hit = |x: f32, y: f32| -> Option<Marker> {
        let near = |a: f32| (x - a).abs() <= 5.0;
        if y < ruler.min.y + 13.0 {
            if near(start_x) || (x >= start_x && x <= start_x + 9.0) {
                return Some(Marker::Start);
            }
            if near(end_x) {
                return Some(Marker::End);
            }
        }
        if near(band.min.x) {
            Some(Marker::LoopStart)
        } else if near(band.max.x) {
            Some(Marker::LoopEnd)
        } else if band.x_range().contains(x) {
            Some(Marker::LoopMove)
        } else {
            None
        }
    };
    if let Some(h) = resp.hover_pos() {
        match hit(h.x, h.y) {
            Some(Marker::LoopMove) => ui.ctx().set_cursor_icon(CursorIcon::Grab),
            Some(_) => ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal),
            None => {}
        }
    }
    if resp.drag_started() {
        // (where the press began: the drag starts a few points later)
        if let Some(pp) = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()) {
            if let Some(m) = hit(pp.x, pp.y) {
                crate::cellinsp::checkpoint(app, "Change Cell Loop");
                let grab = if m == Marker::LoopMove { t_of(pp.x).saturating_sub(ls) } else { 0 };
                app.live_loops.marker_drag = Some((m as u8, key));
                ui.data_mut(|d| d.insert_temp(id.with("grab"), grab));
            }
        }
    }
    if resp.dragged() {
        if let (Some((m, k)), Some(pp)) = (app.live_loops.marker_drag, resp.interact_pointer_pos()) {
            let m = [Marker::Start, Marker::LoopStart, Marker::LoopEnd, Marker::End, Marker::LoopMove][m as usize];
            let grab: u32 = ui.data(|d| d.get_temp(id.with("grab"))).unwrap_or(0);
            if m == Marker::LoopMove {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            }
            if let Some(c) = app.live_loops.cells.get_mut(&k) {
                set_marker(c, m, t_of(pp.x).saturating_sub(grab));
            }
        }
    }
    if resp.drag_stopped() {
        app.live_loops.marker_drag = None;
    }
    if resp.clicked() {
        // a click in the cycle area turns looping off (and on again)
        if resp.interact_pointer_pos().is_some_and(|pp| hit(pp.x, pp.y) == Some(Marker::LoopMove)) {
            crate::cellinsp::checkpoint(app, "Loop Cell");
            if let Some(c) = app.live_loops.cells.get_mut(&key) {
                c.looped = !c.looped;
            }
        }
    }
    let menu_at = id.with("menu-at");
    if resp.secondary_clicked() {
        if let Some(pp) = resp.interact_pointer_pos() {
            ui.data_mut(|d| d.insert_temp(menu_at, t_of(pp.x)));
        }
    }
    resp.context_menu_fit(|ui| {
        let at: u32 = ui.data(|d| d.get_temp(menu_at)).unwrap_or(0);
        for (label, m) in [("Set Start Position Here", Marker::Start), ("Set Loop Start Here", Marker::LoopStart), ("Set Loop End Here", Marker::LoopEnd)] {
            if ui.button(label).clicked() {
                crate::cellinsp::checkpoint(app, label);
                if let Some(c) = app.live_loops.cells.get_mut(&key) {
                    set_marker(c, m, at);
                }
                ui.close();
            }
        }
    });
    // the body
    let bp = ui.painter_at(Rect::from_min_max(pos2(area.min.x, body.min.y), area.max));
    bp.rect_filled(body, 0.0, look::lane_bg());
    // the parts outside the loop dimmed
    for r in [Rect::from_min_max(body.min, pos2(x_of(ls), body.max.y)), Rect::from_min_max(pos2(x_of(le), body.min.y), body.max)] {
        bp.rect_filled(r, 0.0, Color32::from_black_alpha(50));
    }
    b = 0;
    while b <= span {
        bp.vline(x_of(b), body.y_range(), Stroke::new(1.0, look::grid_line()));
        b += bar;
    }
    let col = crate::liveloops::track_color(app, key.0);
    if let Some(path) = cell.audio.clone() {
        if cell.parts.iter().any(|p| p.audio.is_some()) {
            // several regions: each one's waveform at its place
            for part in &cell.parts {
                let Some(pf) = part.audio.clone() else { continue };
                let pb = Rect::from_min_max(pos2(body.min.x + part.start as f32 * px, body.min.y), body.max);
                let pc = Cell { audio: Some(pf.clone()), length: part.length.max(1), parts: Vec::new(), ..cell.clone() };
                audio_body(app, &bp, pb, &pf, &pc, px, col);
            }
        } else {
            audio_body(app, &bp, body, &path, &cell, px, col);
        }
        if lvl != Level::Region {
            level_body(app, ui, &bp, body, key, &path, &cell, px, lvl);
        }
    } else {
        notes_body(app, ui, &bp, area, body, key, &cell, px, col);
    }
    if !cell.parts.is_empty() {
        parts_ui(app, ui, &bp, body, key, &cell, px);
    }
    if auto_view(app).0 {
        auto_lane(app, ui, &bp, body, key, &cell, px);
    }
}

fn part_id() -> egui::Id {
    egui::Id::new("cell-editor-part")
}

/// The region selected in a cell holding several (cellparts.rs): what the Cell Editor's
/// automation lane edits.
pub fn selected_part(app: &App, cell: &Cell) -> Option<usize> {
    app.ctx.data(|d| d.get_temp::<Option<usize>>(part_id())).flatten().filter(|&i| i < cell.parts.len())
}

pub fn select_part(app: &App, i: Option<usize>) {
    app.ctx.data_mut(|d| d.insert_temp(part_id(), i));
}

/// A cell's regions: their borders and names over the body; a click on a region's name strip
/// (on an audio cell: anywhere on its waveform) selects it for editing.
#[allow(clippy::too_many_arguments)]
fn parts_ui(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, body: Rect, key: (usize, usize), cell: &Cell, px: f32) {
    let sel = selected_part(app, cell);
    let x_of = |t: u32| body.min.x + 6.0 + t as f32 * px;
    for (i, part) in cell.parts.iter().enumerate() {
        let r = Rect::from_min_max(pos2(x_of(part.start), body.min.y + 1.0), pos2(x_of(part.end()), body.max.y - 1.0));
        let on = sel == Some(i);
        p.rect_stroke(r, 3.0, Stroke::new(if on { 2.0 } else { 1.0 }, if on { Color32::WHITE } else { Color32::from_white_alpha(90) }), egui::StrokeKind::Inside);
        let strip = Rect::from_min_size(r.min, vec2(r.width(), 15.0));
        p.rect_filled(strip, 3.0, Color32::from_black_alpha(if on { 150 } else { 90 }));
        p.with_clip_rect(strip).text(strip.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, &part.name, look::semibold(10.0), Color32::WHITE);
    }
    let audio = cell.audio.is_some();
    let hit_area = if audio { Rect::from_min_max(body.min, pos2(body.max.x, body.max.y - if auto_view(app).0 { 70.0 } else { 0.0 })) } else { Rect::from_min_size(body.min, vec2(body.width(), 16.0)) };
    let r = ui.interact(hit_area, ui.scope_id().with(("cell-parts", key)), Sense::click());
    if let (true, Some(pp)) = (r.clicked(), r.interact_pointer_pos()) {
        let t = ((pp.x - body.min.x - 6.0) / px).max(0.0) as u32;
        select_part(app, crate::cellparts::at(&cell.parts, t));
    }
}

fn auto_id() -> egui::Id {
    egui::Id::new("cell-editor-automation")
}

/// The Cell Editor's automation display: shown, and the parameter (cellauto::PARAMS).
pub fn auto_view(app: &App) -> (bool, usize) {
    app.ctx.data(|d| d.get_temp(auto_id())).unwrap_or((false, 0))
}

pub fn set_auto_view(app: &App, v: (bool, usize)) {
    app.ctx.data_mut(|d| d.insert_temp(auto_id(), v));
}

/// The menu bar's Show/Hide Automation button, the Automation pop-up and the Automation/MIDI
/// Cycle Through button.
fn header_auto(app: &mut App, ui: &mut egui::Ui, head: Rect, cell: &Cell) {
    let (on, param) = auto_view(app);
    let b = Rect::from_min_size(pos2(head.min.x + 230.0, head.center().y - 11.0), vec2(28.0, 22.0));
    let r = ui.interact(b, ui.scope_id().with("cell-auto-btn"), Sense::click()).on_hover_text("Show/Hide Automation");
    ui.painter().rect_filled(b, 5.0, if on { look::accent() } else if r.hovered() { look::button_on() } else { look::group_bg() });
    crate::glyphs::paint(ui.painter(), b, crate::glyphs::ph::WAVE_SINE, 14.0, look::text());
    if r.clicked() {
        set_auto_view(app, (!on, param));
    }
    if !on {
        return;
    }
    let pr = Rect::from_min_size(pos2(b.max.x + 6.0, b.min.y), vec2(150.0, 22.0));
    let mut p = param;
    ui.scope_builder(egui::UiBuilder::new().max_rect(pr), |ui| {
        egui::ComboBox::from_id_salt("cell-auto-param").width(134.0).selected_text(crate::cellauto::param_name(p)).show_ui(ui, |ui| {
            // (Volume, Pan, then the cell's MIDI controllers)
            for k in crate::cellauto::params(&cell.events) {
                ui.selectable_value(&mut p, k, crate::cellauto::param_name(k));
            }
        });
    });
    let cb = Rect::from_min_size(pos2(pr.max.x + 6.0, b.min.y), vec2(28.0, 22.0));
    let cr = ui.interact(cb, ui.scope_id().with("cell-auto-cycle"), Sense::click()).on_hover_text("Automation/MIDI Cycle Through");
    ui.painter().rect_filled(cb, 5.0, if cr.hovered() { look::button_on() } else { look::group_bg() });
    crate::glyphs::paint(ui.painter(), cb, crate::glyphs::ph::ARROWS_CLOCKWISE, 13.0, look::text());
    if cr.clicked() {
        p = crate::cellauto::cycle_all(&cell.auto, &cell.events, p);
    }
    if p != param {
        set_auto_view(app, (on, p));
    }
}

/// The automation lane over the body's lower part: the curve and its points; a click adds a
/// point (on one: sets it), a double-click on one removes it. One undo step each.
#[allow(clippy::too_many_arguments)]
fn auto_lane(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, body: Rect, key: (usize, usize), cell: &Cell, px: f32) {
    let (_, param) = auto_view(app);
    let lane = Rect::from_min_max(pos2(body.min.x, body.max.y - 70.0), body.max);
    p.rect_filled(lane, 0.0, Color32::from_black_alpha(110));
    p.hline(lane.x_range(), lane.min.y, Stroke::new(1.0, look::line()));
    p.text(lane.min + vec2(6.0, 4.0), Align2::LEFT_TOP, crate::cellauto::param_name(param), look::regular(10.5), look::text_dim());
    let x_of = |t: u32| body.min.x + 6.0 + t as f32 * px;
    let y_of = |v: f32| lane.max.y - 4.0 - v * (lane.height() - 8.0);
    // (a region of several selected: its own curve, shown at its place)
    let part = selected_part(app, cell);
    let off = part.map_or(0, |i| cell.parts[i].start);
    // (a MIDI controller lane: the cell's MIDI data, the whole cell)
    let cc = (param >= 2).then(|| (param - 2) as u8);
    let (part, off) = if cc.is_some() { (None, 0) } else { (part, off) };
    let pts: Vec<(u32, f32)> = match (cc, part) {
        (Some(n), _) => crate::cellauto::cc_lane(&cell.events, n),
        (None, Some(i)) => cell.parts[i].auto.lane(param).iter().map(|&(t, v)| (t + off, v)).collect(),
        (None, None) => cell.auto.lane(param).clone(),
    };
    let col = Color32::from_rgb(0xf0, 0xc0, 0x3a);
    for w in pts.windows(2) {
        p.line_segment([pos2(x_of(w[0].0), y_of(w[0].1)), pos2(x_of(w[1].0), y_of(w[1].1))], Stroke::new(1.5, col));
    }
    for &(t, v) in &pts {
        p.circle_filled(pos2(x_of(t), y_of(v)), 3.5, col);
    }
    let r = ui.interact(lane, ui.scope_id().with(("cell-auto-lane", key)), Sense::click());
    if let (Some(pp), true) = (r.interact_pointer_pos(), r.clicked() || r.double_clicked()) {
        let at = ((pp.x - body.min.x - 6.0) / px).max(0.0) as u32;
        let v = ((lane.max.y - 4.0 - pp.y) / (lane.height() - 8.0)).clamp(0.0, 1.0);
        let mut c2 = cell.clone();
        if let Some(n) = cc {
            let mut l = pts.clone();
            if crate::cellauto::edit(&mut l, at.min(cell.length), v, (5.0 / px) as u32, r.double_clicked()) {
                crate::cellinsp::checkpoint(app, "Cell MIDI Data");
                crate::cellauto::set_cc_lane(&mut c2.events, n, &l);
                app.live_loops.cells.insert(key, c2);
            }
            return;
        }
        let (lane_a, at) = match part {
            Some(i) => (&mut c2.parts[i].auto, at.saturating_sub(off).min(cell.parts[i].length)),
            None => (&mut c2.auto, at.min(cell.length)),
        };
        if crate::cellauto::edit(lane_a.lane_mut(param), at, v, (5.0 / px) as u32, r.double_clicked()) {
            crate::cellinsp::checkpoint(app, "Cell Automation");
            app.live_loops.cells.insert(key, c2);
        }
    }
}

fn audio_body(app: &mut App, p: &egui::Painter, body: Rect, path: &std::path::Path, cell: &Cell, px: f32, col: Color32) {
    let Some(samples) = crate::liveloops::samples(app, path) else {
        p.text(body.center(), Align2::CENTER_CENTER, "Reading audio…", look::regular(12.0), look::text_dim());
        return;
    };
    let tempo = app.tempo();
    let frames_per_tick = crate::audio::rate() as f64 * 60.0 / tempo / lg_core::events::PPQ as f64;
    let frames = samples.len() / 2;
    let mid = body.center().y;
    let h = body.height() * 0.45;
    let w = ((cell.length as f32 * px) as usize).min(body.width() as usize);
    for x in 0..w {
        let f0 = ((x as f32 / px) as f64 * frames_per_tick) as usize;
        let f1 = (((x + 1) as f32 / px) as f64 * frames_per_tick) as usize;
        if f0 >= frames {
            break;
        }
        let peak = (f0..f1.min(frames)).step_by(((f1 - f0) / 64).max(1)).map(|f| samples[f * 2].abs().max(samples[f * 2 + 1].abs())).fold(0.0f32, f32::max);
        let xx = body.min.x + 6.0 + x as f32;
        p.vline(xx, (mid - peak * h)..=(mid + peak * h), Stroke::new(1.0, col));
    }
}

/// The menu bar's right part for an audio cell: Display Level, the Edit menu, and in Smart
/// Tempo the file's tempo (dragged or typed: the cell conforms to the project tempo from it).
fn header_level(app: &mut App, ui: &mut egui::Ui, head: Rect, key: (usize, usize), cell: &Cell, lvl: Level) {
    let mut run = None;
    let dl = Rect::from_min_size(pos2(head.max.x - 120.0, head.center().y - 11.0), vec2(28.0, 22.0));
    let on = lvl != Level::Region;
    let r = ui.interact(dl, ui.scope_id().with(("cell-dl", key)), if on { Sense::click() } else { Sense::hover() }).on_hover_text("Display Level");
    ui.painter().rect_filled(dl, 5.0, if on && r.hovered() { look::button_on() } else { look::group_bg() });
    crate::glyphs::paint(ui.painter(), dl, crate::glyphs::ph::ARROW_ELBOW_LEFT_UP, 14.0, if on { look::text() } else { look::text_dim().gamma_multiply(0.5) });
    if r.clicked() {
        run = Some("Display Level");
    }
    let em = Rect::from_min_size(pos2(head.max.x - 86.0, head.center().y - 11.0), vec2(72.0, 22.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(em), |ui| {
        ui.menu_button_fit("Edit ⌄", |ui| {
            for (label, l) in EDIT_MENU {
                if ui.add(egui::Button::new(label).selected(lvl == l)).clicked() {
                    run = Some(label);
                    ui.close();
                }
            }
        });
    });
    if lvl == Level::SmartTempo {
        let frames = crate::liveloops::samples(app, cell.audio.as_deref().unwrap_or(std::path::Path::new(""))).map_or(0, |s| s.len() / 2);
        let mut tempo = cell.source_tempo(frames, app.tempo());
        let tr = Rect::from_min_size(pos2(head.max.x - 290.0, head.center().y - 11.0), vec2(160.0, 22.0));
        let resp = ui.scope_builder(egui::UiBuilder::new().max_rect(tr), |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("File Tempo").color(look::text_dim()));
                ui.add(egui::DragValue::new(&mut tempo).range(20.0..=400.0).speed(0.05).max_decimals(2))
            })
            .inner
        });
        if resp.inner.drag_started() || (resp.inner.changed() && !resp.inner.dragged()) {
            crate::cellinsp::checkpoint(app, "Edit Smart Tempo");
        }
        if resp.inner.changed() {
            if let Some(c) = app.live_loops.cells.get_mut(&key) {
                c.src_tempo = tempo;
            }
        }
    }
    if let Some(n) = run {
        level_command(app, n);
    }
}

/// Smart Tempo: the file's beats over the waveform; Transients: the markers (a click adds one,
/// a double-click on one removes it).
#[allow(clippy::too_many_arguments)]
fn level_body(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, body: Rect, key: (usize, usize), path: &std::path::Path, cell: &Cell, px: f32, lvl: Level) {
    let Some(samples) = crate::liveloops::samples(app, path) else { return };
    let frames = samples.len() / 2;
    let frames_per_tick = crate::audio::rate() as f64 * 60.0 / app.tempo() / lg_core::events::PPQ as f64;
    let x_of = |f: usize| body.min.x + 6.0 + (f as f64 / frames_per_tick) as f32 * px;
    let f_of = |x: f32| (((x - body.min.x - 6.0) / px).max(0.0) as f64 * frames_per_tick) as u32;
    match lvl {
        Level::SmartTempo => {
            let tempo = cell.source_tempo(frames, app.tempo());
            for (k, f) in beat_frames(tempo, frames).into_iter().enumerate() {
                let x = x_of(f);
                if x > body.max.x {
                    break;
                }
                let strong = k % 4 == 0;
                p.vline(x, body.y_range(), Stroke::new(if strong { 1.5 } else { 1.0 }, look::accent().gamma_multiply(if strong { 0.9 } else { 0.45 })));
            }
        }
        Level::Transients => {
            let list: Vec<u32> = cell.transients.clone().unwrap_or_else(|| {
                let sens = app.audio_edit.sensitivity;
                lg_audio::transients::detect(&samples, 2, crate::audio::rate(), sens).into_iter().map(|f| f as u32).collect()
            });
            for &f in &list {
                let x = x_of(f as usize);
                p.vline(x, body.y_range(), Stroke::new(1.0, Color32::WHITE));
                p.add(egui::Shape::convex_polygon(vec![pos2(x - 4.0, body.min.y), pos2(x + 4.0, body.min.y), pos2(x, body.min.y + 6.0)], Color32::WHITE, Stroke::NONE));
            }
            let r = ui.interact(body, ui.scope_id().with(("cell-transients", key)), Sense::click());
            let tol = (5.0 / px as f64 * frames_per_tick) as u32;
            let hit = r.interact_pointer_pos().map(|pp| f_of(pp.x));
            if let (Some(at), true) = (hit, r.clicked() || r.double_clicked()) {
                let mut l = list.clone();
                if edit_marker(&mut l, at.min(frames as u32), tol, r.double_clicked()) {
                    crate::cellinsp::checkpoint(app, "Edit Transients");
                    if let Some(c) = app.live_loops.cells.get_mut(&key) {
                        c.transients = Some(l);
                    }
                }
            }
        }
        Level::Region => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn notes_body(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, area: Rect, body: Rect, key: (usize, usize), cell: &Cell, px: f32, col: Color32) {
    // the pitch range: the notes' (at least two octaves), C3 around the middle when empty
    let (lo, hi) = if cell.notes.is_empty() { (48u8, 72u8) } else {
        let lo = cell.notes.iter().map(|n| n.pitch).min().unwrap_or(60).saturating_sub(3);
        let hi = cell.notes.iter().map(|n| n.pitch).max().unwrap_or(60).saturating_add(3).min(127);
        if hi - lo < 24 { (lo.saturating_sub((24 - (hi - lo)) / 2), (lo.saturating_sub((24 - (hi - lo)) / 2) + 24).min(127)) } else { (lo, hi) }
    };
    let rows = (hi - lo + 1) as f32;
    let rh = (body.height() / rows).max(3.0);
    let y_of = |pitch: u8| body.max.y - (pitch - lo + 1) as f32 * rh;
    let pitch_at = |y: f32| (lo as f32 + ((body.max.y - y) / rh).floor()).clamp(lo as f32, hi as f32) as u8;
    let x_of = |t: u32| body.min.x + 6.0 + t as f32 * px;
    let t_of = |x: f32| (((x - body.min.x - 6.0) / px).max(0.0) as u32) / SNAP * SNAP;
    // keys
    let keys = Rect::from_min_max(pos2(area.min.x, body.min.y), pos2(body.min.x, body.max.y));
    for pitch in lo..=hi {
        let black = matches!(pitch % 12, 1 | 3 | 6 | 8 | 10);
        let r = Rect::from_min_max(pos2(keys.min.x, y_of(pitch)), pos2(keys.max.x, y_of(pitch) + rh));
        p.rect_filled(r.shrink2(vec2(0.0, 0.5)), 0.0, if black { Color32::from_gray(0x30) } else { Color32::from_gray(0xd8) });
        if pitch % 12 == 0 && rh >= 6.0 {
            p.text(pos2(r.max.x - 3.0, r.center().y), Align2::RIGHT_CENTER, crate::app::note_name(pitch), look::regular(9.5), Color32::from_gray(0x40));
        }
        if black {
            p.rect_filled(Rect::from_min_max(pos2(body.min.x, r.min.y), pos2(body.max.x, r.max.y)), 0.0, Color32::from_black_alpha(25));
        }
    }
    // notes: drag to move, double-click to remove; double-click empty space to add a 1/16
    let drag_id = ui.scope_id().with(("cell-note-drag", key));
    let mut remove: Option<usize> = None;
    for (i, n) in cell.notes.iter().enumerate() {
        let r = Rect::from_min_max(pos2(x_of(n.pos), y_of(n.pitch)), pos2(x_of(n.pos + n.len).max(x_of(n.pos) + 3.0), y_of(n.pitch) + rh - 1.0));
        p.rect_filled(r, 2.0, col);
        p.rect_stroke(r, 2.0, Stroke::new(1.0, Color32::from_black_alpha(90)), egui::StrokeKind::Inside);
        let resp = ui.interact(r, drag_id.with(i), Sense::click_and_drag());
        if resp.double_clicked() {
            remove = Some(i);
        }
        if resp.drag_started() {
            crate::cellinsp::checkpoint(app, "Move Note");
            let pp = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()).unwrap_or(r.min);
            ui.data_mut(|d| d.insert_temp(drag_id, (pp.x - r.min.x, n.pos, n.pitch)));
        }
        if resp.dragged() {
            if let (Some(pp), Some((dx, _, _))) = (resp.interact_pointer_pos(), ui.data(|d| d.get_temp::<(f32, u32, u8)>(drag_id))) {
                let pos = t_of(pp.x - dx + px * SNAP as f32 / 2.0);
                let pitch = pitch_at(pp.y);
                if let Some(nn) = app.live_loops.cells.get_mut(&key).and_then(|c| c.notes.get_mut(i)) {
                    nn.pos = pos.min(cell.length.saturating_sub(1));
                    nn.pitch = pitch;
                }
            }
        }
    }
    if let Some(i) = remove {
        crate::cellinsp::checkpoint(app, "Delete Note");
        if let Some(c) = app.live_loops.cells.get_mut(&key) {
            if i < c.notes.len() {
                c.notes.remove(i);
            }
        }
        return;
    }
    let bg = ui.interact(body, ui.scope_id().with(("cell-body", key)), Sense::click());
    if bg.double_clicked() {
        if let Some(pp) = bg.interact_pointer_pos() {
            let pos = t_of(pp.x);
            if pos < cell.length && !cell.notes.iter().any(|n| n.pitch == pitch_at(pp.y) && n.pos <= pos && pos < n.pos + n.len) {
                crate::cellinsp::checkpoint(app, "Add Note");
                if let Some(c) = app.live_loops.cells.get_mut(&key) {
                    c.notes.push(Note { channel: 0, pitch: pitch_at(pp.y), velocity: 100, pos, len: SNAP, muted: false });
                    c.notes.sort_by_key(|n| (n.pos, n.pitch));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_menu_levels_and_display_level() {
        let mut app = crate::tm::test_app();
        app.selected_region = None;
        app.live_loops.view = crate::liveloops::View::Both;
        app.live_loops.cell_sel = true;
        app.live_loops.selected.insert((0, 0));
        app.live_loops.cells.insert((0, 0), Cell { audio: Some("a.wav".into()), ..Default::default() });
        app.bottom = crate::app::Bottom::PianoRoll;
        assert_eq!(level(&app), Level::Region);
        // Display Level does nothing at the region level
        assert!(!command(&mut app, "Display Level"));
        assert!(command(&mut app, "Edit Smart Tempo"));
        assert_eq!(level(&app), Level::SmartTempo);
        assert!(command(&mut app, "Edit Transients"));
        assert_eq!(level(&app), Level::Transients);
        assert!(command(&mut app, "Display Level"));
        assert_eq!(level(&app), Level::Region);
        // MIDI cells have no Smart Tempo or transients
        app.live_loops.cells.insert((0, 0), Cell::default());
        assert!(!command(&mut app, "Edit Smart Tempo"));
    }

    #[test]
    fn beats_and_transient_marker_edits() {
        let rate = crate::audio::rate() as usize;
        // 120 bpm: a beat every half second
        assert_eq!(beat_frames(120.0, rate * 2), vec![0, rate / 2, rate, rate * 3 / 2]);
        assert!(beat_frames(0.0, rate).is_empty());
        let mut l = vec![100, 500];
        assert!(edit_marker(&mut l, 300, 10, false));
        assert_eq!(l, vec![100, 300, 500]);
        assert!(!edit_marker(&mut l, 305, 10, false), "on a marker: no second one");
        assert!(edit_marker(&mut l, 505, 10, true));
        assert_eq!(l, vec![100, 300]);
        assert!(!edit_marker(&mut l, 900, 10, true));
    }

    #[test]
    fn markers_keep_the_loop_in_the_cell() {
        let mut c = Cell { length: 7680, ..Default::default() };
        set_marker(&mut c, Marker::LoopStart, 1920);
        assert_eq!((c.loop_start, c.loop_end()), (1920, 7680));
        set_marker(&mut c, Marker::LoopEnd, 3840);
        assert_eq!(c.loop_len(), 1920);
        set_marker(&mut c, Marker::LoopMove, 7000);
        assert_eq!((c.loop_start, c.loop_end()), (5760, 7680));
        assert!(move_loop(&mut c, false));
        assert_eq!(c.loop_start, 3840);
        assert!(!move_loop(&mut Cell { length: 3840, ..Default::default() }, true));
        set_marker(&mut c, Marker::Start, 960);
        assert_eq!(c.start_pos(), 960);
        set_marker(&mut c, Marker::End, 3840);
        assert!(c.loop_end() <= 3840);
    }
}
