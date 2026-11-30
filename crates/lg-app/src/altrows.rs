//! Inactive track alternatives shown as rows under their track (Logic's "Use track
//! alternatives": with Show Track Alternatives on and the alternatives pop-up's Show Inactive
//! ticked). Each row shows the alternative's name, an On/Off button that makes it play instead
//! of the active one, and its regions, which are edited as on a normal track: click to select
//! (Shift: add), drag to move (Option: copy), Delete removes them. Move / Copy Selected Regions
//! to Focused Track take them onto the selected track's active alternative.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::sync::Mutex;

use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};
use lg_core::arrange;

use crate::app::App;
use crate::look;

pub const COMMANDS: &[&str] = &["Copy Selected Regions to Focused Track"];

pub const ALT_H: f32 = 40.0;

#[derive(Default)]
struct AltUi {
    /// Selected regions on inactive alternatives: (track id, alternative, region).
    sel: Vec<(u64, usize, usize)>,
    /// A drag: the press tick and the regions' starts before it.
    drag: Option<(f32, Vec<((u64, usize, usize), u32)>, bool)>,
}

static UI: Mutex<AltUi> = Mutex::new(AltUi { sel: Vec::new(), drag: None });

fn ui_state() -> std::sync::MutexGuard<'static, AltUi> {
    UI.lock().unwrap_or_else(|e| e.into_inner())
}

/// The inactive alternatives of track `t` shown as rows (none unless shown).
pub fn shown(app: &App, t: usize) -> usize {
    if !app.ta.show_alternatives || app.ta.hide_inactive_alts {
        return 0;
    }
    app.project.as_ref().and_then(|p| p.tracks.get(t)).map_or(0, |tr| tr.extra.alternatives.len())
}

/// The height the rows add under track `t`.
pub fn h(app: &App, t: usize) -> f32 {
    shown(app, t) as f32 * ALT_H
}

/// The selection on inactive alternatives, as (track, alternative, region) indices.
pub fn selection(app: &App) -> Vec<(usize, usize, usize)> {
    let Some(p) = app.project.as_ref() else { return Vec::new() };
    ui_state().sel.iter().filter_map(|&(id, k, r)| {
        let t = p.tracks.iter().position(|x| x.extra.id == id)?;
        (p.tracks[t].extra.alternatives.get(k)?.regions.len() > r).then_some((t, k, r))
    }).collect()
}

fn id_of(app: &App, t: usize) -> u64 {
    app.project.as_ref().and_then(|p| p.tracks.get(t)).map_or(0, |x| x.extra.id)
}

/// The rows of track `t`'s inactive alternatives from `y0` down.
#[allow(clippy::too_many_arguments)]
pub fn rows(app: &mut App, ui: &mut egui::Ui, headers_x: (f32, f32), lanes: Rect, y0: f32, t: usize, x_of: &dyn Fn(f32) -> f32, tick_of: &dyn Fn(f32) -> f32) {
    let n = shown(app, t);
    let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)).cloned() else { return };
    let id = id_of(app, t);
    let body = look::region_color(tr.kind);
    let p = ui.painter().clone();
    let mut switch = None;
    for k in 0..n {
        let alt = &tr.extra.alternatives[k];
        let y = y0 + k as f32 * ALT_H;
        let head = Rect::from_min_max(pos2(headers_x.0, y), pos2(headers_x.1, y + ALT_H));
        let lane = Rect::from_min_max(pos2(lanes.min.x, y), pos2(lanes.max.x, y + ALT_H));
        p.rect_filled(head, 0.0, look::ta_header_selected().gamma_multiply(0.5));
        p.hline(head.x_range(), head.max.y - 0.5, Stroke::new(1.0, look::ta_header_sep()));
        p.hline(lane.x_range(), lane.max.y - 0.5, Stroke::new(1.0, look::ta_lane_line()));
        // the On/Off button: this alternative plays instead
        let pw = Rect::from_min_size(pos2(head.min.x + 24.0, head.center().y - 8.0), vec2(16.0, 16.0));
        p.rect_filled(pw, 3.0, Color32::from_gray(0x48));
        crate::glyphs::paint(&p, pw, crate::glyphs::ph::POWER, 11.0, Color32::from_gray(0xb0));
        if ui.interact(pw, ui.id().with(("alt-on", t, k)), Sense::click()).on_hover_text("Make this alternative the active one").clicked() {
            switch = Some(k);
        }
        p.text(pos2(pw.max.x + 6.0, head.center().y), Align2::LEFT_CENTER, format!("{}: {}", tr.name, alt.name), look::regular(11.0), look::text_dim());
        // its regions
        let sel = ui_state().sel.clone();
        let lane_resp = ui.interact(lane, ui.id().with(("alt-lane", t, k)), Sense::click());
        if lane_resp.clicked() && !ui.input(|i| i.modifiers.shift) {
            ui_state().sel.clear();
        }
        for (r, g) in alt.regions.iter().enumerate() {
            let rr = Rect::from_min_max(pos2(x_of(g.start as f32), y + 3.0), pos2(x_of((g.start + g.length) as f32).max(x_of(g.start as f32) + 4.0), y + ALT_H - 3.0));
            if !rr.intersects(lane) {
                continue;
            }
            let on = sel.contains(&(id, k, r));
            p.with_clip_rect(lane).rect_filled(rr, 3.0, if on { body } else { body.gamma_multiply(0.55) });
            if on {
                p.with_clip_rect(lane).rect_stroke(rr, 3.0, Stroke::new(1.2, Color32::WHITE), egui::StrokeKind::Inside);
            }
            p.with_clip_rect(rr.intersect(lane)).text(rr.min + vec2(4.0, 2.0), Align2::LEFT_TOP, &g.name, look::regular(10.0), Color32::WHITE);
            for nt in &g.notes {
                let ny = rr.max.y - 3.0 - (nt.pitch as f32 - 24.0).clamp(0.0, 84.0) / 84.0 * (rr.height() - 14.0);
                p.with_clip_rect(rr.intersect(lane)).hline(x_of(nt.pos as f32)..=x_of((nt.pos + nt.len) as f32).max(x_of(nt.pos as f32) + 1.5), ny, Stroke::new(1.2, Color32::from_white_alpha(200)));
            }
            let resp = ui.interact(rr.intersect(lane), ui.id().with(("alt-reg", t, k, r)), Sense::click_and_drag());
            let shift = ui.input(|i| i.modifiers.shift);
            if resp.clicked() || (resp.drag_started() && !on) {
                let mut s = ui_state();
                if shift && resp.clicked() {
                    if let Some(i) = s.sel.iter().position(|x| *x == (id, k, r)) { s.sel.remove(i); } else { s.sel.push((id, k, r)); }
                } else if !(shift && on) {
                    s.sel = vec![(id, k, r)];
                }
                drop(s);
                app.selected_region = None;
                app.selected_regions.clear();
            }
            if resp.drag_started() {
                let from = ui.input(|i| i.pointer.press_origin()).map_or(0.0, |pp| tick_of(pp.x));
                let copy = ui.input(|i| i.modifiers.alt);
                app.checkpoint(if copy { "Copy Regions" } else { "Move Regions" });
                let starts = selection_starts(app);
                if copy {
                    copy_selection(app);
                }
                ui_state().drag = Some((from, starts, copy));
            }
            if resp.dragged() {
                let d = ui_state().drag.clone();
                if let (Some((from, starts, _)), Some(pp)) = (d, resp.interact_pointer_pos()) {
                    let delta = snap(app, tick_of(pp.x) - from);
                    move_to(app, &starts, delta);
                }
            }
            if resp.drag_stopped() && ui_state().drag.take().is_some() {
                app.after_edit();
            }
            egui::Popup::context_menu(&resp).show_fit(|ui| {
                for c in ["Move Selected Regions to Focused Track", "Copy Selected Regions to Focused Track"] {
                    if ui.button(c).clicked() {
                        command(app, c);
                        ui.close();
                    }
                }
            });
        }
    }
    if let Some(k) = switch {
        crate::trackarea::switch_alternative_pub(app, t, k);
        ui_state().sel.clear();
    }
}

fn snap(app: &App, d: f32) -> i64 {
    let g = (app.bar_ticks() / 16).max(1) as f32;
    ((d / g).round() * g) as i64
}

fn selection_starts(app: &App) -> Vec<((u64, usize, usize), u32)> {
    let p = app.project.as_ref().unwrap();
    selection(app).into_iter().map(|(t, k, r)| ((p.tracks[t].extra.id, k, r), p.tracks[t].extra.alternatives[k].regions[r].start)).collect()
}

fn move_to(app: &mut App, starts: &[((u64, usize, usize), u32)], delta: i64) {
    let Some(p) = app.project.as_mut() else { return };
    for &((id, k, r), s0) in starts {
        let Some(tr) = p.tracks.iter_mut().find(|x| x.extra.id == id) else { continue };
        let Some(g) = tr.extra.alternatives.get_mut(k).and_then(|a| a.regions.get_mut(r)) else { continue };
        let ns = (s0 as i64 + delta).max(0) as u32;
        let d = ns as i64 - g.start as i64;
        g.start = ns;
        for n in &mut g.notes {
            n.pos = (n.pos as i64 + d).max(0) as u32;
        }
    }
}

/// Option-drag: the selected regions copied in place first (the copies stay, the originals move).
fn copy_selection(app: &mut App) {
    let sel = selection(app);
    let Some(p) = app.project.as_mut() else { return };
    for (t, k, r) in sel {
        let g = p.tracks[t].extra.alternatives[k].regions[r].clone();
        p.tracks[t].extra.alternatives[k].regions.push(g);
    }
}

/// Delete: the selected regions of inactive alternatives go. False with none selected.
pub fn delete(app: &mut App) -> bool {
    let mut sel = selection(app);
    if sel.is_empty() {
        return false;
    }
    app.checkpoint("Delete Regions");
    sel.sort_by(|a, b| b.cmp(a));
    if let Some(p) = app.project.as_mut() {
        for (t, k, r) in sel {
            p.tracks[t].extra.alternatives[k].regions.remove(r);
        }
    }
    ui_state().sel.clear();
    app.after_edit();
    true
}

/// Move / Copy Selected Regions to Focused Track for regions on inactive alternatives (onto
/// the selected track's active alternative); Copy also for the ordinary selection.
pub fn command(app: &mut App, name: &str) -> bool {
    // (regions selected on the tracks since: the rows' selection is over)
    if app.selected_region.is_some() || !app.selected_regions.is_empty() {
        ui_state().sel.clear();
    }
    let copy = match name {
        "Move Selected Regions to Focused Track" => false,
        "Copy Selected Regions to Focused Track" => true,
        "Delete" | "Delete Selected" if !selection(app).is_empty() => return delete(app),
        _ => return false,
    };
    let mut sel = selection(app);
    let Some(to) = app.selected_track.filter(|&t| app.project.as_ref().is_some_and(|p| t < p.tracks.len())) else { return false };
    if sel.is_empty() {
        if !copy {
            return false;
        }
        // (the ordinary selection, copied)
        let regs: Vec<lg_core::Region> = app.region_selection().into_iter().filter(|s| s.0 != to).filter_map(|(t, r)| app.project.as_ref()?.tracks.get(t)?.regions.get(r).cloned()).collect();
        if regs.is_empty() {
            return false;
        }
        app.checkpoint("Copy Selected Regions to Focused Track");
        put(app, to, regs);
        return true;
    }
    app.checkpoint(if copy { "Copy Selected Regions to Focused Track" } else { "Move Selected Regions to Focused Track" });
    sel.sort_by(|a, b| b.cmp(a));
    let mut regs = Vec::new();
    if let Some(p) = app.project.as_mut() {
        for &(t, k, r) in &sel {
            let a = &mut p.tracks[t].extra.alternatives[k];
            regs.push(if copy { a.regions[r].clone() } else { a.regions.remove(r) });
        }
    }
    regs.reverse();
    ui_state().sel.clear();
    put(app, to, regs);
    true
}

fn put(app: &mut App, to: usize, regs: Vec<lg_core::Region>) {
    if let Some(p) = app.project.as_mut() {
        let base = p.tracks[to].regions.len();
        let n = regs.len();
        p.tracks[to].regions.extend(regs.into_iter().map(|mut r| {
            r.source = None;
            r
        }));
        app.selected_regions = (base..base + n).map(|r| (to, r)).collect();
        app.selected_region = app.selected_regions.first().copied();
    }
    app.after_edit();
}

/// For tests: select regions on inactive alternatives.
pub fn select(app: &App, v: &[(usize, usize, usize)]) {
    let s: Vec<(u64, usize, usize)> = v.iter().map(|&(t, k, r)| (id_of(app, t), k, r)).collect();
    ui_state().sel = s;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app_with_alts() -> App {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        for i in 0..2 {
            let mut t = lg_core::Track::new(&format!("T{i}"), lg_core::TrackKind::Instrument);
            t.extra.id = 900 + i;
            p.tracks.push(t);
        }
        let r = |s: u32| lg_core::Region { name: "R".into(), start: s, length: 960, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        p.tracks[0].regions.push(r(0));
        arrange::new_alternative(&mut p.tracks[0], false);
        p.tracks[0].regions.push(r(1920));
        app.ta.show_alternatives = true;
        app.ta.hide_inactive_alts = false;
        app.selected_region = None;
        app.selected_regions.clear();
        app
    }

    #[test]
    fn inactive_alternatives_show_as_rows_and_hand_regions_over() {
        let mut app = app_with_alts();
        assert_eq!(shown(&app, 0), 1);
        assert_eq!(h(&app, 1), 0.0);
        app.ta.hide_inactive_alts = true;
        assert_eq!(shown(&app, 0), 0);
        app.ta.hide_inactive_alts = false;
        // copy then move the inactive alternative's region onto the selected track
        app.selected_track = Some(1);
        select(&app, &[(0, 0, 0)]);
        assert!(command(&mut app, "Copy Selected Regions to Focused Track"));
        assert_eq!(app.project.as_ref().unwrap().tracks[1].regions.len(), 1);
        app.selected_region = None;
        app.selected_regions.clear();
        select(&app, &[(0, 0, 0)]);
        assert_eq!(selection(&app), vec![(0, 0, 0)], "ids {:?}", app.project.as_ref().unwrap().tracks.iter().map(|t| t.extra.id).collect::<Vec<_>>());
        app.selected_track = Some(1);
        assert!(command(&mut app, "Move Selected Regions to Focused Track"));
        let p = app.project.as_ref().unwrap();
        assert_eq!((p.tracks[1].regions.len(), p.tracks[0].extra.alternatives[0].regions.len()), (2, 0));
        app.undo();
        assert_eq!(app.project.as_ref().unwrap().tracks[0].extra.alternatives[0].regions.len(), 1);
        app.selected_region = None;
        app.selected_regions.clear();
        // edited like a normal track: moved and deleted
        select(&app, &[(0, 0, 0)]);
        let starts = selection_starts(&app);
        move_to(&mut app, &starts, 480);
        assert_eq!(app.project.as_ref().unwrap().tracks[0].extra.alternatives[0].regions[0].start, 480);
        assert!(delete(&mut app));
        assert!(app.project.as_ref().unwrap().tracks[0].extra.alternatives[0].regions.is_empty());
    }
}
