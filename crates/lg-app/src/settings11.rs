//! Settings and modifier gestures (studio-settings11): When Opening a Project (close, keep open
//! in a new window, ask), Smooth Cycle Algorithm / Cycle Pre-Processing, selected channel
//! strips following one strip's fader (Shift: this strip alone), Option-Shift-click on a track
//! header, Show/Hide Inactive Track Alternatives, Convert Regions to New Audio Files, and the
//! Live Loops cell header's Command-click rename.

use crate::app::App;
use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Mutex;

pub const COMMANDS: &[&str] = &["Show/Hide Inactive Track Alternatives", "Convert Regions to New Audio Files…", "Audio Regions to New Audio Files", "Convert to New Audio Files…", "Toggle Cycle Preview"];

pub const WHEN_OPENING: &str = "General / Project Handling / When Opening a Project:";
pub const SMOOTH_CYCLE: &str = "General / Cycle / Smooth Cycle Algorithm";
pub const PREPROC: &str = "General / Cycle / Cycle Pre-Processing:";

static SMOOTH: AtomicBool = AtomicBool::new(false);
/// 0 Off, 1 Short, 2 Medium, 3 Long.
static PRE: AtomicU8 = AtomicU8::new(0);
static ASK: Mutex<Option<PathBuf>> = Mutex::new(None);
static BYPASS: AtomicBool = AtomicBool::new(false);

/// From Settings (prefs::sync_statics).
pub fn sync(v: &crate::settings::Values) {
    SMOOTH.store(v.on(SMOOTH_CYCLE), Ordering::Relaxed);
    let p = ["Off", "Short", "Medium", "Long"].iter().position(|x| *x == v.get(PREPROC)).unwrap_or(0);
    PRE.store(p as u8, Ordering::Relaxed);
}

/// Where the playhead lands after passing the cycle's right edge `b` at `pos`: the left edge `a`
/// (Logic's jump), or with Smooth Cycle Algorithm / Cycle Pre-Processing on, `a` plus the
/// overshoot, so the loop keeps its exact length from one pass to the next.
pub fn cycle_wrap_pos(a: u32, b: u32, pos: f64) -> f64 {
    if !(SMOOTH.load(Ordering::Relaxed) || PRE.load(Ordering::Relaxed) > 0) {
        return a as f64;
    }
    let over = (pos - b as f64).max(0.0);
    let len = (b - a) as f64;
    a as f64 + over.min((len - 1.0).max(0.0))
}

// ---- When Opening a Project ----------------------------------------------------------------------

/// A project asked for while another is open: Settings ▸ General ▸ Project Handling ▸ When
/// Opening a Project. True when this call took care of it (another window, or the question).
pub fn open_policy(app: &mut App, p: &Path) -> bool {
    if app.automated || BYPASS.load(Ordering::Relaxed) || !(app.file.is_some() || app.dirty) {
        return false;
    }
    match app.logic_settings.get(WHEN_OPENING).as_str() {
        "Keep current Project open" => crate::projects::open_beside(app, p),
        "Ask" => {
            if let Ok(mut a) = ASK.lock() {
                *a = Some(p.to_path_buf());
            }
            app.ctx.request_repaint();
            true
        }
        _ => false,
    }
}

/// Opens `p` in front without asking (projects.rs, beside the others).
pub fn open_direct(app: &mut App, p: &Path) {
    BYPASS.store(true, Ordering::Relaxed);
    app.open_path(p);
    BYPASS.store(false, Ordering::Relaxed);
}

#[allow(dead_code)]
fn open_in_new_window(app: &mut App, p: &Path) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    match std::process::Command::new(exe).arg(p).stdin(std::process::Stdio::null()).spawn() {
        Ok(_) => {
            crate::prefs::note_opened(p);
            app.tell(format!("Opened {} in a new window", p.display()));
            true
        }
        Err(_) => false,
    }
}

/// The Ask question (each frame).
pub fn window(app: &mut App, ctx: &egui::Context) {
    let Some(p) = ASK.lock().ok().and_then(|a| a.clone()) else { return };
    let mut choice = None;
    egui::Window::new("Open Project").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
        // (Logic's question: Close, or Don't Close to keep the current project open beside it)
        let cur = app.file.as_ref().and_then(|f| f.0.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Untitled".into());
        ui.label(format!("Do you want to close the current project “{cur}”?"));
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                choice = Some(2);
            }
            if ui.button("Don't Close").clicked() {
                choice = Some(1);
            }
            if ui.button("Close").clicked() {
                choice = Some(0);
            }
        });
    });
    let Some(c) = choice else { return };
    if let Ok(mut a) = ASK.lock() {
        *a = None;
    }
    match c {
        0 => {
            BYPASS.store(true, Ordering::Relaxed);
            app.open_path(&p);
            BYPASS.store(false, Ordering::Relaxed);
        }
        1 => {
            crate::projects::open_beside(app, &p);
        }
        _ => {}
    }
}

// ---- commands -------------------------------------------------------------------------------------

pub fn command(app: &mut App, name: &str) -> bool {
    match name {
        "Show/Hide Inactive Track Alternatives" => {
            app.ta.hide_inactive_alts = !app.ta.hide_inactive_alts;
            true
        }
        // (Edit ▸ Convert ▸ Audio Regions to New Audio Files, the region shortcut menu's Convert ▸)
        "Convert Regions to New Audio Files…" | "Audio Regions to New Audio Files" | "Convert to New Audio Files…" => convert_to_new_files(app),
        // the Project Audio window's Cycle button: previews loop
        "Toggle Cycle Preview" if app.pa.window || (app.right_pane == Some(crate::app::RightPane::Files) && app.pf_tab == 0) => {
            app.pa.cycle = !app.pa.cycle;
            true
        }
        _ => false,
    }
}

/// Each selected audio region (with its gain, fades and reverse as they play) written to a new
/// audio file in the project's audio folder, which the region now plays.
fn convert_to_new_files(app: &mut App) -> bool {
    let mut sel = app.selected_regions.clone();
    sel.sort();
    sel.reverse();
    sel.retain(|&(t, r)| app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).is_some_and(|g| g.audio.is_some()));
    if sel.is_empty() {
        return false;
    }
    app.checkpoint("Convert Regions to New Audio Files");
    let mut n = 0;
    for (t, r) in sel {
        let Some((start, len, name)) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).map(|g| (g.start, g.length, g.name.clone())) else { continue };
        let t0 = app.seconds_at(start as f64);
        let Some(data) = crate::joinaudio::rendered(app, t, r, t0) else { continue };
        let Some((path, secs)) = crate::freeze::write_bounce(app, &name, &data) else { continue };
        let region = crate::freeze::audio_region(&name, start, len, path, secs);
        if let Some(slot) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)).and_then(|tr| tr.regions.get_mut(r)) {
            *slot = region;
            n += 1;
        }
    }
    app.tell(format!("{n} region{} converted to new audio files", if n == 1 { "" } else { "s" }));
    app.after_edit();
    n > 0
}

// ---- gestures -------------------------------------------------------------------------------------

/// Option-Shift-click on a track header: the track's regions join the selection.
pub fn shift_alt_header(app: &mut App, t: usize) {
    let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)) else { return };
    let add: Vec<(usize, usize)> = (0..tr.regions.len()).map(|k| (t, k)).collect();
    for x in add {
        if !app.selected_regions.contains(&x) {
            app.selected_regions.push(x);
        }
    }
    app.selected_region = app.selected_regions.first().copied();
}

/// A strip's fader values changed (`old` → `new`): the other selected strips follow by the same
/// amount (volume, pan) or to the same state (mute, solo). Shift held: this strip alone.
pub fn follow_selected(app: &mut App, s: usize, old: (f32, f32, bool, bool), new: (f32, f32, bool, bool)) {
    use crate::mixstate::{linked, set_values, values, L_MUTE, L_PAN, L_SOLO, L_VOLUME};
    let selected: Vec<usize> = app.mix.selected.iter().copied().chain(app.ta.selected.iter().copied()).collect();
    if !selected.contains(&s) {
        return;
    }
    let mut others: Vec<usize> = selected.into_iter().filter(|o| *o != s && *o < crate::mixstate::VCA).collect();
    others.sort();
    others.dedup();
    for o in others {
        let Some(mut v) = values(app, o) else { continue };
        if new.0 != old.0 && !linked(app, s, L_VOLUME).contains(&o) {
            v.0 = (v.0 + new.0 - old.0).clamp(-90.0, 6.0);
        }
        if new.1 != old.1 && !linked(app, s, L_PAN).contains(&o) {
            v.1 = (v.1 + new.1 - old.1).clamp(-1.0, 1.0);
        }
        if new.2 != old.2 && !linked(app, s, L_MUTE).contains(&o) {
            v.2 = new.2;
        }
        if new.3 != old.3 && !linked(app, s, L_SOLO).contains(&o) {
            v.3 = new.3;
        }
        set_values(app, o, v);
    }
}

/// The strips whose send moves with strip `s`'s send: its group's (`group`) and the other
/// selected strips; Shift held: none.
pub fn send_followers(app: &App, s: usize, group: Vec<usize>) -> Vec<usize> {
    if app.ctx.input(|i| i.modifiers.shift) {
        return Vec::new();
    }
    let mut v = group;
    if app.mix.selected.contains(&s) {
        v.extend(app.mix.selected.iter().copied().filter(|o| *o != s && *o < crate::mixstate::VCA));
    }
    v.sort();
    v.dedup();
    v
}

/// A drag with the Pointer tool down across tracks: those tracks are selected (Shift: toggled in
/// the selection), when Select tracks on region/marquee selection is on.
pub fn select_band_tracks(app: &mut App, tracks: Vec<usize>, shift: bool) {
    if tracks.is_empty() || !crate::prefs::region_selects_track(app) {
        return;
    }
    let mut sel = if shift { app.ta.selected.clone() } else { Vec::new() };
    for t in tracks {
        if shift && sel.contains(&t) {
            sel.retain(|x| *x != t);
        } else {
            sel.push(t);
        }
    }
    app.selected_track = sel.first().copied();
    app.ta.selected = sel;
}

/// Command-click on the autopunch range in the ruler: Skip Cycle on or off.
pub fn punch_click(app: &mut App, ui: &egui::Ui, band: egui::Rect) {
    let hit = ui.input(|i| i.pointer.primary_clicked() && i.modifiers.command && !i.modifiers.alt && i.pointer.interact_pos().is_some_and(|p| band.contains(p)));
    if hit {
        crate::settings8::toggle_skip_cycle(app);
    }
}

pub const LARGE_MENUS: &str = "View / General / Large local window menus";

/// View ▸ General ▸ Large local window menus: the local menus' text a size larger.
pub fn large_menus(app: &App, ui: &mut egui::Ui) {
    if app.logic_settings.on(LARGE_MENUS) {
        for f in ui.style_mut().text_styles.values_mut() {
            f.size *= 1.2;
        }
    }
}

pub const REMOTE: &str = "MIDI / General / MIDI Remote:";
pub const REMOTE_CHANNEL: &str = "MIDI / General / MIDI Channel:";
pub const OCTAVE: &str = "MIDI / General / Octave Offset:";
pub const RESET_INSTRUMENTS: &str = "MIDI / Reset Messages / Send used instrument settings on reset";

/// Articulation switching's global MIDI Remote, MIDI Channel (None: all) and Octave Offset: the
/// Settings ▸ MIDI ▸ General menus once they have been set, else the Articulation window's.
pub fn artic_global(app: &App) -> (bool, Option<u8>, i8) {
    let g = app.artic.global();
    let v = &app.logic_settings.0;
    let remote = v.get(REMOTE).map_or(g.0, |x| x == "On");
    let ch = v.get(REMOTE_CHANNEL).map_or(g.1, |x| x.parse::<u8>().ok().map(|c| c.clamp(1, 16) - 1));
    let oct = v.get(OCTAVE).map_or(g.2, |x| x.split_whitespace().next().and_then(|n| n.parse::<i8>().ok()).unwrap_or(0).clamp(-10, 10));
    (remote, ch, oct)
}

/// The bytes that put an external instrument's Program, Volume and Pan back (channel 1-16).
pub fn instrument_bytes(channel: u8, program: Option<u8>, volume: u8, pan: u8) -> Vec<u8> {
    let ch = channel.clamp(1, 16) - 1;
    let mut b = Vec::new();
    if let Some(p) = program {
        b.extend([0xC0 | ch, p.min(127)]);
    }
    b.extend([0xB0 | ch, 7, volume.min(127), 0xB0 | ch, 10, pan.min(127)]);
    b
}

/// Reset Messages ▸ Send used instrument settings on reset: each External MIDI track's program,
/// volume and pan go to its port and channel.
pub fn send_instrument_settings(app: &App) {
    if !app.logic_settings.on(RESET_INSTRUMENTS) {
        return;
    }
    let Some(p) = app.project.as_ref() else { return };
    let outs = app.hub.outs.clone();
    for tr in &p.tracks {
        let Some(x) = tr.extra.set.external.as_ref().filter(|_| !tr.extra.set.midi.no_reset) else { continue };
        let vol = crate::automation::db_to_logic(tr.volume_db).round().clamp(0.0, 127.0) as u8;
        let pan = (64.0 + tr.pan * 63.0).round().clamp(0.0, 127.0) as u8;
        outs.send(&x.port, &instrument_bytes(x.channel, x.program, vol, pan));
    }
}

static GROUP_PICK: Mutex<Option<usize>> = Mutex::new(None);

/// A group picked in the Group Settings window (Option held: its members get selected).
pub fn group_alt_pick(group: usize, alt: bool) {
    if alt {
        if let Ok(mut g) = GROUP_PICK.lock() {
            *g = Some(group);
        }
    }
}

/// The Option-click's selection of the group's members (next frame).
pub fn apply_group_pick(app: &mut App) {
    let Some(g) = GROUP_PICK.lock().ok().and_then(|mut x| x.take()) else { return };
    let members: Vec<usize> = app.mix.group_of.iter().filter(|(_, x)| **x == g).map(|(s, _)| *s).collect();
    if !members.is_empty() {
        app.mix.selected = members.into_iter().collect();
    }
}

/// Option held over an audio region while Fade tool click zones is on: its fade-out click zone
/// is the Loop tool's.
pub fn option_loop_zone(app: &App, ui: &egui::Ui, t: usize, r: usize) -> bool {
    ui.input(|i| i.modifiers.alt && !i.modifiers.ctrl && !i.modifiers.command)
        && app.logic_settings.on("General / Editing / Fade tool click zones")
        && app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).is_some_and(|g| g.audio.is_some())
}

static FINE: Mutex<f32> = Mutex::new(0.0);

/// Control-drag on the Piano Roll's velocity lane: the whole velocity steps for a vertical
/// pointer move of `dy` points over a lane `height` high, a fifth of the normal range per drag,
/// with the fraction carried to the next frame.
pub fn fine_velocity_step(dy: f32, height: f32, start: bool) -> i32 {
    let Ok(mut acc) = FINE.lock() else { return 0 };
    if start {
        *acc = 0.0;
    }
    *acc += -dy / height.max(1.0) * 126.0 * 0.2;
    let whole = acc.trunc();
    *acc -= whole;
    whole as i32
}

/// Where a looped region's loop ends after the Join tool clicks tick `at`: the end of the pass
/// clicked (None: that is the region itself, so the loop is off).
pub fn shortened_loop_end(start: u32, len: u32, limit: u32, at: u32) -> Option<u32> {
    let len = len.max(1);
    let pass = (at.saturating_sub(start) as f64 / len as f64).ceil().max(1.0) as u32;
    let end = start + pass * len;
    (end > start + len).then_some(end.min(limit))
}

/// A looped MIDI region made one region: its repetitions' notes and events written out up to the
/// loop's end, Loop off.
pub fn merge_loops(rg: &mut lg_core::project::Region, end: u32) {
    let len = rg.length.max(1);
    let (notes, events) = (rg.notes.clone(), rg.ext.events.clone());
    let passes = (end.saturating_sub(rg.start)).div_ceil(len);
    for k in 1..passes {
        for n in &notes {
            let mut m = *n;
            m.pos += k * len;
            if m.pos < end {
                rg.notes.push(m);
            }
        }
        for e in &events {
            let mut x = *e;
            x.pos += k * len;
            if rg.start + x.pos < end {
                rg.ext.events.push(x);
            }
        }
    }
    rg.length = end.saturating_sub(rg.start).max(rg.length);
    rg.props.looped = false;
    rg.props.loop_to = 0;
}

/// The Join tool on a looped region: a click shortens the loop to the pass clicked, an Option-click
/// merges the loop into a single region (MIDI). False when the region isn't looped.
pub fn join_looped(app: &mut App, t: usize, r: usize, at: Option<u32>, option: bool) -> bool {
    let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)) else { return false };
    if !rg.props.looped || (option && rg.audio.is_some()) {
        return false;
    }
    let (start, len) = (rg.start, rg.length);
    let end = crate::regionops::loop_end(app, t, r);
    if end <= start + len {
        return false;
    }
    app.checkpoint(if option { "Merge Loops" } else { "Shorten Loop" });
    if let Some(x) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
        if option {
            merge_loops(x, end);
        } else {
            match shortened_loop_end(start, len, end, at.unwrap_or(end)) {
                Some(e) => x.props.loop_to = e,
                None => {
                    x.props.looped = false;
                    x.props.loop_to = 0;
                }
            }
        }
    }
    app.after_edit();
    true
}

/// An input chosen on strip `i`'s Input slot. Option held with several strips selected: they
/// take sequential inputs (or busses) from it, the clicked strip first.
pub fn set_input_selected(app: &mut App, i: usize, x: crate::mixstate::Input) {
    use crate::mixstate::Input;
    let alt = app.ctx.input(|v| v.modifiers.alt);
    if !alt || !app.mix.selected.contains(&i) {
        app.mix.inputs.insert(i, x);
        return;
    }
    let mut targets: Vec<usize> = app.mix.selected.iter().copied().filter(|o| *o < crate::mixer::AUX).collect();
    targets.sort_by_key(|&o| (o != i, o));
    for (k, o) in targets.into_iter().enumerate() {
        app.mix.inputs.insert(o, sequential_input(x, k));
    }
}

/// The `k`-th input after `x` (Option-choosing an input for several strips).
pub fn sequential_input(x: crate::mixstate::Input, k: usize) -> crate::mixstate::Input {
    use crate::mixstate::Input;
    match x {
        Input::Bus(b) => Input::Bus(b + k),
        Input::Mono(n) => Input::Mono(n + k),
        Input::Stereo(n) => Input::Stereo(n + k),
        o => o,
    }
}

pub const ROLL_BORDERS: &str = "General / Editing / Region border trimming";

/// The region end (ticks) after dragging its border to `to`: on the beat, at least one beat long,
/// not past the next region on the track (`limit`, u32::MAX: none).
pub fn trimmed_end(start: u32, to: f32, beat: u32, limit: u32) -> u32 {
    let beat = beat.max(1);
    let snapped = ((to.max(0.0) / beat as f32).round() as u32) * beat;
    snapped.max(start + beat).min(limit.max(start + beat))
}

/// Piano Roll Editor ▸ Region border trimming: the open region's right border is a handle in the
/// grid; dragging it changes the region's length (one undo step).
pub fn roll_border_trim(app: &mut App, ui: &mut egui::Ui, grid: egui::Rect, ti: usize, ri: usize, x_of: &dyn Fn(f32) -> f32, tick_at: &dyn Fn(f32) -> f32) {
    if !app.logic_settings.on(ROLL_BORDERS) {
        return;
    }
    let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(ti)?.regions.get(ri)) else { return };
    let (start, end) = (rg.start, rg.start + rg.length);
    let x = x_of(end as f32);
    if x < grid.min.x || x > grid.max.x {
        return;
    }
    let zone = egui::Rect::from_min_max(egui::pos2(x - 3.0, grid.min.y), egui::pos2(x + 3.0, grid.min.y + 14.0));
    let resp = ui.interact(zone, ui.scope_id().with("roll-border"), egui::Sense::drag());
    ui.painter_at(grid).vline(x, grid.min.y..=grid.max.y, egui::Stroke::new(1.0, egui::Color32::from_white_alpha(70)));
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if resp.drag_started() {
        app.checkpoint("Trim Region Border");
    }
    if let (true, Some(pp)) = (resp.dragged(), resp.interact_pointer_pos()) {
        let bar = app.bar_ticks();
        let beat = bar / app.project.as_ref().map_or(4, |p| p.signature.0.max(1) as u32);
        let limit = app.project.as_ref().and_then(|p| p.tracks.get(ti)).and_then(|t| t.regions.iter().map(|o| o.start).filter(|&s| s >= end).min()).unwrap_or(u32::MAX);
        let new_end = trimmed_end(start, tick_at(pp.x), beat, limit);
        if let Some(g) = app.project.as_mut().and_then(|p| p.tracks.get_mut(ti)?.regions.get_mut(ri)) {
            g.length = new_end - start;
        }
        app.help_tag = Some(vec![("Region End:".into(), crate::app::bbdt(new_end, app.project.as_ref().map_or((4, 4), |p| p.signature)))]);
    }
    if resp.drag_stopped() {
        app.after_edit();
    }
}

/// Command-click on a Live Loops cell's header: rename the cell.
pub fn rename_cell_header(app: &mut App, key: (usize, usize)) {
    let n = app.live_loops.cells.get(&key).map(|c| c.name.clone()).unwrap_or_default();
    app.live_loops.renaming = Some((Some(key), key.1, n));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mixstate::values;

    #[test]
    fn smooth_cycle_keeps_the_overshoot() {
        SMOOTH.store(false, Ordering::Relaxed);
        PRE.store(0, Ordering::Relaxed);
        assert_eq!(cycle_wrap_pos(100, 200, 205.0), 100.0);
        SMOOTH.store(true, Ordering::Relaxed);
        assert_eq!(cycle_wrap_pos(100, 200, 205.0), 105.0);
        SMOOTH.store(false, Ordering::Relaxed);
        PRE.store(2, Ordering::Relaxed);
        assert_eq!(cycle_wrap_pos(100, 200, 205.0), 105.0);
        PRE.store(0, Ordering::Relaxed);
    }

    #[test]
    fn settings_feed_the_cycle_statics() {
        let mut v = crate::settings::Values::default();
        v.0.insert(SMOOTH_CYCLE.into(), "1".into());
        v.0.insert(PREPROC.into(), "Medium".into());
        sync(&v);
        assert!(SMOOTH.load(Ordering::Relaxed));
        assert_eq!(PRE.load(Ordering::Relaxed), 2);
        sync(&crate::settings::Values::default());
        assert!(!SMOOTH.load(Ordering::Relaxed));
        assert_eq!(PRE.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn settings_keys_are_rows() {
        let all: Vec<String> = crate::settings::sections().iter().flat_map(|s| s.rows.iter().map(|r| r.key.clone())).collect();
        for k in [ROLL_BORDERS, WHEN_OPENING, SMOOTH_CYCLE, PREPROC, LARGE_MENUS, REMOTE, REMOTE_CHANNEL, OCTAVE, RESET_INSTRUMENTS] {
            assert!(all.iter().any(|x| x == k), "{k}");
        }
    }

    #[test]
    fn selected_strips_follow_unless_in_a_group() {
        let mut a = crate::tm::test_app();
        a.mix.selected = [0usize, 1].into_iter().collect();
        let (o0, o1, o2) = (values(&a, 0).unwrap(), values(&a, 1).unwrap(), values(&a, 2).unwrap());
        let new = (o0.0 - 6.0, o0.1, true, false);
        crate::mixstate::set_values(&mut a, 0, new);
        follow_selected(&mut a, 0, o0, new);
        let v1 = values(&a, 1).unwrap();
        assert!((v1.0 - (o1.0 - 6.0)).abs() < 1e-4);
        assert!(v1.2);
        assert_eq!(values(&a, 2).unwrap(), o2, "an unselected strip stays");
    }

    #[test]
    fn option_shift_header_adds_the_tracks_regions() {
        let mut a = crate::tm::test_app();
        a.selected_regions = vec![(1, 0)];
        shift_alt_header(&mut a, 0);
        let n0 = a.project.as_ref().unwrap().tracks[0].regions.len();
        assert_eq!(a.selected_regions.len(), 1 + n0);
        assert!(a.selected_regions.contains(&(1, 0)));
    }

    #[test]
    fn articulation_globals_follow_settings() {
        let mut a = crate::tm::test_app();
        assert_eq!(artic_global(&a), a.artic.global());
        a.logic_settings.0.insert(REMOTE.into(), "On".into());
        a.logic_settings.0.insert(REMOTE_CHANNEL.into(), "3".into());
        a.logic_settings.0.insert(OCTAVE.into(), "-2".into());
        assert_eq!(artic_global(&a), (true, Some(2), -2));
        a.logic_settings.0.insert(REMOTE.into(), "Off".into());
        a.logic_settings.0.insert(REMOTE_CHANNEL.into(), "All".into());
        assert_eq!(artic_global(&a), (false, None, -2));
    }

    #[test]
    fn reset_sends_program_volume_pan() {
        assert_eq!(instrument_bytes(2, Some(5), 100, 64), vec![0xC1, 5, 0xB1, 7, 100, 0xB1, 10, 64]);
        assert_eq!(instrument_bytes(1, None, 127, 0), vec![0xB0, 7, 127, 0xB0, 10, 0]);
    }

    #[test]
    fn group_alt_pick_selects_members() {
        let mut a = crate::tm::test_app();
        a.mix.group_of.insert(0, 0);
        a.mix.group_of.insert(2, 0);
        group_alt_pick(0, false);
        apply_group_pick(&mut a);
        assert!(a.mix.selected.is_empty());
        group_alt_pick(0, true);
        apply_group_pick(&mut a);
        assert_eq!(a.mix.selected.len(), 2);
    }

    #[test]
    fn cycle_preview_toggles_the_project_audio_cycle() {
        let mut a = crate::tm::test_app();
        let before = a.pa.cycle;
        assert!(!command(&mut a, "Toggle Cycle Preview"), "only with Project Audio showing");
        a.pa.window = true;
        assert!(command(&mut a, "Toggle Cycle Preview"));
        assert_eq!(a.pa.cycle, !before);
    }

    #[test]
    fn fine_velocity_carries_fractions() {
        assert_eq!(fine_velocity_step(0.0, 100.0, true), 0);
        // 100 points up over a 100-point lane: a fifth of 126 (25 steps), not 126
        let mut total = 0;
        for _ in 0..100 {
            total += fine_velocity_step(-1.0, 100.0, false);
        }
        assert!((24..=26).contains(&total), "{total}");
        assert!(fine_velocity_step(2.0, 100.0, true) <= 0);
    }

    #[test]
    fn join_tool_shortens_and_merges_loops() {
        // 960-long region at 0, looped; a click in the second pass ends the loop there
        assert_eq!(shortened_loop_end(0, 960, 9600, 1500), Some(1920));
        assert_eq!(shortened_loop_end(0, 960, 9600, 3000), Some(3840));
        assert_eq!(shortened_loop_end(0, 960, 9600, 500), None);
        let mut a = crate::tm::test_app();
        let mut rg = a.project.as_ref().unwrap().tracks.iter().flat_map(|t| t.regions.iter()).find(|g| !g.notes.is_empty() && g.audio.is_none()).cloned().expect("a MIDI region");
        let (n0, len, start) = (rg.notes.len(), rg.length, rg.start);
        rg.props.looped = true;
        merge_loops(&mut rg, start + 3 * len);
        assert_eq!(rg.length, 3 * len);
        assert!(!rg.props.looped);
        assert!(rg.notes.len() >= n0 * 3 - n0, "the repetitions' notes are written out");
        a.selected_regions.clear();
    }

    #[test]
    fn sequential_inputs() {
        use crate::mixstate::Input;
        assert_eq!(sequential_input(Input::Bus(3), 2), Input::Bus(5));
        assert_eq!(sequential_input(Input::Mono(0), 1), Input::Mono(1));
        assert_eq!(sequential_input(Input::None, 4), Input::None);
    }

    #[test]
    fn border_trim_snaps_and_stops_at_the_next_region() {
        assert_eq!(trimmed_end(0, 1900.0, 960, u32::MAX), 1920);
        assert_eq!(trimmed_end(0, 10.0, 960, u32::MAX), 960);
        assert_eq!(trimmed_end(0, 9000.0, 960, 3840), 3840);
    }

    #[test]
    fn band_selects_tracks() {
        let mut a = crate::tm::test_app();
        select_band_tracks(&mut a, vec![1, 2], false);
        assert_eq!(a.ta.selected, vec![1, 2]);
        select_band_tracks(&mut a, vec![2, 3], true);
        assert_eq!(a.ta.selected, vec![1, 3]);
    }

    #[test]
    fn inactive_alternatives_command_toggles() {
        let mut a = crate::tm::test_app();
        let before = a.ta.hide_inactive_alts;
        assert!(command(&mut a, "Show/Hide Inactive Track Alternatives"));
        assert_eq!(a.ta.hide_inactive_alts, !before);
    }

    #[test]
    fn flex_pitch_tools_have_no_key() {
        assert_eq!(crate::edit::Tool::Vibrato.key(), "");
        assert_eq!(crate::edit::Tool::Volume.key(), "");
        assert!(!crate::edit::Tool::TRACKS.contains(&crate::edit::Tool::Vibrato));
    }
}
