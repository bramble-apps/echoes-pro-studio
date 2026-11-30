//! Headless checks for round 28's surface-group and articulation work.
//! LG_ARTIC_SNAP=1: the first instrument track gets Studio Strings' articulation set and its
//! instrument window opens (the header's Articulation pop-up).
//! LG_GROUPEDIT_SNAP=1: a Mackie Control installed, a mix group holding track 1, the group's Mix
//! Group set, the Mackie Group button pressed (Group Edit mode), Control Surfaces Setup open.

use crate::app::App;
use std::sync::atomic::{AtomicBool, Ordering};

static DONE: AtomicBool = AtomicBool::new(false);

pub fn frame(app: &mut App) {
    if app.project.is_none() || DONE.load(Ordering::Relaxed) {
        return;
    }
    let artic = std::env::var_os("LG_ARTIC_SNAP").is_some();
    let grp = std::env::var_os("LG_GROUPEDIT_SNAP").is_some();
    if std::env::var_os("LG_MOVEOUT_SNAP").is_some() {
        crate::moveout::snap_open("Audio 1#01.wav".into());
    }
    if std::env::var_os("LG_STEMCELL_SNAP").is_some() {
        crate::stemsplit::snap_open();
        app.live_loops.view = crate::liveloops::View::Both;
    }
    if !artic && !grp {
        DONE.store(true, Ordering::Relaxed);
        return;
    }
    DONE.store(true, Ordering::Relaxed);
    let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
    if artic && let Some(t) = (0..n).find(|&t| app.instrument_for(t).is_some()) {
        if let Some(set) = crate::artic::studio_set("Studio Strings") {
            app.artic.tracks.insert(t, set);
        }
        app.selected_track = Some(t);
        app.plugin_window = Some(t);
    }
    if grp {
        use crate::surfaces::{Device, Group, Model};
        app.hub.surf.devices.push(Device { model: Model::MackieControl, in_port: String::new(), out_port: String::new(), row: 0, col: 0, color: 0x3a8ee6, version: String::new(), transport_click: false, touchless: false, backlight_min: 30, serial: String::new(), touch_sens: 3, light: Default::default() });
        if app.hub.surf.groups.is_empty() {
            app.hub.surf.groups.push(Group::default());
        }
        if app.mix.groups.is_empty() {
            app.mix.groups.push(crate::mixstate::Group::new());
        }
        crate::mixext::set_groups(app, 0, &[0]);
        crate::surfext::set_gx(app, 0, "Mix Group", 1);
        crate::surfgrp::group_button(app, 0);
        app.hub.surf.sel_dev = Some(app.hub.surf.devices.len() - 1);
        app.hub.surf.setup_open = true;
    }
}
