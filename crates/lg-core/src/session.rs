//! Where a run keeps its state (pure rules, used by lg-app): automated runs get their own
//! config folder, research samples and autosaves never count as the user's recent work, and
//! autosaves of untitled projects (or of files outside the user's folders) go to Studio's
//! Autosave folder (~/Music/Bramble Studio/.Autosave), as Logic keeps untitled autosaves apart.

use std::path::{Path, PathBuf};

/// Env vars that are not test hooks (a user may set them for a normal run).
const NOT_HOOKS: &[&str] = &["LG_DARK", "LG_SIZE", "LG_DEBUG", "LG_NOAUDIO", "LG_NO_MIDI", "LG_NO_PLUGIN_SCAN", "LG_PROJECTS"];

/// The config folder this run must use instead of the user's, if any: LG_CONFIG_DIR when set;
/// otherwise, when any LG_* test hook is set, a private temp folder (`temp`).
pub fn isolated_config(vars: &[(String, String)], temp: &Path) -> Option<PathBuf> {
    if let Some((_, v)) = vars.iter().find(|(k, v)| k == "LG_CONFIG_DIR" && !v.is_empty()) {
        return Some(PathBuf::from(v));
    }
    let hooked = vars.iter().any(|(k, _)| k.starts_with("LG_") && !NOT_HOOKS.contains(&k.as_str()));
    hooked.then(|| temp.to_path_buf())
}

/// A research sample or test file (never the user's work).
pub fn is_research_file(p: &Path) -> bool {
    let s = p.to_string_lossy();
    s.contains("research-private") || s.contains("/testdata-private/")
}

/// An autosave package (lives in the Autosave folder).
pub fn is_autosave(p: &Path) -> bool {
    p.components().any(|c| c.as_os_str() == ".Autosave")
}

/// The recent list as the user sees it: their own projects that still exist.
pub fn user_recent(list: Vec<PathBuf>, exists: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    list.into_iter().filter(|p| !is_research_file(p) && !is_autosave(p) && exists(p)).collect()
}

/// Studio's Autosave folder, inside the projects folder.
pub fn autosave_root(projects: &Path) -> PathBuf {
    projects.join(".Autosave")
}

/// Where an autosave goes. `package`: the open project's package (None: untitled). Inside the
/// package (Logic's Alternatives/…/Autosave) only for the user's own files; untitled projects and
/// research/test files go to `<Autosave folder>/<session or file name>.logicx`.
pub enum Target {
    InPackage,
    Central(PathBuf),
}

pub fn autosave_target(package: Option<&Path>, projects: &Path, session: &str) -> Target {
    match package {
        Some(p) if !is_research_file(p) && !is_autosave(p) => Target::InPackage,
        Some(p) => {
            let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| session.into());
            Target::Central(autosave_root(projects).join(format!("{stem}.logicx")))
        }
        None => Target::Central(autosave_root(projects).join(format!("{session}.logicx"))),
    }
}

/// At launch: the untitled autosaves left by earlier runs (newest first).
pub fn leftover_untitled(projects: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(autosave_root(projects)) else { return Vec::new() };
    let mut v: Vec<(std::time::SystemTime, PathBuf)> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "logicx") && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("Untitled")))
        .map(|p| (std::fs::metadata(&p).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), p))
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|x| x.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kv(k: &str, v: &str) -> (String, String) {
        (k.into(), v.into())
    }

    #[test]
    fn hooks_isolate_config() {
        let t = Path::new("/tmp/x");
        assert_eq!(isolated_config(&[kv("HOME", "/h")], t), None);
        assert_eq!(isolated_config(&[kv("LG_DARK", "1")], t), None);
        assert_eq!(isolated_config(&[kv("LG_SNAP", "a.png")], t), Some(t.into()));
        assert_eq!(isolated_config(&[kv("LG_CMDS", "x")], t), Some(t.into()));
        assert_eq!(isolated_config(&[kv("LG_SNAP", "a"), kv("LG_CONFIG_DIR", "/c")], t), Some("/c".into()));
    }

    #[test]
    fn recent_skips_samples_autosaves_and_missing() {
        let l = vec![
            PathBuf::from("/h/research-private/sample-files/E22.logicx"),
            PathBuf::from("/h/Music/Bramble Studio/.Autosave/Untitled-1.logicx"),
            PathBuf::from("/h/Music/Bramble Studio/Gone.logicx"),
            PathBuf::from("/h/Music/Bramble Studio/Song.logicx"),
        ];
        let r = user_recent(l, |p| !p.ends_with("Gone.logicx"));
        assert_eq!(r, vec![PathBuf::from("/h/Music/Bramble Studio/Song.logicx")]);
    }

    #[test]
    fn autosave_goes_where_it_should() {
        let pr = Path::new("/h/Music/Bramble Studio");
        assert!(matches!(autosave_target(Some(Path::new("/h/Music/Bramble Studio/Song.logicx")), pr, "Untitled-1"), Target::InPackage));
        match autosave_target(Some(Path::new("/h/research-private/sample-files/E24-groups.logicx")), pr, "Untitled-1") {
            Target::Central(p) => assert_eq!(p, pr.join(".Autosave/E24-groups.logicx")),
            _ => panic!(),
        }
        match autosave_target(None, pr, "Untitled-7") {
            Target::Central(p) => assert_eq!(p, pr.join(".Autosave/Untitled-7.logicx")),
            _ => panic!(),
        }
    }
}
