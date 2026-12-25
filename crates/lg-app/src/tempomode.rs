//! Smart Tempo's Project Tempo mode as Logic's: Keep, Adapt and Automatic (the LCD's Tempo
//! display: KEEP / ADAPT / AUTO, a click in its middle for the menu; Project Settings ▸ Smart
//! Tempo), what Adapt does (new recordings in an empty project or after the last region, with
//! the metronome off, set the project tempo; moving, trimming or deleting the only region in a
//! range takes its tempo changes along), Automatic (Adapt only without a musical tempo
//! reference: metronome, regions there, Cycle), Free Tempo Recording (⌃⌥⌘R: no count-in or
//! metronome, the selected tracks soloed, then the four choices), the Region inspector's Smart
//! Tempo setting (Off / On / On + Align Bars / On + Align Bars and Beats), the Apply Region
//! Tempo dialog's options, and Move Region to Beat.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::path::PathBuf;

use crate::app::App;
use crate::look;

pub const COMMANDS: &[&str] = &[
    "Keep Project Tempo",
    "Adapt Project Tempo",
    "Automatic Mode",
    "Toggle Smart Tempo Mode (Keep/Adapt)",
    "Set Smart Tempo Mode to Keep",
    "Set Smart Tempo Mode to Adapt",
    "Set Smart Tempo Mode to Automatic",
    "Free Tempo Recording",
    "Move Region to Beat",
    "To Beat",
    "Apply Region Tempo to Project Tempo…",
];

const KEY: &str = "Smart Tempo /  / Project Tempo Mode:";
const FREE_KEY: &str = "Smart Tempo /  / Free Tempo Recording Default Tempo Behavior:";
pub const MODES: [&str; 3] = ["Keep Project Tempo", "Adapt Project Tempo", "Automatic Mode"];
pub const SMART: [&str; 4] = ["Off", "On", "On + Align Bars", "On + Align Bars and Beats"];
pub const FREE_CHOICES: [&str; 4] = ["Apply region tempo to project", "Apply average region tempo to project", "Apply project tempo to region", "Don't analyze region tempo or change project tempo"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Keep,
    Adapt,
    Auto,
}

#[derive(Default)]
pub struct State {
    /// Recorded files waiting for their analysis, then the project tempo (Adapt).
    adapt: Vec<PathBuf>,
    /// Files whose recording was seen.
    seen: std::collections::HashSet<PathBuf>,
    /// A free tempo recording running: what to put back (count-in, metronome, solos).
    free: Option<(bool, bool, Vec<usize>)>,
    /// The free tempo recording's file, waiting for the choice (and its analysis).
    free_file: Option<PathBuf>,
    free_choice: Option<usize>,
    /// Apply Region Tempo to Project Tempo…: the dialog (align downbeat, keep others relative).
    pub apply_dialog: Option<(bool, bool)>,
    /// Adapt: the audio regions (by file) and tempo changes as last seen.
    last: std::collections::HashMap<PathBuf, (u32, u32)>,
    /// Adapt: every region's span by file as last seen (copies: a span more, the others kept).
    last_all: std::collections::HashMap<PathBuf, Vec<(u32, u32)>>,
    last_tm: Option<Vec<(u32, f64)>>,
    /// Smart Tempo defaults (stdefaults.rs): new regions waiting for their analysis.
    pub st_pending: Vec<crate::stdefaults::Pending>,
    /// Independent monitoring level (recsettings.rs): faders as they were when armed.
    pub armed_levels: crate::recsettings::Armed,
    /// The Smart Tempo Editor's beat map as last seen (Adapt: its edits go to the project).
    st_seen: Option<(PathBuf, lg_audio::tempo::BeatMap)>,
}

pub fn mode(app: &App) -> Mode {
    match app.proj.get(KEY).as_str() {
        "Keep Project Tempo" => Mode::Keep,
        "Adapt Project Tempo" => Mode::Adapt,
        _ => Mode::Auto,
    }
}

/// Where the tempo curve turns orange: after the last audio region or the playhead (the later
/// one), the stretch whose tempo a new recording would define. None in Keep mode.
pub fn new_recording_from(app: &App) -> Option<u32> {
    if mode(app) == Mode::Keep {
        return None;
    }
    let end = app.project.as_ref()?.tracks.iter().flat_map(|t| t.regions.iter()).filter(|r| r.audio.is_some()).map(|r| r.start + r.length).max().unwrap_or(0);
    Some(end.max(app.position() as u32))
}

pub fn set_mode(app: &mut App, m: Mode) {
    let v = MODES[m as usize];
    app.proj.0.insert(KEY.to_string(), v.to_string());
    app.dirty = true;
    if m == Mode::Adapt {
        // Logic: the Tempo track opens, Cycle goes off (recording starts at the cycle's start)
        app.global_tracks = true;
        crate::globals::command(app, "Show Tempo Track");
        if !crate::globals::shown(app, crate::globals::TEMPO) || !app.global_tracks {
            crate::globals::command(app, "Show Tempo Track");
        }
        if app.cycle_on() {
            let a = app.cycle.0;
            app.toggle_cycle();
            app.locate(a as f64);
        }
    }
}

fn metronome(app: &App) -> bool {
    app.engine.lock().map(|e| e.metronome).unwrap_or(false)
}

/// Whether a recording over `range` adapts the project tempo: Adapt (without the metronome as
/// its reference, and with no earlier recording there), or Automatic without a musical tempo
/// reference (metronome, regions in the range, Cycle).
pub fn adapts(m: Mode, metronome: bool, cycle: bool, regions_there: bool) -> bool {
    match m {
        Mode::Keep => false,
        Mode::Adapt => !metronome && !regions_there,
        Mode::Auto => !metronome && !cycle && !regions_there,
    }
}

/// Other regions in `a..b` (or after `a` when the recording reaches past the last region).
fn regions_there(app: &App, file: &std::path::Path, a: u32) -> bool {
    app.project.as_ref().is_some_and(|p| p.tracks.iter().flat_map(|t| t.regions.iter()).any(|r| r.audio.as_ref().is_none_or(|x| x.file != file) && r.start + r.length > a))
}

/// Whether a new recording or import at `a` (ticks) adapts the project tempo now: Adapt (or
/// Automatic without a musical tempo reference) and no region playing from there on.
pub fn adapts_at(app: &App, a: u32) -> bool {
    let there = app.project.as_ref().is_some_and(|p| p.tracks.iter().flat_map(|t| t.regions.iter()).any(|r| r.start + r.length > a));
    adapts(mode(app), metronome(app), app.cycle_on(), there)
}

/// Each frame of the Smart Tempo Editor (`file`: the shown file or MIDI region key): in Adapt
/// mode its tempo and signature edits go to the project's tempo and signature tracks (Apply
/// Region Tempo to Project Tempo once the edit is done; not while `dragging`).
pub fn adapt_editor(app: &mut App, file: &std::path::Path, dragging: bool) {
    let Some(map) = app.audio_edit.st.maps.get(file).map(|a| a.map.clone()) else {
        app.tm2.st_seen = None;
        return;
    };
    let changed = matches!(&app.tm2.st_seen, Some((f, m)) if f == file && *m != map && (m.beats != map.beats || m.downbeat != map.downbeat || m.beats_per_bar != map.beats_per_bar || m.beat_unit != map.beat_unit));
    let new_downbeat = matches!(&app.tm2.st_seen, Some((f, m)) if f == file && m.downbeat != map.downbeat);
    if dragging && changed {
        return;
    }
    let down = map.beats.get(map.downbeat).copied();
    app.tm2.st_seen = Some((file.to_path_buf(), map));
    // a new downbeat moves the region (its downbeat on the nearest bar line), except in Keep
    // mode with the region's Smart Tempo Off (Adapt: Apply Region Tempo below does it)
    if let (true, Some(down), Some((t, r))) = (new_downbeat, down, app.selected_region) {
        if downbeat_moves(mode(app), smart_tempo(app, t, r)) && mode(app) != Mode::Adapt && crate::audioedit::is_audio_region(app) {
            app.checkpoint("Set Downbeat");
            crate::stdefaults::align_to_bar(app, t, r, down);
        }
    }
    // (an Align option: the region in the Tracks area, and its playback, follow at once)
    if changed && aligns(app) {
        app.load_engine();
    }
    if changed && mode(app) == Mode::Adapt {
        crate::smarttempo::apply_region_tempo(app);
    }
}

/// Whether setting a downbeat in the Smart Tempo Editor moves the region: always, unless the
/// Project Tempo mode is Keep and the region's Smart Tempo is Off (0).
pub fn downbeat_moves(m: Mode, smart: usize) -> bool {
    !(m == Mode::Keep && smart == 0)
}

/// Adapt: a copy of a region alone in its range (`from`, ticks) placed at `to` takes the
/// source's tempo changes along (the tempo at its start included); after the copy the tempo
/// that was there goes on.
pub fn copy_tempo(p: &mut lg_core::Project, from: (u32, u32), to: u32) {
    let (a, b) = from;
    let len = b - a;
    let mut ev: Vec<(u32, f64)> = vec![(a, p.tempo_at(a))];
    ev.extend(p.tempo_map.iter().copied().filter(|x| x.0 > a && x.0 < b));
    if ev.len() <= 1 && (p.tempo_at(to) - ev[0].1).abs() < 1e-9 {
        return;
    }
    let after = p.tempo_at(to + len);
    if p.tempo_map.is_empty() {
        p.tempo_map.push((0, p.tempo));
    }
    p.tempo_map.retain(|x| !(x.0 >= to && x.0 <= to + len));
    for (t, bpm) in ev {
        p.tempo_map.push((t - a + to, bpm));
    }
    p.tempo_map.push((to + len, after));
    p.tempo_map.sort_by_key(|x| x.0);
    p.tempo_map.dedup_by(|y, x| x.1 == y.1);
}

/// The Quantize values (ticks) an audio region on Smart Tempo On + Align Bars and Beats can't
/// use: 1/1, 1/2 and 1/4.
pub const ALIGNED_OUT: [u32; 3] = [3840, 1920, 960];

/// The selected region is an audio region on Smart Tempo On + Align Bars and Beats.
pub fn aligns_beats(app: &App) -> bool {
    app.selected_region.is_some_and(|(t, r)| crate::audioedit::is_audio_region(app) && smart_tempo(app, t, r) == 3)
}

/// The selected region is an audio region on an Align option (its Smart Tempo Editor edits
/// update it in the Tracks area at once).
pub fn aligns(app: &App) -> bool {
    app.selected_region.is_some_and(|(t, r)| crate::audioedit::is_audio_region(app) && smart_tempo(app, t, r) >= 2)
}

/// Adapt: while a region is dragged (or Option-dragged), the part of the tempo curve it covers
/// (ticks) turns red for the time being. None otherwise.
pub fn drag_red(app: &App) -> Option<(u32, u32)> {
    if mode(app) != Mode::Adapt {
        return None;
    }
    let Some(crate::app::Drag::Region { track, region, .. }) = app.drag else { return None };
    let rg = app.project.as_ref()?.tracks.get(track)?.regions.get(region)?;
    Some((rg.start, rg.start + rg.length.max(1)))
}

/// Adapt: the control bar's tempo display turns red while a moved region's left edge lies over
/// another region.
pub fn lcd_red(app: &App) -> bool {
    let Some((a, _)) = drag_red(app) else { return false };
    let Some(crate::app::Drag::Region { track, region, .. }) = app.drag else { return false };
    app.project.as_ref().is_some_and(|p| p.tracks.iter().enumerate().any(|(t, tr)| tr.regions.iter().enumerate().any(|(r, x)| (t, r) != (track, region) && x.start <= a && a < x.start + x.length)))
}

fn find_region(app: &App, file: &std::path::Path) -> Option<(usize, usize)> {
    let p = app.project.as_ref()?;
    p.tracks.iter().enumerate().find_map(|(t, tr)| tr.regions.iter().position(|r| r.audio.as_ref().is_some_and(|x| x.file == file)).map(|r| (t, r)))
}

pub fn command(app: &mut App, name: &str) -> bool {
    match name {
        "Keep Project Tempo" | "Set Smart Tempo Mode to Keep" => set_mode(app, Mode::Keep),
        "Adapt Project Tempo" | "Set Smart Tempo Mode to Adapt" => set_mode(app, Mode::Adapt),
        "Automatic Mode" | "Set Smart Tempo Mode to Automatic" => set_mode(app, Mode::Auto),
        "Toggle Smart Tempo Mode (Keep/Adapt)" => {
            let m = if mode(app) == Mode::Keep { Mode::Adapt } else { Mode::Keep };
            set_mode(app, m);
        }
        "Free Tempo Recording" => {
            if app.recording() {
                return false;
            }
            let solos: Vec<usize> = crate::trackarea::selection(app);
            let was = (app.count_in, metronome(app), solos.clone());
            app.count_in = false;
            if let Ok(mut e) = app.engine.lock() {
                e.metronome = false;
                drop(e);
                if app.ui_snap.valid {
                    app.ui_snap.metronome = false;
                }
            }
            if let Some(p) = app.project.as_mut() {
                for &t in &solos {
                    if let Some(tr) = p.tracks.get_mut(t) {
                        tr.solo = true;
                    }
                }
            }
            app.tm2.free = Some(was);
            crate::recording::record_pressed(app, "Record");
        }
        "Move Region to Beat" | "To Beat" => return move_to_beat(app),
        "Apply Region Tempo to Project Tempo…" => app.tm2.apply_dialog = Some((true, true)),
        _ => return false,
    }
    true
}

/// Move Region to Beat: the region's first detected downbeat to the nearest beat.
fn move_to_beat(app: &mut App) -> bool {
    let Some(rt) = crate::smarttempo::selected(app) else { return false };
    let Some(a) = app.audio_edit.st.maps.get(&rt.file) else {
        app.tell("Move to Beat: the region's file needs its Smart Tempo analysis");
        return true;
    };
    let Some(&first) = a.map.beats.get(a.map.downbeat.min(a.map.beats.len().saturating_sub(1))) else { return true };
    let tick = crate::smarttempo::file_to_tick(app, &rt, first);
    let beat = lg_core::events::PPQ as f64;
    let d = ((tick / beat).round() * beat - tick).round() as i64;
    app.checkpoint("Move Region to Beat");
    if let Some(r) = app.project.as_mut().and_then(|p| p.tracks.get_mut(rt.track)?.regions.get_mut(rt.region)) {
        r.start = (r.start as i64 + d).max(0) as u32;
    }
    app.after_edit();
    true
}

/// The LCD Tempo display's mode label (KEEP / ADAPT / AUTO): a click opens the mode menu.
pub fn lcd_label(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, at: egui::Pos2) {
    let text = match mode(app) {
        Mode::Keep => "KEEP",
        Mode::Adapt => "ADAPT",
        Mode::Auto => "AUTO",
    };
    p.text(at, egui::Align2::CENTER_CENTER, text, look::semibold(8.0), look::lcd_text()); // (Logic: KEEP in the digits' colour)
    let r = egui::Rect::from_center_size(at, egui::vec2(44.0, 12.0));
    let resp = ui.interact(r, ui.scope_id().with("tempo-mode"), egui::Sense::click()).on_hover_text("Project Tempo mode");
    egui::Popup::menu(&resp).show_fit(|ui| {
        let cur = mode(app);
        for (i, m) in [Mode::Keep, Mode::Adapt, Mode::Auto].into_iter().enumerate() {
            if ui.add(egui::Button::selectable(cur == m, MODES[i])).clicked() {
                set_mode(app, m);
                ui.close();
            }
        }
    });
}

/// The Region inspector's Smart Tempo setting of an audio region (On: flexed to follow the
/// project tempo, the Align settings at every downbeat / beat).
pub fn smart_tempo(app: &App, t: usize, r: usize) -> usize {
    let x = crate::audioedit::extras(app, t, r);
    if x.follow {
        x.smart_tempo.clamp(1, 3) as usize
    } else {
        0
    }
}

pub fn set_smart_tempo(app: &mut App, t: usize, r: usize, v: usize) {
    let mut x = crate::audioedit::extras(app, t, r);
    x.smart_tempo = v as u8;
    x.follow = v > 0;
    crate::audioedit::set_extras(app, t, r, x);
    if v > 0 {
        if let Some(f) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)?.audio.clone()) {
            if !app.audio_edit.st.maps.contains_key(&f.file) && !crate::smarttempo::analysing(app, &f.file) {
                crate::smarttempo::analyze(app, &f.file);
            }
        }
        if !app.flex.tracks.get(&t).is_some_and(|x| x.on) {
            let mut tf = app.flex.tracks.get(&t).cloned().unwrap_or_default();
            tf.on = true;
            app.flex.tracks.insert(t, tf);
        }
    }
    app.after_edit();
}

/// A new recording's file gets the project tempo over its region written into it.
fn record_tempo_into(app: &mut App, f: &std::path::Path) -> bool {
    let Some((t, r)) = app.project.as_ref().and_then(|p| p.tracks.iter().enumerate().find_map(|(t, tr)| tr.regions.iter().position(|x| x.audio.as_ref().is_some_and(|a| a.file == f)).map(|r| (t, r)))) else { return false };
    let Some(m) = crate::wavtempo::project_tempo_map(app, t, r) else { return false };
    crate::wavtempo::write(f, Some(&m))
}

/// Each frame: recordings seen (Adapt), analyses done, the free tempo recording's end, dialogs.
pub fn frame(app: &mut App, ctx: &egui::Context) {
    // imported audio: loop detection once analysed (stextra.rs)
    crate::stextra::loop_frame(app);
    crate::samplerprefs::frame();
    crate::soundlibask::frame(app, ctx);
    // new recordings
    let new: Vec<(PathBuf, f64)> = app.rec.recorded_at.iter().filter(|(p, _)| !app.tm2.seen.contains(*p)).map(|(p, t)| (p.clone(), *t)).collect();
    // a multitrack recording (several files from one pass): a Smart Tempo Multitrack Set when
    // the Project Tempo mode is Adapt or new recordings are set to an Align option (stmulti.rs)
    if new.len() >= 2 && app.tm2.free.is_none() {
        let at = new[0].1;
        let same: Vec<PathBuf> = new.iter().filter(|x| (x.1 - at).abs() < 1.0).map(|x| x.0.clone()).collect();
        if same.len() >= 2 {
            crate::stmulti::form_set(app, same, true);
        }
    }
    for (f, at) in new {
        app.tm2.seen.insert(f.clone());
        if app.tm2.free.is_some() {
            app.tm2.free_file = Some(f.clone());
            continue;
        }
        crate::stdefaults::recorded(app, &f);
        let there = regions_there(app, &f, at as u32);
        if adapts(mode(app), metronome(app), app.cycle_on(), there) {
            crate::smarttempo::analyze(app, &f);
            app.tm2.adapt.push(f);
        } else {
            // the recording carries the project's Tempo List in the file (wavtempo.rs), as
            // Logic stores it in every recording
            record_tempo_into(app, &f);
        }
    }
    // a free tempo recording stopped: settings back, then the choice
    if app.tm2.free.is_some() && !app.recording() && app.tm2.free_file.is_some() {
        let (ci, met, solos) = app.tm2.free.take().unwrap_or_default();
        app.count_in = ci;
        if let Ok(mut e) = app.engine.lock() {
            e.metronome = met;
            drop(e);
            if app.ui_snap.valid {
                app.ui_snap.metronome = met;
            }
        }
        if let Some(p) = app.project.as_mut() {
            for t in solos {
                if let Some(tr) = p.tracks.get_mut(t) {
                    tr.solo = false;
                }
            }
        }
        let f = app.tm2.free_file.clone().unwrap_or_default();
        crate::smarttempo::analyze(app, &f);
        let dflt = FREE_CHOICES.iter().position(|c| *c == app.proj.get(FREE_KEY));
        app.tm2.free_choice = dflt;
        if dflt.is_none() {
            app.tm2.free_choice = Some(usize::MAX);
        }
    }
    // analyses done: the project tempo
    let ready: Vec<PathBuf> = app.tm2.adapt.iter().filter(|f| app.audio_edit.st.maps.contains_key(*f)).cloned().collect();
    for f in ready {
        app.tm2.adapt.retain(|x| *x != f);
        if let Some((t, r)) = find_region(app, &f) {
            app.selected_region = Some((t, r));
            app.selected_track = Some(t);
            crate::smarttempo::apply_region_tempo(app);
        }
    }
    crate::stdefaults::frame(app);
    crate::recsettings::frame(app);
    follow_regions(app);
    free_dialog(app, ctx);
    apply_dialog(app, ctx);
}

/// Adapt: a region alone in its range moved, trimmed or deleted takes its tempo changes along
/// (an undo, which puts the tempo back too, is only noted).
fn follow_regions(app: &mut App) {
    if mode(app) != Mode::Adapt {
        app.tm2.last_tm = None;
        return;
    }
    let Some(p) = app.project.as_ref() else { return };
    let spans: Vec<(PathBuf, u32, u32)> = p.tracks.iter().flat_map(|t| t.regions.iter()).filter_map(|r| Some((r.audio.as_ref()?.file.clone(), r.start, r.start + r.length))).collect();
    let mut now: std::collections::HashMap<PathBuf, (u32, u32)> = Default::default();
    for (f, a, b) in &spans {
        now.entry(f.clone()).or_insert((*a, *b));
    }
    let all: Vec<(u32, u32)> = p.tracks.iter().flat_map(|t| t.regions.iter()).map(|r| (r.start, r.start + r.length)).collect();
    let mut all_now: std::collections::HashMap<PathBuf, Vec<(u32, u32)>> = Default::default();
    for (f, a, b) in &spans {
        all_now.entry(f.clone()).or_default().push((*a, *b));
    }
    if app.tm2.last_tm.as_ref() == Some(&p.tempo_map) {
        // copies (Option-drag, Copy / Paste): a region alone in its range copied elsewhere takes
        // its tempo changes along
        let mut copies = Vec::new();
        for (f, now_v) in &all_now {
            let Some(before) = app.tm2.last_all.get(f) else { continue };
            if now_v.len() <= before.len() || !before.iter().all(|s| now_v.contains(s)) {
                continue;
            }
            for n in now_v.iter().filter(|s| !before.contains(s)) {
                if let Some(src) = before.iter().find(|s| s.1 - s.0 == n.1 - n.0 && all.iter().filter(|r| r.0 < s.1 && r.1 > s.0).count() <= 1) {
                    copies.push((*src, n.0));
                }
            }
        }
        if let Some(p) = app.project.as_mut() {
            for (src, to) in copies {
                copy_tempo(p, src, to);
            }
        }
        let last = app.tm2.last.clone();
        for (f, (a, b)) in last {
            let after = now.get(&f).copied();
            if after == Some((a, b)) {
                continue;
            }
            // alone in its range: no other region overlapping where it was
            let others = all.iter().filter(|r| r.0 < b && r.1 > a).count();
            let alone = others <= after.map_or(0, |x| (x.0 < b && x.1 > a) as usize);
            if !alone {
                continue;
            }
            let Some(p) = app.project.as_mut() else { return };
            match after {
                Some((s, e)) if e - s == b - a => carry_tempo(p, (a, b), Some(s), e),
                Some((s, e)) => p.tempo_map.retain(|x| x.0 == 0 || !(x.0 > a && x.0 < b) || (x.0 >= s && x.0 < e)),
                None => carry_tempo(p, (a, b), None, 0),
            }
        }
    }
    // Adapt: an audio file imported (not recorded) where no other region plays sets the tempo
    let mut imported = Vec::new();
    if app.tm2.last_tm.is_some() {
        for (f, &(a, b)) in &now {
            if !app.tm2.last.contains_key(f) && !app.tm2.seen.contains(f) && !app.tm2.adapt.contains(f) && all.iter().filter(|r| r.0 < b && r.1 > a).count() <= 1 {
                imported.push(f.clone());
            }
        }
    }
    app.tm2.last = now;
    app.tm2.last_all = all_now;
    app.tm2.last_tm = app.project.as_ref().map(|p| p.tempo_map.clone());
    for f in imported {
        crate::smarttempo::analyze(app, &f);
        app.tm2.adapt.push(f);
    }
}

fn free_dialog(app: &mut App, ctx: &egui::Context) {
    let Some(c) = app.tm2.free_choice else { return };
    let Some(f) = app.tm2.free_file.clone() else {
        app.tm2.free_choice = None;
        return;
    };
    let mut pick = (c != usize::MAX).then_some(c);
    if pick.is_none() {
        egui::Window::new("Free Tempo Recording").id(egui::Id::unique("free-tempo")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
            ui.label("What should happen with the tempo of the recording?");
            ui.add_space(6.0);
            for (i, n) in FREE_CHOICES.iter().enumerate() {
                if ui.button(*n).clicked() {
                    pick = Some(i);
                }
            }
        });
    }
    let Some(i) = pick else { return };
    // the analysis first (except for "Don't analyze")
    if i < 3 && !app.audio_edit.st.maps.contains_key(&f) {
        app.tm2.free_choice = Some(i);
        return;
    }
    app.tm2.free_choice = None;
    app.tm2.free_file = None;
    let Some((t, r)) = find_region(app, &f) else { return };
    app.selected_region = Some((t, r));
    app.selected_track = Some(t);
    match i {
        0 => {
            crate::smarttempo::apply_region_tempo(app);
            set_smart_tempo(app, t, r, 1);
        }
        1 => {
            let avg = app.audio_edit.st.maps.get(&f).and_then(|a| average_bpm(&a.map.beats, a.map.beat_unit));
            if let Some(bpm) = avg {
                app.checkpoint("Apply Average Region Tempo");
                app.set_tempo(bpm);
                if let Some(p) = app.project.as_mut() {
                    p.tempo_map.retain(|x| x.0 == 0);
                }
            }
            set_smart_tempo(app, t, r, 3);
        }
        2 => {
            crate::smarttempo::apply_project_tempo(app);
            set_smart_tempo(app, t, r, 3);
        }
        _ => set_smart_tempo(app, t, r, 0),
    }
}

/// The average tempo of beats (seconds) in quarter notes per minute.
pub fn average_bpm(beats: &[f64], beat_unit: u8) -> Option<f64> {
    if beats.len() < 2 {
        return None;
    }
    let span = beats[beats.len() - 1] - beats[0];
    (span > 0.0).then(|| (60.0 * (beats.len() - 1) as f64 / span * 4.0 / beat_unit.max(1) as f64 * 100.0).round() / 100.0)
}

/// Apply Region Tempo to Project Tempo…: Align downbeat to nearest project downbeat, Maintain
/// relative position of all other regions.
fn apply_dialog(app: &mut App, ctx: &egui::Context) {
    let Some((mut align, mut keep)) = app.tm2.apply_dialog else { return };
    let mut close = false;
    let mut go = false;
    egui::Window::new("Apply Region Tempo to Project Tempo").id(egui::Id::unique("apply-region-tempo")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
        ui.checkbox(&mut align, "Align downbeat to nearest project downbeat");
        ui.checkbox(&mut keep, "Maintain relative position of all other regions");
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                close = true;
            }
            if ui.button("Apply").clicked() {
                go = true;
            }
        });
    });
    app.tm2.apply_dialog = if close || go { None } else { Some((align, keep)) };
    if !go {
        return;
    }
    let Some((t, r)) = app.selected_region else { return };
    let before = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r).map(|x| x.start));
    let secs = before.map(|s| app.seconds_at(s as f64));
    if !crate::smarttempo::apply_region_tempo(app) {
        return;
    }
    let Some(p) = app.project.as_mut() else { return };
    let Some(now) = p.tracks.get(t).and_then(|x| x.regions.get(r)).map(|x| x.start) else { return };
    let _ = secs;
    if !align {
        // (the region stays where it was on the ruler)
        if let (Some(b), Some(x)) = (before, p.tracks.get_mut(t).and_then(|x| x.regions.get_mut(r))) {
            x.start = b;
        }
    } else if keep {
        // everything else moves with the region
        let d = now as i64 - before.unwrap_or(now) as i64;
        for (ti, tr) in p.tracks.iter_mut().enumerate() {
            for (ri, rg) in tr.regions.iter_mut().enumerate() {
                if (ti, ri) != (t, r) {
                    rg.start = (rg.start as i64 + d).max(0) as u32;
                }
            }
            for l in tr.automation.iter_mut() {
                for pt in l.points.iter_mut() {
                    pt.0 = (pt.0 as i64 + d).max(0) as u32;
                }
            }
        }
    }
    app.after_edit();
}

/// Adapt behaviour: a region alone in its range carries its tempo changes when it moves, and
/// they go with it when it is trimmed or deleted. `range`: the region before; `to`: its start
/// after (None: deleted); `end`: its end after.
pub fn carry_tempo(p: &mut lg_core::Project, range: (u32, u32), to: Option<u32>, end: u32) {
    let (a, b) = range;
    let inside: Vec<(u32, f64)> = p.tempo_map.iter().copied().filter(|x| x.0 > a && x.0 < b).collect();
    if inside.is_empty() {
        return;
    }
    p.tempo_map.retain(|x| !(x.0 > a && x.0 < b));
    if let Some(s) = to {
        let d = s as i64 - a as i64;
        for (t, bpm) in inside {
            let n = (t as i64 + d).max(1) as u32;
            if n < end {
                p.tempo_map.push((n, bpm));
            }
        }
        p.tempo_map.sort_by_key(|x| x.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapt_drag_turns_tempo_red_and_sets_need_adapt_or_align() {
        let mut app = crate::tm::test_app();
        app.project.as_mut().unwrap().tracks.clear();
        let mut t = lg_core::Track::new("Inst", lg_core::TrackKind::Instrument);
        for s in [0u32, 3840] {
            t.regions.push(lg_core::Region { name: "r".into(), start: s, length: 7680, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        }
        app.project.as_mut().unwrap().tracks.push(t);
        app.drag = Some(crate::app::Drag::Region { track: 0, region: 1, from_tick: 0.0, start: 3840 });
        app.proj.0.insert(KEY.to_string(), "Keep Project Tempo".to_string());
        assert_eq!(drag_red(&app), None);
        assert!(!crate::stmulti::forms_set(&app, true));
        app.proj.0.insert(KEY.to_string(), "Adapt Project Tempo".to_string());
        assert_eq!(drag_red(&app), Some((3840, 11520)));
        // its left edge over the first region: the LCD tempo is red
        assert!(lcd_red(&app));
        app.project.as_mut().unwrap().tracks[0].regions[1].start = 7680;
        assert!(!lcd_red(&app));
        assert!(crate::stmulti::forms_set(&app, true));
        app.drag = None;
        assert_eq!(drag_red(&app), None);
    }

    #[test]
    fn copies_carry_tempo_and_downbeat_moves_unless_keep_off() {
        let mut p = crate::demo::song();
        p.tempo = 120.0;
        p.tempo_map = vec![(0, 120.0), (3840, 90.0), (7680, 120.0)];
        // the region over bars 2-3 (90 BPM) copied to bar 5
        copy_tempo(&mut p, (3840, 7680), 15360);
        assert_eq!(p.tempo_at(15360), 90.0);
        assert_eq!(p.tempo_at(15360 + 3839), 90.0);
        assert_eq!(p.tempo_at(15360 + 3840), 120.0);
        assert_eq!(p.tempo_at(3840), 90.0);
        assert!(!downbeat_moves(Mode::Keep, 0));
        assert!(downbeat_moves(Mode::Keep, 1));
        assert!(downbeat_moves(Mode::Auto, 0));
        assert!(downbeat_moves(Mode::Adapt, 0));
    }

    #[test]
    fn adapt_picks_up_imported_audio() {
        let mut app = crate::tm::test_app();
        app.project.as_mut().unwrap().tracks.clear();
        app.proj.0.insert(KEY.to_string(), "Adapt Project Tempo".to_string());
        follow_regions(&mut app);
        assert!(app.tm2.adapt.is_empty());
        let f = PathBuf::from("/nonexistent/imported.wav");
        let mut t = lg_core::Track::new("Audio", lg_core::TrackKind::Audio);
        t.regions.push(lg_core::Region { name: "r".into(), start: 0, length: 7680, notes: Vec::new(), audio: Some(lg_core::project::AudioRef { file: f.clone(), seconds: 4.0 }), muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        app.project.as_mut().unwrap().tracks.push(t);
        follow_regions(&mut app);
        assert_eq!(app.tm2.adapt, vec![f]);
    }

    #[test]
    fn tempo_curve_turns_orange_after_the_last_region_or_playhead() {
        let mut app = crate::tm::test_app();
        set_mode(&mut app, Mode::Keep);
        assert_eq!(new_recording_from(&app), None);
        app.proj.0.insert(KEY.to_string(), "Automatic Mode".to_string());
        assert_eq!(new_recording_from(&app), Some(app.position() as u32));
    }

    #[test]
    fn adapt_and_auto_decide_by_reference() {
        assert!(!adapts(Mode::Keep, false, false, false));
        assert!(adapts(Mode::Adapt, false, true, false));
        assert!(!adapts(Mode::Adapt, true, false, false), "the metronome is the reference");
        assert!(!adapts(Mode::Adapt, false, false, true), "an earlier recording's range");
        assert!(adapts(Mode::Auto, false, false, false));
        assert!(!adapts(Mode::Auto, false, true, false), "Cycle on: a reference");
        assert!(!adapts(Mode::Auto, true, false, false));
    }

    #[test]
    fn modes_and_average() {
        let mut app = crate::tm::test_app();
        assert_eq!(mode(&app), Mode::Auto);
        command(&mut app, "Set Smart Tempo Mode to Adapt");
        assert_eq!(mode(&app), Mode::Adapt);
        assert!(app.global_tracks && crate::globals::shown(&app, crate::globals::TEMPO));
        command(&mut app, "Toggle Smart Tempo Mode (Keep/Adapt)");
        assert_eq!(mode(&app), Mode::Keep);
        assert_eq!(average_bpm(&[0.0, 0.5, 1.0, 1.5], 4), Some(120.0));
    }

    #[test]
    fn tempo_changes_travel_with_the_region() {
        let mut p = crate::demo::empty();
        p.tempo_map = vec![(0, 120.0), (1000, 100.0), (5000, 90.0)];
        carry_tempo(&mut p, (500, 2000), Some(3500), 5000);
        assert_eq!(p.tempo_map, vec![(0, 120.0), (4000, 100.0), (5000, 90.0)]);
        carry_tempo(&mut p, (3500, 4500), None, 0);
        assert_eq!(p.tempo_map, vec![(0, 120.0), (5000, 90.0)]);
    }
}
