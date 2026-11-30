//! Assets project settings: instrument audio kept with the project. A Sampler's zones are saved
//! with the project (an SFZ per track in <project>.logicx/Resources/Sampler) and, with Copy
//! Sampler audio files into project, the samples are copied into Resources/Sampler/Samples and
//! the zones use the copies. Alchemy's imported audio (granular, additive and spectral sources)
//! likewise: Copy Alchemy audio files into project copies it into Resources/Alchemy. Opening the
//! project brings both back onto their tracks.

use crate::app::App;
use std::path::{Path, PathBuf};

pub const KEY_SAMPLER: &str = "Assets /  / Copy Sampler audio files into project";
pub const KEY_ALCHEMY: &str = "Assets /  / Copy Alchemy audio files into project";

fn package_of(app: &App) -> Option<PathBuf> {
    if app.pf.band.is_some() {
        return None;
    }
    let (alt, _) = app.file.as_ref()?;
    alt.parent().and_then(|a| a.parent()).map(Path::to_path_buf).filter(|p| p.is_dir())
}

fn index_of(app: &App, id: u64) -> Option<usize> {
    app.project.as_ref()?.tracks.iter().position(|t| t.extra.id == id)
}

/// A file copied into `dir` (unless it is already there); its new path.
pub fn copy_into(file: &Path, dir: &Path) -> std::io::Result<PathBuf> {
    if file.starts_with(dir) {
        return Ok(file.to_path_buf());
    }
    std::fs::create_dir_all(dir)?;
    let name = file.file_name().unwrap_or_default().to_os_string();
    let mut dest = dir.join(&name);
    let mut k = 1;
    // (a different file with the same name keeps both)
    while dest.exists() && std::fs::read(&dest).ok() != std::fs::read(file).ok() {
        dest = dir.join(format!("{k} {}", name.to_string_lossy()));
        k += 1;
    }
    if !dest.exists() {
        std::fs::copy(file, &dest)?;
    }
    Ok(dest)
}

/// The project saved: the Sampler zones and Alchemy audio of its tracks go into the package.
pub fn save_sidecar(app: &mut App) {
    let Some(pkg) = package_of(app) else { return };
    crate::irasset::save(app, &pkg);
    crate::projpreview::save(app, &pkg);
    let (copy_sampler, copy_alchemy) = (app.proj.on(KEY_SAMPLER), app.proj.on(KEY_ALCHEMY));
    let sdir = pkg.join("Resources").join("Sampler");
    let adir = pkg.join("Resources").join("Alchemy");
    // (clear what an earlier save left for tracks that no longer have these)
    for d in [&sdir, &adir] {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            if e.path().is_file() {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    // (Ultrabeat's sample files and Library content: assetextra.rs)
    crate::assetextra::save_ultrabeat(app, &pkg);
    let ids: Vec<u64> = app.inst.docs.keys().copied().collect();
    for id in ids {
        let Some(i) = index_of(app, id) else { continue };
        let Some(doc) = app.inst.docs.get_mut(&id) else { continue };
        if doc.zones.is_empty() {
            continue;
        }
        let samples = sdir.join("Samples");
        let _ = doc.save(&sdir.join(format!("Track {i}.sfz")), copy_sampler.then_some(samples.as_path()));
    }
    let ids: Vec<u64> = app.inst.alch_audio.keys().copied().collect();
    for id in ids {
        let Some(i) = index_of(app, id) else { continue };
        let Some((path, _)) = app.inst.alch_audio.get(&id).cloned() else { continue };
        let kept = if copy_alchemy { copy_into(&path, &adir.join("Audio")).unwrap_or(path.clone()) } else { path.clone() };
        let _ = std::fs::create_dir_all(&adir);
        let _ = std::fs::write(adir.join(format!("Track {i}.txt")), kept.display().to_string());
        if kept != path {
            if let Some(e) = app.inst.alch_audio.get_mut(&id) {
                e.0 = kept;
            }
        }
    }
}

/// A project opened: its tracks' Sampler zones and Alchemy audio come back.
pub fn after_open(app: &mut App) {
    app.inst.docs.clear();
    app.inst.alch_audio.clear();
    crate::projpreview::opened(app);
    let Some(pkg) = package_of(app) else { return };
    crate::irasset::after_open(app, &pkg);
    let ids: Vec<u64> = app.project.as_ref().map(|p| p.tracks.iter().map(|t| t.extra.id).collect()).unwrap_or_default();
    for (i, id) in ids.into_iter().enumerate() {
        let sfz = pkg.join("Resources/Sampler").join(format!("Track {i}.sfz"));
        if sfz.is_file() {
            if let Ok(doc) = lg_synth::sampler_doc::SamplerDoc::load(&sfz) {
                app.inst.docs.insert(id, doc);
                *app.inst.rev.entry(id).or_insert(0) += 1;
            }
        }
        let note = pkg.join("Resources/Alchemy").join(format!("Track {i}.txt"));
        if let Ok(t) = std::fs::read_to_string(&note) {
            let p = PathBuf::from(t.trim());
            if let Ok(a) = lg_synth::wav::read_audio(&p) {
                app.inst.alch_audio.insert(id, (p, std::sync::Arc::new(a)));
                *app.inst.rev.entry(id).or_insert(0) += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_copied_once_and_a_namesake_keeps_both() {
        let d = std::env::temp_dir().join(format!("lg-assets-{}", std::process::id()));
        let (src, dst) = (d.join("src"), d.join("pkg/Samples"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("kick.wav"), b"one").unwrap();
        let a = copy_into(&src.join("kick.wav"), &dst).unwrap();
        assert_eq!(a, dst.join("kick.wav"));
        // copying again finds the same file; a copy already inside stays
        assert_eq!(copy_into(&src.join("kick.wav"), &dst).unwrap(), a);
        assert_eq!(copy_into(&a, &dst).unwrap(), a);
        // a different file of the same name
        std::fs::create_dir_all(d.join("other")).unwrap();
        std::fs::write(d.join("other/kick.wav"), b"two").unwrap();
        let b = copy_into(&d.join("other/kick.wav"), &dst).unwrap();
        assert_ne!(a, b);
        assert_eq!(std::fs::read(&b).unwrap(), b"two");
        assert_eq!(std::fs::read(&a).unwrap(), b"one");
        let _ = std::fs::remove_dir_all(&d);
    }
}
