//! Content Catch for the editors that follow a Link (Piano Roll, Event List): with Catch on and
//! the link set to Content, the editor shows the region at the playhead on the selected
//! track while the song plays. Catch Content by Position (Settings ▸ General ▸
//! Catch, or the Catch button's shortcut menu) takes the region at the playhead of any track
//! when the selected track has none there.

use std::sync::Mutex;

use crate::app::App;
use lg_core::Project;

/// The command names run here (build.rs and tool/checklist.py read this list).
#[allow(dead_code)]
pub const COMMANDS: &[&str] = &["Catch Content by Position"];

pub const SETTING: &str = "General / Catch / Catch content by position if Catch and Link are enabled";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Catch {
    /// Content Catch on in the Piano Roll / Event List.
    pub roll: bool,
    pub events: bool,
    /// Set from the Catch button's menu; None: the Settings default.
    pub by_position: Option<bool>,
    /// The Piano Roll's own Catch button (on by default, as in Logic): while playing its view
    /// follows the playhead.
    pub roll_view: bool,
}

static STATE: Mutex<Catch> = Mutex::new(Catch { roll: false, events: false, by_position: None, roll_view: true });

/// The Piano Roll's Catch button.
pub fn toggle_roll_view() {
    set(|c| c.roll_view = !c.roll_view);
}

pub fn state() -> Catch {
    *STATE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn set(f: impl FnOnce(&mut Catch)) {
    f(&mut STATE.lock().unwrap_or_else(|e| e.into_inner()));
}

/// View ▸ Link ▸ Content turns Content Catch on (Catch itself stays as it is).
pub fn link_changed(events: bool, mode: u8) {
    if mode == 2 {
        set(|c| if events { c.events = true } else { c.roll = true });
    } else {
        set(|c| if events { c.events = false } else { c.roll = false });
    }
}

pub fn by_position(app: &App) -> bool {
    state().by_position.unwrap_or_else(|| app.logic_settings.on(SETTING))
}

/// The region of `track` that holds `tick` (the last to start when they overlap).
pub fn region_at(p: &Project, track: usize, tick: u32) -> Option<usize> {
    let t = p.tracks.get(track)?;
    t.regions.iter().enumerate().filter(|(_, r)| r.start <= tick && tick < r.start + r.length).max_by_key(|(_, r)| r.start).map(|(i, _)| i)
}

/// The region an editor catches at `tick`: on the selected track, else (by position) on any.
pub fn caught(p: &Project, selected: Option<usize>, tick: u32, by_position: bool) -> Option<(usize, usize)> {
    if let Some(t) = selected {
        if let Some(r) = region_at(p, t, tick) {
            return Some((t, r));
        }
    }
    if by_position {
        (0..p.tracks.len()).find_map(|t| region_at(p, t, tick).map(|r| (t, r)))
    } else {
        None
    }
}

/// What the linked editor shows now, when Content Catch applies (Catch on, link on Content).
pub fn editor_region(app: &App, events: bool, link_mode: u8) -> Option<(usize, usize)> {
    let st = state();
    if link_mode != 2 || !(if events { st.events } else { st.roll }) || app.catch_off || !app.fit.catch || !app.playing() {
        return None;
    }
    let p = app.project.as_ref()?;
    caught(p, app.selected_track.or(app.selected_region.map(|r| r.0)), app.position().max(0.0) as u32, by_position(app))
}

pub fn command(_app: &mut App, name: &str) -> bool {
    if name != "Catch Content by Position" {
        return false;
    }
    set(|c| c.by_position = Some(!c.by_position.unwrap_or(false)));
    true
}

/// The Catch button's shortcut menu: Catch Content by Position, offered while Catch and Link
/// are enabled.
pub fn button_menu(app: &mut App, ui: &mut egui::Ui) {
    let linked = crate::rolllink::links().roll == 2 || crate::rolllink::links().events == 2;
    ui.add_enabled_ui(app.fit.catch && linked, |ui| {
        let mut on = by_position(app);
        if ui.checkbox(&mut on, "Catch Content by Position").changed() {
            set(|c| c.by_position = Some(on));
            ui.close();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(start: u32, length: u32) -> lg_core::Region {
        let mut r = crate::tm::test_app().project.unwrap().tracks.iter().find_map(|t| t.regions.first().cloned()).unwrap();
        r.start = start;
        r.length = length;
        r
    }

    #[test]
    fn content_catch_follows_the_playhead_on_the_selected_track() {
        let mut p = crate::tm::test_app().project.unwrap();
        for t in p.tracks.iter_mut() {
            t.regions.clear();
        }
        p.tracks[0].regions = vec![region(0, 960), region(960, 960)];
        p.tracks[1].regions = vec![region(1920, 960)];
        assert_eq!(caught(&p, Some(0), 100, false), Some((0, 0)));
        assert_eq!(caught(&p, Some(0), 1000, false), Some((0, 1)));
        assert_eq!(caught(&p, Some(0), 2000, false), None);
        assert_eq!(caught(&p, Some(0), 2000, true), Some((1, 0)));
    }

    #[test]
    fn linking_to_content_turns_content_catch_on() {
        let _g = crate::rolllink::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        link_changed(false, 2);
        assert!(state().roll);
        link_changed(false, 0);
        assert!(!state().roll);
    }
}
