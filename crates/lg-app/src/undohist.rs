//! Settings ▸ General ▸ Project Handling ▸ Save undo history with project, as Logic's: saving
//! also writes the project's undo steps (the most recent ones) into its alternative's "Undo
//! History" folder — each step's project data as Save writes it, with its Score data and region
//! extras — and opening the project reads them back, so Undo goes on where it left off. Off:
//! the folder is removed on saving.

use std::path::{Path, PathBuf};

use crate::app::App;

pub const COMMANDS: &[&str] = &[];

pub const KEY: &str = "General / Project Handling / Save undo history with project";

/// At most this many steps are kept with the project.
pub const KEEP: usize = 20;

fn dir_of(alt: &Path) -> PathBuf {
    alt.join("Undo History")
}

/// The index file's line for a step, and back: "n\tname\tprograms".
pub fn index_line(n: usize, name: &str, programs: &[u8]) -> String {
    let pr: Vec<String> = programs.iter().map(|x| x.to_string()).collect();
    format!("{n}\t{}\t{}\n", name.replace(['\t', '\n'], " "), pr.join(","))
}

pub fn parse_index(l: &str) -> Option<(usize, String, Vec<u8>)> {
    let w: Vec<&str> = l.split('\t').collect();
    if w.len() < 3 {
        return None;
    }
    Some((w[0].parse().ok()?, w[1].to_string(), w[2].split(',').filter_map(|x| x.trim().parse().ok()).collect()))
}

/// On Save: the undo history written (or removed when the setting is off).
pub fn save(app: &App) {
    let Some((alt, original)) = app.file.as_ref() else { return };
    let dir = dir_of(alt);
    let _ = std::fs::remove_dir_all(&dir);
    if app.logic_settings.get(KEY) == "0" || app.undo.is_empty() {
        return;
    }
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let from = app.undo.len().saturating_sub(KEEP);
    let mut index = String::from("# Bramble Studio: undo history\n");
    for (n, (name, p, programs)) in app.undo.iter().enumerate().skip(from) {
        let Ok(saved) = lg_core::save::save(p, original) else { continue };
        if std::fs::write(dir.join(format!("{n}.ProjectData")), &saved.data).is_err() {
            continue;
        }
        let _ = std::fs::write(dir.join(format!("{n}.score")), crate::scorefile::text(p));
        let _ = std::fs::write(dir.join(format!("{n}.extras")), crate::regionparams::extras_text(p));
        index += &index_line(n, name, programs);
    }
    let _ = std::fs::write(dir.join("index"), index);
}

/// After opening: the saved undo steps back into the undo history.
pub fn after_open(app: &mut App) {
    if app.logic_settings.get(KEY) == "0" {
        return;
    }
    let Some((alt, _)) = app.file.as_ref() else { return };
    let dir = dir_of(alt);
    let Ok(index) = std::fs::read_to_string(dir.join("index")) else { return };
    let path = app.project.as_ref().map(|p| p.path.clone()).unwrap_or_default();
    let mut steps = Vec::new();
    for (n, name, programs) in index.lines().filter(|l| !l.starts_with('#')).filter_map(parse_index) {
        let Ok(data) = std::fs::read(dir.join(format!("{n}.ProjectData"))) else { continue };
        let Ok(mut p) = lg_core::project::open_alternative(&path, alt, &data) else { continue };
        if let Ok(t) = std::fs::read_to_string(dir.join(format!("{n}.score"))) {
            let ids: Vec<u64> = p.tracks.iter().map(|t| t.extra.id).collect();
            let mut s = lg_core::score::Score::default();
            if s.apply_text(&t, |i| ids.get(i).copied()) {
                p.score = s;
            }
        }
        if let Ok(t) = std::fs::read_to_string(dir.join(format!("{n}.extras"))) {
            crate::regionparams::apply_extras(&mut p, &t);
        }
        steps.push((name, p, programs));
    }
    if !steps.is_empty() {
        app.undo = steps;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn undo_index_lines() {
        let l = super::index_line(3, "Move\tRegion", &[0, 33, 5]);
        assert_eq!(super::parse_index(l.trim_end()), Some((3, "Move Region".to_string(), vec![0, 33, 5])));
    }
}
