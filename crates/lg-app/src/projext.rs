//! Project settings beyond the panes' rows: where defaults of the settings kept outside the row
//! table come from, the default template (Save as Default / Use Logic's defaults), settings
//! stored inside the project package, and the Assets pane's header (Package or Folder).

use crate::app::App;
use crate::projsettings::Values;
use std::path::{Path, PathBuf};

/// The default of a setting that has no row (called by Values::get after the row table).
pub fn default_of(k: &str) -> Option<String> {
    crate::midiproj::default_of(k).or_else(|| crate::syncaudio::default_of(k)).map(str::to_string)
}

/// Extra choices of a pop-up row (the Tuning Type's User section: exported tuning tables).
pub fn popup_extra(key: &str) -> Vec<String> {
    if key == crate::tuntables::KEY_TYPE {
        crate::tuntables::names()
    } else {
        Vec::new()
    }
}

// ---- the default template -----------------------------------------------------------------------

fn config_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("bramble-studio"))
}

/// The file the preferred settings are kept in (new projects start from it).
pub fn default_file() -> Option<PathBuf> {
    config_dir().map(|d| d.join("default-project-settings.txt"))
}

/// Whether a key belongs to the preferred settings: a pane's setting, not the project's own state
/// (record enabled tracks, devices, recording folder).
fn portable(k: &str) -> bool {
    crate::projsettings::PANES.iter().any(|p| k.starts_with(&format!("{p} / "))) && !k.starts_with("Recording / Audio Recording Path")
}

/// The settings kept as a text.
pub fn default_text(v: &Values) -> String {
    Values(v.0.iter().filter(|(k, _)| portable(k)).map(|(k, x)| (k.clone(), x.clone())).collect()).to_text()
}

/// The preferred settings, when some are saved.
pub fn default_values() -> Option<Values> {
    default_file().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| Values::from_text(&t))
}

pub fn save_default(app: &mut App) {
    let Some(f) = default_file() else { return };
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    match std::fs::write(&f, default_text(&app.proj)) {
        Ok(()) => app.tell("These project settings are now the default for new projects"),
        Err(e) => app.tell(format!("Couldn't save the default settings: {e}")),
    }
}

pub fn clear_default(app: &mut App) {
    if let Some(f) = default_file() {
        let _ = std::fs::remove_file(f);
    }
    app.tell("New projects start from Logic's own defaults again");
}

// ---- settings inside the package ------------------------------------------------------------------

/// The settings file inside a project package (it travels with the project: Save As, copies).
pub fn embedded_file(project: &Path) -> Option<PathBuf> {
    let pkg = lg_core::project::package_of(project);
    (pkg.extension().is_some_and(|e| e == "logicx") && pkg.is_dir()).then(|| pkg.join("Resources").join("Bramble Studio Project Settings.txt"))
}

// ---- Assets header --------------------------------------------------------------------------------

/// How the open project is saved: a Project Package (one bundle) or a Project Folder (a folder
/// with the project and its files beside it).
pub fn saved_as(pkg: &Path) -> &'static str {
    let stem = pkg.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let parent = pkg.parent().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().into_owned());
    if parent.as_deref() == Some(stem.as_str()) { "Project Folder" } else { "Project Package" }
}

pub fn assets_header(app: &App, ui: &mut egui::Ui) {
    let text = match app.file.as_ref().and_then(|(alt, _)| alt.parent().and_then(|a| a.parent())) {
        Some(pkg) if app.pf.band.is_none() => format!("Project saved as: {}", saved_as(pkg)),
        _ => "Project saved as: not saved yet (Save As… chooses Package or Folder)".to_string(),
    };
    ui.label(egui::RichText::new(text).strong());
    ui.add_space(4.0);
}

/// General ▸ the default template buttons.
pub fn general_buttons(app: &mut App, ui: &mut egui::Ui) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("Save Settings as Default").on_hover_text("New projects start with these project settings").clicked() {
            save_default(app);
        }
        if ui.add_enabled(default_file().is_some_and(|f| f.exists()), egui::Button::new("Use Logic's Defaults")).clicked() {
            clear_default(app);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_text_keeps_the_panes_settings_only() {
        let mut v = Values::default();
        crate::projsettings::set(&mut v, "Metronome /  / Beat", "0");
        v.0.insert("State / Tracks / Record enabled".into(), "1,2".into());
        v.0.insert("Recording / Audio Recording Path / Folder:".into(), "/x".into());
        let t = default_text(&v);
        assert!(t.contains("Metronome /  / Beat=0") && !t.contains("State") && !t.contains("Audio Recording Path"));
    }

    #[test]
    fn package_or_folder() {
        assert_eq!(saved_as(Path::new("/m/Song.logicx")), "Project Package");
        assert_eq!(saved_as(Path::new("/m/Song/Song.logicx")), "Project Folder");
    }
}
