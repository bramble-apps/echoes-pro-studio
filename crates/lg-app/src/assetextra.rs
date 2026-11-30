//! Assets project settings, the last two copies: "Copy Ultrabeat audio files into project" (a save
//! copies the sample files Ultrabeat's sounds use into Resources/Ultrabeat/Samples and the sounds
//! point at the copies) and "Copy Logic Pro Library content into project" (the same for what
//! comes from the Sound Library: Ultrabeat samples there, and audio regions made from Library
//! loops, which a save only copies with this on).

use crate::app::App;
use lg_synth::ultrabeat::Ultrabeat;
use std::path::{Path, PathBuf};

pub const KEY_ULTRABEAT: &str = "Assets /  / Copy Ultrabeat audio files into project";
pub const KEY_LIBRARY: &str = "Assets /  / Copy Logic Pro Library content into project";

/// Whether `p` lies in the Sound Library.
pub fn is_library(p: &Path) -> bool {
    lg_sounds::root().is_some_and(|r| p.starts_with(r))
}

/// Whether a save copies this Ultrabeat sample into the project: Library files with the Library
/// setting, the others with the Ultrabeat setting.
pub fn wanted(v: &crate::projsettings::Values, file: &Path, in_library: bool) -> bool {
    let _ = file;
    if in_library { v.on(KEY_LIBRARY) } else { v.on(KEY_ULTRABEAT) }
}

fn expand(s: &str) -> PathBuf {
    match s.strip_prefix("~/") {
        Some(rest) => PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(rest),
        None => PathBuf::from(s),
    }
}

/// Saving: each Ultrabeat sound whose sample is a file outside the package is copied into it (per
/// the two settings) and the sound's reference follows. How many were copied.
pub fn save_ultrabeat(app: &mut App, pkg: &Path) -> usize {
    let dir = pkg.join("Resources").join("Ultrabeat").join("Samples");
    let tracks = app.project.as_ref().map_or(0, |p| p.tracks.len());
    let mut n = 0;
    for t in 0..tracks {
        let refs: Vec<(usize, String)> = crate::instwin::with_inst::<Ultrabeat, _>(app, t, |u| (0..25).map(|v| (v, u.sample_ref(v))).filter(|r| !r.1.is_empty()).collect()).unwrap_or_default();
        for (v, r) in refs {
            let file = expand(&r);
            if file.starts_with(&dir) || !file.is_file() || !wanted(&app.proj, &file, is_library(&file)) {
                continue;
            }
            let Ok(dest) = crate::assetcopy::copy_into(&file, &dir) else { continue };
            let new = lg_synth::ultrabeat_import::file_reference(&dest);
            if new.is_empty() {
                continue;
            }
            crate::instwin::set_params(app, t, &Ultrabeat::ref_pairs(v, &new));
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_files_follow_the_library_setting_the_rest_the_ultrabeat_one() {
        let mut v = crate::projsettings::Values::default();
        assert!(wanted(&v, Path::new("/x/kick.wav"), false), "Ultrabeat copying is on by default");
        assert!(!wanted(&v, Path::new("/lib/kick.wav"), true), "Library content is not copied by default");
        crate::projsettings::set(&mut v, KEY_ULTRABEAT, "0");
        crate::projsettings::set(&mut v, KEY_LIBRARY, "1");
        assert!(!wanted(&v, Path::new("/x/kick.wav"), false));
        assert!(wanted(&v, Path::new("/lib/kick.wav"), true));
    }

    #[test]
    fn nothing_is_library_outside_the_library_root() {
        assert!(!is_library(Path::new("/definitely/not/a/library/file.wav")));
        assert_eq!(expand("/a/b"), PathBuf::from("/a/b"));
    }

    #[test]
    fn saving_a_project_without_ultrabeat_copies_nothing() {
        let mut app = crate::tm::test_app();
        let d = std::env::temp_dir().join(format!("lg-ubcopy-{}", std::process::id()));
        assert_eq!(save_ultrabeat(&mut app, &d), 0);
        assert!(!d.exists());
    }
}
