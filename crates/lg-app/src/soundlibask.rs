//! At launch: when the Sound Library isn't installed, offers to download it.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::app::App;

pub const COMMANDS: &[&str] = &[];

/// Checked this session.
static DONE: AtomicBool = AtomicBool::new(false);

/// Each frame: the sounds prompt or download window while open (not in scripted runs).
pub fn frame(app: &mut App, ctx: &egui::Context) {
    if crate::soundsfetch::window(app, ctx) {
        return;
    }
    if DONE.load(Ordering::Relaxed) || app.automated || std::env::var_os("BRAMBLE_SOUNDS").is_some() {
        return;
    }
    DONE.store(true, Ordering::Relaxed);
    if lg_sounds::installed() {
        return;
    }
    crate::soundsfetch::prompt_at_launch(app);
    crate::soundsfetch::window(app, ctx);
}
