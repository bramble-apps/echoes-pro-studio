//! Control surface groups, the rest of Logic's group parameters: the Mixer's View ▸ Link Control
//! Surfaces (the Mixer and the surfaces follow each other's view), Follows Focused View (a
//! plug-in window brought to the front puts the surface in its plug-in or instrument mode),
//! Group Edit mode (the Mackie Group button: the V-Pots switch the settings of the Mix Group,
//! counted from Group Parameter Page), the group inspector's three areas (display, send and
//! plug-in, other parameters), and global assignments in relative mode only.

use crate::app::{App, MixerView};
use crate::surfext::{gx, set_gx};
use lg_core::ctrlsurf::{Assignment, ValueMode};
use std::cell::Cell;

pub const COMMANDS: &[&str] = &["Link Control Surfaces"];

/// The Channel Strip Parameter value of Group Edit mode.
pub const MODE_GROUP_EDIT: u8 = 12;

/// The mix group settings Group Edit mode switches, in Logic's Group Settings order.
pub const SETTINGS: [(&str, (usize, u8)); 12] = [
    ("Enabled", (9, 0)),
    ("Editing (Selection)", crate::mixstate::L_SELECT),
    ("Track Zoom", (2, 0x02)),
    ("Hide Track (H)", crate::mixstate::L_HIDE),
    ("Record Enable", crate::mixstate::L_RECORD),
    ("Input Monitoring", crate::mixstate::L_INPUT),
    ("Volume", crate::mixstate::L_VOLUME),
    ("Mute", crate::mixstate::L_MUTE),
    ("Pan", crate::mixstate::L_PAN),
    ("Solo", crate::mixstate::L_SOLO),
    ("Automation Mode", crate::mixstate::L_AUTOMATION),
    ("Color", crate::mixstate::L_COLOR),
];

/// The group inspector's areas and the parameters each shows (Logic's Control Surface Group
/// parameters: display, send and plug-in, other).
pub const AREAS: [(&str, &[&str]); 3] = [
    ("Display Parameters", &["Filter for All View", "Follows Focused View", "Surround Parameter", "Live Loops Column Bank"]),
    ("Send and Plug-in Parameters", &["Send Parameter", "EQ Band", "EQ Parameter", "Insert Type", "Insert Slot", "Split: no. of upper parameters", "Insert Type (Split Lower)", "Insert Slot (Split Lower)", "Open/Close Plug-in Window"]),
    ("Other Parameters", &["Mix Group", "Group Parameter Page", "Automation Group", "Parameter Page Shift Mode"]),
];

/// View ▸ Link Control Surfaces (on in a new setup, as Logic's).
pub fn linked(app: &App) -> bool {
    gx(app, 0, "Link Control Surfaces Off") == 0
}

pub fn command(app: &mut App, name: &str) -> bool {
    if name != "Link Control Surfaces" {
        return false;
    }
    let off = linked(app) as i32;
    set_gx(app, 0, "Link Control Surfaces Off", off);
    crate::surfaces::changed(app);
    true
}

pub fn checked(app: &App, label: &str) -> Option<bool> {
    (label == "Link Control Surfaces").then(|| linked(app))
}

/// The surface View Mode a Mixer view shows (All 1, Tracks 2, Single 3).
pub fn surface_view(v: MixerView) -> u8 {
    match v {
        MixerView::All => 1,
        MixerView::Tracks => 2,
        MixerView::Single => 3,
    }
}

/// The Mixer view a surface View Mode shows (Arrange: the Mixer's Tracks view).
pub fn mixer_view(v: u8) -> MixerView {
    match v {
        1 => MixerView::All,
        3 => MixerView::Single,
        _ => MixerView::Tracks,
    }
}

/// What changed since the last frame, linked: the Mixer's view to the surfaces' groups, or the
/// first group's view to the Mixer. Returns (mixer view, group view) after following.
pub fn follow_views(last: Option<(MixerView, u8)>, mixer: MixerView, group: u8) -> (MixerView, u8) {
    match last {
        Some((lm, _)) if lm != mixer => (mixer, if group == 0 && mixer == MixerView::Tracks { 0 } else { surface_view(mixer) }),
        Some((_, lg)) if lg != group => (mixer_view(group), group),
        Some(_) => (mixer, group),
        None => (mixer, if group == 0 && mixer == MixerView::Tracks { 0 } else { surface_view(mixer) }),
    }
}

thread_local! {
    static LAST_VIEW: Cell<Option<(MixerView, u8)>> = const { Cell::new(None) };
    static LAST_FOCUS: Cell<(Option<usize>, Option<(usize, usize)>)> = const { Cell::new((None, None)) };
}

/// Each frame (with surfaces installed): linked views, Follows Focused View.
pub fn frame(app: &mut App) {
    if app.hub.surf.devices.is_empty() || app.hub.surf.groups.is_empty() {
        return;
    }
    if linked(app) {
        let (mv, gv) = follow_views(LAST_VIEW.get(), app.mixer_view, app.hub.surf.groups[0].view);
        app.mixer_view = mv;
        for g in app.hub.surf.groups.iter_mut() {
            g.view = gv;
        }
        LAST_VIEW.set(Some((mv, gv)));
    } else {
        LAST_VIEW.set(None);
    }
    let now = (app.plugin_window, app.mix.fx_window);
    let before = LAST_FOCUS.replace(now);
    if now == before {
        return;
    }
    // the window that came to the front: an instrument window, else an Audio FX window
    let focus = if now.0 != before.0 && now.0.is_some() {
        now.0.map(|t| (t, None))
    } else if now.1 != before.1 {
        now.1.and_then(|(strip, slot)| track_of_strip(app, strip).map(|t| (t, Some(slot))))
    } else {
        None
    };
    let Some((t, slot)) = focus else { return };
    for row in 0..app.hub.surf.groups.len() {
        if gx(app, row, "Follows Focused View") == 1 {
            focus_group(app, row, t, slot);
        }
    }
}

fn track_of_strip(app: &App, strip: usize) -> Option<usize> {
    let n = app.project.as_ref()?.tracks.len();
    (0..n).find(|&t| crate::smartcontrols::View::Track(t).strip() == strip)
}

/// The group shows the focused plug-in's window: its plug-in (slot) or instrument mode on that
/// track.
pub fn focus_group(app: &mut App, row: usize, t: usize, slot: Option<usize>) {
    let sel = app.selected_track;
    let Some(g) = app.hub.surf.groups.get_mut(row) else { return };
    g.strip_param = if slot.is_some() { crate::surfpref::MODE_PLUGIN } else { crate::surfpref::MODE_INSTRUMENT };
    if g.track_lock.is_some() || sel != Some(t) {
        g.track_lock = Some(t);
    }
    set_gx(app, row, "Insert Type", slot.is_none() as i32);
    if let Some(s) = slot {
        set_gx(app, row, "Insert Slot", s as i32 + 1);
    }
}

/// The Mix Group a group edits in Group Edit mode (0-based): the Mix Group parameter, else the
/// selected track's group, else the first.
pub fn edited_group(app: &App, row: usize) -> Option<usize> {
    let n = app.mix.groups.len();
    let set = gx(app, row, "Mix Group");
    let g = if set > 0 { (set - 1) as usize } else { app.selected_track.and_then(|t| crate::mixext::groups_of(app, t).first().copied()).unwrap_or(0) };
    (g < n).then_some(g)
}

/// The setting V-Pot `k` switches in Group Edit mode: Group Parameter Page on the leftmost.
pub fn setting_at(app: &App, row: usize, k: usize) -> Option<usize> {
    let i = gx(app, row, "Group Parameter Page").max(0) as usize + k;
    (i < SETTINGS.len()).then_some(i)
}

pub fn setting_on(app: &App, g: usize, i: usize) -> bool {
    let Some(grp) = app.mix.groups.get(g) else { return false };
    match SETTINGS.get(i) {
        Some((_, (9, _))) => grp.on,
        Some((_, l)) => grp.links(*l),
        None => false,
    }
}

pub fn set_setting(app: &mut App, g: usize, i: usize, on: bool) {
    if g >= app.mix.groups.len() || i >= SETTINGS.len() || setting_on(app, g, i) == on {
        return;
    }
    crate::mixstate::checkpoint(app, "Group Settings");
    let grp = &mut app.mix.groups[g];
    match SETTINGS[i].1 {
        (9, _) => grp.on = on,
        l => grp.set(l, on),
    }
    app.dirty = true;
}

pub fn setting_label(i: usize) -> String {
    crate::surfpref::short_name(SETTINGS.get(i).map_or("", |s| s.0))
}

/// A Channel Strip Parameter mode's name (the modes the surface's buttons choose too).
pub fn mode_text(v: u8) -> &'static str {
    use crate::surfmodes as m;
    match v {
        MODE_GROUP_EDIT => "Group Edit",
        m::MODE_SEND => "Send",
        crate::surfpref::MODE_PLUGIN => "Plug-in",
        crate::surfpref::MODE_INSTRUMENT => "Instrument",
        m::MODE_EQ => "EQ",
        m::MODE_AUTO => "Automation",
        m::MODE_DISPLAYED => "Displayed Par.",
        m::MODE_FORMAT => "Format",
        m::MODE_INPUT => "Input",
        m::MODE_OUTPUT => "Output",
        m::MODE_GROUP => "Group",
        _ => "Other",
    }
}

/// The Mackie Group button: Group Edit mode on, or back to Pan.
pub fn group_button(app: &mut App, row: usize) {
    if let Some(g) = app.hub.surf.groups.get_mut(row) {
        g.strip_param = if g.strip_param == MODE_GROUP_EDIT { 1 } else { MODE_GROUP_EDIT };
    }
}

/// Global parameters that count steps (positions, values) work only with Relative controls;
/// switches (Cycle, Autopunch, markers by number, alerts) take any button.
pub fn global_needs_relative(param: &str) -> bool {
    !matches!(param, "Cycle" | "Autopunch" | "Go to Marker" | "Any Solo" | "Active Sense" | "Dummy" | "Alert Text" | "Alert Button" | "Alert Icon" | "Group Clutch" | "Automation of all tracks" | "Nudge Value" | "Scrub Status")
}

/// False when a global assignment's input is ignored: not Relative for a stepping parameter.
pub fn global_allowed(param: &str, a: &Assignment) -> bool {
    !global_needs_relative(param) || a.value_mode == ValueMode::Relative
}

/// The group inspector's areas below the main parameters.
pub fn rows(app: &mut App, ui: &mut egui::Ui, row: usize) {
    let mut edit = false;
    for (area, keys) in AREAS {
        egui::CollapsingHeader::new(area).id_salt(("cs-area", area, row)).default_open(area == "Other Parameters" && std::env::var_os("LG_GROUPEDIT_SNAP").is_some()).show(ui, |ui| {
            egui::Grid::new(("cs-area-g", area)).num_columns(2).show(ui, |ui| {
                for key in keys.iter().copied() {
                    ui.label(format!("{key}:"));
                    let (lo, hi) = match key {
                        "Mix Group" => (0, app.mix.groups.len() as i32),
                        "Group Parameter Page" => (0, SETTINGS.len() as i32 - 1),
                        k => crate::surfext::gx_range(k),
                    };
                    let mut v = gx(app, row, key);
                    let r = if (lo, hi) == (0, 1) && key != "Mix Group" {
                        let mut on = v == 1;
                        let r = ui.checkbox(&mut on, "");
                        v = on as i32;
                        r
                    } else if key == "Mix Group" {
                        let name = |k: i32| if k == 0 { "Selected Track's".to_string() } else { app.mix.groups.get(k as usize - 1).map_or(format!("Group {k}"), |g| g.label(k as usize - 1)) };
                        let mut r = egui::ComboBox::from_id_salt(("cs-mg", row)).selected_text(name(v)).show_ui(ui, |ui| {
                            for k in 0..=hi {
                                ui.selectable_value(&mut v, k, name(k));
                            }
                        });
                        if v != gx(app, row, key) {
                            r.response.mark_changed();
                        }
                        r.response
                    } else {
                        ui.add(egui::DragValue::new(&mut v).range(lo..=hi))
                    };
                    if r.changed() && v != gx(app, row, key) {
                        set_gx(app, row, key, v.clamp(lo, hi));
                        edit = true;
                    }
                    ui.end_row();
                }
            });
        });
    }
    if edit {
        crate::surfaces::changed(app);
    }
}

/// A Channel Strip Auxiliary (by number) or Output (Output 0: the Stereo Out, Studio's master)
/// assignment: volume, pan, mute, solo of that strip.
pub fn aux_output(app: &mut App, strip: &lg_core::ctrlsurf::Strip, param: &lg_core::ctrlsurf::StripParam, a: &Assignment, v: i32, res: f32) {
    use lg_core::ctrlsurf::{Strip, StripParam};
    let db01 = |db: f32| crate::automation::db_to_logic(db) / 127.0;
    let from01 = |u: f32| crate::automation::logic_to_db(u.clamp(0.0, 1.0) * 127.0).min(6.0);
    match strip {
        Strip::Output(0) if *param == StripParam::Volume => {
            if let Some(nv) = a.apply(v, crate::surfpref::master01(app), res) {
                crate::surfpref::set_master01(app, nv);
            }
        }
        Strip::Aux(k) => {
            let Some(x) = app.auxes.get(*k as usize) else { return };
            let cur = match param {
                StripParam::Volume => db01(x.volume_db),
                StripParam::Pan => (x.pan + 1.0) / 2.0,
                StripParam::Mute => x.mute as u8 as f32,
                StripParam::Solo => x.solo as u8 as f32,
                _ => return,
            };
            let steps = if param.is_switch() { 1.0 } else { res };
            let Some(nv) = a.apply(v, cur, steps) else { return };
            let x = &mut app.auxes[*k as usize];
            match param {
                StripParam::Volume => x.volume_db = from01(nv),
                StripParam::Pan => x.pan = (nv * 2.0 - 1.0).clamp(-1.0, 1.0),
                StripParam::Mute => x.mute = nv >= 0.5,
                _ => x.solo = nv >= 0.5,
            }
            app.dirty = true;
            app.sync_mix();
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_edit_mode_has_a_name() {
        assert_eq!(mode_text(MODE_GROUP_EDIT), "Group Edit");
    }

    #[test]
    fn linked_views_follow_each_other() {
        // first frame: the surfaces take the Mixer's view
        assert_eq!(follow_views(None, MixerView::All, 2), (MixerView::All, 1));
        // the Mixer changes: the surfaces follow
        assert_eq!(follow_views(Some((MixerView::All, 1)), MixerView::Single, 1), (MixerView::Single, 3));
        // the surface changes: the Mixer follows (Arrange shows the Mixer's Tracks)
        assert_eq!(follow_views(Some((MixerView::Single, 3)), MixerView::Single, 1), (MixerView::All, 1));
        assert_eq!(follow_views(Some((MixerView::All, 1)), MixerView::All, 0), (MixerView::Tracks, 0));
        assert_eq!(follow_views(Some((MixerView::Tracks, 0)), MixerView::Tracks, 0), (MixerView::Tracks, 0));
    }

    #[test]
    fn globals_relative_only() {
        let mut a = Assignment::learned("P", lg_core::ctrlsurf::parse_msg("B0 11 Lo7"), lg_core::ctrlsurf::Class::Global { param: "Playhead".into(), number: 0 });
        a.value_mode = ValueMode::Scaled;
        assert!(!global_allowed("Playhead", &a));
        assert!(global_allowed("Cycle", &a));
        a.value_mode = ValueMode::Relative;
        assert!(global_allowed("Playhead", &a));
    }

    #[test]
    fn group_edit_settings_and_areas() {
        assert_eq!(SETTINGS.len(), 12);
        assert_eq!(SETTINGS[6].0, "Volume");
        assert_eq!(AREAS.len(), 3);
        for (_, keys) in AREAS {
            for k in keys {
                assert!(lg_core::ctrlsurf::GROUP_PARAMS.contains(k) || ["Mix Group", "Group Parameter Page"].contains(k), "{k}");
            }
        }
    }
}
