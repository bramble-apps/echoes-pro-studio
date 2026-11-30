//! Ultrabeat's Import: the Import and Import list buttons at the top of the Assignment section,
//! the import list (the sounds of a setting or sampler instrument, listed beside the Assignment
//! mixer), dragging a sound from it onto a Mixer row (Command: with all its sequences), Copy
//! (Voice & Seq) in its context menu, Finder drops of sampler instruments onto the Assignment
//! section, the Setting menu's Drum Synth settings, loading sample audio again from the
//! references a setting stores, and the dialog that asks to locate a sample that has moved.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};
use lg_synth::ultrabeat::Ultrabeat;
use lg_synth::ultrabeat_import as imp;

use crate::app::App;
use crate::instwin;
use crate::look;
use crate::synthui::Pane;

#[allow(dead_code)]
pub const COMMANDS: &[&str] = &["Import", "Import list"];

#[derive(Clone, Default)]
pub struct State {
    pub list: Option<Arc<imp::ImportList>>,
    pub show: bool,
    pub sel: Option<usize>,
}

fn state_id(t: usize) -> egui::Id {
    egui::Id::unique(("ub-import-state", t))
}
fn drop_id(t: usize) -> egui::Id {
    egui::Id::unique(("ub-import-drop", t))
}
fn locate_id(t: usize) -> egui::Id {
    egui::Id::unique(("ub-import-locate", t))
}

pub fn state(ctx: &egui::Context, t: usize) -> State {
    ctx.data(|d| d.get_temp::<State>(state_id(t))).unwrap_or_default()
}
fn set_state(ctx: &egui::Context, t: usize, s: State) {
    ctx.data_mut(|d| d.insert_temp(state_id(t), s));
}

/// A sound that waits for its audio file to be located: (sound, reference, the missing path).
#[derive(Clone)]
pub struct Missing {
    pub v: usize,
    pub reference: String,
    pub path: PathBuf,
}

// ---- the Drum Synth sound of a replaced instrument

fn stash() -> &'static std::sync::Mutex<std::collections::HashMap<u64, Vec<(u32, f32)>>> {
    static S: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<u64, Vec<(u32, f32)>>>> = std::sync::OnceLock::new();
    S.get_or_init(Default::default)
}

/// Drum Synth's window keeps the sound it shows (by track) so that replacing it with Ultrabeat
/// on the channel strip can load that sound.
pub fn remember_drum_synth(track_id: u64, params: &[lg_dsp::Param], vals: &[f32]) {
    let pairs: Vec<(u32, f32)> = params.iter().zip(vals).map(|(p, v)| (p.id, *v)).collect();
    if let Ok(mut s) = stash().lock() {
        s.insert(track_id, pairs);
    }
}

/// The Drum Synth sound the track had when its instrument became Ultrabeat, as Ultrabeat
/// parameters for sound 1 (taken once).
fn adopt_drum_synth(app: &mut App, t: usize) {
    let Some(id) = instwin::track_id(app, t) else { return };
    let Some(pairs) = stash().lock().ok().and_then(|mut s| s.remove(&id)) else { return };
    let a = imp::drum_synth_voice(&pairs);
    let sel = instwin::with_inst::<Ultrabeat, _>(app, t, |u| u.selected()).unwrap_or(0);
    let p = Ultrabeat::assign_pairs(sel, &a, true);
    instwin::checkpoint(app, t, "Load Drum Synth Sound");
    instwin::set_params(app, t, &p);
}

// ---- opening

fn read_ds_setting(path: &Path) -> Option<Vec<(u32, f32)>> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == "pst" {
        let f = std::fs::read(path).ok().and_then(|b| lg_core::plugin::read_pst(&b))?;
        Some(imp::pairs_from_floats(&f))
    } else {
        let p = imp::parse_setting(&std::fs::read_to_string(path).ok()?);
        (!p.is_empty() && !imp::is_ultrabeat_setting(&p)).then_some(p)
    }
}

pub fn open_file(path: &Path) -> Result<imp::ImportList, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == "pst" {
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let p = read_ds_setting(path).ok_or("That setting couldn't be read")?;
        if !path.to_string_lossy().contains("Drum Synth") {
            return Err("Ultrabeat can import Drum Synth settings, Ultrabeat settings and sampler instruments".into());
        }
        return Ok(imp::from_pairs(&name, path, &p));
    }
    imp::open(path)
}

/// The Drum Synth settings the Setting menu offers: Studio's saved ones, then the .pst and .txt
/// files in Logic's Drum Synth settings folder.
pub fn drum_synth_settings() -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = crate::pluginwin::saved_settings("Drum Synth");
    fn walk(d: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>, depth: u32) {
        let mut ents: Vec<PathBuf> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect();
        ents.sort();
        for p in ents {
            let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if p.is_dir() && depth > 0 {
                walk(&p, &format!("{prefix}{stem}/"), out, depth - 1);
            } else if p.extension().is_some_and(|e| e == "pst" || e == "txt") {
                out.push((format!("{prefix}{stem}"), p));
            }
        }
    }
    walk(&imp::drum_synth_settings_dir(), "", &mut v, 3);
    v
}

/// The Setting menu's Drum Synth entries (each pushes `dssetting:<path>`).
pub fn settings_menu(ui: &mut egui::Ui, acts: &mut Vec<String>) {
    let list = drum_synth_settings();
    ui.menu_button_fit("Drum Synth Settings", |ui| {
        if list.is_empty() {
            ui.add_enabled(false, egui::Button::new("No Drum Synth settings"));
        }
        for (n, p) in &list {
            if ui.button(n).clicked() {
                acts.push(format!("dssetting:{}", p.display()));
                ui.close();
            }
        }
    });
}

// ---- the panel

const LIST: (f32, f32, f32, f32) = (304.0, 8.0, 236.0, 552.0);
const ROW_H: f32 = 20.0;

/// The Import and Import list buttons (in the Assignment section's top row).
pub fn buttons(p: &mut Pane, st: &State) {
    let r = p.rect(176.0, 22.0, 50.0, 16.0);
    if p.button(r, "Import", false, "ub-import") {
        p.actions.push("impopen".into());
    }
    let r = p.rect(230.0, 22.0, 62.0, 16.0);
    if p.button(r, "Import list", st.show, "ub-import-list") {
        p.actions.push("impshow".into());
    }
}

/// Where a pointer position is in the Assignment mixer: the sound whose row it is on.
fn row_at(p: &Pane, pos: egui::Pos2) -> Option<usize> {
    let mixer = p.rect(14.0, 42.0, 280.0, 25.0 * 20.0);
    if !mixer.contains(pos) {
        return None;
    }
    let ty = ((pos.y - p.o.y - 42.0) / 20.0).floor() as i32;
    (0..25).contains(&ty).then(|| 24 - ty as usize)
}

/// The import list beside the Assignment mixer, and the Finder drop zone of the Assignment section.
pub fn pane(p: &mut Pane, st: &State) {
    let ctx = p.ui.ctx().clone();
    // files dropped on the Assignment section
    let area = p.rect(8.0, 8.0, 292.0, 552.0);
    if instwin::dragging_files(&ctx) && ctx.pointer_hover_pos().is_some_and(|q| area.contains(q)) {
        p.ui.painter().rect_stroke(area, 7.0, Stroke::new(2.0, Color32::from_rgb(0x4a, 0x90, 0xe2)), egui::StrokeKind::Inside);
    }
    if let Some((files, pos)) = ctx.data(|d| d.get_temp::<(Vec<PathBuf>, Option<egui::Pos2>)>(drop_id(p.t)))
        && pos.is_some_and(|q| area.contains(q))
    {
        ctx.data_mut(|d| d.remove::<(Vec<PathBuf>, Option<egui::Pos2>)>(drop_id(p.t)));
        ctx.data_mut(|d| d.insert_temp(drop_id(p.t).with("take"), files));
        p.actions.push("dropimport".into());
    }
    if !st.show {
        return;
    }
    let (x, y, w, h) = LIST;
    let r = p.rect(x, y, w, h);
    let pt = p.painter();
    pt.rect_filled(r, 8.0, Color32::from_gray(0x22));
    pt.rect_stroke(r, 8.0, Stroke::new(1.0, Color32::from_gray(0x50)), egui::StrokeKind::Inside);
    p.text(x + 10.0, y + 14.0, Align2::LEFT_CENTER, "IMPORT", 10.5, p.skin.dim);
    let Some(list) = st.list.clone() else {
        p.text(x + w / 2.0, y + 60.0, Align2::CENTER_CENTER, "Choose Import to open a setting\nor a sampler instrument", 11.0, p.skin.dim);
        return;
    };
    let kind = match list.kind {
        imp::Kind::Ultrabeat => "Ultrabeat setting",
        imp::Kind::DrumSynth => "Drum Synth setting",
        imp::Kind::Sampler => "Sampler instrument",
    };
    p.text(x + 10.0, y + 32.0, Align2::LEFT_CENTER, &list.name, 12.0, p.skin.text);
    p.text(x + 10.0, y + 48.0, Align2::LEFT_CENTER, kind, 10.0, p.skin.dim);
    let mut sel = st.sel;
    let mut drag_over: Option<usize> = None;
    for (i, s) in list.sounds.iter().enumerate().take(25) {
        let rr = p.rect(x + 6.0, y + 62.0 + i as f32 * ROW_H, w - 12.0, ROW_H - 1.0);
        let resp = p.ui.interact(rr, egui::Id::unique(("ub-import-row", p.t, i)), Sense::click_and_drag());
        let fill = if sel == Some(i) { Color32::from_gray(0x44) } else if resp.hovered() { Color32::from_gray(0x2e) } else { Color32::from_gray(0x28) };
        p.ui.painter().rect_filled(rr, 3.0, fill);
        let tag = match s.slot {
            Some(k) if list.kind == imp::Kind::Sampler => format!("{} layers", s.layers.len()).replace("1 layers", "1 layer") + &format!("  {}", lg_synth::sampler_doc::note_name(ub_key(k))),
            _ => String::new(),
        };
        p.ui.painter().text(pos2(rr.min.x + 6.0, rr.center().y), Align2::LEFT_CENTER, &s.name, look::regular(11.0), p.skin.text);
        if !tag.is_empty() {
            p.ui.painter().text(pos2(rr.max.x - 6.0, rr.center().y), Align2::RIGHT_CENTER, tag, look::regular(9.5), p.skin.dim);
        }
        if resp.clicked() {
            sel = Some(i);
        }
        if resp.dragged() {
            sel = Some(i);
            if let Some(pp) = resp.interact_pointer_pos() {
                drag_over = row_at(p, pp);
                let g = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("ub-import-ghost")));
                let gr = Rect::from_min_size(pp + vec2(8.0, 8.0), vec2(120.0, 18.0));
                g.rect_filled(gr, 4.0, Color32::from_black_alpha(200));
                g.text(gr.left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, &s.name, look::regular(11.0), Color32::WHITE);
            }
        }
        if resp.drag_stopped()
            && let Some(pp) = resp.interact_pointer_pos()
            && let Some(target) = row_at(p, pp)
        {
            let seq = p.ui.input(|i| i.modifiers.command);
            p.actions.push(format!("imp:{i}:{target}:{}", seq as u8));
        }
        resp.context_menu_fit(|ui| {
            if ui.button("Copy (Voice & Seq)").clicked() {
                p.actions.push(format!("impcopy:{i}"));
                ui.close();
            }
        });
    }
    if let Some(v) = drag_over {
        let tr = p.rect(14.0, 42.0 + (24 - v) as f32 * 20.0, 280.0, 19.0);
        p.ui.painter().rect_filled(tr, 3.0, Color32::from_rgba_unmultiplied(0xe8, 0xc8, 0x40, 0x40));
    }
    if list.sounds.is_empty() {
        p.text(x + w / 2.0, y + 90.0, Align2::CENTER_CENTER, "No sounds between C1 and C3", 11.0, p.skin.dim);
    }
    if sel != st.sel {
        let mut n = st.clone();
        n.sel = sel;
        set_state(&ctx, p.t, n);
    }
}

fn ub_key(slot: usize) -> u8 {
    imp::FIRST_KEY + slot as u8
}

/// Files the window was given this frame (the Assignment section decides if they are its own).
pub fn offer_drop(app: &mut App, ctx: &egui::Context, t: usize) {
    if app.inst.dropped.is_empty() {
        return;
    }
    let files = std::mem::take(&mut app.inst.dropped);
    ctx.data_mut(|d| d.insert_temp(drop_id(t), (files, app.inst.drop_pos)));
}

// ---- actions

/// Puts a sound of the open import list into sound `v` of the kit (one undo step).
fn bring_in(app: &mut App, t: usize, snd: &imp::ImportSound, v: usize, with_seq: bool) {
    let Some(pairs) = instwin::with_inst::<Ultrabeat, _>(app, t, |u| imp::import_pairs(u, v, snd, with_seq, true)) else { return };
    instwin::checkpoint(app, t, "Import Sound");
    instwin::set_params(app, t, &pairs);
    instwin::with_inst::<Ultrabeat, _>(app, t, |u| imp::attach_layers(u, v, snd));
}

/// Handles the import actions; false when `a` isn't one.
pub fn act(app: &mut App, ctx: &egui::Context, t: usize, a: &str) -> bool {
    let parts: Vec<&str> = a.splitn(2, ':').collect();
    let st = state(ctx, t);
    match parts[0] {
        "impopen" => {
            let file = kn_ui::files::FileDialog::new().set_title("Import").add_filter("Settings and sampler instruments", &["sfz", "sf2", "exs", "txt", "pst"]).pick_file();
            if let Some(f) = file {
                open_into(app, ctx, t, &f, false);
            }
        }
        "impshow" => {
            let mut n = st.clone();
            n.show = !n.show;
            set_state(ctx, t, n);
        }
        "imp" => {
            let n: Vec<usize> = parts.get(1).unwrap_or(&"").split(':').filter_map(|x| x.parse().ok()).collect();
            if let (Some(list), [i, target, seq]) = (st.list.as_ref(), n.as_slice())
                && let Some(s) = list.sounds.get(*i)
            {
                bring_in(app, t, s, (*target).min(24), *seq != 0);
            }
        }
        "gmkit" => {
            // the General MIDI drum map on the 24 keys: every sound replaced, mixers kept
            let list = Arc::new(imp::gm_kit());
            instwin::checkpoint(app, t, "Load General MIDI Kit");
            for (v, s) in list.sounds.iter().enumerate() {
                if let Some(pairs) = instwin::with_inst::<Ultrabeat, _>(app, t, |u| imp::import_pairs(u, v, s, false, true)) {
                    instwin::set_params(app, t, &pairs);
                }
            }
            set_state(ctx, t, State { list: Some(list), show: st.show, sel: None });
        }
        "dssetting" => {
            let path = PathBuf::from(parts.get(1).unwrap_or(&""));
            match read_ds_setting(&path) {
                Some(pairs) => {
                    let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    let mut snd = imp::from_pairs(&name, &path, &pairs).sounds.remove(0);
                    snd.layers.clear();
                    let v = instwin::with_inst::<Ultrabeat, _>(app, t, |u| u.selected()).unwrap_or(0);
                    bring_in(app, t, &snd, v, false);
                }
                None => app.tell("That Drum Synth setting couldn't be read"),
            }
        }
        "dropimport" => {
            let files: Vec<PathBuf> = ctx.data_mut(|d| d.remove_temp(drop_id(t).with("take"))).unwrap_or_default();
            for f in files {
                open_into(app, ctx, t, &f, true);
            }
        }
        _ => return false,
    }
    true
}

/// Opens a file into the import list; a dropped sampler instrument is brought into the kit at
/// once (each key's sound into its place).
fn open_into(app: &mut App, ctx: &egui::Context, t: usize, f: &Path, bring_all: bool) {
    match open_file(f) {
        Ok(list) => {
            let list = Arc::new(list);
            if bring_all && list.kind == imp::Kind::Sampler {
                instwin::checkpoint(app, t, "Import Sampler Instrument");
                for s in &list.sounds {
                    let Some(v) = s.slot else { continue };
                    if let Some(pairs) = instwin::with_inst::<Ultrabeat, _>(app, t, |u| imp::import_pairs(u, v, s, false, true)) {
                        instwin::set_params(app, t, &pairs);
                        instwin::with_inst::<Ultrabeat, _>(app, t, |u| imp::attach_layers(u, v, s));
                    }
                }
            }
            set_state(ctx, t, State { list: Some(list), show: true, sel: None });
        }
        Err(e) => app.tell(format!("Couldn't import {}: {e}", f.display())),
    }
}

// ---- sample references

/// Each frame: sounds whose setting changed get their audio loaded from the stored reference;
/// a file that has moved goes on the locate list. Also adopts a replaced Drum Synth's sound.
pub fn service(app: &mut App, ctx: &egui::Context, t: usize) {
    adopt_drum_synth(app, t);
    let pending = instwin::with_inst::<Ultrabeat, _>(app, t, |u| u.take_pending_loads()).unwrap_or_default();
    for (v, r) in pending {
        match imp::load_ref(&r) {
            Ok(l) => {
                instwin::with_inst::<Ultrabeat, _>(app, t, |u| u.set_layers(v, l.layers.iter().map(|x| (x.data.clone(), x.rate)).collect(), &l.name, &r));
            }
            Err(imp::LoadError::Missing(path)) => {
                let mut m: Vec<Missing> = ctx.data(|d| d.get_temp(locate_id(t))).unwrap_or_default();
                if !m.iter().any(|x| x.v == v) {
                    m.push(Missing { v, reference: r, path });
                }
                ctx.data_mut(|d| d.insert_temp(locate_id(t), m));
            }
            Err(imp::LoadError::Bad(e)) => app.tell(format!("Couldn't load the sample: {e}")),
        }
    }
}

/// The dialog that asks to locate a sample a setting refers to but that isn't there any more.
pub fn locate_dialog(app: &mut App, ctx: &egui::Context, t: usize) {
    let mut m: Vec<Missing> = ctx.data(|d| d.get_temp(locate_id(t))).unwrap_or_default();
    let Some(first) = m.first().cloned() else { return };
    let names = instwin::with_inst::<Ultrabeat, _>(app, t, |u| u.voice_name(first.v).to_string()).unwrap_or_default();
    let file = first.path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut choice: Option<bool> = None;
    egui::Window::new("Locate Sample").id(egui::Id::unique(("ub-locate", t))).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
        ui.label(format!("The sample “{file}” of the sound “{names}” could not be found."));
        ui.label(format!("It was at {}", first.path.display()));
        ui.horizontal(|ui| {
            if ui.button("Locate…").clicked() {
                choice = Some(true);
            }
            if ui.button("Skip").clicked() {
                choice = Some(false);
            }
        });
    });
    match choice {
        Some(true) => {
            let picked = kn_ui::files::FileDialog::new().set_title("Locate Sample").pick_file();
            if let Some(f) = picked {
                // an instrument reference keeps its key
                let key = first.reference.rsplit_once('#').map(|(_, k)| k.to_string());
                let new = match &key {
                    Some(k) => format!("{}#{k}", imp::file_reference(&f)),
                    None => imp::file_reference(&f),
                };
                instwin::checkpoint(app, t, "Locate Sample");
                instwin::set_params(app, t, &Ultrabeat::ref_pairs(first.v, &new));
                m.remove(0);
            }
        }
        Some(false) => {
            m.remove(0);
        }
        None => {}
    }
    ctx.data_mut(|d| d.insert_temp(locate_id(t), m));
}
