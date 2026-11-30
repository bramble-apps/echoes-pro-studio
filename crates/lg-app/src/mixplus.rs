//! Mixer extras: tracks for aux strips (Options ▸ Create Tracks / Create Track Stack for
//! Selected Channel Strips), group editing (Editing (Selection) + Quantize-Locked (Audio)),
//! the Group Settings window's New / Delete and the H checkbox's mixed state, and the Undo
//! History's "Include Parameter Changes From" Mixer / Plug-in buttons.

use std::collections::BTreeMap;

use crate::app::App;
use crate::mixer::AUX;
use crate::mixstate::{self, Group, L_SELECT, VCA};

pub const COMMANDS: &[&str] = &[
    "Create Tracks for Selected Channel Strips",
    "Create Track Stack for Selected Channel Strips",
    "Create Tracks for Signal Flow Channel Strips",
    "New Group",
    "Delete Group",
];

/// Group Settings ▸ Quantize-Locked (Audio): kept in the group's link mask (byte 2, bit 3).
pub const L_QLOCK: (usize, u8) = (2, 0x08);

// ---- Settings ▸ Audio ▸ I/O Assignments ▸ Output Stereo: the output pair and Mirroring -----------

use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};

static OUT_PAIR: AtomicU16 = AtomicU16::new(0);
static OUT_MIRROR: AtomicBool = AtomicBool::new(false);
static DEVICE_CHANNELS: AtomicU16 = AtomicU16::new(2);

pub const OUT_PAIR_KEY: &str = "Audio / I/O Assignments / Output Stereo";
pub const OUT_MIRROR_KEY: &str = "Audio / I/O Assignments / Output Stereo Mirroring";

/// The open device's channel count (how many output pairs there are, hence how many output
/// strips the interface offers).
pub fn set_device_channels(n: u16) {
    DEVICE_CHANNELS.store(n.max(2), Ordering::Relaxed);
}

pub fn device_channels() -> u16 {
    DEVICE_CHANNELS.load(Ordering::Relaxed)
}

/// The output pairs the interface offers, 0-based pair numbers (Output 1-2, 3-4 ...).
pub fn output_pairs() -> Vec<u16> {
    (0..device_channels() / 2).collect()
}

pub fn pair_label(p: u16) -> String {
    format!("Output {}-{}", p * 2 + 1, p * 2 + 2)
}

/// "Output 3-4" to pair 1.
pub fn parse_pair(s: &str) -> u16 {
    s.strip_prefix("Output ").and_then(|r| r.split('-').next()).and_then(|n| n.trim().parse::<u16>().ok()).map_or(0, |n| n.saturating_sub(1) / 2)
}

/// Mirroring is available for the pairs other than 1-2.
pub fn mirroring_available(pair: u16) -> bool {
    pair != 0
}

/// The stereo mix's sample for device channel `ch` of `chans`: on the chosen pair, and on
/// outputs 1-2 as well with Mirroring (only for a pair other than 1-2).
pub fn route_sample(ch: u16, chans: u16, l: f32, r: f32) -> f32 {
    let mut pair = OUT_PAIR.load(Ordering::Relaxed);
    if pair * 2 + 1 >= chans {
        pair = 0;
    }
    let mirror = OUT_MIRROR.load(Ordering::Relaxed) && mirroring_available(pair);
    if ch == pair * 2 || (mirror && ch == 0) {
        l
    } else if ch == pair * 2 + 1 || (mirror && ch == 1) {
        r
    } else {
        0.0
    }
}

/// Takes the settings' pair and Mirroring to the output (every frame, cheap).
pub fn sync_out(app: &App) {
    let pair = parse_pair(&app.logic_settings.get(OUT_PAIR_KEY));
    OUT_PAIR.store(pair, Ordering::Relaxed);
    OUT_MIRROR.store(app.logic_settings.get(OUT_MIRROR_KEY) == "On", Ordering::Relaxed);
}

/// The Output Stereo section of Settings ▸ Audio ▸ I/O Assignments: the Output pop-up and
/// the Mirroring checkbox. True when a setting changed.
pub fn output_stereo_ui(app: &mut App, ui: &mut egui::Ui) -> bool {
    let mut changed = false;
    let cur = parse_pair(&app.logic_settings.get(OUT_PAIR_KEY));
    ui.label(egui::RichText::new("Output Stereo").strong());
    ui.horizontal(|ui| {
        ui.label("Output:");
        egui::ComboBox::from_id_salt("io-out-stereo").selected_text(pair_label(cur)).show_ui(ui, |ui| {
            for p in output_pairs() {
                if ui.selectable_label(p == cur, pair_label(p)).clicked() {
                    app.logic_settings.0.insert(OUT_PAIR_KEY.into(), pair_label(p));
                    changed = true;
                }
            }
        });
    });
    let mut m = app.logic_settings.get(OUT_MIRROR_KEY) == "On";
    if ui.add_enabled(mirroring_available(cur), egui::Checkbox::new(&mut m, "Mirroring (also on Output 1-2)")).changed() {
        app.logic_settings.0.insert(OUT_MIRROR_KEY.into(), if m { "On" } else { "Off" }.into());
        changed = true;
    }
    ui.separator();
    changed
}

// ---- MIDI Mono Mode (MPE): a voice per channel, each channel monophonic, 15 notes at most ---------

/// MIDI Mono Mode allows 15 notes at once (the 16th channel is the base channel).
pub const MPE_MAX_NOTES: usize = 15;

/// The base channel (0-based) an instrument's MIDI Mono Mode uses, None when it is off or the
/// instrument has no such mode.
pub fn mono_mode_base(ins: &dyn lg_dsp::Instrument) -> Option<u8> {
    // (Retro Synth names its MPE setting "MIDI Mono Mode (MPE)"; its "MIDI Mono Mode" is the
    // Poly / Mono / Legato voice mode)
    let ps = ins.params();
    let p = ps.iter().find(|p| p.name == "MIDI Mono Mode (MPE)").or_else(|| ps.iter().find(|p| p.name == "MIDI Mono Mode"))?;
    match ins.get(p.id).round() as i32 {
        1 => Some(0),
        2 => Some(15),
        _ => None,
    }
}

/// The notes sounding per track in MIDI Mono Mode, oldest first: (channel, pitch).
#[derive(Clone, Debug, Default)]
pub struct MpeGuard {
    notes: BTreeMap<usize, Vec<(u8, u8)>>,
}

impl MpeGuard {
    /// A note starts on member channel `chan`: the notes to release first (the channel's own
    /// note, as each channel is monophonic, and the oldest when 15 already sound).
    pub fn on(&mut self, track: usize, chan: u8, pitch: u8) -> Vec<(u8, u8)> {
        let v = self.notes.entry(track).or_default();
        let mut free = Vec::new();
        if let Some(k) = v.iter().position(|n| n.0 == chan) {
            free.push(v.remove(k));
        }
        while v.len() >= MPE_MAX_NOTES {
            free.push(v.remove(0));
        }
        v.push((chan, pitch));
        free
    }

    pub fn off(&mut self, track: usize, chan: u8, pitch: u8) {
        if let Some(v) = self.notes.get_mut(&track) {
            v.retain(|n| *n != (chan, pitch));
        }
    }

    pub fn sounding(&self, track: usize) -> usize {
        self.notes.get(&track).map_or(0, |v| v.len())
    }
}

/// State of this file's features (a field of `Mix`).
#[derive(Clone, Debug, Default)]
pub struct Extra {
    /// Undo History ▸ Include Parameter Changes From: Mixer, Plug-in.
    pub hist_mixer: bool,
    pub hist_plugin: bool,
    /// Strip (aux, VCA or Stereo Out, as the Mixer numbers them) -> the track made for it.
    pub aux_track: BTreeMap<usize, usize>,
    /// Aux / output tracks linked by track id, kept equal to their strips (auxtracks.rs).
    pub aux_tracks: crate::auxtracks::State,
    /// The region selection last spread over a group's tracks.
    last_spread: Option<(usize, usize)>,
    /// A drag across strips from an empty part of the Mixer: where it began.
    drag_from: Option<egui::Pos2>,
    /// The output strips and the Master strip (outstrips.rs).
    pub outs: crate::outstrips::State,
}

/// Group editing is on: both Editing (Selection) and Quantize-Locked (Audio) are selected.
pub fn group_editing(g: &Group) -> bool {
    g.on && g.links(L_SELECT) && g.links(L_QLOCK)
}

/// The tracks that edit together with track `t` (the other members of its editing groups).
pub fn editing_members(app: &App, t: usize) -> Vec<usize> {
    if !app.mix.groups_enabled {
        return Vec::new();
    }
    let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
    let mut v = Vec::new();
    for g in crate::mixext::groups_of(app, t) {
        if !app.mix.groups.get(g).is_some_and(group_editing) {
            continue;
        }
        for o in 0..n {
            if o != t && !v.contains(&o) && crate::mixext::groups_of(app, o).contains(&g) {
                v.push(o);
            }
        }
    }
    v.sort_unstable();
    v
}

/// The group's tracks' Hide states: Some(true) all hidden, Some(false) none, None differing
/// (the H checkbox shows a dash).
pub fn hide_state(app: &App, g: usize) -> Option<bool> {
    let p = app.project.as_ref()?;
    let states: Vec<bool> = (0..p.tracks.len()).filter(|&t| crate::mixext::groups_of(app, t).contains(&g)).map(|t| p.tracks[t].extra.hidden).collect();
    let first = *states.first()?;
    states.iter().all(|s| *s == first).then_some(first)
}

/// Sets Hide on every track of group `g`.
pub fn set_group_hidden(app: &mut App, g: usize, hidden: bool) {
    let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
    let members: Vec<usize> = (0..n).filter(|&t| crate::mixext::groups_of(app, t).contains(&g)).collect();
    if let Some(p) = app.project.as_mut() {
        for t in members {
            p.tracks[t].extra.hidden = hidden;
        }
    }
    app.dirty = true;
}

/// The Group Settings window's extra rows: Quantize-Locked (Audio), the H checkbox with its
/// mixed (dash) state. Returns the group changed.
pub fn settings_rows(app: &mut App, ui: &mut egui::Ui, g: usize, grp: &mut Group) {
    let mut on = grp.links(L_QLOCK);
    if ui.checkbox(&mut on, "Quantize-Locked (Audio)").changed() {
        grp.set(L_QLOCK, on);
    }
    let state = hide_state(app, g);
    let label = match state {
        None => "H  -",
        Some(true) => "H  (all hidden)",
        Some(false) => "H",
    };
    let mut h = state == Some(true);
    if ui.checkbox(&mut h, label).changed() {
        set_group_hidden(app, g, h);
    }
}

/// While a region is selected on a track of an editing group, the same region of every other
/// member track is selected with it (so moving, resizing and arranging go together).
pub fn spread_region_selection(app: &mut App) {
    let Some((t, ri)) = app.selected_region else {
        app.mix.x.last_spread = None;
        return;
    };
    if app.mix.x.last_spread == Some((t, ri)) {
        return;
    }
    app.mix.x.last_spread = Some((t, ri));
    let members = editing_members(app, t);
    if members.is_empty() {
        return;
    }
    let Some(p) = app.project.as_ref() else { return };
    let Some(r) = p.tracks.get(t).and_then(|tr| tr.regions.get(ri)) else { return };
    let (start, len) = (r.start, r.length);
    let mut sel = vec![(t, ri)];
    for o in members {
        if let Some(k) = p.tracks[o].regions.iter().position(|x| x.start == start && x.length == len) {
            sel.push((o, k));
        }
    }
    for s in sel {
        if !app.selected_regions.contains(&s) {
            app.selected_regions.push(s);
        }
    }
}

/// The name, level and pan of an aux, VCA or output (Stereo Out) strip a track is made for.
fn strip_info(app: &App, s: usize) -> Option<(String, f32, f32)> {
    if s == mixstate::MASTER {
        return Some(("Stereo Out".to_string(), 0.0, 0.0));
    }
    if s >= VCA {
        return app.mix.vcas.get(s - VCA).map(|v| (v.name.clone(), v.volume_db, 0.0));
    }
    if s >= AUX {
        return app.auxes.get(s - AUX).map(|a| (a.name.clone(), a.volume_db, a.pan));
    }
    None
}

/// Strip `s` is an aux with no track yet (its shortcut menu offers Create Track).
pub fn can_create_track(app: &App, s: usize) -> bool {
    (AUX..VCA).contains(&s) && !app.mix.x.aux_track.contains_key(&s) && strip_info(app, s).is_some()
}

/// Tracks for the selected aux, VCA and output strips (their level and pan carried over); true
/// when any made. Strips that already have a track are left out.
pub fn create_tracks(app: &mut App, stack: bool) -> bool {
    let strips: Vec<usize> = app.mix.selected.iter().copied().filter(|s| *s >= AUX && !app.mix.x.aux_track.contains_key(s) && strip_info(app, *s).is_some()).collect();
    if strips.is_empty() {
        app.tell("Select aux, VCA or output channel strips that have no track yet");
        return false;
    }
    app.checkpoint("Create Tracks for Selected Channel Strips");
    let mut made = Vec::new();
    for s in strips {
        let Some((name, vol, pan)) = strip_info(app, s) else { continue };
        let Some(p) = app.project.as_mut() else { return false };
        let row = p.tracks.len() as u32 + 1;
        p.tracks.push(lg_core::Track { name, kind: lg_core::TrackKind::Audio, channel: 0, row, regions: Vec::new(), volume_db: vol, pan, mute: false, solo: false, plugins: Vec::new(), automation: Vec::new(), extra: Default::default() });
        let n = p.tracks.len() - 1;
        while app.programs.len() <= n {
            app.programs.push(0);
        }
        app.mix.x.aux_track.insert(s, n);
        made.push(n);
    }
    app.after_edit();
    if stack {
        crate::trackarea::create_stack(app, lg_core::arrange::StackKind::Summing, made);
    } else {
        app.ta.selected = made;
    }
    true
}

pub fn command(app: &mut App, name: &str) -> bool {
    match name {
        "Create Tracks for Selected Channel Strips" | "Create Tracks for Signal Flow Channel Strips" => {
            create_tracks(app, false);
            true
        }
        "Create Track Stack for Selected Channel Strips" => {
            create_tracks(app, true);
            true
        }
        "New Group" => {
            mixstate::checkpoint(app, "Create Group");
            app.mix.groups.push(Group::new());
            app.mix.group_window = Some(app.mix.groups.len() - 1);
            true
        }
        "Delete Group" => {
            let Some(g) = app.mix.group_window else { return true };
            if g < app.mix.groups.len() {
                mixstate::checkpoint(app, "Delete Group");
                // (the groups after it move up one)
                app.mix.groups.remove(g);
                app.mix.group_of.retain(|_, k| *k != g);
                for k in app.mix.group_of.values_mut() {
                    if *k > g {
                        *k -= 1;
                    }
                }
                app.mix.group_window = (!app.mix.groups.is_empty()).then(|| g.min(app.mix.groups.len() - 1));
            }
            true
        }
        _ => false,
    }
}

/// The level of a record-enabled / monitored audio track's input in this block (what its
/// meter shows: before the effects and the fader); None when the track isn't monitored.
pub fn input_peak(monitored: &[(usize, crate::recording::InputSel)], track: usize, input: Option<&[f32]>) -> Option<f32> {
    let inp = input?;
    let &(_, sel) = monitored.iter().find(|m| m.0 == track)?;
    let mut peak = 0f32;
    for k in 0..inp.len() / 2 {
        let (a, b) = sel.pick(inp[2 * k], inp[2 * k + 1]);
        peak = peak.max(a.abs()).max(b.abs());
    }
    Some(peak)
}

/// The strips a horizontal drag from `x0` to `x1` crosses.
pub fn strips_between(rects: &[(egui::Rect, usize)], x0: f32, x1: f32) -> Vec<usize> {
    let (a, b) = (x0.min(x1), x0.max(x1));
    rects.iter().filter(|(r, _)| r.max.x >= a && r.min.x <= b).map(|(_, s)| *s).collect()
}

/// Dragging across channel strips from an empty part (the gap above or between the strips, or
/// the free area after them) selects every strip the drag crosses.
pub fn marquee(app: &mut App, ui: &mut egui::Ui, body: egui::Rect, rects: &[(egui::Rect, usize)]) {
    let (pressed, down, pos) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.interact_pos()));
    if pressed {
        app.mix.x.drag_from = pos.filter(|p| body.contains(*p) && (p.y < body.min.y + 6.0 || !rects.iter().any(|(r, _)| r.expand2(egui::vec2(1.0, 0.0)).contains(*p)))).filter(|_| !ui.ctx().egui_is_using_pointer());
    }
    let Some(from) = app.mix.x.drag_from else { return };
    if !down {
        app.mix.x.drag_from = None;
        return;
    }
    let Some(to) = pos else { return };
    if (to - from).length() < 4.0 {
        return;
    }
    let sel = strips_between(rects, from.x, to.x);
    app.mix.selected = sel.iter().copied().collect();
    let band = egui::Rect::from_two_pos(from, to).intersect(body);
    ui.painter().rect_filled(band, 2.0, crate::look::accent().gamma_multiply(0.18));
}

/// A Mixer undo step belongs to plug-ins (shown with the Plug-in button).
pub fn is_plugin_step(what: &str) -> bool {
    let w = what.to_lowercase();
    ["plug-in", "plugin", "insert", "bypass", "effect", "instrument"].iter().any(|k| w.contains(k))
}

/// The Mixer steps the Undo History lists under the buttons: Mixer changes when Mixer is on,
/// plug-in changes when Plug-in is on (newest last), with their index in the Mixer undo stack.
pub fn history_steps(app: &App) -> Vec<(usize, String)> {
    let x = &app.mix.x;
    app.mix.undo.iter().enumerate().filter(|(_, (w, _))| if is_plugin_step(w) { x.hist_plugin } else { x.hist_mixer }).map(|(i, (w, _))| (i, w.clone())).collect()
}

/// The Undo History's "Include Parameter Changes From" buttons and the Mixer steps they list.
pub fn history_ui(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.label("Include Parameter Changes From:");
        let (mut m, mut p) = (app.mix.x.hist_mixer, app.mix.x.hist_plugin);
        ui.toggle_value(&mut m, "Mixer");
        ui.toggle_value(&mut p, "Plug-in");
        app.mix.x.hist_mixer = m;
        app.mix.x.hist_plugin = p;
    });
    let steps = history_steps(app);
    let mut go = None;
    for (i, w) in steps.iter().rev().take(40) {
        if ui.selectable_label(false, format!("Mixer: {w}")).clicked() {
            go = Some(*i);
        }
    }
    if let Some(i) = go {
        // (back to just before that step)
        while app.mix.undo.len() > i {
            if !mixstate::undo(app) {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let ctx = egui::Context::default();
        App::new(&eframe::CreationContext::_new_kittest(ctx), None)
    }

    #[test]
    fn a_dragged_plug_in_shows_the_drop_slot() {
        let r = |y: f32| egui::Rect::from_min_size(egui::pos2(0.0, y), egui::vec2(60.0, 18.0));
        let slots = vec![(r(0.0), 0, 0), (r(18.0), 0, 1)];
        assert_eq!(crate::mixer::drop_line(&slots, egui::pos2(10.0, 20.0)), Some(r(18.0)));
        assert_eq!(crate::mixer::drop_line(&slots, egui::pos2(100.0, 20.0)), None);
    }

    #[test]
    fn an_aux_without_track_offers_create_track() {
        let mut app = app();
        let a = mixstate::new_aux(&mut app, None);
        let s = AUX + a;
        assert!(can_create_track(&app, s));
        assert!(!can_create_track(&app, 0), "a track strip has its track");
        app.mix.selected = [s].into_iter().collect();
        assert!(create_tracks(&mut app, false));
        assert!(!can_create_track(&app, s), "made: no second Create Track");
    }

    #[test]
    fn group_editing_needs_selection_and_quantize_lock() {
        let mut g = Group::new();
        assert!(!group_editing(&g));
        g.set(L_SELECT, true);
        assert!(!group_editing(&g));
        g.set(L_QLOCK, true);
        assert!(group_editing(&g));
        g.on = false;
        assert!(!group_editing(&g));
    }

    #[test]
    fn a_monitored_track_meters_its_input() {
        use crate::recording::InputSel;
        let inp = [0.2, 0.9, -0.5, 0.1];
        assert_eq!(input_peak(&[(1, InputSel::Input1)], 1, Some(&inp)), Some(0.5));
        assert_eq!(input_peak(&[(1, InputSel::Stereo)], 1, Some(&inp)), Some(0.9));
        assert_eq!(input_peak(&[(1, InputSel::Input1)], 0, Some(&inp)), None);
        assert_eq!(input_peak(&[(1, InputSel::Input1)], 1, None), None);
    }

    #[test]
    fn a_drag_selects_the_strips_it_crosses() {
        let r = |x: f32| egui::Rect::from_min_size(egui::pos2(x, 0.0), egui::vec2(50.0, 100.0));
        let rects = [(r(0.0), 0usize), (r(52.0), 1), (r(104.0), 2)];
        assert_eq!(strips_between(&rects, 60.0, 120.0), vec![1, 2]);
        assert_eq!(strips_between(&rects, 130.0, 10.0), vec![0, 1, 2]);
    }

    #[test]
    fn the_stereo_pair_is_routed_and_mirrored() {
        OUT_PAIR.store(1, Ordering::Relaxed);
        OUT_MIRROR.store(false, Ordering::Relaxed);
        let frame: Vec<f32> = (0..4).map(|c| route_sample(c, 4, 0.25, 0.75)).collect();
        assert_eq!(frame, vec![0.0, 0.0, 0.25, 0.75]);
        OUT_MIRROR.store(true, Ordering::Relaxed);
        let frame: Vec<f32> = (0..4).map(|c| route_sample(c, 4, 0.25, 0.75)).collect();
        assert_eq!(frame, vec![0.25, 0.75, 0.25, 0.75]);
        // (pair 1-2: no mirroring)
        OUT_PAIR.store(0, Ordering::Relaxed);
        assert_eq!(route_sample(2, 4, 1.0, 1.0), 0.0);
        OUT_MIRROR.store(false, Ordering::Relaxed);
        assert_eq!(parse_pair("Output 5-6"), 2);
        assert_eq!(pair_label(2), "Output 5-6");
    }

    #[test]
    fn mono_mode_keeps_channels_monophonic_and_limits_to_15() {
        let mut g = MpeGuard::default();
        assert!(g.on(0, 1, 60).is_empty());
        // (a second note on the same channel ends the first)
        assert_eq!(g.on(0, 1, 62), vec![(1, 60)]);
        assert_eq!(g.sounding(0), 1);
        for c in 2..16u8 {
            assert!(g.on(0, c % 16, 50 + c).is_empty());
        }
        assert_eq!(g.sounding(0), 15);
        // (the 16th note takes the oldest voice)
        assert_eq!(g.on(0, 0, 40), vec![(1, 62)]);
        assert_eq!(g.sounding(0), 15);
        g.off(0, 0, 40);
        assert_eq!(g.sounding(0), 14);
    }

    #[test]
    fn plugin_steps_are_told_apart() {
        assert!(is_plugin_step("Plug-in Parameter"));
        assert!(is_plugin_step("Bypass"));
        assert!(!is_plugin_step("Volume"));
    }

    #[test]
    fn new_and_delete_group_renumber_members() {
        let mut a = app();
        command(&mut a, "New Group");
        command(&mut a, "New Group");
        command(&mut a, "New Group");
        assert_eq!(a.mix.groups.len(), 3);
        a.mix.group_of.insert(5, 2);
        a.mix.group_of.insert(6, 0);
        a.mix.group_window = Some(0);
        command(&mut a, "Delete Group");
        assert_eq!(a.mix.groups.len(), 2);
        assert_eq!(a.mix.group_of.get(&5), Some(&1));
        assert!(!a.mix.group_of.contains_key(&6));
    }

    #[test]
    fn history_lists_mixer_steps_only_when_the_button_is_on() {
        let mut a = app();
        mixstate::checkpoint(&mut a, "Volume");
        a.mix.groups.push(Group::new());
        mixstate::checkpoint(&mut a, "Insert Plug-in");
        assert!(history_steps(&a).is_empty());
        a.mix.x.hist_mixer = true;
        assert_eq!(history_steps(&a).len(), 1);
        a.mix.x.hist_plugin = true;
        assert_eq!(history_steps(&a).len(), 2);
    }

    #[test]
    fn creating_tracks_for_aux_strips() {
        let mut a = app();
        let k = mixstate::new_aux(&mut a, None);
        a.mix.selected = [AUX + k].into_iter().collect();
        if a.project.is_none() {
            // (no project open: nothing to add the track to)
            assert!(!create_tracks(&mut a, false));
        }
    }
}
