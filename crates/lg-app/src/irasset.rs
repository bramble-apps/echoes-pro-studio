//! Assets project setting "Copy Space Designer impulse responses into project": Space Designer's
//! Sampled IR parameter only numbers the user's impulse responses, so saving a project writes
//! which IR file each Space Designer instance uses (Resources/Impulse Responses/IRs.txt) and,
//! with the setting on, copies the files themselves into the package beside it. Opening the
//! project finds each IR again by name: an IR missing from the user's IR folders comes back from
//! the package copy (or its original place), and the Sampled IR number is set to its new index.

use crate::app::App;
use lg_fx::space_convolver::{ir_folders, user_irs, IR_MODE, SAMPLED_IR};
use std::path::{Path, PathBuf};

pub const KEY_IR: &str = "Assets /  / Copy Space Designer impulse responses into project";
const LIST: &str = "IRs.txt";

/// One Space Designer instance's IR: strip, insert slot, the IR file.
#[derive(Clone, Debug, PartialEq)]
pub struct Used {
    pub strip: usize,
    pub slot: usize,
    pub file: PathBuf,
}

fn is_space(name: &str) -> bool {
    matches!(name, "Space Designer" | "Space D" | "Space Convolver")
}

/// The sampled IRs the project's Space Designers use.
pub fn used(app: &App) -> Vec<Used> {
    let irs = user_irs();
    let mut v = Vec::new();
    for s in crate::mixstate::all_strips(app) {
        for (k, u) in crate::mixstate::inserts(app, s).iter().enumerate() {
            if !is_space(&u.name) {
                continue;
            }
            let Some((_, params, values)) = crate::pluginwin::effect_state_pub(app, s, k) else { continue };
            let get = |id: u32| params.iter().position(|p| p.id == id).map(|i| values[i]);
            if get(IR_MODE).unwrap_or(0.0) < 0.5 {
                continue;
            }
            let n = get(SAMPLED_IR).unwrap_or(0.0).round() as usize;
            if let Some(f) = n.checked_sub(1).and_then(|i| irs.get(i)) {
                v.push(Used { strip: s, slot: k, file: f.clone() });
            }
        }
    }
    v
}

/// The list file's text: strip, slot, the file kept (the package copy or the original).
pub fn to_text(list: &[Used]) -> String {
    list.iter().map(|u| format!("{}\t{}\t{}\n", u.strip, u.slot, u.file.display())).collect()
}

pub fn from_text(t: &str) -> Vec<Used> {
    t.lines()
        .filter_map(|l| {
            let mut f = l.splitn(3, '\t');
            Some(Used { strip: f.next()?.parse().ok()?, slot: f.next()?.parse().ok()?, file: PathBuf::from(f.next()?) })
        })
        .collect()
}

/// The project saved: its IRs listed (and copied with the setting on) in the package.
pub fn save(app: &App, pkg: &Path) {
    let dir = pkg.join("Resources").join("Impulse Responses");
    let list = used(app);
    if list.is_empty() {
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let _ = std::fs::create_dir_all(&dir);
    // (copies an earlier save left that no Space Designer uses any more go)
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let keep = list.iter().any(|u| u.file.file_name() == Some(e.file_name().as_os_str()));
        if !keep && e.file_name() != LIST {
            let _ = std::fs::remove_file(e.path());
        }
    }
    let copy = app.proj.on(KEY_IR);
    let kept: Vec<Used> = list
        .into_iter()
        .map(|u| {
            let file = if copy { crate::assetcopy::copy_into(&u.file, &dir).unwrap_or(u.file.clone()) } else { u.file.clone() };
            Used { file, ..u }
        })
        .collect();
    let _ = std::fs::write(dir.join(LIST), to_text(&kept));
}

/// The IR number (1-based Sampled IR) for `name` among `irs`.
pub fn number_of(irs: &[PathBuf], name: &std::ffi::OsStr) -> Option<usize> {
    irs.iter().position(|p| p.file_name() == Some(name)).map(|i| i + 1)
}

/// Brings an IR into the user's IR folder `into` unless one of that name is in `irs`; the file
/// it came from must exist.
pub fn restore(file: &Path, irs: &[PathBuf], into: &Path) -> bool {
    let Some(name) = file.file_name() else { return false };
    if number_of(irs, name).is_some() {
        return true;
    }
    file.is_file() && crate::assetcopy::copy_into(file, into).is_ok()
}

/// A project opened: each Space Designer finds its IR again.
pub fn after_open(app: &mut App, pkg: &Path) {
    let Ok(t) = std::fs::read_to_string(pkg.join("Resources").join("Impulse Responses").join(LIST)) else { return };
    let list = from_text(&t);
    let Some(into) = ir_folders().into_iter().next() else { return };
    let before = user_irs();
    for u in &list {
        restore(&u.file, &before, &into);
    }
    let irs = user_irs();
    for u in list {
        let Some(n) = u.file.file_name().and_then(|f| number_of(&irs, f)) else {
            app.tell(format!("Impulse response “{}” not found", u.file.display()));
            continue;
        };
        let Some(p) = crate::mixstate::inserts(app, u.strip).get(u.slot).cloned() else { continue };
        if !is_space(&p.name) {
            continue;
        }
        if let Ok(mut e) = app.engine.lock() {
            e.set_effect_param(crate::mixer::fx_strip(u.strip), u.slot, SAMPLED_IR, n as f32);
        }
        crate::mixstate::edit_inserts(app, u.strip, |v| {
            if let Some(x) = v.get_mut(u.slot) {
                let i = SAMPLED_IR as usize;
                if x.params.len() > i {
                    x.params[i] = n as f32;
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ir_list_round_trip_and_restore() {
        let list = vec![Used { strip: 2, slot: 1, file: PathBuf::from("/a/b/Hall Big.wav") }, Used { strip: crate::mixstate::MASTER, slot: 0, file: PathBuf::from("/x/Plate.wav") }];
        assert_eq!(from_text(&to_text(&list)), list);
        let d = std::env::temp_dir().join(format!("lg-irasset-{}", std::process::id()));
        let (pkg, user) = (d.join("pkg"), d.join("user"));
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::write(pkg.join("Room.wav"), b"ir").unwrap();
        // already among the user's IRs: nothing copied, the number is its index
        let irs = vec![user.join("Alpha.wav"), user.join("Room.wav")];
        assert!(restore(&pkg.join("Room.wav"), &irs, &user));
        assert!(!user.join("Room.wav").exists());
        assert_eq!(number_of(&irs, std::ffi::OsStr::new("Room.wav")), Some(2));
        // missing: copied from the package into the user's folder
        assert!(restore(&pkg.join("Room.wav"), &[], &user));
        assert_eq!(std::fs::read(user.join("Room.wav")).unwrap(), b"ir");
        // gone everywhere
        assert!(!restore(&pkg.join("Gone.wav"), &[], &user));
        let _ = std::fs::remove_dir_all(&d);
    }
}
