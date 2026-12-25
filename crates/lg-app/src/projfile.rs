//! The File menu's project side: Save (into the project's own .logicx or GarageBand .band),
//! Save As… / Save A Copy As…, Save as Template…, New from Template… (the template chooser),
//! Revert to ▸ (Saved, and Logic's Project File Backups made on every save), Project
//! Alternatives ▸ (New Alternative…, Edit Alternatives…: rename, open, delete; Export
//! Alternative as Project…; one item per alternative), Project Management ▸ (Clean Up…,
//! Consolidate…, Rename…, Show in Finder…) and the Project Settings window.
//!
//! Before writing, the app's own state that a project saves goes into the project (markers,
//! arrangement, auxes, groups, Channel EQ, audio regions' fades and file windows); lg-core's
//! save.rs and writeback.rs write it and say what they leave out, and Save says so.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::path::{Path, PathBuf};

use lg_core::package;
use lg_core::TrackKind;

use crate::app::App;

pub const COMMANDS: &[&str] = &[
    "Save",
    "Save As…",
    "Save A Copy As…",
    "Save Project as…",
    "Save as Template…",
    "New from Template…",
    "Revert to Saved",
    "Revert to Saved…",
    "Revert to",
    "New Alternative…",
    "New Project Alternative…",
    "Edit Alternatives…",
    "Edit Project Alternatives",
    "Export Alternative as Project…",
    "Project Alternatives",
    "Project Management",
    "Clean Up…",
    "Clean Up Project…",
    "Consolidate…",
    "Consolidate Project…",
    "Save and Clean Up Project",
    "Rename…",
    "Show in Finder…",
    "Project Settings",
    "Project Settings…",
    "Open Synchronization Project Settings…",
    "Open Metronome Project Settings…",
    "Open Recording Project Settings…",
    "Open Tuning Project Settings…",
    "Open Audio Project Settings…",
    "Open MIDI Project Settings…",
    "Open Score Project Settings…",
    "Open Movie Project Settings…",
    "Open Assets Project Settings…",
];



/// Something asked in a small window before it's done.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// A name for: a new alternative, a renamed alternative (its key), the renamed project.
    NewAlternative(String),
    RenameAlternative(u32, String),
    RenameProject(String),
    /// Delete an alternative (key, name).
    DeleteAlternative(u32, String),
    /// Clean Up: the unused files found.
    CleanUp(Vec<PathBuf>),
    /// Consolidate…: which asset types to copy into the project (audio files, Sampler audio
    /// files, Space Designer impulse responses, the movie file).
    Consolidate([bool; 7]),
    /// Save As… / Save A Copy As…: (a copy, organize as a folder instead of a package, the
    /// asset types to copy).
    SaveAs(bool, bool, [bool; 7]),
    /// Save first? before switching to an alternative (key) or reverting to a file.
    Switch(u32),
    /// Save first? before the project's windows close (Close Project, Alt-click on the close
    /// button).
    Close,
    /// Save first? before the app quits (Quit, the window's close button): the project's changes.
    Quit,
    /// Save first? before a new alternative is made (the name follows).
    BeforeAlternative(String),
}

#[derive(Default)]
pub struct State {
    /// Save as Template's dialog: the name, the folder ("" = the templates folder) and a new
    /// folder's name being typed.
    pub template: Option<(String, String, Option<String>)>,
    /// The template chooser is open; its selected entry.
    pub chooser: bool,
    pub pick: usize,
    pub ask: Option<Ask>,
    pub edit_alternatives: bool,
    /// The Project Settings window's pane (None: closed).
    pub settings: Option<String>,
    /// Assets ▸ Copy audio files into project (Save consolidates first).
    pub copy_assets: bool,
    /// A GarageBand .band open: its package (Save writes its projectData).
    pub band: Option<PathBuf>,
    /// The open project was last saved by an older Logic (its version): it is converted, and
    /// the first Save asks where to save it (Package or Folder), as Logic's.
    pub older: Option<(u32, u32)>,
    /// The app's mixer as opened (sends, outputs): Save tells when they changed.
    opened_sends: String,
    pub(crate) opened_outputs: String,
    /// What the last save couldn't write.
    pub last_left_out: Vec<String>,
    /// The first save of a project made here (newproj.rs): no backups of the template, the
    /// region model taken out after the save, what laying it onto the template couldn't keep.
    pub fresh: bool,
    pub fresh_model: Option<u32>,
    pub fresh_left: Vec<String>,
    /// The alternative a GarageBand project was saved into as a Logic project: Studio keeps
    /// saving into the model as read, and each write is converted as Logic's own conversion
    /// leaves it (lg-core bandlogic.rs).
    pub band_logic: Option<PathBuf>,
    /// Close Project's Save on a project made here: close once the Save dialog has saved it.
    pub close_after_save: bool,
    /// Quit's Save on a project made here: quit once the Save dialog has saved it.
    pub quit_after_save: bool,
    /// The Save question was answered: the next close request really quits.
    pub quit_ok: bool,
}

// --- open ----------------------------------------------------------------------------------------

/// After a project opens (App::open_path): the alternative it opened with, GarageBand's
/// package, and what the app keeps beside the project taken from it.
pub fn after_open(app: &mut App, path: &Path) {
    app.pf.band = None;
    app.pf.copy_assets = true;
    let is_band = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("band")) || path.join("projectData").is_file();
    if is_band {
        let data = lg_core::bandsave::model_bytes(path);
        app.file = data.map(|d| (path.to_path_buf(), d));
        app.pf.band = Some(path.to_path_buf());
    } else {
        let pkg = lg_core::project::package_of(path);
        if let Some(a) = package::active(&pkg) {
            app.file = std::fs::read(a.dir.join("ProjectData")).ok().map(|d| (a.dir, d));
        }
    }
    // (Studio's settings now live in the package: an older version's come in from ~/.config)
    if let Some((alt, _)) = app.file.as_ref() {
        crate::hosting::adopt_legacy_sidecars(alt);
    }
    take_from_project(app);
    crate::hosting::after_open(app);
    crate::projsettings::after_open(app);
    crate::arranging::after_open(app);
    crate::regionparams::after_open(app);
    crate::samplerproj::after_open(app);
    crate::scorefile::after_open(app);
    crate::tm::after_open(app);
    crate::playsurface::after_open(app);
    crate::cyclefile::after_open(app);
    crate::transportx::after_open(app);
    app.pf.older = package(app).and_then(|pkg| crate::aloops::saved_by(&pkg)).filter(|v| is_older(*v));
    if let Some((a, b)) = app.pf.older {
        app.tell(format!("Converted from Logic Pro {a}.{b}: a project saved now opens in this version only"));
    }
    crate::autosave::after_open(app);
    // (a GarageBand project: the Save dialog asks where the new Logic project goes)
    if is_band && !app.automated {
        save_as(app, false);
    }
    crate::undohist::after_open(app);
    crate::assetcopy::after_open(app);
    crate::midiproj::after_open(app);
    crate::envhub::after_open(app);
    crate::dynload::after_open(app);
}

/// Echoes' own settings for the project (its folder in the package, which Logic ignores: effects
/// the Logic file can't take, hosted plug-ins, track and region extras…), written for the
/// project data `app.file` names. Save writes them; so does autosave, beside its copy.
pub(crate) fn write_extras(app: &mut App) {
    crate::hosting::save_sidecar(app);
    crate::arranging::save_sidecar(app);
    crate::regionparams::save_sidecar(app);
    crate::scorefile::save_sidecar(app);
    crate::tm::save_sidecar(app);
    crate::playsurface::save_sidecar(app);
    crate::cyclefile::save_sidecar(app);
}

/// Those settings read back onto the open project (after opening, reverting, an autosave used).
pub(crate) fn read_extras(app: &mut App) {
    crate::hosting::after_open(app);
    crate::arranging::after_open(app);
    crate::regionparams::after_open(app);
    crate::scorefile::after_open(app);
    crate::tm::after_open(app);
    crate::playsurface::after_open(app);
    crate::cyclefile::after_open(app);
}

/// The app's side of what the project holds: markers, arrangement, audio regions' extras.
fn take_from_project(app: &mut App) {
    let Some(p) = app.project.as_ref() else { return };
    app.markers = p.markers.clone();
    app.arrangement = p.arrangement.clone();
    let mut extras = Vec::new();
    for (t, tr) in p.tracks.iter().enumerate() {
        for (r, rg) in tr.regions.iter().enumerate() {
            let Some(a) = &rg.audio else { continue };
            let pr = rg.props;
            if pr.fade_in != (0, 0) || pr.fade_out != (0, 0) || pr.audio_offset != 0 {
                let fades = lg_audio::fade::RegionFades { in_ms: pr.fade_in.0, in_curve: pr.fade_in.1, out_ms: pr.fade_out.0, out_curve: pr.fade_out.1, ..Default::default() };
                extras.push(((t, r), crate::audioedit::RegionAudio { file: a.file.clone(), offset: pr.audio_offset as usize, fades, ..Default::default() }));
            }
        }
    }
    for (k, v) in extras {
        app.audio_edit.regions.insert(k, v);
    }
    app.pf.opened_sends = format!("{:?}", sorted(&app.sends));
    app.pf.opened_outputs = format!("{:?}", sorted(&app.mix.outputs));
}

/// The outputs as opened (surround.rs sets surround outputs after reading the project).
pub fn outputs_opened(app: &mut App) {
    app.pf.opened_outputs = format!("{:?}", sorted(&app.mix.outputs));
}

fn sorted<V: std::fmt::Debug>(m: &std::collections::HashMap<usize, V>) -> Vec<(usize, String)> {
    let mut v: Vec<(usize, String)> = m.iter().map(|(k, x)| (*k, format!("{x:?}"))).collect();
    v.sort();
    v
}

// --- save ----------------------------------------------------------------------------------------

/// The app's state a project saves, into the project; returns what the app holds that Save
/// can't write.
pub fn give_to_project(app: &mut App) -> Vec<String> {
    let mut left = Vec::new();
    let sends_changed = format!("{:?}", sorted(&app.sends)) != app.pf.opened_sends;
    let sends = app.sends.clone();
    if format!("{:?}", sorted(&app.mix.outputs)) != app.pf.opened_outputs {
        left.push("track outputs".to_string());
    }
    if !app.mix.vcas.is_empty() {
        left.push("VCAs".to_string());
    }
    let markers = app.markers.clone();
    let arrangement = app.arrangement.clone();
    let auxes = app.auxes.clone();
    let groups = app.mix.groups.clone();
    let group_of = app.mix.group_of.clone();
    let eqs = app.eqs.clone();
    let extras = app.audio_edit.regions.clone();
    // Smart Controls re-mapped here (smartmap.rs writes re-maps of mapped knobs)
    let (smart, smart_left) = crate::smartcontrols::remapped(app);
    left.extend(smart_left.into_iter().map(|t| format!("Smart Controls of “{t}” (a target Logic's file can't hold)")));
    // the Drummer edited here: its drummer (the region's character = Logic's style)
    let drum_styles: Vec<(usize, String)> = app.drum_params.iter().map(|((t, _), x)| (*t, x.character().id.to_string())).collect();
    // instruments edited here whose parameter ids aren't Logic's float indices (lg-synth
    // logic_ties): Logic's block as read with the edited tied floats written (the rest bit for
    // bit)
    let rate = crate::audio::rate() as f32;
    let inst_blocks: Vec<(usize, Vec<f32>)> = app.project.as_ref().map_or(Vec::new(), |p| {
        p.tracks.iter().enumerate().filter(|(t, _)| !app.instrument_choice.contains_key(t)).filter_map(|(t, tr)| {
            let edits = app.inst.params.get(&tr.extra.id)?;
            let u = tr.plugins.iter().find(|u| u.slot == 2 && !u.params.is_empty())?;
            let mut ins = crate::units::instrument(&u.name, rate)?;
            ins.load_floats(&u.params);
            for &(id, v) in edits {
                ins.set(id, v);
            }
            Some((t, ins.logic_floats(&u.params)?))
        }).collect()
    });
    // sampler-family / Alchemy slots edited here (lg-synth logic_state): Logic's saved state
    // with the edited controls patched in
    let state_blocks: Vec<(usize, Vec<u8>)> = app.project.as_ref().map_or(Vec::new(), |p| {
        p.tracks.iter().enumerate().filter(|(t, _)| !app.instrument_choice.contains_key(t)).filter_map(|(t, tr)| {
            let edits = app.inst.params.get(&tr.extra.id)?;
            let u = tr.plugins.iter().find(|u| u.slot == 2 && u.state.is_some())?;
            let (kind, st) = crate::units::logic_state(&app.instrument_for(t)?, u)?;
            let mut ins = crate::units::instrument(lg_synth::logic_state::standin_of(kind), rate)?;
            Some((t, lg_synth::logic_state::resave(ins.as_mut(), kind, &st, edits)))
        }).collect()
    });
    let Some(p) = app.project.as_mut() else { return left };
    for (t, st) in state_blocks {
        if let Some(u) = p.tracks.get_mut(t).and_then(|tr| tr.plugins.iter_mut().find(|u| u.slot == 2)) {
            if u.state.as_deref() != Some(&st) {
                u.state = Some(std::sync::Arc::new(st));
            }
        }
    }
    for (t, f) in inst_blocks {
        if let Some(u) = p.tracks.get_mut(t).and_then(|tr| tr.plugins.iter_mut().find(|u| u.slot == 2)) {
            u.params = f;
        }
    }
    p.markers = markers;
    p.arrangement = arrangement;
    for (t, list) in smart {
        let Some(tr) = p.tracks.get_mut(t) else { continue };
        for (k, x) in list {
            match tr.extra.smart_controls.iter_mut().find(|m| m.0 == k) {
                Some(m) => m.1 = x,
                None => tr.extra.smart_controls.push((k, x)),
            }
        }
    }
    for (t, style) in drum_styles {
        if let Some(tr) = p.tracks.get_mut(t).filter(|tr| tr.kind == lg_core::TrackKind::Drummer && tr.extra.drummer_style.is_some()) {
            tr.extra.drummer_style = Some(style);
        }
    }
    // take folders made here: their pieces are saved as the regions that play; Logic's folder
    // records (takerec.rs) need the takes' AIFF files and Logic's track sequence: not written
    // (folders read from the file, their takes from it, aren't made here: save.rs keeps them)
    let made = p.takes.iter().filter(|f| !f.takes.iter().any(|t| t.source.is_some())).count();
    if made > 0 {
        left.push(format!("{made} take folder(s) made here (saved as the regions they play)"));
    }
    // track colours (Assign Track Color: the header's colour = Logic's Envi palette index)
    for tr in p.tracks.iter_mut() {
        if let Some(c) = tr.extra.set.strip.color {
            tr.extra.color = Some(c);
        }
    }
    // sends: level and Pre fader of the file's own sends (lg-core writes them, N11 / N12);
    // new, removed or re-routed sends are named
    let mut new_buses: Vec<usize> = Vec::new();
    if sends_changed {
        let mut ok = true;
        for (t, list) in &sends {
            let Some(si) = p.mixer.track_strip.get(*t).copied().flatten() else { ok &= list.is_empty(); continue };
            let mine: Vec<usize> = (0..p.mixer.sends.len()).filter(|&k| p.mixer.sends[k].from == si).collect();
            if mine.len() > list.len() || mine.iter().zip(list).any(|(&k, x)| p.mixer.sends[k].bus != x.bus) {
                ok = false;
                continue;
            }
            for (&k, x) in mine.iter().zip(list) {
                p.mixer.sends[k].level_db = x.level_db;
                p.mixer.sends[k].pre = x.pre;
            }
            // sends added after the file's: lg-core writes each as Logic's N70 (the send, and the
            // aux Logic makes for a bus no aux takes in yet: newaux.rs)
            for x in &list[mine.len()..] {
                p.mixer.sends.push(lg_core::mixer::Send { from: si, bus: x.bus, level_db: x.level_db, pre: x.pre });
                new_buses.push(x.bus);
            }
        }
        if !ok {
            left.push("sends".to_string());
        }
    }
    // auxes: the ones read from the file, in their order
    let read = p.mixer.auxes();
    // (an aux made here for a new send's bus: Logic's file makes it with the send)
    let made = auxes.iter().skip(read.len()).filter(|a| !new_buses.contains(&a.bus)).count();
    if made > 0 {
        left.push(format!("{made} aux(es) made here"));
    }
    for (k, s) in read.into_iter().enumerate() {
        let Some(a) = auxes.get(k) else { continue };
        let st = &mut p.mixer.strips[s];
        st.volume_db = a.volume_db;
        st.pan = a.pan;
        st.mute = a.mute;
        st.solo = a.solo;
        let mut list: Vec<lg_core::plugin::Plugin> = st.plugins.iter().filter(|u| u.slot < 3 || u.name.is_empty()).cloned().collect();
        list.extend(a.inserts.iter().cloned());
        st.plugins = list;
    }
    // groups: membership by track, settings by group
    p.mixer.track_group = (0..p.tracks.len()).map(|t| group_of.get(&t).map_or(0, |g| *g as u8 + 1)).collect();
    for (k, g) in groups.iter().enumerate() {
        match p.mixer.groups.get_mut(k) {
            Some(x) => {
                x.mask = g.mask;
                x.name = g.name.clone();
            }
            None => p.mixer.groups.push(lg_core::mixer::Group { number: k as u8 + 1, name: g.name.clone(), mask: g.mask }),
        }
    }
    // Channel EQ: Logic's block is 8 × [on, frequency, gain, Q] (eq.rs reads it so)
    for (t, eq) in eqs {
        let Some(u) = p.tracks.get_mut(t).and_then(|tr| tr.plugins.iter_mut().find(|u| u.name == "Channel EQ")) else { continue };
        if u.params.len() < 32 || crate::eq::Params::from_logic(&u.params) == Some(eq) {
            continue;
        }
        for (i, b) in eq.bands.iter().enumerate() {
            u.params[4 * i..4 * i + 4].copy_from_slice(&[if b.on { 1.0 } else { 0.0 }, b.freq, b.gain, b.q]);
        }
        // Master Gain and the options Logic's block keeps (analyzer, Q-Couple, HQ …)
        if let Some(m) = u.params.get_mut(32) {
            *m = eq.master;
        }
        for (i, &id) in crate::eq::OPT_IDS.iter().enumerate() {
            if let Some(x) = u.params.get_mut(id as usize).filter(|_| id < 1000) {
                *x = eq.opts[i];
            }
        }
    }
    // audio regions: fades and where they start in their files
    for ((t, r), x) in extras {
        let Some(rg) = p.tracks.get_mut(t).and_then(|tr| tr.regions.get_mut(r)) else { continue };
        if rg.audio.as_ref().is_none_or(|a| a.file != x.file) {
            continue;
        }
        rg.props.fade_in = (x.fades.in_ms, x.fades.in_curve);
        rg.props.fade_out = (x.fades.out_ms, x.fades.out_curve);
        rg.props.audio_offset = x.offset as u32;
        if x.gain_db.abs() > 0.01 {
            left.push(format!("gain of region “{}”", rg.name));
        }
        if x.fades.out_type != Default::default() {
            left.push(format!("fade type of region “{}”", rg.name));
        }
        if !x.flex.is_empty() || x.reverse {
            left.push(format!("flex / reverse of region “{}”", rg.name));
        }
        // Flex Pitch: a note's pitch moved here onto Logic's own note record (flexrec.rs: f32 @32
        // the offset in semitones), the record found by where the note starts in the file and its
        // pitch; notes Logic's analysis hasn't got are named
        let edited: Vec<&lg_audio::flexpitch::Note> = x.pitch.iter().filter(|n| n.shift_cents.abs() > 0.5).collect();
        if !edited.is_empty() {
            let name = rg.name.clone();
            let folder = rg.source.map(|s| s.folder);
            let seq = folder.and_then(|f| p.flex.seqs.iter_mut().filter(|s| s.id == f && s.head.is_some()).last());
            let mut missed = seq.is_none();
            if let Some(sq) = seq {
                let mut any = false;
                for n in edited {
                    let k = sq.markers.iter().enumerate().filter(|(_, m)| m.detected_pitch() > 0.0 && (m.detected_pitch() - n.pitch).abs() < 1.0).min_by_key(|(_, m)| (m.src() as i64 - n.start as i64).abs()).filter(|(_, m)| (m.src() as i64 - n.start as i64).abs() < 4800).map(|(k, _)| k);
                    match k {
                        Some(k) if (sq.markers[k].pitch_offset() - n.shift_cents / 100.0).abs() > 0.001 => {
                            sq.markers[k].set_pitch_offset(n.shift_cents / 100.0);
                            any = true;
                        }
                        Some(_) => {}
                        None => missed = true,
                    }
                }
                if any {
                    sq.mark_pitch_edited();
                }
            }
            if missed {
                left.push(format!("Flex Pitch of region “{name}” (notes Logic's analysis hasn't got)"));
            }
        }
    }
    left
}

/// File ▸ Save (⌘S): the edits written into the project's own file; the alternative's
/// ProjectData goes into its Project File Backups first.
pub fn save(app: &mut App) {
    // (a project made here: the first Save asks where, as Logic's)
    if untitled(app) || app.pf.band.is_some() {
        // (a GarageBand project too: saved in Logic it becomes a Logic project)
        save_as(app, false);
        return;
    }
    crate::wavtempo::save_edits(app);
    crate::projsettings::save(app);
    crate::envhub::save(app);
    if app.project.is_none() || app.file.is_none() || app.demo {
        app.tell("The demo song can't be saved: open a Logic project (Ctrl+O)");
        return;
    }
    // (checks: LG_SAVE=1 lets a scripted run save its scratch copy)
    if app.automated && std::env::var_os("LG_SAVE").is_none() && !app.pf.fresh {
        return;
    }
    if app.pf.copy_assets && app.pf.band.is_none() {
        consolidate(app, true);
    }
    crate::screensets::remember(app);
    let mut left = std::mem::take(&mut app.pf.fresh_left);
    left.extend(give_to_project(app));
    if let Some(pkg) = app.pf.band.clone() {
        let p = app.project.clone().unwrap_or_default();
        match lg_core::bandsave::save(&p, &pkg) {
            Ok(s) => {
                left.extend(s.unsaved.iter().map(|n| format!("region “{n}”")));
                left.extend(s.unsaved_automation.clone());
                left.extend(s.left_out.clone());
                if let Some(p) = app.project.as_mut() {
                    for &(i, c, r) in &s.channels {
                        if let Some(t) = p.tracks.get_mut(i) {
                            t.channel = c;
                            t.row = r;
                        }
                    }
                }
                app.file = Some((pkg, s.data));
                app.dirty = false;
                crate::transportx::after_save(app);
                report(app, left);
            }
            Err(e) => app.tell(format!("Couldn't save: {e}")),
        }
        return;
    }
    let (Some(p), Some((alt, original))) = (app.project.as_ref(), app.file.as_ref()) else { return };
    let alt = alt.clone();
    match lg_core::save::save(p, original) {
        Ok(mut saved) => {
            // the Live Loops grid's cells written into the same bytes
            let (data, unsaved_cells) = crate::liveloops::save_into(app, &saved.data);
            saved.data = data;
            saved.unsaved.extend(unsaved_cells);
            if let Some(id) = app.pf.fresh_model.take() {
                saved.data = lg_core::newproj::drop_model(&saved.data, id);
            }
            // (a GarageBand project's model: what goes on disk is Logic's conversion of it)
            let written = match app.pf.band_logic.as_deref() == Some(alt.as_path()) {
                true => lg_core::bandlogic::for_logic(&saved.data).map(|x| x.0).unwrap_or_else(|_| saved.data.clone()),
                false => saved.data.clone(),
            };
            let target = alt.join("ProjectData");
            let first = alt.join("ProjectData.before-bramble");
            if !first.exists() && !app.pf.fresh {
                let _ = std::fs::copy(&target, &first);
            }
            if (saved.data != *original || !target.exists()) && !app.pf.fresh {
                // (Settings ▸ Project Handling ▸ Auto Backup)
                if let Some(keep) = crate::prefs::backups(&app.logic_settings) {
                    let _ = package::make_backup(&alt, keep);
                }
            }
            match lg_core::save::write_atomic(&target, &written) {
                Ok(()) => {
                    crate::autosave::clear(app);
                    if let Some(p) = app.project.as_ref() {
                        lg_core::save::update_metadata(&alt, p);
                    }
                    // the project's preview image (WindowImage.jpg), from the next frame
                    if !app.automated {
                        crate::windowimage::request(&app.ctx, &alt);
                    }
                    left.extend(saved.unsaved.iter().map(|n| format!("region “{n}”")));
                    left.extend(saved.unsaved_automation.clone());
                    left.extend(saved.left_out.clone());
                    // (tracks made here are in the file now: the next save finds them)
                    if let Some(p) = app.project.as_mut() {
                        for &(i, c, r) in &saved.channels {
                            if let Some(t) = p.tracks.get_mut(i) {
                                t.channel = c;
                                t.row = r;
                            }
                        }
                    }
                    crate::liveloops::after_save(app, &saved.data);
                    app.file = Some((alt, saved.data));
                    app.dirty = false;
                    crate::transportx::after_save(app);
                    report(app, left);
                }
                Err(e) => app.tell(format!("Couldn't save: {e}")),
            }
        }
        Err(e) => app.tell(format!("Couldn't save: {e}")),
    }
}

/// "Saved", or what the Logic file doesn't have yet.
fn report(app: &mut App, mut left: Vec<String>) {
    // (hosted CLAP / VST3 / LV2 plug-ins are kept in Studio's own settings)
    crate::hosting::saved_elsewhere(&mut left);
    crate::hosting::save_sidecar(app);
    crate::arranging::saved_elsewhere(&mut left);
    crate::arranging::save_sidecar(app);
    crate::regionparams::save_sidecar(app);
    crate::undohist::save(app);
    crate::samplerproj::save(app);
    crate::scorefile::save_sidecar(app);
    crate::assetcopy::save_sidecar(app);
    crate::tm::save_sidecar(app);
    crate::playsurface::save_sidecar(app);
    crate::cyclefile::save_sidecar(app);
    left.dedup();
    app.pf.last_left_out = left.clone();
    if left.is_empty() {
        app.tell("Saved");
        return;
    }
    let shown: Vec<String> = left.iter().take(4).cloned().collect();
    let more = if left.len() > 4 { format!(" and {} more (File ▸ Project Settings ▸ General)", left.len() - 4) } else { String::new() };
    app.tell(format!("Saved — not in the Logic file yet: {}{more}", shown.join(", ")));
}

/// Close Project (and closing all of the project's windows: Alt-click on the main window's
/// close button): unsaved changes ask Save / Don't Save / Cancel first.
pub fn close_asking(app: &mut App) {
    if needs_save_prompt(app.dirty, app.file.is_some() || untitled(app), app.demo) {
        app.pf.ask = Some(Ask::Close);
    } else {
        close_project(app);
    }
}

pub fn needs_save_prompt(dirty: bool, has_file: bool, demo: bool) -> bool {
    dirty && has_file && !demo
}

/// The project's windows close: the demo song takes its place.
pub fn close_project(app: &mut App) {
    app.stop();
    crate::audioedit::project_closed(app);
    app.set_project(crate::demo::song(), true);
}

/// The package the open project lives in (None: GarageBand, the demo, a new project).
fn package(app: &App) -> Option<PathBuf> {
    let (alt, _) = app.file.as_ref()?;
    if app.pf.band.is_some() {
        return None;
    }
    alt.parent().and_then(|a| a.parent()).map(Path::to_path_buf)
}

/// The Assets rows of Project Settings the Consolidate and Save As dialogs offer as checkboxes.
pub const ASSET_ROWS: [(&str, &str); 7] = [
    ("Audio files", "Assets /  / Copy audio files into project"),
    ("Sampler audio files", "Assets /  / Copy Sampler audio files into project"),
    ("Space Designer impulse responses", "Assets /  / Copy Space Designer impulse responses into project"),
    ("Movie file", "Assets /  / Copy movie file into project"),
    ("Alchemy audio files", crate::assetcopy::KEY_ALCHEMY),
    ("Ultrabeat audio files", crate::assetextra::KEY_ULTRABEAT),
    ("Logic Pro Library content", crate::assetextra::KEY_LIBRARY),
];

/// The checkboxes' starting values: the project's Assets settings.
fn asset_flags(v: &crate::projsettings::Values) -> [bool; 7] {
    std::array::from_fn(|i| v.on(ASSET_ROWS[i].1))
}

/// The dialog's choices kept as the project's Assets settings.
fn store_asset_flags(app: &mut App, f: [bool; 7]) {
    for (i, (_, k)) in ASSET_ROWS.iter().enumerate() {
        crate::projsettings::set(&mut app.proj, k, if f[i] { "1" } else { "0" });
    }
    app.pf.copy_assets = f[0];
}

/// Where Save As puts the project: a package is the `.logicx` itself; a folder is a plain
/// folder holding `<name>.logicx`.
fn save_dest(chosen: &Path, folder: bool) -> PathBuf {
    if !folder {
        return if chosen.extension().is_some_and(|e| e == "logicx") { chosen.to_path_buf() } else { chosen.with_extension("logicx") };
    }
    let dir = if chosen.extension().is_some_and(|e| e == "logicx") { chosen.with_extension("") } else { chosen.to_path_buf() };
    let name = dir.file_name().unwrap_or_default().to_os_string();
    let mut f = name;
    f.push(".logicx");
    dir.join(f)
}

/// A project last saved by a Logic before the current one (13).
pub fn is_older(v: (u32, u32)) -> bool {
    v.0 < 13
}

/// Save As… (the project moves to the copy) / Save A Copy As… (the copy is saved, the project
/// stays where it is): the whole package copied, then saved there.
pub fn save_as(app: &mut App, copy: bool) {
    // (a GarageBand project and a project made here are saved as a new Logic project)
    let new = untitled(app) || app.pf.band.is_some();
    if package(app).is_none() && !new {
        save(app);
        return;
    }
    if app.automated && std::env::var_os("LG_SAVE_AS").is_none() {
        return;
    }
    if let Some(d) = std::env::var_os("LG_SAVE_AS") {
        let dest = save_dest(&PathBuf::from(d), false);
        match package(app) {
            Some(pkg) => save_package_to(app, &pkg, &dest, copy),
            None => save_new_to(app, &dest, copy, false),
        }
        return;
    }
    // the dialog: Organize my project as Package / Folder, and the asset types to copy
    let flags = asset_flags(&app.proj);
    app.pf.ask = Some(Ask::SaveAs(copy, false, flags));
}

fn save_as_go(app: &mut App, copy: bool, folder: bool, flags: [bool; 7]) {
    let pkg = package(app);
    store_asset_flags(app, flags);
    let name = app.project.as_ref().map(|p| p.name.clone()).unwrap_or_default();
    let start = if untitled(app) || app.pf.band.is_some() { Some(default_dir()) } else { None };
    if let Some(d) = &start {
        let _ = std::fs::create_dir_all(d);
    }
    let mut dlg = kn_ui::files::FileDialog::new().set_title(if copy { "Save A Copy As" } else { "Save As" });
    if let Some(d) = start {
        dlg = dlg.set_directory(d);
    }
    let Some(d) = dlg.set_file_name(if folder { name } else { format!("{name}.logicx") }).save_file() else { return };
    let dest = save_dest(&d, folder);
    if folder {
        let _ = std::fs::create_dir_all(dest.parent().unwrap_or(Path::new(".")));
    }
    match pkg {
        Some(pkg) => save_package_to(app, &pkg, &dest, copy),
        None => save_new_to(app, &dest, copy, folder),
    }
    if app.pf.close_after_save {
        app.pf.close_after_save = false;
        if !untitled(app) && !app.dirty {
            close_project(app);
        }
    }
    if app.pf.quit_after_save {
        app.pf.quit_after_save = false;
        if !untitled(app) && !app.dirty {
            crate::quitask::quit_now(app);
        }
    }
}

/// A project made here (no Logic file yet), not the demo song.
pub fn untitled(app: &App) -> bool {
    app.project.is_some() && app.file.is_none() && !app.demo && app.pf.band.is_none()
}

/// Save As… for a project made here or a GarageBand project: a new Logic project at `dest`.
/// A project made here starts from the Logic-made template its tracks fit (lg-core newproj.rs)
/// and is saved into it as an opened project is; a GarageBand project's Logic model becomes
/// the new package's ProjectData. Save A Copy As… leaves the project as it was.
pub(crate) fn save_new_to(app: &mut App, dest: &Path, copy: bool, folder: bool) {
    if dest.exists() {
        app.tell(format!("{} exists: pick another name", dest.display()));
        return;
    }
    let Some(p) = app.project.clone() else { return };
    let keep = (app.project.clone(), app.file.clone(), app.pf.band.clone(), app.dirty, app.pf.opened_sends.clone(), app.pf.opened_outputs.clone());
    let name = dest.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Untitled".into());
    if app.pf.band.is_some() {
        let Some((_, model)) = app.file.clone() else { return };
        match lg_core::newproj::create_with_data(dest, &name, &model, lg_core::bandlogic::track_count(&p), folder, p.sample_rate) {
            Ok(alt) => {
                app.pf.band_logic = Some(alt.clone());
                app.file = Some((alt, model));
            }
            Err(e) => {
                app.tell(format!("Couldn't save: {e}"));
                return;
            }
        }
        app.pf.band = None;
    } else {
        let kinds: Vec<lg_core::TrackKind> = p.tracks.iter().map(|t| t.kind).collect();
        let midi = p.tracks.iter().any(|t| t.regions.iter().any(|r| r.audio.is_none()));
        let made = match lg_core::newproj::create(dest, &name, lg_core::newproj::choose(&kinds), folder, midi) {
            Ok(m) => m,
            Err(e) => {
                app.tell(format!("Couldn't save: {e}"));
                return;
            }
        };
        // (each track's sound as it plays now: the template gives tracks without a plug-in its
        // own instrument, so a default "Deluxe Classic" would come back as the template's; kept
        // as the track's choice, which the sidecar saves; issue 4)
        let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
        for t in 0..n {
            let bare = app.project.as_ref().is_some_and(|p| p.tracks[t].plugins.iter().all(|u| u.slot != 2));
            if bare && !app.instrument_choice.contains_key(&t) {
                if let Some(i) = app.instrument_for(t) {
                    app.instrument_choice.insert(t, i);
                }
            }
        }
        if let Some(pr) = app.project.as_mut() {
            app.pf.fresh_left = lg_core::newproj::adopt(pr, &made.template);
        }
        app.pf.fresh_model = made.model;
        // (made here, not in Logic: opening it again doesn't show the Plug-in Substitutions notice)
        crate::substitution::mark_made_here(&made.alt);
        app.file = Some((made.alt, made.data));
        // (nothing was read: every send made here is one the file doesn't have)
        app.pf.opened_sends = format!("{:?}", Vec::<(usize, String)>::new());
        app.pf.opened_outputs = format!("{:?}", sorted(&app.mix.outputs));
    }
    if let Some(pr) = app.project.as_mut() {
        pr.name = name.clone();
        pr.path = dest.to_path_buf();
    }
    app.pf.fresh = true;
    save(app);
    app.pf.fresh = false;
    app.pf.fresh_model = None;
    if !app.automated {
        crate::prefs::note_opened(dest);
    }
    if copy {
        (app.project, app.file, app.pf.band, app.dirty, app.pf.opened_sends, app.pf.opened_outputs) = keep;
        app.tell(format!("Saved a copy as {}", dest.file_name().unwrap_or_default().to_string_lossy()));
    }
}

fn save_package_to(app: &mut App, pkg: &Path, dest: &Path, copy: bool) {
    if dest.exists() {
        app.tell(format!("{} exists: pick another name", dest.display()));
        return;
    }
    if let Err(e) = package::copy_dir(pkg, dest) {
        app.tell(format!("Couldn't save: {e}"));
        return;
    }
    let Some((alt, data)) = app.file.clone() else { return };
    let rel = alt.strip_prefix(pkg).map(Path::to_path_buf).unwrap_or_default();
    let (keep_file, keep_project) = (app.file.clone(), app.project.as_ref().map(|p| (p.name.clone(), p.path.clone())));
    app.file = Some((dest.join(&rel), data));
    if let Some(pr) = app.project.as_mut() {
        pr.name = dest.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        pr.path = dest.to_path_buf();
    }
    // (the grid stays as it is, not re-read from the new path)
    crate::liveloops::keep_after_save_as(app);
    let dirty = app.dirty;
    save(app);
    if copy {
        // the project stays where it was, as edited as it was
        app.file = keep_file;
        if let (Some(pr), Some((n, p))) = (app.project.as_mut(), keep_project) {
            pr.name = n;
            pr.path = p;
        }
        app.dirty = dirty;
        app.tell(format!("Saved a copy as {}", dest.file_name().unwrap_or_default().to_string_lossy()));
    }
}

// --- templates -------------------------------------------------------------------------------

/// Studio's own templates folder (Save as Template… puts projects there).
fn templates_dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
    base.join("bramble-studio/Project Templates")
}

/// The user's own templates: Studio's folder and Logic's (when its templates were copied over).
fn my_templates() -> Vec<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let mut out = Vec::new();
    for d in [templates_dir(), home.join("Music/Audio Music Apps/Project Templates")] {
        out.extend(templates_in(&d));
    }
    out
}

/// The templates in a folder and its subfolders (Save as Template's Create Folder), the folder's
/// own first.
pub fn templates_in(d: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(d) else { return Vec::new() };
    let mut own: Vec<PathBuf> = Vec::new();
    let mut subs: Vec<PathBuf> = Vec::new();
    for p in rd.flatten().map(|e| e.path()) {
        if p.extension().is_some_and(|e| e == "logicx") {
            own.push(p);
        } else if p.is_dir() {
            subs.push(p);
        }
    }
    own.sort();
    subs.sort();
    for s in subs {
        let mut v: Vec<PathBuf> = std::fs::read_dir(&s).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "logicx")).collect()).unwrap_or_default();
        v.sort();
        own.extend(v);
    }
    own
}

/// The subfolders of the templates folder.
fn template_folders() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(templates_dir()).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir() && p.extension().is_none_or(|e| e != "logicx")).filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_string())).collect()).unwrap_or_default();
    v.sort();
    v
}

/// Studio's starting layouts (track kinds and names), after the kinds of layout Logic's New
/// Project templates set up.
pub const LAYOUTS: &[(&str, &[(&str, TrackKind)])] = &[
    ("Empty Project", &[("Deluxe Classic", TrackKind::Instrument)]),
    ("Songwriter", &[("SoCal", TrackKind::Drummer), ("Fingerstyle Bass", TrackKind::Instrument), ("Steinway Grand Piano", TrackKind::Instrument), ("Acoustic Guitar", TrackKind::Audio), ("Vocal", TrackKind::Audio)]),
    ("Electronic", &[("Drum Machine", TrackKind::Drummer), ("Synth Bass", TrackKind::Instrument), ("Lead Synth", TrackKind::Instrument), ("Pad", TrackKind::Instrument)]),
    ("Hip Hop", &[("Beat", TrackKind::Drummer), ("808 Bass", TrackKind::Instrument), ("Keys", TrackKind::Instrument), ("Vocal", TrackKind::Audio)]),
    ("Orchestral", &[("Strings", TrackKind::Instrument), ("Brass", TrackKind::Instrument), ("Woodwinds", TrackKind::Instrument), ("Timpani", TrackKind::Instrument), ("Harp", TrackKind::Instrument)]),
    ("Voice Memo", &[("Audio 1", TrackKind::Audio)]),
    // (New Project ▸ Live Loops: an empty project that opens in the Live Loops grid)
    ("Live Loops", &[("Deluxe Classic", TrackKind::Instrument)]),
];

/// The layout that opens in the Live Loops grid.
pub const LIVE_LOOPS_LAYOUT: &str = "Live Loops";

/// A new project laid out as `LAYOUTS[k]`.
pub fn layout_project(k: usize) -> lg_core::Project {
    let (name, tracks) = LAYOUTS.get(k).copied().unwrap_or(LAYOUTS[0]);
    let mut p = crate::demo::empty();
    p.name = if k == 0 { "Untitled".into() } else { format!("Untitled {name}") };
    p.tracks = tracks
        .iter()
        .enumerate()
        .map(|(i, (n, kind))| {
            let mut t = lg_core::Track::new(n, *kind);
            t.row = i as u32 + 1;
            t
        })
        .collect();
    p
}

/// New (⇧⌘N) / New from Template… (⌘N).
pub fn new_project(app: &mut App, cmd: &str) {
    app.stop();
    if cmd == "New" {
        app.set_project(crate::demo::empty(), false);
        app.file = None;
        app.pf.band = None;
        crate::screensets::new_project(app);
        crate::toolbar::restore_default_buttons(app);
    } else {
        app.pf.chooser = true;
    }
}

/// Where projects are saved by default: Studio's own folder, ~/Music/Bramble Studio (Logic uses ~/Music/Logic;
/// Studio keeps its own folder on purpose).
pub fn default_dir() -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    std::env::var_os("LG_PROJECTS").map(PathBuf::from).unwrap_or_else(|| home.join("Music/Bramble Studio"))
}

/// Opens a copy of a template package as a new, untitled project (so the template stays as
/// it is): in ~/Music/Bramble Studio.
fn from_template(app: &mut App, tpl: &Path) {
    let dir = default_dir();
    let _ = std::fs::create_dir_all(&dir);
    let dest = (1..1000).map(|n| dir.join(if n == 1 { "Untitled.logicx".to_string() } else { format!("Untitled {n}.logicx") })).find(|d| !d.exists()).unwrap_or_else(|| dir.join("Untitled.logicx"));
    if let Err(e) = package::copy_dir(tpl, &dest) {
        app.tell(format!("Couldn't open the template: {e}"));
        return;
    }
    let _ = package::rename(&dest, 0, &dest.file_stem().unwrap_or_default().to_string_lossy());
    crate::b28c::copy_sidecars(tpl, &dest);
    app.open_path(&dest);
}

/// Save as Template…: a copy of the project in Studio's templates folder.
fn save_as_template(app: &mut App) {
    if package(app).is_none() {
        app.tell("Only a Logic project (.logicx) can be saved as a template");
        return;
    }
    let name = app.project.as_ref().map(|p| p.name.clone()).unwrap_or_default();
    app.pf.template = Some((name, String::new(), None));
}

/// The Save as Template dialog: the name, the folder pop-up and Create Folder.
fn template_window(app: &mut App, ctx: &egui::Context) {
    let Some((mut name, mut folder, mut new_folder)) = app.pf.template.clone() else { return };
    let mut done: Option<bool> = None;
    egui::Window::new("Save as Template").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label("Save As:");
            ui.text_edit_singleline(&mut name);
        });
        ui.horizontal(|ui| {
            ui.label("Where:");
            egui::ComboBox::from_id_salt("tpl-folder").selected_text(if folder.is_empty() { "Project Templates".to_string() } else { folder.clone() }).show_ui(ui, |ui| {
                ui.selectable_value(&mut folder, String::new(), "Project Templates");
                for f in template_folders() {
                    ui.selectable_value(&mut folder, f.clone(), f);
                }
            });
        });
        if let Some(mut nf) = new_folder.clone() {
            let mut made = false;
            ui.horizontal(|ui| {
                ui.label("New Folder:");
                let te = ui.text_edit_singleline(&mut nf);
                if (ui.button("Create").clicked() || (te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))) && !nf.trim().is_empty() {
                    let n = nf.trim().replace('/', "-");
                    let _ = std::fs::create_dir_all(templates_dir().join(&n));
                    folder = n;
                    made = true;
                }
            });
            new_folder = if made { None } else { Some(nf) };
        }
        ui.horizontal(|ui| {
            if ui.button("Create Folder").clicked() && new_folder.is_none() {
                new_folder = Some("untitled folder".into());
            }
            if ui.button("Cancel").clicked() {
                done = Some(false);
            }
            if ui.button("Save").clicked() && !name.trim().is_empty() {
                done = Some(true);
            }
        });
    });
    app.pf.template = if done.is_some() { None } else { Some((name.clone(), folder.clone(), new_folder)) };
    if done == Some(true) {
        write_template(app, &name, &folder);
    }
}

fn write_template(app: &mut App, name: &str, folder: &str) {
    let Some(pkg) = package(app) else { return };
    let dir = if folder.is_empty() { templates_dir() } else { templates_dir().join(folder) };
    let dest = dir.join(format!("{}.logicx", name.trim().replace('/', "-")));
    let _ = std::fs::create_dir_all(&dir);
    if dest.exists() {
        let _ = std::fs::remove_dir_all(&dest);
    }
    save_package_to(app, &pkg, &dest, true);
    app.tell(format!("Saved as template “{}”", name.trim()));
}

// --- revert ----------------------------------------------------------------------------------

/// Reopens the alternative from `data` (the saved file, or a backup); the project's files stay
/// as they are until the next Save.
pub(crate) fn revert_to(app: &mut App, data: Vec<u8>, what: &str) {
    let Some((alt, _)) = app.file.clone() else { return };
    let Some(path) = app.project.as_ref().map(|p| p.path.clone()) else { return };
    if app.pf.band.is_some() {
        app.open_path(&path);
        return;
    }
    match lg_core::project::open_alternative(&path, &alt, &data) {
        Ok(p) => {
            app.stop();
            app.set_project(p, false);
            // (Echoes' own settings too: an autosave's from beside it, else the last save's;
            // without them the effects the Logic file can't take were lost, issue 4)
            let auto = crate::autosave::file_of(&alt).parent().map(Path::to_path_buf).filter(|d| what == "Autosave" && d.join(crate::hosting::OWN_DIR).is_dir());
            app.file = Some((auto.unwrap_or_else(|| alt.clone()), data.clone()));
            take_from_project(app);
            read_extras(app);
            // (Save writes onto the file as it is on disk)
            app.file = std::fs::read(alt.join("ProjectData")).ok().map(|d| (alt, d));
            app.dirty = what != "Saved";
            app.tell(format!("Reverted to {what}"));
        }
        Err(e) => app.tell(format!("Couldn't revert: {e}")),
    }
}

fn when(t: std::time::SystemTime) -> String {
    let secs = t.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    // (local time without a time zone database: UTC offset from the TZ environment isn't read)
    let days = secs.div_euclid(86400);
    let s = secs.rem_euclid(86400);
    let (y, m, d) = civil(days);
    format!("{m}/{d}/{:02}, {}:{:02}:{:02}", y % 100, s / 3600, (s / 60) % 60, s % 60)
}

/// Days since 1970-01-01 as (year, month, day).
fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, d)
}

// --- alternatives ----------------------------------------------------------------------------

fn open_key(app: &App) -> Option<u32> {
    app.file.as_ref().and_then(|(alt, _)| alt.file_name()?.to_str()?.parse().ok())
}

fn switch_alternative(app: &mut App, key: u32) {
    let Some(pkg) = package(app) else { return };
    let Some(a) = package::list(&pkg).into_iter().find(|a| a.key == key) else { return };
    let _ = package::set_active(&pkg, key);
    let path = app.project.as_ref().map(|p| p.path.clone()).unwrap_or(pkg);
    app.stop();
    app.open_path(&path);
    app.tell(format!("Alternative “{}”", a.name));
}

fn new_alternative(app: &mut App, name: &str) {
    let Some(pkg) = package(app) else { return };
    let Some((alt, _)) = app.file.clone() else { return };
    match package::new_alternative(&pkg, &alt, name) {
        Ok(a) => {
            // the edits so far are saved into the new alternative; the old one stays as saved
            if let Some((_, d)) = app.file.as_ref().map(|(_, d)| ((), d.clone())) {
                app.file = Some((a.dir.clone(), d));
            }
            save(app);
            app.tell(format!("Saved as new alternative “{name}”"));
        }
        Err(e) => app.tell(format!("Couldn't make the alternative: {e}")),
    }
}

// --- assets ----------------------------------------------------------------------------------

/// Consolidate…: audio files the regions use from outside the project are copied into its
/// audio folder (and the regions use the copies).
fn consolidate(app: &mut App, quiet: bool) {
    let library = app.proj.on(crate::assetextra::KEY_LIBRARY);
    consolidate_with(app, quiet, true, library);
}

/// `audio`: files outside the Sound Library are copied; `library`: Sound Library files are
/// (Assets ▸ Copy Logic Pro Library content into project).
fn consolidate_with(app: &mut App, quiet: bool, audio: bool, library: bool) {
    let Some(path) = app.project.as_ref().map(|p| p.path.clone()) else { return };
    if package(app).is_none() {
        return;
    }
    let dir = package::audio_dir(&path);
    let mut copied = 0;
    let mut failed = Vec::new();
    let Some(p) = app.project.as_mut() else { return };
    for r in p.tracks.iter_mut().flat_map(|t| t.regions.iter_mut()) {
        let Some(a) = r.audio.as_mut() else { continue };
        if a.file.starts_with(&dir) || !a.file.is_file() || !(if crate::assetextra::is_library(&a.file) { library } else { audio }) {
            continue;
        }
        let name = a.file.file_name().unwrap_or_default().to_os_string();
        let to = dir.join(&name);
        if !to.exists() {
            let _ = std::fs::create_dir_all(&dir);
            if let Err(e) = std::fs::copy(&a.file, &to) {
                failed.push(format!("{}: {e}", name.to_string_lossy()));
                continue;
            }
            copied += 1;
        }
        a.file = to;
    }
    if !quiet || !failed.is_empty() {
        let msg = if failed.is_empty() { format!("Consolidated: {copied} file(s) copied into the project") } else { format!("Couldn't copy {}", failed.join(", ")) };
        app.tell(msg);
    }
}

/// Clean Up…: the audio files no alternative and no region uses.
fn clean_up_candidates(app: &App) -> Vec<PathBuf> {
    let Some(p) = app.project.as_ref() else { return Vec::new() };
    let using: Vec<String> = p.tracks.iter().flat_map(|t| t.regions.iter()).filter_map(|r| r.audio.as_ref()?.file.file_name().map(|n| n.to_string_lossy().into_owned())).collect();
    package::unused_audio(&p.path, &using)
}

/// The Clean Up dialog's choices: files unticked (kept) and Delete Backups.
#[derive(Clone, Debug, Default)]
struct CleanUpChoice {
    kept: Vec<PathBuf>,
    backups: bool,
}

/// Every alternative's backup slots.
fn app_backups(app: &App) -> Vec<PathBuf> {
    let Some(pkg) = package(app) else { return Vec::new() };
    package::list(&pkg).into_iter().flat_map(|a| package::backups(&a.dir).into_iter().map(|b| b.0)).collect()
}

/// Moves files to the desktop's Trash (freedesktop: files + a .trashinfo), so Clean Up can be
/// undone by hand.
fn to_trash(files: &[PathBuf]) -> usize {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let trash = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/share")).join("Trash");
    let _ = std::fs::create_dir_all(trash.join("files"));
    let _ = std::fs::create_dir_all(trash.join("info"));
    let mut n = 0;
    for f in files {
        let name = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let dest = (0..1000).map(|k| if k == 0 { name.clone() } else { format!("{name}.{k}") }).find(|d| !trash.join("files").join(d).exists()).unwrap_or(name);
        let info = format!("[Trash Info]\nPath={}\nDeletionDate={}\n", f.display(), when(std::time::SystemTime::now()));
        if std::fs::rename(f, trash.join("files").join(&dest)).is_ok() {
            let _ = std::fs::write(trash.join("info").join(format!("{dest}.trashinfo")), info);
            n += 1;
        }
    }
    n
}

// --- commands --------------------------------------------------------------------------------

/// The commands above (App::key_command asks here first).
pub fn command(app: &mut App, name: &str) -> bool {
    match name {
        // (a converted older project: the first Save is a Save As, Package or Folder)
        "Save" if app.pf.older.is_some() && package(app).is_some() => {
            app.pf.older = None;
            save_as(app, false);
        }
        "Save" => save(app),
        "Save As…" | "Save Project as…" => save_as(app, false),
        "Save A Copy As…" => save_as(app, true),
        "Save as Template…" => save_as_template(app),
        "New from Template…" => new_project(app, name),
        "Revert to Saved" | "Revert to Saved…" | "Revert to" => {
            if let Some((alt, _)) = app.file.clone() {
                match std::fs::read(alt.join("ProjectData")) {
                    Ok(d) => revert_to(app, d, "Saved"),
                    Err(e) => app.tell(format!("Couldn't revert: {e}")),
                }
            }
        }
        "New Alternative…" | "New Project Alternative…" => {
            if let Some(pkg) = package(app) {
                let n = app.project.as_ref().map(|p| p.name.clone()).unwrap_or_default();
                // (the next free default name: "Song #1", "Song #2" …)
                let names: Vec<String> = package::list(&pkg).into_iter().map(|a| a.name).collect();
                let k = (1..).find(|k| !names.contains(&format!("{n} #{k}"))).unwrap_or(1);
                let name = format!("{n} #{k}");
                // (the Save dialog first when there are unsaved changes, then the name)
                app.pf.ask = Some(if app.dirty { Ask::BeforeAlternative(name) } else { Ask::NewAlternative(name) });
            }
        }
        "Edit Alternatives…" | "Edit Project Alternatives" | "Project Alternatives" => app.pf.edit_alternatives = package(app).is_some(),
        "Export Alternative as Project…" => {
            let (Some(pkg), Some(key)) = (package(app), open_key(app)) else { return true };
            if app.automated && std::env::var_os("LG_SAVE_AS").is_none() {
                return true;
            }
            let name = package::list(&pkg).into_iter().find(|a| a.key == key).map(|a| a.name).unwrap_or_default();
            let dest = std::env::var_os("LG_SAVE_AS").map(PathBuf::from).or_else(|| kn_ui::files::FileDialog::new().set_title("Export Alternative as Project").set_file_name(format!("{name}.logicx")).save_file());
            if let Some(d) = dest {
                let d = if d.extension().is_some_and(|e| e == "logicx") { d } else { d.with_extension("logicx") };
                match package::export(&pkg, key, &d) {
                    Ok(()) => app.tell(format!("Exported “{name}” as {}", d.file_name().unwrap_or_default().to_string_lossy())),
                    Err(e) => app.tell(format!("Couldn't export: {e}")),
                }
            }
        }
        "Clean Up…" | "Clean Up Project…" => {
            let c = clean_up_candidates(app);
            if c.is_empty() {
                app.tell("Clean Up: no unused audio files");
            } else {
                app.pf.ask = Some(Ask::CleanUp(c));
            }
        }
        "Save and Clean Up Project" => {
            save(app);
            let c = clean_up_candidates(app);
            if !c.is_empty() {
                app.pf.ask = Some(Ask::CleanUp(c));
            }
        }
        "Consolidate…" | "Consolidate Project…" => {
            if package(app).is_some() {
                app.pf.ask = Some(Ask::Consolidate(asset_flags(&app.proj)));
            }
        }
        "Rename…" => {
            if package(app).is_some() {
                let n = app.project.as_ref().map(|p| p.name.clone()).unwrap_or_default();
                app.pf.ask = Some(Ask::RenameProject(n));
            }
        }
        "Show in Finder…" => {
            if let Some(pkg) = package(app).or_else(|| app.pf.band.clone()) {
                if !app.automated {
                    let _ = std::process::Command::new("xdg-open").arg(pkg.parent().unwrap_or(&pkg)).spawn();
                }
            }
        }
        "Project Settings" | "Project Settings…" => app.pf.settings = Some("General".into()),
        n if n.starts_with("Open ") && n.ends_with(" Project Settings…") => {
            app.pf.settings = Some(n.trim_start_matches("Open ").trim_end_matches(" Project Settings…").to_string());
        }
        _ => return false,
    }
    true
}

/// The submenus that list what's on disk: Revert to ▸ (Saved, the backups), Project
/// Alternatives ▸ (one item per alternative), Project Settings ▸ (its panes). True: drawn here.
pub fn menu_ui(app: &mut App, ui: &mut egui::Ui, it: &crate::menus::Item) -> bool {
    match it.label.as_str() {
        "Revert to" => {
            let alt = app.file.as_ref().map(|f| f.0.clone());
            ui.add_enabled_ui(alt.is_some(), |ui| {
                ui.menu_button_fit("Revert to", |ui| {
                    ui.set_min_width(230.0);
                    let Some(alt) = alt else { return };
                    let saved = std::fs::metadata(alt.join("ProjectData")).and_then(|m| m.modified()).ok();
                    if ui.button(format!("Saved\t\t{}", saved.map(when).unwrap_or_default())).clicked() {
                        command(app, "Revert to Saved");
                        ui.close();
                    }
                    let b = package::backups(&alt);
                    if !b.is_empty() {
                        ui.separator();
                    }
                    for (slot, t) in b {
                        if ui.button(format!("Backup\t\t{}", when(t))).clicked() {
                            // (Logic asks first: the Revert to Backup dialog, confirmed with OK)
                            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique(REVERT_ASK), (slot.clone(), when(t))));
                            ui.close();
                        }
                    }
                });
            });
            true
        }
        "Project Alternatives" => {
            let pkg = package(app);
            ui.add_enabled_ui(pkg.is_some(), |ui| {
                ui.menu_button_fit("Project Alternatives", |ui| {
                    ui.set_min_width(230.0);
                    for c in it.children.iter().filter(|c| !c.separator) {
                        if ui.button(&c.label).clicked() {
                            command(app, &c.label);
                            ui.close();
                        }
                    }
                    let Some(pkg) = pkg else { return };
                    ui.separator();
                    let open = open_key(app);
                    for a in package::list(&pkg) {
                        let on = Some(a.key) == open;
                        if ui.button(format!("{} {}", if on { "✓" } else { "  " }, a.name)).clicked() && !on {
                            if app.dirty {
                                app.pf.ask = Some(Ask::Switch(a.key));
                            } else {
                                switch_alternative(app, a.key);
                            }
                            ui.close();
                        }
                    }
                });
            });
            true
        }
        "Project Settings" => {
            ui.menu_button_fit("Project Settings", |ui| {
                ui.set_min_width(200.0);
                for c in &it.children {
                    if c.separator {
                        ui.separator();
                        continue;
                    }
                    let pane = c.label.trim_end_matches('…').to_string();
                    if ui.button(&c.label).clicked() {
                        if crate::projsettings::PANES.contains(&pane.as_str()) {
                            app.pf.settings = Some(pane);
                        } else {
                            crate::projsettings::command(app, &c.label);
                        }
                        ui.close();
                    }
                }
            });
            true
        }
        _ => false,
    }
}

// --- windows ---------------------------------------------------------------------------------

/// The chooser, the asks, Edit Alternatives, Project Settings (App's frame calls this).
const REVERT_ASK: &str = "revert-to-backup";

/// The Revert to Backup dialog: "Revert to the backup of <date>?" with Cancel and OK.
fn revert_backup_dialog(app: &mut App, ctx: &egui::Context) {
    let key = egui::Id::unique(REVERT_ASK);
    let Some((slot, date)) = ctx.data(|d| d.get_temp::<(PathBuf, String)>(key)) else { return };
    let mut done = false;
    egui::Window::new("Revert to Backup").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        ui.label(format!("Do you want to revert the project to the backup of {date}?"));
        ui.label("Changes since then will be lost.");
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                done = true;
            }
            if ui.button("OK").clicked() {
                if let Ok(d) = std::fs::read(slot.join("ProjectData")) {
                    revert_to(app, d, &format!("the backup of {date}"));
                }
                done = true;
            }
        });
    });
    if done {
        ctx.data_mut(|d| d.remove::<(PathBuf, String)>(key));
    }
}

/// The Revert to Backup question for backup `slot` (from `date`).
pub fn ask_revert(ctx: &egui::Context, slot: PathBuf, date: String) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(REVERT_ASK), (slot, date)));
}

/// A backup's or file's date as the menus show it.
pub fn when_text(t: std::time::SystemTime) -> String {
    when(t)
}

pub fn windows(app: &mut App, ctx: &egui::Context) {
    revert_backup_dialog(app, ctx);
    crate::recentalt::show(app, ctx);
    chooser(app, ctx);
    template_window(app, ctx);
    ask(app, ctx);
    edit_alternatives(app, ctx);
    project_settings(app, ctx);
}

/// The Project Chooser's Details: what a new project starts with.
#[derive(Clone, Debug, PartialEq)]
pub struct Details {
    pub open: bool,
    pub tempo: f64,
    pub key: String,
    pub signature: (u8, u8),
    pub sample_rate: u32,
    taps: Vec<f64>,
    /// Use musical grid; Use Flex Time for imported audio; the frame rate; Spatial Audio (Dolby
    /// Atmos) and the surround format (None: stereo); the audio devices ("" = unchanged).
    pub musical_grid: bool,
    pub flex: bool,
    pub frame_rate: String,
    pub atmos: bool,
    pub surround: Option<lg_dsp::surround::Format>,
    pub input: String,
    pub output: String,
}

impl Default for Details {
    fn default() -> Self {
        Details { open: false, tempo: 120.0, key: "C major".into(), signature: (4, 4), sample_rate: 44_100, taps: Vec::new(), musical_grid: true, flex: false, frame_rate: "25".into(), atmos: false, surround: None, input: String::new(), output: String::new() }
    }
}

fn chooser_details(ctx: &egui::Context) -> Details {
    ctx.data(|m| m.get_temp::<Details>(egui::Id::new("pf-chooser-details"))).unwrap_or_default()
}

/// A new project from the chooser takes the Details' tempo, key, time signature and rate.
pub fn apply_details(p: &mut lg_core::Project, d: &Details) {
    p.tempo = d.tempo;
    if let Some(first) = p.tempo_map.first_mut() {
        first.1 = d.tempo;
    }
    p.key = d.key.clone();
    p.signature = d.signature;
    p.sample_rate = d.sample_rate;
}

/// The Details beyond the project file: musical grid, Flex for imported audio (Smart Tempo's
/// Set Imported Files To), frame rate, Spatial Audio / surround format, the audio devices.
pub fn apply_settings(app: &mut App, d: &Details) {
    let set = |app: &mut App, k: &str, v: &str| {
        app.proj.0.insert(k.to_string(), v.to_string());
    };
    set(app, "General /  / Use musical grid", if d.musical_grid { "1" } else { "0" });
    set(app, "Synchronization / General / Frame Rate:", &d.frame_rate);
    if d.flex {
        set(app, "Smart Tempo /  / Set Imported Files To:", "Flex On, Smart Tempo On");
    }
    if let Some(f) = d.surround {
        app.sur.format = f;
    }
    if d.atmos {
        crate::surround::set_atmos(app, true);
    }
    for (k, v) in [(crate::prefs::INPUT_DEVICE, &d.input), (crate::prefs::OUTPUT_DEVICE, &d.output)] {
        if !v.is_empty() {
            app.logic_settings.0.insert(k.to_string(), v.clone());
            app.logic_settings.save();
        }
    }
}

fn chooser(app: &mut App, ctx: &egui::Context) {
    if !app.pf.chooser {
        return;
    }
    let mut open = true;
    let mine = my_templates();
    let mut chosen: Option<usize> = None;
    let (mut open_path, mut demo): (Option<PathBuf>, bool) = (None, false);
    egui::Window::new("Choose a Project Template").open(&mut open).collapsible(false).resizable(false).default_width(520.0).show(ctx, |ui| {
        let total = LAYOUTS.len() + mine.len();
        // (the list at the left: New Project, Recent, Live Loops Grids, Project Templates, My
        // Templates, Demo Projects; the chosen group's items at the right)
        let cat_id = egui::Id::new("pf-chooser-cat");
        let mut cat: usize = ui.ctx().data(|d| d.get_temp(cat_id)).unwrap_or(0);
        ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(130.0);
            for (k, c) in crate::projpreview::CATEGORIES.iter().enumerate() {
                if ui.selectable_label(cat == k, *c).clicked() {
                    cat = k;
                    if let Some(first) = crate::projpreview::layouts_in(k, LAYOUTS.iter().map(|l| l.0)).first() {
                        app.pf.pick = *first;
                    } else if k == crate::projpreview::MY_TEMPLATES && !mine.is_empty() {
                        app.pf.pick = LAYOUTS.len();
                    }
                }
            }
        });
        // (a fixed-height divider: a plain vertical separator grows to the window's full height and
        // pushes Details off the bottom of the window)
        ui.add_sized([8.0, 240.0], egui::Separator::default().vertical());
        ui.vertical(|ui| {
        ui.set_min_width(360.0);
        ui.label(egui::RichText::new(crate::projpreview::CATEGORIES[cat]).font(crate::look::bold(13.0)));
        let shown = crate::projpreview::layouts_in(cat, LAYOUTS.iter().map(|l| l.0));
        if !shown.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for k in shown {
                let (name, tracks) = LAYOUTS[k];
                let r = ui.add(egui::Button::selectable(app.pf.pick == k, format!("{name}\n{} track{}", tracks.len(), if tracks.len() == 1 { "" } else { "s" })).min_size(egui::vec2(110.0, 54.0)));
                if r.clicked() {
                    app.pf.pick = k;
                }
                if r.double_clicked() {
                    chosen = Some(k);
                }
            }
        });
        }
        if cat == crate::projpreview::RECENT {
            if let Some(p) = crate::projpreview::recent_ui(app, ui) {
                open_path = Some(p);
            }
        }
        if cat == crate::projpreview::DEMO {
            let r = ui.add(egui::Button::selectable(true, "Studio Demo\nC – Am – F – G groove").min_size(egui::vec2(110.0, 54.0)));
            if r.double_clicked() {
                demo = true;
            }
            ui.label(egui::RichText::new("Double-click to open.").color(crate::look::text_dim()));
        }
        if cat == crate::projpreview::MY_TEMPLATES {
        if mine.is_empty() {
            ui.label(egui::RichText::new("None yet: File ▸ Save as Template… keeps a Logic project here.").color(crate::look::text_dim()));
        }
        // (templates in a subfolder under its name, below the others)
        let group_of = |m: &PathBuf| -> String {
            let parent = m.parent().map(Path::to_path_buf).unwrap_or_default();
            if parent == templates_dir() || parent.file_name().is_some_and(|n| n == "Project Templates") { String::new() } else { parent.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() }
        };
        let mut groups: Vec<String> = Vec::new();
        for m in &mine {
            let g = group_of(m);
            if !groups.contains(&g) {
                groups.push(g);
            }
        }
        for g in groups {
        if !g.is_empty() {
            ui.label(egui::RichText::new(&g).color(crate::look::text_dim()));
        }
        ui.horizontal_wrapped(|ui| {
            for (j, m) in mine.iter().enumerate().filter(|(_, m)| group_of(m) == g) {
                let k = LAYOUTS.len() + j;
                let r = ui.add(egui::Button::selectable(app.pf.pick == k, m.file_stem().unwrap_or_default().to_string_lossy()).min_size(egui::vec2(110.0, 54.0)));
                if r.clicked() {
                    app.pf.pick = k;
                }
                if r.double_clicked() {
                    chosen = Some(k);
                }
            }
        });
        }
        }
        });
        });
        ui.ctx().data_mut(|d| d.insert_temp(cat_id, cat));
        app.pf.pick = app.pf.pick.min(total.saturating_sub(1));
        ui.add_space(8.0);
        // Details (the disclosure triangle at the lower left): the new project's tempo, key,
        // time signature and sample rate
        let mut d = chooser_details(ctx);
        let tri = if d.open { "▾ Details" } else { "▸ Details" };
        if ui.add(egui::Button::new(tri).frame(false)).clicked() {
            d.open = !d.open;
        }
        if d.open {
            egui::Grid::new("pf-details").num_columns(2).spacing(egui::vec2(10.0, 6.0)).show(ui, |ui| {
                ui.label("Tempo");
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut d.tempo, 5.0..=990.0).logarithmic(true).show_value(false));
                    ui.add(egui::DragValue::new(&mut d.tempo).range(5.0..=990.0).speed(0.5).max_decimals(1));
                    if ui.button("Tap Tempo").clicked() {
                        let now = ui.input(|i| i.time);
                        d.taps.retain(|t| now - t < 2.0);
                        d.taps.push(now);
                        if let Some(bpm) = crate::nav::tap_tempo(&d.taps) {
                            d.tempo = bpm.clamp(5.0, 990.0);
                        }
                    }
                });
                ui.end_row();
                ui.label("Key Signature");
                egui::ComboBox::from_id_salt("pf-key").selected_text(d.key.clone()).height(300.0).show_ui(ui, |ui| {
                    for minor in [false, true] {
                        for root in ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"] {
                            let k = format!("{root} {}", if minor { "minor" } else { "major" });
                            ui.selectable_value(&mut d.key, k.clone(), k);
                        }
                    }
                });
                ui.end_row();
                ui.label("Time Signature");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut d.signature.0).range(1..=64));
                    // (Logic's up/down arrows beside the numerator)
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        if ui.small_button("▴").clicked() {
                            d.signature.0 = (d.signature.0 + 1).min(64);
                        }
                        if ui.small_button("▾").clicked() {
                            d.signature.0 = d.signature.0.saturating_sub(1).max(1);
                        }
                    });
                    ui.label("/");
                    egui::ComboBox::from_id_salt("pf-sigden").selected_text(d.signature.1.to_string()).width(44.0).show_ui(ui, |ui| {
                        for den in [2u8, 4, 8, 16, 32] {
                            ui.selectable_value(&mut d.signature.1, den, den.to_string());
                        }
                    });
                });
                ui.end_row();
                ui.label("Sample Rate");
                egui::ComboBox::from_id_salt("pf-rate").selected_text(format!("{:.1} kHz", d.sample_rate as f64 / 1000.0)).show_ui(ui, |ui| {
                    for r in [44_100u32, 48_000, 88_200, 96_000, 176_400, 192_000] {
                        ui.selectable_value(&mut d.sample_rate, r, format!("{:.1} kHz", r as f64 / 1000.0));
                    }
                });
                ui.end_row();
                ui.label("");
                ui.vertical(|ui| {
                    ui.checkbox(&mut d.musical_grid, "Use musical grid");
                    ui.checkbox(&mut d.flex, "Use Flex Time for imported audio");
                });
                ui.end_row();
                ui.label("Frame Rate");
                egui::ComboBox::from_id_salt("pf-fps").selected_text(d.frame_rate.clone()).show_ui(ui, |ui| {
                    for r in ["23.976", "24", "25", "29.97d", "29.97", "30d", "30", "50", "59.94d", "59.94", "60d", "60"] {
                        ui.selectable_value(&mut d.frame_rate, r.to_string(), r);
                    }
                });
                ui.end_row();
                ui.label("Spatial Audio");
                egui::ComboBox::from_id_salt("pf-atmos").selected_text(if d.atmos { "Dolby Atmos" } else { "Off" }).show_ui(ui, |ui| {
                    ui.selectable_value(&mut d.atmos, false, "Off");
                    ui.selectable_value(&mut d.atmos, true, "Dolby Atmos");
                });
                ui.end_row();
                ui.label("Surround Format");
                egui::ComboBox::from_id_salt("pf-sur").selected_text(d.surround.map_or("Stereo", |f| f.name())).show_ui(ui, |ui| {
                    ui.selectable_value(&mut d.surround, None, "Stereo");
                    let list: Vec<lg_dsp::surround::Format> = if d.atmos { lg_dsp::surround::Format::ATMOS_BEDS.to_vec() } else { lg_dsp::surround::Format::ALL.to_vec() };
                    for f in list {
                        ui.selectable_value(&mut d.surround, Some(f), f.name());
                    }
                });
                ui.end_row();
                for (label, out) in [("Input Device", false), ("Output Device", true)] {
                    ui.label(label);
                    let cur = if out { &mut d.output } else { &mut d.input };
                    let shown = if cur.is_empty() { "System Default".to_string() } else { cur.clone() };
                    egui::ComboBox::from_id_salt(("pf-dev", out)).selected_text(shown).width(200.0).show_ui(ui, |ui| {
                        ui.selectable_value(cur, "System Default".to_string(), "System Default");
                        for dname in crate::prefs::devices(out).into_iter().filter(|n| n != "System Default") {
                            ui.selectable_value(cur, dname.clone(), dname);
                        }
                    });
                    ui.end_row();
                }
            });
        }
        ctx.data_mut(|m| m.insert_temp(egui::Id::new("pf-chooser-details"), d));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            // (at the lower left: the Sound Library in the Browser)
            if ui.button("Get More Sounds").clicked() {
                app.pf.chooser = false;
                app.show_browser = true;
                app.br.view = crate::browser::Cat::SoundLibrary;
            }
            if ui.button("Open an existing project…").clicked() {
                app.pf.chooser = false;
                app.open_dialog();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Choose").clicked() {
                    chosen = Some(app.pf.pick);
                }
                if ui.button("Cancel").clicked() {
                    app.pf.chooser = false;
                }
            });
        });
    });
    if let Some(p) = open_path {
        app.pf.chooser = false;
        app.preview.stop();
        app.open_path(&p);
    } else if demo {
        app.pf.chooser = false;
        app.stop();
        app.set_project(crate::demo::song(), true);
        app.file = None;
        app.pf.band = None;
        app.dirty = false;
    } else if let Some(k) = chosen {
        app.pf.chooser = false;
        if k < LAYOUTS.len() {
            app.stop();
            let mut p = layout_project(k);
            let det = chooser_details(ctx);
            apply_details(&mut p, &det);
            app.set_project(p, false);
            apply_settings(app, &det);
            app.file = None;
            app.pf.band = None;
            app.dirty = false;
            if LAYOUTS[k].0 == LIVE_LOOPS_LAYOUT {
                app.live_loops.view = crate::liveloops::View::GridOnly;
            }
        } else if let Some(t) = mine.get(k - LAYOUTS.len()).cloned() {
            from_template(app, &t);
        }
    }
    if !open {
        app.pf.chooser = false;
    }
}

fn ask(app: &mut App, ctx: &egui::Context) {
    let Some(mut q) = app.pf.ask.clone() else { return };
    let mut done: Option<bool> = None;
    let title = match &q {
        Ask::NewAlternative(_) => "Save as new Alternative",
        Ask::RenameAlternative(..) => "Rename Alternative",
        Ask::RenameProject(_) => "Rename Project",
        Ask::DeleteAlternative(..) => "Delete Alternative",
        Ask::CleanUp(_) => "Clean Up Project",
        Ask::Switch(_) | Ask::Close | Ask::Quit | Ask::BeforeAlternative(_) => "Save changes?",
        Ask::Consolidate(_) => "Consolidate Project",
        Ask::SaveAs(copy, ..) => if *copy { "Save A Copy As" } else { "Save As" },
    };
    egui::Window::new(title).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
        match &mut q {
            Ask::NewAlternative(n) | Ask::RenameAlternative(_, n) | Ask::RenameProject(n) => {
                let r = ui.text_edit_singleline(n);
                r.request_focus();
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    done = Some(true);
                }
            }
            Ask::DeleteAlternative(_, n) => {
                ui.label(format!("Delete the alternative “{n}”? Its folder is removed from the project; this can't be undone."));
            }
            Ask::CleanUp(files) => {
                // (each file with its Delete box: untick to keep it; and the backups)
                let mut cu: CleanUpChoice = ctx.data(|d| d.get_temp(egui::Id::new("pf-cleanup"))).unwrap_or_default();
                ui.label(format!("{} audio file(s) aren't used or referenced by any alternative. Move the ticked ones to the Trash?", files.len()));
                egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                    for f in files.iter() {
                        let mut del = !cu.kept.contains(f);
                        if ui.checkbox(&mut del, f.file_name().unwrap_or_default().to_string_lossy()).changed() {
                            if del {
                                cu.kept.retain(|k| k != f);
                            } else {
                                cu.kept.push(f.clone());
                            }
                        }
                    }
                });
                let n_backups = app_backups(app).len();
                ui.add_enabled(n_backups > 0, egui::Checkbox::new(&mut cu.backups, format!("Delete Backups ({n_backups}, all alternatives)")));
                ctx.data_mut(|d| d.insert_temp(egui::Id::new("pf-cleanup"), cu));
            }
            Ask::Switch(_) => {
                ui.label("Save the changes to this alternative before opening the other one?");
            }
            Ask::Close => {
                ui.label("Do you want to save the changes made to this project before it closes?");
            }
            Ask::Quit => {
                ui.label("Do you want to save the changes made to this project before quitting?");
            }
            Ask::BeforeAlternative(_) => {
                ui.label("Do you want to save the changes made to this project before creating the alternative?");
            }
            Ask::Consolidate(f) => {
                ui.label("Copy these file types into the project:");
                for (i, (n, _)) in ASSET_ROWS.iter().enumerate() {
                    ui.checkbox(&mut f[i], *n);
                }
            }
            Ask::SaveAs(_, folder, f) => {
                ui.label("Organize my project as:");
                ui.horizontal(|ui| {
                    ui.radio_value(folder, false, "Package");
                    ui.radio_value(folder, true, "Folder");
                });
                ui.separator();
                ui.label("Copy these asset types into the project:");
                for (i, (n, _)) in ASSET_ROWS.iter().enumerate() {
                    ui.checkbox(&mut f[i], *n);
                }
            }
        }
        ui.horizontal(|ui| {
            let ok = match &q {
                Ask::DeleteAlternative(..) => "Delete",
                Ask::CleanUp(_) => "Move to Trash",
                Ask::Switch(_) | Ask::Close | Ask::Quit | Ask::BeforeAlternative(_) => "Save",
                Ask::NewAlternative(_) => "Save",
                _ => "OK",
            };
            if ui.button(ok).clicked() {
                done = Some(true);
            }
            if matches!(q, Ask::Switch(_) | Ask::Close | Ask::Quit | Ask::BeforeAlternative(_)) && ui.button("Don't Save").clicked() {
                done = Some(false);
            }
            if ui.button("Cancel").clicked() {
                app.pf.ask = None;
                app.pf.close_after_save = false;
                app.pf.quit_after_save = false;
            }
        });
    });
    if app.pf.ask.is_none() {
        return;
    }
    app.pf.ask = Some(q.clone());
    let Some(yes) = done else { return };
    app.pf.ask = None;
    let pkg = package(app);
    match q {
        Ask::NewAlternative(n) if !n.trim().is_empty() => new_alternative(app, n.trim()),
        Ask::RenameAlternative(k, n) if !n.trim().is_empty() => {
            if let Some(pkg) = pkg {
                if let Err(e) = package::rename(&pkg, k, n.trim()) {
                    app.tell(format!("Couldn't rename: {e}"));
                }
            }
        }
        Ask::RenameProject(n) if !n.trim().is_empty() => {
            if let Some(pkg) = pkg {
                save(app);
                match package::rename_package(&pkg, n.trim()) {
                    Ok(dest) => app.open_path(&dest),
                    Err(e) => app.tell(format!("Couldn't rename: {e}")),
                }
            }
        }
        Ask::DeleteAlternative(k, _) => {
            if let (Some(pkg), Some(open)) = (pkg, open_key(app)) {
                if let Err(e) = package::delete(&pkg, k, open) {
                    app.tell(format!("Couldn't delete: {e}"));
                }
            }
        }
        Ask::CleanUp(files) => {
            let cu: CleanUpChoice = app.ctx.data_mut(|d| d.remove_temp(egui::Id::new("pf-cleanup"))).unwrap_or_default();
            let chosen: Vec<PathBuf> = files.into_iter().filter(|f| !cu.kept.contains(f)).collect();
            let n = to_trash(&chosen);
            let b = if cu.backups { to_trash(&app_backups(app)) } else { 0 };
            app.tell(format!("Clean Up: {n} unused file(s){} moved to the Trash", if b > 0 { format!(" and {b} backup(s)") } else { String::new() }));
        }
        Ask::Switch(k) => {
            if yes {
                save(app);
            }
            switch_alternative(app, k);
        }
        Ask::Close => {
            if yes && untitled(app) {
                // (the Save dialog first; the project closes once it is saved)
                app.pf.close_after_save = true;
                save(app);
                return;
            }
            if yes {
                save(app);
            }
            close_project(app);
        }
        Ask::Consolidate(f) => {
            store_asset_flags(app, f);
            if f.iter().any(|x| *x) {
                // (audio files and Library content now; the instruments' samples and the impulse
                // responses go into the package with the sidecars)
                if f[0] || f[6] {
                    consolidate_with(app, false, f[0], f[6]);
                }
                if f[1] || f[2] || f[4] || f[5] || f[6] {
                    crate::assetcopy::save_sidecar(app);
                }
            } else {
                app.tell("Consolidate: no file types ticked");
            }
            app.dirty = true;
        }
        Ask::SaveAs(copy, folder, f) => save_as_go(app, copy, folder, f),
        Ask::Quit => {
            if yes && untitled(app) {
                app.pf.quit_after_save = true;
                save(app);
                return;
            }
            if yes {
                save(app);
            }
            crate::quitask::quit_now(app);
        }
        Ask::BeforeAlternative(name) => {
            if yes {
                save(app);
            }
            app.pf.ask = Some(Ask::NewAlternative(name));
        }
        _ => {}
    }
}

fn edit_alternatives(app: &mut App, ctx: &egui::Context) {
    if !app.pf.edit_alternatives {
        return;
    }
    let Some(pkg) = package(app) else {
        app.pf.edit_alternatives = false;
        return;
    };
    let open_now = open_key(app);
    let mut open = true;
    let mut action: Option<Ask> = None;
    let mut switch: Option<u32> = None;
    egui::Window::new("Edit Alternatives").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
        let all = package::list(&pkg);
        egui::Grid::new("alts").striped(true).show(ui, |ui| {
            for a in &all {
                let on = Some(a.key) == open_now;
                ui.label(if on { format!("✓ {}", a.name) } else { format!("   {}", a.name) });
                if ui.small_button("Rename…").clicked() {
                    action = Some(Ask::RenameAlternative(a.key, a.name.clone()));
                }
                if ui.add_enabled(!on, egui::Button::new("Open").small()).clicked() {
                    switch = Some(a.key);
                }
                if ui.add_enabled(!on && all.len() > 1, egui::Button::new("Delete…").small()).clicked() {
                    action = Some(Ask::DeleteAlternative(a.key, a.name.clone()));
                }
                ui.end_row();
            }
        });
    });
    if action.is_some() {
        app.pf.ask = action;
    }
    if let Some(k) = switch {
        if app.dirty {
            app.pf.ask = Some(Ask::Switch(k));
        } else {
            switch_alternative(app, k);
        }
    }
    if !open {
        app.pf.edit_alternatives = false;
    }
}

fn project_settings(app: &mut App, ctx: &egui::Context) {
    let Some(mut tab) = app.pf.settings.clone() else { return };
    let mut open = true;
    crate::projsettings::window(app, ctx, &mut tab, &mut open);
    app.pf.settings = open.then_some(tab);
}

/// Project Settings ▸ General: what the last Save couldn't write into the Logic file (Logic's
/// pane has only its options; the project's name, tempo, signature and key are in the window
/// title and the LCD, as in Logic).
pub fn general_info(app: &mut App, ui: &mut egui::Ui) {
    if !app.pf.last_left_out.is_empty() {
        ui.add_space(6.0);
        ui.label(egui::RichText::new("Not in the Logic file after the last save:").color(crate::look::text_dim()));
        egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
            for l in &app.pf.last_left_out {
                ui.label(format!("• {l}"));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("lg-pf-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A new project (Empty Project) with a 4-bar region "Scratch" of 8 notes, tempo 96, D minor.
    fn scratch_app() -> crate::app::App {
        let mut app = crate::tm::test_app();
        let mut p = super::layout_project(0);
        p.tempo = 96.0;
        p.tempo_map = vec![(0, 96.0)];
        p.key = "D minor".into();
        let notes: Vec<lg_core::events::Note> = (0..8).map(|i| lg_core::events::Note { channel: 0, pitch: 62 + i as u8, velocity: 90, pos: i * 1920, len: 480, muted: false }).collect();
        p.tracks[0].regions.push(lg_core::Region { name: "Scratch".into(), start: 0, length: 4 * 3840, notes, audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        app.set_project(p, false);
        app.file = None;
        app.pf.band = None;
        app.dirty = true;
        app
    }

    #[test]
    fn a_project_made_here_saves_as_a_logic_project() {
        let mut app = scratch_app();
        assert!(super::untitled(&app));
        let dir = tmp("new");
        let dest = dir.join("Song.logicx");
        super::save_new_to(&mut app, &dest, false, false);
        assert!(!super::untitled(&app), "it has its file now");
        assert!(!app.dirty);
        assert_eq!(app.project.as_ref().unwrap().name, "Song");
        let back = lg_core::open(&dest).unwrap();
        assert_eq!(back.tempo, 96.0);
        assert_eq!(back.key, "D minor");
        assert_eq!(back.tracks.len(), 1);
        assert_eq!(back.tracks[0].regions.len(), 1);
        assert_eq!(back.tracks[0].regions[0].name, "Scratch");
        assert_eq!(back.tracks[0].regions[0].notes.len(), 8);
        assert!(!dest.join("Alternatives/000/Project File Backups").exists(), "no backup of the template");
        assert!(!dest.join("Alternatives/000/ProjectData.before-bramble").exists());
        // the next Save writes into it as into any Logic project
        app.project.as_mut().unwrap().tempo = 100.0;
        app.project.as_mut().unwrap().tempo_map = vec![(0, 100.0)];
        super::save(&mut app);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn several_tracks_and_their_chosen_instruments_round_trip() {
        use lg_core::{Track, TrackKind};
        let mut app = crate::tm::test_app();
        let mut p = crate::demo::empty();
        let mk = |n: &str, k: TrackKind, row: u32, start: u32, pitch: u8| {
            let mut t = Track::new(n, k);
            t.row = row;
            let notes: Vec<lg_core::events::Note> = (0..4).map(|i| lg_core::events::Note { channel: 0, pitch: pitch + i as u8, velocity: 90, pos: i * 960, len: 480, muted: false }).collect();
            t.regions.push(lg_core::Region { name: format!("{n} R"), start, length: 3840, notes, audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
            t
        };
        p.tracks = vec![mk("Piano", TrackKind::Instrument, 1, 0, 60), mk("Bass", TrackKind::Instrument, 2, 3840, 36), mk("Synth", TrackKind::Instrument, 3, 7680, 72), mk("Pad", TrackKind::Instrument, 4, 0, 48)];
        app.set_project(p, false);
        app.instrument_choice.insert(1, "Fingerstyle Bass".into());
        app.instrument_choice.insert(3, "Alchemy".into());
        app.file = None;
        app.pf.band = None;
        app.dirty = true;
        let before = app.project.clone().unwrap();
        let dir = tmp("issue4");
        let dest = dir.join("Song.logicx");
        super::save_new_to(&mut app, &dest, false, false);
        let back = lg_core::open(&dest).unwrap();
        let sum = |p: &lg_core::Project| p.tracks.iter().map(|t| (t.name.clone(), format!("{:?}", t.kind), t.regions.iter().map(|r| (r.name.clone(), r.start, r.length, r.notes.iter().map(|n| (n.pitch, n.pos)).collect::<Vec<_>>())).collect::<Vec<_>>())).collect::<Vec<_>>();
        assert_eq!(sum(&back), sum(&before), "tracks and regions come back as saved");
        assert_eq!(crate::tm::sidecar_text(&app).lines().filter(|l| l.starts_with("inst\t")).count(), 4, "every track's sound, defaults too");
        // the instruments chosen here come back on reopening (issue 4)
        let mut b = crate::tm::test_app();
        b.set_project(lg_core::open(&dest).unwrap(), false);
        b.instrument_choice.clear();
        assert!(crate::tm::apply_sidecar(&mut b, &crate::tm::sidecar_text(&app)));
        assert_eq!(b.instrument_for(1).as_deref(), Some("Fingerstyle Bass"));
        assert_eq!(b.instrument_for(3).as_deref(), Some("Alchemy"));
        // then a normal Save after an edit, and open again
        app.project.as_mut().unwrap().tracks[2].regions[0].notes[0].pitch = 80;
        app.dirty = true;
        super::save(&mut app);
        let back2 = lg_core::open(&dest).unwrap();
        assert_eq!(sum(&back2)[2].2[0].3[0].0, 80);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Issue 4, the way a person does it: an empty project, tracks from the New Track dialog
    /// (software instrument, audio, Session Player drummer), regions, a patch chosen in the
    /// Library; Save As; then File > Open of the saved project in a fresh app.
    #[test]
    fn a_project_made_here_reopens_as_it_was() {
        use crate::newtrack::{create_tracks, Details, Main};
        let ctx = egui::Context::default();
        let mut app = crate::tm::test_app();
        app.set_project(crate::demo::empty(), false);
        app.file = None;
        app.pf.band = None;
        app.demo = false;
        create_tracks(&mut app, &ctx, &Details::default(), 2);
        let mut d = Details::default();
        d.main = Main::Audio;
        create_tracks(&mut app, &ctx, &d, 1);
        let mut d = Details::default();
        d.main = Main::Player;
        d.sub = 0;
        create_tracks(&mut app, &ctx, &d, 1);
        // (issue 4: a Guitar track's Pedalboard and amp, and an effect added in the Mixer)
        let mut d = Details::default();
        d.main = Main::Audio;
        d.sub = 1;
        d.load_default_patch = true;
        create_tracks(&mut app, &ctx, &d, 1);
        crate::mixstate::edit_inserts(&mut app, 0, |v| v.push(crate::mixstate::new_plugin("ChromaVerb")));
        let bar = app.bar_ticks();
        for (t, pitch) in [(0usize, 60u8), (1, 48), (2, 72)] {
            let notes: Vec<lg_core::events::Note> = (0..4).map(|i| lg_core::events::Note { channel: 0, pitch: pitch + i, velocity: 100, pos: (t as u32) * bar + i as u32 * 480, len: 400, muted: false }).collect();
            if let Some(tr) = app.project.as_mut().unwrap().tracks.get_mut(t) {
                if tr.kind == lg_core::TrackKind::Instrument {
                    tr.regions.push(lg_core::Region { name: format!("R{t}"), start: t as u32 * bar, length: bar, notes, audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
                }
            }
        }
        app.choose_patch(1, "Bass", "Fingerstyle Bass");
        app.after_edit();
        let sum = |a: &crate::app::App| {
            let p = a.project.as_ref().unwrap();
            p.tracks.iter().enumerate().map(|(i, t)| format!("{i}: {} {:?} inst={:?} fx={:?} regions={:?}", t.name, t.kind, a.instrument_for(i), crate::mixstate::inserts(a, i).iter().map(|u| u.name.clone()).collect::<Vec<_>>(), t.regions.iter().map(|r| (r.name.clone(), r.start, r.length, r.notes.len(), r.audio.is_some())).collect::<Vec<_>>())).collect::<Vec<_>>()
        };
        let before = sum(&app);
        let dir = tmp("issue4app");
        let dest = dir.join("My Song.logicx");
        super::save_new_to(&mut app, &dest, false, false);
        let after_save = sum(&app);
        let mut b = crate::tm::test_app();
        b.open_path(&dest);
        let reopened = sum(&b);
        eprintln!("BEFORE\n{}\nAFTER SAVE\n{}\nREOPENED\n{}", before.join("\n"), after_save.join("\n"), reopened.join("\n"));
        assert_eq!(after_save, before, "saving changes nothing in the open project");
        assert_eq!(reopened, before, "the saved project opens as it was");
        assert_eq!(b.drum_params.keys().any(|k| k.0 == 4), app.drum_params.keys().any(|k| k.0 == 4), "the drummer's settings come back");
        assert!(crate::substitution::rows(&b).iter().all(|r| r.kind == crate::substitution::Kind::Matched), "nothing to warn about: {:?}", crate::substitution::rows(&b));
        assert!(crate::substitution::made_here(&b) && !crate::substitution::worth_showing(&crate::substitution::rows(&b), true), "no Plug-in Substitutions notice for a project made here");
        assert!(dest.join("Alternatives/000").join(crate::hosting::OWN_DIR).join("hosted-plug-ins/settings.txt").is_file(), "Studio's settings inside the package");
        // and a second save + reopen (Save, not Save As)
        b.project.as_mut().unwrap().tracks[0].name = "Renamed".into();
        b.dirty = true;
        super::save(&mut b);
        let mut c = crate::tm::test_app();
        c.open_path(&dest);
        let second = sum(&c);
        eprintln!("SECOND REOPEN\n{}", second.join("\n"));
        let mut want = before.clone();
        want[0] = want[0].replacen("0: Deluxe Classic ", "0: Renamed ", 1);
        assert_eq!(second, want, "a later Save opens as it was too");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Issue 4 again (0.1.8): regions drawn as long loops, a Pedalboard that sometimes comes back
    /// and sometimes not. Several Save / reopen rounds, a Save As to a new name, loop flags too.
    #[test]
    fn many_rounds_keep_loops_and_the_pedalboard() {
        use crate::newtrack::{create_tracks, Details, Main};
        let ctx = egui::Context::default();
        let mut app = crate::tm::test_app();
        app.set_project(crate::demo::empty(), false);
        app.file = None;
        app.pf.band = None;
        app.demo = false;
        create_tracks(&mut app, &ctx, &Details::default(), 2);
        let mut d = Details::default();
        d.main = Main::Player;
        d.sub = 0;
        create_tracks(&mut app, &ctx, &d, 1);
        let mut d = Details::default();
        d.main = Main::Audio;
        d.sub = 1;
        d.load_default_patch = true;
        create_tracks(&mut app, &ctx, &d, 1);
        let bar = app.bar_ticks();
        for t in 0..2usize {
            let notes: Vec<lg_core::events::Note> = (0..4).map(|i| lg_core::events::Note { channel: 0, pitch: 60 + i, velocity: 100, pos: (t as u32) * bar + i as u32 * 480, len: 400, muted: false }).collect();
            app.project.as_mut().unwrap().tracks[t].regions.push(lg_core::Region { name: format!("R{t}"), start: t as u32 * bar, length: bar, notes, audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        }
        // (a looped region whose repetitions end at bar 4, and one looped to the end)
        {
            let tr = &mut app.project.as_mut().unwrap().tracks;
            tr[0].regions[0].props.looped = true;
            tr[0].regions[0].props.loop_to = 3 * bar;
            tr[1].regions[0].props.looped = true;
        }
        app.after_edit();
        let sum = |a: &crate::app::App| {
            let p = a.project.as_ref().unwrap();
            p.tracks.iter().enumerate().map(|(i, t)| format!("{i}: {:?} fx={:?} regions={:?}", t.kind, crate::mixstate::inserts(a, i).iter().map(|u| u.name.clone()).collect::<Vec<_>>(), t.regions.iter().map(|r| (r.start, r.length, r.props.looped, r.props.loop_to)).collect::<Vec<_>>())).collect::<Vec<_>>()
        };
        let before = sum(&app);
        eprintln!("BEFORE\n{}", before.join("\n"));
        let dir = tmp("issue4rounds");
        let dest = dir.join("Rounds.logicx");
        super::save_new_to(&mut app, &dest, false, false);
        let mut cur = app;
        let mut path = dest.clone();
        for round in 0..4 {
            let mut b = crate::tm::test_app();
            b.open_path(&path);
            let got = sum(&b);
            eprintln!("ROUND {round} ({})\n{}", path.display(), got.join("\n"));
            assert_eq!(got, before, "round {round}");
            b.dirty = true;
            if round == 1 {
                path = dir.join("Rounds 2.logicx");
                super::save_new_to(&mut b, &path, false, false);
            } else {
                super::save(&mut b);
            }
            cur = b;
        }
        let _ = cur;
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Issue 4 (0.1.8: "the Pedalboard sometimes loads, sometimes disappears"): an autosave and a
    /// revert brought the Logic file back without Echoes' own settings, so effects the Logic
    /// file can't take (a Pedalboard added after the last save, or any at all) were gone.
    #[test]
    fn autosave_and_revert_keep_the_pedalboard() {
        let mut app = crate::tm::test_app();
        app.set_project(crate::demo::empty(), false);
        app.file = None;
        app.pf.band = None;
        app.demo = false;
        let ctx = egui::Context::default();
        crate::newtrack::create_tracks(&mut app, &ctx, &crate::newtrack::Details::default(), 2);
        crate::mixstate::edit_inserts(&mut app, 0, |v| v.push(crate::mixstate::new_plugin("Pedalboard")));
        let dir = tmp("issue4auto");
        let dest = dir.join("Auto.logicx");
        save_new_to(&mut app, &dest, false, false);
        let fx = |a: &App, t: usize| crate::mixstate::inserts(a, t).iter().map(|u| u.name.clone()).collect::<Vec<_>>();
        // a Pedalboard on the second track too, not saved: autosave only
        crate::mixstate::edit_inserts(&mut app, 1, |v| v.push(crate::mixstate::new_plugin("Pedalboard")));
        app.dirty = true;
        app.automated = false;
        assert!(crate::autosave::write(&mut app));
        // reopened: the autosave is used
        let mut b = crate::tm::test_app();
        b.open_path(&dest);
        assert_eq!(fx(&b, 0), vec!["Pedalboard"], "the saved one");
        let (alt, _) = b.file.clone().unwrap();
        let data = std::fs::read(crate::autosave::file_of(&alt)).unwrap();
        revert_to(&mut b, data, "Autosave");
        assert_eq!((fx(&b, 0), fx(&b, 1)), (vec!["Pedalboard".to_string()], vec!["Pedalboard".to_string()]), "both, from the autosave");
        // Revert to Saved: the saved one stays
        let saved = std::fs::read(alt.join("ProjectData")).unwrap();
        revert_to(&mut b, saved, "Saved");
        assert_eq!((fx(&b, 0), fx(&b, 1)), (vec!["Pedalboard".to_string()], Vec::<String>::new()));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Issue 4 (0.1.9): the cycle area (the yellow strip, Logic's cycle locators) and Cycle on
    /// come back after Save and reopening, after Save As, and with an autosave used.
    #[test]
    fn cycle_range_survives_save_and_reopen() {
        let mut app = crate::tm::test_app();
        app.set_project(crate::demo::empty(), false);
        app.file = None;
        app.pf.band = None;
        app.demo = false;
        let ctx = egui::Context::default();
        crate::newtrack::create_tracks(&mut app, &ctx, &crate::newtrack::Details::default(), 1);
        let bar = app.bar_ticks();
        app.set_cycle((2 * bar, 6 * bar));
        if !app.cycle_on() {
            app.toggle_cycle();
        }
        let dir = tmp("issue4cycle");
        let dest = dir.join("Cycle.logicx");
        save_new_to(&mut app, &dest, false, false);
        let mut b = crate::tm::test_app();
        b.toggle_cycle();
        b.toggle_cycle();
        if b.cycle_on() {
            b.toggle_cycle();
        }
        b.open_path(&dest);
        assert_eq!((b.cycle, b.cycle_on()), ((2 * bar, 6 * bar), true), "Save, reopen");
        assert_eq!(b.engine_cycle(), Some((2 * bar, 6 * bar)), "the engine plays that cycle");
        // moved and turned off, saved again
        b.set_cycle((bar, 3 * bar));
        b.toggle_cycle();
        b.dirty = true;
        save(&mut b);
        let mut c = crate::tm::test_app();
        c.open_path(&dest);
        assert_eq!((c.cycle, c.cycle_on()), ((bar, 3 * bar), false), "Cycle off is kept too");
        // Save As to a new name
        c.set_cycle((4 * bar, 8 * bar));
        c.toggle_cycle();
        let other = dir.join("Cycle 2.logicx");
        save_new_to(&mut c, &other, false, false);
        let mut d = crate::tm::test_app();
        d.open_path(&other);
        assert_eq!((d.cycle, d.cycle_on()), ((4 * bar, 8 * bar), true), "Save As");
        // an autosave after a change, used on reopening
        d.set_cycle((5 * bar, 7 * bar));
        d.dirty = true;
        d.automated = false;
        assert!(crate::autosave::write(&mut d));
        let mut e = crate::tm::test_app();
        e.open_path(&other);
        let (alt, _) = e.file.clone().unwrap();
        let data = std::fs::read(crate::autosave::file_of(&alt)).unwrap();
        revert_to(&mut e, data, "Autosave");
        assert_eq!(e.cycle, (5 * bar, 7 * bar), "from the autosave");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_copy_leaves_the_project_made_here_as_it_was() {
        let mut app = scratch_app();
        let dir = tmp("copy");
        let dest = dir.join("Copy.logicx");
        let was = app.project.as_ref().unwrap().tracks[0].channel;
        super::save_new_to(&mut app, &dest, true, false);
        assert!(dest.join("Alternatives/000/ProjectData").exists());
        assert!(super::untitled(&app), "still untitled");
        assert!(app.dirty);
        assert_eq!(app.project.as_ref().unwrap().tracks[0].channel, was, "not laid onto the template");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn closing_a_project_made_here_asks_to_save_it() {
        let mut app = scratch_app();
        super::close_asking(&mut app);
        assert!(matches!(app.pf.ask, Some(super::Ask::Close)));
        assert!(crate::menus::enabled(&app, "Save As…"));
    }

    #[test]
    fn a_garageband_project_saves_as_a_logic_project() {
        let dir = tmp("band");
        let (_, _) = lg_core::newproj::save_new(&scratch_app().project.unwrap(), &dir.join("Model.logicx"), false).unwrap();
        let model = std::fs::read(dir.join("Model.logicx/Alternatives/000/ProjectData")).unwrap();
        let band = dir.join("Song.band");
        lg_core::bandsave::make_band(&band, &model).unwrap();
        let mut app = crate::tm::test_app();
        let mut p = lg_core::open(&band).unwrap();
        p.tracks[0].regions[0].notes[0].pitch = 70;
        app.set_project(p, false);
        app.file = lg_core::bandsave::model_bytes(&band).map(|d| (band.clone(), d));
        app.pf.band = Some(band.clone());
        let dest = dir.join("From Band.logicx");
        super::save_new_to(&mut app, &dest, false, false);
        assert!(app.pf.band.is_none(), "now a Logic project");
        let back = lg_core::open(&dest).unwrap();
        assert_eq!(back.tracks[0].regions[0].notes[0].pitch, 70);
        assert_eq!(back.tempo, 96.0);
        assert!(dest.join("Alternatives/000/MetaData.plist").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn projects_from_older_logic_versions_are_converted() {
        assert!(super::is_older(crate::aloops::version_in(b"Logic Pro X 10.0.5 (3130.8)").unwrap()));
        assert!(super::is_older((12, 1)));
        assert!(!super::is_older(crate::aloops::version_in(b"Logic Pro Creator Studio 13.0 (7801)").unwrap()));
    }

    use super::*;

    #[test]
    fn closing_asks_only_with_unsaved_changes() {
        assert!(needs_save_prompt(true, true, false));
        assert!(!needs_save_prompt(false, true, false));
        assert!(!needs_save_prompt(true, false, false), "nothing to save into");
        assert!(!needs_save_prompt(true, true, true), "the demo");
        let mut app = crate::tm::test_app();
        app.dirty = true;
        app.demo = false;
        app.file = Some((std::path::PathBuf::from("/x/Alternatives/000"), Vec::new()));
        close_asking(&mut app);
        assert!(matches!(app.pf.ask, Some(Ask::Close)));
    }

    #[test]
    fn save_as_organizes_as_package_or_folder() {
        assert_eq!(save_dest(Path::new("/m/Song"), false), PathBuf::from("/m/Song.logicx"));
        assert_eq!(save_dest(Path::new("/m/Song.logicx"), true), PathBuf::from("/m/Song/Song.logicx"));
        assert_eq!(save_dest(Path::new("/m/Song"), true), PathBuf::from("/m/Song/Song.logicx"));
    }

    #[test]
    fn asset_checkboxes_read_the_project_settings() {
        let mut v = crate::projsettings::Values::default();
        assert_eq!(asset_flags(&v), [true, true, true, false, true, true, false]);
        crate::projsettings::set(&mut v, ASSET_ROWS[3].1, "1");
        crate::projsettings::set(&mut v, ASSET_ROWS[1].1, "0");
        crate::projsettings::set(&mut v, ASSET_ROWS[6].1, "1");
        assert_eq!(asset_flags(&v), [true, false, true, true, true, true, true]);
        assert!(matches!(Ask::Consolidate(asset_flags(&v)), Ask::Consolidate([true, false, true, true, true, true, true])));
    }

    #[test]
    fn every_layout_makes_its_tracks() {
        for (k, (name, tracks)) in LAYOUTS.iter().enumerate() {
            let p = layout_project(k);
            assert_eq!(p.tracks.len(), tracks.len(), "{name}");
            assert!(p.tracks.iter().zip(tracks.iter()).all(|(t, (n, kind))| t.name == *n && t.kind == *kind));
        }
    }

    #[test]
    fn dates_read_as_logic_shows_them() {
        // 2026-11-09 21:02:27 UTC
        let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_794_258_147);
        assert_eq!(when(t), "11/9/26, 21:02:27");
    }

    #[test]
    fn chooser_details_make_the_project() {
        let mut p = layout_project(0);
        let d = Details { tempo: 92.5, key: "F# minor".into(), signature: (7, 8), sample_rate: 48_000, ..Details::default() };
        apply_details(&mut p, &d);
        assert_eq!((p.tempo, p.key.as_str(), p.signature, p.sample_rate), (92.5, "F# minor", (7, 8), 48_000));
    }

    #[test]
    fn commands_are_listed() {
        for c in ["Save", "Save A Copy As…", "New Alternative…", "Edit Alternatives…", "Clean Up…", "Consolidate…", "Revert to Saved"] {
            assert!(COMMANDS.contains(&c), "{c}");
        }
    }
}
