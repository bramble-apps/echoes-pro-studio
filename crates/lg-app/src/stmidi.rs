//! Smart Tempo on MIDI regions (lg_core::miditempo), as Logic's: with a MIDI region selected,
//! the editor's third tab is the Smart Tempo Editor. It is the audio one (audioedit.rs
//! tempo_editor, smarttempo.rs, sthints.rs) with the region's notes in its main display and
//! overview instead of a waveform: Analyze finds the tempo, beats, downbeat and meter from the
//! notes' onsets (their original positions, so Analyze Tempo again works from the first
//! recording / analysis), then the beat markers can be moved, the downbeat set, the tempo
//! doubled, halved, typed or tapped, Constant / Variable chosen, and Apply Region Tempo to
//! Project Tempo makes the project follow it (the notes keep their time).
//!
//! The analysis lives in the region (RegionExt.midi_tempo, Studio's region sidecar; Logic
//! keeps MIDI regions' analysis in the project): beats in ticks from the region's start, so
//! they follow the project tempo as MIDI does. The editor works on a copy of it as a beat map
//! in seconds from the region's start under a key of its own (`key`) in the Smart Tempo
//! state; `sync` writes edits back (one undo step each, the app's Undo) and reads the region's
//! again after Undo / Redo or a tempo change.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use egui::{pos2, vec2, Align2, Rect, Stroke};
use lg_audio::tempo::BeatMap;
use lg_core::miditempo::{self, MidiTempo};

use crate::app::App;
use crate::look;

/// (The command names are the Smart Tempo Editor's, listed in audioedit.rs.)
pub const COMMANDS: &[&str] = &["Show/Hide Smart Tempo Editor", "Show Smart Tempo Editor"];

/// The pass the MIDI Smart Tempo Editor was last drawn in.
/// The pass the Smart Tempo tab was last drawn in, plus one (0: not drawn yet).
static SHOWN: AtomicU64 = AtomicU64::new(0);

/// The editor's key for region (`t`, `r`) in the Smart Tempo state (never a file on disk).
pub fn key(t: usize, r: usize) -> PathBuf {
    PathBuf::from(format!("\u{1}midi-region\u{1}{t}\u{1}{r}"))
}

pub fn is_key(p: &Path) -> bool {
    p.as_os_str().as_encoded_bytes().first() == Some(&1)
}

pub fn of_key(p: &Path) -> Option<(usize, usize)> {
    let s = p.to_str()?.strip_prefix("\u{1}midi-region\u{1}")?;
    let (t, r) = s.split_once('\u{1}')?;
    Some((t.parse().ok()?, r.parse().ok()?))
}

/// The selected region when it is a MIDI region.
fn midi_region(app: &App) -> Option<(usize, usize)> {
    let (t, r) = app.selected_region?;
    let tr = app.project.as_ref()?.tracks.get(t)?;
    let rg = tr.regions.get(r)?;
    (rg.audio.is_none() && tr.kind != lg_core::TrackKind::Audio).then_some((t, r))
}

/// The MIDI Smart Tempo Editor is on screen (drawn this pass or the last).
pub fn active(app: &App) -> bool {
    // (only while the tab is on screen: drawn this pass or the last. Before it had ever been
    // drawn this counted as showing, and its ←/→ took the Piano Roll's arrow keys; issue 3)
    let shown = SHOWN.load(Ordering::Relaxed);
    let Some(now) = app.audio_edit.ctx.as_ref().map(|c| c.cumulative_pass_nr()) else { return false };
    midi_region(app).is_some() && shown != 0 && shown + 1 >= now
}

// ---------------------------------------------------------------------------------------------
// time: seconds from the region's start, ticks from the region's start

fn start_sec(app: &App, t: usize, r: usize) -> Option<(u32, f64)> {
    let rg = app.project.as_ref()?.tracks.get(t)?.regions.get(r)?;
    Some((rg.start, app.seconds_at(rg.start as f64)))
}

fn sec_of(app: &App, start: u32, s0: f64, tick: f64) -> f64 {
    app.seconds_at(start as f64 + tick) - s0
}

fn tick_of(app: &App, start: u32, s0: f64, sec: f64) -> f64 {
    crate::smarttempo::tick_at(app, s0 + sec) - start as f64
}

/// The region's length in seconds (the editor's "file").
pub fn seconds(app: &App, t: usize, r: usize) -> Option<f64> {
    let rg = app.project.as_ref()?.tracks.get(t)?.regions.get(r)?;
    Some(app.seconds_at((rg.start + rg.length) as f64) - app.seconds_at(rg.start as f64))
}

/// A key's length in seconds (audioedit::loaded_seconds for the editor's MIDI keys).
pub fn key_seconds(app: &App, p: &Path) -> Option<f64> {
    let (t, r) = of_key(p)?;
    seconds(app, t, r)
}

/// The notes as the editor draws them: (seconds from the region's start, length in seconds,
/// pitch, velocity).
pub fn notes(app: &App, t: usize, r: usize) -> Vec<(f64, f64, u8, u8)> {
    let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)) else { return Vec::new() };
    let s0 = app.seconds_at(rg.start as f64);
    rg.notes.iter().map(|n| {
        let a = app.seconds_at(n.pos as f64) - s0;
        let b = app.seconds_at((n.pos + n.len.max(1)) as f64) - s0;
        (a, (b - a).max(0.0), n.pitch, n.velocity)
    }).collect()
}

/// The notes' onsets (seconds from the region's start): the editor's transients.
pub fn onsets(app: &App, t: usize, r: usize) -> Vec<f64> {
    let mut v: Vec<f64> = notes(app, t, r).into_iter().map(|n| n.0).collect();
    v.sort_by(|a, b| a.total_cmp(b));
    v.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    v
}

// ---------------------------------------------------------------------------------------------
// the analysis

/// Smart Tempo's analysis of a performance's onsets (seconds, velocity) over `len` seconds:
/// the tempo they are played at, the beat grid that fits them (Variable: each beat on the
/// onset nearest it), and the meter and downbeat from the beats' accents.
pub fn beat_map(onsets: &[(f64, u8)], len: f64, variable: bool) -> BeatMap {
    let secs: Vec<f64> = onsets.iter().map(|o| o.0).collect();
    let bpm = miditempo::estimate(&secs).unwrap_or(120.0);
    let period = 60.0 / bpm;
    let ph = if onsets.len() >= 4 { miditempo::phase(onsets, bpm) } else { secs.first().copied().unwrap_or(0.0).rem_euclid(period) };
    let mut map = BeatMap::constant(bpm, ph, len.max(ph + period), 4);
    if variable {
        let mut sorted = secs.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let mut prev = f64::MIN;
        for b in map.beats.iter_mut() {
            let k = sorted.partition_point(|&x| x < *b);
            let near = [k.checked_sub(1), Some(k)].into_iter().flatten().filter_map(|j| sorted.get(j)).min_by(|x, y| (*x - *b).abs().total_cmp(&(*y - *b).abs()));
            if let Some(&o) = near.filter(|o| (*o - *b).abs() < 0.2 * period && **o > prev + 0.3 * period) {
                *b = o;
            }
            prev = *b;
        }
    }
    let accents: Vec<f64> = map.beats.iter().map(|&b| onsets.iter().filter(|o| (o.0 - b).abs() < 0.12 * period).map(|o| o.1 as f64).sum()).collect();
    let (m, phase) = lg_audio::tempo::meter(&accents);
    map.beats_per_bar = m;
    map.downbeat = phase;
    // (a few notes only: the downbeat on the first one, Logic's default grid)
    if onsets.len() < 4 {
        if let Some(k) = secs.iter().copied().reduce(f64::min).and_then(|f| map.nearest_beat(f)) {
            map.downbeat = k;
        }
    }
    map.variable = variable;
    map
}

/// The region's analysis as the editor's beat map (seconds from the region's start).
fn to_map(app: &App, t: usize, r: usize, m: &MidiTempo) -> Option<BeatMap> {
    let (start, s0) = start_sec(app, t, r)?;
    let sig = m.signature();
    let beats: Vec<f64> = m.beats.iter().map(|&b| sec_of(app, start, s0, b)).collect();
    Some(BeatMap { downbeat: m.downbeat.min(beats.len().saturating_sub(1)), beats, beats_per_bar: sig.0, beat_unit: sig.1, variable: m.variable, hints: Default::default() })
}

/// The editor's beat map written into the region's analysis.
fn from_map(app: &App, t: usize, r: usize, map: &BeatMap, base: &MidiTempo) -> MidiTempo {
    let Some((start, s0)) = start_sec(app, t, r) else { return base.clone() };
    let beats: Vec<f64> = map.beats.iter().map(|&s| tick_of(app, start, s0, s)).collect();
    MidiTempo { bpm: if map.beats.len() >= 2 { map.tempo() } else { base.bpm }, beats, downbeat: map.downbeat, sig: (map.beats_per_bar, map.beat_unit), variable: map.variable, ..base.clone() }
}

/// The onsets of the analysis: the notes' original positions (from the first recording or
/// analysis) with their velocities.
fn performance(app: &App, t: usize, r: usize, m: &MidiTempo) -> Vec<(f64, u8)> {
    let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)) else { return Vec::new() };
    let (start, s0) = (rg.start, app.seconds_at(rg.start as f64));
    let vel = miditempo::onsets(&rg.notes, start, m);
    m.original.iter().zip(vel).map(|(&o, (_, v))| (sec_of(app, start, s0, o as f64), v)).collect()
}

/// What `sync` saw last for a key: the region's analysis, the editor's (as written back), and
/// the tempo and region start they were converted under.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Seen {
    ext: Option<MidiTempo>,
    cur: Option<MidiTempo>,
    clock: (u32, f64, Vec<(u32, f64)>),
}

fn clock(app: &App, t: usize, r: usize) -> (u32, f64, Vec<(u32, f64)>) {
    let p = app.project.as_ref();
    let start = p.and_then(|p| p.tracks.get(t)?.regions.get(r)).map_or(0, |rg| rg.start);
    p.map_or((start, 120.0, Vec::new()), |p| (start, p.tempo, p.tempo_map.clone()))
}

fn ext(app: &App, t: usize, r: usize) -> Option<MidiTempo> {
    app.project.as_ref()?.tracks.get(t)?.regions.get(r)?.ext.midi_tempo.clone()
}

fn set_ext(app: &mut App, t: usize, r: usize, m: Option<MidiTempo>) {
    if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
        rg.ext.midi_tempo = m;
    }
    app.dirty = true;
}

/// The region's analysis (re)loaded into the editor.
fn load(app: &mut App, t: usize, r: usize, m: &MidiTempo) {
    let k = key(t, r);
    let mut m = m.clone();
    // (an analysis made before the editor's fields: its beats now, as part of it)
    if m.beats.is_empty() {
        let len = seconds(app, t, r).unwrap_or(0.0);
        let map = beat_map(&performance(app, t, r, &m), len, m.variable);
        m = from_map(app, t, r, &map, &m);
        set_ext(app, t, r, Some(m.clone()));
    }
    let Some(map) = to_map(app, t, r, &m) else { return };
    let len = seconds(app, t, r).unwrap_or(0.0);
    let original = beat_map(&performance(app, t, r, &m), len, m.variable);
    let cur = from_map(app, t, r, &map, &m);
    let keep_hints = app.audio_edit.st.maps.get(&k).map(|a| a.map.hints.clone()).unwrap_or_default();
    let map = BeatMap { hints: keep_hints, ..map };
    app.audio_edit.st.maps.insert(k.clone(), crate::smarttempo::Analysis { map, original, undo: Vec::new(), redo: Vec::new() });
    let c = clock(app, t, r);
    app.audio_edit.st.midi_seen.insert(k, Seen { ext: Some(m), cur: Some(cur), clock: c });
}

/// Each frame of the editor (and before its commands): the editor's edits go into the region
/// (one undo step each; not while `dragging`), and the region's analysis comes back into the
/// editor after Undo / Redo, Analyze, or a tempo change or move.
pub fn sync(app: &mut App, t: usize, r: usize, dragging: bool) {
    let k = key(t, r);
    let now_ext = ext(app, t, r);
    let seen = app.audio_edit.st.midi_seen.get(&k).cloned().unwrap_or_default();
    let Some(m) = now_ext else {
        app.audio_edit.st.maps.remove(&k);
        app.audio_edit.st.midi_seen.remove(&k);
        return;
    };
    let c = clock(app, t, r);
    let loaded = app.audio_edit.st.maps.contains_key(&k);
    if !loaded || seen.ext.as_ref() != Some(&m) || seen.clock != c {
        load(app, t, r, &m);
        return;
    }
    if dragging {
        return;
    }
    let Some(map) = app.audio_edit.st.maps.get(&k).map(|a| a.map.clone()) else { return };
    let cur = from_map(app, t, r, &map, &m);
    if seen.cur.as_ref() != Some(&cur) {
        app.checkpoint("Smart Tempo Editor");
        set_ext(app, t, r, Some(cur.clone()));
        app.audio_edit.st.midi_seen.insert(k, Seen { ext: Some(cur.clone()), cur: Some(cur), clock: c });
    }
}

/// The editor's beat map written into the region now (no undo step of its own: after an edit
/// that made one, e.g. Apply Region Tempo to Project Tempo).
fn store_now(app: &mut App, t: usize, r: usize) {
    let k = key(t, r);
    let (Some(m), Some(map)) = (ext(app, t, r), app.audio_edit.st.maps.get(&k).map(|a| a.map.clone())) else { return };
    let cur = from_map(app, t, r, &map, &m);
    set_ext(app, t, r, Some(cur.clone()));
    let c = clock(app, t, r);
    app.audio_edit.st.midi_seen.insert(k, Seen { ext: Some(cur.clone()), cur: Some(cur), clock: c });
}

/// Analyze Tempo on MIDI region (`t`, `r`) (one undo step): from the notes' original
/// positions when it was analysed before, Constant or Variable as it was.
pub fn analyze(app: &mut App, t: usize, r: usize) -> bool {
    let k = key(t, r);
    let Some(p) = app.project.as_ref() else { return false };
    let Some(rg) = p.tracks.get(t).and_then(|x| x.regions.get(r)) else { return false };
    if rg.notes.is_empty() {
        app.tell("Smart Tempo found no tempo in this region");
        return true;
    }
    let bpm_now = p.tempo_at(rg.start);
    let prior = rg.ext.midi_tempo.clone();
    let variable = app.audio_edit.st.maps.get(&k).map_or(prior.as_ref().is_some_and(|m| m.variable), |a| a.map.variable);
    // (too few notes for a tempo: Logic's default grid, 120 BPM in 4/4 from the first note, as
    // for audio with no rhythm in it)
    let mut m = miditempo::analyze(&rg.notes, rg.start, bpm_now, prior.as_ref()).unwrap_or_else(|| {
        let mut o: Vec<u32> = prior.as_ref().filter(|m| !m.original.is_empty()).map_or_else(|| rg.notes.iter().map(|n| n.pos.saturating_sub(rg.start)).collect(), |m| m.original.clone());
        o.sort_unstable();
        o.dedup();
        MidiTempo { bpm: 120.0, original: o, rec_bpm: bpm_now, ..Default::default() }
    });
    m.variable = variable;
    let len = seconds(app, t, r).unwrap_or(0.0);
    let map = beat_map(&performance(app, t, r, &m), len, variable);
    let m = from_map(app, t, r, &map, &m);
    app.checkpoint("Analyze Tempo");
    set_ext(app, t, r, Some(m.clone()));
    app.audio_edit.st.maps.remove(&k);
    load(app, t, r, &m);
    app.audio_edit.st.selected = None;
    app.audio_edit.st.range = None;
    true
}

/// After Apply Region Tempo to Project Tempo moved the region (`rt`: where it was) under the
/// new tempo: its notes, events and original positions keep their time, its beats too.
pub fn after_apply(app: &mut App, rt: &crate::smarttempo::RegionTime, old: &(f64, Vec<(u32, f64)>)) {
    let (t, r) = (rt.track, rt.region);
    let Some((new_start, new_s0)) = start_sec(app, t, r) else { return };
    let old_secs = |tick: f64| crate::smarttempo::secs_at_tempo(old.0, &old.1, tick) - rt.start_sec;
    let new_tick = |app: &App, s: f64| crate::smarttempo::tick_at(app, new_s0 + s).round().max(0.0);
    let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).cloned() else { return };
    let mut notes = rg.notes.clone();
    for n in &mut notes {
        let a = old_secs(n.pos as f64);
        let b = old_secs((n.pos + n.len) as f64);
        let pa = new_tick(app, a);
        n.pos = pa as u32;
        n.len = (new_tick(app, b) - pa).max(1.0) as u32;
    }
    let old_start = rt.start_tick as f64;
    let rel = |app: &App, x: f64| (new_tick(app, old_secs(old_start + x)) - new_start as f64).max(0.0);
    let events: Vec<lg_core::events::Control> = rg.ext.events.iter().map(|e| lg_core::events::Control { pos: rel(app, e.pos as f64) as u32, ..*e }).collect();
    let mut mt = rg.ext.midi_tempo.clone();
    if let Some(m) = mt.as_mut() {
        m.original = m.original.iter().map(|&o| rel(app, o as f64) as u32).collect();
        m.rec_bpm = 0.0;
    }
    if let Some(g) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
        g.notes = notes;
        g.ext.events = events;
        g.ext.midi_tempo = mt;
    }
    store_now(app, t, r);
    app.load_engine();
}

/// Trim Region To Selection on a MIDI region: the region spans `s..e` (seconds from its start);
/// its beats and original positions stay on its notes.
pub fn set_span(app: &mut App, t: usize, r: usize, s: f64, e: f64) -> bool {
    let Some((start, s0)) = start_sec(app, t, r) else { return false };
    let a = crate::smarttempo::tick_at(app, s0 + s.max(0.0)).round().max(0.0);
    let b = crate::smarttempo::tick_at(app, s0 + e).round();
    if b <= a {
        return false;
    }
    app.checkpoint("Trim Region");
    let d = a - start as f64;
    if let Some(g) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
        g.start = a as u32;
        g.length = (b - a) as u32;
        for ev in &mut g.ext.events {
            ev.pos = (ev.pos as f64 - d).max(0.0) as u32;
        }
        if let Some(m) = g.ext.midi_tempo.as_mut() {
            m.beats = m.beats.iter().map(|x| x - d).collect();
            m.original = m.original.iter().map(|&o| (o as f64 - d).max(0.0) as u32).collect();
        }
    }
    app.after_edit();
    true
}

/// The Preview (Listen) button and Option-Space: plays the region from its start, or stops.
pub fn preview(app: &mut App, t: usize, r: usize) {
    if app.playing() {
        app.play_stop();
        return;
    }
    if let Some((start, _)) = start_sec(app, t, r) {
        app.locate(start as f64);
        app.play_stop();
    }
}

// ---------------------------------------------------------------------------------------------
// commands

/// Smart Tempo's commands for a selected MIDI region: in its editor, and the few that apply
/// from anywhere (the Tracks area's Tempo menu). False when it isn't one or doesn't apply.
pub fn command(app: &mut App, name: &str) -> bool {
    let Some((t, r)) = midi_region(app) else { return false };
    const ANYWHERE: &[&str] = &["Analyze Tempo", "Apply Region Tempo to Project Tempo…", "Apply Region Tempo to Project Tempo", "Apply Project Tempo to Region and Downbeat", "Set Downbeat to Playhead Position"];
    // (Undo, Copy… stay the app's: the region's analysis is in the project, so Undo covers it)
    const GENERIC: &[&str] = &["Undo", "Redo", "Cut", "Copy", "Paste", "Delete", "Select All", "Delete and Move"];
    if GENERIC.contains(&name) || !(active(app) || ANYWHERE.contains(&name)) || !crate::audioedit::COMMANDS.contains(&name) {
        return false;
    }
    sync(app, t, r, false);
    let k = key(t, r);
    let analysed = app.audio_edit.st.maps.contains_key(&k);
    match name {
        "Analyze Tempo" if !analysed || app.audio_edit.st.maps.get(&k).is_some_and(|a| a.map.hints.list.is_empty() && a.map.hints.general_sig.is_none()) => {
            analyze(app, t, r);
            return true;
        }
        "Apply Region Tempo to Project Tempo…" | "Apply Region Tempo to Project Tempo" if !analysed => {
            analyze(app, t, r);
        }
        "Scroll Left" | "Scroll Right" | "Zoom All" | "Center around Playhead" => return crate::audioedit::st_view_command(app, name, t, r),
        "Remove Tempo Information" if analysed => {
            app.checkpoint("Remove Tempo Information");
            set_ext(app, t, r, None);
            app.audio_edit.st.maps.remove(&k);
            app.audio_edit.st.midi_seen.remove(&k);
            app.audio_edit.st.selected = None;
            app.audio_edit.st.range = None;
            return true;
        }
        _ => {}
    }
    let ok = crate::smarttempo::command(app, name);
    sync(app, t, r, false);
    ok
}

/// Smart Tempo Adapt for a new MIDI recording (the selected region): its tempo found and
/// applied to the project tempo (the notes keep their time).
pub fn adapt(app: &mut App) {
    if midi_region(app).is_some() {
        command(app, "Apply Region Tempo to Project Tempo");
    }
}

/// The menu items the MIDI Smart Tempo Editor shows ticked.
pub fn checked(app: &App, label: &str) -> Option<bool> {
    if !active(app) {
        return None;
    }
    crate::smarttempo::checked(app, label)
}

/// A key press over the MIDI Smart Tempo Editor: its area's key commands (T, D, M, the arrows,
/// 2, 5, A…) and Option-Space. True when one ran.
pub fn key_press(app: &mut App, key: egui::Key, m: egui::Modifiers) -> bool {
    let Some((t, r)) = midi_region(app).filter(|_| active(app)) else { return false };
    if key == egui::Key::Space && m.alt && !m.command && !m.shift && !m.ctrl {
        preview(app, t, r);
        return true;
    }
    for ctrl in [false, true] {
        let names: Vec<String> = crate::keymap::bindings().iter().filter(|b| b.area == "Smart Tempo Editor" && b.ctrl == ctrl && b.key == key && b.cmd == m.command && b.alt == m.alt && b.shift == m.shift).map(|b| b.command.clone()).collect();
        for n in names {
            if command(app, &n) {
                return true;
            }
        }
    }
    false
}

// ---------------------------------------------------------------------------------------------
// the editor

/// Window ▸ Open Smart Tempo Editor / Show/Hide Smart Tempo Editor with a MIDI region selected:
/// the editor on its Smart Tempo tab (`toggle`: hidden again when it is showing). False when the
/// selected region isn't a MIDI region.
pub fn open(app: &mut App, ctx: &egui::Context, toggle: bool) -> bool {
    if midi_region(app).is_none() {
        return false;
    }
    let showing = app.bottom == crate::app::Bottom::PianoRoll && crate::score::editor_tab(app, ctx) == crate::score::EditorTab::SmartTempo;
    if toggle && showing {
        app.bottom = crate::app::Bottom::None;
    } else {
        crate::score::set_editor_tab(ctx, crate::score::EditorTab::SmartTempo);
        app.bottom = crate::app::Bottom::PianoRoll;
    }
    true
}

/// The Smart Tempo tab of a MIDI region: the tabs, then the Smart Tempo Editor with the notes.
pub fn show(app: &mut App, ui: &mut egui::Ui, area: Rect) {
    let Some((t, r)) = midi_region(app) else {
        crate::pianoroll::show(app, ui, area);
        return;
    };
    app.audio_edit.ctx = Some(ui.ctx().clone());
    SHOWN.store(ui.ctx().cumulative_pass_nr() + 1, Ordering::Relaxed);
    let p = ui.painter_at(area);
    p.rect_filled(area, 0.0, look::pane_bg());
    p.hline(area.x_range(), area.min.y, Stroke::new(1.0, look::line()));
    let tabs = Rect::from_min_size(area.min, vec2(area.width(), crate::audioedit::TABS_HEIGHT));
    crate::edpane::tabs(app, ui, tabs, crate::score::EditorTab::SmartTempo);
    let body = Rect::from_min_max(pos2(area.min.x, tabs.max.y), area.max);
    let dragging = ui.input(|i| i.pointer.any_down());
    sync(app, t, r, dragging);
    let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).cloned() else { return };
    if rg.notes.is_empty() && !app.audio_edit.st.maps.contains_key(&key(t, r)) {
        p.text(body.center(), Align2::CENTER_CENTER, "The selected MIDI region contains no notes.", look::regular(13.0), look::text_dim());
        return;
    }
    crate::audioedit::midi_tempo_editor(app, ui, body, t, r, &rg);
    let dragging = ui.input(|i| i.pointer.any_down());
    sync(app, t, r, dragging);
}

/// The sidecar lines (regionparams.rs) and reading them back.
pub fn extras_text(p: &lg_core::Project) -> String {
    let mut out = String::new();
    for (t, tr) in p.tracks.iter().enumerate() {
        for (r, rg) in tr.regions.iter().enumerate() {
            if let Some(m) = &rg.ext.midi_tempo {
                out += &miditempo::line(t, r, rg.start, m);
            }
        }
    }
    out
}

pub fn apply_extras(p: &mut lg_core::Project, text: &str) -> bool {
    let mut any = false;
    for (t, r, start, m) in text.lines().filter_map(miditempo::parse) {
        if let Some(rg) = p.tracks.get_mut(t).and_then(|x| x.regions.get_mut(r)).filter(|x| x.start == start) {
            rg.ext.midi_tempo = Some(m);
            any = true;
        }
    }
    any
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midi_beat_map_finds_tempo_meter_and_downbeat() {
        // 96 BPM in 3/4: an accent on every third beat, from the second beat on
        let p = 60.0 / 96.0;
        let on: Vec<(f64, u8)> = (0..24).map(|k| (0.2 + k as f64 * p, if k % 3 == 1 { 120 } else { 60 })).collect();
        let m = beat_map(&on, 24.0 * p, false);
        assert!((m.tempo() - 96.0).abs() < 1.0, "{}", m.tempo());
        assert_eq!(m.beats_per_bar, 3);
        let d = m.beats[m.downbeat];
        assert!(((d - 0.2 - p) / p).rem_euclid(3.0).min(3.0 - ((d - 0.2 - p) / p).rem_euclid(3.0)) < 0.05, "downbeat at {d}");
        // every onset has a beat marker on it
        assert!(on.iter().all(|o| m.beats.iter().any(|b| (b - o.0).abs() < 0.02)));
        // Variable: the beats follow a played-late note
        let mut late = on.clone();
        late[5].0 += 0.06;
        let v = beat_map(&late, 24.0 * p, true);
        assert!(v.variable && v.beats.iter().any(|b| (b - late[5].0).abs() < 1e-9));
    }

    #[test]
    fn midi_region_editor_edits_go_into_the_region_with_undo() {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.clear();
        p.tempo = 120.0;
        p.tempo_map.clear();
        let mut t = lg_core::Track::new("Inst", lg_core::TrackKind::Instrument);
        // 32 beats at 100 BPM, heard at 120
        let notes: Vec<lg_core::events::Note> = (0..32).map(|k| lg_core::events::Note { channel: 0, pitch: 60 + (k % 3) as u8, velocity: if k % 4 == 0 { 120 } else { 70 }, pos: (k as f64 * 0.6 * 2.0 * 960.0).round() as u32, len: 200, muted: false }).collect();
        t.regions.push(lg_core::Region { name: "m".into(), start: 0, length: 40 * 960, notes, audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        p.tracks.push(t);
        app.selected_region = Some((0, 0));
        app.selected_track = Some(0);
        assert!(analyze(&mut app, 0, 0));
        let m = app.project.as_ref().unwrap().tracks[0].regions[0].ext.midi_tempo.clone().unwrap();
        assert!((m.bpm - 100.0).abs() < 1.5, "{}", m.bpm);
        assert!(!m.beats.is_empty());
        let k = key(0, 0);
        assert!(app.audio_edit.st.maps.contains_key(&k));
        // an editor edit (Double Tempo) reaches the region at the next sync, one undo step
        let undo = app.undo.len();
        crate::smarttempo::edit(&mut app, &k, |bm| bm.double());
        sync(&mut app, 0, 0, false);
        let m2 = app.project.as_ref().unwrap().tracks[0].regions[0].ext.midi_tempo.clone().unwrap();
        assert!((m2.bpm - 2.0 * m.bpm).abs() < 3.0, "{} {}", m2.bpm, m.bpm);
        assert_eq!(app.undo.len(), undo + 1);
        // Undo: the region's analysis and the editor's beats are back
        app.undo();
        sync(&mut app, 0, 0, false);
        let back = app.audio_edit.st.maps.get(&k).unwrap().map.tempo();
        assert!((back - m.bpm).abs() < 1.5, "{back}");
        // Apply Region Tempo to Project Tempo: the project follows, the notes keep their time
        let t5 = app.seconds_at(app.project.as_ref().unwrap().tracks[0].regions[0].notes[5].pos as f64);
        assert!(command(&mut app, "Apply Region Tempo to Project Tempo"));
        let p = app.project.as_ref().unwrap();
        assert!((p.tempo - m.bpm).abs() < 1.5, "{}", p.tempo);
        let rg = &p.tracks[0].regions[0];
        let t5b = app.seconds_at(rg.notes[5].pos as f64) - app.seconds_at(rg.start as f64);
        assert!((t5b - t5).abs() < 0.02, "{t5} {t5b}");
    }

    #[test]
    fn editor_keys_are_not_files() {
        let k = key(3, 12);
        assert!(is_key(&k));
        assert_eq!(of_key(&k), Some((3, 12)));
        assert!(!is_key(Path::new("/tmp/a.wav")));
        assert_eq!(of_key(Path::new("/tmp/a.wav")), None);
    }
}
