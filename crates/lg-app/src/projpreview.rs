//! Project audio preview (guide: Listen to an audio preview of a project) and the Project
//! Chooser's left list. A project gets its audio preview only once it has been opened and partly
//! played: the first place played from is remembered, and each save writes a short section of the
//! project from there (PREVIEW_SECONDS, rendered in the background) into the package as
//! Resources/ProjectPreview.wav. The Project Chooser's Recent list plays it with ▶ without opening
//! the project; a double-click opens the project.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::app::App;

/// The Project Chooser's left list.
pub const CATEGORIES: [&str; 6] = ["New Project", "Recent", "Live Loops Grids", "Project Templates", "My Templates", "Demo Projects"];
pub const NEW: usize = 0;
pub const RECENT: usize = 1;
pub const LIVE_LOOPS: usize = 2;
pub const TEMPLATES: usize = 3;
pub const MY_TEMPLATES: usize = 4;
pub const DEMO: usize = 5;

/// The length of the audio preview.
pub const PREVIEW_SECONDS: f64 = 30.0;
pub const PREVIEW_FILE: &str = "ProjectPreview.wav";

/// Which of the starting layouts (by name, in order) a category shows: New Project the empty
/// project, Live Loops Grids the Live Loops one, Project Templates the others.
pub fn layouts_in<'a>(cat: usize, names: impl Iterator<Item = &'a str>) -> Vec<usize> {
    names
        .enumerate()
        .filter(|(k, n)| match cat {
            NEW => *k == 0,
            LIVE_LOOPS => *n == crate::projfile::LIVE_LOOPS_LAYOUT,
            TEMPLATES => *k != 0 && *n != crate::projfile::LIVE_LOOPS_LAYOUT,
            _ => false,
        })
        .map(|(k, _)| k)
        .collect()
}

/// Per project file: where it was first played from since it was opened (ticks).
static PLAYED: Mutex<BTreeMap<PathBuf, u32>> = Mutex::new(BTreeMap::new());

/// (an untitled project counts under the empty path until its first save)
fn key(app: &App) -> Option<PathBuf> {
    Some(app.file.as_ref().map(|(p, _)| p.clone()).unwrap_or_default())
}

/// Each frame: notes where playback of the open project first started.
pub fn frame(app: &App) {
    if !app.playing() {
        return;
    }
    let Some(k) = key(app) else { return };
    let pos = app.position().max(0.0) as u32;
    if let Ok(mut m) = PLAYED.lock() {
        m.entry(k).or_insert(pos);
    }
}

/// A project opened: it has not been played yet.
pub fn opened(app: &App) {
    if let (Some(k), Ok(mut m)) = (key(app), PLAYED.lock()) {
        m.remove(&k);
        m.remove(Path::new(""));
    }
}

/// Where the preview starts and ends (ticks): from where playback first started, PREVIEW_SECONDS
/// long at `bpm`, ending at the project end at the latest (`from` moved back when it lies past
/// the end).
pub fn section(from: u32, end: u32, bpm: f64) -> Option<(u32, u32)> {
    if end == 0 {
        return None;
    }
    let len = (PREVIEW_SECONDS * bpm.max(1.0) / 60.0 * lg_core::events::PPQ as f64) as u32;
    let from = if from >= end { end.saturating_sub(len) } else { from };
    Some((from, (from + len).min(end)))
}

pub fn preview_path(pkg: &Path) -> PathBuf {
    pkg.join("Resources").join(PREVIEW_FILE)
}

/// The project package of a project path (the .logicx, or the package holding an alternative).
pub fn package_of_path(p: &Path) -> PathBuf {
    p.ancestors().find(|a| a.extension().is_some_and(|e| e == "logicx")).map(Path::to_path_buf).unwrap_or_else(|| p.to_path_buf())
}

/// The project saved: once it has been played, a fresh preview is rendered into the package.
pub fn save(app: &App, pkg: &Path) {
    let Some(k) = key(app) else { return };
    let Some(from) = PLAYED.lock().ok().and_then(|m| m.get(&k).or_else(|| m.get(Path::new(""))).copied()) else { return };
    let Some(p) = app.project.as_ref() else { return };
    let end = p.tracks.iter().flat_map(|t| t.regions.iter().map(|r| r.start + r.length)).max().unwrap_or(0);
    let Some((from, to)) = section(from, end, p.tempo) else { return };
    let Ok(e) = app.engine.lock() else { return };
    let (tracks, sf) = (e.tracks.clone(), e.soundfont.clone());
    drop(e);
    let (tempo, map) = (p.tempo, p.tempo_map.clone());
    let out = preview_path(pkg);
    std::thread::spawn(move || {
        let x = crate::audio::bounce(tracks, tempo, map, sf.as_deref(), from, to);
        let l: Vec<f32> = x.iter().step_by(2).copied().collect();
        let r: Vec<f32> = x.iter().skip(1).step_by(2).copied().collect();
        if let Some(d) = out.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let tmp = out.with_extension("wav.part");
        if lg_synth::wav::write_wav_24(&tmp, crate::audio::rate(), &l, &r).is_ok() {
            let _ = std::fs::rename(&tmp, &out);
        }
    });
}

/// The Project Chooser's Recent list: double-click opens a project, ▶ plays its audio preview
/// (when it has one). The project to open.
pub fn recent_ui(app: &mut App, ui: &mut egui::Ui) -> Option<PathBuf> {
    let list = crate::prefs::recent();
    if list.is_empty() {
        ui.label(egui::RichText::new("No recent projects.").color(crate::look::text_dim()));
        return None;
    }
    let mut open = None;
    let now = ui.input(|i| i.time);
    egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
        for p in list.iter().take(crate::prefs::recent_items(&app.logic_settings).max(1)) {
            let pv = preview_path(&package_of_path(p));
            ui.horizontal(|ui| {
                let id = format!("project-preview:{}", pv.display());
                let has = pv.is_file();
                let playing = app.preview.is_playing(&id, now);
                let b = ui.add_enabled(has, egui::Button::new(if playing { "■" } else { "▶" }).min_size(egui::vec2(22.0, 18.0)));
                if b.clicked() {
                    crate::preview::toggle(app, &id, &pv, 1.0, None, false);
                }
                b.on_hover_text(if has { "Play the project's audio preview" } else { "No audio preview yet: open the project, play it and save" });
                let name = package_of_path(p).file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let r = ui.add(egui::Label::new(name).sense(egui::Sense::click())).on_hover_text(p.display().to_string());
                if r.double_clicked() {
                    open = Some(p.clone());
                }
            });
        }
    });
    if app.preview.playing.as_deref().is_some_and(|i| i.starts_with("project-preview:")) {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
    }
    open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooser_categories_and_preview_section() {
        let names = ["Empty Project", "Songwriter", "Hip Hop", "Live Loops"];
        assert_eq!(layouts_in(NEW, names.iter().copied()), vec![0]);
        assert_eq!(layouts_in(TEMPLATES, names.iter().copied()), vec![1, 2]);
        assert_eq!(layouts_in(LIVE_LOOPS, names.iter().copied()), vec![3]);
        assert!(layouts_in(RECENT, names.iter().copied()).is_empty());
        let ppq = lg_core::events::PPQ;
        // 30 s at 120 bpm = 60 beats
        assert_eq!(section(0, 1000 * ppq, 120.0), Some((0, 60 * ppq)));
        // a short project ends the preview; a start past the end moves back
        assert_eq!(section(4 * ppq, 10 * ppq, 120.0), Some((4 * ppq, 10 * ppq)));
        assert_eq!(section(100 * ppq, 80 * ppq, 120.0), Some((20 * ppq, 80 * ppq)));
        assert_eq!(section(0, 0, 120.0), None);
        assert_eq!(package_of_path(Path::new("/m/Song.logicx/Alternatives/000/ProjectData")), PathBuf::from("/m/Song.logicx"));
    }
}
