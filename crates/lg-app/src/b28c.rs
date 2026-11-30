//! Round 28 B+C additions: Quick Punch-In's channel strip budget (it records every enabled
//! track to a spare strip in the background, so it needs twice as many free audio channel
//! strips as tracks enabled for recording; a dialog when there are not enough), and tests for
//! the small behaviours added elsewhere (fade visibility, Control-Shift fine drags, Snap to
//! Scale).

use crate::app::App;
use lg_core::TrackKind;

/// The key commands this file runs.
pub const COMMANDS: &[&str] = &["Select Previous Section for Realtime Comping"];

/// Realtime Comping tags of the recording going on: (position in ticks, the pass being
/// recorded then).
static COMP_TAGS: std::sync::Mutex<Vec<(u32, usize)>> = std::sync::Mutex::new(Vec::new());

pub fn command(app: &mut App, name: &str) -> bool {
    if name != "Select Previous Section for Realtime Comping" {
        return false;
    }
    if !app.recording() {
        return true;
    }
    // the take being recorded is good up to here
    let pass = app.engine_lock().rec.passes.len().saturating_sub(1);
    let at = app.position().max(0.0) as u32;
    if let Ok(mut v) = COMP_TAGS.lock() {
        v.push((at, pass));
    }
    app.tell("Realtime Comping: section tagged");
    true
}

/// The comp the tags make over `takes` (new takes from `first`) in a folder from `start` to
/// `end`: each tagged take plays from the previous tag (or the start) up to its tag; after the
/// last tag, the last take.
pub fn comp_from_tags(tags: &[(u32, usize)], first: usize, takes: usize, start: u32, end: u32) -> Vec<lg_core::takes::Section> {
    let mut v: Vec<(u32, usize)> = tags.iter().copied().filter(|t| t.0 > start && t.0 < end && t.1 < takes).collect();
    v.sort_by_key(|t| t.0);
    let mut out = Vec::new();
    let mut from = start;
    for (at, pass) in v {
        if at > from {
            out.push(lg_core::takes::Section { start: from, end: at, take: first + pass });
            from = at;
        }
    }
    if from < end && takes > 0 {
        out.push(lg_core::takes::Section { start: from, end, take: first + takes - 1 });
    }
    out
}

/// After a cycle recording made a take folder of `n_new` new takes: the Realtime Comping tags
/// (if any) become its comp, which plays.
pub fn apply_comp_tags(app: &mut App, n_new: usize) {
    let tags: Vec<(u32, usize)> = COMP_TAGS.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default();
    if tags.is_empty() {
        return;
    }
    let Some(f) = app.project.as_mut().and_then(|p| p.takes.last_mut()) else { return };
    let first = f.takes.len().saturating_sub(n_new);
    let secs = comp_from_tags(&tags, first, n_new, f.start, f.start + f.length);
    if secs.is_empty() {
        return;
    }
    let c = f.new_comp();
    f.comps[c].sections = secs;
    f.select(lg_core::takes::Active::Comp(c));
}

/// Logic's ceiling on audio channel strips in a project.
pub const AUDIO_STRIPS_MAX: usize = 1000;

/// Whether Quick Punch-In has strips enough: two free strips per track enabled for recording.
pub fn punch_strips_ok(used: usize, armed: usize) -> bool {
    AUDIO_STRIPS_MAX.saturating_sub(used) >= armed * 2
}

pub(crate) fn ask_id() -> egui::Id {
    egui::Id::new("b28c-quick-punch-strips")
}

/// Before recording with Allow Quick Punch-In on: false (and the dialog asked) when the
/// project's free audio channel strips can't take the enabled tracks.
pub fn check_quick_punch(app: &App, armed: usize) -> bool {
    if !app.rec.quick_punch || armed == 0 {
        return true;
    }
    let used = app.project.as_ref().map_or(0, |p| p.tracks.iter().filter(|t| t.kind == TrackKind::Audio).count());
    if punch_strips_ok(used, armed) {
        return true;
    }
    app.ctx.data_mut(|d| d.insert_temp(ask_id(), armed));
    false
}

/// The dialog (toolbar::sheets draws it): Cancel, or record with Quick Punch-In turned off.
pub fn sheets(app: &mut App, ctx: &egui::Context) {
    silence_sheet(app, ctx);
    let Some(armed) = ctx.data(|d| d.get_temp::<usize>(ask_id())) else { return };
    let mut answer = None;
    egui::Window::new("Quick Punch-In").collapsible(false).resizable(false).title_bar(false).anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 120.0)).show(ctx, |ui| {
        ui.label(egui::RichText::new("Not enough channel strips for Quick Punch-In.").strong());
        ui.label(format!("Allow Quick Punch-In needs {} free audio channel strips for the {armed} tracks enabled for recording.", armed * 2));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                answer = Some(false);
            }
            if ui.button("Record without Quick Punch-In").clicked() {
                answer = Some(true);
            }
        });
    });
    if let Some(yes) = answer {
        ctx.data_mut(|d| d.remove::<usize>(ask_id()));
        if yes {
            app.rec.quick_punch = false;
            crate::recording::start(app);
        }
    }
}

static SILENCE_FROM_BROWSER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static ASK_SILENCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Remove Silence was opened from the Project Audio Browser's region menu.
pub fn set_silence_from_browser(on: bool) {
    SILENCE_FROM_BROWSER.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Taken once (OK of the Remove Silence sheet).
pub fn silence_from_browser() -> bool {
    SILENCE_FROM_BROWSER.swap(false, std::sync::atomic::Ordering::Relaxed)
}

pub fn ask_replace_silence() {
    ASK_SILENCE.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Remove Silence from the Project Audio Browser, after OK: replace the region in the Tracks
/// area (Return) or not (the parts stay in the browser).
fn silence_sheet(app: &mut App, ctx: &egui::Context) {
    if !ASK_SILENCE.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let mut answer = None;
    egui::Window::new("Remove Silence").collapsible(false).resizable(false).title_bar(false).anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 120.0)).show(ctx, |ui| {
        ui.label(egui::RichText::new("Replace the region in the Tracks area?").strong());
        ui.label("The new regions are added to the Project Audio Browser either way.");
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Don't Replace").clicked() {
                answer = Some(false);
            }
            if ui.button("Replace").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                answer = Some(true);
            }
        });
    });
    if let Some(yes) = answer {
        ASK_SILENCE.store(false, std::sync::atomic::Ordering::Relaxed);
        crate::flex::remove_silence_as(app, yes);
    }
}

/// The project data Studio keeps beside a package (its sidecar files: Transform sets and the
/// other Studio-only settings) copied to another package (a template saved, or a project made
/// from a template), so a template's Transform sets are in every project made from it.
pub fn copy_sidecars(src: &std::path::Path, dst: &std::path::Path) {
    let mut keys = vec![std::path::PathBuf::new()];
    if let Ok(rd) = std::fs::read_dir(src.join("Alternatives")) {
        for e in rd.flatten() {
            keys.push(std::path::Path::new("Alternatives").join(e.file_name()).join("ProjectData"));
        }
    }
    for k in keys {
        let (a, b) = (src.join(&k), dst.join(&k));
        let (Some(sa), Some(sb)) = (crate::hosting::sidecar_path(&a), crate::hosting::sidecar_path(&b)) else { continue };
        if sa.exists() && sa != sb {
            let _ = std::fs::copy(&sa, &sb);
        }
    }
}

/// The Chord track's chords in the ruler's lower strip while the Chord track is hidden (as
/// Logic's); Command-dragging one (or its chord group) moves it on the Tracks area's snap.
pub fn ruler_chords(app: &mut App, ui: &egui::Ui, strip: egui::Rect, x_of: &dyn Fn(f32) -> f32, tick_of: &dyn Fn(f32) -> f32, ppt: f32) {
    if app.global_tracks && crate::globals::shown(app, 6) {
        return;
    }
    let Some(p) = app.project.as_ref() else { return };
    let ct = crate::chordtrk::Ct::load(p);
    if ct.chords.is_empty() {
        return;
    }
    let painter = ui.painter_at(strip);
    for (a, l, name) in &ct.chords {
        let (x0, x1) = (x_of(*a as f32), x_of((a + l) as f32));
        if x1 < strip.min.x || x0 > strip.max.x {
            continue;
        }
        painter.vline(x0, strip.y_range(), egui::Stroke::new(1.0, crate::look::text_dim()));
        painter.text(egui::pos2(x0 + 3.0, strip.center().y), egui::Align2::LEFT_CENTER, name, crate::look::regular(10.5), crate::look::text());
    }
    if !ui.input(|i| i.modifiers.command) && !ui.ctx().data(|d| d.get_temp::<(u32, usize)>(egui::Id::new("b28c-ruler-chord")).is_some()) {
        return;
    }
    let resp = ui.interact(strip, ui.id().with("b28c-ruler-chords"), egui::Sense::drag());
    let key = egui::Id::new("b28c-ruler-chord");
    if resp.drag_started() {
        if let Some(pp) = ui.input(|i| i.pointer.press_origin()) {
            let tk = tick_of(pp.x).max(0.0) as u32;
            if let Some(i) = ct.chords.iter().position(|c| tk >= c.0 && tk < c.0 + c.1) {
                ui.ctx().data_mut(|d| d.insert_temp(key, (tk, i)));
            }
        }
    }
    let Some((grab, i)) = ui.ctx().data(|d| d.get_temp::<(u32, usize)>(key)) else { return };
    let Some(pp) = resp.interact_pointer_pos().or_else(|| ui.input(|i| i.pointer.latest_pos())) else { return };
    let from = ct.chords[i.min(ct.chords.len() - 1)].0;
    let raw = tick_of(pp.x).max(0.0) as i64 - grab as i64 + from as i64;
    let ns = crate::arranging::snap_tick(app, raw.max(0) as f32, ppt) as i64;
    let delta = ns - from as i64;
    app.help_tag = Some(vec![("Position:".into(), crate::app::bbdt(ns.max(0) as u32, p.signature))]);
    if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
        ui.ctx().data_mut(|d| d.remove::<(u32, usize)>(key));
        if delta != 0 {
            // (a chord in a group moves with its group)
            let mut sel: std::collections::BTreeSet<usize> = [i].into();
            if let Some(&(ga, gl)) = ct.groups.iter().find(|g| from >= g.0 && from < g.0 + g.1) {
                sel = ct.chords.iter().enumerate().filter(|(_, c)| c.0 >= ga && c.0 < ga + gl).map(|(k, _)| k).collect();
            }
            crate::chordtrk::edit(app, "Move Chords", |c| c.move_by(&sel, delta));
        }
    }
}

/// A copied audio region's name, as Logic's: the original's name with the next free .1, .2 …
/// among the regions of its file (they show so in the Project Audio Browser). MIDI regions keep
/// their name.
pub fn copy_name(app: &App, rg: &lg_core::Region) -> String {
    let Some(a) = &rg.audio else { return rg.name.clone() };
    let Some(p) = app.project.as_ref() else { return rg.name.clone() };
    let names: Vec<&str> = p.tracks.iter().flat_map(|t| t.regions.iter()).filter(|o| o.audio.as_ref().is_some_and(|x| x.file == a.file)).map(|o| o.name.as_str()).collect();
    next_copy_name(&rg.name, &names)
}

pub fn name_copy(app: &App, rg: &mut lg_core::Region) {
    rg.name = copy_name(app, rg);
}

/// `name` (its own .n stripped) with the next number after those `taken` use.
pub fn next_copy_name(name: &str, taken: &[&str]) -> String {
    let base = match name.rsplit_once('.') {
        Some((b, n)) if !b.is_empty() && !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => b,
        _ => name,
    };
    let top = taken.iter().filter_map(|t| t.strip_prefix(base)?.strip_prefix('.')?.parse::<u32>().ok()).max().unwrap_or(0);
    format!("{base}.{}", top + 1)
}

#[cfg(test)]
mod tests {
    #[test]
    fn realtime_comping_tags_make_the_comp() {
        // three passes over 0..3840; take 0 good to 1000, take 2 to 2000, then the last take
        let v = comp_from_tags(&[(2000, 2), (1000, 0)], 0, 3, 0, 3840);
        assert_eq!(v.iter().map(|s| (s.start, s.end, s.take)).collect::<Vec<_>>(), vec![(0, 1000, 0), (1000, 2000, 2), (2000, 3840, 2)]);
    }

    #[test]
    fn copies_numbered() {
        assert_eq!(next_copy_name("Vox", &["Vox"]), "Vox.1");
        assert_eq!(next_copy_name("Vox", &["Vox", "Vox.1"]), "Vox.2");
        assert_eq!(next_copy_name("Vox.1", &["Vox", "Vox.1", "Vox.3"]), "Vox.4");
    }

    use super::*;

    #[test]
    fn quick_punch_needs_two_strips_per_track() {
        assert!(punch_strips_ok(10, 4));
        assert!(punch_strips_ok(AUDIO_STRIPS_MAX - 8, 4));
        assert!(!punch_strips_ok(AUDIO_STRIPS_MAX - 7, 4));
    }

    #[test]
    fn fades_shown_only_zoomed_in() {
        assert!(crate::regionops::fade_visible(20.0, 40.0));
        assert!(!crate::regionops::fade_visible(1.0, 40.0));
        assert!(!crate::regionops::fade_visible(20.0, 6.0));
    }

    #[test]
    fn control_shift_drag_is_finer() {
        // zoomed out (0.05 pt per tick): 100 pt of movement → 100 ticks, not 2000
        assert_eq!(crate::regionparams::fine_move(3840, 3840.0 + 2000.0, 0.05), 3940);
        // zoomed in past a tick a point: 1:1
        assert_eq!(crate::regionparams::fine_move(3840, 3850.0, 4.0), 3850);
    }
}
