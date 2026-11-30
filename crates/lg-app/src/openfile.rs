//! File ▸ Open… beyond project packages: Logic's Open dialog also takes AAF and MIDI files.
//! Studio's Open picks a folder (a .logicx package and a GarageBand .band are folders on
//! Linux); a folder that is not a project switches the dialog to its file picker mode: a file
//! picker in that folder for the files Open takes, which then open as Logic's do (an AAF's
//! tracks imported, a MIDI file opened as a new project: midiopen.rs).

use std::path::Path;

use crate::app::App;

pub const COMMANDS: &[&str] = &[];

/// The files the file picker mode offers.
pub const FILE_TYPES: &[&str] = &["aaf", "mid", "midi"];

/// A Logic project package, a GarageBand project, or a folder holding project data.
pub fn is_project_folder(p: &Path) -> bool {
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    ext == "logicx" || ext == "band" || p.join("Alternatives").is_dir() || p.join("projectData").is_file()
}

/// Opens a file the file picker mode picked.
pub fn open_file(app: &mut App, f: &Path) {
    let ext = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "aaf" => crate::aafui::import(app, f),
        // (a new project from the file; Option held: external MIDI tracks; midiopen.rs)
        "mid" | "midi" => {
            let option = app.ctx.input(|i| i.modifiers.alt);
            crate::midiopen::open(app, f, option);
        }
        _ => app.open_path(f),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_and_files_the_open_dialog_takes() {
        let d = std::env::temp_dir().join(format!("lg-openfile-{}", std::process::id()));
        let pkg = d.join("Song.logicx");
        std::fs::create_dir_all(pkg.join("Alternatives")).unwrap();
        assert!(is_project_folder(&pkg));
        assert!(is_project_folder(Path::new("/x/Demo.band")));
        assert!(!is_project_folder(&d), "a plain folder: the file picker mode");
        assert!(FILE_TYPES.contains(&"aaf"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
