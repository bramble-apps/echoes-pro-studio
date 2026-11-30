//! The panes on the window's right, as Logic's:
//! - List Editors (D): Events (the selected region's notes: position, note, channel, velocity,
//!   length, each editable by dragging or typing), Markers, Tempo, Signature.
//! - Notes (⌥⌘P): the project's and the track's notes.
//! - Loop Browser (O): the audio loops in the usual folders (yours, and Apple's when installed);
//!   a click previews, double-click adds it to the selected track at the playhead.
//! - Browsers (F), All Files: audio and MIDI files from your folders; double-click imports.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::path::{Path, PathBuf};

use egui::{pos2, vec2, Align2, Rect, Sense, Stroke};

use crate::app::{App, RightPane};
use crate::look;

const ROW: f32 = 22.0;

/// Tabs along a pane's top, Logic's segmented control.
/// Logic's segmented tabs (Project | All Files, Events | Markers | Tempo | Signature; measured in
/// ui-list-editors-event.png @2x): a #363636 rounded rectangle (6 pt corners), the chosen segment a
/// #4f4f4f rounded rectangle (5 pt corners) inset 1 pt — grey, not an accent-blue pill. Each segment
/// takes clicks and drags (a drag tears a list out, see `lists`); its response is returned.
fn tabs(ui: &mut egui::Ui, r: Rect, id: &str, names: &[&str], cur: &mut usize) -> Vec<egui::Response> {
    let p = ui.painter().clone();
    p.rect_filled(r, 6.0, egui::Color32::from_gray(0x36));
    let mut out = Vec::new();
    for (i, n) in names.iter().enumerate() {
        let c = tab_rect(r, names.len(), i);
        let resp = ui.interact(c, ui.scope_id().with((id, i)), Sense::click_and_drag());
        if *cur == i {
            p.rect_filled(c, 5.0, egui::Color32::from_gray(0x4f));
        } else if resp.hovered() {
            p.rect_filled(c, 5.0, egui::Color32::from_gray(0x3e));
        }
        p.text(c.center(), Align2::CENTER_CENTER, *n, look::regular(12.0), look::text());
        if resp.clicked() {
            *cur = i;
        }
        out.push(resp);
    }
    out
}

/// Segment `i` of `n` in a tab bar `r` (1 pt inside the bar).
pub fn tab_rect(r: Rect, n: usize, i: usize) -> Rect {
    let w = r.width() / n.max(1) as f32;
    Rect::from_min_size(pos2(r.min.x + i as f32 * w, r.min.y), vec2(w, r.height())).shrink(1.0)
}

pub fn show(app: &mut App, ui: &mut egui::Ui, area: Rect, pane: RightPane) {
    let p = ui.painter_at(area);
    p.rect_filled(area, 0.0, look::pane_bg());
    p.vline(area.min.x, area.y_range(), Stroke::new(1.0, look::line()));
    let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(area));
    ui.set_clip_rect(area);
    match pane {
        RightPane::Lists => lists(app, ui, area),
        RightPane::Notes => notes(app, ui, area),
        RightPane::Loops => files(app, ui, area, true),
        RightPane::Files => project_files(app, ui, area),
    }
}

// ---- Project Files: Project (the Project Audio Browser), All Files

fn project_files(app: &mut App, ui: &mut egui::Ui, area: Rect) {
    let tr = Rect::from_min_size(area.min + vec2(10.0, 8.0), vec2(area.width() - 20.0, 24.0));
    let mut tab = app.pf_tab;
    tabs(ui, tr, "pf-tab", &["Project", "All Files"], &mut tab);
    app.pf_tab = tab;
    let body = Rect::from_min_max(pos2(area.min.x + 1.0, tr.max.y + 6.0), area.max);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
    child.set_clip_rect(body);
    if tab == 0 {
        crate::projaudio::show(app, &mut child, body);
    } else {
        crate::allfiles::show(app, &mut child, body);
    }
}

// ---- List Editors

fn lists(app: &mut App, ui: &mut egui::Ui, area: Rect) {
    let tr = Rect::from_min_size(area.min + vec2(10.0, 8.0), vec2(area.width() - 20.0, 24.0));
    let mut tab = app.list_tab;
    let resps = tabs(ui, tr, "list-tab", &["Events", "Markers", "Tempo", "Signature"], &mut tab);
    app.list_tab = tab;
    // the Marker and Tempo tabs dragged out of the main window: their list as a window (the drag
    // rides on the tab's own response, so a plain click still picks the tab)
    for (k, name) in [(1usize, "Markers"), (2, "Tempo")] {
        let resp = resps[k].clone().on_hover_text(format!("Drag {name} out to open it in a window"));
        if resp.drag_stopped() {
            let out = ui.ctx().pointer_latest_pos().is_some_and(|pp| crate::rightpane::torn_off(area, pp));
            if out {
                if k == 1 {
                    app.mk.list_open = true;
                } else {
                    app.arr.tempo_list = true;
                }
            }
        }
    }
    let body = Rect::from_min_max(pos2(area.min.x, tr.max.y + 8.0), area.max);
    match tab {
        0 => event_list(app, ui, body),
        1 => markers(app, ui, body),
        2 => tempo_list(app, ui, body),
        _ => signature_list(app, ui, body),
    }
}

/// A tab dragged out: released outside the List Editors pane (with a margin).
pub fn torn_off(area: Rect, at: egui::Pos2) -> bool {
    !area.expand(12.0).contains(at)
}

fn header_row(p: &egui::Painter, r: Rect, cols: &[(&str, f32)]) {
    p.rect_filled(r, 0.0, look::header_bg());
    let mut x = r.min.x + 8.0;
    for (name, w) in cols {
        p.text(pos2(x, r.center().y), Align2::LEFT_CENTER, *name, look::semibold(11.0), look::text_dim());
        x += w;
    }
    p.hline(r.x_range(), r.max.y, Stroke::new(1.0, look::line()));
}

/// Logic's position text: bar beat division tick.
pub fn bbdt(app: &App, t: u32) -> String {
    let bar = app.bar_ticks();
    let beats = app.project.as_ref().map_or(4, |p| p.signature.0.max(1)) as u32;
    let beat = bar / beats;
    // (the division: the LCD's, a 1/16 by default — Logic's 16th-note division)
    let div = if app.nav.division == 0 { beat / 4 } else { app.nav.division.min(beat) }.max(1);
    format!("{} {} {} {}", t / bar + 1, (t % bar) / beat + 1, (t % beat) / div + 1, t % div + 1)
}

fn event_list(app: &mut App, ui: &mut egui::Ui, body: Rect) {
    crate::evlist::show(app, ui, body);
}

fn markers(app: &mut App, ui: &mut egui::Ui, body: Rect) {
    crate::markers::list(app, ui, body);
}

fn tempo_list(app: &mut App, ui: &mut egui::Ui, body: Rect) {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body.shrink2(vec2(8.0, 2.0))));
    crate::arranging::tempo_list(app, &mut child);
}

fn signature_list(app: &mut App, ui: &mut egui::Ui, body: Rect) {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body.shrink2(vec2(8.0, 2.0))));
    crate::arranging::signature_list(app, &mut child);
}

// ---- Notes

fn notes(app: &mut App, ui: &mut egui::Ui, area: Rect) {
    let tr = Rect::from_min_size(area.min + vec2(10.0, 8.0), vec2(area.width() - 20.0, 24.0));
    let mut tab = app.notes_tab;
    tabs(ui, tr, "notes-tab", &["Project", "Track"], &mut tab);
    app.notes_tab = tab;
    // the menu bar: the Text Edit button (pencil; while editing a blue Done button)
    let bar = Rect::from_min_size(pos2(area.min.x + 10.0, tr.max.y + 8.0), vec2(area.width() - 20.0, 24.0));
    let edit_id = egui::Id::new(("notes-editing", tab));
    let mut editing: bool = ui.data(|d| d.get_temp(edit_id)).unwrap_or(false);
    let br = Rect::from_min_size(pos2(bar.max.x - if editing { 52.0 } else { 28.0 }, bar.min.y), vec2(if editing { 52.0 } else { 28.0 }, 22.0));
    let key = if tab == 0 { crate::notesfmt::Key::Project } else { crate::notesfmt::Key::Track(app.selected_track.unwrap_or(0)) };
    // the Fonts button beside it: size, bold and fixed width for this note
    let fr = Rect::from_min_size(pos2(br.min.x - 32.0, bar.min.y), vec2(28.0, 22.0));
    let fresp = ui.interact(fr, edit_id.with("fonts"), egui::Sense::click()).on_hover_text("Fonts");
    ui.painter().rect_filled(fr, 6.0, if fresp.hovered() { look::button_on() } else { look::group_bg() });
    ui.painter().text(fr.center(), egui::Align2::CENTER_CENTER, "Aa", look::semibold(12.0), look::text());
    egui::Popup::menu(&fresp).show_fit(|ui| crate::notesfmt::fonts_popup(ui, key));
    let bresp = ui.interact(br, edit_id.with("btn"), egui::Sense::click()).on_hover_text(if tab == 0 { "Project Text Edit" } else { "Track Text Edit" });
    let p = ui.painter();
    if editing {
        p.rect_filled(br, 6.0, look::accent());
        p.text(br.center(), egui::Align2::CENTER_CENTER, "Done", look::semibold(12.0), egui::Color32::WHITE);
    } else {
        p.rect_filled(br, 6.0, if bresp.hovered() { look::button_on() } else { look::group_bg() });
        crate::glyphs::paint(p, br, crate::glyphs::ph::PENCIL_SIMPLE, 14.0, look::text());
    }
    if bresp.clicked() {
        editing = toggle_edit(editing);
    }
    let body = Rect::from_min_max(pos2(area.min.x + 10.0, bar.max.y + 8.0), area.max - vec2(10.0, 10.0));
    let text = if tab == 0 {
        &mut app.project_notes
    } else {
        let t = app.selected_track.unwrap_or(0);
        app.track_notes.entry(t).or_default()
    };
    crate::notesfmt::register(body, key);
    let nf = crate::notesfmt::fmt(key);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
    let before = text.clone();
    let hint = if tab == 0 { "Notes about this project" } else { "Notes about this track" };
    egui::ScrollArea::vertical().id_salt(("notes", tab)).show(&mut child, |ui| {
        if editing {
            let te = ui.add_sized(vec2(body.width(), body.height().max(200.0)), egui::TextEdit::multiline(text).font(nf.font()).frame(egui::Frame::NONE).hint_text(hint));
            // (the insertion point at once)
            if bresp.clicked() {
                te.request_focus();
            }
        } else {
            // read only until Edit (or a double-click)
            let shown = if text.is_empty() { hint.to_string() } else { text.clone() };
            let col = if text.is_empty() { look::text_dim() } else { look::text() };
            let (rect, r) = ui.allocate_exact_size(vec2(body.width(), body.height().max(200.0)), egui::Sense::click());
            let g = ui.painter().layout(shown, nf.font(), col, rect.width());
            ui.painter().galley(rect.min + vec2(0.0, 0.5), g, col);
            if r.double_clicked() {
                editing = true;
            }
        }
        // (pictures dragged in from the file manager)
        crate::notesfmt::show_images(ui, key, body.width());
    });
    ui.data_mut(|d| d.insert_temp(edit_id, editing));
    if *text != before {
        app.dirty = true;
    }
}

/// The Text Edit button: Edit ⇄ Done.
fn toggle_edit(editing: bool) -> bool {
    !editing
}

// ---- Loop Browser and All Files

const AUDIO_EXT: &[&str] = &["wav", "aif", "aiff", "caf", "mp3", "flac", "ogg", "m4a"];
const MIDI_EXT: &[&str] = &["mid", "midi", "smf", "kar"];

pub(crate) fn loop_folders() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let mut v = vec![home.join("Music/Loops"), home.join("Music/Apple Loops"), home.join("Music/Audio Music Apps/Apple Loops"), home.join("Library/Audio/Apple Loops"), PathBuf::from("/Library/Audio/Apple Loops"), home.join("Music/Samples")];
    v.retain(|p| p.is_dir());
    v
}

fn files(app: &mut App, ui: &mut egui::Ui, area: Rect, loops: bool) {
    let p = ui.painter().clone();
    let top = Rect::from_min_size(area.min + vec2(10.0, 8.0), vec2(area.width() - 20.0, 24.0));
    // the search field
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(top));
    child.add_sized(top.size(), egui::TextEdit::singleline(&mut app.files_search).hint_text(if loops { "Search Loops" } else { "Search" }).font(look::regular(13.0)));
    let mut y = top.max.y + 8.0;
    // where we are (All Files: a folder you navigate; Loops: every loop folder found)
    let dir = if loops {
        None
    } else {
        let d = app.files_dir.clone().or_else(|| std::env::var_os("HOME").map(PathBuf::from)).unwrap_or_default();
        let bar = Rect::from_min_size(pos2(area.min.x + 10.0, y), vec2(area.width() - 20.0, 22.0));
        let up = Rect::from_min_size(bar.min, vec2(22.0, 22.0));
        if ui.put(up, egui::Button::new("‹")).on_hover_text("Enclosing folder").clicked() {
            if let Some(parent) = d.parent() {
                app.files_dir = Some(parent.to_path_buf());
            }
        }
        p.with_clip_rect(bar).text(pos2(bar.min.x + 30.0, bar.center().y), Align2::LEFT_CENTER, d.display().to_string(), look::regular(12.0), look::text_dim());
        y = bar.max.y + 6.0;
        Some(d)
    };
    p.hline(area.x_range(), y, Stroke::new(1.0, look::line()));
    let list = Rect::from_min_max(pos2(area.min.x, y + 1.0), area.max);
    let q = app.files_search.to_lowercase();
    let entries: Vec<(PathBuf, bool)> = match &dir {
        Some(d) => list_dir(d),
        None => {
            let mut v = Vec::new();
            for f in loop_folders() {
                walk(&f, &mut v, 3);
            }
            if v.is_empty() {
                p.text(list.center(), Align2::CENTER_CENTER, "No loops found\n(put loops in ~/Music/Loops)", look::regular(12.0), look::text_dim());
            }
            v.into_iter().map(|p| (p, false)).collect()
        }
    };
    let entries: Vec<(PathBuf, bool)> = entries.into_iter().filter(|(p, _)| q.is_empty() || p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().contains(&q))).collect();
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
    let mut open_dir = None;
    let mut add = None;
    egui::ScrollArea::vertical().id_salt(("files", loops)).auto_shrink([false, false]).show_rows(&mut child, ROW, entries.len(), |ui, range| {
        for i in range {
            let (path, is_dir) = &entries[i];
            let (row, resp) = ui.allocate_exact_size(vec2(list.width(), ROW), Sense::click());
            let pp = ui.painter();
            let sel = app.files_selected.as_ref() == Some(path);
            if sel {
                pp.rect_filled(row, 0.0, look::accent().gamma_multiply(0.45));
            } else if resp.hovered() {
                pp.rect_filled(row, 0.0, look::lane_alt());
            }
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let glyph = if *is_dir { "▸" } else if is_midi(path) { "♪" } else { "∿" };
            pp.text(pos2(row.min.x + 12.0, row.center().y), Align2::LEFT_CENTER, glyph, look::regular(12.0), look::text_dim());
            pp.text(pos2(row.min.x + 30.0, row.center().y), Align2::LEFT_CENTER, name, look::regular(12.5), look::text());
            if resp.clicked() {
                app.files_selected = Some(path.clone());
                if !*is_dir && !is_midi(path) {
                    app.preview_file(path);
                }
            }
            if resp.double_clicked() {
                if *is_dir {
                    open_dir = Some(path.clone());
                } else {
                    add = Some(path.clone());
                }
            }
        }
    });
    if let Some(d) = open_dir {
        app.files_dir = Some(d);
        app.files_search.clear();
    }
    if let Some(f) = add {
        app.import_file(&f);
    }
}

fn is_midi(p: &Path) -> bool {
    p.extension().is_some_and(|e| MIDI_EXT.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

fn wanted(p: &Path) -> bool {
    p.extension().is_some_and(|e| {
        let e = e.to_string_lossy().to_lowercase();
        AUDIO_EXT.contains(&e.as_str()) || MIDI_EXT.contains(&e.as_str())
    })
}

fn list_dir(d: &Path) -> Vec<(PathBuf, bool)> {
    let Ok(rd) = std::fs::read_dir(d) else { return Vec::new() };
    let mut v: Vec<(PathBuf, bool)> = rd.flatten().filter(|e| !e.file_name().to_string_lossy().starts_with('.')).map(|e| (e.path(), e.path().is_dir())).filter(|(p, dir)| *dir || wanted(p)).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.file_name().cmp(&b.0.file_name())));
    v
}

pub(crate) fn walk(d: &Path, out: &mut Vec<PathBuf>, depth: u32) {
    let Ok(rd) = std::fs::read_dir(d) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth > 0 {
                walk(&p, out, depth - 1);
            }
        } else if wanted(&p) && out.len() < 5000 {
            out.push(p);
        }
    }
    out.sort();
}

#[cfg(test)]
mod tab_tests {
    use egui::{pos2, vec2, Rect};

    fn click_at(at: egui::Pos2) -> usize {
        let ctx = egui::Context::default();
        let r = Rect::from_min_size(pos2(10.0, 8.0), vec2(400.0, 24.0));
        let mut cur = 0usize;
        let mut frame = |events: Vec<egui::Event>, cur: &mut usize| {
            let input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 400.0))), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                let resps = super::tabs(ui, r, "t", &["Events", "Markers", "Tempo", "Signature"], cur);
                assert_eq!(resps.len(), 4);
            });
            out.textures_delta.clear();
        };
        frame(vec![egui::Event::PointerMoved(at)], &mut cur);
        frame(vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }], &mut cur);
        frame(vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }], &mut cur);
        cur
    }

    #[test]
    fn every_list_tab_is_clickable() {
        let r = Rect::from_min_size(pos2(10.0, 8.0), vec2(400.0, 24.0));
        for i in 0..4 {
            assert_eq!(click_at(super::tab_rect(r, 4, i).center()), i);
        }
    }
}
