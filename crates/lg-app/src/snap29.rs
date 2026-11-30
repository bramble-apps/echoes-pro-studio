//! Headless checks for round 29 and pieces owed from round 28.
//! LG_QPUNCH_SNAP=1: the Quick Punch-In "not enough channel strips" dialog (two armed tracks).
//! LG_SILENCE_SNAP=1: Remove Silence's Replace / Don't Replace sheet (from the Project Audio Browser).
//! LG_PAUSE_SNAP=1: the control bar with the optional Pause and Skip Cycle buttons shown.

use crate::app::App;
use std::sync::atomic::{AtomicBool, Ordering};

static DONE: AtomicBool = AtomicBool::new(false);

pub fn frame(app: &mut App) {
    if app.project.is_none() || DONE.swap(true, Ordering::Relaxed) {
        return;
    }
    if std::env::var_os("LG_QPUNCH_SNAP").is_some() {
        app.ctx.data_mut(|d| d.insert_temp(crate::b28c::ask_id(), 2usize));
    }
    if std::env::var_os("LG_SILENCE_SNAP").is_some() {
        crate::b28c::ask_replace_silence();
    }
    if std::env::var_os("LG_PAUSE_SNAP").is_some() {
        crate::transportx::set_shown(app, vec!["Free Tempo Recording".into(), "Pause".into(), "Skip Cycle".into()]);
    }
}
