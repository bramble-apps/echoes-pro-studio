//! Step FX's window: the step modulators (display with drawing across bars, ties, the length
//! handle, step buttons, scroll bar), the envelope dots, the Preset pop-up menu with user
//! patterns, the XY pad, the effects order and the processors (the filter type renames the
//! Cutoff / Res knobs).

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::path::PathBuf;

use egui::{Align2, Color32, Rect, Sense, Stroke, pos2, vec2};

use crate::fxviews::{Live, rows, v};
use crate::look;
use crate::userpat::{self, Current};
use lg_dsp::Param;
use lg_fx::step_fx::*;

/// Steps shown at once; the scroll bar moves to the others.
const VIS: usize = 16;
const EXTRA: f32 = 14.0;
const DOT_H: f32 = 12.0;
const NUM_H: f32 = 16.0;
const PLUGIN: &str = "Step FX";

fn steps_of(params: &[Param], values: &[f32], m: usize, n: usize) -> Vec<[f32; 3]> {
    (0..n).map(|s| [v(params, values, step_id(m, s, 0)), v(params, values, step_id(m, s, 1)), v(params, values, step_id(m, s, 2))]).collect()
}

/// The pattern's values, for noticing a change (the Custom item).
fn flat(steps: &[[f32; 3]]) -> Vec<f32> {
    let mut o = vec![steps.len() as f32];
    o.extend(steps.iter().flatten().copied());
    o
}

fn body(steps: &[[f32; 3]]) -> String {
    steps.iter().map(|s| format!("{} {} {}\n", s[0], s[1], s[2])).collect()
}

fn parse(t: &str) -> Vec<[f32; 3]> {
    t.lines().filter_map(|l| {
        let w: Vec<f32> = l.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        (w.len() == 3).then(|| [w[0].clamp(0.0, 1.0), w[1].clamp(0.0, 8.0), w[2]])
    }).take(MAX_STEPS).collect()
}

/// The covered steps' arrays for the tie helpers.
fn lens_ons(steps: &[[f32; 3]]) -> (Vec<f32>, Vec<bool>) {
    (steps.iter().map(|s| s[1]).collect(), steps.iter().map(|s| s[2] >= 0.5).collect())
}

/// Create (tie = true) or remove the tie between steps s and s + 1; the changes.
pub fn toggle_tie(lens: &[f32], ons: &[bool], s: usize) -> Vec<(usize, Option<f32>, Option<bool>)> {
    // (step, new length, new on)
    if s + 1 >= lens.len() {
        return Vec::new();
    }
    let h = tie_head(lens, ons, s);
    if tie_head(lens, ons, s + 1) != s + 1 {
        // untie: the head ends at s; what it covered beyond goes to s + 1
        let covered = h + lens[h].ceil().max(1.0) as usize;
        let mut out = vec![(h, Some((s + 1 - h) as f32), None)];
        if covered > s + 1 {
            out.push((s + 1, Some((covered - (s + 1)) as f32), None));
        }
        out
    } else {
        let l = ((s + 1 - h) as f32 + lens[s + 1].ceil().max(1.0)).min(8.0);
        vec![(h, Some(l), Some(true))]
    }
}

fn apply(ctx: &egui::Context, key: egui::Id, m: usize, name: String, steps: Vec<[f32; 3]>, file: Option<PathBuf>, set: &mut Vec<(u32, f32)>) {
    if steps.is_empty() {
        return;
    }
    set.extend(pattern_sets(m, &steps));
    userpat::set_current(ctx, key, Current { name, file, snap: flat(&steps) });
}

/// The Preset pop-up menu with the Previous / Next arrows.
fn preset_bar(ui: &mut egui::Ui, params: &[Param], values: &[f32], slot: (usize, usize), m: usize, set: &mut Vec<(u32, f32)>) {
    let ctx = ui.ctx().clone();
    let key = egui::Id::new(("sfx-cur", slot, m));
    let n = (v(params, values, mod_id(m, M_LENGTH)).round() as usize).clamp(1, MAX_STEPS);
    let steps = steps_of(params, values, m, n);
    let now = flat(&steps);
    let cur = userpat::current(&ctx, key, "Default", &now);
    let custom = cur.custom(&now);
    let users = userpat::list(PLUGIN);
    // the list the arrows walk: supplied patterns, then the user's
    let mut all: Vec<(String, Option<PathBuf>)> = PRESETS.iter().map(|p| (p.to_string(), None)).collect();
    all.extend(users.iter().map(|p| (userpat::name_of(p), Some(p.clone()))));
    let at = (!custom).then(|| all.iter().position(|(n, f)| *n == cur.name && *f == cur.file)).flatten();
    let load = |set: &mut Vec<(u32, f32)>, i: usize| {
        let (name, file) = all[i].clone();
        let st = match &file {
            Some(p) => std::fs::read_to_string(p).map(|t| parse(&t)).unwrap_or_default(),
            None => preset(i),
        };
        apply(&ctx, key, m, name, st, file, set);
    };
    ui.horizontal(|ui| {
        let step = |back: bool| -> usize {
            match at {
                Some(i) => if back { (i + all.len() - 1) % all.len() } else { (i + 1) % all.len() },
                None => if back { all.len() - 1 } else { 0 },
            }
        };
        if ui.button("◀").on_hover_text("Previous pattern preset").clicked() {
            load(set, step(true));
        }
        let label = if custom { "Custom".to_string() } else { cur.name.clone() };
        ui.menu_button_fit(format!("Preset: {label} ⌄"), |ui| {
            if custom {
                let _ = ui.add(egui::Button::selectable(true, "Custom"));
                ui.separator();
            }
            for (i, (name, file)) in all.iter().enumerate() {
                if file.is_none() && ui.add(egui::Button::selectable(at == Some(i), name)).clicked() {
                    load(set, i);
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Save As…").clicked() {
                ctx.data_mut(|d| d.insert_temp(egui::Id::new(("sfx-saveas", slot, m)), userpat::name_of(cur.file.as_deref().unwrap_or(std::path::Path::new("")))));
                ui.close();
            }
            if ui.add_enabled(cur.file.is_some(), egui::Button::new("Delete User Preset")).clicked() {
                if let Some(f) = &cur.file {
                    userpat::delete(f);
                    userpat::set_current(&ctx, key, Current { name: cur.name.clone(), file: None, snap: Vec::new() });
                }
                ui.close();
            }
            if !users.is_empty() {
                ui.separator();
                for (i, (name, file)) in all.iter().enumerate() {
                    if file.is_some() && ui.add(egui::Button::selectable(at == Some(i), name)).clicked() {
                        load(set, i);
                        ui.close();
                    }
                }
            }
        });
        if ui.button("▶").on_hover_text("Next pattern preset").clicked() {
            load(set, step(false));
        }
    });
    // Save As: a name field with Save and Cancel
    let sa = egui::Id::new(("sfx-saveas", slot, m));
    if let Some(mut name) = ctx.data(|d| d.get_temp::<String>(sa)) {
        let mut done = false;
        egui::Window::new("Save As").id(sa.with("win")).collapsible(false).resizable(false).show(&ctx, |ui| {
            ui.label("Name of the pattern:");
            let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(200.0));
            let ok = !userpat::clean(&name).is_empty();
            ui.horizontal(|ui| {
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.add_enabled(ok, egui::Button::new("Save")).clicked() || (enter && ok)) && ok {
                    if let Some(p) = userpat::write(PLUGIN, &name, &body(&steps)) {
                        userpat::set_current(&ctx, key, Current { name: userpat::name_of(&p), file: Some(p), snap: now.clone() });
                    }
                    done = true;
                }
                if ui.button("Cancel").clicked() {
                    done = true;
                }
            });
        });
        ctx.data_mut(|d| {
            if done {
                d.remove::<String>(sa);
            } else {
                d.insert_temp(sa, name);
            }
        });
    }
}

pub fn view(ui: &mut egui::Ui, params: &[Param], values: &[f32], live: &Live, slot: (usize, usize), set: &mut Vec<(u32, f32)>) {
    let g = |id| v(params, values, id);
    let m = (g(SELECTED_MOD).round() as usize).min(2);
    ui.horizontal(|ui| {
        for k in 0..3 {
            let on = g(mod_id(k, M_ON)) >= 0.5;
            if ui.add(egui::Button::selectable(on, if on { "⏻" } else { "○" })).clicked() {
                set.push((mod_id(k, M_ON), if on { 0.0 } else { 1.0 }));
            }
            let t = g(mod_id(k, M_TARGET)).round() as usize;
            // the Target pop-up menu chooses the modulator's target and also selects the modulator
            let label = format!("{}{} {}", if k == m { "● " } else { "" }, k + 1, TARGETS[t.min(TARGETS.len() - 1)]);
            let menu = ui.menu_button_fit(label, |ui| {
                for (i, name) in TARGETS.iter().enumerate() {
                    if ui.selectable_label(i == t, *name).clicked() {
                        set.push((mod_id(k, M_TARGET), i as f32));
                        set.push((SELECTED_MOD, k as f32));
                        ui.close();
                    }
                }
            });
            if menu.response.clicked() {
                set.push((SELECTED_MOD, k as f32));
            }
        }
    });
    preset_bar(ui, params, values, slot, m, set);
    let now = live.get(["Step 1", "Step 2", "Step 3"][m]).map(|v| v as usize);
    display(ui, params, values, m, now, set);
    ui.label(egui::RichText::new("Drag across the bars to draw levels; drag a bar's right edge (or Alt-drag) for its length. Click the line between two dots to tie or untie; drag across the numbers to flip steps; drag the handle after the last step for the pattern length.").size(11.0).color(look::text_dim()));
    envelope(ui, params, values, m, set);
    set.extend(rows(ui, params, values, &[mod_id(m, M_TARGET), mod_id(m, M_DEPTH), mod_id(m, M_RATE), mod_id(m, M_SWING), mod_id(m, M_LENGTH), mod_id(m, M_ATTACK), mod_id(m, M_ACURVE), mod_id(m, M_HOLD), mod_id(m, M_RELEASE), mod_id(m, M_RCURVE), mod_id(m, M_ACTION)], "sfx-mod"));
    // XY pad
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let (r, resp) = ui.allocate_exact_size(vec2(160.0, 160.0), Sense::click_and_drag());
        let p = ui.painter();
        p.rect_filled(r, 6.0, look::lcd_bg());
        let c = pos2(r.min.x + r.width() * g(XY + 10), r.max.y - r.height() * g(XY + 11));
        p.circle_filled(c, 7.0, Color32::from_rgb(0x40, 0x90, 0xf0));
        if let Some(pp) = resp.interact_pointer_pos().filter(|_| resp.is_pointer_button_down_on()) {
            set.push((XY + 10, ((pp.x - r.min.x) / r.width()).clamp(0.0, 1.0)));
            set.push((XY + 11, ((r.max.y - pp.y) / r.height()).clamp(0.0, 1.0)));
        }
        ui.vertical(|ui| {
            set.extend(rows(ui, params, values, &(XY..XY + 10).collect::<Vec<_>>(), "sfx-xy"));
        });
    });
    // the effects order strip
    ui.horizontal(|ui| {
        ui.label("Order:");
        let order: Vec<usize> = (0..5).map(|k| g(ORDER + k).round() as usize).collect();
        let ons = [MOD_ON, DLY_ON, FLT_ON, DST_ON, REV_ON];
        for (k, pr) in order.iter().enumerate() {
            let on = g(ons[*pr]) >= 0.5;
            let resp = ui.add(egui::Button::new(egui::RichText::new(PROCESSORS[*pr]).color(if on { look::text() } else { look::text_dim() })).sense(Sense::click_and_drag()));
            if resp.clicked() {
                set.push((ons[*pr], if on { 0.0 } else { 1.0 }));
            }
            // drag sideways: swap with the neighbour on that side
            if resp.drag_stopped() {
                let dx = resp.drag_delta().x + ui.input(|i| i.pointer.delta().x);
                let to = if dx < 0.0 && k > 0 { k - 1 } else if dx > 0.0 && k < 4 { k + 1 } else { k };
                if to != k {
                    set.push((ORDER + to as u32, *pr as f32));
                }
            }
            resp.on_hover_text("Click: on / off. Drag sideways to move it in the chain.");
        }
    });
    egui::CollapsingHeader::new("Effects").id_salt("sfx-proc").default_open(true).show(ui, |ui| {
        let (named, ids) = filter_named(params, values);
        // the continuous parameters the XY pad can move are knobs with a blue ring (the pad's range)
        // and a dot (the value now); the rest stay rows
        let is_knob = |id: u32| named.iter().find(|p| p.id == id).is_some_and(|p| !matches!(p.unit, lg_dsp::Unit::Menu | lg_dsp::Unit::OnOff) && target_of_param(id).is_some());
        let knob_ids: Vec<u32> = ids.iter().copied().filter(|id| is_knob(*id)).collect();
        let row_ids: Vec<u32> = ids.iter().copied().filter(|id| !is_knob(*id)).collect();
        set.extend(rows(ui, &named, values, &row_ids, "sfx-p"));
        ui.horizontal_wrapped(|ui| {
            for id in knob_ids {
                let Some(i) = named.iter().position(|p| p.id == id) else { continue };
                let prm = &named[i];
                let (r, _) = ui.allocate_exact_size(vec2(74.0, 96.0), Sense::hover());
                let kr = Rect::from_center_size(r.center(), vec2(70.0, 88.0));
                let mut val = values[i];
                let (range, dot) = xy_ring(params, values, id, prm.min, prm.max);
                let pc = prm.clone();
                if crate::widgets::knob_ex(ui, kr, ui.scope_id().with(("sfx-knob", id)), &mut val, prm.min, prm.max, prm.default, prm.name.trim_start_matches("Filter ").trim_start_matches("Delay ").trim_start_matches("Mod FX ").trim_start_matches("Reverb ").trim_start_matches("Distortion "), &|x| crate::pluginwin::fmt(&pc, x), 4.0) {
                    set.push((id, val));
                }
                if let Some((lo, hi)) = range {
                    // (the knob's own geometry: widgets::knob_ex)
                    let d = kr.width().min(kr.height() - 18.0) - 4.0;
                    let c = pos2(kr.center().x, kr.min.y + d / 2.0 + 2.0);
                    let rad = d / 2.0 + 4.0;
                    let at = |f: f32| {
                        let a = std::f32::consts::PI * (0.5 + 1.0 / 6.0) + std::f32::consts::PI * 5.0 / 3.0 * f.clamp(0.0, 1.0);
                        c + vec2(a.cos(), a.sin()) * rad
                    };
                    let pts: Vec<egui::Pos2> = (0..=20).map(|k| at(lo + (hi - lo) * k as f32 / 20.0)).collect();
                    ui.painter().add(egui::Shape::line(pts, Stroke::new(3.0, Color32::from_rgb(0x3a, 0x9c, 0xf6))));
                    if let Some(dv) = dot {
                        ui.painter().circle_filled(at(dv), 3.5, Color32::from_rgb(0x8c, 0xc8, 0xff));
                    }
                }
            }
        });
    });
}

/// The XY pad's modulation of a parameter, as positions on the knob (0..1): the range its
/// axes can move it over around its value, and where it is moved to now. None when no axis that
/// is on has this parameter as a target.
pub fn xy_ring(params: &[Param], values: &[f32], id: u32, min: f32, max: f32) -> (Option<(f32, f32)>, Option<f32>) {
    let Some(t) = target_of_param(id) else { return (None, None) };
    let g = |i: u32| v(params, values, i);
    let (mut spread, mut moved, mut any) = (0.0f32, 0.0f32, false);
    for a in 0..2u32 {
        let b = XY + 5 * a;
        if g(b) < 0.5 {
            continue;
        }
        let pad = g(XY + 10 + a) - 0.5;
        for k in 0..2u32 {
            if g(b + 1 + k).round() as usize == t {
                let depth = g(b + 3 + k) / 100.0;
                spread += depth.abs();
                moved += pad * 2.0 * depth;
                any = true;
            }
        }
    }
    if !any {
        return (None, None);
    }
    let n = ((g(id) - min) / (max - min).max(1e-9)).clamp(0.0, 1.0);
    (Some(((n - spread).clamp(0.0, 1.0), (n + spread).clamp(0.0, 1.0))), Some((n + moved).clamp(0.0, 1.0)))
}

/// The processors' parameters with the Filter's Cutoff / Res / third knob renamed for the
/// chosen filter type (a knob the type doesn't use is left out): (params, ids to show).
pub fn filter_named(params: &[Param], values: &[f32]) -> (Vec<Param>, Vec<u32>) {
    let labels = filter_labels(v(params, values, FLT_TYPE).round().max(0.0) as usize);
    let mut named = params.to_vec();
    let mut skip = Vec::new();
    for (id, lab) in [(FLT_CUT, labels[0]), (FLT_RES, labels[1]), (FLT_DRIVE, labels[2])] {
        if lab.is_empty() {
            skip.push(id);
        } else if let Some(p) = named.iter_mut().find(|p| p.id == id) {
            p.name = lg_fx::kit::leak(format!("Filter {lab}"));
        }
    }
    let ids = params.iter().map(|p| p.id).filter(|id| (MOD_ON..=OUTPUT).contains(id) && !skip.contains(id)).collect();
    (named, ids)
}

fn display(ui: &mut egui::Ui, params: &[Param], values: &[f32], m: usize, now: Option<usize>, set: &mut Vec<(u32, f32)>) {
    let n = (v(params, values, mod_id(m, M_LENGTH)).round() as usize).clamp(1, MAX_STEPS);
    let steps = steps_of(params, values, m, n);
    let (lens, ons) = lens_ons(&steps);
    let first_key = ui.scope_id().with(("sfx-first", m));
    let maxfirst = n.saturating_sub(VIS);
    let mut first: usize = ui.data(|d| d.get_temp(first_key)).unwrap_or(0);
    first = first.min(maxfirst);
    let (area, hover) = ui.allocate_exact_size(vec2(ui.available_width(), 170.0), Sense::hover());
    if hover.hovered() {
        let sd = ui.input(|i| i.smooth_scroll_delta);
        let d = if sd.x.abs() > sd.y.abs() { sd.x } else { sd.y };
        if d.abs() > 1.0 {
            first = (first as i64 - (d / 20.0).round() as i64).clamp(0, maxfirst as i64) as usize;
        }
    }
    let p = ui.painter().clone();
    p.rect_filled(area, 6.0, look::lcd_bg());
    let gw = (area.width() - EXTRA).max(VIS as f32);
    let w = gw / VIS as f32;
    let top = area.min.y + 4.0;
    let bars_bottom = area.max.y - DOT_H - NUM_H;
    let blue = Color32::from_rgb(0x40, 0x90, 0xf0);
    let x_of = |s: usize| area.min.x + (s as f32 - first as f32) * w;
    let alt = ui.input(|i| i.modifiers.alt);
    let shift = ui.input(|i| i.modifiers.shift);
    // bars, tie lines, the dots row and the numbers
    let tied_next: Vec<bool> = (0..n).map(|s| s + 1 < n && tie_head(&lens, &ons, s + 1) != s + 1).collect();
    for k in 0..VIS {
        let s = first + k;
        if s >= n {
            break;
        }
        let (lvl, len, on) = (steps[s][0], steps[s][1], ons[s]);
        let x0 = x_of(s);
        let covered = tie_head(&lens, &ons, s) != s;
        let col = if now == Some(s) { look::text() } else if on { look::accent() } else { look::text_dim() };
        if !covered {
            let bw = (w - 3.0) * len.min(1.0);
            let r = Rect::from_min_max(pos2(x0 + 1.5, bars_bottom - (bars_bottom - top) * lvl), pos2(x0 + 1.5 + bw, bars_bottom));
            p.rect_filled(r, 2.0, col);
            if len > 1.0 {
                let end = x0 + w * len.min((first + VIS - s) as f32) - 1.5;
                p.rect_filled(Rect::from_min_max(pos2(r.max.x, r.min.y), pos2(end.max(r.max.x), r.min.y + 3.0)), 0.0, look::mix(col, look::lcd_bg(), 0.4));
            }
        }
        let num = Rect::from_min_max(pos2(x0, area.max.y - NUM_H), pos2(x0 + w, area.max.y));
        p.text(num.center(), Align2::CENTER_CENTER, (s + 1).to_string(), look::regular(10.0), if on { look::text() } else { look::text_dim() });
        // the dot (blue and joined by lines when tied) on the step number button
        let c = pos2(x0 + w / 2.0, area.max.y - NUM_H - DOT_H / 2.0);
        let tied = tied_next[s] || covered;
        if tied_next[s] {
            p.line_segment([c, c + vec2(w, 0.0)], Stroke::new(2.0, blue));
        }
        p.circle_filled(c, 3.5, if tied { blue } else { look::text_dim() });
    }
    // draw levels across several bars; length from the bar's right edge (or Alt)
    let bars = Rect::from_min_max(area.min, pos2(area.min.x + gw, bars_bottom));
    let resp = ui.interact(bars, ui.scope_id().with(("sfx-bars", m)), Sense::click_and_drag());
    let dk = ui.scope_id().with(("sfx-drag", m));
    let pos = resp.interact_pointer_pos().filter(|_| resp.is_pointer_button_down_on());
    if let Some(pp) = pos {
        let mut st: Option<(u8, usize, f32)> = ui.data(|d| d.get_temp(dk));
        let sp = (((pp.x - area.min.x) / w).floor().max(0.0) as usize).min(VIS - 1) + first;
        if sp < n {
            let lvl = ((bars_bottom - pp.y) / (bars_bottom - top)).clamp(0.0, 1.0);
            if st.is_none() {
                let edge = |c: usize| {
                    let x0 = x_of(c);
                    if lens[c] > 1.0 { x0 + w * lens[c] - 1.5 } else { x0 + 1.5 + (w - 3.0) * lens[c] }
                };
                let near = (sp.saturating_sub(7)..=sp).rev().find(|&c| ons[c] && tie_head(&lens, &ons, c) == c && (pp.x - edge(c)).abs() < 6.0);
                st = Some(match (alt, near) {
                    (_, Some(c)) => (1, c, 0.0),
                    (true, None) => (1, sp, 0.0),
                    _ => (0, sp, lvl),
                });
                if st.is_some_and(|s| s.0 == 0) {
                    set.push((step_id(m, sp, 0), lvl));
                }
            }
            if let Some((mode, s0, plvl)) = st {
                if mode == 0 {
                    let (a, b) = (s0.min(sp), s0.max(sp));
                    for s2 in a..=b {
                        let t = if a == b { 1.0 } else if s0 <= sp { (s2 - a) as f32 / (b - a) as f32 } else { (b - s2) as f32 / (b - a) as f32 };
                        set.push((step_id(m, s2, 0), plvl + (lvl - plvl) * t));
                    }
                    st = Some((0, sp, lvl));
                } else {
                    let l = ((pp.x - x_of(s0)) / w).clamp(0.05, 8.0);
                    let l = if shift { l } else { (l * 4.0).round().max(1.0) / 4.0 };
                    set.push((step_id(m, s0, 1), l));
                    if l > 1.0 {
                        set.push((step_id(m, s0, 2), 1.0));
                    }
                }
            }
            ui.data_mut(|d| match st {
                Some(x) => {
                    d.insert_temp(dk, x);
                }
                None => {
                    d.remove::<(u8, usize, f32)>(dk);
                }
            });
        }
    } else {
        ui.data_mut(|d| d.remove::<(u8, usize, f32)>(dk));
    }
    // the step buttons: a drag across them flips each step it crosses
    let numrow = Rect::from_min_max(pos2(area.min.x, area.max.y - NUM_H), pos2(area.min.x + gw, area.max.y));
    let nresp = ui.interact(numrow, ui.scope_id().with(("sfx-nums", m)), Sense::click_and_drag());
    let nk = ui.scope_id().with(("sfx-numlast", m));
    if let Some(pp) = nresp.interact_pointer_pos().filter(|_| nresp.is_pointer_button_down_on()) {
        let s = (((pp.x - area.min.x) / w).floor().max(0.0) as usize).min(VIS - 1) + first;
        let last: Option<usize> = ui.data(|d| d.get_temp(nk));
        if s < n && last != Some(s) {
            set.push((step_id(m, s, 2), if ons[s] { 0.0 } else { 1.0 }));
            ui.data_mut(|d| d.insert_temp(nk, s));
        }
    } else {
        ui.data_mut(|d| d.remove::<usize>(nk));
    }
    // the line between two dots: click to tie or untie
    let dotrow = Rect::from_min_max(pos2(area.min.x, area.max.y - NUM_H - DOT_H), pos2(area.min.x + gw, area.max.y - NUM_H));
    let dresp = ui.interact(dotrow, ui.scope_id().with(("sfx-dots", m)), Sense::click());
    if dresp.clicked() {
        if let Some(pp) = dresp.interact_pointer_pos() {
            let t = (pp.x - area.min.x) / w - 0.5 + first as f32;
            let s = t.floor().max(0.0) as usize;
            let frac = t - t.floor();
            if t >= 0.0 && frac > 0.15 && frac < 0.85 {
                for (st, l, o) in toggle_tie(&lens, &ons, s) {
                    if let Some(l) = l {
                        set.push((step_id(m, st, 1), l));
                    }
                    if let Some(o) = o {
                        set.push((step_id(m, st, 2), if o { 1.0 } else { 0.0 }));
                    }
                }
            }
        }
    }
    // the handle after the last step: drag for the pattern length
    if n >= first && n - first <= VIS {
        let hx = x_of(n);
        let hr = Rect::from_min_max(pos2(hx - 2.0, top), pos2(hx + 4.0, bars_bottom));
        let hresp = ui.interact(hr.expand2(vec2(5.0, 0.0)), ui.scope_id().with(("sfx-handle", m)), Sense::drag());
        p.rect_filled(hr, 3.0, if hresp.hovered() || hresp.dragged() { blue } else { look::mix(blue, look::lcd_bg(), 0.5) });
        hresp.clone().on_hover_text("Drag to change the pattern length");
        if let Some(pp) = hresp.interact_pointer_pos().filter(|_| hresp.dragged()) {
            let nn = (((pp.x - area.min.x) / w).round() as i64 + first as i64).clamp(1, MAX_STEPS as i64) as usize;
            if nn != n {
                set.push((mod_id(m, M_LENGTH), nn as f32));
            }
            if pp.x > area.min.x + gw && nn >= first + VIS {
                first = (nn + 1 - VIS).min(MAX_STEPS - VIS);
            }
        }
    }
    // the scroll bar for the steps outside the display
    if n > VIS {
        let (track, _) = ui.allocate_exact_size(vec2(area.width(), 10.0), Sense::hover());
        let tw = track.width();
        let thumb = Rect::from_min_size(pos2(track.min.x + tw * first as f32 / n as f32, track.min.y), vec2(tw * VIS as f32 / n as f32, 10.0));
        let sresp = ui.interact(track, ui.scope_id().with(("sfx-scroll", m)), Sense::click_and_drag());
        if let Some(pp) = sresp.interact_pointer_pos().filter(|_| sresp.is_pointer_button_down_on()) {
            first = (((pp.x - track.min.x) / tw * n as f32 - VIS as f32 / 2.0).round().max(0.0) as usize).min(maxfirst);
        }
        let painter = ui.painter();
        painter.rect_filled(track, 4.0, look::group_bg());
        painter.rect_filled(thumb, 4.0, if sresp.hovered() { look::accent() } else { look::text_dim() });
    }
    ui.data_mut(|d| d.insert_temp(first_key, first));
}

/// The envelope display: Attack / Hold / Release as shares of the step, dots to drag, shaded
/// dots for the attack and release curve shapes.
fn envelope(ui: &mut egui::Ui, params: &[Param], values: &[f32], m: usize, set: &mut Vec<(u32, f32)>) {
    let g = |f| v(params, values, mod_id(m, f));
    let (a, h, r) = (g(M_ATTACK).clamp(0.0, 100.0), g(M_HOLD).clamp(0.0, 100.0), g(M_RELEASE).clamp(0.0, 100.0));
    let (ac, rc) = (g(M_ACURVE), g(M_RCURVE));
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width().min(420.0), 80.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(area, 6.0, look::lcd_bg());
    let (x0, xw) = (area.min.x + 8.0, area.width() - 16.0);
    let ex = |pct: f32| x0 + xw * pct / 100.0;
    let ey = |l: f32| area.max.y - 8.0 - (area.height() - 16.0) * l;
    let shape = |x: f32, c: f32| x.clamp(0.0, 1.0).powf(2f32.powf(-2.0 * c));
    let col = look::accent();
    let mut pts = vec![pos2(ex(0.0), ey(0.0))];
    for i in 0..=16 {
        let t = i as f32 / 16.0;
        pts.push(pos2(ex(a * t), ey(shape(t, ac))));
    }
    pts.push(pos2(ex(a + h), ey(1.0)));
    for i in 0..=16 {
        let t = i as f32 / 16.0;
        pts.push(pos2(ex(a + h + r * t), ey(1.0 - shape(t, -rc))));
    }
    if a + h + r < 99.9 {
        pts.push(pos2(ex(100.0), ey(0.0)));
    }
    p.add(egui::Shape::line(pts, Stroke::new(2.0, col)));
    let dot = |ui: &mut egui::Ui, id: &str, c: egui::Pos2, filled: bool| -> Option<egui::Pos2> {
        let resp = ui.interact(Rect::from_center_size(c, vec2(16.0, 16.0)), ui.scope_id().with((id, m)), Sense::drag());
        let pc = ui.painter();
        if filled {
            pc.circle_filled(c, 5.0, if resp.hovered() { look::text() } else { col });
        } else {
            pc.circle_filled(c, 4.0, look::mix(look::lcd_bg(), col, 0.45));
            pc.circle_stroke(c, 4.0, Stroke::new(1.0, col));
        }
        resp.interact_pointer_pos().filter(|_| resp.dragged())
    };
    let pct = |x: f32| ((x - x0) / xw * 100.0).clamp(0.0, 100.0);
    let id = |f| mod_id(m, f);
    if let Some(pp) = dot(ui, "env-a", pos2(ex(a), ey(1.0)), true) {
        let na = pct(pp.x);
        let nh = h.min(100.0 - na);
        set.extend([(id(M_ATTACK), na), (id(M_HOLD), nh), (id(M_RELEASE), r.min(100.0 - na - nh))]);
    }
    if let Some(pp) = dot(ui, "env-h", pos2(ex(a + h), ey(1.0)), true) {
        let nh = (pct(pp.x) - a).clamp(0.0, 100.0 - a);
        set.extend([(id(M_HOLD), nh), (id(M_RELEASE), r.min(100.0 - a - nh))]);
    }
    if let Some(pp) = dot(ui, "env-r", pos2(ex(a + h + r), ey(0.0)), true) {
        set.push((id(M_RELEASE), (pct(pp.x) - a - h).clamp(0.0, 100.0 - a - h)));
    }
    let k2 = |y: f32| (y.clamp(0.03, 0.97).ln() / 0.5f32.ln()).log2() / 2.0;
    if a > 1.0 {
        if let Some(pp) = dot(ui, "env-ac", pos2(ex(a / 2.0), ey(shape(0.5, ac))), false) {
            let y = ((area.max.y - 8.0 - pp.y) / (area.height() - 16.0)).clamp(0.0, 1.0);
            set.push((id(M_ACURVE), (-k2(y)).clamp(-1.0, 1.0)));
        }
    }
    if r > 1.0 {
        if let Some(pp) = dot(ui, "env-rc", pos2(ex(a + h + r / 2.0), ey(1.0 - shape(0.5, -rc))), false) {
            let y = ((area.max.y - 8.0 - pp.y) / (area.height() - 16.0)).clamp(0.0, 1.0);
            set.push((id(M_RCURVE), k2(1.0 - y).clamp(-1.0, 1.0)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ties_toggle_both_ways() {
        let ons = [true; 4];
        // tie 0-1: step 0 covers two steps
        let c = toggle_tie(&[1.0; 4], &ons, 0);
        assert_eq!(c, vec![(0, Some(2.0), Some(true))]);
        // untie it again
        assert_eq!(toggle_tie(&[2.0, 1.0, 1.0, 1.0], &ons, 0), vec![(0, Some(1.0), None), (1, Some(1.0), None)]);
        // tying 1-2 onto the pair (0,1) makes one note over three steps
        assert_eq!(toggle_tie(&[2.0, 1.0, 1.0, 1.0], &ons, 1), vec![(0, Some(3.0), Some(true))]);
        // untying inside a long note leaves the rest as its own tied note
        assert_eq!(toggle_tie(&[3.0, 1.0, 1.0, 1.0], &ons, 0), vec![(0, Some(1.0), None), (1, Some(2.0), None)]);
        assert!(toggle_tie(&[1.0; 4], &ons, 3).is_empty());
    }

    #[test]
    fn pattern_text_round_trips() {
        let st = vec![[0.5, 1.0, 1.0], [1.0, 2.0, 0.0]];
        assert_eq!(parse(&body(&st)), st);
        assert_eq!(flat(&st).len(), 7);
    }

    #[test]
    fn filter_type_renames_knobs() {
        use lg_dsp::Plugin;
        let params: Vec<Param> = StepFx::new(48000.0).params().to_vec();
        let mut vals: Vec<f32> = params.iter().map(|p| p.default).collect();
        let i = params.iter().position(|p| p.id == FLT_TYPE).unwrap();
        let t = FILTER_TYPES.iter().position(|n| *n == "Peaking").unwrap();
        vals[i] = t as f32;
        let (named, ids) = filter_named(&params, &vals);
        let res = named.iter().find(|p| p.id == FLT_RES).unwrap();
        assert_eq!(res.name, "Filter Gain");
        let clean = FILTER_TYPES.iter().position(|n| *n == "LP 12dB Clean").unwrap();
        vals[i] = clean as f32;
        let (_, ids2) = filter_named(&params, &vals);
        assert!(ids.contains(&FLT_DRIVE) && !ids2.contains(&FLT_DRIVE));
    }

    #[test]
    fn xy_ring_follows_the_pad() {
        use lg_dsp::Unit;
        // X on, Target 1 = Filter Cutoff (target 12), Depth 1 = 40 %, the pad at 100 %
        let ps = vec![Param::new(XY, "X On", 0.0, 1.0, 0.0, Unit::OnOff), Param::new(XY + 1, "X Target 1", 0.0, 27.0, 0.0, Unit::None), Param::new(XY + 3, "X Depth 1", -100.0, 100.0, 0.0, Unit::Percent), Param::new(XY + 10, "X", 0.0, 1.0, 0.5, Unit::None), Param::new(FLT_CUT, "Filter Cutoff", 0.0, 1.0, 0.6, Unit::None)];
        let vs = vec![1.0, 12.0, 40.0, 1.0, 0.5];
        let (range, dot) = xy_ring(&ps, &vs, FLT_CUT, 0.0, 1.0);
        let (lo, hi) = range.unwrap();
        assert!((lo - 0.1).abs() < 1e-4 && (hi - 0.9).abs() < 1e-4, "{lo} {hi}");
        assert!((dot.unwrap() - 0.9).abs() < 1e-4);
        // another parameter has no ring
        assert_eq!(xy_ring(&ps, &vs, FLT_RES, 0.0, 1.0), (None, None));
        // the axis off: no ring
        let mut off = vs.clone();
        off[0] = 0.0;
        assert_eq!(xy_ring(&ps, &off, FLT_CUT, 0.0, 1.0), (None, None));
    }
}
