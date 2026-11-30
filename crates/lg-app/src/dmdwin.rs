//! The Drum Machine Designer window, as Logic's: the pad grid (16 pads a page, bottom left C1 up
//! to D#2, three pages for the 48 pads), each pad its sound's name, a click plays and selects it;
//! a sample dragged onto a pad goes into that pad's own Quick Sampler; the pad menu (Load Audio
//! File…, Rename, Copy / Paste, Clear, Mute, Solo, Resample, Assign To Exclusive Group, Preview);
//! below the grid the selected pad's sound: its drum (kit, source note, tune, level, pan, decay,
//! exclusive group) or its Quick Sampler (mode, markers, tuning, envelope, filter).
//! The Drum Machine Designer's 16 key commands work with the pointer over the window.
//!
//! In Logic every pad is a track of a summing track stack; here the pads live inside the one
//! instrument (their own mute, solo and exclusive groups), which a stack's subtracks don't show.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};
use lg_synth::dmd::{self, DrumMachineDesigner, FIRST_PAD, PADS};

use crate::app::App;
use crate::instwin;
use crate::look;

#[derive(Clone, Default)]
pub struct PadDoc {
    pub name: String,
    pub file: Option<PathBuf>,
    pub audio: Option<Arc<lg_synth::wav::Audio>>,
    /// The pad's Quick Sampler settings (id, value).
    pub quick: Vec<(u32, f32)>,
}

#[derive(Clone, Default)]
pub struct Pads {
    pub pads: BTreeMap<u8, PadDoc>,
    pub muted: BTreeSet<u8>,
    pub soloed: BTreeSet<u8>,
    /// Reorder Pads ▸ Visual Only: the grid's order (position → pad note); empty: chromatic
    /// from C1. A pad moved this way keeps its note, so the same notes play the same sounds.
    pub order: Vec<u8>,
    /// Pads emptied with Clear Pad: no + on hover (Logic keeps their subtrack).
    pub cleared: BTreeSet<u8>,
    /// Each pad's kit piece icon (Assign Track Icon), by the Track Icon palette's names.
    pub icons: BTreeMap<u8, String>,
}

impl Pads {
    /// The pad shown at a grid position (0–47).
    pub fn note_at(&self, pos: usize) -> u8 {
        self.order.get(pos).copied().unwrap_or(FIRST_PAD + pos as u8)
    }
    /// The grid position of a pad.
    pub fn position_of(&self, note: u8) -> usize {
        (0..PADS).find(|&p| self.note_at(p) == note).unwrap_or((note.saturating_sub(FIRST_PAD)) as usize)
    }
    fn order_mut(&mut self) -> &mut Vec<u8> {
        if self.order.len() != PADS {
            self.order = (0..PADS).map(|p| FIRST_PAD + p as u8).collect();
        }
        &mut self.order
    }
}

/// What the Plug-in pane below the grid shows (the kit and pad controls bars' buttons).
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Pane {
    /// Kit Controls: the kit's own parameters.
    Kit,
    /// Pad Controls: the pad's tone, level, pan, group and notes.
    Pad,
    /// The pad's instrument: Q-Sampler Main (a sample) or Drum Synth (a drum).
    #[default]
    Main,
    /// Q-Sampler Details: filter, amp and envelopes.
    Details,
    /// The pad's subtrack: its channel strip's plug-ins and the instrument's Smart Controls.
    Sub,
}

pub struct Ui {
    pub selected: u8,
    pub page: usize,
    pub clip: Option<(PadDoc, Vec<(u32, f32)>)>,
    pub rename: Option<(u8, String)>,
    /// Kit Action: Select Pad by Key, Show GM Drum Names, Hide Kit Piece Icons.
    pub select_by_key: bool,
    pub gm_names: bool,
    pub hide_icons: bool,
    /// A pad being dragged (its grid position), and the pad held down by its speaker.
    pub drag_from: Option<usize>,
    pub held: Option<u8>,
    pub kit_rename: Option<String>,
    /// The Plug-in pane: what it shows, and whether it is open (the disclosure arrow).
    pub pane: Pane,
    pub pane_open: bool,
    /// Reorder Pads ▸ Visual Only (else Change Sounds).
    pub visual_only: bool,
    /// A drag held at the grid's edge: the side (-1 / 1) and since when (it then turns the page).
    pub edge: Option<(i32, f64)>,
    /// The kit piece icon window (its pad) and its category.
    pub icon_pick: Option<u8>,
    pub icon_cat: usize,
    /// Learn: the next played note becomes the pad's input (true) or output note.
    pub learn: Option<(u8, bool)>,
    /// The track stack's window state (dmdstack.rs).
    pub stack: crate::dmdstack::UiState,
}

impl Default for Ui {
    fn default() -> Self {
        Ui { selected: FIRST_PAD, page: 0, clip: None, rename: None, select_by_key: false, gm_names: false, hide_icons: false, drag_from: None, held: None, kit_rename: None, pane: Pane::Main, pane_open: true, visual_only: false, edge: None, icon_pick: None, icon_cat: 0, learn: None, stack: Default::default() }
    }
}

/// Settings key of the Kit Action menu's Use Empty Kit as Default.
pub const EMPTY_KIT_DEFAULT: &str = "Drum Machine Designer / Use Empty Kit as Default";

#[allow(dead_code)]
pub const COMMANDS: &[&str] = &["Select Pad by Key", "Show GM Drum Names", "Hide Kit Piece Icons", "Clear All Pads", "Update All Kit Names", "Cut Pad", "Use Empty Kit as Default", "Reorder Pads by GM Drum Names", "Reorder Pads Chromatically", "Update Kit Name for Kit Piece", "Open/Close Browser", "Assign Track Icon…"];

/// The kit piece icon window's categories (names from the Track Icon palette).
const ICON_CATS: &[(&str, &[&str])] = &[
    ("Drums", &["Drum Kit", "Claps", "Bell", "Metronome", "Lightning", "Note"]),
    ("Instruments", &["Keys", "Guitar", "Microphone", "Stage Microphone", "Singer", "Choir"]),
    ("Electronic", &["Waveform", "Sine", "Square", "Sawtooth", "Triangle", "Sliders", "Faders", "Equalizer"]),
    ("Other", &["Speaker", "Hi-Fi", "Headphones", "Record", "Notes", "Radio", "Tape", "Disc", "Megaphone", "Playlist"]),
];

/// A newly inserted Drum Machine Designer: with Use Empty Kit as Default, its kit starts empty.
pub fn inserted(app: &mut App, t: usize) {
    // (a Drum Machine Designer is a track stack: its track becomes the stack's main track)
    crate::dmdstack::on_insert(app, t);
    if app.logic_settings.on(EMPTY_KIT_DEFAULT) {
        instwin::set_params(app, t, &[(2, dmd::EMPTY_STYLE as f32)]);
    }
}

/// The lowest-numbered unassigned pad (no sound, never cleared).
fn lowest_unassigned(app: &App, t: usize, pads: &Pads) -> Option<u8> {
    let (params, vals) = instwin::values(app, t)?;
    let get = |pid: u32| params.iter().position(|x| x.id == pid).map(|i| vals[i]).unwrap_or(0.0);
    (0..PADS).map(|k| FIRST_PAD + k as u8).find(|&n| get(dmd::pad_param((n - FIRST_PAD) as usize, 0)).round() as u8 >= dmd::NO_KIT && !pads.pads.get(&n).is_some_and(|d| d.audio.is_some()) && !pads.cleared.contains(&n))
}

/// Audio files added to a Drum Machine Designer (its header's Add Sample to): each on the
/// lowest-numbered unassigned pad.
pub fn add_samples(app: &mut App, t: usize, files: &[PathBuf]) {
    // (each file a new Quick Sampler subtrack on the lowest-numbered unassigned pad)
    crate::dmdstack::add_files(app, t, files);
}

/// Replace DMD Subtrack with Loop/One-Shot (the Browser): the selected pad plays the file.
pub fn replace_selected_pad(app: &mut App, t: usize, f: &std::path::Path) {
    let sel = app.inst.dmd.selected;
    load_file(app, t, sel, f);
}

/// The grid positions in GM order (by the drum each pad plays) or chromatically (by input note).
fn sorted_order(app: &App, t: usize, gm: bool) -> Vec<u8> {
    let Some((params, vals)) = instwin::values(app, t) else { return Vec::new() };
    let get = |pid: u32| params.iter().position(|x| x.id == pid).map(|i| vals[i]).unwrap_or(0.0);
    let mut v: Vec<(u8, u8)> = (0..PADS).map(|k| (get(dmd::pad_param(k, if gm { 1 } else { dmd::INPUT_FIELD })).round() as u8, FIRST_PAD + k as u8)).collect();
    v.sort();
    v.into_iter().map(|x| x.1).collect()
}

/// General MIDI percussion names (the GM standard's list), for Show GM Drum Names.
pub fn gm_name(n: u8) -> &'static str {
    const N: [&str; 47] = ["Acoustic Bass Drum", "Bass Drum 1", "Side Stick", "Acoustic Snare", "Hand Clap", "Electric Snare", "Low Floor Tom", "Closed Hi-Hat", "High Floor Tom", "Pedal Hi-Hat", "Low Tom", "Open Hi-Hat", "Low-Mid Tom", "Hi-Mid Tom", "Crash Cymbal 1", "High Tom", "Ride Cymbal 1", "Chinese Cymbal", "Ride Bell", "Tambourine", "Splash Cymbal", "Cowbell", "Crash Cymbal 2", "Vibraslap", "Ride Cymbal 2", "Hi Bongo", "Low Bongo", "Mute Hi Conga", "Open Hi Conga", "Low Conga", "High Timbale", "Low Timbale", "High Agogo", "Low Agogo", "Cabasa", "Maracas", "Short Whistle", "Long Whistle", "Short Guiro", "Long Guiro", "Claves", "Hi Wood Block", "Low Wood Block", "Mute Cuica", "Open Cuica", "Mute Triangle", "Open Triangle"];
    if (35..82).contains(&n) { N[(n - 35) as usize] } else { "" }
}

/// Select Pad by Key: a played note selects its pad (Logic: live keys only, not regions).
pub fn note_played(app: &mut App, pitch: u8) {
    let Some(t) = app.plugin_window else { return };
    // Learn (the pad's Input / Output pop-up): the played note becomes the pad's note
    if let Some((pad, input)) = app.inst.dmd.learn.take() {
        let k = (pad - FIRST_PAD) as usize;
        instwin::checkpoint(app, t, if input { "Pad Input Note" } else { "Pad Output Note" });
        instwin::set_params(app, t, &[(dmd::pad_param(k, if input { dmd::INPUT_FIELD } else { 1 }), pitch as f32)]);
        return;
    }
    if app.inst.dmd.select_by_key {
        let hit = instwin::with_inst(app, t, |d: &mut DrumMachineDesigner| d.pads_for(pitch)).unwrap_or_default();
        if let Some(&n) = hit.iter().find(|n| (FIRST_PAD..FIRST_PAD + PADS as u8).contains(n)) {
            app.inst.dmd.selected = n;
            let pos = instwin::track_id(app, t).and_then(|id| app.inst.pads.get(&id)).map(|p| p.position_of(n)).unwrap_or((n - FIRST_PAD) as usize);
            app.inst.dmd.page = pos / 16;
        }
    }
}

/// The pads' samples, settings, mute and solo into the running instrument.
pub fn apply(p: &Pads, d: &mut DrumMachineDesigner) {
    for n in 0..128u8 {
        match p.pads.get(&n).and_then(|x| x.audio.as_ref().map(|a| (a, &x.quick))) {
            Some((a, q)) => {
                d.set_pad_sample(n, a);
                if let Some(qs) = d.pad_quick_mut(n) {
                    for &(id, v) in q {
                        lg_dsp::Plugin::set(qs, id, v);
                    }
                }
            }
            None => d.clear_pad_sample(n),
        }
        d.muted[n as usize] = p.muted.contains(&n);
        d.soloed[n as usize] = p.soloed.contains(&n);
    }
}

fn pad_name(app: &App, t: usize, pads: &Pads, note: u8) -> String {
    if let Some(n) = pads.pads.get(&note).map(|p| p.name.clone()).filter(|n| !n.is_empty()) {
        return n;
    }
    // the drum the pad plays: its piece and the kit
    let (kit, src) = instwin::values(app, t).map(|(p, v)| {
        let get = |id: u32| p.iter().position(|x| x.id == id).map(|i| v[i]).unwrap_or(0.0);
        let k = (note - FIRST_PAD) as usize;
        (get(dmd::pad_param(k, 0)).round() as usize, get(dmd::pad_param(k, 1)).round() as u8)
    }).unwrap_or((0, note));
    // an empty pad shows only its slot label
    if kit >= dmd::NO_KIT as usize {
        return String::new();
    }
    let piece = match lg_synth::drums::piece_of(src) {
        Some(lg_synth::drums::Group::Kick) => "Kick",
        Some(lg_synth::drums::Group::Snare) => if src == 39 { "Clap" } else if src == 37 { "Rim" } else { "Snare" },
        Some(lg_synth::drums::Group::Tom) => "Tom",
        Some(lg_synth::drums::Group::HiHat) => "Hi-Hat",
        Some(lg_synth::drums::Group::Cymbal) => if src == 51 || src == 59 { "Ride" } else { "Crash" },
        _ => "Perc",
    };
    let kit = lg_synth::drums::KITS.get(kit).copied().unwrap_or("");
    format!("{piece} ({kit})")
}

fn edit(app: &mut App, t: usize, what: &str, f: impl FnOnce(&mut Pads)) {
    let Some(id) = instwin::track_id(app, t) else { return };
    instwin::checkpoint(app, t, what);
    f(app.inst.pads.entry(id).or_default());
    instwin::bump(app, t);
}

fn preview(app: &mut App, t: usize, note: u8) {
    let engine = app.engine.clone();
    // (a pad with a subtrack plays through it)
    let route = crate::dmdstack::live_route(app, t, note);
    if let Ok(mut e) = engine.lock() {
        for &(tt, p) in &route {
            e.live(tt, p, 110);
        }
    }
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(400));
        if let Ok(mut e) = engine.lock() {
            for &(tt, p) in &route {
                e.live(tt, p, 0);
            }
        }
    });
}

fn load_file(app: &mut App, t: usize, note: u8, path: &std::path::Path) {
    match lg_synth::wav::read_audio(path) {
        Ok(a) => {
            let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            edit(app, t, "Load Pad Sample", |p| {
                p.pads.insert(note, PadDoc { name, file: Some(path.to_path_buf()), audio: Some(Arc::new(a)), quick: Vec::new() });
                p.cleared.remove(&note);
            });
        }
        Err(e) => app.tell(format!("Couldn't load {}: {e}", path.display())),
    }
}

/// What the window's controls ask for (done after the window is drawn).
enum A {
    Play(u8),
    Load(u8),
    Files(u8, Vec<PathBuf>),
    Cmd(&'static str),
    PadCmd(u8, &'static str),
    Copy(u8, bool),
    Paste(u8),
    StartRename(u8),
    Rename(u8, String),
    QuickSet(u8, u32, f32),
    Swap(usize, usize),
    Insert(usize, usize),
    Stop(u8),
    StopAll,
    TrackMute,
    TrackSolo,
    RenameKit(String),
    SetNote(u8, bool, u8),
    Icon(u8, Option<String>),
    Stack(crate::dmdstack::Req),
    PadClicked(u8),
}

/// The pad's Action pop-up (also its shortcut menu).
fn pad_menu(ui: &mut egui::Ui, note: u8, has_clip: bool, snap: &crate::dmdstack::Snap, acts: &mut Vec<A>) {
    ui.set_min_width(240.0);
    if ui.button("Load Audio File…").clicked() {
        acts.push(A::Load(note));
        ui.close();
    }
    if ui.button("Rename Pad…").clicked() {
        acts.push(A::StartRename(note));
        ui.close();
    }
    ui.separator();
    if ui.button("Copy Pad").clicked() {
        acts.push(A::Copy(note, false));
        ui.close();
    }
    if ui.button("Cut Pad").clicked() {
        acts.push(A::Copy(note, true));
        ui.close();
    }
    if ui.add_enabled(has_clip, egui::Button::new("Paste Pad")).clicked() {
        acts.push(A::Paste(note));
        ui.close();
    }
    for c in ["Clear Pad", "Preview Pad", "Mute Pad", "Solo Pad", "Resample Pad"] {
        if ui.button(c).clicked() {
            acts.push(A::PadCmd(note, c));
            ui.close();
        }
    }
    ui.menu_button_fit("Assign To Exclusive Group", |ui| {
        for c in ["Assign To Exclusive Group: Off", "Assign To Exclusive Group: 1", "Assign To Exclusive Group: 2", "Assign To Exclusive Group: 3", "Assign To Exclusive Group: 4", "Assign To Exclusive Group: 5", "Assign To Exclusive Group: 6", "Assign To Exclusive Group: 7", "Assign To Exclusive Group: 8"] {
            if ui.button(c.trim_start_matches("Assign To Exclusive Group: ")).clicked() {
                acts.push(A::PadCmd(note, c));
                ui.close();
            }
        }
    });
    ui.separator();
    if ui.button("Update Kit Name for Kit Piece").clicked() {
        acts.push(A::PadCmd(note, "Update Kit Name for Kit Piece"));
        ui.close();
    }
    if ui.button("Assign Track Icon…").on_hover_text("The pad's kit piece icon").clicked() {
        acts.push(A::PadCmd(note, "Assign Kit Piece Icon"));
        ui.close();
    }
    // the pad's subtrack: Browser, Replace Sample, Instrument, key tracking, polyphony, patch
    let mut rq = Vec::new();
    crate::dmdstack::pad_menu(ui, note, snap, &mut rq);
    acts.extend(rq.into_iter().map(A::Stack));
}

/// A note pop-up (the pad's Input or Output): Learn, then the notes.
fn note_menu(ui: &mut egui::Ui, note: u8, input: bool, cur: u8, learning: bool, learn: &mut Option<(u8, bool)>, acts: &mut Vec<A>) {
    if ui.add(egui::Button::selectable(learning, "Learn")).on_hover_text("The next note played becomes this pad's note").clicked() {
        *learn = if learning { None } else { Some((note, input)) };
        ui.close();
    }
    ui.separator();
    egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
        for n in (0..128u8).rev() {
            if ui.add(egui::Button::selectable(n == cur, lg_synth::sampler_doc::note_name(n))).clicked() {
                acts.push(A::SetNote(note, input, n));
                ui.close();
            }
        }
    });
}

pub fn window(app: &mut App, ctx: &egui::Context, t: usize) {
    let Some(id) = instwin::track_id(app, t) else { return };
    let pads = app.inst.pads.get(&id).cloned().unwrap_or_default();
    let Some((params, vals)) = instwin::values(app, t) else { return };
    let get = |pid: u32| params.iter().position(|x| x.id == pid).map(|i| vals[i]).unwrap_or(0.0);
    let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)).cloned() else { return };
    let track = tr.name.clone();
    let (track_mute, track_solo) = (tr.mute, tr.solo);
    let kit_glyph = crate::trackhdr::chosen_glyph(&tr).unwrap_or(crate::glyphs::TrackIcon::of(&tr).glyph());
    let playing = app.playing();
    let browser_open = app.show_browser;
    let empty_default = app.logic_settings.on(EMPTY_KIT_DEFAULT);
    let mut names: Vec<String> = (FIRST_PAD..FIRST_PAD + PADS as u8).map(|n| pad_name(app, t, &pads, n)).collect();
    // (the stack: the pads' subtracks, with their names, icons and instruments)
    crate::dmdstack::make_main(app, t);
    let stack = crate::dmdstack::snapshot(app, t, app.inst.dmd.selected).unwrap_or_default();
    for (n, s) in &stack.subs {
        if let Some(x) = names.get_mut((*n - FIRST_PAD) as usize) {
            *x = if s.sub.emptied { String::new() } else { s.name.clone() };
        }
    }
    let dropped = std::mem::take(&mut app.inst.dropped);
    let drop_pos = app.inst.drop_pos;
    // (files from the desktop, or loops and one-shots from the Browser)
    let files_hovering = ctx.input(|i| !i.raw.hovered_files.is_empty()) || app.br.drag.is_some();
    let mut st = std::mem::take(&mut app.inst.dmd);
    st.stack.pad_rects.clear();
    let mut open = true;
    let mut set: Vec<(u32, f32)> = Vec::new();
    let mut acts: Vec<A> = Vec::new();
    let now = ctx.input(|i| i.time);
    let qvals: Option<(Vec<lg_dsp::Param>, Vec<f32>)> = instwin::with_inst(app, t, |d: &mut DrumMachineDesigner| d.pad_quick(st.selected).map(|q| {
        use lg_synth::quick as qk;
        let shown = [qk::MODE, qk::ROOT, qk::START, qk::END, qk::LOOP_MODE, qk::TUNE, qk::REVERSE, qk::FADE_IN, qk::FADE_OUT, qk::VOLUME, qk::FILTER_ON, qk::CUTOFF, qk::RESO, lg_synth::sampler_synth::ENV1 + 2, lg_synth::sampler_synth::ENV1 + 5, lg_synth::sampler_synth::ENV1 + 6, lg_synth::sampler_synth::ENV1 + 7];
        // (Main: the waveform's playback; Details: the rest — pitch, filter, amp, envelopes,
        // LFOs and the Mod Matrix — the commonest first)
        let mut p: Vec<lg_dsp::Param> = lg_dsp::Plugin::params(q).iter().filter(|x| shown.contains(&x.id)).cloned().collect();
        p.extend(lg_dsp::Plugin::params(q).iter().filter(|x| !shown.contains(&x.id) && !matches!(x.id, qk::LOOP_START | qk::LOOP_END | qk::SLICE_MODE | qk::SLICES | qk::DIVISION | qk::START_KEY | qk::KEY_MAPPING | qk::SENSITIVITY | qk::FILE_TEMPO)).cloned());
        let v = p.iter().map(|x| lg_dsp::Plugin::get(q, x.id)).collect();
        (p, v)
    })).flatten();
    let resp = egui::Window::new(format!("{track} — Drum Machine Designer")).id(egui::Id::unique(("dmd-window", t))).open(&mut open).collapsible(false).resizable(true).default_size(vec2(760.0, 720.0)).show(ctx, |ui| {
        // the kit controls bar: the kit icon (the track's; while playing, hovering turns it into
        // a muted speaker that stops every sound), the kit's name (a click shows the kit's
        // parameters, a double-click renames the kit and its track), Kit Controls, Mute, Solo
        // and the Action pop-up
        ui.horizontal(|ui| {
            let (ir, iresp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
            let stop_look = playing && iresp.hovered();
            crate::glyphs::paint(ui.painter(), ir, if stop_look { crate::glyphs::ph::SPEAKER_SIMPLE_X } else { kit_glyph }, 18.0, look::text());
            if iresp.on_hover_text(if playing { "Stop all kit pieces" } else { "Kit" }).clicked() {
                if playing {
                    acts.push(A::StopAll);
                } else {
                    st.pane = Pane::Kit;
                    st.pane_open = true;
                }
            }
            match st.kit_rename.as_mut() {
                Some(n) => {
                    let te = ui.add(egui::TextEdit::singleline(n).desired_width(160.0));
                    crate::widgets::focus_once(ui, &te);
                    if te.lost_focus() {
                        acts.push(A::RenameKit(n.clone()));
                    }
                }
                None => {
                    let l = ui.add(egui::Label::new(egui::RichText::new(&track).strong()).sense(Sense::click())).on_hover_text("Click: the kit's parameters. Double-click: rename the kit and its track");
                    if l.double_clicked() {
                        st.kit_rename = Some(track.clone());
                    } else if l.clicked() {
                        st.pane = Pane::Kit;
                        st.pane_open = true;
                        // (with the Browser open it lists the kit patches)
                        st.stack.browser_kits = true;
                    }
                }
            }
            if ui.add(egui::Button::selectable(st.pane == Pane::Kit && st.pane_open, "Kit Controls")).on_hover_text("Shows the kit's parameters in the Plug-in pane").clicked() {
                st.pane = Pane::Kit;
                st.pane_open = true;
            }
            if ui.add(egui::Button::selectable(track_mute, "M")).on_hover_text("Mute the kit (main track)").clicked() {
                acts.push(A::TrackMute);
            }
            if ui.add(egui::Button::selectable(track_solo, "S")).on_hover_text("Solo the kit").clicked() {
                acts.push(A::TrackSolo);
            }
            ui.menu_button_fit("…", |ui| {
                ui.set_min_width(260.0);
                if ui.add(egui::Button::selectable(st.select_by_key, "Select Pad by Key")).clicked() {
                    st.select_by_key = !st.select_by_key;
                    ui.close();
                }
                if ui.button(if browser_open { "Close Browser" } else { "Open Browser" }).clicked() {
                    acts.push(A::Cmd("Open/Close Browser"));
                    ui.close();
                }
                if ui.add(egui::Button::selectable(empty_default, "Use Empty Kit as Default")).on_hover_text("A new Drum Machine Designer starts with an empty kit").clicked() {
                    acts.push(A::Cmd("Use Empty Kit as Default"));
                    ui.close();
                }
                ui.separator();
                ui.menu_button_fit("Reorder Pads", |ui| {
                    if ui.add(egui::Button::selectable(!st.visual_only, "Change Sounds")).on_hover_text("Dragging a pad moves its sound to the other pad's note").clicked() {
                        st.visual_only = false;
                        ui.close();
                    }
                    if ui.add(egui::Button::selectable(st.visual_only, "Visual Only")).on_hover_text("Dragging a pad moves it with its sound: the same notes play the same sounds").clicked() {
                        st.visual_only = true;
                        ui.close();
                    }
                });
                for c in ["Reorder Pads by GM Drum Names", "Reorder Pads Chromatically"] {
                    if ui.button(c).clicked() {
                        acts.push(A::Cmd(c));
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button(if st.gm_names { "Hide GM Drum Names" } else { "Show GM Drum Names" }).clicked() {
                    st.gm_names = !st.gm_names;
                    ui.close();
                }
                if ui.button(if st.hide_icons { "Show Kit Piece Icons" } else { "Hide Kit Piece Icons" }).clicked() {
                    st.hide_icons = !st.hide_icons;
                    ui.close();
                }
                if ui.button("Assign Track Icon…").clicked() {
                    acts.push(A::Cmd("Assign Track Icon…"));
                    ui.close();
                }
                ui.separator();
                for c in ["Update All Kit Names", "Clear All Pads"] {
                    if ui.button(c).clicked() {
                        acts.push(A::Cmd(c));
                        ui.close();
                    }
                }
                let mut rq = Vec::new();
                crate::dmdstack::kit_menu(ui, &stack, &mut rq);
                acts.extend(rq.into_iter().map(A::Stack));
            });
        });
        // the grid: 4 × 4, bottom left the page's first pad
        let (grid, _) = ui.allocate_exact_size(vec2(ui.available_width(), 330.0), Sense::hover());
        let p = ui.painter().clone();
        let gap = 6.0;
        let pw = (grid.width() - gap * 5.0) / 4.0;
        let ph = (grid.height() - gap * 5.0) / 4.0;
        let pad_rect = |k: usize| {
            let (row, col) = (k / 4, k % 4);
            Rect::from_min_size(pos2(grid.min.x + gap + col as f32 * (pw + gap), grid.max.y - gap - (row as f32 + 1.0) * (ph + gap) + gap), vec2(pw, ph))
        };
        let sel_group = get(dmd::pad_param((st.selected - FIRST_PAD) as usize, 6)).round() as u8;
        let any_solo = !pads.soloed.is_empty();
        let flash = (now * 2.0) as i64 % 2 == 0;
        if any_solo {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        for k in 0..16 {
            let pos = st.page * 16 + k;
            let note = pads.note_at(pos);
            let pk = (note - FIRST_PAD) as usize;
            let r = pad_rect(k);
            let resp = ui.interact(r, ui.scope_id().with(("pad", pos)), Sense::click_and_drag());
            let sel = st.selected == note;
            st.stack.pad_rects.push((note, r));
            let sub = stack.subs.get(&note);
            let has_sub = sub.is_some();
            let has_sample = match sub {
                Some(s) => s.instrument.starts_with("Quick Sampler"),
                None => pads.pads.get(&note).is_some_and(|x| x.audio.is_some()),
            };
            let kit_v = get(dmd::pad_param(pk, 0)).round() as u8;
            // (a pad with a subtrack is its subtrack; one emptied with Clear Pad keeps it, no +)
            let assigned = match sub {
                Some(s) => !s.sub.emptied,
                None => has_sample || kit_v < dmd::NO_KIT,
            };
            let cleared = pads.cleared.contains(&note);
            let muted = pads.muted.contains(&note);
            let solo = pads.soloed.contains(&note);
            let base = if has_sample { Color32::from_rgb(0x3d, 0x7f, 0xb8) } else if assigned { Color32::from_rgb(0x5a, 0x4a, 0x8a) } else { Color32::from_gray(0x3a) };
            let dim = muted || (any_solo && !solo);
            p.rect_filled(r, 8.0, if resp.hovered() { look::mix(base, Color32::WHITE, 0.15) } else { base }.gamma_multiply(if dim { 0.35 } else { 1.0 }));
            if sel {
                p.rect_stroke(r, 8.0, Stroke::new(2.0, Color32::WHITE), egui::StrokeKind::Inside);
            }
            p.text(r.left_top() + vec2(6.0, 4.0), Align2::LEFT_TOP, lg_synth::sampler_doc::note_name(note), look::regular(10.0), Color32::from_white_alpha(180));
            if assigned {
                // the kit piece icon, its name (and kit), the GM name
                if !st.hide_icons {
                    let g = sub.map(|s| s.sub.icon.clone()).filter(|i| !i.is_empty()).or_else(|| pads.icons.get(&note).cloned()).as_ref().and_then(|n| crate::trackhdr::ICONS.iter().find(|(x, _)| x == n).map(|(_, g)| *g)).unwrap_or(if has_sample { crate::glyphs::ph::WAVEFORM } else { crate::glyphs::br::DRUM });
                    crate::glyphs::paint(&p, Rect::from_center_size(r.center() - vec2(0.0, 14.0), vec2(18.0, 18.0)), g, 16.0, Color32::from_white_alpha(220));
                }
                let name = names.get(pk).cloned().unwrap_or_default();
                p.with_clip_rect(r.shrink(4.0)).text(r.center() + vec2(0.0, if st.hide_icons { 0.0 } else { 6.0 }), Align2::CENTER_CENTER, name, look::semibold(12.0), Color32::WHITE);
                if st.gm_names {
                    p.with_clip_rect(r.shrink(4.0)).text(r.center() + vec2(0.0, 20.0), Align2::CENTER_CENTER, gm_name(note), look::regular(10.0), Color32::from_white_alpha(170));
                }
            } else if resp.hovered() && !cleared && !has_sub {
                // an unassigned pad: nothing but a + on hover
                crate::glyphs::paint(&p, Rect::from_center_size(r.center(), vec2(22.0, 22.0)), crate::glyphs::ph::PLUS, 20.0, Color32::WHITE);
            }
            // the group number, top right, on every pad of the selected pad's group
            let g = get(dmd::pad_param(pk, 6)).round() as u8;
            if g > 0 && g == sel_group {
                p.text(r.right_top() + vec2(-6.0, 4.0), Align2::RIGHT_TOP, g.to_string(), look::semibold(11.0), Color32::from_rgb(0xe8, 0xc0, 0x3c));
            }
            // hover: Mute and Solo (soloing flashes the other pads' Mute buttons), the speaker
            // (plays while held), Input and Output note pop-ups, the Action pop-up
            let flash_mute = any_solo && !solo && !muted;
            if resp.hovered() || muted || solo || flash_mute {
                let b = |i: usize| Rect::from_min_size(pos2(r.max.x - 22.0 * (i as f32 + 1.0) - 4.0, r.max.y - 24.0), vec2(20.0, 18.0));
                for (i, (label, on, cmd)) in [("S", solo, "Solo Pad"), ("M", muted, "Mute Pad")].iter().enumerate() {
                    if i == 0 && !(resp.hovered() || solo) {
                        continue;
                    }
                    let br = b(i);
                    let bresp = ui.interact(br, ui.scope_id().with(("padbtn", note, i)), Sense::click());
                    let fill = if *on {
                        if i == 0 { Color32::from_rgb(0xe8, 0xc0, 0x3c) } else { Color32::from_rgb(0x3c, 0x9c, 0xf0) }
                    } else if i == 1 && flash_mute && flash {
                        Color32::from_rgb(0x3c, 0x9c, 0xf0)
                    } else {
                        Color32::from_black_alpha(90)
                    };
                    p.rect_filled(br, 4.0, fill);
                    p.text(br.center(), Align2::CENTER_CENTER, *label, look::semibold(10.5), Color32::WHITE);
                    if bresp.clicked() {
                        st.selected = note;
                        acts.push(A::PadCmd(note, cmd));
                    }
                }
            }
            if resp.hovered() || st.learn.is_some_and(|l| l.0 == note) {
                let sr = Rect::from_min_size(r.left_top() + vec2(6.0, 18.0), vec2(18.0, 18.0));
                if assigned {
                    let sresp = ui.interact(sr, ui.scope_id().with(("padspk", note)), Sense::click_and_drag()).on_hover_text("Play (hold)");
                    crate::glyphs::paint(&p, sr, crate::glyphs::ph::SPEAKER_HIGH, 14.0, Color32::WHITE);
                    if sresp.is_pointer_button_down_on() && st.held.is_none() {
                        st.held = Some(note);
                        acts.push(A::Play(note));
                    }
                }
                let input = get(dmd::pad_param(pk, dmd::INPUT_FIELD)).round() as u8;
                let output = get(dmd::pad_param(pk, 1)).round() as u8;
                for (j, (label, is_in, cur)) in [("In", true, input), ("Out", false, output)].into_iter().enumerate() {
                    let br = Rect::from_min_size(pos2(r.min.x + 6.0 + j as f32 * 52.0, r.max.y - 22.0), vec2(48.0, 16.0));
                    let learning = st.learn == Some((note, is_in));
                    let bresp = ui.interact(br, ui.scope_id().with(("padnote", note, j)), Sense::click()).on_hover_text(if is_in { "Input: the note that plays this pad" } else { "Output: the note the pad's sound plays" });
                    p.rect_filled(br, 4.0, if learning { Color32::from_rgb(0xd0, 0x40, 0x40) } else { Color32::from_black_alpha(90) });
                    p.text(br.center(), Align2::CENTER_CENTER, format!("{label} {}", lg_synth::sampler_doc::note_name(cur)), look::regular(9.5), Color32::WHITE);
                    let mut learn = st.learn;
                    egui::Popup::menu(&bresp).show_fit(|ui| note_menu(ui, note, is_in, cur, learning, &mut learn, &mut acts));
                    st.learn = learn;
                }
                let ar = Rect::from_min_size(pos2(r.max.x - 26.0, r.min.y + 4.0), vec2(20.0, 16.0));
                let aresp = ui.interact(ar, ui.scope_id().with(("padact", note)), Sense::click()).on_hover_text("Action");
                p.rect_filled(ar, 4.0, Color32::from_black_alpha(90));
                crate::glyphs::paint(&p, ar, crate::glyphs::ph::DOTS_THREE, 12.0, Color32::WHITE);
                egui::Popup::menu(&aresp).show_fit(|ui| pad_menu(ui, note, st.clip.is_some(), &stack, &mut acts));
            } else if has_sample {
                crate::glyphs::paint(&p, Rect::from_min_size(r.right_top() + vec2(-38.0, 4.0), vec2(16.0, 16.0)), crate::glyphs::ph::WAVEFORM, 13.0, Color32::from_white_alpha(200));
            }
            if st.held == Some(note) && !ui.input(|i| i.pointer.any_down()) {
                st.held = None;
                acts.push(A::Stop(note));
            }
            if resp.double_clicked() {
                acts.push(A::StartRename(note));
            }
            if resp.drag_started() {
                st.drag_from = Some(pos);
            }
            if resp.clicked() {
                st.selected = note;
                if assigned {
                    acts.push(A::Play(note));
                } else if !cleared && !has_sub {
                    // (+ on an unassigned pad: a new empty subtrack with its own channel strip)
                    acts.push(A::Stack(crate::dmdstack::Req::NewSub(note)));
                }
                acts.push(A::PadClicked(note));
                if has_sub {
                    st.pane = Pane::Sub;
                    st.pane_open = true;
                } else if matches!(st.pane, Pane::Kit | Pane::Sub) {
                    st.pane = Pane::Main;
                }
            }
            if matches!(st.stack.over, Some(crate::dmdstack::Over::Pad(_, n)) if n == note) {
                p.rect_stroke(r, 8.0, Stroke::new(3.0, look::accent()), egui::StrokeKind::Inside);
            }
            // dragging a sample over a pad that has a sound: it will replace it
            if files_hovering && sel && assigned && ui.ctx().pointer_hover_pos().is_some_and(|q| r.contains(q)) {
                p.rect_filled(r, 8.0, Color32::from_black_alpha(140));
                p.text(r.center(), Align2::CENTER_CENTER, "Replace with Quick Sampler", look::semibold(11.0), Color32::WHITE);
            }
            if !dropped.is_empty() && drop_pos.is_some_and(|q| r.contains(q)) {
                acts.push(A::Files(note, dropped.clone()));
            }
            resp.context_menu_fit(|ui| {
                st.selected = note;
                pad_menu(ui, note, st.clip.is_some(), &stack, &mut acts);
            });
        }
        // a pad being dragged: onto a pad (they trade), between two (a blue line: it goes there
        // and the others shift), or to the grid's edge (an arrow: the page turns)
        if let Some(from) = st.drag_from {
            let pp = ui.ctx().pointer_interact_pos();
            let mut target: Option<(usize, bool)> = None;
            if let Some(q) = pp {
                let side = if q.x < grid.min.x + gap { -1 } else if q.x > grid.max.x - gap { 1 } else { 0 };
                if side != 0 && ((side < 0 && st.page > 0) || (side > 0 && st.page < 2)) {
                    let ar = Rect::from_center_size(pos2(if side < 0 { grid.min.x + 10.0 } else { grid.max.x - 10.0 }, grid.center().y), vec2(20.0, 40.0));
                    p.rect_filled(ar, 4.0, Color32::from_rgb(0x3c, 0x9c, 0xf0));
                    crate::glyphs::paint(&p, ar, if side < 0 { crate::glyphs::ph::CARET_LEFT } else { crate::glyphs::ph::CARET_RIGHT }, 16.0, Color32::WHITE);
                    match st.edge {
                        Some((s, since)) if s == side => {
                            if now - since > 0.6 {
                                st.page = (st.page as i32 + side) as usize;
                                st.edge = None;
                            }
                        }
                        _ => st.edge = Some((side, now)),
                    }
                    ctx.request_repaint();
                } else {
                    st.edge = None;
                    let row = ((grid.max.y - q.y - gap) / (ph + gap)).floor().clamp(0.0, 3.0) as usize;
                    let rel = (q.x - grid.min.x - gap / 2.0) / (pw + gap);
                    let col = rel.floor().clamp(0.0, 3.0) as usize;
                    let frac = rel - rel.floor();
                    let edge_w = 0.14;
                    if frac < edge_w || frac > 1.0 - edge_w {
                        // between two pads
                        let at = if frac < edge_w { col } else { col + 1 };
                        let x = grid.min.x + gap / 2.0 + at as f32 * (pw + gap);
                        let y0 = grid.max.y - gap - (row as f32 + 1.0) * (ph + gap) + gap;
                        p.line_segment([pos2(x, y0), pos2(x, y0 + ph)], Stroke::new(3.0, Color32::from_rgb(0x3c, 0x9c, 0xf0)));
                        target = Some((st.page * 16 + row * 4 + at, true));
                    } else {
                        let k = row * 4 + col;
                        let tpos = st.page * 16 + k;
                        if tpos != from {
                            p.rect_stroke(pad_rect(k), 8.0, Stroke::new(2.0, Color32::from_rgb(0x3c, 0x9c, 0xf0)), egui::StrokeKind::Inside);
                        }
                        target = Some((tpos, false));
                    }
                }
            }
            if !ui.input(|i| i.pointer.any_down()) {
                match target {
                    Some((to, true)) if to != from && to != from + 1 => acts.push(A::Insert(from, to.min(PADS))),
                    Some((to, false)) if to != from => acts.push(A::Swap(from, to)),
                    _ => {}
                }
                st.drag_from = None;
                st.edge = None;
            }
        }
        ui.horizontal(|ui| {
            ui.add_space(ui.available_width() / 2.0 - 44.0);
            if ui.add_enabled(st.page > 0, egui::Button::new(crate::glyphs::ph::CARET_LEFT).frame(false)).on_hover_text("Previous pad page").clicked() {
                st.page -= 1;
            }
            for pg in 0..3 {
                let (r, resp) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::click());
                ui.painter().circle(r.center(), 4.0, if st.page == pg { Color32::WHITE } else { Color32::TRANSPARENT }, Stroke::new(1.0, Color32::from_gray(0xb0)));
                if resp.on_hover_text(format!("Pad page {}", pg + 1)).clicked() {
                    st.page = pg;
                }
            }
            if ui.add_enabled(st.page < 2, egui::Button::new(crate::glyphs::ph::CARET_RIGHT).frame(false)).on_hover_text("Next pad page").clicked() {
                st.page += 1;
            }
        });
        // the pad controls bar: the disclosure arrow (shows or hides the Plug-in pane), then,
        // with the pane open, Pad Controls and the pad's instrument's buttons
        let note = st.selected;
        let k = (note - FIRST_PAD) as usize;
        let has_sample = qvals.is_some();
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new(if st.pane_open { crate::glyphs::ph::CARET_DOWN } else { crate::glyphs::ph::CARET_RIGHT }).frame(false)).on_hover_text(if st.pane_open { "Hide the Plug-in pane" } else { "Show the Plug-in pane" }).clicked() {
                st.pane_open = !st.pane_open;
            }
            if st.pane_open {
                let mut b = |ui: &mut egui::Ui, pane: Pane, label: &str| {
                    if ui.add(egui::Button::selectable(st.pane == pane, label)).clicked() {
                        st.pane = pane;
                    }
                };
                b(ui, Pane::Pad, "Pad Controls");
                if stack.subs.contains_key(&note) {
                    b(ui, Pane::Sub, "Subtrack Plug-ins");
                }
                if has_sample {
                    b(ui, Pane::Main, "Q-Sampler Main");
                    b(ui, Pane::Details, "Q-Sampler Details");
                } else {
                    b(ui, Pane::Main, "Drum Synth");
                }
                ui.separator();
            }
            ui.label(egui::RichText::new(format!("Pad {} — {}", lg_synth::sampler_doc::note_name(note), names.get(k).cloned().unwrap_or_default())).strong());
            if ui.button("Load Audio File…").clicked() {
                acts.push(A::Load(note));
            }
        });
        if st.pane == Pane::Details && !has_sample {
            st.pane = Pane::Main;
        }
        if st.pane == Pane::Sub && !stack.subs.contains_key(&note) {
            st.pane = Pane::Main;
        }
        if st.pane_open {
            ui.separator();
            let param_row = |ui: &mut egui::Ui, set: &mut Vec<(u32, f32)>, pid: u32, label: &str| {
                let Some(prm) = params.iter().find(|x| x.id == pid) else { return };
                ui.label(egui::RichText::new(label).size(11.0).color(look::text_dim()));
                let mut v = get(pid);
                if prm.unit == lg_dsp::Unit::Menu {
                    ui.menu_button_fit(prm.choices.get(v.round() as usize).copied().unwrap_or(""), |ui| {
                        for (j, ch) in prm.choices.iter().enumerate() {
                            if ui.button(*ch).clicked() {
                                set.push((pid, j as f32));
                                ui.close();
                            }
                        }
                    });
                } else {
                    let notey = pid >= 100 && matches!((pid - 100) % 10, 1 | 7);
                    let group = pid >= 100 && (pid - 100) % 10 == 6;
                    if ui.add(egui::DragValue::new(&mut v).range(prm.min..=prm.max).speed(if notey || group { 0.2 } else { (prm.max - prm.min) / 300.0 }).custom_formatter(|x, _| if notey { lg_synth::sampler_doc::note_name(x.round() as u8) } else if group && x < 0.5 { "Off".into() } else { format!("{x:.2}") })).changed() {
                        set.push((pid, if notey || group { v.round() } else { v }));
                    }
                }
            };
            match (st.pane, &qvals) {
                (Pane::Sub, _) => {
                    let mut rq = Vec::new();
                    crate::dmdstack::sub_pane(ui, note, &stack, &mut rq);
                    acts.extend(rq.into_iter().map(A::Stack));
                }
                (Pane::Kit, _) => {
                    egui::Grid::new("dmd-kit").num_columns(4).spacing(vec2(10.0, 4.0)).show(ui, |ui| {
                        for (i, (pid, label)) in [(2u32, "Kit"), (0, "Volume"), (1, "Room"), (dmd::PUNCH, "Punch"), (dmd::HAT_TONE, "Hi-Hat Tone"), (dmd::WIRES, "Snare Wires"), (dmd::WIDTH, "Stereo Width")].into_iter().enumerate() {
                            param_row(ui, &mut set, pid, label);
                            if i % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
                }
                (Pane::Pad, _) => {
                    egui::Grid::new("dmd-padctl").num_columns(4).spacing(vec2(10.0, 4.0)).show(ui, |ui| {
                        for (i, (f, label)) in [(2usize, "Tune"), (3, "Level"), (4, "Pan"), (5, "Decay"), (6, "Exclusive Group"), (dmd::INPUT_FIELD, "Input Note"), (1, "Output Note")].into_iter().enumerate() {
                            param_row(ui, &mut set, dmd::pad_param(k, f), label);
                            if i % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
                }
                (pane, Some((qp, qv))) => {
                    // the pad's Quick Sampler: Main (the waveform and its playback) or Details
                    use lg_synth::quick as qk;
                    let main_ids = [qk::MODE, qk::ROOT, qk::START, qk::END, qk::LOOP_MODE, qk::TUNE, qk::REVERSE, qk::FADE_IN, qk::FADE_OUT];
                    if pane == Pane::Main
                        && let Some(a) = pads.pads.get(&note).and_then(|x| x.audio.clone())
                    {
                        let (wr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 70.0), Sense::hover());
                        let at = |id: u32| qp.iter().position(|x| x.id == id).map(|i| qv[i]);
                        crate::quickwin::draw_wave(ui, wr, &a, at(qk::START).unwrap_or(0.0), at(qk::END).unwrap_or(1.0), None);
                    }
                    egui::ScrollArea::vertical().id_salt("dmd-quick-scroll").max_height(240.0).show(ui, |ui| egui::Grid::new("dmd-quick").num_columns(6).spacing(vec2(10.0, 4.0)).show(ui, |ui| {
                        let mut n = 0;
                        for (i, prm) in qp.iter().enumerate() {
                            if main_ids.contains(&prm.id) != (pane == Pane::Main) {
                                continue;
                            }
                            ui.label(egui::RichText::new(prm.name).size(11.0).color(look::text_dim()));
                            let mut v = qv[i];
                            let changed = match prm.unit {
                                lg_dsp::Unit::Menu => {
                                    let mut c = false;
                                    ui.menu_button_fit(prm.choices.get(v.round() as usize).copied().unwrap_or(""), |ui| {
                                        for (j, ch) in prm.choices.iter().enumerate() {
                                            if ui.button(*ch).clicked() {
                                                v = j as f32;
                                                c = true;
                                                ui.close();
                                            }
                                        }
                                    });
                                    c
                                }
                                lg_dsp::Unit::OnOff => {
                                    let mut on = v >= 0.5;
                                    let c = ui.checkbox(&mut on, "").changed();
                                    v = if on { 1.0 } else { 0.0 };
                                    c
                                }
                                _ => ui.add(egui::DragValue::new(&mut v).range(prm.min..=prm.max).speed((prm.max - prm.min) / 300.0)).changed(),
                            };
                            if changed {
                                acts.push(A::QuickSet(note, prm.id, v));
                            }
                            n += 1;
                            if n % 3 == 0 {
                                ui.end_row();
                            }
                        }
                    }));
                }
                (_, None) => {
                    // Drum Synth: the pad's drum
                    egui::Grid::new("dmd-pad").num_columns(4).spacing(vec2(10.0, 4.0)).show(ui, |ui| {
                        for (i, (f, label)) in [(0usize, "Kit"), (1, "Sound"), (2, "Tune"), (5, "Decay")].into_iter().enumerate() {
                            param_row(ui, &mut set, dmd::pad_param(k, f), label);
                            if i % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
                }
            }
        }
        // the Browser's patches for the stack: kit patches or the pad's kit piece patches
        if stack.browser {
            let mut rq = Vec::new();
            crate::dmdstack::browser_panel(ui, st.selected, st.stack.browser_kits, &stack, &mut rq);
            acts.extend(rq.into_iter().map(A::Stack));
        }
        if let Some((n, name)) = st.rename.as_mut() {
            let n = *n;
            ui.horizontal(|ui| {
                ui.label("Pad name:");
                let te = ui.text_edit_singleline(name);
                crate::widgets::focus_once(ui, &te);
                if te.lost_focus() {
                    acts.push(A::Rename(n, name.clone()));
                }
            });
        }
    });
    // the kit piece icon window (a pad's Assign Track Icon): the icons by category
    if let Some(pn) = st.icon_pick {
        let mut iopen = true;
        egui::Window::new("Kit Piece Icon").id(egui::Id::unique(("dmd-icons", t))).open(&mut iopen).resizable(false).collapsible(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (c, (name, _)) in ICON_CATS.iter().enumerate() {
                    if ui.add(egui::Button::selectable(st.icon_cat == c, *name)).clicked() {
                        st.icon_cat = c;
                    }
                }
            });
            ui.separator();
            let list = ICON_CATS.get(st.icon_cat).map(|c| c.1).unwrap_or(&[]);
            let cur = pads.icons.get(&pn).cloned();
            ui.horizontal_wrapped(|ui| {
                ui.set_max_width(8.0 * 40.0);
                for name in list {
                    let Some(g) = crate::trackhdr::ICONS.iter().find(|(x, _)| x == name).map(|(_, g)| *g) else { continue };
                    let (r, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
                    let on = cur.as_deref() == Some(*name);
                    ui.painter().rect_filled(r, 6.0, if on { look::accent().gamma_multiply(0.45) } else if resp.hovered() { look::button_on() } else { look::group_bg() });
                    crate::glyphs::paint(ui.painter(), r, g, 22.0, look::text());
                    if resp.on_hover_text(*name).clicked() {
                        acts.push(A::Icon(pn, Some(name.to_string())));
                    }
                }
            });
            if ui.button("Default Icon").clicked() {
                acts.push(A::Icon(pn, None));
            }
        });
        if !iopen {
            st.icon_pick = None;
        }
    }
    app.inst.rect = resp.map(|r| r.response.rect);
    if acts.iter().any(|a| matches!(a, A::Rename(..))) {
        st.rename = None;
    }
    app.inst.dmd = st;
    if !set.is_empty() {
        instwin::checkpoint_once(app, ctx, t, "Pad Setting");
        instwin::set_params(app, t, &set);
    }
    for a in acts {
        match a {
            A::Play(n) => preview(app, t, n),
            A::Load(n) => {
                if let Some(p) = kn_ui::files::FileDialog::new().set_title("Load Audio File").add_filter("Audio", &["wav", "aif", "aiff", "caf", "flac", "WAV", "AIF", "AIFF"]).pick_file() {
                    load_file(app, t, n, &p);
                }
            }
            A::Files(n, files) => {
                // several files: on this pad and the next ones
                for (i, f) in files.iter().enumerate() {
                    let note = n + i as u8;
                    if note >= FIRST_PAD + PADS as u8 {
                        break;
                    }
                    // (a sample dropped on a pad: its own Quick Sampler subtrack, or the pad's
                    // subtrack gets the new sample)
                    crate::dmdstack::apply(app, ctx, t, crate::dmdstack::Req::Replace(note, f.clone()));
                }
            }
            A::Cmd(c) => {
                command(app, t, c);
            }
            A::PadCmd(n, c) => {
                app.inst.dmd.selected = n;
                command(app, t, c);
            }
            A::Copy(n, cut) => {
                let pk = (n - FIRST_PAD) as usize;
                let pp: Vec<(u32, f32)> = (0..8).map(|f| (f as u32, get(dmd::pad_param(pk, f)))).collect();
                app.inst.dmd.clip = Some((pads.pads.get(&n).cloned().unwrap_or_default(), pp));
                if cut {
                    app.inst.dmd.selected = n;
                    command(app, t, "Clear Pad");
                }
            }
            A::Paste(n) => {
                if let Some((doc, pp)) = app.inst.dmd.clip.clone() {
                    edit(app, t, "Paste Pad", |p| {
                        p.cleared.remove(&n);
                        if doc.audio.is_some() {
                            p.pads.insert(n, doc.clone());
                        } else {
                            p.pads.remove(&n);
                        }
                    });
                    let k = (n - FIRST_PAD) as usize;
                    // (the pad keeps its own input note)
                    let set: Vec<(u32, f32)> = pp.iter().filter(|x| x.0 as usize != dmd::INPUT_FIELD).map(|&(f, v)| (dmd::pad_param(k, f as usize), v)).collect();
                    instwin::set_params(app, t, &set);
                }
            }
            A::StartRename(n) => app.inst.dmd.rename = Some((n, pads.pads.get(&n).map(|x| x.name.clone()).unwrap_or_default())),
            A::Rename(n, name) => {
                // (renames the pad and its subtrack)
                crate::dmdstack::apply(app, ctx, t, crate::dmdstack::Req::Rename(n, name.clone()));
                edit(app, t, "Rename Pad", |p| p.pads.entry(n).or_default().name = name.clone());
            }
            A::Stack(r) => crate::dmdstack::apply(app, ctx, t, r),
            A::PadClicked(n) => crate::dmdstack::pad_clicked(app, t, n),
            A::Swap(a, b) => reorder(app, t, a, b, false),
            A::Insert(a, b) => reorder(app, t, a, b, true),
            A::Stop(n) => {
                let route = crate::dmdstack::live_route(app, t, n);
                if let Ok(mut e) = app.engine.lock() {
                    for (tt, p) in route {
                        e.live(tt, p, 0);
                    }
                }
            }
            A::StopAll => {
                instwin::with_inst(app, t, |d: &mut DrumMachineDesigner| lg_dsp::Plugin::reset(d));
            }
            A::TrackMute | A::TrackSolo => {
                app.checkpoint(if matches!(a, A::TrackMute) { "Mute Track" } else { "Solo Track" });
                if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
                    if matches!(a, A::TrackMute) {
                        tr.mute = !tr.mute;
                    } else {
                        tr.solo = !tr.solo;
                    }
                }
                app.dirty = true;
                app.sync_mix();
            }
            A::RenameKit(n) => {
                app.inst.dmd.kit_rename = None;
                if !n.trim().is_empty() {
                    app.checkpoint("Rename Track");
                    if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
                        tr.name = n.trim().to_string();
                    }
                    app.dirty = true;
                }
            }
            A::SetNote(n, input, v) => {
                let k = (n - FIRST_PAD) as usize;
                instwin::checkpoint(app, t, if input { "Pad Input Note" } else { "Pad Output Note" });
                instwin::set_params(app, t, &[(dmd::pad_param(k, if input { dmd::INPUT_FIELD } else { 1 }), v as f32)]);
            }
            A::Icon(n, icon) => {
                crate::dmdstack::apply(app, ctx, t, crate::dmdstack::Req::Icon(n, icon.clone().unwrap_or_default()));
                edit(app, t, "Assign Track Icon", |p| match &icon {
                    Some(i) => {
                        p.icons.insert(n, i.clone());
                    }
                    None => {
                        p.icons.remove(&n);
                    }
                })
            }
            A::QuickSet(n, pid, v) => {
                // straight into the running pad (no rebuild while dragging), and kept
                instwin::checkpoint_once(app, ctx, t, "Pad Setting");
                instwin::with_inst(app, t, |d: &mut DrumMachineDesigner| {
                    if let Some(q) = d.pad_quick_mut(n) {
                        lg_dsp::Plugin::set(q, pid, v);
                    }
                });
                if let Some(id) = instwin::track_id(app, t) {
                    let d = app.inst.pads.entry(id).or_default().pads.entry(n).or_default();
                    if let Some(x) = d.quick.iter_mut().find(|x| x.0 == pid) {
                        x.1 = v;
                    } else {
                        d.quick.push((pid, v));
                    }
                }
                app.dirty = true;
            }
        }
    }
    if !open {
        app.plugin_window = None;
        app.inst.rect = None;
    }
}

/// A pad dragged from one grid position to another: onto a pad (they trade) or between two
/// (`insert`: it goes there, the pads between shift by one). Reorder Pads ▸ Visual Only moves
/// the pads themselves (each keeps its note and sound); Change Sounds moves the sounds between
/// the pads' notes.
fn reorder(app: &mut App, t: usize, from: usize, to: usize, insert: bool) {
    let Some(id) = instwin::track_id(app, t) else { return };
    let visual = app.inst.dmd.visual_only;
    let pads = app.inst.pads.get(&id).cloned().unwrap_or_default();
    if visual {
        edit(app, t, "Move Pad", |p| {
            let o = p.order_mut();
            if insert {
                let n = o.remove(from);
                o.insert(if to > from { to - 1 } else { to }.min(o.len()), n);
            } else {
                o.swap(from, to);
            }
        });
        app.inst.dmd.selected = pads.note_at(from);
        return;
    }
    instwin::checkpoint(app, t, "Move Pad");
    if insert {
        // the sound walks to its place by trading with each neighbour on the way
        let dest = if to > from { to - 1 } else { to };
        let mut at = from;
        while at != dest {
            let next = if dest > at { at + 1 } else { at - 1 };
            swap(app, t, pads.note_at(at), pads.note_at(next));
            at = next;
        }
        app.inst.dmd.selected = pads.note_at(dest);
    } else {
        swap(app, t, pads.note_at(from), pads.note_at(to));
    }
}

/// Two pads trade their sounds (sample, settings, drum parameters, mute / solo); the pads keep
/// their notes (Logic's Reorder Pads ▸ Change Sounds).
fn swap(app: &mut App, t: usize, a: u8, b: u8) {
    let Some((params, vals)) = instwin::values(app, t) else { return };
    let get = |pid: u32| params.iter().position(|x| x.id == pid).map(|i| vals[i]).unwrap_or(0.0);
    let (ka, kb) = ((a - FIRST_PAD) as usize, (b - FIRST_PAD) as usize);
    let mut set = Vec::new();
    for f in 0..7 {
        let (va, vb) = (get(dmd::pad_param(ka, f)), get(dmd::pad_param(kb, f)));
        // a drum's source note stays the drum's (it moves with the sound)
        set.push((dmd::pad_param(ka, f), vb));
        set.push((dmd::pad_param(kb, f), va));
    }
    // (no checkpoint: the caller makes one for the whole move)
    let Some(id) = instwin::track_id(app, t) else { return };
    {
        let p = app.inst.pads.entry(id).or_default();
        let (pa, pb) = (p.pads.remove(&a), p.pads.remove(&b));
        if let Some(x) = pa {
            p.pads.insert(b, x);
        }
        if let Some(x) = pb {
            p.pads.insert(a, x);
        }
        for set in [&mut p.muted, &mut p.soloed, &mut p.cleared] {
            let (ia, ib) = (set.remove(&a), set.remove(&b));
            if ia {
                set.insert(b);
            }
            if ib {
                set.insert(a);
            }
        }
        let (ia, ib) = (p.icons.remove(&a), p.icons.remove(&b));
        if let Some(x) = ia {
            p.icons.insert(b, x);
        }
        if let Some(x) = ib {
            p.icons.insert(a, x);
        }
    }
    instwin::bump(app, t);
    instwin::set_params(app, t, &set);
    app.inst.dmd.selected = b;
}

/// The Drum Machine Designer's key commands.
pub fn command(app: &mut App, t: usize, name: &str) -> bool {
    let sel = app.inst.dmd.selected;
    let k = (sel - FIRST_PAD) as usize;
    match name {
        "Select Next Pad" => {
            app.inst.dmd.selected = (sel + 1).min(FIRST_PAD + PADS as u8 - 1);
            app.inst.dmd.page = ((app.inst.dmd.selected - FIRST_PAD) / 16) as usize;
        }
        "Select Previous Pad" => {
            app.inst.dmd.selected = sel.saturating_sub(1).max(FIRST_PAD);
            app.inst.dmd.page = ((app.inst.dmd.selected - FIRST_PAD) / 16) as usize;
        }
        "Preview Pad" => preview(app, t, sel),
        "Mute Pad" => edit(app, t, "Mute Pad", |p| {
            if !p.muted.remove(&sel) {
                p.muted.insert(sel);
            }
        }),
        "Solo Pad" => edit(app, t, "Solo Pad", |p| {
            if !p.soloed.remove(&sel) {
                p.soloed.insert(sel);
            }
        }),
        "Clear Pad" => {
            // a pad with a subtrack keeps it (emptied), and shows no +
            if crate::dmdstack::sub_at(app, t, sel).is_some() {
                crate::dmdstack::clear_pad(app, t, sel);
                return true;
            }
            // the pad goes empty (no sound, no name); it keeps its place, and shows no +
            edit(app, t, "Clear Pad", |p| {
                p.pads.remove(&sel);
                p.muted.remove(&sel);
                p.soloed.remove(&sel);
                p.icons.remove(&sel);
                p.cleared.insert(sel);
            });
            instwin::set_params(app, t, &[(dmd::pad_param(k, 0), dmd::NO_KIT as f32), (dmd::pad_param(k, 2), 0.0), (dmd::pad_param(k, 3), 0.0), (dmd::pad_param(k, 4), 0.0), (dmd::pad_param(k, 5), 1.0), (dmd::pad_param(k, 6), 0.0)]);
        }
        "Resample Pad" => {
            // the pad's sound (and the pads sharing its input note) rendered into a new Quick
            // Sampler pad: the lowest-numbered unassigned one
            let pads = instwin::track_id(app, t).and_then(|id| app.inst.pads.get(&id).cloned()).unwrap_or_default();
            let Some(dest) = lowest_unassigned(app, t, &pads) else {
                app.tell("Resample Pad: no unassigned pad left".to_string());
                return true;
            };
            let a = instwin::with_inst(app, t, |d: &mut DrumMachineDesigner| d.render_pad(sel));
            if let Some(a) = a {
                let name = format!("{} (resampled)", pad_name(app, t, &pads, sel));
                edit(app, t, "Resample Pad", |p| {
                    p.pads.insert(dest, PadDoc { name, file: None, audio: Some(Arc::new(a)), quick: Vec::new() });
                    p.cleared.remove(&dest);
                });
                app.inst.dmd.selected = dest;
                app.inst.dmd.page = pads.position_of(dest) / 16;
            }
        }
        "Update Kit Name for Kit Piece" => {
            let kit = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|tr| tr.name.clone()).unwrap_or_default();
            let pads = instwin::track_id(app, t).and_then(|id| app.inst.pads.get(&id).cloned()).unwrap_or_default();
            let cur = pad_name(app, t, &pads, sel);
            let piece = cur.split(" (").next().unwrap_or(&cur).to_string();
            edit(app, t, "Update Kit Name for Kit Piece", |p| p.pads.entry(sel).or_default().name = format!("{piece} ({kit})"));
        }
        // the kit's (the track's icon palette) and a pad's (the kit piece icon window)
        "Assign Track Icon…" => crate::trackhdr::open_icons(app, t, None),
        "Assign Kit Piece Icon" => app.inst.dmd.icon_pick = Some(sel),
        "Use Empty Kit as Default" => {
            let on = !app.logic_settings.on(EMPTY_KIT_DEFAULT);
            app.logic_settings.0.insert(EMPTY_KIT_DEFAULT.to_string(), if on { "1" } else { "0" }.to_string());
            app.logic_settings.save();
        }
        "Open/Close Browser" => app.show_browser = !app.show_browser,
        "Reorder Pads by GM Drum Names" | "Reorder Pads Chromatically" => {
            let order = sorted_order(app, t, name == "Reorder Pads by GM Drum Names");
            if !order.is_empty() {
                edit(app, t, name, |p| p.order = order);
                app.inst.dmd.page = 0;
            }
        }
        "Clear All Pads" => {
            edit(app, t, "Clear All Pads", |p| {
                p.pads.clear();
                p.muted.clear();
                p.soloed.clear();
            });
        }
        "Update All Kit Names" => {
            let kit = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|tr| tr.name.clone()).unwrap_or_default();
            let names: Vec<(u8, String)> = (FIRST_PAD..FIRST_PAD + PADS as u8).map(|n| {
                let pads = instwin::track_id(app, t).and_then(|id| app.inst.pads.get(&id).cloned()).unwrap_or_default();
                let cur = pad_name(app, t, &pads, n);
                let piece = cur.split(" (").next().unwrap_or(&cur).to_string();
                (n, format!("{piece} ({kit})"))
            }).collect();
            edit(app, t, "Update All Kit Names", |p| {
                for (n, name) in names {
                    p.pads.entry(n).or_default().name = name;
                }
            });
        }
        "Select Pad by Key" => app.inst.dmd.select_by_key = !app.inst.dmd.select_by_key,
        "Show GM Drum Names" => app.inst.dmd.gm_names = !app.inst.dmd.gm_names,
        "Hide Kit Piece Icons" => app.inst.dmd.hide_icons = !app.inst.dmd.hide_icons,
        n if n.starts_with("Assign To Exclusive Group: ") => {
            let g = n.trim_start_matches("Assign To Exclusive Group: ").parse::<f32>().unwrap_or(0.0);
            instwin::checkpoint(app, t, "Exclusive Group");
            instwin::set_params(app, t, &[(dmd::pad_param(k, 6), g)]);
        }
        _ => return false,
    }
    true
}

pub fn plain_key(app: &mut App, t: usize, key: egui::Key, m: egui::Modifiers) -> bool {
    if m.any() {
        return false;
    }
    match key {
        egui::Key::ArrowRight => command(app, t, "Select Next Pad"),
        egui::Key::ArrowLeft => command(app, t, "Select Previous Pad"),
        egui::Key::ArrowUp => {
            app.inst.dmd.selected = (app.inst.dmd.selected + 4).min(FIRST_PAD + PADS as u8 - 1);
            true
        }
        egui::Key::ArrowDown => {
            app.inst.dmd.selected = app.inst.dmd.selected.saturating_sub(4).max(FIRST_PAD);
            true
        }
        egui::Key::Delete | egui::Key::Backspace => command(app, t, "Clear Pad"),
        _ => false,
    }
}
