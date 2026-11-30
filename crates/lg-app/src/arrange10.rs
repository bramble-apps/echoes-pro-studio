//! Tracks-area details, round 10 (Logic Pro guide, "Arrange a project" / "Advanced edit features"):
//! - Edit ▸ Select with a marquee selection: All Following (and of Same Track/Pitch) extend the
//!   marquee to the project end on its tracks; All Inside Locators sets it to the locators.
//! - Apply All Parameters Permanently and the event channels: every event goes to the track
//!   instrument's MIDI channel when they all share one channel; when they are on different
//!   channels, a sheet asks whether to convert them; with the channel All (Off), or no channel
//!   strip as the target, the stored channels stay.
//! - Deleting audio regions: they stay in the Project Audio Browser (its region list) to be added
//!   back; when one plays a file recorded since the project was opened (and no other region uses
//!   it), a sheet asks whether to delete the audio file too (it goes to the Trash).
//! - Dragging the cycle area down into the autopunch strip makes the autopunch area the cycle's.
//! - Command-dragging a cycle in the ruler splits the selected regions at the new locators.
//! - The Piano Roll's View menu: Hide Local Inspector (Show Local Inspector while hidden).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use egui::Pos2;
use lg_core::environment::Kind;

use crate::app::App;

#[derive(Clone, Debug, Default)]
struct St {
    /// Apply All: regions whose events are on several channels, and the channel (0-based).
    convert: Option<(Vec<(usize, usize)>, u8)>,
    /// Delete: recorded files no region uses any more.
    files: Vec<PathBuf>,
}

fn id() -> egui::Id {
    egui::Id::unique("lg-arrange10")
}

fn with<R>(ctx: &egui::Context, f: impl FnOnce(&mut St) -> R) -> R {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default::<St>(id())))
}

static RECORDED: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

/// A file a recording writes (recording.rs, flashback.rs): "recorded since opening".
pub fn recorded(p: &Path) {
    if let Ok(mut s) = RECORDED.lock() {
        s.get_or_insert_with(HashSet::new).insert(p.to_path_buf());
    }
}

fn was_recorded(p: &Path) -> bool {
    RECORDED.lock().ok().is_some_and(|s| s.as_ref().is_some_and(|s| s.contains(p)))
}

// ---- Edit ▸ Select with a marquee ------------------------------------------------------------

/// Edit ▸ Select commands that act on the marquee when there is one (true: done).
pub fn command(app: &mut App, name: &str) -> bool {
    if app.ta.regions.marquee.is_none() || app.bottom == crate::app::Bottom::PianoRoll && crate::focus::editor(app) {
        return false;
    }
    let to = match name {
        "Select All Following" | "All Following" | "Select All Following of Same Track/Pitch" | "All Following of Same Track" => None,
        "Select All Inside Locators" | "Inside Locators" => Some(app.cycle),
        _ => return false,
    };
    let end = crate::nav::project_end(app);
    if let Some(m) = app.ta.regions.marquee.as_mut() {
        match to {
            Some((a, b)) if b > a => {
                m.from = a;
                m.to = b;
            }
            Some(_) => return true,
            None => m.to = m.to.max(end),
        }
    }
    true
}

// ---- Apply All Parameters Permanently: the event channels ------------------------------------

/// The MIDI channel (1-16) of the instrument a track plays; None for All (Off) or no channel strip.
pub fn track_channel(app: &App, t: usize) -> Option<u8> {
    let tr = app.project.as_ref()?.tracks.get(t)?;
    if let Some(e) = &tr.extra.set.external {
        return (1..=16).contains(&e.channel).then_some(e.channel);
    }
    let o = app.hub.env.env.objects.iter().find(|o| o.kind == Kind::ChannelStrip && !lg_core::envscore::is_free_strip(o) && o.p("trk") == t as i32)?;
    let ch = o.p("midich");
    (1..=16).contains(&ch).then_some(ch as u8)
}

fn channels(rg: &lg_core::Region) -> HashSet<u8> {
    rg.notes.iter().map(|n| n.channel).chain(rg.ext.events.iter().map(|c| c.channel)).collect()
}

fn set_channel(rg: &mut lg_core::Region, ch: u8) {
    for n in &mut rg.notes {
        n.channel = ch;
    }
    for c in &mut rg.ext.events {
        c.channel = ch;
    }
}

/// After Apply All Parameters Permanently on `sel` (its own undo step): regions whose events share
/// one channel take the instrument's; those with several make the sheet ask.
pub fn apply_channels(app: &mut App, sel: &[(usize, usize)]) {
    let mut ask = Vec::new();
    let mut ask_ch = 0;
    for &(t, r) in sel {
        let Some(ch) = track_channel(app, t) else { continue };
        let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) else { continue };
        if rg.audio.is_some() {
            continue;
        }
        let used = channels(rg);
        if used.len() <= 1 {
            set_channel(rg, ch - 1);
        } else {
            ask.push((t, r));
            ask_ch = ch - 1;
        }
    }
    if !ask.is_empty() {
        with(&app.ctx, |s| s.convert = Some((ask, ask_ch)));
    }
}

/// "Convert": the regions' events all go to the channel (one undo step).
pub fn convert_channels(app: &mut App, regions: &[(usize, usize)], ch: u8) {
    app.checkpoint("Convert Event Channels");
    if let Some(p) = app.project.as_mut() {
        for &(t, r) in regions {
            if let Some(rg) = p.tracks.get_mut(t).and_then(|tr| tr.regions.get_mut(r)) {
                set_channel(rg, ch);
            }
        }
    }
    app.after_edit();
}

// ---- Delete: the Project Audio Browser and recorded files ------------------------------------

/// Before Delete removes `sel`: their audio regions go into the Project Audio Browser's region
/// list; recorded files no remaining region uses make the sheet ask.
pub fn before_delete(app: &mut App, sel: &[(usize, usize)]) {
    let Some(p) = app.project.as_ref() else { return };
    let mut pool = Vec::new();
    let mut gone = Vec::new();
    for &(t, r) in sel {
        let Some(rg) = p.tracks.get(t).and_then(|tr| tr.regions.get(r)) else { continue };
        let Some(a) = &rg.audio else { continue };
        let (name, start, len) = crate::projaudio::region_span(app, crate::projaudio::RegionRef::Placed(t, r)).unwrap_or((rg.name.clone(), 0.0, a.seconds));
        pool.push(crate::projaudio::PoolRegion { file: a.file.clone(), name, start, len: if len > 0.0 { len } else { a.seconds } });
        if was_recorded(&a.file) && !gone.contains(&a.file) {
            gone.push(a.file.clone());
        }
    }
    gone.retain(|f| !p.tracks.iter().enumerate().any(|(t, tr)| tr.regions.iter().enumerate().any(|(r, rg)| !sel.contains(&(t, r)) && rg.audio.as_ref().is_some_and(|a| &a.file == f))));
    for pr in pool {
        if !app.pa.pool.iter().any(|x| x.file == pr.file && x.name == pr.name && x.start == pr.start) {
            app.pa.pool.push(pr);
        }
    }
    if !gone.is_empty() {
        with(&app.ctx, |s| s.files = gone);
    }
}

/// "Delete": the files go to the Trash and leave the Project Audio Browser.
pub fn delete_files(app: &mut App, files: &[PathBuf]) {
    for f in files {
        if crate::projaudio::trash(f).is_ok() {
            app.pa.pool.retain(|x| &x.file != f);
            app.pa.added.retain(|x| x != f);
            if let Ok(mut s) = RECORDED.lock() {
                if let Some(s) = s.as_mut() {
                    s.remove(f);
                }
            }
        }
    }
}

// ---- the cycle dropped on the autopunch strip ------------------------------------------------

/// The cycle area dragged (moved) into the autopunch strip: the autopunch area takes the cycle's
/// range and the cycle goes back to where it was (true: taken).
pub fn cycle_dropped(app: &mut App, at: Pos2, ruler: egui::Rect, start: (u32, u32)) -> bool {
    if !app.autopunch || !(ruler.min.y + 13.0..=ruler.min.y + 27.0).contains(&at.y) || !ruler.x_range().contains(at.x) {
        return false;
    }
    let len = start.1.saturating_sub(start.0);
    let (a, b) = app.cycle;
    if len == 0 || b.saturating_sub(a) != len {
        return false;
    }
    app.rec.punch = (a, b);
    app.set_cycle(start);
    true
}

/// A cycle Command-dragged in the ruler: the selected regions split at the locators.
pub fn split_by_cycle(app: &mut App, ctx: &egui::Context) {
    if app.cycle.1 > app.cycle.0 {
        app.edit_command(ctx, "Split Regions/Events at Locators or Marquee Selection");
    }
}

// ---- the Piano Roll's View ▸ Hide / Show Local Inspector ------------------------------------

fn roll_shown(app: &App) -> bool {
    app.bottom == crate::app::Bottom::PianoRoll
}

/// Piano Roll View ▸ Hide Local Inspector reads Show Local Inspector while it is hidden.
pub fn menu_label(app: &App, label: &str) -> Option<String> {
    (label == "Hide Local Inspector" && roll_shown(app) && !app.roll_inspector).then(|| "Show Local Inspector".to_string())
}

/// Show / Hide Local Inspector with the Piano Roll open (the Score and Step Sequencer go first).
pub fn roll_command(app: &mut App, _ctx: &egui::Context, name: &str) -> bool {
    if !roll_shown(app) {
        return false;
    }
    match name {
        "Show Local Inspector" => app.roll_inspector = true,
        "Hide Local Inspector" => app.roll_inspector = false,
        "Show/Hide Local Inspector" => app.roll_inspector = !app.roll_inspector,
        _ => return false,
    }
    true
}

// ---- the sheets ------------------------------------------------------------------------------

/// The questions (toolbar::sheets draws them each frame).
pub fn sheets(app: &mut App, ctx: &egui::Context) {
    if let Some((regions, ch)) = with(ctx, |s| s.convert.clone()) {
        let mut answer = None;
        egui::Window::new("Apply All Parameters").collapsible(false).resizable(false).title_bar(false).anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 120.0)).show(ctx, |ui| {
            ui.label(egui::RichText::new("The events in the region use different MIDI channels.").strong());
            ui.label(format!("Do you want to convert all event channels to channel {}?", ch + 1));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Don’t Convert").clicked() {
                    answer = Some(false);
                }
                if ui.button("Convert").clicked() {
                    answer = Some(true);
                }
            });
        });
        if let Some(yes) = answer {
            with(ctx, |s| s.convert = None);
            if yes {
                convert_channels(app, &regions, ch);
            }
        }
        return;
    }
    let files = with(ctx, |s| s.files.clone());
    if files.is_empty() {
        return;
    }
    let mut answer = None;
    egui::Window::new("Delete Audio File").collapsible(false).resizable(false).title_bar(false).anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 120.0)).show(ctx, |ui| {
        let what = if files.len() == 1 { format!("“{}”", files[0].file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()) } else { format!("{} audio files", files.len()) };
        ui.label(egui::RichText::new(format!("The deleted region uses {what}, recorded since the project was opened.")).strong());
        ui.label("Do you want to delete the audio file as well?");
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Keep").clicked() {
                answer = Some(false);
            }
            if ui.button("Delete").clicked() {
                answer = Some(true);
            }
        });
    });
    if let Some(yes) = answer {
        with(ctx, |s| s.files.clear());
        if yes {
            delete_files(app, &files);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regionops::Marquee;

    #[test]
    fn select_commands_move_the_marquee() {
        let mut app = crate::tm::test_app();
        let ctx = app.ctx.clone();
        app.ta.regions.marquee = Some(Marquee { from: 960, to: 1920, tracks: vec![0] });
        assert!(app.edit_command(&ctx, "Select All Following"));
        let m = app.ta.regions.marquee.clone().unwrap();
        assert_eq!((m.from, m.tracks.clone()), (960, vec![0]));
        assert!(m.to >= crate::nav::project_end(&app));
        app.set_cycle((3840, 7680));
        assert!(app.edit_command(&ctx, "Select All Inside Locators"));
        let m = app.ta.regions.marquee.clone().unwrap();
        assert_eq!((m.from, m.to), (3840, 7680));
        // no marquee: the regions as before
        app.ta.regions.marquee = None;
        assert!(!command(&mut app, "Select All Following"));
    }

    fn midi_region(app: &App) -> (usize, usize) {
        let p = app.project.as_ref().unwrap();
        p.tracks.iter().enumerate().find_map(|(t, tr)| tr.regions.iter().position(|r| r.audio.is_none() && !r.notes.is_empty()).map(|r| (t, r))).unwrap()
    }

    fn set_strip_channel(app: &mut App, t: usize, ch: i32) {
        let id = app.hub.env.env.objects.iter().find(|o| o.kind == Kind::ChannelStrip && !lg_core::envscore::is_free_strip(o) && o.p("trk") == t as i32).map(|o| o.id);
        let id = id.unwrap_or_else(|| {
            let layer = app.hub.env.env.layers.iter().position(|l| l == "Mixer").unwrap_or(0);
            let id = app.hub.env.env.add(Kind::ChannelStrip, layer, 0.0, 0.0);
            app.hub.env.env.obj_mut(id).unwrap().set("trk", t as i32);
            id
        });
        app.hub.env.env.obj_mut(id).unwrap().set("midich", ch);
    }

    #[test]
    fn apply_all_sets_the_instrument_channel() {
        let mut app = crate::tm::test_app();
        let (t, r) = midi_region(&app);
        set_strip_channel(&mut app, t, 3);
        assert_eq!(track_channel(&app, t), Some(3));
        apply_channels(&mut app, &[(t, r)]);
        assert!(app.project.as_ref().unwrap().tracks[t].regions[r].notes.iter().all(|n| n.channel == 2));
        // several channels: asks; Convert sets them all
        app.project.as_mut().unwrap().tracks[t].regions[r].notes[0].channel = 7;
        apply_channels(&mut app, &[(t, r)]);
        let ask = with(&app.ctx, |s| s.convert.clone());
        assert_eq!(ask, Some((vec![(t, r)], 2)));
        convert_channels(&mut app, &[(t, r)], 2);
        assert!(app.project.as_ref().unwrap().tracks[t].regions[r].notes.iter().all(|n| n.channel == 2));
        // channel All (Off): left alone
        set_strip_channel(&mut app, t, 0);
        app.project.as_mut().unwrap().tracks[t].regions[r].notes[0].channel = 5;
        apply_channels(&mut app, &[(t, r)]);
        assert_eq!(app.project.as_ref().unwrap().tracks[t].regions[r].notes[0].channel, 5);
    }

    #[test]
    fn deleted_audio_regions_stay_in_the_project_audio_browser() {
        let mut app = crate::tm::test_app();
        let dir = std::env::temp_dir().join(format!("lg-a10-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("Audio 1#01.wav");
        std::fs::write(&f, b"RIFF").unwrap();
        recorded(&f);
        let p = app.project.as_mut().unwrap();
        let t = 0;
        let mut rg = p.tracks[t].regions.first().cloned().unwrap_or_else(|| lg_core::Region { name: String::new(), start: 0, length: 960, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        rg.name = "Audio 1#01".into();
        rg.notes.clear();
        rg.audio = Some(lg_core::project::AudioRef { file: f.clone(), seconds: 2.0 });
        p.tracks[t].regions.push(rg);
        let r = p.tracks[t].regions.len() - 1;
        app.after_edit();
        before_delete(&mut app, &[(t, r)]);
        assert!(app.pa.pool.iter().any(|x| x.file == f && x.name == "Audio 1#01"));
        assert_eq!(with(&app.ctx, |s| s.files.clone()), vec![f.clone()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn piano_roll_view_menu_hides_and_shows_the_local_inspector() {
        let mut app = crate::tm::test_app();
        let ctx = app.ctx.clone();
        app.bottom = crate::app::Bottom::PianoRoll;
        app.roll_inspector = true;
        assert_eq!(menu_label(&app, "Hide Local Inspector"), None);
        app.command(&ctx, "Hide Local Inspector");
        assert!(!app.roll_inspector);
        assert_eq!(menu_label(&app, "Hide Local Inspector").as_deref(), Some("Show Local Inspector"));
        app.command(&ctx, "Show Local Inspector");
        assert!(app.roll_inspector);
    }

    #[test]
    fn the_cycle_dropped_on_the_autopunch_strip_sets_the_punch_area() {
        let mut app = crate::tm::test_app();
        app.autopunch = true;
        app.set_cycle((7680, 11520));
        let ruler = egui::Rect::from_min_size(egui::pos2(0.0, 100.0), egui::vec2(800.0, 30.0));
        assert!(!cycle_dropped(&mut app, egui::pos2(50.0, 104.0), ruler, (3840, 7680)));
        assert!(cycle_dropped(&mut app, egui::pos2(50.0, 120.0), ruler, (3840, 7680)));
        assert_eq!(app.rec.punch, (7680, 11520));
        assert_eq!(app.cycle, (3840, 7680));
    }
}
