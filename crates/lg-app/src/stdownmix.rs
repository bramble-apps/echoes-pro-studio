//! Smart Tempo Editor ▸ View ▸ Downmix Waveform, as Logic's: shown only for a region in a Smart
//! Tempo multitrack set; when on, the set's downmix (its files summed) is drawn as a darker
//! waveform over the selected file's in the main display.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use egui::{pos2, Color32, Painter, Rect, Stroke};

use crate::app::App;

// ("Downmix Waveform" is listed with the Smart Tempo Editor's commands in audioedit.rs)
pub const COMMANDS: &[&str] = &[];

static SHOW: AtomicBool = AtomicBool::new(false);

/// The sets' downmixes (by their files): mono samples and rate.
static CACHE: Mutex<Option<HashMap<Vec<PathBuf>, (Vec<f32>, u32)>>> = Mutex::new(None);

pub fn available(app: &App) -> bool {
    crate::smarttempo::selected(app).is_some_and(|rt| crate::stmulti::set_of(app, &rt.file).is_some())
}

pub fn checked(app: &App, label: &str) -> Option<bool> {
    (label == "Downmix Waveform" && available(app)).then(|| SHOW.load(Ordering::Relaxed))
}

pub fn command(app: &App, name: &str) -> bool {
    if name != "Downmix Waveform" || !available(app) {
        return false;
    }
    SHOW.store(!SHOW.load(Ordering::Relaxed), Ordering::Relaxed);
    true
}

/// The region header of a multitrack set's region is a pop-up: every file of the set (choosing
/// one shows its region in the editor) and the Downmix (its waveform shown).
pub fn file_popup(app: &mut App, ui: &mut egui::Ui, r: Rect, file: &Path) {
    let Some(set) = crate::stmulti::set_of(app, file) else { return };
    let files: Vec<PathBuf> = app.stm.sets.get(set).map_or(Vec::new(), |s| s.files.iter().map(|f| f.0.clone()).collect());
    let resp = ui.interact(r, ui.scope_id().with("st-set-file"), egui::Sense::click()).on_hover_text("Choose a file of the multitrack set, or its downmix");
    let mut pick: Option<Option<PathBuf>> = None;
    egui::Popup::menu(&resp).show_fit(|ui| {
        for f in &files {
            let name = f.file_name().map_or_else(|| f.display().to_string(), |n| n.to_string_lossy().to_string());
            if ui.add(egui::Button::selectable(f.as_path() == file, name)).clicked() {
                pick = Some(Some(f.clone()));
                ui.close();
            }
        }
        ui.separator();
        if ui.add(egui::Button::selectable(SHOW.load(Ordering::Relaxed), "Downmix")).clicked() {
            pick = Some(None);
            ui.close();
        }
    });
    match pick {
        Some(Some(f)) => {
            let at = app.project.as_ref().and_then(|p| p.tracks.iter().enumerate().find_map(|(t, tr)| tr.regions.iter().position(|x| x.audio.as_ref().is_some_and(|a| a.file == f)).map(|r| (t, r))));
            if let Some((t, r)) = at {
                app.selected_region = Some((t, r));
                app.selected_track = Some(t);
            }
        }
        Some(None) => SHOW.store(!SHOW.load(Ordering::Relaxed), Ordering::Relaxed),
        None => {}
    }
}

/// The downmix of several files: their mono samples summed (shorter ones padded), and the rate
/// (the first file's; files at other rates are left out).
pub fn mix(files: &[(Vec<f32>, u32)]) -> (Vec<f32>, u32) {
    let rate = files.first().map_or(48_000, |f| f.1);
    let n = files.iter().filter(|f| f.1 == rate).map(|f| f.0.len()).max().unwrap_or(0);
    let mut out = vec![0f32; n];
    for (s, r) in files.iter().filter(|f| f.1 == rate) {
        let _ = r;
        for (o, x) in out.iter_mut().zip(s) {
            *o += *x;
        }
    }
    (out, rate)
}

fn downmix_of(app: &App, file: &Path) -> Option<(Vec<f32>, u32)> {
    let set = crate::stmulti::set_of(app, file)?;
    let files: Vec<PathBuf> = app.stm.sets.get(set)?.files.iter().map(|f| f.0.clone()).collect();
    let mut g = CACHE.lock().ok()?;
    let m = g.get_or_insert_with(HashMap::new);
    if let Some(x) = m.get(&files) {
        return Some(x.clone());
    }
    let audio: Vec<(Vec<f32>, u32)> = files.iter().filter_map(|f| lg_audio::AudioFile::read(f).ok().map(|a| (a.mono(), a.rate))).collect();
    let d = mix(&audio);
    m.insert(files, d.clone());
    Some(d)
}

/// Draws the downmix over the main display `main` (file seconds `view_start` + x · `spp`).
pub fn draw(app: &App, p: &Painter, main: Rect, file: &Path, view_start: f64, spp: f64) {
    if !SHOW.load(Ordering::Relaxed) || !available(app) {
        return;
    }
    let Some((s, rate)) = downmix_of(app, file) else { return };
    let peak = s.iter().fold(0f32, |a, x| a.max(x.abs())).max(1e-6);
    let mid = main.center().y;
    let half = main.height() * 0.45;
    let col = Color32::from_black_alpha(130);
    let mut x = main.min.x;
    while x < main.max.x {
        let a = ((view_start + (x - main.min.x) as f64 * spp) * rate as f64).max(0.0) as usize;
        let b = (((view_start + (x + 1.0 - main.min.x) as f64 * spp) * rate as f64) as usize).max(a + 1).min(s.len());
        if a < s.len() {
            let v = s[a..b].iter().fold(0f32, |m, y| m.max(y.abs())) / peak;
            if v > 0.002 {
                p.line_segment([pos2(x, mid - v * half), pos2(x, mid + v * half)], Stroke::new(1.0, col));
            }
        }
        x += 1.0;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn downmix_sums_the_set() {
        let (m, r) = super::mix(&[(vec![0.1, 0.2, 0.3], 48_000), (vec![0.5], 48_000), (vec![9.0, 9.0], 44_100)]);
        assert_eq!(r, 48_000);
        assert_eq!(m.len(), 3);
        assert!((m[0] - 0.6).abs() < 1e-6 && (m[2] - 0.3).abs() < 1e-6);
    }
}
