//! File ▸ Open Recent with Option held: instead of opening the project, a dialog lists its
//! Project Alternatives and each one's Project File Backups to open (a backup opens its
//! alternative and asks the Revert to Backup question, as Logic's dialog leads to it).

use std::path::{Path, PathBuf};

use lg_core::package;

use crate::app::App;

pub const COMMANDS: &[&str] = &[];

fn id() -> egui::Id {
    egui::Id::unique("lg-open-recent-alt")
}

/// Option-click on a recent project: the dialog for it.
pub fn ask(ctx: &egui::Context, project: &Path) {
    ctx.data_mut(|d| d.insert_temp(id(), project.to_path_buf()));
}

/// What the dialog lists: each alternative (key, name) with its backups (slot, date).
pub fn entries(pkg: &Path) -> Vec<(u32, String, Vec<(PathBuf, std::time::SystemTime)>)> {
    package::list(pkg).into_iter().map(|a| { let b = package::backups(&a.dir); (a.key, a.name, b) }).collect()
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(pkg) = ctx.data(|d| d.get_temp::<PathBuf>(id())) else { return };
    let list = entries(&pkg);
    let mut close = false;
    let mut pick: Option<(u32, Option<(PathBuf, String)>)> = None;
    let name = pkg.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    egui::Window::new("Open Project Alternative or Backup").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        ui.label(format!("Choose an alternative or backup of “{name}” to open:"));
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for (key, alt, backups) in &list {
                if ui.button(alt).clicked() {
                    pick = Some((*key, None));
                }
                for (slot, t) in backups {
                    let when = crate::projfile::when_text(*t);
                    if ui.button(format!("    Backup  {when}")).clicked() {
                        pick = Some((*key, Some((slot.clone(), when))));
                    }
                }
            }
            if list.is_empty() {
                ui.label("No alternatives found (not a project package).");
            }
        });
        if ui.button("Cancel").clicked() {
            close = true;
        }
    });
    if let Some((key, backup)) = pick {
        let _ = package::set_active(&pkg, key);
        app.open_path(&pkg);
        if let Some(b) = backup {
            crate::projfile::ask_revert(ctx, b.0, b.1);
        }
        close = true;
    }
    if close {
        ctx.data_mut(|d| d.remove::<PathBuf>(id()));
    }
}
