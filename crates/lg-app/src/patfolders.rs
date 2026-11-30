//! The Pattern Browser's user folders (Logic's Action menu ▸ New Folder / Delete Folder): folders
//! of saved patterns under the Patterns, each listed with its patterns below the built-in
//! sections. New Folder makes an "untitled folder" with its name ready to type; Delete Folder
//! removes the selected one with the patterns in it. Saving a pattern while a folder is
//! selected saves it there.

use std::path::{Path, PathBuf};

use egui::{pos2, vec2, Align2, Color32, Rect, Sense};

use crate::look;

#[derive(Clone, Default)]
struct State {
    selected: Option<PathBuf>,
    /// The folder being named, and the name typed so far.
    naming: Option<(PathBuf, String)>,
}

fn with<R>(ctx: &egui::Context, f: impl FnOnce(&mut State) -> R) -> R {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default::<State>(egui::Id::new("lg-patfolders"))))
}

/// The user folders in `dir`, by name.
pub fn folders(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default();
    v.sort();
    v
}

/// The patterns saved in a folder: (name, file).
pub fn patterns_in(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "pattern")).collect()).unwrap_or_default();
    v.sort();
    v.into_iter().map(|p| (p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string(), p)).collect()
}

/// New Folder: "untitled folder" (numbered when that is taken).
pub fn new_folder(dir: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let mut k = 1;
    loop {
        let name = if k == 1 { "untitled folder".to_string() } else { format!("untitled folder {k}") };
        let p = dir.join(name);
        if !p.exists() {
            std::fs::create_dir(&p)?;
            return Ok(p);
        }
        k += 1;
    }
}

/// A folder renamed (a name with a path separator or one already taken is refused).
pub fn rename_folder(path: &Path, name: &str) -> std::io::Result<PathBuf> {
    let name = name.trim();
    if name.is_empty() || name.contains('/') || name.starts_with('.') {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "bad folder name"));
    }
    let to = path.with_file_name(name);
    if to == path {
        return Ok(to);
    }
    if to.exists() {
        return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "a folder with that name exists"));
    }
    std::fs::rename(path, &to)?;
    Ok(to)
}

/// Delete Folder: a user folder in `dir` with its patterns (nothing outside `dir`).
pub fn delete_folder(dir: &Path, path: &Path) -> std::io::Result<()> {
    if path.parent() != Some(dir) || !path.is_dir() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a user folder"));
    }
    std::fs::remove_dir_all(path)
}

/// Where Save Pattern saves: the selected folder, else `dir`.
pub fn save_dir(ctx: &egui::Context, dir: &Path) -> PathBuf {
    with(ctx, |s| s.selected.clone()).filter(|p| p.is_dir()).unwrap_or_else(|| dir.to_path_buf())
}

/// The Action menu's folder items.
pub fn action_items(ui: &mut egui::Ui, dir: &Path) {
    let ctx = ui.ctx().clone();
    if ui.button("New Folder").clicked() {
        if let Ok(p) = new_folder(dir) {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
            with(&ctx, |s| {
                s.selected = Some(p.clone());
                s.naming = Some((p, name));
            });
        }
        ui.close();
    }
    let sel = with(&ctx, |s| s.selected.clone()).filter(|p| p.is_dir());
    if ui.add_enabled(sel.is_some(), egui::Button::new("Delete Folder")).clicked() {
        if let Some(p) = sel {
            if delete_folder(dir, &p).is_ok() {
                with(&ctx, |s| s.selected = None);
            }
        }
        ui.close();
    }
}

/// The user folders in the Pattern Browser from `y`: a header per folder (click to select, the
/// name typed after New Folder) and its patterns (a click picks one to load). Returns the next y.
pub fn show(ui: &mut egui::Ui, p: &egui::Painter, area: Rect, mut y: f32, dir: &Path, find: &str, pick: &mut Option<PathBuf>) -> f32 {
    let ctx = ui.ctx().clone();
    let (sel, naming) = with(&ctx, |s| (s.selected.clone(), s.naming.clone()));
    for f in folders(dir) {
        let hr = Rect::from_min_size(pos2(area.min.x + 6.0, y - 10.0), vec2(area.width() - 12.0, 20.0));
        if let Some((np, mut text)) = naming.clone().filter(|n| n.0 == f) {
            let te = ui.put(hr, egui::TextEdit::singleline(&mut text).font(look::semibold(11.0)));
            crate::widgets::focus_once(ui, &te);
            if te.lost_focus() {
                let to = rename_folder(&np, &text).unwrap_or(np);
                with(&ctx, |s| {
                    s.naming = None;
                    s.selected = Some(to);
                });
            } else {
                with(&ctx, |s| s.naming = Some((np, text)));
            }
        } else {
            let resp = ui.interact(hr, ui.scope_id().with(("ss-folder", f.to_string_lossy().to_string())), Sense::click());
            let on = sel.as_ref() == Some(&f);
            if on || resp.hovered() {
                p.rect_filled(hr, 4.0, if on { look::mix(look::group_bg(), Color32::WHITE, 0.12) } else { look::group_bg() });
            }
            crate::glyphs::paint(p, Rect::from_center_size(pos2(area.min.x + 16.0, y), vec2(14.0, 14.0)), crate::glyphs::ph::FOLDER, 12.0, look::text_dim());
            p.text(pos2(area.min.x + 28.0, y), Align2::LEFT_CENTER, f.file_name().and_then(|s| s.to_str()).unwrap_or(""), look::semibold(11.0), look::text_dim());
            if resp.clicked() {
                with(&ctx, |s| s.selected = if on { None } else { Some(f.clone()) });
            }
            if resp.double_clicked() {
                let name = f.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
                with(&ctx, |s| s.naming = Some((f.clone(), name)));
            }
        }
        y += 20.0;
        for (name, path) in patterns_in(&f).into_iter().filter(|x| crate::stepseq::name_matches(&x.0, find)) {
            let r = Rect::from_min_size(pos2(area.min.x + 6.0, y - 10.0), vec2(area.width() - 12.0, 20.0));
            let resp = ui.interact(r, ui.scope_id().with(("ss-browse", path.to_string_lossy().to_string())), Sense::click());
            if resp.hovered() {
                p.rect_filled(r, 4.0, look::group_bg());
            }
            p.text(pos2(area.min.x + 32.0, y), Align2::LEFT_CENTER, name, look::regular(12.0), look::text());
            if resp.clicked() {
                *pick = Some(path);
            }
            y += 20.0;
        }
        y += 4.0;
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_rename_and_delete_folders() {
        let dir = std::env::temp_dir().join(format!("lg-patfolders-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = new_folder(&dir).unwrap();
        assert_eq!(a.file_name().unwrap(), "untitled folder");
        let b = new_folder(&dir).unwrap();
        assert_eq!(b.file_name().unwrap(), "untitled folder 2");
        let a = rename_folder(&a, "Drums").unwrap();
        assert!(rename_folder(&b, "Drums").is_err(), "name taken");
        assert!(rename_folder(&b, "a/b").is_err());
        std::fs::write(a.join("Four on the Floor.pattern"), "x").unwrap();
        assert_eq!(patterns_in(&a).iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["Four on the Floor"]);
        assert_eq!(folders(&dir).len(), 2);
        // only a folder in the browser's own folder can be deleted
        assert!(delete_folder(&dir, &dir).is_err());
        delete_folder(&dir, &a).unwrap();
        assert_eq!(folders(&dir), vec![b]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
