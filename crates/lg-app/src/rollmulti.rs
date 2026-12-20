//! The Piano Roll with several MIDI regions ("View multiple MIDI regions"): with two or more
//! MIDI regions selected in the Tracks area (Shift-click), or View ▸ One Track (every MIDI region
//! of the selected region's track), the Piano Roll shows the notes of all of them together.
//! Notes of different regions are selected and edited together (each edit changes a note in its
//! own region, as one undo step); a help tag shows the selected notes over their regions
//! ("8/2"); each region's start is marked by a vertical line in the region's colour. A
//! double-click on a note shows only that note's region; a double-click on the background, or
//! selecting other regions, brings the multi-region view back. Link Off keeps the single region.

use std::sync::Mutex;

use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};
use lg_core::events::Note;
use lg_core::Project;

use crate::app::App;
use crate::edit::Tool;
use crate::look;
use crate::pianoroll::{row_h, KEYS_W, LOCAL_H, ROLL_INSPECTOR_W, RULER_H, TABS_H};

pub const COMMANDS: &[&str] = &["One Track", "Selected Regions", "All Regions in Folder", "All Regions in Project", "All Regions"];

/// A note of a region: (track, region, note index).
pub type NoteRef = (usize, usize, usize);

#[derive(Clone, Debug)]
enum Drag {
    Move { from_tick: f32, from_row: f32 },
    Resize { from_x: f32 },
    Velocity { from_y: f32 },
    Band { from: egui::Pos2, keep: Vec<NoteRef> },
}

#[derive(Clone, Debug)]
struct Multi {
    /// 0: Selected Regions; 1: One Track.
    scope: u8,
    sel: Vec<NoteRef>,
    /// One region of the several shown (double-click on its note), with the region selection it
    /// was chosen under (another selection ends it).
    only: Option<((usize, usize), Vec<(usize, usize)>)>,
    drag: Option<Drag>,
    /// The selected notes as they were when the drag began.
    orig: Vec<(NoteRef, Note)>,
}

static STATE: Mutex<Multi> = Mutex::new(Multi { scope: 0, sel: Vec::new(), only: None, drag: None, orig: Vec::new() });

fn with<R>(f: impl FnOnce(&mut Multi) -> R) -> R {
    f(&mut STATE.lock().unwrap_or_else(|e| e.into_inner()))
}

fn is_midi(p: &Project, t: usize, r: usize) -> bool {
    p.tracks.get(t).and_then(|tr| tr.regions.get(r)).is_some_and(|rg| rg.audio.is_none())
}

/// The MIDI regions the roll shows: the selected ones (scope 0), or all of the primary region's
/// track (scope 1); in track and time order.
pub fn shown_regions(p: &Project, sel: &[(usize, usize)], primary: Option<(usize, usize)>, scope: u8) -> Vec<(usize, usize)> {
    let all_of = |tracks: std::ops::Range<usize>| -> Vec<(usize, usize)> { tracks.filter(|&t| t < p.tracks.len()).flat_map(|t| (0..p.tracks[t].regions.len()).map(move |r| (t, r))).collect() };
    let mut v: Vec<(usize, usize)> = match scope {
        1 => match primary {
            Some((t, _)) => all_of(t..t + 1),
            None => Vec::new(),
        },
        // the folder (track stack) the region's track sits in, or is the main track of
        2 => match primary {
            Some((t, _)) => {
                let main = if p.tracks.get(t).is_some_and(|tr| tr.extra.stack.is_some()) { Some(t) } else { lg_core::arrange::parent(&p.tracks, t) };
                match main {
                    Some(m) => all_of(lg_core::arrange::group(&p.tracks, m)),
                    None => all_of(t..t + 1),
                }
            }
            None => Vec::new(),
        },
        3 => all_of(0..p.tracks.len()),
        _ => sel.to_vec(),
    };
    v.retain(|&(t, r)| is_midi(p, t, r));
    v.sort_by_key(|&(t, r)| (t, p.tracks[t].regions[r].start, r));
    v.dedup();
    v
}

/// The notes of the selected notes' regions as (region, its note indices).
pub fn by_region(sel: &[NoteRef]) -> Vec<((usize, usize), Vec<usize>)> {
    let mut out: Vec<((usize, usize), Vec<usize>)> = Vec::new();
    for &(t, r, k) in sel {
        match out.iter_mut().find(|(reg, _)| *reg == (t, r)) {
            Some((_, v)) => v.push(k),
            None => out.push(((t, r), vec![k])),
        }
    }
    for (_, v) in &mut out {
        v.sort_unstable();
        v.dedup();
    }
    out
}

/// The help tag's text: selected notes over the regions they belong to ("8/2").
pub fn count_tag(sel: &[NoteRef]) -> String {
    format!("{}/{}", sel.len(), by_region(sel).len())
}

enum Mode {
    Single,
    Only((usize, usize)),
    Multi(Vec<(usize, usize)>),
}

fn mode(app: &App) -> Mode {
    if crate::rolllink::links().roll == 0 {
        return Mode::Single;
    }
    let Some(p) = app.project.as_ref() else { return Mode::Single };
    let sel = app.region_selection();
    with(|m| {
        let regs = shown_regions(p, &sel, app.selected_region, m.scope);
        if let Some((reg, key)) = &m.only {
            if *key == regs && regs.contains(reg) {
                return Mode::Only(*reg);
            }
            m.only = None;
        }
        if regs.len() >= 2 {
            Mode::Multi(regs)
        } else {
            Mode::Single
        }
    })
}

/// The several regions the Piano Roll shows now (None: one region, or Link Off).
pub fn multi_regions(app: &App) -> Option<Vec<(usize, usize)>> {
    match mode(app) {
        Mode::Multi(v) => Some(v),
        _ => None,
    }
}

/// The notes selected in the multi-region view that still exist.
pub fn selection(app: &App) -> Vec<NoteRef> {
    let (Some(regs), Some(p)) = (multi_regions(app), app.project.as_ref()) else { return Vec::new() };
    with(|m| {
        m.sel.retain(|&(t, r, k)| regs.contains(&(t, r)) && p.tracks.get(t).and_then(|tr| tr.regions.get(r)).is_some_and(|rg| k < rg.notes.len()));
        m.sel.clone()
    })
}

/// A double-click on the Piano Roll's background while one region of several shows: the
/// multi-region view is back.
pub fn leave_single() -> bool {
    with(|m| m.only.take().is_some())
}

/// The Piano Roll's draw: the multi-region view, or `single` (one region; with one region of
/// several chosen it is that region).
pub fn show(app: &mut App, ui: &mut egui::Ui, area: Rect, single: fn(&mut App, &mut egui::Ui, Rect)) {
    match mode(app) {
        Mode::Single => single(app, ui, area),
        Mode::Only(reg) => {
            let real = app.selected_region;
            app.selected_region = Some(reg);
            single(app, ui, area);
            app.selected_region = real;
        }
        Mode::Multi(regs) => draw(app, ui, area, &regs),
    }
}

// ---- the edits, on the song (each note in its own region)

/// Moves the notes as they were (`orig`) by `dt` ticks and `dp` pitches.
pub fn apply_move(p: &mut Project, orig: &[(NoteRef, Note)], dt: f32, dp: i32) {
    for &((t, r, k), o) in orig {
        if let Some(n) = p.tracks.get_mut(t).and_then(|tr| tr.regions.get_mut(r)).and_then(|rg| rg.notes.get_mut(k)) {
            n.pos = (o.pos as f32 + dt).max(0.0) as u32;
            n.pitch = (o.pitch as i32 + dp).clamp(0, 127) as u8;
        }
    }
}

/// Resizes the notes as they were by `dt` ticks (Shift: all end where the pressed one does;
/// Option-Shift: all get its length), `pressed` being the note under the pointer.
pub fn apply_resize(p: &mut Project, orig: &[(NoteRef, Note)], pressed: NoteRef, dt: f32, shift: bool, alt: bool) {
    let pr = orig.iter().find(|(k, _)| *k == pressed).map(|(_, o)| (o.pos, (o.len as f32 + dt).max(1.0) as u32));
    for &((t, r, k), o) in orig {
        if let Some(n) = p.tracks.get_mut(t).and_then(|tr| tr.regions.get_mut(r)).and_then(|rg| rg.notes.get_mut(k)) {
            n.len = crate::pianoroll::resized_len((o.pos, o.len), pr, dt, shift, alt);
        }
    }
}

/// Velocities by a drag of `d` steps.
pub fn apply_velocity(p: &mut Project, orig: &[(NoteRef, Note)], d: i32, past: bool) {
    let olds: Vec<u8> = orig.iter().map(|(_, o)| o.velocity).collect();
    let news = crate::pianoroll::dragged_velocities(&olds, d, past);
    for (j, &((t, r, k), _)) in orig.iter().enumerate() {
        if let Some(n) = p.tracks.get_mut(t).and_then(|tr| tr.regions.get_mut(r)).and_then(|rg| rg.notes.get_mut(k)) {
            n.velocity = news[j];
        }
    }
}

/// Removes the notes (each from its own region); returns how many went.
pub fn delete_notes(p: &mut Project, sel: &[NoteRef]) -> usize {
    let mut n = 0;
    for ((t, r), idx) in by_region(sel) {
        if let Some(rg) = p.tracks.get_mut(t).and_then(|tr| tr.regions.get_mut(r)) {
            for i in idx.into_iter().rev() {
                if i < rg.notes.len() {
                    rg.notes.remove(i);
                    n += 1;
                }
            }
        }
    }
    n
}

/// Notes selected to edit: Delete in the multi-region Piano Roll.
pub fn delete(app: &mut App) -> bool {
    if app.bottom != crate::app::Bottom::PianoRoll {
        return false;
    }
    let sel = selection(app);
    if sel.is_empty() {
        return false;
    }
    app.checkpoint("Delete Notes");
    if let Some(p) = app.project.as_mut() {
        delete_notes(p, &sel);
    }
    with(|m| m.sel.clear());
    app.after_edit();
    true
}

/// (region, selected note indices) for a Functions command in the multi-region roll; None in
/// the one-region roll or with nothing selected there (midifunc.rs then works as before).
pub fn edit_targets(app: &App) -> Option<Vec<((usize, usize), Vec<usize>)>> {
    let sel = selection(app);
    (!sel.is_empty()).then(|| by_region(&sel))
}

/// After a Functions command: each region's selection as the command left it.
pub fn set_region_sel(t: usize, r: usize, idx: &[usize]) {
    with(|m| {
        m.sel.retain(|&(a, b, _)| (a, b) != (t, r));
        m.sel.extend(idx.iter().map(|&k| (t, r, k)));
    });
}

/// Copy / Cut of the selected notes of the multi-region roll (the clipboard holds the notes
/// together, in time order).
pub fn copy(app: &mut App, cut: bool) -> bool {
    let sel = selection(app);
    if sel.is_empty() {
        return false;
    }
    let Some(p) = app.project.as_ref() else { return false };
    let mut v: Vec<Note> = sel.iter().filter_map(|&(t, r, k)| p.tracks.get(t)?.regions.get(r)?.notes.get(k).copied()).collect();
    v.sort_by_key(|n| n.pos);
    app.midi.clipboard = v;
    if cut {
        delete(app);
    }
    true
}

/// Transpose, Nudge and Quantize with notes selected in the multi-region roll: every note in
/// its own region. The Link modes in the View menu: One Track, Selected Regions.
pub fn command(app: &mut App, name: &str) -> bool {
    match name {
        "One Track" | "Selected Regions" | "All Regions in Folder" | "All Regions in Project" | "All Regions" if app.bottom == crate::app::Bottom::PianoRoll => {
            with(|m| {
                m.scope = match name {
                    "One Track" => 1,
                    "All Regions in Folder" => 2,
                    // ("All Regions": the display level one up, the whole project)
                    "All Regions in Project" | "All Regions" => 3,
                    _ => 0,
                };
                m.only = None;
            });
            true
        }
        _ => {
            if multi_regions(app).is_none() || selection(app).is_empty() {
                return false;
            }
            let step = lg_core::events::PPQ as i32 / 4;
            if name.starts_with("Transpose KeySignature/Chord/Region/Event") || name.starts_with("Transpose Region/Event") {
                let amount = if name.contains("12 Semitone") { 12 } else { 1 };
                let d = if name.contains('+') { amount } else { -amount };
                return crate::midifunc::edit(app, "Transpose", |notes, sel, _| {
                    for &i in sel.iter() {
                        if let Some(n) = notes.get_mut(i) {
                            n.pitch = (n.pitch as i32 + d).clamp(0, 127) as u8;
                        }
                    }
                });
            }
            match name {
                "Nudge Region/Event/Marquee Position Left by Nudge Value" | "Nudge Region/Event/Marquee Position Right by Nudge Value" => {
                    let d = if name.contains("Right") { step } else { -step };
                    crate::midifunc::edit(app, "Nudge Notes", |notes, sel, _| {
                        for &i in sel.iter() {
                            if let Some(n) = notes.get_mut(i) {
                                n.pos = (n.pos as i64 + d as i64).max(0) as u32;
                            }
                        }
                    })
                }
                "Quantize Selected Regions/Cells/Events" => {
                    let q = step as u32;
                    crate::midifunc::edit(app, "Quantize", |notes, sel, _| {
                        for &i in sel.iter() {
                            if let Some(n) = notes.get_mut(i) {
                                n.pos = (n.pos + q / 2) / q * q;
                            }
                        }
                    })
                }
                _ => false,
            }
        }
    }
}

/// View menu check marks: One Track / Selected Regions (the Link modes).
pub fn checked(_app: &App, label: &str) -> Option<bool> {
    match label {
        "One Track" => Some(with(|m| m.scope == 1)),
        "Selected Regions" => Some(with(|m| m.scope == 0)),
        "All Regions in Folder" => Some(with(|m| m.scope == 2)),
        "All Regions in Project" | "All Regions" => Some(with(|m| m.scope == 3)),
        _ => None,
    }
}

/// The Piano Roll View menu's extra Link modes (folder and whole project) and the Automation strip.
pub fn scope_items(app: &mut App, ui: &mut egui::Ui) {
    for name in ["All Regions in Folder", "All Regions in Project"] {
        let on = checked(app, name) == Some(true);
        if ui.button(if on { format!("✓ {name}") } else { name.to_string() }).clicked() {
            command(app, name);
            ui.close();
        }
    }
    let on = crate::rollauto::shown();
    if ui.button(if on { "✓ Show Automation" } else { "Show Automation" }).clicked() {
        crate::rollauto::toggle();
        ui.close();
    }
}

// ---- the view

struct Geo {
    grid: Rect,
    top: f32,
    bar_t: f32,
    scroll: f32,
    bar_w: f32,
}

impl Geo {
    fn x(&self, tick: f32) -> f32 {
        self.grid.min.x + (tick / self.bar_t - self.scroll) * self.bar_w
    }
    fn tick(&self, x: f32) -> f32 {
        ((x - self.grid.min.x) / self.bar_w + self.scroll) * self.bar_t
    }
    /// A pitch's row bottom.
    fn y(&self, pitch: u8) -> f32 {
        self.grid.min.y + (self.top - pitch as f32) * row_h()
    }
    fn row_at(&self, y: f32) -> f32 {
        self.top - (y - self.grid.min.y) / row_h()
    }
    fn pitch_at(&self, y: f32) -> u8 {
        self.row_at(y).floor().clamp(0.0, 127.0) as u8
    }
}

fn draw(app: &mut App, ui: &mut egui::Ui, area: Rect, regs: &[(usize, usize)]) {
    let p = ui.painter_at(area);
    p.rect_filled(area, 0.0, look::pane_bg());
    p.hline(area.x_range(), area.min.y, Stroke::new(1.0, look::line()));
    let tabs = Rect::from_min_size(area.min, vec2(area.width(), TABS_H));
    crate::edpane::tabs(app, ui, tabs, crate::score::EditorTab::PianoRoll);
    let local = Rect::from_min_size(pos2(area.min.x, tabs.max.y), vec2(area.width(), LOCAL_H));
    p.rect_filled(local, 0.0, look::header_bg());
    p.hline(local.x_range(), local.max.y, Stroke::new(1.0, look::line()));
    crate::barfit::roll_bar(app, ui, local);
    // the regions: name, colour, notes
    let Some(proj) = app.project.as_ref() else { return };
    let info: Vec<((usize, usize), String, Color32, Vec<Note>, u32)> = regs
        .iter()
        .filter_map(|&(t, r)| {
            let tr = proj.tracks.get(t)?;
            let rg = tr.regions.get(r)?;
            Some(((t, r), rg.name.clone(), crate::regionparams::region_color(app, rg, tr.kind), rg.notes.clone(), rg.start))
        })
        .collect();
    let mut left = area.min.x;
    if app.roll_inspector && area.width() > 520.0 {
        let ir = Rect::from_min_max(pos2(area.min.x, local.max.y), pos2(area.min.x + ROLL_INSPECTOR_W, area.max.y));
        p.rect_filled(ir, 0.0, look::header_bg());
        p.vline(ir.max.x, ir.y_range(), Stroke::new(1.0, look::line()));
        p.text(pos2(ir.min.x + 10.0, ir.min.y + 14.0), Align2::LEFT_CENTER, format!("{} MIDI regions", info.len()), look::semibold(12.0), look::text());
        for (i, (_, name, c, ..)) in info.iter().enumerate().take(16) {
            let y = ir.min.y + 36.0 + i as f32 * 18.0;
            p.circle_filled(pos2(ir.min.x + 16.0, y), 4.0, *c);
            p.text(pos2(ir.min.x + 28.0, y), Align2::LEFT_CENTER, name, look::regular(11.0), look::text_dim());
        }
        left = ir.max.x + 1.0;
    }
    let grid_top = local.max.y + RULER_H;
    let keys = Rect::from_min_max(pos2(left, grid_top), pos2(left + KEYS_W, area.max.y));
    let grid = Rect::from_min_max(pos2(keys.max.x, grid_top), pos2(area.max.x, area.max.y));
    let ruler = Rect::from_min_max(pos2(grid.min.x, local.max.y), pos2(grid.max.x, grid_top));
    let bar_t = app.bar_ticks() as f32;
    // scrolling and zoom (as the one-region roll)
    if ui.input(|i| i.pointer.hover_pos()).is_some_and(|h| Rect::from_min_max(keys.min, area.max).contains(h)) {
        let (scroll, zoom, cmd, shift) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.command, i.modifiers.shift));
        let (alt, pointer_y) = ui.input(|i| (i.modifiers.alt, i.pointer.hover_pos().map_or(grid.center().y, |h| h.y)));
        if alt && !cmd && scroll.y != 0.0 {
            // (Option + wheel: vertical zoom, the pitch under the pointer kept in place)
            app.roll_top = crate::pianoroll::zoom_rows(app.roll_top, (pointer_y - grid.min.y) / row_h(), 1.0 + scroll.y * 0.003);
        } else if cmd && scroll.y != 0.0 {
            app.roll_bar_w = (app.roll_bar_w * (1.0 + scroll.y * 0.003)).clamp(30.0, 3000.0);
        } else if (zoom - 1.0).abs() > 0.001 {
            app.roll_bar_w = (app.roll_bar_w * zoom).clamp(30.0, 3000.0);
        } else if shift {
            app.roll_scroll_x = (app.roll_scroll_x - scroll.y / app.roll_bar_w).max(0.0);
        } else {
            app.roll_scroll_x = (app.roll_scroll_x - scroll.x / app.roll_bar_w).max(0.0);
            app.roll_top = (app.roll_top + scroll.y / row_h()).clamp(12.0, 127.0);
        }
    }
    let g = Geo { grid, top: app.roll_top, bar_t, scroll: app.roll_scroll_x, bar_w: app.roll_bar_w };
    let gp = ui.painter_at(grid);
    let rp = ui.painter_at(ruler);
    let kp = ui.painter_at(keys);
    rp.rect_filled(ruler, 0.0, look::header_bg());
    kp.rect_filled(keys, 0.0, Color32::from_gray(0xee));
    let beats = proj.signature.0 as i32;
    // the rows (black keys darker) and the keyboard
    let lo = (g.top - grid.height() / row_h()).floor().max(0.0) as i32;
    for pitch in lo..=(g.top.ceil() as i32).min(127) {
        let pitch = pitch as u8;
        let y = g.y(pitch);
        let row = Rect::from_min_max(pos2(grid.min.x, y - row_h()), pos2(grid.max.x, y));
        let black = matches!(pitch % 12, 1 | 3 | 6 | 8 | 10);
        if black {
            gp.rect_filled(row, 0.0, look::lane_alt());
            kp.rect_filled(Rect::from_min_max(pos2(keys.min.x, y - row_h()), pos2(keys.min.x + KEYS_W * 0.62, y)), 1.5, Color32::from_gray(0x1a));
        }
        if pitch % 12 == 0 {
            gp.hline(grid.x_range(), y, Stroke::new(1.0, look::line()));
            kp.text(pos2(keys.max.x - 3.0, y - row_h() / 2.0), Align2::RIGHT_CENTER, format!("C{}", pitch / 12 - 2), look::semibold(9.5), Color32::from_gray(0x40));
        }
    }
    for b in g.scroll.floor() as i32..g.scroll.floor() as i32 + (grid.width() / g.bar_w).ceil() as i32 + 1 {
        for k in 0..beats {
            let x = g.x(b as f32 * bar_t + k as f32 * bar_t / beats as f32);
            gp.vline(x, grid.y_range(), Stroke::new(1.0, if k == 0 { look::line() } else { look::grid_line() }));
            if k == 0 {
                rp.text(pos2(x + 3.0, ruler.min.y + 7.0), Align2::LEFT_CENTER, format!("{}", b + 1), look::semibold(11.0), look::text());
            }
        }
    }
    // each region: its span lightly, its start as a vertical line in its colour, its name
    // (a name that would run into the one before is left out; the list at the left names them all)
    let mut label_end = f32::MIN;
    for (_, name, c, _, start) in info.iter() {
        let x = g.x(*start as f32);
        gp.vline(x, grid.y_range(), Stroke::new(2.0, *c));
        rp.vline(x, Rect::from_min_max(pos2(x, ruler.center().y), pos2(x, ruler.max.y)).y_range(), Stroke::new(2.0, *c));
        if x + 4.0 >= label_end {
            let r = rp.text(pos2(x + 4.0, ruler.max.y - 9.0), Align2::LEFT_CENTER, name, look::regular(10.0), *c);
            label_end = r.max.x + 4.0;
        }
    }
    // the notes
    let sel = selection(app);
    let tool = app.roll_tool;
    let bg = ui.interact(grid, ui.scope_id().with("rollmulti-bg"), Sense::click_and_drag());
    let press = crate::rolltools::press_pos(ui, &bg);
    let mut flat: Vec<NoteRef> = Vec::new();
    let mut rects: Vec<(usize, Rect)> = Vec::new();
    let mut pressed: Option<(NoteRef, bool, bool, Option<egui::Pos2>)> = None;
    let mut double: Option<NoteRef> = None;
    let mut hovered_selected = false;
    for ((t, r), _, c, notes, _) in &info {
        for (k, n) in notes.iter().enumerate() {
            let y = g.y(n.pitch);
            let (x0, x1) = (g.x(n.pos as f32), g.x((n.pos + n.len) as f32));
            let rect = Rect::from_min_max(pos2(x0, y - row_h() + 1.5), pos2(x1.max(x0 + 3.0), y - 1.5));
            if !rect.intersects(grid) {
                continue;
            }
            let id: NoteRef = (*t, *r, k);
            flat.push(id);
            rects.push((flat.len() - 1, rect));
            let selected = sel.contains(&id);
            let col = if n.muted { Color32::from_gray(120) } else { crate::pianoroll::note_color(app.midi.note_color, n, *c) };
            gp.rect_filled(rect, 2.0, if selected { look::mix(col, Color32::WHITE, 0.45) } else { col });
            gp.rect_stroke(rect, 2.0, Stroke::new(if selected { 1.6 } else { 1.0 }, if selected { Color32::WHITE } else { look::mix(col, Color32::BLACK, 0.45) }), egui::StrokeKind::Inside);
            if rect.width() > 8.0 {
                let w = (rect.width() - 4.0) * n.velocity as f32 / 127.0;
                gp.hline(rect.min.x + 2.0..=rect.min.x + 2.0 + w, rect.center().y, Stroke::new(1.0, look::mix(col, Color32::BLACK, 0.5)));
            }
            let resp = ui.interact(rect.intersect(grid), ui.scope_id().with(("rollmulti-note", *t, *r, k)), Sense::click_and_drag());
            if resp.hovered() && selected {
                hovered_selected = true;
            }
            let near_end = resp.hover_pos().and_then(|h| crate::pianoroll::note_edge(rect, h.x)) == Some(true);
            if resp.hovered() && matches!(tool, Tool::Pointer | Tool::Pencil) && near_end {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if resp.secondary_clicked() && !selected {
                with(|m| m.sel = vec![id]);
            }
            crate::menus::context_menu(app, &resp, "pianoroll-note");
            if resp.double_clicked() {
                double = Some(id);
            } else if resp.clicked() || resp.drag_started() {
                // (where the button went down decides: issue 22)
                let at = ui.input(|i| i.pointer.press_origin()).filter(|o| rect.expand(1.0).contains(*o)).or(resp.interact_pointer_pos());
                let near_end = at.and_then(|p| crate::pianoroll::note_edge(rect, p.x)) == Some(true);
                pressed = Some((id, resp.drag_started(), near_end, at));
            }
            if resp.drag_stopped() {
                with(|m| {
                    m.drag = None;
                    m.orig.clear();
                });
                app.load_engine();
            }
            if resp.dragged() {
                drag_to(app, ui, &g, id, resp.interact_pointer_pos());
            }
        }
    }
    // a double-click on a note: only its region; on the background: nothing to leave (here
    // already the multi-region view)
    if let Some((t, r, k)) = double {
        let key = app.region_selection();
        let key = app.project.as_ref().map_or(Vec::new(), |p| shown_regions(p, &key, app.selected_region, with(|m| m.scope)));
        with(|m| {
            m.only = Some(((t, r), key));
            m.sel.clear();
        });
        app.selected_notes = vec![k];
        return;
    }
    if let Some((id, drag, near_end, pp)) = pressed {
        let shift = ui.input(|i| i.modifiers.shift);
        if shift && !drag {
            with(|m| match m.sel.iter().position(|x| *x == id) {
                Some(i) => {
                    m.sel.remove(i);
                }
                None => m.sel.push(id),
            });
        } else if !sel.contains(&id) || !drag {
            if shift {
                with(|m| m.sel.push(id));
            } else {
                with(|m| m.sel = vec![id]);
            }
        }
        if drag {
            if let (Some(pp), Some(proj)) = (pp, app.project.as_ref()) {
                let now = selection(app);
                let orig: Vec<(NoteRef, Note)> = now.iter().filter_map(|&(t, r, k)| Some(((t, r, k), *proj.tracks.get(t)?.regions.get(r)?.notes.get(k)?))).collect();
                let d = match tool {
                    Tool::Velocity => Drag::Velocity { from_y: pp.y },
                    Tool::Pointer | Tool::Pencil | Tool::Finger if near_end || tool == Tool::Finger => Drag::Resize { from_x: pp.x },
                    _ => Drag::Move { from_tick: g.tick(pp.x), from_row: g.row_at(pp.y) },
                };
                app.checkpoint(match d {
                    Drag::Velocity { .. } => "Change Velocity",
                    Drag::Resize { .. } => "Resize Notes",
                    _ => "Move Notes",
                });
                with(|m| {
                    m.drag = Some(d);
                    m.orig = orig;
                });
            }
        }
    }
    // the background: a click clears the selection, a drag selects with a rubber band
    if bg.drag_started() {
        if let Some(pp) = press.or_else(|| bg.interact_pointer_pos()) {
            let keep = if ui.input(|i| i.modifiers.shift) { selection(app) } else { Vec::new() };
            with(|m| m.drag = Some(Drag::Band { from: pp, keep }));
        }
    }
    if bg.dragged() {
        if let (Some(Drag::Band { from, keep }), Some(pp)) = (with(|m| m.drag.clone()), bg.interact_pointer_pos()) {
            let mut v = keep;
            for i in crate::rolltools::band(from, pp, &rects) {
                if !v.contains(&flat[i]) {
                    v.push(flat[i]);
                }
            }
            with(|m| m.sel = v);
            let r = Rect::from_two_pos(from, pp);
            gp.rect_filled(r, 0.0, Color32::from_white_alpha(24));
            gp.rect_stroke(r, 0.0, Stroke::new(1.0, Color32::from_white_alpha(160)), egui::StrokeKind::Inside);
        }
    }
    if bg.drag_stopped() {
        with(|m| m.drag = None);
    }
    if bg.clicked() && !ui.input(|i| i.modifiers.shift) && pressed.is_none() {
        with(|m| m.sel.clear());
    }
    // the help tag: the selected notes over their regions ("8/2")
    let now = selection(app);
    if !now.is_empty() && (hovered_selected || with(|m| m.drag.is_some())) {
        let mut tag = vec![("Notes/Regions:".to_string(), count_tag(&now))];
        if let Some(extra) = app.help_tag.take() {
            tag.extend(extra);
        }
        app.help_tag = Some(tag);
    }
}

/// A note of the selection dragged: the whole selection follows, each note in its own region.
fn drag_to(app: &mut App, ui: &egui::Ui, g: &Geo, pressed: NoteRef, pp: Option<egui::Pos2>) {
    let Some(pp) = pp else { return };
    let (drag, orig) = with(|m| (m.drag.clone(), m.orig.clone()));
    let ppt = g.bar_w / g.bar_t;
    let sig = app.project.as_ref().map_or((4, 4), |p| p.signature);
    let mods = ui.input(|i| i.modifiers);
    let mut tag: Option<Vec<(String, String)>> = None;
    match drag {
        Some(Drag::Move { from_tick, from_row }) => {
            let o_pos = orig.iter().find(|(k, _)| *k == pressed).map_or(from_tick, |(_, n)| n.pos as f32);
            let dt = crate::rollsnap::delta(app, ui.ctx(), o_pos, g.tick(pp.x) - from_tick, ppt);
            let dp = (g.row_at(pp.y) - from_row).round() as i32;
            let (dt, dp) = match crate::prefs::roll_drag_axis(app, ui) {
                Some(true) => (dt, 0),
                Some(false) => (0.0, dp),
                None => (dt, dp),
            };
            if let Some(p) = app.project.as_mut() {
                apply_move(p, &orig, dt, dp);
                if let Some(n) = p.tracks.get(pressed.0).and_then(|t| t.regions.get(pressed.1)).and_then(|r| r.notes.get(pressed.2)) {
                    tag = Some(vec![("Position:".into(), crate::app::bbdt(n.pos, sig)), ("Length:".into(), crate::app::bbdt_len(n.len, sig)), ("Pitch:".into(), crate::app::note_name(n.pitch))]);
                }
            }
        }
        Some(Drag::Resize { from_x }) => {
            let raw = g.tick(pp.x) - g.tick(from_x);
            let dt = if (mods.alt || mods.ctrl) && !mods.shift { raw.round() } else { crate::rollsnap::length_delta(app, ui.ctx(), raw, ppt) };
            if let Some(p) = app.project.as_mut() {
                apply_resize(p, &orig, pressed, dt, mods.shift, mods.alt);
                if let Some(n) = p.tracks.get(pressed.0).and_then(|t| t.regions.get(pressed.1)).and_then(|r| r.notes.get(pressed.2)) {
                    tag = Some(vec![("Length:".into(), crate::app::bbdt_len(n.len, sig))]);
                }
            }
        }
        Some(Drag::Velocity { from_y }) => {
            let d = ((from_y - pp.y) / 2.0).round() as i32;
            if let Some(p) = app.project.as_mut() {
                apply_velocity(p, &orig, d, mods.alt && !mods.shift);
                if let Some(n) = p.tracks.get(pressed.0).and_then(|t| t.regions.get(pressed.1)).and_then(|r| r.notes.get(pressed.2)) {
                    tag = Some(vec![("Velocity:".into(), format!("{}", n.velocity))]);
                }
            }
        }
        _ => {}
    }
    if tag.is_some() {
        app.help_tag = tag;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_core::events::Note;

    fn song() -> Project {
        let mut p = crate::demo::song();
        p.tracks.truncate(0);
        for k in 0..2usize {
            let mut t = lg_core::Track::new(&format!("T{k}"), lg_core::TrackKind::Instrument);
            for j in 0..2u32 {
                let mut r = lg_core::Region { name: "r".into(), start: 3840 * j, length: 3840, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
                for i in 0..3 {
                    r.notes.push(Note { channel: 0, pitch: 60 + i, velocity: 80, pos: 3840 * j + 240 * i as u32, len: 240, muted: false });
                }
                t.regions.push(r);
            }
            p.tracks.push(t);
        }
        p
    }

    fn note(p: &Project, (t, r, k): NoteRef) -> Note {
        p.tracks[t].regions[r].notes[k]
    }

    fn origs(p: &Project, sel: &[NoteRef]) -> Vec<(NoteRef, Note)> {
        sel.iter().map(|&s| (s, note(p, s))).collect()
    }

    #[test]
    fn several_selected_regions_are_shown_together() {
        let p = song();
        assert_eq!(shown_regions(&p, &[(1, 0), (0, 1), (0, 0)], Some((1, 0)), 0), vec![(0, 0), (0, 1), (1, 0)]);
        // an audio region isn't a MIDI region
        let mut q = song();
        q.tracks[0].regions[1].audio = Some(lg_core::project::AudioRef { file: "a.wav".into(), seconds: 1.0 });
        assert_eq!(shown_regions(&q, &[(0, 0), (0, 1)], None, 0), vec![(0, 0)]);
        // One Track: all the primary region's track
        assert_eq!(shown_regions(&p, &[(1, 1)], Some((1, 1)), 1), vec![(1, 0), (1, 1)]);
        // All Regions in Project: every MIDI region; in Folder, without a folder: the track's
        let n: usize = p.tracks.iter().map(|t| t.regions.len()).sum();
        assert_eq!(shown_regions(&p, &[], Some((1, 1)), 3).len(), n);
        assert_eq!(shown_regions(&p, &[], Some((1, 1)), 2), vec![(1, 0), (1, 1)]);
        // a folder (stack) main track and its subtrack: both tracks' regions
        let mut f = song();
        f.tracks[0].extra.stack = Some(lg_core::arrange::Stack { kind: lg_core::arrange::StackKind::Folder, open: true });
        f.tracks[1].extra.depth = 1;
        let both = shown_regions(&f, &[], Some((1, 0)), 2);
        assert!(both.contains(&(0, 0)) && both.contains(&(1, 0)));
    }

    #[test]
    fn the_help_tag_counts_notes_over_regions() {
        let sel = [(0, 0, 0), (0, 0, 1), (0, 1, 2), (1, 0, 0)];
        assert_eq!(count_tag(&sel), "4/3");
        let eight: Vec<NoteRef> = (0..4).map(|k| (0, 0, k)).chain((0..4).map(|k| (0, 1, k))).collect();
        assert_eq!(count_tag(&eight), "8/2");
    }

    #[test]
    fn notes_of_different_regions_move_resize_and_change_velocity_together() {
        let mut p = song();
        let sel = [(0, 0, 1), (0, 1, 0), (1, 1, 2)];
        let o = origs(&p, &sel);
        apply_move(&mut p, &o, 120.0, 2);
        for (s, before) in &o {
            let n = note(&p, *s);
            assert_eq!((n.pos, n.pitch), (before.pos + 120, before.pitch + 2));
        }
        // the others stayed
        assert_eq!(note(&p, (0, 0, 0)).pos, 0);
        let o = origs(&p, &sel);
        apply_resize(&mut p, &o, sel[0], 60.0, false, false);
        assert!(sel.iter().all(|&s| note(&p, s).len == 300));
        apply_velocity(&mut p, &o, 20, false);
        assert!(sel.iter().all(|&s| note(&p, s).velocity == 100));
        assert_eq!(note(&p, (0, 0, 0)).velocity, 80);
    }

    #[test]
    fn delete_removes_each_note_from_its_own_region() {
        let mut p = song();
        let n = delete_notes(&mut p, &[(0, 0, 0), (0, 0, 2), (1, 1, 1)]);
        assert_eq!(n, 3);
        assert_eq!(p.tracks[0].regions[0].notes.len(), 1);
        assert_eq!(p.tracks[0].regions[0].notes[0].pitch, 61);
        assert_eq!(p.tracks[1].regions[1].notes.len(), 2);
        assert_eq!(p.tracks[0].regions[1].notes.len(), 3);
    }

    #[test]
    fn by_region_groups_the_selection() {
        let g = by_region(&[(0, 1, 2), (0, 0, 1), (0, 1, 0)]);
        assert_eq!(g, vec![((0, 1), vec![0, 2]), ((0, 0), vec![1])]);
    }

    #[test]
    fn edits_on_a_multi_selection_are_one_undo_step() {
        let _g = crate::rolllink::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut app = crate::tm::test_app();
        app.project = Some(song());
        app.bottom = crate::app::Bottom::PianoRoll;
        app.select_regions(vec![(0, 0), (1, 1)]);
        crate::rolllink::set(|l| *l = Default::default());
        with(|m| *m = Multi { scope: 0, sel: vec![(0, 0, 0), (1, 1, 1)], only: None, drag: None, orig: Vec::new() });
        assert_eq!(multi_regions(&app), Some(vec![(0, 0), (1, 1)]));
        let before = app.undo.len();
        assert!(delete(&mut app));
        assert_eq!(app.undo.len(), before + 1);
        let p = app.project.as_ref().unwrap();
        assert_eq!(p.tracks[0].regions[0].notes.len(), 2);
        assert_eq!(p.tracks[1].regions[1].notes.len(), 2);
        // transpose: only the selected notes, in both regions, one more step
        with(|m| m.sel = vec![(0, 0, 0), (1, 1, 0)]);
        app.midi.menu_roll = true;
        assert!(command(&mut app, "Transpose Region/Event +12 Semitones"));
        assert_eq!(app.undo.len(), before + 2);
        let p = app.project.as_ref().unwrap();
        assert_eq!(p.tracks[0].regions[0].notes[0].pitch, 73);
        assert_eq!(p.tracks[0].regions[0].notes[1].pitch, 62);
        assert_eq!(p.tracks[1].regions[1].notes[0].pitch, 72);
        // double-click on a note: only that region; another selection: the several again
        with(|m| m.only = Some(((0, 0), vec![(0, 0), (1, 1)])));
        assert!(matches!(mode(&app), Mode::Only((0, 0))));
        app.select_regions(vec![(0, 1), (1, 0)]);
        assert!(multi_regions(&app).is_some());
        with(|m| m.only = Some(((0, 1), vec![(0, 1), (1, 0)])));
        assert!(leave_single());
        assert!(multi_regions(&app).is_some());
        // Link Off: one region
        crate::rolllink::set(|l| l.roll = 0);
        assert!(multi_regions(&app).is_none());
        crate::rolllink::set(|l| *l = Default::default());
        with(|m| *m = Multi { scope: 0, sel: Vec::new(), only: None, drag: None, orig: Vec::new() });
    }
}
