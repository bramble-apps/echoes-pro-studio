//! The audio region shortcut menu's Export ▸ Move File out of Project: the Move File(s) dialog
//! (the destination with a Choose… button, Cancel / Move); the selected regions' audio files
//! move there and every region using them follows.

use crate::app::App;
use std::path::PathBuf;

pub const COMMANDS: &[&str] = &["Move File out of Project"];

thread_local! {
    static OPEN: std::cell::RefCell<Option<(Vec<PathBuf>, Option<PathBuf>)>> = const { std::cell::RefCell::new(None) };
}

/// The selected audio regions' files (each once).
pub fn files_of_selection(app: &App) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    let Some(p) = app.project.as_ref() else { return v };
    for (t, r) in app.region_selection() {
        if let Some(a) = p.tracks.get(t).and_then(|tr| tr.regions.get(r)).and_then(|rg| rg.audio.as_ref())
            && !v.contains(&a.file)
        {
            v.push(a.file.clone());
        }
    }
    v
}

pub fn command(app: &mut App, name: &str) -> bool {
    if name != "Move File out of Project" {
        return false;
    }
    let files = files_of_selection(app);
    if files.is_empty() {
        app.tell("Select an audio region");
        return true;
    }
    OPEN.with_borrow_mut(|o| *o = Some((files, None)));
    true
}

/// Checks (headless): the dialog for a file.
pub fn snap_open(f: PathBuf) {
    OPEN.with_borrow_mut(|o| *o = Some((vec![f], None)));
}

pub fn window(app: &mut App, ctx: &egui::Context) {
    let Some((files, mut dest)) = OPEN.with_borrow(|o| o.clone()) else { return };
    let mut close = false;
    let mut go = false;
    egui::Window::new(if files.len() == 1 { "Move File" } else { "Move Files" }).id(egui::Id::new("lg-move-out")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
        ui.label(format!("Move {} out of the project to:", if files.len() == 1 { "the audio file".to_string() } else { format!("{} audio files", files.len()) }));
        ui.horizontal(|ui| {
            ui.add_sized([300.0, 20.0], egui::Label::new(dest.as_ref().map_or("(no folder chosen)".to_string(), |d| d.display().to_string())).truncate());
            if ui.button("Choose…").clicked()
                && let Some(d) = kn_ui::files::FileDialog::new().set_title("Move Files to").pick_folder()
            {
                dest = Some(d);
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                close = true;
            }
            if ui.add_enabled(dest.is_some(), egui::Button::new("Move")).clicked() {
                go = true;
            }
        });
    });
    if go && let Some(d) = dest.clone() {
        crate::projaudio::move_files(app, &files, &d);
        close = true;
    }
    OPEN.with_borrow_mut(|o| *o = if close { None } else { Some((files, dest)) });
}
