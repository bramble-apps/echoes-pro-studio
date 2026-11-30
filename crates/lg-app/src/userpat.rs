//! User pattern files of Step FX (Preset pop-up) and Beat Breaker (Pattern pop-up's User
//! folder): saved as small text files under the plug-in's settings folder, plus what each
//! window remembers about the pattern it has loaded (name, file, the values it had then) so a
//! changed pattern shows the automatic Custom item and Save overwrites its file.

use std::path::{Path, PathBuf};

pub fn dir(plugin: &str) -> Option<PathBuf> {
    crate::pluginwin::settings_dir(plugin).map(|d| d.join("patterns"))
}

/// A file name for a pattern name (no folder separators).
pub fn clean(name: &str) -> String {
    name.trim().replace(['/', '\\'], "-")
}

pub fn name_of(p: &Path) -> String {
    p.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// The saved user patterns, by name.
pub fn list(plugin: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = dir(plugin).and_then(|d| std::fs::read_dir(d).ok()).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "txt")).collect()).unwrap_or_default();
    v.sort_by_key(|p| name_of(p).to_lowercase());
    v
}

/// Writes (or overwrites) a pattern file.
pub fn write(plugin: &str, name: &str, body: &str) -> Option<PathBuf> {
    let name = clean(name);
    if name.is_empty() {
        return None;
    }
    let d = dir(plugin)?;
    std::fs::create_dir_all(&d).ok()?;
    let p = d.join(format!("{name}.txt"));
    std::fs::write(&p, body).ok()?;
    Some(p)
}

pub fn write_to(path: &Path, body: &str) -> bool {
    std::fs::write(path, body).is_ok()
}

pub fn delete(path: &Path) -> bool {
    std::fs::remove_file(path).is_ok()
}

/// Renames a pattern file; its new path.
pub fn rename(path: &Path, new: &str) -> Option<PathBuf> {
    let new = clean(new);
    if new.is_empty() {
        return None;
    }
    let to = path.with_file_name(format!("{new}.txt"));
    if to != path && to.exists() {
        return None;
    }
    std::fs::rename(path, &to).ok()?;
    Some(to)
}

/// What a window knows about the pattern it shows.
#[derive(Clone, Default)]
pub struct Current {
    pub name: String,
    /// The user file it came from (Save overwrites it; Delete / Rename act on it).
    pub file: Option<PathBuf>,
    /// The pattern's values when it was loaded or saved.
    pub snap: Vec<f32>,
}

impl Current {
    /// Changed since it was loaded: the Preset / Pattern menu then shows Custom.
    pub fn custom(&self, now: &[f32]) -> bool {
        self.snap != now
    }
}

/// The remembered pattern of a window part (first sight: the values as they are).
pub fn current(ctx: &egui::Context, key: egui::Id, default_name: &str, now: &[f32]) -> Current {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_insert_with(key, || Current { name: default_name.to_string(), file: None, snap: now.to_vec() }).clone()
    })
}

pub fn set_current(ctx: &egui::Context, key: egui::Id, c: Current) {
    ctx.data_mut(|d| d.insert_temp(key, c));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_and_custom() {
        let dir = std::env::temp_dir().join(format!("userpat-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("a.txt");
        assert!(write_to(&p, "x"));
        let q = rename(&p, "b/c").expect("rename");
        assert_eq!(name_of(&q), "b-c");
        assert!(delete(&q));
        assert!(!q.exists());
        let _ = std::fs::remove_dir_all(&dir);
        let c = Current { name: "n".into(), file: None, snap: vec![1.0, 2.0] };
        assert!(!c.custom(&[1.0, 2.0]));
        assert!(c.custom(&[1.0, 3.0]));
        assert_eq!(clean(" a/b "), "a-b");
    }
}
