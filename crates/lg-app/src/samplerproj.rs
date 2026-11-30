//! Sampler instruments saved with the project bundle: every Sampler track's instrument becomes
//! `<project>/Sampler Instruments/<track id>.sfz` with its audio copied into
//! `<project>/Sampler Instruments/Samples/<track id>/`, and is read back when the project
//! opens. The Sampler's Settings menu also lists the instruments in that folder (the project
//! folder is searched for sampler instruments too).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::app::App;
use crate::instwin;

pub const FOLDER: &str = "Sampler Instruments";

static PROJECT_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The open project's Sampler Instruments folder (when it has one).
pub fn project_dir() -> Option<PathBuf> {
    PROJECT_DIR.lock().ok()?.clone().filter(|d| d.is_dir())
}

/// The project bundle: the alternative's folder two levels up, or the .band package itself.
pub fn bundle_of(file: &Path, band: bool) -> PathBuf {
    if band {
        return file.to_path_buf();
    }
    let up = file.parent().and_then(Path::parent);
    match up {
        Some(p) if file.parent().is_some_and(|a| a.file_name().is_some_and(|n| n == "Alternatives")) => p.to_path_buf(),
        _ => file.to_path_buf(),
    }
}

fn folder(app: &App) -> Option<PathBuf> {
    let (file, _) = app.file.as_ref()?;
    Some(bundle_of(file, app.pf.band.is_some()).join(FOLDER))
}

/// Writes the Sampler instruments of the project's tracks into the project bundle.
pub fn save(app: &mut App) {
    let Some(dir) = folder(app) else { return };
    let Some(p) = app.project.as_ref() else { return };
    let ids: Vec<(usize, u64)> = p.tracks.iter().enumerate().map(|(i, t)| (i, t.extra.id)).collect();
    let mut keep = Vec::new();
    for (t, id) in ids {
        let Some(doc) = app.inst.docs.get(&id) else { continue };
        if doc.zones.is_empty() || instwin::with_inst(app, t, |_: &mut lg_synth::sampler::Sampler| ()).is_none() {
            continue;
        }
        let mut d = doc.clone();
        let path = dir.join(format!("{id}.sfz"));
        if d.save(&path, Some(&dir.join("Samples").join(id.to_string()))).is_ok() {
            keep.push(path);
        }
    }
    // instruments of tracks that are gone
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "sfz") && !keep.contains(&p) {
            let _ = std::fs::remove_file(&p);
        }
    }
    if let Ok(mut g) = PROJECT_DIR.lock() {
        *g = dir.is_dir().then_some(dir);
    }
}

/// Reads the project's Sampler instruments back into the tracks.
pub fn after_open(app: &mut App) {
    let Some(dir) = folder(app) else { return };
    if let Ok(mut g) = PROJECT_DIR.lock() {
        *g = dir.is_dir().then(|| dir.clone());
    }
    let Some(p) = app.project.as_ref() else { return };
    let ids: Vec<(usize, u64)> = p.tracks.iter().enumerate().map(|(i, t)| (i, t.extra.id)).collect();
    for (t, id) in ids {
        let path = dir.join(format!("{id}.sfz"));
        if !path.is_file() {
            continue;
        }
        if let Ok(doc) = lg_synth::sampler_doc::SamplerDoc::load(&path) {
            app.inst.docs.insert(id, doc);
            instwin::bump(app, t);
        }
    }
    app.dirty = false;
}
