//! Beat Breaker's Pattern Slot Edit mode with its Pattern pop-up menu (Rename, Copy / Paste,
//! Save, Save As, Recall Default, Delete Selected User Pattern, the supplied folders, the User
//! folder, the automatic Custom item) and the Randomize button's menu and settings window.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use egui::{Color32, Sense};

use crate::fxviews::{Action, MODE_COLORS, rows, v};
use crate::userpat::{self, Current};
use lg_dsp::Param;
use lg_fx::beat_breaker::*;

const PLUGIN: &str = "Beat Breaker";
const MODE_NAMES: [&str; 7] = ["Time", "Repeat", "Cutoff", "Resonance", "Volume", "Pan", "Output Beat"];
/// A snapshot that is taken on the next frame (after a command has changed the pattern).
fn pending() -> Vec<f32> {
    vec![f32::NAN]
}

/// The pattern in slot `pat` as numbers: Length index, slice count, then the slices.
fn flat(params: &[Param], values: &[f32], pat: usize) -> Vec<f32> {
    let count = (v(params, values, pat_count(pat)).round() as usize).clamp(1, MAX_SLICES);
    let mut o = vec![v(params, values, pat_len(pat)), count as f32];
    for s in 0..count {
        o.extend((0..NF).map(|f| v(params, values, slice_id(pat, s, f))));
    }
    o
}

/// The file text of a pattern (what Action::LoadPattern reads).
fn body(params: &[Param], values: &[f32], pat: usize) -> String {
    let mut b = format!("len {}\ncount {}\n", v(params, values, pat_len(pat)), v(params, values, pat_count(pat)));
    for s in 0..MAX_SLICES {
        for f in 0..NF {
            b += &format!("{s} {f} {}\n", v(params, values, slice_id(pat, s, f)));
        }
    }
    b
}

/// A small window with a name field and two buttons; the name when the OK button was used.
fn name_window(ctx: &egui::Context, key: egui::Id, title: &str, ok_label: &str) -> Option<String> {
    let mut name = ctx.data(|d| d.get_temp::<String>(key))?;
    let mut done = false;
    let mut out = None;
    egui::Window::new(title).id(key.with("win")).collapsible(false).resizable(false).show(ctx, |ui| {
        ui.label("Name of the pattern:");
        let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(200.0));
        let ok = !userpat::clean(&name).is_empty();
        ui.horizontal(|ui| {
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.add_enabled(ok, egui::Button::new(ok_label)).clicked() || enter) && ok {
                out = Some(name.clone());
                done = true;
            }
            if ui.button("Cancel").clicked() {
                done = true;
            }
        });
    });
    ctx.data_mut(|d| {
        if done {
            d.remove::<String>(key);
        } else {
            d.insert_temp(key, name);
        }
    });
    out
}

/// The Pattern buttons, Pattern Slot Edit and (in that mode) the Pattern pop-up menu.
pub fn pattern_row(ui: &mut egui::Ui, params: &[Param], values: &[f32], slot: (usize, usize), set: &mut Vec<(u32, f32)>, act: &mut Option<Action>) {
    let ctx = ui.ctx().clone();
    let g = |id| v(params, values, id);
    let pat = (g(EDITING).round() as usize).clamp(1, 10) - 1;
    let edit_key = egui::Id::new(("bb-slotedit", slot));
    let edit: bool = ctx.data(|d| d.get_temp(edit_key)).unwrap_or(false);
    let key = egui::Id::new(("bb-cur", slot, pat));
    let now = flat(params, values, pat);
    let mut cur = userpat::current(&ctx, key, "Default", &now);
    if cur.snap.first().is_some_and(|x| x.is_nan()) {
        cur.snap = now.clone();
        userpat::set_current(&ctx, key, cur.clone());
    }
    let custom = cur.custom(&now);
    ui.horizontal(|ui| {
        let playing = g(PATTERN).round() as usize;
        if ui.add(egui::Button::selectable(playing == 0, "Off")).clicked() {
            set.push((PATTERN, 0.0));
        }
        for k in 1..=10 {
            if ui.add(egui::Button::selectable(playing == k, k.to_string())).clicked() {
                set.push((PATTERN, k as f32));
            }
        }
        ui.separator();
        if ui.add(egui::Button::selectable(edit, "Pattern Slot Edit")).on_hover_text("Click a Pattern button, then use the Pattern menu to load, save and rename its pattern").clicked() {
            ctx.data_mut(|d| d.insert_temp(edit_key, !edit));
        }
        if !edit {
            return;
        }
        let label = if custom { "Custom".to_string() } else { cur.name.clone() };
        let save_key = egui::Id::new(("bb-save", slot));
        let ren_key = egui::Id::new(("bb-rename", slot));
        let users = userpat::list(PLUGIN);
        ui.menu_button_fit(format!("Pattern: {label} ⌄"), |ui| {
            if custom {
                let _ = ui.add(egui::Button::selectable(true, "Custom"));
                ui.separator();
            }
            if ui.button("Rename Pattern…").clicked() {
                ctx.data_mut(|d| d.insert_temp(ren_key, cur.name.clone()));
                ui.close();
            }
            if ui.button("Copy Pattern").clicked() {
                set.push((ACTION, 2.0));
                ui.close();
            }
            if ui.button("Paste Pattern").clicked() {
                set.push((ACTION, 3.0));
                userpat::set_current(&ctx, key, Current { name: cur.name.clone(), file: None, snap: pending() });
                ui.close();
            }
            ui.separator();
            if ui.button("Save Pattern").clicked() {
                match &cur.file {
                    // loaded from a file: overwrite it
                    Some(f) if userpat::write_to(f, &body(params, values, pat)) => {
                        userpat::set_current(&ctx, key, Current { snap: now.clone(), ..cur.clone() });
                    }
                    _ => {
                        ctx.data_mut(|d| d.insert_temp(save_key, cur.name.clone()));
                    }
                }
                ui.close();
            }
            if ui.button("Save Pattern As…").clicked() {
                ctx.data_mut(|d| d.insert_temp(save_key, cur.name.clone()));
                ui.close();
            }
            if ui.button("Recall Default").clicked() {
                set.push((ACTION, 1.0));
                userpat::set_current(&ctx, key, Current { name: "Default".into(), file: None, snap: pending() });
                ui.close();
            }
            if ui.add_enabled(cur.file.is_some(), egui::Button::new("Delete Selected User Pattern")).on_hover_text("Choose the pattern from the User folder first").clicked() {
                if let Some(f) = &cur.file {
                    userpat::delete(f);
                    userpat::set_current(&ctx, key, Current { name: cur.name.clone(), file: None, snap: Vec::new() });
                }
                ui.close();
            }
            ui.separator();
            for (folder, names) in PRESET_FOLDERS {
                ui.menu_button_fit(*folder, |ui| {
                    for n in *names {
                        let on = !custom && cur.file.is_none() && cur.name == *n;
                        if ui.add(egui::Button::selectable(on, *n)).clicked() {
                            if let Some((len, sl)) = preset_pattern(folder, n) {
                                set.extend(pattern_sets(pat, len, &sl));
                                userpat::set_current(&ctx, key, Current { name: n.to_string(), file: None, snap: pending() });
                            }
                            ui.close();
                        }
                    }
                });
            }
            if !users.is_empty() {
                ui.menu_button_fit("User", |ui| {
                    for f in &users {
                        let on = !custom && cur.file.as_ref() == Some(f);
                        if ui.add(egui::Button::selectable(on, userpat::name_of(f))).clicked() {
                            *act = Some(Action::LoadPattern(f.clone()));
                            userpat::set_current(&ctx, key, Current { name: userpat::name_of(f), file: Some(f.clone()), snap: pending() });
                            ui.close();
                        }
                    }
                });
            }
        });
    });
    if let Some(name) = name_window(&ctx, egui::Id::new(("bb-save", slot)), "Save Pattern As", "Save") {
        if let Some(p) = userpat::write(PLUGIN, &name, &body(params, values, pat)) {
            userpat::set_current(&ctx, key, Current { name: userpat::name_of(&p), file: Some(p), snap: now.clone() });
        }
    }
    if let Some(name) = name_window(&ctx, egui::Id::new(("bb-rename", slot)), "Rename Pattern", "Rename") {
        let c = match &cur.file {
            Some(f) => userpat::rename(f, &name).map(|p| Current { name: userpat::name_of(&p), file: Some(p), snap: cur.snap.clone() }),
            None => Some(Current { name: userpat::clean(&name), ..cur.clone() }),
        };
        if let Some(c) = c {
            userpat::set_current(&ctx, key, c);
        }
    }
}

/// The Randomize button (a die in the edit mode's colour, two blue dice for Multiple Modes)
/// and its menu; Edit Current Mode / Edit Multiple Modes open the settings window.
pub fn randomize_button(ui: &mut egui::Ui, params: &[Param], values: &[f32], slot: (usize, usize), mode: usize, set: &mut Vec<(u32, f32)>) {
    let ctx = ui.ctx().clone();
    let g = |id| v(params, values, id);
    let multi = g(RANDOM_MODE) >= 0.5;
    let win_key = egui::Id::new(("bb-randwin", slot));
    let (icon, col) = if multi { ("⚄⚄", Color32::from_rgb(0x40, 0x90, 0xf0)) } else { ("⚄", MODE_COLORS[mode]) };
    let text = egui::RichText::new(format!("{icon} Randomize"));
    let r = ui.add(egui::Button::new(text.color(col)));
    if r.clicked() {
        set.push((RANDOMIZE, 1.0));
    }
    let menu = |ui: &mut egui::Ui, set: &mut Vec<(u32, f32)>| {
        if ui.add(egui::Button::selectable(!multi, "Current Mode")).clicked() {
            set.push((RANDOM_MODE, 0.0));
        }
        if ui.add(egui::Button::selectable(multi, "Multiple Modes")).clicked() {
            set.push((RANDOM_MODE, 1.0));
        }
        // the selected modes, listed below
        for (k, n) in MODE_NAMES.iter().enumerate() {
            if g(ENABLED + k as u32) >= 0.5 && ui.add(egui::Button::selectable(true, format!("    {n}"))).clicked() {
                set.push((ENABLED + k as u32, 0.0));
            }
        }
        ui.separator();
        if ui.button("Edit Current Mode").clicked() {
            ctx.data_mut(|d| d.insert_temp(win_key, 0u8));
            ui.close();
        }
        if ui.button("Edit Multiple Modes").clicked() {
            ctx.data_mut(|d| d.insert_temp(win_key, 1u8));
            ui.close();
        }
        ui.separator();
        if ui.button("Clear All Values").clicked() {
            set.push((CLEAR, mode as f32 + 1.0));
            ui.close();
        }
    };
    r.context_menu_fit(|ui| menu(ui, set));
    ui.menu_button_fit("⌄", |ui| menu(ui, set)).response.on_hover_text("Randomize menu (also: right-click Randomize)");
    randomize_window(&ctx, params, values, slot, mode, set);
}

fn randomize_window(ctx: &egui::Context, params: &[Param], values: &[f32], slot: (usize, usize), edit_mode: usize, set: &mut Vec<(u32, f32)>) {
    let win_key = egui::Id::new(("bb-randwin", slot));
    let Some(kind) = ctx.data(|d| d.get_temp::<u8>(win_key)) else { return };
    let multi = kind == 1;
    let g = |id| v(params, values, id);
    let sel_key = win_key.with("mode");
    let mut open = true;
    let title = if multi { "Randomize Multiple Modes" } else { "Randomize Current Mode" };
    egui::Window::new(title).id(win_key.with("win")).open(&mut open).resizable(false).show(ctx, |ui| {
        let mut shown = edit_mode;
        if multi {
            egui::CollapsingHeader::new("Enabled Modes").id_salt("bb-enabled").default_open(true).show(ui, |ui| {
                for (k, n) in MODE_NAMES.iter().enumerate() {
                    let mut on = g(ENABLED + k as u32) >= 0.5;
                    if ui.checkbox(&mut on, *n).changed() {
                        set.push((ENABLED + k as u32, on as u8 as f32));
                    }
                }
            });
            shown = ctx.data(|d| d.get_temp::<usize>(sel_key)).unwrap_or(edit_mode).min(6);
            let mut pick = shown;
            ui.horizontal(|ui| {
                ui.label("Mode");
                egui::ComboBox::from_id_salt("bb-rand-mode").selected_text(MODE_NAMES[shown]).show_ui(ui, |ui| {
                    for (k, n) in MODE_NAMES.iter().enumerate() {
                        ui.selectable_value(&mut pick, k, *n);
                    }
                });
            });
            ctx.data_mut(|d| d.insert_temp(sel_key, pick));
            shown = pick;
        }
        let ids: Vec<u32> = RAND_NAMES.iter().enumerate().filter(|(_, r)| r.1 == shown).map(|(k, _)| RAND + k as u32).collect();
        set.extend(rows(ui, params, values, &ids, "bb-rnd-win"));
        if shown == 1 {
            ui.label("Repeat values to use (at least one stays selected):");
            repeat_buttons(ui, params, values, set);
        }
        if multi {
            ui.separator();
            if ui.button("Clear All Enabled Modes").on_hover_text("Resets every slice parameter in the selected modes").clicked() {
                set.push((CLEAR, 8.0));
            }
        }
    });
    if !open {
        ctx.data_mut(|d| d.remove::<u8>(win_key));
    }
}

/// The Repeat value buttons 1–8 (the last selected one can't be turned off).
pub fn repeat_buttons(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Vec<(u32, f32)>) {
    let on: Vec<bool> = (0..8).map(|r| v(params, values, RAND_REPEATS + r) >= 0.5).collect();
    ui.horizontal(|ui| {
        for r in 0..8u32 {
            let is = on[r as usize];
            let last = is && on.iter().filter(|x| **x).count() == 1;
            let resp = ui.add_enabled(!last, egui::Button::selectable(is, (r + 1).to_string()).sense(Sense::click()));
            if resp.clicked() {
                set.push((RAND_REPEATS + r, if is { 0.0 } else { 1.0 }));
            }
        }
    });
}
