//! Drum Machine Designer as a track stack (lg-core dmd.rs has the data): the DMD track is the
//! main track of a Summing stack and every pad that has a sound is a subtrack with its own channel
//! strip and instrument (Drum Synth, Quick Sampler, any other plug-in). Notes of the main track
//! (regions and live keys) are handed to the subtracks by pad input note; a subtrack played
//! itself gets its notes unaltered. Kit patches store the main track with all its subtracks, kit
//! piece patches one subtrack; samples, regions and audio files dropped on pads and subtrack
//! headers become Quick Sampler subtracks.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use egui::{pos2, vec2, Align2, Color32, Rect, Stroke};
use lg_core::arrange::{self, Stack, StackKind};
use lg_core::dmd::{self, DmdMain, DmdSub, KitPatch, KitPiece, DEFAULT_OUT, FIRST_PAD};
use lg_core::{Track, TrackKind};

use crate::app::App;
use crate::audio::PlayTrack;
use crate::instwin;
use crate::look;
use crate::soundlib as sl;

/// Commands implemented here (menu / key command names).
#[allow(dead_code)]
pub const COMMANDS: &[&str] = &["Select Channel Strip by Pad", "Separate by Note Pitch (Drum Machine Designer)", "Replace Sample", "Save Kit Piece as Patch", "Save Kit as Patch", "Show Drum Machine Designer Subtracks"];

/// The folders the kit and kit piece patches are saved in (inside the user's Patches folder).
pub const KIT_DIR: &str = "User Kit Patches";
pub const PIECE_DIR: &str = "User Kit Piece Patches";
const KIT_EXT: &str = "dmdkit";
const PIECE_EXT: &str = "dmdpiece";

/// The window's stack state (kept in dmdwin::Ui).
#[derive(Default)]
pub struct UiState {
    /// Browser panel: false lists kit piece patches (a pad was clicked), true kit patches.
    pub browser_kits: bool,
    /// The pad rectangles of the open window this frame (for region drops).
    pub pad_rects: Vec<(u8, Rect)>,
    /// A region being dragged (track, region, start) and what it is over now.
    pub region_drag: Option<(usize, usize, u32)>,
    pub over: Option<Over>,
    /// Replace Sample dialog target while an audio drag is over a subtrack header.
    pub replace: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Over {
    Pad(usize, u8),
    MainHeader(usize),
    SubHeader(usize),
}

// ---------------------------------------------------------------------------------------------
// the stack's tracks

fn tracks(app: &App) -> &[Track] {
    app.project.as_ref().map(|p| p.tracks.as_slice()).unwrap_or(&[])
}

/// The DMD main track track `t` is, or belongs to.
pub fn main_track(app: &App, t: usize) -> Option<usize> {
    dmd::main_of(tracks(app), t)
}

/// Makes track `t` (a Drum Machine Designer) the main track of a Summing stack.
pub fn make_main(app: &mut App, t: usize) {
    let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) else { return };
    if tr.extra.dmd.is_none() {
        tr.extra.dmd = Some(DmdMain { kit_name: tr.name.clone(), select_by_pad: false });
    }
    if tr.extra.stack.is_none() {
        tr.extra.stack = Some(Stack { kind: StackKind::Summing, open: true });
    }
}

/// A newly inserted Drum Machine Designer (dmdwin::inserted): its track becomes the stack's main.
pub fn on_insert(app: &mut App, t: usize) {
    make_main(app, t);
}

/// A new empty subtrack (a Quick Sampler with no sample) for pad `note`; its track index.
pub fn new_sub(app: &mut App, main: usize, note: u8, name: &str) -> Option<usize> {
    if sub_at(app, main, note).is_some() {
        return None;
    }
    let p = app.project.as_mut()?;
    let m = p.tracks.get(main)?;
    let depth = m.extra.depth + 1;
    let at = arrange::group(&p.tracks, main).end;
    let mut tr = Track::new(name, TrackKind::Instrument);
    tr.extra.depth = depth;
    tr.row = p.tracks.len() as u32 + 1;
    tr.extra.dmd_sub = Some(DmdSub::new(note));
    p.tracks.insert(at, tr);
    app.programs.insert(at.min(app.programs.len()), 0);
    crate::trackarea::sync(app);
    app.instrument_choice.insert(at, "Quick Sampler".into());
    Some(at)
}

pub fn sub_at(app: &App, main: usize, note: u8) -> Option<usize> {
    dmd::sub_for(tracks(app), main, note)
}

fn remember(app: &mut App, idx: usize, set: &[(u32, f32)]) {
    let Some(id) = instwin::track_id(app, idx) else { return };
    let list = app.inst.params.entry(id).or_default();
    for &(pid, v) in set {
        match list.iter_mut().find(|x| x.0 == pid) {
            Some(x) => x.1 = v,
            None => list.push((pid, v)),
        }
    }
    app.inst.next_rev += 1;
    let r = app.inst.next_rev;
    app.inst.rev.insert(id, r);
}

/// Key tracking and polyphony written into the subtrack's instrument (as parameters).
pub fn apply_settings(app: &mut App, idx: usize) {
    let Some(s) = tracks(app).get(idx).and_then(|t| t.extra.dmd_sub.clone()) else { return };
    let choice = app.instrument_for(idx).unwrap_or_default();
    let set: Vec<(u32, f32)> = match sl::plugin_of(&choice) {
        "Drum Synth" => vec![(lg_synth::drum_synth::KEY_TRACK, s.key_tracking as u8 as f32), (lg_synth::drum_synth::MODE, if s.poly > 1 { 1.0 } else { 0.0 })],
        "Quick Sampler" | "Quick Sampler (Single Sample)" => {
            let menu = if s.poly <= 1 { 0 } else { lg_synth::quick::POLYPHONY.iter().position(|x| *x == s.poly.to_string()).unwrap_or(11) };
            vec![(lg_synth::quick::PITCH_TRACK, s.key_tracking as u8 as f32), (lg_synth::quick::POLY, menu as f32)]
        }
        _ => Vec::new(),
    };
    if set.is_empty() {
        return;
    }
    if instwin::values(app, idx).is_some() {
        instwin::set_params(app, idx, &set);
    }
    remember(app, idx, &set);
}

fn set_sub(app: &mut App, idx: usize, f: impl FnOnce(&mut DmdSub)) {
    if let Some(s) = app.project.as_mut().and_then(|p| p.tracks.get_mut(idx)).and_then(|t| t.extra.dmd_sub.as_mut()) {
        f(s);
    }
}

/// The subtrack's instrument: a plug-in name (or a sampler choice with files).
fn set_instrument(app: &mut App, idx: usize, choice: Option<&str>) {
    if let Some(id) = instwin::track_id(app, idx) {
        app.inst.params.remove(&id);
        app.inst.quick.remove(&id);
        app.inst.docs.remove(&id);
    }
    if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(idx)) {
        tr.plugins.retain(|u| u.slot != 2);
    }
    match choice {
        Some(c) => {
            app.instrument_choice.insert(idx, c.to_string());
        }
        None => {
            // no instrument: an empty Quick Sampler (silent)
            app.instrument_choice.insert(idx, "Quick Sampler".into());
        }
    }
}

/// The pad's kit piece icon on its subtrack (and so on the track header and channel strip).
fn set_icon(app: &mut App, idx: usize, icon: &str) {
    set_sub(app, idx, |s| s.icon = icon.to_string());
    if let Some(t) = app.project.as_mut().and_then(|p| p.tracks.get_mut(idx)) {
        t.extra.set.icon = (!icon.is_empty()).then(|| icon.to_string());
    }
}

/// A subtrack that plays `file` one-shot (Quick Sampler), on pad `note`: new or the pad's own.
pub fn sample_sub(app: &mut App, main: usize, note: u8, name: &str, file: &Path) -> Option<usize> {
    let idx = match sub_at(app, main, note) {
        Some(i) => i,
        None => new_sub(app, main, note, name)?,
    };
    let choice = sl::sampler_choice("Quick Sampler", &[(60, file.to_path_buf())]);
    set_instrument(app, idx, Some(&choice));
    set_sub(app, idx, |s| s.emptied = false);
    if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(idx)) {
        tr.name = name.to_string();
    }
    remember(app, idx, &[(lg_synth::quick::MODE, 1.0)]);
    apply_settings(app, idx);
    if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(idx)) {
        if tr.extra.set.icon.is_none() {
            tr.extra.set.icon = Some("Waveform".into());
        }
    }
    Some(idx)
}

/// Audio files added to the kit (the header's Add Sample to): each on the lowest unassigned pad
/// as a new Quick Sampler subtrack.
pub fn add_files(app: &mut App, main: usize, files: &[PathBuf]) {
    make_main(app, main);
    app.checkpoint("Add Sample");
    let mut any = false;
    for f in files {
        let Some(n) = dmd::free_note(tracks(app), main) else { break };
        if lg_synth::wav::read_audio(f).is_ok() && sample_sub(app, main, n, &stem(f), f).is_some() {
            any = true;
        }
    }
    if any {
        done(app);
    }
}

fn stem(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// the engine: main-track notes to the subtracks, live notes too

/// The engine's tracks after the stacks: each DMD main track's notes go to its pad subtracks.
pub fn engine_tracks(app: &App, play: &mut [PlayTrack]) {
    let Some(p) = app.project.as_ref() else { return };
    for m in 0..p.tracks.len().min(play.len()) {
        if p.tracks[m].extra.dmd.is_none() {
            continue;
        }
        let mut notes = std::mem::take(&mut play[m].notes);
        let out = dmd::distribute(&p.tracks, m, &mut notes);
        play[m].notes = notes;
        for (j, mut v) in out {
            if let Some(pt) = play.get_mut(j) {
                pt.notes.append(&mut v);
                pt.notes.sort_by_key(|n| n.0);
            }
        }
    }
}

/// A live note on track `t`: the (track, pitch) pairs that sound. A DMD main track hands pad
/// notes to the pads' subtracks; a subtrack (or any other track) plays the note unaltered.
pub fn live_route(app: &App, t: usize, pitch: u8) -> Vec<(usize, u8)> {
    let p = tracks(app);
    if p.get(t).is_some_and(|x| x.extra.dmd.is_some()) {
        let r = dmd::route_pitch(p, t, pitch);
        if !r.is_empty() {
            return r;
        }
    }
    vec![(t, pitch)]
}

// ---------------------------------------------------------------------------------------------
// patches

/// The subtrack as a kit piece.
pub fn piece_of(app: &App, idx: usize) -> Option<KitPiece> {
    let tr = tracks(app).get(idx)?;
    let s = tr.extra.dmd_sub.as_ref()?;
    let id = tr.extra.id;
    Some(KitPiece {
        name: tr.name.clone(),
        icon: s.icon.clone(),
        instrument: app.instrument_for(idx).unwrap_or_else(|| "Quick Sampler".into()),
        params: app.inst.params.get(&id).cloned().unwrap_or_default(),
        key_tracking: s.key_tracking,
        poly: s.poly,
        out_note: s.out_note,
        inserts: tr.plugins.iter().filter(|u| u.slot >= 3 && !u.name.is_empty()).map(|u| (u.name.clone(), u.params.clone())).collect(),
        volume_db: tr.volume_db,
        pan: tr.pan,
    })
}

/// A kit piece on pad `note`: a new subtrack, or the pad's own exchanged.
pub fn apply_piece(app: &mut App, main: usize, note: u8, k: &KitPiece) -> Option<usize> {
    let idx = match sub_at(app, main, note) {
        Some(i) => i,
        None => new_sub(app, main, note, &k.name)?,
    };
    set_instrument(app, idx, Some(&k.instrument));
    if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(idx)) {
        tr.name = k.name.clone();
        tr.volume_db = k.volume_db;
        tr.pan = k.pan;
        tr.plugins.retain(|u| u.slot < 3);
        for (n, (name, params)) in k.inserts.iter().enumerate() {
            let mut u = crate::mixstate::new_plugin(name);
            u.params = params.clone();
            u.slot = 3 + n as u32;
            tr.plugins.push(u);
        }
    }
    set_sub(app, idx, |s| {
        s.key_tracking = k.key_tracking;
        s.poly = k.poly.max(1);
        s.out_note = k.out_note;
        s.emptied = false;
    });
    set_icon(app, idx, &k.icon);
    remember(app, idx, &k.params);
    apply_settings(app, idx);
    Some(idx)
}

/// The whole kit: the main track and all subtracks.
pub fn kit_of(app: &App, main: usize) -> KitPatch {
    let t = tracks(app);
    KitPatch {
        name: t.get(main).and_then(|m| m.extra.dmd.as_ref().map(|d| d.kit_name.clone())).unwrap_or_default(),
        pieces: dmd::subs(t, main).into_iter().filter_map(|(j, s)| Some((s.note, piece_of(app, j)?))).collect(),
        main_inserts: t.get(main).map(|m| m.plugins.iter().filter(|u| u.slot >= 3 && !u.name.is_empty()).map(|u| (u.name.clone(), u.params.clone())).collect()).unwrap_or_default(),
    }
}

fn remove_subs(app: &mut App, main: usize) {
    let Some(p) = app.project.as_mut() else { return };
    let r = arrange::members(&p.tracks, main);
    let gone: Vec<usize> = r.clone().filter(|&j| p.tracks[j].extra.dmd_sub.is_some()).collect();
    for &j in gone.iter().rev() {
        p.tracks.remove(j);
        if j < app.programs.len() {
            app.programs.remove(j);
        }
    }
    crate::trackarea::sync(app);
}

/// Loading a kit patch: the subtracks are replaced by the patch's.
pub fn apply_kit(app: &mut App, main: usize, k: &KitPatch) {
    remove_subs(app, main);
    if let Some(m) = app.project.as_mut().and_then(|p| p.tracks.get_mut(main)) {
        if let Some(d) = m.extra.dmd.as_mut() {
            d.kit_name = k.name.clone();
        }
        if !k.name.is_empty() {
            m.name = k.name.clone();
        }
        m.plugins.retain(|u| u.slot < 3);
        for (n, (name, params)) in k.main_inserts.iter().enumerate() {
            let mut u = crate::mixstate::new_plugin(name);
            u.params = params.clone();
            u.slot = 3 + n as u32;
            m.plugins.push(u);
        }
    }
    for (note, piece) in &k.pieces {
        apply_piece(app, main, *note, piece);
    }
}

fn user_dir(sub: &str) -> PathBuf {
    sl::user_dir("Patches").join(sub)
}

fn safe(n: &str) -> String {
    let s: String = n.chars().map(|c| if matches!(c, '/' | '\\' | ':' | '\0') { '-' } else { c }).collect();
    if s.trim().is_empty() { "Untitled".into() } else { s.trim().to_string() }
}

/// Where a saved kit piece goes by default: the User Kit Piece Patches folder.
#[allow(dead_code)]
pub fn piece_path(name: &str) -> PathBuf {
    user_dir(PIECE_DIR).join(format!("{}.{PIECE_EXT}", safe(name)))
}

#[allow(dead_code)]
pub fn kit_path(name: &str) -> PathBuf {
    user_dir(KIT_DIR).join(format!("{}.{KIT_EXT}", safe(name)))
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, text).map_err(|e| e.to_string())
}

/// What the Browser lists for the Drum Machine Designer: a patch and where it comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Builtin(usize),
    File(PathBuf),
}

fn drum_sounds() -> Vec<&'static str> {
    lg_synth::drum_synth::params().iter().find(|p| p.id == lg_synth::drum_synth::SOUND).map(|p| p.choices.to_vec()).unwrap_or_default()
}

fn icon_for(sound: &str) -> &'static str {
    let s = sound.to_lowercase();
    if s.contains("clap") || s.contains("rim") { "Claps" } else if s.contains("bell") || s.contains("cow") { "Bell" } else { "Drum Kit" }
}

/// The premapped kit piece patches (one per Drum Synth sound).
pub fn builtin_pieces() -> Vec<KitPiece> {
    drum_sounds()
        .iter()
        .enumerate()
        .map(|(i, n)| KitPiece { name: (*n).into(), icon: icon_for(n).into(), instrument: "Drum Synth".into(), params: vec![(lg_synth::drum_synth::SOUND, i as f32)], key_tracking: false, poly: 1, out_note: DEFAULT_OUT, ..Default::default() })
        .collect()
}

const KITS: &[(&str, &[(u8, &str)])] = &[
    ("Classic Synth Kit", &[(36, "Round Kick"), (38, "Analog Snare"), (39, "Hand Clap"), (42, "Closed Hat"), (46, "Open Hat"), (41, "Floor Tom"), (45, "High Tom"), (49, "Crash"), (51, "Ride"), (56, "Cowbell")]),
    ("Heavy Kit", &[(36, "Boom Kick"), (38, "Fat Snare"), (39, "Big Clap"), (42, "Closed Hat"), (46, "Open Hat"), (41, "Floor Tom"), (45, "High Tom"), (49, "Crash")]),
    ("Tight Kit", &[(36, "Tight Kick"), (37, "Rim"), (38, "Analog Snare"), (42, "Closed Hat"), (46, "Open Hat"), (51, "Ride")]),
    ("Dirty Kit", &[(36, "Dirty Kick"), (38, "Fat Snare"), (39, "Hand Clap"), (42, "Closed Hat"), (46, "Open Hat"), (49, "Crash")]),
    ("Percussion Kit", &[(36, "Conga"), (37, "Wood Block"), (38, "Conga"), (39, "Hand Clap"), (42, "Shaker"), (49, "Bell Tone"), (56, "Cowbell")]),
];

/// The premapped kit patches.
pub fn builtin_kits() -> Vec<KitPatch> {
    let pieces = builtin_pieces();
    KITS.iter()
        .map(|(name, map)| KitPatch { name: (*name).into(), pieces: map.iter().filter_map(|(n, s)| pieces.iter().find(|p| p.name == *s).map(|p| (*n, p.clone()))).collect(), main_inserts: Vec::new() })
        .collect()
}

fn files_in(dir: &str, ext: &str) -> Vec<(String, Source)> {
    let Ok(rd) = std::fs::read_dir(user_dir(dir)) else { return Vec::new() };
    let mut v: Vec<(String, Source)> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == ext)).map(|p| (stem(&p), Source::File(p))).collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

/// The kit patches the Browser lists: the user's first, then the premapped.
pub fn kit_list() -> Vec<(String, Source)> {
    let mut v = files_in(KIT_DIR, KIT_EXT);
    v.extend(builtin_kits().into_iter().enumerate().map(|(i, k)| (k.name, Source::Builtin(i))));
    v
}

/// The kit piece patches the Browser lists.
pub fn piece_list() -> Vec<(String, Source)> {
    let mut v = files_in(PIECE_DIR, PIECE_EXT);
    v.extend(builtin_pieces().into_iter().enumerate().map(|(i, k)| (k.name, Source::Builtin(i))));
    v
}

fn load_piece(s: &Source) -> Option<KitPiece> {
    match s {
        Source::Builtin(i) => builtin_pieces().into_iter().nth(*i),
        Source::File(p) => KitPiece::from_text(&std::fs::read_to_string(p).ok()?),
    }
}

fn load_kit(s: &Source) -> Option<KitPatch> {
    match s {
        Source::Builtin(i) => builtin_kits().into_iter().nth(*i),
        Source::File(p) => KitPatch::from_text(&std::fs::read_to_string(p).ok()?),
    }
}

// ---------------------------------------------------------------------------------------------
// the window's side: what it shows and asks for

#[derive(Clone)]
pub struct SubInfo {
    pub track: usize,
    pub name: String,
    pub sub: DmdSub,
    pub instrument: String,
    pub inserts: Vec<String>,
}

#[derive(Clone, Default)]
#[allow(dead_code)]
pub struct Snap {
    pub main: usize,
    pub kit: DmdMain,
    pub subs: BTreeMap<u8, SubInfo>,
    /// The selected pad's instrument parameters (shown in the Plug-in pane as Smart Controls).
    pub params: Vec<(lg_dsp::Param, f32)>,
    pub browser: bool,
    pub kits: Vec<(String, Source)>,
    pub pieces: Vec<(String, Source)>,
    pub regions_selected: bool,
}

pub fn snapshot(app: &App, main: usize, sel: u8) -> Option<Snap> {
    let t = tracks(app);
    let kit = t.get(main)?.extra.dmd.clone()?;
    let mut subs = BTreeMap::new();
    for (j, s) in dmd::subs(t, main) {
        subs.insert(s.note, SubInfo { track: j, name: t[j].name.clone(), sub: s.clone(), instrument: app.instrument_for(j).map(|c| sl::plugin_of(&c).to_string()).unwrap_or_default(), inserts: t[j].plugins.iter().filter(|u| u.slot >= 3 && !u.name.is_empty()).map(|u| lg_fx::shown(&u.name).to_string()).collect() });
    }
    let params = subs.get(&sel).and_then(|s| instwin::values(app, s.track)).map(|(p, v)| p.into_iter().zip(v).collect()).unwrap_or_default();
    let browser = app.show_browser;
    Some(Snap { main, kit, subs, params, browser, kits: if browser { kit_list() } else { Vec::new() }, pieces: if browser { piece_list() } else { Vec::new() }, regions_selected: !app.region_selection().is_empty() })
}

/// What the window asks the stack to do.
#[allow(dead_code)]
pub enum Req {
    NewSub(u8),
    Rename(u8, String),
    Clear(u8),
    Remove(u8),
    Instrument(u8, Option<String>),
    KeyTrack(u8, bool),
    Poly(u8, bool),
    StripByPad(bool),
    SelectStrip(u8),
    Param(u8, u32, f32),
    Piece(u8, Source),
    Kit(Source),
    SavePiece(u8, String),
    SaveKit(String),
    Replace(u8, PathBuf),
    ReplaceDialog(u8),
    DropRegions(Option<u8>),
    Separate,
    Icon(u8, String),
    Browser(bool),
}

/// Pad click with the Browser open: the Browser lists kit piece patches; clicking the kit name:
/// kit patches.
pub fn pad_clicked(app: &mut App, main: usize, note: u8) {
    app.inst.dmd.stack.browser_kits = false;
    let Some(s) = sub_at(app, main, note) else { return };
    if tracks(app).get(main).and_then(|m| m.extra.dmd.as_ref()).is_some_and(|d| d.select_by_pad) {
        // the subtrack's channel strip is shown, the main track keeps the focus
        app.mix.selected = [s].into_iter().collect();
    }
}

/// The pad's pop-up items for the stack (below the existing ones).
pub fn pad_menu(ui: &mut egui::Ui, note: u8, snap: &Snap, reqs: &mut Vec<Req>) {
    ui.separator();
    if ui.button(if snap.browser { "Close Browser" } else { "Open Browser" }).clicked() {
        reqs.push(Req::Browser(!snap.browser));
        ui.close();
    }
    match snap.subs.get(&note) {
        None => {
            if ui.button("Add Empty Subtrack").on_hover_text("A new subtrack with its own channel strip").clicked() {
                reqs.push(Req::NewSub(note));
                ui.close();
            }
        }
        Some(s) => {
            if ui.button("Replace Sample…").clicked() {
                reqs.push(Req::ReplaceDialog(note));
                ui.close();
            }
            ui.menu_button_fit("Instrument", |ui| {
                if let Some(r) = instrument_menu(ui) {
                    reqs.push(Req::Instrument(note, r));
                    ui.close();
                }
            });
            if ui.add(egui::Button::selectable(s.sub.key_tracking, "Key Tracking")).on_hover_text("On with Polyphony above 1: the subtrack plays chromatically and polyphonically").clicked() {
                reqs.push(Req::KeyTrack(note, !s.sub.key_tracking));
                ui.close();
            }
            ui.horizontal(|ui| {
                ui.label(format!("Polyphony: {}", s.sub.poly));
                if ui.small_button("−").clicked() {
                    reqs.push(Req::Poly(note, false));
                }
                if ui.small_button("+").clicked() {
                    reqs.push(Req::Poly(note, true));
                }
            });
            if ui.button("Select Channel Strip").clicked() {
                reqs.push(Req::SelectStrip(note));
                ui.close();
            }
            if ui.button("Save Kit Piece as Patch…").on_hover_text("Into the User Kit Piece Patches folder").clicked() {
                reqs.push(Req::SavePiece(note, s.name.clone()));
                ui.close();
            }
            if ui.button("Remove Pad Subtrack").clicked() {
                reqs.push(Req::Remove(note));
                ui.close();
            }
        }
    }
}

/// The kit's Action pop-up items for the stack.
pub fn kit_menu(ui: &mut egui::Ui, snap: &Snap, reqs: &mut Vec<Req>) {
    ui.separator();
    if ui.add(egui::Button::selectable(snap.kit.select_by_pad, "Select Channel Strip by Pad")).on_hover_text("A pad click shows its subtrack's channel strip; the main track keeps the focus, so notes still reach every subtrack").clicked() {
        reqs.push(Req::StripByPad(!snap.kit.select_by_pad));
        ui.close();
    }
    if ui.add_enabled(snap.regions_selected, egui::Button::new("Separate Selected Region by Note Pitch")).clicked() {
        reqs.push(Req::Separate);
        ui.close();
    }
    if ui.button("Save Kit as Patch…").on_hover_text("The main track and all subtracks, into the User Kit Patches folder").clicked() {
        reqs.push(Req::SaveKit(snap.kit.kit_name.clone()));
        ui.close();
    }
}

fn instrument_menu(ui: &mut egui::Ui) -> Option<Option<String>> {
    let mut pick = None;
    if ui.button("No Plug-in (empty Quick Sampler)").clicked() {
        pick = Some(None);
    }
    ui.separator();
    for n in ["Drum Synth", "Quick Sampler", "Ultrabeat", "Sampler", "Alchemy", "ES2", "Retro Synth", "Sculpture", "EFM1", "ES1", "Studio Piano", "Studio Bass", "Vintage Clav", "Vintage Electric Piano", "Vintage B3 Organ"] {
        if ui.button(n).clicked() {
            pick = Some(Some(n.to_string()));
        }
    }
    ui.separator();
    ui.menu_button_fit("Audio Units", |ui| {
        if let Some(n) = crate::hosting::instrument_items(ui) {
            pick = Some(Some(format!("\u{1}{n}")));
        }
    });
    pick
}

/// The Plug-in pane for the selected pad's subtrack: its channel strip's plug-ins and the
/// instrument's Smart Controls.
pub fn sub_pane(ui: &mut egui::Ui, note: u8, snap: &Snap, reqs: &mut Vec<Req>) {
    let Some(s) = snap.subs.get(&note) else {
        ui.label(egui::RichText::new("This pad has no subtrack: click + to make one, or drop a sample on it.").color(look::text_dim()));
        return;
    };
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Channel strip").size(11.0).color(look::text_dim()));
        ui.label(egui::RichText::new(&s.name).strong());
        ui.separator();
        ui.label(egui::RichText::new("Instrument").size(11.0).color(look::text_dim()));
        ui.menu_button_fit(if s.instrument.is_empty() { "No Plug-in" } else { lg_fx::shown(&s.instrument) }, |ui| {
            if let Some(r) = instrument_menu(ui) {
                reqs.push(Req::Instrument(note, r));
                ui.close();
            }
        });
        for n in &s.inserts {
            ui.label(egui::RichText::new(n).size(11.0));
        }
    });
    ui.horizontal(|ui| {
        let mut kt = s.sub.key_tracking;
        if ui.checkbox(&mut kt, "Key Tracking").changed() {
            reqs.push(Req::KeyTrack(note, kt));
        }
        ui.label("Polyphony");
        if ui.small_button("−").clicked() {
            reqs.push(Req::Poly(note, false));
        }
        ui.label(s.sub.poly.to_string());
        if ui.small_button("+").clicked() {
            reqs.push(Req::Poly(note, true));
        }
        if s.sub.chromatic_polyphonic() {
            ui.label(egui::RichText::new("plays chromatically and polyphonically").size(11.0).color(look::text_dim()));
        }
    });
    // Smart Controls: the instrument's main parameters
    let prefer: &[u32] = match s.instrument.as_str() {
        "Drum Synth" => &[lg_synth::drum_synth::SOUND, lg_synth::drum_synth::PITCH, lg_synth::drum_synth::DECAY, lg_synth::drum_synth::TONE, lg_synth::drum_synth::VOLUME],
        "Quick Sampler" | "Quick Sampler (Single Sample)" => &[lg_synth::quick::MODE, lg_synth::quick::ROOT, lg_synth::quick::TUNE, lg_synth::quick::CUTOFF, lg_synth::quick::RESO, lg_synth::quick::VOLUME],
        _ => &[],
    };
    let shown: Vec<&(lg_dsp::Param, f32)> = if prefer.is_empty() { snap.params.iter().filter(|(p, _)| !p.hidden).take(10).collect() } else { prefer.iter().filter_map(|id| snap.params.iter().find(|(p, _)| p.id == *id)).collect() };
    if shown.is_empty() {
        ui.label(egui::RichText::new("No controls for this instrument yet.").color(look::text_dim()));
    }
    egui::Grid::new("dmd-smart").num_columns(4).spacing(vec2(10.0, 6.0)).show(ui, |ui| {
        for (i, (p, v)) in shown.iter().enumerate() {
            ui.label(egui::RichText::new(p.name).size(11.0).color(look::text_dim()));
            if p.unit == lg_dsp::Unit::Menu {
                ui.menu_button_fit(p.choices.get(v.round() as usize).copied().unwrap_or(""), |ui| {
                    for (j, c) in p.choices.iter().enumerate() {
                        if ui.button(*c).clicked() {
                            reqs.push(Req::Param(note, p.id, j as f32));
                            ui.close();
                        }
                    }
                });
            } else {
                let mut x = *v;
                if ui.add(egui::Slider::new(&mut x, p.min..=p.max).show_value(true)).changed() {
                    reqs.push(Req::Param(note, p.id, x));
                }
            }
            if i % 2 == 1 {
                ui.end_row();
            }
        }
    });
}

/// The window's Browser panel: kit patches (after the kit name was clicked) or kit piece
/// patches (after a pad was).
pub fn browser_panel(ui: &mut egui::Ui, note: u8, kits: bool, snap: &Snap, reqs: &mut Vec<Req>) {
    ui.separator();
    ui.label(egui::RichText::new(if kits { "Browser: Kit Patches" } else { "Browser: Kit Piece Patches (click: this pad)" }).strong());
    let list = if kits { &snap.kits } else { &snap.pieces };
    egui::ScrollArea::vertical().id_salt("dmd-browser").max_height(130.0).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (n, src) in list {
                let tip = match src {
                    Source::File(_) => "Yours",
                    Source::Builtin(_) => "Premapped",
                };
                if ui.button(n).on_hover_text(tip).clicked() {
                    reqs.push(if kits { Req::Kit(src.clone()) } else { Req::Piece(note, src.clone()) });
                }
            }
        });
    });
}

/// The pad rect a pointer is over (while the window is open): for pad drops.
pub fn pad_at(app: &App, at: egui::Pos2) -> Option<(usize, u8)> {
    let r = app.plugin_window?;
    app.inst.dmd.stack.pad_rects.iter().find(|(_, rc)| rc.contains(at)).map(|(n, _)| (r, *n))
}

// ---------------------------------------------------------------------------------------------
// doing it

pub fn apply(app: &mut App, ctx: &egui::Context, main: usize, r: Req) {
    match r {
        Req::NewSub(n) => {
            app.checkpoint("New Drum Machine Designer Subtrack");
            let name = format!("Pad {}", dmd::note_name(n));
            if new_sub(app, main, n, &name).is_some() {
                app.inst.dmd.selected = n;
                done(app);
            }
        }
        Req::Rename(n, name) => {
            if let Some(j) = sub_at(app, main, n) {
                app.checkpoint("Rename Pad");
                if let Some(t) = app.project.as_mut().and_then(|p| p.tracks.get_mut(j)) {
                    t.name = name;
                }
                app.dirty = true;
            }
        }
        Req::Clear(n) => clear_pad(app, main, n),
        Req::Remove(n) => {
            if let Some(j) = sub_at(app, main, n) {
                app.checkpoint("Remove Pad Subtrack");
                if let Some(p) = app.project.as_mut() {
                    p.tracks.remove(j);
                }
                if j < app.programs.len() {
                    app.programs.remove(j);
                }
                crate::trackarea::sync(app);
                done(app);
            }
        }
        Req::Instrument(n, c) => {
            if let Some(j) = sub_at(app, main, n) {
                app.checkpoint("Assign Plug-in to Pad");
                set_instrument(app, j, c.as_deref());
                set_sub(app, j, |s| s.emptied = c.is_none());
                if let Some(h) = c.as_deref().and_then(|x| x.strip_prefix('\u{1}')) {
                    // (a hosted plug-in goes in the instrument slot)
                    crate::hosting::set_instrument(app, j, Some(h.to_string()));
                }
                apply_settings(app, j);
                done(app);
            }
        }
        Req::KeyTrack(n, on) => {
            if let Some(j) = sub_at(app, main, n) {
                app.checkpoint("Key Tracking");
                set_sub(app, j, |s| s.key_tracking = on);
                apply_settings(app, j);
                done(app);
            }
        }
        Req::Poly(n, up) => {
            if let Some(j) = sub_at(app, main, n) {
                app.checkpoint("Polyphony");
                set_sub(app, j, |s| s.poly = dmd::poly_step(s.poly, up));
                apply_settings(app, j);
                done(app);
            }
        }
        Req::StripByPad(on) => {
            app.checkpoint("Select Channel Strip by Pad");
            if let Some(d) = app.project.as_mut().and_then(|p| p.tracks.get_mut(main)).and_then(|t| t.extra.dmd.as_mut()) {
                d.select_by_pad = on;
            }
            app.dirty = true;
        }
        Req::SelectStrip(n) => {
            if let Some(j) = sub_at(app, main, n) {
                app.mix.selected = [j].into_iter().collect();
            }
        }
        Req::Param(n, id, v) => {
            if let Some(j) = sub_at(app, main, n) {
                instwin::checkpoint_once(app, ctx, j, "Pad Setting");
                instwin::set_params(app, j, &[(id, v)]);
            }
        }
        Req::Piece(n, src) => {
            if let Some(k) = load_piece(&src) {
                app.checkpoint("Load Kit Piece Patch");
                if apply_piece(app, main, n, &k).is_some() {
                    done(app);
                }
            }
        }
        Req::Kit(src) => {
            if let Some(k) = load_kit(&src) {
                app.checkpoint("Load Kit Patch");
                apply_kit(app, main, &k);
                done(app);
            }
        }
        Req::SavePiece(n, name) => {
            let (Some(j), name) = (sub_at(app, main, n), name) else { return };
            let Some(k) = piece_of(app, j) else { return };
            // (the Save dialog starts in User Kit Piece Patches)
            let dir = user_dir(PIECE_DIR);
            let _ = std::fs::create_dir_all(&dir);
            let pick = kn_ui::files::FileDialog::new().set_title("Save Kit Piece Patch").set_directory(&dir).set_file_name(format!("{}.{PIECE_EXT}", safe(&name))).save_file();
            if let Some(path) = pick {
                match write(&path, &k.to_text()) {
                    Ok(()) => app.tell(format!("Saved the kit piece patch “{}”", stem(&path))),
                    Err(e) => app.tell(format!("Couldn't save the kit piece patch: {e}")),
                }
            }
        }
        Req::SaveKit(name) => {
            let k = kit_of(app, main);
            let dir = user_dir(KIT_DIR);
            let _ = std::fs::create_dir_all(&dir);
            let pick = kn_ui::files::FileDialog::new().set_title("Save Kit Patch").set_directory(&dir).set_file_name(format!("{}.{KIT_EXT}", safe(&name))).save_file();
            if let Some(path) = pick {
                match write(&path, &k.to_text()) {
                    Ok(()) => app.tell(format!("Saved the kit patch “{}”", stem(&path))),
                    Err(e) => app.tell(format!("Couldn't save the kit patch: {e}")),
                }
            }
        }
        Req::ReplaceDialog(n) => {
            if let Some(p) = kn_ui::files::FileDialog::new().set_title("Replace Sample").add_filter("Audio", &["wav", "aif", "aiff", "caf", "flac", "WAV", "AIF", "AIFF"]).pick_file() {
                apply(app, ctx, main, Req::Replace(n, p));
            }
        }
        Req::Replace(n, file) => {
            app.checkpoint("Replace Sample");
            let name = stem(&file);
            if sample_sub(app, main, n, &name, &file).is_some() {
                done(app);
            }
        }
        Req::DropRegions(n) => {
            let sel = app.region_selection();
            drop_regions(app, main, n, &sel);
        }
        Req::Separate => {
            separate_selected(app);
        }
        Req::Icon(n, icon) => {
            if let Some(j) = sub_at(app, main, n) {
                app.checkpoint("Assign Track Icon");
                set_icon(app, j, &icon);
                app.dirty = true;
            }
        }
        Req::Browser(on) => app.show_browser = on,
    }
}

/// Clear Pad on a pad with a subtrack: the subtrack stays, emptied (no sound, no +).
pub fn clear_pad(app: &mut App, main: usize, n: u8) {
    if let Some(j) = sub_at(app, main, n) {
        app.checkpoint("Clear Pad");
        set_instrument(app, j, None);
        set_sub(app, j, |s| s.emptied = true);
        set_icon(app, j, "");
        done(app);
    }
}

/// After a change: the engine has the new subtracks.
fn done(app: &mut App) {
    app.dirty = true;
    app.after_edit();
}

// ---------------------------------------------------------------------------------------------
// regions

/// Renders one region (MIDI, Step Sequencer or audio) offline into a file.
fn render_region(app: &mut App, t: usize, r: usize) -> Option<(PathBuf, f64, String)> {
    let reg = app.project.as_ref()?.tracks.get(t)?.regions.get(r)?.clone();
    let what = crate::freeze::What { tracks: vec![t], only: vec![(t, reg.start, reg.start + reg.length)], from: reg.start, to: reg.start + reg.length, bypass_fx: false, fader: false, tail_secs: 1.0, until_silent: false, multi: Default::default() };
    let samples = crate::freeze::job(app, &what).run();
    if samples.is_empty() {
        return None;
    }
    let name = if reg.name.trim().is_empty() { "Region".to_string() } else { reg.name.clone() };
    let (path, secs) = crate::freeze::write_bounce(app, &name, &samples)?;
    Some((path, secs, name))
}

/// Regions dropped on a pad (`note`) or on the DMD main track's header (None): each is bounced
/// offline and resampled into a new Quick Sampler subtrack (on the pad when given, else the
/// lowest unassigned one). A pad that has a subtrack keeps it and gets the new sample.
pub fn drop_regions(app: &mut App, main: usize, note: Option<u8>, regions: &[(usize, usize)]) -> usize {
    let regions: Vec<(usize, usize)> = regions.iter().copied().filter(|&(t, _)| main_track(app, t) != Some(main) || tracks(app)[t].extra.dmd_sub.is_some()).collect();
    if regions.is_empty() {
        return 0;
    }
    app.checkpoint("Resample Regions into Drum Machine Designer");
    let mut made = 0;
    let mut first = note;
    for (t, r) in regions {
        let Some((path, _, name)) = render_region(app, t, r) else { continue };
        let n = match first.take() {
            Some(n) => n,
            None => match dmd::free_note(tracks(app), main) {
                Some(n) => n,
                None => break,
            },
        };
        if sample_sub(app, main, n, &name, &path).is_some() {
            made += 1;
        }
    }
    if made == 0 {
        app.tell("Couldn't resample the region");
    } else {
        done(app);
        app.tell(format!("Resampled {made} region(s) into Quick Sampler subtrack(s)"));
    }
    made
}

/// Edit ▸ Separate MIDI Events ▸ By Note Pitch on a DMD main track's region: one region per
/// pitch goes onto the subtrack of the pad with that note (new subtracks where a pad has none)
/// and the main region goes. True when the selection was a DMD main-track region.
pub fn separate_selected(app: &mut App) -> bool {
    let sel = app.region_selection();
    let Some(&(main, _)) = sel.first() else { return false };
    if tracks(app).get(main).is_none_or(|t| t.extra.dmd.is_none()) {
        return false;
    }
    let mut regs: Vec<usize> = sel.iter().filter(|(t, _)| *t == main).map(|(_, r)| *r).collect();
    regs.sort_unstable();
    regs.dedup();
    app.checkpoint("Separate by Note Pitch");
    let mut made = 0;
    for &ri in regs.iter().rev() {
        let Some(reg) = tracks(app).get(main).and_then(|t| t.regions.get(ri)).cloned() else { continue };
        if reg.audio.is_some() {
            continue;
        }
        for (pitch, sub_region) in dmd::separate_by_pitch(&reg) {
            let idx = match sub_at(app, main, pitch) {
                Some(j) => j,
                None => {
                    if !(FIRST_PAD..FIRST_PAD + dmd::PADS as u8).contains(&pitch) {
                        // (a pitch no pad has: stays on the main track)
                        continue;
                    }
                    match new_sub(app, main, pitch, &format!("Pad {}", dmd::note_name(pitch))) {
                        Some(j) => j,
                        None => continue,
                    }
                }
            };
            if let Some(t) = app.project.as_mut().and_then(|p| p.tracks.get_mut(idx)) {
                t.regions.push(sub_region);
                made += 1;
            }
        }
    }
    // (the main regions whose notes all went: removed)
    if made > 0 {
        let Some(p) = app.project.as_mut() else { return true };
        for &ri in regs.iter().rev() {
            if let Some(r) = p.tracks[main].regions.get_mut(ri) {
                r.notes.retain(|n| !(FIRST_PAD..FIRST_PAD + dmd::PADS as u8).contains(&n.pitch));
                if r.notes.is_empty() && r.audio.is_none() {
                    p.tracks[main].regions.remove(ri);
                }
            }
        }
        app.selected_region = None;
        app.selected_regions.clear();
        done(app);
        app.tell(format!("Separated by note pitch: {made} subtrack region(s)"));
    } else {
        app.tell("No note of the region belongs to a pad");
    }
    true
}

// ---------------------------------------------------------------------------------------------
// headers and icons

/// A double-click on a track icon: a DMD main track or subtrack opens the Drum Machine
/// Designer window. True when it did.
pub fn icon_double_click(app: &mut App, i: usize) -> bool {
    let Some(m) = main_track(app, i) else { return false };
    app.selected_track = Some(i);
    app.plugin_window = Some(m);
    if let Some(n) = tracks(app).get(i).and_then(|t| t.extra.dmd_sub.as_ref()).map(|s| s.note) {
        app.inst.dmd.selected = n;
        app.inst.dmd.page = (n.saturating_sub(FIRST_PAD) as usize) / 16;
    }
    true
}

fn header_over(app: &App, at: egui::Pos2) -> Option<usize> {
    let lanes = app.br.lanes;
    if !(at.x < lanes.min.x && at.x >= lanes.min.x - app.header_w && at.y >= lanes.min.y && at.y < lanes.max.y) {
        return None;
    }
    let rows = crate::trackarea::rows(app);
    Some(crate::trackarea::row_at(&rows, at.y - lanes.min.y + app.scroll_y)?.t)
}

/// A Browser drag of audio files over a DMD subtrack's header: the Replace Sample dialog, and
/// the drop on it. True when the drag is over such a header (the caller then skips its drop).
#[allow(dead_code)]
pub fn header_drag(app: &mut App, ctx: &egui::Context, items: &[crate::browser::DragItem], pos: Option<egui::Pos2>, released: bool) -> bool {
    let Some(at) = pos else { return false };
    let files: Vec<PathBuf> = items
        .iter()
        .filter_map(|i| match i {
            crate::browser::DragItem::Item(it) => it.path.clone(),
            crate::browser::DragItem::File(f, _) => Some(f.clone()),
        })
        .filter(|p| sl::is_audio(p))
        .collect();
    let Some(t) = header_over(app, at).filter(|_| !files.is_empty()) else { return false };
    let Some(note) = tracks(app).get(t).and_then(|x| x.extra.dmd_sub.as_ref()).map(|s| s.note) else { return false };
    let Some(main) = main_track(app, t) else { return false };
    let a = pos2(app.br.lanes.min.x - app.header_w + 20.0, at.y - 20.0);
    let r = Rect::from_min_size(a, vec2(220.0, 76.0));
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("dmd-replace")));
    p.rect_filled(r, 10.0, look::pane_bg());
    p.rect_stroke(r, 10.0, Stroke::new(1.0, look::line()), egui::StrokeKind::Inside);
    p.text(a + vec2(12.0, 10.0), Align2::LEFT_TOP, "Replace Sample", look::semibold(12.0), look::text());
    let zone = Rect::from_min_size(a + vec2(10.0, 30.0), vec2(200.0, 36.0));
    let on = zone.contains(at);
    p.rect_filled(zone, 8.0, if on { look::accent() } else { look::group_bg() });
    p.text(zone.center(), Align2::CENTER_CENTER, stem(&files[0]), look::regular(11.0), if on { Color32::WHITE } else { look::text() });
    if released && on {
        apply(app, ctx, main, Req::Replace(note, files[0].clone()));
    }
    true
}

/// Each frame: a region dragged onto a DMD pad or header is bounced and resampled into a new
/// Quick Sampler subtrack (the region itself goes back where it was).
pub fn frame(app: &mut App, ctx: &egui::Context) {
    let drag = match &app.drag {
        Some(crate::app::Drag::Region { track, region, start, .. }) => Some((*track, *region, *start)),
        _ => None,
    };
    let pos = ctx.input(|i| i.pointer.latest_pos());
    match (drag, app.inst.dmd.stack.region_drag) {
        (Some(d), _) => {
            let over = pos.and_then(|q| {
                if let Some((m, n)) = pad_at(app, q) {
                    return Some(Over::Pad(m, n));
                }
                let t = header_over(app, q)?;
                let m = main_track(app, t)?;
                Some(if t == m { Over::MainHeader(m) } else { Over::SubHeader(t) })
            });
            let st = &mut app.inst.dmd.stack;
            st.region_drag = Some(d);
            st.over = over;
            if over.is_some() {
                ctx.set_cursor_icon(egui::CursorIcon::Copy);
            }
        }
        (None, Some((t, r, start))) => {
            let st = &mut app.inst.dmd.stack;
            st.region_drag = None;
            let Some(over) = st.over.take() else { return };
            // the region moved with the drag: back
            if let Some(reg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)).and_then(|x| x.regions.get_mut(r)) {
                reg.start = start;
            }
            let mut sel = app.region_selection();
            if !sel.contains(&(t, r)) {
                sel.push((t, r));
            }
            match over {
                Over::Pad(m, n) => {
                    drop_regions(app, m, Some(n), &sel);
                }
                Over::MainHeader(m) => {
                    drop_regions(app, m, None, &sel);
                }
                Over::SubHeader(s) => {
                    let note = tracks(app).get(s).and_then(|x| x.extra.dmd_sub.as_ref()).map(|x| x.note);
                    if let (Some(m), Some(n)) = (main_track(app, s), note) {
                        drop_regions(app, m, Some(n), &sel);
                    }
                }
            }
        }
        (None, None) => {}
    }
}

// ---------------------------------------------------------------------------------------------
// the project file

pub fn sidecar_lines(app: &App) -> String {
    dmd::sidecar_lines(tracks(app))
}

/// One "dmd" sidecar line's rest (track index, "main|sub<TAB>…").
pub fn apply_line(app: &mut App, index: &str, rest: &str) -> bool {
    app.project.as_mut().is_some_and(|p| dmd::apply_line(&mut p.tracks, index, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(notes: Vec<(u32, u32, u8, u8)>) -> PlayTrack {
        PlayTrack { channel: 0, program: 0, notes, audio: Vec::new(), volume: 1.0, pan: 0.0, mute: false, solo: false, eq: None, instrument: None, instrument_floats: Vec::new(), instrument_state: None, inserts: Vec::new(), sends: Vec::new(), auto_volume: Vec::new(), auto_pan: Vec::new() }
    }

    fn kit_app() -> (App, usize) {
        let mut a = crate::tm::test_app();
        let p = a.project.as_mut().unwrap();
        p.tracks.push(Track::new("Kit", TrackKind::Instrument));
        a.programs.push(0);
        crate::trackarea::sync(&mut a);
        let m = a.project.as_ref().unwrap().tracks.len() - 1;
        a.instrument_choice.insert(m, "Drum Machine Designer".into());
        on_insert(&mut a, m);
        (a, m)
    }

    #[test]
    fn dmd_is_a_summing_stack_with_pad_subtracks() {
        let (mut a, m) = kit_app();
        let t = &a.project.as_ref().unwrap().tracks[m];
        assert_eq!(t.extra.stack.map(|s| s.kind), Some(StackKind::Summing));
        let k = new_sub(&mut a, m, 36, "Kick").unwrap();
        let s = new_sub(&mut a, m, 38, "Snare").unwrap();
        assert_eq!(a.project.as_ref().unwrap().tracks[k].extra.depth, a.project.as_ref().unwrap().tracks[m].extra.depth + 1);
        assert_eq!(main_track(&a, s), Some(m));
        // each subtrack has its own instrument (an empty Quick Sampler at first)
        assert_eq!(a.instrument_choice.get(&k).map(String::as_str), Some("Quick Sampler"));
        // no second subtrack on a pad
        assert!(new_sub(&mut a, m, 36, "again").is_none());
        // a kit piece patch exchanges the pad's piece: a Drum Synth sound
        let piece = builtin_pieces().into_iter().find(|p| p.name == "Round Kick").unwrap();
        assert_eq!(apply_piece(&mut a, m, 36, &piece), Some(k));
        assert_eq!(a.instrument_choice.get(&k).map(String::as_str), Some("Drum Synth"));
        assert_eq!(a.project.as_ref().unwrap().tracks[k].name, "Round Kick");
        // notes: main track to subtracks; a subtrack plays unaltered
        let (kk, ss) = (k, s);
        assert_eq!(live_route(&a, m, 36), vec![(kk, 60)]);
        assert_eq!(live_route(&a, m, 38), vec![(ss, 60)]);
        assert_eq!(live_route(&a, m, 50), vec![(m, 50)]);
        assert_eq!(live_route(&a, kk, 36), vec![(kk, 36)]);
        let n = a.project.as_ref().unwrap().tracks.len();
        let mut play: Vec<PlayTrack> = (0..n).map(|_| pt(Vec::new())).collect();
        play[m].notes = vec![(0, 10, 36, 100), (10, 20, 38, 90), (20, 30, 50, 80)];
        engine_tracks(&a, &mut play);
        assert_eq!(play[m].notes, vec![(20, 30, 50, 80)]);
        assert_eq!(play[kk].notes, vec![(0, 10, 60, 100)]);
        assert_eq!(play[ss].notes, vec![(10, 20, 60, 90)]);
    }

    #[test]
    fn clear_pad_keeps_the_subtrack_and_stack_saves() {
        let (mut a, m) = kit_app();
        let k = new_sub(&mut a, m, 36, "Kick").unwrap();
        set_icon(&mut a, k, "Claps");
        set_sub(&mut a, k, |s| {
            s.key_tracking = true;
            s.poly = 4;
        });
        assert!(a.project.as_ref().unwrap().tracks[k].extra.dmd_sub.as_ref().unwrap().chromatic_polyphonic());
        // the track's icon follows the pad's
        assert_eq!(a.project.as_ref().unwrap().tracks[k].extra.set.icon.as_deref(), Some("Claps"));
        clear_pad(&mut a, m, 36);
        let k = sub_at(&a, m, 36).expect("the subtrack stays");
        assert!(a.project.as_ref().unwrap().tracks[k].extra.dmd_sub.as_ref().unwrap().emptied);
        // saved and read back
        let text = sidecar_lines(&a);
        let (mi, ki) = (m, k);
        for t in a.project.as_mut().unwrap().tracks.iter_mut() {
            t.extra.dmd = None;
            t.extra.dmd_sub = None;
        }
        for l in text.lines() {
            let mut it = l.splitn(3, '\t');
            it.next();
            let (x, y) = (it.next().unwrap(), it.next().unwrap());
            assert!(apply_line(&mut a, x, y));
        }
        assert!(a.project.as_ref().unwrap().tracks[mi].extra.dmd.is_some());
        assert_eq!(a.project.as_ref().unwrap().tracks[ki].extra.dmd_sub.as_ref().unwrap().poly, 4);
    }

    #[test]
    fn kit_patch_stores_main_and_all_subtracks() {
        let (mut a, m) = kit_app();
        let kit = builtin_kits().remove(0);
        apply_kit(&mut a, m, &kit);
        let t = &a.project.as_ref().unwrap().tracks;
        assert_eq!(dmd::subs(t, m).len(), kit.pieces.len());
        let back = kit_of(&a, m);
        assert_eq!(back.pieces.len(), kit.pieces.len());
        assert_eq!(back.name, kit.name);
        // loading another kit replaces the subtracks
        apply_kit(&mut a, m, &builtin_kits().remove(1));
        assert_eq!(dmd::subs(&a.project.as_ref().unwrap().tracks, m).len(), builtin_kits()[1].pieces.len());
    }

    #[test]
    fn separate_by_pitch_fills_subtracks() {
        let (mut a, m) = kit_app();
        let n = |p, pos| lg_core::events::Note { channel: 0, pitch: p, velocity: 100, pos, len: 100, muted: false };
        a.project.as_mut().unwrap().tracks[m].regions.push(lg_core::Region { name: "Beat".into(), start: 0, length: 1920, notes: vec![n(36, 0), n(38, 480), n(36, 960)], audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        a.selected_region = Some((m, 0));
        assert!(separate_selected(&mut a));
        let t = &a.project.as_ref().unwrap().tracks;
        assert!(t[m].regions.is_empty());
        let k = sub_at(&a, m, 36).unwrap();
        let s = sub_at(&a, m, 38).unwrap();
        assert_eq!(t[k].regions[0].notes.len(), 2);
        assert_eq!(t[s].regions[0].notes.len(), 1);
    }

    #[test]
    fn premapped_kits_and_pieces() {
        let pieces = builtin_pieces();
        assert!(pieces.len() >= 15);
        assert!(pieces.iter().all(|p| p.instrument == "Drum Synth"));
        let kits = builtin_kits();
        assert_eq!(kits.len(), KITS.len());
        for k in &kits {
            assert!(k.pieces.len() >= 5, "{} has {}", k.name, k.pieces.len());
            // every pad of a kit is a distinct note
            let mut n: Vec<u8> = k.pieces.iter().map(|x| x.0).collect();
            n.sort();
            n.dedup();
            assert_eq!(n.len(), k.pieces.len());
        }
        assert_eq!(KitPatch::from_text(&kits[0].to_text()), Some(kits[0].clone()));
    }

    #[test]
    fn saved_pieces_default_to_user_kit_piece_folder() {
        assert!(piece_path("Kick").to_string_lossy().contains("User Kit Piece Patches"));
        assert!(kit_path("My Kit").to_string_lossy().contains("User Kit Patches"));
        assert_eq!(safe("a/b"), "a-b");
    }
}
