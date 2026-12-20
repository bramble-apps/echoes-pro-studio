//! The Piano Roll (Logic Pro 13's editor pane): tabs (Piano Roll, Score, Smart Tempo), the
//! local menus, the keyboard on the left (C3 marked) and the grid with the selected region's
//! notes, coloured by velocity as Logic does (blue soft → green → yellow → red loud). The wheel
//! scrolls the pitches, Shift + wheel the time, ⌘ + wheel or a pinch zooms; a click on a key
//! plays it.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};

use crate::app::App;
use crate::edit::Tool;
use crate::look;

pub(crate) const TABS_H: f32 = 40.0;
pub(crate) const RULER_H: f32 = 34.0;
pub(crate) const KEYS_W: f32 = 56.0;
/// The Drum Names table's width (View ▸ Drum Names).
const DRUM_TABLE_W: f32 = 150.0;

/// A Drum Names table row: the note number and the drum's name (General MIDI names; a pitch
/// with no drum: its note name).
pub fn drum_row(pitch: u8) -> String {
    format!("{pitch:>3}  {}", crate::stepseq::drum_name(pitch).map_or_else(|| crate::app::note_name(pitch), str::to_string))
}
/// The division lines show (and Smart snap uses them) once they're this far apart (points;
/// lg_core::regions::snap_grid's min_px as rollsnap.rs passes it).
const DIVISION_MIN_PX: f32 = 8.0;
/// Logic's Piano Roll bar: 40 pt (ui-tracks-with-pianoroll.png).
pub(crate) const LOCAL_H: f32 = 40.0;
pub(crate) const ROLL_INSPECTOR_W: f32 = 220.0;
/// A row's height (points): 13 at the usual zoom; Option + wheel, a vertical pinch or
/// Zoom Vertical In/Out (⌘↓/⌘↑ with the Piano Roll focused) change it.
static ROW_BITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x4150_0000); // 13.0
const ROW_MIN: f32 = 5.0;
const ROW_MAX: f32 = 48.0;

/// The grid's height when last drawn (the key commands zoom around its middle).
static GRID_H: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x43c8_0000); // 400.0

/// Rows from the grid's top to its middle.
pub(crate) fn half_rows() -> f32 {
    (f32::from_bits(GRID_H.load(std::sync::atomic::Ordering::Relaxed)) / row_h() / 2.0).max(1.0)
}

/// The Piano Roll's row height now.
pub(crate) fn row_h() -> f32 {
    f32::from_bits(ROW_BITS.load(std::sync::atomic::Ordering::Relaxed))
}

/// Sets the row height (kept between 5 and 48 points).
pub(crate) fn set_row(h: f32) {
    ROW_BITS.store(h.clamp(ROW_MIN, ROW_MAX).to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// Vertical zoom by `factor`, keeping the pitch `rows_down` rows below `top` in place: the new
/// top (pitch at the top edge).
pub(crate) fn zoom_rows(top: f32, rows_down: f32, factor: f32) -> f32 {
    let old = row_h();
    set_row(old * factor);
    let keep = top - rows_down;
    (keep + rows_down * old / row_h()).clamp(12.0, 127.0)
}

pub fn show(app: &mut App, ui: &mut egui::Ui, area: Rect) {
    // (View ▸ Link off: the Piano Roll keeps its region; rolllink.rs)
    let real = crate::rolllink::enter(app, false);
    // (several MIDI regions selected: their notes together; rollmulti.rs)
    crate::rollmulti::show(app, ui, area, show_linked);
    crate::rolllink::leave(app, false, real);
}

fn show_linked(app: &mut App, ui: &mut egui::Ui, area: Rect) {
    // (the key focus, the area clicked last: focus.rs)
    let p = ui.painter_at(area);
    p.rect_filled(area, 0.0, look::pane_bg());
    p.hline(area.x_range(), area.min.y, Stroke::new(1.0, look::line()));
    // the tabs: Piano Roll (on), Score, Smart Tempo
    let tabs = Rect::from_min_size(area.min, vec2(area.width(), TABS_H));
    crate::edpane::tabs(app, ui, tabs, crate::score::EditorTab::PianoRoll);
    // a drummer region's Manual tab: the way back to the Session Player
    if let Some((t, _)) = app.selected_region {
        if app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.kind == lg_core::TrackKind::Drummer) {
            let b = Rect::from_min_size(pos2(area.min.x + 10.0, area.min.y + 8.0), vec2(120.0, 24.0));
            if ui.put(b, egui::Button::new("‹ Session Player").corner_radius(6.0)).clicked() {
                app.drum_tab = 0;
            }
        }
    }
    let Some((ti, ri)) = app.selected_region else {
        // (a track with no regions: Logic's empty Piano Roll; nothing selected at all: the hint)
        if app.selected_track.is_some() {
            crate::edpane::empty_roll(app, ui, area, LOCAL_H, KEYS_W, RULER_H, row_h());
        } else {
            p.text(area.center(), Align2::CENTER_CENTER, "Select a MIDI region to see its notes", look::regular(14.0), look::text_dim());
        }
        return;
    };
    let Some((region, kind)) = app.project.as_ref().and_then(|pr| pr.tracks.get(ti)).and_then(|t| t.regions.get(ri).map(|r| (r.clone(), t.kind))) else { return };
    // an audio region: the audio editors (Audio Track Editor first, audioedit.rs)
    if region.audio.is_some() {
        crate::audioedit::show(app, ui, area);
        return;
    }
    // the local menus (Logic's Edit / Functions / View) and, at the left, the Piano Roll's own
    // inspector (Time Quantize, Strength, Swing, Scale Quantize, Velocity)
    let local = Rect::from_min_size(pos2(area.min.x, tabs.max.y), vec2(area.width(), LOCAL_H));
    p.rect_filled(local, 0.0, look::header_bg());
    p.hline(local.x_range(), local.max.y, Stroke::new(1.0, look::line()));
    // (laid out by its width: the buttons that don't fit are in "…"; barfit.rs)
    crate::barfit::roll_bar(app, ui, local);
    let mut left = area.min.x;
    if app.roll_inspector && area.width() > 520.0 {
        let ir = Rect::from_min_max(pos2(area.min.x, local.max.y), pos2(area.min.x + ROLL_INSPECTOR_W, area.max.y));
        inspector(app, ui, ir, ti, ri);
        left = ir.max.x + 1.0;
    }
    let tabs = Rect::from_min_max(pos2(left, tabs.min.y), pos2(tabs.max.x, tabs.max.y + LOCAL_H));
    // (the Piano Roll's own global tracks: globals.rs; shown with the S button at the left)
    let glob_h = crate::globals::strip_height(app, crate::globals::WIN_ROLL);
    let grid_top = tabs.max.y + glob_h + RULER_H;
    // the velocity lane (MIDI Draw) under the notes
    // (more lanes under it: Bramble's, rollextras.rs)
    let n_lanes = if app.midi.velocity_lane { 1 + app.rx.lanes.len() } else { 0 };
    // (the Automation/MIDI strip under them: rollauto.rs)
    let auto_h = crate::rollauto::height();
    let bottom = area.max.y - auto_h;
    let per_lane = crate::rollextras::lane_layout(n_lanes, bottom - grid_top, LANE_H);
    let lane_h = if app.midi.velocity_lane { per_lane * n_lanes as f32 } else { 0.0 };
    // (View ▸ Drum Names: a table of note numbers and drum names instead of the keyboard)
    let drum_names = app.midi.drum_names;
    let keys_w = if drum_names { DRUM_TABLE_W } else { KEYS_W };
    let drum_kit = crate::stepseq::is_drums(app, ti);
    // (a track routed to a mapped instrument: its note names beside the keyboard)
    let mapped = crate::envinst::mapped_names(app, ti);
    // (Drum Synth with Key Tracking on: a Root Key label beside its root key)
    let ds_root = drum_synth_root(app, ti);
    let lane = Rect::from_min_max(pos2(left + keys_w, bottom - lane_h), pos2(area.max.x, bottom - lane_h + per_lane));
    let keys = Rect::from_min_max(pos2(left, grid_top), pos2(left + keys_w, bottom - lane_h));
    let grid = Rect::from_min_max(pos2(keys.max.x, grid_top), pos2(area.max.x, bottom - lane_h));
    let ruler = Rect::from_min_max(pos2(grid.min.x, tabs.max.y + glob_h), pos2(grid.max.x, grid_top));
    let bar_t = app.bar_ticks() as f32;
    // Collapse Mode: only the pitches the region uses, one row each (highest first)
    let rows = Rows::new(app.midi.collapse.then(|| {
        let mut v: Vec<u8> = region.notes.iter().map(|n| n.pitch).collect();
        v.sort_unstable();
        v.dedup();
        v
    }), app.roll_top, grid.min.y);
    GRID_H.store(grid.height().max(1.0).to_bits(), std::sync::atomic::Ordering::Relaxed);
    // scrolling and zoom
    let hover = ui.input(|i| i.pointer.hover_pos()).is_some_and(|h| Rect::from_min_max(keys.min, area.max).contains(h));
    if hover {
        let (scroll, zoom, cmd, shift) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.command, i.modifiers.shift));
        let (alt, pointer_y) = ui.input(|i| (i.modifiers.alt, i.pointer.hover_pos().map_or(grid.center().y, |h| h.y)));
        if alt && !cmd && scroll.y != 0.0 {
            // (Option + wheel: vertical zoom, the pitch under the pointer kept in place)
            if !app.midi.collapse {
                app.roll_top = zoom_rows(app.roll_top, (pointer_y - grid.min.y) / row_h(), 1.0 + scroll.y * 0.003);
            }
        } else if cmd && scroll.y != 0.0 {
            app.roll_bar_w = (app.roll_bar_w * (1.0 + scroll.y * 0.003)).clamp(30.0, 3000.0);
        } else if (zoom - 1.0).abs() > 0.001 {
            app.roll_bar_w = (app.roll_bar_w * zoom).clamp(30.0, 3000.0);
        } else if shift {
            app.roll_scroll_x = (app.roll_scroll_x - scroll.y / app.roll_bar_w).max(0.0);
        } else {
            app.roll_scroll_x = (app.roll_scroll_x - scroll.x / app.roll_bar_w).max(0.0);
            if !app.midi.collapse {
                app.roll_top = (app.roll_top + scroll.y / row_h()).clamp(12.0, 127.0);
            }
        }
    }
    let rows = Rows { top: if app.midi.collapse { rows.top } else { app.roll_top }, ..rows };
    // (Catch: the view follows the playhead; Catch content by position: settings8.rs)
    crate::settings8::roll_catch(app, grid.width(), bar_t);
    let (sx, bw) = (app.roll_scroll_x, app.roll_bar_w);
    // (one time axis for drawing and clicks: rolltools.rs)
    let axis = crate::rolltools::Axis { left: grid.min.x, scroll: sx, bar_w: bw, bar_t };
    let x_of = move |tick: f32| axis.x_of(tick);
    let tick_at = move |x: f32| axis.tick_at(x);
    ui.data_mut(|d| d.insert_temp(egui::Id::unique("roll-axis"), axis));
    let ppt = bw / bar_t;
    // (a physical pixel, in points; lines and note starts are drawn in the pixel their
    // position falls in, so a click in that pixel is on them)
    let px = 1.0 / ui.ctx().pixels_per_point();
    let px_floor = move |x: f32| (x / px).floor() * px;
    let gp = ui.painter_at(grid);
    let kp = ui.painter_at(keys);
    // (the key held down with the mouse: drawn darker, issue 6)
    let held_id = ui.scope_id().with("held-key");
    let held: Option<u8> = ui.data(|d| d.get_temp(held_id)).flatten();
    // the keyboard's white keys under everything
    kp.rect_filled(keys, 0.0, if rows.collapsed.is_some() || drum_names { look::header_bg() } else { Color32::from_gray(0xee) });
    let key = app.project.as_ref().map(|pr| pr.key.clone()).unwrap_or_else(|| "C major".into());
    let scale = scale_of(&key);
    // rows: black-key rows darker; with the scale guides, the key's notes lighter
    // (Settings ▸ View ▸ Editors ▸ Bright background: a light grid)
    let bright = crate::prefs::bright_editors();
    if bright {
        gp.rect_filled(grid, 0.0, Color32::from_gray(0xd8));
    }
    for (row, pitch) in rows.visible(grid.height()) {
        let y = rows.y_of_row(row);
        let row_r = Rect::from_min_max(pos2(grid.min.x, y - row_h()), pos2(grid.max.x, y));
        let black = matches!(pitch % 12, 1 | 3 | 6 | 8 | 10);
        if app.midi.scale_guides {
            if scale[(pitch % 12) as usize] {
                gp.rect_filled(row_r, 0.0, look::accent().gamma_multiply(if pitch % 12 == scale_root(&key) { 0.16 } else { 0.07 }));
            } else {
                gp.rect_filled(row_r, 0.0, look::lane_alt());
            }
        } else if black {
            gp.rect_filled(row_r, 0.0, if bright { Color32::from_gray(0xc6) } else { look::lane_alt() });
        }
        if pitch % 12 == 0 || rows.collapsed.is_some() {
            gp.hline(grid.x_range(), y, Stroke::new(1.0, if rows.collapsed.is_some() { look::grid_line() } else { look::line() }));
        }
        // the keyboard (Collapse Mode: the note names, one per row)
        let key_r = Rect::from_min_max(pos2(keys.min.x, y - row_h()), pos2(keys.max.x, y));
        if drum_names {
            kp.hline(keys.x_range(), y, Stroke::new(1.0, look::line()));
            kp.text(pos2(keys.min.x + 4.0, key_r.center().y), Align2::LEFT_CENTER, drum_row(pitch), egui::FontId::monospace(9.5), look::text());
        } else if rows.collapsed.is_some() {
            kp.hline(keys.x_range(), y, Stroke::new(1.0, look::line()));
            kp.text(pos2(keys.max.x - 4.0, key_r.center().y), Align2::RIGHT_CENTER, crate::app::note_name(pitch), look::regular(9.5), look::text());
        } else if black {
            kp.rect_filled(Rect::from_min_max(key_r.min, pos2(keys.min.x + KEYS_W * 0.62, key_r.max.y)), 1.5, Color32::from_gray(if held == Some(pitch) { 0x55 } else { 0x1a }));
        } else {
            if held == Some(pitch) {
                // a white key reaches into the black keys' halves beside it
                let up = if matches!(pitch % 12, 4 | 11) { 0.0 } else { row_h() * 0.5 };
                let down = if matches!(pitch % 12, 0 | 5) { 0.0 } else { row_h() * 0.5 };
                // (past the black keys only, so a black key drawn first stays on top)
                let lit = Color32::from_gray(0xc4);
                let bx = keys.min.x + KEYS_W * 0.62;
                kp.rect_filled(key_r, 0.0, lit);
                kp.rect_filled(Rect::from_min_max(pos2(bx, key_r.min.y - up), pos2(keys.max.x, key_r.max.y + down)), 0.0, lit);
            }
            if matches!(pitch % 12, 0 | 5) {
                // the line under C and F (between two white keys)
                kp.hline(keys.x_range(), y, Stroke::new(1.0, Color32::from_gray(0x9a)));
            } else {
                // the line between this white key and the one below, through the black key
                // between them (issue 6: the white keys ran into each other)
                kp.hline(keys.min.x + KEYS_W * 0.62..=keys.max.x, y + row_h() * 0.5, Stroke::new(1.0, Color32::from_gray(0xb4)));
            }
        }
        // a Sampler's key labels to the right of the keyboard
        let key_label = mapped.as_ref().and_then(|m| m.get(pitch as usize).cloned()).filter(|n| !n.is_empty()).or_else(|| crate::samplerlabels::label(app, ti, pitch)).or_else(|| (ds_root == Some(pitch)).then(|| "Root Key".to_string()));
        if let Some(l) = key_label.as_deref().filter(|_| !drum_names) {
            gp.text(pos2(grid.min.x + 3.0, key_r.center().y), Align2::LEFT_CENTER, l, look::regular(8.5), look::text_dim());
        } else
        // a drum kit's note names beside the keyboard
        if drum_kit && !drum_names {
            if let Some(n) = crate::stepseq::drum_name(pitch) {
                gp.text(pos2(grid.min.x + 3.0, key_r.center().y), Align2::LEFT_CENTER, n, look::regular(8.5), look::text_dim());
            }
        }
        if pitch % 12 == 0 && rows.collapsed.is_none() && !drum_names {
            kp.text(pos2(keys.max.x - 3.0, key_r.center().y), Align2::RIGHT_CENTER, format!("C{}", pitch / 12 - 2), look::semibold(9.5), Color32::from_gray(0x40));
        }
        let kr = ui.interact(key_r, ui.scope_id().with(("key", pitch)), Sense::click_and_drag());
        crate::menus::context_menu(app, &kr, "pianoroll-keyboard");
        // a key selects the region's notes of its pitch; Shift-click adds another pitch's notes;
        // a drag over keys: the notes of that pitch range (Logic)
        let kid = ui.scope_id().with("key-anchor");
        if kr.clicked() {
            let shift = ui.input(|i| i.modifiers.shift);
            if shift {
                // Shift-click more keys: the notes of each clicked pitch join the selection
                for i in notes_in_pitch_range(&region.notes, pitch, pitch) {
                    if !app.selected_notes.contains(&i) {
                        app.selected_notes.push(i);
                    }
                }
                app.selected_notes.sort_unstable();
            } else {
                app.selected_notes = notes_in_pitch_range(&region.notes, pitch, pitch);
                ui.data_mut(|d| d.insert_temp(kid, pitch));
            }
        }
        if kr.dragged() {
            if let Some(pp) = kr.interact_pointer_pos() {
                app.selected_notes = notes_in_pitch_range(&region.notes, pitch, rows.pitch_at(pp.y));
            }
        }
    }
    // the keyboard plays as the Play Surface does: a key sounds while the mouse holds it, and a
    // drag along the keys plays each key it passes (issue 7)
    let (down, pressed, pos) = ui.input(|i| (i.pointer.primary_down(), i.pointer.primary_pressed(), i.pointer.interact_pos()));
    let over_keys = pos.is_some_and(|p| keys.contains(p)) && ui.rect_contains_pointer(keys);
    let want = held_key(held, down, pressed && over_keys, pos.map(|p| rows.pitch_at(p.y.clamp(keys.min.y + 1.0, keys.max.y - 1.0))));
    if want != held {
        let mut e = app.engine.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(h) = held {
            e.live_note(ti, h, 0);
        }
        if let Some(w) = want {
            e.live_note(ti, w, 100);
        }
        drop(e);
        ui.data_mut(|d| d.insert_temp(held_id, want));
        ui.ctx().request_repaint();
    }
    // bars and beats
    let rp = ui.painter_at(ruler);
    rp.rect_filled(ruler, 0.0, look::header_bg());
    crate::globals::editor_strip(app, ui, Rect::from_min_max(pos2(left, tabs.max.y), pos2(area.max.x, tabs.max.y + glob_h)), grid.min.x, sx, bw, crate::globals::WIN_ROLL);
    crate::globals::editor_button(app, ui, Rect::from_min_size(pos2(left + 10.0, tabs.max.y + glob_h + (RULER_H - 24.0) / 2.0), vec2(32.5, 24.0)), crate::globals::WIN_ROLL);
    let beats = app.project.as_ref().map_or(4, |p| p.signature.0) as i32;
    let first = app.roll_scroll_x.floor() as i32;
    let division = (lg_core::events::PPQ / 4) as f32;
    let division_w = division * ppt;
    for b in first..first + (grid.width() / app.roll_bar_w).ceil() as i32 + 1 {
        for k in 0..beats {
            let x = x_of(b as f32 * bar_t + k as f32 * bar_t / beats as f32);
            let strong = k == 0;
            gp.vline(x, grid.y_range(), Stroke::new(1.0, if strong { look::line() } else { look::grid_line() }));
            // the divisions between the beats, where Smart snap puts notes (as Logic: shown
            // once they're far enough apart to snap to)
            if division_w >= DIVISION_MIN_PX {
                let n = (bar_t / beats as f32 / division).round() as i32;
                for d in 1..n {
                    let xd = x_of(b as f32 * bar_t + k as f32 * bar_t / beats as f32 + d as f32 * division);
                    gp.vline(xd, grid.y_range(), Stroke::new(1.0, look::grid_line().gamma_multiply(0.5)));
                }
            }
            if strong {
                rp.text(pos2(x + 3.0, ruler.min.y + 7.0), Align2::LEFT_CENTER, format!("{}", b + 1), look::semibold(11.0), look::text());
            } else if app.roll_bar_w > 160.0 {
                rp.text(pos2(x + 3.0, ruler.min.y + 7.0), Align2::LEFT_CENTER, format!("{} {}", b + 1, k + 1), look::regular(10.0), look::text_dim());
            }
        }
    }
    // the region's span, its header strip
    let rx0 = x_of(region.start as f32);
    let rx1 = x_of((region.start + region.length) as f32);
    let base = look::region_color(kind);
    gp.rect_filled(Rect::from_min_max(pos2(rx0, grid.min.y), pos2(rx1, grid.max.y)), 0.0, base.gamma_multiply(0.06));
    let strip = Rect::from_min_max(pos2(rx0, ruler.center().y + 1.0), pos2(rx1, ruler.max.y - 1.0));
    rp.rect_filled(strip, 3.0, look::mix(base, Color32::WHITE, 0.45));
    rp.text(pos2(strip.min.x + 6.0, strip.center().y), Align2::LEFT_CENTER, &region.name, look::regular(11.0), Color32::from_rgb(0x10, 0x30, 0x10));
    // notes: click selects (Shift adds), drag moves (snapped to 1/16; Shift: free; Option:
    // copies), the right edge resizes, double-click on the grid adds a 1/16 note, Delete removes
    // the selection; the other tools as Logic's (Pencil, Eraser, Scissors, Join, Quantize,
    // Velocity, Brush)
    let bg = ui.interact(grid, ui.scope_id().with("roll-bg"), Sense::click_and_drag());
    // (a click or a drag starts where the button went down, not where egui reports it: a few
    // points on for a drag, the release for a click)
    let press = crate::rolltools::press_pos(ui, &bg);
    // the menu bar's info display: the pitch and position under the pointer (barfit.rs)
    let hover = ui.input(|i| i.pointer.hover_pos()).filter(|p| grid.contains(*p)).map(|p| (rows.pitch_at(p.y), tick_at(p.x).max(0.0) as u32));
    ui.ctx().data_mut(|d| match hover {
        Some(h) => {
            d.insert_temp(info_id(), h);
        }
        None => d.remove::<(u8, u32)>(info_id()),
    });
    let snap_at = |app: &App, ctx: &egui::Context, x: f32| axis.snap_floor(x, crate::rollsnap::grid(app, ctx, ppt), px);
    if bg.secondary_clicked() {
        if let Some(pp) = bg.interact_pointer_pos() {
            app.midi.grid_click = Some((tick_at(pp.x).max(0.0) as u32, rows.pitch_at(pp.y)));
        }
    }
    crate::menus::context_menu(app, &bg, "pianoroll-empty-grid");
    let tool = app.roll_tool;
    let mut pressed_note = None;
    let sixteenth = lg_core::events::PPQ as f32 / 4.0;
    let shift_down = ui.input(|i| i.modifiers.shift);
    // Bramble's ghost notes: the other regions' notes faintly behind
    crate::rollextras::draw_ghosts(app, &gp, grid, ti, ri, &x_of, &tick_at, &|pitch| rows.note_y(pitch), row_h());
    let mut note_rects: Vec<(usize, Rect)> = Vec::new();
    for (k, n) in region.notes.iter().enumerate() {
        let Some(y) = rows.note_y(n.pitch) else { continue };
        // (its start in the same pixel as the grid line it's on)
        let (x0, x1) = (px_floor(x_of(n.pos as f32)), px_floor(x_of((n.pos + n.len) as f32)));
        let r = Rect::from_min_max(pos2(x0, y - row_h() + 1.5), pos2(x1.max(x0 + 3.0), y - 1.5));
        if !r.intersects(grid) {
            continue;
        }
        note_rects.push((k, r));
        let selected = app.selected_notes.contains(&k);
        let c = if app.artic.color_by { crate::artic::color(crate::artic::note_artic(&region, n)) } else { note_color(app.midi.note_color, n, base) };
        // (muted notes grey, as Logic's)
        let c = if n.muted { Color32::from_gray(120) } else { c };
        gp.rect_filled(r, 2.0, if selected { look::mix(c, Color32::WHITE, 0.45) } else { c });
        gp.rect_stroke(r, 2.0, Stroke::new(if selected { 1.6 } else { 1.0 }, if selected { Color32::WHITE } else { look::mix(c, Color32::BLACK, 0.45) }), egui::StrokeKind::Inside);
        // the velocity bar inside, as Logic draws it; or the note's name (View ▸ Note Labels)
        if app.midi.note_labels && r.width() > 22.0 {
            // the pitch, and the velocity where there's room
            let label = if r.width() > 44.0 { format!("{} {}", crate::app::note_name(n.pitch), n.velocity) } else { crate::app::note_name(n.pitch) };
            gp.text(pos2(r.min.x + 3.0, r.center().y), Align2::LEFT_CENTER, label, look::semibold(9.0), Color32::from_gray(0x10));
        } else if r.width() > 8.0 {
            let w = (r.width() - 4.0) * n.velocity as f32 / 127.0;
            gp.hline(r.min.x + 2.0..=r.min.x + 2.0 + w, r.center().y, Stroke::new(1.0, look::mix(c, Color32::BLACK, 0.5)));
        }
        // (the Brush and the Eraser drag over notes: the grid takes their drags, rolltools.rs)
        let sense = if matches!(tool, Tool::Brush | Tool::Eraser) { Sense::click() } else { Sense::click_and_drag() };
        let resp = ui.interact(r.intersect(grid), ui.scope_id().with(("note", k)), sense);
        if resp.secondary_clicked() && !app.selected_notes.contains(&k) {
            app.selected_notes = vec![k];
        }
        crate::menus::context_menu(app, &resp, "pianoroll-note");
        // (the right edge resizes, the left edge too: the note's start moves, its end stays)
        if resp.hovered() && matches!(tool, Tool::Pointer | Tool::Pencil | Tool::Finger) && resp.hover_pos().and_then(|h| note_edge(r, h.x)).is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if resp.clicked() || resp.drag_started() {
            // (where the button went down decides, not where egui reports the drag a few points
            // on, often already off the edge or the note: issue 22)
            let at = ui.input(|i| i.pointer.press_origin()).filter(|o| r.expand(1.0).contains(*o)).or(resp.interact_pointer_pos());
            let edge = at.and_then(|p| note_edge(r, p.x));
            pressed_note = Some((k, resp.drag_started(), at, edge == Some(true), edge == Some(false)));
        }
        // a double-click: the note in the Event Float (Logic)
        if resp.double_clicked() && matches!(tool, Tool::Pointer | Tool::Pencil) {
            app.selected_notes = vec![k];
            if ui.input(|i| i.modifiers.alt) {
                // Option-double-click: a Score Editor window with the note selected (scorewin.rs)
                crate::scorewin::open(ui.ctx(), ui.ctx().pointer_latest_pos());
            } else {
                crate::evlist::open_float(ui.ctx());
            }
        }
        if resp.dragged() {
            let pp = resp.interact_pointer_pos();
            match (app.midi.roll_drag.clone(), pp) {
                (Some(RollDrag::Velocity { from_y, orig, targets }), Some(pp)) => {
                    let d = ((from_y - pp.y) / 2.0).round() as i32;
                    // (Option-Shift: every selected note to the pressed note's velocity)
                    let same = ui.input(|i| i.modifiers.alt && i.modifiers.shift);
                    let to = orig.get(k).map(|o| (o.velocity as i32 + d).clamp(1, 127) as u8);
                    // (as a group they stop at a limit; Option: on past it)
                    let past = ui.input(|i| i.modifiers.alt && !i.modifiers.shift);
                    let olds: Vec<u8> = targets.iter().map(|&i| orig.get(i).map_or(64, |o| o.velocity)).collect();
                    let news = dragged_velocities(&olds, d, past);
                    if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(ti)?.regions.get_mut(ri)) {
                        for (j, &i) in targets.iter().enumerate() {
                            if let Some(n) = rg.notes.get_mut(i) {
                                n.velocity = match (same, to) {
                                    (true, Some(v)) => v,
                                    _ => news[j],
                                };
                            }
                        }
                        if let Some(n) = rg.notes.get(k) {
                            app.help_tag = Some(vec![("Velocity:".into(), format!("{}", n.velocity))]);
                        }
                    }
                }
                (Some(RollDrag::Resize { from_x, orig, targets, left }), Some(pp)) => {
                    let sig = app.project.as_ref().map_or((4, 4), |p| p.signature);
                    let (ctrl, alt, shift) = ui.input(|i| (i.modifiers.ctrl, i.modifiers.alt, i.modifiers.shift));
                    let raw = tick_at(pp.x) - tick_at(from_x);
                    // (Option or Control alone: finer, by ticks, the grid ignored)
                    let dt = if (alt || ctrl) && !shift { raw.round() } else { crate::rollsnap::length_delta(app, ui.ctx(), raw, ppt) };
                    if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(ti)?.regions.get_mut(ri)) {
                        let pressed = orig.get(k).map(|o| (o.pos, (o.len as f32 + dt).max(1.0) as u32));
                        for &i in &targets {
                            if let (Some(o), Some(n)) = (orig.get(i), rg.notes.get_mut(i)) {
                                if left {
                                    (n.pos, n.len) = left_resized(o.pos, o.len, dt);
                                } else {
                                    n.len = resized_len((o.pos, o.len), pressed, dt, shift, alt);
                                }
                            }
                        }
                        if let Some(n) = rg.notes.get(k) {
                            app.help_tag = Some(vec![("Length:".into(), crate::app::bbdt_len(n.len, sig))]);
                        }
                    }
                }
                _ => {}
            }
            if let (Some(crate::app::Drag::Notes { from_tick, from_pitch, .. }), Some(pp)) = (app.drag, pp) {
                let tick = tick_at(pp.x);
                let pitch = rows.row_at(pp.y);
                let orig = app.drag_notes.clone();
                // (the info display shows the dragged note's starting pitch)
                if let Some(o) = orig.get(k) {
                    ui.ctx().data_mut(|d| d.insert_temp(info_id(), (o.pitch, tick.max(0.0) as u32)));
                }
                // (snapped by the pressed note: rollsnap.rs)
                let o_pos = orig.get(k).map_or(from_tick, |n| n.pos as f32);
                let dt = crate::rollsnap::delta(app, ui.ctx(), o_pos, tick - from_tick, ppt);
                let dp = (pitch - from_pitch).round() as i32;
                // (Settings ▸ General ▸ Editing ▸ Limit Dragging to One Direction In: Piano Roll)
                let (dt, dp) = match crate::prefs::roll_drag_axis(app, ui) {
                    Some(true) => (dt, 0),
                    Some(false) => (0.0, dp),
                    None => (dt, dp),
                };
                let sel = app.selected_notes.clone();
                let sig = app.project.as_ref().map_or((4, 4), |p| p.signature);
                if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(ti)).and_then(|t| t.regions.get_mut(ri)) {
                    for &i in &sel {
                        if let (Some(o), Some(n)) = (orig.get(i), rg.notes.get_mut(i)) {
                            n.pos = (o.pos as f32 + dt).max(0.0) as u32;
                            n.pitch = rows.shift_pitch(o.pitch, dp);
                        }
                    }
                    // Logic's help tag: the pressed note's position, length and pitch, with the
                    // pitch's deviation in semitones (+2, -1)
                    if let (Some(n), Some(o)) = (rg.notes.get(k), orig.get(k)) {
                        let mut tag = vec![("Position:".into(), crate::app::bbdt(n.pos, sig)), ("Length:".into(), crate::app::bbdt_len(n.len, sig)), ("Pitch:".into(), pitch_with_deviation(n.pitch, o.pitch))];
                        // (a note with an articulation: its name too)
                        if let Some(id) = crate::artic::note_artic(rg, n) {
                            let name = app.artic.tracks.get(&ti).and_then(|s| s.artic(id)).map_or(format!("ID {id}"), |a| a.name.clone());
                            tag.push(("Articulation:".into(), name));
                        }
                        app.help_tag = Some(tag);
                    }
                }
            }
        }
        if resp.drag_stopped() {
            // (Functions ▸ Include Non-Note MIDI Events: the events under the notes followed)
            if let Some(crate::app::Drag::Notes { copy, .. }) = app.drag {
                let (orig, sel) = (app.drag_notes.clone(), app.selected_notes.clone());
                crate::roll8::after_note_drag(app, ti, ri, &orig, &sel, copy);
            }
            app.drag = None;
            app.rp.axis = None;
            app.midi.roll_drag = None;
            // (an edited note becomes the default note: the next one made copies it)
            set_default_from(app, ti, ri, k);
            app.load_engine();
        }
    }
    #[cfg(test)]
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("test-roll-note-rects"), note_rects.clone()));
    if let Some((k, drag, pp, near_end, near_start)) = pressed_note {
        let shift = ui.input(|i| i.modifiers.shift);
        if shift && !drag && matches!(tool, Tool::Pointer | Tool::Pencil | Tool::Velocity) {
            if let Some(i) = app.selected_notes.iter().position(|x| *x == k) {
                app.selected_notes.remove(i);
            } else {
                app.selected_notes.push(k);
            }
        } else if !app.selected_notes.contains(&k) {
            app.selected_notes = vec![k];
        }
        let click_tick = pp.map(|p| tick_at(p.x));
        // (a note clicked with the Pencil becomes the default note)
        if tool == Tool::Pencil {
            set_default_from(app, ti, ri, k);
        }
        // Control-Command while dragging on a note (Ctrl+Alt+Shift on Linux, by keymap's
        // substitution rule: Ctrl+Alt is Logic's Control-Option Zoom): the Velocity tool
        let tool = if drag && ui.input(|i| crate::keymap::held(i.modifiers, crate::keymap::pointer_press("Control-Command", &["Control-Option"]))) { Tool::Velocity } else { tool };
        match tool {
            Tool::Eraser => app.delete_selection(),
            // Mute: the clicked note's new state for every selected note (Logic)
            Tool::Mute if !drag => {
                let on = !region.notes.get(k).is_some_and(|n| n.muted);
                crate::midifunc::edit(app, "Mute Notes", |notes, sel, _| {
                    for &i in sel.iter() {
                        if let Some(n) = notes.get_mut(i) {
                            n.muted = on;
                        }
                    }
                });
            }
            // Solo: the note plays
            Tool::Solo => {
                if let Some(n) = region.notes.get(k) {
                    crate::roll8::hear(app, ti, n.pitch, n.velocity);
                }
            }
            Tool::Scissors if !drag => {
                if let Some(t) = click_tick {
                    let at = crate::rollsnap::round(app, ui.ctx(), t, ppt) as u32;
                    crate::midifunc::edit(app, "Split Notes", |notes, sel, _| {
                        lg_core::functions::split_notes(notes, sel, &[at]);
                    });
                }
            }
            Tool::Glue if !drag => {
                crate::midifunc::edit(app, "Join Notes", |notes, sel, _| {
                    lg_core::functions::join_notes(notes, sel);
                });
            }
            Tool::Quantize if !drag => {
                let (g, s, w) = (if app.roll_quantize > 0 { app.roll_quantize } else { sixteenth as u32 }, app.roll_strength, app.roll_swing);
                crate::midifunc::edit(app, "Quantize", |notes, sel, i| lg_core::functions::quantize_value_q(notes, sel, i.start, g, s, w));
            }
            Tool::Velocity if drag => {
                if let Some(pp) = pp {
                    app.checkpoint("Change Velocity");
                    let orig = app.project.as_ref().and_then(|p| p.tracks.get(ti)?.regions.get(ri)).map(|r| r.notes.clone()).unwrap_or_default();
                    app.midi.roll_drag = Some(RollDrag::Velocity { from_y: pp.y, orig, targets: app.selected_notes.clone() });
                }
            }
            Tool::Pointer | Tool::Pencil | Tool::Finger if drag && (near_end || near_start || tool == Tool::Finger) => {
                if let Some(pp) = pp {
                    app.checkpoint("Resize Notes");
                    let orig = app.project.as_ref().and_then(|p| p.tracks.get(ti)?.regions.get(ri)).map(|r| r.notes.clone()).unwrap_or_default();
                    app.midi.roll_drag = Some(RollDrag::Resize { from_x: pp.x, orig, targets: app.selected_notes.clone(), left: near_start });
                }
            }
            _ if drag && !matches!(tool, Tool::Mute | Tool::Solo | Tool::Zoom) => {
                if let Some(pp) = pp {
                    let copy = ui.input(|i| i.modifiers.alt);
                    app.checkpoint(if copy { "Copy Notes" } else { "Move Notes" });
                    if copy {
                        // the copies are what moves; the originals stay where they were
                        if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(ti)).and_then(|t| t.regions.get_mut(ri)) {
                            let mut new_sel = Vec::new();
                            for &i in &app.selected_notes {
                                if let Some(n) = rg.notes.get(i).copied() {
                                    rg.notes.push(n);
                                    new_sel.push(rg.notes.len() - 1);
                                }
                            }
                            app.selected_notes = new_sel;
                        }
                    }
                    app.drag_notes = app.project.as_ref().and_then(|p| p.tracks.get(ti)).and_then(|t| t.regions.get(ri)).map(|r| r.notes.clone()).unwrap_or_default();
                    app.drag = Some(crate::app::Drag::Notes { from_tick: tick_at(pp.x), from_pitch: rows.row_at(pp.y), copy });
                }
            }
            _ => {}
        }
    } else if bg.drag_started() && crate::lanedrag::tool_for(tool, ui.input(|i| i.modifiers)) == Tool::Zoom {
        // the Zoom tool, or Option / Control-Option over the background: drag a rectangle to
        // zoom to it
        if let Some(pp) = press {
            app.midi.roll_drag = Some(RollDrag::Zoom { from: pp });
        }
    } else if bg.drag_started() && matches!(tool, Tool::Pointer | Tool::Marquee | Tool::Eraser | Tool::Quantize) {
        // Pointer: a rubber band selects the notes it touches (Shift: adds to the selection);
        // Eraser: the notes dragged over go
        if let Some(pp) = bg.interact_pointer_pos() {
            if tool == Tool::Eraser {
                app.checkpoint("Delete Notes");
                app.midi.roll_drag = Some(RollDrag::Erase);
            } else {
                let keep = if shift_down { app.selected_notes.clone() } else { Vec::new() };
                app.midi.roll_drag = Some(RollDrag::Band { from: pp, keep });
            }
        }
    } else if bg.drag_started() && matches!(tool, Tool::Brush | Tool::Pencil) {
        // Brush (and Pencil with Shift): paint notes (or the brush pattern) along the drag at
        // the Time Quantize steps; Pencil: a new note whose length follows the drag
        if let Some(pp) = press {
            let brush = tool == Tool::Brush || shift_down;
            app.checkpoint(if brush { "Brush Notes" } else { "Create Note" });
            let pitch = crate::rollsnap::scale_pitch(app, ui.ctx(), rows.pitch_at(pp.y));
            let step = if app.roll_quantize > 0 { crate::quantize::step(app.roll_quantize) } else { sixteenth as u32 };
            if !brush {
                let at = snap_at(app, ui.ctx(), pp.x) as u32;
                let (len, vel) = app.midi.default_note;
                let default_ch = app.midi.default_channel;
                if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(ti)?.regions.get_mut(ri)) {
                    rg.notes.push(lg_core::events::Note { channel: default_ch, pitch, velocity: vel, pos: at, len, muted: false });
                    app.selected_notes = vec![rg.notes.len() - 1];
                    app.midi.roll_drag = Some(RollDrag::Pencil { index: rg.notes.len() - 1, start: at });
                }
            } else {
                // (Pencil + Shift: every note on the pitch it started on)
                app.midi.roll_drag = Some(RollDrag::Brush { pitch, step, done: Vec::new(), last: None, fixed: tool == Tool::Pencil });
            }
        }
    }
    if bg.dragged() {
        if let (Some(drag), Some(pp)) = (app.midi.roll_drag.clone(), bg.interact_pointer_pos()) {
            match drag {
                RollDrag::Pencil { index, start } => {
                    let end = ((tick_at(pp.x) / sixteenth).ceil() * sixteenth).max(start as f32 + sixteenth) as u32;
                    if let Some(n) = app.project.as_mut().and_then(|p| p.tracks.get_mut(ti)?.regions.get_mut(ri)?.notes.get_mut(index)) {
                        n.len = end - start;
                    }
                }
                RollDrag::Band { from, keep } => {
                    let mut v = keep.clone();
                    for k in crate::rolltools::band(from, pp, &note_rects) {
                        if !v.contains(&k) {
                            v.push(k);
                        }
                    }
                    app.selected_notes = v;
                    let r = Rect::from_two_pos(from, pp);
                    gp.rect_filled(r, 0.0, Color32::from_white_alpha(24));
                    gp.rect_stroke(r, 0.0, Stroke::new(1.0, Color32::from_white_alpha(160)), egui::StrokeKind::Inside);
                }
                RollDrag::Zoom { from } => {
                    gp.rect_stroke(Rect::from_two_pos(from, pp), 0.0, Stroke::new(1.0, Color32::from_white_alpha(200)), egui::StrokeKind::Inside);
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ZoomIn);
                }
                RollDrag::Erase => {
                    if let Some(k) = crate::rolltools::hit(pp, &note_rects) {
                        if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(ti)?.regions.get_mut(ri)) {
                            if k < rg.notes.len() {
                                rg.notes.remove(k);
                            }
                        }
                        app.selected_notes.clear();
                    }
                }
                RollDrag::Brush { pitch, step, mut done, last, fixed } => {
                    // the pitch follows the pointer (Shift, or the Pencil: the first pitch)
                    let fixed = fixed || shift_down;
                    let row = if fixed { rows.row_of(pitch).map_or(rows.row_at(pp.y), |r| r + 0.5) } else { rows.row_at(pp.y) };
                    // (the first step where the button went down)
                    let (pp, row) = match (last, press) {
                        (None, Some(o)) => (o, if fixed { row } else { rows.row_at(o.y) }),
                        _ => (pp, row),
                    };
                    let steps = crate::rolltools::brush_steps(last, axis.snap_floor(pp.x, Some(step as f32), px) as u32, row, step);
                    let mut last = last;
                    for (at, row) in steps {
                        last = Some((at, row));
                        let pitch = if fixed { pitch } else { crate::rollsnap::scale_pitch(app, ui.ctx(), rows.pitch_at(rows.y_of_row(row.floor()) - crate::pianoroll::row_h() * 0.5)) };
                        if done.contains(&(at, pitch)) {
                            continue;
                        }
                        done.push((at, pitch));
                        let pattern = app.midi.brush.clone();
                        let vel = app.midi.default_note.1;
                        let sc = crate::rollsnap::scale_set(app, ui.ctx());
                        if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(ti)?.regions.get_mut(ri)) {
                            if pattern.is_empty() {
                                if !rg.notes.iter().any(|n| n.pos == at && n.pitch == pitch) {
                                    rg.notes.push(lg_core::events::Note { channel: app.midi.default_channel, pitch, velocity: vel, pos: at, len: (step * 3 / 4).max(1), muted: false });
                                }
                            } else {
                                // the pattern repeats every span (rounded to the step), its first
                                // note on the pointer's pitch
                                let span = pattern.iter().map(|n| n.pos + n.len).max().unwrap_or(step).div_ceil(step) * step;
                                if at % span.max(1) == 0 {
                                    let p0 = pattern[0].pitch as i32;
                                    for n in &pattern {
                                        let p = crate::rollsnap::to_scale(sc, (pitch as i32 + n.pitch as i32 - p0).clamp(0, 127) as u8);
                                        rg.notes.push(lg_core::events::Note { pos: at + n.pos, pitch: p, ..*n });
                                    }
                                }
                            }
                        }
                    }
                    app.midi.roll_drag = Some(RollDrag::Brush { pitch, step, done, last, fixed });
                }
                _ => {}
            }
        }
    }
    if bg.drag_stopped() {
        // (a note drawn with the Pencil: the default note now)
        if let Some(RollDrag::Pencil { index, .. }) = app.midi.roll_drag.clone() {
            set_default_from(app, ti, ri, index);
        }
        // (a zoom rectangle: its bars fill the grid's width, its top row goes to the top)
        if let (Some(RollDrag::Zoom { from }), Some(pp)) = (app.midi.roll_drag.clone(), ui.input(|i| i.pointer.interact_pos())) {
            let r = Rect::from_two_pos(from, pp);
            if r.width() > 4.0 {
                let (w, sx) = zoom_rect(app.roll_bar_w, app.roll_scroll_x, grid.min.x, grid.width(), r.min.x, r.max.x);
                app.roll_bar_w = w;
                app.roll_scroll_x = sx;
            }
            if r.height() > 4.0 {
                app.roll_top = (rows.pitch_at(r.min.y) as f32 + 1.0).clamp(12.0, 127.0);
            }
        }
        // (the Quantize tool dragged across notes: they're selected, then quantized)
        quantize_stroke_end(app, tool);
        app.midi.roll_drag = None;
        app.load_engine();
    }
    if pressed_note.is_none() && bg.double_clicked() && crate::rollmulti::leave_single() {
        // (one region of several shown: the background brings the others back)
    } else if pressed_note.is_none() && bg.double_clicked() {
        if let Some(pp) = press {
            let tick = snap_at(app, ui.ctx(), pp.x);
            let pitch = crate::rollsnap::scale_pitch(app, ui.ctx(), rows.pitch_at(pp.y));
            app.checkpoint("Create Note");
            if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(ti)).and_then(|t| t.regions.get_mut(ri)) {
                let (len, vel) = app.midi.default_note;
                let default_ch = app.midi.default_channel;
                rg.notes.push(lg_core::events::Note { channel: default_ch, pitch, velocity: vel, pos: tick.max(0.0) as u32, len, muted: false });
                app.selected_notes = vec![rg.notes.len() - 1];
            }
            app.load_engine();
        }
    } else if pressed_note.is_none() && bg.clicked() {
        if tool == Tool::Pencil {
            if let Some(pp) = press {
                // (Control-Shift: exactly where clicked, Snap ignored; else the grid line at or
                // before the Pencil's tip)
                let exact = ui.input(|i| i.modifiers.ctrl && i.modifiers.shift);
                let at = if exact { tick_at(pp.x).max(0.0) as u32 } else { snap_at(app, ui.ctx(), pp.x) as u32 };
                let pitch = crate::rollsnap::scale_pitch(app, ui.ctx(), rows.pitch_at(pp.y));
                let (len, vel) = app.midi.default_note;
                let default_ch = app.midi.default_channel;
                crate::midifunc::edit(app, "Create Note", |notes, sel, _| {
                    notes.push(lg_core::events::Note { channel: default_ch, pitch, velocity: vel, pos: at, len, muted: false });
                    *sel = vec![notes.len() - 1];
                });
            }
        } else if crate::lanedrag::tool_for(tool, ui.input(|i| i.modifiers)) == Tool::Zoom {
            // Zoom (the tool, or Option / Control-Option over the background): a click zooms
            // in around it, Option-click out
            if let Some(pp) = bg.interact_pointer_pos() {
                let at = tick_at(pp.x) / bar_t;
                let k = if ui.input(|i| i.modifiers.alt) { 1.0 / 1.5 } else { 1.5 };
                app.roll_bar_w = (app.roll_bar_w * k).clamp(30.0, 3000.0);
                app.roll_scroll_x = (at - (pp.x - grid.min.x) / app.roll_bar_w).max(0.0);
            }
        } else {
            app.selected_notes.clear();
        }
    }
    // Time Handles (Functions ▸ Time Handles, ⌃T): the selection's span in the ruler; dragging
    // an end stretches or squeezes the selected notes
    // Option-Shift-drag in the ruler's upper half: a Time Handles range (no need for Functions ▸
    // Time Handles)
    let band_row = Rect::from_min_max(ruler.min, pos2(ruler.max.x, ruler.center().y));
    if ui.input(|i| i.modifiers.alt && i.modifiers.shift) || matches!(app.midi.roll_drag, Some(RollDrag::Range { .. })) {
        let rr = ui.interact(band_row, ui.scope_id().with("time-handle-range"), Sense::drag());
        if rr.drag_started() {
            if let Some(pp) = rr.interact_pointer_pos() {
                app.midi.roll_drag = Some(RollDrag::Range { from: crate::rollsnap::round(app, ui.ctx(), tick_at(pp.x).max(0.0), ppt) as u32 });
            }
        }
        if let (true, Some(RollDrag::Range { from }), Some(pp)) = (rr.dragged(), app.midi.roll_drag.clone(), rr.interact_pointer_pos()) {
            let t = crate::rollsnap::round(app, ui.ctx(), tick_at(pp.x).max(0.0), ppt) as u32;
            app.midi.handle_range = range_between(from, t);
        }
        if rr.drag_stopped() {
            app.midi.roll_drag = None;
        }
    }
    // the cycle area in the ruler's upper half: drawn (yellow when on); a plain drag there sets
    // it, its ends on the Piano Roll's Snap (Shift: free), and turns Cycle on
    if !ui.input(|i| i.modifiers.alt && i.modifiers.shift) && !matches!(app.midi.roll_drag, Some(RollDrag::Range { .. })) {
        let (ca, cb) = app.cycle;
        if cb > ca {
            let c = Rect::from_min_max(pos2(x_of(ca as f32), band_row.min.y + 1.0), pos2(x_of(cb as f32), band_row.max.y - 1.0));
            let col = if app.cycle_on() { Color32::from_rgb(0xe8, 0xc2, 0x2c) } else { Color32::from_gray(0x80) };
            rp.rect_filled(c, 3.0, col.gamma_multiply(0.75));
        }
        let cr = ui.interact(band_row, ui.scope_id().with("roll-cycle"), Sense::drag());
        let snapped = |app: &App, x: f32| if shift_down { tick_at(x).max(0.0) } else { crate::rollsnap::round(app, ui.ctx(), tick_at(x).max(0.0), ppt) } as u32;
        if cr.drag_started() {
            if let Some(pp) = ui.input(|i| i.pointer.press_origin()) {
                let from = snapped(app, pp.x);
                ui.data_mut(|d| d.insert_temp(ui.id().with("roll-cycle-from"), from));
            }
        }
        if let (true, Some(pp), Some(from)) = (cr.dragged(), cr.interact_pointer_pos(), ui.data(|d| d.get_temp::<u32>(ui.id().with("roll-cycle-from")))) {
            let to = snapped(app, pp.x);
            if to != from {
                app.set_cycle((from.min(to), from.max(to)));
                if !app.cycle_on() {
                    app.toggle_cycle();
                }
            }
        }
    }
    let span = app.midi.handle_range.or_else(|| if app.midi.time_handles { lg_core::functions::span(&region.notes, &app.selected_notes) } else { None });
    if app.midi.handle_range.is_some() || (app.midi.time_handles && !app.selected_notes.is_empty()) {
        if let Some((a, b)) = span {
            let (xa, xb) = (x_of(a as f32), x_of(b as f32));
            let band = Rect::from_min_max(pos2(xa, ruler.min.y + 1.0), pos2(xb, ruler.center().y));
            // (a blue rectangle with a handle at each border, as Logic's)
            let blue = Color32::from_rgb(0x2f, 0x8c, 0xf0);
            rp.rect_filled(band, 2.0, blue.gamma_multiply(0.35));
            for (right, x) in [(false, xa), (true, xb)] {
                let h = Rect::from_center_size(pos2(x, band.center().y), vec2(9.0, band.height()));
                rp.rect_filled(h, 2.0, blue);
                gp.vline(x, grid.y_range(), Stroke::new(1.0, blue.gamma_multiply(0.6)));
                let hr = ui.interact(h.expand(3.0), ui.scope_id().with(("time-handle", right)), Sense::drag());
                if hr.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
                if hr.drag_started() {
                    // (the handle's lower part: the range's border moves, nothing is stretched)
                    let border = ui.input(|i| i.pointer.press_origin()).is_some_and(|pp| pp.y > band.center().y);
                    if border {
                        app.midi.roll_drag = Some(RollDrag::Border { right, span: (a, b) });
                    } else {
                        app.checkpoint("Time Handles");
                        app.midi.roll_drag = Some(RollDrag::Handle { right, span: (a, b), orig: region.notes.clone() });
                    }
                }
                if let (true, Some(RollDrag::Border { right, span }), Some(pp)) = (hr.dragged(), app.midi.roll_drag.clone(), hr.interact_pointer_pos()) {
                    let t = if shift_down { tick_at(pp.x).max(0.0) } else { crate::rollsnap::round(app, ui.ctx(), tick_at(pp.x).max(0.0), ppt) } as u32;
                    app.midi.handle_range = Some(border_moved(span, right, t));
                }
                if let (true, Some(RollDrag::Handle { right, span, orig }), Some(pp)) = (hr.dragged(), app.midi.roll_drag.clone(), hr.interact_pointer_pos()) {
                    let mut t = tick_at(pp.x).max(0.0);
                    // (snapped as the Snap pop-up says; Shift: free)
                    if !shift_down {
                        t = crate::rollsnap::round(app, ui.ctx(), t, ppt);
                    }
                    let t = t as u32;
                    // (dragged past the other handle: the span flips over it; Shift mirrors the notes)
                    let to = if right { if t > span.0 { (span.0, t) } else { (t.min(span.0.saturating_sub(1)), span.0) } } else if t < span.1 { (t, span.1) } else { (span.1, t.max(span.1 + 1)) };
                    let passed = if right { t <= span.0 } else { t >= span.1 };
                    // (a range of its own: the notes inside it; else the selected notes)
                    let ranged = app.midi.handle_range.is_some();
                    let sel = handle_targets(&orig, &app.selected_notes, ranged.then_some(span));
                    if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(ti)?.regions.get_mut(ri)) {
                        rg.notes = orig;
                        lg_core::functions::stretch_over(&mut rg.notes, &sel, span, to, passed && shift_down);
                    }
                    if ranged {
                        app.midi.handle_range = Some(to);
                    }
                    let sig = app.project.as_ref().map_or((4, 4), |p| p.signature);
                    app.help_tag = Some(vec![("Length:".into(), crate::app::bbdt_len(to.1 - to.0, sig))]);
                }
                if hr.drag_stopped() {
                    app.midi.roll_drag = None;
                    app.after_edit();
                }
            }
        }
    }
    // Settings: Piano Roll Editor > Region border trimming
    crate::settings11::roll_border_trim(app, ui, grid, ti, ri, &x_of, &tick_at);
    // the velocity lane: each note's velocity as a stem; dragging across paints them
    if lane_h > 0.0 {
        velocity_lane(app, ui, lane, ti, ri, &x_of, &tick_at, left);
        crate::rollextras::lanes(app, ui, lane, &mut |app, ui, r| velocity_lane(app, ui, r, ti, ri, &x_of, &tick_at, left));
    }
    // the Automation/MIDI strip (rollauto.rs)
    crate::rollauto::draw(app, ui, Rect::from_min_max(pos2(left, bottom), area.max), keys.max.x, ti, &x_of, &tick_at);
    crate::rollauto::corner_button(ui, Rect::from_min_max(pos2(left, bottom - 24.0), pos2(left + keys_w, bottom)));
    // the pointer takes the tool's shape over the grid (rolltools.rs)
    if let Some(h) = ui.input(|i| i.pointer.hover_pos()).filter(|h| grid.contains(*h)) {
        if ui.ctx().layer_id_at(h).is_none_or(|l| l.order == egui::Order::Background) {
            crate::rolltools::cursor(ui.ctx(), tool, h);
        }
    }
    // the playhead
    let ph = x_of(app.position() as f32);
    if grid.x_range().contains(ph) {
        gp.vline(ph, grid.y_range(), Stroke::new(crate::prefs::playhead_width(), look::playhead()));
    }
    p.vline(keys.max.x, keys.y_range(), Stroke::new(1.0, look::line()));
}

/// The Piano Roll's drags besides moving notes (App::midi.roll_drag).
#[derive(Clone, Debug)]
pub enum RollDrag {
    /// Velocity tool: from where, the notes as they were, which.
    Velocity { from_y: f32, orig: Vec<lg_core::events::Note>, targets: Vec<usize> },
    /// A note's right edge (the selected notes' lengths).
    Resize { from_x: f32, orig: Vec<lg_core::events::Note>, targets: Vec<usize>, left: bool },
    /// A time handle: the right one or the left, the span at the start, the notes then.
    Handle { right: bool, span: (u32, u32), orig: Vec<lg_core::events::Note> },
    /// A Time Handle's lower part: the range's border moves.
    Border { right: bool, span: (u32, u32) },
    /// Option-Shift-drag in the ruler: a Time Handles range from this tick.
    Range { from: u32 },
    /// Pencil: the note made, its start.
    Pencil { index: usize, start: u32 },
    /// Brush: the pitch it started on, the step, the (step, pitch)s painted, the last step and
    /// row, the pitch kept (Pencil + Shift).
    Brush { pitch: u8, step: u32, done: Vec<(u32, u8)>, last: Option<(u32, f32)>, fixed: bool },
    /// The Pointer's rubber band: where it started, the selection it adds to (Shift).
    Band { from: egui::Pos2, keep: Vec<usize> },
    /// The Eraser dragged over notes.
    Erase,
    /// The velocity lane being painted.
    Lane,
    /// The Zoom tool (or Option / Control-Option over the background): the rectangle's corner.
    Zoom { from: egui::Pos2 },
}

const LANE_H: f32 = 96.0;

/// A zoom rectangle from `x0` to `x1` (screen x) over a grid at `gx`, `gw` wide: the new bar
/// width and scroll (bars) that make it fill the grid.
pub fn zoom_rect(bar_w: f32, scroll: f32, gx: f32, gw: f32, x0: f32, x1: f32) -> (f32, f32) {
    let a = scroll + (x0 - gx) / bar_w;
    let b = scroll + (x1 - gx) / bar_w;
    let w = (gw / (b - a).max(1e-3)).clamp(30.0, 3000.0);
    (w, a.max(0.0))
}

/// The rows of the grid: every pitch (scrolled by `top`, the pitch at the top edge), or in
/// Collapse Mode only the pitches used, highest first.
#[derive(Clone)]
struct Rows {
    collapsed: Option<Vec<u8>>,
    top: f32,
    y0: f32,
}

impl Rows {
    fn new(collapsed: Option<Vec<u8>>, top: f32, y0: f32) -> Rows {
        let top = collapsed.as_ref().map_or(top, |v| v.len().max(1) as f32);
        Rows { collapsed, top, y0 }
    }

    /// A row's number (counting up from the bottom: the pitch, or its place in the used ones).
    fn row_of(&self, pitch: u8) -> Option<f32> {
        match &self.collapsed {
            None => Some(pitch as f32),
            Some(v) => v.iter().position(|&p| p == pitch).map(|i| i as f32),
        }
    }

    fn y_of_row(&self, row: f32) -> f32 {
        self.y0 + (self.top - row) * row_h()
    }

    fn note_y(&self, pitch: u8) -> Option<f32> {
        self.row_of(pitch).map(|r| self.y_of_row(r))
    }

    /// The row number under `y` (fractional, as the note drags use it): row `r` is drawn from
    /// `y_of_row(r) - row_h()` to `y_of_row(r)`, so its middle is `r + 0.5`.
    fn row_at(&self, y: f32) -> f32 {
        self.top - (y - self.y0) / row_h()
    }

    fn pitch_at(&self, y: f32) -> u8 {
        let r = self.row_at(y).floor();
        match &self.collapsed {
            None => r.clamp(0.0, 127.0) as u8,
            Some(v) if !v.is_empty() => v[(r.max(0.0) as usize).min(v.len() - 1)],
            Some(_) => 60,
        }
    }

    /// A pitch moved by `rows` rows (Collapse Mode: to another used pitch).
    fn shift_pitch(&self, pitch: u8, rows: i32) -> u8 {
        match &self.collapsed {
            None => (pitch as i32 + rows).clamp(0, 127) as u8,
            Some(v) => match v.iter().position(|&p| p == pitch) {
                Some(i) => v[(i as i32 + rows).clamp(0, v.len() as i32 - 1) as usize],
                None => pitch,
            },
        }
    }

    /// The rows on screen: (row number, pitch).
    fn visible(&self, height: f32) -> Vec<(f32, u8)> {
        match &self.collapsed {
            Some(v) => v.iter().enumerate().map(|(i, &p)| (i as f32, p)).collect(),
            None => {
                let lo = (self.top - height / row_h()).floor() as i32 - 1;
                (lo.max(0)..=(self.top.ceil() as i32).min(127)).map(|p| (p as f32, p as u8)).collect()
            }
        }
    }
}

fn scale_root(key: &str) -> u8 {
    let s = scale_of(key);
    let minor = key.split_whitespace().nth(1).is_some_and(|q| q.starts_with("min"));
    // the root: the scale note whose pattern (major or natural minor) starts there
    let steps: [usize; 7] = if minor { [0, 2, 3, 5, 7, 8, 10] } else { [0, 2, 4, 5, 7, 9, 11] };
    (0..12).find(|&r| steps.iter().all(|&k| s[(r + k) % 12])).unwrap_or(0) as u8
}

/// A note's colour: by velocity (Logic's default), by the region's colour, or by MIDI channel.
/// A note's new length while one (`pressed`: its position and new length) is resized: Shift:
/// every selected note ends where the pressed one does; Option-Shift: all get its length;
/// otherwise each changes by `dt`.
/// A Time Handles range from two ticks (None when empty).
pub fn range_between(a: u32, b: u32) -> Option<(u32, u32)> {
    (a != b).then(|| (a.min(b), a.max(b)))
}

/// A Time Handles range with one border moved to `t` (never past the other border).
pub fn border_moved(span: (u32, u32), right: bool, t: u32) -> (u32, u32) {
    if right { (span.0, t.max(span.0 + 1)) } else { (t.min(span.1.saturating_sub(1)), span.1) }
}

/// The notes Time Handles stretch: those starting inside the range when it has one of its own,
/// else the selected notes.
pub fn handle_targets(notes: &[lg_core::events::Note], sel: &[usize], range: Option<(u32, u32)>) -> Vec<usize> {
    match range {
        Some((a, b)) => notes.iter().enumerate().filter(|(_, n)| n.pos >= a && n.pos < b).map(|(i, _)| i).collect(),
        None => sel.to_vec(),
    }
}

/// The Quantize tool's drag across notes ends: the notes its rubber band selected are
/// quantized (Time Quantize, Strength, Swing; a 1/16 when off). True when it quantized.
pub fn quantize_stroke_end(app: &mut App, tool: Tool) -> bool {
    if tool != Tool::Quantize || !matches!(app.midi.roll_drag, Some(RollDrag::Band { .. })) || app.selected_notes.is_empty() {
        return false;
    }
    let (g, s, w) = (if app.roll_quantize > 0 { app.roll_quantize } else { lg_core::events::PPQ / 4 }, app.roll_strength, app.roll_swing);
    crate::midifunc::edit(app, "Quantize", |notes, sel, i| lg_core::functions::quantize_value_q(notes, sel, i.start, g, s, w))
}

/// A dragged note's pitch in the help tag: its name and the semitones from where it started
/// ("D3  +2"; just the name when unchanged).
pub fn pitch_with_deviation(now: u8, from: u8) -> String {
    let d = now as i32 - from as i32;
    if d == 0 { crate::app::note_name(now) } else { format!("{}  {d:+}", crate::app::note_name(now)) }
}

/// Which end of a note drawn at `r` a press at `x` grabs: `Some(true)` its end (the length),
/// `Some(false)` its start (the start moves, the end stays), `None` its body (the note moves).
/// 5 pt at each end, a third of a short note each, so a short note keeps a body to move it by.
pub fn note_edge(r: Rect, x: f32) -> Option<bool> {
    if r.width() < 6.0 {
        return None;
    }
    let zone = (r.width() / 3.0).min(5.0);
    if x >= r.max.x - zone {
        Some(true)
    } else if x <= r.min.x + zone {
        Some(false)
    } else {
        None
    }
}

/// A note resized at its left edge by `dt` ticks: the start moves, the end stays (at least a
/// tick long, not before the song's start).
pub fn left_resized(pos: u32, len: u32, dt: f32) -> (u32, u32) {
    let end = pos + len;
    let p = (pos as f32 + dt).round().clamp(0.0, end.saturating_sub(1) as f32) as u32;
    (p, end - p)
}

pub fn resized_len(orig: (u32, u32), pressed: Option<(u32, u32)>, dt: f32, shift: bool, alt: bool) -> u32 {
    match (shift, alt, pressed) {
        (true, true, Some((_, l))) => l.max(1),
        (true, false, Some((p, l))) => (p + l).saturating_sub(orig.0).max(1),
        _ => (orig.1 as f32 + dt).max(1.0) as u32,
    }
}

/// Velocities after a drag by `d`: as a group they stop when one reaches 1 or 127; with
/// `past` (Option) each goes on to its own limit.
pub fn dragged_velocities(orig: &[u8], d: i32, past: bool) -> Vec<u8> {
    let d = if past {
        d
    } else {
        let lo = orig.iter().map(|&v| 1 - v as i32).max().unwrap_or(0);
        let hi = orig.iter().map(|&v| 127 - v as i32).min().unwrap_or(0);
        d.clamp(lo.min(0), hi.max(0))
    };
    orig.iter().map(|&v| (v as i32 + d).clamp(1, 127) as u8).collect()
}

/// Where the Piano Roll keeps what its info display shows: (pitch, tick).
pub fn info_id() -> egui::Id {
    egui::Id::unique("lg-roll-info")
}

/// The chord name of selected notes that all sound together ("Am7", "C/E"), if they make one.
pub fn chord_of(notes: &[lg_core::events::Note], sel: &[usize]) -> Option<String> {
    use lg_players::chords::Chord;
    let ns: Vec<&lg_core::events::Note> = sel.iter().filter_map(|&i| notes.get(i)).collect();
    if ns.len() < 2 {
        return None;
    }
    let (a, b) = (ns.iter().map(|n| n.pos).max()?, ns.iter().map(|n| n.pos + n.len).min()?);
    if a >= b {
        return None;
    }
    let mut pcs: Vec<u8> = ns.iter().map(|n| n.pitch % 12).collect();
    pcs.sort_unstable();
    pcs.dedup();
    if pcs.len() < 2 {
        return None;
    }
    let bass = ns.iter().min_by_key(|n| n.pitch)?.pitch % 12;
    // the bass as root first, then the others (a slash chord)
    let mut roots = vec![bass];
    roots.extend(pcs.iter().copied().filter(|&p| p != bass));
    for root in roots {
        let mask = pcs.iter().fold(0u16, |m, &p| m | 1 << ((p + 12 - root) % 12));
        let c = Chord { root, mask, bass: (root != bass).then_some(bass) };
        let name = c.name();
        if Chord::parse(&name) == Some(c) {
            return Some(name);
        }
    }
    None
}

/// The notes whose pitch lies between two keys (either order).
pub fn notes_in_pitch_range(notes: &[lg_core::events::Note], a: u8, b: u8) -> Vec<usize> {
    let (lo, hi) = (a.min(b), a.max(b));
    (0..notes.len()).filter(|&i| (lo..=hi).contains(&notes[i].pitch)).collect()
}

pub(crate) fn note_color(by: crate::midifunc::NoteColor, n: &lg_core::events::Note, region: Color32) -> Color32 {
    match by {
        crate::midifunc::NoteColor::Velocity => velocity_color(n.velocity),
        crate::midifunc::NoteColor::Region => look::mix(region, Color32::WHITE, 0.15),
        crate::midifunc::NoteColor::Channel => {
            const C: [(u8, u8, u8); 16] = [(0xe8, 0x4c, 0x3c), (0xf0, 0x8c, 0x30), (0xe8, 0xd0, 0x3c), (0x9c, 0xd0, 0x40), (0x4c, 0xc8, 0x5a), (0x40, 0xc8, 0xa8), (0x3c, 0xb8, 0xe0), (0x3b, 0x8b, 0xf0), (0x6f, 0x6c, 0xe8), (0x9c, 0x5c, 0xe0), (0xd0, 0x5c, 0xc8), (0xe8, 0x5c, 0x90), (0xb0, 0x8c, 0x6c), (0x8c, 0x9c, 0xa8), (0xc8, 0xc8, 0xc8), (0x70, 0x70, 0x78)];
            let (r, g, b) = C[(n.channel & 15) as usize];
            Color32::from_rgb(r, g, b)
        }
    }
}

/// The velocity lane (Logic's MIDI Draw ▸ Note Velocity): a stem per note; a drag across the
/// lane sets the velocities under the pointer (the selected notes only, when some are).
#[allow(clippy::too_many_arguments)]
fn velocity_lane(app: &mut App, ui: &mut egui::Ui, lane: Rect, ti: usize, ri: usize, x_of: &dyn Fn(f32) -> f32, tick_at: &dyn Fn(f32) -> f32, left: f32) {
    // another MIDI Draw lane chosen: controllers, pitch bend, pressure, program (arranging.rs)
    if app.arr.lane.is_some() {
        crate::arranging::event_lane(app, ui, lane, ti, ri, x_of, tick_at, left);
        return;
    }
    let p = ui.painter_at(Rect::from_min_max(pos2(left, lane.min.y), lane.max));
    p.rect_filled(Rect::from_min_max(pos2(left, lane.min.y), lane.max), 0.0, look::pane_bg());
    p.hline(left..=lane.max.x, lane.min.y, Stroke::new(1.0, look::line()));
    p.text(pos2(left + 6.0, lane.min.y + 10.0), Align2::LEFT_CENTER, "Velocity ▾", look::semibold(10.5), look::text());
    let tr = ui.interact(Rect::from_min_size(pos2(left + 4.0, lane.min.y + 2.0), vec2(70.0, 16.0)), ui.scope_id().with("lane-title-vel"), Sense::click());
    egui::Popup::menu(&tr).show_fit(|ui| crate::arranging::lane_menu(app, ui));
    p.text(pos2(left + 6.0, lane.min.y + 24.0), Align2::LEFT_CENTER, "127", look::regular(9.0), look::text_dim());
    p.text(pos2(left + 6.0, lane.max.y - 8.0), Align2::LEFT_CENTER, "1", look::regular(9.0), look::text_dim());
    let inner = lane.shrink2(vec2(0.0, 6.0));
    let y_of = |v: u8| inner.max.y - inner.height() * v as f32 / 127.0;
    for v in [32u8, 64, 96] {
        p.hline(lane.x_range(), y_of(v), Stroke::new(1.0, look::grid_line()));
    }
    let Some(region) = app.project.as_ref().and_then(|pr| pr.tracks.get(ti)?.regions.get(ri)).cloned() else { return };
    for (k, n) in region.notes.iter().enumerate() {
        let x = x_of(n.pos as f32);
        if !lane.x_range().contains(x) {
            continue;
        }
        let sel = app.selected_notes.contains(&k);
        let c = velocity_color(n.velocity);
        let c = if sel { look::mix(c, Color32::WHITE, 0.4) } else if app.selected_notes.is_empty() { c } else { c.gamma_multiply(0.55) };
        p.vline(x, y_of(n.velocity)..=inner.max.y, Stroke::new(2.0, c));
        p.circle_filled(pos2(x, y_of(n.velocity)), 3.5, c);
    }
    let resp = ui.interact(lane, ui.scope_id().with("velocity-lane"), Sense::click_and_drag());
    if resp.drag_started() || resp.clicked() {
        app.checkpoint("Change Velocity");
        app.midi.roll_drag = Some(RollDrag::Lane);
    }
    if let (true, Some(pp)) = (resp.dragged() || resp.clicked(), resp.interact_pointer_pos()) {
        let v = (((inner.max.y - pp.y) / inner.height()).clamp(0.0, 1.0) * 126.0 + 1.0).round() as u8;
        // the notes within a few points of the pointer (the previous frame's position too)
        let prev = pp.x - ui.input(|i| i.pointer.delta().x);
        let (a, b) = (tick_at(pp.x.min(prev) - 4.0), tick_at(pp.x.max(prev) + 4.0));
        let only = app.selected_notes.clone();
        // (Control held while dragging: the velocities move in finer increments)
        let fine = ui.input(|i| i.modifiers.ctrl && !i.modifiers.shift) && resp.dragged();
        let step = if fine { crate::settings11::fine_velocity_step(ui.input(|i| i.pointer.delta().y), inner.height(), resp.drag_started()) } else { 0 };
        if let Some(rg) = app.project.as_mut().and_then(|pr| pr.tracks.get_mut(ti)?.regions.get_mut(ri)) {
            for (k, n) in rg.notes.iter_mut().enumerate() {
                if (n.pos as f32) >= a && (n.pos as f32) <= b && (only.is_empty() || only.contains(&k)) {
                    n.velocity = if fine { (n.velocity as i32 + step).clamp(1, 127) as u8 } else { v };
                }
            }
        }
        app.help_tag = Some(vec![("Velocity:".into(), format!("{v}"))]);
        // (MIDI Out: the note sounds while its velocity is dragged)
        if let Some(&k) = only.first() {
            if let Some(n) = app.project.as_ref().and_then(|pr| pr.tracks.get(ti)?.regions.get(ri)?.notes.get(k).copied()) {
                crate::roll8::hear(app, ti, n.pitch, n.velocity);
            }
        }
    }
    if resp.drag_stopped() || resp.clicked() {
        app.midi.roll_drag = None;
        app.load_engine();
    }
}

/// Logic's velocity colours: violet / blue (soft) through green and yellow to red (loud).
pub fn velocity_color(v: u8) -> Color32 {
    let stops = [(0.0, (0x6f, 0x5c, 0xe8)), (0.3, (0x3b, 0x9b, 0xf0)), (0.55, (0x55, 0xd0, 0x5a)), (0.75, (0xe8, 0xd0, 0x3c)), (1.0, (0xf0, 0x4c, 0x3c))];
    let t = v as f32 / 127.0;
    for w in stops.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if t <= b {
            let k = (t - a) / (b - a);
            let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k) as u8;
            return Color32::from_rgb(f(ca.0, cb.0), f(ca.1, cb.1), f(ca.2, cb.2));
        }
    }
    Color32::from_rgb(0xf0, 0x4c, 0x3c)
}

/// The keyboard key that should sound now: none once the mouse button is up; a press on the
/// keys starts one; while held, the key under the pointer (`at`), so a drag plays each key.
pub fn held_key(held: Option<u8>, down: bool, pressed_on_keys: bool, at: Option<u8>) -> Option<u8> {
    match (down, held) {
        (false, _) => None,
        (true, Some(h)) => at.or(Some(h)),
        (true, None) if pressed_on_keys => at,
        _ => None,
    }
}

/// Plays a key of the keyboard on the track's sound: a live note to its instrument, let go a
/// moment later (the transport stays where it is: only that note sounds, as in Logic).
pub(crate) fn preview(app: &mut App, track: usize, pitch: u8) {
    preview_vel(app, track, pitch, 100);
}

/// `preview` at a velocity (the Score's velocity edits, the arrow keys' note steps; heard with
/// MIDI Out on).
pub(crate) fn preview_vel(app: &mut App, track: usize, pitch: u8, velocity: u8) {
    app.engine.lock().unwrap_or_else(|e| e.into_inner()).live_note(track, pitch, velocity.max(1));
    let engine = app.engine.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(350));
        engine.lock().unwrap_or_else(|e| e.into_inner()).live_note(track, pitch, 0);
    });
}

/// Note `k` of region (t, r) as the default note (length, velocity, channel).
pub fn set_default_from(app: &mut App, t: usize, r: usize, k: usize) {
    if let Some(n) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)?.notes.get(k)) {
        app.midi.default_note = (n.len, n.velocity);
        app.midi.default_channel = n.channel;
    }
}

/// The Piano Roll's inspector: what's selected, Time Quantize (value, Strength, Swing, Q),
/// Scale Quantize (to the project's key, Q), Velocity of the selected notes.
fn inspector(app: &mut App, ui: &mut egui::Ui, r: Rect, t: usize, rg: usize) {
    // (its rows past the pane's bottom are cut off, buttons too: nothing floats below)
    let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(r));
    ui.set_clip_rect(r.intersect(ui.clip_rect()));
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, look::pane_bg());
    p.vline(r.max.x, r.y_range(), Stroke::new(1.0, look::line()));
    let Some(region) = app.project.as_ref().and_then(|pr| pr.tracks.get(t)?.regions.get(rg)).cloned() else { return };
    let n_sel = app.selected_notes.len();
    // (no notes selected: the region's name, or how many regions are selected)
    let n_regions = app.region_selection().len();
    let what = match n_sel {
        0 if n_regions > 1 => format!("{n_regions} regions selected"),
        0 => region.name.clone(),
        1 => "One note selected".to_string(),
        n => format!("{n} notes selected"),
    };
    // overlapping selected notes: their chord's name (Logic)
    let what = chord_of(&region.notes, &app.selected_notes).unwrap_or(what);
    let mut y = r.min.y + 10.0;
    p.text(pos2(r.min.x + 12.0, y + 8.0), Align2::LEFT_CENTER, what, look::semibold(13.0), look::text());
    let sub = if n_sel == 0 { crate::counts::count(region.notes.len(), "note", "notes") } else { format!("in {}", region.name) };
    p.text(pos2(r.min.x + 12.0, y + 26.0), Align2::LEFT_CENTER, sub, look::regular(11.5), look::text_dim());
    y += 46.0;
    p.hline(r.x_range(), y, Stroke::new(1.0, look::line()));
    y += 10.0;
    p.text(pos2(r.min.x + 12.0, y + 8.0), Align2::LEFT_CENTER, "Time Quantize", look::regular(12.5), look::text());
    y += 22.0;
    // (Logic's whole list, swing / tuplets / mixed / groove templates; a choice quantizes the
    // selected notes at once, all with none selected: quantize.rs)
    let values = crate::quantize::values(app);
    let names: Vec<&str> = values.iter().map(|q| q.0.as_str()).collect();
    let cur = values.iter().position(|q| q.1 == app.roll_quantize).unwrap_or(0);
    if let Some(k) = crate::widgets::choice_slot(ui, Rect::from_min_size(pos2(r.min.x + 10.0, y), vec2(r.width() - 60.0, 22.0)), ui.scope_id().with("rq"), cur, &names) {
        let q = values[k].1;
        app.midi.menu_roll = true;
        crate::quantize::choose_notes(app, q);
        app.midi.menu_roll = false;
    }
    let qb = Rect::from_min_size(pos2(r.max.x - 44.0, y), vec2(32.0, 22.0));
    if ui.put(qb, egui::Button::new("Q")).on_hover_text("Quantize the selected notes (all, with none selected)").clicked() && app.roll_quantize > 0 {
        app.midi.menu_roll = true;
        crate::quantize::quantize_notes(app, app.roll_quantize);
        app.midi.menu_roll = false;
    }
    y += 32.0;
    for (label, v) in [("Strength", 0usize), ("Swing", 1)] {
        let val = if v == 0 { &mut app.roll_strength } else { &mut app.roll_swing };
        p.text(pos2(r.min.x + 12.0, y + 8.0), Align2::LEFT_CENTER, label, look::regular(12.0), look::text_dim());
        p.text(pos2(r.max.x - 12.0, y + 8.0), Align2::RIGHT_CENTER, format!("{}", *val), look::regular(12.0), look::text());
        y += 18.0;
        let sr = Rect::from_min_size(pos2(r.min.x + 12.0, y), vec2(r.width() - 24.0, 16.0));
        let resp = ui.interact(sr, ui.scope_id().with(("rqs", v)), Sense::click_and_drag());
        if let (true, Some(pp)) = (resp.dragged() || resp.clicked(), resp.interact_pointer_pos()) {
            *val = (((pp.x - sr.min.x) / sr.width()).clamp(0.0, 1.0) * 100.0).round() as u8;
        }
        let f = *val as f32 / 100.0;
        p.rect_filled(Rect::from_center_size(sr.center(), vec2(sr.width(), 4.0)), 2.0, look::group_bg());
        p.rect_filled(Rect::from_min_size(pos2(sr.min.x, sr.center().y - 2.0), vec2(sr.width() * f, 4.0)), 2.0, look::accent());
        p.circle_filled(pos2(sr.min.x + sr.width() * f, sr.center().y), 7.0, Color32::from_gray(0xe8));
        y += 26.0;
    }
    p.hline(r.x_range(), y, Stroke::new(1.0, look::line()));
    y += 10.0;
    p.text(pos2(r.min.x + 12.0, y + 8.0), Align2::LEFT_CENTER, "Scale Quantize", look::regular(12.5), look::text());
    y += 22.0;
    let key = app.project.as_ref().map(|pr| pr.key.clone()).unwrap_or_else(|| "C major".into());
    p.text(pos2(r.min.x + 12.0, y + 11.0), Align2::LEFT_CENTER, &key, look::regular(12.0), look::text_dim());
    let sq = Rect::from_min_size(pos2(r.max.x - 44.0, y), vec2(32.0, 22.0));
    if ui.put(sq, egui::Button::new("Q")).on_hover_text("Move the notes onto the key's scale").clicked() {
        let scale = scale_of(&key);
        let sel = app.selected_notes.clone();
        app.checkpoint("Scale Quantize");
        if let Some(x) = app.project.as_mut().and_then(|pr| pr.tracks.get_mut(t)?.regions.get_mut(rg)) {
            for (i, n) in x.notes.iter_mut().enumerate() {
                if (!sel.is_empty() && !sel.contains(&i)) || scale[(n.pitch % 12) as usize] {
                    continue;
                }
                // the nearest scale note (down first, as Logic does)
                n.pitch = if n.pitch > 0 && scale[((n.pitch - 1) % 12) as usize] { n.pitch - 1 } else { (n.pitch + 1).min(127) };
            }
        }
        app.after_edit();
    }
    y += 34.0;
    p.hline(r.x_range(), y, Stroke::new(1.0, look::line()));
    y += 10.0;
    // Velocity: the selected notes' (their mean shown; dragging sets them all, keeping spreads)
    let sel: Vec<usize> = if app.selected_notes.is_empty() { (0..region.notes.len()).collect() } else { app.selected_notes.clone() };
    let mean = if sel.is_empty() { 0.0 } else { sel.iter().filter_map(|&i| region.notes.get(i)).map(|n| n.velocity as f32).sum::<f32>() / sel.len() as f32 };
    p.text(pos2(r.min.x + 12.0, y + 8.0), Align2::LEFT_CENTER, "Velocity", look::regular(12.5), look::text());
    p.text(pos2(r.max.x - 12.0, y + 8.0), Align2::RIGHT_CENTER, crate::mididisp::value_text(&app.logic_settings.get(crate::mididisp::KEY), mean), look::regular(12.0), look::text());
    y += 20.0;
    let sr = Rect::from_min_size(pos2(r.min.x + 12.0, y), vec2(r.width() - 24.0, 16.0));
    let resp = ui.interact(sr, ui.scope_id().with("rvel"), Sense::click_and_drag());
    if resp.drag_started() {
        app.checkpoint("Change Velocity");
    }
    if resp.dragged() {
        // (MIDI Out: the first selected note sounds while its velocity is dragged)
        if let Some(n) = sel.first().and_then(|&i| region.notes.get(i)) {
            crate::roll8::hear(app, t, n.pitch, n.velocity);
        }
    }
    if let (true, Some(pp)) = (resp.dragged(), resp.interact_pointer_pos()) {
        // (Shift: finer steps, a tenth of the pointer's move)
        let shift = ui.input(|i| i.modifiers.shift);
        let fine_id = ui.scope_id().with("rvel-fine");
        if resp.drag_started() {
            let x0 = ui.input(|i| i.pointer.press_origin()).map_or(pp.x, |o| o.x);
            ui.data_mut(|d| d.insert_temp(fine_id, (mean, x0)));
        }
        let (m0, x0) = ui.data(|d| d.get_temp::<(f32, f32)>(fine_id)).unwrap_or((mean, pp.x));
        let target = if shift {
            (m0 + (pp.x - x0) / sr.width() * 12.6).round().clamp(1.0, 127.0)
        } else {
            (((pp.x - sr.min.x) / sr.width()).clamp(0.0, 1.0) * 126.0 + 1.0).round()
        };
        let d = target - mean;
        if let Some(x) = app.project.as_mut().and_then(|pr| pr.tracks.get_mut(t)?.regions.get_mut(rg)) {
            for &i in &sel {
                if let Some(n) = x.notes.get_mut(i) {
                    n.velocity = (n.velocity as f32 + d).round().clamp(1.0, 127.0) as u8;
                }
            }
        }
    }
    if resp.drag_stopped() {
        app.after_edit();
    }
    let f = mean / 127.0;
    p.rect_filled(Rect::from_center_size(sr.center(), vec2(sr.width(), 4.0)), 2.0, look::group_bg());
    p.rect_filled(Rect::from_min_size(pos2(sr.min.x, sr.center().y - 2.0), vec2(sr.width() * f, 4.0)), 2.0, velocity_color(mean as u8));
    p.circle_filled(pos2(sr.min.x + sr.width() * f, sr.center().y), 7.0, Color32::from_gray(0xe8));
}

/// Which pitch classes are in a key ("C major", "A minor"; natural minor).
pub fn scale_of(key: &str) -> [bool; 12] {
    let mut it = key.split_whitespace();
    let root = it.next().unwrap_or("C");
    let minor = it.next().is_some_and(|q| q.starts_with("min"));
    let names = ["C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"];
    let alt = ["C", "D♭", "D", "D♯", "E", "F", "G♭", "G", "G♯", "A", "A♯", "B"];
    let r = names.iter().position(|n| *n == root).or_else(|| alt.iter().position(|n| *n == root)).unwrap_or(0);
    let steps: [usize; 7] = if minor { [0, 2, 3, 5, 7, 8, 10] } else { [0, 2, 4, 5, 7, 9, 11] };
    let mut out = [false; 12];
    for s in steps {
        out[(r + s) % 12] = true;
    }
    out
}

/// A Drum Synth track's root key while its Key Tracking is on (the Piano Roll labels it).
fn drum_synth_root(app: &App, t: usize) -> Option<u8> {
    use lg_dsp::Plugin;
    use lg_synth::drum_synth::{DrumSynth, KEY_TRACK, ROOT};
    crate::instwin::with_inst(app, t, |d: &mut DrumSynth| (d.get(KEY_TRACK) >= 0.5).then(|| d.get(ROOT).round().clamp(0.0, 127.0) as u8)).flatten()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_keyboard_plays_while_held_and_along_a_drag() {
        use super::held_key;
        assert_eq!(held_key(None, true, true, Some(60)), Some(60), "a press on a key plays it");
        assert_eq!(held_key(None, true, false, Some(60)), None, "a press elsewhere dragged over the keys doesn't");
        assert_eq!(held_key(Some(60), true, false, Some(62)), Some(62), "dragging on plays the next key");
        assert_eq!(held_key(Some(60), true, false, None), Some(60));
        assert_eq!(held_key(Some(62), false, false, Some(62)), None, "let go: it stops");
    }

    #[test]
    fn a_zoom_rectangle_fills_the_grid() {
        // (bars 2..4 of a 100 pt/bar view scrolled to bar 1, the grid at x 50, 800 wide)
        let (w, sx) = super::zoom_rect(100.0, 1.0, 50.0, 800.0, 150.0, 350.0);
        assert!((sx - 2.0).abs() < 1e-4);
        assert!((w - 400.0).abs() < 1e-3);
    }

    #[test]
    fn time_handle_range_borders() {
        assert_eq!(super::range_between(960, 0), Some((0, 960)));
        assert_eq!(super::range_between(5, 5), None);
        assert_eq!(super::border_moved((0, 960), true, 1920), (0, 1920));
        assert_eq!(super::border_moved((0, 960), true, 0), (0, 1));
        assert_eq!(super::border_moved((480, 960), false, 2000), (959, 960));
        let n = |pos| lg_core::events::Note { channel: 0, pitch: 60, velocity: 90, pos, len: 10, muted: false };
        let notes = vec![n(0), n(500), n(1000)];
        assert_eq!(super::handle_targets(&notes, &[2], Some((400, 1100))), vec![1, 2]);
        assert_eq!(super::handle_targets(&notes, &[2], None), vec![2]);
    }

    #[test]
    fn quantize_tool_stroke_quantizes_the_banded_notes() {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(1);
        let n = |pos| lg_core::events::Note { channel: 0, pitch: 60, velocity: 90, pos, len: 100, muted: false };
        p.tracks[0].regions = vec![lg_core::Region { name: "r".into(), start: 0, length: 3840, notes: vec![n(10), n(500)], audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() }];
        app.after_edit();
        app.selected_region = Some((0, 0));
        app.bottom = crate::app::Bottom::PianoRoll;
        app.midi.menu_roll = true;
        app.roll_quantize = 240;
        app.roll_strength = 100;
        app.selected_notes = vec![0, 1];
        // not the Quantize tool, or no band: nothing
        assert!(!super::quantize_stroke_end(&mut app, crate::edit::Tool::Pointer));
        app.midi.roll_drag = Some(super::RollDrag::Band { from: egui::pos2(0.0, 0.0), keep: Vec::new() });
        assert!(super::quantize_stroke_end(&mut app, crate::edit::Tool::Quantize));
        let pos: Vec<u32> = app.project.as_ref().unwrap().tracks[0].regions[0].notes.iter().map(|n| n.pos).collect();
        assert_eq!(pos, vec![0, 480]);
    }

    #[test]
    fn note_edges() {
        use egui::{pos2, Rect};
        // (issue 22: the press decides; a wide note: 5 pt at each end, the body between)
        let r = Rect::from_min_max(pos2(100.0, 0.0), pos2(200.0, 10.0));
        assert_eq!(super::note_edge(r, 198.0), Some(true));
        assert_eq!(super::note_edge(r, 195.0), Some(true));
        assert_eq!(super::note_edge(r, 102.0), Some(false));
        assert_eq!(super::note_edge(r, 150.0), None);
        assert_eq!(super::note_edge(r, 194.0), None);
        // a short note: a third at each end, so it can still be moved by its middle
        let s = Rect::from_min_max(pos2(100.0, 0.0), pos2(109.0, 10.0));
        assert_eq!(super::note_edge(s, 108.0), Some(true));
        assert_eq!(super::note_edge(s, 104.5), None);
        assert_eq!(super::note_edge(s, 101.0), Some(false));
        // too short for ends: it moves
        let t = Rect::from_min_max(pos2(100.0, 0.0), pos2(104.0, 10.0));
        assert_eq!(super::note_edge(t, 103.5), None);
    }

    #[test]
    fn resize_velocity_keys() {
        assert_eq!(super::resized_len((0, 480), Some((960, 480)), 0.0, true, false), 1440);
        assert_eq!(super::resized_len((0, 480), Some((960, 240)), 0.0, true, true), 240);
        assert_eq!(super::resized_len((0, 480), Some((960, 240)), 120.0, false, false), 600);
        assert!(super::pitch_with_deviation(62, 60).ends_with("  +2"));
        assert!(super::pitch_with_deviation(59, 60).ends_with("  -1"));
        assert!(!super::pitch_with_deviation(60, 60).contains('+'));
        // the left edge: the start moves, the end stays
        assert_eq!(super::left_resized(960, 480, -240.0), (720, 720));
        assert_eq!(super::left_resized(960, 480, 240.0), (1200, 240));
        assert_eq!(super::left_resized(960, 480, 9999.0), (1439, 1));
        assert_eq!(super::left_resized(100, 480, -500.0), (0, 580));
        assert_eq!(super::dragged_velocities(&[100, 120], 20, false), [107, 127]);
        assert_eq!(super::dragged_velocities(&[100, 120], 20, true), [120, 127]);
        assert_eq!(super::dragged_velocities(&[5, 60], -10, false), [1, 56]);
        let n = |pitch| lg_core::events::Note { channel: 0, pitch, velocity: 100, pos: 0, len: 1, muted: false };
        let notes = [n(60), n(62), n(64), n(60)];
        assert_eq!(super::notes_in_pitch_range(&notes, 60, 60), [0, 3]);
        assert_eq!(super::notes_in_pitch_range(&notes, 63, 61), [1]);
        let chord = [n(57), n(60), n(64), n(52), n(67)];
        assert_eq!(super::chord_of(&chord, &[0, 1, 2]).as_deref(), Some("Am"));
        assert_eq!(super::chord_of(&chord, &[1, 2, 3, 4]).as_deref(), Some("C/E"));
        assert_eq!(super::chord_of(&chord, &[1]), None);
    }

    use super::*;

    #[test]
    fn a_click_in_a_drawn_row_is_that_rows_pitch() {
        // every vertical scroll (fractional too) and both row layouts
        for top in [127.0, 84.0, 72.5, 60.25, 30.0] {
            let rows = Rows::new(None, top, 200.0);
            for (row, pitch) in rows.visible(400.0) {
                let y = rows.y_of_row(row);
                // the row is drawn from y - row_h() to y: its middle, and just inside both edges
                for yy in [y - super::row_h() * 0.5, y - super::row_h() + 0.5, y - 0.5] {
                    assert_eq!(rows.pitch_at(yy), pitch, "top {top} row {row} y {yy}");
                }
            }
        }
        let rows = Rows::new(Some(vec![40, 52, 67]), 0.0, 100.0);
        for (row, pitch) in rows.visible(400.0) {
            assert_eq!(rows.pitch_at(rows.y_of_row(row) - super::row_h() * 0.5), pitch);
        }
        // a note is drawn in its pitch's row
        let rows = Rows::new(None, 80.0, 0.0);
        let y = rows.note_y(64).unwrap();
        assert_eq!(rows.pitch_at(y - super::row_h() * 0.5), 64);
    }
}
