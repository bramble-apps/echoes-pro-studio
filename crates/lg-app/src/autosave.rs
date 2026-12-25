//! Autosave, as Logic's: while a project has unsaved changes it is written every few minutes to
//! an Autosave folder in its alternative (the project file itself is left alone). Opening a
//! project whose autosave is newer than its last save (after a crash) asks whether to use the
//! autosaved version; declining opens the last saved one. Saving removes the autosave.
//! Untitled projects, and files that aren't the user's (research samples, test files), autosave
//! to ~/Music/Bramble Studio/.Autosave instead (lg_core::session); an untitled autosave left by
//! an earlier run is offered for recovery at the next launch, before the Startup Action.

use std::path::{Path, PathBuf};

use crate::app::App;

/// Seconds between autosaves.
pub const EVERY: f64 = 120.0;

#[derive(Default)]
pub struct State {
    last: Option<f64>,
    /// After opening: the newer autosave found, waiting for the answer.
    pub ask: Option<PathBuf>,
    /// At launch: an untitled project's autosave from an earlier run, waiting for the answer.
    pub recover: Option<PathBuf>,
}

/// This run's name for its untitled autosave.
fn session() -> &'static str {
    static S: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    S.get_or_init(|| format!("Untitled-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)))
}

/// The open project's package (the .logicx above its alternative).
fn package_of(app: &App) -> Option<PathBuf> {
    let (alt, _) = app.file.as_ref()?;
    Some(alt.ancestors().find(|a| a.extension().is_some_and(|e| e == "logicx")).unwrap_or(alt).to_path_buf())
}

fn target(app: &App) -> lg_core::session::Target {
    lg_core::session::autosave_target(package_of(app).as_deref(), &crate::projfile::default_dir(), session())
}

/// A package's project data (its first alternative's).
fn package_data(pkg: &Path) -> Option<PathBuf> {
    let mut alts: Vec<PathBuf> = std::fs::read_dir(pkg.join("Alternatives")).ok()?.flatten().map(|e| e.path().join("ProjectData")).filter(|p| p.exists()).collect();
    alts.sort();
    alts.into_iter().next()
}

pub fn file_of(alt: &Path) -> PathBuf {
    alt.join("Autosave").join("ProjectData")
}

/// An autosave newer than the saved project data.
pub fn newer(alt: &Path) -> Option<PathBuf> {
    let a = file_of(alt);
    let am = std::fs::metadata(&a).ok()?.modified().ok()?;
    let sm = std::fs::metadata(alt.join("ProjectData")).ok().and_then(|m| m.modified().ok());
    (sm.is_none_or(|s| am > s)).then_some(a)
}

fn can(app: &App) -> bool {
    app.project.is_some() && !app.demo && app.pf.band.is_none() && !app.automated && !crate::ISOLATED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Each frame: an autosave when due.
pub fn frame(app: &mut App, ctx: &egui::Context) {
    ask_window(app, ctx);
    recover_window(app, ctx);
    if !app.dirty || !can(app) {
        app.autosave.last = None;
        return;
    }
    let now = ctx.input(|i| i.time);
    let last = *app.autosave.last.get_or_insert(now);
    if now - last < EVERY {
        return;
    }
    app.autosave.last = Some(now);
    write(app);
}

/// Writes the autosave (the project as Save would write it, into Autosave/).
pub fn write(app: &mut App) -> bool {
    if let lg_core::session::Target::Central(dest) = target(app) {
        let Some(p) = app.project.as_ref().cloned() else { return false };
        if let Some(d) = dest.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        return replace_dir_staged(&dest, |stage| {
            lg_core::newproj::save_new(&p, stage, true).map_err(std::io::Error::other)?;
            // (Echoes' own settings beside it: a recovered project gets its effects back too)
            extras_beside(app, &stage.join("Alternatives").join("000"));
            Ok(())
        })
        .is_ok();
    }
    let (Some(p), Some((alt, original))) = (app.project.as_ref(), app.file.as_ref()) else { return false };
    let Ok(saved) = lg_core::save::save(p, original) else { return false };
    let f = file_of(alt);
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if lg_core::save::write_atomic(&f, &saved.data).is_err() {
        return false;
    }
    if let Some(d) = f.parent().map(Path::to_path_buf) {
        extras_beside(app, &d);
    }
    true
}

/// Builds a replacement directory in a sibling staging path (hidden `.tmp` name so recovery
/// scans ignore it) and swaps it into `dest`, preserving the previous `dest` if `build` fails.
pub(crate) fn replace_dir_staged(dest: &Path, build: impl FnOnce(&Path) -> std::io::Result<()>) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);
    let parent = dest.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let name = dest.file_name().and_then(|n| n.to_str()).unwrap_or("autosave");
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let stage = parent.join(format!(".{name}.{pid}.{seq}.stage.tmp"));
    let backup = parent.join(format!(".{name}.{pid}.{seq}.prev.tmp"));
    let _ = std::fs::remove_dir_all(&stage);
    let _ = std::fs::remove_dir_all(&backup);
    if let Err(e) = build(&stage) {
        let _ = std::fs::remove_dir_all(&stage);
        return Err(e);
    }
    let had_dest = dest.exists();
    if had_dest {
        if let Err(e) = std::fs::rename(dest, &backup) {
            let _ = std::fs::remove_dir_all(&stage);
            return Err(e);
        }
    }
    if let Err(e) = std::fs::rename(&stage, dest) {
        if had_dest {
            let _ = std::fs::rename(&backup, dest);
        }
        let _ = std::fs::remove_dir_all(&stage);
        return Err(e);
    }
    if had_dest {
        let _ = std::fs::remove_dir_all(&backup);
    }
    Ok(())
}

/// Echoes' own settings written for the copy in `dir` (its ProjectData), as Save writes them
/// for the project: "Use Autosave" and a recovered project bring back what the Logic file can't
/// hold (issue 4: a Pedalboard lost when an autosave was used).
fn extras_beside(app: &mut App, dir: &Path) {
    let Ok(data) = std::fs::read(dir.join("ProjectData")) else { return };
    let keep = app.file.replace((dir.to_path_buf(), data));
    crate::projfile::write_extras(app);
    app.file = keep;
}

/// Saving: the autosave goes.
pub fn clear(app: &mut App) {
    // (an untitled project saved: its autosave under this run's name goes too)
    if let lg_core::session::Target::Central(dest) = lg_core::session::autosave_target(None, &crate::projfile::default_dir(), session()) {
        let _ = std::fs::remove_dir_all(dest);
    }
    if let lg_core::session::Target::Central(dest) = target(app) {
        let _ = std::fs::remove_dir_all(dest);
    }
    if let Some((alt, _)) = app.file.as_ref() {
        let _ = std::fs::remove_dir_all(alt.join("Autosave"));
    }
    app.autosave.last = None;
}

/// After opening: a newer autosave is offered.
pub fn after_open(app: &mut App) {
    app.autosave.ask = None;
    if app.automated || app.pf.band.is_some() {
        return;
    }
    match target(app) {
        lg_core::session::Target::Central(dest) => {
            // (a research or test file: its autosave is in the Autosave folder, not its package)
            let am = package_data(&dest).and_then(|d| Some((std::fs::metadata(&d).ok()?.modified().ok()?, d)));
            let sm = app.file.as_ref().and_then(|(alt, _)| std::fs::metadata(alt.join("ProjectData")).ok()?.modified().ok());
            app.autosave.ask = am.filter(|(a, _)| sm.is_none_or(|s| *a > s)).map(|x| x.1);
        }
        lg_core::session::Target::InPackage => {
            if let Some((alt, _)) = app.file.as_ref() {
                app.autosave.ask = newer(alt);
            }
        }
    }
}

/// At launch: an untitled project autosaved by an earlier run (Studio quit before it was saved)
/// is offered for recovery. True when the question is up (the Startup Action waits for it).
pub fn offer_untitled(app: &mut App) -> bool {
    if crate::ISOLATED.load(std::sync::atomic::Ordering::Relaxed) {
        return false;
    }
    app.autosave.recover = lg_core::session::leftover_untitled(&crate::projfile::default_dir()).into_iter().next();
    app.autosave.recover.is_some()
}

fn recover_window(app: &mut App, ctx: &egui::Context) {
    let Some(pkg) = app.autosave.recover.clone() else { return };
    let mut answer: Option<bool> = None;
    egui::Window::new("Recover Project").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
        ui.label("Echoes Pro Studio quit unexpectedly while an untitled project was open. Do you want to recover the autosaved version of the project?");
        ui.horizontal(|ui| {
            if ui.button("Don't Recover").clicked() {
                answer = Some(false);
            }
            if ui.button("Recover").clicked() {
                answer = Some(true);
            }
        });
    });
    match answer {
        Some(true) => {
            app.autosave.recover = None;
            // (taken over under this run's name, so it keeps being autosaved there until saved)
            let root = lg_core::session::autosave_root(&crate::projfile::default_dir());
            let mine = root.join(format!("{}.logicx", session()));
            let pkg = if std::fs::rename(&pkg, &mine).is_ok() { mine } else { pkg };
            for old in lg_core::session::leftover_untitled(&crate::projfile::default_dir()) {
                if old != pkg {
                    let _ = std::fs::remove_dir_all(old);
                }
            }
            app.open_path(&pkg);
            // (still untitled: Save asks where it goes)
            app.file = None;
            app.dirty = true;
        }
        Some(false) => {
            app.autosave.recover = None;
            for old in lg_core::session::leftover_untitled(&crate::projfile::default_dir()) {
                let _ = std::fs::remove_dir_all(old);
            }
            crate::prefs::startup(app);
        }
        None => {}
    }
}

fn ask_window(app: &mut App, ctx: &egui::Context) {
    let Some(f) = app.autosave.ask.clone() else { return };
    let mut answer: Option<bool> = None;
    egui::Window::new("Autosave").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
        ui.label("This project was autosaved after it was last saved (Studio may have quit unexpectedly). Use the autosaved version?");
        ui.horizontal(|ui| {
            if ui.button("Use Last Saved").clicked() {
                answer = Some(false);
            }
            if ui.button("Use Autosave").clicked() {
                answer = Some(true);
            }
        });
    });
    match answer {
        Some(true) => {
            app.autosave.ask = None;
            if let Ok(d) = std::fs::read(&f) {
                crate::projfile::revert_to(app, d, "Autosave");
            }
        }
        Some(false) => {
            app.autosave.ask = None;
            match target(app) {
                lg_core::session::Target::Central(dest) => {
                    let _ = std::fs::remove_dir_all(dest);
                }
                lg_core::session::Target::InPackage => {
                    if let Some(d) = f.parent() {
                        let _ = std::fs::remove_dir_all(d);
                    }
                }
            }
        }
        None => {}
    }
}

#[cfg(test)]
#[path = "autosave_tests.rs"]
mod atomic_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_autosave_is_found() {
        let alt = std::env::temp_dir().join(format!("lg-autosave-{}", std::process::id()));
        std::fs::create_dir_all(&alt).unwrap();
        std::fs::write(alt.join("ProjectData"), b"saved").unwrap();
        assert_eq!(newer(&alt), None);
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::create_dir_all(alt.join("Autosave")).unwrap();
        std::fs::write(file_of(&alt), b"auto").unwrap();
        assert_eq!(newer(&alt), Some(file_of(&alt)));
        let _ = std::fs::remove_dir_all(&alt);
    }
}
