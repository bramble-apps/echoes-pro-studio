//! The Audio File Editor's Preview routing (Control-click the Preview button): Auto-select Channel
//! Strip plays the file through the channel strip of the region's source track (its volume, and
//! silent while that track is muted or another is soloed); Preview Channel Strip plays it
//! through the Preview strip (unchanged level).

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::app::App;

pub const COMMANDS: &[&str] = &[];

static AUTO: AtomicBool = AtomicBool::new(false);

pub fn auto_select() -> bool {
    AUTO.load(Ordering::Relaxed)
}

pub fn set_auto(on: bool) {
    AUTO.store(on, Ordering::Relaxed);
}

/// The track holding an audio region of `file` (the selected region's when it is one).
pub fn source_track(app: &App, file: &Path) -> Option<usize> {
    let p = app.project.as_ref()?;
    let uses = |t: usize, r: usize| p.tracks.get(t).and_then(|tr| tr.regions.get(r)).and_then(|rg| rg.audio.as_ref()).is_some_and(|a| a.file == file);
    if let Some((t, r)) = app.selected_region {
        if uses(t, r) {
            return Some(t);
        }
    }
    (0..p.tracks.len()).find(|&t| (0..p.tracks[t].regions.len()).any(|r| uses(t, r)))
}

/// The prelisten level through the chosen channel strip.
pub fn routed_gain(app: &App, file: &Path, base: f32) -> f32 {
    if !auto_select() {
        return base;
    }
    let Some(p) = app.project.as_ref() else { return base };
    let Some(t) = source_track(app, file) else { return base };
    let tr = &p.tracks[t];
    let any_solo = p.tracks.iter().any(|x| x.solo);
    if tr.mute || (any_solo && !tr.solo) {
        return 0.0;
    }
    base * crate::app::db_to_gain(tr.volume_db)
}

/// The Control-click menu on the Preview button.
pub fn menu(ui: &mut egui::Ui) {
    for (name, auto) in [("Auto-select Channel Strip", true), ("Preview Channel Strip", false)] {
        let on = auto_select() == auto;
        if ui.button(if on { format!("✓ {name}") } else { name.to_string() }).clicked() {
            set_auto(auto);
            ui.close();
        }
    }
}
