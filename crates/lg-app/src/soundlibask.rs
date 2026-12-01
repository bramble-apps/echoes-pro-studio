//! At launch, as Logic's: when the Sound Library can't be found, a dialog offers to locate it
//! (a folder holding one) or to create a new, empty library in the default location.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::app::App;

pub const COMMANDS: &[&str] = &[];

/// Asked (or dismissed) this session.
static DONE: AtomicBool = AtomicBool::new(false);

/// Each frame: the dialog while the library is missing (not in scripted runs).
pub fn frame(app: &mut App, ctx: &egui::Context) {
    // (the download window, while it is open: progress, then the result)
    if crate::soundsfetch::window(app, ctx) {
        return;
    }
    if DONE.load(Ordering::Relaxed) || app.automated || std::env::var_os("BRAMBLE_SOUNDS").is_some() {
        return;
    }
    if lg_sounds::installed() {
        DONE.store(true, Ordering::Relaxed);
        return;
    }
    // (the Echoes sounds download itself the first time: soundsfetch.rs; "Download later" skips it)
    crate::soundsfetch::auto_start(app);
    if crate::soundsfetch::window(app, ctx) {
        return;
    }
    if crate::soundsfetch::settled() {
        DONE.store(true, Ordering::Relaxed);
        return;
    }
    let mut pick = None;
    egui::Window::new("Sound Library").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, -60.0)).show(ctx, |ui| {
        ui.label("The Sound Library can't be found. Locate it, or create a new, empty Sound Library in the default location.");
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                pick = Some(0);
            }
            if ui.button("Create New").clicked() {
                pick = Some(1);
            }
            if ui.button("Locate…").clicked() {
                pick = Some(2);
            }
        });
    });
    match pick {
        Some(0) => DONE.store(true, Ordering::Relaxed),
        Some(1) => {
            DONE.store(true, Ordering::Relaxed);
            match lg_sounds::default_dir().ok_or_else(|| "no home folder".to_string()).and_then(|d| lg_sounds::create_empty(&d).map(|_| d)) {
                Ok(d) => app.tell(format!("New Sound Library: {}", d.display())),
                Err(e) => app.tell(e),
            }
        }
        Some(2) => {
            if let Some(d) = kn_ui::files::FileDialog::new().set_title("Locate Sound Library").pick_folder() {
                match lg_sounds::locate(&d) {
                    Ok(()) => DONE.store(true, Ordering::Relaxed),
                    Err(e) => app.tell(e),
                }
            }
        }
        _ => {}
    }
}
